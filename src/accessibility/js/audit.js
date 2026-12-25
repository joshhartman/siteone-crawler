// SiteOne Crawler - in-page part of the accessibility audit
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Evaluated after axe-core in the isolated JavaScript world of a rendered page, so neither can
// see the other's page scripts. Every entry point returns a JSON string and none may throw to the
// page. The Rust side (`accessibility/engine.rs`) calls them in this order:
//
//   partial(options, context)   axe's result of one frame, kept here for the top frame
//   finish(partials, options)   the merged result, reduced to what the report needs
//   textSpacing(), reflow()     layout checks (reflow after the page was resized to 320 px)
//   focusStart(), focusStep()   keyboard traversal, one step after each Tab key press
//   rectOf(index)               position of a stored element, for its screenshot
(function (g) {
  'use strict';
  if (g.__siteoneA11y) {
    return;
  }

  var axe = g.axe;
  var A = (g.__siteoneA11y = {});

  // Components kept per rule and page, example elements kept per component.
  var MAX_COMPONENTS = 40;
  var MAX_EXAMPLES = 3;
  var MAX_HTML = 500;
  var MAX_TEXT = 100;

  var ownPartial = null;
  var frameContexts = [];
  // Elements the report may want a picture of; `rectOf` takes an index into this list.
  var stored = [];

  // At most `max` characters; never half of a character that takes two (an emoji).
  function cut(text, max) {
    return text.length > max ? text.slice(0, max - 1).replace(/[\uD800-\uDBFF]$/, '') + '…' : text;
  }

  function clip(text, max) {
    return cut(String(text == null ? '' : text).replace(/\s+/g, ' ').trim(), max);
  }

  // The answer of an entry point. Half characters, which a page may contain, are no valid JSON for
  // the crawler.
  function answer(value) {
    return JSON.stringify(value, function (key, item) {
      return typeof item === 'string' ? item.replace(/\p{Surrogate}/gu, '\uFFFD') : item;
    });
  }

  // Run with axe's data about the page, which its functions for names and selectors need.
  function withAxe(run) {
    axe.setup(document.documentElement);
    try {
      return run();
    } finally {
      axe.teardown();
    }
  }

  function parentOf(el) {
    if (el.assignedSlot) {
      return el.assignedSlot;
    }
    if (el.parentElement) {
      return el.parentElement;
    }
    var root = el.getRootNode && el.getRootNode();
    return root && root.host ? root.host : null;
  }

  // ---- Which component an element belongs to -------------------------------------------------

  // Classes that say what state an element is in, not what it is.
  var STATE_CLASS =
    /^(active|current|selected|open|opened|closed|hover|focus|focused|visited|first|last|odd|even|show|shown|hide|hidden|visible|collapsed|expanded|animated|loaded|loading|lazy|lazyload|lazyloaded|in-view|entered|(is|has|js|current|active)-.+|.+-(active|current|selected|visible|loaded|first|last))$/i;
  var LANDMARK_TAG = /^(header|footer|nav|main|aside|body|html)$/;

  function token(el) {
    var out = el.localName;
    if (out === 'input' || out === 'button') {
      var type = el.getAttribute('type');
      if (type) {
        out += '[type=' + type.toLowerCase() + ']';
      }
    }
    var role = el.getAttribute('role');
    if (role) {
      out += '[role=' + clip(role, 30) + ']';
    }
    var classes = [];
    var list = el.classList || [];
    for (var i = 0; i < list.length && classes.length < 3; i++) {
      if (!STATE_CLASS.test(list[i])) {
        classes.push(list[i].replace(/\d+/g, '#'));
      }
    }
    return classes.length ? out + '.' + classes.join('.') : out;
  }

  // The structural path of an element without positions, ids or state: the same button of the
  // same template has the same path on every page, and so have the items of one list.
  function component(el) {
    var parts = [];
    var current = el;
    while (current && current.nodeType === 1 && parts.length < 5) {
      parts.unshift(token(current));
      if (LANDMARK_TAG.test(current.localName)) {
        break;
      }
      current = parentOf(current);
    }
    return parts.join(' > ');
  }

  var ROLE_REGION = {
    banner: 'header',
    contentinfo: 'footer',
    navigation: 'navigation',
    main: 'main',
    complementary: 'sidebar',
    dialog: 'dialog',
    alertdialog: 'dialog'
  };
  var TAG_REGION = { nav: 'navigation', main: 'main', aside: 'sidebar', dialog: 'dialog' };

  // The outermost landmark around an element, in the words of the report ('' without one).
  function regionOf(el) {
    var region = '';
    var scoped = false; // a header/footer inside one of these is not the page's own
    var pending = '';
    for (var cur = el; cur && cur.nodeType === 1; cur = parentOf(cur)) {
      var tag = cur.localName;
      var own = ROLE_REGION[cur.getAttribute('role')] || TAG_REGION[tag] || '';
      if (!own && (tag === 'header' || tag === 'footer')) {
        pending = tag;
        scoped = false;
        continue;
      }
      if (/^(article|section|main|aside|nav)$/.test(tag)) {
        scoped = true;
        pending = '';
      }
      if (own) {
        region = own;
      }
    }
    return pending && !scoped ? pending : region;
  }

  function openingTag(el) {
    return cut(el.outerHTML || '', MAX_HTML);
  }

  function visibleText(el) {
    var text = '';
    try {
      text = el.innerText || el.textContent || '';
    } catch (e) {}
    return clip(
      text ||
        el.getAttribute('alt') ||
        el.getAttribute('aria-label') ||
        el.getAttribute('title') ||
        el.getAttribute('placeholder') ||
        '',
      MAX_TEXT
    );
  }

  // ---- Grouping the elements of one rule -----------------------------------------------------

  function Finding(rule, outcome, impact) {
    this.rule = rule;
    this.outcome = outcome;
    this.impact = impact || null;
    this.elements = 0;
    this.components = [];
    this.omitted = 0;
    this.byKey = {};
  }

  // `el` may be null for an element of another frame.
  Finding.prototype.add = function (el, detail) {
    this.elements++;
    var contrast = detail.contrast || null;
    var path = el ? component(el) : detail.path || detail.selector;
    var key = path + '|' + (contrast ? contrast.fg + contrast.bg : '') + '|' + (detail.kind || '');
    var group = this.byKey[key];
    if (!group) {
      if (this.components.length >= MAX_COMPONENTS) {
        this.omitted++;
        return;
      }
      group = this.byKey[key] = {
        path: path,
        region: el ? regionOf(el) : detail.region || '',
        count: 0,
        contrast: contrast,
        examples: []
      };
      this.components.push(group);
    }
    group.count++;
    if (group.examples.length < MAX_EXAMPLES) {
      var index = null;
      if (el) {
        index = stored.length;
        stored.push(el);
      }
      group.examples.push({
        selector: detail.selector || selectorOf(el),
        html: detail.html || (el ? openingTag(el) : ''),
        text: el ? visibleText(el) : '',
        any: detail.any || [],
        all: detail.all || [],
        related: detail.related || [],
        element: index
      });
    }
  };

  Finding.prototype.toJSON = function () {
    return {
      rule: this.rule,
      outcome: this.outcome,
      impact: this.impact,
      elements: this.elements,
      omitted: this.omitted,
      components: this.components
    };
  };

  function selectorOf(el) {
    try {
      var s = axe.utils.getSelector(el);
      return typeof s === 'string' ? s : s.join(' >>> ');
    } catch (e) {
      return component(el);
    }
  }

  // ---- axe ------------------------------------------------------------------------------------

  // Runs axe in this frame. The top frame keeps its (large) result here; a child frame returns it.
  A.partial = async function (options, context, isTop) {
    var result = await axe.runPartial(context || { exclude: [] }, options);
    frameContexts = axe.utils.getFrameContexts(context || { exclude: [] }, options);
    var frames = frameContexts.map(function (f) {
      return f.frameContext;
    });
    if (isTop) {
      ownPartial = result;
      return JSON.stringify({ frames: frames });
    }
    return answer({ frames: frames, partial: result });
  };

  // The <iframe> element of a frame context, for the frame id lookup over CDP.
  A.frameElement = function (index) {
    return axe.utils.shadowSelect(frameContexts[index].frameSelector);
  };

  function flatSelector(target) {
    return target
      .map(function (part) {
        return Array.isArray(part) ? part.join(' >>> ') : part;
      })
      .join(' >>> ');
  }

  function messages(checks) {
    return checks.slice(0, 5).map(function (c) {
      return clip(c.message, 400);
    });
  }

  function addAxe(findings, results, outcome) {
    results.forEach(function (rule) {
      var finding = new Finding(rule.id, outcome, rule.impact);
      rule.nodes.forEach(function (node) {
        var el = null;
        if (node.target.length === 1) {
          try {
            el = axe.utils.shadowSelect(node.target[0]);
          } catch (e) {}
        }
        var contrast = null;
        node.any.concat(node.all, node.none).forEach(function (c) {
          if (c.data && c.data.fgColor && c.data.bgColor) {
            contrast = {
              fg: c.data.fgColor,
              bg: c.data.bgColor,
              ratio: c.data.contrastRatio,
              required: parseFloat(c.data.expectedContrastRatio) || null,
              font: [c.data.fontSize, c.data.fontWeight].filter(Boolean).join(', ')
            };
          }
        });
        var related = [];
        node.any.concat(node.all, node.none).forEach(function (c) {
          (c.relatedNodes || []).forEach(function (r) {
            if (related.length < 3 && r.target && r.target.length) {
              related.push(flatSelector(r.target));
            }
          });
        });
        finding.add(el, {
          selector: flatSelector(node.target),
          path: node.target.length > 1 ? 'iframe >>> ' + flatSelector(node.target.slice(-1)) : null,
          region: node.target.length > 1 ? 'frame' : '',
          html: clip(node.html, MAX_HTML),
          any: messages(node.any),
          all: messages(node.all.concat(node.none)),
          contrast: contrast,
          related: related
        });
      });
      if (finding.elements) {
        findings.push(finding);
      }
    });
  }

  A.finish = async function (childPartials, options) {
    var results = await axe.finishRun([ownPartial].concat(childPartials), options);
    ownPartial = null;
    var findings = [];
    addAxe(findings, results.violations, 'violation');
    addAxe(findings, results.incomplete, 'review');
    var passed = results.passes.map(function (r) {
      return r.id;
    });
    staticChecks(findings, passed);
    var navigation = g.performance.getEntriesByType('navigation')[0];
    return answer({
      address: g.location.href,
      status: (navigation && navigation.responseStatus) || 0,
      engine: results.testEngine.name + ' ' + results.testEngine.version,
      title: clip(document.title, 300),
      lang: document.documentElement.getAttribute('lang') || '',
      width: g.innerWidth,
      height: g.innerHeight,
      framesSkipped: childPartials.filter(function (p) {
        return !p;
      }).length,
      findings: findings,
      passed: passed,
      inapplicable: results.inapplicable.map(function (r) {
        return r.id;
      })
    });
  };

  // ---- Checks axe does not have; all of them only ask for a human look -------------------------

  // Only phrases that never name a target; a single word such as "Details" may well be the title.
  var GENERIC_LINK =
    /^((click|tap) here|here|read more|more|learn more|more info(rmation)?|see more|view more|find out more|continue reading|this( link| page)?|zde|více|číst více|více informací|hier|mehr|weiterlesen|mehr erfahren|ici|en savoir plus|lire la suite|leer más|más información|aquí)[\s.…>»→›]*$/i;
  var NO_LETTERS = /^[\p{P}\p{S}\s]+$/u;
  var FILE_NAME = /^[^\s]+\.(jpe?g|png|gif|webp|svg|avif|bmp|tiff?|heic)$/i;
  var CAMERA_NAME = /^(img|dsc|dscn|dcim|image|photo|picture|screenshot|untitled|unnamed)[\s_-]*\d*$/i;
  var PLACEHOLDER_ALT = /^(image|img|photo|picture|graphic|logo|icon|banner|spacer|alt|alt text|placeholder|obrázek|foto|bild|imagen)$/i;
  var VIDEO_FRAME = /(youtube(-nocookie)?\.com|youtu\.be|player\.vimeo\.com|dailymotion\.com|wistia\.(com|net)|fast\.wistia|facebook\.com\/plugins\/video|brightcove|vidyard|loom\.com)/i;
  // Input purposes a form usually asks of the user, by what the field's name or id says.
  var PURPOSES = [
    ['email', /(^|[^a-z])e-?mail/i],
    ['tel', /(^|[^a-z])(phone|tel|mobile)/i],
    ['given-name', /(first|given)[-_ ]?name|fname/i],
    ['family-name', /(last|family|sur)[-_ ]?name|lname/i],
    ['name', /^(name|full[-_ ]?name|your[-_ ]?name)$/i],
    ['postal-code', /(zip|postal|post[-_ ]?code)/i],
    ['address-line1', /(street|address[-_ ]?(line)?[-_ ]?1?$)/i]
  ];

  function visible(el) {
    return axe.commons.dom.isVisibleToScreenReaders(el);
  }

  function onScreen(el) {
    var r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) {
      return false;
    }
    var s = g.getComputedStyle(el);
    return s.visibility !== 'hidden' && s.display !== 'none' && s.opacity !== '0';
  }

  function each(selector, fn) {
    Array.prototype.forEach.call(document.querySelectorAll(selector), fn);
  }

  function nameOf(el) {
    return clip(axe.commons.text.accessibleText(el), 200);
  }

  // A check that throws is neither a finding nor a pass, so the report shows it as not run.
  function staticChecks(findings, passed) {
    function check(rule, impact, run) {
      var finding = new Finding(rule, 'review', impact);
      try {
        run(finding);
        if (finding.elements) {
          findings.push(finding);
        } else {
          passed.push(rule);
        }
      } catch (e) {}
    }

    withAxe(function () {
      check('alt-text-suspicious', 'serious', suspiciousAlt);
      check('link-text-generic', 'moderate', genericLinks);
      check('embedded-video', 'serious', embeddedVideos);
      check('autocomplete-missing', 'moderate', missingPurpose);
      check('placeholder-only-label', 'serious', placeholderOnly);
      check('group-without-name', 'moderate', unnamedGroups);
      check('table-without-headers', 'serious', tablesWithoutHeaders);
      check('mouse-only-control', 'serious', mouseOnly);
    });
  }

  function suspiciousAlt(finding) {
    each('img[alt], input[type=image][alt], area[alt]', function (el) {
      var text = el.getAttribute('alt').trim();
      if (!text || !visible(el)) {
        return;
      }
      var why = null;
      if (FILE_NAME.test(text)) {
        why = 'The alternative text "' + clip(text, 60) + '" is a file name.';
      } else if (CAMERA_NAME.test(text) || PLACEHOLDER_ALT.test(text)) {
        why = 'The alternative text "' + clip(text, 60) + '" does not say what the image shows.';
      }
      if (why) {
        finding.add(el, { all: [why] });
      }
    });
  }

  function genericLinks(finding) {
    each('a[href], [role=link]', function (el) {
      var name = nameOf(el);
      if (name && (GENERIC_LINK.test(name) || NO_LETTERS.test(name)) && visible(el)) {
        finding.add(el, { all: ['The link text "' + name + '" does not say where the link goes when read on its own.'] });
      }
    });
  }

  function embeddedVideos(finding) {
    each('iframe[src]', function (el) {
      if (VIDEO_FRAME.test(el.src)) {
        finding.add(el, { all: ['Embedded player: ' + clip(el.src, 200)] });
      }
    });
  }

  function missingPurpose(finding) {
    each('input, select, textarea', function (el) {
      if (el.hasAttribute('autocomplete') || el.disabled || el.readOnly || !visible(el)) {
        return;
      }
      var type = (el.getAttribute('type') || 'text').toLowerCase();
      if (!/^(text|email|tel|search)$/.test(type) || type === 'search') {
        return;
      }
      var hint = type === 'email' || type === 'tel' ? type : null;
      for (var i = 0; !hint && i < PURPOSES.length; i++) {
        if (PURPOSES[i][1].test(el.name || '') || PURPOSES[i][1].test(el.id || '')) {
          hint = PURPOSES[i][0];
        }
      }
      if (hint) {
        finding.add(el, { all: ['If this field asks for the user\'s own data, add autocomplete="' + hint + '".'], kind: hint });
      }
    });
  }

  // Fields whose only label is a placeholder, which disappears as soon as the user types.
  function placeholderOnly(finding) {
    each('input[placeholder], textarea[placeholder]', function (el) {
      var labelled =
        (el.labels && el.labels.length) ||
        ['aria-label', 'aria-labelledby', 'title'].some(function (a) {
          return (el.getAttribute(a) || '').trim();
        });
      if (!labelled && el.getAttribute('placeholder').trim() && visible(el)) {
        finding.add(el, {
          all: ['The only label is the placeholder "' + clip(el.getAttribute('placeholder'), 60) + '".']
        });
      }
    });
  }

  // Radio buttons and check boxes that belong together, but nothing says what they ask.
  function unnamedGroups(finding) {
    var groups = {};
    each('input[type=radio][name], input[type=checkbox][name]', function (el) {
      if (visible(el)) {
        var key = el.type + '|' + el.name;
        (groups[key] = groups[key] || []).push(el);
      }
    });
    Object.keys(groups).forEach(function (key) {
      var first = groups[key][0];
      if (groups[key].length < 2) {
        return;
      }
      var group = first.closest('fieldset, [role=group], [role=radiogroup]');
      var name = '';
      if (group) {
        name = nameOf(group);
        var legend = group.localName === 'fieldset' && group.querySelector('legend');
        name = name || (legend ? legend.textContent.trim() : '');
      }
      if (!name) {
        finding.add(first, {
          all: [groups[key].length + ' options named "' + clip(first.name, 40) + '" have no common question for screen readers.']
        });
      }
    });
  }

  // Tables with the shape of data (a grid of short texts) without a single header cell.
  function tablesWithoutHeaders(finding) {
    each('table', function (table) {
      var role = table.getAttribute('role');
      if ((role && role !== 'table' && role !== 'grid') || table.querySelector('th, [scope], [headers], [role=columnheader], [role=rowheader], table')) {
        return;
      }
      var rows = Array.prototype.filter.call(table.rows, function (r) {
        return r.cells.length > 1;
      });
      if (rows.length < 2 || !visible(table)) {
        return;
      }
      var cells = 0;
      var short = 0;
      rows.forEach(function (r) {
        Array.prototype.forEach.call(r.cells, function (c) {
          cells++;
          var text = c.textContent.trim();
          if (text && text.length < 60 && !c.querySelector('img, input, button, form, h1, h2, h3, ul, iframe')) {
            short++;
          }
        });
      });
      if (short >= cells * 0.8) {
        finding.add(table, { all: ['The table has ' + rows.length + ' rows of data and no header cells.'] });
      }
    });
  }

  // Elements that look clickable (an onclick attribute, or a pointer cursor of their own) but that
  // the keyboard cannot reach. Listeners added by script are not visible from here.
  function mouseOnly(finding) {
    var INTERACTIVE =
      'a[href],button,input,select,textarea,summary,label,option,video,audio,iframe,[tabindex]:not([tabindex^="-"]),[contenteditable],[role=button],[role=link],[role=tab],[role=menuitem],[role=option],[role=checkbox],[role=radio],[role=switch]';
    var WIDGET =
      '[role=grid],[role=treegrid],[role=tree],[role=menu],[role=menubar],[role=listbox],[role=tablist],[role=radiogroup],[role=toolbar]';
    each('body *', function (el) {
      var inline = el.hasAttribute('onclick');
      if (!inline) {
        if (g.getComputedStyle(el).cursor !== 'pointer') {
          return;
        }
        var parent = parentOf(el);
        if (parent && g.getComputedStyle(parent).cursor === 'pointer') {
          return; // inherited: the parent is the clickable one
        }
      }
      if (el.closest(INTERACTIVE) || el.querySelector(INTERACTIVE) || !onScreen(el) || !visible(el)) {
        return;
      }
      if (/^(html|body|main|svg|path|g|use|circle|rect)$/.test(el.localName)) {
        return;
      }
      // Within such a widget the arrow keys move the focus, and only one item has a tabindex of 0.
      var item = el.closest('[tabindex]');
      if (item && item.closest(WIDGET)) {
        return;
      }
      finding.add(el, {
        all: [
          inline
            ? 'The element runs a script on click but cannot receive keyboard focus.'
            : 'The element shows a hand cursor like a button or link but cannot receive keyboard focus.'
        ]
      });
    });
  }

  // ---- Screenshots -----------------------------------------------------------------------------

  // Document coordinates of a stored element, null when there is nothing to see.
  A.rectOf = function (index) {
    var el = stored[index];
    if (!el || !el.isConnected || !onScreen(el)) {
      return JSON.stringify(null);
    }
    var r = el.getBoundingClientRect();
    var doc = document.documentElement;
    return JSON.stringify({
      x: r.left + g.scrollX,
      y: r.top + g.scrollY,
      width: r.width,
      height: r.height,
      pageWidth: Math.max(doc.scrollWidth, doc.clientWidth),
      pageHeight: Math.max(doc.scrollHeight, doc.clientHeight)
    });
  };

  // ---- Text spacing (WCAG 1.4.12) and reflow (WCAG 1.4.10) ---------------------------------------

  function hasOwnText(el) {
    for (var n = el.firstChild; n; n = n.nextSibling) {
      if (n.nodeType === 3 && n.nodeValue.trim()) {
        return true;
      }
    }
    return false;
  }

  // Whether text of the element is cut off (it does not fit and cannot be scrolled to).
  function clipsText(el) {
    var s = g.getComputedStyle(el);
    var hidden = /hidden|clip/;
    var y = hidden.test(s.overflowY) && el.scrollHeight > el.clientHeight + 3;
    var x = hidden.test(s.overflowX) && el.scrollWidth > el.clientWidth + 3;
    return (x || y) && el.clientHeight > 5 && el.clientWidth > 5;
  }

  A.textSpacing = function () {
    var finding = new Finding('text-spacing', 'review', 'serious');
    try {
      var candidates = [];
      each('body *', function (el) {
        if (/hidden|clip/.test(g.getComputedStyle(el).overflow) && onScreen(el) && el.textContent.trim() && !clipsText(el)) {
          candidates.push(el);
        }
      });
      if (candidates.length) {
        // A constructed style sheet: an injected <style> can be refused by the page's CSP.
        var sheet = new CSSStyleSheet();
        sheet.replaceSync(
          '*{line-height:1.5 !important;letter-spacing:0.12em !important;word-spacing:0.16em !important}p{margin-bottom:2em !important}'
        );
        // A copy: the list itself changes with the page.
        var before = Array.prototype.slice.call(document.adoptedStyleSheets);
        document.adoptedStyleSheets = before.concat([sheet]);
        try {
          candidates = candidates.filter(clipsText);
        } finally {
          document.adoptedStyleSheets = before;
        }
        withAxe(function () {
          candidates.forEach(function (el) {
            var deeper = candidates.some(function (other) {
              return other !== el && el.contains(other);
            });
            if (!deeper && (hasOwnText(el) || el.querySelector('p,span,a,h1,h2,h3,h4,h5,h6,li,td,button,label,div'))) {
              finding.add(el, { all: ['Text is cut off when the reader increases letter, word and line spacing.'] });
            }
          });
        });
      }
    } catch (e) {
      return JSON.stringify({ error: String(e && e.message) });
    }
    return answer(finding);
  };

  // Content that may need two dimensions, which WCAG exempts from reflow.
  var TWO_DIMENSIONAL = 'table,pre,code,img,svg,canvas,video,iframe,object,embed,math,[role=grid],[role=table],[role=toolbar],[role=img]';

  A.reflow = function () {
    var finding = new Finding('reflow', 'review', 'serious');
    try {
      var root = document.scrollingElement || document.documentElement;
      var width = document.documentElement.clientWidth;
      var overflow = root.scrollWidth - width;
      var rootStyle = g.getComputedStyle(document.documentElement).overflowX;
      var bodyStyle = document.body ? g.getComputedStyle(document.body).overflowX : '';
      if (overflow > 5 && !/hidden|clip/.test(rootStyle) && !/hidden|clip/.test(bodyStyle)) {
        var wide = [];
        each('body *', function (el) {
          var r = el.getBoundingClientRect();
          var right = r.right;
          // A long line without a break leaves its box, which itself is not wider.
          if (hasOwnText(el) && g.getComputedStyle(el).overflowX === 'visible' && !el.querySelector(TWO_DIMENSIONAL)) {
            right = Math.max(right, r.left + el.scrollWidth);
          }
          if (right + g.scrollX <= width + 5 || r.width < 2 || r.height < 2) {
            return;
          }
          if (el.closest(TWO_DIMENSIONAL) || g.getComputedStyle(el).position === 'fixed') {
            return;
          }
          for (var p = parentOf(el); p && p !== document.body; p = parentOf(p)) {
            if (/auto|scroll|hidden|clip/.test(g.getComputedStyle(p).overflowX)) {
              return;
            }
          }
          wide.push(el);
        });
        withAxe(function () {
          wide.forEach(function (el) {
            // The widest cause: an element whose wide children explain its width is not listed.
            var explained = wide.some(function (other) {
              return other !== el && el.contains(other);
            });
            if (!explained && finding.elements < 10) {
              finding.add(el, {
                all: [
                  'At a width of 320 CSS pixels (400 % zoom) the page is ' +
                    Math.round(root.scrollWidth) +
                    ' pixels wide and this element reaches beyond the screen, so people have to scroll sideways.'
                ]
              });
            }
          });
        });
      }
    } catch (e) {
      return JSON.stringify({ error: String(e && e.message) });
    }
    return answer(finding);
  };

  // ---- Keyboard traversal (WCAG 2.1.1, 2.1.2, 2.4.7, 2.4.11) --------------------------------------

  var STYLE_PROPS = [
    'boxShadow',
    'borderTopColor', 'borderTopWidth', 'borderTopStyle', 'borderBottomColor', 'borderBottomWidth', 'borderBottomStyle',
    'borderLeftColor', 'borderLeftWidth', 'borderRightColor', 'borderRightWidth',
    'backgroundColor', 'backgroundImage', 'backgroundPosition', 'backgroundSize', 'color', 'fill', 'stroke',
    'textDecorationLine', 'textDecorationColor', 'textDecorationThickness', 'fontWeight',
    'transform', 'opacity', 'filter', 'content', 'width', 'height', 'visibility', 'display', 'clipPath', 'left', 'top'
  ];

  function styleOf(el, pseudo) {
    var s = g.getComputedStyle(el, pseudo || null);
    // The browser changes the offset of an outline even when the page has removed the outline.
    var outline = visibleOutline(s) ? s.outline + s.outlineOffset : '';
    return STYLE_PROPS.map(function (p) {
      return s[p];
    }).join('|') + outline;
  }

  // The look of an element and of what a style sheet can change with its focus: its parents
  // (:focus-within), its siblings (custom check boxes), its children and their pseudo elements.
  function look(el) {
    var around = [el];
    var parent = parentOf(el);
    for (var i = 0; parent && i < 3; i++, parent = parentOf(parent)) {
      around.push(parent);
    }
    if (el.nextElementSibling) {
      around.push(el.nextElementSibling);
    }
    if (el.previousElementSibling) {
      around.push(el.previousElementSibling);
    }
    Array.prototype.slice.call(el.querySelectorAll('*'), 0, 8).forEach(function (c) {
      around.push(c);
    });
    if (el.labels) {
      Array.prototype.slice.call(el.labels, 0, 2).forEach(function (l) {
        around.push(l);
      });
    }
    return around.map(function (e) {
      return styleOf(e) + '/' + styleOf(e, '::before') + '/' + styleOf(e, '::after');
    });
  }

  function visibleOutline(s) {
    return (
      s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0 && !/^(transparent|rgba\(.*, 0\))$/.test(s.outlineColor)
    );
  }

  // Whether something fixed or sticky covers the whole element (WCAG 2.4.11).
  function covered(el) {
    var r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2 || r.bottom < 0 || r.top > g.innerHeight || r.right < 0 || r.left > g.innerWidth) {
      return null;
    }
    var xs = [r.left + 2, (r.left + r.right) / 2, r.right - 2];
    var ys = [r.top + 2, (r.top + r.bottom) / 2, r.bottom - 2];
    var cover = null;
    for (var i = 0; i < xs.length; i++) {
      for (var j = 0; j < ys.length; j++) {
        if (xs[i] < 0 || ys[j] < 0 || xs[i] >= g.innerWidth || ys[j] >= g.innerHeight) {
          continue;
        }
        var hit = document.elementFromPoint(xs[i], ys[j]);
        if (!hit || hit === el || el.contains(hit) || hit.contains(el)) {
          return null;
        }
        for (var p = hit; p; p = parentOf(p)) {
          if (/fixed|sticky/.test(g.getComputedStyle(p).position)) {
            cover = p;
            break;
          }
        }
        if (!p) {
          return null;
        }
      }
    }
    return cover;
  }

  // Whether the browser shows the focus of an element with a text cursor in it.
  function showsCaret(el) {
    var typed = /^(text|search|email|tel|url|password|number|date|month|week|time|datetime-local)$/;
    var editable = el.localName === 'textarea' || el.isContentEditable || (el.localName === 'input' && typed.test(el.type));
    return editable && !el.readOnly && !/^(transparent|rgba\(.*, 0\))$/.test(g.getComputedStyle(el).caretColor);
  }

  function activeElement() {
    var el = document.activeElement;
    while (el && el.shadowRoot && el.shadowRoot.activeElement) {
      el = el.shadowRoot.activeElement;
    }
    return el === document.body || el === document.documentElement ? null : el;
  }

  // Elements in which Tab moves between inner parts, or that hold a document of their own.
  var INNER_STOPS = /^(iframe|frame|object|embed|video|audio)$/;
  // Tabs on one element before it counts as a trap (a date field has up to six inner stops).
  var TRAP_STOPS = 8;

  var walk = null;

  A.focusStart = function () {
    if (document.activeElement && document.activeElement.blur) {
      document.activeElement.blur();
    }
    g.scrollTo({ top: 0, left: 0, behavior: 'instant' });
    walk = {
      previous: null,
      previousLook: null,
      same: 0,
      seen: [],
      // What was found, to be described at the end: elements, for `obscured` with what covers them.
      invisible: [],
      obscured: [],
      trap: [],
      done: false
    };
    return JSON.stringify({ done: false });
  };

  // Called after each Tab key press; `done` once the traversal is complete.
  A.focusStep = function () {
    try {
      var el = activeElement();
      if (el && el === walk.previous) {
        walk.same++;
        if (walk.same >= TRAP_STOPS && !INNER_STOPS.test(el.localName)) {
          walk.trap.push(el);
          walk.done = true;
        }
        if (walk.same >= TRAP_STOPS * 3) {
          walk.done = true;
        }
        return JSON.stringify({ done: walk.done });
      }
      // The previous element has lost the focus: did its look change?
      if (walk.previous && walk.previousLook && walk.previous.isConnected) {
        var now = look(walk.previous);
        var same = now.length === walk.previousLook.length && now.every(function (s, i) {
          return s === walk.previousLook[i];
        });
        if (same) {
          walk.invisible.push(walk.previous);
        }
      }
      walk.same = 0;
      if (!el || walk.seen.indexOf(el) !== -1) {
        walk.previous = null;
        walk.done = true;
        return JSON.stringify({ done: true });
      }
      walk.seen.push(el);
      walk.previous = el;
      // An outline of its own, a text cursor, a frame or an invisible element needs no comparison.
      var known = visibleOutline(g.getComputedStyle(el)) || showsCaret(el) || INNER_STOPS.test(el.localName) || !onScreen(el);
      walk.previousLook = known ? null : look(el);
      if (!INNER_STOPS.test(el.localName) && onScreen(el)) {
        var cover = covered(el);
        if (cover) {
          walk.obscured.push([el, cover]);
        }
      }
    } catch (e) {
      return JSON.stringify({ error: String(e && e.message) });
    }
    return JSON.stringify({ done: walk.done });
  };

  A.focusEnd = function () {
    var invisible = new Finding('focus-not-visible', 'review', 'serious');
    var obscured = new Finding('focus-obscured', 'review', 'moderate');
    var trap = new Finding('keyboard-trap', 'review', 'critical');
    withAxe(function () {
      walk.invisible.forEach(function (el) {
        invisible.add(el, { all: ['Nothing on the screen changes when this element receives keyboard focus.'] });
      });
      walk.obscured.forEach(function (pair) {
        obscured.add(pair[0], {
          all: ['When this element receives keyboard focus it is completely covered by ' + selectorOf(pair[1]) + '.']
        });
      });
      walk.trap.forEach(function (el) {
        trap.add(el, { all: ['Pressing Tab repeatedly does not move the focus away from this element.'] });
      });
    });
    return answer({ stops: walk.seen.length, findings: [invisible, obscured, trap] });
  };
})(globalThis);

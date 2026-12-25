(function () {
  var html = document.documentElement;
  var theme = document.getElementById('theme');
  function dark(on) {
    html.setAttribute('data-theme', on ? 'dark' : 'light');
    theme.setAttribute('aria-pressed', String(on));
  }
  dark(matchMedia('(prefers-color-scheme: dark)').matches);
  theme.addEventListener('click', function () {
    dark(html.getAttribute('data-theme') !== 'dark');
  });

  // A link to an issue opens it, also one that the filter hides.
  var showAll = function () {};
  function openTarget() {
    var el = location.hash.length > 1 && document.getElementById(decodeURIComponent(location.hash.slice(1)));
    if (el && el.localName === 'details') {
      if (el.hidden) {
        showAll();
      }
      el.open = true;
      el.scrollIntoView();
    }
  }
  addEventListener('hashchange', openTarget);
  document.addEventListener('click', function (e) {
    var link = e.target.closest('a[href^="#"]');
    if (link && link.hash === location.hash) {
      openTarget();
    }
  });

  var issues = Array.prototype.slice.call(document.querySelectorAll('.issue'));
  var form = document.getElementById('filter');
  if (form) {
    form.hidden = false;
    var apply = function () {
      var kind = form.kind.value;
      var role = form.role.value;
      var text = form.text.value.trim().toLowerCase();
      var onlyNew = form.elements['new'] && form.elements['new'].checked;
      var shown = 0;
      issues.forEach(function (issue) {
        var match =
          (!kind || issue.dataset.kind === kind) &&
          (!role || issue.dataset.role.split('|').indexOf(role) !== -1) &&
          (!onlyNew || issue.dataset['new'] !== '0') &&
          (!text || issue.textContent.toLowerCase().indexOf(text) !== -1);
        issue.hidden = !match;
        shown += match ? 1 : 0;
      });
      document.querySelectorAll('.group').forEach(function (group) {
        group.hidden = !group.querySelector('.issue:not([hidden])');
      });
      document.getElementById('shown').textContent = shown + ' of ' + issues.length + ' shown';
    };
    form.addEventListener('input', apply);
    showAll = function () {
      form.reset();
      apply();
    };
    form.addEventListener('submit', function (e) {
      e.preventDefault();
    });
    apply();
    var expand = document.getElementById('expand');
    expand.addEventListener('click', function () {
      var open = expand.textContent === 'Open all';
      issues.forEach(function (issue) {
        issue.open = open;
      });
      expand.textContent = open ? 'Close all' : 'Open all';
    });
  }

  // Closed parts would be missing on paper.
  var opened = [];
  addEventListener('beforeprint', function () {
    document.querySelectorAll('details:not([open])').forEach(function (d) {
      d.open = true;
      opened.push(d);
    });
  });
  addEventListener('afterprint', function () {
    opened.splice(0).forEach(function (d) {
      d.open = false;
    });
  });
  openTarget();
})();

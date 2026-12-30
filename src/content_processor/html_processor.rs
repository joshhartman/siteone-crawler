// SiteOne Crawler - HtmlProcessor
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Extracts URLs from HTML content and applies offline conversion changes.

use std::ops::Range;

use once_cell::sync::Lazy;
use regex::Regex;

use crate::content_processor::base_processor::{ProcessorConfig, StoredUrlFn, convert_url_to_relative, is_relevant};
use crate::content_processor::content_processor::ContentProcessor;
use crate::engine::found_url::{UrlSource, decode_attribute_value};
use crate::engine::found_urls::FoundUrls;
use crate::engine::parsed_url::ParsedUrl;
use crate::export::utils::offline_url_converter::OfflineUrlConverter;
use crate::types::ContentTypeId;
use crate::utils;

pub const JS_VARIABLE_NAME_URL_DEPTH: &str = "_SiteOneUrlDepth";

pub const HTML_PAGES_EXTENSIONS: &[&str] = &[
    "htm", "html", "shtml", "php", "phtml", "ashx", "xhtml", "asp", "aspx", "jsp", "jspx", "do", "cfm", "cgi", "pl",
];

static HTML_EXT_REGEX: Lazy<Regex> = Lazy::new(|| {
    let pattern = format!(r"(?i)\.({})", HTML_PAGES_EXTENSIONS.join("|"));
    Regex::new(&pattern).unwrap()
});

/// A pattern for a tag with a URL attribute, in two readings. `markup` is for the page outside its
/// scripts: a quoted value runs to its own closing quote, as the browser reads it, so an
/// apostrophe in a double-quoted value is part of the URL (`href="/o'c.css"`). `script` is for
/// the text of scripts, where markup is built from strings (`'<a href="/p/' + id + '">'`): there
/// a quote of either kind ends the value, and a value joined with code of the script is no URL
/// (`is_joined_with_code`). A pattern without `script` is not read in scripts.
struct AttributePattern {
    markup: Regex,
    script: Option<Regex>,
}

impl AttributePattern {
    /// `prefix` runs up to the `=` of the attribute, `suffix` follows the value. `quoted` is the
    /// pattern of a quoted value with `§` for the quote that ends it, `unquoted` that of a value
    /// without quotes.
    fn new(prefix: &str, quoted: &str, unquoted: Option<&str>, suffix: &str, in_scripts: bool) -> Self {
        let unquoted = unquoted.map(|value| format!("|({value})")).unwrap_or_default();
        let value = |quote: &str| quoted.replace('§', quote);
        let markup = format!(
            r#"{prefix}(?:"({})"|'({})'{unquoted}){suffix}"#,
            value("\""),
            value("'")
        );
        let script = format!(r#"{prefix}(?:["']({})["']{unquoted}){suffix}"#, value("\"'"));
        AttributePattern {
            markup: Regex::new(&markup).unwrap(),
            script: in_scripts.then(|| Regex::new(&script).unwrap()),
        }
    }

    /// Every match in `html`, in order: where the tag is and the value of the attribute.
    /// `scripts` are the ranges of the text of the scripts of `html` (`script_texts`).
    fn matches<'a>(&self, html: &'a str, scripts: &[Range<usize>]) -> Vec<(Range<usize>, &'a str)> {
        let value = |caps: &regex::Captures<'a>| (1..caps.len()).find_map(|group| caps.get(group));
        let mut matches: Vec<(Range<usize>, &'a str)> = Vec::new();
        // Outside the scripts, part by part: a value never runs into a script or out of one
        let mut start = 0;
        for end in scripts.iter().map(|script| script.start).chain([html.len()]) {
            for caps in self.markup.captures_iter(&html[start..end]) {
                if let (Some(tag), Some(value)) = (caps.get(0), value(&caps)) {
                    matches.push((start + tag.start()..start + tag.end(), value.as_str()));
                }
            }
            start = scripts
                .iter()
                .find(|script| script.start == end)
                .map_or(end, |script| script.end);
        }
        if let Some(script) = &self.script
            && !scripts.is_empty()
        {
            for caps in script.captures_iter(html) {
                if let (Some(tag), Some(value)) = (caps.get(0), value(&caps))
                    && scripts
                        .iter()
                        .any(|script| script.start <= value.start() && value.start() < script.end)
                    && !is_joined_with_code(html, value.range(), false)
                {
                    matches.push((tag.range(), value.as_str()));
                }
            }
            matches.sort_by_key(|(tag, _)| tag.start);
        }
        matches
    }
}

/// `<a href>` and `<area href>` (an image-map link, reported as `<a href>` too), never another tag
/// whose name starts with `a` (`<abbr>`, `<article>`, `<audio>`, …).
static RE_A_HREF: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r"(?is)<(?:a|area)\s(?:[^>]*\s)?href\s*=\s*",
        "[^§#][^§]*",
        Some(r#"[^\s>"'#][^\s>"']*"#),
        "[^>]*>",
        true,
    )
});

static RE_ESCAPED_HREF: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)href\\["'][:=]\\["'](https?://[^"'\\]+)\\["']"#).unwrap());

static RE_FONT_URL: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)url\s*\(\s*['"]?([^'"\s>]+\.(eot|ttf|woff2|woff|otf)[^'")\s]*)['"]?\s*\)"#).unwrap()
});

static RE_FONT_LINK: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r"(?is)<link\s+[^>]*href\s*=\s*",
        r"[^§]+\.(?:eot|ttf|woff2|woff|otf)[^§]*",
        Some(r#"[^\s>"']+\.(?:eot|ttf|woff2|woff|otf)[^\s>"']*"#),
        "[^>]*>",
        true,
    )
});

/// `<img>` and `<source>` tags: 1 = tag name, 2 = attributes. Their image attributes, lazy-loading
/// variants included, are downloaded and rewritten attribute by attribute (#109). Read as the browser
/// reads them: a quoted value runs to its closing quote, so a `>` or the other kind of quote in it
/// neither ends the tag nor starts another attribute.
static RE_IMG_OR_SOURCE_TAG: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)<(img|source)([\s/](?:[\s/]|[^\s/>=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'>][^\s>]*)?)?)*)>"#)
        .unwrap()
});

/// Start of an `<img>`/`<source>` tag as captured by `RE_HREF_SRC` / `RE_SRCSET_ATTR`; such tags
/// are left to `update_img_and_source_paths_to_relative()`.
static RE_IMG_OR_SOURCE_TAG_START: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^<(?:img|source)\s").unwrap());

/// One attribute in the attributes of `RE_IMG_OR_SOURCE_TAG`, which it reads one after another, never
/// inside a value: 1 = the separator before the name, 2 = name, 3/4/5 = double-quoted, single-quoted
/// or unquoted value (none for an attribute without a value).
static RE_TAG_ATTRIBUTE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"([\s/]*)([^\s/>=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>][^\s>]*))?)?"#).unwrap());

/// The start of a comment, or a start tag: 1 = tag name, 2 = its attributes, read like those of
/// `RE_IMG_OR_SOURCE_TAG`. Or the end tag of an element that `inline_css` keeps track of: 3 = its name.
static RE_COMMENT_OR_START_TAG: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r#"(?is)<!--|<([a-z][^\s/>]*)((?:[\s/](?:[\s/]|[^\s/>=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'>][^\s>]*)?)?)*)?)>|</(svg|math|template)[\s/>]"#,
    )
    .unwrap()
});

/// Text without a match cannot hold a `url()`: it has neither the letters `url`, in any case, nor
/// a numeric character reference, which may stand for one of them in a `style` attribute.
static RE_MAY_HOLD_URL: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)url|&#").unwrap());

/// Elements whose content is text, never markup.
const RAW_TEXT_ELEMENTS: &[&str] = &[
    "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes",
];

/// URL-valued image attributes of `<img>`/`<source>`: `src` and its lazy-loading variants.
const IMAGE_URL_ATTRIBUTES: &[&str] = &["src", "data-src", "data-lazy-src", "data-original"];

/// srcset-valued image attributes of `<img>`/`<source>`.
const IMAGE_SRCSET_ATTRIBUTES: &[&str] = &["srcset", "data-srcset", "data-lazy-srcset"];

static RE_INPUT_SRC: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r"(?is)<input\s+[^>]*?src\s*=\s*",
        r"[^§]+\.[a-z0-9]{1,10}",
        Some(r#"[^\s>"']+\.[a-z0-9]{1,10}"#),
        "[^>]*>",
        true,
    )
});

static RE_LINK_IMAGE: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r"(?is)<link\s+[^>]*?href\s*=\s*",
        r"[^§]+\.(?:png|gif|jpg|jpeg|webp|avif|tif|bmp|svg|ico)(?:\?[^§]*)?",
        Some(r#"[^\s>"']+\.(?:png|gif|jpg|jpeg|webp|avif|tif|bmp|svg|ico)(?:\?[^\s>"']*)?"#),
        "[^>]*>",
        true,
    )
});

/// `<image href>` (or `xlink:href`) of inline SVG: an image the browser loads.
static RE_SVG_IMAGE_HREF: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r#"(?is)<image\s(?:[^>]*?[\s"'])?(?:xlink:)?href\s*=\s*"#,
        "[^§]+",
        Some(r#"[^\s>"']+"#),
        "[^>]*>",
        false,
    )
});

/// `<iframe src>`: a page the browser loads into its page. Not `data-src`, which nothing loads
/// without a script.
static RE_IFRAME_SRC: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r#"(?is)<iframe\s(?:[^>]*?[\s"'])?src\s*=\s*"#,
        "[^§]+",
        Some(r#"[^\s>"']+"#),
        "[^>]*>",
        false,
    )
});

static RE_CSS_URL_IMAGE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)url\s*\(\s*['"]?([^'")\s]+\.(jpg|jpeg|png|gif|bmp|tif|webp|avif)[^'")\s]*)['"]?\s*\)"#).unwrap()
});

static RE_IMAGESRCSET: Lazy<AttributePattern> =
    Lazy::new(|| AttributePattern::new(r"(?is)<[a-z]+[^>]+imagesrcset\s*=\s*", "[^§]+", None, "", true));

static RE_AUDIO_SRC: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r"(?is)<audio\s+[^>]*?src\s*=\s*",
        "[^§]+",
        Some(r#"[^\s>"']+"#),
        "[^>]*>",
        true,
    )
});

static RE_VIDEO_SRC: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r"(?is)<video\s+[^>]*?src\s*=\s*",
        "[^§]+",
        Some(r#"[^\s>"']+"#),
        "[^>]*>",
        true,
    )
});

static RE_SCRIPT_SRC: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r"(?is)<script\s+[^>]*?src\s*=\s*",
        "[^§]+",
        Some(r#"[^\s>"']+"#),
        "[^>]*>",
        true,
    )
});

static RE_LINK_JS: Lazy<AttributePattern> = Lazy::new(|| {
    AttributePattern::new(
        r"(?is)<link\s+[^>]*href\s*=\s*",
        r"[^§]+\.(?:json|js)(?:\?[^§]*)?",
        Some(r#"[^\s>"']+\.(?:json|js)(?:\?[^\s>"']*)?"#),
        "[^>]*>",
        true,
    )
});

static RE_DOT_SRC: Lazy<Regex> = Lazy::new(|| Regex::new(r#"(?is)\.src\s*=\s*["']([^"']+)["']"#).unwrap());

static RE_NEXTJS_CHUNKS: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?is):([a-z0-9/._\-\[\]]+chunks[a-z0-9/._\-\[\]]+\.js)"#).unwrap());

static RE_LINK_STYLESHEET: Lazy<AttributePattern> =
    Lazy::new(|| AttributePattern::new(r"(?is)<link\s+[^>]*?href\s*=\s*", "[^§]+", None, "[^>]*>", true));

static RE_REL_ATTR: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)rel\s*=").unwrap());

static RE_FILE_EXTENSION: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\.[a-z0-9]{1,10}(\?.*)?$").unwrap());

// Offline version regexes
static RE_HREF_SRC: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)(\.|<[a-z0-9]{1,10}[^>]*\s+)(href|src|component-url)\s*(=)\s*(['"]?)([^'">]+)['"]?([^>]*)"#)
        .unwrap()
});

static RE_SRCSET_ATTR: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r#"(?is)(\.|<[a-z0-9]{1,10}[^>]*\s+)(imagesrcset|srcset|renderer-url)\s*(=)\s*(['"]?)([^'">]+)['"]?([^>]*)"#,
    )
    .unwrap()
});

/// `RE_HREF_SRC` and `RE_SRCSET_ATTR` for the page outside its scripts: a double-quoted value that
/// holds an apostrophe (group 4) and a single-quoted one that holds a double quote (group 5) run
/// to their own closing quote; any other value is matched as before (quote 6, value 7). End: 8.
static RE_HREF_SRC_IN_MARKUP: Lazy<Regex> = Lazy::new(|| value_in_markup("href|src|component-url"));

static RE_SRCSET_ATTR_IN_MARKUP: Lazy<Regex> = Lazy::new(|| value_in_markup("imagesrcset|srcset|renderer-url"));

fn value_in_markup(attributes: &str) -> Regex {
    Regex::new(&format!(
        r#"(?is)(\.|<[a-z0-9]{{1,10}}[^>]*\s+)({attributes})\s*(=)\s*(?:"([^">]*'[^">]*)"|'([^'>]*"[^'>]*)'|(['"]?)([^'">]+)['"]?)([^>]*)"#
    ))
    .unwrap()
}

/// The start of what stands between two strings of a script (`' + url + '`, `'.concat(url, '`): a value
/// read there between two quotes is code, no URL starts like this.
static RE_SCRIPT_CODE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*(?:[+,;:)\]}=&|]|\.\w+\()").unwrap());

static RE_META_URL: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?im)(<meta[^>]*)(url)\s*(=)\s*(['"]?)([^'">]+)['"]?(")"#).unwrap());

static RE_ESCAPED_HREF_SRC: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?is)(.)(href\\["']|src\\["'])([:=])(\\["'])([^"'\\]+)\\["'](.)"#).unwrap());

static RE_META_REFRESH: Lazy<Regex> = Lazy::new(|| Regex::new(r#"(?i)(<meta[^>]*url=)([^"']+)(["'][^>]*>)"#).unwrap());

static RE_PORT_NORMALIZE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)((https?:)?//[a-z0-9._-]+):[0-9]+").unwrap());

static RE_CLOSE_HEAD: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)<\s*/\s*head\s*>").unwrap());

static RE_CLOSE_BODY: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)<\s*/\s*body\s*>").unwrap());

static RE_EXTERNAL_SCRIPT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?is)<script[^>]*src=["']?(.*?)["']?[^>]*>.*?</script>"#).unwrap());

static RE_EXTERNAL_URL: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(https?:)?//").unwrap());

/// `<link>` and `<script>` start tags, read like `RE_IMG_OR_SOURCE_TAG`: 1 = tag name, 2 = attributes.
static RE_LINK_OR_SCRIPT_TAG: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)<(link|script)([\s/](?:[\s/]|[^\s/>=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'>][^\s>]*)?)?)*)>"#)
        .unwrap()
});

static RE_SCRIPT_BLOCK: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?is)<script[^>]*>(.*?)</script>").unwrap());

static RE_SOCNET_IFRAME: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?is)<iframe[^>]*(facebook\.com|twitter\.com|linkedin\.com)[^>]*>.*?</iframe>").unwrap());

// Matches an HTML comment block `<!-- ... -->` (non-greedy, spanning newlines).
// Used only for URL extraction when `--ignore-html-comments` is set — the stored/
// exported content is never modified by this.
static RE_HTML_COMMENT: Lazy<Regex> = Lazy::new(|| Regex::new(r"<!--[\s\S]*?-->").unwrap());

pub struct HtmlProcessor {
    config: ProcessorConfig,
    debug_mode: bool,
    relevant_content_types: Vec<ContentTypeId>,
}

impl HtmlProcessor {
    pub fn new(config: ProcessorConfig) -> Self {
        Self {
            config,
            debug_mode: false,
            relevant_content_types: vec![ContentTypeId::Html, ContentTypeId::Redirect],
        }
    }

    /// Find <a href> URLs
    fn find_href_urls(&self, html: &str, scripts: &[Range<usize>], source_url: &ParsedUrl, found_urls: &mut FoundUrls) {
        let source_url_str = source_url.get_full_url(true, false);

        // If single_foreign_page is set and source is on a different 2nd-level domain, skip
        if self.config.single_foreign_page && source_url.domain_2nd_level != self.config.initial_url.domain_2nd_level {
            return;
        }

        // Standard <a href="..."> links
        let mut urls: Vec<Hit> = Vec::new();
        for (tag, value) in RE_A_HREF.matches(html, scripts) {
            // The pattern also matches <area href>, which has no text
            let is_anchor = html.as_bytes()[tag.start + 2].is_ascii_whitespace();
            let text = if self.config.collect_link_details && is_anchor {
                anchor_text(html, tag.end)
            } else {
                None
            };
            // Without the whitespace around it, which the depth and file filters below must not see
            let url = value.trim_matches(|c: char| c.is_ascii_whitespace());
            urls.push(Hit::at(html, url, text));
        }

        // Escaped href URLs (e.g., href\":\")
        for caps in RE_ESCAPED_HREF.captures_iter(html) {
            if let Some(m) = caps.get(1) {
                urls.push(Hit::new(m, None));
            }
        }

        // Filter out files if files are disabled
        if !self.config.files_enabled {
            urls.retain(|hit| !RE_FILE_EXTENSION.is_match(hit.url) || HTML_EXT_REGEX.is_match(hit.url));
        }

        add_hits(found_urls, urls, &source_url_str, UrlSource::AHref);
    }

    /// Find font URLs in link tags and, outside the CSS of the page (`css`), in `url()`
    fn find_fonts(
        &self,
        html: &str,
        scripts: &[Range<usize>],
        css: &PageCss,
        source_url: &ParsedUrl,
        found_urls: &mut FoundUrls,
    ) {
        let source_url_str = source_url.get_full_url(true, false);

        // url() of a font in script or other text
        let mut font_urls = capture_hits(&RE_FONT_URL, html);
        drop_hits_in_css(&mut font_urls, html, css);
        add_hits(found_urls, font_urls, &source_url_str, UrlSource::CssUrl);

        // <link href="...(font extensions)"
        add_hits(
            found_urls,
            attribute_hits(&RE_FONT_LINK, html, scripts),
            &source_url_str,
            UrlSource::LinkHref,
        );
    }

    /// Find image URLs from various sources; a `url()` only outside the CSS of the page (`css`)
    fn find_images(
        &self,
        html: &str,
        scripts: &[Range<usize>],
        css: &PageCss,
        source_url: &ParsedUrl,
        found_urls: &mut FoundUrls,
    ) {
        let source_url_str = source_url.get_full_url(true, false);

        // <img>/<source> image attributes, lazy-loading variants included (#109)
        let mut img_srcs: Vec<Hit> = Vec::new();
        let mut source_srcs: Vec<Hit> = Vec::new();
        // srcset values with the alt of their <img>
        let mut srcset_values: Vec<(&str, Option<Box<str>>)> = Vec::new();
        for (in_script, tag) in split_at_scripts(html).into_iter().enumerate().flat_map(|(i, part)| {
            RE_IMG_OR_SOURCE_TAG
                .captures_iter(part)
                .map(move |tag| (i % 2 == 1, tag))
        }) {
            let is_img = tag[1].eq_ignore_ascii_case("img");
            let attributes = tag.get(2).map_or("", |m| m.as_str());
            let alt = if self.config.collect_link_details && is_img {
                image_alt(attributes)
            } else {
                None
            };
            for attribute in RE_TAG_ATTRIBUTE.captures_iter(attributes) {
                let name = attribute[2].to_ascii_lowercase();
                let Some((_, value)) = image_attribute_value(&attribute, in_script) else {
                    continue;
                };
                if IMAGE_URL_ATTRIBUTES.contains(&name.as_str()) {
                    if is_img {
                        img_srcs.push(Hit::at(html, value, alt.clone()));
                    } else {
                        source_srcs.push(Hit::at(html, value, None));
                    }
                } else if IMAGE_SRCSET_ATTRIBUTES.contains(&name.as_str()) {
                    srcset_values.push((value, alt.clone()));
                }
            }
        }
        add_hits(found_urls, img_srcs, &source_url_str, UrlSource::ImgSrc);
        add_hits(found_urls, source_srcs, &source_url_str, UrlSource::SourceSrc);

        // <image href="..." of inline SVG
        add_hits(
            found_urls,
            attribute_hits(&RE_SVG_IMAGE_HREF, html, scripts),
            &source_url_str,
            UrlSource::ImgSrc,
        );

        // <input src="..."
        add_hits(
            found_urls,
            attribute_hits(&RE_INPUT_SRC, html, scripts),
            &source_url_str,
            UrlSource::InputSrc,
        );

        // <link href="...(image extensions)"
        add_hits(
            found_urls,
            attribute_hits(&RE_LINK_IMAGE, html, scripts),
            &source_url_str,
            UrlSource::LinkHref,
        );

        // url() of an image in script or other text
        let mut image_urls = capture_hits(&RE_CSS_URL_IMAGE, html);
        drop_hits_in_css(&mut image_urls, html, css);
        add_hits(found_urls, image_urls, &source_url_str, UrlSource::CssUrl);

        // srcset candidates of <img>/<source> (collected above) and imagesrcset
        for (_, value) in RE_IMAGESRCSET.matches(html, scripts) {
            srcset_values.push((value, None));
        }
        for (_, value) in unquoted_link_attributes(html, "imagesrcset") {
            srcset_values.push((value, None));
        }

        let mut srcset_hits: Vec<Hit> = Vec::new();
        for (srcset, alt) in srcset_values {
            for url in srcset_urls(srcset) {
                let url = &srcset[url];
                if !srcset_hits.iter().any(|hit| hit.url == url) {
                    srcset_hits.push(Hit::at(html, url, alt.clone()));
                }
            }
        }

        add_hits(found_urls, srcset_hits, &source_url_str, UrlSource::ImgSrcset);
    }

    /// Find audio URLs
    fn find_audio(&self, html: &str, scripts: &[Range<usize>], source_url: &ParsedUrl, found_urls: &mut FoundUrls) {
        let source_url_str = source_url.get_full_url(true, false);
        add_hits(
            found_urls,
            attribute_hits(&RE_AUDIO_SRC, html, scripts),
            &source_url_str,
            UrlSource::AudioSrc,
        );
    }

    /// Find video URLs
    fn find_video(&self, html: &str, scripts: &[Range<usize>], source_url: &ParsedUrl, found_urls: &mut FoundUrls) {
        let source_url_str = source_url.get_full_url(true, false);
        add_hits(
            found_urls,
            attribute_hits(&RE_VIDEO_SRC, html, scripts),
            &source_url_str,
            UrlSource::VideoSrc,
        );
    }

    /// Find script URLs from <script src>, <link href=".js">, .src= assignments, and NextJS chunks
    fn find_scripts(&self, html: &str, scripts: &[Range<usize>], source_url: &ParsedUrl, found_urls: &mut FoundUrls) {
        let source_url_str = source_url.get_full_url(true, false);

        // <script src="..."
        add_hits(
            found_urls,
            attribute_hits(&RE_SCRIPT_SRC, html, scripts),
            &source_url_str,
            UrlSource::ScriptSrc,
        );

        // <link href="...(json|js)"
        add_hits(
            found_urls,
            attribute_hits(&RE_LINK_JS, html, scripts),
            &source_url_str,
            UrlSource::LinkHref,
        );

        // .src = "..." (lazy loading in JS), not the first piece of a joined URL
        let mut dot_srcs = capture_hits(&RE_DOT_SRC, html);
        dot_srcs.retain(|hit| !is_joined_with_code(html, hit.offset..hit.offset + hit.url.len(), true));
        add_hits(found_urls, dot_srcs, &source_url_str, UrlSource::InlineScriptSrc);

        // NextJS chunks (built from the matched path; the offset is where the match starts)
        let mut next_js_chunks: Vec<(String, usize)> = Vec::new();
        for caps in RE_NEXTJS_CHUNKS.captures_iter(html) {
            if let Some(m) = caps.get(1) {
                let matched = m.as_str();
                let chunk_url = if matched.starts_with("//") {
                    format!("{}:{}", source_url.scheme.as_deref().unwrap_or("https"), matched)
                } else if matched.starts_with("http://") || matched.starts_with("https://") {
                    matched.to_string()
                } else if matched.contains("/_next/") {
                    let mut url = matched.to_string();
                    if source_url.host.is_some() && source_url.host != self.config.initial_url.host {
                        url = format!("{}{}", source_url.get_full_homepage_url(), url);
                    }
                    url
                } else {
                    format!("{}/_next/{}", source_url.get_full_homepage_url(), matched)
                };
                next_js_chunks.push((chunk_url, m.start()));
            }
        }
        for (chunk_url, offset) in &next_js_chunks {
            found_urls.add_url_with_details(chunk_url, *offset, None, &source_url_str, UrlSource::InlineScriptSrc);
        }
    }

    /// Find stylesheet URLs from <link> tags with rel="stylesheet"
    fn find_stylesheets(
        &self,
        html: &str,
        scripts: &[Range<usize>],
        source_url: &ParsedUrl,
        found_urls: &mut FoundUrls,
    ) {
        let source_url_str = source_url.get_full_url(true, false);

        let mut stylesheet_urls: Vec<Hit> = Vec::new();
        for (tag, href) in RE_LINK_STYLESHEET.matches(html, scripts) {
            // Only include if no rel= attribute or rel="stylesheet"
            let full_lower = html[tag].to_lowercase();
            if !RE_REL_ATTR.is_match(&full_lower) || full_lower.contains("stylesheet") {
                stylesheet_urls.push(Hit::at(html, href, None));
            }
        }
        for (attributes, href) in unquoted_link_attributes(html, "href") {
            // The same rule, without the URL itself: /stylesheet-guide is no stylesheet
            let href_start = href.as_ptr() as usize - attributes.as_ptr() as usize;
            let others = format!(
                "{} {}",
                &attributes[..href_start],
                &attributes[href_start + href.len()..]
            )
            .to_lowercase();
            if !RE_REL_ATTR.is_match(&others) || others.contains("stylesheet") {
                stylesheet_urls.push(Hit::at(html, href, None));
            }
        }

        add_hits(found_urls, stylesheet_urls, &source_url_str, UrlSource::LinkHref);
    }

    /// Remove all unwanted code from HTML with respect to --disable-* options
    fn remove_unwanted_code_from_html(&self, html: &str) -> String {
        let mut result = html.to_string();

        if !self.config.scripts_enabled {
            result = utils::strip_javascript(&result);
        }
        if !self.config.styles_enabled {
            result = utils::strip_styles(&result);
        }
        if !self.config.fonts_enabled {
            result = utils::strip_fonts(&result);
        }
        if !self.config.images_enabled && result.to_lowercase().contains("<img") {
            result = utils::strip_images(&result, None);
            result = self.set_custom_css_for_tile_images(&result);
            result = utils::add_class_to_html_images(&result, "siteone-crawler-bg");
        }

        result
    }

    /// Add custom CSS for placeholder tile images
    fn set_custom_css_for_tile_images(&self, html: &str) -> String {
        let background_base64 = "iVBORw0KGgoAAAANSUhEUgAAAEAAAAAkCAMAAAAO0sygAAAAAXNSR0IB2cksfwAAAAlwSFlzAAALEwAACxMBAJqcGAAAAMlQTFRFFxcXwMDA////1NTU5+fnpaWl0tLSIyMj5ubmlJSUxcXF29vbz8/P9PT01tbWxMTE8fHxaWlp39/f9fX1yMjI3NzciYmJeXl5Gxsb2dnZNTU18/PzXFxc5eXlJycnysrKZGRk6enp3d3dW1tbsrKyWFhYIiIi19fXvLy8w8PDuLi47e3tzMzM0dHRx8fH09PTHR0dzs7OLy8vwcHB0NDQSEhIqamp4uLiHh4eOzs74ODg3t7ewsLCISEhJCQkaGhoy8vLzc3N2NjYEPdgjAAAAaRJREFUeJzdlWlTgzAQhiGlWlsCCHog9vAWpalavK3X//9RJptACoEwTp1x9MPOht19k+VJCIZhIvNXzVh1DmPVHowfe5cOsrpr5dh6D1kb/VJs0LWQ3cAAO7gyp0tjXinGavBmPQOf5gaVvgIaC5eet5jeceoZbNPcjhjvcu9GGHl7sjYGfbXP3HyaG/Dx/pD7UYDwOFT0ThuDSYwOahgcCn0rgyNWZykMQNtpYXBM9+wkhtreKZ8zZ8D52RoGEeT6E9EntTPmzxP5/mEIXscAX8SF/hL6TSEHc6VTRGbNDMyrYaElRPRxncr1bVpzEzczyHugNjeIGHO9ydbNMjomGgbUUq5PlDMzp3p5FpoYmLei77sERUJ//yBy0wy8lkFf8s/XV/rVMXjk9VahnYF/KvWrY/AMuZdFrvdQCHtPSnVt52BOfa/YP6LcBzoGfj73K1s/q70PtAzYt/DGx8P3Dx6r3Ad6Br6ce2GLmLwPknGAgigAPfNBFDffB6WzKRiMvGJfK/urMlgyycBV9FjDoLAlBl5V/9nwPXzb/tO/8e8y+AJh0S3ETlwQiAAAAABJRU5ErkJggg==";

        RE_CLOSE_HEAD
            .replace(
                html,
                &format!(
                    "<style>\n\
                .siteone-crawler-bg {{\n\
                    background-image: url(\"data:image/png;base64,{}\");\n\
                    background-repeat: repeat;\n\
                    opacity: 0.15;\n\
                }}\n\
            </style></head>",
                    background_base64
                ),
            )
            .to_string()
    }

    /// Set JS variable _SiteOneUrlDepth with number of levels before </head>
    fn set_js_variable_with_url_depth(&self, html: &str, url: &ParsedUrl) -> String {
        let base_path = if url.path.is_empty() { "/" } else { url.path.as_str() };

        // /docs/ is stored as docs/index.html, so every '/' after the leading one is a directory level
        let trimmed = base_path.trim_start_matches('/');
        let mut depth = trimmed.matches('/').count();

        // --offline-export-preserve-url-structure stores /docs/guide as docs/guide/index.html (#55)
        if self.config.offline_export_preserve_url_structure && OfflineUrlConverter::is_stored_as_directory_index(url) {
            depth += 1;
        }

        RE_CLOSE_HEAD
            .replace(
                html,
                &format!(
                    "<script>var {} = {};</script></head>",
                    JS_VARIABLE_NAME_URL_DEPTH, depth
                ),
            )
            .to_string()
    }

    /// Set JS function to remove all anchor listeners before </body>
    fn set_js_function_to_remove_all_anchor_listeners(&self, html: &str) -> String {
        RE_CLOSE_BODY
            .replace(
                html,
                concat!(
                    "<script>\n",
                    "function _SiteOneRemoveAllAnchorListeners(){\n",
                    "    var anchors=document.getElementsByTagName('a');\n",
                    "    for(var i=0;i<anchors.length;i++){\n",
                    "        var anchor=anchors[i];\n",
                    "        var newAnchor=anchor.cloneNode(true);\n",
                    "        anchor.parentNode.replaceChild(newAnchor,anchor);\n",
                    "    }\n",
                    "}\n",
                    "setTimeout(_SiteOneRemoveAllAnchorListeners, 200);\n",
                    "setTimeout(_SiteOneRemoveAllAnchorListeners, 1000);\n",
                    "setTimeout(_SiteOneRemoveAllAnchorListeners, 5000);\n",
                    "</script></body>",
                ),
            )
            .to_string()
    }

    /// Remove scheme and host from full origin URLs to simplify relative paths conversion
    fn remove_schema_and_host_from_full_origin_urls(&self, url: &ParsedUrl, content: &str) -> String {
        static RE_BASE_URL_ROOT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)((https?:)?//[^/]+/?).*").unwrap());

        let full_url = url.get_full_url(true, false);
        // Extract base URL root (scheme://host/)
        let base_url_root = RE_BASE_URL_ROOT.replace(&full_url, "$1").to_string();

        let mut result = content.to_string();

        // Normalize port numbers
        result = RE_PORT_NORMALIZE.replace_all(&result, "$1").to_string();

        // Build patterns for href=, src=, url=, url( attributes
        // With --force-relative-urls every http/https and www/non-www variant of the initial origin
        // counts as the origin of a page stored under the initial host (#35)
        let escaped_root = if self.config.force_relative_urls && url.host == self.config.initial_url.host {
            let initial_host = self.config.initial_url.host.as_deref().unwrap_or("");
            format!(
                r"(?:https?:)?//(?:www\.)?{}/",
                regex::escape(initial_host.strip_prefix("www.").unwrap_or(initial_host))
            )
        } else {
            regex::escape(&base_url_root)
        };
        let attr_patterns = [
            format!(r#"(?i)(href=(["'])){esc}([^"']*)(["'])"#, esc = escaped_root),
            format!(r#"(?i)(src=(["'])){esc}([^"']*)(["'])"#, esc = escaped_root),
            format!(r#"(?i)(url=(["'])){esc}([^"']*)(["'])"#, esc = escaped_root),
            format!(r#"(?i)(url\((["']?)){esc}([^"')]*)(["']\)|\))"#, esc = escaped_root),
        ];

        for pattern in &attr_patterns {
            if let Ok(re) = Regex::new(pattern) {
                let compiled_ignore = &self.config.compiled_ignore_regex;
                result = re
                    .replace_all(&result, |caps: &regex::Captures| {
                        let full_match = caps.get(0).map_or("", |m| m.as_str());

                        // Check against pre-compiled ignore patterns
                        for ire in compiled_ignore {
                            if ire.is_match(full_match) {
                                return full_match.to_string();
                            }
                        }

                        let attr_start = caps.get(1).map_or("", |m| m.as_str());
                        let path = caps.get(3).map_or("", |m| m.as_str());
                        let attr_end = caps.get(4).map_or("", |m| m.as_str());

                        format!("{}/{}{}", attr_start, path, attr_end)
                    })
                    .to_string();
            }
        }

        result
    }

    /// Offline (relative) form of one URL found in `attribute` of the page at `parsed_base_url`.
    fn convert_url(&self, parsed_base_url: &ParsedUrl, url: &str, attribute: Option<&str>) -> String {
        convert_url_to_relative(parsed_base_url, url, attribute, &self.config)
    }

    /// Offline form of one attribute value: a single URL, or a candidate list for `srcset` and
    /// `imagesrcset`. `None` when the value stays as it is (empty, fragment, non-HTTP scheme,
    /// `--ignore-regex` match). `attribute` is also the src/srcset hint of the conversion.
    fn convert_attribute_value(&self, attribute: &str, value_raw: &str, parsed_base_url: &ParsedUrl) -> Option<String> {
        // The URL a browser reads from the attribute (an Astro image query written with &#38;,
        // a WordPress one with &#038;)
        let value_decoded = decode_attribute_value(value_raw);
        // ASCII whitespace around the URL is not part of it, however it is written (` /x`, `&#32;/x`)
        let value = value_decoded.trim_ascii();

        // Ignore empty value, data URI, anchor, or non-http scheme
        if value.is_empty() || value.starts_with('#') || utils::has_non_http_scheme(value) {
            return None;
        }

        // Check against pre-compiled ignore regex patterns
        if self.config.compiled_ignore_regex.iter().any(|ire| ire.is_match(value)) {
            return None;
        }

        let attr_lower = attribute.to_lowercase();
        if attr_lower == "srcset" || attr_lower == "imagesrcset" {
            // The URL of each candidate is replaced where it stands; descriptors, commas and
            // whitespace stay as written
            let mut converted = String::with_capacity(value.len());
            let mut copied = 0;
            for url in srcset_urls(value) {
                converted.push_str(&value[copied..url.start]);
                converted.push_str(&self.convert_url(parsed_base_url, &value[url.clone()], Some(&attr_lower)));
                copied = url.end;
            }
            converted.push_str(&value[copied..]);
            return Some(converted);
        }

        let converted = self.convert_url(parsed_base_url, value, Some(attribute));
        // Handle component-url and renderer-url (Astro)
        if attribute == "component-url" || attribute == "renderer-url" {
            return Some(format!("./{}", converted));
        }
        Some(converted)
    }

    /// Rewrite the image attributes of `<img>` and `<source>` tags (#109): `src`, `srcset` and their
    /// lazy-loading variants, each attribute on its own and converted with a `src`/`srcset` hint.
    fn update_img_and_source_paths_to_relative(&self, html: &str, parsed_base_url: &ParsedUrl) -> String {
        let replace_tag = |tag: &regex::Captures, in_script: bool| {
            let attributes = RE_TAG_ATTRIBUTE.replace_all(&tag[2], |attribute: &regex::Captures| {
                let full_match = attribute.get(0).map_or("", |m| m.as_str());
                let name = attribute[2].to_ascii_lowercase();
                let hint = if IMAGE_URL_ATTRIBUTES.contains(&name.as_str()) {
                    "src"
                } else if IMAGE_SRCSET_ATTRIBUTES.contains(&name.as_str()) {
                    "srcset"
                } else {
                    return full_match.to_string();
                };
                let Some((quote, value)) = image_attribute_value(attribute, in_script) else {
                    return full_match.to_string();
                };
                match self.convert_attribute_value(hint, value, parsed_base_url) {
                    Some(new_value) => {
                        format!("{}{}={}{}{}", &attribute[1], &attribute[2], quote, new_value, quote)
                    }
                    None => full_match.to_string(),
                }
            });
            format!("<{}{}>", &tag[1], attributes)
        };
        split_at_scripts(html)
            .into_iter()
            .enumerate()
            .map(|(i, part)| {
                RE_IMG_OR_SOURCE_TAG.replace_all(part, |tag: &regex::Captures| replace_tag(tag, i % 2 == 1))
            })
            .collect()
    }

    /// Update all HTML paths to relative for offline version
    fn update_html_paths_to_relative(&self, html: &str, parsed_base_url: &ParsedUrl) -> String {
        // `[start, attribute, assignment, quote, value, end]` of a match
        let replace = |full_match: &str, [start, attribute_raw, assignment_char, quote, value_raw, end]: [&str; 6]| {
            let attribute = attribute_raw.trim_matches(|c: char| c == ' ' || c == '\\' || c == '"' || c == '\'');

            // When modifying x.src (JS) and there is no quote, do not convert
            if start == "." && quote.is_empty() {
                return full_match.to_string();
            }

            // <img>/<source> tags were already rewritten attribute by attribute
            if RE_IMG_OR_SOURCE_TAG_START.is_match(start) {
                return full_match.to_string();
            }

            // An unquoted value ends at whitespace: what follows it are other attributes, which stay as
            // written. (The unquoted URL of a <meta> stands in its quoted `content`.)
            if quote.is_empty()
                && !attribute.eq_ignore_ascii_case("url")
                && let Some(url_end) = value_raw.find(|c: char| c.is_ascii_whitespace())
            {
                let url_start = value_raw.as_ptr() as usize - full_match.as_ptr() as usize;
                return match self.convert_attribute_value(attribute, &value_raw[..url_end], parsed_base_url) {
                    Some(new_value) => format!(
                        "{}{}{}",
                        &full_match[..url_start],
                        new_value,
                        &full_match[url_start + url_end..]
                    ),
                    None => full_match.to_string(),
                };
            }

            match self.convert_attribute_value(attribute, value_raw, parsed_base_url) {
                Some(new_value) => format!(
                    "{}{}{}{}{}{}{}",
                    start, attribute_raw, assignment_char, quote, new_value, quote, end
                ),
                None => full_match.to_string(),
            }
        };
        fn group<'a>(caps: &regex::Captures<'a>, i: usize) -> &'a str {
            caps.get(i).map_or("", |m| m.as_str())
        }
        let replace_callback =
            |caps: &regex::Captures| -> String { replace(&caps[0], [1, 2, 3, 4, 5, 6].map(|i| group(caps, i))) };
        // In the text of a script a value that is joined with code stays as written
        let replace_in_script = |caps: &regex::Captures| -> String {
            let match_start = caps.get(0).map_or(0, |m| m.start());
            let is_joined = caps.get(5).is_some_and(|value| {
                let value = value.start() - match_start..value.end() - match_start;
                is_joined_with_code(&caps[0], value, group(caps, 1) == ".")
            });
            if is_joined {
                caps[0].to_string()
            } else {
                replace_callback(caps)
            }
        };
        // Outside the scripts a quoted value that holds the other kind of quote is read to its
        // own closing quote (groups 4 or 5); every other value as `RE_HREF_SRC` reads it
        let replace_in_markup = |caps: &regex::Captures| -> String {
            let (quote, value) = match (caps.get(4), caps.get(5)) {
                (Some(double_quoted), _) => ("\"", double_quoted.as_str()),
                (None, Some(single_quoted)) => ("'", single_quoted.as_str()),
                (None, None) => (group(caps, 6), group(caps, 7)),
            };
            let (start, attribute, assignment, end) = (group(caps, 1), group(caps, 2), group(caps, 3), group(caps, 8));
            replace(&caps[0], [start, attribute, assignment, quote, value, end])
        };
        let replace_outside_scripts = |html: &str, in_markup: &Regex, in_script: &Regex| -> String {
            split_at_scripts(html)
                .into_iter()
                .enumerate()
                .map(|(i, part)| match i % 2 {
                    0 => in_markup.replace_all(part, replace_in_markup),
                    _ => in_script.replace_all(part, replace_in_script),
                })
                .collect()
        };

        let mut result = self.update_img_and_source_paths_to_relative(html, parsed_base_url);
        result = replace_outside_scripts(&result, &RE_HREF_SRC_IN_MARKUP, &RE_HREF_SRC);
        result = replace_outside_scripts(&result, &RE_SRCSET_ATTR_IN_MARKUP, &RE_SRCSET_ATTR);
        result = RE_META_URL.replace_all(&result, replace_callback).to_string();
        result = RE_ESCAPED_HREF_SRC.replace_all(&result, replace_callback).to_string();
        result
    }

    /// Remove `integrity` from the `<link>` and `<script>` tags that lead to a local file: the export
    /// changes the files it stores, so the checksum no longer matches and the browser refuses to load
    /// them. With `remove_cross_origins` also `crossorigin`, except where `needs_crossorigin`. Runs after
    /// the URL rewriting.
    fn remove_integrity_and_crossorigin(&self, html: &str, remove_cross_origins: bool) -> String {
        let replace_tag = |tag: &regex::Captures, in_script: bool| {
            let is_local = link_or_script_url(tag, in_script)
                .is_some_and(|url| !RE_EXTERNAL_URL.is_match(&url) && !utils::has_non_http_scheme(&url));
            let remove_crossorigin = remove_cross_origins && !needs_crossorigin(tag, in_script);
            let attributes = RE_TAG_ATTRIBUTE.replace_all(&tag[2], |attribute: &regex::Captures| {
                let name = &attribute[2];
                if in_script && is_joined_in_script(attribute) {
                    return attribute[0].to_string();
                }
                if (is_local && name.eq_ignore_ascii_case("integrity"))
                    || (remove_crossorigin && name.eq_ignore_ascii_case("crossorigin"))
                {
                    String::new()
                } else {
                    attribute[0].to_string()
                }
            });
            format!("<{}{}>", &tag[1], attributes)
        };
        split_at_scripts(html)
            .into_iter()
            .enumerate()
            .map(|(i, part)| {
                RE_LINK_OR_SCRIPT_TAG.replace_all(part, |tag: &regex::Captures| replace_tag(tag, i % 2 == 1))
            })
            .collect()
    }

    /// Apply specific HTML changes for offline version
    #[allow(clippy::too_many_arguments)]
    fn apply_specific_html_changes(
        &self,
        html: &mut String,
        parsed_base_url: &ParsedUrl,
        remove_external_js: bool,
        remove_cross_origins: bool,
        remove_analytics: bool,
        remove_socnets: bool,
        remove_cookies_related: bool,
    ) {
        if html.trim().is_empty() {
            return;
        }

        let base_host = parsed_base_url.host.as_deref().unwrap_or("");

        // Remove external JS
        if remove_external_js {
            let base_host_owned = base_host.to_string();
            *html = RE_EXTERNAL_SCRIPT
                .replace_all(html, |caps: &regex::Captures| {
                    let full_match = caps.get(0).map_or("", |m| m.as_str());
                    let src = caps.get(1).map_or("", |m| m.as_str());

                    if RE_EXTERNAL_URL.is_match(src) {
                        // Parse host from the src URL
                        let parsed_src = if src.starts_with("//") {
                            format!("https:{}", src)
                        } else {
                            src.to_string()
                        };
                        if let Ok(parsed) = url::Url::parse(&parsed_src)
                            && parsed.host_str().unwrap_or("") != base_host_owned
                        {
                            return String::new();
                        }
                    }
                    full_match.to_string()
                })
                .to_string();
        }

        *html = self.remove_integrity_and_crossorigin(html, remove_cross_origins);

        // Remove analytics and social network scripts
        if remove_analytics || remove_socnets || remove_cookies_related {
            let mut patterns: Vec<&str> = Vec::new();

            if remove_analytics {
                patterns.extend_from_slice(&[
                    "googletagmanager.com",
                    "google-analytics.com",
                    "ga.js",
                    "gtag.js",
                    "gtag(",
                    "analytics.",
                    "connect.facebook.net",
                    "fbq(",
                ]);
            }

            if remove_socnets {
                patterns.extend_from_slice(&[
                    "connect.facebook.net",
                    "connect.facebook.com",
                    "twitter.com",
                    ".x.com",
                    "linkedin.com",
                    "instagram.com",
                    "pinterest.com",
                    "tumblr.com",
                    "plus.google.com",
                    "curator.io",
                ]);
            }

            if remove_cookies_related {
                patterns.extend_from_slice(&["cookies", "cookiebot"]);
            }

            // Deduplicate
            patterns.sort();
            patterns.dedup();

            *html = RE_SCRIPT_BLOCK
                .replace_all(html, |caps: &regex::Captures| {
                    let full_match = caps.get(0).map_or("", |m| m.as_str());
                    let full_lower = full_match.to_lowercase();

                    for keyword in &patterns {
                        if full_lower.contains(&keyword.to_lowercase()) {
                            return String::new();
                        }
                    }

                    full_match.to_string()
                })
                .to_string();

            // Remove social network iframes
            if remove_socnets {
                *html = RE_SOCNET_IFRAME.replace_all(html, "").to_string();
            }
        }
    }

    /// Check if anchor listener removal is forced (e.g., for NextJS sites)
    fn is_forced_to_remove_anchor_listeners(&self, html: &str) -> bool {
        html.contains("_next/")
    }
}

impl ContentProcessor for HtmlProcessor {
    fn find_urls(&self, content: &str, source_url: &ParsedUrl) -> Option<FoundUrls> {
        let mut found_urls = FoundUrls::new();

        // When --ignore-html-comments is set, strip `<!-- ... -->` regions before URL
        // extraction so commented links are not crawled or reported as broken.
        // This only affects extraction here — the stored/exported content is untouched.
        // `removed` maps offsets in the stripped content back to the content as received.
        let stripped;
        let mut removed: Vec<(usize, usize)> = Vec::new();
        let content: &str = if self.config.ignore_html_comments && content.contains("<!--") {
            stripped = strip_html_comments(content, &mut removed);
            stripped.as_str()
        } else {
            content
        };

        // Markup in the text of a script is built from strings and is read differently
        let scripts = script_texts(content);
        let scripts = scripts.as_slice();

        if !self.config.single_page {
            self.find_href_urls(content, scripts, source_url, &mut found_urls);
        }
        // A frame is part of its page, like an image: it is also found with --single-page
        add_hits(
            &mut found_urls,
            attribute_hits(&RE_IFRAME_SRC, content, scripts),
            &source_url.get_full_url(true, false),
            UrlSource::IframeSrc,
        );

        // The CSS of the page is read by the CssProcessor, which knows CSS: the `url()` patterns
        // here are for script and other text.
        let css = PageCss::new();

        if self.config.fonts_enabled {
            self.find_fonts(content, scripts, &css, source_url, &mut found_urls);
        }

        if self.config.images_enabled {
            self.find_images(content, scripts, &css, source_url, &mut found_urls);
        }

        if self.config.files_enabled {
            self.find_audio(content, scripts, source_url, &mut found_urls);
            self.find_video(content, scripts, source_url, &mut found_urls);
        }

        if self.config.scripts_enabled {
            self.find_scripts(content, scripts, source_url, &mut found_urls);
        }

        if self.config.styles_enabled {
            self.find_stylesheets(content, scripts, source_url, &mut found_urls);
        }

        if !removed.is_empty() {
            found_urls.map_offsets(|offset| {
                let comments_before = removed.partition_point(|(position, _)| *position <= offset);
                offset + comments_before.checked_sub(1).map_or(0, |i| removed[i].1)
            });
        }

        if found_urls.get_count() > 0 {
            Some(found_urls)
        } else {
            None
        }
    }

    fn apply_content_changes_before_url_parsing(
        &self,
        _content: &mut String,
        _content_type: ContentTypeId,
        _url: &ParsedUrl,
    ) {
        // No changes needed before URL parsing in HtmlProcessor
    }

    fn apply_content_changes_for_offline_version(
        &self,
        content: &mut String,
        content_type: ContentTypeId,
        url: &ParsedUrl,
        remove_unwanted_code: bool,
    ) {
        // The crawler fetches a redirect target as it is, without the --force-relative-urls
        // normalization, so a redirect record leads to where that target is stored (#35)
        if content_type == ContentTypeId::Redirect && self.config.force_relative_urls {
            let mut config = self.config.clone();
            config.force_relative_urls = false;
            HtmlProcessor::new(config).apply_content_changes_for_offline_version(
                content,
                content_type,
                url,
                remove_unwanted_code,
            );
            return;
        }

        if !self.config.offline_export_no_url_rewriting {
            // Remove schema and host from full origin URLs
            *content = self.remove_schema_and_host_from_full_origin_urls(url, content);
        }

        // Remove unwanted code from HTML
        *content = self.remove_unwanted_code_from_html(content);

        if !self.config.offline_export_no_url_rewriting {
            // Update all paths to relative
            *content = self.update_html_paths_to_relative(content, url);
        }

        // Meta redirects (e.g., in Astro projects) whose URL RE_META_URL has not converted above (e.g. a
        // single-quoted content); converting it twice would add another ../ (#55)
        if let Some(caps) = RE_META_REFRESH.captures(content)
            && !RE_META_URL.is_match(&caps[0])
        {
            let full_match = caps.get(0).map_or("", |m| m.as_str());
            let prefix = caps.get(1).map_or("", |m| m.as_str());
            let meta_url = caps.get(2).map_or("", |m| m.as_str());
            let suffix = caps.get(3).map_or("", |m| m.as_str());

            let relative = self.convert_url(url, meta_url, None);
            *content = content.replace(full_match, &format!("{}{}{}", prefix, relative, suffix));
        }

        // Apply specific HTML changes
        self.apply_specific_html_changes(
            content,
            url,
            self.config.disable_javascript,
            remove_unwanted_code,
            remove_unwanted_code,
            remove_unwanted_code,
            remove_unwanted_code,
        );

        // Set JS variable and remove anchor listeners
        if self.config.scripts_enabled {
            if !self.config.offline_export_preserve_urls && !self.config.offline_export_no_url_rewriting {
                *content = self.set_js_variable_with_url_depth(content, url);
            }
            if self.config.remove_all_anchor_listeners || self.is_forced_to_remove_anchor_listeners(content) {
                *content = self.set_js_function_to_remove_all_anchor_listeners(content);
            }
        }
    }

    fn set_stored_url(&mut self, stored_url: StoredUrlFn) {
        self.config.stored_url = Some(stored_url);
    }

    fn is_content_type_relevant(&self, content_type: ContentTypeId) -> bool {
        is_relevant(content_type, &self.relevant_content_types)
    }

    fn get_name(&self) -> &str {
        "HtmlProcessor"
    }

    fn set_debug_mode(&mut self, debug_mode: bool) {
        self.debug_mode = debug_mode;
    }
}

/// One URL found in the HTML: its text (a slice of the HTML), the byte offset where it starts
/// and its link text (with `--link-details`).
struct Hit<'a> {
    url: &'a str,
    offset: usize,
    text: Option<Box<str>>,
}

impl<'a> Hit<'a> {
    fn new(m: regex::Match<'a>, text: Option<Box<str>>) -> Self {
        Hit {
            url: m.as_str(),
            offset: m.start(),
            text,
        }
    }

    /// `url` is a slice of `html` (possibly found in a part of it): its offset is where it lies.
    fn at(html: &str, url: &'a str, text: Option<Box<str>>) -> Self {
        Hit {
            url,
            offset: (url.as_ptr() as usize).saturating_sub(html.as_ptr() as usize),
            text,
        }
    }
}

/// The URL in group 1 (or 2) of every match of `re`.
fn capture_hits<'a>(re: &Regex, html: &'a str) -> Vec<Hit<'a>> {
    re.captures_iter(html)
        .filter_map(|caps| caps.get(1).or_else(|| caps.get(2)).map(|m| Hit::new(m, None)))
        .collect()
}

/// The value of every match of `pattern` in `html` (`scripts`: `script_texts` of `html`).
fn attribute_hits<'a>(pattern: &AttributePattern, html: &'a str, scripts: &[Range<usize>]) -> Vec<Hit<'a>> {
    (pattern.matches(html, scripts).into_iter())
        .map(|(_, value)| Hit::at(html, value, None))
        .collect()
}

/// Where the text of each `<script>` block of `html` is, in order.
fn script_texts(html: &str) -> Vec<Range<usize>> {
    RE_SCRIPT_BLOCK
        .captures_iter(html)
        .filter_map(|script| script.get(1).map(|text| text.range()))
        .collect()
}

/// Where the URL of each candidate of a `srcset` value is, read as the browser reads the value:
/// whitespace and commas separate candidates, a URL is a run of characters without whitespace,
/// less the commas at its end, and what follows it up to the next comma outside parentheses is
/// its descriptor. So `a.png 1x,b.png 2x` and one candidate per line are two candidates, and a
/// comma inside a URL (`/w_300,h_200/a.jpg 1x`) is part of the URL.
fn srcset_urls(srcset: &str) -> Vec<Range<usize>> {
    let bytes = srcset.as_bytes();
    let mut urls = Vec::new();
    let mut at = 0;
    loop {
        while at < bytes.len() && (bytes[at].is_ascii_whitespace() || bytes[at] == b',') {
            at += 1;
        }
        if at == bytes.len() {
            return urls;
        }
        let start = at;
        while at < bytes.len() && !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let url = srcset[start..at].trim_end_matches(',');
        urls.push(start..start + url.len());
        // A comma at the end of the URL ends the candidate; otherwise its descriptor follows
        if url.len() == at - start {
            let mut parentheses = 0usize;
            while at < bytes.len() && (bytes[at] != b',' || parentheses > 0) {
                match bytes[at] {
                    b'(' => parentheses += 1,
                    b')' => parentheses = parentheses.saturating_sub(1),
                    _ => {}
                }
                at += 1;
            }
        }
    }
}

/// The CSS of a page, looked for when it is first needed: most pages have no `url()` hit.
type PageCss = std::cell::OnceCell<Vec<InlineCss>>;

/// Drops the hits that lie in the CSS of the page `html`.
fn drop_hits_in_css(hits: &mut Vec<Hit>, html: &str, css: &PageCss) {
    if !hits.is_empty() {
        let css = css.get_or_init(|| inline_css(html));
        hits.retain(|hit| !is_inline_css(css, hit.offset));
    }
}

fn add_hits(found_urls: &mut FoundUrls, hits: Vec<Hit>, source_url: &str, source: UrlSource) {
    for hit in hits {
        found_urls.add_url_with_details(hit.url, hit.offset, hit.text, source_url, source);
    }
}

/// `content` without its `<!-- ... -->` comments, as `RE_HTML_COMMENT.replace_all(content, "")`.
/// `removed` gets, per comment, its position in the result and the bytes removed up to it.
fn strip_html_comments(content: &str, removed: &mut Vec<(usize, usize)>) -> String {
    let mut stripped = String::with_capacity(content.len());
    let mut last = 0;
    let mut removed_bytes = 0;
    for comment in RE_HTML_COMMENT.find_iter(content) {
        stripped.push_str(&content[last..comment.start()]);
        removed_bytes += comment.len();
        removed.push((stripped.len(), removed_bytes));
        last = comment.end();
    }
    stripped.push_str(&content[last..]);
    stripped
}

/// Link text is cut to this many characters (the last one an ellipsis).
pub const MAX_LINK_TEXT_CHARS: usize = 120;

/// How far after an `<a>` start tag its text is looked for.
const ANCHOR_TEXT_WINDOW: usize = 4096;

/// Tags that separate the words around them in the text of a link; inline tags do not.
const WORD_BREAKING_TAGS: &[&str] = &[
    "br", "p", "/p", "div", "/div", "li", "/li", "td", "th", "h1", "h2", "h3", "h4", "h5", "h6",
];

/// Whether `rest` (what follows a `<`) starts with the tag `name`, case-insensitively.
fn starts_with_tag(rest: &str, name: &str) -> bool {
    let bytes = rest.as_bytes();
    bytes.len() >= name.len()
        && bytes[..name.len()].eq_ignore_ascii_case(name.as_bytes())
        && bytes
            .get(name.len())
            .is_none_or(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/')
}

/// The visible text of the `<a>` whose start tag ends at `start` in `html`: up to its `</a>` (or
/// the next `<a>`, at most `ANCHOR_TEXT_WINDOW` bytes on), tags removed, entities decoded,
/// whitespace collapsed. When it has no text, the `alt` of its first image.
fn anchor_text(html: &str, start: usize) -> Option<Box<str>> {
    let mut end = (start + ANCHOR_TEXT_WINDOW).min(html.len());
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    let mut rest = html.get(start..end)?;
    let mut text = String::new();
    let mut alt: Option<Box<str>> = None;
    while let Some(lt) = rest.find('<') {
        text.push_str(&rest[..lt]);
        let tag = &rest[lt + 1..];
        if starts_with_tag(tag, "/a") || starts_with_tag(tag, "a") {
            rest = "";
            break;
        }
        let tag_end = tag.find('>').map_or(tag.len(), |gt| gt + 1);
        if alt.is_none() && starts_with_tag(tag, "img") {
            alt = image_alt(&tag[3..tag_end]);
        }
        if WORD_BREAKING_TAGS.iter().any(|name| starts_with_tag(tag, name)) {
            text.push(' ');
        }
        rest = &tag[tag_end..];
    }
    text.push_str(rest);
    link_text(&html_entity_decode(&text)).or(alt)
}

/// The `alt` of an `<img>` with these attributes.
fn image_alt(attributes: &str) -> Option<Box<str>> {
    RE_TAG_ATTRIBUTE
        .captures_iter(attributes)
        .find(|attribute| attribute[2].eq_ignore_ascii_case("alt"))
        .and_then(|attribute| {
            let value = attribute.get(3).or(attribute.get(4)).or(attribute.get(5))?;
            link_text(&html_entity_decode(value.as_str()))
        })
}

/// `text` with its whitespace collapsed and trimmed, cut to `MAX_LINK_TEXT_CHARS`; `None` when empty.
fn link_text(text: &str) -> Option<Box<str>> {
    let mut collapsed = String::new();
    for word in text.split_whitespace() {
        if !collapsed.is_empty() {
            collapsed.push(' ');
        }
        collapsed.push_str(word);
        if collapsed.len() > MAX_LINK_TEXT_CHARS * 4 {
            break;
        }
    }
    if collapsed.is_empty() {
        return None;
    }
    if collapsed.chars().count() > MAX_LINK_TEXT_CHARS {
        let mut cut: String = collapsed.chars().take(MAX_LINK_TEXT_CHARS - 1).collect();
        cut.push('\u{2026}');
        return Some(cut.into_boxed_str());
    }
    Some(collapsed.into_boxed_str())
}

/// `html` cut where the content of every `<script>` block starts and ends: markup in a script is a JS
/// string, so a quoted value of an `<img>`/`<source>` read there must not run past the script (#109).
fn split_at_scripts(html: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for script in RE_SCRIPT_BLOCK.captures_iter(html) {
        if let Some(content) = script.get(1) {
            parts.push(&html[start..content.start()]);
            parts.push(content.as_str());
            start = content.end();
        }
    }
    parts.push(&html[start..]);
    parts
}

/// CSS in an HTML page, as a byte range of the page: the text of a `<style>` element, or the
/// value of a `style` attribute as written (`is_attribute`), which may hold character references.
pub(crate) struct InlineCss {
    pub range: std::ops::Range<usize>,
    pub is_attribute: bool,
}

/// The CSS of the page `html`, in order. The page is read from start to end as the browser reads
/// it, so a `<style>` or a `style` attribute that is only text is not CSS: one in a comment, in a
/// script string, in a `<textarea>` or `<title>`, or in an attribute value. Neither is a `<style>`
/// with a `type` other than `text/css`. Nor is anything inside a `<template>`, whose content is
/// not part of the page, unless it is a declarative shadow root (`shadowrootmode`). Of the
/// `style` attributes only those that can hold a `url()` are returned (`style_attribute_value`).
///
/// In a `<style>` inside inline `<svg>` or `<math>` the browser decodes character references,
/// outside a CDATA section. This code does not, so such a `<style>` whose text holds an `&` and
/// no CDATA section is not returned: it is read like script and other text, where `&amp;` and
/// `&#38;` are `&`. Known limits: a `url()` without an image, font or CSS extension in it is not
/// requested, and a `<style>` inside `<foreignObject>` counts as one in SVG here, although it is
/// an HTML `<style>` for the browser. A `<style>` with a CDATA section is read as written as a
/// whole, also a reference outside the section.
pub(crate) fn inline_css(html: &str) -> Vec<InlineCss> {
    let mut css = Vec::new();
    let mut position = 0;
    // How many `<svg>`/`<math>` and how many inert `<template>` elements are open
    let mut foreign = 0usize;
    let mut templates = 0usize;
    while let Some(tag) = RE_COMMENT_OR_START_TAG.captures_at(html, position) {
        position = tag.get(0).map_or(html.len(), |m| m.end());
        let Some(name) = tag.get(1) else {
            if let Some(end_tag) = tag.get(3) {
                let open = if end_tag.as_str().eq_ignore_ascii_case("template") {
                    &mut templates
                } else {
                    &mut foreign
                };
                *open = open.saturating_sub(1);
                continue;
            }
            // A comment runs to its `-->`, which may share the dashes of `<!--` (`<!-->`)
            let dashes = position - 2;
            position = html[dashes..].find("-->").map_or(html.len(), |end| dashes + end + 3);
            continue;
        };
        let name = name.as_str();
        let attributes = tag.get(2).map_or(position..position, |m| m.range());
        if templates == 0
            && let Some(value) = style_attribute_value(&html[attributes.clone()])
        {
            css.push(InlineCss {
                range: attributes.start + value.start..attributes.start + value.end,
                is_attribute: true,
            });
        }
        let attributes = &html[attributes];
        if name.eq_ignore_ascii_case("svg") || name.eq_ignore_ascii_case("math") {
            // `<svg/>` is an element without content
            foreign += usize::from(!is_self_closing(attributes));
        } else if name.eq_ignore_ascii_case("template") && (templates > 0 || !has_shadowrootmode(attributes)) {
            templates += 1;
        }
        let Some(name) = RAW_TEXT_ELEMENTS.iter().find(|raw| name.eq_ignore_ascii_case(raw)) else {
            continue;
        };
        // In inline SVG and MathML `<style/>` is an element without content; in HTML the slash
        // means nothing and the text follows
        if foreign > 0 && is_self_closing(attributes) {
            continue;
        }
        // The text of such an element runs to its end tag, whatever it holds
        let end = if *name == "script" {
            script_text_end(html, position)
        } else {
            html[position..]
                .match_indices("</")
                .map(|(at, _)| position + at)
                .find(|at| starts_with_tag(&html[at + 2..], name))
                .unwrap_or(html.len())
        };
        let text = &html[position..end];
        let is_read_as_written = foreign == 0 || !text.contains('&') || text.contains("<![CDATA[");
        if *name == "style" && templates == 0 && is_css_type(attributes) && is_read_as_written {
            css.push(InlineCss {
                range: position..end,
                is_attribute: false,
            });
        }
        position = end;
    }
    css
}

/// Where the text of a `<script>` that starts at `start` ends: at the `</script` that ends the
/// element for the HTML tokenizer. After `<!--`, a `<script` and the `</script` that follows it
/// are text (`document.write('<script src="x"></script>')` in a script hidden from old browsers);
/// `-->` ends that. Without an end tag the text runs to the end of the page.
fn script_text_end(html: &str, start: usize) -> usize {
    #[derive(PartialEq)]
    enum Text {
        Script,
        Escaped,
        DoubleEscaped,
    }
    let mut text = Text::Script;
    let mut at = start;
    while let Some(tag) = html[at..].find('<').map(|found| at + found) {
        if text != Text::Script && html[at..tag].contains("-->") {
            text = Text::Script;
        }
        let rest = &html[tag + 1..];
        if text == Text::Script && rest.starts_with("!--") {
            text = Text::Escaped;
            // Its `-->` may share the dashes of `<!--` (`<!-->`)
            at = tag + 2;
            continue;
        }
        if rest
            .strip_prefix('/')
            .is_some_and(|rest| starts_with_tag(rest, "script"))
        {
            if text != Text::DoubleEscaped {
                return tag;
            }
            text = Text::Escaped;
        } else if text == Text::Escaped && starts_with_tag(rest, "script") {
            text = Text::DoubleEscaped;
        }
        at = tag + 1;
    }
    html.len()
}

/// Whether these attributes of a start tag end with the slash of `<x/>`, which is not the end of
/// an unquoted value (`<x a=b/>`).
fn is_self_closing(attributes: &str) -> bool {
    attributes.ends_with('/')
        && RE_TAG_ATTRIBUTE
            .captures_iter(attributes)
            .last()
            .and_then(|attribute| attribute.get(5))
            .is_none_or(|unquoted| unquoted.end() < attributes.len())
}

/// Whether a `<template>` with these attributes is a declarative shadow root, whose content the
/// browser attaches to the page.
fn has_shadowrootmode(attributes: &str) -> bool {
    RE_TAG_ATTRIBUTE
        .captures_iter(attributes)
        .any(|attribute| attribute[2].eq_ignore_ascii_case("shadowrootmode"))
}

/// Where the value of the `style` attribute is in these attributes of a start tag, when it can
/// hold a `url()`: it has a `(` and `may_hold_url`, which `rgb(…)` or `calc(…)` alone has not. The
/// first `style` attribute counts: the HTML parser drops a repeated attribute.
fn style_attribute_value(attributes: &str) -> Option<std::ops::Range<usize>> {
    // Most tags have no style attribute: they are not read attribute by attribute
    if !attributes
        .as_bytes()
        .windows(5)
        .any(|name| name.eq_ignore_ascii_case(b"style"))
    {
        return None;
    }
    let attribute = RE_TAG_ATTRIBUTE
        .captures_iter(attributes)
        .find(|attribute| attribute[2].eq_ignore_ascii_case("style"))?;
    let value = attribute.get(3).or(attribute.get(4)).or(attribute.get(5))?;
    (value.as_str().contains('(') && may_hold_url(value.as_str())).then(|| value.range())
}

/// Whether `text` (a page, or the value of a `style` attribute as written) can hold a `url()`.
pub(crate) fn may_hold_url(text: &str) -> bool {
    RE_MAY_HOLD_URL.is_match(text)
}

/// Whether a `<style>` with these attributes holds CSS for a browser: it has no `type`, an empty
/// one or `text/css`.
fn is_css_type(attributes: &str) -> bool {
    RE_TAG_ATTRIBUTE
        .captures_iter(attributes)
        .find(|attribute| attribute[2].eq_ignore_ascii_case("type"))
        .is_none_or(|attribute| {
            let value = attribute.get(3).or(attribute.get(4)).or(attribute.get(5));
            value.is_none_or(|value| value.is_empty() || value.as_str().eq_ignore_ascii_case("text/css"))
        })
}

/// Whether the byte at `offset` of the page lies in its CSS (`css` as returned by `inline_css`).
pub(crate) fn is_inline_css(css: &[InlineCss], offset: usize) -> bool {
    let next = css.partition_point(|part| part.range.end <= offset);
    css.get(next).is_some_and(|part| part.range.start <= offset)
}

/// Quote and value of an image attribute captured by `RE_TAG_ATTRIBUTE`, when the value can be a URL
/// (or srcset). Not when it is empty or starts with `\` (markup escaped in a JS string,
/// `src=\"…\"`), and in the text of a script (`in_script`) not when it holds a quote: that is
/// markup built by concatenation (`'<img src="' + src + '">'`). Outside a script a quote in the
/// value is part of the URL (`src="/img/it's.png"`).
fn image_attribute_value<'a>(attribute: &regex::Captures<'a>, in_script: bool) -> Option<(&'static str, &'a str)> {
    let (quote, value) = match (attribute.get(3), attribute.get(4), attribute.get(5)) {
        (Some(double_quoted), _, _) => ("\"", double_quoted.as_str()),
        (None, Some(single_quoted), _) => ("'", single_quoted.as_str()),
        (None, None, Some(unquoted)) => ("", unquoted.as_str()),
        (None, None, None) => return None,
    };
    if value.trim().is_empty() || (in_script && value.contains(['"', '\''])) || value.starts_with('\\') {
        return None;
    }
    Some((quote, value))
}

/// The attributes of each `<link>` of `html` whose attribute `name` has a value without quotes, and that
/// value. Not a value with a quote in it: in a script that is a URL built from pieces
/// (`'<link href=/css/' + name + '.css>'`).
fn unquoted_link_attributes<'a>(html: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
    let mut found = Vec::new();
    for part in split_at_scripts(html) {
        for tag in RE_LINK_OR_SCRIPT_TAG.captures_iter(part) {
            let attributes = tag.get(2).map_or("", |m| m.as_str());
            if tag[1].eq_ignore_ascii_case("link")
                && let Some(attribute) = RE_TAG_ATTRIBUTE
                    .captures_iter(attributes)
                    .find(|attribute| attribute[2].eq_ignore_ascii_case(name))
                && let Some(("", value)) = image_attribute_value(&attribute, true)
            {
                found.push((attributes, value));
            }
        }
    }
    found
}

/// Whether the attribute value at `value` in `text`, the text of a script, is only a piece of a URL that
/// the script joins, or code: a quote may end a string of the script, and what follows is code.
/// - `'<a href="/p/' + id + '">'`: it opens with one kind of quote, the other kind follows
/// - `'<a href=/p/' + id + '>'`, `"<a href=\"/p\">"`: it has no quote before it, but one after it
/// - `'<a href=' + url + '>'`: it is the code between two strings
/// - `a.href = "/p/" + id` (`is_property`): the string that a property is set to goes on
fn is_joined_with_code(text: &str, value: Range<usize>, is_property: bool) -> bool {
    let after_value = &text[value.end..];
    let quote = text[..value.start].chars().next_back();
    let value = &text[value];
    match quote.filter(|c| matches!(c, '"' | '\'')) {
        None => after_value.starts_with(['"', '\'']) && !value.contains(|c: char| c.is_ascii_whitespace()),
        Some(quote) => {
            let after_quote = after_value.strip_prefix(quote);
            (after_quote.is_none() && after_value.starts_with(['"', '\'']))
                || RE_SCRIPT_CODE.is_match(value)
                || (is_property && after_quote.is_some_and(|code| code.trim_start().starts_with(['+', '.'])))
        }
    }
}

/// Whether the value of an attribute captured by `RE_TAG_ATTRIBUTE` in the text of a script is code of the
/// script or joined to it (`crossorigin=' + value + '`), not just text of the tag.
fn is_joined_in_script(attribute: &regex::Captures) -> bool {
    (3..=5).filter_map(|i| attribute.get(i)).any(|value| {
        let value = value.as_str();
        RE_SCRIPT_CODE.is_match(value) || value.replace("\\\"", "").replace("\\'", "").contains(['"', '\''])
    })
}

/// The URL of a tag matched by `RE_LINK_OR_SCRIPT_TAG`, as the browser reads it. `None` without one, or
/// when a script builds it (`image_attribute_value`).
fn link_or_script_url(tag: &regex::Captures, in_script: bool) -> Option<String> {
    let url_attribute = if tag[1].eq_ignore_ascii_case("link") {
        "href"
    } else {
        "src"
    };
    let attribute = RE_TAG_ATTRIBUTE
        .captures_iter(tag.get(2)?.as_str())
        .find(|attribute| attribute[2].eq_ignore_ascii_case(url_attribute))?;
    let (_, value) = image_attribute_value(&attribute, in_script)?;
    Some(decode_attribute_value(value).trim_ascii().to_string())
}

/// Whether a tag matched by `RE_LINK_OR_SCRIPT_TAG` leads to a remote file and has a checksum for it, which
/// the browser can only check with `crossorigin`. Without a checksum the file also loads without it,
/// and with it only from a server that allows the exported copy to read it.
fn needs_crossorigin(tag: &regex::Captures, in_script: bool) -> bool {
    let has_integrity = RE_TAG_ATTRIBUTE.captures_iter(&tag[2]).any(|attribute| {
        attribute[2].eq_ignore_ascii_case("integrity")
            && (3..=5).any(|value| attribute.get(value).is_some_and(|m| !m.as_str().trim().is_empty()))
    });
    has_integrity && link_or_script_url(tag, in_script).is_some_and(|url| RE_EXTERNAL_URL.is_match(&url))
}

/// Where the tags of `html` are that keep their `crossorigin` (`needs_crossorigin`), in order.
pub(crate) fn tags_that_need_crossorigin(html: &str) -> Vec<Range<usize>> {
    let mut tags = Vec::new();
    let mut start = 0;
    for (i, part) in split_at_scripts(html).into_iter().enumerate() {
        for tag in RE_LINK_OR_SCRIPT_TAG.captures_iter(part) {
            if needs_crossorigin(&tag, i % 2 == 1) {
                let tag = tag.get_match();
                tags.push(start + tag.start()..start + tag.end());
            }
        }
        start += part.len();
    }
    tags
}

/// Decode HTML entities in URL attribute values.
/// Single-pass implementation to avoid double-decoding (e.g. `&#38;amp;` → `&amp;`, not `&`).
fn html_entity_decode(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'&' {
            // Try to match a named or numeric entity
            if let Some((decoded, advance)) = try_decode_entity(&input[i..]) {
                result.push_str(decoded);
                i += advance;
                continue;
            }
        }
        result.push(input[i..].chars().next().unwrap());
        i += input[i..].chars().next().unwrap().len_utf8();
    }

    result
}

/// Try to decode a single HTML entity at the start of `s`. Returns (decoded, bytes_consumed).
fn try_decode_entity(s: &str) -> Option<(&'static str, usize)> {
    // Named entities
    for (entity, decoded) in [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
    ] {
        if s.starts_with(entity) {
            return Some((decoded, entity.len()));
        }
    }

    // Numeric entities (decimal and hex)
    for (entity, decoded) in [
        ("&#38;", "&"),
        ("&#x26;", "&"),
        ("&#60;", "<"),
        ("&#x3C;", "<"),
        ("&#x3c;", "<"),
        ("&#62;", ">"),
        ("&#x3E;", ">"),
        ("&#x3e;", ">"),
        ("&#34;", "\""),
        ("&#x22;", "\""),
        ("&#39;", "'"),
        ("&#x27;", "'"),
        ("&#039;", "'"),
    ] {
        if s.starts_with(entity) {
            return Some((decoded, entity.len()));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_config() -> ProcessorConfig {
        ProcessorConfig::new(ParsedUrl::parse("https://example.com/", None))
    }

    #[test]
    fn test_find_href_urls() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body><a href="/about">About</a><a href="/contact">Contact</a></body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let result = processor.find_urls(html, &source);
        assert!(result.is_some());
        let found = result.unwrap();
        assert!(found.get_count() >= 2);
    }

    #[test]
    fn test_find_images() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body><img src="/img/logo.png"><img data-src="/img/lazy.jpg"></body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let result = processor.find_urls(html, &source);
        assert!(result.is_some());
    }

    #[test]
    fn test_find_scripts() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><head><script src="/js/app.js"></script></head></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let result = processor.find_urls(html, &source);
        assert!(result.is_some());
    }

    #[test]
    fn test_single_page_no_hrefs() {
        let mut config = make_config();
        config.single_page = true;
        let processor = HtmlProcessor::new(config);
        let html = r#"<html><body><a href="/about">About</a><script src="/app.js"></script></body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let result = processor.find_urls(html, &source);
        assert!(result.is_some());
        // Should only find script, not href
        let found = result.unwrap();
        for url in found.get_urls().values() {
            assert_ne!(url.url, "/about");
        }
    }

    #[test]
    fn test_find_srcset() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<img srcset="/img/small.jpg 1x, /img/large.jpg 2x">"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let result = processor.find_urls(html, &source);
        assert!(result.is_some());
    }

    #[test]
    fn srcset_candidates_are_read_as_the_browser_reads_them() {
        // A candidate ends at the comma after its descriptor, whatever follows the comma, and a
        // URL may hold a comma
        let processor = HtmlProcessor::new(make_config());
        let html = "<html><head><link rel=\"preload\" as=\"image\" imagesrcset=\"/img/i.png 1x,/img/j.png 2x\"></head><body>\
            <img srcset=\"/img/a.png 1x,/img/b.png 2x\">\
            <img srcset=\"/img/c.png 480w,\n     /img/d.png 800w\">\
            <img srcset=\"/img/e.png, /img/f.png 2x\">\
            <img srcset=\"/up/w_300,h_200/g.jpg 1x, /up/w_600,h_400/h.jpg 2x\">\
            <img srcset=\"/img/k.png 100w sizes(1,2) ,, /img/l.png\">\
            </body></html>";
        let urls: Vec<String> = found_urls_by_source(&processor, html)
            .into_iter()
            .map(|(url, _)| url)
            .collect();
        assert_eq!(
            urls,
            [
                "/img/a.png",
                "/img/b.png",
                "/img/c.png",
                "/img/d.png",
                "/img/e.png",
                "/img/f.png",
                "/img/i.png",
                "/img/j.png",
                "/img/k.png",
                "/img/l.png",
                "/up/w_300,h_200/g.jpg",
                "/up/w_600,h_400/h.jpg",
            ]
        );

        // The offline export rewrites each URL where it stands and keeps the rest as written
        let page = ParsedUrl::parse("https://example.com/", None);
        let mut html = html.to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            "imagesrcset=\"img/i.png 1x,img/j.png 2x\"",
            "<img srcset=\"img/a.png 1x,img/b.png 2x\">",
            "<img srcset=\"img/c.png 480w,\n     img/d.png 800w\">",
            "<img srcset=\"img/e.png, img/f.png 2x\">",
            "<img srcset=\"img/k.png 100w sizes(1,2) ,, img/l.png\">",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn a_quoted_url_attribute_runs_to_its_own_closing_quote() {
        // An apostrophe in a double-quoted value, or a double quote in a single-quoted one, is
        // part of the URL
        let processor = HtmlProcessor::new(make_config());
        let html = "<html><head>\
            <link rel=\"stylesheet\" href=\"/css/o'c.css\">\
            <link rel=\"icon\" href=\"/img/fav'icon.png\">\
            <link rel=\"preload\" href=\"/fonts/o'c.woff2\" as=\"font\">\
            <link rel=\"modulepreload\" href=\"/js/pre'load.js\">\
            <script src=\"/js/o'c.js\"></script>\
            </head><body>\
            <a href=\"/t/apos.html?q='x'\">a</a>\
            <a href='/t/dq.html?q=\"x\"'>b</a>\
            <img src=\"/img/it's.png\" alt=\"x\" srcset=\"/img/it's-2x.png 2x\">\
            <input type=\"image\" src=\"/img/in'put.png\">\
            <video src=\"/v/o'c.mp4\"></video>\
            <audio src=\"/a/o'c.mp3\"></audio>\
            </body></html>";
        let urls: Vec<String> = found_urls_by_source(&processor, html)
            .into_iter()
            .map(|(url, _)| url)
            .collect();
        assert_eq!(
            urls,
            [
                "/a/o'c.mp3",
                "/css/o'c.css",
                "/fonts/o'c.woff2",
                "/img/fav'icon.png",
                "/img/in'put.png",
                "/img/it's-2x.png",
                "/img/it's.png",
                "/js/o'c.js",
                "/js/pre'load.js",
                "/t/apos.html?q='x'",
                "/t/dq.html?q=\"x\"",
                "/v/o'c.mp4",
            ]
        );

        let page = ParsedUrl::parse("https://example.com/", None);
        let mut html = html.to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            "<link rel=\"stylesheet\" href=\"css/o'c.css\">",
            "<script src=\"js/o'c.js\">",
            "<img src=\"img/it's.png\" alt=\"x\" srcset=\"img/it's-2x.png 2x\">",
            "<video src=\"v/o'c.mp4\">",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn markup_built_in_a_script_is_neither_crawled_nor_rewritten() {
        // In a script a quote inside an attribute value is where a string of the script ends:
        // the value is only a piece of a URL
        let processor = HtmlProcessor::new(make_config());
        let html = "<html><body><script>\
            var a = '<a href=\"/p/' + id + '\">x</a>';\
            var b = '<a href=\"' + u + '\">y</a>';\
            var c = '<img src=\"' + s + '\">';\
            var d = '<script src=\"/js/' + name + '.js\"><\\/script>';\
            </script></body></html>";
        let urls: Vec<String> = found_urls_by_source(&processor, html)
            .into_iter()
            .map(|(url, _)| url)
            .collect();
        assert_eq!(urls, Vec::<String>::new());

        let page = ParsedUrl::parse("https://example.com/dir/", None);
        let mut exported = html.to_string();
        processor.apply_content_changes_for_offline_version(&mut exported, ContentTypeId::Html, &page, false);
        assert!(
            exported.contains("var b = '<a href=\"' + u + '\">y</a>';"),
            "{exported}"
        );
        assert!(exported.contains("var c = '<img src=\"' + s + '\">';"), "{exported}");
    }

    #[test]
    fn iframe_and_svg_image_sources_are_found() {
        let processor = HtmlProcessor::new(make_config());
        let html = "<html><body>\
            <iframe src=\"/frame.html\"></iframe>\
            <iframe title=\"x\" src='/frames/two.html' loading=\"lazy\"></iframe>\
            <iframe src=/frames/unquoted.html></iframe>\
            <iframe srcdoc=\"<p>x</p>\" data-src=\"/frames/not-loaded.html\"></iframe>\
            <svg><image href=\"/img/in-svg.png\" width=\"1\"/><image width=\"1\" xlink:href='/img/xlink.png'/></svg>\
            </body></html>";
        assert_eq!(
            found_urls_by_source(&processor, html),
            [
                ("/frame.html".to_string(), UrlSource::IframeSrc),
                ("/frames/two.html".to_string(), UrlSource::IframeSrc),
                ("/frames/unquoted.html".to_string(), UrlSource::IframeSrc),
                ("/img/in-svg.png".to_string(), UrlSource::ImgSrc),
                ("/img/xlink.png".to_string(), UrlSource::ImgSrc),
            ]
        );

        // A frame is part of its page: it is found when only the start page is crawled, too
        let mut config = make_config();
        config.single_page = true;
        let single_page = HtmlProcessor::new(config);
        assert!(found_urls_by_source(&single_page, html).contains(&("/frame.html".to_string(), UrlSource::IframeSrc)));

        // Without images, the image of an SVG is not requested; the frame still is
        let mut config = make_config();
        config.images_enabled = false;
        let no_images = HtmlProcessor::new(config);
        let sources: Vec<UrlSource> = found_urls_by_source(&no_images, html)
            .into_iter()
            .map(|(_, source)| source)
            .collect();
        assert_eq!(sources, [UrlSource::IframeSrc; 3]);
    }

    #[test]
    fn a_url_prefix_joined_to_a_variable_in_a_script_stays_as_written_in_the_export() {
        // The quote after `/p/` ends a string of the script, not the attribute value: what stands
        // before it is the start of a URL, and rewriting it broke the script
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/dir/", None);
        let script = "<script>\
            var a = '<a href=\"/p/' + id + '\">x</a>';\
            var b = \"<a href='/p/\" + id + \"'>x</a>\";\
            var c = '<iframe src=\"/frames/' + name + '.html\"></iframe>';\
            var d = '<link rel=\"preload\" imagesrcset=\"/img/' + file + ' 2x\">';\
            </script>";
        let whole = "<script>var e = '<a href=\"/about.html\">about</a>'; f.src = \"/js/app.js\";</script>";
        let mut html = format!("<html><head></head><body>{script}{whole}</body></html>");
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        assert!(html.contains(script), "{html}");
        // A whole URL in a script is still rewritten
        assert!(
            html.contains("var e = '<a href=\"../about.html\">about</a>';"),
            "{html}"
        );
        assert!(html.contains("f.src=\"../js/app.js\";"), "{html}");
    }

    fn found_urls_by_source(processor: &HtmlProcessor, html: &str) -> Vec<(String, UrlSource)> {
        let source = ParsedUrl::parse("https://example.com/dir/page.html", None);
        let mut urls: Vec<(String, UrlSource)> = processor
            .find_urls(html, &source)
            .map(|found| found.get_urls().values().map(|u| (u.url.clone(), u.source)).collect())
            .unwrap_or_default();
        urls.sort_by(|a, b| a.0.cmp(&b.0));
        urls
    }

    #[test]
    fn url_attributes_surrounded_by_whitespace_are_found_without_it() {
        let processor = HtmlProcessor::new(make_config());
        let html = "<html><head>\
            <link rel=\"stylesheet\" href=\" /s.css \">\
            <script src=\"\t/a.js\n\"></script>\
            </head><body>\
            <a href=\" /x\">x</a>\
            <a href='/y '>y</a>\
            <a href=\" /inner space.html \">z</a>\
            <img src=\" /i.png \" srcset=\" /small.jpg 1x, /large.jpg 2x \">\
            <video src=\" /v.mp4\"></video>\
            </body></html>";
        let urls: Vec<String> = found_urls_by_source(&processor, html)
            .into_iter()
            .map(|(url, _)| url)
            .collect();
        assert_eq!(
            urls,
            [
                "/a.js",
                "/i.png",
                "/inner%20space.html",
                "/large.jpg",
                "/s.css",
                "/small.jpg",
                "/v.mp4",
                "/x",
                "/y"
            ]
        );
    }

    #[test]
    fn link_filters_judge_the_url_without_its_surrounding_whitespace() {
        // With files disabled, `/doc.pdf ` is a file like `/doc.pdf` (the trailing space used to hide
        // the extension, and the link was then requested as `/doc.pdf%20`).
        let mut config = make_config();
        config.files_enabled = false;
        let processor = HtmlProcessor::new(config);
        let html = r#"<a href="/doc.pdf ">doc</a><a href=" /page.html">page</a>"#;
        assert_eq!(
            found_urls_by_source(&processor, html),
            [("/page.html".to_string(), UrlSource::AHref)]
        );
    }

    #[test]
    fn area_href_is_a_link_but_other_tags_starting_with_a_are_not() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<map name="m"><area shape="rect" coords="0,0,1,1" href="/area-target.html"><AREA HREF="/area-upper.html"></map>
            <a href="/plain.html">a</a><A class="c" HREF="/upper.html">A</A>
            <abbr href="/abbr.html">abbr</abbr><article href="/article.html"></article>
            <address href="/address.html"></address><aside data-x="1" href="/aside.html"></aside>
            <audio controls href="/audio-href.mp3"></audio><applet href="/applet.html"></applet>"#;
        assert_eq!(
            found_urls_by_source(&processor, html),
            [
                ("/area-target.html".to_string(), UrlSource::AHref),
                ("/area-upper.html".to_string(), UrlSource::AHref),
                ("/plain.html".to_string(), UrlSource::AHref),
                ("/upper.html".to_string(), UrlSource::AHref),
            ]
        );
    }

    #[test]
    fn test_spaces_in_quoted_img_src() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body><img src="/images/dir with spaces/file with spaces.png?ver=1.0"></body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter()
                .any(|u| u.contains("dir%20with%20spaces/file%20with%20spaces.png")),
            "img src with spaces in quoted attribute should be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_spaces_in_quoted_a_href() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body><a href="/pages/page two.html">Link</a></body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("page%20two.html")),
            "a href with spaces in quoted attribute should be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_spaces_in_quoted_script_src() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><head><script src="/js/my script.js"></script></head></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("my%20script.js")),
            "script src with spaces in quoted attribute should be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_unquoted_src_still_works() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body><img src=logo.png></body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("logo.png")),
            "unquoted img src should still be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_single_quoted_src_with_spaces() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body><img src='/images/dir with spaces/another file.jpg'></body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("another%20file.jpg")),
            "single-quoted img src with spaces should be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_unquoted_href_no_spaces() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body><a href=/about>About</a></body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("/about")),
            "unquoted a href should still be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_unquoted_script_src() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><head><script src=app.js></script></head></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("app.js")),
            "unquoted script src should still be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_spaces_in_audio_video_src() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body>
            <audio src="/media/my song.mp3"></audio>
            <video src="/media/my video.mp4"></video>
        </body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("my%20song.mp3")),
            "audio src with spaces should be captured. Found: {:?}",
            urls
        );
        assert!(
            urls.iter().any(|u| u.contains("my%20video.mp4")),
            "video src with spaces should be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_mixed_quoted_and_unquoted() {
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body>
            <img src="/images/path with spaces/photo.jpg">
            <img src=simple.png>
            <img src='/another path/img.webp'>
        </body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("path%20with%20spaces/photo.jpg")),
            "double-quoted with spaces should work. Found: {:?}",
            urls
        );
        assert!(
            urls.iter().any(|u| u.contains("simple.png")),
            "unquoted without spaces should work. Found: {:?}",
            urls
        );
        assert!(
            urls.iter().any(|u| u.contains("another%20path/img.webp")),
            "single-quoted with spaces should work. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_ignore_html_comments() {
        // With the flag enabled, links inside <!-- ... --> must NOT be extracted.
        let mut config = make_config();
        config.ignore_html_comments = true;
        let processor = HtmlProcessor::new(config);
        let html = r#"<!-- <a href="/commented">x</a> --> <a href="/real">y</a>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("/real")),
            "non-commented link should be captured. Found: {:?}",
            urls
        );
        assert!(
            !urls.iter().any(|u| u.contains("/commented")),
            "commented link should NOT be captured when ignore_html_comments is set. Found: {:?}",
            urls
        );
    }

    /// The found URL `url` (as normalized) of `html`.
    fn found<'a>(found: &'a FoundUrls, url: &str) -> &'a crate::engine::found_url::FoundUrl {
        found
            .get_urls()
            .values()
            .find(|found_url| found_url.url == url)
            .unwrap_or_else(|| panic!("{url} is found"))
    }

    fn link_details_processor() -> HtmlProcessor {
        let mut config = make_config();
        config.collect_link_details = true;
        HtmlProcessor::new(config)
    }

    #[test]
    fn link_text_of_anchors_and_images() {
        let long = "word ".repeat(40);
        let html = format!(
            concat!(
                "<a href=\"/a\">  Hello <b>big</b>\n  world &amp; more </a>",
                "<a class=\"logo\" href=\"/b\"><img src=\"/logo.png\" alt=\" Logo  &amp; co \"></a>",
                "<a href=\"/c\"></a><a href=\"/d\">Read<br>more</a>",
                "<a href=\"/long\">{}</a><img src=\"/deco.png\" alt=\"\">",
                "<area shape=\"rect\" href=\"/area\" alt=\"Area\"><p>after</p>",
            ),
            long
        );
        let source = ParsedUrl::parse("https://example.com/", None);
        let urls = link_details_processor().find_urls(&html, &source).unwrap();
        assert_eq!(found(&urls, "/a").text.as_deref(), Some("Hello big world & more"));
        assert_eq!(
            found(&urls, "/b").text.as_deref(),
            Some("Logo & co"),
            "a link with only an image has the image's alt"
        );
        assert_eq!(found(&urls, "/logo.png").text.as_deref(), Some("Logo & co"));
        assert_eq!(found(&urls, "/c").text, None);
        assert_eq!(found(&urls, "/d").text.as_deref(), Some("Read more"));
        let long_text = found(&urls, "/long").text.as_deref().unwrap();
        assert_eq!(long_text.chars().count(), MAX_LINK_TEXT_CHARS);
        assert!(long_text.ends_with('\u{2026}'));
        assert_eq!(found(&urls, "/deco.png").text, None, "an empty alt is no text");
        assert_eq!(found(&urls, "/area").text, None);

        // Without --link-details no text is collected
        let urls = HtmlProcessor::new(make_config()).find_urls(&html, &source).unwrap();
        assert_eq!(found(&urls, "/a").text, None);
        assert_eq!(found(&urls, "/logo.png").text, None);
    }

    #[test]
    fn offsets_point_at_the_url_in_the_html_as_received() {
        let html = concat!(
            "<html><head><link rel=\"stylesheet\" href=\"/s.css\"><script src=\"/app.js\"></script></head>\n",
            "<body><a href=\" /x\">X</a>\n",
            "<img srcset=\"/a.png 1x, /b.png 2x\" alt=\"Pic\"><div style=\"background:url(/bg.jpg)\"></div>",
        );
        let source = ParsedUrl::parse("https://example.com/", None);
        let urls = link_details_processor().find_urls(html, &source).unwrap();
        for url in ["/s.css", "/app.js", "/a.png", "/b.png"] {
            assert_eq!(found(&urls, url).offset, html.find(url), "{url}");
        }
        // The CSS of a style attribute is read by the CssProcessor
        assert!(!urls.get_urls().values().any(|u| u.url == "/bg.jpg"));
        // The whitespace around the URL is not part of it: the offset is where the URL starts
        assert_eq!(found(&urls, "/x").offset, html.find("/x"));
        assert_eq!(found(&urls, "/b.png").text.as_deref(), Some("Pic"));
    }

    #[test]
    fn only_real_style_elements_are_inline_css() {
        let html = concat!(
            "<html><head><title>T <style>a{background:url(/in-title)}</style></title>\r\n",
            "<style>a{background:url(/plain)}</style>\r\n",
            "<STYLE media=\"print\" TYPE >b{background:url(/upper)}</STYLE >\r\n",
            "<style type=\"Text/CSS\">c{background:url(/typed)}</style>\r\n",
            "<style type=\"text/x-template\">d{background:url(/template)}</style>\r\n",
            "<style media=\"x\" type=' text/css '>d{background:url(/type-with-spaces)}</style>\r\n",
            "<script>var c = \"<!--\";</script><style>e{background:url(/after-script)}</style>\r\n",
            "<script>var s = \"<style>a{background:url(/in-script)}</style>\";</script>\r\n",
            "</head><body>\r\n",
            "<!-- <style>a{background:url(/in-comment)}</style> -->\r\n",
            "<!--><style>f{background:url(/after-empty-comment)}</style>\r\n",
            "<textarea><style>a{background:url(/in-textarea)}</style></textarea>\r\n",
            "<p title=\"<style>a{background:url(/in-attribute)}</style>\">Write &lt;style&gt; or url(/in-prose).</p>\r\n",
            "<pre><style>g{background:url(/style-in-pre)}</style></pre>\r\n",
            "<pre>&lt;style&gt;a{background:url(/escaped)}&lt;/style&gt;</pre>\r\n",
            "<styles>a{background:url(/other-tag)}</styles>\r\n",
            "<style><!--\n h{background:url(/legacy)}\n--></style>\r\n",
            "<style>i{background:url(/not-closed)}</styles>",
        );
        let css: Vec<&str> = inline_css(html).iter().map(|part| &html[part.range.clone()]).collect();
        assert_eq!(
            css,
            [
                "a{background:url(/plain)}",
                "b{background:url(/upper)}",
                "c{background:url(/typed)}",
                "e{background:url(/after-script)}",
                "f{background:url(/after-empty-comment)}",
                "g{background:url(/style-in-pre)}",
                "<!--\n h{background:url(/legacy)}\n-->",
                "i{background:url(/not-closed)}</styles>",
            ]
        );
        let css = inline_css(html);
        for (needle, expected) in [
            ("/plain", true),
            ("/legacy", true),
            ("/in-script", false),
            ("<html>", false),
        ] {
            assert_eq!(is_inline_css(&css, html.find(needle).unwrap()), expected, "{needle}");
        }
        // The end of a range is the `<` of the end tag
        assert!(!is_inline_css(&css, html.find("</style>\r\n<STYLE").unwrap()));
    }

    #[test]
    fn only_style_attributes_of_start_tags_are_inline_css() {
        let html = concat!(
            "<div style=\"background:url(/a)\"></div>\r\n",
            "<div class=x STYLE='background:url(\"/b\")'></div>\r\n",
            "<div style=background:url(/c)></div>\r\n",
            "<div style = \"background:url(&quot;/d&quot;)\" hidden></div>\r\n",
            "<style style=\"background:url(/e)\">a{background:url(/f)}</style>\r\n",
            "<div data-style=\"background:url(/in-data-style)\"></div>\r\n",
            "<div style=\"color:red\" style=\"background:url(/second)\"></div>\r\n",
            "<div style></div><div style=\"\"></div><div style=\"color:red\"></div>\r\n",
            "<p>style=\"background:url(/in-text)\"</p>\r\n",
            "<p title=\"<div style='background:url(/in-attribute)'>\">x</p>\r\n",
            "<script>var s = '<div style=\"background:url(/in-script)\"></div>';</script>\r\n",
            "<textarea><div style=\"background:url(/in-textarea)\"></div></textarea>\r\n",
            "<!-- <div style=\"background:url(/in-comment)\"></div> -->\r\n",
            "</div style=\"background:url(/in-end-tag)\">",
        );
        let css: Vec<(&str, bool)> = inline_css(html)
            .iter()
            .map(|part| (&html[part.range.clone()], part.is_attribute))
            .collect();
        // The value as written, without its quotes
        assert_eq!(
            css,
            [
                ("background:url(/a)", true),
                ("background:url(\"/b\")", true),
                ("background:url(/c)", true),
                ("background:url(&quot;/d&quot;)", true),
                ("background:url(/e)", true),
                ("a{background:url(/f)}", false),
            ]
        );
    }

    fn inline_css_parts(html: &str) -> Vec<&str> {
        inline_css(html).iter().map(|part| &html[part.range.clone()]).collect()
    }

    #[test]
    fn only_a_style_attribute_that_can_hold_a_url_is_inline_css() {
        // Most style attributes with a parenthesis hold `rgb(…)` or `calc(…)`. A numeric
        // character reference may stand for a letter of `url`.
        let html = concat!(
            "<p style=\"font-family:&quot;Open Sans&quot;,sans-serif;color:rgb(0,0,0)\"></p>",
            "<p style=\"width:calc(100% - 2px)\"></p>",
            "<p style=\"background:URL (/a)\"></p>",
            "<p style=\"background:&#117;rl(/b);color:rgb(0,0,0)\"></p>",
            "<p style=\"font-family:&#39;A&#39;;color:rgb(0,0,0)\"></p>",
            "<p style=\"cursor:url\"></p>",
        );
        assert_eq!(
            inline_css_parts(html),
            [
                "background:URL (/a)",
                "background:&#117;rl(/b);color:rgb(0,0,0)",
                "font-family:&#39;A&#39;;color:rgb(0,0,0)",
            ]
        );
    }

    #[test]
    fn a_self_closing_tag_in_inline_svg_or_mathml_has_no_content() {
        let html = concat!(
            "<svg><style/><title/><script href=\"x\"/><rect style=\"fill:url(#g)\"/></svg>\r\n",
            "<script>var n = \"url(/in-script)\";</script><p>Prose url(/in-prose).</p>\r\n",
            "<style>a{background:url(/after-svg)}</style>\r\n",
            "<MATH><style /></Math ><div style=\"background:url(/after-math)\"></div>\r\n",
            // Text of a style element is CSS in SVG too, and `x/` is an unquoted value
            "<svg><style>b{fill:url(/svg-style)}</style><style media=x/>c{fill:url(/unquoted-value)}</style></svg>\r\n",
            "<svg><svg><style/></svg><textarea/></svg><style>d{background:url(/after-nested)}</style>\r\n",
            // `<svg/>` opens nothing, and in HTML the slash of a start tag means nothing
            "<svg/><style/>e{background:url(/after-empty-svg)}</style>\r\n",
            "<script src=\"x.js\"/>var s = \"<style>f{background:url(/in-html-script)}</style>\";</script>\r\n",
            "<style>g{background:url(/last)}</style>",
        );
        assert_eq!(
            inline_css_parts(html),
            [
                "fill:url(#g)",
                "a{background:url(/after-svg)}",
                "background:url(/after-math)",
                "b{fill:url(/svg-style)}",
                "c{fill:url(/unquoted-value)}",
                "d{background:url(/after-nested)}",
                "e{background:url(/after-empty-svg)}",
                "g{background:url(/last)}",
            ]
        );
    }

    #[test]
    fn a_style_in_inline_svg_or_mathml_written_with_a_reference_is_not_css_of_the_page() {
        let html = concat!(
            // The browser decodes the character references of such a <style>
            "<svg><style>a{fill:url(/svg/amp.png?x=1&amp;y=2)}</style></svg>\r\n",
            "<MATH><STYLE>b{background:url(/math/num.png?x=1&#38;y=2)}</STYLE></MATH>\r\n",
            "<svg><svg><style>c{fill:url(/svg/nested?x=1&amp;y=2)}</style></svg></svg>\r\n",
            // Without `&` it is CSS as written, and a CDATA section is literal text
            "<svg><style>d{fill:url(/svg/plain)}</style>",
            "<style><![CDATA[e{fill:url(/svg/cdata?x=1&amp;y=2)}]]></style></svg>\r\n",
            // The text of an HTML <style> is never decoded
            "<style>f{background:url(/html/amp?x=1&amp;y=2)}</style>",
        );
        assert_eq!(
            inline_css_parts(html),
            [
                "d{fill:url(/svg/plain)}",
                "<![CDATA[e{fill:url(/svg/cdata?x=1&amp;y=2)}]]>",
                "f{background:url(/html/amp?x=1&amp;y=2)}",
            ]
        );
    }

    #[test]
    fn a_script_that_writes_a_script_after_a_comment_start_ends_as_the_browser_ends_it() {
        let html = concat!(
            // After `<!--` a `<script` is closed by the next `</script`, which does not end the element
            "<script><!--\r\ndocument.write('<script src=\"/dw.js\"></script>');\r\n",
            "var s = '<style>a{background:url(/in-script)}</style><div style=\"background:url(/in-script-attr)\"></div>';\r\n",
            "//--></script>\r\n",
            "<style>b{background:url(/after-script)}</style>\r\n",
            "<script><!-- <script></script><SCRIPT\r\n></script> '<style>c{background:url(/in-second)}</style>' </script>\r\n",
            "<style>d{background:url(/after-second)}</style>\r\n",
            // `-->` ends all of it: the next end tag ends the element
            "<script><!-- <script> --> var t = 1;</script><style>e{background:url(/after-comment-end)}</style>\r\n",
            "<script><!--><script></script><style>f{background:url(/after-empty-comment)}</style>\r\n",
            // No `<script` after `<!--`: the first end tag ends the element
            "<script><!-- var c = 1;</script><style>g{background:url(/after-comment-start)}</style>\r\n",
            "<script><!-- <scripts> <script-x> </script><style>h{background:url(/after-other-names)}</style>\r\n",
            "<script>var a = '<script>';</script><style>i{background:url(/without-comment)}</style>",
        );
        assert_eq!(
            inline_css_parts(html),
            [
                "b{background:url(/after-script)}",
                "d{background:url(/after-second)}",
                "e{background:url(/after-comment-end)}",
                "f{background:url(/after-empty-comment)}",
                "g{background:url(/after-comment-start)}",
                "h{background:url(/after-other-names)}",
                "i{background:url(/without-comment)}",
            ]
        );
    }

    #[test]
    fn the_content_of_a_template_is_not_css_of_the_page() {
        let html = concat!(
            "<template><style>a{background:url(/tpl-style)}</style><div style=\"background:url(/tpl-attr)\"></div>",
            "<template><p style=\"background:url(/nested-attr)\"></p></template>",
            "<p style=\"background:url(/after-nested)\"></p></template>\r\n",
            "<div style=\"background:url(/after-template)\"></div>\r\n",
            // Declarative shadow DOM is attached to its host: the browser loads its CSS
            "<div><template shadowrootmode=\"open\"><style>b{background:url(/shadow-style)}</style>",
            "<p style=\"background:url(/shadow-attr)\"></p></template></div>\r\n",
            // The template element itself is in the page
            "<TEMPLATE id=t style=\"background:url(/own-attr)\"><style>c{background:url(/upper)}</style></TEMPLATE >\r\n",
            "<template><template shadowrootmode=open></template><p style=\"background:url(/after-shadow-in-inert)\"></p>",
            "<script>var s = \"</template>\";</script><style>d{background:url(/after-script)}</style></template>\r\n",
            "<noscript><div style=\"background:url(/noscript-attr)\"></div></noscript>\r\n",
            "</template><style>e{background:url(/last)}</style>",
        );
        assert_eq!(
            inline_css_parts(html),
            [
                "background:url(/after-template)",
                "b{background:url(/shadow-style)}",
                "background:url(/shadow-attr)",
                "background:url(/own-attr)",
                "background:url(/noscript-attr)",
                "e{background:url(/last)}",
            ]
        );
    }

    #[test]
    fn url_patterns_leave_the_css_of_the_page_to_the_css_processor() {
        let html = concat!(
            "<div style=\"background:url(/img/in-attribute.png);src:url(&quot;/fonts/in-attribute.woff2&quot;)\"></div>",
            "<style>a{background:url(/img/in-style.png)} @font-face{src:url(/fonts/in-style.woff2)}</style>",
            "<script>el.style.background = \"url(/img/in-script.png)\"; var f = \"url(/fonts/in-script.woff2)\";</script>",
        );
        let source = ParsedUrl::parse("https://example.com/", None);
        let urls = HtmlProcessor::new(make_config()).find_urls(html, &source).unwrap();
        let mut found_urls: Vec<&str> = urls.get_urls().values().map(|u| u.url.as_str()).collect();
        found_urls.sort();
        assert_eq!(found_urls, ["/fonts/in-script.woff2", "/img/in-script.png"]);
        for url in found_urls {
            assert_eq!(found(&urls, url).offset, html.find(url), "{url}");
        }
    }

    #[test]
    fn url_patterns_skip_the_css_of_the_page_left_after_its_comments() {
        let mut config = make_config();
        config.ignore_html_comments = true;
        let html = "<!-- x --><style>a{background:url(/img/in-style.png)}</style><!-- y -->\
                    <script>el.style.background = \"url(/img/in-script.png)\";</script>";
        let source = ParsedUrl::parse("https://example.com/", None);
        let urls = HtmlProcessor::new(config).find_urls(html, &source).unwrap();
        let found_urls: Vec<&str> = urls.get_urls().values().map(|u| u.url.as_str()).collect();
        assert_eq!(found_urls, ["/img/in-script.png"]);
        assert_eq!(
            found(&urls, "/img/in-script.png").offset,
            html.find("/img/in-script.png")
        );
    }

    #[test]
    fn attributes_with_whitespace_around_the_equals_sign_are_found() {
        let html = concat!(
            "<html><head><link rel = \"stylesheet\" href = \"/s.css\">",
            "<link rel = \"preconnect\" href = \"https://cdn.example.com/\">",
            "<link rel=\"icon\" href =\"/favicon.ico\"><link rel=\"preload\" href= \"/f.woff2\">",
            "<link rel=\"modulepreload\" href\t=\t\"/m.js\">",
            "<link rel=\"preload\" as=\"image\" imagesrcset = \"/hero.jpg 1x\">",
            "<script src = '/app.js'></script></head>\n",
            "<body><a href = \"/page\">x</a><map><area href = /area shape=rect></map><a href =\n\"/nl\">nl</a>",
            "<img src = \"/i.png\"><input type=\"image\" src = \"/btn.png\">",
            "<audio src = \"/a.mp3\"></audio><video src = \"/v.mp4\"></video></body></html>",
        );
        let source = ParsedUrl::parse("https://example.com/", None);
        let urls = link_details_processor().find_urls(html, &source).unwrap();
        let mut found_urls: Vec<&str> = urls.get_urls().values().map(|u| u.url.as_str()).collect();
        found_urls.sort();
        assert_eq!(
            found_urls,
            [
                "/a.mp3",
                "/app.js",
                "/area",
                "/btn.png",
                "/f.woff2",
                "/favicon.ico",
                "/hero.jpg",
                "/i.png",
                "/m.js",
                "/nl",
                "/page",
                "/s.css",
                "/v.mp4"
            ],
            "a preconnect link is not a stylesheet, also with spaces around its rel"
        );
        for url in found_urls {
            assert_eq!(found(&urls, url).offset, html.find(url), "{url}");
        }
    }

    #[test]
    fn offsets_skip_the_html_comments_left_out() {
        let mut config = make_config();
        config.ignore_html_comments = true;
        config.collect_link_details = true;
        let processor = HtmlProcessor::new(config);
        let html = "<!-- <a href=\"/commented\">x</a> --><p><a href=\"/one\">1</a><!-- y --> <a href=\"/two\">2</a>";
        let source = ParsedUrl::parse("https://example.com/", None);
        let urls = processor.find_urls(html, &source).unwrap();
        assert_eq!(found(&urls, "/one").offset, html.find("/one"));
        assert_eq!(found(&urls, "/two").offset, html.find("/two"));
    }

    #[test]
    fn test_html_comments_included_by_default() {
        // With the flag disabled (default), both links are extracted.
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<!-- <a href="/commented">x</a> --> <a href="/real">y</a>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            urls.iter().any(|u| u.contains("/real")),
            "non-commented link should be captured. Found: {:?}",
            urls
        );
        assert!(
            urls.iter().any(|u| u.contains("/commented")),
            "commented link should be captured by default. Found: {:?}",
            urls
        );
    }

    #[test]
    fn test_fragment_links_still_skipped() {
        let processor = HtmlProcessor::new(make_config());
        let html = r##"<html><body><a href="#section">Section</a><a href="/real-page">Real</a></body></html>"##;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert!(
            !urls.iter().any(|u| u == &"#section"),
            "fragment-only links should still be skipped. Found: {:?}",
            urls
        );
        assert!(
            urls.iter().any(|u| u.contains("/real-page")),
            "real page links should be captured. Found: {:?}",
            urls
        );
    }

    #[test]
    fn astro_image_with_encoded_ampersands_links_to_the_stored_file() {
        // PR #87: `&amp;` / `&#38;` in an Astro image URL must not change the file name the link
        // points to; it has to be the name the downloaded image is stored under.
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/", None);
        for src in [
            "/_image?href=%2F_astro%2Flogo.I81FHMZt.svg&amp;w=215&amp;h=40&amp;f=svg",
            "/_image?href=%2F_astro%2Flogo.I81FHMZt.svg&#38;w=215&#38;h=40&#38;f=svg",
            "/_image?href=%2F_astro%2Flogo.I81FHMZt.svg&w=215&h=40&f=svg",
        ] {
            let mut html = format!(r#"<html><head></head><body><img src="{src}"></body></html>"#);
            processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
            assert!(html.contains(r#"<img src="_image.01662772d3.svg">"#), "{src} -> {html}");
        }

        // The name the offline exporter stores the downloaded image under.
        let stored = crate::export::utils::offline_url_converter::OfflineUrlConverter::new(
            page.clone(),
            page.clone(),
            ParsedUrl::parse(
                "https://example.com/_image?href=%2F_astro%2Flogo.I81FHMZt.svg&w=215&h=40&f=svg",
                None,
            ),
            None,
            None,
            Some("src"),
        )
        .convert_url_to_relative(false);
        assert_eq!(stored, "_image.01662772d3.svg");
    }

    #[test]
    fn a_link_written_with_character_references_points_to_the_stored_file() {
        // The offline form of a link is that of the URL a browser reads from it.
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/", None);
        let convert = |href: &str| {
            let mut html = format!(r#"<html><head></head><body><a href="{href}">x</a></body></html>"#);
            processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
            html
        };
        for (written, plain) in [
            ("/t.html?a=1&#038;b=2", "/t.html?a=1&b=2"),
            ("/dir&#x2F;p.html", "/dir/p.html"),
            ("/caf&eacute;.html", "/café.html"),
        ] {
            assert_eq!(convert(written), convert(plain), "{written}");
            assert!(!convert(plain).contains(plain), "{plain} is rewritten");
        }
    }

    #[test]
    fn a_link_written_with_whitespace_around_it_points_to_the_stored_file() {
        // ASCII whitespace around a URL attribute is not part of the URL a browser reads from it.
        let processor = HtmlProcessor::new(make_config());
        for page in ["https://example.com/", "https://example.com/dir/page.html"] {
            let page = ParsedUrl::parse(page, None);
            let convert = |tag: &str| {
                let mut html = format!("<html><head></head><body>{tag}</body></html>");
                processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
                html
            };
            // A non-breaking space is part of the URL
            assert_ne!(
                convert("<a href=\"\u{a0}/x.html\">x</a>"),
                convert(r#"<a href="/x.html">x</a>"#)
            );

            let mut wrong = Vec::new();
            for (written, plain) in [
                (r#"<a href=" /x.html ">x</a>"#, r#"<a href="/x.html">x</a>"#),
                (r#"<a href=" /x.html">x</a>"#, r#"<a href="/x.html">x</a>"#),
                (r#"<a href="x.html ">x</a>"#, r#"<a href="x.html">x</a>"#),
                ("<a href=\"\t/x\n\">x</a>", r#"<a href="/x">x</a>"#),
                (r#"<a href="&#32;/x.html&#10;">x</a>"#, r#"<a href="/x.html">x</a>"#),
                (r#"<img src=" /img/a.png " alt="">"#, r#"<img src="/img/a.png" alt="">"#),
            ] {
                if convert(written) != convert(plain) {
                    wrong.push(format!("{written} -> {}", convert(written)));
                }
            }
            // A fragment and a link with a non-http scheme stay as written
            for tag in [
                r##"<a href=" #top ">x</a>"##,
                r#"<a href=" mailto:info@example.com ">x</a>"#,
            ] {
                if !convert(tag).contains(tag) {
                    wrong.push(format!("{tag} -> {}", convert(tag)));
                }
            }
            assert_eq!(wrong, Vec::<String>::new(), "on {}", page.path);
        }
    }

    #[test]
    fn offline_rewriting_of_other_tags_is_unchanged() {
        // Guards the attribute conversion that the <img>/<source> pass shares with the generic passes (#109).
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let mut html = r##"<html><head><link rel="stylesheet" href="/css/site.css"></head><body>
<a href="/about">About</a> <a href="#top">Top</a> <a href="mailto:info@example.com">Mail</a>
<astro-island component-url="/_astro/Counter.js" renderer-url="/_astro/client.js"></astro-island>
</body></html>"##
            .to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            r#"href="../css/site.css""#,
            r#"href="../about.html""#,
            r##"href="#top""##,
            r#"href="mailto:info@example.com""#,
            r#"component-url="./../_astro/Counter.js""#,
            r#"renderer-url="./../_astro/client.js""#,
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn integrity_is_removed_from_tags_that_lead_to_a_local_file() {
        let mut config = make_config();
        let allow_static: crate::content_processor::base_processor::DomainAllowFn =
            std::sync::Arc::new(|domain: &str| domain == "cdn.example.net");
        config.is_domain_allowed_for_static_files = Some(allow_static);
        let processor = HtmlProcessor::new(config);
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let convert = |tag: &str| {
            let mut html = format!("<html><head>{tag}</head><body></body></html>");
            // The checksum is stale whether or not unwanted code is removed
            processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
            let end = html.find("<script>var ").expect("the script added to the head");
            html["<html><head>".len()..end].to_string()
        };
        for (tag, expected) in [
            (
                r#"<link rel="stylesheet" href="https://cdn.example.net/a.css" integrity="sha384-a/b+c=" media="all">"#,
                r#"<link rel="stylesheet" href="../_cdn.example.net/a.css" media="all">"#,
            ),
            (
                "<link integrity='sha384-a/b+c=' rel='stylesheet' href='/a.css'/>",
                "<link rel='stylesheet' href='../a.css'/>",
            ),
            (
                "<link rel=stylesheet integrity=sha384-a/b+c= href='/a.css' />",
                "<link rel=stylesheet href='../a.css' />",
            ),
            (
                "<LINK REL=\"stylesheet\" HREF=\"/a.css\"\n  INTEGRITY = \"sha256-a\n sha384-b\">",
                "<LINK REL=\"stylesheet\" HREF=\"../a.css\">",
            ),
            (
                r#"<script src="https://cdn.example.net/a.js" integrity="sha384-a" defer></script>"#,
                r#"<script src="../_cdn.example.net/a.js" defer></script>"#,
            ),
            (
                r#"<script>document.write('<script src="/a.js" integrity="sha384-a"><\/script>')</script>"#,
                r#"<script>document.write('<script src="../a.js"><\/script>')</script>"#,
            ),
        ] {
            assert_eq!(convert(tag), expected, "from {tag}");
        }
        // A remote file keeps its checksum, and other attributes and text are not touched
        for unchanged in [
            r#"<link rel="stylesheet" href="https://remote.example.org/a.css" integrity="sha384-a">"#,
            "<script integrity=sha384-a src=https://remote.example.org/a.js></script>",
            r#"<link rel="stylesheet" href="data:text/css,a{}" integrity="sha384-a">"#,
            r#"<script src="../a.js" data-integrity="sha384-a" title='integrity="sha384-a"'></script>"#,
            r#"<p integrity="sha384-a">The integrity="sha384-a" attribute of &lt;link integrity="sha384-a"&gt;</p>"#,
        ] {
            assert_eq!(convert(unchanged), unchanged);
        }
    }

    #[test]
    fn crossorigin_is_removed_except_from_remote_tags_with_integrity() {
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let convert = |tag: &str, remove_unwanted_code: bool| {
            let mut html = format!("<html><head>{tag}</head><body></body></html>");
            processor.apply_content_changes_for_offline_version(
                &mut html,
                ContentTypeId::Html,
                &page,
                remove_unwanted_code,
            );
            let end = html.find("<script>var ").expect("the script added to the head");
            html["<html><head>".len()..end].to_string()
        };
        for (tag, expected) in [
            (
                r#"<link rel="stylesheet" href="/a.css" crossorigin="anonymous">"#,
                r#"<link rel="stylesheet" href="../a.css">"#,
            ),
            (
                "<link crossorigin='use-credentials' rel='stylesheet' href='/a.css'/>",
                "<link rel='stylesheet' href='../a.css'/>",
            ),
            (
                r#"<link rel="stylesheet" crossorigin=anonymous integrity="sha384-a" href="/a.css" media="all">"#,
                r#"<link rel="stylesheet" href="../a.css" media="all">"#,
            ),
            (
                r#"<SCRIPT TYPE="module" CrossOrigin SRC="/a.js"></SCRIPT>"#,
                r#"<SCRIPT TYPE="module" SRC="../a.js"></SCRIPT>"#,
            ),
            (
                r#"<script src="/a.js" crossorigin = "" defer></script>"#,
                r#"<script src="../a.js" defer></script>"#,
            ),
        ] {
            assert_eq!(convert(tag, true), expected, "from {tag}");
        }
        for (tag, expected) in [
            (
                r#"<link rel="preconnect" href="https://remote.example.org/" crossorigin>"#,
                r#"<link rel="preconnect" href="https://remote.example.org/">"#,
            ),
            (
                "<script CROSSORIGIN='anonymous' src='https://remote.example.org/a.js'></script>",
                "<script src='https://remote.example.org/a.js'></script>",
            ),
            // The browser checks nothing with an empty checksum
            (
                r#"<script src="https://remote.example.org/a.js" integrity="" crossorigin="anonymous"></script>"#,
                r#"<script src="https://remote.example.org/a.js" integrity=""></script>"#,
            ),
        ] {
            assert_eq!(convert(tag, true), expected, "from {tag}");
        }
        for kept in [
            r#"<link rel="stylesheet" href="https://remote.example.org/a.css" integrity="sha384-a" crossorigin="anonymous">"#,
            "<script CROSSORIGIN INTEGRITY=sha384-a src='https://remote.example.org/a.js'></script>",
        ] {
            assert_eq!(convert(kept, true), kept);
        }
        // --offline-export-remove-unwanted-code=0
        let kept = r#"<script src="../a.js" crossorigin="anonymous"></script>"#;
        assert_eq!(convert(kept, false), kept);
    }

    #[test]
    fn an_unquoted_url_ends_at_whitespace_offline() {
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        for (tag, expected) in [
            (
                "<link rel=stylesheet href=/a.css media=all>",
                "<link rel=stylesheet href=../a.css media=all>",
            ),
            (
                r#"<link href=/a.css rel="stylesheet" title='A b' />"#,
                r#"<link href=../a.css rel="stylesheet" title='A b' />"#,
            ),
            (
                "<script src=/a.js defer></script>",
                "<script src=../a.js defer></script>",
            ),
            (
                "<script src = /a.js\n async></script>",
                "<script src = ../a.js\n async></script>",
            ),
            (
                r#"<a href=/about class="b c">x</a>"#,
                r#"<a href=../about.html class="b c">x</a>"#,
            ),
            ("<a class=b href=/about>x</a>", "<a class=b href=../about.html>x</a>"),
            (
                r#"<script>var a = "<a href=/about class=b>x</a>";</script>"#,
                r#"<script>var a = "<a href=../about.html class=b>x</a>";</script>"#,
            ),
            // A space in a quoted URL is part of it
            (
                r#"<a href="/my page" class=b>x</a>"#,
                r#"<a href="../my_page.html" class=b>x</a>"#,
            ),
            (
                "<link href='/my file.css' media=all>",
                "<link href='../my_file.css' media=all>",
            ),
        ] {
            let mut html = tag.to_string();
            processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
            assert_eq!(html, expected, "from {tag}");
        }
    }

    #[test]
    fn link_files_with_an_unquoted_url_are_extracted() {
        let processor = HtmlProcessor::new(make_config());
        for tag in [
            "<link rel=stylesheet href=/a.css>",
            r#"<link rel="stylesheet" href=/a.css media="all">"#,
            "<LINK HREF=/a.css\n  REL=StyleSheet>",
            "<link href = /a.css type='text/css' rel='stylesheet'/>",
            "<link data-href=x rel=stylesheet href=/a.css>",
            r#"<link rel=stylesheet data-href=x href="/a.css">"#,
            "<link rel=preload as=style href=/a.css onload=\"this.rel='stylesheet'\">",
            "<link href=/a.css>",
            "<link rel=preload as=image imagesrcset=/a.css>",
            r#"<script>var a = "<link rel=stylesheet href=/a.css>";</script>"#,
        ] {
            let found = found_urls_by_source(&processor, tag);
            let urls: Vec<&str> = found.iter().map(|(url, _)| url.as_str()).collect();
            assert_eq!(urls, ["/a.css"], "in {tag}");
        }
        for tag in [
            "<link rel=canonical href=/page>",
            "<link rel=canonical href=/stylesheet-guide>",
            "<link rel=alternate hreflang=cs href=/cs/>",
            r#"<link rel=canonical title="a href=/b.css b" href=/page>"#,
            "<script>var a = '<link rel=stylesheet href=/css/' + name + '.css>';</script>",
            "<script>var a = '<link rel=stylesheet href=/css/'+name+'.css>';</script>",
            r#"<script>var a = "<link rel=\"stylesheet\" href=\"/a.css\">";</script>"#,
            "<script>var a = '<link rel=preload imagesrcset=/i/'+name+'.png>';</script>",
        ] {
            assert_eq!(found_urls_by_source(&processor, tag), [], "in {tag}");
        }
        // --link-details: the offset is where the URL stands
        let html = "<link rel=canonical href=/a.css><link rel=stylesheet href=/a.css>";
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = link_details_processor()
            .find_urls(html, &source)
            .expect("the stylesheet");
        let offsets: Vec<_> = found.get_urls().values().map(|url| url.offset).collect();
        assert_eq!(offsets, [html.rfind("/a.css")]);
    }

    #[test]
    fn urls_joined_in_scripts_stay_as_written_offline() {
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let convert = |script: &str| {
            let mut html = format!("<script>{script}</script>");
            processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, true);
            html["<script>".len()..html.len() - "</script>".len()].to_string()
        };
        for script in [
            "x = '<a href=/about/' + 1 + '>';",
            r#"x = "<a href=/about/"+id+" class=b>";"#,
            "x = '<a href=' + url + '>';",
            r#"x = "<a href="+url+">x</a>";"#,
            "x = '<a href='.concat(url, '>');",
            "x = ['<a href=', url, '>'].join('');",
            r#"x = "<a href=\"/about\">x</a>";"#,
            r"x = '<a href=\'/p/' + id + '\'>x</a>';",
            r"x = '<script src=/js/'+n+'.js><\/script>';",
            "x = '<link rel=preload as=image imagesrcset=/i/'+n+'.png>';",
            r#"a.href = "/p/" + id;"#,
            "a.src='/js/'.concat(n);",
            "x = '<link href=\"/' + n + '\" integrity=sha384-'+ h +' crossorigin='+f('a')+'>';",
            "x = '<link href=\"../a.css\" integrity=sha384-'+ h +' crossorigin='+f('a')+'>';",
        ] {
            assert_eq!(convert(script), script);
        }
        // Complete URLs are still rewritten
        for (script, expected) in [
            ("x = '<a href=/about>x</a>';", "x = '<a href=../about.html>x</a>';"),
            (
                "x = '<a href=/about class=' + c + '>x</a>';",
                "x = '<a href=../about.html class=' + c + '>x</a>';",
            ),
            (
                r#"x = "<a href='/about'>x</a>";"#,
                r#"x = "<a href='../about.html'>x</a>";"#,
            ),
            (r#"a.src = "/js/a.js"; b = 1 + 1;"#, r#"a.src="../js/a.js"; b = 1 + 1;"#),
            ("x = `<a href=\"/p/${id}\">`;", "x = `<a href=\"../p/${id}.html\">`;"),
            (
                r#"x = "<link href='/a.css' integrity=\"sha384-a\" crossorigin=\"anonymous\">";"#,
                r#"x = "<link href='../a.css'>";"#,
            ),
        ] {
            assert_eq!(convert(script), expected, "from {script}");
        }
    }

    #[test]
    fn urls_joined_in_scripts_are_not_crawled() {
        let processor = HtmlProcessor::new(make_config());
        let found = |script: &str| -> Vec<String> {
            found_urls_by_source(&processor, &format!("<script>{script}</script>"))
                .into_iter()
                .map(|(url, _)| url)
                .collect()
        };
        let mut wrong = Vec::new();
        for script in [
            "x = '<a href=' + url + '>';",
            r#"x = "<a href="+url+">x</a>";"#,
            "x = '<a href='.concat(url, '>');",
            "x = ['<a href=', url, '>'].join('');",
            "x = '<a href=/p' + id + '.html>';",
            "x = '<a href=\"/p/' + id + '\">x</a>';",
            r#"x = "<a href=\"/p/" + id + "\">x</a>";"#,
            r#"im.src = "/img/" + "pic";"#,
            "im.src='/img/'.concat(n);",
            "x = '<link rel=stylesheet href=' + url + '>';",
            "x = '<link rel=preload href=/js/a.js?v=' + v + '>';",
            r"x = '<script src=/js/'+n+'.js><\/script>';",
            "x = '<video src=' + url + '></video><audio src=/a/' + n + '></audio>';",
            "x = '<link rel=preload as=image imagesrcset=' + set + '>';",
        ] {
            let urls = found(script);
            if !urls.is_empty() {
                wrong.push(format!("{script} => {urls:?}"));
            }
        }
        assert!(wrong.is_empty(), "nothing should be found: {wrong:#?}");
        // Complete URLs are still found
        for (script, expected) in [
            ("x = '<a href=/about>x</a>';", "/about"),
            ("x = '<a href=/about class=' + c + '>x</a>';", "/about"),
            (r#"x = "<a href='/about'>x</a>";"#, "/about"),
            ("x = '<a href=\"/about\">' + name + '</a>';", "/about"),
            (r#"x = "{\"href\":\"https://example.com/about\"}";"#, "/about"),
            (r#"a.src = "/js/a.js"; b = 1 + 1;"#, "/js/a.js"),
            (r"x = '<script src=/js/a.js><\/script>';", "/js/a.js"),
            ("x = '<link rel=stylesheet href=/a.css>' + y;", "/a.css"),
        ] {
            assert_eq!(found(script), [expected], "from {script}");
        }
        // Also the one that an event handler sets
        assert_eq!(
            found_urls_by_source(&processor, r#"<p onclick="im.src='/img/a.png'">x</p>"#),
            [("/img/a.png".to_string(), UrlSource::InlineScriptSrc)]
        );
    }

    #[test]
    fn a_link_with_a_non_http_scheme_stays_as_written_offline() {
        let processor = HtmlProcessor::new(make_config());
        let mut wrong = Vec::new();
        for page in ["https://example.com/", "https://example.com/blog/"] {
            let page = ParsedUrl::parse(page, None);
            for href in [
                "android-app://com.example/x",
                "ms-windows-store://pdp",
                "web+app:x",
                "ftp://127.0.0.1/x",
                "x-example://open?id=1",
                "sms:?body=x",
                "tel:+15551234567",
                "mailto:info@example.com",
            ] {
                let mut html = format!(r#"<html><head></head><body><a href="{href}">x</a></body></html>"#);
                processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
                if !html.contains(&format!(r#"href="{href}""#)) {
                    wrong.push(format!("{} {href} -> {html}", page.path));
                }
            }
        }
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn a_link_that_only_resembles_a_scheme_is_converted_offline_as_before() {
        // Pins the offline form of values next to the scheme rule: `http:x` (no slash) is left as
        // written, the others are an http URL or a relative path and are converted. For `http:x`
        // that is the crawler's rule, which does not request it either: on an http page a browser
        // follows it as the relative path `x`.
        let processor = HtmlProcessor::new(make_config());
        let mut converted = Vec::new();
        for page in ["https://example.com/", "https://example.com/blog/"] {
            let page = ParsedUrl::parse(page, None);
            for href in ["http:x", "HTTPS://OTHER.EXAMPLE/x", "1:x", "/a:b", "a/b:c"] {
                let mut html = format!(r#"<html><head></head><body><a href="{href}">x</a></body></html>"#);
                processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
                let start = html.find("href=\"").expect("the link") + 6;
                let end = start + html[start..].find('"').expect("the closing quote");
                converted.push(html[start..end].to_string());
            }
        }
        assert_eq!(
            converted,
            [
                "http:x",
                "HTTPS_//OTHER.EXAMPLE_/x.examp",
                "1_x.html",
                "a_b.html",
                "a/b_c.html",
                "http:x",
                "../blog/HTTPS_//OTHER.EXAMPLE_/x.examp",
                "../blog/1_x.html",
                "../a_b.html",
                "../blog/a/b_c.html",
            ]
        );
    }

    #[test]
    fn lazy_loading_image_attributes_are_extracted() {
        // #109: every URL- and srcset-valued image attribute of <img>/<source> is downloaded,
        // also when a lazy attribute comes before `src`.
        let processor = HtmlProcessor::new(make_config());
        let html = r#"<html><body>
<img src="/img/a.gif" data-src="/img/b.jpg" data-lazy-src="/img/c.jpg" data-original="/img/d.jpg"
     srcset="/img/e.jpg 1x, /img/f.jpg 2x" data-srcset="/img/g.jpg 1x, /img/h.jpg 2x" data-lazy-srcset="/img/i.jpg 480w">
<picture>
    <source data-srcset="/img/j.webp" type="image/webp">
    <source srcset="/img/k.webp" type="image/webp">
    <img data-src="/img/l.jpg" src="/img/m.gif" alt="x">
</picture>
</body></html>"#;
        let source = ParsedUrl::parse("https://example.com/", None);
        let found = processor.find_urls(html, &source).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        for expected in [
            "/img/a.gif",
            "/img/b.jpg",
            "/img/c.jpg",
            "/img/d.jpg",
            "/img/e.jpg",
            "/img/f.jpg",
            "/img/g.jpg",
            "/img/h.jpg",
            "/img/i.jpg",
            "/img/j.webp",
            "/img/k.webp",
            "/img/l.jpg",
            "/img/m.gif",
        ] {
            assert!(
                urls.contains(&expected),
                "{expected} should be extracted. Found: {urls:?}"
            );
        }
    }

    #[test]
    fn lazy_src_of_allowed_external_image_is_rewritten() {
        // #109, the reported snippet: with the image domain allowed for static files, `data-src`
        // gets the same local path as `src`.
        let mut config = make_config();
        let allow_static: crate::content_processor::base_processor::DomainAllowFn =
            std::sync::Arc::new(|domain: &str| domain == "images.mystaticfiles.com");
        config.is_domain_allowed_for_static_files = Some(allow_static);
        let processor = HtmlProcessor::new(config);
        let page = ParsedUrl::parse("https://example.com/blog/post/", None);
        let mut html = r#"<html><head></head><body><img
    loading="lazy"
    src="https://images.mystaticfiles.com/aaa.jpg"
    data-src="https://images.mystaticfiles.com/aaa.jpg"
></body></html>"#
            .to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        assert_eq!(
            html.matches(r#""../../_images.mystaticfiles.com/aaa.jpg""#).count(),
            2,
            "src and data-src must both point to the local copy: {html}"
        );
        assert!(!html.contains("https://images.mystaticfiles.com"), "{html}");
    }

    #[test]
    fn lazy_loading_attributes_of_same_domain_images_become_relative() {
        // #109: lazy attributes before or after `src`, `srcset` + `data-srcset` in one tag,
        // single-quoted and unquoted values, absolute same-origin URLs.
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let mut html = r#"<html><head></head><body>
<img data-src="/img/lazy2.jpg" src="/img/ph2.gif" alt="x">
<img src="/img/ph4.gif" data-srcset="/img/lazy4-1x.jpg 1x, /img/lazy4-2x.jpg 2x" srcset="/img/real4-1x.jpg 1x, /img/real4-2x.jpg 2x">
<img data-lazy-src="https://example.com/img/lazy5.jpg" data-original='/img/lazy8.jpg' src=/img/ph5.gif>
<picture><source data-srcset="/img/src6.webp" type="image/webp"><img data-lazy-srcset="/img/lazy6.jpg 480w" src="/img/ph6.gif"></picture>
</body></html>"#
            .to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            r#" data-src="../img/lazy2.jpg""#,
            r#" src="../img/ph2.gif""#,
            r#" data-srcset="../img/lazy4-1x.jpg 1x, ../img/lazy4-2x.jpg 2x""#,
            r#" srcset="../img/real4-1x.jpg 1x, ../img/real4-2x.jpg 2x""#,
            r#" data-lazy-src="../img/lazy5.jpg""#,
            " data-original='../img/lazy8.jpg'",
            " src=../img/ph5.gif>",
            r#" data-srcset="../img/src6.webp""#,
            r#" data-lazy-srcset="../img/lazy6.jpg 480w""#,
            r#" src="../img/ph6.gif""#,
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    /// Inline JS that builds `<img>`/`<source>` markup by string concatenation: the attribute value
    /// ends at the other kind of quote, so it is not a URL (#109).
    const CONCATENATED_IMAGE_MARKUP_IN_SCRIPTS: &[&str] = &[
        r#"$('#x').append('<img src="' + src + '" alt="b">');"#,
        r#"var a = "<img src='" + src + "'>";"#,
        r#"var b = '<source srcset="' + src + ' 2x">';"#,
        r#"var c = '<img src="/img/' + n + '.png">';"#,
    ];

    #[test]
    fn image_markup_concatenated_in_scripts_is_not_crawled() {
        let processor = HtmlProcessor::new(make_config());
        let source = ParsedUrl::parse("https://example.com/blog/", None);
        let mut extracted = Vec::new();
        for script in CONCATENATED_IMAGE_MARKUP_IN_SCRIPTS {
            let html = format!("<html><head></head><body><script>{script}</script></body></html>");
            if let Some(found) = processor.find_urls(&html, &source) {
                let urls: Vec<String> = found.get_urls().values().map(|u| u.url.clone()).collect();
                extracted.push(format!("{script} => {urls:?}"));
            }
        }
        assert!(extracted.is_empty(), "nothing should be extracted: {extracted:#?}");
    }

    #[test]
    fn image_markup_concatenated_in_scripts_is_left_intact() {
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let mut changed = Vec::new();
        for script in CONCATENATED_IMAGE_MARKUP_IN_SCRIPTS {
            let script = format!("<script>{script}</script>");
            let mut html = format!("<html><head></head><body>{script}</body></html>");
            processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
            if !html.contains(&script) {
                changed.push(html);
            }
        }
        assert!(changed.is_empty(), "the scripts must stay unchanged: {changed:#?}");
    }

    #[test]
    fn escaped_image_markup_in_scripts_is_left_intact() {
        // #109: `<img src=\"…\">` inside a JS string is not an attribute value to rewrite; changing
        // it would leave an unescaped quote in the string and break the script.
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let script = r#"<script>var x = "<img src=\"/img/x.jpg\" data-src=\"/img/y.jpg\">", y = "<source srcset=\"/img/z.webp 2x\">";</script>"#;
        let mut html = format!("<html><head></head><body>{script}</body></html>");
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        assert!(html.contains(script), "{html}");
    }

    /// Image tags whose alt/title text holds the other kind of quote and attribute-like text: the
    /// text is one attribute value, nothing in it is an image URL (#109).
    const IMAGES_WITH_ATTRIBUTE_LIKE_TEXT: &str = r#"<html><head></head><body>
<img src="/img/real1.png" alt="Today's diagram: data-original=/img/ghost1.png">
<img src="/img/real2.png" title='The "src=/img/ghost2.png" text'>
<picture><source srcset="/img/real3.webp" title="Today's set: data-srcset=/img/ghost3.webp"></picture>
</body></html>"#;

    #[test]
    fn attribute_like_text_of_images_is_not_crawled() {
        let processor = HtmlProcessor::new(make_config());
        let source = ParsedUrl::parse("https://example.com/blog/", None);
        let found = processor.find_urls(IMAGES_WITH_ATTRIBUTE_LIKE_TEXT, &source).unwrap();
        let mut urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        urls.sort();
        assert_eq!(urls, vec!["/img/real1.png", "/img/real2.png", "/img/real3.webp"]);
    }

    #[test]
    fn attribute_like_text_of_images_is_left_intact() {
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let mut html = IMAGES_WITH_ATTRIBUTE_LIKE_TEXT.to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            r#"<img src="../img/real1.png" alt="Today's diagram: data-original=/img/ghost1.png">"#,
            r#"<img src="../img/real2.png" title='The "src=/img/ghost2.png" text'>"#,
            r#"<source srcset="../img/real3.webp" title="Today's set: data-srcset=/img/ghost3.webp">"#,
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn image_markup_in_a_script_never_hides_the_images_after_the_script() {
        // #109: a quoted value of image markup in a JS string ends with the script at the latest, so
        // an unclosed one does not swallow the image after the script
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let script = r#"<script>var s = '<img alt="' + title;</script>"#;
        let html =
            format!(r#"<html><head></head><body>{script}<p>Text</p><img src="/img/real.png" alt="x"></body></html>"#);
        let found = processor.find_urls(&html, &page).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        assert_eq!(urls, vec!["/img/real.png"]);

        let mut html = html.clone();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [script, r#"<img src="../img/real.png" alt="x">"#] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn image_urls_with_a_greater_than_sign_are_extracted_and_rewritten() {
        // #109: a `>` inside a quoted value does not end the tag
        let processor = HtmlProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/", None);
        let html = r#"<html><head></head><body><img id="t" src="/image?width=200&filter=>10">
<img src="/img/ph.gif" data-src="/lazy?filter=>5" alt="x"> <img alt="Home > Products" src="/img/after.png">
</body></html>"#;
        let found = processor.find_urls(html, &page).unwrap();
        let urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        for expected in [
            "/image?width=200&filter=>10",
            "/lazy?filter=>5",
            "/img/ph.gif",
            "/img/after.png",
        ] {
            assert!(
                urls.contains(&expected),
                "{expected} should be extracted. Found: {urls:?}"
            );
        }

        let stored = |url: &str| {
            OfflineUrlConverter::new(
                page.clone(),
                page.clone(),
                ParsedUrl::parse(url, None),
                None,
                None,
                Some("src"),
            )
            .convert_url_to_relative(false)
        };
        let mut html = html.to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            format!(
                r#"<img id="t" src="{}">"#,
                stored("https://example.com/image?width=200&filter=>10")
            ),
            format!(
                r#" data-src="{}" alt="x">"#,
                stored("https://example.com/lazy?filter=>5")
            ),
            r#"<img alt="Home > Products" src="img/after.png">"#.to_string(),
        ] {
            assert!(html.contains(&expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn lazy_srcset_of_allowed_extensionless_external_images_is_rewritten() {
        // #109: extension-less images on a domain allowed by --allowed-domain-for-external-files are
        // downloaded from lazy srcsets too, so the srcsets point to their local copies
        let mut config = make_config();
        let allow_static: crate::content_processor::base_processor::DomainAllowFn =
            std::sync::Arc::new(|domain: &str| domain == "images.cdn.test");
        config.is_domain_allowed_for_static_files = Some(allow_static);
        let processor = HtmlProcessor::new(config);
        let page = ParsedUrl::parse("https://example.com/blog/", None);
        let mut html = r#"<html><head></head><body>
<img data-src="https://images.cdn.test/one" data-srcset="https://images.cdn.test/two 1x, https://images.cdn.test/three 2x">
<picture><source data-lazy-srcset="https://images.cdn.test/four 1x"><img srcset="https://images.cdn.test/five 2x" src="/ph.gif"></picture>
<img srcset="https://denied.test/six 1x">
</body></html>"#
            .to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            r#" data-src="../_images.cdn.test/one.jpg""#,
            r#" data-srcset="../_images.cdn.test/two.jpg 1x, ../_images.cdn.test/three.jpg 2x""#,
            r#" data-lazy-srcset="../_images.cdn.test/four.jpg 1x""#,
            r#" srcset="../_images.cdn.test/five.jpg 2x""#,
            // a domain not allowed for external files stays online
            r#" srcset="https://denied.test/six 1x""#,
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn force_relative_urls_keeps_links_of_a_page_stored_under_the_www_twin() {
        // #35: when the initial URL redirects to its www twin, the pages are stored under _www.host/
        // and their links stay within that copy
        let mut config = make_config();
        config.force_relative_urls = true;
        let allow_www: crate::content_processor::base_processor::DomainAllowFn =
            std::sync::Arc::new(|domain: &str| domain == "www.example.com");
        config.is_external_domain_allowed_for_crawling = Some(allow_www);
        let processor = HtmlProcessor::new(config);
        let page = ParsedUrl::parse("https://www.example.com/", None);
        let mut html = r#"<html><head><link rel="stylesheet" href="/style.css"></head><body>
<a href="/about">About</a> <a href="https://www.example.com/contact">Contact</a>
<a href="https://example.com/news">News</a> <img srcset="https://www.example.com/img/a.jpg 2x">
</body></html>"#
            .to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            r#"href="style.css""#,
            r#"href="about.html""#,
            r#"href="contact.html""#,
            r#"srcset="img/a.jpg 2x""#,
            // a link to the initial host leads to its redirect record
            r#"href="../news.html""#,
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn force_relative_urls_links_www_and_scheme_variants_to_local_files() {
        // #35: variants of the initial host are the initial host in the offline export
        let mut config = make_config();
        config.force_relative_urls = true;
        let processor = HtmlProcessor::new(config);
        let page = ParsedUrl::parse("https://example.com/", None);
        let mut html = r#"<html><head></head><body>
<a href="http://www.example.com/page1">1</a>
<a href="https://www.example.com/page2">2</a>
<a href="http://example.com/page3">3</a>
<img src="//www.example.com/img/a.jpg" srcset="https://www.example.com/img/b.jpg 2x">
<svg><use xlink:href="https://www.example.com/icons.svg#logo"></use></svg>
<a href="www.example.com/page7">7</a>
</body></html>"#
            .to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [
            r#"href="page1.html""#,
            r#"href="page2.html""#,
            r#"href="page3.html""#,
            r#" src="img/a.jpg""#,
            r#" srcset="img/b.jpg 2x""#,
            // attributes the rewriting passes skip still lose the variant origin
            r#"xlink:href="/icons.svg#logo""#,
            // a scheme-less "www.example.com/…" is a relative path by the URL standard, converted
            // like any other relative path and not treated as the initial host
            r#"href="www.example.com/page7.com""#,
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("_www.example.com"), "{html}");
    }

    #[test]
    fn force_relative_urls_leads_a_redirect_record_to_where_its_target_is_stored() {
        // #35: the crawler fetches a redirect target as it is, not normalized, so the record of /redirect
        // (301 to /landing on the www twin) leads to the twin's copy, and so does the record of /about
        // (301 to its www twin) instead of reloading itself
        let mut config = make_config();
        config.force_relative_urls = true;
        let allow_www: crate::content_processor::base_processor::DomainAllowFn =
            std::sync::Arc::new(|domain: &str| domain == "www.example.com");
        config.is_external_domain_allowed_for_crawling = Some(allow_www);
        let processor = HtmlProcessor::new(config);
        for (record, location, expected) in [
            (
                "https://example.com/redirect",
                "https://www.example.com/landing",
                "url=_www.example.com/landing.html",
            ),
            (
                "https://example.com/about",
                "https://www.example.com/about",
                "url=_www.example.com/about.html",
            ),
        ] {
            let mut html =
                format!(r#"<meta http-equiv="refresh" content="0; url={location}"> Redirecting to {location} ..."#);
            processor.apply_content_changes_for_offline_version(
                &mut html,
                ContentTypeId::Redirect,
                &ParsedUrl::parse(record, None),
                false,
            );
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn force_relative_urls_links_a_page_to_itself_via_its_own_file() {
        // #35: a variant link to the page itself leads to its own file, also when the attribute has
        // spaces around `=` (which the origin-stripping pass does not match)
        let mut config = make_config();
        config.force_relative_urls = true;
        let processor = HtmlProcessor::new(config);
        let page = ParsedUrl::parse("https://example.com/same", None);
        let mut html = r#"<html><body><h1 id="part">Here</h1><a href="https://www.example.com/same#part">compact</a><a href = "https://www.example.com/same#part">spaced</a></body></html>"#.to_string();
        processor.apply_content_changes_for_offline_version(&mut html, ContentTypeId::Html, &page, false);
        for expected in [r#"href="same.html#part">compact"#, r#"href="same.html#part">spaced"#] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn preserved_page_url_depth_counts_its_own_directory() {
        // #55: /docs/guide is stored as docs/guide/index.html, two levels below the export root
        let html = "<html><head></head><body></body></html>";
        let page = ParsedUrl::parse("https://example.com/docs/guide", None);

        let mut config = make_config();
        config.offline_export_preserve_url_structure = true;
        let mut preserved = html.to_string();
        HtmlProcessor::new(config).apply_content_changes_for_offline_version(
            &mut preserved,
            ContentTypeId::Html,
            &page,
            false,
        );
        assert!(preserved.contains("var _SiteOneUrlDepth = 2;"), "{preserved}");

        let mut unpreserved = html.to_string();
        HtmlProcessor::new(make_config()).apply_content_changes_for_offline_version(
            &mut unpreserved,
            ContentTypeId::Html,
            &page,
            false,
        );
        assert!(unpreserved.contains("var _SiteOneUrlDepth = 1;"), "{unpreserved}");
    }

    #[test]
    fn preserved_page_meta_refresh_is_converted_once() {
        // #55: /old-about is stored as old-about/index.html, so its meta refresh to /about leads one
        // level up to about/index.html, once (a second conversion added another ../)
        let mut config = make_config();
        config.offline_export_preserve_url_structure = true;
        let processor = HtmlProcessor::new(config);
        let page = ParsedUrl::parse("https://example.com/old-about", None);
        for (content_type, meta) in [
            (
                ContentTypeId::Html,
                r#"<meta http-equiv="refresh" content="0; url=/about">"#,
            ),
            (
                ContentTypeId::Html,
                r#"<meta http-equiv='refresh' content='0; url=/about'>"#,
            ),
            (
                ContentTypeId::Redirect,
                r#"<meta http-equiv="refresh" content="0; url=https://example.com/about"> Redirecting to https://example.com/about ..."#,
            ),
        ] {
            let mut html = format!("<html><head>{meta}</head><body></body></html>");
            processor.apply_content_changes_for_offline_version(&mut html, content_type, &page, false);
            assert!(html.contains("url=../about/index.html"), "{meta} -> {html}");
        }
    }

    #[test]
    fn trailing_slash_page_url_depth_is_its_storage_depth() {
        // /docs/ is stored as docs/index.html, one level below the export root (also with
        // --offline-export-preserve-url-structure, which stores it at the same place)
        let page = ParsedUrl::parse("https://example.com/docs/", None);
        for preserve in [false, true] {
            let mut config = make_config();
            config.offline_export_preserve_url_structure = preserve;
            let mut html = "<html><head></head><body></body></html>".to_string();
            HtmlProcessor::new(config).apply_content_changes_for_offline_version(
                &mut html,
                ContentTypeId::Html,
                &page,
                false,
            );
            assert!(
                html.contains("var _SiteOneUrlDepth = 1;"),
                "preserve={preserve}: {html}"
            );
        }
    }
}

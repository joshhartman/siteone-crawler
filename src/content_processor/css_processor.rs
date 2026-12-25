// SiteOne Crawler - CssProcessor
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Extracts URLs from CSS url() and @import, and converts for offline use.

use std::ops::Range;

use once_cell::sync::Lazy;
use regex::Regex;

use crate::content_processor::base_processor::{ProcessorConfig, StoredUrlFn, convert_url_to_relative, is_relevant};
use crate::content_processor::content_processor::ContentProcessor;
use crate::content_processor::html_processor::{inline_css, is_inline_css};
use crate::engine::found_url::UrlSource;
use crate::engine::found_urls::FoundUrls;
use crate::engine::parsed_url::ParsedUrl;
use crate::types::ContentTypeId;
use crate::utils;

static RE_CSS_URL: Lazy<Regex> = Lazy::new(|| Regex::new(r#"(?im)url\s*\(\s*["']?([^"')]+)["']?\s*\)"#).unwrap());

static RE_IS_IMAGE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\.(jpg|jpeg|png|gif|webp|avif|svg|ico|tif|bmp)(\?.*|#.*)?$").unwrap());

static RE_IS_FONT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\.(eot|ttf|woff2|woff|otf)(\?.*|#.*)?$").unwrap());

static RE_IS_CSS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\.css(\?.*|#.*)?$").unwrap());

static RE_CSS_URL_OFFLINE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)url\((['"]?)((?:[^'")\s]|\([^)]*\))+)['"]?\)"#).unwrap());

/// The comments (`/* … */`) and strings (`"…"`, `'…'`) of CSS text as byte ranges, in order: a
/// `url(` that starts in one of them is text, not a file the browser loads. A comment without an
/// end runs to the end of the text; a string ends at its closing quote or before a line break. A
/// character after a backslash starts nothing, and neither does anything inside an unquoted
/// `url(…)`: `url(/a/*b.png)` is a URL.
fn css_comments_and_strings(css: &str) -> Vec<Range<usize>> {
    let bytes = css.as_bytes();
    let mut ranges = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                let end = css[at + 2..].find("*/").map_or(bytes.len(), |end| at + 2 + end + 2);
                ranges.push(at..end);
                at = end;
            }
            quote @ (b'"' | b'\'') => {
                let mut end = at + 1;
                while end < bytes.len() && bytes[end] != quote && !matches!(bytes[end], b'\n' | b'\r' | b'\x0C') {
                    // A backslash takes the next character with it, also a line break
                    end += match &bytes[end..] {
                        [b'\\', b'\r', b'\n', ..] => 3,
                        [b'\\', ..] => 2,
                        _ => 1,
                    };
                }
                // With the closing quote, when there is one
                let end = bytes.len().min(end + usize::from(bytes.get(end) == Some(&quote)));
                ranges.push(at..end);
                at = end;
            }
            b'u' | b'U'
                if bytes[at..]
                    .get(..4)
                    .is_some_and(|token| token.eq_ignore_ascii_case(b"url("))
                    && !at.checked_sub(1).is_some_and(|before| {
                        bytes[before].is_ascii_alphanumeric() || matches!(bytes[before], b'-' | b'_')
                    }) =>
            {
                at += 4;
                while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                    at += 1;
                }
                // `url("…")` goes on with its string; an unquoted URL runs to its `)`
                if !matches!(bytes.get(at), Some(b'"' | b'\'')) {
                    while at < bytes.len() && bytes[at] != b')' {
                        at += if bytes[at] == b'\\' { 2 } else { 1 };
                    }
                }
            }
            _ => at += 1,
        }
    }
    ranges
}

pub struct CssProcessor {
    config: ProcessorConfig,
    debug_mode: bool,
    relevant_content_types: Vec<ContentTypeId>,
}

impl CssProcessor {
    pub fn new(config: ProcessorConfig) -> Self {
        Self {
            config,
            debug_mode: false,
            relevant_content_types: vec![ContentTypeId::Html, ContentTypeId::Stylesheet],
        }
    }

    /// Remove unwanted code from CSS based on disable options
    fn remove_unwanted_code_from_css(&self, css: &str) -> String {
        let mut result = css.to_string();

        if !self.config.fonts_enabled {
            result = utils::strip_fonts(&result);
        }
        if !self.config.images_enabled {
            result = utils::strip_images(&result, None);
        }

        result
    }

    /// Adds the `url()` references of `css` to `found_urls`. In CSS (`every_url`: a stylesheet or
    /// the text of a `<style>` element) each one is a file the browser loads, unless it is inside a
    /// comment or a string; one without an image, font or CSS extension counts as an image, and
    /// the URL is taken as written. In other text (a whole HTML page, where the pattern also
    /// matches script and prose) only those with such an extension are kept, read as a capture
    /// (`&amp;` is `&`, a stray quote or trailing `&` is cut off). `in_page` maps the offset of a
    /// URL in `css` to its offset in the page; `None` means the URL is not taken from this text.
    fn add_css_urls(
        &self,
        found_urls: &mut FoundUrls,
        css: &str,
        every_url: bool,
        source_url: &str,
        in_page: impl Fn(usize) -> Option<usize>,
    ) {
        let not_css = if every_url {
            css_comments_and_strings(css)
        } else {
            Vec::new()
        };

        // Find all url() references in CSS
        let mut position = 0;
        while let Some(caps) = RE_CSS_URL.captures_at(css, position) {
            let Some(whole) = caps.get(0) else { break };
            position = whole.end();
            // A match that starts in a comment or a string may run past its end and take a real
            // `url()` with it: the search goes on right after the comment or string.
            let next = not_css.partition_point(|range| range.end <= whole.start());
            if let Some(range) = not_css.get(next).filter(|range| range.start <= whole.start()) {
                position = range.end;
                continue;
            }
            if let Some(m) = caps.get(1) {
                // `url( x )` and `url(" x ")`: the whitespace around the URL is not part of it
                let url = m.as_str().trim_matches(|c: char| c.is_ascii_whitespace());
                if url.is_empty() {
                    continue;
                }
                let is_font = RE_IS_FONT.is_match(url);
                let is_css = RE_IS_CSS.is_match(url);
                if !is_font && !is_css && !RE_IS_IMAGE.is_match(url) {
                    // Not a file to load: `url(var(--x))` is an invalid token, which browsers
                    // ignore, and `@namespace url(…)` only names an XML namespace.
                    let statement = css[..m.start()].rsplit([';', '{', '}']).next().unwrap_or("");
                    let is_namespace = statement.trim_start().to_ascii_lowercase().starts_with("@namespace");
                    if !every_url || url.contains('(') || is_namespace {
                        continue;
                    }
                }
                let is_image = !is_font && !is_css;

                if (self.config.images_enabled && is_image)
                    || (self.config.fonts_enabled && is_font)
                    || (self.config.styles_enabled && is_css)
                {
                    // The URL starts after the whitespace of `url(" x ")`
                    let whitespace = m.as_str().len() - m.as_str().trim_ascii_start().len();
                    if let Some(offset) = in_page(m.start() + whitespace) {
                        if every_url {
                            // CSS has no character references: the URL is taken as written
                            found_urls.add_css_url(url, offset, source_url);
                        } else {
                            found_urls.add_url_with_details(url, offset, None, source_url, UrlSource::CssUrl);
                        }
                    }
                }
            }
        }
    }
}

impl ContentProcessor for CssProcessor {
    fn find_urls(&self, content: &str, source_url: &ParsedUrl) -> Option<FoundUrls> {
        let mut found_urls = FoundUrls::new();
        self.add_css_urls(
            &mut found_urls,
            content,
            false,
            &source_url.get_full_url(true, false),
            Some,
        );
        (found_urls.get_count() > 0).then_some(found_urls)
    }

    fn find_urls_for_content_type(
        &self,
        content: &str,
        content_type: ContentTypeId,
        source_url: &ParsedUrl,
    ) -> Option<FoundUrls> {
        let source_url = source_url.get_full_url(true, false);
        let mut found_urls = FoundUrls::new();
        if content_type == ContentTypeId::Html {
            // The text of each <style> element is CSS and is read as such. The rest of the page is
            // script and other text, so the pass over the whole page leaves the CSS out.
            let css = inline_css(content);
            for part in &css {
                self.add_css_urls(
                    &mut found_urls,
                    &content[part.range.clone()],
                    true,
                    &source_url,
                    |offset| Some(part.range.start + offset),
                );
            }
            self.add_css_urls(&mut found_urls, content, false, &source_url, |offset| {
                (!is_inline_css(&css, offset)).then_some(offset)
            });
        } else {
            let every_url = content_type == ContentTypeId::Stylesheet;
            self.add_css_urls(&mut found_urls, content, every_url, &source_url, Some);
        }
        (found_urls.get_count() > 0).then_some(found_urls)
    }

    fn apply_content_changes_before_url_parsing(
        &self,
        _content: &mut String,
        _content_type: ContentTypeId,
        _url: &ParsedUrl,
    ) {
        // No changes needed before URL parsing in CssProcessor
    }

    fn apply_content_changes_for_offline_version(
        &self,
        content: &mut String,
        _content_type: ContentTypeId,
        url: &ParsedUrl,
        _remove_unwanted_code: bool,
    ) {
        *content = RE_CSS_URL_OFFLINE
            .replace_all(content, |caps: &regex::Captures| {
                let quote = caps.get(1).map_or("", |m| m.as_str());
                let found_url = caps.get(2).map_or("", |m| m.as_str());

                // If data URI, anchor, or non-requestable resource, skip
                if !utils::is_href_for_requestable_resource(found_url) || found_url.starts_with('#') {
                    return caps.get(0).map_or("", |m| m.as_str()).to_string();
                }

                let relative_url = convert_url_to_relative(url, found_url, None, &self.config);
                format!("url({}{}{})", quote, relative_url, quote)
            })
            .to_string();

        *content = self.remove_unwanted_code_from_css(content);
    }

    fn set_stored_url(&mut self, stored_url: StoredUrlFn) {
        self.config.stored_url = Some(stored_url);
    }

    fn is_content_type_relevant(&self, content_type: ContentTypeId) -> bool {
        is_relevant(content_type, &self.relevant_content_types)
    }

    fn get_name(&self) -> &str {
        "CssProcessor"
    }

    fn set_debug_mode(&mut self, debug_mode: bool) {
        self.debug_mode = debug_mode;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_config() -> ProcessorConfig {
        ProcessorConfig::new(ParsedUrl::parse("https://example.com/", None))
    }

    #[test]
    fn test_find_css_urls() {
        let processor = CssProcessor::new(make_config());
        let css = r#"
            body { background: url('/img/bg.jpg'); }
            @font-face { src: url('/fonts/custom.woff2'); }
        "#;
        let source = ParsedUrl::parse("https://example.com/style.css", None);
        let result = processor.find_urls(css, &source);
        assert!(result.is_some());
        assert!(result.unwrap().get_count() >= 2);
    }

    #[test]
    fn css_urls_carry_their_offset() {
        let processor = CssProcessor::new(make_config());
        let css = "a{background:url( '/img/a.png' )}\n@import url(\"/b.css\");";
        let source = ParsedUrl::parse("https://example.com/style.css", None);
        let found = processor.find_urls(css, &source).unwrap();
        for url in ["/img/a.png", "/b.css"] {
            let found_url = found.get_urls().values().find(|u| u.url == url).unwrap();
            assert_eq!(found_url.offset, css.find(url), "{url}");
            assert_eq!(found_url.text, None);
        }
    }

    #[test]
    fn test_find_css_urls_disabled_images() {
        let mut config = make_config();
        config.images_enabled = false;
        let processor = CssProcessor::new(config);
        let css = r#"body { background: url('/img/bg.jpg'); }"#;
        let source = ParsedUrl::parse("https://example.com/style.css", None);
        let result = processor.find_urls(css, &source);
        // Should be None because images are disabled
        assert!(result.is_none());
    }

    fn sorted_urls(found: Option<FoundUrls>) -> Vec<String> {
        let mut urls: Vec<String> = found
            .map(|found| found.get_urls().values().map(|u| u.url.clone()).collect())
            .unwrap_or_default();
        urls.sort();
        urls
    }

    #[test]
    fn every_url_of_css_is_found_but_script_and_text_keep_the_extension_filter() {
        let processor = CssProcessor::new(make_config());
        let css = "a{background:url(bg/pattern)} b{background:url('/img?id=3')} c{cursor:url(x.cur),auto} \
                   d{background:url(data:image/png;base64,AAAA)} e{fill:url(#frag)} f{background:url(about:blank)} \
                   g{background:url(/a.png)} h{background:url(var(--x))} \
                   @namespace svg url(http://www.w3.org/2000/svg); @NAMESPACE url(http://www.w3.org/1999/xhtml);";
        let source = ParsedUrl::parse("https://example.com/css/style.css", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(css, ContentTypeId::Stylesheet, &source)),
            ["/a.png", "/img?id=3", "bg/pattern", "x.cur"]
        );

        // The text of a <style> element is CSS like a stylesheet. Script, a <style> that is the
        // text of a script string, of a <textarea> or of a comment, and prose are not.
        let html = format!(
            "<html><head><style>{css}</style><script>var u = new URL(location.href); \
             var b = URL.createObjectURL(blob); var s = \"<style>a{{background:url(/in-script)}}</style>\";</script>\
             </head><body><div style=\"background:url(bg/inline)\"></div><p>Use url(path-in-prose) in CSS.</p>\
             <textarea><style>a{{background:url(/in-textarea)}}</style></textarea>\
             <!-- <style>a{{background:url(/in-comment)}}</style> --></body></html>"
        );
        let page = ParsedUrl::parse("https://example.com/", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(&html, ContentTypeId::Html, &page)),
            ["/a.png", "/img?id=3", "bg/pattern", "x.cur"]
        );
    }

    #[test]
    fn a_stylesheet_url_without_a_known_extension_counts_as_an_image() {
        let mut config = make_config();
        config.images_enabled = false;
        let processor = CssProcessor::new(config);
        let css = "a{background:url(bg/pattern)} @font-face{src:url(/f.woff2)}";
        let source = ParsedUrl::parse("https://example.com/style.css", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(css, ContentTypeId::Stylesheet, &source)),
            ["/f.woff2"]
        );
    }

    #[test]
    fn a_style_element_url_without_a_known_extension_counts_as_an_image() {
        let html = "<style>a{background:url(bg/pattern)} @font-face{src:url(/f.woff2)}</style>";
        let page = ParsedUrl::parse("https://example.com/", None);
        let urls = |config: ProcessorConfig| {
            sorted_urls(CssProcessor::new(config).find_urls_for_content_type(html, ContentTypeId::Html, &page))
        };
        let mut config = make_config();
        config.images_enabled = false;
        assert_eq!(urls(config), ["/f.woff2"]);
        let mut config = make_config();
        config.fonts_enabled = false;
        assert_eq!(urls(config), ["bg/pattern"]);
    }

    #[test]
    fn urls_of_a_style_element_carry_their_offset_in_the_page() {
        let processor = CssProcessor::new(make_config());
        let html = "<p>\u{e9}</p>\r\n<style>\r\n a{background:url( \"bg/pattern\" )} \
                    b{background:url(\" /img/b.png \")}</style>\r\n<script>var s = \"url( /img/c.png )\";</script>";
        let page = ParsedUrl::parse("https://example.com/", None);
        let found = processor
            .find_urls_for_content_type(html, ContentTypeId::Html, &page)
            .unwrap();
        for url in ["bg/pattern", "/img/b.png", "/img/c.png"] {
            let found_url = found.get_urls().values().find(|u| u.url == url);
            assert_eq!(found_url.and_then(|u| u.offset), html.find(url), "{url}");
        }
    }

    #[test]
    fn a_url_inside_a_comment_or_string_of_a_style_element_is_not_a_url() {
        let processor = CssProcessor::new(make_config());
        // With and without a known extension. The last rule is a data: URL, whose own text
        // holds a `url(`.
        let html = "<style>/* .old{background:url(/img/old)} .older{background:url(/img/older.png)} */\n\
                    a:after{content:\"url(/img/in-string)\"} b:after{content:'url(/img/in-string.png)'}\n\
                    c{background:url(/img/live)}\n\
                    d{background:url(\"data:image/svg+xml,%3Csvg fill='url(%23g)'/%3E\")}</style>";
        let page = ParsedUrl::parse("https://example.com/", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(html, ContentTypeId::Html, &page)),
            ["/img/live"]
        );
    }

    #[test]
    fn css_text_is_not_decoded() {
        // CSS has no character references and a trailing `&` is part of the URL
        let processor = CssProcessor::new(make_config());
        let css =
            "a{background:url(/a.png?x=1&amp;y=2)} b{background:url(/caf&eacute;.png)} c{background:url(/c?x=1&)}";
        let source = ParsedUrl::parse("https://example.com/css/style.css", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(css, ContentTypeId::Stylesheet, &source)),
            ["/a.png?x=1&amp;y=2", "/c?x=1&", "/caf&eacute;.png"]
        );

        // The same in a <style> element. A capture from script text keeps the legacy handling.
        let html = format!("<style>{css}</style><script>el.style.background = \"url(/s.png?x=1&amp;y=2)\";</script>");
        let page = ParsedUrl::parse("https://example.com/", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(&html, ContentTypeId::Html, &page)),
            ["/a.png?x=1&amp;y=2", "/c?x=1&", "/caf&eacute;.png", "/s.png?x=1&y=2"]
        );
    }

    #[test]
    fn css_urls_surrounded_by_whitespace_are_found_without_it() {
        let processor = CssProcessor::new(make_config());
        let css = r#"a { background: url( /img/a.png ); } b { background: url(" /img/b.png "); }
            @font-face { src: url( '/fonts/c.woff2' ), url(	/fonts/d.woff
            ); }"#;
        let source = ParsedUrl::parse("https://example.com/style.css", None);
        let found = processor.find_urls(css, &source).expect("urls found");
        let mut urls: Vec<&str> = found.get_urls().values().map(|u| u.url.as_str()).collect();
        urls.sort();
        assert_eq!(urls, ["/fonts/c.woff2", "/fonts/d.woff", "/img/a.png", "/img/b.png"]);
    }

    #[test]
    fn a_url_inside_a_css_comment_or_string_is_not_a_url() {
        let processor = CssProcessor::new(make_config());
        let css = "/* .old{background:url(/img/old.png)} */\n\
                   a:after{content:\"url(/img/in-string.png)\"} b:after{content:'url(/img/in-single.png)'}\n\
                   c:after{content:\"a\\\"b url(/img/after-escaped-quote.png)\"}\n\
                   /*/ d{background:url(/img/in-slash-comment.png)} */\n\
                   /* url( */ e{background:url(/img/after-comment.png)}\n\
                   f:after{content:\"url(\"} g{background:url(/img/after-string.png)}\n\
                   h{background:url(/img/live.png)}\n\
                   /* i{background:url(/img/unterminated.png)}";
        let source = ParsedUrl::parse("https://example.com/css/style.css", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(css, ContentTypeId::Stylesheet, &source)),
            ["/img/after-comment.png", "/img/after-string.png", "/img/live.png"]
        );
    }

    #[test]
    fn what_only_looks_like_a_css_comment_or_string_hides_no_url() {
        let processor = CssProcessor::new(make_config());
        // Each line would hide its `after-…` URL up to the last comment or string of the line
        // if the first thing on it were read as the start of a comment or of a string.
        let css = "a{background:url(\"/img/double.png\")} b{background:url( '/img/single.png' )}\n\
                   c{background:url(/img/a/*b.png)} d{background:url(/img/after-url.png)} /* x */\n\
                   e{background:URL(/img/c/*d.png)} f{background:url(/img/after-upper-url.png)} /* x */\n\
                   g{background:url(/img/it's.png)} h{background:url(/img/after-bad-url.png)} i:after{content:'x'}\n\
                   j:after{content:\"/*\"} k{background:url(/img/after-string.png)} /* x */\n\
                   /**/ l{background:url(/img/after-empty-comment.png)} /* x */\n\
                   .m\\:content-\\[\\'\\'\\]:after{content:''} n{background:url(/img/after-escape.png)} o:after{content:'x'}\n\
                   p:after{content:\"not closed\n\
                   q{background:url(/img/after-line-break.png)} r:after{content:\"x\"}";
        let source = ParsedUrl::parse("https://example.com/css/style.css", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(css, ContentTypeId::Stylesheet, &source)),
            [
                "/img/a/*b.png",
                "/img/after-bad-url.png",
                "/img/after-empty-comment.png",
                "/img/after-escape.png",
                "/img/after-line-break.png",
                "/img/after-string.png",
                "/img/after-upper-url.png",
                "/img/after-url.png",
                "/img/c/*d.png",
                "/img/double.png",
                "/img/single.png",
            ]
        );
    }

    #[test]
    fn css_urls_after_a_comment_and_a_string_carry_their_offset() {
        let processor = CssProcessor::new(make_config());
        let css = "/* caf\u{e9} url(/img/old.png) */\r\na{background:url( '/img/a.png' )}\r\n\
                   b:after{content:\"\u{e9} url(/img/in-string.png)\"}\r\n@import url(\"/b.css\");";
        let source = ParsedUrl::parse("https://example.com/style.css", None);
        let found = processor
            .find_urls_for_content_type(css, ContentTypeId::Stylesheet, &source)
            .unwrap();
        for url in ["/img/a.png", "/b.css"] {
            let found_url = found.get_urls().values().find(|u| u.url == url).unwrap();
            assert_eq!(found_url.offset, css.find(url), "{url}");
        }
    }

    #[test]
    fn comments_and_strings_of_css_text_are_found_as_byte_ranges() {
        let css = "a{b:\"x\\\"y\"} /* c \"d\" */ e{f:url( \"g\" )} h{i:url(/j/*k)} l{m:'n\r\n o} /**/ p \
                   /*/ q */ r{s:\"t\\\r\nu\"} \\\" v /* w";
        let slices: Vec<&str> = css_comments_and_strings(css)
            .into_iter()
            .map(|range| &css[range])
            .collect();
        assert_eq!(
            slices,
            [
                "\"x\\\"y\"",
                "/* c \"d\" */",
                "\"g\"",
                "'n",
                "/**/",
                "/*/ q */",
                "\"t\\\r\nu\"",
                "/* w"
            ]
        );
    }

    #[test]
    fn a_url_inside_a_script_string_of_a_page_is_still_found() {
        // The pass over a whole page reads script text, where a string is not a CSS string
        let processor = CssProcessor::new(make_config());
        let html = "<script>el.style.background = \"url(/img/hero.jpg)\";</script>";
        let page = ParsedUrl::parse("https://example.com/", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(html, ContentTypeId::Html, &page)),
            ["/img/hero.jpg"]
        );
    }

    #[test]
    fn a_stylesheet_url_with_a_non_http_scheme_stays_as_written_offline() {
        let processor = CssProcessor::new(make_config());
        let stylesheet = ParsedUrl::parse("https://example.com/css/style.css", None);
        let convert = |url: &str| {
            let mut css = format!("a{{background:url({url})}}");
            processor.apply_content_changes_for_offline_version(
                &mut css,
                ContentTypeId::Stylesheet,
                &stylesheet,
                false,
            );
            css["a{background:url(".len()..css.len() - 2].to_string()
        };
        // An http URL or a relative path is converted; `1:x` has no scheme (a scheme starts with a letter)
        assert_eq!(
            ["HTTPS://OTHER.EXAMPLE/x", "1:x", "/a:b", "a/b:c"].map(convert),
            [
                "../css/HTTPS_//OTHER.EXAMPLE_/x.examp",
                "../css/1_x.html",
                "../a_b.html",
                "../css/a/b_c.html"
            ]
        );
        let as_written = [
            "android-app://com.example/x",
            "web+app:x",
            "ftp://127.0.0.1/x",
            "data:image/png;base64,AAAA",
            "http:x",
            "#frag",
        ];
        assert_eq!(as_written.map(convert), as_written);
    }
}

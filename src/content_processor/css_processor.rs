// SiteOne Crawler - CssProcessor
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Extracts URLs from CSS url() and @import, and converts for offline use.

use std::ops::Range;

use once_cell::sync::Lazy;
use regex::Regex;

use crate::content_processor::base_processor::{
    ProcessorConfig, StoredUrlFn, convert_url_to_relative, is_relevant, is_stored_as_file, is_stored_as_image,
};
use crate::content_processor::content_processor::ContentProcessor;
use crate::content_processor::html_processor::{InlineCss, inline_css, is_inline_css, may_hold_url};
use crate::engine::found_url::{UrlSource, decode_attribute_value};
use crate::engine::found_urls::FoundUrls;
use crate::engine::parsed_url::ParsedUrl;
use crate::types::ContentTypeId;
use crate::utils;

/// A `url()` the crawl reads: group 1 is the URL. Inside the parentheses only ASCII whitespace is
/// whitespace (CSS syntax): a non-breaking space after `url(` is the start of the URL.
static RE_CSS_URL: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?im)url\s*\([ \t\n\r\x0C]*["']?([^"')]+)["']?[ \t\n\r\x0C]*\)"#).unwrap());

static RE_IS_IMAGE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\.(jpg|jpeg|png|gif|webp|avif|svg|ico|tif|bmp)(\?.*|#.*)?$").unwrap());

static RE_IS_FONT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\.(eot|ttf|woff2|woff|otf)(\?.*|#.*)?$").unwrap());

static RE_IS_CSS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\.css(\?.*|#.*)?$").unwrap());

/// A `url()` the offline export rewrites: group 2 is the URL, groups 1 and 3 are what stands
/// before and after it. ASCII whitespace may stand between the parenthesis and the quote or an
/// unquoted URL (CSS syntax); inside the quotes it is part of the string, and the URL parser
/// strips it from both ends. It is not `\s`: a non-breaking space is part of the URL, as it is
/// for the crawl (`RE_CSS_URL`).
static RE_CSS_URL_OFFLINE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r#"(?i)(url\([ \t\n\r\x0C]*['"]?[ \t\n\r\x0C]*)((?:[^'") \t\n\r\x0C]|\([^)]*\))+)([ \t\n\r\x0C]*['"]?[ \t\n\r\x0C]*\))"#,
    )
    .unwrap()
});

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

/// Whether the `url(` at `at` stands in an `@namespace` statement. The statement starts after the
/// last `;`, `{` or `}` that is not in a comment or a string (`before`: those of
/// `css_comments_and_strings` that end before `at`), and comments may stand before its first word.
fn is_namespace_statement(css: &str, before: &[Range<usize>], at: usize) -> bool {
    let bytes = css.as_bytes();
    let mut not_css = before.iter().rev().peekable();
    let mut start = at;
    while start > 0 {
        if let Some(range) = not_css.next_if(|range| range.end >= start) {
            start = range.start;
        } else if matches!(bytes[start - 1], b';' | b'{' | b'}') {
            break;
        } else {
            start -= 1;
        }
    }
    let mut statement = css[start..at].trim_start();
    while let Some((_, rest)) = statement
        .strip_prefix("/*")
        .and_then(|comment| comment.split_once("*/"))
    {
        statement = rest.trim_start();
    }
    statement
        .get(..10)
        .is_some_and(|word| word.eq_ignore_ascii_case("@namespace"))
}

/// The CSS of a `style` attribute written with character references: `raw` decoded once, as the
/// HTML parser decodes an attribute value, and where the text after each reference starts, in the
/// CSS and in `raw`. A reference starts at `&` and ends before the next one, so `raw` is decoded
/// piece by piece, and the text of a piece after its reference is the unchanged end of the piece.
/// A piece also starts at each `\r` and at each NUL: the parser would turn CR LF into LF and a
/// NUL into U+FFFD, and both kept as written keep the offsets after them right.
fn decode_style_attribute(raw: &str) -> (String, Vec<(usize, usize)>) {
    let mut css = String::with_capacity(raw.len());
    let mut after_reference = Vec::new();
    let mut start = 0;
    for end in raw
        .match_indices(['&', '\r', '\0'])
        .map(|(at, _)| at)
        .chain([raw.len()])
    {
        let piece = &raw[start..end];
        let decoded = decode_attribute_value(piece);
        let mut tail = (piece.bytes().rev().zip(decoded.bytes().rev()))
            .take_while(|(written, read)| written == read)
            .count();
        if decoded != piece {
            // The character of the reference is not text after it, also when the reference ends
            // with that character (`&#59;` is `;`)
            tail = tail.min(decoded.len() - decoded.chars().next().map_or(0, char::len_utf8));
        }
        css.push_str(&decoded);
        after_reference.push((css.len() - tail, end - tail));
        start = end;
    }
    (css, after_reference)
}

/// Where the offset `in_css` of the CSS of a `style` attribute is in the attribute value as
/// written (`after_reference` as returned by `decode_style_attribute`).
fn offset_as_written(after_reference: &[(usize, usize)], in_css: usize) -> usize {
    let pieces_before = after_reference.partition_point(|(start, _)| *start <= in_css);
    pieces_before
        .checked_sub(1)
        .map_or(in_css, |i| after_reference[i].1 + (in_css - after_reference[i].0))
}

/// Where the URL `found_url`, found at `found` in the CSS of a `style` attribute, is written in
/// the attribute value `written` (`after_reference` as returned by `decode_style_attribute`).
/// `None` when the offsets do not lead to a part of the value that decodes to this URL, as
/// `decode_style_attribute` decodes it: what is replaced there would not be the URL, so it stays
/// as written.
fn url_as_written(
    written: &str,
    after_reference: &[(usize, usize)],
    found: &Range<usize>,
    found_url: &str,
) -> Option<Range<usize>> {
    let as_written = offset_as_written(after_reference, found.start)..offset_as_written(after_reference, found.end);
    // `get` is `None` out of the value, for an end before the start and inside a character
    let url = written.get(as_written.clone())?;
    (decode_style_attribute(url).0 == found_url).then_some(as_written)
}

/// Where the URLs that the offline export rewrites stand in `text`, in order, found as the crawl
/// finds them (`CssProcessor::add_css_urls`). In CSS (`is_css`: a stylesheet, the text of a
/// `<style>` element or the decoded value of a `style` attribute) that is the URL of every
/// `url()` outside its comments and strings, in other text (a whole HTML page, where the pattern
/// also matches script and prose) only one with an image, font or CSS extension. There a `url()`
/// may also name another file that the export stored for another reference (`is_stored_file`).
fn offline_urls(text: &str, is_css: bool, is_stored_file: impl Fn(&str) -> bool) -> Vec<Range<usize>> {
    let not_css = if is_css {
        css_comments_and_strings(text)
    } else {
        Vec::new()
    };

    let mut urls = Vec::new();
    let mut position = 0;
    while let Some(caps) = RE_CSS_URL_OFFLINE.captures_at(text, position) {
        let (Some(whole), Some(found)) = (caps.get(0), caps.get(2)) else {
            break;
        };
        position = whole.end();
        // As in `add_css_urls`: a match that starts in a comment or a string is text, and the
        // search goes on right after the comment or string, where a real `url()` may stand
        let next = not_css.partition_point(|range| range.end <= whole.start());
        if let Some(range) = not_css.get(next).filter(|range| range.start <= whole.start()) {
            position = range.end;
            continue;
        }
        let found_url = found.as_str();

        // If data URI, anchor, or non-requestable resource, skip
        if !utils::is_href_for_requestable_resource(found_url) || found_url.starts_with('#') {
            continue;
        }

        // Script and other text: `el.style.background = "url(/img/hero.jpg)"` is a file the
        // crawl requests, `new URL(location.href)` is not
        let has_known_extension =
            RE_IS_IMAGE.is_match(found_url) || RE_IS_FONT.is_match(found_url) || RE_IS_CSS.is_match(found_url);
        // `url(` as CSS writes it, not the end of a longer name: `getUrl("/page")` and
        // `new URL("/page")` are calls of script
        let is_url_token = || {
            text[whole.start()..].starts_with("url(")
                && !text[..whole.start()].ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        };
        if is_css || has_known_extension || (is_url_token() && is_stored_file(found_url)) {
            urls.push(found.range());
        }
    }
    urls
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

    /// Adds the `url()` references of `css` to `found_urls`. In CSS (`every_url`: a stylesheet, the
    /// text of a `<style>` element or the decoded value of a `style` attribute) each one is a file
    /// the browser loads, unless it is inside a comment or a string; one without an image, font or
    /// CSS extension counts as an image, and the URL is taken as written. In other text (a whole
    /// HTML page, where the pattern also matches script and prose) only those with such an
    /// extension are kept, read as a capture (`&amp;` is `&`, a stray quote or trailing `&` is cut
    /// off). `of_a_page`: the CSS is that of a page, not a stylesheet; there a URL without such an
    /// extension that holds a backslash is left out. `in_page` maps the offset of a URL in `css`
    /// to its offset in the page; `None` means the URL is not taken from this text.
    fn add_css_urls(
        &self,
        found_urls: &mut FoundUrls,
        css: &str,
        every_url: bool,
        of_a_page: bool,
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
                    if !every_url || url.contains('(') || is_namespace_statement(css, &not_css[..next], whole.start()) {
                        continue;
                    }
                    // A backslash is a CSS escape, which this code does not decode, and the URL
                    // parser would read it as a slash: `/\host/x` would be requested from another
                    // host. In the CSS of a page such a URL is left out. A stylesheet keeps it:
                    // `url(/img/a\ b)` is read right there (`\ ` is a space).
                    if of_a_page && url.contains('\\') {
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
            // A page that cannot hold a `url()` is not searched for its CSS: that search is most
            // of the time a page spends here, and all workers wait for it
            if !may_hold_url(content) {
                return None;
            }
            // The text of each <style> element and the value of each style attribute is CSS and is
            // read as such. The rest of the page is script and other text, so the pass over the
            // whole page leaves the CSS out.
            let css = inline_css(content);
            for part in &css {
                let written = &content[part.range.clone()];
                if part.is_attribute && written.contains('&') {
                    // An attribute value is CSS once its character references are decoded
                    let (decoded, after_reference) = decode_style_attribute(written);
                    self.add_css_urls(&mut found_urls, &decoded, true, true, &source_url, |offset| {
                        Some(part.range.start + offset_as_written(&after_reference, offset))
                    });
                } else {
                    self.add_css_urls(&mut found_urls, written, true, true, &source_url, |offset| {
                        Some(part.range.start + offset)
                    });
                }
            }
            self.add_css_urls(&mut found_urls, content, false, true, &source_url, |offset| {
                (!is_inline_css(&css, offset)).then_some(offset)
            });
        } else {
            let every_url = content_type == ContentTypeId::Stylesheet;
            self.add_css_urls(&mut found_urls, content, every_url, false, &source_url, Some);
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
        content_type: ContentTypeId,
        url: &ParsedUrl,
        _remove_unwanted_code: bool,
    ) {
        // In a page the rewrite follows what the crawl finds there (`find_urls_for_content_type`):
        // the CSS of the page is read part by part, the rest of it as script and other text
        let is_page = content_type == ContentTypeId::Html;
        let css = if is_page {
            inline_css(content)
        } else {
            vec![InlineCss {
                range: 0..content.len(),
                is_attribute: false,
            }]
        };

        // `requested` is `found_url` as the crawl read it, which the lookup of stored files knows
        let relative = |found_url: &str, requested: &str| {
            // A target stored as an image has the file name of an `<img src>` target, also
            // when its URL has no extension (`img/pattern.jpg`)
            let attribute = is_stored_as_image(url, requested, &self.config).then_some("src");
            convert_url_to_relative(url, found_url, attribute, &self.config)
        };

        // Only the URL is replaced: the `url(` as written, the quotes and the whitespace stay
        let mut urls: Vec<(Range<usize>, String)> = Vec::new();
        for part in &css {
            let written = &content[part.range.clone()];
            // An attribute value is CSS once its character references are decoded
            let decoded = (part.is_attribute && written.contains('&')).then(|| decode_style_attribute(written));
            let css_text = decoded.as_ref().map_or(written, |(css_text, _)| css_text.as_str());
            for mut found in offline_urls(css_text, true, |_| false) {
                let found_url = &css_text[found.clone()];
                let mut relative_url = relative(found_url, found_url);
                if let Some((_, after_reference)) = &decoded {
                    // The URL is replaced where it is written, escaped for an attribute value
                    // (a `>` would end the tag of an unquoted one), and one that the conversion
                    // leaves as it is stays as it is written
                    if relative_url == found_url {
                        continue;
                    }
                    let Some(as_written) = url_as_written(written, after_reference, &found, found_url) else {
                        continue;
                    };
                    relative_url = relative_url
                        .replace('&', "&amp;")
                        .replace('"', "&quot;")
                        .replace('\'', "&#39;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;");
                    found = as_written;
                }
                let in_page = part.range.start + found.start..part.range.start + found.end;
                urls.push((in_page, relative_url));
            }
        }
        if is_page {
            // Script and other text: there the crawl read `&amp;` and `&#38;` as `&`, as
            // `convert_url_to_relative` does, and stored the target under that URL. In CSS
            // `&amp;` is literal.
            let requested = |found_url: &str| found_url.replace("&#38;", "&").replace("&amp;", "&");
            let is_stored_file = |found_url: &str| is_stored_as_file(url, &requested(found_url), &self.config);
            for found in offline_urls(content, false, is_stored_file) {
                if !is_inline_css(&css, found.start) {
                    let found_url = &content[found.clone()];
                    let relative_url = relative(found_url, &requested(found_url));
                    urls.push((found, relative_url));
                }
            }
            urls.sort_by_key(|(found, _)| found.start);
        }

        let mut rewritten = String::with_capacity(content.len());
        let mut copied = 0;
        for (found, relative_url) in urls {
            // A `url(` of other text that is closed only inside CSS has taken that CSS with it
            if found.start < copied {
                continue;
            }
            rewritten.push_str(&content[copied..found.start]);
            rewritten.push_str(&relative_url);
            copied = found.end;
        }
        rewritten.push_str(&content[copied..]);

        *content = self.remove_unwanted_code_from_css(&rewritten);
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

        // The text of a <style> element and the value of a style attribute are CSS like a
        // stylesheet. Script, a <style> that is the text of a script string, of a <textarea> or
        // of a comment, and prose are not.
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
            ["/a.png", "/img?id=3", "bg/inline", "bg/pattern", "x.cur"]
        );
    }

    #[test]
    fn a_namespace_url_is_not_a_file_whatever_stands_before_its_statement() {
        let processor = CssProcessor::new(make_config());
        // A comment before the statement, also one that holds `;`, `{` or `}`, is not part of
        // it, and neither is a `;` inside a string. The last three lines are files to load.
        let css = "@charset \"UTF-8\";\n/* XML namespaces; keep {these} */\n@namespace url(http://ns.example/after-comment);\n\
                   /* a comment first */ @namespace svg url(http://ns.example/svg);\n\
                   @import \"a;b.css\"; /* c */ /* d */\n @namespace x url(/ns/after-string);\n\
                   @namespace/* c */y url(/ns/comment-inside); @namespace url(/ns/plain); @NAMESPACE z url(/ns/upper);\n\
                   a{background:url(/img/after-namespace)} b:after{content:\";@namespace \" url(/img/after-string)}\n\
                   /* ;@namespace */ @import url(/styles/after-comment);\n\
                   /* @namespace */ c{background:url(/img/in-rule)}";
        let files = [
            "/img/after-namespace",
            "/img/after-string",
            "/img/in-rule",
            "/styles/after-comment",
        ];
        let source = ParsedUrl::parse("https://example.com/css/style.css", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(css, ContentTypeId::Stylesheet, &source)),
            files
        );

        // The same in a <style> element
        let page = ParsedUrl::parse("https://example.com/", None);
        let html = format!("<style>{css}</style>");
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(&html, ContentTypeId::Html, &page)),
            files
        );

        // And in a style attribute, as written and decoded, where an at-rule is no declaration
        let html = "<div style=\"/* c */ @namespace url(/ns/attr)\"></div>\
                    <div style=\"/* a;b */ @namespace url(/ns/attr-semicolon); background:url(/img/attr)\"></div>\
                    <div style=\"/* &quot;;&quot; */ @namespace url(/ns/attr-decoded)\"></div>";
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(html, ContentTypeId::Html, &page)),
            ["/img/attr"]
        );
    }

    #[test]
    fn a_page_or_style_attribute_without_the_letters_of_url_is_not_read_but_a_reference_counts() {
        let processor = CssProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/", None);
        let urls = |html: &str| sorted_urls(processor.find_urls_for_content_type(html, ContentTypeId::Html, &page));
        assert_eq!(
            urls("<p style=\"font-family:&quot;Open Sans&quot;;color:rgb(0,0,0)\">x</p><style>a{color:red}</style>"),
            Vec::<String>::new()
        );
        // `&#117;` is `u` once the attribute value is decoded, and `URL (` is read as before
        assert_eq!(
            urls("<p style=\"background:&#117;rl(/a);color:rgb(0,0,0)\">x</p>"),
            ["/a"]
        );
        assert_eq!(
            urls(
                "<p style=\"font-family:&quot;A&quot;;background:URL (/b)\">x</p><style>a{background:Url(/c)}</style>"
            ),
            ["/b", "/c"]
        );
    }

    #[test]
    fn css_inside_a_template_keeps_the_extension_filter() {
        // Nothing in a <template> is loaded until a script uses it, and a placeholder in it is
        // no URL: its text is read like script and other text
        let processor = CssProcessor::new(make_config());
        let html = "<template><style>a{background:url(/tpl/style-noext)} b{background:url(/tpl/style.png)}</style>\
                    <div style=\"background:url(__IMG__)\"></div><div style=\"background:url(/tpl/attr.png)\"></div>\
                    </template><div style=\"background:url(/live/attr-noext)\"></div>";
        let page = ParsedUrl::parse("https://example.com/", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(html, ContentTypeId::Html, &page)),
            ["/live/attr-noext", "/tpl/attr.png", "/tpl/style.png"]
        );
    }

    #[test]
    fn a_style_in_inline_svg_written_with_a_reference_is_read_like_script_and_other_text() {
        // The browser decodes the character references of a <style> in inline SVG. Read as a
        // capture, `&amp;` and `&#38;` are `&`, and only a known extension counts. A CDATA
        // section, a <style> without `&` and an HTML <style> are CSS as written.
        let processor = CssProcessor::new(make_config());
        let html = "<svg><style>a{fill:url(/svg/amp.png?x=1&amp;y=2)} b{fill:url(/svg/num.png?x=1&#38;y=2)} \
                    c{fill:url(/svg/noext?x=1&amp;y=2)} @import url(\"/svg/imp.css?family=A&amp;display=swap\");</style>\
                    </svg><svg><style><![CDATA[d{fill:url(/svg/cdata.png?x=1&amp;y=2)} \
                    e{fill:url(/svg/cdata-noext?x=1&amp;y=2)}]]></style><style>f{fill:url(/svg/plain-noext)}</style></svg>\
                    <style>g{background:url(/html/amp.png?x=1&amp;y=2)} h{background:url(/html/noext?x=1&amp;y=2)}</style>";
        let page = ParsedUrl::parse("https://example.com/", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(html, ContentTypeId::Html, &page)),
            [
                "/html/amp.png?x=1&amp;y=2",
                "/html/noext?x=1&amp;y=2",
                "/svg/amp.png?x=1&y=2",
                "/svg/cdata-noext?x=1&amp;y=2",
                "/svg/cdata.png?x=1&amp;y=2",
                "/svg/imp.css?family=A&display=swap",
                "/svg/num.png?x=1&y=2",
                "/svg/plain-noext",
            ]
        );

        // The offline export follows: in the first <style> only what the crawl requests there
        // is rewritten (`&#` is no URL of other text for the export, as before)
        assert_eq!(
            offline(ContentTypeId::Html, "https://example.com/", html),
            "<svg><style>a{fill:url(svg/amp.a4c591bad0.png)} b{fill:url(/svg/num.png?x=1&#38;y=2)} \
             c{fill:url(/svg/noext?x=1&amp;y=2)} @import url(\"svg/imp.5f420c130a.css\");</style>\
             </svg><svg><style><![CDATA[d{fill:url(svg/cdata.a4c591bad0.png)} \
             e{fill:url(svg/cdata-noext.a4c591bad0.html)}]]></style><style>f{fill:url(svg/plain-noext.html)}</style></svg>\
             <style>g{background:url(html/amp.a4c591bad0.png)} h{background:url(html/noext.a4c591bad0.html)}</style>"
        );
    }

    #[test]
    fn an_extensionless_url_with_a_backslash_in_the_css_of_a_page_is_not_requested() {
        // A backslash is a CSS escape, which is not decoded here, and the URL parser would read
        // `/\shop.example/x` as a URL on another host
        let processor = CssProcessor::new(make_config());
        let page = ParsedUrl::parse("https://example.com/", None);
        let html = |extension: &str| {
            format!(
                "<style>a{{background:url(/\\shop.example/img/style{extension})}} \
                 b{{background:url(\"\\/shop.example/img/quoted{extension}\")}} c{{background:url(/img/sp\\ ace{extension})}} \
                 d{{background:url (\\\n/shop.example/img/newline{extension}?q=1)}}</style>\
                 <div style=\"background:url(/\\shop.example/img/attr{extension})\"></div>\
                 <div style=\"font-family:&quot;A&quot;;background:url(/\\shop.example/img/decoded{extension}),\
                 url(&#92;/shop.example/img/reference{extension})\"></div>\
                 <div style=\"background:url(/img/live{extension})\"></div>"
            )
        };
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(&html("-noext"), ContentTypeId::Html, &page)),
            ["/img/live-noext"]
        );
        // With an image, font or CSS extension the URL is read as it always was
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(&html(".png"), ContentTypeId::Html, &page)),
            [
                "/\\shop.example/img/attr.png",
                "/\\shop.example/img/decoded.png",
                "/\\shop.example/img/style.png",
                "/img/live.png",
                "/img/sp%20ace.png",
                "\\\n/shop.example/img/newline.png?q=1",
                "\\/shop.example/img/quoted.png",
                "\\/shop.example/img/reference.png",
            ]
        );
        // And so is the URL of a stylesheet: `\ ` is an escaped space
        let css = "a{background:url(/img/sp\\ ace)} b{background:url(\"/img/q\\ sp\")}";
        let stylesheet = ParsedUrl::parse("https://example.com/css/style.css", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(css, ContentTypeId::Stylesheet, &stylesheet)),
            ["/img/q%20sp", "/img/sp%20ace"]
        );
    }

    #[test]
    fn a_style_attribute_is_read_from_its_decoded_value() {
        let processor = CssProcessor::new(make_config());
        // The HTML parser decodes the character references of the value once, then it is CSS
        let html = concat!(
            "<div style=\"background:url(&quot;/a.png&quot;)\"></div>",
            "<div STYLE='background:url(\"/b/pattern\")'></div>",
            "<div style=\"background:url(/c?x=1&amp;y=2)\"></div>",
            "<div style=\"background:url(/d?x=1&amp;amp;y=2)\"></div>",
            "<div style=\"background:url(/e.png?x=1&copy=2)\"></div>",
            "<div style=\"background:url(/caf&eacute;)\"></div>",
            "<div style=\"background:url(&#39;/f g&#39;)\"></div>",
            "<div style=background:url(bg/inline)></div>",
            "<div style=\"background:url(/first)\" style=\"background:url(/second)\"></div>",
            // A comment and a string of the decoded CSS hold no URL
            "<div style=\"/* url(/in-css-comment) */ content:&quot;url(/in-css-string)&quot;\"></div>",
            // Not files to load
            "<div style=\"fill:url(#frag);background:url(data:image/png;base64,AAAA);mask:url(var(--u));\
             a:url();b:url( );c:url('');d:url(&quot;&quot;)\"></div>",
            // The text of a <style> element is not decoded: a browser requests this broken URL too
            "<style>a{background:url(&quot;/g&quot;)}</style>",
            // Not a style attribute of a start tag
            "<div data-style=\"background:url(/in-data-style)\"></div>",
            "<div style=\"color:red\" style=\"background:url(/after-first)\"></div>",
            "<p>style=\"background:url(/in-text)\"</p>",
            "<script>var s = \"<div style=\\\"background:url(/in-script)\\\"></div>\"; \
             var t = '<div style=\"background:url(/in-script-string)\"></div>';</script>",
            "<textarea><div style=\"background:url(/in-textarea)\"></div></textarea>",
            "<!-- <div style=\"background:url(/in-comment)\"></div> -->",
        );
        let page = ParsedUrl::parse("https://example.com/", None);
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(html, ContentTypeId::Html, &page)),
            [
                "&quot;/g&quot;",
                "/a.png",
                "/b/pattern",
                "/c?x=1&y=2",
                "/caf\u{e9}",
                "/d?x=1&amp;y=2",
                "/e.png?x=1&copy=2",
                "/f%20g",
                "/first",
                "bg/inline",
            ]
        );
    }

    #[test]
    fn a_style_attribute_decoded_piece_by_piece_is_the_value_decoded_as_a_whole() {
        for raw in [
            // Named and numeric references
            "background:url(&quot;/a.png&quot;)",
            "background:url(&#39;/a.png&#x27;)",
            "font-family:&quot;caf&eacute;\u{e9}&nbsp;&quot;",
            // Decoded once
            "background:url(/d?x=1&amp;amp;y=2)",
            // A legacy name without a semicolon: no reference before `=`, one at the end
            "background:url(/e.png?x=1&copy=2)",
            "background:url(/e.png?x=1&copy",
            // A reference at the very start and at the very end, and adjacent ones
            "&quot;x&quot;",
            "&amp;&lt;&#62;&amp&amp;",
            // References that are two characters, or whose character is their own last one
            "&NotEqualTilde;&fjlig;",
            "&#59;x&#x32",
            // No reference
            "background:url(/plain.png)",
            "a & b &",
            "&unknown;&;&#;&#x;",
            "content:'x';\r\n background:url(/f.png)",
        ] {
            assert_eq!(decode_style_attribute(raw).0, decode_attribute_value(raw), "{raw:?}");
        }
        // The one difference: the HTML parser turns CR LF into LF, and here the line break stays
        // as written (both are a line break in CSS), so that the offsets after it stay right
        let raw = "content:&quot;x&quot;;\r\n background:url(/f.png?x=1&amp;y=2);\r\n color:red";
        assert_eq!(
            decode_style_attribute(raw).0.replace("\r\n", "\n"),
            decode_attribute_value(raw)
        );
        assert!(decode_style_attribute(raw).0.contains("\r\n"));
        // And a NUL stays a NUL, where the HTML parser gives U+FFFD: a piece is decoded without
        // it, so that only the reference at its start changes
        for raw in [
            "x:&quot;&quot;;background:url(/a.png)\0",
            "a:&amp;\0\0 url(/a.png?x=1&amp;y=2\0)\0&lt;",
            "\0&amp;\0",
        ] {
            assert_eq!(
                decode_style_attribute(raw).0.replace('\0', "\u{FFFD}"),
                decode_attribute_value(raw),
                "{raw:?}"
            );
            assert_eq!(
                decode_style_attribute(raw).0.matches('\0').count(),
                raw.matches('\0').count()
            );
        }
    }

    #[test]
    fn offsets_of_a_decoded_style_attribute_point_at_the_url_as_written() {
        let processor = CssProcessor::new(make_config());
        let html = concat!(
            "<p>\u{e9}</p><div style=\"background:url(&quot;/a.png&quot;)\"></div>\r\n",
            "<div style=\"content:&quot;x&quot;;background:url(/b.png)\"></div>\r\n",
            "<div style=\"font-family:&quot;\u{e9}&nbsp;&quot;;background:url(/c.png?x=1&amp;y=2)\"></div>\r\n",
            "<div style=\"background:url(&#47;e.png)\"></div>\r\n",
            "<div style=\"content:&quot;x&quot;;\r\n background:url(/f.png);\r\n color:red\"></div>\r\n",
            // A reference whose character is also its own last character
            "<div style=\"content:&quot;x&quot;;background:url(&#59;g.png)\"></div>\r\n",
            "<div style=\"background:url(/bg.jpg)\"></div>\r\n",
            "<div style='background:url( \"/h.png?x=1&amp;y=2\" ),url(/i.png)'></div>\r\n",
            // A NUL, which the HTML parser turns into U+FFFD, after the URL and before it
            "<div style=\"font-family:&quot;A&quot;;background:url(/j.png)\0\"></div>\r\n",
            "<div style=\"a:&amp;\0\0\0 url(/k.png)\0;b:&quot;\0&quot;\"></div>",
        );
        let page = ParsedUrl::parse("https://example.com/", None);
        let found = processor
            .find_urls_for_content_type(html, ContentTypeId::Html, &page)
            .unwrap();
        for (url, as_written) in [
            ("/a.png", "/a.png"),
            ("/b.png", "/b.png"),
            ("/c.png?x=1&y=2", "/c.png"),
            ("/e.png", "&#47;e.png"),
            ("/f.png", "/f.png"),
            (";g.png", "&#59;g.png"),
            ("/bg.jpg", "/bg.jpg"),
            ("/h.png?x=1&y=2", "/h.png"),
            ("/i.png", "/i.png"),
            ("/j.png", "/j.png"),
            ("/k.png", "/k.png"),
        ] {
            let found_url = found.get_urls().values().find(|u| u.url == url);
            assert_eq!(found_url.and_then(|u| u.offset), html.find(as_written), "{url}");
        }
        assert_eq!(found.get_count(), 11);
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
    fn only_ascii_whitespace_around_a_css_url_is_not_part_of_it() {
        // A non-breaking space is no whitespace of CSS: a browser requests `/%C2%A0/img/a.png`,
        // which is another file than `/img/a.png`. After a closing quote it makes the `url()`
        // invalid.
        let processor = CssProcessor::new(make_config());
        let css = "a{background:url(\u{a0}/img/a.png)} b{background:url(\u{2003}/img/b.png)} \
                   c{background:url(/img/c.png\u{a0})} d{background:url(\"\u{a0}/img/d.png\")} \
                   e{background:url(\"/img/e.png\"\u{a0})} f{background:url( \t/img/f.png\r\n)}";
        let urls = [
            "/img/c.png\u{a0}",
            "/img/f.png",
            "\u{a0}/img/a.png",
            "\u{a0}/img/d.png",
            "\u{2003}/img/b.png",
        ];
        let source = ParsedUrl::parse("https://example.com/css/style.css", None);
        let found = processor.find_urls_for_content_type(css, ContentTypeId::Stylesheet, &source);
        let offset = found
            .as_ref()
            .and_then(|found| found.get_urls().values().find(|u| u.url == urls[2])?.offset);
        assert_eq!(offset, css.find('\u{a0}'), "the URL starts at its non-breaking space");
        assert_eq!(sorted_urls(found), urls);

        // The same in a <style> element and in a style attribute, also written as a reference
        let page = ParsedUrl::parse("https://example.com/", None);
        let html = format!("<style>{css}</style>");
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(&html, ContentTypeId::Html, &page)),
            urls
        );
        let html = "<div style=\"background:url(&nbsp;/img/a.png),url(&emsp;/img/b.png),url(\u{a0}/img/c.png)\"></div>";
        assert_eq!(
            sorted_urls(processor.find_urls_for_content_type(html, ContentTypeId::Html, &page)),
            ["\u{a0}/img/a.png", "\u{a0}/img/c.png", "\u{2003}/img/b.png"]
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
            // Left as written like the crawl leaves it out; a browser follows it as the path `x`
            "http:x",
            "#frag",
        ];
        assert_eq!(as_written.map(convert), as_written);
    }

    fn offline(content_type: ContentTypeId, url: &str, content: &str) -> String {
        offline_with(make_config(), content_type, url, content)
    }

    fn offline_with(config: ProcessorConfig, content_type: ContentTypeId, url: &str, content: &str) -> String {
        let mut content = content.to_string();
        CssProcessor::new(config).apply_content_changes_for_offline_version(
            &mut content,
            content_type,
            &ParsedUrl::parse(url, None),
            false,
        );
        content
    }

    #[test]
    fn a_url_written_without_whitespace_is_rewritten_for_offline() {
        let css = "a{background:url(/img/a.png)} b{background:url(\"/img/b.png\")} c{background:url('/img/c.png')} \
                   d{background:url(/img/d.png?v=1)} e{background:url(data:image/png;base64,AAAA)} f{fill:url(#frag)} \
                   g{background:url(../img/g.png)} @import url(/css/h.css);";
        assert_eq!(
            offline(ContentTypeId::Stylesheet, "https://example.com/css/style.css", css),
            "a{background:url(../img/a.png)} b{background:url(\"../img/b.png\")} c{background:url('../img/c.png')} \
             d{background:url(../img/d.38609a28ef.png)} e{background:url(data:image/png;base64,AAAA)} f{fill:url(#frag)} \
             g{background:url(../img/g.png)} @import url(../css/h.css);"
        );
        let page = "https://example.com/dir/page.html";
        assert_eq!(
            offline(ContentTypeId::Html, page, &format!("<style>{css}</style>")),
            "<style>a{background:url(../img/a.png)} b{background:url(\"../img/b.png\")} c{background:url('../img/c.png')} \
             d{background:url(../img/d.38609a28ef.png)} e{background:url(data:image/png;base64,AAAA)} \
             f{fill:url(#frag)} g{background:url(../img/g.png)} @import url(../css/h.css);</style>"
        );
        // A style attribute: the whole CSS is its value (no quote of the attribute's kind in it),
        // and no target has an extension, so only reading the value as CSS rewrites them
        assert_eq!(
            offline(
                ContentTypeId::Html,
                page,
                "<div style=\"background:url(/img/a),url('/img/b'),url(/img/d?v=1),url(data:image/png;base64,AAAA),\
                 url(#frag),url(../img/g)\"></div>"
            ),
            "<div style=\"background:url(../img/a.html),url('../img/b.html'),url(../img/d.38609a28ef.html),\
             url(data:image/png;base64,AAAA),url(#frag),url(../img/g.html)\"></div>"
        );
    }

    #[test]
    fn a_url_written_with_whitespace_is_rewritten_for_offline() {
        // Only the URL is replaced: the whitespace, the quotes and the case of `url(` stay. A
        // non-breaking space is not whitespace of CSS: it is part of the URL.
        let css = "a{background:url( \"/img/a.png\" )} b{background:url(\" /img/b.png\")} \
                   c{background:url('/img/c.png ')} d{background:url( /img/d.png )} e{background:url(/img/e.png)} \
                   f{background:url(data:image/png;base64,AAAA)} g{fill:url( #frag )} \
                   h{background:url(\"\u{a0}/img/h.png\")} i{background:URL(\n\t'/img/i.png'\r\n)}";
        assert_eq!(
            offline(ContentTypeId::Stylesheet, "https://example.com/css/style.css", css),
            "a{background:url( \"../img/a.png\" )} b{background:url(\" ../img/b.png\")} \
             c{background:url('../img/c.png ')} d{background:url( ../img/d.png )} e{background:url(../img/e.png)} \
             f{background:url(data:image/png;base64,AAAA)} g{fill:url( #frag )} \
             h{background:url(\"_/img/h.png\")} i{background:URL(\n\t'../img/i.png'\r\n)}"
        );

        let html = "<html><head><style>a{background:url( \"/img/a.png\" )}</style></head>\
                    <body><div style=\"background:url( /img/b.png )\"></div></body></html>";
        assert_eq!(
            offline(ContentTypeId::Html, "https://example.com/", html),
            "<html><head><style>a{background:url( \"img/a.png\" )}</style></head>\
             <body><div style=\"background:url( img/b.png )\"></div></body></html>"
        );
    }

    #[test]
    fn a_url_that_starts_with_a_non_breaking_space_is_rewritten_as_a_whole_for_offline() {
        // The crawl requests `/dir/%C2%A0/img/a.png`, and the export links the file stored for it
        let html = "<style>a{background:url(\u{a0}/img/a.png)}</style>\
                    <div style=\"background:url(&nbsp;/img/b.png),url( \u{a0}/img/c.png )\"></div>";
        assert_eq!(
            offline(ContentTypeId::Html, "https://example.com/dir/page.html", html),
            "<style>a{background:url(_/img/a.png)}</style>\
             <div style=\"background:url(_/img/b.png),url( _/img/c.png )\"></div>"
        );
    }

    #[test]
    fn the_url_rewrite_of_a_page_mirrors_what_the_crawl_finds() {
        // In the CSS of the page every url() is a file, whatever its extension. In script and
        // prose only a url() with an image, font or CSS extension is one, and script that only
        // looks like a url() stays as written.
        let html = "<html><head><style>a{background:url(/bg/pattern)}</style>\n\
                    <script>var u = new URL(location.href); var v = getUrl(x); var w = new URL( location.href );\n\
                    el.style.background = \"url(/img/hero.jpg)\"; el.style.backgroundImage = \"URL( '/img/upper.jpg' )\";\n\
                    el.style.cursor = \"url(/bg/in-script)\";</script>\n\
                    </head><body><div style=\"background:url(/bg/inline)\"></div>\n\
                    <p>Use url(/path-in-prose) in CSS.</p></body></html>";
        assert_eq!(
            offline(ContentTypeId::Html, "https://example.com/dir/page.html", html),
            "<html><head><style>a{background:url(../bg/pattern.html)}</style>\n\
             <script>var u = new URL(location.href); var v = getUrl(x); var w = new URL( location.href );\n\
             el.style.background = \"url(../img/hero.jpg)\"; el.style.backgroundImage = \"URL( '../img/upper.jpg' )\";\n\
             el.style.cursor = \"url(/bg/in-script)\";</script>\n\
             </head><body><div style=\"background:url(../bg/inline.html)\"></div>\n\
             <p>Use url(/path-in-prose) in CSS.</p></body></html>"
        );
    }

    #[test]
    fn a_url_in_script_or_other_text_is_rewritten_when_its_target_is_a_stored_file() {
        use crate::content_processor::base_processor::StoredUrl;

        // A file the export stored for another reference, whatever its extension. Only a real
        // lower-case `url(` counts, and a page or a redirect is no file.
        let mut config = make_config();
        let stored_url: StoredUrlFn = std::sync::Arc::new(|url: &str| match url {
            "https://example.com/cur/hand.cur" => Some(StoredUrl::Content(ContentTypeId::Other)),
            "https://example.com/bg/extless" => Some(StoredUrl::Content(ContentTypeId::Image)),
            "https://example.com/page2" => Some(StoredUrl::Content(ContentTypeId::Html)),
            "https://example.com/moved" => Some(StoredUrl::Redirect("https://example.com/cur/hand.cur".to_string())),
            _ => None,
        });
        config.stored_url = Some(stored_url);
        let html = "<div data-cur=\"url(/cur/hand.cur)\" data-bg='url( \"/bg/extless\" )'></div>\n\
                    <script>el.style.cursor = \"url(/cur/hand.cur), auto\"; var m = \"url(/page2)\"; var r = \"url(/moved)\";\n\
                    var a = getUrl(\"/cur/hand.cur\"); var b = geturl(\"/cur/hand.cur\"); var c = new URL(\"/cur/hand.cur\");\n\
                    var d = \"URL(/cur/hand.cur)\"; var e = _url(/cur/hand.cur); var f = x-url(/cur/hand.cur);\n\
                    var g = Url(/bg/extless); var h = \"url(/cur/unknown.cur)\"; var i = new URL(location.href);</script>";
        assert_eq!(
            offline_with(config, ContentTypeId::Html, "https://example.com/dir/page.html", html),
            "<div data-cur=\"url(../cur/hand.cur)\" data-bg='url( \"../bg/extless.jpg\" )'></div>\n\
             <script>el.style.cursor = \"url(../cur/hand.cur), auto\"; var m = \"url(/page2)\"; var r = \"url(/moved)\";\n\
             var a = getUrl(\"/cur/hand.cur\"); var b = geturl(\"/cur/hand.cur\"); var c = new URL(\"/cur/hand.cur\");\n\
             var d = \"URL(/cur/hand.cur)\"; var e = _url(/cur/hand.cur); var f = x-url(/cur/hand.cur);\n\
             var g = Url(/bg/extless); var h = \"url(/cur/unknown.cur)\"; var i = new URL(location.href);</script>"
        );
    }

    #[test]
    fn a_url_in_other_text_is_looked_up_as_the_crawl_requested_it() {
        use crate::content_processor::base_processor::StoredUrl;

        // Outside the CSS of a page the crawl reads `&amp;` as `&` and stored the target under
        // that URL. In CSS text `&amp;` is literal: that request was another URL.
        let mut config = make_config();
        let stored_url: StoredUrlFn = std::sync::Arc::new(|url: &str| match url {
            "https://example.com/cur/q.cur?a=1&b=2" => Some(StoredUrl::Content(ContentTypeId::Other)),
            "https://example.com/gen/image?id=5&w=300" => Some(StoredUrl::Content(ContentTypeId::Image)),
            _ => None,
        });
        config.stored_url = Some(stored_url);
        let html = "<div data-cur=\"url(/cur/q.cur?a=1&amp;b=2)\" data-cur2=\"url(/cur/q.cur?a=1&b=2)\"></div>\n\
                    <div data-bg=\"url(/gen/image?id=5&amp;w=300)\" data-bg2=\"url(/gen/image?id=5&w=300)\"></div>\n\
                    <script>var c = \"url(/cur/q.cur?a=1&amp;b=2)\"; var d = \"url(/cur/other.cur?a=1&amp;b=2)\";</script>\n\
                    <div style=\"background:url(/gen/image?id=5&amp;w=300)\"></div>\n\
                    <style>a{background:url(/gen/image?id=5&amp;w=300)}</style>";
        assert_eq!(
            offline_with(config, ContentTypeId::Html, "https://example.com/dir/page.html", html),
            "<div data-cur=\"url(../cur/q.ed04c91cf6.cur)\" data-cur2=\"url(../cur/q.ed04c91cf6.cur)\"></div>\n\
             <div data-bg=\"url(../gen/image.62f0cfbcdf.jpg)\" data-bg2=\"url(../gen/image.62f0cfbcdf.jpg)\"></div>\n\
             <script>var c = \"url(../cur/q.ed04c91cf6.cur)\"; var d = \"url(/cur/other.cur?a=1&amp;b=2)\";</script>\n\
             <div style=\"background:url(../gen/image.62f0cfbcdf.jpg)\"></div>\n\
             <style>a{background:url(../gen/image.62f0cfbcdf.html)}</style>"
        );
    }

    #[test]
    fn a_style_attribute_with_a_character_reference_is_rewritten_from_its_decoded_value() {
        // Its CSS is the decoded value, which the crawl reads: `&amp;` in a query is `&`, and
        // `&quot;` around a URL is a quote. The `&` of another attribute does not count.
        let html = concat!(
            "<div style=\"background:url(/img/a.png?x=1&amp;y=2)\"></div>",
            "<div style=\"font-family:&quot;A&quot;;background:url(/img/b.png)\"></div>",
            "<div style=\"background:url(/img/a.png?v=1&w=2)\"></div>",
            "<div style=\"background:url(&quot;/img/c.png&quot;)\"></div>",
            "<div style=\"background:url(/img/d.png)\" title=\"a &amp; b\"></div>",
        );
        assert_eq!(
            offline(ContentTypeId::Html, "https://example.com/dir/page.html", html),
            concat!(
                "<div style=\"background:url(../img/a.a4c591bad0.png)\"></div>",
                "<div style=\"font-family:&quot;A&quot;;background:url(../img/b.png)\"></div>",
                "<div style=\"background:url(../img/a.46aea8b330.png)\"></div>",
                "<div style=\"background:url(&quot;../img/c.png&quot;)\"></div>",
                "<div style=\"background:url(../img/d.png)\" title=\"a &amp; b\"></div>",
            )
        );
    }

    #[test]
    fn the_url_of_a_decoded_style_attribute_is_replaced_where_it_is_written() {
        let page = "https://example.com/dir/page.html";
        for (written, exported) in [
            // A reference before the URL, also after non-ASCII text
            (
                "content:&quot;x&quot;;background:url(/img/a.png)",
                "content:&quot;x&quot;;background:url(../img/a.png)",
            ),
            (
                "font-family:&quot;\u{e9}&nbsp;&quot;;background:url(/img/a.png)",
                "font-family:&quot;\u{e9}&nbsp;&quot;;background:url(../img/a.png)",
            ),
            // A reference inside the URL, and a URL after one that changed its length
            (
                "background:url(/img/caf&eacute;.png),url(/img/a.png?x=1&amp;y=2),url(/img/b.png)",
                "background:url(../img/caf\u{e9}.png),url(../img/a.a4c591bad0.png),url(../img/b.png)",
            ),
            // The URL starts with a reference
            ("background:url(&#47;img/d.png)", "background:url(../img/d.png)"),
            (
                "background:url(&#39;&#47;img/d.png')",
                "background:url(&#39;../img/d.png')",
            ),
            // A reference follows the URL directly: `)`, a space, a quote
            (
                "background:url(/img/a.png&#41;;color:red",
                "background:url(../img/a.png&#41;;color:red",
            ),
            ("background:url(/img/a.png&#32;)", "background:url(../img/a.png&#32;)"),
            (
                "background:url( &quot;/img/a.png&quot; )",
                "background:url( &quot;../img/a.png&quot; )",
            ),
            // CR LF in the value
            (
                "content:&quot;x&quot;;\r\n background:url(/img/a.png);\r\n color:red",
                "content:&quot;x&quot;;\r\n background:url(../img/a.png);\r\n color:red",
            ),
            // Not files to load, and a reference that is no reference
            (
                "fill:url(#a&amp;b);background:url(data:image/png;base64,AA&amp;AA)",
                "fill:url(#a&amp;b);background:url(data:image/png;base64,AA&amp;AA)",
            ),
            (
                "content:&quot;&unknown;&quot;;background:url(/img/a.png)",
                "content:&quot;&unknown;&quot;;background:url(../img/a.png)",
            ),
        ] {
            assert_eq!(
                offline(
                    ContentTypeId::Html,
                    page,
                    &format!("<p>\u{e9}</p><div style=\"{written}\"></div>")
                ),
                format!("<p>\u{e9}</p><div style=\"{exported}\"></div>"),
                "{written:?}"
            );
        }
        // A single-quoted attribute with double-quoted URLs
        assert_eq!(
            offline(
                ContentTypeId::Html,
                page,
                "<div style='background:url( \"/img/a.png?x=1&amp;y=2\" ),url(\"/img/b.png\")'></div>"
            ),
            "<div style='background:url( \"../img/a.a4c591bad0.png\" ),url(\"../img/b.png\")'></div>"
        );
    }

    #[test]
    fn a_nul_in_a_style_attribute_with_a_character_reference_leaves_the_url_where_it_is() {
        // The HTML parser turns U+0000 into U+FFFD, which is longer. The URL is still replaced
        // where it is written, also a non-ASCII one and one in the last tag of the page.
        let page = "https://example.com/";
        for (written, exported) in [
            (
                "<div style=\"font-family:&quot;A&quot;;background:url(/img/n1.png)\0\"></div>",
                "<div style=\"font-family:&quot;A&quot;;background:url(img/n1.png)\0\"></div>",
            ),
            (
                "<div style=\"font-family:&quot;A&quot;;background:url(/img/caf\u{e9}.png)\0\"></div>",
                "<div style=\"font-family:&quot;A&quot;;background:url(img/caf\u{e9}.png)\0\"></div>",
            ),
            (
                "<p>x</p><div style=\"a:&amp;\0\0\0\0\0\0\0\0 url(/img/n3.png)\0\">",
                "<p>x</p><div style=\"a:&amp;\0\0\0\0\0\0\0\0 url(img/n3.png)\0\">",
            ),
            // A NUL before the reference, between two references and inside the URL
            (
                "<div style=\"a:\0&quot;\0&quot;;background:url(/img/n\u{e9}4.png?x=1&amp;y=2),url(/img/n\x005.png)\"></div>",
                "<div style=\"a:\0&quot;\0&quot;;background:url(img/n\u{e9}4.a4c591bad0.png),url(img/n_5.png)\"></div>",
            ),
            // A NUL and a reference inside one URL
            (
                "<div style=\"background:url(/img/b.png?x=1&amp;y=\x002)\"></div>",
                "<div style=\"background:url(img/b.1a574f19fb.png)\"></div>",
            ),
        ] {
            assert_eq!(offline(ContentTypeId::Html, page, written), exported, "{written:?}");
        }
    }

    #[test]
    fn a_url_is_only_replaced_where_the_attribute_value_decodes_to_it() {
        let written = "x:&quot;\u{e9}&quot;;background:url(/img/a.png?x=1&amp;y=2)";
        let (css, after_reference) = decode_style_attribute(written);
        let found_url = "/img/a.png?x=1&y=2";
        let start = css.find(found_url).unwrap();
        let found = start..start + found_url.len();
        let as_written = url_as_written(written, &after_reference, &found, found_url).unwrap();
        assert_eq!(&written[as_written.clone()], "/img/a.png?x=1&amp;y=2");

        // Offsets that lead somewhere else: before the URL, after its start, past the end of the
        // value, into a character, or to an end before the start
        let moved = |by: isize| -> Vec<(usize, usize)> {
            (after_reference.iter())
                .map(|(in_css, in_raw)| (*in_css, in_raw.saturating_add_signed(by)))
                .collect()
        };
        let into_character = (written.find('\u{e9}').unwrap() + 1) as isize - as_written.start as isize;
        for wrong in [
            moved(-5),
            moved(1),
            moved(1000),
            moved(into_character),
            vec![(0, 40), (start + 1, 0)],
        ] {
            assert_eq!(url_as_written(written, &wrong, &found, found_url), None, "{wrong:?}");
        }
        // A URL with a NUL and a reference is still the URL: the NUL stays as written on both sides
        let written = "background:url(/img/a\0.png?x=1&amp;y=2)";
        let (css, after_reference) = decode_style_attribute(written);
        let found_url = "/img/a\0.png?x=1&y=2";
        let start = css.find(found_url).unwrap();
        let found = start..start + found_url.len();
        let as_written = url_as_written(written, &after_reference, &found, found_url).unwrap();
        assert_eq!(&written[as_written], "/img/a\0.png?x=1&amp;y=2");
    }

    #[test]
    fn a_url_put_into_a_decoded_style_attribute_is_escaped_for_it() {
        let page = "https://example.com/dir/page.html";
        let preserve_urls = || {
            let mut config = make_config();
            config.offline_export_preserve_urls = true;
            config
        };
        // The root-relative URL keeps its query, and the value stays an attribute value
        assert_eq!(
            offline_with(
                preserve_urls(),
                ContentTypeId::Html,
                page,
                "<div style=\"background:url(../img/a.png?x=1&amp;y=2),url(../img/b(&quot;c&#39;).png)\"></div>"
            ),
            "<div style=\"background:url(/img/a.png?x=1&amp;y=2),url(/img/b(&quot;c&#39;).png)\"></div>"
        );
        // A `>` would end the tag of an unquoted attribute value inside the URL
        assert_eq!(
            offline_with(
                preserve_urls(),
                ContentTypeId::Html,
                page,
                "<div style=background:url(../img/a&gt;b.png)>unquoted</div>\
                 <div style=\"background:url(../img/c&gt;d.png?x=1&amp;y=2)\">quoted</div>"
            ),
            "<div style=background:url(/img/a&gt;b.png)>unquoted</div>\
             <div style=\"background:url(/img/c&gt;d.png?x=1&amp;y=2)\">quoted</div>"
        );
        // A URL that the conversion leaves as it is stays as it is written
        let as_written = "<div style=\"background:url(/img/a.png?v=1&w=2),url(/img/a.png?x=1&amp;y=2)\"></div>";
        assert_eq!(
            offline_with(preserve_urls(), ContentTypeId::Html, page, as_written),
            as_written
        );
        let mut no_url_rewriting = make_config();
        no_url_rewriting.offline_export_no_url_rewriting = true;
        assert_eq!(
            offline_with(no_url_rewriting, ContentTypeId::Html, page, as_written),
            as_written
        );
    }

    #[test]
    fn a_url_inside_a_css_comment_or_string_is_not_rewritten_for_offline() {
        // What the crawl does not request is not rewritten. A `url()` after a comment or a
        // string is a file, also when a `url(` in the comment or string is not closed there,
        // and so is `url("…")` itself.
        let css = "/* .old{background:url(/img/old.png)} */ a:after{content:\"url(/img/in-string.png)\"} \
                   b:after{content:'url( /img/in-single.png )'} c{background:url(/img/after.png)}\n\
                   /*url(*/d{background:url(/img/after-comment.png)}\n\
                   e:after{content:\"url(\"}f{background:url(/img/after-string.png)}\n\
                   g{background:url(\"/img/quoted.png\")} /* h{background:url(/img/unterminated.png)}";
        let exported = "/* .old{background:url(/img/old.png)} */ a:after{content:\"url(/img/in-string.png)\"} \
                        b:after{content:'url( /img/in-single.png )'} c{background:url(../img/after.png)}\n\
                        /*url(*/d{background:url(../img/after-comment.png)}\n\
                        e:after{content:\"url(\"}f{background:url(../img/after-string.png)}\n\
                        g{background:url(\"../img/quoted.png\")} /* h{background:url(/img/unterminated.png)}";
        assert_eq!(
            offline(ContentTypeId::Stylesheet, "https://example.com/css/style.css", css),
            exported
        );
        let page = "https://example.com/dir/page.html";
        assert_eq!(
            offline(ContentTypeId::Html, page, &format!("<style>{css}</style>")),
            format!("<style>{exported}</style>")
        );

        // A style attribute, as written and decoded
        let html = "<div style=\"/* url(/img/old.png) */ content:'url(/img/in-string.png)'; background:url(/img/a.png)\">\
                    </div><div style=\"/* url(/img/old.png) */ content:&quot;url(/img/in-string.png)&quot;; \
                    background:url(&quot;/img/a.png&quot;)\"></div>";
        assert_eq!(
            offline(ContentTypeId::Html, page, html),
            "<div style=\"/* url(/img/old.png) */ content:'url(/img/in-string.png)'; background:url(../img/a.png)\">\
             </div><div style=\"/* url(/img/old.png) */ content:&quot;url(/img/in-string.png)&quot;; \
             background:url(&quot;../img/a.png&quot;)\"></div>"
        );

        // Script and other text are not CSS: the crawl requests these
        let html = "<script>/* x */ el.style.background = \"url(/img/hero.jpg)\"; /* url(/img/s.png) */</script>\
                    <p>\"url(/img/p.png)\"</p>";
        assert_eq!(
            offline(ContentTypeId::Html, page, html),
            "<script>/* x */ el.style.background = \"url(../img/hero.jpg)\"; /* url(../img/s.png) */</script>\
             <p>\"url(../img/p.png)\"</p>"
        );
    }

    #[test]
    fn an_extensionless_image_is_linked_under_its_stored_name() {
        use crate::content_processor::base_processor::StoredUrl;
        use crate::export::utils::offline_url_converter::OfflineUrlConverter;

        let stylesheet = ParsedUrl::parse("https://example.com/css/style.css", None);
        let css = "a{background:url(/img/pattern)} b{background:url(../img/tile)} c{src:url(/fonts/inter)} \
                   d{background:url(/img/unknown)}";
        let convert = |config: ProcessorConfig, content_type: ContentTypeId, content: &str| {
            let mut content = content.to_string();
            CssProcessor::new(config).apply_content_changes_for_offline_version(
                &mut content,
                content_type,
                &stylesheet,
                false,
            );
            content
        };

        // Nothing is known about how the targets were stored: named like a page
        assert_eq!(
            convert(make_config(), ContentTypeId::Stylesheet, css),
            "a{background:url(../img/pattern.html)} b{background:url(../img/tile.html)} \
             c{src:url(../fonts/inter.html)} d{background:url(../img/unknown.html)}"
        );

        let stored_as_image = || {
            let mut config = make_config();
            let stored_url: StoredUrlFn = std::sync::Arc::new(|url: &str| match url {
                "https://example.com/img/pattern" | "https://example.com/img/tile" => {
                    Some(StoredUrl::Content(ContentTypeId::Image))
                }
                "https://example.com/fonts/inter" => Some(StoredUrl::Content(ContentTypeId::Font)),
                _ => None,
            });
            config.stored_url = Some(stored_url);
            config
        };
        assert_eq!(
            convert(stored_as_image(), ContentTypeId::Stylesheet, css),
            "a{background:url(../img/pattern.jpg)} b{background:url(../img/tile.jpg)} \
             c{src:url(../fonts/inter.html)} d{background:url(../img/unknown.html)}"
        );
        // The same in the CSS of a page
        assert_eq!(
            convert(
                stored_as_image(),
                ContentTypeId::Html,
                "<style>a{background:url(/img/pattern)}</style><div style=\"background:url(../img/tile)\"></div>"
            ),
            "<style>a{background:url(../img/pattern.jpg)}</style><div style=\"background:url(../img/tile.jpg)\"></div>"
        );

        // The links are the names the offline exporter stores the files under: an image like the
        // target of an `<img src>`, anything else like the target of an `href`
        for (url, attribute, linked) in [
            ("https://example.com/img/pattern", "src", "../img/pattern.jpg"),
            ("https://example.com/img/tile", "src", "../img/tile.jpg"),
            ("https://example.com/fonts/inter", "href", "../fonts/inter.html"),
        ] {
            let stored = OfflineUrlConverter::new(
                ParsedUrl::parse("https://example.com/", None),
                stylesheet.clone(),
                ParsedUrl::parse(url, None),
                None,
                None,
                Some(attribute),
            )
            .convert_url_to_relative(false);
            assert_eq!(stored, linked, "{url}");
        }
    }
}

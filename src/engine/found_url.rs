// SiteOne Crawler - FoundUrl
// (c) Jan Reges <jan.reges@siteone.cz>

use std::borrow::Cow;

use once_cell::sync::Lazy;
use regex::Regex;
use scraper::Html;

use super::parsed_url::ParsedUrl;

/// Source of discovered URL - where in HTML/CSS/JS was found
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum UrlSource {
    InitUrl = 5,
    AHref = 10,
    ImgSrc = 20,
    ImgSrcset = 21,
    InputSrc = 22,
    SourceSrc = 23,
    VideoSrc = 24,
    AudioSrc = 25,
    IframeSrc = 26,
    ScriptSrc = 30,
    InlineScriptSrc = 40,
    LinkHref = 50,
    CssUrl = 60,
    JsUrl = 70,
    Redirect = 80,
    Sitemap = 90,
    UrlList = 91,
}

impl UrlSource {
    /// Get short human-readable name for this source type
    pub fn short_name(&self) -> &'static str {
        match self {
            UrlSource::InitUrl => "Initial URL",
            UrlSource::AHref => "<a href>",
            UrlSource::ImgSrc => "<img src>",
            UrlSource::ImgSrcset => "<img srcset>",
            UrlSource::InputSrc => "<input src>",
            UrlSource::SourceSrc => "<source src>",
            UrlSource::VideoSrc => "<video src>",
            UrlSource::AudioSrc => "<audio src>",
            UrlSource::IframeSrc => "<iframe src>",
            UrlSource::ScriptSrc => "<script src>",
            UrlSource::InlineScriptSrc => "inline <script src>",
            UrlSource::LinkHref => "<link href>",
            UrlSource::CssUrl => "css url()",
            UrlSource::JsUrl => "js url",
            UrlSource::Redirect => "redirect",
            UrlSource::Sitemap => "sitemap",
            UrlSource::UrlList => "url list",
        }
    }

    /// Whether a URL of this source is the value of an HTML attribute, where a browser decodes
    /// character references (`&#038;`, `&eacute;`); stylesheet and script text has none.
    pub fn is_html_attribute(&self) -> bool {
        matches!(
            self,
            UrlSource::AHref
                | UrlSource::ImgSrc
                | UrlSource::ImgSrcset
                | UrlSource::InputSrc
                | UrlSource::SourceSrc
                | UrlSource::VideoSrc
                | UrlSource::AudioSrc
                | UrlSource::IframeSrc
                | UrlSource::ScriptSrc
                | UrlSource::LinkHref
        )
    }

    /// Convert from integer source code.
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            5 => Some(UrlSource::InitUrl),
            10 => Some(UrlSource::AHref),
            20 => Some(UrlSource::ImgSrc),
            21 => Some(UrlSource::ImgSrcset),
            22 => Some(UrlSource::InputSrc),
            23 => Some(UrlSource::SourceSrc),
            24 => Some(UrlSource::VideoSrc),
            25 => Some(UrlSource::AudioSrc),
            26 => Some(UrlSource::IframeSrc),
            30 => Some(UrlSource::ScriptSrc),
            40 => Some(UrlSource::InlineScriptSrc),
            50 => Some(UrlSource::LinkHref),
            60 => Some(UrlSource::CssUrl),
            70 => Some(UrlSource::JsUrl),
            80 => Some(UrlSource::Redirect),
            90 => Some(UrlSource::Sitemap),
            91 => Some(UrlSource::UrlList),
            _ => None,
        }
    }
}

impl std::fmt::Display for UrlSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.short_name())
    }
}

/// Regex to match absolute HTTP URLs
static HTTP_URL_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^https?://").unwrap());

/// A URL found during crawling, with information about where it was found
#[derive(Debug, Clone)]
pub struct FoundUrl {
    /// The normalized found URL
    pub url: String,
    /// URL of the page where this URL was found
    pub source_url: String,
    /// Source type (where in HTML/CSS the URL was found)
    pub source: UrlSource,
    /// Byte offset of the URL text in the content it was extracted from, when the extraction
    /// knows it (HTML and CSS processors). Read only with `--link-details`.
    pub offset: Option<usize>,
    /// Link text: the visible text of an `<a>` (or the `alt` of its only image), the `alt` of an
    /// `<img>`. Collected only with `--link-details`.
    pub text: Option<Box<str>>,
}

impl FoundUrl {
    pub fn new(url: &str, source_url: &str, source: UrlSource) -> Self {
        let text = if source.is_html_attribute() {
            UrlText::HtmlAttribute
        } else {
            UrlText::Capture
        };
        Self {
            url: normalize_url(url, source_url, text),
            source_url: source_url.to_string(),
            source,
            offset: None,
            text: None,
        }
    }

    /// A `url()` read from CSS text (a stylesheet, a `<style>` element), which is taken as written.
    pub fn from_css(url: &str, source_url: &str) -> Self {
        Self {
            url: normalize_url(url, source_url, UrlText::Css),
            source_url: source_url.to_string(),
            source: UrlSource::CssUrl,
            offset: None,
            text: None,
        }
    }

    /// Adds where the URL text starts in the extracted content and the link text.
    pub fn with_details(mut self, offset: Option<usize>, text: Option<Box<str>>) -> Self {
        self.offset = offset;
        self.text = text;
        self
    }

    /// Is this URL an included asset (img src, script src, link href) and not a page of its own
    /// (linked by href, or shown in a frame)?
    pub fn is_included_asset(&self) -> bool {
        !matches!(self.source, UrlSource::AHref | UrlSource::IframeSrc)
    }
}

impl std::fmt::Display for FoundUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.url)
    }
}

/// `value` with its character references decoded as the HTML parser decodes them in an attribute
/// value, once: `&#038;` and `&#x26;` are `&`, `&eacute;` is `é`, `&nbsp;` a non-breaking space,
/// `&amp;amp;` the text `&amp;`; `&copy=1` (a legacy name before `=`, a letter or a digit) and an
/// unknown name stay as written.
pub fn decode_attribute_value(value: &str) -> Cow<'_, str> {
    if !value.contains('&') {
        return Cow::Borrowed(value);
    }
    let tag = format!("<a href=\"{}\">", value.replace('"', "&quot;"));
    let fragment = Html::parse_fragment(&tag);
    let decoded = fragment
        .tree
        .nodes()
        .filter_map(|node| node.value().as_element())
        .find_map(|element| element.attr("href"));
    Cow::Owned(decoded.unwrap_or(value).to_string())
}

/// What the text of a found URL is, which decides how it is read.
enum UrlText {
    /// The value of an HTML attribute, as written in the page: its character references are decoded.
    HtmlAttribute,
    /// A `url()` of CSS text, which has no character references: taken as written.
    Css,
    /// A capture from script or other text: only the ampersand is decoded, and stray quotes and a
    /// trailing `&` are cut off.
    Capture,
}

/// Normalize URL and remove strange characters/behavior.
/// Remove unwanted http(s)://SAME_DOMAIN:SAME_OPTIONAL_PORT prefix when it matches the source URL.
fn normalize_url(url: &str, source_url: &str, text: UrlText) -> String {
    // An HTML attribute URL may be surrounded by ASCII whitespace that is not part of it ("valid URL
    // potentially surrounded by spaces"): strip it first, or ` /x` would become `%20/x`.
    // Replace HTML entities: all of them in an HTML attribute (before the whitespace, which may
    // be written as `&#32;`), none in CSS text, in a capture only the ampersand, as before
    let url = match text {
        UrlText::HtmlAttribute => decode_attribute_value(url),
        // `&#38;` is no reference there: its `#` starts the fragment, which is not requested.
        // Cut off here, or the queue would take the URL for an undecoded reference and drop it.
        UrlText::Css => Cow::Borrowed(url.find("&#").map_or(url, |at| &url[..=at])),
        UrlText::Capture => Cow::Owned(url.replace("&#38;", "&").replace("&amp;", "&")),
    };
    let url = url.trim_matches(|c: char| c.is_ascii_whitespace());
    // Replace escape sequences
    let mut normalized = url.replace("\\ ", "%20").replace(' ', "%20");

    // A capture from script or other text may carry a quote, a tab or a space at either end and
    // a trailing `&`. The value of an HTML attribute is the URL as the browser reads it:
    // `?q=&quot;x&quot;` is `?q="x"`, and so is a `url()` of CSS text.
    if matches!(text, UrlText::Capture) {
        normalized = normalized.trim_start_matches(['"', '\'', '\t', ' ']).to_string();
        normalized = normalized.trim_end_matches(['&', '"', '\'', '\t', ' ']).to_string();
    }

    // Remove unwanted http(s)://SAME_DOMAIN:SAME_OPTIONAL_PORT
    if HTTP_URL_RE.is_match(&normalized) {
        let parsed_url = ParsedUrl::parse(&normalized, Some(&ParsedUrl::parse(source_url, None)));
        let parsed_source = ParsedUrl::parse(source_url, None);

        if parsed_url.host == parsed_source.host
            && parsed_source.port == parsed_url.port
            && parsed_source.port.is_some()
            && let (Some(scheme), Some(host)) = (&parsed_url.scheme, &parsed_url.host)
        {
            // Build regex pattern to strip scheme://host[:port]
            let port_pattern = match parsed_url.port {
                Some(p) => format!("(:{p})?"),
                None => String::new(),
            };
            let pattern = format!(
                r"(?i){}://{}{}",
                regex::escape(scheme),
                regex::escape(host),
                port_pattern
            );
            if let Ok(re) = Regex::new(&pattern) {
                normalized = re.replace(&normalized, "").to_string();
            }
        }
    }

    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_url_entities() {
        let found = FoundUrl::new("/page?a=1&amp;b=2", "https://example.com/", UrlSource::AHref);
        assert_eq!(found.url, "/page?a=1&b=2");
    }

    #[test]
    fn test_normalize_url_spaces() {
        let found = FoundUrl::new("/path with spaces", "https://example.com/", UrlSource::AHref);
        assert_eq!(found.url, "/path%20with%20spaces");
    }

    #[test]
    fn normalize_url_strips_whitespace_around_the_url_before_encoding_spaces() {
        // HTML: "valid URL potentially surrounded by spaces": the surrounding ASCII whitespace is
        // not part of the URL, so ` /x` is `/x`, never `%20/x`. Inner spaces stay encoded.
        for (raw, expected) in [
            (" /x", "/x"),
            ("/x ", "/x"),
            ("  /x  ", "/x"),
            ("\t\r\n\x0C /a b.html \n", "/a%20b.html"),
            (" https://other.test/p ", "https://other.test/p"),
        ] {
            let found = FoundUrl::new(raw, "https://example.com/", UrlSource::AHref);
            assert_eq!(found.url, expected, "{raw:?}");
        }
    }

    #[test]
    fn character_references_of_an_html_attribute_are_decoded_as_a_browser_does() {
        for (raw, expected) in [
            // Numeric references, also zero-padded (as WordPress writes `&`) and hexadecimal
            ("/t?a=1&#038;b=2", "/t?a=1&b=2"),
            ("/t?a=1&#x26;b=2", "/t?a=1&b=2"),
            ("/dir&#x2F;p.html", "/dir/p.html"),
            // Named references
            ("/caf&eacute;.html", "/café.html"),
            ("/t?a=1&amp;b=2", "/t?a=1&b=2"),
            // A non-breaking space is part of the URL (only ASCII whitespace around it is not)
            ("&nbsp;/x.html", "\u{a0}/x.html"),
            ("&#32;/x.html&#10;", "/x.html"),
            // Decoded once: `&amp;amp;` is the text `&amp;`
            ("/t?a=1&amp;amp;b=2", "/t?a=1&amp;b=2"),
            ("/t?a=1&#38;amp;b=2", "/t?a=1&amp;b=2"),
            // No reference: a legacy name before `=` or a letter, an unknown name, a bare `&`
            ("/t?a=1&copy=2&section=3", "/t?a=1&copy=2&section=3"),
            ("/t?a=1&b=2&unknown;=3", "/t?a=1&b=2&unknown;=3"),
        ] {
            for source in [UrlSource::AHref, UrlSource::ImgSrc, UrlSource::LinkHref] {
                let found = FoundUrl::new(raw, "https://example.com/", source);
                assert_eq!(found.url, expected, "{raw:?} {source:?}");
            }
        }
    }

    #[test]
    fn only_the_ampersand_is_decoded_outside_html_attributes() {
        // Stylesheet and script text is not HTML: `&eacute;` there is not `é`.
        for source in [UrlSource::CssUrl, UrlSource::JsUrl, UrlSource::InlineScriptSrc] {
            let found = FoundUrl::new("/caf&eacute;.png?a=1&amp;b=2&#38;c=3", "https://example.com/", source);
            assert_eq!(found.url, "/caf&eacute;.png?a=1&b=2&c=3", "{source:?}");
        }
    }

    #[test]
    fn a_url_of_css_text_is_taken_as_written() {
        let found = FoundUrl::from_css("/caf&eacute;.png?a=1&amp;b=2&", "https://example.com/");
        assert_eq!(found.url, "/caf&eacute;.png?a=1&amp;b=2&");
        assert_eq!(found.source, UrlSource::CssUrl);
        // Whitespace around the URL is not part of it, and a space in it is sent as %20
        let found = FoundUrl::from_css(" /a b.png ", "https://example.com/");
        assert_eq!(found.url, "/a%20b.png");
    }

    #[test]
    fn a_url_of_css_text_ends_before_the_hash_of_what_looks_like_a_numeric_reference() {
        // CSS has no character references: the `#` starts the fragment, as for a browser
        for (raw, expected) in [
            ("/a.png?v=1&#38;w=2", "/a.png?v=1&"),
            ("/a.png?v=1&#038;w=2&#38;x=3", "/a.png?v=1&"),
            ("/a.png#x&#38;y", "/a.png#x&"),
            // Any other fragment stays for the request to cut off
            ("/sprite.svg#icon", "/sprite.svg#icon"),
            ("/a.eot?#iefix", "/a.eot?#iefix"),
            ("#gradient", "#gradient"),
        ] {
            assert_eq!(FoundUrl::from_css(raw, "https://example.com/").url, expected, "{raw}");
        }
        // An HTML attribute is decoded, and a capture from script keeps its handling
        let found = FoundUrl::new("/a.png?v=1&#38;w=2", "https://example.com/", UrlSource::ImgSrc);
        assert_eq!(found.url, "/a.png?v=1&w=2");
        let found = FoundUrl::new("/a.png?v=1&#38;w=2&#39;", "https://example.com/", UrlSource::CssUrl);
        assert_eq!(found.url, "/a.png?v=1&w=2&#39;");
    }

    #[test]
    fn the_url_of_an_html_attribute_keeps_its_quotes_and_trailing_ampersand() {
        // The decoded value is the URL as the browser reads it: `?q=&quot;x&quot;` is `?q="x"`.
        for (raw, expected) in [
            ("/s?q=&quot;x&quot;", "/s?q=\"x\""),
            ("/s?q=&#39;x&#39;", "/s?q='x'"),
            ("/a?x=1&amp;", "/a?x=1&"),
            ("/a?x=1&", "/a?x=1&"),
            ("&quot;/x&quot;", "\"/x\""),
        ] {
            for source in [UrlSource::AHref, UrlSource::ImgSrc, UrlSource::LinkHref] {
                let found = FoundUrl::new(raw, "https://example.com/", source);
                assert_eq!(found.url, expected, "{raw:?} {source:?}");
            }
        }
    }

    #[test]
    fn a_capture_from_script_or_css_still_loses_stray_quotes_and_a_trailing_ampersand() {
        for (raw, expected) in [("\"/x.js\"", "/x.js"), ("'/x'", "/x"), ("/t?x=1&", "/t?x=1")] {
            for source in [
                UrlSource::CssUrl,
                UrlSource::JsUrl,
                UrlSource::InlineScriptSrc,
                UrlSource::Sitemap,
            ] {
                let found = FoundUrl::new(raw, "https://example.com/", source);
                assert_eq!(found.url, expected, "{raw:?} {source:?}");
            }
        }
    }

    #[test]
    fn test_is_included_asset() {
        let link = FoundUrl::new("/page", "https://example.com/", UrlSource::AHref);
        assert!(!link.is_included_asset());

        let img = FoundUrl::new("/img.png", "https://example.com/", UrlSource::ImgSrc);
        assert!(img.is_included_asset());
    }

    #[test]
    fn test_source_short_name() {
        assert_eq!(UrlSource::AHref.short_name(), "<a href>");
        assert_eq!(UrlSource::Redirect.short_name(), "redirect");
    }
}

// SiteOne Crawler - Accessibility checks of PDF documents
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Reads what a PDF file declares about itself: tags, title, language, alternative texts, headings,
// table headers, bookmarks and permissions. Whether the tags describe the pages well (reading
// order, meaning of an alternative text) only a person can judge. No browser is needed.

use std::cell::Cell;
use std::collections::HashSet;

use lopdf::{
    DecompressError, Dictionary, Document, Error, LoadOptions, Object, ObjectId, Permissions, decode_text_string,
};

use crate::accessibility::page_audit::{Impact, Outcome};

const UNTAGGED: &str = "pdf-untagged";
const SCANNED: &str = "pdf-scanned";
const TITLE: &str = "pdf-title-missing";
const LANGUAGE: &str = "pdf-language-missing";
const FIGURE_ALT: &str = "pdf-figure-alt";
const HEADINGS: &str = "pdf-headings-missing";
const TABLE_HEADERS: &str = "pdf-table-headers";
const BOOKMARKS: &str = "pdf-bookmarks-missing";
const BLOCKED: &str = "pdf-assistive-blocked";
/// The file could not be opened, so nothing about it is known.
pub const UNREADABLE: &str = "pdf-unreadable";

/// All rules of this module.
pub const RULES: [&str; 10] = [
    UNTAGGED,
    SCANNED,
    TITLE,
    LANGUAGE,
    FIGURE_ALT,
    HEADINGS,
    TABLE_HEADERS,
    BOOKMARKS,
    BLOCKED,
    UNREADABLE,
];

fn impact_of(rule: &str) -> Impact {
    match rule {
        SCANNED | BLOCKED | FIGURE_ALT => Impact::Critical,
        UNTAGGED | LANGUAGE | TABLE_HEADERS | UNREADABLE => Impact::Serious,
        BOOKMARKS => Impact::Minor,
        _ => Impact::Moderate,
    }
}

/// Larger files are reported as not checked: reading one takes a multiple of its size in memory.
const MAX_FILE_SIZE: usize = 100 * 1024 * 1024;
/// A small file can declare streams that decompress to gigabytes, and their objects take a multiple
/// of that in memory. Usual streams of objects have less than 1 MB. With this and `MAX_VALUES` a file
/// stays below 1 GB, except one made to defeat them; so can a compressed page (`decode_body`).
const MAX_STREAM_SIZE: usize = 8 * 1024 * 1024;
/// Values (numbers, names, strings, …) kept of one file, each about 100 bytes in memory.
const MAX_VALUES: usize = 3_000_000;
const TOO_LARGE: &str = "The file is too large to be checked automatically.";
/// Elements of the tag tree that are read.
const MAX_TAGS: usize = 200_000;
/// Pages without bookmarks that are still easy to leaf through.
const PAGES_WITHOUT_BOOKMARKS: usize = 20;

/// One problem of a document.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfFinding {
    pub rule: &'static str,
    pub outcome: Outcome,
    pub impact: Impact,
    /// What was found, e.g. "3 of 5 pictures have no alternative text."
    pub detail: String,
}

/// The checks of one document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PdfAudit {
    pub title: String,
    pub pages: usize,
    pub tagged: bool,
    pub findings: Vec<PdfFinding>,
    /// Rules that found something to check and nothing wrong.
    pub passed: Vec<&'static str>,
}

impl PdfAudit {
    /// Whether the file could be opened and checked.
    pub fn checked(&self) -> bool {
        !self.findings.iter().any(|f| f.rule == UNREADABLE)
    }

    pub fn unreadable(reason: &str) -> Self {
        let mut audit = Self::default();
        audit.report(UNREADABLE, Outcome::Review, Some(reason.to_string()));
        audit
    }

    /// Record the result of a rule: a problem, or that there is none.
    fn report(&mut self, rule: &'static str, outcome: Outcome, problem: Option<String>) {
        match problem {
            Some(detail) => self.findings.push(PdfFinding {
                rule,
                outcome,
                impact: impact_of(rule),
                detail,
            }),
            None => self.passed.push(rule),
        }
    }
}

/// Whether a response body is a PDF, also one that is served with a wrong content type. Readers
/// accept the signature anywhere in the first kilobyte.
pub fn is_pdf(body: &[u8]) -> bool {
    body[..body.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

/// Check a PDF file.
pub fn audit(bytes: &[u8]) -> PdfAudit {
    if bytes.len() > MAX_FILE_SIZE {
        return PdfAudit::unreadable(TOO_LARGE);
    }
    let document = match load(bytes) {
        Ok(document) => document,
        Err(reason) => return PdfAudit::unreadable(reason),
    };
    if document.is_encrypted() {
        return PdfAudit::unreadable("The file needs a password to be opened.");
    }
    let (Ok(catalog), pages) = (document.catalog(), document.get_pages()) else {
        return PdfAudit::unreadable("The file is damaged and could not be read.");
    };
    if pages.is_empty() {
        return PdfAudit::unreadable("The file is damaged: no pages were found in it.");
    }

    let mut audit = PdfAudit {
        pages: pages.len(),
        title: title(&document, catalog),
        ..Default::default()
    };
    let violation = Outcome::Violation;

    if let Some(state) = &document.encryption_state {
        // The permission exists since revision 3; readers ignore it since PDF 2.0 (revision 5).
        let blocked = matches!(state.revision(), 3 | 4)
            && !state.permissions().contains(Permissions::COPYABLE_FOR_ACCESSIBILITY)
            && !state.permissions().contains(Permissions::COPYABLE);
        let problem = "The security settings of the file do not allow screen readers to read its text.";
        audit.report(BLOCKED, violation, blocked.then(|| problem.to_string()));
    }

    let scanned = pages.values().filter(|id| is_picture_only(&document, **id)).count();
    let problem = format!(
        "{scanned} of {} contain only pictures and no text.",
        count(pages.len(), "page")
    );
    // A cover or a page of photographs is no scan.
    let is_scan = scanned * 2 > pages.len();
    audit.report(SCANNED, violation, is_scan.then_some(problem));

    audit.report(TITLE, violation, title_problem(&audit.title, &document, catalog));

    let language = text(&document, catalog, b"Lang");
    let problem = "The file does not say which language it is written in.";
    audit.report(LANGUAGE, violation, language.is_empty().then(|| problem.to_string()));

    if pages.len() > PAGES_WITHOUT_BOOKMARKS {
        let has_bookmarks = dictionary(&document, catalog, b"Outlines").is_some_and(|o| o.has(b"First"));
        let problem = format!("The document has {} and no bookmarks.", count(pages.len(), "page"));
        audit.report(BOOKMARKS, violation, (!has_bookmarks).then_some(problem));
    }

    let root = dictionary(&document, catalog, b"StructTreeRoot").filter(|root| root.has(b"K"));
    let marked = dictionary(&document, catalog, b"MarkInfo")
        .and_then(|info| info.get_deref(b"Marked", &document).ok())
        .is_some_and(|marked| marked.as_bool().unwrap_or(false));
    audit.tagged = root.is_some() && marked;
    let problem = match (root, marked) {
        (None, _) => Some("The file has no tags."),
        (Some(_), false) => {
            Some("The file contains tags but does not declare itself as tagged, so readers may ignore them.")
        }
        _ => None,
    };
    audit.report(UNTAGGED, violation, problem.map(str::to_string));

    if let Some(root) = root {
        let tags = Tags::read(&document, root);
        // What was not read can still have the problem, so only a problem says something then.
        let judge = |all: usize, wrong: usize| wrong > 0 || (all > 0 && !tags.truncated);
        let part = if tags.truncated {
            " Only the first part of this long document was checked."
        } else {
            ""
        };
        if judge(tags.figures, tags.figures_without_alt) {
            let problem = format!(
                "{} of {} no alternative text.{part}",
                tags.figures_without_alt,
                if tags.figures == 1 {
                    "1 picture has".to_string()
                } else {
                    format!("{} pictures have", tags.figures)
                }
            );
            audit.report(FIGURE_ALT, violation, (tags.figures_without_alt > 0).then_some(problem));
        }
        if judge(tags.tables, tags.tables_without_headers) {
            let problem = format!(
                "{} of {} no header cells.{part}",
                tags.tables_without_headers,
                if tags.tables == 1 {
                    "1 table has".to_string()
                } else {
                    format!("{} tables have", tags.tables)
                }
            );
            // A table of one row or column may be used for layout, so a person decides.
            audit.report(
                TABLE_HEADERS,
                Outcome::Review,
                (tags.tables_without_headers > 0).then_some(problem),
            );
        }
        if pages.len() > 2 && !tags.truncated {
            let problem = format!("None of the tags on {} is a heading.", count(pages.len(), "page"));
            audit.report(HEADINGS, Outcome::Review, (tags.headings == 0).then_some(problem));
        }
    }
    audit
}

thread_local! {
    /// Values the file being loaded may still have. The library takes a plain function as its filter.
    static VALUES_LEFT: Cell<usize> = const { Cell::new(0) };
}

/// Open a file within the limits; the error is the reason for the reader.
fn load(bytes: &[u8]) -> Result<Document, &'static str> {
    let load = |force_reconstruct| {
        VALUES_LEFT.set(MAX_VALUES);
        let options = LoadOptions {
            filter: Some(within_limit),
            max_decompressed_size: Some(MAX_STREAM_SIZE),
            force_reconstruct,
            ..Default::default()
        };
        let document = Document::load_mem_with_options(bytes, options);
        match document {
            _ if VALUES_LEFT.get() == 0 => Err(TOO_LARGE),
            Err(Error::Decompress(DecompressError::MemoryLimitExceeded { .. })) => Err(TOO_LARGE),
            document => document.map_err(|_| "The file is damaged or incomplete and could not be opened."),
        }
    };
    let document = load(false)?;
    if document.is_encrypted() || !document.get_pages().is_empty() {
        return Ok(document);
    }
    // The table of contents of the file may point to the wrong places; with a filter the library
    // does not try to repair it by itself.
    Ok(load(true).unwrap_or(document))
}

/// Drop the objects beyond the limit.
fn within_limit(id: ObjectId, object: &mut Object) -> Option<(ObjectId, Object)> {
    let left = VALUES_LEFT.get().saturating_sub(values_of(object));
    VALUES_LEFT.set(left);
    if left == 0 {
        return None;
    }
    // Only the objects inside a stream of objects are taken from the answer, and none is a stream.
    Some(match object {
        Object::Stream(_) => (id, Object::Null),
        object => (id, object.clone()),
    })
}

/// Values an object consists of.
fn values_of(object: &Object) -> usize {
    let mut queue = vec![object];
    let mut values = 0;
    while let Some(object) = queue.pop() {
        values += 1;
        match object {
            Object::Array(items) => queue.extend(items),
            Object::Dictionary(dictionary) => queue.extend(dictionary.iter().map(|(_, value)| value)),
            Object::Stream(stream) => queue.extend(stream.dict.iter().map(|(_, value)| value)),
            Object::String(text, _) => values += text.len() / 100,
            _ => {}
        }
    }
    values
}

fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// The dictionary under a key, also when it is only referred to.
fn dictionary<'a>(document: &'a Document, parent: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> {
    parent.get_deref(key, document).ok()?.as_dict().ok()
}

fn text(document: &Document, parent: &Dictionary, key: &[u8]) -> String {
    parent
        .get_deref(key, document)
        .ok()
        .and_then(|value| decode_text_string(value).ok())
        .map(|value| value.replace('\0', "").trim().to_string())
        .unwrap_or_default()
}

/// The title of the document, from its metadata stream or its information dictionary.
fn title(document: &Document, catalog: &Dictionary) -> String {
    let from_metadata = catalog
        .get_deref(b"Metadata", document)
        .ok()
        .and_then(|m| m.as_stream().ok())
        .and_then(|stream| match stream.dict.has(b"Filter") {
            true => stream.decompressed_content_with_limit(MAX_STREAM_SIZE).ok(),
            false => Some(stream.content.clone()),
        })
        .and_then(|xmp| xmp_title(&String::from_utf8_lossy(&xmp)));
    from_metadata.unwrap_or_else(|| {
        dictionary(document, &document.trailer, b"Info").map_or_else(String::new, |info| text(document, info, b"Title"))
    })
}

/// `dc:title` of an XMP packet: `<dc:title><rdf:Alt><rdf:li xml:lang="x-default">…`.
fn xmp_title(xmp: &str) -> Option<String> {
    let block = xmp.split_once("<dc:title")?.1.split_once("</dc:title>")?.0;
    let item = block
        .split_once("<rdf:li")?
        .1
        .split_once('>')?
        .1
        .split_once("</rdf:li>")?
        .0;
    let title = crate::engine::found_url::decode_attribute_value(item)
        .trim()
        .to_string();
    (!title.is_empty()).then_some(title)
}

fn title_problem(title: &str, document: &Document, catalog: &Dictionary) -> Option<String> {
    if title.is_empty() {
        return Some("The document has no title.".to_string());
    }
    let lower = title.to_lowercase();
    let is_file_name = [
        ".doc", ".docx", ".pdf", ".indd", ".xls", ".xlsx", ".ppt", ".pptx", ".qxd", ".odt",
    ]
    .iter()
    .any(|extension| lower.ends_with(extension));
    if is_file_name
        || lower.starts_with("microsoft word")
        || matches!(lower.as_str(), "untitled" | "document" | "title")
    {
        return Some(format!("The title \"{title}\" is a file name or a placeholder."));
    }
    let shown = dictionary(document, catalog, b"ViewerPreferences")
        .and_then(|preferences| preferences.get_deref(b"DisplayDocTitle", document).ok())
        .is_some_and(|shown| shown.as_bool().unwrap_or(false));
    (!shown).then(|| format!("The document has the title \"{title}\", but is set to show its file name instead."))
}

/// Whether a page shows pictures and no text: it uses no font, neither itself nor in the forms
/// drawn on it. A scan that went through text recognition has fonts.
fn is_picture_only(document: &Document, page: ObjectId) -> bool {
    let Ok((own, inherited)) = document.get_page_resources(page) else {
        return false;
    };
    let mut queue: Vec<&Dictionary> = own.into_iter().collect();
    queue.extend(inherited.iter().filter_map(|id| document.get_dictionary(*id).ok()));
    let mut seen = HashSet::new();
    let mut pictures = 0;
    while let Some(resources) = queue.pop() {
        if dictionary(document, resources, b"Font").is_some_and(|fonts| !fonts.is_empty()) {
            return false;
        }
        for (_, object) in dictionary(document, resources, b"XObject")
            .into_iter()
            .flat_map(|x| x.iter())
        {
            let Ok((id, object)) = document.dereference(object) else {
                continue;
            };
            let Ok(stream) = object.as_stream() else { continue };
            match stream.dict.get(b"Subtype").and_then(Object::as_name) {
                Ok(b"Image") => pictures += 1,
                Ok(b"Form") if seen.len() < 1000 && id.is_none_or(|id| seen.insert(id)) => {
                    queue.extend(dictionary(document, &stream.dict, b"Resources"));
                }
                _ => {}
            }
        }
    }
    pictures > 0
}

/// What the tag tree contains.
#[derive(Default)]
struct Tags {
    figures: usize,
    figures_without_alt: usize,
    tables: usize,
    tables_without_headers: usize,
    headings: usize,
    truncated: bool,
}

/// Table data found so far, to be judged once the whole tree was read.
#[derive(Default)]
struct Table {
    rows: usize,
    cells: usize,
    headers: usize,
}

impl Tags {
    fn read(document: &Document, root: &Dictionary) -> Self {
        let roles = dictionary(document, root, b"RoleMap");
        let mut tags = Tags::default();
        let mut tables: Vec<Table> = Vec::new();
        let mut seen: HashSet<ObjectId> = HashSet::new();
        let mut visited = 0;
        // Children of an element with the innermost table around them.
        let mut queue: Vec<(&Object, Option<usize>)> = root.get(b"K").map(|k| (k, None)).into_iter().collect();
        while let Some((object, table)) = queue.pop() {
            let Ok((id, object)) = document.dereference(object) else {
                continue;
            };
            if id.is_some_and(|id| !seen.insert(id)) {
                continue;
            }
            match object {
                // In the order of the document: the last one added is read first.
                Object::Array(items) => queue.extend(items.iter().rev().map(|item| (item, table))),
                Object::Dictionary(element) => {
                    visited += 1;
                    if visited > MAX_TAGS {
                        tags.truncated = true;
                        // Its header cells may not have been read.
                        tables.pop();
                        break;
                    }
                    let mut table = table;
                    match standard_role(document, element, roles) {
                        b"Figure" => {
                            tags.figures += 1;
                            let described = [&b"Alt"[..], b"ActualText"]
                                .iter()
                                .any(|key| !text(document, element, key).is_empty());
                            tags.figures_without_alt += usize::from(!described);
                        }
                        b"Table" => {
                            tables.push(Table::default());
                            table = Some(tables.len() - 1);
                        }
                        b"TR" => tables_at(&mut tables, table, |t| t.rows += 1),
                        b"TD" => tables_at(&mut tables, table, |t| t.cells += 1),
                        b"TH" => tables_at(&mut tables, table, |t| t.headers += 1),
                        b"H" | b"H1" | b"H2" | b"H3" | b"H4" | b"H5" | b"H6" => tags.headings += 1,
                        _ => {}
                    }
                    queue.extend(element.get(b"K").map(|kids| (kids, table)));
                }
                _ => {}
            }
        }
        for table in tables.iter().filter(|t| t.rows > 1 && t.cells + t.headers > t.rows) {
            tags.tables += 1;
            tags.tables_without_headers += usize::from(table.headers == 0);
        }
        tags
    }
}

fn tables_at(tables: &mut [Table], index: Option<usize>, change: impl FnOnce(&mut Table)) {
    if let Some(table) = index.and_then(|i| tables.get_mut(i)) {
        change(table);
    }
}

/// The standard type of an element; a file may name its own types and map them to standard ones.
fn standard_role<'a>(document: &'a Document, element: &'a Dictionary, roles: Option<&'a Dictionary>) -> &'a [u8] {
    let Ok(mut role) = element.get_deref(b"S", document).and_then(Object::as_name) else {
        return b"";
    };
    for _ in 0..8 {
        match roles
            .and_then(|r| r.get_deref(role, document).ok())
            .and_then(|r| r.as_name().ok())
        {
            Some(mapped) if mapped != role => role = mapped,
            _ => break,
        }
    }
    role
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Stream, dictionary as dict};

    /// A document of `pages` pages with or without text, and what the closure adds to its catalog.
    fn file(pages: usize, with_text: bool, extend: impl FnOnce(&mut Document, &mut Dictionary)) -> Vec<u8> {
        let mut doc = Document::with_version("1.7");
        let tree = doc.new_object_id();
        let font = doc.add_object(dict! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
        let image = doc.add_object(Stream::new(
            dict! { "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1 },
            vec![0],
        ));
        let kids: Vec<Object> = (0..pages)
            .map(|_| {
                let resources = if with_text {
                    dict! { "Font" => dict! { "F1" => font }, "XObject" => dict! { "I1" => image } }
                } else {
                    dict! { "XObject" => dict! { "I1" => image } }
                };
                doc.add_object(dict! { "Type" => "Page", "Parent" => tree, "Resources" => resources })
                    .into()
            })
            .collect();
        doc.objects.insert(
            tree,
            dict! { "Type" => "Pages", "Count" => pages as i64, "Kids" => kids }.into(),
        );
        let mut catalog = dict! { "Type" => "Catalog", "Pages" => tree };
        extend(&mut doc, &mut catalog);
        let catalog = doc.add_object(catalog);
        doc.trailer.set("Root", catalog);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    fn rules(audit: &PdfAudit) -> Vec<&str> {
        audit.findings.iter().map(|f| f.rule).collect()
    }

    fn accessible(doc: &mut Document, catalog: &mut Dictionary, elements: Vec<Object>) {
        let info = doc.add_object(dict! { "Title" => Object::string_literal("Annual report") });
        doc.trailer.set("Info", info);
        catalog.set("Lang", Object::string_literal("en-US"));
        catalog.set("ViewerPreferences", dict! { "DisplayDocTitle" => true });
        catalog.set("MarkInfo", dict! { "Marked" => true });
        let root = doc.add_object(dict! {
            "Type" => "StructTreeRoot",
            "RoleMap" => dict! { "Heading1" => "H1", "Picture" => "Figure" },
            "K" => elements
        });
        catalog.set("StructTreeRoot", root);
    }

    fn element(role: &str, kids: Vec<Object>) -> Object {
        dict! { "S" => role, "K" => kids }.into()
    }

    #[test]
    fn a_bare_file_fails_the_basic_checks() {
        let audit = audit(&file(1, true, |_, _| {}));
        assert!(audit.checked());
        assert_eq!(rules(&audit), [TITLE, LANGUAGE, UNTAGGED]);
        assert_eq!(audit.passed, [SCANNED]);
        assert_eq!(audit.pages, 1);
    }

    #[test]
    fn a_well_made_file_passes() {
        let row = |role: &str| element("TR", vec![element(role, vec![]), element(role, vec![])]);
        let audit = audit(&file(3, true, |doc, catalog| {
            let mut figure = dict! { "S" => "Picture" };
            figure.set("Alt", Object::string_literal("Sales by region"));
            let table = element("Table", vec![row("TH"), row("TD")]);
            accessible(doc, catalog, vec![element("Heading1", vec![]), figure.into(), table]);
        }));
        assert_eq!(rules(&audit), Vec::<&str>::new());
        assert_eq!(audit.title, "Annual report");
        assert!(audit.tagged);
        for rule in [UNTAGGED, SCANNED, TITLE, LANGUAGE, FIGURE_ALT, TABLE_HEADERS, HEADINGS] {
            assert!(audit.passed.contains(&rule), "{rule}");
        }
    }

    #[test]
    fn tags_without_content_are_found() {
        let row = || element("TR", vec![element("TD", vec![]), element("TD", vec![])]);
        let audit = audit(&file(25, true, |doc, catalog| {
            let figures = vec![element("Figure", vec![]), element("Picture", vec![])];
            accessible(
                doc,
                catalog,
                vec![element("Sect", figures), element("Table", vec![row(), row()])],
            );
        }));
        assert_eq!(rules(&audit), [BOOKMARKS, FIGURE_ALT, TABLE_HEADERS, HEADINGS]);
        assert_eq!(audit.findings[1].detail, "2 of 2 pictures have no alternative text.");
    }

    #[test]
    fn a_scan_is_recognized() {
        let audit = audit(&file(2, false, |_, _| {}));
        assert!(rules(&audit).contains(&SCANNED));
    }

    #[test]
    fn a_title_must_be_shown_and_name_the_document() {
        let problem = |title: &str, shown: bool| {
            let audit = audit(&file(1, true, |doc, catalog| {
                accessible(doc, catalog, vec![element("P", vec![])]);
                let info = doc.add_object(dict! { "Title" => Object::string_literal(title) });
                doc.trailer.set("Info", info);
                catalog.set("ViewerPreferences", dict! { "DisplayDocTitle" => shown });
            }));
            rules(&audit).contains(&TITLE)
        };
        assert!(!problem("Price list 2026", true));
        assert!(problem("Price list 2026", false));
        assert!(problem("pricelist_final2.docx", true));
        assert!(problem("Microsoft Word - pricelist", true));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_checked() {
        for body in [&b"%PDF-1.7 truncated"[..], b"", b"<html>"] {
            let audit = audit(body);
            assert!(!audit.checked());
            assert!(audit.passed.is_empty());
        }
        let whole = file(1, true, |_, _| {});
        assert!(is_pdf(&whole));
        assert!(!is_pdf(b"<!DOCTYPE html>"));
        assert!(!is_pdf(b""));
    }

    #[test]
    fn a_tag_tree_that_was_read_in_part_passes_nothing() {
        let audited = |last: Vec<Object>| {
            audit(&file(1, true, |doc, catalog| {
                let mut elements = vec![element("P", vec![]); MAX_TAGS];
                elements.extend(last);
                accessible(doc, catalog, elements);
            }))
        };
        let picture = audited(vec![element("Figure", vec![])]);
        assert!(!rules(&picture).contains(&FIGURE_ALT) && !picture.passed.contains(&FIGURE_ALT));
        let mut start = vec![element("Figure", vec![])];
        start.extend(vec![element("P", vec![]); MAX_TAGS]);
        let found = audit(&file(1, true, |doc, catalog| accessible(doc, catalog, start)));
        let detail = found.findings.iter().find(|f| f.rule == FIGURE_ALT).unwrap();
        assert!(
            detail
                .detail
                .ends_with("Only the first part of this long document was checked."),
            "{}",
            detail.detail
        );
    }

    #[test]
    fn a_small_file_cannot_take_much_memory() {
        // One stream of objects with an array of many numbers, which takes a few kilobytes packed.
        let bomb = file(1, true, |doc, catalog| {
            let numbers: Vec<Object> = vec![Object::Integer(0); MAX_VALUES + 1];
            let array = doc.add_object(numbers);
            catalog.set("Many", array);
        });
        let audited = audit(&bomb);
        assert_eq!((rules(&audited), audited.checked()), (vec![UNREADABLE], false));
        assert_eq!(audited.findings[0].detail, TOO_LARGE);
    }

    #[test]
    fn a_tag_tree_that_refers_to_itself_ends() {
        let audit = audit(&file(1, true, |doc, catalog| {
            accessible(doc, catalog, vec![]);
            let id = doc.new_object_id();
            doc.objects
                .insert(id, dict! { "S" => "Sect", "K" => vec![id.into()] }.into());
            let root = doc.add_object(dict! { "K" => vec![id.into()] });
            catalog.set("StructTreeRoot", root);
        }));
        assert!(audit.tagged);
    }

    #[test]
    fn the_title_of_the_metadata_is_read() {
        let xmp = r#"<rdf:Description><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Rates &amp; fees</rdf:li></rdf:Alt></dc:title>"#;
        assert_eq!(xmp_title(xmp).as_deref(), Some("Rates & fees"));
        assert_eq!(xmp_title("<dc:title/>"), None);
    }
}

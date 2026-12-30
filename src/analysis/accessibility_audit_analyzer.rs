// SiteOne Crawler - AccessibilityAuditAnalyzer
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Turns the audits of the rendered pages (`--accessibility-audit`, made during the crawl by the
// browser) and the PDF documents of the crawl into the accessibility report of the site. Runs just
// before `AccessibilityAnalyzer`, whose findings from the HTML source it replaces in the summary.

use std::collections::{HashMap, HashSet};
use std::panic::catch_unwind;
use std::path::Path;

use crate::accessibility::compare::Previous;
use crate::accessibility::doc::{AccessibilityDoc, DocumentInput, Input, Kind};
use crate::accessibility::page_audit::PageAudit;
use crate::accessibility::pdf::{self, PdfAudit};
use crate::accessibility::selection::Selection;
use crate::analysis::analyzer::Analyzer;
use crate::analysis::base_analyzer::BaseAnalyzer;
use crate::components::super_table::SuperTable;
use crate::components::super_table_column::SuperTableColumn;
use crate::engine::crawler::Crawler;
use crate::engine::found_url::UrlSource;
use crate::engine::parsed_url::ParsedUrl;
use crate::export::accessibility_exporter::file_host;
use crate::options::core_options::CoreOptions;
use crate::output::output::Output;
use crate::result::status::Status;
use crate::result::visited_url::VisitedUrl;
use crate::types::{ContentTypeId, SkippedReason};
use crate::utils;

pub const SUPER_TABLE_ACCESSIBILITY_AUDIT: &str = "accessibility-audit";

pub struct AccessibilityAuditAnalyzer {
    base: BaseAnalyzer,
    activated: bool,
    selection: Selection,
    site: String,
    host: String,
    initial_url: ParsedUrl,
    allowed_domains: Vec<String>,
    report_dir: String,
    baseline: Option<String>,
    /// Whether single pages were asked for, not the site.
    partial: bool,
    /// Limits of the result that follow from the options.
    notes: Vec<String>,
}

impl AccessibilityAuditAnalyzer {
    pub fn new(options: &CoreOptions) -> Self {
        let selection = Selection::new(options).unwrap_or_default();
        let mut notes = Vec::new();
        if selection.scope.pages() && options.http_auth.is_some() {
            notes.push(
                "The browser does not send the user name and password given for the crawl (--http-auth), so pages that ask for them cannot be checked.".to_string(),
            );
        }
        if selection.scope.pages() && !options.http_headers.is_empty() {
            notes.push(
                "The browser does not send the headers given for the crawl (--header), so pages were checked as a visitor without them sees them.".to_string(),
            );
        }
        if selection.scope.documents() && options.disable_files {
            notes.push(
                "Documents were not downloaded in this scan (--disable-files), so PDF files are not checked."
                    .to_string(),
            );
        }
        Self {
            base: BaseAnalyzer::new(),
            activated: options.accessibility_audit,
            selection,
            site: options.url.clone(),
            initial_url: ParsedUrl::parse(&options.url, None),
            allowed_domains: options.allowed_domains_for_crawling.clone(),
            host: options.get_initial_host(true),
            report_dir: options.accessibility_report_dir.clone(),
            baseline: options.accessibility_baseline.clone(),
            partial: options.single_page || !options.url_list_urls.is_empty(),
            notes,
        }
    }

    fn build(&self, status: &Status) -> AccessibilityDoc {
        let visited = status.get_visited_urls();
        let mut audits = status.take_accessibility_audits();
        let by_id: HashMap<&str, &VisitedUrl> = visited.iter().map(|u| (u.uq_id.as_str(), u)).collect();
        let mut asked_as = asked_by_target(status, &visited);
        let mut pages: Vec<(String, PageAudit)> = visited
            .iter()
            .filter(|_| self.selection.scope.pages())
            .filter(|u| u.status_code == 200 && u.content_type == ContentTypeId::Html)
            .filter_map(|u| {
                let asked = asked_for(u, &by_id);
                if !u.is_allowed_for_crawling
                    && let Some(asked) = asked
                    && !is_same_place(&asked.url, &u.url)
                {
                    return Some((asked.url.clone(), leads_elsewhere(&u.url)));
                }
                (u.is_allowed_for_crawling || asked.is_some()).then(|| {
                    let audit = audits
                        .remove(&u.uq_id)
                        .unwrap_or_else(|| PageAudit::failed("the page was not opened in the browser".to_string()));
                    let audit = PageAudit {
                        asked_as: asked_as.remove(u.uq_id.as_str()).unwrap_or_default(),
                        ..self.own_page(audit)
                    };
                    (u.url.clone(), audit)
                })
            })
            .collect();

        if self.selection.scope.pages() {
            pages.extend(not_opened(status, &visited, &pages));
        }

        let documents: Vec<DocumentInput> = visited
            .iter()
            .filter(|u| self.selection.scope.documents() && u.status_code == 200)
            .filter_map(|u| {
                Some(DocumentInput {
                    audit: audit_document(status, u)?,
                    url: u.url.clone(),
                    asked_as: asked_as.remove(u.uq_id.as_str()).unwrap_or_default(),
                    found_on: by_id.get(u.source_uq_id.as_str()).map(|source| source.url.clone()),
                })
            })
            .collect();

        let mut notes = self.notes.clone();
        if self.selection.scope.documents() {
            notes.extend(note_of_other_hosts(status, &visited));
        }
        let host = file_host(&self.host);
        let previous = match &self.baseline {
            Some(path) => match Previous::read(Path::new(path)) {
                Ok(previous) => Some(previous),
                Err(reason) => {
                    notes.push(format!("The earlier report {path} was not compared: {reason}."));
                    None
                }
            },
            None => {
                let checked: HashSet<&str> = if self.selection.scope.pages() {
                    let pages = pages.iter().filter(|(_, audit)| audit.error.is_none());
                    pages.map(|(url, _)| url.as_str()).collect()
                } else {
                    let documents = documents.iter().filter(|document| document.audit.checked());
                    documents.map(|document| document.url.as_str()).collect()
                };
                let directory = Path::new(&self.report_dir);
                Previous::find(directory, &host, &self.selection, self.partial, &checked)
            }
        };

        AccessibilityDoc::build(Input {
            site: self.site.clone(),
            host: self.host.clone(),
            generated_at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            crawler_version: crate::version::CODE.to_string(),
            selection: self.selection.clone(),
            pages,
            documents,
            notes,
            partial: self.partial,
            previous,
        })
    }

    /// The audit of a page, unless a script or a refresh led to another site: its problems are not
    /// those of this one.
    fn own_page(&self, audit: PageAudit) -> PageAudit {
        let shown = &audit.address;
        if shown.is_empty() || is_same_place(&audit.requested, shown) {
            return audit;
        }
        if !shown.starts_with("http") {
            return PageAudit::failed("the page leads to an address that could not be opened".to_string());
        }
        let host = host_of(shown);
        // `localhost` allows every port of it, which are other sites.
        let allowed = host != host_of(&audit.requested)
            && Crawler::is_external_domain_allowed_for_crawling(&host, &self.initial_url, &self.allowed_domains);
        if allowed { audit } else { leads_elsewhere(shown) }
    }

    fn set_findings_to_summary(status: &Status, doc: &AccessibilityDoc) {
        // A scan of some checks must not look like one of all.
        let mut standard = doc.standard.clone();
        if !doc.selection.checks.is_empty() {
            standard.push_str(&format!(", only: {}", doc.selection.checks.join(", ")));
        }
        if !doc.selection.ignore.is_empty() {
            standard.push_str(&format!(", without: {}", doc.selection.ignore.join(", ")));
        }
        let checked = doc.coverage.pages_checked;
        let summary = &doc.summary;
        if checked > 0 && summary.pages_with_problems > 0 {
            status.add_warning_to_summary(
                "accessibility-problems",
                &format!(
                    "{} of {checked} page(s) with accessibility problems ({}: {} critical, {} serious, {} moderate, {} minor)",
                    summary.pages_with_problems,
                    standard,
                    summary.critical,
                    summary.serious,
                    summary.moderate,
                    summary.minor
                ),
            );
        } else if checked > 0 {
            status.add_ok_to_summary(
                "accessibility-problems",
                &format!("No accessibility problems found automatically on {checked} page(s) ({standard})"),
            );
        }
        if summary.reviews > 0 {
            status.add_notice_to_summary(
                "accessibility-reviews",
                &format!(
                    "{} kind(s) of possible accessibility problems to check by hand",
                    summary.reviews
                ),
            );
        }
        if summary.documents_with_problems > 0 {
            status.add_warning_to_summary(
                "accessibility-documents",
                &format!(
                    "{} of {} PDF document(s) with accessibility problems",
                    summary.documents_with_problems, doc.coverage.documents
                ),
            );
        }
        let failed = doc.coverage.pages - checked;
        if !doc.selection.scope.pages() {
            if doc.coverage.documents == 0 {
                status.add_notice_to_summary("accessibility-not-checked", "No PDF document was found to check");
            } else if doc.coverage.documents_checked == 0 {
                let text = format!(
                    "None of {} PDF document(s) could be opened to check",
                    doc.coverage.documents
                );
                status.add_warning_to_summary("accessibility-not-checked", &text);
            } else if summary.documents_with_problems == 0 {
                let checked = doc.coverage.documents_checked;
                let text = format!("No accessibility problems found automatically in {checked} PDF document(s)");
                status.add_ok_to_summary("accessibility-documents", &text);
            }
        } else if failed > 0 || doc.coverage.pages == 0 {
            status.add_warning_to_summary(
                "accessibility-not-checked",
                &format!("{failed} page(s) could not be checked for accessibility, {checked} were"),
            );
        }
    }

    fn table(doc: &AccessibilityDoc) -> SuperTable {
        let data = doc
            .issues
            .iter()
            .enumerate()
            .map(|(index, issue)| {
                let criteria: Vec<&str> = issue.criteria.iter().map(|c| c.number).collect();
                HashMap::from([
                    // Keeps the order of the report.
                    ("order".to_string(), format!("{index:05}")),
                    (
                        "kind".to_string(),
                        match issue.kind {
                            Kind::Problem => "Problem",
                            Kind::Review => "Check by hand",
                            Kind::Recommendation => "Recommendation",
                        }
                        .to_string(),
                    ),
                    ("impact".to_string(), issue.impact.label().to_string()),
                    ("issue".to_string(), issue.title.clone()),
                    ("wcag".to_string(), criteria.join(", ")),
                    ("where".to_string(), issue.extent.clone()),
                ])
            })
            .collect();
        let column = |code: &str, name: &str, width: i32, truncate: bool| {
            SuperTableColumn::new(
                code.to_string(),
                name.to_string(),
                width,
                None,
                None,
                truncate,
                false,
                false,
                true,
                None,
            )
        };
        let issue_width = (utils::get_console_width() as i32 - 90).clamp(30, 80);
        let mut table = SuperTable::new(
            SUPER_TABLE_ACCESSIBILITY_AUDIT.to_string(),
            format!("Accessibility audit ({})", doc.standard),
            "No accessibility issues were found automatically.".to_string(),
            vec![
                column("kind", "Kind", 14, false),
                column("impact", "Impact", 8, false),
                column("issue", "Issue", issue_width, true),
                column("wcag", "WCAG", 12, true),
                column("where", "Where", 30, true),
            ],
            true,
            Some("order".to_string()),
            "ASC".to_string(),
            None,
            None,
            None,
        );
        table.set_data(data);
        table
    }
}

const MAX_REDIRECTS: usize = 10;

/// Whether the user asked for this very address.
fn is_asked(url: &VisitedUrl) -> bool {
    [UrlSource::InitUrl as i32, UrlSource::UrlList as i32].contains(&url.source_attr)
}

/// Where a redirect leads.
fn redirect_target(status: &Status, url: &VisitedUrl) -> Option<url::Url> {
    if !(300..400).contains(&url.status_code) {
        return None;
    }
    let headers = status.get_url_headers(&url.uq_id)?;
    let mut target = url::Url::parse(&url.url).ok()?.join(headers.get("location")?).ok()?;
    target.set_fragment(None);
    Some(target)
}

/// The addresses the user asked for, by the id of the URL they lead to: themselves, or the end of
/// their redirects as far as it was visited.
fn asked_by_target<'a>(status: &Status, visited: &'a [VisitedUrl]) -> HashMap<&'a str, Vec<String>> {
    let by_url: HashMap<&str, &VisitedUrl> = visited.iter().map(|u| (u.url.as_str(), u)).collect();
    let mut asked_as: HashMap<&str, Vec<String>> = HashMap::new();
    for asked in visited.iter().filter(|u| is_asked(u)) {
        let mut end = asked;
        for _ in 0..MAX_REDIRECTS {
            let next = redirect_target(status, end).and_then(|target| by_url.get(target.as_str()).copied());
            let Some(next) = next else { break };
            end = next;
        }
        asked_as.entry(end.uq_id.as_str()).or_default().push(asked.url.clone());
    }
    asked_as
}

/// The page the user asked for when this is it, or where it redirects to: the start page, or one of
/// `--url-list`, which may be on any host.
fn asked_for<'a>(url: &'a VisitedUrl, by_id: &HashMap<&str, &'a VisitedUrl>) -> Option<&'a VisitedUrl> {
    let mut source = url;
    for _ in 0..MAX_REDIRECTS {
        if is_asked(source) {
            return Some(source);
        }
        if source.source_attr != UrlSource::Redirect as i32 {
            return None;
        }
        source = by_id.get(source.source_uq_id.as_str())?;
    }
    None
}

/// The pages the user asked for that are not among `pages`, with the reason: the server did not answer
/// with a page, or they redirect to an address that is not in the report either.
fn not_opened(status: &Status, visited: &[VisitedUrl], pages: &[(String, PageAudit)]) -> Vec<(String, PageAudit)> {
    let listed: HashSet<&str> = pages.iter().map(|(url, _)| url.as_str()).collect();
    let by_url: HashMap<&str, &VisitedUrl> = visited.iter().map(|u| (u.url.as_str(), u)).collect();
    let reason = |asked: &VisitedUrl| {
        let mut page = asked;
        for _ in 0..MAX_REDIRECTS {
            if listed.contains(page.url.as_str()) {
                return None;
            }
            let Some(target) = redirect_target(status, page) else {
                break;
            };
            match by_url.get(target.as_str()) {
                Some(next) => page = next,
                None if is_same_place(&asked.url, target.as_str()) => {
                    return Some(PageAudit::failed(format!(
                        "the page redirects to {target}, which was not opened"
                    )));
                }
                None => return Some(leads_elsewhere(target.as_str())),
            }
        }
        match page.status_code {
            200 if page.content_type != ContentTypeId::Html => None,
            200 => Some(leads_elsewhere(&page.url)),
            code if code > 0 => Some(PageAudit::failed(format!("the server answered with status {code}"))),
            _ => Some(PageAudit::failed("the page could not be loaded".to_string())),
        }
    };
    let asked = visited.iter().filter(|u| is_asked(u));
    asked
        .filter_map(|asked| Some((asked.url.clone(), reason(asked)?)))
        .collect()
}

fn host_of(url: &str) -> String {
    ParsedUrl::parse(url, None).host.unwrap_or_default()
}

/// Whether two addresses are of the same host. For `localhost` and IP addresses the port has to be the
/// same too, because there it tells unrelated sites apart.
fn is_same_place(a: &str, b: &str) -> bool {
    let (a, b) = (ParsedUrl::parse(a, None), ParsedUrl::parse(b, None));
    let (Some(host), Some(other)) = (&a.host, &b.host) else {
        return false;
    };
    let named = host.contains('.') && host.parse::<std::net::IpAddr>().is_err();
    Crawler::hosts_are_www_equivalent(host, other) && (named || a.port == b.port)
}

fn leads_elsewhere(address: &str) -> PageAudit {
    let url = ParsedUrl::parse(address, None);
    let port = url.port.map_or_else(String::new, |port| format!(":{port}"));
    let host = url.host.unwrap_or_default();
    PageAudit::failed(format!("the page leads to another site, {host}{port}"))
}

/// The linked PDF documents that were not downloaded because they are on other hosts.
fn note_of_other_hosts(status: &Status, visited: &[VisitedUrl]) -> Option<String> {
    let skipped = status.get_skipped_urls();
    let visited: HashSet<&str> = visited.iter().map(|url| url.url.as_str()).collect();
    let documents: Vec<&str> = skipped
        .iter()
        .filter(|entry| matches!(entry.reason, SkippedReason::NotAllowedHost))
        .map(|entry| entry.url.as_str())
        .filter(|url| !visited.contains(url))
        .filter(|url| {
            let path = url.split(['?', '#']).next().unwrap_or_default();
            path.to_ascii_lowercase().ends_with(".pdf")
        })
        .collect();
    let first = documents.first()?;
    let skipped = match documents.len() {
        1 => format!("1 linked PDF document on another host was not checked: {first}."),
        n => format!("{n} linked PDF documents on other hosts were not checked, for example {first}."),
    };
    Some(format!(
        "{skipped} The option --allowed-domain-for-crawling adds a host."
    ))
}

/// Check a visited URL if it is a PDF; `None` for anything else.
fn audit_document(status: &Status, url: &VisitedUrl) -> Option<PdfAudit> {
    let declared = url
        .content_type_header
        .as_deref()
        .is_some_and(|t| t.to_ascii_lowercase().contains("application/pdf"));
    let possible = declared || matches!(url.content_type, ContentTypeId::Document | ContentTypeId::Other);
    if !possible {
        return None;
    }
    let Some(body) = status.get_url_body(&url.uq_id).filter(|body| !body.is_empty()) else {
        let reason = "The file could not be downloaded completely, for example because of the time limit (--timeout).";
        return declared.then(|| PdfAudit::unreadable(reason));
    };
    if !pdf::is_pdf(&body) {
        return declared.then(|| PdfAudit::unreadable("The server sent something else than a PDF file."));
    }
    // A file can be damaged in ways the parser does not expect.
    let audit = catch_unwind(|| pdf::audit(&body));
    Some(audit.unwrap_or_else(|_| PdfAudit::unreadable("The file is damaged and could not be read.")))
}

impl Analyzer for AccessibilityAuditAnalyzer {
    fn analyze(&mut self, status: &Status, output: &mut dyn Output) {
        let doc = self.build(status);
        let table = Self::table(&doc);
        output.add_super_table(&table);
        status.add_super_table_at_end(table);
        Self::set_findings_to_summary(status, &doc);
        status.set_accessibility_doc(doc);
    }

    fn should_be_activated(&self) -> bool {
        self.activated
    }

    fn get_order(&self) -> i32 {
        174
    }

    fn get_name(&self) -> &str {
        "AccessibilityAuditAnalyzer"
    }

    fn get_exec_times(&self) -> &HashMap<String, f64> {
        self.base.get_exec_times()
    }

    fn get_exec_counts(&self) -> &HashMap<String, usize> {
        self.base.get_exec_counts()
    }
}

//! The accessibility report of a run (`--accessibility-audit`): the parts of its JSON file
//! (artifact kind `accessibility-json`) that the Accessibility tab shows. The full report is the
//! crawler's own HTML file, which the tab opens.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use siteone_crawler::options::core_options::{GROUP_ACCESSIBILITY, GROUP_BROWSER};

use super::config::{CrawlConfig, Value};
use super::retry::{CREDENTIALS, REQUEST_OPTIONS, may_send_credentials};
use super::run_state::RunState;
use super::schema::OptionSchema;

/// The option that turns the audit on.
pub const AUDIT: &str = "--accessibility-audit";
/// The list of pages and documents of a run that checks them again; the one for a single issue has its
/// id in the name, see [`recheck_file`].
const RECHECK_FILE: (&str, &str) = ("accessibility-recheck", ".txt");
/// Pages and documents checked again at most: enough to see every place of a template again.
pub const RECHECK_MAX: usize = 100;

pub const KIND_JSON: &str = "accessibility-json";
pub const KIND_HTML: &str = "accessibility-html";
pub const KIND_CSV: &str = "accessibility-csv";

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccessibilityDoc {
    pub standard: String,
    pub score: Option<f64>,
    pub summary: Summary,
    pub coverage: Coverage,
    pub issues: Vec<Issue>,
    pub pages: Vec<Page>,
    pub documents: Vec<Document>,
    /// Whether only some pages were asked for.
    pub partial: bool,
    pub comparison: Option<Comparison>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Summary {
    pub verdict: String,
    pub problems: usize,
    pub critical: usize,
    pub serious: usize,
    pub reviews: usize,
    pub recommendations: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Coverage {
    pub pages: usize,
    pub pages_checked: usize,
    pub documents_checked: usize,
    /// Addresses that were asked for and checked, also where they redirect; not in the reports of
    /// earlier versions.
    pub asked_checked: Option<usize>,
}

/// What an issue is worth: a certain failure, something for a person to decide, or good practice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Problem,
    Recommendation,
    /// Also for a kind of a newer crawler: a person has to look at it.
    #[default]
    #[serde(other)]
    Review,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Issue {
    pub id: String,
    /// The rule: the same one can be certain of one element and ask a person about the next one.
    pub rule: String,
    pub kind: Kind,
    pub impact: String,
    pub title: String,
    pub why: String,
    pub affects: Vec<String>,
    pub fix: Vec<String>,
    pub fix_by: Vec<String>,
    pub effort: String,
    pub check: String,
    pub criteria: Vec<Criterion>,
    pub extent: String,
    pub site_wide: bool,
    pub documents: Vec<usize>,
    pub places: Vec<Place>,
    pub places_omitted: usize,
    /// Whether the earlier report did not have it anywhere.
    pub new: bool,
    /// Places and documents that did not have it in the earlier report, at least on some element.
    pub new_places: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Criterion {
    pub number: String,
    pub name: String,
    pub level: String,
    /// The W3C page that explains it.
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Place {
    pub path: String,
    pub region: String,
    pub extent: String,
    pub new: bool,
    /// Elements that did not have it in the earlier report.
    pub new_elements: usize,
    pub pages: Vec<usize>,
    pub contrast: Option<Contrast>,
    pub example: Option<Example>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Contrast {
    pub text: String,
    pub background: String,
    pub ratio: f64,
    pub required: f64,
    /// A passing color and its ratio.
    pub better_text: Option<(String, f64)>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Example {
    pub selector: String,
    pub html: String,
    pub all: Vec<String>,
    pub any: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Page {
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Document {
    pub url: String,
    pub findings: Vec<DocumentFinding>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct DocumentFinding {
    pub issue: usize,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Comparison {
    pub previous_date: String,
    /// Only when the two scans can be compared; `difference` says why not.
    pub previous_score: Option<f64>,
    pub difference: Option<String>,
    /// What changed, in a sentence or two.
    pub text: String,
    pub fixed: Vec<Fixed>,
    pub unchecked: Vec<Unchecked>,
}

/// Pages and documents with an issue that were not checked again.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Unchecked {
    /// The id the issue had.
    pub id: String,
    pub kind: Kind,
    pub count: usize,
    /// Their addresses; the report does not list all when there are very many.
    pub pages: Vec<String>,
    pub documents: Vec<String>,
}

/// A place, or a document, where an issue was not found any more, at least on some elements.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Fixed {
    /// The id the issue had.
    pub id: String,
    pub kind: Kind,
    pub title: String,
    /// The path of the place, with its colors if it is about contrast, or the address of a document.
    pub place: String,
    pub document: bool,
    /// Pages that had it, and how many of them were checked again.
    pub pages: usize,
    pub pages_checked: usize,
    /// The elements on the pages that were checked again, and how many of them do not have it any more.
    pub elements: usize,
    pub elements_fixed: usize,
}

/// What a run checks again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rechecked {
    /// Pages and documents that were asked for.
    pub requested: usize,
    /// The id of the issue, or all problems.
    pub issue: Option<String>,
}

/// What to check again: addresses, and whether documents or pages are among them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recheck {
    pub urls: Vec<String>,
    /// All pages and documents with the issues, also those beyond [`RECHECK_MAX`].
    pub total: usize,
    pub pages: bool,
    pub documents: bool,
    /// Whether a page of every place is among them.
    pub every_place: bool,
}

/// The report of a run as far as it could be read.
#[derive(Debug, Default)]
pub enum AccessibilityLoad {
    /// The run announced no accessibility report.
    #[default]
    None,
    Loaded(Box<AccessibilityDoc>),
    /// Why the announced file cannot be shown.
    Failed(String),
}

impl AccessibilityLoad {
    pub fn doc(&self) -> Option<&AccessibilityDoc> {
        match self {
            Self::Loaded(doc) => Some(doc),
            _ => None,
        }
    }
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Problem, Kind::Review, Kind::Recommendation];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Problem => "Problems",
            Kind::Review => "To check by hand",
            Kind::Recommendation => "Recommendations",
        }
    }
}

impl AccessibilityDoc {
    pub fn count(&self, kind: Kind) -> usize {
        self.issues.iter().filter(|issue| issue.kind == kind).count()
    }

    /// The addresses of a place, for display.
    pub fn urls<'a>(&'a self, place: &'a Place) -> impl Iterator<Item = &'a str> {
        place
            .pages
            .iter()
            .filter_map(|page| self.pages.get(*page))
            .map(|page| page.url.as_str())
    }

    /// What the check of some pages did not check of an issue, or of all problems.
    pub fn unchecked<'a>(&'a self, issue: Option<&'a str>) -> impl Iterator<Item = &'a Unchecked> {
        let comparison = self.comparison.iter().filter(|_| self.partial);
        comparison
            .flat_map(|comparison| &comparison.unchecked)
            .filter(move |unchecked| issue.map_or(unchecked.kind == Kind::Problem, |id| unchecked.id == id))
    }

    /// The pages and documents of an issue, or of every problem, also those that were to be checked
    /// again and were not. Beyond the limit, those that show each place at least once come first.
    pub fn recheck(&self, issue: Option<&str>) -> Recheck {
        let wanted = |i: &&Issue| issue.map_or(i.kind == Kind::Problem, |id| i.id == id);
        let pages = |indexes: &[usize]| -> Vec<&str> {
            let pages = indexes.iter().filter_map(|i| self.pages.get(*i));
            pages.map(|page| page.url.as_str()).collect()
        };
        let mut lists: Vec<(bool, Vec<&str>)> = Vec::new();
        let mut omitted = 0;
        for issue in self.issues.iter().filter(wanted) {
            omitted += issue.places_omitted;
            lists.extend(issue.places.iter().map(|place| (true, pages(&place.pages))));
            let documents = issue.documents.iter().filter_map(|i| self.documents.get(*i));
            lists.push((false, documents.map(|document| document.url.as_str()).collect()));
        }
        for unchecked in self.unchecked(issue) {
            lists.push((true, unchecked.pages.iter().map(String::as_str).collect()));
            lists.push((false, unchecked.documents.iter().map(String::as_str).collect()));
        }
        let mut recheck = Recheck::default();
        let mut seen = HashSet::new();
        let longest = lists.iter().map(|(_, urls)| urls.len()).max().unwrap_or(0);
        for round in 0..longest {
            for (is_page, urls) in &lists {
                let Some(url) = urls.get(round).filter(|url| seen.insert(**url)) else {
                    continue;
                };
                recheck.total += 1;
                if recheck.urls.len() < RECHECK_MAX {
                    recheck.urls.push(url.to_string());
                    recheck.pages |= *is_page;
                    recheck.documents |= !*is_page;
                }
            }
        }
        let asked: HashSet<&str> = recheck.urls.iter().map(String::as_str).collect();
        let mut places = lists.iter().filter(|(is_page, _)| *is_page);
        recheck.every_place = omitted == 0 && places.all(|(_, urls)| urls.iter().any(|url| asked.contains(url)));
        recheck
    }

    /// The ids of the issues with places that are gone completely, each with these places.
    pub fn fixed(&self) -> Vec<(&str, Vec<&Fixed>)> {
        let mut issues: Vec<(&str, Vec<&Fixed>)> = Vec::new();
        let fixed = self.comparison.iter().flat_map(|comparison| &comparison.fixed);
        for fixed in fixed.filter(|fixed| fixed.elements_fixed == fixed.elements) {
            match issues.iter_mut().find(|(id, _)| *id == fixed.id) {
                Some((_, places)) => places.push(fixed),
                None => issues.push((&fixed.id, vec![fixed])),
            }
        }
        issues
    }

    /// The documents of an issue: address and what was found.
    pub fn documents_of(&self, index: usize) -> impl Iterator<Item = (&str, &str)> {
        self.issues
            .get(index)
            .into_iter()
            .flat_map(|issue| &issue.documents)
            .filter_map(|document| self.documents.get(*document))
            .flat_map(move |document| {
                let findings = document.findings.iter().filter(move |finding| finding.issue == index);
                findings.map(|finding| (document.url.as_str(), finding.detail.as_str()))
            })
    }

    /// An issue as plain text for a ticket: what, why, how to fix it and where.
    pub fn ticket(&self, index: usize) -> String {
        const PLACES: usize = 20;
        const URLS: usize = 10;
        let Some(issue) = self.issues.get(index) else {
            return String::new();
        };
        let plain = |text: &str| text.replace('`', "");
        let criteria: Vec<String> = issue
            .criteria
            .iter()
            .map(|c| format!("WCAG {} {}", c.number, c.name))
            .collect();
        let mut lines = vec![
            format!("Accessibility: {}", issue.title),
            [&[issue.impact.clone(), issue.extent.clone()], criteria.as_slice()]
                .concat()
                .join(" | "),
            String::new(),
            plain(&issue.why),
            String::new(),
            "How to fix it:".to_string(),
        ];
        lines.extend(
            issue
                .fix
                .iter()
                .enumerate()
                .map(|(n, step)| format!("{}. {}", n + 1, plain(step))),
        );
        lines.extend([String::new(), format!("How to check it: {}", plain(&issue.check))]);
        if !issue.places.is_empty() {
            lines.extend([String::new(), "Where:".to_string()]);
        }
        for place in issue.places.iter().take(PLACES) {
            let example = place.example.clone().unwrap_or_default();
            lines.push(format!("- {} ({})", example.selector, place.extent));
            if let Some(contrast) = &place.contrast {
                lines.push(format!("  {}", contrast.advice()));
            }
            lines.push(format!("  {}", example.html));
            lines.extend(self.urls(place).take(URLS).map(|url| format!("  {url}")));
            if place.pages.len() > URLS {
                lines.push(format!("  and {} more pages", place.pages.len() - URLS));
            }
        }
        let hidden = issue.places.len().saturating_sub(PLACES) + issue.places_omitted;
        if hidden > 0 {
            lines.push(format!("and {hidden} more places, see the report"));
        }
        lines.extend(
            self.documents_of(index)
                .map(|(url, detail)| format!("- {url}: {detail}")),
        );
        lines.join("\n")
    }
}

impl Place {
    /// The place as an entry of what was fixed names it.
    pub fn label(&self) -> String {
        match &self.contrast {
            Some(contrast) => format!("{} ({} on {})", self.path, contrast.text, contrast.background),
            None => self.path.clone(),
        }
    }
}

impl Contrast {
    /// "#777777 on #ffffff has a contrast of 4.47:1 and needs 4.5:1. Use #767676 for the text."
    pub fn advice(&self) -> String {
        let mut text = format!(
            "{} on {} has a contrast of {}:1 and needs {}:1.",
            self.text, self.background, self.ratio, self.required
        );
        if let Some((color, _)) = &self.better_text {
            text.push_str(&format!(" Use {color} for the text."));
        }
        text
    }
}

/// The name of the list of addresses for checking an issue, or all problems, again.
pub fn recheck_file(issue: Option<&str>) -> String {
    let (name, extension) = RECHECK_FILE;
    let id: String = issue
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let dot = if id.is_empty() { "" } else { "." };
    format!("{name}{dot}{id}{extension}")
}

/// What a run checks again, when its configuration is that of such a run.
pub fn rechecked(config: &CrawlConfig) -> Option<Rechecked> {
    let text = |name: &str| match config.values.get(name) {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    };
    let list = Path::new(text("--url-list")?).file_name()?.to_str()?;
    let id = list.strip_prefix(RECHECK_FILE.0)?.strip_suffix(RECHECK_FILE.1)?;
    Some(Rechecked {
        requested: text("--max-visited-urls").and_then(|n| n.parse().ok()).unwrap_or(0),
        issue: match id.strip_prefix('.') {
            Some(id) => Some(id.to_string()),
            None if id.is_empty() => None,
            None => return None,
        },
    })
}

/// The address at which a run that checks `recheck` again starts, and whether it may have the user
/// name, password and headers of `run`. The crawler sends them to the whole site it starts at, so that
/// must not be more than the site of `run`: `www.example.com` keeps them from `files.example.com`,
/// `example.com` does not. This holds whatever is listed now, because the new run can be checked again.
pub fn recheck_start(run: &CrawlConfig, recheck: &Recheck) -> Option<(String, bool)> {
    let urls = &recheck.urls;
    let no_wider = |start: &&String| {
        let Ok(mut other) = url::Url::parse(start) else {
            return false;
        };
        let subdomain = other.domain().map(|domain| format!("any.{domain}"));
        let within = match subdomain {
            Some(host) => other.set_host(Some(&host)).is_ok() && may_send_credentials(&run.url, other.as_str()),
            // An IP address has none.
            None => true,
        };
        within && may_send_credentials(&run.url, start)
    };
    let own = urls
        .iter()
        .filter(no_wider)
        // A subdomain would keep them from the site itself.
        .min_by_key(|start| urls.iter().filter(|url| !may_send_credentials(start, url)).count());
    let start = own.or(urls.first())?;
    Some((start.clone(), own.is_some()))
}

/// The configuration that checks `recheck` again as `run` did: how pages are requested, rendered
/// and judged stays, everything else (exports, other reports, AI) is left out. `list` is the file
/// with the addresses.
pub fn recheck_config(run: &CrawlConfig, schema: &OptionSchema, recheck: &Recheck, list: &Path) -> CrawlConfig {
    /// How fast the site may be asked, and what belongs to it.
    const ALSO_KEPT: [&str; 3] = ["--workers", "--max-reqs-per-sec", "--allowed-domain-for-crawling"];
    let (start, own_site) = recheck_start(run, recheck).unwrap_or_default();
    let kept = |name: &str| {
        let group = schema.get(name).map_or("", |spec| spec.group.as_str());
        let asked = REQUEST_OPTIONS.contains(&name) && (own_site || !CREDENTIALS.contains(&name));
        (group == GROUP_ACCESSIBILITY || group == GROUP_BROWSER || asked || ALSO_KEPT.contains(&name))
            && !name.starts_with("--screenshot")
            && !["--accessibility-baseline", "--accessibility-report-dir"].contains(&name)
    };
    let mut config = CrawlConfig::new(start);
    config.skip_action_links = run.skip_action_links;
    config.values = run.values.clone();
    config.values.retain(|name, _| kept(name));
    let scope = match (recheck.pages, recheck.documents) {
        (true, false) => "pages",
        (false, true) => "documents",
        _ => "all",
    };
    let count = recheck.urls.len().to_string();
    let mut set = |name: &str, value: &str| {
        config.values.insert(name.to_string(), Value::Text(value.to_string()));
    };
    set("--accessibility-scope", scope);
    set("--url-list", &list.display().to_string());
    // The listed addresses are queued first, so no link is followed; their redirects do not count.
    set("--max-visited-urls", &count);
    // Whoever turned the interaction checks off does not get them here either.
    const INTERACTION: &str = "--accessibility-interaction-pages";
    if run.values.get(INTERACTION) != Some(&Value::Text("0".to_string())) {
        set(INTERACTION, &count);
    }
    config
}

/// The file of an artifact kind the run announced.
pub fn artifact_path(state: &RunState, kind: &str) -> Option<PathBuf> {
    state
        .artifacts
        .iter()
        .find(|artifact| artifact.kind == kind)
        .and_then(|artifact| artifact.path.clone())
}

/// Reads the report (call it on a worker thread: the file can be large).
pub fn load(path: Option<&Path>) -> AccessibilityLoad {
    let Some(path) = path else {
        return AccessibilityLoad::None;
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return AccessibilityLoad::Failed("The file of the report no longer exists.".to_string());
        }
        Err(error) => return AccessibilityLoad::Failed(format!("The report cannot be opened: {error}.")),
    };
    match serde_json::from_reader(BufReader::new(file)) {
        Ok(doc) => AccessibilityLoad::Loaded(Box::new(doc)),
        Err(error) => AccessibilityLoad::Failed(format!("The report cannot be read: {error}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = r##"{
        "schema": "siteone-crawler/accessibility/1", "standard": "WCAG 2.2 Level AA", "score": 6.5,
        "summary": {"verdict": "1 different problem on 2 of 2 pages.", "problems": 1, "reviews": 1},
        "coverage": {"pages": 2, "pagesChecked": 2, "somethingNew": true},
        "issues": [
            {"id": "color-contrast", "kind": "problem", "impact": "serious", "title": "Text with too little contrast",
             "why": "People cannot read it.", "fix": ["Change `color`."], "check": "Look.", "extent": "2 of 2 pages",
             "criteria": [{"number": "1.4.3", "name": "Contrast (Minimum)", "level": "AA", "url": "https://w3.org"}],
             "places": [{"path": "p", "region": "main", "extent": "2 of 2 pages", "pages": [0, 1, 9],
                "contrast": {"text": "#777777", "background": "#ffffff", "ratio": 4.47, "required": 4.5, "betterText": ["#767676", 4.54]},
                "example": {"page": 0, "selector": "p.note", "html": "<p class=\"note\">", "all": [], "any": []}}]},
            {"id": "pdf-untagged", "kind": "from-the-future", "documents": [0]}
        ],
        "pages": [{"url": "https://example.com/"}, {"url": "https://example.com/a"}],
        "documents": [{"url": "https://example.com/a.pdf", "findings": [{"issue": 1, "detail": "No tags."}]}]
    }"##;

    #[test]
    fn a_report_is_read_and_unknown_parts_are_harmless() {
        let doc: AccessibilityDoc = serde_json::from_str(DOC).expect("parses");
        assert_eq!(doc.score, Some(6.5));
        assert_eq!((doc.count(Kind::Problem), doc.count(Kind::Review)), (1, 1));
        let urls: Vec<&str> = doc.urls(&doc.issues[0].places[0]).collect();
        assert_eq!(urls, ["https://example.com/", "https://example.com/a"]);
        let documents: Vec<_> = doc.documents_of(1).collect();
        assert_eq!(documents, [("https://example.com/a.pdf", "No tags.")]);
    }

    #[test]
    fn a_ticket_says_what_why_how_and_where() {
        let doc: AccessibilityDoc = serde_json::from_str(DOC).expect("parses");
        let ticket = doc.ticket(0);
        for part in [
            "Accessibility: Text with too little contrast",
            "serious | 2 of 2 pages | WCAG 1.4.3 Contrast (Minimum)",
            "1. Change color.",
            "Use #767676 for the text.",
            "p.note (2 of 2 pages)",
            "https://example.com/a",
        ] {
            assert!(ticket.contains(part), "{part} missing in:\n{ticket}");
        }
        assert!(doc.ticket(1).contains("https://example.com/a.pdf: No tags."));
        assert_eq!(doc.ticket(7), "");
    }

    #[test]
    fn the_pages_of_an_issue_are_checked_again_as_before() {
        use crate::model::config::check_argv;
        use crate::model::secrets::SecretValues;

        let doc: AccessibilityDoc = serde_json::from_str(DOC).expect("parses");
        let one = doc.recheck(Some("color-contrast"));
        assert_eq!(one.urls, ["https://example.com/", "https://example.com/a"]);
        assert!(one.pages && !one.documents);
        assert_eq!(doc.recheck(None), one, "only problems are checked again by default");
        let documents = doc.recheck(Some("pdf-untagged"));
        assert_eq!(documents.urls, ["https://example.com/a.pdf"]);

        let dir = tempfile::tempdir().expect("temp dir");
        let list = dir.path().join(recheck_file(Some("color-contrast")));
        std::fs::write(&list, one.urls.join("\n")).expect("written");
        let schema = OptionSchema::load();
        let mut run = CrawlConfig::new("https://example.com/");
        for (name, value) in [
            (AUDIT, Value::Bool(true)),
            ("--accessibility-standard", Value::Text("wcag21aa".to_string())),
            ("--accessibility-baseline", Value::Text("old.json".to_string())),
            ("--timeout", Value::Text("20".to_string())),
            ("--workers", Value::Text("1".to_string())),
            ("--sitemap-xml-file", Value::Text("sitemap.xml".to_string())),
            ("--single-page", Value::Bool(true)),
        ] {
            run.values.insert(name.to_string(), value);
        }
        assert_eq!(rechecked(&run), None);
        let config = recheck_config(&run, &schema, &one, &list);
        let mut expected = Rechecked {
            requested: 2,
            issue: Some("color-contrast".to_string()),
        };
        assert_eq!(rechecked(&config), Some(expected.clone()));
        let all = recheck_config(&run, &schema, &one, &dir.path().join(recheck_file(None)));
        expected.issue = None;
        assert_eq!(rechecked(&all), Some(expected));
        let own_list = recheck_config(&run, &schema, &one, Path::new("pages.txt"));
        assert_eq!(rechecked(&own_list), None);
        let names: Vec<&str> = config.values.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                AUDIT,
                "--accessibility-interaction-pages",
                "--accessibility-scope",
                "--accessibility-standard",
                "--max-visited-urls",
                "--timeout",
                "--url-list",
                "--workers",
            ]
        );
        let argv = config.to_argv(&schema, &SecretValues::default());
        assert!(argv.contains(&"--accessibility-scope=pages".to_string()), "{argv:?}");
        assert_eq!(check_argv(&argv), Ok(()));
    }

    #[test]
    fn credentials_go_only_to_the_site_of_the_run() {
        let schema = OptionSchema::load();
        let mut run = CrawlConfig::new("https://example.com/");
        run.skip_action_links = false;
        let cookie = Value::List(vec!["Cookie: s=1".to_string()]);
        run.values.insert("--header".to_string(), cookie);
        let check = |urls: &[&str]| {
            let recheck = Recheck {
                urls: urls.iter().map(|url| url.to_string()).collect(),
                ..Default::default()
            };
            let config = recheck_config(&run, &schema, &recheck, Path::new(&recheck_file(None)));
            assert!(!config.skip_action_links);
            let own = recheck_start(&run, &recheck).expect("an address").1;
            assert_eq!(config.values.contains_key("--header"), own);
            (config.url, own)
        };
        let (own, other) = ("https://www.example.com/a", "https://files.example.net/plan.pdf");
        assert_eq!(check(&[other, own]), (own.to_string(), true));
        assert_eq!(check(&[other]), (other.to_string(), false));
        // From the subdomain the site itself would get nothing.
        let (docs, site) = ("https://docs.example.com/a.pdf", "https://example.com/b.pdf");
        assert_eq!(check(&[docs, site]), (site.to_string(), true));
    }

    #[test]
    fn no_subdomain_gets_credentials_that_the_run_kept_from_it() {
        let start = |run: &str, urls: &[&str]| {
            let recheck = Recheck {
                urls: urls.iter().map(|url| url.to_string()).collect(),
                ..Default::default()
            };
            recheck_start(&CrawlConfig::new(run), &recheck).expect("an address")
        };
        let www = "https://www.example.com/a";
        let (apex, files) = ("https://example.com/own.pdf", "https://files.example.com/plan.pdf");
        assert_eq!(start(www, &[apex, files, www]), (www.to_string(), true));
        assert_eq!(start(www, &[apex, files]), (apex.to_string(), false));
        // A check of only this address would be harmless, but not the next one, which starts from it.
        assert_eq!(start(www, &[apex]), (apex.to_string(), false));
        assert_eq!(start(apex, &[files]), (files.to_string(), true));
        for local in ["http://127.0.0.1:8000/a", "http://localhost:8000/a"] {
            assert_eq!(start(local, &[local]), (local.to_string(), true));
            assert!(!start(local, &[&local.replace("8000", "9000")]).1);
        }
    }

    #[test]
    fn many_pages_are_checked_again_place_by_place() {
        let place = |pages: std::ops::Range<usize>| Place {
            pages: pages.collect(),
            ..Default::default()
        };
        let url = |n: usize| format!("https://example.com/{n}");
        let doc = AccessibilityDoc {
            pages: (0..500).map(|n| Page { url: url(n) }).collect(),
            issues: vec![Issue {
                kind: Kind::Problem,
                places: vec![place(0..400), place(450..451)],
                ..Default::default()
            }],
            ..Default::default()
        };
        let recheck = doc.recheck(None);
        assert_eq!((recheck.urls.len(), recheck.total), (RECHECK_MAX, 401));
        assert_eq!(recheck.urls[1], url(450));
        assert!(recheck.every_place);
        let many = AccessibilityDoc {
            issues: vec![Issue {
                places: (0..RECHECK_MAX + 1).map(|n| place(n..n + 1)).collect(),
                ..doc.issues[0].clone()
            }],
            ..doc
        };
        assert!(!many.recheck(None).every_place);
    }

    #[test]
    fn what_a_recheck_left_out_is_checked_next() {
        let url = |n: usize| format!("https://example.com/{n}.pdf");
        let mut doc = AccessibilityDoc {
            partial: true,
            comparison: Some(Comparison {
                unchecked: vec![Unchecked {
                    id: "pdf-title-missing".to_string(),
                    kind: Kind::Problem,
                    count: 2,
                    documents: vec![url(1), url(2)],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let recheck = doc.recheck(None);
        assert_eq!(recheck.urls, [url(1), url(2)]);
        assert!(recheck.documents && !recheck.pages);
        assert_eq!(doc.recheck(Some("image-alt")).urls.len(), 0);
        // After an audit of the site they are gone from it.
        doc.partial = false;
        assert_eq!(doc.recheck(None).urls.len(), 0);
    }

    #[test]
    fn a_missing_or_damaged_file_is_explained() {
        assert!(matches!(load(None), AccessibilityLoad::None));
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("accessibility.json");
        assert!(matches!(load(Some(&path)), AccessibilityLoad::Failed(_)));
        std::fs::write(&path, "{\"issues\": 3}").expect("written");
        assert!(matches!(load(Some(&path)), AccessibilityLoad::Failed(_)));
        std::fs::write(&path, DOC).expect("written");
        assert!(load(Some(&path)).doc().is_some());
    }

    /// The crawler's own report parses into this model, field by field.
    #[test]
    fn the_report_of_the_crawler_fits() {
        use siteone_crawler::accessibility::doc::{AccessibilityDoc as Report, Input};
        let report = Report::build(Input {
            site: "https://example.com/".to_string(),
            host: "example.com".to_string(),
            generated_at: "2026-12-25 10:00".to_string(),
            crawler_version: "1".to_string(),
            selection: Default::default(),
            pages: vec![("https://example.com/".to_string(), page_audit())],
            documents: Vec::new(),
            notes: Vec::new(),
            partial: false,
            previous: None,
        });
        let json = serde_json::to_string(&report).expect("serializes");
        let doc: AccessibilityDoc = serde_json::from_str(&json).expect("parses");
        assert_eq!(doc.standard, "WCAG 2.2 Level AA");
        assert_eq!(doc.summary.critical, 1);
        assert!(!doc.summary.verdict.is_empty());
        let issue = &doc.issues[0];
        assert_eq!((issue.kind, issue.impact.as_str()), (Kind::Problem, "critical"));
        assert_eq!(issue.extent, "1 of 1 page");
        assert!(!issue.why.is_empty() && !issue.fix.is_empty() && !issue.fix_by.is_empty());
        assert_eq!(issue.criteria[0].number, "1.1.1");
        let place = &issue.places[0];
        assert_eq!(place.extent, "1 of 1 page");
        assert_eq!(place.example.as_ref().expect("example").selector, "img");
        assert_eq!(doc.urls(place).count(), 1);
    }

    /// So does what a check of some pages says about an earlier report: every field has a default here,
    /// so another name in the file would go unnoticed.
    #[test]
    fn the_comparison_of_the_crawler_fits() {
        use siteone_crawler::accessibility::compare::Previous;
        use siteone_crawler::accessibility::doc::{AccessibilityDoc as Report, DocumentInput, Input};
        use siteone_crawler::accessibility::page_audit::PageAudit;
        use siteone_crawler::accessibility::pdf::PdfAudit;

        let url = |n: usize| format!("https://example.com/{n}");
        let images = |rule: &str, count: usize| {
            let mut audit = page_audit();
            audit.findings[0].rule = rule.to_string();
            audit.findings[0].components[0].count = count;
            audit
        };
        let report = |pages: Vec<(String, PageAudit)>, documents: usize, previous: Option<Previous>| {
            let document = |n: usize| DocumentInput {
                url: format!("https://example.com/{n}.pdf"),
                found_on: None,
                asked_as: Vec::new(),
                audit: PdfAudit::unreadable("It is damaged."),
            };
            let doc = Report::build(Input {
                site: url(0),
                host: "example.com".to_string(),
                generated_at: "2026-12-25 10:00".to_string(),
                crawler_version: "1".to_string(),
                selection: Default::default(),
                pages,
                documents: (0..documents).map(document).collect(),
                notes: Vec::new(),
                partial: previous.is_some(),
                previous,
            });
            serde_json::to_string(&doc).expect("serializes")
        };
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("before.json");
        let before = (0..3).map(|n| (url(n), images("image-alt", 3))).collect();
        std::fs::write(&file, report(before, 1, None)).expect("written");
        let now = vec![(url(0), images("image-alt", 1)), (url(1), images("label", 2))];
        let json = report(now, 0, Previous::read(&file).ok());
        let doc: AccessibilityDoc = serde_json::from_str(&json).expect("parses");

        assert!(doc.partial);
        let comparison = doc.comparison.as_ref().expect("a comparison");
        assert_eq!(
            comparison.text,
            "1 place or document with a problem is new. 1 is fixed in part."
        );
        let fixed = &comparison.fixed[0];
        assert_eq!((fixed.id.as_str(), fixed.kind), ("image-alt", Kind::Problem));
        assert_eq!((fixed.pages, fixed.pages_checked), (3, 2));
        assert_eq!((fixed.elements, fixed.elements_fixed), (6, 5));
        let problems: Vec<&Unchecked> = doc.unchecked(None).collect();
        assert_eq!((problems.len(), problems[0].count), (1, 1));
        assert_eq!(problems[0].pages, [url(2)]);
        let documents: Vec<&Unchecked> = doc.unchecked(Some("pdf-unreadable")).collect();
        assert_eq!(documents[0].documents, ["https://example.com/0.pdf"]);
        let issue = |rule: &str| doc.issues.iter().find(|issue| issue.rule == rule).expect("an issue");
        assert!(issue("label").new && issue("label").new_places == 1 && !issue("image-alt").new);
        let place = &issue("label").places[0];
        assert_eq!((place.new, place.new_elements), (true, 2));
        assert_eq!(fixed.place, issue("image-alt").places[0].label());
    }

    fn page_audit() -> siteone_crawler::accessibility::page_audit::PageAudit {
        serde_json::from_str(
            r#"{"findings": [{"rule": "image-alt", "outcome": "violation", "impact": "critical", "elements": 1,
                "components": [{"path": "main > img", "count": 1, "examples": [{"selector": "img", "html": "<img>"}]}]}]}"#,
        )
        .expect("a page audit")
    }
}

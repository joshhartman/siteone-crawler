// SiteOne Crawler - The accessibility report of a whole site
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Turns the audits of single pages and documents into what a person can act on: one issue per
// rule, with the places of the template that have it (one change there repairs every page listed),
// sorted by how much fixing it helps. The same model feeds the HTML, JSON and CSV files, the tab of
// the main HTML report, the score, and the GUI, which reads the JSON.
//
// Three kinds of issues are kept apart. A problem is a certain failure of the chosen standard. A
// review is something only a person can decide. A recommendation is good practice that the
// standard does not ask for. Only problems count for the score.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::accessibility::compare::{Comparison, Previous};
use crate::accessibility::contrast::ContrastAdvice;
use crate::accessibility::guide::{self, Guide};
use crate::accessibility::page_audit::{Impact, Outcome, PageAudit, PageComponent, PageFinding, Shot};
use crate::accessibility::pdf::{self, PdfAudit};
use crate::accessibility::selection::Selection;
use crate::accessibility::standard::{Automation, Criterion, REGULATIONS, Standard};
use crate::output::output::AccessibilityStats;
use crate::scoring::quality_score::Deduction;

pub const SCHEMA: &str = "siteone-crawler/accessibility/1";
/// Found by comparing pages, not by the audit of one.
pub const DUPLICATE_TITLE: &str = "page-title-duplicate";
/// Rules that only run on the pages with interaction checks.
pub const INTERACTION_RULES: [&str; 5] = [
    "text-spacing",
    "reflow",
    "focus-not-visible",
    "focus-obscured",
    "keyboard-trap",
];
/// Places of an issue in the JSON file; the CSV file has all.
const MAX_PLACES: usize = 200;
/// Landmarks that belong to the template of the site.
const SHARED_REGIONS: [&str; 3] = ["header", "footer", "navigation"];
/// Share of the pages from which a place counts as part of the template of the whole site.
const SITE_WIDE_SHARE: f64 = 0.6;
const SITE_WIDE_MIN_PAGES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Problem,
    Review,
    Recommendation,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibilityDoc {
    pub schema: &'static str,
    pub site: String,
    pub host: String,
    pub generated_at: String,
    pub crawler_version: String,
    /// Rule engine and version.
    pub engine: String,
    /// E.g. "WCAG 2.2 Level AA", and the option value for it.
    pub standard: String,
    pub standard_id: String,
    pub selection: Selection,
    /// Whether only some pages were asked for, not the site.
    pub partial: bool,
    /// 0 to 10; `None` when nothing could be checked, or no page of a scan that includes pages.
    pub score: Option<f64>,
    pub summary: Summary,
    pub coverage: Coverage,
    /// Sorted: problems first, and those that help most when fixed first.
    pub issues: Vec<Issue>,
    pub pages: Vec<Page>,
    pub documents: Vec<DocumentEntry>,
    pub criteria: Vec<CriterionStatus>,
    pub regulations: Vec<RegulationStatus>,
    pub comparison: Option<Comparison>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// The result in one or two sentences.
    pub verdict: String,
    pub problems: usize,
    pub critical: usize,
    pub serious: usize,
    pub moderate: usize,
    pub minor: usize,
    pub reviews: usize,
    pub recommendations: usize,
    pub pages_with_problems: usize,
    pub documents_with_problems: usize,
    /// Issues to start with, as indexes into `issues`, and the score once they are fixed.
    pub start_with: Vec<usize>,
    pub score_after: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    /// HTML pages the crawl found, and how many of them were checked.
    pub pages: usize,
    pub pages_checked: usize,
    /// Pages that also got the keyboard, zoom and text spacing checks.
    pub pages_with_interaction: usize,
    pub documents: usize,
    pub documents_checked: usize,
    /// Embedded frames that cannot be checked, usually because they are of other sites.
    pub frames_skipped: usize,
    /// Embedded frames beyond the number that is checked of one page.
    pub frames_over_limit: usize,
    /// Addresses the user asked for whose page or document was checked, also behind a redirect.
    pub asked_checked: usize,
    /// Pages by rule of the interaction checks that ran to its end.
    #[serde(skip)]
    pub interaction: HashMap<String, usize>,
    /// What else limits the result.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// Unique in the document: the rule, with `-review` for the unconfirmed cases of a rule.
    pub id: String,
    pub rule: String,
    pub kind: Kind,
    pub impact: Impact,
    pub title: String,
    pub why: String,
    pub affects: Vec<&'static str>,
    pub fix: Vec<&'static str>,
    pub fix_by: Vec<&'static str>,
    pub effort: &'static str,
    pub wrong: String,
    pub right: String,
    pub check: String,
    pub criteria: Vec<CriterionRef>,
    pub reference: Option<&'static str>,
    pub elements: usize,
    /// How far it reaches, e.g. "12 of 45 pages".
    pub extent: String,
    /// Whether all its places are in parts that most pages share.
    pub site_wide: bool,
    /// Indexes into `pages` and `documents`.
    pub pages: Vec<usize>,
    pub documents: Vec<usize>,
    pub places: Vec<Place>,
    pub places_omitted: usize,
    /// The omitted places, in the file without their examples, for the comparison with a later scan.
    #[serde(serialize_with = "without_examples", skip_serializing_if = "Vec::is_empty")]
    pub more_places: Vec<Place>,
    /// Pages with more places than their audit keeps, so some are missing here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub incomplete_pages: Vec<usize>,
    /// Whether the previous report did not have the issue anywhere.
    pub new: bool,
    /// Places and documents that did not have it in the previous report, at least on some page.
    pub new_places: usize,
    /// The documents among them, as indexes into `documents`.
    pub new_documents: Vec<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CriterionRef {
    pub number: &'static str,
    pub name: &'static str,
    pub level: &'static str,
    pub url: String,
}

/// A part of the template, or of one page, that has the problem.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub path: String,
    pub region: String,
    /// Whether it is a part that most pages share, which is usually repaired once.
    pub site_wide: bool,
    /// Whether the element differs from page to page.
    #[serde(skip)]
    pub varies: bool,
    /// Whether the previous report did not have it anywhere.
    pub new: bool,
    /// Elements that did not have it in the previous report.
    pub new_elements: usize,
    pub elements: usize,
    pub extent: String,
    pub pages: Vec<usize>,
    /// Elements on each of the pages; left out when it is one on each.
    #[serde(skip_serializing_if = "one_each")]
    pub page_elements: Vec<usize>,
    pub contrast: Option<ContrastAdvice>,
    /// One element as an example, and the page it is on.
    pub example: Option<Example>,
    pub shot: Option<Shot>,
}

fn one_each(elements: &[usize]) -> bool {
    elements.iter().all(|n| *n == 1)
}

fn without_examples<S: serde::Serializer>(places: &[Place], serializer: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Short<'a> {
        path: &'a str,
        region: &'a str,
        pages: &'a [usize],
        #[serde(skip_serializing_if = "one_each")]
        page_elements: &'a [usize],
        contrast: &'a Option<ContrastAdvice>,
    }
    serializer.collect_seq(places.iter().map(|place| Short {
        path: &place.path,
        region: &place.region,
        pages: &place.pages,
        page_elements: &place.page_elements,
        contrast: &place.contrast,
    }))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Example {
    pub page: usize,
    pub selector: String,
    pub html: String,
    pub text: String,
    /// What is wrong; every item has to be fixed.
    pub all: Vec<String>,
    /// What is wrong; fixing one of the items is enough.
    pub any: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub url: String,
    pub title: String,
    /// Why the page could not be checked.
    pub error: Option<String>,
    pub interaction: bool,
    /// Embedded frames that were not checked, for any reason.
    pub frames_unchecked: usize,
    /// Addresses the user asked for that redirect to this page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub redirected_from: Vec<String>,
    pub problems: usize,
    pub reviews: usize,
    pub recommendations: usize,
    /// Elements with a problem.
    pub elements: usize,
    /// Indexes into `issues`.
    pub issues: Vec<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentEntry {
    pub url: String,
    pub title: String,
    pub pages: usize,
    pub tagged: bool,
    pub checked: bool,
    /// Addresses the user asked for that redirect to this document.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub redirected_from: Vec<String>,
    /// A page with a link to the document.
    pub found_on: Option<String>,
    pub findings: Vec<DocumentFinding>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentFinding {
    /// Index into `issues`.
    pub issue: usize,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Something certain was found.
    Failed,
    /// Something was found that a person has to decide.
    Review,
    /// Checks ran and found nothing; a person still confirms it.
    Passed,
    /// Nothing about it can be decided, or was there to be checked, automatically.
    Manual,
    /// Its automatic checks were left out of the scan on request.
    LeftOut,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CriterionStatus {
    #[serde(flatten)]
    pub criterion: CriterionRef,
    pub status: Status,
    pub issues: Vec<usize>,
    pub manual_check: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegulationStatus {
    pub name: &'static str,
    pub applies_to: &'static str,
    pub standard: String,
    pub note: &'static str,
    /// Whether the scan covered the standard the regulation asks for.
    pub covered: bool,
    /// Numbers of its criteria by status.
    pub failed: Vec<&'static str>,
    pub review: usize,
    pub passed: usize,
    pub manual: usize,
}

pub struct DocumentInput {
    pub url: String,
    pub found_on: Option<String>,
    /// The addresses the user asked for that led to this document, see [`PageAudit::asked_as`].
    pub asked_as: Vec<String>,
    pub audit: PdfAudit,
}

/// What a report is made from.
pub struct Input {
    pub site: String,
    pub host: String,
    pub generated_at: String,
    pub crawler_version: String,
    pub selection: Selection,
    pub pages: Vec<(String, PageAudit)>,
    pub documents: Vec<DocumentInput>,
    pub notes: Vec<String>,
    pub partial: bool,
    pub previous: Option<Previous>,
}

/// An issue while pages are being added to it.
#[derive(Default)]
struct Draft {
    impact: Option<Impact>,
    elements: usize,
    pages: Vec<usize>,
    documents: Vec<usize>,
    places: BTreeMap<String, Place>,
    incomplete_pages: Vec<usize>,
}

impl AccessibilityDoc {
    pub fn build(input: Input) -> Self {
        let Input {
            selection,
            previous,
            pages: audits,
            documents,
            ..
        } = input;
        let standard = selection.standard;
        let engine = audits.iter().map(|(_, a)| a.engine.clone()).find(|e| !e.is_empty());
        let mut passed: HashSet<String> = HashSet::new();
        let mut drafts: BTreeMap<(String, Kind), Draft> = BTreeMap::new();
        let mut coverage = Coverage {
            pages: audits.len(),
            documents: documents.len(),
            notes: [selection.notes(), input.notes].concat(),
            ..Default::default()
        };

        let duplicates = duplicate_titles(&audits);
        let cut_short = audits.iter().filter(|(_, a)| a.interaction_cut_short).count();
        if cut_short > 0 {
            coverage.notes.push(format!(
                "On {} the keyboard, zoom and text spacing checks could not all be finished, because the page stopped answering.",
                plural(cut_short, "page")
            ));
        }
        let mut pages: Vec<Page> = Vec::with_capacity(audits.len());
        for (index, (url, audit)) in audits.into_iter().enumerate() {
            coverage.frames_skipped += audit.frames_skipped;
            coverage.frames_over_limit += audit.frames_over_limit;
            coverage.pages_checked += usize::from(audit.error.is_none());
            coverage.pages_with_interaction += usize::from(audit.interacted());
            for rule in &audit.interaction_rules {
                *coverage.interaction.entry(rule.clone()).or_default() += 1;
            }
            let interaction = audit.interacted();
            if audit.error.is_none() {
                coverage.asked_checked += audit.asked_as.len();
            }
            let redirected_from = redirected(audit.asked_as, &url);
            passed.extend(audit.passed);
            let mut elements = 0;
            for finding in audit.findings {
                elements += add_finding(&mut drafts, &selection, index, finding);
            }
            pages.push(Page {
                url,
                title: audit.title,
                error: audit.error,
                interaction,
                frames_unchecked: audit.frames_skipped + audit.frames_over_limit,
                redirected_from,
                problems: 0,
                reviews: 0,
                recommendations: 0,
                elements,
                issues: Vec::new(),
            });
        }
        if selection.includes_rule(DUPLICATE_TITLE) {
            add_duplicate_titles(&mut drafts, &duplicates, &pages);
            if duplicates.is_empty() && coverage.pages_checked > 1 {
                passed.insert(DUPLICATE_TITLE.to_string());
            }
        }

        // Findings by rule, kind and detail: the index of the issue is not known yet.
        type Found = Vec<(String, Kind, String)>;
        let mut entries: Vec<(DocumentEntry, Found)> = Vec::new();
        for (index, document) in documents.into_iter().enumerate() {
            let audit = document.audit;
            coverage.documents_checked += usize::from(audit.checked());
            let left_in = audit.passed.iter().filter(|rule| selection.includes_rule(rule));
            passed.extend(left_in.map(|rule| rule.to_string()));
            let mut findings = Vec::new();
            for finding in &audit.findings {
                if !selection.includes_rule(finding.rule) {
                    continue;
                }
                let kind = kind_of(finding.rule, finding.outcome);
                let draft = drafts.entry((finding.rule.to_string(), kind)).or_default();
                draft.impact = Some(finding.impact);
                draft.documents.push(index);
                findings.push((finding.rule.to_string(), kind, finding.detail.clone()));
            }
            if audit.checked() {
                coverage.asked_checked += document.asked_as.len();
            }
            let entry = DocumentEntry {
                checked: audit.checked(),
                redirected_from: redirected(document.asked_as, &document.url),
                url: document.url,
                title: audit.title,
                pages: audit.pages,
                tagged: audit.tagged,
                found_on: document.found_on,
                findings: Vec::new(),
            };
            entries.push((entry, findings));
        }

        if input.partial {
            let pages = pages.iter().filter(|page| page.error.is_none());
            let pages = pages.map(|page| (&page.url, &page.redirected_from));
            let documents = entries.iter().map(|(entry, _)| entry).filter(|entry| entry.checked);
            let documents = documents.map(|entry| (&entry.url, &entry.redirected_from));
            coverage.notes.extend(note_of_redirects(pages.chain(documents)));
        }

        let totals = coverage.totals();
        let mut issues: Vec<Issue> = drafts
            .into_iter()
            .map(|((rule, kind), draft)| finish_issue(rule, kind, draft, standard, &totals))
            .collect();
        let comparison =
            previous.map(|p| Comparison::new(p, &selection, &mut issues, &pages, &document_entries(&entries)));
        issues.sort_by(|a, b| {
            a.kind
                .cmp(&b.kind)
                .then(gain(b, &totals).total_cmp(&gain(a, &totals)))
                .then(b.elements.cmp(&a.elements))
                .then_with(|| a.rule.cmp(&b.rule))
        });

        // Now that the order is fixed, the other views can refer to the issues.
        let index_of: HashMap<(String, Kind), usize> = issues
            .iter()
            .enumerate()
            .map(|(i, issue)| ((issue.rule.clone(), issue.kind), i))
            .collect();
        for (index, issue) in issues.iter().enumerate() {
            for page in &issue.pages {
                let page = &mut pages[*page];
                page.issues.push(index);
                match issue.kind {
                    Kind::Problem => page.problems += 1,
                    Kind::Review => page.reviews += 1,
                    Kind::Recommendation => page.recommendations += 1,
                }
            }
        }
        let documents: Vec<DocumentEntry> = entries
            .into_iter()
            .map(|(mut entry, findings)| {
                entry.findings = findings
                    .into_iter()
                    .map(|(rule, kind, detail)| DocumentFinding {
                        issue: index_of[&(rule, kind)],
                        detail,
                    })
                    .collect();
                entry
            })
            .collect();

        let criteria = criteria_statuses(&selection, &issues, &passed);
        let regulations = regulation_statuses(&selection, &criteria);
        // Documents say nothing about pages that could not be checked.
        let checked = if selection.scope.pages() {
            totals.pages
        } else {
            totals.documents
        };
        let score = (checked > 0).then(|| score(issues.iter(), &totals));
        let mut summary = summarize(&issues, &pages, &documents, &totals, score);
        summary.verdict = verdict(&summary, &selection, &totals, &issues);
        AccessibilityDoc {
            schema: SCHEMA,
            site: input.site,
            host: input.host,
            generated_at: input.generated_at,
            crawler_version: input.crawler_version,
            engine: engine.unwrap_or_default(),
            standard: standard.to_string(),
            standard_id: standard.id(),
            selection,
            partial: input.partial,
            score,
            summary,
            coverage,
            issues,
            pages,
            documents,
            criteria,
            regulations,
            comparison,
        }
    }

    pub fn issues_of(&self, kind: Kind) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(move |i| i.kind == kind)
    }

    /// What counts for the score of the site and the CI gate.
    pub fn stats(&self) -> Option<AccessibilityStats> {
        self.score?;
        let totals = self.coverage.totals();
        let deductions = points(self.issues_of(Kind::Problem), &totals)
            .into_iter()
            .map(|(issue, points)| {
                let fix = issue.fix.first().map_or(String::new(), |f| f.replace('`', ""));
                Deduction::new(format!("{} ({})", issue.title, issue.extent), points).with_fix(fix)
            })
            .collect();
        // A scan of some checks does not take the place of the findings from the HTML source.
        let replaces = totals.pages > 0 && self.selection.checks.is_empty();
        Some(AccessibilityStats {
            critical: self.summary.critical,
            serious: self.summary.serious,
            deductions: replaces.then_some(deductions),
        })
    }
}

impl Issue {
    /// Also those the JSON file leaves out.
    pub fn all_places(&self) -> impl Iterator<Item = &Place> {
        self.places.iter().chain(&self.more_places)
    }
}

impl Impact {
    pub fn label(self) -> &'static str {
        match self {
            Impact::Critical => "Critical",
            Impact::Serious => "Serious",
            Impact::Moderate => "Moderate",
            Impact::Minor => "Minor",
        }
    }
}

/// How many pages and documents were checked.
struct Totals {
    pages: usize,
    interaction: HashMap<String, usize>,
    documents: usize,
    /// Also those that could not be opened.
    all_documents: usize,
}

impl Totals {
    /// Pages a rule was checked on.
    fn pages_of(&self, rule: &str) -> usize {
        if INTERACTION_RULES.contains(&rule) {
            self.interaction.get(rule).copied().unwrap_or(0)
        } else {
            self.pages
        }
    }

    /// Documents a rule was checked on.
    fn documents_of(&self, rule: &str) -> usize {
        if rule == pdf::UNREADABLE {
            self.all_documents
        } else {
            self.documents
        }
    }

    /// "12 of 45 pages".
    fn pages_text(&self, rule: &str, affected: usize) -> String {
        of_total(affected, self.pages_of(rule), "page")
    }

    /// "12 of 45 pages, 1 of 3 documents".
    fn extent(&self, rule: &str, pages: usize, documents: usize) -> String {
        let pages = (pages > 0).then(|| self.pages_text(rule, pages));
        let documents = (documents > 0).then(|| of_total(documents, self.documents_of(rule), "document"));
        [pages, documents].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

fn of_total(affected: usize, total: usize, noun: &str) -> String {
    format!("{affected} of {total} {noun}{}", if total == 1 { "" } else { "s" })
}

impl Coverage {
    fn totals(&self) -> Totals {
        Totals {
            pages: self.pages_checked,
            interaction: self.interaction.clone(),
            documents: self.documents_checked,
            all_documents: self.documents,
        }
    }
}

pub fn plural(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// The result in one or two sentences.
fn verdict(s: &Summary, selection: &Selection, totals: &Totals, issues: &[Issue]) -> String {
    let pages = plural(totals.pages, "page");
    let documents = plural(totals.documents, "PDF document");
    let (checked, nothing) = if selection.scope.pages() {
        let nothing = "No page could be checked, so this report says nothing about the accessibility of the site. \
                       See what was checked for the reasons.";
        (format!("on {pages}"), (totals.pages == 0).then_some(nothing))
    } else {
        let nothing = "No PDF document was found that could be checked.";
        (format!("in {documents}"), (totals.documents == 0).then_some(nothing))
    };
    if let Some(nothing) = nothing {
        return nothing.to_string();
    }
    if s.problems == 0 {
        return match s.reviews {
            0 => format!("The automatic checks found no problems {checked}."),
            1 => {
                format!("The automatic checks found no certain problems {checked}. 1 item needs to be checked by hand.")
            }
            n => format!(
                "The automatic checks found no certain problems {checked}. {n} items need to be checked by hand."
            ),
        };
    }
    let mut on = Vec::new();
    if s.pages_with_problems > 0 {
        on.push(format!("on {} of {pages}", s.pages_with_problems));
    }
    if s.documents_with_problems > 0 {
        on.push(format!("in {} of {documents}", s.documents_with_problems));
    }
    let mut text = format!("{} {}.", plural(s.problems, "different problem"), on.join(" and "));
    match issues.iter().filter(|i| i.kind == Kind::Problem && i.site_wide).count() {
        0 => {}
        1 => text
            .push_str(" One of them is in a part that most pages share. Such a part is usually repaired in one place."),
        n => text.push_str(&format!(
            " {n} of them are in parts that most pages share. Such parts are usually repaired in one place."
        )),
    }
    text
}

fn kind_of(rule: &str, outcome: Outcome) -> Kind {
    match outcome {
        Outcome::Review => Kind::Review,
        Outcome::Violation if guide::criteria_of(rule).is_empty() => Kind::Recommendation,
        Outcome::Violation => Kind::Problem,
    }
}

/// Returns the number of elements with a certain problem.
fn add_finding(
    drafts: &mut BTreeMap<(String, Kind), Draft>,
    selection: &Selection,
    page: usize,
    finding: PageFinding,
) -> usize {
    if !selection.includes_rule(&finding.rule) {
        return 0;
    }
    let kind = kind_of(&finding.rule, finding.outcome);
    let draft = drafts.entry((finding.rule, kind)).or_default();
    draft.impact = match (draft.impact, finding.impact) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    draft.elements += finding.elements;
    if finding.omitted > 0 {
        draft.incomplete_pages.push(page);
    }
    if draft.pages.last() != Some(&page) {
        draft.pages.push(page);
    }
    for component in finding.components {
        add_place(draft, page, component);
    }
    if kind == Kind::Problem { finding.elements } else { 0 }
}

fn add_place(draft: &mut Draft, page: usize, component: PageComponent) {
    let colors = component
        .contrast
        .as_ref()
        .map_or(String::new(), |c| format!("{} {}", c.fg, c.bg));
    let place = draft
        .places
        .entry(format!("{}\n{colors}", component.path))
        .or_insert_with(|| Place {
            path: component.path,
            region: component.region,
            site_wide: false,
            varies: false,
            new: false,
            new_elements: 0,
            elements: 0,
            extent: String::new(),
            pages: Vec::new(),
            page_elements: Vec::new(),
            contrast: component.contrast.as_ref().and_then(ContrastAdvice::of),
            example: None,
            shot: None,
        });
    place.elements += component.count;
    if place.pages.last() == Some(&page) {
        *place.page_elements.last_mut().expect("one for each page") += component.count;
    } else {
        place.pages.push(page);
        place.page_elements.push(component.count);
    }
    // Landmarks and the page itself contain everything, so their code always differs. The code of a
    // large element is cut, and only one example of a page is kept, so several may differ unseen.
    if place.path.contains('>') {
        let differs = |known: &Example| {
            let example = component.examples.first();
            example.is_some_and(|e| (&known.html, &known.text) != (&e.html, &e.text))
        };
        place.varies |= component.count > 1 || place.example.as_ref().is_some_and(differs);
    }
    // The example is the element in the picture, so both come from the same page.
    let first = place.example.is_none();
    if (first || (place.shot.is_none() && component.shot.is_some()))
        && let Some(example) = component.examples.into_iter().next()
    {
        place.example = Some(Example {
            page,
            selector: example.selector,
            html: example.html,
            text: example.text,
            all: example.all,
            any: example.any,
        });
        place.shot = component.shot;
    }
}

/// Titles that several pages share, with the pages. Variants of one address that differ only in
/// their query (pages of a list, sorting) are one page here.
fn duplicate_titles(audits: &[(String, PageAudit)]) -> Vec<(String, Vec<usize>)> {
    let mut by_title: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, (_, audit)) in audits.iter().enumerate() {
        if audit.error.is_none() && !audit.title.is_empty() {
            by_title.entry(&audit.title).or_default().push(index);
        }
    }
    by_title
        .into_iter()
        .filter(|(_, pages)| {
            let addresses: HashSet<&str> = pages
                .iter()
                .map(|p| {
                    audits[*p]
                        .0
                        .split(['?', '#'])
                        .next()
                        .unwrap_or("")
                        .trim_end_matches('/')
                })
                .collect();
            addresses.len() > 1
        })
        .map(|(title, pages)| (title.to_string(), pages))
        .collect()
}

fn add_duplicate_titles(
    drafts: &mut BTreeMap<(String, Kind), Draft>,
    duplicates: &[(String, Vec<usize>)],
    pages: &[Page],
) {
    if duplicates.is_empty() {
        return;
    }
    let draft = drafts.entry((DUPLICATE_TITLE.to_string(), Kind::Review)).or_default();
    draft.impact = Some(Impact::Moderate);
    for (title, affected) in duplicates {
        draft.elements += affected.len();
        draft.pages.extend(affected);
        draft.places.insert(
            title.clone(),
            Place {
                path: format!("title: {title}"),
                region: String::new(),
                site_wide: false,
                varies: true,
                new: false,
                new_elements: 0,
                elements: affected.len(),
                extent: String::new(),
                pages: affected.clone(),
                page_elements: vec![1; affected.len()],
                contrast: None,
                example: Some(Example {
                    page: affected[0],
                    selector: "title".to_string(),
                    html: format!("<title>{}</title>", pages[affected[0]].title),
                    text: String::new(),
                    all: vec![format!("{} pages have this title.", affected.len())],
                    any: Vec::new(),
                }),
                shot: None,
            },
        );
    }
    draft.pages.sort_unstable();
}

fn finish_issue(rule: String, kind: Kind, draft: Draft, standard: Standard, totals: &Totals) -> Issue {
    // A rule without an entry cannot occur (a test compares both lists); it would still be shown.
    let fallback = Guide::default();
    let guide = guide::guide(&rule).unwrap_or(&fallback);
    let mut places: Vec<Place> = draft.places.into_values().collect();
    for place in &mut places {
        // Elements in the same place, such as the pictures of articles, may all need a repair of
        // their own; colors come from a style sheet.
        let shared = SHARED_REGIONS.contains(&place.region.as_str()) || !place.varies || place.contrast.is_some();
        place.site_wide = shared
            && place.pages.len() >= SITE_WIDE_MIN_PAGES
            && place.pages.len() as f64 >= totals.pages_of(&rule) as f64 * SITE_WIDE_SHARE;
        place.extent = totals.pages_text(&rule, place.pages.len());
    }
    places.sort_by(|a, b| {
        // Those with a picture first among equals: the report shows only the first ones.
        (b.pages.len(), b.shot.is_some(), b.elements)
            .cmp(&(a.pages.len(), a.shot.is_some(), a.elements))
            .then_with(|| a.path.cmp(&b.path))
    });
    let shared = !places.is_empty() && draft.documents.is_empty() && places.iter().all(|p| p.site_wide);
    let more_places = places.split_off(places.len().min(MAX_PLACES));
    Issue {
        id: match kind {
            Kind::Review if is_certain_rule(&rule) => format!("{rule}-review"),
            _ => rule.clone(),
        },
        kind,
        impact: draft.impact.unwrap_or(Impact::Moderate),
        title: if guide.title.is_empty() {
            rule.clone()
        } else {
            guide.title.to_string()
        },
        why: guide.why.to_string(),
        affects: guide.users.iter().map(|u| guide::label_of(guide::USERS, u)).collect(),
        fix: guide.fix.clone(),
        fix_by: guide.fix_by.iter().map(|r| guide::label_of(guide::ROLES, r)).collect(),
        effort: guide.effort,
        wrong: guide.wrong.clone(),
        right: guide.right.clone(),
        check: guide.check.to_string(),
        criteria: guide
            .criteria
            .iter()
            .filter(|c| standard.includes(c))
            .map(|c| CriterionRef::of(c))
            .collect(),
        reference: guide.reference,
        elements: draft.elements,
        extent: totals.extent(&rule, draft.pages.len(), draft.documents.len()),
        site_wide: shared && draft.incomplete_pages.is_empty(),
        pages: draft.pages,
        documents: draft.documents,
        places,
        places_omitted: more_places.len(),
        more_places,
        incomplete_pages: draft.incomplete_pages,
        new: false,
        new_places: 0,
        new_documents: Vec::new(),
        rule,
    }
}

/// Whether a rule can also find certain problems, so its cases to review need an id of their own.
fn is_certain_rule(rule: &str) -> bool {
    guide::guide(rule).is_some_and(|g| g.reference.is_some())
}

impl CriterionRef {
    fn of(criterion: &Criterion) -> Self {
        Self {
            number: criterion.number,
            name: criterion.name,
            level: criterion.level_name(),
            url: criterion.understanding_url(),
        }
    }
}

fn document_entries<T>(entries: &[(DocumentEntry, T)]) -> Vec<&DocumentEntry> {
    entries.iter().map(|(entry, _)| entry).collect()
}

/// The addresses that lead to `url`, without itself.
fn redirected(asked_as: Vec<String>, url: &str) -> Vec<String> {
    asked_as.into_iter().filter(|asked| asked != url).collect()
}

/// Which addresses of a list were checked at another one.
fn note_of_redirects<'a>(checked: impl Iterator<Item = (&'a String, &'a Vec<String>)>) -> Option<String> {
    const NAMED: usize = 3;
    let all: Vec<String> = checked
        .flat_map(|(url, from)| from.iter().map(move |from| format!("{from} leads to {url}")))
        .collect();
    let named = all.get(..NAMED).unwrap_or(&all).join(", ");
    let more = match all.len().saturating_sub(NAMED) {
        0 => String::new(),
        n => format!(", and {n} more"),
    };
    (!all.is_empty()).then(|| format!("Where an address redirects, its target was checked: {named}{more}."))
}

/// Points of an impact when all pages have the problem, the most all problems of the impact can
/// cost, and the least a single one costs.
fn weight(impact: Impact) -> (f64, f64, f64) {
    match impact {
        Impact::Critical => (3.0, 8.0, 0.1),
        Impact::Serious => (2.0, 6.0, 0.1),
        Impact::Moderate => (0.75, 2.0, 0.0),
        Impact::Minor => (0.25, 0.5, 0.0),
    }
}

/// How much fixing an issue helps: its impact by the share of the site that has it. The square root
/// keeps a serious problem of a few pages above a small one of all pages.
fn gain(issue: &Issue, totals: &Totals) -> f64 {
    let (full, _, least) = weight(issue.impact);
    let share = |affected: usize, total: usize| (affected as f64 / total.max(1) as f64).min(1.0).sqrt();
    let pages = full * share(issue.pages.len(), totals.pages_of(&issue.rule));
    // Documents count half: they are usually an addition to the pages.
    let part = if totals.pages > 0 { 0.5 } else { 1.0 };
    let documents = full * share(issue.documents.len(), totals.documents_of(&issue.rule)) * part;
    pages.max(documents).max(least)
}

/// Points each problem costs, largest first.
fn points<'a>(problems: impl Iterator<Item = &'a Issue>, totals: &Totals) -> Vec<(&'a Issue, f64)> {
    let mut problems: Vec<(&Issue, f64)> = problems.map(|i| (i, gain(i, totals))).collect();
    problems.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    let mut spent: HashMap<Impact, f64> = HashMap::new();
    problems
        .into_iter()
        .filter_map(|(issue, gain)| {
            let (_, most, _) = weight(issue.impact);
            let spent = spent.entry(issue.impact).or_default();
            let points = round1(gain.min(most - *spent));
            *spent += points;
            (points > 0.0).then_some((issue, points))
        })
        .collect()
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn score<'a>(issues: impl Iterator<Item = &'a Issue>, totals: &Totals) -> f64 {
    let lost: f64 = points(issues.filter(|i| i.kind == Kind::Problem), totals)
        .iter()
        .map(|(_, points)| points)
        .sum();
    round1((10.0 - lost).clamp(0.0, 10.0))
}

fn summarize(
    issues: &[Issue],
    pages: &[Page],
    documents: &[DocumentEntry],
    totals: &Totals,
    current: Option<f64>,
) -> Summary {
    let count = |impact: Impact| {
        issues
            .iter()
            .filter(|i| i.kind == Kind::Problem && i.impact == impact)
            .count()
    };
    let kind = |kind: Kind| issues.iter().filter(|i| i.kind == kind).count();
    // The issues are sorted by gain, so the first problems are the ones to start with.
    let start_with: Vec<usize> = (0..issues.len())
        .filter(|i| issues[*i].kind == Kind::Problem)
        .take(5)
        .collect();
    let after = score(
        issues
            .iter()
            .enumerate()
            .filter(|(i, _)| !start_with.contains(i))
            .map(|(_, issue)| issue),
        totals,
    );
    Summary {
        verdict: String::new(),
        problems: kind(Kind::Problem),
        critical: count(Impact::Critical),
        serious: count(Impact::Serious),
        moderate: count(Impact::Moderate),
        minor: count(Impact::Minor),
        reviews: kind(Kind::Review),
        recommendations: kind(Kind::Recommendation),
        pages_with_problems: pages.iter().filter(|p| p.problems > 0).count(),
        documents_with_problems: documents
            .iter()
            .filter(|d| d.findings.iter().any(|f| issues[f.issue].kind == Kind::Problem))
            .count(),
        score_after: current.filter(|_| !start_with.is_empty()).map(|_| after),
        start_with,
    }
}

fn criteria_statuses(selection: &Selection, issues: &[Issue], passed: &HashSet<String>) -> Vec<CriterionStatus> {
    selection
        .standard
        .criteria()
        .map(|criterion| {
            let found: Vec<usize> = (0..issues.len())
                .filter(|i| issues[*i].criteria.iter().any(|c| c.number == criterion.number))
                .collect();
            let status = if found.iter().any(|i| issues[*i].kind == Kind::Problem) {
                Status::Failed
            } else if !found.is_empty() {
                Status::Review
            } else if criterion.automation == Automation::Partly
                && guide::rules_of(criterion).any(|rule| passed.contains(rule))
            {
                Status::Passed
            } else if criterion.automation == Automation::Partly
                && !guide::rules_of(criterion).any(|rule| selection.includes_rule(rule))
            {
                Status::LeftOut
            } else {
                Status::Manual
            };
            CriterionStatus {
                criterion: CriterionRef::of(criterion),
                status,
                issues: found,
                manual_check: criterion.manual_check,
            }
        })
        .collect()
}

fn regulation_statuses(selection: &Selection, criteria: &[CriterionStatus]) -> Vec<RegulationStatus> {
    REGULATIONS
        .iter()
        .map(|regulation| {
            let asked: HashSet<&str> = regulation.standard.criteria().map(|c| c.number).collect();
            let own = || criteria.iter().filter(|c| asked.contains(c.criterion.number));
            let count = |status: Status| own().filter(|c| c.status == status).count();
            RegulationStatus {
                name: regulation.name,
                applies_to: regulation.applies_to,
                standard: regulation.standard.to_string(),
                note: regulation.note,
                covered: selection.is_complete()
                    && regulation.standard.criteria().all(|c| selection.standard.includes(c)),
                failed: own()
                    .filter(|c| c.status == Status::Failed)
                    .map(|c| c.criterion.number)
                    .collect(),
                review: count(Status::Review),
                passed: count(Status::Passed),
                manual: count(Status::Manual) + count(Status::LeftOut),
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::accessibility::page_audit::{Contrast, ElementExample};
    use crate::accessibility::selection::Scope;
    use crate::accessibility::standard::Standard;

    /// A certain finding of `rule` at `path`.
    pub fn finding(rule: &str, impact: Impact, path: &str) -> PageFinding {
        PageFinding {
            rule: rule.to_string(),
            outcome: Outcome::Violation,
            impact: Some(impact),
            elements: 1,
            omitted: 0,
            components: vec![PageComponent {
                path: path.to_string(),
                region: "main".to_string(),
                count: 1,
                examples: vec![ElementExample {
                    selector: path.to_string(),
                    html: format!("<{path}>"),
                    all: vec!["It is wrong.".to_string()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }
    }

    pub fn page(title: &str, findings: Vec<PageFinding>) -> PageAudit {
        PageAudit {
            engine: "axe-core".to_string(),
            title: title.to_string(),
            findings,
            ..Default::default()
        }
    }

    /// The report of pages named by their number.
    pub fn input(audits: Vec<PageAudit>) -> Input {
        let pages = audits.into_iter().enumerate();
        Input {
            site: "https://example.com/".to_string(),
            host: "example.com".to_string(),
            generated_at: "2026-12-25 10:00".to_string(),
            crawler_version: "1".to_string(),
            selection: Selection::default(),
            pages: pages
                .map(|(n, audit)| (format!("https://example.com/{n}"), audit))
                .collect(),
            documents: Vec::new(),
            notes: Vec::new(),
            partial: false,
            previous: None,
        }
    }

    pub fn document(name: &str, rules: &[&'static str]) -> DocumentInput {
        let findings = rules
            .iter()
            .map(|rule| pdf::PdfFinding {
                rule,
                outcome: Outcome::Violation,
                impact: Impact::Serious,
                detail: "It is missing.".to_string(),
            })
            .collect();
        let audit = PdfAudit {
            findings,
            ..Default::default()
        };
        DocumentInput {
            url: format!("https://example.com/{name}"),
            found_on: None,
            asked_as: Vec::new(),
            audit,
        }
    }

    #[test]
    fn findings_of_one_place_of_the_template_become_one_issue() {
        let pages = (0..5)
            .map(|n| {
                let mut found = vec![finding("image-alt", Impact::Critical, "header > img")];
                if n == 0 {
                    found.push(finding("image-alt", Impact::Critical, "main > img"));
                }
                page(&format!("Page {n}"), found)
            })
            .collect();
        let doc = AccessibilityDoc::build(input(pages));
        assert_eq!(doc.issues.len(), 1);
        let issue = &doc.issues[0];
        assert_eq!((issue.kind, issue.extent.as_str()), (Kind::Problem, "5 of 5 pages"));
        assert_eq!((issue.elements, issue.places.len()), (6, 2));
        assert_eq!(issue.places[0].path, "header > img");
        assert!(issue.places[0].site_wide && !issue.places[1].site_wide && !issue.site_wide);
        assert_eq!(issue.places[1].extent, "1 of 5 pages");
        assert_eq!(doc.pages[0].issues, [0]);
        assert_eq!(doc.summary.critical, 1);
        assert_eq!(doc.summary.start_with, [0]);
        assert_eq!(doc.summary.score_after, Some(10.0));
        assert!(doc.summary.verdict.starts_with("1 different problem on 5 of 5 pages."));
        let failed = doc.criteria.iter().find(|c| c.criterion.number == "1.1.1").unwrap();
        assert_eq!(
            (failed.status, failed.issues.as_slice()),
            (Status::Failed, [0].as_slice())
        );
    }

    #[test]
    fn only_certain_failures_of_the_standard_count() {
        let mut review = finding("image-alt", Impact::Critical, "main > img");
        review.outcome = Outcome::Review;
        let doc = AccessibilityDoc::build(input(vec![page(
            "Page",
            vec![review, finding("heading-order", Impact::Moderate, "main > h4")],
        )]));
        let kinds: Vec<(&str, Kind)> = doc.issues.iter().map(|i| (i.id.as_str(), i.kind)).collect();
        assert_eq!(
            kinds,
            [
                ("image-alt-review", Kind::Review),
                ("heading-order", Kind::Recommendation)
            ]
        );
        assert_eq!(doc.score, Some(10.0));
        let stats = doc.stats().unwrap();
        assert_eq!((stats.critical, stats.deductions.map(|d| d.len())), (0, Some(0)));
    }

    #[test]
    fn the_score_falls_with_the_impact_and_the_share_of_pages() {
        let score = |impact: Impact, affected: usize| {
            let pages = (0..100).map(|n| {
                let found = (n < affected).then(|| finding("image-alt", impact, "main > img"));
                page(&format!("Page {n}"), found.into_iter().collect())
            });
            AccessibilityDoc::build(input(pages.collect())).score.unwrap()
        };
        assert_eq!(score(Impact::Critical, 100), 7.0);
        assert_eq!(score(Impact::Critical, 25), 8.5);
        assert_eq!(score(Impact::Serious, 100), 8.0);
        assert_eq!(score(Impact::Minor, 100), 9.7);
        // A single page is never rounded away.
        assert_eq!(score(Impact::Critical, 1), 9.7);
        assert_eq!(score(Impact::Critical, 0), 10.0);
    }

    #[test]
    fn contrast_problems_are_grouped_by_their_colors() {
        let contrast = |fg: &str| {
            let mut found = finding("color-contrast", Impact::Serious, "main > p");
            found.components[0].contrast = Some(Contrast {
                fg: fg.to_string(),
                bg: "#ffffff".to_string(),
                ratio: Some(3.0),
                required: Some(4.5),
                font: String::new(),
            });
            found
        };
        let doc = AccessibilityDoc::build(input(vec![page(
            "Page",
            vec![contrast("#949494"), contrast("#ff0000"), contrast("#949494")],
        )]));
        assert_eq!(doc.issues[0].places.len(), 2);
        assert!(doc.issues[0].places[0].contrast.is_some());
    }

    #[test]
    fn a_title_of_several_pages_is_reported_but_not_for_the_pages_of_a_list() {
        let titles = |urls: [&str; 2]| {
            let mut input = input(vec![page("Shop", Vec::new()), page("Shop", Vec::new())]);
            for (page, url) in input.pages.iter_mut().zip(urls) {
                page.0 = url.to_string();
            }
            AccessibilityDoc::build(input).issues.len()
        };
        assert_eq!(titles(["https://example.com/a", "https://example.com/b"]), 1);
        assert_eq!(titles(["https://example.com/a", "https://example.com/a?page=2"]), 0);
    }

    #[test]
    fn a_page_that_could_not_be_checked_is_no_page_without_problems() {
        let failed = PageAudit::failed("it timed out".to_string());
        let doc = AccessibilityDoc::build(input(vec![page("Page", Vec::new()), failed.clone()]));
        assert_eq!((doc.coverage.pages, doc.coverage.pages_checked), (2, 1));
        assert_eq!(doc.score, Some(10.0));
        let doc = AccessibilityDoc::build(input(vec![failed]));
        assert_eq!(doc.score, None);
        assert!(doc.stats().is_none());
        assert!(doc.summary.verdict.starts_with("No page could be checked"));
    }

    #[test]
    fn documents_give_no_score_to_a_site_whose_pages_could_not_be_checked() {
        let failed = PageAudit::failed("it timed out".to_string());
        let doc = AccessibilityDoc::build(Input {
            documents: vec![document("a.pdf", &[])],
            ..input(vec![failed])
        });
        assert_eq!((doc.coverage.documents_checked, doc.score), (1, None));
        assert!(doc.stats().is_none());
    }

    #[test]
    fn a_place_is_shared_only_when_one_repair_can_be_enough() {
        let shared = |region: &str, html: fn(usize) -> String| {
            let pages = (0..5).map(|n| {
                let mut found = finding("image-alt", Impact::Critical, "div > img");
                found.components[0].region = region.to_string();
                found.components[0].examples[0].html = html(n);
                page(&format!("Page {n}"), vec![found])
            });
            let doc = AccessibilityDoc::build(input(pages.collect()));
            let shared = doc.issues[0].site_wide;
            assert_eq!(doc.summary.verdict.contains("most pages share"), shared);
            shared
        };
        assert!(shared("main", |_| "<img src=\"logo.png\">".to_string()));
        assert!(!shared("main", |n| format!("<ul><div>Text of article {n}</div></ul>")));
        assert!(shared("header", |n| format!("<img src=\"{n}.png\">")));
        // The pictures of articles need a text each.
        assert!(!shared("main", |n| format!("<img src=\"{n}.png\">")));

        let shared = |change: fn(usize, &mut PageComponent)| {
            let pages = (0..5).map(|n| {
                let mut found = finding("image-alt", Impact::Critical, "iframe >>> img");
                change(n, &mut found.components[0]);
                page(&format!("Page {n}"), vec![found])
            });
            AccessibilityDoc::build(input(pages.collect())).issues[0].site_wide
        };
        assert!(shared(|_, _| {}));
        assert!(
            !shared(|n, img| img.examples[0].html = format!("<img src=\"{n}.png\">")),
            "in frames"
        );
        // The code of a long list is cut to its tag, and only the first of several pictures is known.
        assert!(!shared(|n, list| list.examples[0].text = format!("List {n}")));
        assert!(!shared(|_, img| img.count = 2));
    }

    #[test]
    fn interaction_checks_count_each_for_the_pages_they_ran_on() {
        // The keyboard check of this page did not end, the text spacing check before it did.
        let mut half = page("Half", vec![finding("text-spacing", Impact::Serious, "main > p")]);
        half.interaction_rules = vec!["text-spacing".to_string()];
        half.interaction_cut_short = true;
        let mut whole = page("Whole", Vec::new());
        whole.interaction_rules = INTERACTION_RULES.map(str::to_string).to_vec();
        whole.tab_stops = Some(4);
        let doc = AccessibilityDoc::build(input(vec![half, whole, page("None", Vec::new())]));
        assert_eq!(doc.issues[0].extent, "1 of 2 pages");
        assert_eq!(doc.coverage.pages_with_interaction, 1);
        assert!(doc.coverage.notes[0].starts_with("On 1 page the keyboard"));
        assert!(!doc.pages[0].interaction && doc.pages[1].interaction);
    }

    #[test]
    fn a_scan_of_some_checks_does_not_replace_the_other_findings() {
        let mut some = input(vec![page("Page", Vec::new())]);
        some.selection.checks = vec!["forms".to_string()];
        let stats = AccessibilityDoc::build(some).stats().unwrap();
        assert!(stats.deductions.is_none());
    }

    #[test]
    fn numbers_are_right_for_elements_unreadable_documents_and_many_places() {
        let found = (0..205).map(|n| finding("image-alt", Impact::Critical, &format!("main > img.a{n}")));
        let doc = AccessibilityDoc::build(Input {
            documents: vec![document("a.pdf", &[]), document("b.pdf", &[pdf::UNREADABLE])],
            ..input(vec![page("Page", found.collect())])
        });
        let issue = &doc.issues[0];
        assert_eq!((issue.places.len(), issue.places_omitted), (200, 5));
        assert_eq!(issue.all_places().count(), 205);
        assert_eq!(doc.pages[0].elements, 205);
        let unreadable = doc.issues.iter().find(|i| i.rule == pdf::UNREADABLE).unwrap();
        assert_eq!(unreadable.extent, "1 of 2 documents");
        assert_eq!(crate::accessibility::csv::to_csv(&doc).lines().count(), 1 + 205 + 1);
    }

    #[test]
    fn documents_alone_have_a_score_but_do_not_count_for_the_site() {
        let mut only = input(Vec::new());
        only.selection.scope = Scope::Documents;
        only.documents = vec![document("a.pdf", &["pdf-title-missing"]), document("b.pdf", &[])];
        let doc = AccessibilityDoc::build(only);
        assert_eq!(doc.issues[0].extent, "1 of 2 documents");
        assert_eq!(doc.summary.verdict, "1 different problem in 1 of 2 PDF documents.");
        assert_eq!(doc.score, Some(8.6));
        let stats = doc.stats().unwrap();
        assert_eq!(stats.serious, 1);
        assert!(stats.deductions.is_none());
        assert!(doc.regulations.iter().all(|r| !r.covered));
        assert_eq!(doc.coverage.notes.len(), 1);
    }

    #[test]
    fn what_was_not_selected_is_neither_reported_nor_passed() {
        let mut some = input(vec![page(
            "Page",
            vec![
                finding("image-alt", Impact::Critical, "main > img"),
                finding("label", Impact::Critical, "main > input"),
            ],
        )]);
        some.selection.checks = vec!["media".to_string()];
        let doc = AccessibilityDoc::build(some);
        assert_eq!(doc.issues.len(), 1);
        let status = |number: &str| {
            let found = doc.criteria.iter().find(|c| c.criterion.number == number);
            found.map(|c| c.status)
        };
        assert_eq!(status("1.1.1"), Some(Status::Failed));
        assert_eq!(status("1.4.3"), Some(Status::LeftOut));
    }

    #[test]
    fn a_law_is_covered_when_the_scan_asked_for_as_much() {
        let covered = |standard: &str| -> Vec<&str> {
            let mut input = input(vec![page("Page", Vec::new())]);
            input.selection.standard = Standard::parse(standard).unwrap();
            let doc = AccessibilityDoc::build(input);
            let laws = doc.regulations.iter().filter(|r| r.covered);
            laws.map(|r| r.name).collect()
        };
        assert_eq!(covered("wcag22aa").len(), REGULATIONS.len());
        assert_eq!(covered("wcag20aa"), ["Section 508 (USA)"]);
        assert!(covered("wcag22a").is_empty());
    }
}

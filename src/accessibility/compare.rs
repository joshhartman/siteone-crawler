// SiteOne Crawler - What changed since an earlier accessibility report
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Reads the JSON file of an earlier report. A place counts as new only when one of its pages was
// checked before, and as fixed only when one of its pages was checked again: a page that was not
// visited says nothing. Neither does a place that only got other class names. The elements of every
// place are compared page by page, so a repair of some of them, and a problem that spreads, are seen.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::accessibility::doc::{DUPLICATE_TITLE, INTERACTION_RULES, Issue, Kind, Page, SCHEMA, plural};
use crate::accessibility::page_audit::Impact;
use crate::accessibility::pdf::UNREADABLE;
use crate::accessibility::selection::{Scope, Selection};
use crate::accessibility::standard::Standard;

/// The parts of an earlier report that are compared.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Previous {
    schema: String,
    generated_at: String,
    standard: String,
    standard_id: String,
    #[serde(default)]
    selection: Selection,
    #[serde(default)]
    partial: bool,
    score: Option<f64>,
    issues: Vec<PreviousIssue>,
    pages: Vec<PreviousPage>,
    documents: Vec<PreviousDocument>,
    comparison: Option<PreviousComparison>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviousIssue {
    id: String,
    rule: String,
    title: String,
    kind: Kind,
    impact: Impact,
    places: Vec<PreviousPlace>,
    #[serde(default)]
    more_places: Vec<PreviousPlace>,
    #[serde(default)]
    incomplete_pages: Vec<usize>,
    documents: Vec<usize>,
}

#[derive(Debug, Clone, Deserialize)]
struct PreviousComparison {
    #[serde(default)]
    unchecked: Vec<Unchecked>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviousPlace {
    path: String,
    region: String,
    pages: Vec<usize>,
    #[serde(default)]
    page_elements: Vec<usize>,
    contrast: Option<PreviousColors>,
}

#[derive(Debug, Clone, Deserialize)]
struct PreviousColors {
    text: String,
    background: String,
}

#[derive(Debug, Clone, Deserialize)]
struct PreviousPage {
    url: String,
    error: Option<String>,
    interaction: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct PreviousDocument {
    url: String,
    checked: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub previous_date: String,
    pub previous_standard: String,
    /// Only when it can be compared with the score of this report.
    pub previous_score: Option<f64>,
    /// Why it cannot.
    pub difference: Option<String>,
    /// What changed, in a sentence or two.
    pub text: String,
    /// Places and documents with a problem that did not have it before.
    pub new_places: usize,
    /// Places that had the problem before, and now have it on more elements.
    pub spread_places: usize,
    /// What is gone, at least in part: problems, and also what had to be checked by hand and
    /// recommendations.
    pub fixed: Vec<Fixed>,
    /// What was not checked again.
    pub unchecked: Vec<Unchecked>,
    /// Whether a page had too many places for its list, so some changes may be missing.
    pub incomplete: bool,
}

/// A place, or a document, where an issue was not found any more, at least on some elements.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fixed {
    /// The id the issue had.
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub impact: Impact,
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

/// Pages and documents with an issue that were not checked again. A check of some pages also has those
/// that the one before it left out, until they were checked.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unchecked {
    /// The id the issue had.
    pub id: String,
    pub rule: String,
    pub kind: Kind,
    pub count: usize,
    /// Their addresses, at most `UNCHECKED_LISTED` of each.
    pub pages: BTreeSet<String>,
    pub documents: BTreeSet<String>,
}

const UNCHECKED_LISTED: usize = 1000;

impl Fixed {
    /// Whether it is gone from every page that was checked again.
    pub fn everywhere(&self) -> bool {
        self.elements_fixed == self.elements
    }
}

impl Previous {
    /// Read a report; the error says why it cannot be used. Pages are compared by their address, so
    /// a report of another site changes nothing.
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let previous: Previous =
            serde_json::from_str(&text).map_err(|_| "it is not an accessibility report in JSON".to_string())?;
        if previous.schema != SCHEMA {
            return Err(format!("it has the format {}, expected {SCHEMA}", previous.schema));
        }
        Ok(previous)
    }

    /// The reports of a site in a directory, the newest first; the names of the files sort by date.
    pub fn list(directory: &Path, host: &str) -> Vec<PathBuf> {
        let prefix = format!("accessibility.{host}.");
        let entries = std::fs::read_dir(directory).into_iter().flatten();
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.starts_with(&prefix) && name.ends_with(".json"))
            .collect();
        names.sort_unstable_by(|a, b| b.cmp(a));
        names.into_iter().map(|name| directory.join(name)).collect()
    }

    /// The newest report in a directory that covers what a scan checked, or else a part of it: the
    /// repair of a few pages, or a scan of the documents, says nothing about the rest of the site.
    /// `checked` are the addresses of the pages, or of the documents when no pages were asked for.
    pub fn find(
        directory: &Path,
        host: &str,
        selection: &Selection,
        partial: bool,
        checked: &HashSet<&str>,
    ) -> Option<Self> {
        /// Reports looked into that may be used.
        const MAX_REPORTS: usize = 20;
        let reports = Self::list(directory, host).into_iter();
        let covering = reports.filter_map(|path| Self::read(&path).ok()).filter(|earlier| {
            (partial || !earlier.partial)
                && (earlier.selection.scope == Scope::All || earlier.selection.scope == selection.scope)
                && (earlier.selection.checks.is_empty() || earlier.selection.checks == selection.checks)
        });
        let mut best = None;
        let mut most = 0;
        for earlier in covering.take(MAX_REPORTS) {
            let both = earlier.checked(selection.scope).intersection(checked).count();
            if are_most(both, checked.len()) {
                return Some(earlier);
            }
            if both > most {
                most = both;
                best = Some(earlier);
            }
        }
        best
    }

    /// The addresses of the checked pages, or documents.
    fn checked(&self, scope: Scope) -> HashSet<&str> {
        if scope.pages() {
            let pages = self.pages.iter().filter(|page| page.error.is_none());
            pages.map(|page| page.url.as_str()).collect()
        } else {
            let documents = self.documents.iter().filter(|document| document.checked);
            documents.map(|document| document.url.as_str()).collect()
        }
    }

    /// What was checked, with the standard, which the file has under a name of its own.
    fn selection(&self) -> Selection {
        Selection {
            standard: Standard::parse(&self.standard_id).unwrap_or_default(),
            ..self.selection.clone()
        }
    }
}

impl PreviousPlace {
    fn colors(&self) -> Option<(&str, &str)> {
        self.contrast.as_ref().map(|c| (c.text.as_str(), c.background.as_str()))
    }

    fn label(&self) -> String {
        match self.colors() {
            Some((text, background)) => format!("{} ({text} on {background})", self.path),
            None => self.path.clone(),
        }
    }
}

impl PreviousIssue {
    fn all_places(&self) -> impl Iterator<Item = &PreviousPlace> {
        self.places.iter().chain(&self.more_places)
    }
}

impl Comparison {
    /// Compare, and mark the new places and documents of `issues`.
    pub fn new(
        previous: Previous,
        selection: &Selection,
        issues: &mut [Issue],
        pages: &[Page],
        documents: &[(String, bool)],
    ) -> Self {
        let before = PageSet::new(
            previous
                .pages
                .iter()
                .map(|p| (p.url.as_str(), p.error.is_none(), p.interaction)),
        );
        let now = PageSet::new(pages.iter().map(|p| (p.url.as_str(), p.error.is_none(), p.interaction)));
        let documents_before = previous.checked(Scope::Documents);
        let checked_documents = documents.iter().filter(|(_, checked)| *checked);
        let documents_now: HashSet<&str> = checked_documents.map(|(url, _)| url.as_str()).collect();
        let previous_selection = previous.selection();
        let difference = if selection.scope.pages() {
            difference(&previous, selection, &before.checked, &now.checked, "page")
        } else {
            difference(&previous, selection, &documents_before, &documents_now, "document")
        };
        let mut comparison = Comparison {
            previous_date: previous.generated_at.clone(),
            previous_standard: previous.standard.clone(),
            previous_score: previous.score.filter(|_| difference.is_none()),
            difference,
            ..Default::default()
        };

        // The places of both reports, on the pages that were checked both times. Where the list of a page
        // was cut in one report, nothing can be said about a place that only the other one has.
        let both = |url: &str, rule: &str| before.checked(url, rule) && now.checked(url, rule);
        let cut_before: HashSet<Key> = previous
            .issues
            .iter()
            .flat_map(|issue| issue.incomplete_pages.iter().map(move |page| (issue, *page)))
            .filter_map(|(issue, page)| Some((issue.rule.as_str(), issue.kind, previous.pages.get(page)?.url.as_str())))
            .collect();
        let cut_now: HashSet<Key> = issues
            .iter()
            .flat_map(|issue| issue.incomplete_pages.iter().map(move |page| (issue, *page)))
            .map(|(issue, page)| (issue.rule.as_str(), issue.kind, pages[page].url.as_str()))
            .collect();
        comparison.incomplete = !cut_before.is_empty() || !cut_now.is_empty();
        let mut old = Spots::default();
        for issue in &previous.issues {
            for place in issue.all_places() {
                let elements = |n: usize| place.page_elements.get(n).copied().unwrap_or(1);
                let urls = place.pages.iter().enumerate();
                let urls = urls.filter_map(|(n, p)| Some((previous.pages.get(*p)?.url.as_str(), elements(n))));
                let urls = urls.filter(|(url, _)| both(url, &issue.rule)).map(|(url, elements)| {
                    let decided = !cut_now.contains(&(issue.rule.as_str(), issue.kind, url));
                    (url, elements, decided)
                });
                old.add(
                    (&issue.rule, issue.kind),
                    &place.path,
                    &place.region,
                    place.colors(),
                    urls,
                );
            }
        }
        let mut new = Spots::default();
        for issue in issues.iter() {
            for place in issue.all_places() {
                let colors = place.contrast.as_ref();
                let colors = colors.map(|c| (c.text.as_str(), c.background.as_str()));
                let urls = place.pages.iter().map(|p| pages[*p].url.as_str());
                let urls = urls.zip(place.page_elements.iter().copied());
                let urls = urls.filter(|(url, _)| both(url, &issue.rule)).map(|(url, elements)| {
                    let decided = !cut_before.contains(&(issue.rule.as_str(), issue.kind, url));
                    (url, elements, decided)
                });
                new.add((&issue.rule, issue.kind), &place.path, &place.region, colors, urls);
            }
        }
        match_places(&mut old, &mut new);
        let old = old.results();
        let new = new.results();

        let failing_before: HashSet<Key> = previous
            .issues
            .iter()
            .flat_map(|issue| issue.documents.iter().map(move |document| (issue, *document)))
            .filter_map(|(issue, document)| {
                Some((
                    issue.rule.as_str(),
                    issue.kind,
                    previous.documents.get(document)?.url.as_str(),
                ))
            })
            .collect();
        let mut new = new.into_iter();
        for issue in issues.iter_mut() {
            let compared = previous_selection.includes_rule(&issue.rule);
            let places = issue.places.iter_mut().chain(&mut issue.more_places);
            let (mut all, mut added, mut spread) = (issue.documents.len(), 0, 0);
            for (place, result) in places.zip(&mut new) {
                all += 1;
                // Only all pages with a title together tell that it was not there twice before.
                let decided = issue.rule != DUPLICATE_TITLE || result.pages == place.pages.len();
                if result.left > 0 && compared && decided {
                    place.new = !result.known;
                    place.new_elements = result.left;
                    added += usize::from(!result.known);
                    spread += usize::from(result.known);
                }
            }
            if compared {
                let is_new = |url: &str| {
                    documents_before.contains(url) && !failing_before.contains(&(issue.rule.as_str(), issue.kind, url))
                };
                let failing = issue.documents.iter().copied();
                issue.new_documents = failing.filter(|d| is_new(&documents[*d].0)).collect();
                added += issue.new_documents.len();
            }
            issue.new_places = added + spread;
            issue.new = added > 0 && added == all;
            if issue.kind == Kind::Problem {
                comparison.new_places += added;
                comparison.spread_places += spread;
            }
        }

        let failing: HashSet<Key> = issues
            .iter()
            .flat_map(|issue| issue.documents.iter().map(move |document| (issue, *document)))
            .map(|(issue, document)| (issue.rule.as_str(), issue.kind, documents[document].0.as_str()))
            .collect();
        let mut old = old.into_iter();
        for issue in &previous.issues {
            let compared = selection.includes_rule(&issue.rule);
            let entry = |place: String, document: bool| Fixed {
                id: issue.id.clone(),
                kind: issue.kind,
                title: issue.title.clone(),
                impact: issue.impact,
                place,
                document,
                pages: 1,
                pages_checked: 1,
                elements: 1,
                elements_fixed: 1,
            };
            let mut unchecked = Unchecked {
                id: issue.id.clone(),
                rule: issue.rule.clone(),
                kind: issue.kind,
                count: 0,
                pages: BTreeSet::new(),
                documents: BTreeSet::new(),
            };
            for (place, result) in issue.all_places().zip(&mut old) {
                let urls = place.pages.iter().filter_map(|p| previous.pages.get(*p));
                unchecked.pages.extend(urls.map(|page| page.url.clone()));
                let decided = issue.rule != DUPLICATE_TITLE || result.pages == place.pages.len();
                if result.left > 0 && compared && decided {
                    comparison.fixed.push(Fixed {
                        pages: place.pages.len(),
                        pages_checked: result.pages,
                        elements: result.elements,
                        elements_fixed: result.left,
                        ..entry(place.label(), false)
                    });
                }
            }
            for document in issue.documents.iter().filter_map(|d| previous.documents.get(*d)) {
                let url = document.url.as_str();
                let still = failing.contains(&(issue.rule.as_str(), issue.kind, url));
                if still || !(document.checked || issue.rule == UNREADABLE) {
                    continue;
                }
                if !documents_now.contains(url) {
                    unchecked.documents.insert(url.to_string());
                } else if compared {
                    comparison.fixed.push(entry(url.to_string(), true));
                }
            }
            comparison.unchecked.push(unchecked);
        }
        let before = previous.comparison.filter(|_| previous.partial);
        for earlier in before.into_iter().flat_map(|comparison| comparison.unchecked) {
            // The addresses it had no room for.
            let unlisted = earlier.count - (earlier.pages.len() + earlier.documents.len()).min(earlier.count);
            match comparison
                .unchecked
                .iter_mut()
                .find(|unchecked| unchecked.id == earlier.id)
            {
                Some(unchecked) => {
                    unchecked.pages.extend(earlier.pages);
                    unchecked.documents.extend(earlier.documents);
                    unchecked.count += unlisted;
                }
                None => comparison.unchecked.push(Unchecked {
                    count: unlisted,
                    ..earlier
                }),
            }
        }
        for unchecked in &mut comparison.unchecked {
            unchecked.pages.retain(|url| !now.checked(url, &unchecked.rule));
            unchecked.documents.retain(|url| !documents_now.contains(url.as_str()));
            unchecked.count += unchecked.pages.len() + unchecked.documents.len();
            for list in [&mut unchecked.pages, &mut unchecked.documents] {
                while list.len() > UNCHECKED_LISTED {
                    list.pop_last();
                }
            }
        }
        comparison
            .unchecked
            .retain(|unchecked| unchecked.count > 0 && selection.includes_rule(&unchecked.rule));
        comparison.fixed.sort_by_key(|f| {
            let pages = std::cmp::Reverse(f.pages);
            (f.kind, f.impact, !f.everywhere(), pages)
        });
        comparison.text = comparison.sentence();
        comparison
    }

    /// "2 places or documents with a problem are new. 5 are fixed. 1 is fixed in part."
    fn sentence(&self) -> String {
        let problems = || self.fixed.iter().filter(|f| f.kind == Kind::Problem);
        let fixed = problems().filter(|f| f.everywhere()).count();
        let partly = problems().count() - fixed;
        let mut text = match (self.new_places, fixed + partly) {
            (0, 0) => "No problem is new and none is fixed.".to_string(),
            (0, _) => "No problem is new.".to_string(),
            (1, _) => "1 place or document with a problem is new.".to_string(),
            (n, _) => format!("{n} places or documents with a problem are new."),
        };
        for (count, what) in [
            (fixed, "fixed"),
            (partly, "fixed in part"),
            (self.spread_places, "now found more often than before"),
        ] {
            match count {
                0 => {}
                1 => text.push_str(&format!(" 1 is {what}.")),
                n => text.push_str(&format!(" {n} are {what}.")),
            }
        }
        if self.incomplete {
            text.push_str(" Some pages have too many places to list all, so changes may be missing here.");
        }
        text
    }
}

/// Whether they are most of `all`. A few pages more or less change little; what a half of them shows
/// says little about the whole.
fn are_most(some: usize, all: usize) -> bool {
    some > 0 && some * 5 >= all * 4
}

/// Why the scores of two reports cannot be compared, as a sentence.
fn difference(
    previous: &Previous,
    selection: &Selection,
    before: &HashSet<&str>,
    now: &HashSet<&str>,
    noun: &str,
) -> Option<String> {
    let earlier = previous.selection();
    if earlier.standard != selection.standard {
        return Some(format!("That report was made for {}.", previous.standard));
    }
    if (earlier.scope, &earlier.checks, &earlier.ignore) != (selection.scope, &selection.checks, &selection.ignore) {
        return Some("That scan ran other checks.".to_string());
    }
    let both = before.intersection(now).count();
    (!are_most(both, before.len().max(now.len()))).then(|| {
        format!(
            "That report covers {}, this one {}, and {both} of them are the same.",
            plural(before.len(), noun),
            plural(now.len(), noun)
        )
    })
}

/// A rule, the kind of its findings and the address of a page or document. The same rule can be certain
/// of one element and ask a person about the next one.
type Key<'a> = (&'a str, Kind, &'a str);

/// A place of one of the reports.
struct Spot<'a> {
    rule: (&'a str, Kind),
    path: &'a str,
    /// The path without class names.
    tags: String,
    region: &'a str,
    colors: Option<(&'a str, &'a str)>,
    result: Found,
}

/// What the other report has of a place.
#[derive(Debug, Clone, Copy, Default)]
struct Found {
    /// Its pages that can be compared, and the elements on them.
    pages: usize,
    elements: usize,
    /// How many of these elements the other report does not have.
    left: usize,
    /// Whether the other report has the place at all.
    known: bool,
}

/// The places of a report, and by rule and page those that are on it: the index of the place, its
/// elements there, and whether an element that the other report does not have is really missing in it.
#[derive(Default)]
struct Spots<'a> {
    spots: Vec<Spot<'a>>,
    on_page: HashMap<Key<'a>, Vec<(usize, usize, bool)>>,
}

impl<'a> Spots<'a> {
    fn add(
        &mut self,
        rule: (&'a str, Kind),
        path: &'a str,
        region: &'a str,
        colors: Option<(&'a str, &'a str)>,
        pages: impl Iterator<Item = (&'a str, usize, bool)>,
    ) {
        let mut result = Found::default();
        for (url, elements, decided) in pages {
            let on_page = self.on_page.entry((rule.0, rule.1, url)).or_default();
            on_page.push((self.spots.len(), elements, decided));
            result.pages += usize::from(decided);
            result.elements += if decided { elements } else { 0 };
        }
        self.spots.push(Spot {
            rule,
            path,
            tags: tags(path),
            region,
            colors,
            result,
        });
    }

    fn results(self) -> std::vec::IntoIter<Found> {
        let results: Vec<Found> = self.spots.into_iter().map(|spot| spot.result).collect();
        results.into_iter()
    }
}

/// Match the elements of two reports page by page: first those of the same place, then those with the
/// same tags in the same region, which got other class names or colors.
fn match_places<'a>(old: &mut Spots<'a>, new: &mut Spots<'a>) {
    let identity = |spot: &Spot<'a>| (spot.rule, spot.path, spot.colors);
    let ids: HashSet<_> = old.spots.iter().map(identity).collect();
    for spot in &mut new.spots {
        spot.result.known = ids.contains(&identity(spot));
    }
    let same = |a: &Spot, b: &Spot| a.path == b.path && a.colors == b.colors;
    let alike = |a: &Spot, b: &Spot| a.rule.0 != DUPLICATE_TITLE && a.region == b.region && a.tags == b.tags;
    let keys: HashSet<Key> = old.on_page.keys().chain(new.on_page.keys()).copied().collect();
    for key in keys {
        let mut gone = old.on_page.remove(&key).unwrap_or_default();
        let mut came = new.on_page.remove(&key).unwrap_or_default();
        for matches in [&same as &dyn Fn(&Spot, &Spot) -> bool, &alike] {
            for (o, left, _) in &mut gone {
                for (n, wanted, _) in came.iter_mut().filter(|(_, wanted, _)| *wanted > 0) {
                    if *left > 0 && matches(&old.spots[*o], &new.spots[*n]) {
                        let found = *left.min(wanted);
                        *left -= found;
                        *wanted -= found;
                        new.spots[*n].result.known = true;
                    }
                }
            }
        }
        for (spots, elements) in [(&mut old.spots, gone), (&mut new.spots, came)] {
            for (index, left, _) in elements.into_iter().filter(|(_, _, decided)| *decided) {
                spots[index].result.left += left;
            }
        }
    }
}

/// The path of a place without classes: `main.wide > p.note > img` is `main > p > img`.
fn tags(path: &str) -> String {
    let tags = path.split(" > ").map(|part| part.split('.').next().unwrap_or_default());
    tags.collect::<Vec<_>>().join(" > ")
}

/// The checked pages of a report, and those among them with interaction checks.
struct PageSet<'a> {
    checked: HashSet<&'a str>,
    interaction: HashSet<&'a str>,
}

impl<'a> PageSet<'a> {
    fn new(pages: impl Iterator<Item = (&'a str, bool, bool)>) -> Self {
        let mut set = PageSet {
            checked: HashSet::new(),
            interaction: HashSet::new(),
        };
        for (url, checked, interaction) in pages {
            if checked {
                set.checked.insert(url);
            }
            if interaction {
                set.interaction.insert(url);
            }
        }
        set
    }

    fn checked(&self, url: &str, rule: &str) -> bool {
        if INTERACTION_RULES.contains(&rule) {
            self.interaction.contains(url)
        } else {
            self.checked.contains(url)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::doc::tests::{document, finding, input, page};
    use crate::accessibility::doc::{AccessibilityDoc, DocumentInput, Input};
    use crate::accessibility::page_audit::{Outcome, PageAudit};
    use crate::accessibility::pdf::PdfAudit;

    /// Build the second report compared with the first, through its JSON file as in real use.
    fn compared(before: Input, now: Input) -> AccessibilityDoc {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accessibility.example-com.1.json");
        let json = serde_json::to_string(&AccessibilityDoc::build(before)).unwrap();
        std::fs::write(&path, json).unwrap();
        assert_eq!(Previous::list(dir.path(), "example-com"), [path.as_path()]);
        AccessibilityDoc::build(Input {
            previous: Some(Previous::read(&path).unwrap()),
            ..now
        })
    }

    fn image(path: &str) -> PageAudit {
        page(path, vec![finding("image-alt", Impact::Critical, path)])
    }

    /// A site whose pages have an image without a text at these places; "" is a page without one.
    fn images(paths: &[&str]) -> Input {
        let audit = |(n, path): (usize, &&str)| PageAudit {
            title: format!("Page {n}"),
            ..if path.is_empty() {
                page("", Vec::new())
            } else {
                image(path)
            }
        };
        input(paths.iter().enumerate().map(audit).collect())
    }

    fn fixed(doc: &AccessibilityDoc) -> Vec<(&str, usize, usize)> {
        let fixed = &doc.comparison.as_ref().unwrap().fixed;
        fixed
            .iter()
            .map(|f| (f.place.as_str(), f.pages, f.pages_checked))
            .collect()
    }

    #[test]
    fn new_and_fixed_places_are_told_from_those_that_stayed() {
        let doc = compared(
            input(vec![image("a > img"), image("b > img")]),
            input(vec![image("a > img"), image("c > img")]),
        );
        assert_eq!(fixed(&doc), [("b > img", 1, 1)]);
        assert_eq!(doc.comparison.as_ref().unwrap().new_places, 1);
        let new: Vec<(&str, bool)> = doc.issues[0].places.iter().map(|p| (p.path.as_str(), p.new)).collect();
        assert_eq!(new, [("a > img", false), ("c > img", true)]);
    }

    #[test]
    fn a_page_that_was_not_checked_says_nothing() {
        // The second page was not visited this time, and the third one is new.
        let mut now = input(vec![image("a > img"), image("c > img")]);
        now.pages[1].0 = "https://example.com/2".to_string();
        let doc = compared(input(vec![image("a > img"), image("b > img")]), now);
        assert_eq!(fixed(&doc), []);
        assert_eq!(doc.comparison.unwrap().new_places, 0);
        // It was visited, but the check failed.
        let failed = PageAudit::failed("it timed out".to_string());
        let doc = compared(
            input(vec![image("a > img"), image("b > img")]),
            input(vec![image("a > img"), failed]),
        );
        assert_eq!(fixed(&doc), []);
    }

    #[test]
    fn checks_that_did_not_run_in_both_scans_are_not_compared() {
        let mut only_forms = input(vec![page("a", Vec::new())]);
        only_forms.selection.checks = vec!["forms".to_string()];
        let doc = compared(input(vec![image("a > img")]), only_forms);
        assert_eq!(fixed(&doc), []);
        let mut only_forms = input(vec![page("a", Vec::new())]);
        only_forms.selection.checks = vec!["forms".to_string()];
        let doc = compared(only_forms, input(vec![image("a > img")]));
        assert_eq!(doc.comparison.unwrap().new_places, 0);
    }

    #[test]
    fn interaction_checks_are_compared_only_where_they_ran() {
        let reflow = |ran: bool, broken: bool| {
            let found = broken.then(|| finding("reflow", Impact::Serious, "main > table"));
            let mut audit = page("a", found.into_iter().collect());
            audit.tab_stops = ran.then_some(3);
            audit.interaction_rules = ran.then(|| "reflow".to_string()).into_iter().collect();
            input(vec![audit])
        };
        assert_eq!(fixed(&compared(reflow(true, true), reflow(true, false))).len(), 1);
        assert_eq!(fixed(&compared(reflow(true, true), reflow(false, false))).len(), 0);
    }

    #[test]
    fn what_was_to_check_by_hand_is_gone_too() {
        let review = |path: &str| {
            let mut found = finding("image-alt", Impact::Critical, path);
            found.outcome = Outcome::Review;
            page("a", vec![found])
        };
        let doc = compared(input(vec![review("main > img")]), input(vec![page("a", Vec::new())]));
        let comparison = doc.comparison.unwrap();
        assert_eq!(comparison.fixed.len(), 1);
        assert_eq!(comparison.fixed[0].id, "image-alt-review");
        assert_eq!(comparison.text, "No problem is new and none is fixed.");
        // Of two pages with one title only one was checked again, so the other may still have it.
        let titles = |names: &[&str]| input(names.iter().map(|name| page(name, Vec::new())).collect());
        assert_eq!(fixed(&compared(titles(&["Shop", "Shop"]), titles(&["Shop"]))).len(), 0);
        assert_eq!(
            fixed(&compared(titles(&["Shop", "Shop"]), titles(&["Shop", "Shoes"]))).len(),
            1
        );
    }

    #[test]
    fn documents_are_compared_too() {
        let with = |rules: &[&'static str]| Input {
            documents: vec![document("a.pdf", rules)],
            ..input(vec![page("a", Vec::new())])
        };
        let doc = compared(with(&["pdf-title-missing", "pdf-untagged"]), with(&["pdf-untagged"]));
        assert_eq!(fixed(&doc), [("https://example.com/a.pdf", 1, 1)]);
        assert_eq!(doc.comparison.unwrap().new_places, 0);
        let doc = compared(with(&["pdf-untagged"]), with(&["pdf-title-missing", "pdf-untagged"]));
        assert_eq!((fixed(&doc).len(), doc.comparison.as_ref().unwrap().new_places), (0, 1));
        let issue = doc.issues.iter().find(|i| i.rule == "pdf-title-missing").unwrap();
        assert_eq!((issue.new_places, issue.new_documents.as_slice()), (1, [0].as_slice()));
    }

    #[test]
    fn other_class_names_are_neither_a_repair_nor_a_new_problem() {
        let doc = compared(
            input(vec![image("main > p.text-muted > a > img")]),
            input(vec![image("main > p.text-body.wide > a > img")]),
        );
        assert_eq!((fixed(&doc).len(), doc.comparison.unwrap().new_places), (0, 0));
        // Two were there and one is left, under another name.
        let two = page(
            "a",
            vec![
                finding("image-alt", Impact::Critical, "p.a > img"),
                finding("image-alt", Impact::Critical, "p.b > img"),
            ],
        );
        let doc = compared(input(vec![two]), input(vec![image("p.c > img")]));
        assert_eq!((fixed(&doc).len(), doc.comparison.unwrap().new_places), (1, 0));
        // A class of its own on every page, or on one page only.
        let same = ["main > img"; 3];
        let own = ["main.a > img", "main.b > img", "main.c > img"];
        let one = ["main > img", "main.b > img", "main > img"];
        for (before, now) in [(same, own), (own, same), (same, one), (one, same)] {
            let doc = compared(images(&before), images(&now));
            assert_eq!((fixed(&doc).len(), doc.comparison.unwrap().new_places), (0, 0));
        }
    }

    #[test]
    fn a_repair_of_a_part_and_a_problem_that_spreads_are_told() {
        const BAD: &str = "main > p > img";
        let doc = compared(images(&[BAD; 3]), images(&[BAD, "", ""]));
        let comparison = doc.comparison.unwrap();
        let gone = &comparison.fixed[0];
        assert_eq!((gone.elements, gone.elements_fixed, gone.pages_checked), (3, 2, 3));
        assert_eq!(comparison.text, "No problem is new. 1 is fixed in part.");

        let doc = compared(images(&[BAD, "", ""]), images(&[BAD; 3]));
        let place = &doc.issues[0].places[0];
        assert_eq!((place.new, place.new_elements, doc.issues[0].new), (false, 2, false));
        let comparison = doc.comparison.unwrap();
        assert_eq!((comparison.new_places, comparison.spread_places), (0, 1));
        let more = "1 is now found more often than before.";
        assert!(comparison.text.ends_with(more), "{}", comparison.text);

        // All were repaired, and one page got the same problem next to it.
        let doc = compared(
            images(&[BAD, BAD, BAD, ""]),
            images(&["", "", "", "main > p.promo > img"]),
        );
        assert_eq!(fixed(&doc), [(BAD, 3, 3)]);
        assert_eq!(doc.comparison.unwrap().new_places, 1);
    }

    /// One page with elements at these places, each certain or to be checked by hand.
    fn elements(places: &[(&str, usize, Outcome)]) -> Input {
        let finding = |(path, count, outcome): &(&str, usize, Outcome)| {
            let mut found = finding("image-alt", Impact::Critical, path);
            found.outcome = *outcome;
            found.elements = *count;
            found.components[0].count = *count;
            found
        };
        input(vec![page("a", places.iter().map(finding).collect())])
    }

    #[test]
    fn the_elements_of_a_page_are_counted() {
        const ALL: Outcome = Outcome::Violation;
        let changes = |before: &[(&str, usize, Outcome)], now: &[(&str, usize, Outcome)]| {
            let comparison = compared(elements(before), elements(now)).comparison.unwrap();
            let fixed: usize = comparison.fixed.iter().map(|f| f.elements_fixed).sum();
            (comparison.new_places, comparison.spread_places, fixed)
        };
        // Five of six pictures in a gallery, and one more.
        assert_eq!(changes(&[("li > img", 6, ALL)], &[("li > img", 1, ALL)]), (0, 0, 5));
        assert_eq!(changes(&[("li > img", 6, ALL)], &[("li > img", 7, ALL)]), (0, 1, 0));
        // One of four cards gets another class, and loses it again.
        let cards = [("div.card > img", 4, ALL)];
        let sale = [("div.card > img", 3, ALL), ("div.card.sale > img", 1, ALL)];
        assert_eq!(changes(&cards, &sale), (0, 0, 0));
        assert_eq!(changes(&sale, &cards), (0, 0, 0));
    }

    #[test]
    fn a_certain_problem_is_not_one_to_check_by_hand() {
        let (certain, by_hand) = (("p > img", 1, Outcome::Violation), ("p > img", 1, Outcome::Review));
        let changes = |before: &[(&str, usize, Outcome)], now: &[(&str, usize, Outcome)]| {
            let comparison = compared(elements(before), elements(now)).comparison.unwrap();
            let fixed: Vec<Kind> = comparison.fixed.iter().map(|f| f.kind).collect();
            (comparison.new_places, fixed)
        };
        assert_eq!(changes(&[certain, by_hand], &[by_hand]), (0, vec![Kind::Problem]));
        assert_eq!(changes(&[by_hand], &[certain, by_hand]), (1, vec![]));
        assert_eq!(changes(&[by_hand], &[certain]), (1, vec![Kind::Review]));
    }

    #[test]
    fn what_was_not_checked_again_is_remembered_until_it_is() {
        let site = || images(&["a > img", "b > img", "c > img"]);
        let some = |from: usize, paths: &[&str], previous: Option<Previous>| {
            let mut input = Input {
                partial: true,
                previous,
                ..images(paths)
            };
            for (n, (url, audit)) in input.pages.iter_mut().enumerate() {
                *url = format!("https://example.com/{}", from + n);
                audit.title = format!("Page {}", from + n);
            }
            AccessibilityDoc::build(input)
        };
        let dir = tempfile::tempdir().unwrap();
        let read = |doc: &AccessibilityDoc| {
            let path = dir.path().join("report.json");
            std::fs::write(&path, serde_json::to_string(doc).unwrap()).unwrap();
            Previous::read(&path).ok()
        };
        let left = |doc: &AccessibilityDoc| -> Vec<String> {
            let unchecked = &doc.comparison.as_ref().unwrap().unchecked;
            assert!(
                unchecked
                    .iter()
                    .all(|u| u.id == "image-alt" && u.count == u.pages.len())
            );
            unchecked.iter().flat_map(|u| u.pages.clone()).collect()
        };
        let first = some(0, &[""], read(&AccessibilityDoc::build(site())));
        assert_eq!(left(&first), ["https://example.com/1", "https://example.com/2"]);
        let second = some(1, &["b > img"], read(&first));
        assert_eq!(left(&second), ["https://example.com/2"]);
        let third = some(1, &["", "c > img"], read(&second));
        assert_eq!(left(&third).len(), 0);
        assert_eq!(fixed(&third), [("b > img", 1, 1)]);
    }

    #[test]
    fn a_document_that_can_be_opened_again_is_fixed() {
        let with = |document: DocumentInput| Input {
            documents: vec![document],
            ..input(vec![page("a", Vec::new())])
        };
        let damaged = || {
            let mut document = document("a.pdf", &[]);
            document.audit = PdfAudit::unreadable("It is damaged.");
            with(document)
        };
        assert_eq!(fixed(&compared(damaged(), with(document("a.pdf", &[])))).len(), 1);
        let still = compared(damaged(), damaged()).comparison.unwrap();
        assert_eq!((still.fixed.len(), still.unchecked.len()), (0, 0));
    }

    #[test]
    fn a_title_is_new_only_when_all_its_pages_were_checked_before() {
        let titles = |names: &[&str]| input(names.iter().map(|name| page(name, Vec::new())).collect());
        let new = |before: &[&str]| {
            let doc = compared(titles(before), titles(&["Shop", "Shop"]));
            doc.issues.iter().any(|issue| issue.new)
        };
        assert!(!new(&["Shop"]));
        assert!(new(&["Shop", "Shoes"]));
    }

    #[test]
    fn a_place_missing_in_a_list_that_was_cut_is_neither_new_nor_fixed() {
        let cut = |path: &str| {
            let mut audit = image(path);
            audit.findings[0].omitted = 3;
            input(vec![audit])
        };
        let doc = compared(cut("a > img"), input(vec![image("a > b > img")]));
        assert_eq!((fixed(&doc).len(), doc.comparison.unwrap().new_places), (1, 0));
        let doc = compared(input(vec![image("a > img")]), cut("a > b > img"));
        assert_eq!((fixed(&doc).len(), doc.comparison.unwrap().new_places), (0, 1));
        // The list of another page says nothing about this one.
        let two = |other: &str| {
            let mut audits = cut("a > img");
            audits.pages.extend(input(vec![image("x"), image(other)]).pages.pop());
            audits
        };
        let mut repaired = two("b > img");
        repaired.pages[1].1.findings.clear();
        assert_eq!(fixed(&compared(two("b > img"), repaired)), [("b > img", 1, 1)]);
    }

    #[test]
    fn scores_of_different_scans_are_not_compared() {
        let site = |pages: usize| input((0..pages).map(|n| page(&n.to_string(), Vec::new())).collect());
        let result = |before: Input, now: Input| {
            let comparison = compared(before, now).comparison.unwrap();
            assert_eq!(comparison.previous_score.is_none(), comparison.difference.is_some());
            comparison.difference.unwrap_or_default()
        };
        assert_eq!(result(site(4), site(5)), "");
        assert!(result(site(9), site(2)).starts_with("That report covers 9 pages, this one 2 pages"));
        let mut old = site(4);
        old.selection.standard = Standard::parse("wcag20aa").unwrap();
        assert_eq!(result(old, site(4)), "That report was made for WCAG 2.0 Level AA.");
        let mut some = site(4);
        some.selection.checks = vec!["forms".to_string()];
        assert_eq!(result(site(4), some), "That scan ran other checks.");
    }

    #[test]
    fn a_report_of_a_part_is_not_what_the_site_is_compared_with() {
        let dir = tempfile::tempdir().unwrap();
        let write = |day: usize, input: Input| {
            let json = serde_json::to_string(&AccessibilityDoc::build(input)).unwrap();
            std::fs::write(dir.path().join(format!("accessibility.x.2026-12-0{day}.json")), json).unwrap();
        };
        let on = |date: &str| Input {
            generated_at: date.to_string(),
            ..input(vec![page("a", Vec::new())])
        };
        write(1, on("full"));
        write(
            2,
            Input {
                partial: true,
                ..on("some pages")
            },
        );
        let mut documents = Input {
            documents: vec![document("a.pdf", &[])],
            ..on("documents")
        };
        documents.selection.scope = Scope::Documents;
        write(3, documents);
        std::fs::write(dir.path().join("accessibility.x.2026-12-04.json"), "{}").unwrap();
        // Newer, but nothing or little of it is what is compared.
        write(
            5,
            Input {
                pages: vec![(
                    "https://example.com/0".to_string(),
                    PageAudit::failed("busy".to_string()),
                )],
                ..on("failed")
            },
        );
        let mut other = on("other pages");
        other.pages[0].0 = "https://example.com/other".to_string();
        write(6, other);
        let find = |selection: Selection, partial: bool| {
            let checked = HashSet::from([match selection.scope {
                Scope::Documents => "https://example.com/a.pdf",
                _ => "https://example.com/0",
            }]);
            let found = Previous::find(dir.path(), "x", &selection, partial, &checked);
            found.map(|p| p.generated_at).unwrap_or_default()
        };
        assert_eq!(find(Selection::default(), false), "full");
        assert_eq!(find(Selection::default(), true), "some pages");
        let documents = Selection {
            scope: Scope::Documents,
            ..Default::default()
        };
        assert_eq!(find(documents, false), "documents");

        // Any number of single pages does not hide the report of the site, and one that covers half
        // of it is not better than one that covers all.
        for n in 0..30 {
            let json = serde_json::to_string(&AccessibilityDoc::build(Input {
                partial: true,
                ..on("one page")
            }))
            .unwrap();
            std::fs::write(dir.path().join(format!("accessibility.x.2027-01-{n:02}.json")), json).unwrap();
        }
        assert_eq!(find(Selection::default(), false), "full");
        let two = HashSet::from(["https://example.com/0", "https://example.com/1"]);
        let mut both = on("both");
        both.pages
            .push(("https://example.com/1".to_string(), page("b", Vec::new())));
        let json = serde_json::to_string(&AccessibilityDoc::build(both)).unwrap();
        std::fs::write(dir.path().join("accessibility.x.2026-11-01.json"), json).unwrap();
        let found = Previous::find(dir.path(), "x", &Selection::default(), false, &two);
        assert_eq!(found.unwrap().generated_at, "both");
    }

    #[test]
    fn other_files_are_refused_with_the_reason() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.json");
        assert!(Previous::read(&path).is_err());
        std::fs::write(&path, "{}").unwrap();
        assert!(
            Previous::read(&path)
                .unwrap_err()
                .contains("not an accessibility report")
        );
    }
}

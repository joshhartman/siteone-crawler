// SiteOne Crawler - Accessibility report as a CSV file
// (c) Jan Reges <jan.reges@siteone.cz>
//
// One row per issue, place and page: for a spreadsheet or the import of a ticket system. The first
// row of a place is that of the page its example is on, with the example and how to fix it; the
// others have only the address, or the file of a large site would be hundreds of megabytes.

use crate::accessibility::doc::{AccessibilityDoc, Example, Issue, Kind};
use crate::ai::consistency::doc::csv_cell;

const HEADER: [&str; 17] = [
    "Kind",
    "Impact",
    "Issue",
    "WCAG",
    "Page or document",
    "Region",
    "Place in the template",
    "Elements in this place",
    "New",
    "What was found",
    "Example selector",
    "Example code",
    "How to fix it",
    "Who fixes it",
    "Effort",
    "Rule",
    "Site-wide",
];

pub fn to_csv(doc: &AccessibilityDoc) -> String {
    // The byte order mark makes Excel read the file as UTF-8.
    let mut out = String::from("\u{feff}");
    push(&mut out, &HEADER.map(str::to_string));
    for (index, issue) in doc.issues.iter().enumerate() {
        for place in issue.all_places() {
            let first = place
                .example
                .as_ref()
                .map_or(place.pages.first().copied(), |e| Some(e.page));
            let others = place.pages.iter().copied().filter(|page| Some(*page) != first);
            for page in first.into_iter().chain(others) {
                let example = place.example.as_ref().filter(|_| Some(page) == first);
                let found = example.map_or(String::new(), found);
                row(
                    &mut out,
                    issue,
                    &doc.pages[page].url,
                    Some(page) == first,
                    [
                        place.region.clone(),
                        place.path.clone(),
                        place.elements.to_string(),
                        yes(place.new),
                        found,
                        example.map_or(String::new(), |e| e.selector.clone()),
                        example.map_or(String::new(), |e| e.html.clone()),
                        yes(place.site_wide),
                    ],
                );
            }
        }
        for document in &issue.documents {
            let entry = &doc.documents[*document];
            for finding in entry.findings.iter().filter(|f| f.issue == index) {
                let mut cells: [String; 8] = Default::default();
                cells[3] = yes(issue.new_documents.contains(document));
                cells[4].clone_from(&finding.detail);
                row(&mut out, issue, &entry.url, true, cells);
            }
        }
    }
    out
}

fn yes(value: bool) -> String {
    if value { "yes" } else { "" }.to_string()
}

fn row(out: &mut String, issue: &Issue, url: &str, with_fix: bool, place: [String; 8]) {
    let kind = match issue.kind {
        Kind::Problem => "Problem",
        Kind::Review => "Check by hand",
        Kind::Recommendation => "Recommendation",
    };
    let criteria: Vec<&str> = issue.criteria.iter().map(|c| c.number).collect();
    let [region, path, elements, new, found, selector, html, site_wide] = place;
    push(
        out,
        &[
            kind.to_string(),
            issue.impact.label().to_string(),
            issue.title.clone(),
            criteria.join(", "),
            url.to_string(),
            region,
            path,
            elements,
            new,
            found,
            selector,
            html,
            if with_fix {
                issue.fix.join(" ").replace('`', "")
            } else {
                String::new()
            },
            issue.fix_by.join(", "),
            issue.effort.to_string(),
            issue.rule.clone(),
            site_wide,
        ],
    );
}

fn found(example: &Example) -> String {
    let mut parts = example.all.clone();
    if !example.any.is_empty() {
        parts.push(example.any.join(" / "));
    }
    parts.join("; ")
}

fn push(out: &mut String, cells: &[String]) {
    let cells: Vec<String> = cells.iter().map(|c| csv_cell(c)).collect();
    out.push_str(&cells.join(","));
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::doc::tests::{document, finding, input, page};
    use crate::accessibility::page_audit::Impact;

    #[test]
    fn a_row_per_place_and_page_and_no_formulas() {
        let mut both = input(vec![
            page("a", vec![finding("image-alt", Impact::Critical, "=cmd > img")]),
            page("b", vec![finding("image-alt", Impact::Critical, "=cmd > img")]),
        ]);
        both.documents = vec![document("a.pdf", &["pdf-title-missing"])];
        let csv = to_csv(&AccessibilityDoc::build(both));
        let rows: Vec<&str> = csv.trim_end().lines().collect();
        assert_eq!(rows.len(), 4, "{csv}");
        assert!(rows[0].contains("Page or document"));
        assert!(rows[1].contains("https://example.com/0") && rows[2].contains("https://example.com/1"));
        // The code is that of the first page, so it is not in the row of the other one.
        assert!(rows[1].contains("It is wrong.") && !rows[2].contains("It is wrong."));
        assert!(rows[3].contains("a.pdf") && rows[3].contains("It is missing."));
        // A spreadsheet runs a cell that starts with an equals sign.
        assert!(!csv.contains(",=cmd") && !csv.contains(",\"=cmd"), "{csv}");
    }
}

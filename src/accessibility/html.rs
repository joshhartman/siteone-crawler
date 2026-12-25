// SiteOne Crawler - Accessibility report as a self-contained HTML page
// (c) Jan Reges <jan.reges@siteone.cz>
//
// One file without external parts that can be mailed or printed. It works without JavaScript (the
// script only adds filters, the theme and copying) and follows the rules it reports on: real
// headings, tables with headers, labelled controls, visible focus and enough contrast.

use std::fmt::Write as _;

use crate::accessibility::compare::Comparison;
use crate::accessibility::contrast::ContrastAdvice;
use crate::accessibility::doc::{AccessibilityDoc, CriterionStatus, Example, Issue, Kind, Page, Place, Status, plural};
use crate::accessibility::guide::ROLES;
use crate::accessibility::page_audit::{Impact, Shot};
use crate::ai::consistency::doc::{code_spans, display_path, link};
use crate::ai::profile::doc::{LOGO_SVG, esc};

/// Places of an issue that are shown at once, and those behind "show more".
const PLACES_OPEN: usize = 3;
const PLACES_SHOWN: usize = 30;
/// Page addresses of a place that are shown at once, and those behind "show more".
const URLS_OPEN: usize = 3;
const URLS_SHOWN: usize = 100;
/// Entries of the list of what was fixed.
const FIXED_SHOWN: usize = 200;
/// Rows of the table of pages.
const PAGES_SHOWN: usize = 500;
/// Issues in the tab of the main HTML report.
const TAB_ISSUES: usize = 50;

macro_rules! out {
    ($h:expr, $($arg:tt)*) => { let _ = write!($h, $($arg)*); };
}

impl AccessibilityDoc {
    pub fn to_html(&self) -> String {
        let mut h = String::with_capacity(256 * 1024);
        out!(
            h,
            "<!DOCTYPE html>\n<html lang=\"en\" data-theme=\"light\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <title>Accessibility report: {}</title>\n<style>\n{CSS}\n</style>\n</head>\n<body>\n\
             <a class=\"skip\" href=\"#main\">Skip to the report</a>\n",
            esc(&self.host)
        );
        self.html_header(&mut h);
        h.push_str("<main id=\"main\" class=\"wrap\">\n");
        self.html_overview(&mut h);
        self.html_start(&mut h);
        if let Some(comparison) = &self.comparison {
            html_comparison(&mut h, comparison, self.score);
        }
        self.html_issues(&mut h);
        if self.selection.scope.pages() {
            self.html_pages(&mut h);
        }
        self.html_documents(&mut h);
        self.html_standards(&mut h);
        self.html_coverage(&mut h);
        h.push_str("</main>\n");
        out!(
            h,
            "<footer class=\"foot\"><p>Made by <a href=\"https://crawler.siteone.io/\">SiteOne Crawler</a> {}. \
             Page checks run on <a href=\"https://github.com/dequelabs/axe-core\">axe-core</a> by Deque Systems (MPL-2.0) \
             and on the crawler's own rules. This report is neither legal advice nor a certificate of conformance.</p></footer>\n\
             <script>{JS}</script>\n</body>\n</html>\n",
            esc(&self.crawler_version)
        );
        h
    }

    fn html_header(&self, h: &mut String) {
        out!(
            h,
            "<header class=\"bar\"><a class=\"logo\" href=\"https://crawler.siteone.io/\">\
             {LOGO_SVG}<span class=\"wordmark\">SiteOne&nbsp;Crawler<span class=\"sub\">Accessibility</span></span></a>\
             <nav aria-label=\"Report\"><a href=\"#issues\">Issues</a>"
        );
        if self.selection.scope.pages() {
            h.push_str("<a href=\"#pages\">Pages</a>");
        }
        if !self.documents.is_empty() {
            h.push_str("<a href=\"#documents\">Documents</a>");
        }
        h.push_str(
            "<a href=\"#standards\">Standards</a><a href=\"#coverage\">What was checked</a></nav>\
             <button id=\"theme\" class=\"btn\" type=\"button\" aria-pressed=\"false\">Dark mode</button></header>\n",
        );
    }

    fn html_overview(&self, h: &mut String) {
        let s = &self.summary;
        let c = &self.coverage;
        out!(
            h,
            "<section class=\"card hero\" aria-labelledby=\"title\"><div class=\"hero-text\">\
             <p class=\"kicker\">{} · {}</p><h1 id=\"title\">Accessibility of {}</h1><p class=\"verdict\">{}</p></div>",
            esc(&self.standard),
            esc(&self.generated_at),
            link(&self.site, &self.host),
            esc(&self.summary.verdict)
        );
        if let Some(score) = self.score {
            html_ring(h, score);
        }
        h.push_str("</section>\n<ul class=\"tiles\">");
        let impacts: Vec<String> = [
            (s.critical, "critical"),
            (s.serious, "serious"),
            (s.moderate, "moderate"),
            (s.minor, "minor"),
        ]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, name)| format!("{n} {name}"))
        .collect();
        let impacts = if impacts.is_empty() {
            "none found".to_string()
        } else {
            impacts.join(", ")
        };
        tile(h, s.problems, "Problems", &impacts, "bad", s.problems > 0);
        if self.selection.scope.pages() {
            let checked = format!("of {} checked", plural(c.pages_checked, "page"));
            tile(
                h,
                s.pages_with_problems,
                "Pages with problems",
                &checked,
                "bad",
                s.pages_with_problems > 0,
            );
        }
        if c.documents > 0 {
            let checked = format!("of {} checked", plural(c.documents_checked, "document"));
            tile(
                h,
                s.documents_with_problems,
                "Documents with problems",
                &checked,
                "bad",
                s.documents_with_problems > 0,
            );
        }
        tile(
            h,
            s.reviews,
            "To check by hand",
            "a person has to decide",
            "ask",
            s.reviews > 0,
        );
        tile(
            h,
            s.recommendations,
            "Recommendations",
            "good practice, not required",
            "tip",
            false,
        );
        h.push_str("</ul>\n");
        h.push_str(
            "<p class=\"note\"><strong>What this report can and cannot say.</strong> Automatic checks find many barriers, \
             but not all of them. A page without problems here may still have some. For a statement of conformance, also go \
             through the <a href=\"#standards\">checks by hand</a>.</p>\n",
        );
    }

    fn html_start(&self, h: &mut String) {
        if self.summary.start_with.is_empty() {
            return;
        }
        h.push_str("<section class=\"card\" aria-labelledby=\"start\"><h2 id=\"start\">Start here</h2>");
        if let (Some(before), Some(after)) = (self.score, self.summary.score_after) {
            h.push_str("<p>These changes help the most people. ");
            if after > before {
                out!(h, "Together they raise the score from {before:.1} to {after:.1}.</p>");
            } else {
                h.push_str("The score rises once more of the problems are fixed.</p>");
            }
        }
        h.push_str("<ol class=\"start\">");
        for issue in self.summary.start_with.iter().map(|i| &self.issues[*i]) {
            out!(
                h,
                "<li><a href=\"#{}\">{}</a> {}<div class=\"meta\">{} · {} · {} effort{}</div></li>",
                esc(&issue.id),
                esc(&issue.title),
                impact_badge(issue.impact),
                esc(&issue.extent),
                esc(&issue.fix_by.join(" or ")),
                issue.effort,
                if issue.site_wide {
                    " · in a part that most pages share"
                } else {
                    ""
                }
            );
        }
        h.push_str("</ol></section>\n");
    }

    fn html_issues(&self, h: &mut String) {
        h.push_str("<section class=\"card\" aria-labelledby=\"issues\"><h2 id=\"issues\">Issues</h2>\n");
        if self.issues.is_empty() {
            h.push_str("<p>Nothing was found.</p></section>\n");
            return;
        }
        self.html_filter(h);
        for (kind, title, text) in [
            (
                Kind::Problem,
                "Problems",
                "Certain failures of the standard. They keep people from using the site.",
            ),
            (
                Kind::Review,
                "To check by hand",
                "Possible problems that only a person can decide. They do not count for the score.",
            ),
            (
                Kind::Recommendation,
                "Recommendations",
                "Good practice that the standard does not ask for. It helps people find their way.",
            ),
        ] {
            let issues: Vec<&Issue> = self.issues_of(kind).collect();
            if issues.is_empty() {
                continue;
            }
            out!(
                h,
                "<div class=\"group\"><h3>{title} <span class=\"count\">({})</span></h3><p class=\"meta\">{text}</p>\n",
                issues.len()
            );
            for issue in issues {
                self.html_issue(h, issue);
            }
            h.push_str("</div>\n");
        }
        h.push_str("</section>\n");
    }

    fn html_filter(&self, h: &mut String) {
        h.push_str("<form class=\"filter\" id=\"filter\" hidden><label>Show <select name=\"kind\"><option value=\"\">everything</option>");
        for (kind, label) in [
            (Kind::Problem, "problems"),
            (Kind::Review, "to check by hand"),
            (Kind::Recommendation, "recommendations"),
        ] {
            let n = self.issues_of(kind).count();
            if n > 0 {
                out!(h, "<option value=\"{}\">{label} ({n})</option>", kind_key(kind));
            }
        }
        h.push_str("</select></label><label>For <select name=\"role\"><option value=\"\">everyone</option>");
        for (_, label) in ROLES {
            out!(h, "<option value=\"{label}\">{}</option>", label.to_lowercase());
        }
        h.push_str("</select></label><label>Search <input type=\"search\" name=\"text\"></label>");
        if self.issues.iter().any(|i| i.new_places > 0) {
            h.push_str("<label><input type=\"checkbox\" name=\"new\"> only new</label>");
        }
        h.push_str("<button class=\"btn\" type=\"button\" id=\"expand\">Open all</button><output id=\"shown\"></output></form>\n");
    }

    fn html_issue(&self, h: &mut String, issue: &Issue) {
        out!(
            h,
            "<details class=\"issue\" id=\"{}\" data-kind=\"{}\" data-role=\"{}\" data-new=\"{}\"><summary><h4>{}</h4><span class=\"tags\">{}{}{}</span><span class=\"meta\">{}</span></summary>\n<div class=\"body\"><div class=\"cols\"><div>",
            esc(&issue.id),
            kind_key(issue.kind),
            esc(&issue.fix_by.join("|")),
            issue.new_places,
            esc(&issue.title),
            impact_badge(issue.impact),
            if issue.site_wide {
                "<span class=\"tag\">Shared by most pages</span>"
            } else {
                ""
            },
            if issue.new {
                "<span class=\"tag new\">New</span>"
            } else if issue.new_places > 0 {
                "<span class=\"tag new\">Partly new</span>"
            } else {
                ""
            },
            esc(&issue.extent),
        );
        out!(h, "<h5>Why it matters</h5><p>{}</p>", code_spans(&issue.why));
        if !issue.affects.is_empty() {
            out!(h, "<p class=\"meta\">Affects: {}</p>", esc(&issue.affects.join(", ")));
        }
        h.push_str("<h5>How to fix it</h5><ol class=\"steps\">");
        for step in &issue.fix {
            out!(h, "<li>{}</li>", code_spans(step));
        }
        out!(
            h,
            "</ol><p class=\"meta\">Who: {} · Effort: {}</p><h5>How to check it</h5><p>{}</p></div><div>",
            esc(&issue.fix_by.join(" or ").to_lowercase()),
            issue.effort,
            code_spans(&issue.check)
        );
        if !issue.wrong.is_empty() {
            out!(
                h,
                "<h5>Example</h5><p class=\"code-label no\">Wrong</p><pre tabindex=\"0\"><code>{}</code></pre>\
                 <p class=\"code-label yes\">Right</p><pre tabindex=\"0\"><code>{}</code></pre>",
                esc(&issue.wrong),
                esc(&issue.right)
            );
        }
        h.push_str("<h5>Standard</h5><ul class=\"plain\">");
        for c in &issue.criteria {
            out!(
                h,
                "<li><a href=\"{}\">WCAG {} {}</a> (Level {})</li>",
                esc(&c.url),
                c.number,
                esc(c.name),
                c.level
            );
        }
        if issue.criteria.is_empty() {
            h.push_str("<li>Good practice, not a requirement of WCAG</li>");
        }
        if let Some(url) = issue.reference {
            out!(
                h,
                "<li><a href=\"{}\">Technical description of the rule</a></li>",
                esc(url)
            );
        }
        h.push_str("</ul></div></div>\n");

        if !issue.places.is_empty() {
            out!(
                h,
                "<h5 class=\"where\">Where it is</h5><p class=\"meta\">{} in {}. Elements with the same place in the page template are listed once.</p>\n",
                plural(issue.elements, "element"),
                plural(issue.places.len() + issue.places_omitted, "place")
            );
            if !issue.incomplete_pages.is_empty() {
                h.push_str("<p class=\"meta\">Some pages have so many of them that only a part is listed here.</p>\n");
            }
            for place in issue.places.iter().take(PLACES_OPEN) {
                self.html_place(h, place);
            }
            let more = issue.places.iter().skip(PLACES_OPEN).take(PLACES_SHOWN);
            if more.len() > 0 {
                out!(
                    h,
                    "<details class=\"more\"><summary>Show {} more</summary>",
                    plural(more.len(), "place")
                );
                for place in more {
                    self.html_place(h, place);
                }
                let hidden = issue.places.len() + issue.places_omitted;
                if hidden > PLACES_OPEN + PLACES_SHOWN {
                    out!(
                        h,
                        "<p class=\"meta\">And {}, in the CSV file.</p>",
                        plural(hidden - PLACES_OPEN - PLACES_SHOWN, "more place")
                    );
                }
                h.push_str("</details>\n");
            }
        }
        if !issue.documents.is_empty() {
            h.push_str("<h5 class=\"where\">Documents</h5><ul class=\"urls\">");
            let index = self.issues.iter().position(|i| i.id == issue.id);
            for (new, document) in issue
                .documents
                .iter()
                .take(URLS_SHOWN)
                .map(|d| (issue.new_documents.contains(d), &self.documents[*d]))
            {
                let details: Vec<String> = document
                    .findings
                    .iter()
                    .filter(|f| Some(f.issue) == index)
                    .map(|f| esc(&f.detail))
                    .collect();
                out!(
                    h,
                    "<li>{}{}<span class=\"meta\"> {}</span></li>",
                    link(&document.url, &page_text(&document.url)),
                    if new { " <span class=\"tag new\">New</span>" } else { "" },
                    details.join(" ")
                );
            }
            h.push_str("</ul>");
            if issue.documents.len() > URLS_SHOWN {
                out!(
                    h,
                    "<p class=\"meta\">And {}, in the <a href=\"#documents\">table of documents</a>.</p>",
                    plural(issue.documents.len() - URLS_SHOWN, "more document")
                );
            }
        }
        h.push_str("</div></details>\n");
    }

    fn html_place(&self, h: &mut String, place: &Place) {
        h.push_str("<div class=\"place\">");
        if let Some(shot) = &place.shot {
            let text = place.example.as_ref().map_or("", |e| e.text.as_str());
            html_shot(h, shot, text);
        }
        h.push_str("<div class=\"facts\">");
        let region = match place.region.as_str() {
            "" => String::new(),
            "frame" => "Embedded frame · ".to_string(),
            region => format!("{}{} · ", region[..1].to_uppercase(), &region[1..]),
        };
        out!(
            h,
            "<p class=\"place-head\">{}{}{}{}</p>",
            esc(&region),
            esc(&place.extent),
            if place.site_wide {
                " <span class=\"tag\">Shared part, usually repaired once</span>"
            } else {
                ""
            },
            if place.new {
                " <span class=\"tag new\">New</span>".to_string()
            } else if place.new_elements > 0 {
                format!(
                    " <span class=\"tag new\">{} new</span>",
                    plural(place.new_elements, "element")
                )
            } else {
                String::new()
            }
        );
        if let Some(contrast) = &place.contrast {
            html_contrast(h, contrast);
        }
        if let Some(example) = &place.example {
            html_example(h, example, place.contrast.is_some());
        }
        html_urls(h, &place.pages, &self.pages);
        h.push_str("</div></div>\n");
    }

    fn html_pages(&self, h: &mut String) {
        h.push_str("<section class=\"card\" aria-labelledby=\"pages\"><h2 id=\"pages\">Pages</h2>\n");
        let mut pages: Vec<&Page> = self.pages.iter().filter(|p| p.error.is_none()).collect();
        pages.sort_by_key(|p| std::cmp::Reverse((p.problems, p.elements, p.reviews)));
        if pages.is_empty() {
            h.push_str("<p>No page could be checked.</p></section>\n");
            return;
        }
        h.push_str(
            "<div class=\"scroll\" tabindex=\"0\" role=\"region\" aria-label=\"Table of pages\"><table><thead><tr><th scope=\"col\">Page</th>\
             <th scope=\"col\" class=\"num\">Problems</th><th scope=\"col\" class=\"num\">To check</th><th scope=\"col\">What</th></tr></thead><tbody>\n",
        );
        for page in pages.iter().take(PAGES_SHOWN) {
            out!(
                h,
                "<tr><th scope=\"row\">{}<span class=\"meta\">{}</span></th><td class=\"num\">{}</td><td class=\"num\">{}</td><td>",
                link(&page.url, &page_text(&page.url)),
                esc(&page.title),
                page.problems,
                page.reviews
            );
            let what: Vec<String> = page
                .issues
                .iter()
                .map(|i| &self.issues[*i])
                .filter(|i| i.kind == Kind::Problem)
                .map(|i| format!("<a href=\"#{}\">{}</a>", esc(&i.id), esc(&i.title)))
                .collect();
            h.push_str(if what.is_empty() { "No problems found" } else { "" });
            h.push_str(&what.join(", "));
            h.push_str("</td></tr>\n");
        }
        h.push_str("</tbody></table></div>");
        if pages.len() > PAGES_SHOWN {
            out!(
                h,
                "<p class=\"meta\">The {PAGES_SHOWN} pages with the most problems of {}. The JSON file has all of them.</p>",
                pages.len()
            );
        }
        h.push_str("</section>\n");
    }

    fn html_documents(&self, h: &mut String) {
        if self.documents.is_empty() {
            return;
        }
        h.push_str(
            "<section class=\"card\" aria-labelledby=\"documents\"><h2 id=\"documents\">PDF documents</h2>\n\
             <p class=\"meta\">The checks read what a file declares about itself. Whether its tags describe the pages well needs a person.</p>\n\
             <div class=\"scroll\" tabindex=\"0\" role=\"region\" aria-label=\"Table of documents\"><table><thead><tr><th scope=\"col\">Document</th>\
             <th scope=\"col\" class=\"num\">Pages</th><th scope=\"col\">Result</th></tr></thead><tbody>\n",
        );
        for document in &self.documents {
            out!(
                h,
                "<tr><th scope=\"row\">{}<span class=\"meta\">{}{}</span></th><td class=\"num\">{}</td><td>",
                link(&document.url, &page_text(&document.url)),
                esc(&document.title),
                document.found_on.as_ref().map_or(String::new(), |url| format!(
                    "{}linked from {}",
                    if document.title.is_empty() { "" } else { " · " },
                    link(url, &page_text(url))
                )),
                if document.pages > 0 {
                    document.pages.to_string()
                } else {
                    "–".to_string()
                }
            );
            if !document.checked && document.findings.is_empty() {
                h.push_str("Could not be opened, so it was not checked");
            } else if document.findings.is_empty() {
                h.push_str("No problems found");
            } else {
                h.push_str("<ul class=\"plain\">");
                for finding in &document.findings {
                    let issue = &self.issues[finding.issue];
                    out!(
                        h,
                        "<li><a href=\"#{}\">{}</a><span class=\"meta\"> {}</span></li>",
                        esc(&issue.id),
                        esc(&issue.title),
                        esc(&finding.detail)
                    );
                }
                h.push_str("</ul>");
            }
            h.push_str("</td></tr>\n");
        }
        h.push_str("</tbody></table></div></section>\n");
    }

    fn html_standards(&self, h: &mut String) {
        h.push_str(
            "<section class=\"card\" aria-labelledby=\"standards\"><h2 id=\"standards\">Laws and standards</h2>\n\
             <p>One scan, seen through what each law asks for. A failed criterion is certain. The others still need the checks by hand below.</p>\n\
             <div class=\"scroll\" tabindex=\"0\" role=\"region\" aria-label=\"Table of laws\"><table><thead><tr><th scope=\"col\">Law</th><th scope=\"col\">Asks for</th>\
             <th scope=\"col\" class=\"num\">Failed</th><th scope=\"col\" class=\"num\">To check</th><th scope=\"col\" class=\"num\">No problem found</th>\
             <th scope=\"col\" class=\"num\">Only by hand</th></tr></thead><tbody>\n",
        );
        for r in &self.regulations {
            out!(
                h,
                "<tr><th scope=\"row\">{}<span class=\"meta\">{}. {}</span></th><td>{}{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>\n",
                esc(r.name),
                esc(r.applies_to),
                esc(r.note),
                esc(&r.standard),
                if r.covered {
                    String::new()
                } else {
                    format!(
                        "<span class=\"meta\">Only partly covered: this scan {} {}</span>",
                        if self.selection.is_complete() {
                            "used"
                        } else {
                            "ran a part of the checks for"
                        },
                        esc(&self.standard)
                    )
                },
                r.failed.len(),
                r.review,
                r.passed,
                r.manual
            );
        }
        out!(
            h,
            "</tbody></table></div>\n<h3 id=\"criteria\">{} criteria and how to check them by hand</h3>\n\
             <div class=\"scroll\" tabindex=\"0\" role=\"region\" aria-label=\"Table of criteria\"><table class=\"criteria\"><thead><tr><th scope=\"col\">Criterion</th><th scope=\"col\">Result</th>\
             <th scope=\"col\">Check by hand</th></tr></thead><tbody>\n",
            esc(&self.standard)
        );
        for c in &self.criteria {
            self.html_criterion(h, c);
        }
        h.push_str("</tbody></table></div></section>\n");
    }

    fn html_criterion(&self, h: &mut String, c: &CriterionStatus) {
        let (class, label) = match c.status {
            Status::Failed => ("bad", "Failed"),
            Status::Review => ("ask", "To check"),
            Status::Passed => ("good", "No problem found"),
            Status::Manual => ("hand", "Only by hand"),
            Status::LeftOut => ("hand", "Left out of this scan"),
        };
        out!(
            h,
            "<tr><th scope=\"row\"><a href=\"{}\">{} {}</a><span class=\"meta\">Level {}</span></th><td><span class=\"status {class}\">{label}</span>",
            esc(&c.criterion.url),
            c.criterion.number,
            esc(c.criterion.name),
            c.criterion.level
        );
        if !c.issues.is_empty() {
            h.push_str("<ul class=\"plain links\">");
            for issue in c.issues.iter().map(|i| &self.issues[*i]) {
                out!(h, "<li><a href=\"#{}\">{}</a></li>", esc(&issue.id), esc(&issue.title));
            }
            h.push_str("</ul>");
        }
        out!(h, "</td><td>{}</td></tr>\n", esc(c.manual_check));
    }

    fn html_coverage(&self, h: &mut String) {
        let c = &self.coverage;
        h.push_str(
            "<section class=\"card\" aria-labelledby=\"coverage\"><h2 id=\"coverage\">What was checked</h2><ul>",
        );
        if self.selection.scope.pages() {
            out!(
                h,
                "<li>{} of {} in a real browser.</li>",
                c.pages_checked,
                plural(c.pages, "page")
            );
        }
        if c.pages_with_interaction > 0 {
            out!(
                h,
                "<li>{} also with the keyboard, at 400 % zoom and with wider text spacing: a sample of every kind of page, because these checks take longer.</li>",
                plural(c.pages_with_interaction, "page")
            );
        }
        if c.documents > 0 {
            out!(
                h,
                "<li>{} of {}.</li>",
                c.documents_checked,
                plural(c.documents, "PDF document")
            );
        }
        if c.frames_skipped > 0 {
            out!(
                h,
                "<li>Not checked: {} that the page does not give access to, usually because they are of other sites, such as videos and maps. Ask their providers.</li>",
                plural(c.frames_skipped, "embedded frame")
            );
        }
        if c.frames_over_limit > 0 {
            out!(
                h,
                "<li>Not checked: {} on pages with very many of them.</li>",
                plural(c.frames_over_limit, "embedded frame")
            );
        }
        for note in &c.notes {
            out!(h, "<li>{}</li>", esc(note));
        }
        if self.selection.scope.pages() {
            h.push_str("<li>Pages are checked as they look after loading. Opened menus, dialogs and later steps of a form are not.</li>");
        }
        h.push_str("</ul>\n");
        let failed: Vec<&Page> = self.pages.iter().filter(|p| p.error.is_some()).collect();
        if !failed.is_empty() {
            h.push_str("<h3>Pages that could not be checked</h3><ul class=\"urls\">");
            for page in failed.iter().take(URLS_SHOWN) {
                out!(
                    h,
                    "<li>{}<span class=\"meta\"> {}</span></li>",
                    link(&page.url, &page_text(&page.url)),
                    esc(page.error.as_deref().unwrap_or_default())
                );
            }
            h.push_str("</ul>");
            if failed.len() > URLS_SHOWN {
                out!(h, "<p class=\"meta\">And {} more.</p>", failed.len() - URLS_SHOWN);
            }
        }
        h.push_str("</section>\n");
    }

    /// The tab of the main HTML report: the result and the issues, without places and examples.
    pub fn to_tab_html(&self) -> String {
        let mut h = String::new();
        out!(
            h,
            "<p><strong>{}</strong> {}</p>",
            esc(&self.standard),
            esc(&self.summary.verdict)
        );
        if self.issues.is_empty() {
            return h;
        }
        h.push_str(
            "<div class=\"table-container\"><table border=\"1\" class=\"accessibility-audit\"><thead><tr><th>Issue</th><th>Impact</th><th>WCAG</th><th>Where</th><th>How to fix it</th></tr></thead><tbody>",
        );
        for issue in self.issues.iter().take(TAB_ISSUES) {
            let kind = match issue.kind {
                Kind::Problem => "",
                Kind::Review => "To check by hand: ",
                Kind::Recommendation => "Recommendation: ",
            };
            let criteria: Vec<String> = issue
                .criteria
                .iter()
                .map(|c| format!("<a href=\"{}\" target=\"_blank\">{}</a>", c.url, c.number))
                .collect();
            out!(
                h,
                "<tr><td>{kind}<strong>{}</strong><br>{}</td><td>{}</td><td>{}</td><td>{}</td><td><ol style=\"margin:0;padding-left:1.4em;list-style:decimal\">{}</ol></td></tr>",
                tab_text(&issue.title),
                tab_text(&issue.why),
                issue.impact.label(),
                criteria.join(", "),
                esc(&issue.extent),
                issue
                    .fix
                    .iter()
                    .map(|f| format!("<li>{}</li>", tab_text(f)))
                    .collect::<String>()
            );
        }
        h.push_str("</tbody></table></div>");
        h.push_str("<p>The accessibility report, a file of its own, shows the places with their code, pictures of examples and all pages.</p>");
        h
    }
}

/// The address of a page as the text of its link.
fn page_text(url: &str) -> String {
    match display_path(url).as_str() {
        "/" => "/ (start page)".to_string(),
        path => path.to_string(),
    }
}

/// Text with code spans for the main report, whose template replaces `{$name}` anywhere.
fn tab_text(text: &str) -> String {
    code_spans(text).replace('{', "&#123;")
}

fn kind_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Problem => "problem",
        Kind::Review => "review",
        Kind::Recommendation => "recommendation",
    }
}

fn impact_badge(impact: Impact) -> String {
    let label = impact.label();
    format!("<span class=\"badge {}\">{label}</span>", label.to_lowercase())
}

fn tile(h: &mut String, n: usize, label: &str, detail: &str, class: &str, on: bool) {
    out!(
        h,
        "<li class=\"tile{}{}\"><span class=\"tile-n\">{n}</span><span class=\"tile-label\">{label}</span><span class=\"meta\">{}</span></li>",
        if on { " " } else { "" },
        if on { class } else { "" },
        esc(detail)
    );
}

fn html_ring(h: &mut String, score: f64) {
    let class = if score >= 9.0 {
        "good"
    } else if score >= 6.0 {
        "fair"
    } else {
        "poor"
    };
    // Circumference of a circle with radius 52.
    let around = 326.7;
    out!(
        h,
        "<div class=\"ring {class}\" role=\"img\" aria-label=\"Score {score:.1} of 10\"><svg viewBox=\"0 0 120 120\" aria-hidden=\"true\">\
         <circle cx=\"60\" cy=\"60\" r=\"52\" class=\"ring-bg\"/><circle cx=\"60\" cy=\"60\" r=\"52\" class=\"ring-fg\" \
         stroke-dasharray=\"{:.1} {around}\" transform=\"rotate(-90 60 60)\"/></svg><span aria-hidden=\"true\"><b>{score:.1}</b>of 10</span></div>",
        around * score / 10.0
    );
}

fn html_comparison(h: &mut String, c: &Comparison, score: Option<f64>) {
    out!(
        h,
        "<section class=\"card\" aria-labelledby=\"changes\"><h2 id=\"changes\">Since the last report</h2><p>Compared with {}.",
        esc(&c.previous_date)
    );
    if let (Some(before), Some(now)) = (c.previous_score, score) {
        out!(h, " The score was {before:.1} and is {now:.1}.");
    }
    if let Some(difference) = &c.difference {
        out!(h, " {} So the scores are not compared.", esc(difference));
    }
    out!(h, " {}</p>", esc(&c.text));
    if !c.fixed.is_empty() {
        h.push_str("<details class=\"more\"><summary>Show what was not found any more</summary><ul class=\"urls\">");
        for fixed in c.fixed.iter().take(FIXED_SHOWN) {
            let pages = if fixed.document {
                String::new()
            } else if !fixed.everywhere() {
                format!(
                    "gone from {} of {}",
                    fixed.elements_fixed,
                    plural(fixed.elements, "element")
                )
            } else if fixed.pages_checked < fixed.pages {
                format!(
                    "checked again on {} of {}",
                    fixed.pages_checked,
                    plural(fixed.pages, "page")
                )
            } else {
                format!("was on {}", plural(fixed.pages, "page"))
            };
            out!(
                h,
                "<li>{}{} <code>{}</code><span class=\"meta\"> {pages}</span></li>",
                match fixed.kind {
                    Kind::Problem => "",
                    Kind::Review => "To check by hand: ",
                    Kind::Recommendation => "Recommendation: ",
                },
                esc(&fixed.title),
                esc(&fixed.place),
            );
        }
        h.push_str("</ul>");
        if c.fixed.len() > FIXED_SHOWN {
            out!(
                h,
                "<p class=\"meta\">And {} more, in the JSON file.</p>",
                c.fixed.len() - FIXED_SHOWN
            );
        }
        h.push_str("</details>");
    }
    h.push_str("</section>\n");
}

fn html_shot(h: &mut String, shot: &Shot, text: &str) {
    let percent = |value: u32, of: u32| f64::from(value) * 100.0 / f64::from(of.max(1));
    let [x, y, width, height] = shot.mark;
    out!(
        h,
        "<figure class=\"shot\"><img src=\"data:image/jpeg;base64,{}\" width=\"{}\" height=\"{}\" loading=\"lazy\" alt=\"The element on the page{}\">\
         <span class=\"mark\" style=\"left:{:.2}%;top:{:.2}%;width:{:.2}%;height:{:.2}%\"></span></figure>",
        esc(&shot.jpeg),
        shot.width,
        shot.height,
        if text.is_empty() {
            String::new()
        } else {
            format!(": {}", esc(text))
        },
        percent(x, shot.width),
        percent(y, shot.height),
        percent(width, shot.width),
        percent(height, shot.height)
    );
}

fn html_contrast(h: &mut String, c: &ContrastAdvice) {
    let sample = |text: &str, background: &str| {
        // The colors come from the browser as #rrggbb; `esc` guards the attribute all the same.
        format!(
            "<span class=\"sample\" aria-hidden=\"true\" style=\"color:{};background:{}\"></span>",
            esc(text),
            esc(background)
        )
    };
    out!(
        h,
        "<table class=\"contrast\"><thead><tr><td></td><th scope=\"col\">Text</th><th scope=\"col\">Background</th><th scope=\"col\">Contrast</th><th scope=\"col\">Looks like</th></tr></thead>\
         <tbody><tr><th scope=\"row\">Now</th><td><code>{}</code></td><td><code>{}</code></td><td>{}:1, needs {}:1</td><td>{}</td></tr>",
        esc(&c.text),
        esc(&c.background),
        c.ratio,
        c.required,
        sample(&c.text, &c.background)
    );
    if let Some((color, ratio)) = &c.better_text {
        out!(
            h,
            "<tr><th scope=\"row\">Change the text</th><td><code>{}</code></td><td><code>{}</code></td><td>{ratio}:1</td><td>{}</td></tr>",
            esc(color),
            esc(&c.background),
            sample(color, &c.background)
        );
    }
    if let Some((color, ratio)) = &c.better_background {
        out!(
            h,
            "<tr><th scope=\"row\">Or the background</th><td><code>{}</code></td><td><code>{}</code></td><td>{ratio}:1</td><td>{}</td></tr>",
            esc(&c.text),
            esc(color),
            sample(&c.text, color)
        );
    }
    h.push_str("</tbody></table>");
}

/// What was found on the element; the message of a contrast problem repeats the table above it.
fn html_example(h: &mut String, example: &Example, has_contrast: bool) {
    if !has_contrast {
        for (messages, several) in [
            (&example.all, "All of these:"),
            (&example.any, "One of these is enough to fix it:"),
        ] {
            match messages.as_slice() {
                [] => {}
                [one] => {
                    out!(h, "<p>{}</p>", esc(one));
                }
                many => {
                    out!(h, "<p>{several}</p><ul class=\"found\">");
                    for message in many {
                        out!(h, "<li>{}</li>", esc(message));
                    }
                    h.push_str("</ul>");
                }
            }
        }
    }
    out!(
        h,
        "<pre tabindex=\"0\"><code>{}</code></pre><p class=\"meta selector\">Selector: <code>{}</code></p>",
        esc(&example.html),
        esc(&example.selector)
    );
}

fn html_urls(h: &mut String, indexes: &[usize], pages: &[Page]) {
    let item = |h: &mut String, index: &usize| {
        let url = &pages[*index].url;
        out!(h, "<li>{}</li>", link(url, &page_text(url)));
    };
    h.push_str("<p class=\"meta\">Found on:</p><ul class=\"urls\">");
    indexes.iter().take(URLS_OPEN).for_each(|i| item(h, i));
    h.push_str("</ul>");
    let more = indexes.len().saturating_sub(URLS_OPEN);
    if more > 0 {
        out!(
            h,
            "<details class=\"more\"><summary>Show {}</summary><ul class=\"urls\">",
            plural(more, "more page")
        );
        indexes.iter().skip(URLS_OPEN).take(URLS_SHOWN).for_each(|i| item(h, i));
        h.push_str("</ul>");
        if more > URLS_SHOWN {
            out!(
                h,
                "<p class=\"meta\">And {} more, in the CSV file.</p>",
                more - URLS_SHOWN
            );
        }
        h.push_str("</details>");
    }
}

const CSS: &str = include_str!("report.css");
const JS: &str = include_str!("js/report.js");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::doc::tests::{document, finding, input, page};
    use crate::accessibility::selection::Scope;

    #[test]
    fn text_from_the_site_is_never_markup() {
        let mut hostile = input(vec![page(
            "<script>alert(1)</script>",
            vec![finding(
                "image-alt",
                Impact::Critical,
                "img onerror=\"x\"><script>alert(2)</script",
            )],
        )]);
        hostile.pages[0].0 = "https://example.com/?q=\"><script>alert(3)</script>".to_string();
        let html = AccessibilityDoc::build(hostile).to_html();
        // The only script is the one of the report.
        assert_eq!(html.matches("<script").count(), 1);
        assert!(html.contains("&lt;script&gt;alert(1)"));
    }

    #[test]
    fn links_inside_the_report_have_a_target() {
        let mut full = input(vec![page(
            "a",
            vec![
                finding("image-alt", Impact::Critical, "main > img"),
                finding("heading-order", Impact::Moderate, "main > h4"),
            ],
        )]);
        full.documents = vec![document("a.pdf", &["pdf-untagged"])];
        let html = AccessibilityDoc::build(full).to_html();
        let targets: Vec<&str> = html
            .split("href=\"#")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert!(targets.len() > 8);
        for target in targets {
            assert!(html.contains(&format!("id=\"{target}\"")), "#{target}");
        }
    }

    #[test]
    fn a_scan_of_documents_does_not_speak_of_pages() {
        let mut only = input(Vec::new());
        only.selection.scope = Scope::Documents;
        only.documents = vec![document("a.pdf", &["pdf-untagged"])];
        let html = AccessibilityDoc::build(only).to_html();
        assert!(html.contains("PDF documents") && html.contains("Only PDF documents were checked"));
        for part in ["Pages with problems", "id=\"pages\"", "in a real browser"] {
            assert!(!html.contains(part), "{part}");
        }
    }

    #[test]
    fn the_tab_of_the_main_report_leaves_no_template_variables() {
        let doc = AccessibilityDoc::build(input(vec![page(
            "a",
            vec![finding("image-alt", Impact::Critical, "main > img")],
        )]));
        let tab = doc.to_tab_html();
        assert!(tab.contains(doc.issues[0].title.as_str()));
        assert!(!tab.contains('{'));
    }
}

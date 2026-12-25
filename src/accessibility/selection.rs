// SiteOne Crawler - What an accessibility audit checks
// (c) Jan Reges <jan.reges@siteone.cz>
//
// The standard, pages and documents, and the rules, as chosen with the `--accessibility-*` options.
// Everything that runs, reports or compares rules asks `Selection::includes_rule`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::accessibility::guide::{self, GROUPS, PDF_GROUP};
use crate::accessibility::pdf::UNREADABLE;
use crate::accessibility::standard::{STANDARD_VALUES, Standard};
use crate::options::core_options::CoreOptions;

/// Values of `--accessibility-scope`.
pub const SCOPE_VALUES: &[&str] = &["all", "pages", "documents"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Pages and PDF documents.
    #[default]
    All,
    Pages,
    Documents,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Selection {
    #[serde(skip)]
    pub standard: Standard,
    pub scope: Scope,
    /// Groups of page checks and single rules to run; empty for all.
    pub checks: Vec<String>,
    /// Rules to leave out.
    pub ignore: Vec<String>,
    /// Whether good practice that no standard asks for is reported too.
    pub recommendations: bool,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            standard: Standard::default(),
            scope: Scope::All,
            checks: Vec::new(),
            ignore: Vec::new(),
            recommendations: true,
        }
    }
}

impl Scope {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Scope::All),
            "pages" => Some(Scope::Pages),
            "documents" => Some(Scope::Documents),
            _ => None,
        }
    }

    pub fn pages(self) -> bool {
        self != Scope::Documents
    }

    pub fn documents(self) -> bool {
        self != Scope::Pages
    }
}

impl Selection {
    /// The selection of the options; the error says which value is unknown.
    pub fn new(options: &CoreOptions) -> Result<Self, String> {
        let invalid =
            |option: &str, value: &str, known: String| Err(format!("Invalid {option} '{value}'. Use one of: {known}."));
        let Some(standard) = Standard::parse(&options.accessibility_standard) else {
            let value = &options.accessibility_standard;
            return invalid("--accessibility-standard", value, STANDARD_VALUES.join(", "));
        };
        let Some(scope) = Scope::parse(&options.accessibility_scope) else {
            let value = &options.accessibility_scope;
            return invalid("--accessibility-scope", value, SCOPE_VALUES.join(", "));
        };
        let groups: Vec<&str> = GROUPS.iter().map(|(group, _)| *group).collect();
        let known = |rule: &String| guide::guide(rule).is_some();
        if let Some(value) = options
            .accessibility_checks
            .iter()
            .find(|c| !groups.contains(&c.as_str()) && !known(c))
        {
            let known = format!("{}, or the id of a rule", groups.join(", "));
            return invalid("--accessibility-checks", value, known);
        }
        if let Some(value) = options.accessibility_ignore.iter().find(|c| !known(c)) {
            let known = "the ids of rules in the JSON report".to_string();
            return invalid("--accessibility-ignore", value, known);
        }
        // In one order, so that two scans of the same are recognized as such.
        let sorted = |list: &[String]| list.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect();
        Ok(Self {
            standard,
            scope,
            checks: sorted(&options.accessibility_checks),
            ignore: sorted(&options.accessibility_ignore),
            recommendations: options.accessibility_recommendations,
        })
    }

    pub fn includes_rule(&self, rule: &str) -> bool {
        let group = guide::guide(rule).map_or("", |g| g.group);
        let selected = if group == PDF_GROUP {
            self.scope.documents()
        } else {
            self.scope.pages()
                && (self.checks.is_empty() || self.checks.iter().any(|check| check == group || check == rule))
        };
        selected
            && !self.ignore.iter().any(|ignored| ignored == rule)
            // A document that could not be opened is no recommendation, although no criterion names it.
            && (self.recommendations || rule == UNREADABLE || !guide::criteria_of(rule).is_empty())
            && self.standard.includes_rule(rule)
    }

    /// Whether everything the standard asks for was checked, as far as it can be.
    pub fn is_complete(&self) -> bool {
        self.scope == Scope::All && self.checks.is_empty() && self.ignore.is_empty()
    }

    /// What was left out on request, one sentence each.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        let title = |rule: &String| guide::guide(rule).map_or(rule.as_str(), |g| g.title).to_string();
        match self.scope {
            Scope::All => {}
            Scope::Pages => notes.push("Only pages were checked in this scan, no documents.".to_string()),
            Scope::Documents => notes.push("Only PDF documents were checked in this scan, no pages.".to_string()),
        }
        if self.scope.pages() && !self.checks.is_empty() {
            let names: Vec<String> = self
                .checks
                .iter()
                .map(|check| match guide::label_of(GROUPS, check) {
                    "" => title(check),
                    label => label.to_string(),
                })
                .collect();
            notes.push(format!("Only these checks of pages ran: {}.", names.join("; ")));
        }
        if !self.ignore.is_empty() {
            let names: Vec<String> = self.ignore.iter().map(title).collect();
            notes.push(format!("Left out on request: {}.", names.join("; ")));
        }
        if !self.recommendations {
            notes.push("Recommendations beyond the standard were left out.".to_string());
        }
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection(edit: impl FnOnce(&mut Selection)) -> Selection {
        let mut selection = Selection::default();
        edit(&mut selection);
        selection
    }

    #[test]
    fn everything_is_checked_by_default() {
        let all = Selection::default();
        assert!(guide::all().all(|g| all.includes_rule(g.rule)));
        assert!(all.is_complete() && all.notes().is_empty());
    }

    #[test]
    fn the_scope_separates_pages_and_documents() {
        let documents = selection(|s| s.scope = Scope::Documents);
        assert!(documents.includes_rule("pdf-untagged") && !documents.includes_rule("image-alt"));
        let pages = selection(|s| s.scope = Scope::Pages);
        assert!(!pages.includes_rule("pdf-untagged") && pages.includes_rule("image-alt"));
        assert!(!pages.is_complete() && pages.notes().len() == 1);
    }

    #[test]
    fn checks_are_groups_or_single_rules_of_pages() {
        let some = selection(|s| s.checks = vec!["visual".to_string(), "image-alt".to_string()]);
        for (rule, included) in [
            ("color-contrast", true),
            ("image-alt", true),
            ("label", false),
            ("pdf-untagged", true),
        ] {
            assert_eq!(some.includes_rule(rule), included, "{rule}");
        }
        assert_eq!(some.notes().len(), 1);
    }

    #[test]
    fn rules_and_recommendations_can_be_left_out() {
        let less = selection(|s| {
            s.ignore = vec!["color-contrast".to_string()];
            s.recommendations = false;
        });
        assert!(!less.includes_rule("color-contrast"));
        assert!(!less.includes_rule("heading-order"));
        assert!(less.includes_rule("image-alt"));
        assert_eq!(less.notes().len(), 2);
    }
}

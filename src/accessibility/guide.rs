// SiteOne Crawler - What each accessibility rule means and how to fix it
// (c) Jan Reges <jan.reges@siteone.cz>
//
// The texts live in `guide/*.md`, one entry per rule, in a strict format (see `parse_entry`), so
// they can be edited without touching code. The WCAG criteria of an axe-core rule come from the
// engine's own metadata (`js/axe-rules.json`); a rule of the crawler names them in its entry.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::accessibility::standard::{Criterion, criterion, criterion_of_tag};

/// The texts by group of checks.
const TEXTS: [(&str, &str); 7] = [
    ("media", include_str!("guide/media.md")),
    ("forms", include_str!("guide/forms.md")),
    ("structure", include_str!("guide/structure.md")),
    ("visual", include_str!("guide/visual.md")),
    ("keyboard", include_str!("guide/keyboard.md")),
    ("aria", include_str!("guide/aria.md")),
    (PDF_GROUP, include_str!("guide/pdf.md")),
];

/// The group of the checks of documents; all others are checks of pages.
pub const PDF_GROUP: &str = "pdf";

/// Groups of page checks that can be selected, and what they are about.
pub const GROUPS: &[(&str, &str)] = &[
    ("media", "Images, video and sound"),
    ("forms", "Forms, buttons and links"),
    ("structure", "Headings, tables and language"),
    ("visual", "Contrast, zoom and size"),
    ("keyboard", "Keyboard and focus"),
    ("aria", "ARIA code for screen readers"),
];

const AXE_RULES: &str = include_str!("js/axe-rules.json");

/// Who can be affected by a problem, as named in an entry and in the report.
pub const USERS: &[(&str, &str)] = &[
    ("blind", "Blind people"),
    ("low-vision", "People with low vision"),
    ("color-blind", "People with color blindness"),
    ("deaf", "Deaf and hard of hearing people"),
    ("motor", "People with limited movement"),
    ("keyboard", "Keyboard users"),
    ("cognitive", "People with cognitive disabilities"),
    ("voice-control", "Voice control users"),
];

/// Who usually makes the change.
pub const ROLES: &[(&str, &str)] = &[
    ("content", "Content editor"),
    ("design", "Designer"),
    ("development", "Developer"),
];

/// How much work a change is.
pub const EFFORTS: &[&str] = &["low", "medium", "high"];

/// Everything the report says about a rule.
#[derive(Debug, Clone, Default)]
pub struct Guide {
    pub rule: &'static str,
    /// Key of `GROUPS`, or `PDF_GROUP`.
    pub group: &'static str,
    pub title: &'static str,
    /// WCAG criteria a problem fails; empty for a best practice.
    pub criteria: Vec<&'static Criterion>,
    /// Keys of `USERS`, most affected first.
    pub users: Vec<&'static str>,
    /// Keys of `ROLES`.
    pub fix_by: Vec<&'static str>,
    pub effort: &'static str,
    pub why: &'static str,
    pub fix: Vec<&'static str>,
    /// Example code with the problem and repaired; empty for documents.
    pub wrong: String,
    pub right: String,
    pub check: &'static str,
    /// Technical description of an axe-core rule.
    pub reference: Option<&'static str>,
}

#[derive(Deserialize)]
struct AxeRules {
    #[cfg_attr(not(test), allow(dead_code))]
    version: &'static str,
    rules: Vec<AxeRule>,
}

#[derive(Deserialize)]
struct AxeRule {
    id: &'static str,
    url: &'static str,
    tags: Vec<&'static str>,
}

static GUIDES: LazyLock<HashMap<&'static str, Guide>> =
    LazyLock::new(|| load().expect("the embedded accessibility guide is valid"));

/// The guide entry of a rule.
pub fn guide(rule: &str) -> Option<&'static Guide> {
    GUIDES.get(rule)
}

/// The entries of all rules.
pub fn all() -> impl Iterator<Item = &'static Guide> {
    GUIDES.values()
}

/// The WCAG criteria of a rule; empty for a best practice.
pub fn criteria_of(rule: &str) -> &'static [&'static Criterion] {
    guide(rule).map_or(&[], |g| &g.criteria)
}

/// All rules that belong to a criterion.
pub fn rules_of(criterion: &Criterion) -> impl Iterator<Item = &'static str> {
    let number = criterion.number;
    GUIDES
        .values()
        .filter(move |g| g.criteria.iter().any(|c| c.number == number))
        .map(|g| g.rule)
}

pub fn label_of(table: &[(&str, &'static str)], key: &str) -> &'static str {
    table.iter().find(|(k, _)| *k == key).map_or("", |(_, label)| label)
}

fn load() -> Result<HashMap<&'static str, Guide>, String> {
    let axe: AxeRules = serde_json::from_str(AXE_RULES).map_err(|e| e.to_string())?;
    let axe: HashMap<&str, AxeRule> = axe.rules.into_iter().map(|r| (r.id, r)).collect();
    let mut guides = HashMap::new();
    for (group, text) in TEXTS {
        for mut entry in parse(text)? {
            entry.group = group;
            if let Some(rule) = axe.get(entry.rule) {
                entry.criteria = rule.tags.iter().filter_map(|t| criterion_of_tag(t)).collect();
                entry.reference = Some(rule.url);
            }
            if let Some(twice) = guides.insert(entry.rule, entry) {
                return Err(format!("{}: described twice", twice.rule));
            }
        }
    }
    Ok(guides)
}

fn parse(text: &'static str) -> Result<Vec<Guide>, String> {
    let mut entries: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
    for line in text.lines().map(str::trim_end) {
        if let Some(rule) = line.strip_prefix("## ") {
            entries.push((rule.trim(), Vec::new()));
        } else if let Some((_, lines)) = entries.last_mut()
            && !line.is_empty()
        {
            lines.push(line);
        }
    }
    entries
        .into_iter()
        .map(|(rule, lines)| parse_entry(rule, &lines).map_err(|e| format!("{rule}: {e}")))
        .collect()
}

/// One entry: `name: value` lines, `fix:` followed by `- ` steps, and `wrong:` and `right:`
/// followed by code indented by four spaces.
fn parse_entry(rule: &'static str, lines: &[&'static str]) -> Result<Guide, String> {
    let mut entry = Guide {
        rule,
        ..Default::default()
    };
    let mut block = "";
    for line in lines {
        if let Some(code) = line.strip_prefix("    ") {
            let target = match block {
                "wrong" => &mut entry.wrong,
                "right" => &mut entry.right,
                _ => return Err(format!("code outside of an example: {code}")),
            };
            if !target.is_empty() {
                target.push('\n');
            }
            target.push_str(code);
            continue;
        }
        if let Some(step) = line.strip_prefix("- ") {
            if block != "fix" {
                return Err(format!("a step outside of `fix`: {step}"));
            }
            entry.fix.push(step);
            continue;
        }
        let (name, value) = line.split_once(':').ok_or_else(|| format!("unexpected line: {line}"))?;
        let value = value.trim();
        block = name;
        match name {
            "title" => entry.title = value,
            "criteria" if value == "none" => {}
            "criteria" => {
                for number in value.split(',').map(str::trim) {
                    let known = criterion(number).ok_or_else(|| format!("unknown criterion {number}"))?;
                    entry.criteria.push(known);
                }
            }
            "users" => entry.users = keys(value, USERS)?,
            "fix-by" => entry.fix_by = keys(value, ROLES)?,
            "effort" if EFFORTS.contains(&value) => entry.effort = value,
            "why" => entry.why = value,
            "check" => entry.check = value,
            "fix" | "wrong" | "right" if value.is_empty() => {}
            _ => return Err(format!("unexpected line: {line}")),
        }
    }
    if [entry.title, entry.effort, entry.why, entry.check].contains(&"") || entry.fix.is_empty() {
        return Err("incomplete".to_string());
    }
    Ok(entry)
}

fn keys(value: &'static str, known: &[(&str, &str)]) -> Result<Vec<&'static str>, String> {
    let list: Vec<&str> = value.split(',').map(str::trim).collect();
    match list.iter().find(|v| !known.iter().any(|(k, _)| k == *v)) {
        Some(unknown) => Err(format!("unknown value {unknown}")),
        None => Ok(list),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AXE_JS: &str = include_str!("js/axe.min.js");
    const AUDIT_JS: &str = include_str!("js/audit.js");

    fn axe_rules() -> AxeRules {
        serde_json::from_str(AXE_RULES).unwrap()
    }

    /// Rules of the crawler that a script of the page audit reports.
    fn own_rules() -> Vec<&'static str> {
        let mut rules: Vec<&str> = ["check('", "new Finding('"]
            .iter()
            .flat_map(|call| AUDIT_JS.split(call).skip(1))
            .filter_map(|rest| rest.split_once('\'').map(|(rule, _)| rule))
            .collect();
        rules.sort();
        rules
    }

    #[test]
    fn the_guide_is_valid() {
        let guides = load().unwrap();
        for g in guides.values() {
            assert!(!g.users.is_empty() && !g.fix_by.is_empty(), "{}", g.rule);
            assert!(
                !g.title.ends_with('.') && g.title.len() <= 80,
                "{}: {}",
                g.rule,
                g.title
            );
            assert_eq!(g.wrong.is_empty(), g.group == PDF_GROUP, "{}", g.rule);
            assert_eq!(g.group == PDF_GROUP, g.rule.starts_with("pdf-"), "{}", g.rule);
            assert!(
                g.group == PDF_GROUP || !label_of(GROUPS, g.group).is_empty(),
                "{}",
                g.group
            );
            assert_eq!(g.right.is_empty(), g.wrong.is_empty(), "{}", g.rule);
        }
    }

    #[test]
    fn every_rule_that_can_be_reported_has_an_entry() {
        let mut rules: Vec<&str> = axe_rules()
            .rules
            .iter()
            .map(|r| r.id)
            .filter(|id| *id != "frame-tested")
            .collect();
        rules.extend(own_rules());
        rules.extend(crate::accessibility::pdf::RULES);
        rules.push(crate::accessibility::doc::DUPLICATE_TITLE);
        let missing: Vec<&&str> = rules.iter().filter(|r| guide(r).is_none()).collect();
        assert!(missing.is_empty(), "{missing:?}");
        let unused: Vec<&str> = GUIDES.keys().filter(|r| !rules.contains(r)).copied().collect();
        assert!(unused.is_empty(), "{unused:?}");
        assert_eq!(own_rules().len(), 13);
    }

    #[test]
    fn the_rule_metadata_belongs_to_the_bundled_engine() {
        let version = axe_rules().version;
        assert!(AXE_JS.starts_with(&format!("/*! axe v{version}")));
    }

    #[test]
    fn criteria_come_from_the_engine_or_from_the_entry() {
        assert_eq!(criteria_of("color-contrast")[0].number, "1.4.3");
        assert_eq!(criteria_of("reflow")[0].number, "1.4.10");
        assert!(criteria_of("heading-order").is_empty());
        assert!(criteria_of("no-such-rule").is_empty());
    }
}

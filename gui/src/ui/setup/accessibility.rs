//! The Accessibility section of the Simple view: one switch, a choice of ready-made audits, and
//! *Custom*, which shows every choice. An audit is nothing but values of the `--accessibility-*`
//! options, so the All options view and a pasted command line show the same thing.

use eframe::egui::{self, ComboBox, Role, Ui, WidgetInfo};
use siteone_crawler::accessibility::guide::GROUPS;
use siteone_crawler::accessibility::standard::{REGULATIONS, STANDARD_VALUES, Standard};

use super::editor::Editing;
use super::simple::{control_width, option_tooltip, rows};
use crate::model::accessibility::AUDIT;
use crate::model::config::Value;
use crate::theme;
use crate::ui::widgets;

const STANDARD: &str = "--accessibility-standard";
const SCOPE: &str = "--accessibility-scope";
const CHECKS: &str = "--accessibility-checks";

/// The options an audit is made of; everything else stays as it is when one is chosen.
const CHOICES: &[&str] = &[
    STANDARD,
    SCOPE,
    CHECKS,
    "--accessibility-ignore",
    "--accessibility-recommendations",
    "--accessibility-interaction-pages",
];

/// The options of the section, for its "n changed" summary.
pub fn options() -> impl Iterator<Item = &'static str> {
    std::iter::once(AUDIT).chain(CHOICES.iter().copied())
}

struct Audit {
    name: &'static str,
    /// What it is for; the laws it covers are added to it.
    summary: &'static str,
    values: &'static [(&'static str, &'static str)],
}

const AUDITS: &[Audit] = &[
    Audit {
        name: "Full audit",
        summary: "WCAG 2.2 Level AA on pages and PDF documents. The newest standard includes the older ones.",
        values: &[],
    },
    Audit {
        name: "ADA and EU law",
        summary: "WCAG 2.1 Level AA on pages and PDF documents.",
        values: &[(STANDARD, "wcag21aa")],
    },
    Audit {
        name: "Section 508",
        summary: "WCAG 2.0 Level AA on pages and PDF documents.",
        values: &[(STANDARD, "wcag20aa")],
    },
    Audit {
        name: "PDF documents only",
        summary: "Finds every PDF the site links to and checks its tags, title, language, headings and picture descriptions. Faster, because it needs no browser.",
        values: &[(SCOPE, "documents")],
    },
];
const CUSTOM: &str = "Custom";

const SCOPES: &[(&str, &str)] = &[
    ("all", "Pages and PDF documents"),
    ("pages", "Pages only"),
    ("documents", "PDF documents only"),
];

/// The audit whose values are exactly those of the configuration.
fn matching(edit: &Editing<'_>) -> Option<&'static Audit> {
    AUDITS.iter().find(|audit| {
        CHOICES.iter().all(|option| {
            let wanted = audit.values.iter().find(|(name, _)| name == option);
            match wanted {
                Some((_, value)) => edit.text(option) == *value,
                None => !edit.config.is_changed(edit.schema, option),
            }
        })
    })
}

fn choose(edit: &mut Editing<'_>, audit: &Audit) {
    for option in CHOICES {
        edit.config.reset(edit.schema, option);
    }
    for (option, value) in audit.values {
        edit.set(option, Value::Text(value.to_string()));
    }
}

/// The body of the section. `custom` keeps the choices of *Custom* open while they still are those
/// of a ready-made audit.
pub fn show(ui: &mut Ui, edit: &mut Editing<'_>, custom: &mut bool) {
    rows(
        ui,
        edit,
        &[(AUDIT, "Check accessibility", "with a report on what to fix and how")],
    );
    if !edit.flag(AUDIT) {
        return;
    }
    let current = matching(edit).filter(|_| !*custom);
    widgets::field_row(ui, "Audit", "A ready-made audit, or every choice", false, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for audit in AUDITS {
                if radio_chip(ui, current.is_some_and(|c| c.name == audit.name), audit.name) {
                    choose(edit, audit);
                    *custom = false;
                }
            }
            if radio_chip(ui, current.is_none(), CUSTOM) {
                *custom = true;
            }
        });
        if let Some(audit) = current {
            ui.add(egui::Label::new(widgets::weak(ui, audit.summary)).wrap());
        }
        if current.is_some() {
            covered(ui, edit);
        }
    });
    ui.add_space(4.0);
    if current.is_none() {
        choices(ui, edit);
    }
}

/// The laws whose standard the selected one includes.
fn covered(ui: &mut Ui, edit: &Editing<'_>) {
    // A scan of a part covers no law; the report says the same (`Selection::is_complete`).
    let some = |option: &str| matches!(edit.value(option), Value::List(items) if !items.is_empty());
    if edit.text(SCOPE) != "all" || some(CHECKS) || some("--accessibility-ignore") {
        return;
    }
    let Some(standard) = Standard::parse(&edit.text(STANDARD)) else {
        return;
    };
    let laws: Vec<&str> = REGULATIONS
        .iter()
        .filter(|law| law.standard.criteria().all(|criterion| standard.includes(criterion)))
        .map(|law| law.name)
        .collect();
    if !laws.is_empty() {
        let text = format!("Covers: {}", laws.join(" · "));
        ui.add(egui::Label::new(widgets::weak(ui, text)).wrap());
    }
}

fn choices(ui: &mut Ui, edit: &mut Editing<'_>) {
    let standards: Vec<(&str, String)> = STANDARD_VALUES
        .iter()
        .filter_map(|value| Some((*value, Standard::parse(value)?.to_string())))
        .collect();
    let standards: Vec<(&str, &str)> = standards.iter().map(|(value, name)| (*value, name.as_str())).collect();
    dropdown(ui, edit, STANDARD, "Standard", &standards);
    let pages = edit.text(SCOPE) != "documents";
    dropdown(ui, edit, SCOPE, "What to check", SCOPES);
    if pages {
        groups(ui, edit);
    }
    rows(
        ui,
        edit,
        &[(
            "--accessibility-recommendations",
            "Recommendations too",
            "good practice beyond the standard",
        )],
    );
    if pages {
        rows(
            ui,
            edit,
            &[(
                "--accessibility-interaction-pages",
                "Keyboard and zoom checks",
                "pages at most, 0 = none",
            )],
        );
    }
    rows(ui, edit, &[("--accessibility-ignore", "Leave out these rules", "")]);
}

fn dropdown(ui: &mut Ui, edit: &mut Editing<'_>, option: &str, label: &str, values: &[(&str, &str)]) {
    let Some(spec) = edit.schema.get(option).cloned() else {
        return;
    };
    let tooltip = option_tooltip(&spec);
    let changed = edit.is_changed(&spec);
    widgets::field_row(ui, label, &tooltip, changed, |ui| {
        let current = edit.text(option);
        let shown = values
            .iter()
            .find(|(value, _)| *value == current)
            .map_or(current.as_str(), |(_, name)| name);
        let mut chosen = None;
        ComboBox::from_id_salt(option)
            .width(control_width(ui).min(260.0))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (value, name) in values {
                    if ui.selectable_label(current == *value, *name).clicked() {
                        chosen = Some(value.to_string());
                    }
                }
            })
            .response
            .accessible_name(label)
            .on_hover_text(&tooltip);
        if let Some(value) = chosen {
            edit.set(option, Value::Text(value));
        }
        if option == STANDARD {
            covered(ui, edit);
        }
    });
    ui.add_space(4.0);
}

/// The groups of page checks. No value means all of them, so that is what all chips on store.
fn groups(ui: &mut Ui, edit: &mut Editing<'_>) {
    let Some(spec) = edit.schema.get(CHECKS).cloned() else {
        return;
    };
    let changed = edit.is_changed(&spec);
    widgets::field_row(ui, "Checks of pages", &option_tooltip(&spec), changed, |ui| {
        let selected: Vec<String> = match edit.value(CHECKS) {
            Value::List(items) => items,
            _ => Vec::new(),
        };
        let is_on = |group: &str| selected.is_empty() || selected.iter().any(|s| s == group);
        let mut next: Option<Vec<String>> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for (group, label) in GROUPS {
                let mut on = is_on(group);
                if widgets::check_chip(ui, &mut on, label).clicked() {
                    // Ids of single rules, which only the command line or All options sets, stay.
                    let rules = selected.iter().filter(|s| GROUPS.iter().all(|(g, _)| g != s));
                    let groups = GROUPS
                        .iter()
                        .map(|(g, _)| *g)
                        .filter(|g| if g == group { on } else { is_on(g) });
                    next = Some(groups.map(str::to_string).chain(rules.cloned()).collect());
                }
            }
        });
        if let Some(next) = next {
            if GROUPS.iter().all(|(group, _)| next.iter().any(|s| s == group)) {
                edit.reset(&spec);
            } else if !next.is_empty() {
                edit.set(CHECKS, Value::List(next));
            }
        }
    });
    ui.add_space(4.0);
}

/// One option of a set that wraps to more lines; returns whether it was clicked.
fn radio_chip(ui: &mut Ui, selected: bool, label: &str) -> bool {
    let p = theme::palette(ui);
    let color = if selected { p.accent } else { p.text };
    let mut button = egui::Button::new(egui::RichText::new(label).color(color))
        .corner_radius(14)
        .min_size(egui::vec2(0.0, 26.0));
    if selected {
        button = button.fill(p.accent_soft).stroke(egui::Stroke::new(1.0, p.accent));
    }
    let response = ui.add(button).accessible_name(label);
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, label));
    response.clicked()
}

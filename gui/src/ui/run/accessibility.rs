//! The Accessibility tab: the result of `--accessibility-audit` in one sentence, the list of
//! issues with what to fix first at the top, and for the selected issue why it matters, how to fix
//! it and where it is, with *Check again* once it is repaired. The crawler's HTML report has the
//! pictures and everything else.

use std::collections::HashSet;

use eframe::egui::{self, Align, FontId, Frame, Layout, Margin, Panel, Role, Sense, Stroke, Ui, WidgetInfo};
use egui_material_icons::{MaterialIcon, icons};

use super::{PAGE_MARGIN, RunAction, RunView, loading, padded_scroll};
use crate::model::accessibility::{
    self, AccessibilityDoc, AccessibilityLoad, Fixed, Issue, Kind, Place, RECHECK_MAX, Rechecked,
};
use crate::theme;
use crate::ui::widgets::table::contains_ignore_case;
use crate::ui::widgets::{self, Tone, clipped, format};

const LIST_WIDTH: f32 = 340.0;
/// Height of the buttons above the list.
const HEAD_BUTTON: f32 = 32.0;
/// Places of an issue and pages of a place that are drawn; the report has all of them.
const PLACES: usize = 30;
const URLS: usize = 5;
const DOCUMENTS: usize = 100;
/// Before the id of an issue in the selection of an entry of *No longer found*.
const FIXED: &str = "fixed:";

/// UI state of the Accessibility tab.
#[derive(Debug, Default)]
pub struct AccessibilityUi {
    /// The id of the selected issue, or [`FIXED`] and the id of one that is gone.
    pub selected: Option<String>,
    /// Shows only this kind of issue.
    pub kind: Option<Kind>,
    pub text: String,
}

impl AccessibilityUi {
    fn shows_fixed(&self, places: &[&Fixed]) -> bool {
        let needle = self.text.trim().to_lowercase();
        self.kind.is_none_or(|kind| places[0].kind == kind)
            && (needle.is_empty() || contains_ignore_case(&places[0].title, &needle))
    }

    fn matches(&self, issue: &Issue) -> bool {
        let needle = self.text.trim().to_lowercase();
        self.kind.is_none_or(|kind| issue.kind == kind)
            && (needle.is_empty()
                || contains_ignore_case(&issue.title, &needle)
                || contains_ignore_case(&issue.why, &needle)
                || issue.criteria.iter().any(|c| c.number.starts_with(&needle)))
    }
}

pub fn show(ui: &mut Ui, view: &RunView<'_>, state: &mut AccessibilityUi, focus: bool, actions: &mut Vec<RunAction>) {
    let doc = match view.accessibility {
        _ if view.live => {
            widgets::empty_state(
                ui,
                icons::ICON_ACCESSIBILITY_NEW,
                "The accessibility report is made when the crawl finishes",
                "Each page is checked while it is crawled. What was found is then put together here.",
                None,
            );
            return;
        }
        _ if view.result_loading => return loading(ui, "Reading the accessibility report…"),
        AccessibilityLoad::Loaded(doc) => doc,
        AccessibilityLoad::Failed(error) => {
            widgets::empty_state(ui, icons::ICON_BROKEN_IMAGE, "The report cannot be shown", error, None);
            return;
        }
        AccessibilityLoad::None => {
            widgets::empty_state(
                ui,
                icons::ICON_ACCESSIBILITY_NEW,
                "No accessibility report for this run",
                "The run ended before the report was written. The Console tab may say why.",
                None,
            );
            return;
        }
    };
    let p = theme::palette(ui);
    Panel::top("run-accessibility-head")
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(p.bg).inner_margin(Margin {
            left: PAGE_MARGIN,
            right: PAGE_MARGIN,
            top: 12,
            bottom: 4,
        }))
        .show(ui, |ui| head(ui, view, doc, state, focus, actions));

    let shown: Vec<usize> = (0..doc.issues.len())
        .filter(|i| state.matches(&doc.issues[*i]))
        .collect();
    let fixed: Vec<(&str, Vec<&Fixed>)> = doc
        .fixed()
        .into_iter()
        .filter(|(_, places)| state.shows_fixed(places))
        .collect();
    if doc.issues.is_empty() && fixed.is_empty() {
        widgets::empty_state(
            ui,
            icons::ICON_CHECKLIST,
            "Nothing was found automatically",
            "Automatic checks find only part of all barriers. The report lists what to check by hand.",
            None,
        );
        return;
    }
    if shown.is_empty() && fixed.is_empty() {
        if widgets::empty_state(
            ui,
            icons::ICON_FILTER_ALT_OFF,
            "No issue matches the filter",
            "Change the filter, or clear it to see every issue.",
            Some("Clear filter"),
        ) {
            state.kind = None;
            state.text.clear();
        }
        return;
    }
    let wanted = state.selected.as_deref().unwrap_or_default();
    let fixed_id = wanted.strip_prefix(FIXED).unwrap_or(wanted);
    let selected = shown
        .iter()
        .find(|i| doc.issues[**i].id == wanted)
        .map(|i| Shown::Issue(*i))
        // An issue that was checked again and is gone is among the fixed ones.
        .or_else(|| fixed.iter().position(|(id, _)| *id == fixed_id).map(Shown::Fixed))
        .or_else(|| shown.first().map(|i| Shown::Issue(*i)))
        .unwrap_or(Shown::Fixed(0));
    Panel::left("run-accessibility-list")
        .exact_size(LIST_WIDTH + f32::from(PAGE_MARGIN))
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(p.bg).inner_margin(Margin {
            left: PAGE_MARGIN,
            right: 0,
            top: 8,
            bottom: 16,
        }))
        .show(ui, |ui| {
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(theme::CARD_RADIUS)
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    egui::ScrollArea::vertical()
                        .id_salt("run-accessibility-list-scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let mut kind = None;
                            for index in &shown {
                                let issue = &doc.issues[*index];
                                if kind != Some(issue.kind) {
                                    kind = Some(issue.kind);
                                    ui.add_space(4.0);
                                    ui.label(theme::semibold(issue.kind.label()).size(12.5).color(p.text_weak));
                                }
                                let mut note = format!("{} · {}", impact_label(&issue.impact), issue.extent);
                                if issue.new {
                                    note.push_str(" · new");
                                } else if issue.new_places > 0 {
                                    note.push_str(" · partly new");
                                }
                                let dot = impact_tone(&issue.impact);
                                if list_item(ui, &issue.title, &note, dot, selected == Shown::Issue(*index)).clicked() {
                                    state.selected = Some(issue.id.clone());
                                }
                            }
                            if !fixed.is_empty() {
                                ui.add_space(4.0);
                                ui.label(theme::semibold("No longer found").size(12.5).color(p.text_weak));
                            }
                            for (index, (id, places)) in fixed.iter().enumerate() {
                                let note = format!("Fixed in {}", format::plural(places.len() as u64, "place"));
                                let selected = selected == Shown::Fixed(index);
                                if list_item(ui, &places[0].title, &note, Tone::Success, selected).clicked() {
                                    state.selected = Some(format!("{FIXED}{id}"));
                                }
                            }
                        });
                });
        });
    egui::CentralPanel::default()
        .frame(Frame::new().fill(p.bg))
        .show(ui, |ui| {
            padded_scroll(ui, &format!("run-accessibility-{selected:?}"), |ui| match selected {
                Shown::Issue(index) => detail(ui, view, doc, index, actions),
                Shown::Fixed(index) => fixed_detail(ui, &fixed[index].1),
            });
        });
}

/// What the list has selected: an index into the issues or into the fixed ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Issue(usize),
    Fixed(usize),
}

/// The result, the files and the filter.
fn head(
    ui: &mut Ui,
    view: &RunView<'_>,
    doc: &AccessibilityDoc,
    state: &mut AccessibilityUi,
    focus: bool,
    actions: &mut Vec<RunAction>,
) {
    let p = theme::palette(ui);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(path) = accessibility::artifact_path(view.state, accessibility::KIND_CSV)
                && ui
                    .add(head_button(icons::ICON_TABLE_VIEW, "Open as table"))
                    .accessible_name("Open as table")
                    .on_hover_text("One row for each issue, place and page (CSV)")
                    .clicked()
            {
                actions.push(RunAction::OpenPath(path));
            }
            if let Some(path) = accessibility::artifact_path(view.state, accessibility::KIND_HTML)
                && widgets::primary_button(ui, true, Some(icons::ICON_OPEN_IN_NEW), "Open full report", HEAD_BUTTON)
                    .on_hover_text("With pictures, examples, all pages and the checks by hand")
                    .clicked()
            {
                actions.push(RunAction::OpenPath(path));
            }
            if doc.count(Kind::Problem) > 0 || doc.unchecked(None).next().is_some() {
                check_again(ui, view, doc, None, actions);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.set_width(ui.available_width());
                // The score of a few pages says nothing about the site.
                let title = match doc.score {
                    _ if view.rechecked.is_some() => format!("Checked again  ·  {}", doc.standard),
                    Some(score) => format!("{}  ·  score {score:.1} of 10", doc.standard),
                    None => doc.standard.clone(),
                };
                ui.label(theme::section_title(&title).color(p.text));
                if let Some(recheck) = &view.rechecked {
                    let (tone, text) = recheck_result(doc, recheck);
                    ui.horizontal(|ui| {
                        ui.label(tone.icon().rich_text().size(18.0).color(tone.color(p)));
                        ui.add(egui::Label::new(theme::semibold(&text).color(p.text)).wrap());
                    });
                }
                ui.add(egui::Label::new(egui::RichText::new(&doc.summary.verdict).color(p.text)).wrap());
                if let Some(changes) = doc.comparison.as_ref().filter(|_| view.rechecked.is_none()) {
                    let was = changes
                        .previous_score
                        .map_or(String::new(), |score| format!(" (score {score:.1})"));
                    let mut text = format!("Since {}{was}: {}", changes.previous_date, changes.text);
                    if let Some(difference) = &changes.difference {
                        text.push_str(&format!(" {difference}"));
                    }
                    ui.add(egui::Label::new(widgets::weak(ui, text)).wrap());
                }
            });
        });
    });
    ui.add_space(theme::GRID);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        ui.label(icons::ICON_SEARCH.rich_text().size(18.0).color(p.text_weak));
        let response = ui
            .add(
                egui::TextEdit::singleline(&mut state.text)
                    .hint_text("Filter issues   (Ctrl+F)")
                    .desired_width(240.0)
                    .margin(egui::vec2(8.0, 5.0)),
            )
            .accessible_name("Filter issues");
        if focus {
            response.request_focus();
        }
        ui.add_space(6.0);
        for kind in Kind::ALL {
            let count = doc.count(kind);
            if count == 0 {
                continue;
            }
            let mut on = state.kind == Some(kind);
            if widgets::filter_chip(ui, &mut on, kind.label(), Some(count as u64), kind_tone(kind).color(p)).clicked() {
                state.kind = on.then_some(kind);
            }
        }
    });
}

/// Whether the repairs worked, in a sentence. Pages and documents that were not checked again, or could
/// not be, say nothing.
fn recheck_result(doc: &AccessibilityDoc, recheck: &Rechecked) -> (Tone, String) {
    // What was asked for: one issue, or all problems.
    let single = recheck.issue.as_deref();
    let asked = |id: &str, kind: Kind| single.map_or(kind == Kind::Problem, |issue| issue == id);
    let checked = doc.coverage.pages_checked + doc.coverage.documents_checked;
    if checked == 0 && !doc.issues.iter().any(|issue| asked(&issue.id, issue.kind)) {
        let text = "Nothing could be checked: the addresses did not answer as before.".to_string();
        return (Tone::Warning, text);
    }
    // Several addresses may redirect to one page.
    let missing = recheck
        .requested
        .saturating_sub(doc.coverage.asked_checked.unwrap_or(checked));
    let mut text = Vec::new();
    let mut tone = Tone::Warning;
    let Some(changes) = &doc.comparison else {
        text.push(format!(
            "What is fixed is not known, because the earlier report could not be read. {} found.",
            is_are(doc.count(Kind::Problem), "problem")
        ));
        text.extend(not_checked(missing, recheck.requested));
        return (tone, text.join(" "));
    };

    let repaired: HashSet<&str> = changes
        .fixed
        .iter()
        .filter(|fixed| asked(&fixed.id, fixed.kind))
        .map(|fixed| fixed.id.as_str())
        .collect();
    // Among all problems, one that is new was not asked for.
    let is_new = |issue: &Issue| issue.kind == Kind::Problem && issue.new;
    let there: Vec<&Issue> = doc
        .issues
        .iter()
        .filter(|issue| asked(&issue.id, issue.kind) && (single.is_some() || !is_new(issue)))
        .collect();
    let (partly, still): (Vec<&Issue>, Vec<&Issue>) =
        there.iter().partition(|issue| repaired.contains(issue.id.as_str()));
    let gone = repaired.len() - partly.len();
    let others = || {
        doc.issues
            .iter()
            .filter(|issue| !there.iter().any(|t| t.id == issue.id))
    };
    let new = others()
        .filter(|issue| issue.kind == Kind::Problem && issue.new_places > 0)
        .count();
    // The rule is not certain any more, for example for text that now is on a picture.
    let by_hand = others()
        .filter(|issue| issue.kind == Kind::Review && issue.new_places > 0 && repaired.contains(issue.rule.as_str()))
        .count();
    let left = {
        let mut addresses = HashSet::new();
        let mut unlisted = 0;
        for unchecked in doc.unchecked(single) {
            let listed = unchecked.pages.len() + unchecked.documents.len();
            unlisted = unlisted.max(unchecked.count.saturating_sub(listed));
            addresses.extend(unchecked.pages.iter().chain(&unchecked.documents));
        }
        (addresses.len() + unlisted).saturating_sub(missing)
    };

    let problems = still.iter().all(|issue| issue.kind == Kind::Problem);
    let noun = if problems { "problem" } else { "item" };
    let still_there = format!("{} still there", is_are(still.len(), noun));
    if repaired.is_empty() && still.is_empty() {
        tone = Tone::Neutral;
        text.push("What was there before was not found.".to_string());
    } else if repaired.is_empty() && problems {
        text.push(format!("Nothing is fixed yet: {still_there}."));
    } else if repaired.is_empty() {
        tone = Tone::Neutral;
        text.push(format!("Nothing has changed: {still_there}."));
    } else if there.is_empty() && (missing, left, new, by_hand) == (0, 0, 0, 0) {
        let what = if single.is_some() {
            "problem was"
        } else {
            "problems were"
        };
        return (Tone::Success, format!("Fixed: the {what} not found any more."));
    } else {
        tone = Tone::Accent;
        let mut parts = Vec::new();
        if gone > 0 {
            parts.push(format!("{gone} fixed"));
        }
        match partly.as_slice() {
            [] => {}
            [one] if one.new => parts.push(format!(
                "1 gone where it was, but found at another place ({})",
                one.extent
            )),
            [one] => parts.push(format!("1 fixed in part (still on {})", one.extent)),
            more => parts.push(format!("{} fixed in part", more.len())),
        }
        if !still.is_empty() {
            parts.push(still_there);
        }
        text.push(format!("{}.", parts.join(", ")));
    }
    if new > 0 {
        text.push(format!("{} new.", is_are(new, "problem")));
    }
    if by_hand > 0 {
        text.push(format!("{} now to be checked by hand.", is_are(by_hand, "item")));
    }
    text.extend(not_checked(missing, recheck.requested));
    if left > 0 {
        let verb = if left == 1 { "was" } else { "were" };
        text.push(format!(
            "{left} more of the affected pages and documents {verb} not checked again."
        ));
        if recheck.requested >= RECHECK_MAX {
            text.push(format!(
                "One check takes at most {RECHECK_MAX}: use Check all again for the next ones."
            ));
        }
    }
    if missing + left + new + by_hand > 0 {
        tone = Tone::Warning;
    }
    (tone, text.join(" "))
}

fn not_checked(missing: usize, requested: usize) -> Option<String> {
    (missing > 0).then(|| format!("{missing} of {requested} addresses could not be checked."))
}

fn is_are(count: usize, noun: &str) -> String {
    let verb = if count == 1 { "is" } else { "are" };
    format!("{} {verb}", format::plural(count as u64, noun))
}

fn head_button(icon: MaterialIcon, label: &str) -> egui::Button<'_> {
    egui::Button::new(widgets::with_icon(icon, label)).min_size(egui::vec2(0.0, HEAD_BUTTON))
}

/// *Check again* for an issue, or for all problems.
fn check_again(
    ui: &mut Ui,
    view: &RunView<'_>,
    doc: &AccessibilityDoc,
    issue: Option<&Issue>,
    actions: &mut Vec<RunAction>,
) {
    let label = if issue.is_some() {
        "Check again"
    } else {
        "Check all again"
    };
    let button = match issue {
        Some(_) => egui::Button::new(widgets::with_icon(icons::ICON_REFRESH, label)),
        None => head_button(icons::ICON_REFRESH, label),
    };
    let response = ui
        .add_enabled(view.retry.blocker.is_none(), button)
        .accessible_name(label);
    let response = match view.retry.blocker {
        Some(blocker) => response.on_disabled_hover_text(blocker),
        // Going through all pages takes a moment on a large site.
        None => response.on_hover_ui(|ui| {
            ui.set_max_width(ui.spacing().tooltip_width);
            ui.label(check_again_tip(doc, issue));
        }),
    };
    if response.clicked() {
        actions.push(RunAction::CheckAccessibilityAgain(issue.map(|issue| issue.id.clone())));
    }
}

fn check_again_tip(doc: &AccessibilityDoc, issue: Option<&Issue>) -> String {
    let recheck = doc.recheck(issue.map(|issue| issue.id.as_str()));
    let what = match (recheck.pages, recheck.documents) {
        (false, true) => "document",
        (true, true) => "page and document",
        _ => "page",
    };
    let count = match recheck.total {
        1 => format!("the {what}"),
        n if what == "page and document" => format!("the {n} pages and documents"),
        n => format!("the {n} {what}s"),
    };
    let mut tip = match issue {
        Some(_) => format!("After a repair: checks only {count} with this issue and shows whether it is gone"),
        None => format!("After repairs: checks only {count} with problems and shows which are gone"),
    };
    if recheck.total > RECHECK_MAX {
        tip.push_str(&format!(".\n\nChecks {RECHECK_MAX} of them"));
        if recheck.pages && recheck.every_place {
            tip.push_str(", with each place of the page template at least once");
        }
    }
    tip
}

/// The places of an issue that was not found any more.
fn fixed_detail(ui: &mut Ui, places: &[&Fixed]) {
    let p = theme::palette(ui);
    let Some(first) = places.first() else { return };
    ui.add(egui::Label::new(theme::section_title(&first.title).size(20.0).color(p.text)).wrap());
    ui.add_space(6.0);
    widgets::chip(ui, "No longer found", Tone::Success);
    ui.add_space(theme::GRID * 1.5);
    widgets::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        for place in places.iter().take(PLACES) {
            widgets::selectable_mono(ui, &place.place);
            if !place.document {
                let pages = format::plural(place.pages as u64, "page");
                let checked = if place.pages_checked < place.pages {
                    format!("Checked again on {} of {pages}", place.pages_checked)
                } else {
                    format!("Was on {pages}")
                };
                ui.label(widgets::weak(ui, checked));
            }
            ui.add_space(6.0);
        }
        if places.len() > PLACES {
            ui.label(widgets::weak(ui, format!("and {} more", places.len() - PLACES)));
        }
    });
}

fn kind_tone(kind: Kind) -> Tone {
    match kind {
        Kind::Problem => Tone::Danger,
        Kind::Review => Tone::Warning,
        Kind::Recommendation => Tone::Info,
    }
}

fn impact_tone(impact: &str) -> Tone {
    match impact {
        "critical" => Tone::Danger,
        "serious" => Tone::Warning,
        _ => Tone::Neutral,
    }
}

fn impact_label(impact: &str) -> String {
    let mut chars = impact.chars();
    chars.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(chars).collect::<String>()
    })
}

fn list_item(ui: &mut Ui, title: &str, note: &str, dot: Tone, selected: bool) -> egui::Response {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let color = if selected { p.accent } else { p.text };
    let font = if selected {
        theme::semibold_font(13.5)
    } else {
        FontId::proportional(13.5)
    };
    let name = format!("{title}, {}", note.replace(" · ", ", "));
    let title = clipped(ui, title, font, color, width - 16.0, 2);
    let note = clipped(ui, note, FontId::proportional(12.0), p.text_weak, width - 30.0, 1);
    let height = title.size().y + note.size().y + 14.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &name));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, theme::RADIUS, p.accent_soft);
        } else if response.hovered() {
            painter.rect_filled(rect, theme::RADIUS, p.surface_alt);
        }
        let top = rect.left_top() + egui::vec2(8.0, 6.0);
        let below = top + egui::vec2(0.0, title.size().y + 2.0);
        painter.galley(top, title, color);
        let middle = below + egui::vec2(4.0, note.size().y / 2.0);
        painter.circle_filled(middle, 4.0, dot.color(p));
        painter.galley(below + egui::vec2(14.0, 0.0), note, p.text_weak);
    }
    response
}

/// Wrapped text with `` `code` `` spans.
fn prose(ui: &mut Ui, text: &str) {
    let p = theme::palette(ui);
    let mut job = widgets::described(text, "", 14.0, p);
    for section in &mut job.sections {
        if section.format.color == p.text_weak {
            section.format.color = p.text;
        }
    }
    ui.add(egui::Label::new(job).wrap());
}

fn detail(ui: &mut Ui, view: &RunView<'_>, doc: &AccessibilityDoc, index: usize, actions: &mut Vec<RunAction>) {
    let Some(issue) = doc.issues.get(index) else {
        return;
    };
    let p = theme::palette(ui);
    ui.add(egui::Label::new(theme::section_title(&issue.title).size(20.0).color(p.text)).wrap());
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        widgets::chip(ui, impact_label(&issue.impact), impact_tone(&issue.impact));
        for criterion in &issue.criteria {
            let text = format!("WCAG {} {} ({})", criterion.number, criterion.name, criterion.level);
            let link = widgets::link_button(ui, &text).on_hover_text("What it asks for, explained by the W3C");
            if link.clicked() {
                actions.push(RunAction::OpenUrl(criterion.url.clone()));
            }
        }
        if issue.site_wide {
            widgets::chip(ui, "In a part that most pages share", Tone::Accent)
                .on_hover_text("Such as the header or a style: usually repaired in one place");
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        check_again(ui, view, doc, Some(issue), actions);
        if widgets::button(ui, Some(icons::ICON_CONTENT_COPY), "Copy for a ticket")
            .on_hover_text("What is wrong, how to fix it and where, as text")
            .clicked()
        {
            actions.push(RunAction::Copy {
                text: doc.ticket(index),
                what: "the issue".to_string(),
            });
        }
    });
    ui.add_space(theme::GRID * 1.5);
    widgets::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(theme::semibold("Why it matters").color(p.text));
        prose(ui, &issue.why);
        if !issue.affects.is_empty() {
            ui.label(widgets::weak(ui, format!("Affects: {}", issue.affects.join(", "))));
        }
        ui.add_space(theme::GRID);
        ui.label(theme::semibold("How to fix it").color(p.text));
        for (n, step) in issue.fix.iter().enumerate() {
            ui.horizontal_top(|ui| {
                ui.label(egui::RichText::new(format!("{}.", n + 1)).color(p.text_weak));
                ui.vertical(|ui| prose(ui, step));
            });
        }
        ui.label(widgets::weak(
            ui,
            format!("{} · {} effort", issue.fix_by.join(" or "), issue.effort),
        ));
        ui.add_space(theme::GRID);
        ui.label(theme::semibold("How to check it").color(p.text));
        prose(ui, &issue.check);
    });

    if !issue.places.is_empty() {
        ui.add_space(theme::GRID * 2.0);
        ui.label(theme::section_title("Where it is").color(p.text));
        ui.add_space(theme::GRID);
        for (n, place) in issue.places.iter().take(PLACES).enumerate() {
            ui.push_id(n, |ui| place_card(ui, doc, issue, place, actions));
            ui.add_space(theme::GRID);
        }
        let hidden = issue.places.len().saturating_sub(PLACES) + issue.places_omitted;
        if hidden > 0 {
            ui.label(widgets::weak(
                ui,
                format!("{} in the full report.", format::plural(hidden as u64, "more place")),
            ));
        }
    }
    if !issue.documents.is_empty() {
        ui.add_space(theme::GRID * 2.0);
        ui.label(theme::section_title("Documents").color(p.text));
        ui.add_space(theme::GRID);
        widgets::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for (url, found) in doc.documents_of(index).take(DOCUMENTS) {
                url_link(ui, url, actions);
                ui.label(widgets::weak(ui, found));
            }
            let hidden = issue.documents.len().saturating_sub(DOCUMENTS);
            if hidden > 0 {
                let more = format::plural(hidden as u64, "more document");
                ui.label(widgets::weak(ui, format!("{more} in the full report.")));
            }
        });
    }
}

fn place_card(ui: &mut Ui, doc: &AccessibilityDoc, issue: &Issue, place: &Place, actions: &mut Vec<RunAction>) {
    let p = theme::palette(ui);
    widgets::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let region = match place.region.as_str() {
                "" => String::new(),
                "frame" => "Embedded frame · ".to_string(),
                region => format!("{} · ", impact_label(region)),
            };
            ui.label(theme::semibold(format!("{region}{}", place.extent)).color(p.text));
            if place.new {
                widgets::chip(ui, "New", Tone::Accent);
            } else if place.new_elements > 0 {
                let elements = format::plural(place.new_elements as u64, "element");
                widgets::chip(ui, format!("{elements} new"), Tone::Accent);
            }
            let label = place.label();
            let mut fixed = doc.comparison.iter().flat_map(|comparison| &comparison.fixed);
            if let Some(fixed) = fixed.find(|fixed| fixed.id == issue.id && fixed.place == label)
                && fixed.elements_fixed < fixed.elements
            {
                let elements = format::plural(fixed.elements as u64, "element");
                widgets::chip(
                    ui,
                    format!("{} of {elements} fixed", fixed.elements_fixed),
                    Tone::Success,
                );
            }
        });
        if let Some(contrast) = &place.contrast {
            prose(ui, &contrast.advice());
        }
        if let Some(example) = &place.example {
            if place.contrast.is_none() {
                for message in &example.all {
                    prose(ui, message);
                }
                if let [one] = example.any.as_slice() {
                    prose(ui, one);
                } else if !example.any.is_empty() {
                    ui.label(widgets::weak(ui, "One of these is enough to fix it:"));
                    for message in &example.any {
                        prose(ui, &format!("• {message}"));
                    }
                }
            }
            Frame::new()
                .fill(p.surface_alt)
                .corner_radius(theme::RADIUS)
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    widgets::selectable_mono(ui, &example.html);
                });
        }
        for url in doc.urls(place).take(URLS) {
            url_link(ui, url, actions);
        }
        if place.pages.len() > URLS {
            ui.horizontal(|ui| {
                ui.label(widgets::weak(
                    ui,
                    format!("and {}", format::plural((place.pages.len() - URLS) as u64, "more page")),
                ));
                if widgets::link_button(ui, "Copy all addresses").clicked() {
                    actions.push(RunAction::Copy {
                        text: doc.urls(place).collect::<Vec<_>>().join("\n"),
                        what: format::plural(place.pages.len() as u64, "address"),
                    });
                }
            });
        }
    });
}

fn url_link(ui: &mut Ui, url: &str, actions: &mut Vec<RunAction>) {
    if widgets::link_button(ui, url)
        .on_hover_text("Open in the browser")
        .clicked()
    {
        actions.push(RunAction::OpenUrl(url.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::accessibility::{Comparison, Unchecked};

    /// The headline after `requested` addresses were checked again: `issues` are in the new report,
    /// each with its kind and whether it is new, `fixed` are gone, at least in part.
    fn headline(
        (requested, checked, unchecked): (usize, usize, usize),
        asked: Option<&str>,
        fixed: &[(&str, Kind)],
        issues: &[(&str, Kind, bool)],
    ) -> (Tone, String) {
        let mut doc = AccessibilityDoc {
            partial: true,
            ..Default::default()
        };
        doc.coverage.pages_checked = checked;
        for (id, kind, new) in issues {
            doc.issues.push(Issue {
                id: id.to_string(),
                rule: id.trim_end_matches("-review").to_string(),
                kind: *kind,
                new: *new,
                new_places: usize::from(*new),
                extent: "1 of 3 pages".to_string(),
                ..Default::default()
            });
        }
        let gone = |(id, kind): &(&str, Kind)| Fixed {
            id: id.to_string(),
            kind: *kind,
            ..Default::default()
        };
        doc.comparison = Some(Comparison {
            fixed: fixed.iter().map(gone).collect(),
            unchecked: vec![Unchecked {
                id: "a".to_string(),
                kind: Kind::Problem,
                count: unchecked,
                ..Default::default()
            }],
            ..Default::default()
        });
        let recheck = Rechecked {
            requested,
            issue: asked.map(str::to_string),
        };
        recheck_result(&doc, &recheck)
    }

    #[test]
    fn a_recheck_is_not_green_without_the_frames_and_is_behind_a_redirect() {
        use siteone_crawler::accessibility::compare::Previous;
        use siteone_crawler::accessibility::doc::{AccessibilityDoc as Report, Input};
        use siteone_crawler::accessibility::page_audit::{Outcome, PageAudit, PageComponent, PageFinding};
        use siteone_crawler::accessibility::selection::Selection;

        let url = |path: &str| format!("https://example.com/{path}");
        let report = |pages: Vec<(String, PageAudit)>, previous: Option<Previous>| {
            serde_json::to_string(&Report::build(Input {
                site: url(""),
                host: "example.com".to_string(),
                generated_at: "2026-12-30 10:00".to_string(),
                crawler_version: "1".to_string(),
                selection: Selection::default(),
                pages,
                documents: Vec::new(),
                notes: Vec::new(),
                partial: previous.is_some(),
                previous,
            }))
            .expect("report")
        };
        let broken = || PageAudit {
            findings: vec![PageFinding {
                rule: "image-alt".to_string(),
                outcome: Outcome::Violation,
                impact: None,
                elements: 1,
                omitted: 0,
                components: vec![PageComponent {
                    path: "iframe >>> img".to_string(),
                    region: "frame".to_string(),
                    count: 1,
                    ..Default::default()
                }],
            }],
            ..Default::default()
        };
        let file = tempfile::NamedTempFile::new().expect("file");
        std::fs::write(
            file.path(),
            report(vec![(url("a"), broken()), (url("b"), broken())], None),
        )
        .expect("written");
        let recheck = |pages: Vec<(String, PageAudit)>| {
            let previous = Previous::read(file.path()).expect("earlier report");
            let doc = serde_json::from_str(&report(pages, Some(previous))).expect("read");
            let asked = Rechecked {
                requested: 2,
                issue: Some("image-alt".to_string()),
            };
            recheck_result(&doc, &asked)
        };
        let audit = |frames_skipped: usize, asked: &[&str]| PageAudit {
            frames_skipped,
            asked_as: asked.iter().map(|path| url(path)).collect(),
            ..Default::default()
        };
        let (tone, text) = recheck(vec![(url("a"), audit(0, &["a"])), (url("b"), audit(1, &["b"]))]);
        assert_eq!(tone, Tone::Warning, "{text}");
        assert!(text.contains("1 more of the affected"), "{text}");
        let (tone, text) = recheck(vec![(url("a"), audit(0, &["a"])), (url("b"), audit(0, &["b"]))]);
        assert_eq!(tone, Tone::Success, "{text}");
        // Both addresses lead to one page.
        let (tone, text) = recheck(vec![(url("new"), audit(0, &["a", "b"]))]);
        assert_eq!(tone, Tone::Success, "{text}");
    }

    #[test]
    fn a_recheck_says_fixed_only_when_everything_was_checked_and_compared() {
        use Kind::{Problem, Recommendation, Review};
        const ALL: (usize, usize, usize) = (3, 3, 0);
        let nothing: &[(&str, Kind)] = &[];
        let a: &[(&str, Kind)] = &[("a", Problem)];
        let still: &[(&str, Kind, bool)] = &[("b", Problem, false)];
        let done = (
            Tone::Success,
            "Fixed: the problems were not found any more.".to_string(),
        );
        assert_eq!(headline(ALL, None, a, &[]), done);
        // What nobody asked for does not change the answer.
        assert_eq!(headline(ALL, None, a, &[("c", Review, false)]), done);
        let one = (Tone::Success, "Fixed: the problem was not found any more.".to_string());
        assert_eq!(headline(ALL, Some("a"), a, still), one);

        let could_not = "Nothing could be checked: the addresses did not answer as before.";
        let not_all = "1 fixed. 20 more of the affected pages and documents were not checked again. \
                       One check takes at most 100: use Check all again for the next ones.";
        type Case<'a> = (
            (usize, usize, usize),
            Option<&'a str>,
            &'a [(&'a str, Kind)],
            &'a [(&'a str, Kind, bool)],
            &'a str,
        );
        let cases: &[Case] = &[
            (
                (3, 1, 2),
                None,
                a,
                &[],
                "1 fixed. 2 of 3 addresses could not be checked.",
            ),
            ((3, 0, 3), None, nothing, &[], could_not),
            (ALL, None, a, still, "1 fixed, 1 problem is still there."),
            (
                ALL,
                None,
                nothing,
                still,
                "Nothing is fixed yet: 1 problem is still there.",
            ),
            (
                ALL,
                None,
                a,
                &[("a", Problem, false)],
                "1 fixed in part (still on 1 of 3 pages).",
            ),
            (ALL, None, a, &[("b", Problem, true)], "1 fixed. 1 problem is new."),
            ((100, 100, 20), None, a, &[], not_all),
            // Something else is gone, but not what was asked for.
            (
                ALL,
                Some("c-review"),
                &[("d", Recommendation)],
                &[("c-review", Review, false)],
                "Nothing has changed: 1 item is still there.",
            ),
            // The heading has another level now, and it is still a wrong one.
            (
                ALL,
                Some("d"),
                &[("d", Recommendation)],
                &[("d", Recommendation, true)],
                "1 gone where it was, but found at another place (1 of 3 pages).",
            ),
            (
                ALL,
                None,
                a,
                &[("a-review", Review, true)],
                "1 fixed. 1 item is now to be checked by hand.",
            ),
            (
                ALL,
                Some("a-review"),
                &[("a-review", Review)],
                &[("a", Problem, true)],
                "1 fixed. 1 problem is new.",
            ),
            // The file still cannot be opened, so nothing in it was checked.
            (
                (1, 0, 0),
                Some("pdf-unreadable"),
                nothing,
                &[("pdf-unreadable", Review, false)],
                "Nothing has changed: 1 item is still there. 1 of 1 addresses could not be checked.",
            ),
        ];
        for (count, asked, fixed, issues, expected) in cases {
            let (tone, text) = headline(*count, *asked, fixed, issues);
            assert_eq!(text, *expected);
            assert_ne!(tone, Tone::Success);
        }
    }

    #[test]
    fn without_the_earlier_report_a_recheck_says_so() {
        let mut doc = AccessibilityDoc::default();
        doc.coverage.pages_checked = 1;
        let recheck = Rechecked {
            requested: 1,
            issue: None,
        };
        let (tone, text) = recheck_result(&doc, &recheck);
        assert_eq!(
            (tone, text.as_str()),
            (
                Tone::Warning,
                "What is fixed is not known, because the earlier report could not be read. 0 problems are found."
            )
        );
    }
}

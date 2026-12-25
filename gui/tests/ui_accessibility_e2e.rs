//! End to end with the real crawler: an audit of PDF documents only (which needs no browser) finds
//! a document without a title; the document is repaired, *Check again* checks only that document
//! and shows the problem as no longer found; the next full audit is compared with the full one.

mod core_support;
mod ui_common;

use std::time::{Duration, Instant};

use core_support::{crawler_binary, serve};
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use siteone_crawler_gui::app::{App, Page};
use siteone_crawler_gui::model::accessibility::{AccessibilityDoc, recheck_file};
use siteone_crawler_gui::model::run_state::RunOutcome;
use ui_common::{Env, LARGE, harness, settle, shows_text};

/// A small tagged PDF file, with a title or without.
fn pdf(title: Option<&str>) -> Vec<u8> {
    let info = title.map_or(String::new(), |title| format!("/Title ({title})"));
    let page = "BT /F1 12 Tf 72 720 Td /P <</MCID 0>> BDC (Hello world) Tj EMC ET";
    let objects = [
        "<</Type /Catalog /Pages 2 0 R /Lang (en) /MarkInfo <</Marked true>> /StructTreeRoot 6 0 R \
         /ViewerPreferences <</DisplayDocTitle true>>>>"
            .to_string(),
        "<</Type /Pages /Kids [3 0 R] /Count 1>>".to_string(),
        "<</Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /StructParents 0 \
         /Resources <</Font <</F1 5 0 R>>>>>>"
            .to_string(),
        format!("<</Length {}>>\nstream\n{page}\nendstream", page.len()),
        "<</Type /Font /Subtype /Type1 /BaseFont /Helvetica>>".to_string(),
        "<</Type /StructTreeRoot /K 7 0 R>>".to_string(),
        "<</Type /StructElem /S /P /P 6 0 R /Pg 3 0 R /K 0>>".to_string(),
        format!("<<{info}>>"),
    ];
    let mut file = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(file.len());
        file.extend(format!("{} 0 obj\n{object}\nendobj\n", index + 1).bytes());
    }
    let start = file.len();
    file.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        file.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    let size = objects.len() + 1;
    file.extend(format!("trailer\n<</Size {size} /Root 1 0 R /Info 8 0 R>>\nstartxref\n{start}\n%%EOF\n").bytes());
    file
}

fn click(harness: &mut Harness<'_, App>, role: Role, label: &str) {
    harness.get_by_role_and_label(role, label).click();
    settle(harness);
}

/// Runs frames until the crawl has ended and its report is read.
fn wait_for_the_report(harness: &mut Harness<'_, App>) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while harness.state().has_active_run() || harness.state().pending_tasks() > 0 {
        assert!(Instant::now() < deadline, "the crawl did not end");
        harness.step();
        std::thread::sleep(Duration::from_millis(30));
    }
    settle(harness);
    let run = harness.state().current_run.as_ref().expect("a run");
    let console = run.state.console.plain_text();
    assert_eq!(run.state.outcome(), RunOutcome::Finished, "{console}");
    assert!(run.accessibility.doc().is_some(), "{console}");
}

fn doc<'a>(harness: &'a Harness<'_, App>) -> &'a AccessibilityDoc {
    let run = harness.state().current_run.as_ref().expect("a run");
    run.accessibility.doc().expect("the report")
}

fn start(harness: &mut Harness<'_, App>) {
    harness.state_mut().page = Page::Setup;
    settle(harness);
    harness.get_by_role_and_label(Role::Button, "Start crawl").click();
    harness.run_steps(2);
    wait_for_the_report(harness);
}

#[test]
fn a_repaired_document_is_checked_again_and_shown_as_fixed() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let site = tmp.path().join("site");
    std::fs::create_dir_all(&site).expect("site");
    let write = |name: &str, content: &[u8]| std::fs::write(site.join(name), content).expect("written");
    write(
        "index.html",
        b"<!DOCTYPE html><html lang=\"en\"><head><title>Home</title></head><body><h1>Home</h1>\
          <a href=\"/plan.pdf\">Plan</a> <a href=\"/price-list.pdf\">Prices</a></body></html>",
    );
    write("plan.pdf", &pdf(None));
    write("price-list.pdf", &pdf(Some("Price list")));
    let server = serve(&site, &tmp.path().join("server"));

    let env = Env::new();
    let mut app = env.app_with(Some(crawler_binary().to_path_buf()), Vec::new());
    app.session.config.url = server.url();
    let mut harness = harness(app, LARGE, egui::Theme::Light);
    settle(&mut harness);
    harness.state_mut().page = Page::Setup;
    settle(&mut harness);
    click(&mut harness, Role::CheckBox, "Check accessibility");
    click(&mut harness, Role::RadioButton, "PDF documents only");
    start(&mut harness);

    let first = doc(&harness);
    assert_eq!((first.documents.len(), first.coverage.pages), (2, 0));
    let title = first
        .issues
        .iter()
        .position(|i| i.id == "pdf-title-missing")
        .expect("the missing title");
    let affected: Vec<&str> = first.documents_of(title).map(|(url, _)| url).collect();
    assert_eq!(affected, [format!("{}plan.pdf", server.url())]);
    let name = first.issues[title].title.clone();

    write("plan.pdf", &pdf(Some("Building plan")));
    click(&mut harness, Role::Tab, "Accessibility");
    harness
        .get_by(|node| node.role() == Role::Button && node.label().is_some_and(|label| label.starts_with(&name)))
        .click();
    settle(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Check again").click();
    harness.run_steps(2);
    wait_for_the_report(&mut harness);

    let again = doc(&harness);
    assert_eq!(again.documents.len(), 1, "only the repaired document");
    assert!(again.issues.iter().all(|issue| issue.id != "pdf-title-missing"));
    assert_eq!(again.fixed().len(), 1);
    assert!(shows_text(&harness, "No longer found"));
    assert!(shows_text(&harness, "Checked again"));
    let run = harness.state().current_run.as_ref().expect("a run");
    let list = recheck_file(Some("pdf-title-missing"));
    assert!(run.plan.run_dir.join(list).is_file());
    // Setup still has the audit of the whole site.
    let config = &harness.state().session.config;
    assert_eq!(config.url, server.url());
    assert!(!config.values.contains_key("--url-list"));

    // The next audit of the site is compared with the last one of the site, not of one document.
    start(&mut harness);
    let next = doc(&harness);
    assert_eq!(next.documents.len(), 2);
    assert_eq!(next.fixed().len(), 1, "fixed since the first audit");
}

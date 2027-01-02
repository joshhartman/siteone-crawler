//! Snapshots of the Setup and Settings pages at 1280×820 and 1000×640, light and dark
//! (GUI-SPEC §8). See `ui_common` for why they are written and checked rather than compared.

mod ui_common;

use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use siteone_crawler_gui::app::Page;
use siteone_crawler_gui::model::config::Value;
use siteone_crawler_gui::model::presets;
use ui_common::{Env, LARGE, SMALL, harness, settle, snapshot};

const SIZES: [(&str, egui::Vec2); 2] = [("1280x820", LARGE), ("1000x640", SMALL)];
const THEMES: [(&str, egui::Theme); 2] = [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)];

/// Renders `prepare`d apps in every size and theme as `<name>-<size>-<theme>.png`.
fn each_variant(
    name: &str,
    prepare: impl Fn(&Env) -> siteone_crawler_gui::app::App,
    after: impl Fn(&mut egui_kittest::Harness<'_, siteone_crawler_gui::app::App>),
) {
    for (size_name, size) in SIZES {
        for (theme_name, theme) in THEMES {
            let env = Env::new();
            let mut harness = harness(prepare(&env), size, theme);
            settle(&mut harness);
            after(&mut harness);
            settle(&mut harness);
            snapshot(&mut harness, &format!("{name}-{size_name}-{theme_name}"));
        }
    }
}

fn configured(env: &Env) -> siteone_crawler_gui::app::App {
    let mut app = env.app();
    app.session.config.url = "https://crawler.siteone.io/".to_string();
    let schema = app.schema.clone();
    for (name, value) in [
        ("--workers", Value::Text("5".to_string())),
        ("--max-depth", Value::Text("3".to_string())),
        ("--include-regex", Value::List(vec!["/docs/".to_string()])),
        ("--disable-images", Value::Bool(true)),
    ] {
        app.session.config.set(&schema, name, value).expect("set");
    }
    app
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_simple_view() {
    each_variant("setup-simple", configured, |_| {});
}

/// Setup with the Accessibility Audit preset applied.
fn accessibility_preset(env: &Env) -> siteone_crawler_gui::app::App {
    let mut app = env.app();
    app.session.config.url = "https://crawler.siteone.io/".to_string();
    let preset = app.presets.iter().find(|p| p.name == "Accessibility Audit").cloned();
    let schema = app.schema.clone();
    presets::apply(&mut app.session.config, &preset.expect("the preset"), &schema);
    app
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_accessibility() {
    each_variant("setup-accessibility", accessibility_preset, |_| {});
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_accessibility_documents() {
    each_variant("setup-accessibility-documents", accessibility_preset, |harness| {
        harness
            .get_by_role_and_label(Role::RadioButton, "PDF documents only")
            .click();
    });
}

/// The whole section in one picture: it is longer than the usual window.
#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_accessibility_whole_section() {
    for (name, audit) in [("full", "Full audit"), ("custom", "Custom")] {
        let env = Env::new();
        let size = egui::vec2(1280.0, 1180.0);
        let mut harness = harness(accessibility_preset(&env), size, egui::Theme::Light);
        settle(&mut harness);
        harness.get_by_role_and_label(Role::RadioButton, audit).click();
        settle(&mut harness);
        if name == "custom" {
            let media = "Images, video and sound";
            harness.get_by_role_and_label(Role::CheckBox, media).click();
            settle(&mut harness);
        }
        snapshot(&mut harness, &format!("setup-accessibility-section-{name}"));
    }
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_empty_first_run() {
    each_variant("setup-first-run", |env| env.app(), |_| {});
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_without_crawler() {
    each_variant("setup-no-crawler", |env| env.app_with(None, Vec::new()), |_| {});
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_all_options_view() {
    each_variant("setup-all-options", configured, |harness| {
        harness.get_by_role_and_label(Role::RadioButton, "All options").click();
    });
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_search() {
    each_variant(
        "setup-search",
        |env| {
            let mut app = configured(env);
            app.setup.search = "timeout".to_string();
            app
        },
        |_| {},
    );
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_ai_panel() {
    each_variant(
        "setup-ai",
        |env| {
            let mut app = configured(env);
            app.session.config.ai_enabled = true;
            let schema = app.schema.clone();
            app.session
                .config
                .set(
                    &schema,
                    "--ai-endpoint",
                    Value::Text("http://localhost:8000/v1".to_string()),
                )
                .expect("set");
            app.session
                .config
                .set(&schema, "--ai-model", Value::Text("qwen3-32b".to_string()))
                .expect("set");
            app.secrets.set("--ai-api-key", "sk-test-key");
            app
        },
        |harness| {
            harness
                .get_by_role_and_label(Role::Button, "Load models")
                .scroll_to_me();
        },
    );
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_command_preview_open_with_a_start_error() {
    each_variant(
        "setup-preview-error",
        |env| {
            let mut app = configured(env);
            app.setup.preview_open = true;
            app.setup.start_error = Some("Invalid value 'abc' for option --workers. Expected an integer.".to_string());
            app
        },
        |_| {},
    );
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn settings_page() {
    each_variant(
        "settings",
        |env| {
            let mut app = env.app();
            app.page = Page::Settings;
            app
        },
        |_| {},
    );
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn a_confirmation_dialog() {
    each_variant("dialog-reset", configured, |harness| {
        harness.get_by_role_and_label(Role::Button, "Reset all").click();
    });
}

/// An app without changes (the paste dialog opens without asking first).
fn unmodified(env: &Env) -> siteone_crawler_gui::app::App {
    let mut app = env.app();
    app.session.config.url = "https://example.com/".to_string();
    app
}

/// The paste dialog with a command typed into it.
fn paste_dialog(text: &'static str) -> impl Fn(&mut egui_kittest::Harness<'_, siteone_crawler_gui::app::App>) {
    move |harness| {
        harness
            .get_by_role_and_label(Role::Button, "More profile actions")
            .click();
        harness.run();
        harness.get_by_label("Paste command line…").click();
        harness.run();
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Command line")
            .focus();
        harness.run();
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Command line")
            .type_text(text);
    }
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn the_paste_dialog_with_a_detected_shell() {
    each_variant(
        "dialog-paste-detected",
        unmodified,
        paste_dialog(
            "siteone-crawler --url=https://example.com/ --offline-export-dir=C:\\Exports\\site '--user-agent=Sam''s bot'",
        ),
    );
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn the_paste_dialog_asking_for_the_shell() {
    each_variant(
        "dialog-paste-ambiguous",
        unmodified,
        paste_dialog("siteone-crawler --url=https://example.com/ --user-agent=a\\ b --workers=3"),
    );
}

#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_all_sections_open() {
    each_variant(
        "setup-sections",
        |env| {
            let mut app = configured(env);
            let schema = app.schema.clone();
            app.session
                .config
                .set(&schema, "--offline-export-dir", Value::Text("offline".to_string()))
                .expect("set");
            app.secrets.set("--http-auth", "user:secret");
            app
        },
        |harness| {
            for section in ["Content", "Access", "Browser rendering"] {
                harness
                    .get_by_role_and_label(Role::DisclosureTriangle, section)
                    .scroll_to_me();
                harness.run();
                harness.get_by_role_and_label(Role::DisclosureTriangle, section).click();
                harness.run();
            }
            harness
                .get_by_role_and_label(Role::DisclosureTriangle, "Exports")
                .scroll_to_me();
        },
    );
}

/// The switches of the app itself under Setup → Scope.
#[test]
#[ignore = "writes pictures for people to look at"]
fn setup_scope_switches() {
    for (name, switch) in [
        ("external-links", "Check external links"),
        ("action-links", "Skip cart and action links"),
        ("link-details", "Record every referring page"),
    ] {
        let env = Env::new();
        let mut app = env.app();
        app.session.config.check_external_links = true;
        let mut harness = harness(app, LARGE, egui::Theme::Light);
        settle(&mut harness);
        harness.get_by_role_and_label(Role::CheckBox, switch).scroll_to_me();
        settle(&mut harness);
        snapshot(&mut harness, &format!("setup-{name}-1280x820-light"));
    }
}

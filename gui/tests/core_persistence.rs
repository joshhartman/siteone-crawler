//! The autosave of the working configuration and its passwords (GUI-SPEC §5.6): writes run in
//! order, so an older value never replaces a newer one — also not after the exit flush — and a
//! value counts as saved only when it was written; a failed write is written again.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use siteone_crawler_gui::app::{AUTOSAVE_DELAY, App, AppDeps, CrawlerProbe, NoDialogs};
use siteone_crawler_gui::model::config::{CrawlConfig, Value};
use siteone_crawler_gui::model::paths::AppPaths;
use siteone_crawler_gui::model::profiles::{self, Profile, Session};
use siteone_crawler_gui::model::schema::OptionSchema;
use siteone_crawler_gui::model::secrets::{MemoryStore, SecretError, SecretStore};
use siteone_crawler_gui::model::settings::Settings;
use siteone_crawler_gui::ui::widgets::Tone;

const ACCOUNT: &str = "session/--http-auth";

/// A credential store whose `set` can fail a number of times, or block on one value until
/// released.
#[derive(Default)]
struct TestStore {
    memory: MemoryStore,
    failures: AtomicUsize,
    block_value: Option<&'static str>,
    gate: Arc<Gate>,
}

/// `entered`: a write of the blocked value is waiting; `open`: it may go on.
#[derive(Default)]
struct Gate {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}

impl Gate {
    fn wait_entered(&self) -> bool {
        let state = self.state.lock().expect("gate");
        let (state, _) = self
            .changed
            .wait_timeout_while(state, Duration::from_secs(5), |(entered, _)| !*entered)
            .expect("gate");
        state.0
    }

    fn open(&self) {
        self.state.lock().expect("gate").1 = true;
        self.changed.notify_all();
    }
}

impl SecretStore for TestStore {
    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        self.memory.get(account)
    }

    fn set(&self, account: &str, value: &str) -> Result<(), SecretError> {
        if self
            .failures
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1))
            .is_ok()
        {
            return Err(SecretError("the store is locked (test)".to_string()));
        }
        if self.block_value == Some(value) {
            let mut state = self.gate.state.lock().expect("gate");
            state.0 = true;
            self.gate.changed.notify_all();
            while !state.1 {
                state = self.gate.changed.wait(state).expect("gate");
            }
        }
        self.memory.set(account, value)
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        self.memory.delete(account)
    }
}

fn app_with(dir: &std::path::Path, store: TestStore) -> App {
    let paths = AppPaths::at(dir);
    paths.ensure().expect("data folder");
    let mut app = App::new(AppDeps {
        paths,
        schema: OptionSchema::load(),
        settings: Settings::default(),
        notices: Vec::new(),
        secret_store: Box::new(store),
        dialogs: Box::new(NoDialogs),
        crawler_probe: CrawlerProbe::Fixed {
            path: None,
            version: None,
        },
    });
    app.fetch_link_texts = false;
    app
}

fn frame(app: &mut App, ctx: &egui::Context) {
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.show(ui));
    output.textures_delta.clear();
}

/// Draws frames until the autosave has started the write of the current values.
fn autosave(app: &mut App, ctx: &egui::Context) {
    frame(app, ctx);
    std::thread::sleep(AUTOSAVE_DELAY + Duration::from_millis(50));
    frame(app, ctx);
}

fn stored(app: &App) -> Option<String> {
    app.secret_store.get(ACCOUNT).expect("get")
}

/// Changes the working configuration (the URL is not part of the saved session).
fn set_workers(app: &mut App, workers: &str) {
    let value = Value::Text(workers.to_string());
    app.session.config.values.insert("--workers".to_string(), value);
}

/// `--workers` of the stored session.
fn stored_workers(app: &App) -> Option<Value> {
    let schema = OptionSchema::load();
    let (loaded, _) = Session::load(&app.paths, &schema);
    loaded.value.config.values.get("--workers").cloned()
}

fn has_toast(app: &App, tone: Tone, needle: &str) -> bool {
    app.toasts
        .items()
        .iter()
        .any(|toast| toast.tone == tone && toast.text.contains(needle))
}

#[test]
fn a_failed_autosave_stays_unsaved_shows_and_is_written_by_the_exit_flush() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = TestStore {
        failures: AtomicUsize::new(1),
        ..TestStore::default()
    };
    let mut app = app_with(dir.path(), store);
    let ctx = egui::Context::default();
    set_workers(&mut app, "6");
    app.secrets.set("--http-auth", "new-password");
    autosave(&mut app, &ctx);
    assert!(app.wait_for_background(Duration::from_secs(5)));

    // The file part was written, the password not: the failure is shown, nothing counts as saved.
    assert_eq!(stored(&app), None);
    assert_eq!(stored_workers(&app), Some(Value::Text("6".to_string())));
    assert!(
        has_toast(&app, Tone::Danger, "Passwords could not be saved"),
        "{:?}",
        app.toasts.items()
    );
    // No retry storm: further frames before the back-off write nothing.
    for _ in 0..5 {
        frame(&mut app, &ctx);
    }
    assert_eq!(app.pending_tasks(), 0);

    // On exit the unchanged value is written again, both parts.
    app.flush();
    assert_eq!(stored(&app).as_deref(), Some("new-password"));
    assert!(
        has_toast(&app, Tone::Success, "saved again"),
        "{:?}",
        app.toasts.items()
    );
}

#[test]
fn a_failed_settings_write_is_retried_by_the_exit_flush() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_with(dir.path(), TestStore::default());
    let ctx = egui::Context::default();
    // A folder where the file goes: every write fails until it is gone.
    let file = app.paths.settings_file();
    std::fs::create_dir_all(file.join("blocker")).expect("blocking folder");
    app.settings.ui_scale = 1.25;
    autosave(&mut app, &ctx);
    assert!(app.wait_for_background(Duration::from_secs(5)));
    assert!(
        has_toast(&app, Tone::Danger, "The settings could not be saved"),
        "{:?}",
        app.toasts.items()
    );

    std::fs::remove_dir_all(&file).expect("unblocked");
    app.flush();
    let saved = Settings::load(&app.paths).value;
    assert_eq!(saved.ui_scale, 1.25);
}

#[test]
fn a_newer_autosave_waits_for_an_older_one_and_ends_up_stored() {
    let dir = tempfile::tempdir().expect("temp dir");
    let gate = Arc::new(Gate::default());
    let store = TestStore {
        block_value: Some("old-password"),
        gate: Arc::clone(&gate),
        ..TestStore::default()
    };
    let mut app = app_with(dir.path(), store);
    let ctx = egui::Context::default();
    set_workers(&mut app, "4");
    app.secrets.set("--http-auth", "old-password");
    autosave(&mut app, &ctx);
    assert!(gate.wait_entered(), "the first write did not start");

    set_workers(&mut app, "6");
    app.secrets.set("--http-auth", "new-password");
    autosave(&mut app, &ctx);
    // The newer write cannot run ahead of the older one that holds the order.
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(stored(&app), None, "the newer write ran ahead");

    gate.open();
    assert!(app.wait_for_background(Duration::from_secs(5)));
    // Without any flush: the newest value is stored, file and password alike.
    assert_eq!(stored(&app).as_deref(), Some("new-password"));
    assert_eq!(stored_workers(&app), Some(Value::Text("6".to_string())));
    app.flush();
    assert_eq!(stored(&app).as_deref(), Some("new-password"));
}

#[test]
fn the_exit_flush_waits_for_a_running_write_and_nothing_older_runs_after_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let gate = Arc::new(Gate::default());
    let store = TestStore {
        block_value: Some("old-password"),
        gate: Arc::clone(&gate),
        ..TestStore::default()
    };
    let mut app = app_with(dir.path(), store);
    let ctx = egui::Context::default();
    app.secrets.set("--http-auth", "old-password");
    autosave(&mut app, &ctx);
    assert!(gate.wait_entered(), "the first write did not start");
    // A second write is queued behind it …
    app.secrets.set("--http-auth", "middle-password");
    autosave(&mut app, &ctx);
    // … and the newest value is not autosaved yet when the window closes.
    app.secrets.set("--http-auth", "final-password");
    frame(&mut app, &ctx);

    let opened = Arc::new(AtomicBool::new(false));
    let opener = {
        let (gate, opened) = (Arc::clone(&gate), Arc::clone(&opened));
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            opened.store(true, Ordering::SeqCst);
            gate.open();
        })
    };
    let started = Instant::now();
    app.flush();
    assert!(
        opened.load(Ordering::SeqCst),
        "flush returned after {:?} while a write was running",
        started.elapsed()
    );
    opener.join().expect("opener");
    assert_eq!(stored(&app).as_deref(), Some("final-password"));
    // The queued write and the ends of the older ones change nothing.
    assert!(app.wait_for_background(Duration::from_secs(5)));
    for _ in 0..3 {
        frame(&mut app, &ctx);
    }
    assert_eq!(stored(&app).as_deref(), Some("final-password"));
}

// ---------------------------------------------------------------------------------------------
// Request credentials after a restart: only for the site they were entered for
// ---------------------------------------------------------------------------------------------

const SHOP: &str = "https://shop.example/";

/// Setup with the credentials of site `site`, typed for `url`, with the profile *Shop* (whose own
/// credentials are those of `shop`) selected or without a profile.
fn working_on(dir: &std::path::Path, url: &str, profile: bool) -> App {
    let schema = OptionSchema::load();
    let mut config = CrawlConfig::new(SHOP);
    config
        .set(&schema, "--header", Value::List(vec!["X-Key: shop".to_string()]))
        .expect("header");
    let shop = Profile {
        name: "Shop".to_string(),
        config: config.clone(),
    };
    let slug = profiles::save(&AppPaths::at(dir).profiles_dir(), &shop, &schema).expect("profile");
    let store = TestStore::default();
    store.set("shop/--http-auth", "user:shop").expect("set");
    let mut app = app_with(dir, store);
    app.session.profile = profile.then_some(slug);
    app.session.config = config;
    app.session.config.url = url.to_string();
    app.session
        .config
        .set(&schema, "--header", Value::List(vec!["X-Key: site".to_string()]))
        .expect("header");
    app.secrets.set("--http-auth", "user:site");
    app.secrets.set("--ai-api-key", "ai-key");
    app
}

/// Closes the app and starts it again with the same files and credential store.
fn restart(app: App) -> App {
    let store = TestStore::default();
    for account in ["session/--http-auth", "session/--ai-api-key", "shop/--http-auth"] {
        if let Some(value) = app.secret_store.get(account).expect("get") {
            store.set(account, &value).expect("set");
        }
    }
    let dir = app.paths.session_file().parent().expect("folder").to_path_buf();
    assert_eq!(AppPaths::at(&dir).session_file(), app.paths.session_file());
    drop(app);
    app_with(&dir, store)
}

/// The request credentials in the arguments a crawl would be started with.
fn sent(app: &App) -> Vec<String> {
    let argv = app.session.config.to_argv(&app.schema, &app.secrets);
    argv.into_iter()
        .filter(|arg| arg.starts_with("--http-auth") || arg.starts_with("--header"))
        .map(|arg| arg.rsplit([':', ' ']).next().unwrap_or_default().to_string())
        .collect()
}

#[test]
fn credentials_of_another_site_are_not_restored_for_the_profiles_site() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = working_on(dir.path(), "https://other.example/", true);
    assert_eq!(sent(&app), ["site", "site"]);
    app.flush();
    let mut app = restart(app);
    assert_eq!(app.session.config.url, SHOP);
    assert_eq!(sent(&app), ["shop", "shop"]);
    assert!(!app.session.config.values.is_empty() && app.secrets.get("--ai-api-key") == Some("ai-key"));
    assert!(has_toast(&app, Tone::Warning, "were not restored"));
    // Said once: the form is saved with what it shows now.
    app.flush();
    let app = restart(app);
    assert_eq!(sent(&app), ["shop", "shop"]);
    assert!(!has_toast(&app, Tone::Warning, "were not restored"));
}

#[test]
fn credentials_are_restored_for_the_site_they_were_entered_for() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = working_on(dir.path(), "https://shop.example/another/page", true);
    app.flush();
    let app = restart(app);
    assert_eq!(app.session.config.url, SHOP);
    assert_eq!(sent(&app), ["site", "site"]);
    assert!(!has_toast(&app, Tone::Warning, "were not restored"));
}

#[test]
fn without_a_profile_no_credentials_wait_for_the_next_url() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = working_on(dir.path(), "https://other.example/", false);
    app.flush();
    let mut app = restart(app);
    app.session.config.url = "https://third.example/".to_string();
    assert_eq!(sent(&app), Vec::<String>::new());
    assert_eq!(app.secrets.get("--ai-api-key"), Some("ai-key"), "not for a site");
    assert!(has_toast(&app, Tone::Warning, "were not restored"));

    // A list is restored, but it may start at another site by then.
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = working_on(dir.path(), "", false);
    let list = Value::Text("pages.txt".to_string());
    app.session.config.values.insert("--url-list".to_string(), list.clone());
    app.flush();
    let app = restart(app);
    assert_eq!(app.session.config.values.get("--url-list"), Some(&list));
    assert_eq!(sent(&app), Vec::<String>::new());
    assert!(has_toast(&app, Tone::Warning, "were not restored"));
}

#[test]
fn credentials_for_the_url_are_restored_also_with_a_list() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = working_on(dir.path(), SHOP, true);
    let list = Value::Text("pages.txt".to_string());
    app.session.config.values.insert("--url-list".to_string(), list);
    app.flush();
    assert_eq!(sent(&restart(app)), ["site", "site"]);
}

#[test]
fn a_session_file_without_the_site_of_its_credentials_restores_none() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = working_on(dir.path(), SHOP, true);
    app.flush();
    let file = app.paths.session_file();
    let text = std::fs::read_to_string(&file).expect("session");
    assert!(!text.contains("shop.example"), "the URL is never written");
    let mut session: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert!(
        session
            .as_object_mut()
            .expect("object")
            .remove("credentialsFor")
            .is_some()
    );
    std::fs::write(&file, session.to_string()).expect("written");
    let app = restart(app);
    assert_eq!(sent(&app), ["shop", "shop"]);
}

#[test]
fn a_half_written_session_restores_no_credentials() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = working_on(dir.path(), SHOP, true);
    app.flush();
    // The file is written for the new site, the credential store keeps the old password.
    app.session.config.url = "https://other.example/".to_string();
    app.secrets.set("--http-auth", "user:other");
    let failing = TestStore {
        failures: AtomicUsize::new(usize::MAX),
        ..TestStore::default()
    };
    failing.memory.set(ACCOUNT, "user:site").expect("set");
    app.secret_store = Arc::new(failing);
    app.flush();
    let schema = OptionSchema::load();
    let (loaded, _) = Session::load(&app.paths, &schema);
    assert_eq!(loaded.value.credentials_for, None);
}

#[test]
fn a_session_file_that_cannot_be_written_keeps_its_credentials() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = working_on(dir.path(), SHOP, true);
    app.flush();
    // The file still says that the stored credentials are for the shop: those of the new site must
    // not take their place. (A folder where the file goes makes the write fail.)
    let file = app.paths.session_file();
    let committed = std::fs::read(&file).expect("session");
    std::fs::remove_file(&file).expect("removed");
    std::fs::create_dir_all(file.join("blocker")).expect("blocking folder");
    app.session.config.url = "https://other.example/".to_string();
    app.secrets.set("--http-auth", "user:other");
    app.flush();
    assert_eq!(stored(&app).as_deref(), Some("user:site"));
    assert!(has_toast(
        &app,
        Tone::Danger,
        "The working configuration could not be saved"
    ));

    std::fs::remove_dir_all(&file).expect("unblocked");
    std::fs::write(&file, committed).expect("written");
    let app = restart(app);
    assert_eq!(app.session.config.url, SHOP);
    assert_eq!(sent(&app), ["site", "site"]);
}

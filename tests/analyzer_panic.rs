// A crash (panic) of an analyzer, on one URL or after the crawl, must not cost the run its exports, and must never look
// like a clean success. The crawls run in-process, because the crashing analyzers exist only here.

#[allow(dead_code)]
mod common;

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use common::{NO_CONFIG_FILE, RecordingServer, Route, TempDir};
use siteone_crawler::analysis::analyzer::Analyzer;
use siteone_crawler::analysis::manager::AnalysisManager;
use siteone_crawler::analysis::result::url_analysis_result::UrlAnalysisResult;
use siteone_crawler::engine::manager::Manager;
use siteone_crawler::extra_column::ExtraColumn;
use siteone_crawler::options::core_options::parse_argv;
use siteone_crawler::output::output::Output;
use siteone_crawler::result::status::Status;
use siteone_crawler::result::visited_url::VisitedUrl;

/// Where the test analyzer panics.
#[derive(Clone, Copy, PartialEq)]
enum PanicIn {
    Nowhere,
    /// In the per-URL analysis of `/boom.html`.
    UrlAnalysis,
    /// Outside of it, once a URL was analyzed and while the crawl holds the shared state.
    ResultColumn,
    /// In the analysis after the crawl.
    PostCrawl,
}

struct TestAnalyzer {
    name: &'static str,
    panic_in: PanicIn,
    /// The URLs it analyzed without a panic.
    analyzed: Arc<Mutex<Vec<String>>>,
    exec_times: HashMap<String, f64>,
    exec_counts: HashMap<String, usize>,
}

impl TestAnalyzer {
    fn boxed(name: &'static str, panic_in: PanicIn) -> (Box<dyn Analyzer>, Arc<Mutex<Vec<String>>>) {
        let analyzed = Arc::new(Mutex::new(Vec::new()));
        let analyzer = TestAnalyzer {
            name,
            panic_in,
            analyzed: analyzed.clone(),
            exec_times: HashMap::new(),
            exec_counts: HashMap::new(),
        };
        (Box::new(analyzer), analyzed)
    }
}

impl Analyzer for TestAnalyzer {
    fn analyze(&mut self, status: &Status, _output: &mut dyn Output) {
        if self.panic_in == PanicIn::PostCrawl {
            panic!("deliberate test panic");
        }
        status.add_ok_to_summary("test-analyzer-done", self.name);
    }

    fn analyze_visited_url(
        &mut self,
        visited_url: &VisitedUrl,
        _body: Option<&str>,
        _headers: Option<&HashMap<String, String>>,
    ) -> Option<UrlAnalysisResult> {
        if self.panic_in == PanicIn::UrlAnalysis && visited_url.url.ends_with("/boom.html") {
            panic!("deliberate test panic");
        }
        self.analyzed.lock().unwrap().push(visited_url.url.clone());
        None
    }

    fn show_analyzed_visited_url_result_as_column(&self) -> Option<ExtraColumn> {
        let crawling = self.analyzed.lock().is_ok_and(|urls| !urls.is_empty());
        if self.panic_in == PanicIn::ResultColumn && crawling {
            panic!("deliberate test panic");
        }
        None
    }

    fn should_be_activated(&self) -> bool {
        true
    }

    fn get_order(&self) -> i32 {
        0
    }

    fn get_name(&self) -> &str {
        self.name
    }

    fn get_exec_times(&self) -> &HashMap<String, f64> {
        &self.exec_times
    }

    fn get_exec_counts(&self) -> &HashMap<String, usize> {
        &self.exec_counts
    }
}

fn page(path: &'static str, body: &str) -> Route {
    Route {
        path,
        headers: vec![("Content-Type", "text/html; charset=utf-8".to_string())],
        body: format!("<!DOCTYPE html><html lang=\"en\"><head><title>{path}</title></head><body>{body}</body></html>")
            .into_bytes(),
    }
}

/// Crawls a site of three pages with the given analyzers and writes a clone, a sitemap, an HTML
/// report and a JSON file to `out`. Returns the exit code and the events of this run.
fn crawl(out: &Path, analyzers: Vec<Box<dyn Analyzer>>) -> (i32, Vec<serde_json::Value>) {
    // The event stream is one per process, so the runs take turns and each reads its own lines.
    static ONE_RUN: Mutex<()> = Mutex::new(());
    let _turn = ONE_RUN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let events_file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("analyzer-panic-events.ndjson");
    if !siteone_crawler::events::is_enabled() {
        siteone_crawler::events::init(&events_file).expect("event file");
    }
    let events_before = std::fs::read_to_string(&events_file).expect("events").lines().count();

    let server = RecordingServer::start(vec![
        page("/", "<a href=\"/boom.html\">Boom</a> <a href=\"/fine.html\">Fine</a>"),
        page("/boom.html", "Boom"),
        page("/fine.html", "Fine"),
    ]);
    let argv: Vec<String> = vec![
        "siteone-crawler".to_string(),
        NO_CONFIG_FILE.to_string(),
        format!("--url={}", server.url()),
        "--workers=1".to_string(),
        "--http-cache-dir=".to_string(),
        format!("--offline-export-dir={}", out.join("clone").display()),
        format!("--sitemap-xml-file={}", out.join("sitemap.xml").display()),
        format!("--output-html-report={}", out.join("report.html").display()),
        format!("--output-json-file={}", out.join("report.json").display()),
        "--output-text-file=".to_string(),
    ];
    let options = parse_argv(&argv).expect("options");
    let mut analysis_manager = AnalysisManager::new();
    for analyzer in analyzers {
        analysis_manager.register_analyzer(analyzer);
    }
    let mut manager = Manager::new(options, analysis_manager).expect("manager");
    let exit_code = tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(manager.run())
        .expect("the run ends in an orderly way");
    std::io::stdout().flush().ok();

    let events = std::fs::read_to_string(&events_file)
        .expect("events")
        .lines()
        .skip(events_before)
        .map(|line| serde_json::from_str(line).expect("one JSON object per line"))
        .collect();
    (exit_code, events)
}

/// The items of the JSON file's summary with this code.
fn summary_items(out: &Path, apl_code: &str) -> Vec<serde_json::Value> {
    let json = std::fs::read_to_string(out.join("report.json")).expect("JSON file");
    let json: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    let items = json["summary"]["items"].as_array().expect("summary items");
    items
        .iter()
        .filter(|item| item["aplCode"] == apl_code)
        .cloned()
        .collect()
}

fn run_finished(events: &[serde_json::Value]) -> &serde_json::Value {
    let last = events.last().expect("events");
    assert_eq!(last["type"], "runFinished");
    last
}

#[test]
fn a_panic_in_the_analysis_of_one_url_keeps_the_exports_and_is_reported() {
    let tmp = TempDir::new("analyzer-panic");
    let (crashing, crashing_analyzed) = TestAnalyzer::boxed("CrashingAnalyzer", PanicIn::UrlAnalysis);
    let (healthy, healthy_analyzed) = TestAnalyzer::boxed("HealthyAnalyzer", PanicIn::Nowhere);

    let (exit_code, events) = crawl(&tmp.path, vec![crashing, healthy]);

    // The exports and reports are there.
    let clone = tmp.path.join("clone");
    let cloned = |name: &str| clone.join(name).is_file();
    assert!(
        cloned("index.html") && cloned("boom.html") && cloned("fine.html"),
        "the website clone is complete"
    );
    let sitemap = std::fs::read_to_string(tmp.path.join("sitemap.xml")).expect("sitemap");
    assert!(sitemap.contains("/boom.html"), "{sitemap}");
    let html = std::fs::read_to_string(tmp.path.join("report.html")).expect("HTML report");
    assert!(html.contains("CrashingAnalyzer"), "the HTML report names the analyzer");

    // Only this analyzer lost only this URL.
    assert_eq!(crashing_analyzed.lock().unwrap().len(), 2);
    assert_eq!(healthy_analyzed.lock().unwrap().len(), 3);

    // The problem is reported once, with the analyzer and the URL.
    let items = summary_items(&tmp.path, "analyzer-crashed");
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["status"], "CRITICAL");
    let text = items[0]["text"].as_str().expect("text");
    for part in ["CrashingAnalyzer", "/boom.html", "deliberate test panic"] {
        assert!(text.contains(part), "{part} in: {text}");
    }

    let issues: Vec<&serde_json::Value> = events.iter().filter(|event| event["type"] == "issue").collect();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0]["kind"], "analysis");
    assert_eq!(issues[0]["detail"], text);
    assert_eq!((exit_code, &run_finished(&events)["outcome"]), (0, &"success".into()));
}

#[test]
fn a_panic_in_the_analysis_after_the_crawl_keeps_the_exports_and_is_reported() {
    let tmp = TempDir::new("post-crawl-panic");
    let (crashing, _) = TestAnalyzer::boxed("CrashingAnalyzer", PanicIn::PostCrawl);
    let (healthy, _) = TestAnalyzer::boxed("HealthyAnalyzer", PanicIn::Nowhere);

    let (exit_code, events) = crawl(&tmp.path, vec![crashing, healthy]);

    assert!(tmp.path.join("clone/fine.html").is_file(), "the website clone is there");
    assert!(tmp.path.join("sitemap.xml").is_file(), "the sitemap is there");
    let html = std::fs::read_to_string(tmp.path.join("report.html")).expect("HTML report");
    assert!(html.contains("CrashingAnalyzer"), "the HTML report names the analyzer");

    let done = summary_items(&tmp.path, "test-analyzer-done");
    assert_eq!(done.len(), 1, "the analyzers after it still run: {done:?}");
    let items = summary_items(&tmp.path, "analyzer-crashed");
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["status"], "CRITICAL");
    let text = items[0]["text"].as_str().expect("text");
    assert!(
        text.contains("CrashingAnalyzer") && text.contains("deliberate test panic"),
        "{text}"
    );

    let issues: Vec<&serde_json::Value> = events.iter().filter(|event| event["type"] == "issue").collect();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(
        (&issues[0]["kind"], &issues[0]["detail"]),
        (&"analysis".into(), &text.into())
    );
    assert_eq!((exit_code, &run_finished(&events)["outcome"]), (0, &"success".into()));
}

#[test]
fn a_run_that_lost_its_results_to_a_panic_fails() {
    let tmp = TempDir::new("lost-results");
    let (crashing, _) = TestAnalyzer::boxed("CrashingAnalyzer", PanicIn::ResultColumn);

    let (exit_code, events) = crawl(&tmp.path, vec![crashing]);

    assert!(!tmp.path.join("report.html").exists(), "nothing could be exported");
    assert_eq!(exit_code, 1);
    let finished = run_finished(&events);
    assert_eq!(finished["outcome"], "failed");
    assert_eq!(finished["exitCode"], 1);
    assert!(
        finished["error"]
            .as_str()
            .is_some_and(|error| error.contains("internal error")),
        "{finished}"
    );
}

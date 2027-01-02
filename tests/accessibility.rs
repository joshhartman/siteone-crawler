// Tests of the accessibility audit that need Chrome, Chromium or Edge on the machine:
//   cargo test --test accessibility -- --ignored
#![cfg(feature = "browser")]

// This test binary needs only a part of the shared helpers.
#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use siteone_crawler::accessibility::guide;

/// Rules whose examples need more than one page, or a sound file that loads.
const NOT_TESTABLE: &[&str] = &["page-title-duplicate", "no-autoplay-audio"];
/// Rules that ask for a person and therefore also fire on the repaired example.
const ALWAYS_REPORTED: &[&str] = &["embedded-video", "video-caption"];

/// Audit all pages under `root` that `urls` names and return the JSON report.
fn audit(root: &Path, urls: &[String], extra: &[&str]) -> Value {
    audit_on(&common::LocalServer::start(root), urls, extra)
}

/// The same with a server that runs already. An address with a host is used as it is.
fn audit_on(server: &common::LocalServer, urls: &[String], extra: &[&str]) -> Value {
    let out = tempfile::tempdir().unwrap();
    let list = out.path().join("urls.txt");
    let absolute = |u: &String| match u.starts_with("http") {
        true => u.clone(),
        false => format!("{}{u}", server.url()),
    };
    let urls: Vec<String> = urls.iter().map(absolute).collect();
    std::fs::write(&list, urls.join("\n")).unwrap();
    let output = Command::new(common::binary_path())
        .args([
            common::NO_CONFIG_FILE,
            "--accessibility-audit",
            "--http-cache-dir=",
            "--output-html-report=",
            "--output-json-file=",
            "--output-text-file=",
            "--max-reqs-per-sec=50",
            // The links of the examples lead nowhere.
            "--include-regex=/page\\.html$/",
        ])
        .arg(format!("--url-list={}", list.display()))
        .arg(format!("--accessibility-report-dir={}", out.path().display()))
        .args(extra)
        .output()
        .unwrap();
    let json = std::fs::read_dir(out.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|e| e == "json"))
        .unwrap_or_else(|| panic!("no report: {}", String::from_utf8_lossy(&output.stdout)));
    serde_json::from_str(&std::fs::read_to_string(json).unwrap()).unwrap()
}

fn page(example: &str) -> String {
    let start = example.trim_start().to_lowercase();
    if start.starts_with("<!doctype") || start.starts_with("<html") {
        return example.to_string();
    }
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><title>Example page</title></head><body>\
         <header><a href=\"/\">Example Shop</a></header><main><h1>Example</h1>\n{example}\n</main></body></html>"
    )
}

/// A scan of the documents needs no browser. Their result has a tab of its own in the main report,
/// beside the one about the pages, whose findings still count for the score.
#[test]
fn documents_have_their_own_tab_beside_the_findings_about_pages() {
    let site = tempfile::tempdir().unwrap();
    let home = "<img src=\"/x.png\"><a href=\"/plan.pdf\">Plan of the building</a>";
    std::fs::write(site.path().join("index.html"), page(home)).unwrap();
    std::fs::write(site.path().join("plan.pdf"), "%PDF-1.7 damaged").unwrap();
    let main_report = site.path().join("main.html");
    let html = format!("--output-html-report={}", main_report.display());
    let report = audit(
        site.path(),
        &[String::new(), "plan.pdf".to_string()],
        &["--accessibility-scope=documents", &html],
    );
    assert_eq!(report["issues"][0]["id"], "pdf-unreadable");
    assert_eq!(report["score"], Value::Null);
    let main = std::fs::read_to_string(main_report).unwrap();
    for id in ["radio_accessibility", "radio_accessibility_audit"] {
        assert_eq!(main.matches(&format!("id=\"{id}\"")).count(), 1, "{id}");
    }
    assert!(main.contains("Missing image alt attributes"));
}

/// What pages in the wild do: each of these once lost the page, or was reported wrongly.
#[test]
#[ignore = "needs a browser"]
fn unusual_pages_are_judged_right() {
    let site = tempfile::tempdir().unwrap();
    let letters = "a".repeat(98);
    let pages = [
        // The text is cut in the middle of the emoji, which takes two characters.
        (
            "emoji",
            format!("<p style=\"color:#999;background:#fff\">{letters}\u{1F389} and more text</p>"),
        ),
        // The text cursor shows the focus.
        (
            "caret",
            "<style>input{outline:none;border:1px solid #333}</style><label>Name <input type=\"text\"></label>".to_string(),
        ),
        (
            "app",
            "<div tabindex=\"-1\" id=\"app\"><div onclick=\"go()\" style=\"cursor:pointer\">Open the menu</div></div>".to_string(),
        ),
        // Fits into 320 pixels, unless the wider text spacing of an earlier check is still there.
        (
            "spacing",
            "<p style=\"white-space:nowrap;font:10px monospace\">123456789 123456789 123456789 123456789 1234567890</p>\
             <div style=\"overflow:hidden;width:200px;height:20px;font:16px/20px sans-serif\">Some text</div>"
                .to_string(),
        ),
        (
            "long-line",
            "<p style=\"white-space:nowrap;font:16px monospace\">123456789 123456789 123456789 123456789 123456789</p>".to_string(),
        ),
        (
            "hidden-first",
            "<ul><li><img id=\"hidden\" src=\"/x.png\" style=\"width:0;height:0\"></li>\
             <li><img id=\"shown\" src=\"/x.png\" style=\"width:200px;height:100px;display:block;background:#ccc\"></li></ul>"
                .to_string(),
        ),
        (
            "leaves",
            "<script>location.replace('http://localhost:' + location.port + '/emoji/page.html')</script>".to_string(),
        ),
        // The question blocks every script of the page until it is answered.
        (
            "asks",
            "<label>Name <input type=\"text\" onblur=\"if (!this.value) alert('Please fill in')\"></label><a href=\"/\">Home page</a>".to_string(),
        ),
        // In a grid only one cell has a tabindex of 0; the arrow keys lead to the others.
        (
            "grid",
            "<table role=\"grid\" aria-label=\"Days\"><tr><td tabindex=\"0\" style=\"cursor:pointer\">1</td>\
             <td tabindex=\"-1\" style=\"cursor:pointer\">2</td></tr></table>"
                .to_string(),
        ),
        (
            "frames",
            "<iframe title=\"Part\" srcdoc=\"Text\"></iframe>".repeat(13),
        ),
        (
            "nowhere",
            "<script>location.replace('http://127.0.0.1:9/')</script>".to_string(),
        ),
    ];
    for (name, content) in &pages {
        std::fs::create_dir_all(site.path().join(name)).unwrap();
        std::fs::write(site.path().join(name).join("page.html"), page(content)).unwrap();
    }
    let urls: Vec<String> = pages.iter().map(|(name, _)| format!("{name}/page.html")).collect();
    let report = audit(site.path(), &urls, &[]);
    let entry = |name: &str| {
        let pages = report["pages"].as_array().unwrap();
        let entry = pages
            .iter()
            .find(|p| p["url"].as_str().unwrap().contains(&format!("/{name}/")));
        entry.unwrap_or_else(|| panic!("{name} is not in the report")).clone()
    };
    let issues = |name: &str| -> Vec<Value> {
        let entry = entry(name);
        let issues = entry["issues"].as_array().unwrap().iter();
        issues
            .map(|i| report["issues"][i.as_u64().unwrap() as usize].clone())
            .collect()
    };
    let rules = |name: &str| -> Vec<String> {
        assert_eq!(entry(name)["error"], Value::Null, "{name}");
        let issues = issues(name);
        issues.iter().map(|i| i["rule"].as_str().unwrap().to_string()).collect()
    };
    let has = |name: &str, rule: &str| rules(name).iter().any(|r| r == rule);

    assert!(has("emoji", "color-contrast"));
    assert!(!has("caret", "focus-not-visible"));
    assert!(has("app", "mouse-only-control"));
    assert!(!has("spacing", "reflow"));
    assert!(has("long-line", "reflow"));
    let error = entry("leaves")["error"].as_str().unwrap_or_default().to_string();
    assert!(
        error.starts_with("the page leads to another site, localhost:"),
        "{error}"
    );
    let error = entry("nowhere")["error"].as_str().unwrap_or_default().to_string();
    assert_eq!(error, "the page leads to an address that could not be opened");
    assert!(!has("grid", "mouse-only-control"));
    let coverage = &report["coverage"];
    assert_eq!(
        (&coverage["framesSkipped"], &coverage["framesOverLimit"]),
        (&0.into(), &3.into())
    );
    assert_eq!(entry("asks")["interaction"], true);

    let images = issues("hidden-first")
        .into_iter()
        .find(|i| i["rule"] == "image-alt")
        .unwrap();
    let place = &images["places"][0];
    assert_eq!(place["example"]["selector"], "#shown");
    assert_eq!(place["shot"]["mark"][2], 200);
}

/// The browser has to ask the server that the crawler asks.
#[test]
#[ignore = "needs a browser"]
fn the_browser_follows_the_resolve_option() {
    let site = tempfile::tempdir().unwrap();
    std::fs::write(site.path().join("page.html"), page("<p>Text</p>")).unwrap();
    let server = common::LocalServer::start(site.path());
    let shop = server.url().replace("127.0.0.1", "shop.test");
    let port = shop.trim_end_matches('/').rsplit(':').next().unwrap().to_string();
    let resolve = format!("--resolve=shop.test:{port}:127.0.0.1");
    let report = audit_on(&server, &[format!("{shop}page.html")], &[&resolve]);
    assert_eq!(report["pages"][0]["error"], Value::Null);
    assert_eq!(report["coverage"]["pagesChecked"], 1);
}

/// With `--transform-url` the browser is sent to another host than the address in the report has.
#[test]
#[ignore = "needs a browser"]
fn a_page_fetched_from_another_host_is_the_page() {
    let site = tempfile::tempdir().unwrap();
    std::fs::write(site.path().join("page.html"), page("<p>Text</p>")).unwrap();
    let transform = "--transform-url=127.0.0.1 -> localhost";
    let report = audit(site.path(), &["page.html".to_string()], &[transform]);
    assert_eq!(report["pages"][0]["error"], Value::Null);
    assert_eq!(report["coverage"]["pagesChecked"], 1);
}

/// The guide shows wrong and repaired code for every rule. The wrong code must trigger the rule,
/// and the repaired code neither this rule nor any other problem.
#[test]
#[ignore = "needs a browser"]
fn every_example_of_the_guide_is_right_about_its_rule() {
    let site = tempfile::tempdir().unwrap();
    let mut urls = Vec::new();
    for g in guide::all().filter(|g| !g.wrong.is_empty() && !NOT_TESTABLE.contains(&g.rule)) {
        for (name, example) in [("wrong", &g.wrong), ("right", &g.right)] {
            // A directory of its own, so that every page gets the interaction checks.
            let directory = site.path().join(g.rule).join(name);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(directory.join("page.html"), page(example)).unwrap();
            urls.push(format!("{}/{name}/page.html", g.rule));
        }
    }
    urls.sort();

    // In parts: the interaction checks are limited per run.
    let mut found: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for part in urls.chunks(36) {
        let report = audit(site.path(), part, &["--workers=3"]);
        let pages = report["pages"].as_array().unwrap();
        assert_eq!(pages.len(), part.len());
        for page in pages {
            let url = page["url"].as_str().unwrap();
            assert_eq!(page["error"], Value::Null, "{url}");
            let key = url.split('/').skip(3).take(2).collect::<Vec<_>>().join("/");
            let issues = page["issues"].as_array().unwrap().iter().map(|i| {
                let issue = &report["issues"][i.as_u64().unwrap() as usize];
                (
                    issue["rule"].as_str().unwrap().to_string(),
                    issue["kind"].as_str().unwrap().to_string(),
                )
            });
            found.insert(key, issues.collect());
        }
    }

    let mut wrong = Vec::new();
    for (key, issues) in &found {
        let (rule, name) = key.split_once('/').unwrap();
        let fires = issues.iter().any(|(r, _)| r == rule);
        if name == "wrong" && !fires {
            wrong.push(format!("{key}: the rule does not fire, but {issues:?}"));
        } else if name == "right" && fires && !ALWAYS_REPORTED.contains(&rule) {
            wrong.push(format!("{key}: the rule still fires"));
        } else if name == "right" && issues.iter().any(|(_, kind)| kind == "problem") {
            wrong.push(format!("{key}: other problems: {issues:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        found.len(),
        wrong.join("\n")
    );
}

/// A PDF document with an empty page.
fn empty_pdf() -> Vec<u8> {
    let mut pdf = lopdf::Document::with_version("1.7");
    let pages = pdf.new_object_id();
    let first = pdf.add_object(lopdf::dictionary! { "Type" => "Page", "Parent" => pages });
    let kids = lopdf::dictionary! { "Type" => "Pages", "Kids" => vec![first.into()], "Count" => 1 };
    pdf.objects.insert(pages, kids.into());
    let catalog = pdf.add_object(lopdf::dictionary! { "Type" => "Catalog", "Pages" => pages });
    pdf.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes).unwrap();
    bytes
}

fn moved(path: &'static str, to: &str) -> common::Route {
    common::Route {
        path,
        headers: vec![("Status", "301 Moved".to_string()), ("Location", to.to_string())],
        body: Vec::new(),
    }
}

fn found(path: &'static str, kind: &str, body: Vec<u8>) -> common::Route {
    common::Route {
        path,
        headers: vec![("Content-Type", kind.to_string())],
        body,
    }
}

/// The report of a check of some addresses again, as the app does it: the limit is the number of
/// addresses.
fn check_again(urls: &[String], scope: &str) -> Value {
    let out = tempfile::tempdir().unwrap();
    let list = out.path().join("urls.txt");
    std::fs::write(&list, urls.join("\n")).unwrap();
    let output = Command::new(common::binary_path())
        .args([common::NO_CONFIG_FILE, "--accessibility-audit", "--http-cache-dir="])
        .args(["--output-html-report=", "--output-json-file=", "--output-text-file="])
        .arg("--ignore-robots-txt")
        .arg(format!("--max-visited-urls={}", urls.len()))
        .arg(format!("--accessibility-scope={scope}"))
        .arg(format!("--url-list={}", list.display()))
        .arg(format!("--accessibility-report-dir={}", out.path().display()))
        .output()
        .unwrap();
    let mut files = std::fs::read_dir(out.path())
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let json = files.find(|path| path.extension().is_some_and(|e| e == "json"));
    let json = json.unwrap_or_else(|| panic!("no report: {}", String::from_utf8_lossy(&output.stdout)));
    serde_json::from_str(&std::fs::read_to_string(json).unwrap()).unwrap()
}

#[test]
fn a_listed_document_is_checked_where_a_relative_redirect_leads() {
    let server = common::RecordingServer::start(vec![
        moved("/guide/old.pdf", "new.pdf#page=1"),
        found("/guide/new.pdf", "application/pdf", empty_pdf()),
    ]);
    let url = |path: &str| format!("{}{path}", server.url());
    let report = check_again(&[url("guide/old.pdf")], "documents");
    assert_eq!(report["documents"][0]["url"], url("guide/new.pdf"), "{report}");
    assert_eq!(report["documents"][0]["redirectedFrom"][0], url("guide/old.pdf"));
    assert_eq!(report["coverage"]["askedChecked"], 1);
}

#[test]
#[ignore = "needs a browser"]
fn listed_addresses_are_checked_where_they_redirect_to() {
    let server = common::RecordingServer::start(vec![
        moved("/moved", "/page.html"),
        moved("/moved.pdf", "/new.pdf"),
        found("/page.html", "text/html", page("<p>Text</p>").into_bytes()),
        found("/new.pdf", "application/pdf", empty_pdf()),
    ]);
    let url = |path: &str| format!("{}{path}", server.url());
    let report = check_again(&[url("moved"), url("moved.pdf")], "all");
    assert_eq!(report["pages"].as_array().unwrap().len(), 1, "{}", report["pages"]);
    assert_eq!(report["pages"][0]["url"], url("page.html"));
    assert_eq!(report["pages"][0]["error"], Value::Null);
    assert_eq!(report["pages"][0]["redirectedFrom"][0], url("moved"));
    assert_eq!(report["documents"][0]["redirectedFrom"][0], url("moved.pdf"));
    assert_eq!(report["coverage"]["askedChecked"], 2);
}

// SiteOne Crawler - Debugger
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Messages of `--debug` (on stderr, so that the report on stdout stays intact) and of
// `--debug-log-file`. `--debug-url-regex` selects the URLs that get messages of their own.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

use fancy_regex::Regex;

use crate::utils;

pub const DEBUG: &str = "debug";
pub const NOTICE: &str = "notice";

struct Config {
    print: bool,
    log_file: Option<String>,
    url_regex: Vec<Regex>,
}

/// `None` while neither `--debug` nor `--debug-log-file` is set.
static CONFIG: RwLock<Option<Config>> = RwLock::new(None);
/// Set once a failed write to the log file was reported.
static LOG_FAILED: AtomicBool = AtomicBool::new(false);

/// Without `debug_enabled`, a log file is written but nothing is printed.
pub fn set_config(debug_enabled: bool, debug_log_file: Option<&str>, debug_url_regex: &[String]) {
    let config = (debug_enabled || debug_log_file.is_some()).then(|| Config {
        print: debug_enabled,
        log_file: debug_log_file.map(utils::get_absolute_path),
        url_regex: debug_url_regex
            .iter()
            .filter_map(|regex| Regex::new(&utils::extract_pcre_regex_pattern(regex)).ok())
            .collect(),
    });
    if let Ok(mut current) = CONFIG.write() {
        *current = config;
    }
}

pub fn is_enabled() -> bool {
    CONFIG.read().is_ok_and(|config| config.is_some())
}

/// Whether debugging is on and a `--debug-url-regex` matches the URL as the page writes it or the
/// absolute URL it resolves to on the page `source_url`.
pub fn is_url_selected(url: &str, source_url: &str) -> bool {
    let Ok(config) = CONFIG.read() else { return false };
    let Some(config) = config.as_ref().filter(|config| !config.url_regex.is_empty()) else {
        return false;
    };
    let absolute_url = utils::get_absolute_url_by_base_url(source_url, url);
    config
        .url_regex
        .iter()
        .any(|regex| regex.is_match(url).unwrap_or(false) || regex.is_match(&absolute_url).unwrap_or(false))
}

pub fn debug(category: &str, message: &str, severity: &str, time: Option<f64>, size: Option<i64>) {
    let Ok(config) = CONFIG.read() else { return };
    let Some(config) = config.as_ref() else { return };

    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut line = format!("{} | {:8} | {:14} | ", now, severity, category);
    if let Some(t) = time {
        line.push_str(&format!("{:7} | ", utils::get_formatted_duration(t)));
    }
    if let Some(s) = size {
        line.push_str(&format!("{:7} | ", utils::get_formatted_size(s, 0)));
    }
    line.push_str(message);
    line.push('\n');

    // One write per line, so that lines of parallel workers never mix. Never `eprintln!`: it
    // panics when stderr is gone.
    if config.print {
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
    if let Some(path) = &config.log_file {
        let written = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| file.write_all(line.as_bytes()));
        if let Err(error) = written
            && !LOG_FAILED.swap(true, Ordering::SeqCst)
        {
            let _ = writeln!(std::io::stderr(), "Unable to write --debug-log-file '{path}': {error}");
        }
    }
}

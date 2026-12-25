// SiteOne Crawler - Accessibility report exporter (HTML + JSON + CSV)
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Writes the `AccessibilityDoc` that `AccessibilityAuditAnalyzer` stored in Status as the files
// `accessibility.<host>.<run-id>.html|json|csv`, created together without overwriting anything. A
// later run finds the JSON file by its name and reports what changed.

use std::path::{Path, PathBuf};

use crate::accessibility::csv::to_csv;
use crate::error::{CrawlerError, CrawlerResult};
use crate::export::exporter::Exporter;
use crate::export::utils::atomic_files::write_files_no_clobber;
use crate::output::output::Output;
use crate::result::status::Status;

/// The artifact kind and label of each file, in the order of `paths`.
const ARTIFACTS: [(&str, &str); 3] = [
    ("accessibility-html", "Accessibility report (HTML)"),
    ("accessibility-json", "Accessibility report (JSON)"),
    ("accessibility-csv", "Accessibility report (CSV)"),
];

pub struct AccessibilityExporter {
    paths: [PathBuf; 3],
}

impl AccessibilityExporter {
    pub fn new(directory: &str, host: &str, run_id: &str) -> Self {
        let stem = format!("accessibility.{}.{run_id}", file_host(host));
        let directory = Path::new(directory);
        Self {
            paths: ["html", "json", "csv"].map(|extension| directory.join(format!("{stem}.{extension}"))),
        }
    }
}

/// The host as it appears in the names of the files.
pub fn file_host(host: &str) -> String {
    host.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

impl Exporter for AccessibilityExporter {
    fn get_name(&self) -> &str {
        "AccessibilityExporter"
    }

    fn should_be_activated(&self) -> bool {
        // The manager constructs the exporter only when the audit stored a report.
        true
    }

    fn export(&mut self, status: &Status, _output: &dyn Output) -> CrawlerResult<()> {
        let failed =
            |e: &dyn std::fmt::Display| CrawlerError::Export(format!("Cannot write the accessibility report: {e}"));
        let contents = status
            .with_accessibility_doc(|doc| serde_json::to_string(doc).map(|json| [doc.to_html(), json, to_csv(doc)]));
        let Some(contents) = contents else {
            return Ok(());
        };
        let contents = contents.map_err(|e| failed(&e))?;
        if let Some(directory) = self.paths[0].parent() {
            std::fs::create_dir_all(directory).map_err(|e| failed(&e))?;
        }
        let files: Vec<(&Path, &[u8])> = self
            .paths
            .iter()
            .zip(&contents)
            .map(|(path, content)| (path.as_path(), content.as_bytes()))
            .collect();
        write_files_no_clobber(&files).map_err(|e| failed(&e))?;
        for ((kind, label), path) in ARTIFACTS.iter().zip(&self.paths) {
            crate::events::emit_ai_artifact(kind, label, path);
        }

        let [html, json, csv] = self.paths.each_ref().map(|path| path.display().to_string());
        let text = format!("Accessibility report saved to {html}, {json} and {csv}");
        eprintln!("{}", crate::utils::get_color_text(&text, "green", false));
        status.add_info_to_summary("accessibility-files", &format!("{text}."));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_share_a_name_that_a_later_run_finds() {
        let exporter = AccessibilityExporter::new("out", "127.0.0.1:8888", "2026-12-25.10-00-00.123-42");
        let names: Vec<String> = exporter
            .paths
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names[0], "accessibility.127-0-0-1-8888.2026-12-25.10-00-00.123-42.html");
        assert!(names[1].ends_with(".json") && names[2].ends_with(".csv"));

        let directory = tempfile::tempdir().unwrap();
        let find = |host: &str| crate::accessibility::compare::Previous::list(directory.path(), &file_host(host));
        assert!(find("127.0.0.1:8888").is_empty());
        for name in [
            &names[0],
            &names[1],
            &names[1].replace("12-25", "12-24"),
            &names[1].replace("8888", "9999"),
        ] {
            std::fs::write(directory.path().join(name), "{}").unwrap();
        }
        let older = names[1].replace("12-25", "12-24");
        let expected = [&names[1], &older].map(|name| directory.path().join(name));
        assert_eq!(find("127.0.0.1:8888"), expected);
    }
}

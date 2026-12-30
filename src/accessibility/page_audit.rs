// SiteOne Crawler - Accessibility audit of one page: result types
// (c) Jan Reges <jan.reges@siteone.cz>
//
// What the in-page audit (`js/audit.js`, driven by `engine.rs`) found on one rendered page. These
// plain types are always compiled so that `HttpResponse` and `Status` can carry them; only the
// engine that fills them needs the `browser` feature.

use serde::{Deserialize, Serialize};

/// How much a problem gets in the way of a user, most severe first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Impact {
    Critical,
    Serious,
    Moderate,
    Minor,
}

/// Whether a check is certain of its finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// The check is certain.
    Violation,
    /// A person has to look at it.
    Review,
}

/// Measured colours of a contrast finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contrast {
    /// Text colour, `#rrggbb`.
    pub fg: String,
    /// Background colour, `#rrggbb`.
    pub bg: String,
    pub ratio: Option<f64>,
    pub required: Option<f64>,
    /// Font size and weight, as text.
    #[serde(default)]
    pub font: String,
}

/// Picture of an element: a JPEG crop of the page and where the element is in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    /// JPEG bytes, base64.
    pub jpeg: String,
    pub width: u32,
    pub height: u32,
    /// Left, top, width and height of the element inside the picture.
    pub mark: [u32; 4],
}

/// One element of a component, kept as an example.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ElementExample {
    pub selector: String,
    pub html: String,
    #[serde(default)]
    pub text: String,
    /// What is wrong, when fixing any one of these solves the problem.
    #[serde(default)]
    pub any: Vec<String>,
    /// What is wrong, when every one of these has to be fixed.
    #[serde(default)]
    pub all: Vec<String>,
    /// Selectors of other elements that play a part.
    #[serde(default)]
    pub related: Vec<String>,
    /// Index of the element in the page, for its screenshot; meaningless afterwards.
    #[serde(default, skip_serializing)]
    pub element: Option<usize>,
}

/// Elements of one page that share a place in the template, so one change fixes them all.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PageComponent {
    /// Structural path without positions, ids and state; equal on every page of a template.
    pub path: String,
    /// The outermost landmark around it (`header`, `main`, …), or empty.
    #[serde(default)]
    pub region: String,
    pub count: usize,
    #[serde(default)]
    pub contrast: Option<Contrast>,
    #[serde(default)]
    pub examples: Vec<ElementExample>,
    #[serde(default)]
    pub shot: Option<Shot>,
}

/// Findings of one rule on one page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageFinding {
    pub rule: String,
    pub outcome: Outcome,
    #[serde(default)]
    pub impact: Option<Impact>,
    /// All elements with the problem, also those of components that were left out.
    pub elements: usize,
    /// Elements in components beyond the cap of a page.
    #[serde(default)]
    pub omitted: usize,
    #[serde(default)]
    pub components: Vec<PageComponent>,
}

/// The audit of one page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PageAudit {
    /// Rule engine and version, e.g. `axe-core 4.14.1`.
    pub engine: String,
    pub title: String,
    pub lang: String,
    pub width: u32,
    pub height: u32,
    /// The address the browser was sent to.
    pub requested: String,
    /// The address of the page that was audited: a script may have led to another one.
    pub address: String,
    /// The HTTP status the browser got for it, 0 when it is not known.
    pub status: u32,
    /// Frames whose content could not be reached, usually because it is of another site.
    pub frames_skipped: usize,
    /// Frames beyond the number that is checked of one page.
    pub frames_over_limit: usize,
    pub findings: Vec<PageFinding>,
    /// Rules that found something to check and nothing wrong.
    pub passed: Vec<String>,
    /// Rules that had nothing to check.
    pub inapplicable: Vec<String>,
    /// Tab stops visited by the keyboard check; `None` when the interaction checks did not run
    /// on this page.
    pub tab_stops: Option<usize>,
    /// Rules of the interaction checks that ran to their end, with or without a finding.
    pub interaction_rules: Vec<String>,
    /// The interaction checks were started and did not all finish.
    pub interaction_cut_short: bool,
    /// Why the page could not be audited.
    pub error: Option<String>,
    pub duration_ms: u64,
    /// The addresses the user asked for that led to this page: its own, or some that redirect to it.
    #[serde(skip)]
    pub asked_as: Vec<String>,
}

impl PageAudit {
    pub fn failed(error: String) -> Self {
        Self {
            error: Some(error),
            ..Default::default()
        }
    }

    /// Whether every interaction check ran to its end.
    pub fn interacted(&self) -> bool {
        self.tab_stops.is_some() && !self.interaction_cut_short
    }
}

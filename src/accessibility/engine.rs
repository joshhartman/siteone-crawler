// SiteOne Crawler - Accessibility audit of a rendered page over CDP
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Compiled only with the `browser` feature. Runs axe-core (unmodified, `js/axe.min.js`) and the
// crawler's own checks (`js/audit.js`) in a rendered page. Both live in the isolated JavaScript
// world of each frame: page scripts cannot see or break them (a redefined `JSON.stringify`, an AMD
// loader, a page that ships its own axe), and they leave nothing behind in the page.
//
// `audit` only reads the page. `interact` presses Tab, changes the spacing and resizes the page,
// so it must be the last thing done with it.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine as _;
use chromiumoxide::Page;
use chromiumoxide::cdp::browser_protocol::dom::DescribeNodeParams;
use chromiumoxide::cdp::browser_protocol::emulation::{SetDeviceMetricsOverrideParams, SetFocusEmulationEnabledParams};
use chromiumoxide::cdp::browser_protocol::input::{DispatchKeyEventParams, DispatchKeyEventType};
use chromiumoxide::cdp::browser_protocol::page::{
    CaptureScreenshotFormat, CreateIsolatedWorldParams, Viewport as ClipRect,
};
use chromiumoxide::cdp::js_protocol::runtime::{EvaluateParams, ExecutionContextId, TerminateExecutionParams};
use chromiumoxide::page::ScreenshotParams;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::accessibility::doc::INTERACTION_RULES;
use crate::accessibility::guide;
use crate::accessibility::page_audit::{PageAudit, PageFinding, Shot};
use crate::accessibility::selection::Selection;
use crate::browser::screenshot;

const AXE_JS: &str = include_str!("js/axe.min.js");
const AUDIT_JS: &str = include_str!("js/audit.js");

/// Upper bound for the read-only audit of one page. chromiumoxide gives up on any single command
/// after 30 s, so a longer limit would never apply.
const AUDIT_TIMEOUT: Duration = Duration::from_secs(28);
/// Upper bound for the pictures of one page; those taken until then are kept.
const SHOTS_TIMEOUT: Duration = Duration::from_secs(15);
/// Upper bound for the interaction checks of one page.
const INTERACT_TIMEOUT: Duration = Duration::from_secs(25);
/// Frames audited per page, and how deep they may be nested.
const MAX_FRAMES: usize = 10;
const MAX_FRAME_DEPTH: usize = 3;
/// Tab stops visited per page.
const MAX_TAB_STOPS: usize = 100;
/// Width of the reflow check: 1280 px at 400 % zoom.
const REFLOW_WIDTH: u32 = 320;
const REFLOW_HEIGHT: u32 = 640;

/// Pages that get the interaction checks: of the top level of the site, where nearly every page has
/// a layout of its own, and of any other URL pattern.
const INTERACT_TOP_LEVEL: usize = 10;
const INTERACT_PER_PATTERN: usize = 3;

/// Element pictures per rule and in total, so that the report stays easy to send.
const SHOTS_PER_RULE: usize = 8;
const SHOTS_TOTAL: usize = 200;
/// Space around an element in its picture, and the size limits of a picture, in CSS pixels.
const SHOT_PADDING: f64 = 32.0;
const SHOT_MIN: (f64, f64) = (320.0, 120.0);
const SHOT_MAX: (f64, f64) = (900.0, 520.0);

/// Rules about the document as a whole, where a picture shows nothing.
const RULES_WITHOUT_SHOT: &[&str] = &[
    "aria-hidden-body",
    "bypass",
    "css-orientation-lock",
    "document-title",
    "html-has-lang",
    "html-lang-valid",
    "html-xml-lang-mismatch",
    "landmark-one-main",
    "meta-refresh",
    "meta-viewport",
    "meta-viewport-large",
    "page-has-heading-one",
    "region",
    "reflow",
];

/// What all pages of a run share.
pub struct AuditSession {
    selection: Selection,
    interaction_pages: usize,
    listed: bool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    interacted: HashMap<String, usize>,
    interacted_total: usize,
    shots: HashSet<(String, String)>,
    shots_per_rule: HashMap<String, usize>,
}

#[derive(Deserialize)]
struct Partial {
    frames: Vec<Value>,
    #[serde(default)]
    partial: Value,
}

/// The results of the frames of a page, depth first; `null` for a frame that was not audited.
#[derive(Default)]
struct Frames {
    partials: Vec<Value>,
    over_limit: usize,
}

#[derive(Deserialize)]
struct Step {
    done: bool,
}

#[derive(Deserialize)]
struct FocusResult {
    stops: usize,
    findings: Vec<PageFinding>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    page_width: f64,
    page_height: f64,
}

impl AuditSession {
    /// `interaction_pages` is the size of the sample that gets the interaction checks. When the
    /// pages were `listed` one by one, all of them are wanted up to that number.
    pub fn new(selection: Selection, interaction_pages: usize, listed: bool) -> Self {
        let interaction = INTERACTION_RULES.iter().any(|rule| selection.includes_rule(rule));
        Self {
            selection,
            interaction_pages: if interaction { interaction_pages } else { 0 },
            listed,
            state: Mutex::new(State::default()),
        }
    }

    /// Audit the page as it stands. Never fails: a problem is reported in `PageAudit::error`.
    pub async fn audit(&self, page: &Page) -> PageAudit {
        let start = Instant::now();
        let mut result = match tokio::time::timeout(AUDIT_TIMEOUT, self.run_rules(page)).await {
            // The crawler got the page before, but the browser asks for it again.
            Ok(Ok(audit)) if audit.status >= 400 => {
                PageAudit::failed(format!("the server answered the browser with status {}", audit.status))
            }
            Ok(Ok(audit)) => audit,
            Ok(Err(e)) => PageAudit::failed(e),
            Err(_) => {
                // The script would otherwise keep running and block the screenshots of the page.
                let _ = page.execute(TerminateExecutionParams::default()).await;
                PageAudit::failed(format!("the check did not finish within {} s", AUDIT_TIMEOUT.as_secs()))
            }
        };
        result.findings.retain(|f| self.selection.includes_rule(&f.rule));
        result.passed.retain(|rule| self.selection.includes_rule(rule));
        if result.error.is_none() {
            self.take_shots(page, &mut result.findings).await;
        }
        keep_one_example(&mut result.findings);
        result.duration_ms = start.elapsed().as_millis() as u64;
        result
    }

    async fn run_rules(&self, page: &Page) -> Result<PageAudit, String> {
        // An element that is still fading in has a low contrast only for the moment.
        screenshot::freeze_animations(page).await;
        tokio::time::sleep(Duration::from_millis(screenshot::FREEZE_SETTLE_MS)).await;

        // `frame-tested` asks to add the engine to frames; the report counts unchecked frames itself.
        let left_out: HashMap<&str, Value> = guide::all()
            .filter(|g| g.reference.is_some() && !self.selection.includes_rule(g.rule))
            .map(|g| g.rule)
            .chain(["frame-tested"])
            .map(|rule| (rule, json!({ "enabled": false })))
            .collect();
        let options = json!({
            "runOnly": { "type": "tag", "values": self.selection.standard.engine_tags() },
            "resultTypes": ["violations", "incomplete"],
            "rules": left_out,
        })
        .to_string();

        let top = page_world(page).await?;
        load(page, top).await?;
        let own: Partial = call(page, top, &format!("partial({options}, null, true)")).await?;

        let mut frames = Frames::default();
        for (index, frame) in own.frames.iter().enumerate() {
            self.audit_frame(page, top, index, frame, &options, 1, &mut frames)
                .await;
        }
        let partials = Value::Array(frames.partials);
        let mut audit: PageAudit = call(page, top, &format!("finish({partials}, {options})")).await?;
        audit.frames_over_limit = frames.over_limit;
        audit.frames_skipped = audit.frames_skipped.saturating_sub(frames.over_limit);
        Ok(audit)
    }

    /// Append the results of a frame and of its own frames, depth first, the order `axe.finishRun`
    /// expects. A frame that cannot be audited is `null`.
    #[allow(clippy::too_many_arguments)]
    fn audit_frame<'a>(
        &'a self,
        page: &'a Page,
        parent: ExecutionContextId,
        index: usize,
        frame_context: &'a Value,
        options: &'a str,
        depth: usize,
        frames: &'a mut Frames,
    ) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            if frames.partials.len() >= MAX_FRAMES || depth > MAX_FRAME_DEPTH {
                frames.over_limit += 1;
                frames.partials.push(Value::Null);
                return;
            }
            let outcome = async {
                let ctx = frame_world(page, parent, index).await?;
                load(page, ctx).await?;
                let result: Partial = call(page, ctx, &format!("partial({options}, {frame_context}, false)")).await?;
                Ok::<_, String>((ctx, result))
            }
            .await;
            match outcome {
                Ok((ctx, result)) => {
                    frames.partials.push(result.partial);
                    for (child, frame) in result.frames.iter().enumerate() {
                        self.audit_frame(page, ctx, child, frame, options, depth + 1, frames)
                            .await;
                    }
                }
                Err(_) => frames.partials.push(Value::Null),
            }
        })
    }

    /// Take a picture of one element of every component that has none yet in this run, as long as the
    /// page answers.
    async fn take_shots(&self, page: &Page, findings: &mut [PageFinding]) {
        if tokio::time::timeout(SHOTS_TIMEOUT, self.take_all_shots(page, findings))
            .await
            .is_err()
        {
            // A script of the page keeps it busy.
            let _ = tokio::time::timeout(
                Duration::from_secs(2),
                page.execute(TerminateExecutionParams::default()),
            )
            .await;
        }
    }

    async fn take_all_shots(&self, page: &Page, findings: &mut [PageFinding]) {
        let Ok(ctx) = page_world(page).await else {
            return;
        };
        for finding in findings {
            if RULES_WITHOUT_SHOT.contains(&finding.rule.as_str()) {
                continue;
            }
            for component in &mut finding.components {
                let key = (finding.rule.clone(), component.path.clone());
                if !self.shot_wanted(&key) {
                    continue;
                }
                for index in 0..component.examples.len() {
                    let Some(element) = component.examples[index].element else {
                        continue;
                    };
                    match take_shot(page, ctx, element).await {
                        Ok(None) => {}
                        Ok(shot) => {
                            component.shot = shot;
                            // The example is the element in the picture.
                            component.examples.swap(0, index);
                            self.shot_taken(key);
                            break;
                        }
                        // The page does not answer any more, and would not for the next element either.
                        Err(_) => return,
                    }
                }
            }
        }
    }

    fn shot_wanted(&self, key: &(String, String)) -> bool {
        self.state.lock().is_ok_and(|state| {
            state.shots.len() < SHOTS_TOTAL
                && state.shots_per_rule.get(&key.0).copied().unwrap_or(0) < SHOTS_PER_RULE
                && !state.shots.contains(key)
        })
    }

    fn shot_taken(&self, key: (String, String)) {
        if let Ok(mut state) = self.state.lock() {
            *state.shots_per_rule.entry(key.0.clone()).or_default() += 1;
            state.shots.insert(key);
        }
    }

    /// Whether this page belongs to the sample that gets the interaction checks: the first pages
    /// of every URL pattern.
    fn interaction_wanted(&self, url: &str) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        let (depth, pattern) = url_pattern(url);
        let limit = if depth <= 1 {
            INTERACT_TOP_LEVEL
        } else {
            INTERACT_PER_PATTERN
        };
        let seen = state.interacted.get(&pattern).copied().unwrap_or(0);
        if state.interacted_total >= self.interaction_pages || (seen >= limit && !self.listed) {
            return false;
        }
        state.interacted.insert(pattern, seen + 1);
        state.interacted_total += 1;
        true
    }

    /// The checks that need interaction, on a sample of the pages: text spacing, keyboard
    /// traversal and reflow. Changes the page, so nothing may use it afterwards.
    pub async fn interact(&self, page: &Page, url: &str, audit: &mut PageAudit) {
        if audit.error.is_some() || !self.interaction_wanted(url) {
            return;
        }
        let start = Instant::now();
        // One result per check that ran to its end, also of those before one that did not.
        let mut results = Vec::new();
        let stops = tokio::time::timeout(INTERACT_TIMEOUT, self.run_interaction(page, &mut results)).await;
        audit.tab_stops = stops.ok().and_then(Result::ok);
        audit.interaction_rules = results.iter().map(|finding| finding.rule.clone()).collect();
        audit.interaction_cut_short = results.len() < INTERACTION_RULES.len();
        keep_one_example(&mut results);
        for finding in results {
            if !self.selection.includes_rule(&finding.rule) {
                continue;
            }
            if finding.elements > 0 {
                audit.findings.push(finding);
            } else {
                audit.passed.push(finding.rule);
            }
        }
        audit.duration_ms += start.elapsed().as_millis() as u64;
    }

    async fn run_interaction(&self, page: &Page, findings: &mut Vec<PageFinding>) -> Result<usize, String> {
        let ctx = page_world(page).await?;
        screenshot::freeze_animations(page).await;

        if let Ok(finding) = call::<PageFinding>(page, ctx, "textSpacing()").await {
            findings.push(finding);
        }

        // A background tab has no focus of its own; without this :focus styles never apply.
        let _ = page.execute(SetFocusEmulationEnabledParams::new(true)).await;
        call::<Step>(page, ctx, "focusStart()").await?;
        for _ in 0..MAX_TAB_STOPS {
            press_tab(page).await?;
            if call::<Step>(page, ctx, "focusStep()").await?.done {
                break;
            }
        }
        let mut focus: FocusResult = call(page, ctx, "focusEnd()").await?;
        self.take_shots(page, &mut focus.findings).await;
        findings.append(&mut focus.findings);

        page.execute(SetDeviceMetricsOverrideParams::new(
            REFLOW_WIDTH,
            REFLOW_HEIGHT,
            1.0,
            false,
        ))
        .await
        .map_err(|e| e.to_string())?;
        tokio::time::sleep(Duration::from_millis(400)).await;
        if let Ok(finding) = call::<PageFinding>(page, ctx, "reflow()").await {
            findings.push(finding);
        }
        Ok(focus.stops)
    }
}

/// The report shows one example of a component, and the audits of all pages are kept until its end.
fn keep_one_example(findings: &mut [PageFinding]) {
    for component in findings.iter_mut().flat_map(|f| &mut f.components) {
        component.examples.truncate(1);
    }
}

/// The isolated world chromiumoxide keeps for the page itself.
async fn page_world(page: &Page) -> Result<ExecutionContextId, String> {
    page.secondary_execution_context()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "the page has no isolated JavaScript world".to_string())
}

/// A new isolated world in the frame with this index in the frame contexts of `parent`. Fails for a
/// frame of another site when Chromium runs it in a process of its own.
async fn frame_world(page: &Page, parent: ExecutionContextId, index: usize) -> Result<ExecutionContextId, String> {
    let element = page
        .evaluate_expression(
            EvaluateParams::builder()
                .expression(format!("__siteoneA11y.frameElement({index})"))
                .context_id(parent)
                .return_by_value(false)
                .await_promise(false)
                .build()?,
        )
        .await
        .map_err(|e| e.to_string())?;
    let object_id = element.object().object_id.clone().ok_or("no frame element")?;
    let node = page
        .execute(DescribeNodeParams::builder().object_id(object_id).build())
        .await
        .map_err(|e| e.to_string())?;
    let frame_id = node.result.node.frame_id.clone().ok_or("the frame has no document")?;
    let world = page
        .execute(CreateIsolatedWorldParams::new(frame_id))
        .await
        .map_err(|e| e.to_string())?;
    Ok(world.result.execution_context_id)
}

/// Load axe and the audit script into a world.
async fn load(page: &Page, ctx: ExecutionContextId) -> Result<(), String> {
    for source in [AXE_JS, AUDIT_JS] {
        page.evaluate_expression(
            EvaluateParams::builder()
                .expression(format!("{source}\n;undefined"))
                .context_id(ctx)
                .build()?,
        )
        .await
        .map_err(|e| format!("the audit script could not be loaded: {e}"))?;
    }
    Ok(())
}

/// Call an entry point of `audit.js`, which answers with a JSON string.
async fn call<T: DeserializeOwned>(page: &Page, ctx: ExecutionContextId, expression: &str) -> Result<T, String> {
    let text: String = page
        .evaluate_expression(
            EvaluateParams::builder()
                .expression(format!("__siteoneA11y.{expression}"))
                .context_id(ctx)
                .await_promise(true)
                .return_by_value(true)
                .build()?,
        )
        .await
        .map_err(|e| e.to_string())?
        .into_value()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("unexpected audit result: {e}"))
}

async fn press_tab(page: &Page) -> Result<(), String> {
    for kind in [DispatchKeyEventType::RawKeyDown, DispatchKeyEventType::KeyUp] {
        let event = DispatchKeyEventParams::builder()
            .r#type(kind)
            .key("Tab")
            .code("Tab")
            .windows_virtual_key_code(9)
            .native_virtual_key_code(9)
            .build()?;
        page.execute(event).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The picture of a stored element; `None` when there is nothing to see of it, an error when the page
/// does not answer.
async fn take_shot(page: &Page, ctx: ExecutionContextId, index: usize) -> Result<Option<Shot>, String> {
    let rect: Option<Rect> = call(page, ctx, &format!("rectOf({index})")).await?;
    let Some((clip, mark)) = rect.as_ref().and_then(crop) else {
        return Ok(None);
    };
    let params = ScreenshotParams::builder()
        .format(CaptureScreenshotFormat::Jpeg)
        .quality(70)
        .capture_beyond_viewport(true)
        .clip(clip.clone())
        .build();
    let bytes = tokio::time::timeout(Duration::from_secs(5), page.screenshot(params))
        .await
        .map_err(|_| "the page is not painted".to_string())?
        .map_err(|e| e.to_string())?;
    Ok(Some(Shot {
        jpeg: base64::engine::general_purpose::STANDARD.encode(bytes),
        width: clip.width as u32,
        height: clip.height as u32,
        mark,
    }))
}

/// The part of the page to photograph for an element, and where the element is in it. `None` when
/// the element lies outside the page.
fn crop(rect: &Rect) -> Option<(ClipRect, [u32; 4])> {
    let axis = |start: f64, size: f64, page: f64, min: f64, max: f64| -> Option<(f64, f64)> {
        if size <= 0.0 || start + size <= 0.0 || start >= page {
            return None;
        }
        let length = (size + 2.0 * SHOT_PADDING).clamp(min, max).min(page).floor();
        // Centre a small element; show the beginning of one that does not fit.
        let from = if size + 2.0 * SHOT_PADDING > max {
            start - SHOT_PADDING
        } else {
            start - (length - size) / 2.0
        };
        Some((from.clamp(0.0, (page - length).max(0.0)).floor(), length))
    };
    let (x, width) = axis(rect.x, rect.width, rect.page_width, SHOT_MIN.0, SHOT_MAX.0)?;
    let (y, height) = axis(rect.y, rect.height, rect.page_height, SHOT_MIN.1, SHOT_MAX.1)?;
    let left = (rect.x - x).clamp(0.0, width);
    let top = (rect.y - y).clamp(0.0, height);
    let mark = [
        left as u32,
        top as u32,
        rect.width.min(width - left) as u32,
        rect.height.min(height - top) as u32,
    ];
    Some((
        ClipRect {
            x,
            y,
            width,
            height,
            scale: 1.0,
        },
        mark,
    ))
}

/// Depth of a URL and what it has in common with the other pages of its template, which usually
/// differ only in the last part of the path or in numbers.
fn url_pattern(url: &str) -> (usize, String) {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let path = path.split_once("://").map_or(path, |(_, rest)| rest);
    let trimmed = path.trim_end_matches('/');
    let depth = trimmed.matches('/').count();
    let parent = trimmed.rsplit_once('/').map_or("", |(parent, _)| parent);
    let parent: String = parent.chars().filter(|c| !c.is_ascii_digit()).collect();
    (depth, format!("{depth}:{parent}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
            page_width: 1200.0,
            page_height: 3000.0,
        }
    }

    #[test]
    fn a_small_element_is_centred_in_its_picture() {
        let (clip, mark) = crop(&rect(600.0, 500.0, 40.0, 20.0)).unwrap();
        assert_eq!((clip.x, clip.y, clip.width, clip.height), (460.0, 450.0, 320.0, 120.0));
        assert_eq!(mark, [140, 50, 40, 20]);
    }

    #[test]
    fn a_picture_stays_inside_the_page() {
        let (clip, mark) = crop(&rect(0.0, 0.0, 40.0, 20.0)).unwrap();
        assert_eq!((clip.x, clip.y), (0.0, 0.0));
        assert_eq!(mark, [0, 0, 40, 20]);
        assert!(crop(&rect(-500.0, 10.0, 40.0, 20.0)).is_none());
        assert!(crop(&rect(10.0, 4000.0, 40.0, 20.0)).is_none());
    }

    #[test]
    fn a_large_element_shows_its_beginning() {
        let (clip, mark) = crop(&rect(100.0, 100.0, 1000.0, 2000.0)).unwrap();
        assert_eq!((clip.x, clip.y, clip.width, clip.height), (68.0, 68.0, 900.0, 520.0));
        assert_eq!(mark, [32, 32, 868, 488]);
    }

    #[test]
    fn interaction_checks_run_on_a_sample_of_each_url_pattern() {
        let session = AuditSession::new(Selection::default(), 40, false);
        let wanted = |url: &str| session.interaction_wanted(url);
        assert!(wanted("https://example.com/blog/first"));
        assert!(wanted("https://example.com/blog/second"));
        assert!(wanted("https://example.com/blog/third?page=2"));
        assert!(!wanted("https://example.com/blog/fourth"));
        assert!(wanted("https://example.com/shop/12/detail"));
        assert!(wanted("https://example.com/shop/34/detail"));
        assert!(wanted("https://example.com/shop/56/detail"));
        assert!(!wanted("https://example.com/shop/78/detail"));
        // More pages of the top level, but not all of them.
        let top = (0..20)
            .filter(|n| wanted(&format!("https://example.com/page-{n}")))
            .count();
        assert_eq!(top, INTERACT_TOP_LEVEL);
    }

    #[test]
    fn listed_pages_all_get_the_interaction_checks_up_to_the_limit() {
        let wanted = |session: AuditSession| {
            let url = |n: usize| format!("https://example.com/blog/{n}");
            (0..20).filter(|n| session.interaction_wanted(&url(*n))).count()
        };
        assert_eq!(wanted(AuditSession::new(Selection::default(), 12, true)), 12);
        assert_eq!(wanted(AuditSession::new(Selection::default(), 0, true)), 0);
        let selection = Selection {
            checks: vec!["forms".to_string()],
            ..Default::default()
        };
        assert_eq!(wanted(AuditSession::new(selection, 12, true)), 0);
    }
}

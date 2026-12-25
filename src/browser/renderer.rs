// SiteOne Crawler - BrowserRenderer
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Compiled only with the `browser` Cargo feature. Implements `Fetcher` by rendering
// HTML documents in a real Chromium via CDP. Status code, headers, caching, auth and
// redirect handling come from the inner `HttpClient`; only the body is replaced with the
// post-JS rendered DOM. Non-HTML responses (and errors/redirects) pass straight through.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chromiumoxide::Browser;
use chromiumoxide::cdp::browser_protocol::network::SetUserAgentOverrideParams;
use chromiumoxide::cdp::browser_protocol::page::{
    EnableParams as PageEnable, EventJavascriptDialogOpening, EventLifecycleEvent, HandleJavaScriptDialogParams,
    NavigateParams, SetLifecycleEventsEnabledParams,
};
use chromiumoxide::error::CdpError;
use futures::StreamExt;
use tokio::sync::{Mutex, Semaphore};
use tokio::task::JoinHandle;

use crate::accessibility::engine::AuditSession;
use crate::accessibility::page_audit::PageAudit;
use crate::accessibility::selection::Selection;
use crate::browser::diagnostics::{BrowserDiagnostics, ConsoleMessage, Severity};
use crate::browser::launcher;
use crate::engine::fetcher::Fetcher;
use crate::engine::http_client::HttpClient;
use crate::engine::http_response::HttpResponse;
use crate::error::CrawlerResult;
use crate::options::core_options::CoreOptions;

pub struct BrowserRenderer {
    browser: Mutex<Browser>,
    handler_handle: JoinHandle<()>,
    http: HttpClient,
    options: Arc<CoreOptions>,
    page_semaphore: Arc<Semaphore>,
    /// Set with `--accessibility-audit`.
    accessibility: Option<AuditSession>,
    /// Unique per-run Chrome user-data dir, removed on shutdown.
    profile_dir: std::path::PathBuf,
}

impl BrowserRenderer {
    /// Launch the browser and build the renderer. The inner `HttpClient` is reused for
    /// metadata (status/headers/cache) and for fetching non-rendered assets.
    pub async fn new(options: Arc<CoreOptions>, http: HttpClient) -> CrawlerResult<Self> {
        let executable = launcher::resolve_executable(&options).await?;
        let (browser, handler_handle, profile_dir) = launcher::launch(&options, &executable).await?;
        // Headful mode renders one page at a time so the windows are watchable.
        let workers = if options.browser_headful {
            1
        } else {
            options.browser_workers.max(1) as usize
        };
        let selection = options
            .accessibility_audit
            .then(|| Selection::new(&options).unwrap_or_default())
            .filter(|selection| selection.scope.pages());
        let accessibility = selection.map(|selection| {
            let interaction_pages = options.accessibility_interaction_pages.max(0) as usize;
            AuditSession::new(selection, interaction_pages, !options.url_list_urls.is_empty())
        });
        Ok(Self {
            browser: Mutex::new(browser),
            handler_handle,
            http,
            options,
            page_semaphore: Arc::new(Semaphore::new(workers)),
            accessibility,
            profile_dir,
        })
    }

    /// Whether this response should be rendered in the browser (vs. returned as-is).
    fn should_render(&self, resp: &HttpResponse) -> bool {
        if resp.is_skipped() {
            return false;
        }
        let status = resp.status_code;
        if status <= 0 {
            return false; // connection/timeout errors
        }
        if (300..320).contains(&status) {
            return false; // redirects are followed by the crawler
        }
        if self.options.browser_render_all {
            return status >= 200;
        }
        is_html(resp)
    }

    /// Render a URL and return the post-JS rendered HTML + diagnostics. Errors are returned as
    /// strings so the caller can fall back to the plain HTTP response. The page is always closed
    /// (bounded) and every long step is timeout-guarded so a wedged page can't hang the crawl.
    /// `auditor` audits the accessibility of the page as well.
    async fn render(
        &self,
        url: &str,
        user_agent: &str,
        auditor: Option<&AuditSession>,
    ) -> Result<(String, BrowserDiagnostics, Option<PageAudit>), String> {
        let _permit = self
            .page_semaphore
            .acquire()
            .await
            .map_err(|e| format!("page semaphore closed: {}", e))?;

        let start = std::time::Instant::now();
        let hard_timeout = Duration::from_secs(self.options.browser_timeout.max(1) as u64);

        // Open a blank page first so the diagnostics collector can attach BEFORE navigation
        // (CDP domains replay their backlog only after `enable`). Page creation is serialized
        // (cheap); the heavy rendering then runs without holding the browser lock.
        let page = {
            let browser = self.browser.lock().await;
            browser
                .new_page("about:blank")
                .await
                .map_err(|e| format!("new_page failed: {}", e))?
        };

        // Match the crawler's request identity (same User-Agent) so the rendered DOM and the
        // HTTP metadata describe the same variant of the page.
        let _ = page
            .execute(SetUserAgentOverrideParams::new(user_agent.to_string()))
            .await;

        let collector = crate::browser::diagnostics::collect::Collector::attach(&page, url).await;

        // Enable the Page domain + lifecycle events so we can honor --browser-wait. The Page
        // domain is required for lifecycle events; chromiumoxide's goto() enabled it internally,
        // but we navigate via raw Page.navigate (so the wait can stop before `load`).
        let _ = page.execute(PageEnable::default()).await;
        let _ = page.execute(SetLifecycleEventsEnabledParams::new(true)).await;
        let mut lifecycle = page.event_listener::<EventLifecycleEvent>().await.ok();
        // An open alert() blocks every script, also those of the audit.
        let dialogs = match auditor {
            Some(_) => dismiss_dialogs(&page).await,
            None => None,
        };

        // URL-encode spaces the way the HTTP client does, for a consistent request.
        let nav_url = url.replace(' ', "%20");
        let wait_for = self.options.browser_wait.as_str();

        // Navigate AND wait for the requested readiness signal under ONE hard timeout, so a slow
        // navigation / slow subresource can't hang the crawl. A navigation error returned within
        // the budget is a hard failure (caller keeps the HTTP response); a timeout means we
        // capture whatever has rendered so far.
        let nav = async {
            // Trigger the navigation and wait for the page at the same time: chromiumoxide answers
            // Page.navigate only once `load` has fired in every frame, so waiting for it first
            // would lose a page with a frame that never loads (e.g. a lazy one off screen) and
            // defeat the `domcontentloaded` wait. A hard navigation failure (DNS/conn/cert)
            // surfaces as `error_text`.
            let navigate = page.execute(NavigateParams::new(nav_url.clone()));
            tokio::pin!(navigate);
            let mut answered = false;

            // Poll document.readyState — a STATE, not an event, so there is no race with a
            // DOMContentLoaded/load that fires before we'd start reading an event stream (that
            // race made very fast pages hang). `interactive` = DOMContentLoaded, `complete` = load.
            let need_complete = wait_for != "domcontentloaded";
            loop {
                tokio::select! {
                    biased;
                    response = &mut navigate, if !answered => {
                        answered = true;
                        match response {
                            Ok(resp) => {
                                if let Some(err) = resp.result.error_text.as_deref()
                                    && !err.is_empty()
                                {
                                    return Err(format!("navigation failed: {}", err));
                                }
                            }
                            // Some frame has not loaded; the page itself may be ready.
                            Err(CdpError::Timeout) => {}
                            Err(e) => return Err(format!("navigate failed: {}", e)),
                        }
                    }
                    ready_state = ready_state(&page, answered) => {
                        if ready_state == "complete" || (!need_complete && ready_state == "interactive") {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }

            // For networkidle, additionally wait (briefly, bounded) for the network to go
            // (near-)idle after load. These lifecycle events fire late; bound the wait so a
            // missed event can't block the whole render budget.
            if wait_for == "networkidle"
                && let Some(stream) = lifecycle.as_mut()
            {
                let _ = tokio::time::timeout(Duration::from_secs(3), async {
                    while let Some(ev) = stream.next().await {
                        if ev.name == "networkIdle" || ev.name == "networkAlmostIdle" {
                            break;
                        }
                    }
                })
                .await;
            }
            Ok::<(), String>(())
        };

        // Run the navigation/content body, then ALWAYS finish the collector (aborts the listener
        // tasks) and close the page — on every path, including errors — so nothing lingers on a
        // wedged page.
        let nav_result = tokio::time::timeout(hard_timeout, nav).await;
        let nav_timed_out = nav_result.is_err();
        let outcome: Result<String, String> = match nav_result {
            // goto failed → keep the HTTP response, don't capture about:blank.
            Ok(Err(e)) => Err(e),
            // Settled or timed out: capture whatever rendered.
            _ => {
                if self.options.browser_wait_extra_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(self.options.browser_wait_extra_ms as u64)).await;
                }
                // Scroll through the page so lazy-loaded images and scroll-triggered content are
                // rendered before the HTML is captured and screenshotted — within what is left of
                // --browser-timeout (nothing is left when the navigation itself timed out).
                if self.options.browser_auto_scroll {
                    crate::browser::auto_scroll::run(&page, hard_timeout.saturating_sub(start.elapsed())).await;
                }
                // Brief grace so late CDP diagnostic events are collected before we stop listening.
                tokio::time::sleep(Duration::from_millis(50)).await;
                // content() must not hang the crawl — bound it.
                match tokio::time::timeout(Duration::from_secs(15), page.content()).await {
                    Ok(Ok(h)) => Ok(h),
                    Ok(Err(e)) => Err(format!("content() failed: {}", e)),
                    Err(_) => Err("content() timed out".to_string()),
                }
            }
        };

        // Accessibility audit: after the HTML was captured, so it is not part of any export, and
        // before the screenshots, which hide cookie banners. The collector stops first, or the
        // requests and messages the audit causes would be reported as the page's own.
        let mut collector = Some(collector);
        let mut diagnostics = None;
        let mut audit = None;
        let mut audit_time = Duration::ZERO;
        let auditor = auditor.filter(|_| outcome.is_ok());
        if let Some(auditor) = auditor {
            diagnostics = collector.take().map(|c| c.finish());
            let audit_start = std::time::Instant::now();
            audit = Some(auditor.audit(&page).await);
            audit_time = audit_start.elapsed();
        }

        // Screenshots (each capture bounded) only when content succeeded; a failed capture is
        // recorded instead of dropped.
        let screenshots = if outcome.is_ok() && self.options.screenshots {
            crate::browser::screenshot::capture_all(&page, &self.options, url).await
        } else {
            crate::browser::screenshot::Screenshots::default()
        };

        // Cleanup — ALWAYS abort the collector tasks and close the page, on success and error.
        let mut diagnostics = diagnostics
            .or_else(|| collector.take().map(|c| c.finish()))
            .unwrap_or_default();
        // The time of the audit is the crawler's, not the page's.
        diagnostics.render_total_ms = start.elapsed().saturating_sub(audit_time).as_millis() as u64;
        diagnostics.screenshot_path = screenshots.first;
        diagnostics.extra_screenshots = screenshots.extra;
        diagnostics.screenshot_error = screenshots.error;
        // A navigation that hit the hard timeout (readiness signal never reached) → record a
        // warning so the page isn't reported as fully OK despite an incomplete render.
        if nav_timed_out && outcome.is_ok() {
            diagnostics.console.push(ConsoleMessage {
                severity: Severity::Warning,
                kind: "navigation".to_string(),
                text: format!(
                    "navigation wait '{}' did not complete within --browser-timeout={}s; page may be incompletely rendered",
                    self.options.browser_wait,
                    self.options.browser_timeout.max(1)
                ),
                url: None,
                line: None,
            });
        }
        // Re-tally AFTER setting screenshot_error / the nav-timeout warning, so they are
        // reflected in the severity counts (collector.finish() ran recount() before these).
        diagnostics.recount();
        // Keyboard, spacing and reflow checks change the page, so nothing may use it after them.
        if let (Some(auditor), Some(audit)) = (auditor, audit.as_mut()) {
            auditor.interact(&page, url, audit).await;
        }
        if let Some(dialogs) = dialogs {
            dialogs.abort();
        }
        close_page(page).await;

        outcome.map(|html| (html, diagnostics, audit))
    }
}

#[async_trait]
impl Fetcher for BrowserRenderer {
    async fn fetch(
        &self,
        host: &str,
        port: u16,
        scheme: &str,
        url: &str,
        http_method: &str,
        timeout_secs: u64,
        user_agent: &str,
        accept: &str,
        accept_encoding: &str,
        origin: Option<&str>,
        use_http_auth_if_configured: bool,
        forced_ip: Option<&str>,
    ) -> CrawlerResult<HttpResponse> {
        // Authoritative status/headers/cache/redirect handling via the inner HTTP client.
        let http_resp = self
            .http
            .fetch(
                host,
                port,
                scheme,
                url,
                http_method,
                timeout_secs,
                user_agent,
                accept,
                accept_encoding,
                origin,
                use_http_auth_if_configured,
                forced_ip,
            )
            .await?;

        if !self.should_render(&http_resp) {
            return Ok(http_resp);
        }

        // Reconstruct the absolute URL for the browser to navigate.
        let authority = if (scheme == "https" && port == 443) || (scheme == "http" && port == 80) {
            host.to_string()
        } else {
            format!("{}:{}", host, port)
        };
        let absolute_url = format!("{}://{}{}", scheme, authority, url);

        let http_exec_time = http_resp.exec_time;
        // Error pages are left out of the accessibility audit: their address is what is wrong.
        let auditor = self
            .accessibility
            .as_ref()
            .filter(|_| is_html(&http_resp) && http_resp.status_code == 200);
        match self.render(&absolute_url, user_agent, auditor).await {
            Ok((rendered_html, mut diagnostics, audit)) => {
                let mut resp = http_resp;
                resp.accessibility = audit.map(|audit| PageAudit {
                    requested: absolute_url,
                    ..audit
                });
                // Only replace the body for actual HTML documents. Under --browser-render-all a
                // non-HTML response (PDF/image/...) keeps its original bytes but still gets
                // diagnostics/screenshot — replacing it with the viewer DOM would corrupt exports.
                if is_html(&resp) {
                    // Record how much text the HTML as fetched had before it is replaced, so the
                    // AI search readiness check (--ai-geo) can compare it with the rendered page.
                    if self.options.ai_geo {
                        diagnostics.raw_text_chars =
                            resp.body_text().map(|raw| crate::ai::geo::render::own_text_chars(&raw));
                    }
                    resp.body = Some(rendered_html.into_bytes());
                }
                // Reflect the real wall time the user waited (HTTP preflight + browser render),
                // so slowest/performance/CI metrics aren't just the preflight time.
                resp.exec_time = http_exec_time + (diagnostics.render_total_ms as f64) / 1000.0;
                resp.set_browser_diagnostics(diagnostics);
                Ok(resp)
            }
            // Render failed: keep the HTTP response so the crawl never breaks, but record the
            // failure so the analyzer/summary don't falsely report "Browser OK".
            Err(e) => {
                let mut resp = http_resp;
                // A page that was not audited must not look like one without problems.
                resp.accessibility = auditor.map(|_| PageAudit::failed(format!("the page could not be rendered: {e}")));
                let mut diag = BrowserDiagnostics {
                    render_error: Some(e),
                    ..Default::default()
                };
                diag.recount();
                resp.set_browser_diagnostics(diag);
                Ok(resp)
            }
        }
    }

    async fn fetch_http_only(
        &self,
        host: &str,
        port: u16,
        scheme: &str,
        url: &str,
        http_method: &str,
        timeout_secs: u64,
        user_agent: &str,
        accept: &str,
        accept_encoding: &str,
        origin: Option<&str>,
        use_http_auth_if_configured: bool,
        forced_ip: Option<&str>,
    ) -> CrawlerResult<HttpResponse> {
        // Direct HTTP via the inner client — never rendered or screenshotted (e.g. robots.txt).
        self.http
            .fetch(
                host,
                port,
                scheme,
                url,
                http_method,
                timeout_secs,
                user_agent,
                accept,
                accept_encoding,
                origin,
                use_http_auth_if_configured,
                forced_ip,
            )
            .await
    }

    fn is_url_cached(
        &self,
        _host: &str,
        _port: u16,
        _scheme: &str,
        _url: &str,
        _http_method: &str,
        _user_agent: &str,
        _accept: &str,
        _accept_encoding: &str,
        _origin: Option<&str>,
        _use_http_auth_if_configured: bool,
    ) -> bool {
        // The browser always fetches rendered documents live (it does not use the HTTP cache),
        // so never let the crawl loop skip the inter-request rate-limit delay on a "cache hit".
        false
    }

    async fn shutdown(&self) {
        {
            let mut browser = self.browser.lock().await;
            // Bound BOTH close() and wait() so no shutdown path can hang on a wedged browser.
            let _ = tokio::time::timeout(Duration::from_secs(5), browser.close()).await;
            // Wait for the Chrome process to actually exit (releasing its profile file locks)
            // before we remove the profile dir.
            let _ = tokio::time::timeout(Duration::from_secs(5), browser.wait()).await;
        }
        self.handler_handle.abort();
        // Remove the unique per-run Chrome profile dir (best-effort; a leftover is harmless).
        let _ = std::fs::remove_dir_all(&self.profile_dir);
    }
}

/// Whether a response is an HTML document (by content-type).
fn is_html(resp: &HttpResponse) -> bool {
    resp.get_content_type()
        .map(|ct| ct.to_lowercase().contains("text/html"))
        .unwrap_or(false)
}

/// `document.readyState` of the page being navigated to. Until the navigation is `answered` it is
/// empty for the blank page before it and for the error page of the browser, whose reason the answer
/// has; afterwards the page itself has led there. Bounded so a pathological page (a sub-resource that hangs at
/// the TCP level, keeping the navigation in-flight) can't wedge the poll; a failure just means "not
/// ready yet".
async fn ready_state(page: &chromiumoxide::Page, answered: bool) -> String {
    let js = if answered {
        "document.readyState"
    } else {
        "/^(about:blank|chrome-error:)/.test(location.href) ? '' : document.readyState"
    };
    match tokio::time::timeout(Duration::from_secs(2), page.evaluate(js)).await {
        Ok(Ok(state)) => state.into_value().unwrap_or_default(),
        _ => String::new(),
    }
}

/// Close every dialog that scripts of the page open, until the task is aborted.
async fn dismiss_dialogs(page: &chromiumoxide::Page) -> Option<JoinHandle<()>> {
    let mut opened = page.event_listener::<EventJavascriptDialogOpening>().await.ok()?;
    let page = page.clone();
    Some(tokio::spawn(async move {
        while opened.next().await.is_some() {
            let _ = page.execute(HandleJavaScriptDialogParams::new(false)).await;
        }
    }))
}

/// Close a page, bounded so a wedged page can't hang the crawl.
async fn close_page(page: chromiumoxide::Page) {
    let _ = tokio::time::timeout(Duration::from_secs(5), page.close()).await;
}

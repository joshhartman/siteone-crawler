# GUI backlog — crawler-side changes

Changes to the crawler (`src/`) that would improve the GUI. Items 1–3 are done on both sides
(additive in the crawler: new event fields, new JSON keys and table, the `--link-details` option;
the GUI uses them and passes `--link-details` by default). For the others the GUI is built on the
crawler as it is. Each entry says what the GUI does instead today.

## Link data

1. **Referring page on every crawled URL.** *Done in the crawler.* Every `url` event has
   `source` (the page, stylesheet, script, sitemap or redirecting URL whose reference queued the
   URL — the page itself, not its `<base href>`; absent for a start URL), `sourceAttr`
   (`<a href>`, `<img src>`, `css url()`, `redirect`, …), `external` and `depth`, also without
   `--link-details` ([EVENTS.md](EVENTS.md#url)). With `--link-details` the result JSON's
   `results` rows carry the same facts.
   *Done in the GUI:* "Found on" (and *By page*) comes from the event as each URL arrives, for
   every status (timeouts, 403, 5xx, connection failures); the URLs tab has a *Depth* column from
   it. The `404` table join stays as the fallback for runs of a crawler without the field, so "Page
   not reported by the crawler" remains only for start URLs and those runs.

2. **All referring pages, link counts and depth per URL.** *Done in the crawler, with
   `--link-details`.* The result JSON's `links` table has one row per (target, referring page),
   up to 50 per target in discovery order (the page that queued it first) with `inLinks`, the
   total, on every row — for crawled URLs and for those that were not crawled (external links,
   skipped files, robots.txt, ignore regex, limits). `results` rows get `inLinks`, `outLinks` and
   `depth` (shortest link distance from the start URL, exact after the crawl; the event's `depth`
   is the value known when the URL was crawled). See [JSON-OUTPUT.md](JSON-OUTPUT.md#529-links-links).
   *Done in the GUI:* `--link-details` is an option with an app default of on (Setup → Scope,
   "Record every referring page"; `--link-details=true` in every command, like `--timeout=30`).
   Every referring page of a broken link in the Link checker ("+N more", the kept pages in the
   tooltip, "and N more pages" = `inLinks` − rows), under each of its pages *by page*, in Copy list
   and the link report; *Pages linking here…* in the URLs tab's row menu; *Depth* (exact) and *In
   links* columns. The app's external link check takes its links and all their referrers from
   `links` — `external-urls` lists at most 5 pages per URL and stays the source for runs without
   the table. Out links is not shown.

3. **Link text.** *Done in the crawler, with `--link-details`.* Each `links` row has `linkText`
   (visible text of an `<a>`, or its image's `alt`; an `<img>`'s `alt`; ≤ 120 characters) and the
   position of the reference in the source as received (`sourceLine`, `sourceColumn`; none for a
   `--browser`-rendered page, sitemap or JavaScript references). The first reference is on the
   `url` event too (`linkText`, `sourceLine`, `sourceColumn`).
   *Done in the GUI:* the Link text column and the `:line` suffix of Found on come from the crawler
   (the event live, `links` for every referrer); a column beyond 500 is shown as well
   (`:1:20345`), since the crawler reports no line length. The app reads a referring page itself
   only for a reference without a crawler position that it can locate (an HTML attribute or a
   stylesheet `url()`: runs without link details, `--browser`-rendered pages) and for runs of an
   older crawler (their `404` table); a run with complete crawler data adds no request.

4. **A link-check mode for external links.** Request each external link once without parsing
   the page (optionally reading its title), instead of `--allowed-domain-for-crawling=*` +
   `--single-foreign-page`, which crawls the external page and its files. On a real site that
   turned 471 URLs into 2,877 with 966 unrelated failures and requested URLs found inside
   third-party scripts.
   *Today:* the GUI checks external links itself after the crawl; the CLI has no equivalent.

   The retry queue still starts one crawler process per retried URL. `--url-list` exists and was
   tested for it (`gui/tests/core_retry.rs`): one process with `--url-list`,
   `--max-visited-urls=N`, `--single-page`, `--workers=1` does send exactly one request per URL (no
   robots.txt, asset, link or redirect target) with a `url` event each, but it keeps neither rule of
   a pass: `--max-reqs-per-sec` spaces the *starts* of requests, so the request after a slow answer
   follows it at once (a pass waits 500 ms after the end of a request to a host), and it requests
   every URL of a host that does not answer (a pass gives it up after two failures). A link-check
   mode, or a per-host delay measured from the end of a request plus giving up a dead host, would
   make one process per pass possible.

5. **Reports that follow a retry.** The crawler can only report the crawl it has just made: there
   is no way to rebuild the HTML report, the JSON and the scores from stored results with a few
   answers replaced.
   *Today:* a retry updates the app's views and the app's own link report; the crawler's reports
   stay as the crawl wrote them until the site is crawled again (the HTTP cache makes that cheap;
   see 9 for the retried answers it does not carry over).

6. **Content type of a failed asset.** *Done in the GUI.* The crawler still reports a missing
   image with `contentType` "HTML" (the server's 404 page). The Link checker and the app's link
   report take the kind from the `sourceAttr` of every known reference (the `url` event's first,
   then each `links` row): the first that embeds the URL decides (`<img src>`, `<img srcset>`,
   `<input src>` → image; `<script src>` → script; `<video src>`, `<audio src>`, `<source src>`
   → the extension's kind, never a page; `css url()` → font, `@import`ed stylesheet or image;
   `<link href>` → the extension's kind unless that is a page). Links, script URLs, redirects,
   sitemaps, URL lists and runs without link data keep the extension rule. The Kind cell's tooltip
   and the report's *Title or kind* say "Image, referenced by `<img src>`" when the reference
   decided.

## Coverage

14. **Count what the crawl left out.** *Done in the crawler.* A URL that matches `--ignore-regex`
    or no `--include-regex` (reason `Excluded`), lies beyond `--max-depth` (`Max depth`) or was
    found when `--max-visited-urls` / `--max-queue-length` was reached (`Max URLs`) is listed in
    the `skipped` and `skipped-summary` tables with its page and source attribute, once per URL
    and at most 10,000 URLs per reason. The depth filter moved from the HTML processor into the
    crawl loop for this.
    *In the GUI:* *Not checked* and the link report show these counts as "N URLs were skipped by
    the crawler (Excluded)" next to the sentence that names the option.
    *Left:* the result JSON does not state whether a limit cut the crawl short (the manager's
    `CrawlEnd`, used only by `--ai-geo`), so the app still infers the URL limit from "URLs
    crawled ≥ `--max-visited-urls`"; a count that reached 10,000 is not marked as "at least"; a
    redirect target left out by a filter is not listed.

16. **Schemes with a hyphen, a plus sign, a dot or a digit.** *Done in the crawler.* The filter
    for non-http links follows RFC 3986 (`[a-z][a-z0-9+.-]*:`), so `android-app://…`,
    `ms-windows-store://…` or `web+app:…` is no longer taken for a relative path and requested.
    Fixed together with four other link defects: whitespace around a URL attribute
    (`href=" /x"` was requested as `%20/x`), `<base href>` recorded as the source page of a link,
    a race that could queue a URL twice, and the `<a href>` pattern matching other tags whose
    name starts with "a".

17. **Link defects in the offline and Markdown exports** (seen while fixing 16 and 18). *Done in
    the crawler:*
    - A link with a non-http scheme that has a hyphen, plus sign, dot or digit
      (`android-app://…`) stays as written in the exports (`utils::url_scheme`,
      `has_non_http_scheme`); `href="1:x"` is a relative path and is requested as `/1:x`.
    - `href=" /x"` is rewritten to the stored file (`convert_url_to_relative` trims ASCII
      whitespace after decoding).
    - The offline export rewrites the `url()` references the crawl found, so `url(" /x.png")`
      and `url("/x.png ")` lead to the stored file; a `url()` in a CSS comment or string stays
      as written.
    - A stylesheet `url()` target without a file extension that was stored as an image is linked
      to that file (`img/pattern.jpg`, not `img/pattern.html`).
    - `href = "…"` with whitespace around `=` is found (links, scripts, stylesheets, fonts,
      media, `imagesrcset`).

    *Left:* the `queue + visited` limit checks are not atomic, so the URL limits are approximate
    (see 14); the other export defects found since are listed under 20.

18. **Broken links the crawler did not report.** *Done in the crawler; the second one also in
    the GUI.*
    - *Non-breaking space around a URL.* A found URL is trimmed of ASCII whitespace only, as a
      browser does, so `href="\u{a0}/x"` is requested as `/%C2%A0/x` (404) and no longer as `/x`.
    - *Mistyped scheme.* A link whose scheme is one edit away from `http` or `https` (one
      character missing, added, wrong, or two swapped: `htp`, `ttp`, `hhtp`, `htps`, `httsp`, …)
      is never requested and is recorded in the skipped URLs with the reason "Mistyped scheme",
      with its page and source attribute, and in the `links` table. Every other non-http scheme
      (`mailto:`, `tel:`, app schemes) is skipped silently as before. Only in HTML attributes and
      stylesheet `url()`, not in script text.
      *In the GUI:* these links are broken rows of the Link checker (status "Mistyped scheme",
      internal or external by the host as written), in its counts, by-page view, Copy list and the
      link report; they cannot be retried and are not listed under *Not checked*.
    - *A stylesheet `url()` without a known extension.* Every `url()` of a stylesheet is
      requested (`url(bg/pattern)`, `url(/img?id=3)`, `x.cur`), except `data:`, `#fragment`,
      other schemes, the invalid `url(var(--x))` and the `url()` of an `@namespace` rule; one
      without an image, font or `.css` extension counts as an image for `--disable-images`.
    - *The CSS of a page.* The text of each `<style>` element and the value of each `style`
      attribute is read as CSS (`html_processor::inline_css`): every `url()` in it is requested,
      also one without a known extension, and one inside a CSS comment or string is not. The
      rest of the page (script, prose, comments, `<textarea>`, inert `<template>` content) keeps
      the old rule: only a `url()` with an image, font or `.css` extension.
      *Left:* a `<style>` inside inline `<svg>`/`<math>` whose text holds `&` is read like the
      rest of the page (a browser decodes its character references; an extensionless `url()`
      there is not requested); an extensionless `url()` written with a backslash is not requested
      from the CSS of a page; see 20 for the limits of the scanner.

19. **HTML character references in a URL attribute.** *Done in the crawler.* Only `&amp;` and
    `&#38;` were decoded in a found URL, so `href="caf&eacute;.html"` was a false 404,
    `href="t.html?a=1&#038;b=2"` (how WordPress writes `&`), `?c=1&#x26;d=2` and
    `dir&#x2F;p.html` were not requested at all, and with `--browser` (Chromium writes a
    non-breaking space in an attribute as `&nbsp;`) the link of item 18 was reported as
    `/&nbsp;/x`. Now the value of an HTML attribute (`href`, `src`, `srcset`, …) is decoded
    as the HTML parser decodes it, once (`&amp;amp;` is the text `&amp;`; `&copy=1` in a query
    is no reference), before the URL is judged (`mailto&#58;x` is a mailto link) and
    normalized. The offline export rewrites such a link to the stored file. Stylesheet and
    script text is not HTML: there only the ampersand is decoded, as before.
    The value of a `style` attribute is decoded the same way before its `url()` references are
    read (`url(&quot;/a.png&quot;)` is `/a.png`), and the offline export puts the rewritten URL
    back escaped for the attribute. A quote or `&` at the end of an attribute URL is kept
    (`?q=&quot;x&quot;` is requested with both quotes). In CSS text, which has no character
    references, a URL that holds `&#` is requested up to its `#`, as a browser does.
    *Left:* a `style` attribute whose only `(` is written as a reference (`url&#40;/a.png)`) is
    not read; an attribute URL whose decoded text holds `&#` (`href="/p?x=1&amp;#frag"`) is
    dropped without a trace (a browser requests `/p?x=1&`).

## Requests

7. **Default User-Agent.** *Done in the crawler and the GUI.* The desktop default was
   `Chrome/<two-digit year>.0.0.0` (`Chrome/26`), and some hosts close the connection for such
   an old version (a default crawl of one WordPress site ended with "no pages crawled", status
   -4). It now carries `version::CHROME_MAJOR` (`Chrome/159.0.0.0`), which is set by hand at
   each release; the GUI's own link checks send the same string.
   *Left:* the tablet and mobile defaults still name browsers from 2020/2021; no `Sec-CH-UA`
   headers are sent; the GUI's link check and link-text fetch ignore `--device`; the HTML report
   shows a custom User-Agent that ends in a slash with spaces.

8. **`Crawl-delay` in robots.txt** is not honoured.
   *Today:* the user lowers `--max-reqs-per-sec` by hand.

   **A host that does not answer during the crawl.** The crawler requests every URL of a host
   although the host has stopped answering, and waits for the timeout each time (with the app's
   30 s default, 40 assets on a dead allowed host cost minutes). Giving a host up after a few
   failures without any answer would end that.
   *Today:* the app does this only for its own requests (the external link check and retries).

9. **The HTTP cache key and the `Origin` header.** *Done in the crawler.* `Origin` was part of
   the cache key although the crawler sends it depending on timing (only when the referring page
   is already recorded in `Status`), so one URL had up to two entries and a repeated crawl could
   miss an entry or reuse a stale 404. The key no longer holds `Origin`: a URL has one entry, and
   a later crawl reads the answer a retry stored (GUI-SPEC §4.9). Entries written by earlier
   versions with an `Origin` are not found again and expire.
   *Left:* the `Origin` header itself is still sent by timing, and an answer that varies by
   `Origin` is stored once; `is_url_cached` is true for a stored 429/5xx or failed entry, which
   is requested again, so the rate-limit delay is skipped for it; stored 501 and 504 answers are
   reused (the Setup tooltip says no 5xx is); a cache file never gets its extension suffix.

10. **A remote browser and a fetch service for sites that turn the crawler away.** The crawler
    fetches directly or through a Chromium it launches itself (`Browser::launch`); `--proxy` takes
    `host:port` only.
    - *Remote browser:* an option such as `--browser-ws-endpoint=<ws://…>` that connects to a
      running Chromium (chromiumoxide's `Browser::connect`) instead of launching one — for a hosted
      browser such as Browserless.io.
    - *Fetch service:* another `Fetcher` (`src/engine/fetcher.rs`) that asks a service for each
      page — FlareSolverr's JSON API (`POST /v1`, `request.get`) returns the status, headers, HTML
      and cookies. A scrape API that returns only page content (Firecrawl) would leave the header,
      caching and security analyzers without data.
    - *Proxy credentials:* `--proxy` with `user:password@host:port`.

    *Today:* the user sets a current `--user-agent`, turns on `--browser`, lowers the request
    rate, or allowlists the crawler in the site's firewall. A clearance cookie and User-Agent taken
    from FlareSolverr by hand can be passed with `--header` and `--user-agent` (same IP, until the
    cookie expires).

## Project

11. **Tests on Windows.** *Done:* the tests that keep a config file out of a run pass `NUL` on
   Windows and `/dev/null` elsewhere, so root `cargo test` runs there. The two tests that check
   `Content-Encoding` send a non-browser User-Agent, so they also pass on a machine whose
   security software rewrites HTTP responses to a browser. `cargo clippy --tests -- -D warnings`
   is clean, with and without default features.
   *Left:* CI and the pre-commit hook run clippy without `--tests`. The GUI test
   `core_link_check::each_link_is_requested_once_and_nothing_the_page_references` fails now and
   then under load.

12. **`wizard::presets` is public.** *Done.* The GUI imports the presets from the crawler
   library (`siteone_crawler::wizard::presets`) instead of compiling the file by path; the
   preset tests run in the crawler only.

13. **JSON output documentation.** *Done.* `docs/JSON-OUTPUT.md` has the category code
    `best-practices` and the summary status `NOTICE`.
    *Left:* its `text` examples are not real output; `overall.code`/`name` and a deduction's
    `fix` are not documented; `docs/TEXT-OUTPUT.md` has the icon labels INFO and NOTICE swapped.

## Found in review

20. **Defects found by the reviews of 7–19** (reproduced on local pages, most of them against
    Chromium; none fixed unless marked *Done*, and all but those under *Reading the CSS of a page* are older than
    that work).

    *Requests that leave the site or are never made:*
    - *Done:* a URL written with a backslash (`\/host/x`, `/\host/x`, `url(\/img\/x.jpg)` in
      inline JSON, `url(/&#92;host/x.png)` in a `style` attribute) passed the allowed-host check
      as a path and was then requested from the other host. It is now judged as the URL it
      resolves to: skipped as "Not allowed host" unless an `--allowed-domain-*` option allows
      the host. *Left:* in CSS a backslash is an escape, so a browser requests `url(\/host/x)`
      from the site itself (`/host/x`); the crawler does not decode CSS escapes and skips it.
    - *Done:* `srcset` candidates are read as the browser reads them (`srcset_urls`): one after
      a bare comma or on its own line is crawled and rewritten, and a comma inside a URL is part
      of it.
    - *Done:* outside the text of scripts a quoted URL attribute runs to its own closing quote
      (`AttributePattern`): `href="/o'c.css"` is requested as written, no longer as `/o`, and
      rewritten in the export; so is `<img src="/img/it's.png">`, which was not read at all. In
      the text of a script, where markup is built from strings, a quote of either kind still
      ends the value.
    - *Done:* `<iframe src>` is requested as a page (source `<iframe src>`, also with
      `--single-page`; a frame of another host is skipped like a link to it), and so is the
      `<image href>` of inline SVG, so the offline export has the files it links. *Left:* SVG
      `<script href>`; an `<iframe>` whose `src` a script sets (`data-src`).
    - `image-set("x.png" 1x)` without `url()` is not read; a `url(` left open at the end of a
      `style` attribute is not requested; `http:x` (a relative path on an http page) is never
      requested.
    - `--browser`: the content of a declarative shadow root is missing from the serialized DOM,
      so its references are not crawled and the exported page loses it.

    *Requests a browser does not make:*
    - A `url()` with a known extension in script strings, prose, data attributes, code samples,
      HTML comments (`--ignore-html-comments` does not apply to `url()`), a `<textarea>`, a
      `<style type="text/plain">` or an inert `<template>` is requested, and a missing one is
      reported as 404. Written with `&quot;` there, it is requested as `/&quot;/x.png&quot;`.
    - Invalid `url()` forms (`url(/a b.png)` unquoted, `url (`, `myurl(`), an `@import` after
      other rules, `@namespace url(x.png)` with a known extension or after a byte order mark or
      `<!--`, and `java<LF>script:` (a line break inside the scheme) are requested;
      `https:/host/x` with one slash is requested from a host no option allowed.
    - `j.src='/gtm.js?id='+i+dl` in a script is requested as `/gtm.js?id=`.
    - `--disable-styles` still requests the `url()` of `<style>` elements and `style`
      attributes.

    *Reading the CSS of a page* (`inline_css`, since 18):
    - The scanner follows `<svg>`/`<math>` only to their end tags: no breakout at an HTML tag
      after an unclosed `<svg>`, `<foreignObject>`/`<desc>`/`<title>` content counts as foreign,
      a `<script>` inside `<svg>` is read as raw text; `<noscript>` is read as markup;
      `shadowrootmode` counts with any value.
    - A `<style>` inside `<svg>`/`<math>` is not decoded as the browser decodes it: with `&` it
      is read like script text (its comments and strings do not hide a `url()` then), with a
      CDATA section it is read as written, also a reference outside the section.
    - A NUL byte in a URL of a `style` attribute is requested as `%00`; a browser reads U+FFFD.
    - The kind of an extensionless `url()` for `--disable-*`: an `@import` or `@font-face`
      target without an extension counts as an image.
    - A quoted `url()` that holds a parenthesis or the other quote is not found; CSS escapes in
      a `url()` are not decoded.
    - `--link-details`: a URL that stands in the page's CSS and again in script or prose gets
      the later position in `results` (the `links` row has the first).
    - Speed: a page that holds `url` or `&#` anywhere is searched for its CSS once by each
      processor (0.04 s for a 6.5 MB page in a release build; 0.3 s for 80,000 `style`
      attributes quoted with `&#39;`).

    *Offline export:*
    - A quoted `url()` with a space (`url("/img/my photo.jpg")`) is requested and stored, but
      not rewritten; a `%27` in a `url()` is written back as a bare apostrophe; a CSS `url()`
      that holds `&#` is stored but not linked.
    - *Done:* markup built in a script from the start of a URL and a variable
      (`'<a href="/p/' + id + '">'`) was rewritten to `href="p/index.html" + id + '">'`, which
      broke the script. It now stays as written. *Left:* the links such a script builds stay
      root-absolute, so they do not resolve in a copy opened from disk.
    - A script call named `url(…)` whose argument names a stored file is rewritten like a CSS
      `url()` (`go(url(items))` can become a syntax error). A `url()` in script or a data
      attribute is looked up with `&amp;` read as `&` only: when the stored file is the one with
      the literal `&amp;` in its URL, it is not linked.
    - `<a href>` to an extensionless image is exported as `.html` while the file is stored as
      `.jpg`; an extensionless SVG is stored as `.jpg`; a redirect to an extensionless image with
      `--force-relative-urls`; an absolute own-origin `url()` on a non-default port misses the
      stored-file lookup; `<link rel=icon>` with whitespace around `href` is not crawled; a
      non-http link that names the site's `host:port` loses the port; a link written
      `HTTP://host/…` is crawled but mangled in the export; the URL of an `@namespace` rule on
      the crawled host is rewritten.

    *Other:*
    - A page nested about 10,000 elements deep overflows the stack in
      `BestPractice::find_max_depth` (seen in a debug build).
    - `src/version.rs` has mixed line endings; `ParsedUrl::is_origin_required` and
      `Crawler::remove_avif_and_webp_support_from_accept_header` are unused. (`Cargo.toml` at
      2.6.1 next to 2.7.0-dev in `src/version.rs` is as upstream keeps them between releases:
      the last release and the version in development.)

## GUI features not built

15. **Broken page anchors.** Check that the `#fragment` of a link exists as an `id` (or `name`)
    on its target page, as the "broken page-local links" section of a Xenu report does. As an
    opt-in switch like *Check external links*: after the crawl the app would read each crawled
    HTML page once, collect its links with a fragment and its ids, and list links whose target
    has no such id in the Link checker and the link report. Cost: one extra request per crawled
    HTML page, unless the crawler reports fragments and ids itself (which would also remove the
    false alarms for ids that a script adds). Fragments of script routers (`#/path`, `#!`) and a
    bare `#` would be left out.

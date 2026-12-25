## document-title
title: Page without a title
users: blind, cognitive, low-vision
fix-by: content, development
effort: low
why: The title is the first thing a screen reader says when a page opens, and the only label on a browser tab. Without it, people hear a web address or nothing useful and have to explore the page to find out where they are.
fix:
- Fill in the page title or SEO title field of the page in your CMS.
- If that field is filled in but the title is still missing, the template has to print it in a `<title>` element inside `<head>`.
- Put the topic of the page first and the name of the site last, for example "Opening hours | City Library".
- If the site changes views without loading a new page, set `document.title` each time the view changes.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><meta charset="utf-8"></head>
    <body>
      <main><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body>
    </html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><meta charset="utf-8"><title>Opening hours | City Library</title></head>
    <body>
      <main><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body>
    </html>
check: Hold the mouse over the browser tab of the page. Does the text name the topic of the page and the site?

## page-title-duplicate
title: Several pages with the same title
criteria: 2.4.2
users: blind, cognitive, low-vision
fix-by: content, development
effort: low
why: People tell open tabs, bookmarks, and search results apart by their titles. When several pages share one title, a screen reader user who switches tabs hears the same words each time and has to explore each page to find the right one.
fix:
- Give each page its own title in the page title or SEO title field of your CMS. Start with the topic of the page, then add the name of the site.
- If a template prints the same title everywhere, let it insert the main heading of the page or the name of the product.
- If a list is split over several pages, add the page number, for example "Running shoes, page 2 | Nordic Shoes".
- If two addresses show the same content, keep one of them and redirect the other one to it.
wrong:
    <!-- /running-shoes -->
    <title>Nordic Shoes</title>
    <!-- /returns -->
    <title>Nordic Shoes</title>
right:
    <!-- /running-shoes -->
    <title>Running shoes | Nordic Shoes</title>
    <!-- /returns -->
    <title>Returns and refunds | Nordic Shoes</title>
check: Open the listed pages in separate tabs and read only the tab titles. Can you tell which page is which?

## html-has-lang
title: Page language not set
users: blind, low-vision, cognitive
fix-by: development
effort: low
why: Screen readers and read-aloud tools choose their voice by the language of the page. When it is not set, a French page can be read with English pronunciation, which is close to impossible to understand.
fix:
- Add the `lang` attribute to the `<html>` element, for example `<html lang="en">`. If it is there but empty, fill it in.
- Use the language the page is written in, such as `de` for German, `es` for Spanish, or `cs` for Czech.
- On a site in several languages, let the template print the language of the current version.
- In a CMS, check the site language in the settings. Many themes take the value of `lang` from there.
- If the page has only `xml:lang`, replace it with `lang`. Browsers ignore `xml:lang` on normal HTML pages.
wrong:
    <!DOCTYPE html>
    <html>
    <head><title>Opening hours | City Library</title></head>
    <body>
      <main><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body>
    </html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Opening hours | City Library</title></head>
    <body>
      <main><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body>
    </html>
check: Open the page source and find the `<html>` tag near the top. Does its `lang` attribute name the language of the text?

## html-lang-valid
title: Page language set to an unknown code
users: blind, low-vision, cognitive
fix-by: development
effort: low
why: Screen readers choose their voice by the language code of the page. When they do not know the code, they stay with the visitor's usual voice, so a page in another language is read with the wrong pronunciation.
fix:
- Use a valid language code in the `lang` attribute of `<html>`, such as `en`, `de`, or `fr`, not a word such as `english`.
- Write regional variants with a hyphen: `en-US`, not `en_US`. If the template prints a locale setting, replace the underscore there.
- Use the code of the language, not of the country: `cs` for Czech, `ja` for Japanese, and `uk` for Ukrainian, not `cz`, `jp`, or `ua`.
- If the wrong code is in a second attribute, `xml:lang`, remove that attribute. Normal HTML pages do not need it.
wrong:
    <!DOCTYPE html>
    <html lang="en_US">
    <head><title>Opening hours | City Library</title></head>
    <body>
      <main><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body>
    </html>
right:
    <!DOCTYPE html>
    <html lang="en-US">
    <head><title>Opening hours | City Library</title></head>
    <body>
      <main><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body>
    </html>
check: Find the `<html>` tag in the page source. Is `lang` a two- or three-letter language code, with a hyphen before any region?

## html-xml-lang-mismatch
title: Two different languages set for the same page
users: blind, low-vision
fix-by: development
effort: low
why: The code of the page names two languages for the same text. A screen reader or read-aloud tool that follows the wrong one reads an English page with German pronunciation, which is hard to understand.
fix:
- Remove `xml:lang` from the `<html>` element and keep `lang`. Normal HTML pages need only `lang`.
- Set `lang` to the language the page is written in.
- If the page is served as XHTML and needs both attributes, give both the same value.
wrong:
    <!DOCTYPE html>
    <html lang="en" xml:lang="de">
    <head><title>Opening hours | City Library</title></head>
    <body>
      <main><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body>
    </html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Opening hours | City Library</title></head>
    <body>
      <main><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body>
    </html>
check: Find the `<html>` tag in the page source. It should have one `lang` attribute with the language of the text, and no `xml:lang` with a different one.

## valid-lang
title: Foreign text marked with an unknown language code
users: blind, low-vision
fix-by: content, development
effort: low
why: Text in another language can be marked, so that a screen reader reads it with the right pronunciation. Here it is marked with a code that screen readers do not know, so the voice does not switch and the text is hard to understand.
fix:
- Replace the value of `lang` with a valid language code, for example `fr` instead of `french`.
- Use the code of the language, not of the country: `cs` for Czech, `ja` for Japanese, and `uk` for Ukrainian, not `cz`, `jp`, or `ua`.
- Write regional variants with a hyphen: `pt-BR`, not `pt_BR`.
- If the text is in the same language as the rest of the page, remove the `lang` attribute.
wrong:
    <p>The sign at our door says <span lang="french">Bienvenue chez nous</span>.</p>
right:
    <p>The sign at our door says <span lang="fr">Bienvenue chez nous</span>.</p>
check: Search the page source for `lang=`. Is each value a language code such as `fr` or `pt-BR`, and does it match the marked text?

## bypass
title: No way to skip the repeated menu
users: keyboard, blind, motor
fix-by: development
effort: medium
why: People who use a keyboard or a screen reader start at the top of every page. Without headings, a marked main area, or a skip link, they have to go through the logo and the whole menu again before they reach the text.
fix:
- Wrap the content of the page in one `<main>` element in the page template. Screen readers have a shortcut that jumps to it.
- Mark the headings of the page as real headings, `<h1>` for the main one and `<h2>` for sections. Screen reader users jump between them.
- Add a skip link as the first link of the page: `<a href="#content">Skip to content</a>`, with `id="content"` on `<main>`. It helps people who use a keyboard without a screen reader.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Opening hours | City Library</title></head>
    <body>
      <nav><a href="/">Home</a> <a href="/books">Books</a> <a href="/events">Events</a></nav>
      <div><b>Opening hours</b><p>Open daily from 9 am to 6 pm.</p></div>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Opening hours | City Library</title></head>
    <body>
      <p><a href="#content">Skip to content</a></p>
      <nav><a href="/">Home</a> <a href="/books">Books</a> <a href="/events">Events</a></nav>
      <main id="content"><h1>Opening hours</h1><p>Open daily from 9 am to 6 pm.</p></main>
    </body></html>
check: Load the page and press Tab, then Enter: a skip link should take you past the menu. Then inspect the text of the page: is it inside a `<main>` element, under an `<h1>`?

## skip-link
title: Skip link that leads nowhere
users: keyboard, blind, motor
fix-by: development
effort: low
why: A skip link lets people who use a keyboard jump over the menu to the content. Here the place it points to is missing or hidden, so nothing happens and they still have to press Tab through the whole menu.
fix:
- Give the main content the `id` that the link points to. A link with `href="#content"` needs `<main id="content">`.
- If the content already has another `id`, change the `href` of the link to match it. Capital letters matter.
- If the target exists but is hidden, point the link to an element that is always visible, such as `<main>`.
wrong:
    <!DOCTYPE html>
    <html lang="en"><head><title>Prices | Riverside Clinic</title>
    <style>.skip { position: absolute; left: -9999px } .skip:focus { left: 0 }</style></head>
    <body>
      <a class="skip" href="#content">Skip to content</a>
      <nav><a href="/">Home</a> <a href="/doctors">Doctors</a></nav>
      <main><h1>Prices</h1><p>A first visit costs $80.</p></main>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en"><head><title>Prices | Riverside Clinic</title>
    <style>.skip { position: absolute; left: -9999px } .skip:focus { left: 0 }</style></head>
    <body>
      <a class="skip" href="#content">Skip to content</a>
      <nav><a href="/">Home</a> <a href="/doctors">Doctors</a></nav>
      <main id="content"><h1>Prices</h1><p>A first visit costs $80.</p></main>
    </body></html>
check: Load the page, press Tab until the skip link appears, then press Enter and Tab again. Is the focus now on the first link or button in the content?

## region
title: Content outside the marked areas of the page
users: blind
fix-by: development
effort: medium
why: Screen reader users jump between landmarks, the marked areas of a page such as the header, the menu, and the main content. Content that is in none of them is passed over, so these visitors may never learn that it exists.
fix:
- Move the content into the area it belongs to: `<header>`, `<nav>`, `<main>`, or `<footer>`.
- If most of the page is listed, the page has no main area. Wrap the content in one `<main>` element in the page template.
- Put side content, such as related articles or an offer, in an `<aside>` element.
- For a cookie notice or chat box that a script adds to the page, use a named section, for example `<section aria-label="Cookies">`.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Prices | Riverside Clinic</title></head>
    <body>
      <header><a href="/">Riverside Clinic</a></header>
      <p>The clinic is closed on December 24.</p>
      <main><h1>Prices</h1><p>A first visit costs $80.</p></main>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Prices | Riverside Clinic</title></head>
    <body>
      <header><a href="/">Riverside Clinic</a>
      <p>The clinic is closed on December 24.</p></header>
      <main><h1>Prices</h1><p>A first visit costs $80.</p></main>
    </body></html>
check: Right-click the content and choose Inspect. Is it inside a `<header>`, `<nav>`, `<main>`, `<aside>`, or `<footer>` element, or a `<section>` with an `aria-label`?

## landmark-one-main
title: Main content of the page not marked
users: blind
fix-by: development
effort: low
why: Screen readers have a shortcut that jumps straight to the main content. On this page nothing is marked as main content, so the shortcut does nothing and people have to listen to the header and the menu first.
fix:
- Put the content that belongs to this page in one `<main>` element. Leave the header, the menu, and the footer outside.
- If the template already has a wrapper such as `<div id="content">`, change that `<div>` to `<main>`.
- Do this once in the page template or theme, so that all pages get it.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Prices | Riverside Clinic</title></head>
    <body>
      <header><a href="/">Riverside Clinic</a></header>
      <div id="content"><h1>Prices</h1><p>A first visit costs $80.</p></div>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Prices | Riverside Clinic</title></head>
    <body>
      <header><a href="/">Riverside Clinic</a></header>
      <main id="content"><h1>Prices</h1><p>A first visit costs $80.</p></main>
    </body></html>
check: Right-click the main heading of the page and choose Inspect. Is it inside a `<main>` element that does not contain the menu or the footer?

## landmark-main-is-top-level
title: Main content nested inside another page area
users: blind
fix-by: development
effort: low
why: Screen readers list the areas of a page, such as header, menu, and main content. When the main content sits inside another area, it is presented as a part of that area, and people who look for it on its own can miss it.
fix:
- Move `<main>` out of the surrounding `<header>`, `<nav>`, `<aside>`, or `<footer>`, so that it stands next to it.
- Look for a missing closing tag, such as `</header>`. Without it, the browser puts everything that follows inside the header.
- If it stands inside another `<main>`, for example one from the theme and one from a page builder, remove the inner `<main>` tag and keep its content.
- If the outer element is only there for the layout, such as a `<section>` with an `aria-label`, change it to a `<div>` without `role` and `aria-label`.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Events | City Library</title></head>
    <body>
      <header><a href="/">City Library</a>
        <main><h1>Events</h1><p>Story time starts on Saturday at 10 am.</p></main>
      </header>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Events | City Library</title></head>
    <body>
      <header><a href="/">City Library</a></header>
      <main><h1>Events</h1><p>Story time starts on Saturday at 10 am.</p></main>
    </body></html>
check: Inspect `<main>` in the browser's developer tools and follow its parent elements up to `<body>`. They should all be plain `<div>` elements without a `role`.

## landmark-no-duplicate-main
title: More than one main content area
users: blind
fix-by: development
effort: low
why: Screen readers have a shortcut that jumps straight to the main content. With two main areas on a page, people cannot tell which one holds what they came for, and may miss a part of the content.
fix:
- Keep one `<main>` around all of the main content, and remove the others or change them to `<div>` or `<section>`.
- If both the theme and a page builder add a `<main>`, remove the inner one.
- If the page keeps several views in its code and shows one at a time, add the `hidden` attribute to all others.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>City pool | Riverside</title></head>
    <body>
      <main><h1>City pool</h1><p>Open daily from 6 am to 9 pm.</p></main>
      <main><h2>Prices</h2><p>Adults pay $6, children $3.</p></main>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>City pool | Riverside</title></head>
    <body>
      <main><h1>City pool</h1><p>Open daily from 6 am to 9 pm.</p>
      <h2>Prices</h2><p>Adults pay $6, children $3.</p></main>
    </body></html>
check: Open the developer tools and search the page for `<main` and for `role="main"`. Together, both searches should lead to one visible element.

## landmark-banner-is-top-level
title: Site header nested inside another page area
users: blind
fix-by: development
effort: low
why: Screen reader users jump to the site header to find the logo, the search, and the menu. When a header inside an article or another area is marked as the site header, they land in the wrong place.
fix:
- If the header belongs to an article or a section, remove `role="banner"`. A plain `<header>` is correct there.
- If it is the header of the whole site, move it out of `<main>` or the other area, so that it stands before the main content.
- If the header introduces the content inside a `<div role="main">`, change that `<div>` to `<main>`. A plain `<header>` is correct there too.
- If the outer element is only there for the layout, change it to a `<div>` without a `role`.
wrong:
    <article>
      <header role="banner"><h2>Flu shots start in October</h2></header>
      <p>Book your visit by phone or at the front desk.</p>
    </article>
right:
    <article>
      <header><h2>Flu shots start in October</h2></header>
      <p>Book your visit by phone or at the front desk.</p>
    </article>
check: Search the page source for `role="banner"`. It may only be on the header of the whole site, and that header may not be inside `<main>`, `<nav>`, or `<aside>`.

## landmark-no-duplicate-banner
title: More than one site header
users: blind
fix-by: development
effort: low
why: Screen reader users jump to the site header to find the logo, the search, and the menu. When a page has several, all of them are announced in the same way, and people have to try one after the other.
fix:
- Put everything at the top of the page in one `<header>`, for example the notice bar, the logo, and the menu.
- If one header is for phones and one for large screens, hide the unused one with `display: none`.
- Move a header that introduces the content of the page into `<main>`. There it no longer counts as the site header.
- If a `<div role="banner">` stands around the `<header>`, or a header in the content has `role="banner"`, remove that `role`. The `<header>` of the site does not need it.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Events | City Library</title></head>
    <body>
      <header><p>The library is closed on December 24.</p></header>
      <header><a href="/">City Library</a></header>
      <main><h1>Events</h1><p>Story time starts on Saturday at 10 am.</p></main>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Events | City Library</title></head>
    <body>
      <header><p>The library is closed on December 24.</p>
      <a href="/">City Library</a></header>
      <main><h1>Events</h1><p>Story time starts on Saturday at 10 am.</p></main>
    </body></html>
check: Search for `<header` and for `role="banner"` in the browser's developer tools. Only one visible element may have that `role` or be a `<header>` outside of `<main>`, `<article>`, and `<section>`.

## landmark-contentinfo-is-top-level
title: Site footer nested inside another page area
users: blind
fix-by: development
effort: low
why: Screen reader users jump to the site footer to find contact details, opening hours, and terms. When it sits inside another area, it is presented as a part of that area, and people can miss it or take it for the end of an article.
fix:
- Move the footer of the site out of `<main>`, so that it comes after `</main>`.
- If the footer belongs to an article, for example with the author and the date, remove `role="contentinfo"`. A plain `<footer>` is correct there.
- If the footer closes the content inside a `<div role="main">`, change that `<div>` to `<main>`. A plain `<footer>` is correct there too.
- If the outer element is only there for the layout, change it to a `<div>` without a `role`.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Contact | Riverside Clinic</title></head>
    <body>
      <main><h1>Contact</h1><p>Call us on weekdays from 8 am to 4 pm.</p>
      <footer role="contentinfo">Riverside Clinic, 12 Mill Street</footer></main>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Contact | Riverside Clinic</title></head>
    <body>
      <main><h1>Contact</h1><p>Call us on weekdays from 8 am to 4 pm.</p></main>
      <footer role="contentinfo">Riverside Clinic, 12 Mill Street</footer>
    </body></html>
check: Right-click the site footer and choose Inspect. It should come after `<main>`, not inside `<main>`, `<nav>`, or `<aside>`.

## landmark-no-duplicate-contentinfo
title: More than one site footer
users: blind
fix-by: development
effort: low
why: Screen reader users jump to the site footer to find contact details, opening hours, and terms. When a page has several, all of them are announced in the same way, and people have to try one after the other.
fix:
- Put everything at the bottom of the page in one `<footer>`, for example the address, the links, and the copyright line. Use `<div>` for its parts.
- If one footer is for phones and one for large screens, hide the unused one with `display: none`.
- Move a footer that belongs to an article, with the author or the date, inside that `<article>`. There it no longer counts as the site footer.
- If a `<div role="contentinfo">` stands around the `<footer>`, or a footer in the content has `role="contentinfo"`, remove that `role`. The `<footer>` of the site does not need it.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Contact | Riverside Clinic</title></head>
    <body>
      <main><h1>Contact</h1><p>Call us on weekdays from 8 am to 4 pm.</p></main>
      <footer><p>12 Mill Street, open daily</p></footer>
      <footer><p>Copyright 2026 Riverside Clinic</p></footer>
    </body></html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Contact | Riverside Clinic</title></head>
    <body>
      <main><h1>Contact</h1><p>Call us on weekdays from 8 am to 4 pm.</p></main>
      <footer><p>12 Mill Street, open daily</p>
      <p>Copyright 2026 Riverside Clinic</p></footer>
    </body></html>
check: Search for `<footer` and for `role="contentinfo"` in the browser's developer tools. Only one visible element may have that `role` or be a `<footer>` outside of `<main>`, `<article>`, and `<section>`.

## landmark-unique
title: Menus or page areas that sound the same
users: blind
fix-by: development
effort: low
why: Screen readers can list the areas of a page by type and name. When two menus have no name, the list says "navigation" twice, and people have to go into each one to find the menu they need.
fix:
- Give each area of the same type its own short name, for example `<nav aria-label="Main">` and `<nav aria-label="Footer">`.
- Leave the type out of the name. Screen readers add "navigation" by themselves.
- If the area has a visible heading, use it as the name: `aria-labelledby` with the `id` of that heading.
- If one menu is for phones and one for large screens, hide the unused one with `display: none`.
- If the page has two site headers, two site footers, or two `<main>` elements, merge them instead of naming them.
wrong:
    <nav><a href="/">Home</a> <a href="/sports">Sports</a></nav>
    <p>The city pool opens again on May 2.</p>
    <nav><a href="/pool/prices">Prices</a> <a href="/pool/hours">Opening hours</a></nav>
right:
    <nav aria-label="Breadcrumb"><a href="/">Home</a> <a href="/sports">Sports</a></nav>
    <p>The city pool opens again on May 2.</p>
    <nav aria-label="City pool"><a href="/pool/prices">Prices</a> <a href="/pool/hours">Opening hours</a></nav>
check: Write down the `aria-label` of each `<nav>` and `<aside>` on the page. Would someone who hears only these names know which one is which?

## page-has-heading-one
title: Page without a main heading
users: blind, low-vision, cognitive
fix-by: content, development
effort: low
why: Many screen reader users go to the main heading first, to check that they are on the right page and to start reading there. Without one, they have to listen from the top until they find out what the page is about.
fix:
- Mark the heading that names the topic of the page as `<h1>`. In a CMS editor, choose the style "Heading 1".
- In many CMSs the page title field becomes the `<h1>`. Check that the title is filled in and not turned off for this page.
- If the title of the page is an `<h2>` or large bold text, change the element to `<h1>` and keep its look with CSS.
- On a homepage without a visible title, use the name of the site or its main slogan as the `<h1>`.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Prices | Riverside Clinic</title></head>
    <body>
      <main><h2>Prices</h2><p>A first visit costs $80.</p></main>
    </body>
    </html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Prices | Riverside Clinic</title></head>
    <body>
      <main><h1>Prices</h1><p>A first visit costs $80.</p></main>
    </body>
    </html>
check: Right-click the title you see on the page and choose Inspect. Is it an `<h1>` element?

## heading-order
title: Headings that skip a level
users: blind, cognitive
fix-by: content, development
effort: low
why: Screen reader users move through a page by its headings, and the level of a heading tells them what it belongs to. When a level 2 heading is followed by level 4, it sounds as if a section is missing, and they go back to look for it.
fix:
- Change the heading to the next level down: after an `<h2>`, use `<h3>` instead of `<h4>`. In a CMS editor, choose "Heading 3".
- Choose the level by the structure of the text, not by its size. Set the size in the design (CSS).
- If the text is not a heading of anything, such as a slogan or a price, use a normal paragraph and style it.
- If a card or widget always prints the same level, add a setting so that the level can fit the place where it is used.
wrong:
    <h2>Plan your visit</h2>
    <h4>Parking</h4>
    <p>Parking behind the museum is free for two hours.</p>
right:
    <h2>Plan your visit</h2>
    <h3>Parking</h3>
    <p>Parking behind the museum is free for two hours.</p>
check: Read only the headings with their levels, like a table of contents. Going deeper, does the level always change by one step?

## empty-heading
title: Headings without text
users: blind
fix-by: content, development
effort: low
why: Screen reader users jump from heading to heading to find their way around. An empty one is announced as a heading with nothing after it, so people wonder what they are missing and lose time looking for it.
fix:
- Delete the empty heading. In a CMS editor, it is often a blank line with a heading style.
- If a title belongs there, write it.
- If the heading contains only an image, describe the image in its `alt` attribute.
- If the text comes from an optional field, let the template leave out the whole heading when the field is empty.
- If the heading was used to add space, use a margin in CSS instead.
wrong:
    <h2></h2>
    <p>Adults pay $12. Children under 6 enter for free.</p>
right:
    <h2>Ticket prices</h2>
    <p>Adults pay $12. Children under 6 enter for free.</p>
check: Open the page in your editor and look at the blank lines. Is the style of any of them set to a heading?

## list
title: Lists with content outside of their items
users: blind
fix-by: development
effort: low
why: Screen readers say how many items a list has and let people move from one to the next. When other content stands between the items, the count can be wrong and people can miss that content.
fix:
- Put everything that stands directly inside `<ul>` or `<ol>` into an `<li>` element.
- Move a heading or an introduction out of the list and place it before the `<ul>` or `<ol>`.
- If a `<div>` stands around the items for the layout, remove it and style the `<ul>` or the `<li>` elements.
- Put a list inside another list into the `<li>` it belongs to.
- If an `<li>` has a `role`, such as `role="button"`, remove it and put a real `<button>` inside the `<li>`.
wrong:
    <ul>
      <h2>What to bring</h2>
      <li>Insurance card</li>
      <li>List of your medications</li>
    </ul>
right:
    <h2>What to bring</h2>
    <ul>
      <li>Insurance card</li>
      <li>List of your medications</li>
    </ul>
check: Inspect the list in the browser's developer tools. Is every element directly inside the `<ul>` or `<ol>` an `<li>`?

## listitem
title: List items without a list around them
users: blind
fix-by: development
effort: low
why: Screen readers say how many items a list has and which one you are on. Items without a list around them are read as loose text, so people do not hear that they belong together or how many there are.
fix:
- Put the `<li>` elements in a `<ul>`, or in an `<ol>` if their order matters.
- If a `<div>` stands between the `<ul>` and its `<li>` elements, remove the `<div>`.
- If the `<ul>` or `<ol>` has a `role` but is a normal list, remove the `role`.
- If the text is not part of a list, use `<p>` or `<div>` instead of `<li>`.
wrong:
    <div class="services">
      <li>Vaccinations</li>
      <li>Blood tests</li>
      <li>X-rays</li>
    </div>
right:
    <ul class="services">
      <li>Vaccinations</li>
      <li>Blood tests</li>
      <li>X-rays</li>
    </ul>
check: Inspect an item in the browser's developer tools. Is the element directly around the `<li>` a `<ul>` or an `<ol>`?

## definition-list
title: Lists of terms and descriptions with a broken structure
users: blind
fix-by: development
effort: low
why: A list of terms and descriptions tells screen reader users what belongs together, such as a day and its opening hours. When a part is missing or other content stands in between, the pairs fall apart and the list is hard to follow.
fix:
- Keep only `<dt>` (the term) and `<dd>` (its description) inside the `<dl>`. For the layout, you may put a `<div>` around each pair.
- Write each term before its description: first `<dt>`, then `<dd>`.
- Move headings and paragraphs out of the `<dl>`, or into the `<dd>` they belong to.
- If the content has no pairs of terms and descriptions, use a `<ul>` or normal paragraphs.
wrong:
    <dl>
      <h2>Opening hours</h2>
      <dt>Monday to Friday</dt><dd>8 am to 5 pm</dd>
      <dt>Saturday</dt><dd>9 am to noon</dd>
    </dl>
right:
    <h2>Opening hours</h2>
    <dl>
      <dt>Monday to Friday</dt><dd>8 am to 5 pm</dd>
      <dt>Saturday</dt><dd>9 am to noon</dd>
    </dl>
check: Inspect the `<dl>` in the browser's developer tools. Does it contain only `<dt>` elements, each followed by its `<dd>`, with at most a `<div>` around each pair?

## dlitem
title: Terms and descriptions without a list around them
users: blind
fix-by: development
effort: low
why: Pairs such as "Phone" and the number can be marked as a list, so that screen reader users hear what belongs together. Without the list around them, the pairs are read as loose text and the connection is lost.
fix:
- Put the `<dt>` and `<dd>` elements in a `<dl>` element.
- Use at most one `<div>` between the `<dl>` and each pair. Remove any other wrapper.
- If the `<dl>` has a `role`, remove it.
- If `<dt>` or `<dd>` was chosen only for its look, use `<p>` and set the look with CSS.
wrong:
    <div class="contact">
      <dt>Phone</dt><dd>555 0134</dd>
      <dt>Address</dt><dd>12 Mill Street</dd>
    </div>
right:
    <dl class="contact">
      <dt>Phone</dt><dd>555 0134</dd>
      <dt>Address</dt><dd>12 Mill Street</dd>
    </dl>
check: Inspect a term in the browser's developer tools. Is there a `<dl>` around it, with at most one `<div>` in between?

## frame-title
title: Embedded content without a name
users: blind
fix-by: content, development
effort: low
why: Maps, videos, and forms from other services are embedded in frames, small pages inside the page. Without a name, a screen reader says only "frame" or reads a web address, and people have to go inside to find out what it is.
fix:
- Add a `title` attribute to the `<iframe>` that says what is inside, for example `title="Map of our store in Denver"`.
- In a CMS, look for a title field in the settings of the embed block, or add the `title` to the embed code you paste.
- Name the content, not the technology: "Booking calendar", not "iframe" or "widget".
- If the frame has nothing for visitors, for example a tracking code, add the `hidden` attribute to it.
wrong:
    <iframe src="map.html" width="400" height="200"></iframe>
right:
    <iframe src="map.html" width="400" height="200" title="Map of our store in Denver"></iframe>
check: Read only the `title` of the `<iframe>`. Would someone who cannot see the frame know what is inside?

## frame-title-unique
title: Several embedded frames with the same name
users: blind
fix-by: content, development
effort: low
why: Screen reader users decide by its name whether to open embedded content such as a map or a video. When several have the same name, such as "Map", people have to go into each one to find the one they need.
fix:
- Give each `<iframe>` a `title` that names its own content, for example "Map of our store in Denver" and "Map of our store in Boulder".
- If a template or plugin writes the same title every time, let it insert the name of the video, the place, or the form.
- If two frames show the same content, remove one of them. If both have to stay, the same title is fine.
wrong:
    <iframe src="denver.html" width="400" height="200" title="Map"></iframe>
    <iframe src="boulder.html" width="400" height="200" title="Map"></iframe>
right:
    <iframe src="denver.html" width="400" height="200" title="Map of our store in Denver"></iframe>
    <iframe src="boulder.html" width="400" height="200" title="Map of our store in Boulder"></iframe>
check: Write down the `title` of each `<iframe>` on the page. Can you tell from these names alone which frame shows what?

## frame-focusable-content
title: Embedded content that the keyboard cannot reach
users: keyboard, motor, blind
fix-by: development
effort: low
why: The embedded frame contains links, buttons, or form fields, but the Tab key skips all of them. People who cannot use a mouse see the content and have no way to use it.
fix:
- Remove `tabindex="-1"` from the `<iframe>` element. If the embed code comes from another service or a plugin, remove it there.
- If the frame is meant to be out of use for now, for example in a closed panel, hide it with the `hidden` attribute until the panel opens.
- If the frame only works in the background and visitors never use the links or buttons in it, add the `hidden` attribute to it.
wrong:
    <iframe tabindex="-1" title="Choose a visit time" width="400" height="200"
      srcdoc="<p>Free visits:</p><button>Monday, 9 am</button>"></iframe>
right:
    <iframe title="Choose a visit time" width="400" height="200"
      srcdoc="<p>Free visits:</p><button>Monday, 9 am</button>"></iframe>
check: Click above the frame and press Tab several times. Does the focus move into the frame and reach each link, button, and field in it?

## empty-table-header
title: Table headers without text
users: blind
fix-by: content, development
effort: low
why: Screen readers read the header of a column or row together with its values. This header is empty, so blind visitors hear the values alone and have to guess what they mean.
fix:
- Write into the header cell what its column or row contains, for example "Department" or "Actions".
- If the empty cell in the top left corner is not a header at all, change it from `<th>` to `<td>`.
- If the header shows only an icon, describe its meaning in the `alt` attribute of the image, for example `alt="Price"`.
- If the text should not be visible, keep it in the cell and hide it with a CSS class for screen reader text. Do not use `display: none`, because screen readers skip that too.
wrong:
    <table>
      <tr><th></th><th>Monday</th><th>Tuesday</th></tr>
      <tr><th>Dentist</th><td>8 am to 4 pm</td><td>9 am to 5 pm</td></tr>
      <tr><th>Eye clinic</th><td>9 am to 1 pm</td><td>Closed</td></tr>
    </table>
right:
    <table>
      <tr><th>Department</th><th>Monday</th><th>Tuesday</th></tr>
      <tr><th>Dentist</th><td>8 am to 4 pm</td><td>9 am to 5 pm</td></tr>
      <tr><th>Eye clinic</th><td>9 am to 1 pm</td><td>Closed</td></tr>
    </table>
check: Read only the header cells of the table. Do they tell you what each column and each row contains?

## scope-attr-valid
title: Table headers marked in the wrong way
users: blind
fix-by: development, content
effort: low
why: The `scope` attribute tells screen readers whether a header belongs to its column or its row. Here it has an unknown value or is on a normal cell, so blind visitors may hear the wrong header with a value, or none.
fix:
- Write `scope="col"` for the header of a column and `scope="row"` for the header of a row. Values such as `column` do not work.
- Use `scope` only on header cells. If the cell is a header, change it from `<td>` to `<th>`.
- If the cell contains a normal value, remove `scope` from it.
wrong:
    <table>
      <tr><th scope="column">Room</th><th scope="column">Price per night</th></tr>
      <tr><td scope="row">Single</td><td>$80</td></tr>
      <tr><td scope="row">Double</td><td>$120</td></tr>
    </table>
right:
    <table>
      <tr><th scope="col">Room</th><th scope="col">Price per night</th></tr>
      <tr><th scope="row">Single</th><td>$80</td></tr>
      <tr><th scope="row">Double</th><td>$120</td></tr>
    </table>
check: Search the page source for `scope=`. Is it always on a `<th>`, with `col` above the values and `row` next to them?

## table-duplicate-name
title: Table title given twice
users: blind
fix-by: content, development
effort: low
why: This table has the same text as its visible title and as its hidden summary. Screen readers can read both, so blind visitors hear the same words twice and learn nothing new.
fix:
- Remove the `summary` attribute and keep the visible title in `<caption>`. The attribute is outdated.
- In a CMS editor, open the table properties, empty the field "Summary" and keep the field "Caption".
- If the table needs an explanation, write it as normal text above the table. Then all visitors can read it.
wrong:
    <table summary="Ticket prices">
      <caption>Ticket prices</caption>
      <tr><th>Adults</th><td>$12</td></tr>
      <tr><th>Children</th><td>$6</td></tr>
    </table>
right:
    <table>
      <caption>Ticket prices</caption>
      <tr><th>Adults</th><td>$12</td></tr>
      <tr><th>Children</th><td>$6</td></tr>
    </table>
check: Search the page source for `summary=`. No table should have a summary with the same text as its `<caption>`.

## td-headers-attr
title: Table cells linked to the wrong headers
users: blind
fix-by: development
effort: low
why: Each cell can name the headers that a screen reader reads with it. This one names a header that is not in the table, or a cell that is not a header. Blind visitors hear the value with no explanation or with a wrong one.
fix:
- In a table with one row or one column of headers, remove all `headers` attributes. The `<th>` cells are enough.
- In a complex table, every word in `headers` has to match the `id` of a `<th>` in the same table. Look for typing errors and for tables copied from another page.
- If the `id` is on a `<td>` that serves as a header, change that cell to `<th>`.
- Remove a `headers` attribute that is empty, and remove the cell's own `id` from its `headers` attribute.
wrong:
    <table>
      <tr><th id="adult">Adults</th><th id="child">Children</th></tr>
      <tr><td headers="adults">$12</td><td headers="child">$6</td></tr>
    </table>
right:
    <table>
      <tr><th id="adult">Adults</th><th id="child">Children</th></tr>
      <tr><td headers="adult">$12</td><td headers="child">$6</td></tr>
    </table>
check: In the page source, take each word in a `headers` attribute. Is there a `<th>` with exactly this `id` in the same table?

## th-has-data-cells
title: Table headers that belong to no values
users: blind
fix-by: content, development
effort: low
why: Screen readers read a header together with its values. No values belong to this header, often because all cells of the table are marked as headers. Blind visitors then cannot tell which value belongs to which header.
fix:
- Use `<th>` only for headers and change all cells with values to `<td>`. In a CMS editor, set the cell type of these cells back to a normal cell.
- If you used `<th>` to get bold text, use `<td>` and make the text bold with CSS.
- Check the `scope` attribute: `col` is for a header above its values, `row` is for a header next to them.
- If a script keeps the headers in a table of their own so that they stay in view, put them back into the table with the values and use `position: sticky` on them instead.
- If the column or row really has no values, delete it.
wrong:
    <table>
      <tr><th>Course</th><th>Starts on</th></tr>
      <tr><th>Yoga</th><th>March 3</th></tr>
      <tr><th>Swimming</th><th>March 10</th></tr>
    </table>
right:
    <table>
      <tr><th>Course</th><th>Starts on</th></tr>
      <tr><td>Yoga</td><td>March 3</td></tr>
      <tr><td>Swimming</td><td>March 10</td></tr>
    </table>
check: Look at each header cell in the page source. Is there at least one `<td>` below it or next to it that it describes?

## table-without-headers
title: Tables without header cells
criteria: 1.3.1
users: blind
fix-by: content, development
effort: low
why: Sighted visitors see at a glance that the first row or column explains the values. Screen readers cannot tell, so blind visitors hear values such as "$40" without learning what they stand for.
fix:
- Change the cells of the header row from `<td>` to `<th>`. If the headers are in the first column, change those cells instead.
- In a CMS editor, open the table settings and turn on the option for a header row or header column.
- If both the first row and the first column are headers, add `scope="col"` to the cells in the row and `scope="row"` to the cells in the column.
- If the table contains no data and only places content side by side, use CSS for the layout or add `role="presentation"` to the `<table>`.
wrong:
    <table>
      <tr><td>Treatment</td><td>Price</td></tr>
      <tr><td>Dental check</td><td>$40</td></tr>
      <tr><td>Teeth cleaning</td><td>$65</td></tr>
    </table>
right:
    <table>
      <tr><th>Treatment</th><th>Price</th></tr>
      <tr><td>Dental check</td><td>$40</td></tr>
      <tr><td>Teeth cleaning</td><td>$65</td></tr>
    </table>
check: Right-click a column title in the table and choose Inspect. Is it a `<th>` cell and not a `<td>`?

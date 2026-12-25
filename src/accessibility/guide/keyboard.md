## focus-not-visible
title: Keyboard users cannot see where they are on the page
criteria: 2.4.7
users: keyboard, motor, low-vision
fix-by: design, development
effort: low
why: People who cannot use a mouse move from link to link with the Tab key. When they reach this element, nothing on the screen changes. They do not know where they are or what the Enter key will open.
fix:
- Remove `outline: none` or `outline: 0` from the style of the element. The browser then draws its own frame around it.
- For a frame in your own design, set an `outline` with `:focus-visible`. It appears for keyboard users, but not after a click on a link or button.
- Choose a color for the frame that stands out clearly from the background around it.
- If a drawn checkbox hides the real one, put the frame on the drawn one, for example with `input:focus-visible + label`.
wrong:
    <style>.pay:focus { outline: none }</style>
    <a class="pay" href="/checkout">Go to checkout</a>
right:
    <style>.pay:focus-visible { outline: 3px solid #0b4f9e; outline-offset: 2px }</style>
    <a class="pay" href="/checkout">Go to checkout</a>
check: Click into the address bar of the browser and press Tab again and again. Can you see at every step which element is active?

## focus-obscured
title: Fixed bar hides links or buttons from keyboard users
criteria: 2.4.11
users: keyboard, motor, low-vision
fix-by: design, development
effort: medium
why: People who move through the page with the Tab key reach this element, but a header, cookie bar or chat button covers it completely. They cannot see what they are about to open.
fix:
- Set `scroll-padding-top` on `html` to the height of a bar at the top, or `scroll-padding-bottom` for a bar at the bottom. The browser then scrolls active elements clear of it.
- If the bar has `position: fixed`, add the same amount of `padding` to `body`, so that nothing at the start or end of the page lies under it.
- On small screens, let the bar scroll away with the page: use `position: static` instead of `fixed` or `sticky`.
- Show a cookie notice as a normal part of the page above the header, not on top of other content.
wrong:
    <!DOCTYPE html><html lang="en">
    <head><title>City library</title></head>
    <body>
      <section aria-label="Cookies" style="position: fixed; top: 0; left: 0; right: 0; height: 80px; background: #fff">We use cookies. <button>OK</button></section>
      <header><a href="/">City library</a></header>
      <main><h1>Opening hours</h1></main>
    </body>
    </html>
right:
    <!DOCTYPE html><html lang="en">
    <head><title>City library</title></head>
    <body style="padding-top: 90px">
      <section aria-label="Cookies" style="position: fixed; top: 0; left: 0; right: 0; height: 80px; background: #fff">We use cookies. <button>OK</button></section>
      <header><a href="/">City library</a></header>
      <main><h1>Opening hours</h1></main>
    </body>
    </html>
check: Leave the bar open and press Tab from the top of the page to its end. Can you see each link and button when you reach it?

## keyboard-trap
title: Keyboard users get stuck in an element
criteria: 2.1.2
users: keyboard, blind, motor
fix-by: development
effort: medium
why: People who use only the keyboard get into this element with the Tab key, but not out of it again. They cannot reach the rest of the page, and often have to close it and give up.
fix:
- Let the Tab key do its normal job: remove the script that catches it, usually a `keydown` handler with `event.preventDefault()`.
- If the script needs some keys, such as the arrow keys, call `preventDefault()` only for those and never for Tab.
- If an editor needs Tab to indent text, let the Escape key release it and explain this next to the field.
- Do not send people back to a field by script because their entry is wrong. Show an error message at the field instead.
- If the element comes from another company, such as a chat or a player, update it or replace it.
wrong:
    <label for="note">Message to the doctor</label>
    <textarea id="note" onkeydown="if (event.key === 'Tab') { event.preventDefault(); this.value += '  ' }"></textarea>
right:
    <label for="note">Message to the doctor</label>
    <textarea id="note"></textarea>
check: Click into the element and press Tab several times, then do the same with Shift + Tab. Do you leave the element in both directions?

## mouse-only-control
title: Clickable elements that work only with a mouse
criteria: 2.1.1
users: keyboard, blind, motor, voice-control
fix-by: development
effort: medium
why: This element looks or acts like a button or link, but the Tab key skips it. People who cannot use a mouse have no way to reach it, and screen readers do not announce it as something to press.
fix:
- If it starts an action on the page, use a `<button type="button">` instead of a `<div>` or `<span>`.
- If it opens a page, use a link with an address: `<a href="/prices">`. An `<a>` without `href` cannot be reached with the keyboard either.
- Give the new button the old look with CSS, but keep the frame it shows when it is reached with the Tab key.
- If nothing happens on a click, remove `cursor: pointer` and `onclick`. The hand cursor promises something that is not there.
wrong:
    <div onclick="addToCart()">Add to cart</div>
right:
    <button type="button" onclick="addToCart()">Add to cart</button>
check: Put the mouse aside and press Tab until you reach the element. Does the Enter key do the same as a click?

## scrollable-region-focusable
title: Scrolling areas that need a mouse
users: keyboard, motor
fix-by: development
effort: low
why: This area shows only a part of its content. Keyboard users have to move into it with the Tab key before the arrow keys scroll it. Some browsers, such as Safari, do not allow that here, so the rest stays hidden from them.
fix:
- Add `tabindex="0"` to the element that scrolls. Give it a name for screen readers with `role="region"` and `aria-label`.
- If there is enough room, remove the fixed height, so that all content is visible and nothing has to scroll.
- If the area contains links or buttons with `tabindex="-1"`, remove that attribute from at least one of them. The keyboard can then get into the area.
wrong:
    <div style="height: 80px; overflow: auto">
      <p>You can return items within 30 days.</p>
      <p>Send them back in the original box.</p>
      <p>We refund the price within 5 days.</p>
    </div>
right:
    <div style="height: 80px; overflow: auto" tabindex="0" role="region" aria-label="Return conditions">
      <p>You can return items within 30 days.</p>
      <p>Send them back in the original box.</p>
      <p>We refund the price within 5 days.</p>
    </div>
check: Press Tab until you reach the area, if possible in Safari, because other browsers may let you in anyway. Does the down arrow key scroll its content?

## tabindex
title: Tab key jumps through the page in an unexpected order
users: keyboard, blind, motor
fix-by: development
effort: low
why: A number above zero in the `tabindex` attribute puts an element ahead of everything else on the page. People who use the Tab key jump to the middle of the page and back to the top, and lose track of where they are.
fix:
- Remove `tabindex` from links, buttons and form fields. The Tab key then follows the order of the HTML code.
- If that order is wrong, move the elements in the HTML code into the order in which people should read them.
- If a custom element has to be reachable with the Tab key, use `tabindex="0"`. If only a script moves people to it, use `tabindex="-1"`.
wrong:
    <label for="email">Email for our newsletter</label>
    <input id="email" type="email" autocomplete="email" tabindex="1">
    <button type="button" tabindex="2">Subscribe</button>
right:
    <label for="email">Email for our newsletter</label>
    <input id="email" type="email" autocomplete="email">
    <button type="button">Subscribe</button>
check: Press Tab from the top of the page. Do you move through it in the order in which you would read it?

## accesskeys
title: Same keyboard shortcut used more than once
users: keyboard, blind, motor
fix-by: development
effort: low
why: The shortcut should open one certain link or button. Here several elements share the same key, so the browser opens the wrong one or only jumps between them, and people cannot rely on the shortcut.
fix:
- Use each letter or digit in only one `accesskey` attribute on the page.
- If the same link appears twice, for example in the header and the footer, keep `accesskey` only on the first one.
- If your website does not tell visitors about these shortcuts, remove all `accesskey` attributes. Many of them collide with shortcuts of browsers and screen readers.
wrong:
    <a href="/search" accesskey="s">Search</a>
    <a href="/sitemap" accesskey="s">Site map</a>
right:
    <a href="/search" accesskey="s">Search</a>
    <a href="/sitemap" accesskey="m">Site map</a>
check: Open the page source and search for `accesskey=`. Does each letter or digit appear only once?

## server-side-image-map
title: Image with clickable areas that need a mouse
users: keyboard, blind, motor
fix-by: development
effort: medium
why: The website uses the exact position of the mouse click to decide which page to open. People who use a keyboard or a screen reader cannot click on a position, so they cannot choose any of the places in the image.
fix:
- Remove `ismap` from the image, and remove the `<a>` around it. Add `usemap` and a `<map>` with one `<area>` for each place that can be clicked.
- Give each `<area>` an `href` with its address and an `alt` text that says where it leads.
- Or remove the clickable areas and put a list of normal links next to the image. This also works better on phones.
- If every click on the image opens the same page, remove only `ismap` and keep the link around the image.
wrong:
    <a href="/branches"><img src="map.png" alt="Map of our branches" width="280" height="140" ismap></a>
right:
    <img src="map.png" alt="Map of our branches" width="280" height="140" usemap="#branches">
    <map name="branches">
      <area shape="rect" coords="0,0,140,140" href="/branches/west" alt="West branch">
      <area shape="rect" coords="140,0,280,140" href="/branches/east" alt="East branch">
    </map>
check: Put the mouse aside and press Tab. Can you reach every place in the image and open it with the Enter key?

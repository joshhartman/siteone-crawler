## color-contrast
title: Text with too little contrast
users: low-vision, color-blind
fix-by: design, development
effort: medium
why: The text and its background are too similar in brightness. People with low vision cannot read it or have to strain, and in bright sunlight on a phone it disappears for everyone.
fix:
- Make the text darker or the background lighter until the contrast ratio, the difference in brightness, is at least 4.5 to 1. On a dark background, make the text lighter.
- Large text needs a ratio of only 3 to 1. Large means at least 24 pixels, or at least 18.66 pixels in bold.
- Change the color in your style sheet or theme settings, not on single elements. That fixes every place with the same color at once.
- If the text is on a photo or a gradient, put a solid background color directly behind the text.
wrong:
    <p style="color: #999999">Delivery takes 2 to 4 working days.</p>
right:
    <p style="color: #595959">Delivery takes 2 to 4 working days.</p>
check: In Chrome, right-click the text, choose Inspect and click the small color square next to `color`. The color picker shows the contrast ratio.

## link-in-text-block
title: Links in text recognizable only by their color
users: color-blind, low-vision
fix-by: design, development
effort: low
why: The link looks like the words around it, apart from a slightly different color. People who do not see colors well read past it and never learn that there is something to click.
fix:
- Underline links inside running text with `text-decoration: underline`. Visitors recognize this fastest.
- If an underline does not fit your design, give the link another permanent sign, such as a `border-bottom`.
- Do not show the sign only when the mouse is over the link. Visitors have to see the link before they can point at it.
- Menus and lists of links can stay without underlines. This is only about links between other words.
wrong:
    <p>Read our <a href="/returns" style="color: #0b4f9e; text-decoration: none">return policy</a> before you send an item back.</p>
right:
    <p>Read our <a href="/returns" style="color: #0b4f9e; text-decoration: underline">return policy</a> before you send an item back.</p>
check: Take a screenshot of the page and turn it into a black and white picture. Can you still find every link in the text?

## target-size
title: Links or buttons too small and too close together
users: motor, low-vision
fix-by: design, development
effort: medium
why: People with shaky hands or limited control of their movements hit the wrong link or button and trigger something they did not want. On a phone this happens to everyone.
fix:
- Make each link or button at least 24 by 24 pixels. On touch screens, 44 by 44 is better. Add `padding` to the link or button itself, so that the added area is clickable too. For a link, also set `display: inline-block`.
- If they have to stay small, add space with `margin` or `gap`: 24 pixels from center to center, and 12 pixels from the center of a small one to the edge of a larger one next to it.
- If another element covers part of the link or button, move one of the two.
- Links inside a sentence do not have to be larger.
wrong:
    <style>.pages a { display: inline-block; padding: 0 2px }</style>
    <nav class="pages" aria-label="Result pages">
      <a href="/shoes?page=1">1</a>
      <a href="/shoes?page=2">2</a>
      <a href="/shoes?page=3">3</a>
    </nav>
right:
    <style>.pages a { display: inline-block; padding: 8px 12px }</style>
    <nav class="pages" aria-label="Result pages">
      <a href="/shoes?page=1">1</a>
      <a href="/shoes?page=2">2</a>
      <a href="/shoes?page=3">3</a>
    </nav>
check: Open the page on a phone and tap the small links and buttons with your thumb. Do you hit the right one every time?

## meta-viewport
title: Zooming blocked on phones
users: low-vision
fix-by: development
effort: low
why: People with low vision spread two fingers on the screen to make text larger. This page tells the browser not to allow that, so on many phones the text stays too small to read.
fix:
- Remove `user-scalable=no` and `maximum-scale` from the tag `<meta name="viewport">`. The value `width=device-width, initial-scale=1` is all you need.
- Look for the tag in the header template or the theme settings of your website. One change there usually fixes all pages.
- If zooming was blocked because iPhones enlarge the page when someone taps a form field, set the font size of the fields to at least 16 pixels instead.
- If zooming disturbs one element, such as a map, set the CSS property `touch-action` on that element only.
wrong:
    <!DOCTYPE html><html lang="en">
      <head>
        <title>City library</title>
        <meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no">
      </head>
      <body><main><h1>Opening hours</h1></main></body>
    </html>
right:
    <!DOCTYPE html><html lang="en">
      <head>
        <title>City library</title>
        <meta name="viewport" content="width=device-width, initial-scale=1">
      </head>
      <body><main><h1>Opening hours</h1></main></body>
    </html>
check: Open the page on an Android phone (Safari on an iPhone ignores the block) and spread two fingers on the text. Does it grow to at least twice its size?

## meta-viewport-large
title: Zooming on phones stops too early
users: low-vision
fix-by: development
effort: low
why: Some people with low vision need text four or five times larger than usual. This page stops the zoom before that point, so small print and details in pictures stay unreadable for them.
fix:
- Remove `maximum-scale` from the tag `<meta name="viewport">`. The browser then uses its own, higher limit.
- If you need a limit, set it to 5 or more: `maximum-scale=5`.
- Look for the tag in the header template or the theme settings of your website. One change there usually fixes all pages.
wrong:
    <!DOCTYPE html><html lang="en">
      <head>
        <title>City library</title>
        <meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=3">
      </head>
      <body><main><h1>Opening hours</h1></main></body>
    </html>
right:
    <!DOCTYPE html><html lang="en">
      <head>
        <title>City library</title>
        <meta name="viewport" content="width=device-width, initial-scale=1">
      </head>
      <body><main><h1>Opening hours</h1></main></body>
    </html>
check: Open the page on an Android phone (Safari on an iPhone ignores the limit) and spread two fingers on the text several times. Does it grow to about five times its size?

## avoid-inline-spacing
title: Text spacing that visitors cannot change
users: low-vision, cognitive
fix-by: content, development
effort: low
why: Some people with dyslexia or low vision use a browser extension to add space between letters, words and lines. The spacing of this text is locked in the page, so their setting has no effect and the text stays hard to read.
fix:
- Remove `!important` after `letter-spacing`, `word-spacing` and `line-height` in the `style` attribute of the element.
- If the text then looks wrong, set the spacing in your style sheet, with a more specific selector instead of `!important`.
- If the text was pasted from a document or another website, select it in your CMS editor, choose "Clear formatting" and format it again there.
- Generous spacing may stay as it is: at least 1.5 for lines, 0.12em for letters and 0.16em for words.
wrong:
    <p style="letter-spacing: 0.02em !important">Please bring your insurance card to every visit.</p>
right:
    <p style="letter-spacing: 0.02em">Please bring your insurance card to every visit.</p>
check: Right-click the text, choose Inspect and look at its `style` attribute. There should be no `!important` after a spacing value.

## text-spacing
title: Text cut off when the reader adds more spacing
criteria: 1.4.12
users: low-vision, cognitive
fix-by: development
effort: medium
why: People with dyslexia or low vision often add space between letters, words and lines so that they can read better. This box cannot grow with its text, so part of the text disappears for them.
fix:
- Replace the fixed `height` with `min-height`, so that the box grows with its text.
- `overflow: hidden` can stay, for example for rounded corners, as long as the height is not fixed.
- If the text is forced onto one line with `white-space: nowrap`, let it wrap.
- If the text is shortened on purpose, such as a teaser, link to a page with the full text.
wrong:
    <p style="width: 280px; height: 42px; overflow: hidden">Pick up your order at the front desk by Friday.</p>
right:
    <p style="width: 280px; min-height: 42px; overflow: hidden">Pick up your order at the front desk by Friday.</p>
check: In the developer tools of your browser, set `line-height: 1.5`, `letter-spacing: 0.12em` and `word-spacing: 0.16em` on the text. Can you still read all of it?

## reflow
title: Page wider than the screen when it is enlarged
criteria: 1.4.10
users: low-vision, motor
fix-by: design, development
effort: medium
why: People with low vision often enlarge pages to 400%. The browser then has only as much room as on a small phone. Because of this element the page does not fit, and they have to scroll sideways and back to read each line.
fix:
- Replace the fixed `width` with `max-width`, so that the element shrinks together with the screen.
- Let columns and rows of buttons wrap with `flex-wrap: wrap`, or show them below each other on narrow screens with a media query.
- Break long words and web addresses with `overflow-wrap: anywhere`.
- Put content that has to stay wide, such as a data table, in its own box with `overflow-x: auto` and `tabindex="0"`. Then only this box scrolls sideways, not the whole page.
wrong:
    <p style="width: 600px">The clinic is open Monday to Friday from 8 am to 6 pm.</p>
right:
    <p style="max-width: 600px">The clinic is open Monday to Friday from 8 am to 6 pm.</p>
check: Make the browser window 1280 pixels wide and zoom to 400%. Can you read the whole page by scrolling only up and down?

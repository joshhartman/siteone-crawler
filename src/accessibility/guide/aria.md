## aria-allowed-attr
title: Screen reader attributes that do not fit the element
users: blind, low-vision
fix-by: development
effort: low
why: ARIA attributes are extra code that tells screen readers about a control, for example that it is selected or open. When an attribute does not belong on this type of element, screen readers may skip it or read a wrong state, and the visitor does not know what is selected.
fix:
- Find the attribute named in the finding. If the element does not need it, remove it. Always remove `aria-grabbed` and `aria-dropeffect`, which are outdated.
- For a button that stays on or off, use `aria-pressed`. For one that opens and closes something, use `aria-expanded` on the `<button>` itself, not on the `<div>` around it.
- For the current page in a menu, use `aria-current="page"`. Keep `aria-selected` for tabs and for options in a list box.
- If the element is really another control, use the matching HTML element, such as `<input type="checkbox">` instead of a button with `aria-checked`.
- Write the values in lowercase: `aria-pressed="true"`, not `aria-pressed="TRUE"`.
wrong:
    <button type="button" aria-selected="true">Week view</button>
right:
    <button type="button" aria-pressed="true">Week view</button>
check: In Chrome, right-click the element, choose Inspect and open the Accessibility tab. The role and the states listed there should match what you see on the page.

## aria-allowed-role
title: Elements given a role that does not suit them
users: blind, low-vision
fix-by: development
effort: medium
why: A role tells screen readers what an element is. A role that does not suit the element replaces its real meaning. A heading marked as a button, for example, disappears from the list of headings that blind visitors use to move around the page.
fix:
- If the HTML element already says what it is, remove the `role`, for example from a `<label>` or a `<main>`.
- Put the right element inside: a `<button>` inside the heading, not `role="button"` on the heading.
- For a menu of links, wrap the list in `<nav>` instead of setting `role="navigation"` on the `<ul>`.
- If the element itself is the wrong choice, replace it with the one you need, such as `<button>` or `<a href="...">`.
wrong:
    <h2 role="button" tabindex="0" aria-expanded="false">Delivery and returns</h2>
right:
    <h2><button type="button" aria-expanded="false">Delivery and returns</button></h2>
check: Inspect the element in Chrome and open the Accessibility tab. A heading should still have the role heading, and the button inside it the role button.

## aria-braille-equivalent
title: Braille text without a matching spoken version
users: blind
fix-by: development
effort: low
why: This element has a special text for braille displays, the devices that show a page as raised dots. The matching text for speech is missing. People who listen to the page, or who listen and read braille at the same time, do not get the same information.
fix:
- Next to `aria-brailleroledescription`, add `aria-roledescription` with the full word, for example "slide" for the braille short form "sld".
- If the element has `aria-braillelabel`, give it a normal name too: visible text, `alt` on the image inside, or `aria-label`.
- If you do not need a special braille text, remove the braille attribute. Braille displays then show the normal name.
wrong:
    <div role="group" aria-label="Offer 1 of 3" aria-brailleroledescription="sld">Free delivery this week</div>
right:
    <div role="group" aria-label="Offer 1 of 3" aria-roledescription="slide" aria-brailleroledescription="sld">Free delivery this week</div>
check: Move to the element with a screen reader running (Narrator on Windows, VoiceOver on Mac). You should hear the full form of the text that is written for braille.

## aria-conditional-attr
title: Screen reader state that contradicts the real control
users: blind, low-vision
fix-by: development
effort: low
why: A checkbox already tells screen readers whether it is checked. A second state written by hand in the code can say the opposite, so a blind visitor believes that an option is off when it is on. On table rows, a state such as "expanded" is often not read at all.
fix:
- Remove `aria-checked` from `<input type="checkbox">` and `<input type="radio">`. The browser reports the real state by itself.
- For a checkbox that is partly selected, set its `indeterminate` property to `true` in the script instead of `aria-checked="mixed"`.
- In table rows, remove `aria-expanded`, `aria-level`, `aria-posinset` and `aria-setsize`. They work only in a table with `role="treegrid"`.
- To open and close a table row, put a `<button>` with `aria-expanded` in one of its cells.
wrong:
    <label><input type="checkbox" checked aria-checked="false"> Email me about new offers</label>
right:
    <label><input type="checkbox" checked> Email me about new offers</label>
check: Click the checkbox with a screen reader running. The state you hear, checked or not checked, should always match what you see.

## aria-deprecated-role
title: Outdated roles on lists and footnotes
users: blind
fix-by: development
effort: low
why: The role on this element, the code that tells screen readers what it is, has been withdrawn. Screen readers now treat it in different ways, so blind visitors may not hear that this is a list or how many entries it has.
fix:
- Remove the outdated `role`: `directory` from a `<ul>` or `<ol>`, `doc-endnote` or `doc-biblioentry` from an `<li>`. Screen readers announce a normal list and its number of entries without it.
- If the list is built from `<div>` elements, change it to a `<ul>` or `<ol>` with one `<li>` for each entry.
- If the list is a table of contents with links, wrap it in `<nav aria-label="Contents">`.
- If the role comes from a theme, a plugin or the footnotes of your blog software, install the latest version or report the problem to its author.
wrong:
    <ul role="directory">
      <li>Dr. Novak, room 12</li>
      <li>Dr. Lee, room 14</li>
    </ul>
right:
    <ul>
      <li>Dr. Novak, room 12</li>
      <li>Dr. Lee, room 14</li>
    </ul>
check: Open the page source and search for `role="directory"`, `role="doc-endnote"` and `role="doc-biblioentry"`. None of them should appear, and the entries should sit in a `<ul>` or `<ol>`.

## aria-dialog-name
title: Dialogs without a name
users: blind, low-vision
fix-by: development
effort: low
why: When a dialog (a window on top of the page) opens, a screen reader reads its name. Without a name, blind visitors hear only "dialog" and do not know whether it is about cookies, a booking or an error.
fix:
- Give the visible heading of the dialog an `id` and point `aria-labelledby` on the dialog to it.
- If the dialog has no heading, add one, or name it with `aria-label`, for example `aria-label="Cookie settings"`.
- Check that the `id` exists on the page and that the heading is not empty.
- If you switch to the native `<dialog>` element, name it in the same way. It does not get a name by itself.
wrong:
    <div role="dialog" aria-modal="true">
      <h2>Book a visit</h2>
      <button type="button">Choose a time</button>
    </div>
right:
    <div role="dialog" aria-modal="true" aria-labelledby="visit-title">
      <h2 id="visit-title">Book a visit</h2>
      <button type="button">Choose a time</button>
    </div>
check: Open the dialog with a screen reader running (Narrator on Windows, VoiceOver on Mac). The first thing you hear should include the title of the dialog.

## aria-hidden-body
title: Whole page hidden from screen readers
users: blind, low-vision
fix-by: development
effort: low
why: The code tells screen readers to ignore everything on this page. Some browsers correct this mistake. In the others, blind visitors hear silence or a few controls without context and cannot read, buy or book anything, while the page looks normal to everyone else.
fix:
- Remove `aria-hidden="true"` from the `<body>` element.
- If a script for a pop-up, menu or cookie banner adds it, change the script to hide only the content behind the pop-up and to undo this when it closes.
- For pop-ups, use the `<dialog>` element and open it with `showModal()`. The browser then blocks the rest of the page by itself.
- If a plugin adds the attribute, install its latest version or replace it.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>City library</title></head>
    <body aria-hidden="true">
      <main><h1>City library</h1><p>Open today until 6 pm.</p></main>
    </body>
    </html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>City library</title></head>
    <body>
      <main><h1>City library</h1><p>Open today until 6 pm.</p></main>
    </body>
    </html>
check: Inspect the `<body>` tag in the browser while you open and close each pop-up on the page. It should never have the attribute `aria-hidden`.

## aria-hidden-focus
title: Keyboard stops on content hidden from screen readers
users: blind, keyboard
fix-by: development
effort: medium
why: This content is hidden from screen readers, but the Tab key still stops on it. Blind visitors land on a link or button that is read without a name, or not at all. If the content is also invisible, other keyboard users lose track of where they are.
fix:
- Hide a closed menu, panel or slide with the `hidden` attribute or `display: none`. The Tab key then skips it too.
- If visitors need the link or button, remove `aria-hidden="true"` from it and from the elements around it.
- For a link that only repeats the one next to it, such as a product photo, keep `aria-hidden="true"` and add `tabindex="-1"`.
- For a section that stays visible but must not be used for now, set the `inert` attribute instead of `aria-hidden`.
wrong:
    <a href="/shoes/trail-runner" aria-hidden="true"><img src="trail-runner.jpg" alt="" width="200" height="150"></a>
    <a href="/shoes/trail-runner">Trail Runner shoes</a>
right:
    <a href="/shoes/trail-runner" aria-hidden="true" tabindex="-1"><img src="trail-runner.jpg" alt="" width="200" height="150"></a>
    <a href="/shoes/trail-runner">Trail Runner shoes</a>
check: Press the Tab key from the top of the page to the bottom. You should always see where you are, and a screen reader should read a name at every stop.

## aria-meter-name
title: Gauges without a name
users: blind, low-vision
fix-by: development
effort: low
why: A gauge shows a value within a range, such as storage used or parking spaces taken. Without a name, a screen reader reads only a number like "72 percent", and blind visitors cannot tell what it stands for.
fix:
- Name what is measured with `aria-label`, for example `aria-label="Parking spaces taken"`. The number is read separately.
- If the page already shows a text or heading for the gauge, give that text an `id` and point `aria-labelledby` to it.
- When you build a new gauge, use the native `<meter>` element with a `<label>` instead of `role="meter"`.
wrong:
    <div role="meter" aria-valuenow="72" aria-valuemin="0" aria-valuemax="100">72%</div>
right:
    <div role="meter" aria-label="Parking spaces taken" aria-valuenow="72" aria-valuemin="0" aria-valuemax="100">72%</div>
check: Move to the gauge with a screen reader running. You should hear what is measured and the value, for example "Parking spaces taken, 72 percent".

## aria-progressbar-name
title: Progress bars without a name
users: blind, low-vision
fix-by: development
effort: low
why: A progress bar tells visitors that something is still running and how far it is. Without a name, a screen reader reads only "40 percent", and blind visitors do not know what is loading or which of several uploads is meant.
fix:
- Name the task with `aria-label`, for example `aria-label="Uploading your photos"`.
- If the page already shows a text for the bar, give that text an `id` and point `aria-labelledby` to it.
- For a loading spinner with `role="progressbar"`, name what is loading, for example `aria-label="Loading search results"`.
- When you build a new bar, use the native `<progress>` element with a `<label>` instead of `role="progressbar"`.
wrong:
    <div role="progressbar" aria-valuenow="40" aria-valuemin="0" aria-valuemax="100">40%</div>
right:
    <div role="progressbar" aria-label="Uploading your photos" aria-valuenow="40" aria-valuemin="0" aria-valuemax="100">40%</div>
check: Start the task with a screen reader running and move to the bar. You should hear what is in progress, not only a number.

## aria-prohibited-attr
title: Invisible labels that screen readers may ignore
users: blind, low-vision
fix-by: development
effort: low
why: An `aria-label` is a text that only screen readers get. On elements without a meaning of their own, such as `<div>`, `<span>` or `<i>`, many screen readers skip it. Blind visitors then miss information that the site owner believes is there.
fix:
- If you can, write the information as normal visible text and remove `aria-label`. This helps everyone.
- For an icon or symbol that tells visitors something, add `role="img"` next to the `aria-label`.
- If the visible text already says the same, remove `aria-label`. If the element is an icon, also add `aria-hidden="true"` to it.
- For a part of the page that needs a name, use `<section>` with the `aria-label`. For a small group of controls, add `role="group"`.
- For something people click, use `<button>` or `<a href="...">`. The label works there.
wrong:
    <p><i class="icon-phone" aria-label="Phone"></i> 555 0100</p>
right:
    <p><i class="icon-phone" role="img" aria-label="Phone"></i> 555 0100</p>
check: Move to the element with a screen reader running (Narrator on Windows, VoiceOver on Mac). You should hear the text of the label.

## aria-required-attr
title: Custom controls that do not report their state
users: blind, low-vision
fix-by: development
effort: medium
why: A custom switch, checkbox or slider has to tell screen readers its state in the code. Here that part is missing. Blind visitors hear no state, or always the same one, such as "off", and cannot tell what their key press changed.
fix:
- Where you can, use a native element such as `<input type="checkbox">`, `<input type="range">` or `<select>`. The browser then reports the state.
- For the roles `switch`, `checkbox` and `radio`, add `aria-checked="true"` or `aria-checked="false"` and update it in the script on every change.
- For the roles `slider`, `meter` and `scrollbar`, add `aria-valuenow` with the current number.
- For `role="combobox"`, add `aria-expanded`, and `aria-controls` with the `id` of the list it opens.
- Replace `role="heading"` with a real heading, `<h2>` to `<h6>`, or add `aria-level`.
wrong:
    <button type="button" role="switch">Email reminders</button>
right:
    <button type="button" role="switch" aria-checked="false">Email reminders</button>
check: Use the control with a screen reader running. You should hear its state, such as "on" or "off", and hear it change when you press the Space key.

## aria-required-children
title: Lists, menus or tables with missing or wrong items
users: blind
fix-by: development
effort: medium
why: The code calls this element a list, menu, table or tab set, but the parts inside are not marked as its items, or something else is mixed in. Screen readers cannot say "list, 5 items", so blind visitors do not know how much there is or where they are in it.
fix:
- Use native elements: `<ul>` with `<li>`, `<table>` with `<tr>` and `<td>`, or `<select>` with `<option>`.
- If the role has to stay, give each item its role: `listitem` in `list`, `tab` in `tablist`, `menuitem` in `menu`, `option` in `listbox`. If an `<li>` sits around the item, give that `<li>` `role="none"`.
- Move everything that is not an item, such as headings, search fields or extra buttons, out of the element.
- If it is not a list, menu or table at all, remove the role. Site navigation needs `<nav>` with a list of links, not `role="menu"`.
- If the items load later, set `aria-busy="true"` on the element until they are there.
wrong:
    <div role="list">
      <div>Passport photo</div>
      <div>Proof of address</div>
    </div>
right:
    <ul>
      <li>Passport photo</li>
      <li>Proof of address</li>
    </ul>
check: Move into the element with a screen reader running. You should hear what it is and the number of items, for example "list, 2 items".

## aria-required-parent
title: Tabs, list entries or menu items outside their group
users: blind
fix-by: development
effort: medium
why: Tabs, list entries and menu items belong to a group. Here the code has the items but not the group around them. A screen reader cannot say "tab, 1 of 3", so blind visitors do not learn that there are more choices next to this one.
fix:
- Put the group role on the element around the items: `tablist` for `tab`, `listbox` for `option`, `menu` for `menuitem`, `list` for `listitem`.
- For plain lists and tables, use `<ul>`, `<ol>` or `<table>` instead of roles.
- If another element sits between the group and its items, such as an `<li>` around each tab, add `role="none"` to that element.
- If the items do not work like tabs or menu items, remove their roles. Plain buttons and links are fine.
wrong:
    <div>
      <button type="button" role="tab" aria-selected="true">Description</button>
      <button type="button" role="tab" aria-selected="false">Reviews</button>
    </div>
right:
    <div role="tablist">
      <button type="button" role="tab" aria-selected="true">Description</button>
      <button type="button" role="tab" aria-selected="false">Reviews</button>
    </div>
check: Move to the first item with a screen reader running. You should hear its place in the group, for example "tab, 1 of 2".

## aria-roles
title: Element roles that do not exist
users: blind, low-vision
fix-by: development
effort: low
why: A role tells screen readers what an element is. The word used here is not a role they know, so they ignore it. Blind visitors do not learn that the element is a message, a button or whatever the author had in mind.
fix:
- Check the spelling of the `role` value: `navigation`, not `nav`, and `img`, not `icon`.
- Replace an invented value with a real one: `status` for a success message, `alert` for an urgent one, `dialog` for a pop-up.
- If a native element does the job, use it and remove the role: `<button>`, `<nav>` or `<ul>`.
- Replace general terms such as `widget`, `section`, `input` or `command` with a specific role. They must not be used on a page.
- If no role fits, remove the attribute.
wrong:
    <div role="notification">Your order has been sent.</div>
right:
    <div role="status">Your order has been sent.</div>
check: Inspect the element in Chrome and open the Accessibility tab. The role shown there should be the one you wrote in the code.

## aria-tab-name
title: Tabs without a name
users: blind, voice-control
fix-by: development
effort: low
why: Tabs switch between parts of a page, such as photos and reviews. When a tab shows only an icon, a screen reader says "tab" and nothing else. Blind visitors have to open it to find out what it holds, and people who control the page by voice have no name to say.
fix:
- Write visible text in the tab, next to the icon or in its place. This is the best choice for everyone.
- If only the icon fits, add `aria-label` to the element with `role="tab"`, for example `aria-label="Photos"`.
- If the icon is an `<img>`, you can write the name of the tab in its `alt` instead.
- Name what the tab holds, not what the icon shows: "Photos", not "Camera".
wrong:
    <div role="tablist" aria-label="Product details" style="display: flex">
      <div role="tab" tabindex="0" aria-selected="true"><svg width="32" height="32" aria-hidden="true"><circle cx="16" cy="16" r="12"/></svg></div>
      <div role="tab" tabindex="-1" aria-selected="false">Reviews</div>
    </div>
right:
    <div role="tablist" aria-label="Product details" style="display: flex">
      <div role="tab" tabindex="0" aria-selected="true" aria-label="Photos"><svg width="32" height="32" aria-hidden="true"><circle cx="16" cy="16" r="12"/></svg></div>
      <div role="tab" tabindex="-1" aria-selected="false">Reviews</div>
    </div>
check: Move through the tabs with a screen reader running. Each one should be read with its own name, for example "Photos, tab".

## aria-text
title: Links or buttons inside an element read as plain text
users: blind
fix-by: development
effort: low
why: The role `text` tells a screen reader to read everything inside as one plain sentence. A link or button in it loses its meaning. Blind visitors hear the words but do not learn that they can open or press something.
fix:
- Remove `role="text"` from the element that contains the link or button.
- If you need the role so that a sentence is read as one piece, put it on a `<span>` around the words only, without the link.
- You can also move the link or button out of the element, directly before or after it.
- If you are not sure why the role is there, remove it. It is not part of the official standard, and many screen readers ignore it.
wrong:
    <p role="text">Call us on <a href="tel:+15555550100">555 555 0100</a> before 5 pm.</p>
right:
    <p>Call us on <a href="tel:+15555550100">555 555 0100</a> before 5 pm.</p>
check: Read the sentence with a screen reader running. It should say "link" or "button" at the part that people can open or press.

## aria-tooltip-name
title: Tooltips without text
users: blind, low-vision
fix-by: development
effort: low
why: A tooltip is a small box with extra help for a control. This one has no text in the code, so a screen reader has nothing to read and blind visitors never get the explanation.
fix:
- Write the help text inside the element with `role="tooltip"`.
- If a script fills the tooltip only when it opens, put the text into the page from the start and hide the box with the `hidden` attribute until it is needed.
- Point `aria-describedby` on the control to the `id` of the tooltip, so that screen readers read both together.
- If the tooltip is no longer used, remove the empty element.
wrong:
    <button type="button" aria-describedby="fee-tip">Booking fee</button>
    <div id="fee-tip" role="tooltip"></div>
right:
    <button type="button" aria-describedby="fee-tip">Booking fee</button>
    <div id="fee-tip" role="tooltip">You get the fee back if we cancel the tour.</div>
check: Move to the control with the Tab key and a screen reader running. You should hear the name of the control and then the text of the tooltip.

## aria-treeitem-name
title: Tree items without a name
users: blind, voice-control
fix-by: development
effort: low
why: A tree is a list with branches that open and close, such as folders. An item without text is read only as "tree item", so blind visitors cannot tell which folder or page it is and whether to open it.
fix:
- Write the name of the folder or page as visible text in the element with `role="treeitem"`.
- If only an icon fits, add `aria-label` to the item, for example `aria-label="Meeting minutes"`.
- If the item shows an `<img>` with the name in it, write that name in its `alt`.
- For a normal site menu, use nested `<ul>` lists with links instead of `role="tree"`. The link text is then the name.
wrong:
    <ul role="tree" aria-label="City documents">
      <li role="treeitem" tabindex="0"><svg width="24" height="24" aria-hidden="true"><path d="M2 5h8l2 3h10v12H2z"/></svg></li>
    </ul>
right:
    <ul role="tree" aria-label="City documents">
      <li role="treeitem" tabindex="0"><svg width="24" height="24" aria-hidden="true"><path d="M2 5h8l2 3h10v12H2z"/></svg> Meeting minutes</li>
    </ul>
check: Move through the tree with the arrow keys and a screen reader running. Every item should be read with its own name.

## aria-valid-attr-value
title: Screen reader attributes with an invalid value
users: blind, low-vision
fix-by: development
effort: low
why: Some attributes for screen readers accept only certain values, such as `true` or `false`, or the `id` of another element. The value here is not one of them, so it is usually ignored. Blind visitors do not hear, for example, whether a menu is open or closed.
fix:
- In `aria-controls`, `aria-labelledby` and `aria-describedby`, write the `id` of an element that is on the page, without a `#`. If that element is added only later, add the attribute together with it.
- Use one of the allowed values. For `aria-expanded` and `aria-hidden`, that is `true` or `false`.
- Where a number is expected, write only the number: `aria-valuenow="40"`, not `aria-valuenow="40%"`.
- If a script sets the value, check what it writes in every state of the control. If there is no value, leave out the attribute instead of writing it empty.
- For `aria-errormessage`, point to one visible message and add `role="alert"` to that message.
wrong:
    <button type="button" aria-expanded="no">Opening hours</button>
right:
    <button type="button" aria-expanded="false">Opening hours</button>
check: Inspect the element in the browser and use the control. The value should always be an allowed one and change together with what you see.

## aria-valid-attr
title: Misspelled or invented screen reader attributes
users: blind, low-vision
fix-by: development
effort: low
why: This element has an attribute that starts with `aria-` but does not exist, often because of a typing error. Browsers and screen readers ignore it, so the name or state it was meant to give never reaches blind visitors.
fix:
- Correct the spelling. Common mistakes are `aria-labeledby` (correct: `aria-labelledby`) and `aria-role` (correct: `role`).
- If HTML has its own way to say it, use that instead: `alt` for an image, `<label>` for a form field.
- If the attribute is only there for a script or for styling, start its name with `data-`, for example `data-state`.
- If a theme or plugin adds it, install the latest version or report the error to its author.
wrong:
    <input type="search" aria-lable="Search our shop">
right:
    <input type="search" aria-label="Search our shop">
check: Inspect the element in Chrome and open the Accessibility tab. The name or state you wrote should be listed there.

## presentation-role-conflict
title: Decorative elements that screen readers still announce
users: blind
fix-by: development, content
effort: low
why: The code says two things at once. It marks the element as decoration that screen readers should skip, but it also gives it a label or lets the keyboard stop on it. Some screen readers then read it and others do not, so blind visitors get noise or miss content.
fix:
- If the image tells visitors something, write it in `alt` and remove `aria-label`. In a CMS, use the field for the alternative text.
- If the image is only decoration, keep `alt=""` and remove `tabindex` and all attributes that start with `aria-`.
- For any other element with `role="presentation"` or `role="none"`: if it has meaning, remove the role. If not, keep the role and remove `tabindex` and the `aria-` attributes.
- If people can click the element, use a `<button>` or a link with a name.
wrong:
    <img src="award.png" alt="" aria-label="City Design Award 2025" width="120" height="120">
right:
    <img src="award.png" alt="City Design Award 2025" width="120" height="120">
check: Decide whether the element tells visitors something. If yes, a screen reader should read it; if no, it should skip it.

## duplicate-id-aria
title: Labels that point to an id used more than once
users: blind, voice-control, motor
fix-by: development
effort: low
why: An `id` is the unique name of an element in the code. When two elements share one, every label leads to the first of them. A screen reader reads the wrong name or none for the second field, and a click on its label jumps to the first field.
fix:
- Give each element its own `id`, for example by adding a word for the form it is in: `newsletter-email`.
- Then change every `for`, `aria-labelledby`, `aria-describedby` and `aria-controls` that should point to the new `id`.
- If a form or menu is on the page twice, for example for phones and for large screens, let the template add a different ending to each copy.
- In a CMS, look for a form or widget that was added to the page twice. Remove one copy, or change its ID in the settings.
wrong:
    <p><label for="email">Email for the invoice</label> <input type="email" id="email" autocomplete="email"></p>
    <p><label for="email">Email for the newsletter</label> <input type="email" id="email" autocomplete="email"></p>
right:
    <p><label for="email">Email for the invoice</label> <input type="email" id="email" autocomplete="email"></p>
    <p><label for="newsletter-email">Email for the newsletter</label> <input type="email" id="newsletter-email" autocomplete="email"></p>
check: Click the label of each field. The cursor should jump into the field that belongs to that label.

## nested-interactive
title: Links or buttons inside other controls
users: blind, keyboard, motor
fix-by: development
effort: medium
why: Screen readers treat everything inside a button, tab or checkbox as plain text. A link or second button in it is not announced, or it is read without a name. Blind visitors do not find it, and others may hit the wrong one of the two.
fix:
- Move the inner link or button out, so that the two controls stand next to each other.
- If both do the same thing, keep one and remove the other.
- If the outer element is a card or a row, remove its `role="button"` and `tabindex`, and make only its title a link.
- Do not rely on `tabindex="-1"` for the inner control. Screen readers can still reach it.
wrong:
    <button type="button">Add to cart <a href="/cart">View cart</a></button>
right:
    <button type="button">Add to cart</button>
    <a href="/cart">View cart</a>
check: Press the Tab key through the area with a screen reader running. Each stop should be one control with one name and one action.

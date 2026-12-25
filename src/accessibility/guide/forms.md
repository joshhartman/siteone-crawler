## label
title: Form fields without a label
users: blind, voice-control, motor, low-vision
fix-by: development
effort: low
why: A screen reader announces only something like "edit text", so blind visitors do not know what to type. People who control the computer by voice cannot jump to the field by saying its name. Clicking the text beside the field does nothing either, which makes small checkboxes hard to hit.
fix:
- Put the visible text of the field in a `<label>` and connect the two: the `for` attribute of the label must be the same as the `id` of the field.
- For checkboxes and radio buttons, you can wrap the field and its text in one `<label>` instead. Then `for` and `id` are not needed.
- If the label exists but is hidden, for example with `display: none`, show it. Screen readers may ignore a hidden label.
- If the design has no room for text, as in a search box with an icon, put the name in an `aria-label` attribute on the field.
- In a form builder, fill in the label setting of the field. Do not type the question as plain text above it.
wrong:
    <span>Order number</span>
    <input type="text" id="order-number" name="order-number">
right:
    <label for="order-number">Order number</label>
    <input type="text" id="order-number" name="order-number">
check: Click the text next to the field. If the cursor jumps into the field, or the checkbox changes, the label is connected.

## select-name
title: Drop-down lists without a label
users: blind, voice-control, cognitive
fix-by: development
effort: low
why: A screen reader reads only the selected option, such as "Small, combo box", and not what the list is for. Blind visitors have to open the list and guess the question from the answers. If the question is only the first option, such as "Choose a size", everyone loses sight of it after choosing.
fix:
- Add a visible `<label>` and connect it: its `for` attribute must be the same as the `id` of the `<select>`.
- If the name of the list is already on the page as plain text, turn that text into the `<label>`.
- Do not rely on a first option such as "Choose a size". It is a value, not a label, and it disappears after the first choice.
- If there is no room for a label, as in a language switch or a sorting list, add `aria-label` to the `<select>`, for example `aria-label="Sort by"`.
wrong:
    <select id="size" name="size">
      <option>Choose a size</option>
      <option>Small</option>
      <option>Large</option>
    </select>
right:
    <label for="size">Size</label>
    <select id="size" name="size">
      <option>Choose a size</option>
      <option>Small</option>
      <option>Large</option>
    </select>
check: Click the label text, then press the down arrow key. If the list opens or its value changes, the label is connected.

## button-name
title: Buttons without a name
users: blind, voice-control, low-vision
fix-by: development
effort: low
why: Blind visitors hear only "button" and cannot tell whether it opens the menu, closes a window or deletes something. People who use voice control cannot press it by name, because it has none.
fix:
- If the button shows only an icon, add a short name with `aria-label` on the `<button>`, for example `aria-label="Menu"`.
- Where there is room, show text next to the icon instead. It names the button and helps everyone.
- If the icon is an `<img>`, write the name in its `alt` attribute.
- Name the action, not the picture: "Search", not "magnifying glass"; "Close", not "X".
wrong:
    <button type="button">
      <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24"><path d="M3 6h18M3 12h18M3 18h18" stroke="currentColor" stroke-width="2"/></svg>
    </button>
right:
    <button type="button" aria-label="Menu">
      <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24"><path d="M3 6h18M3 12h18M3 18h18" stroke="currentColor" stroke-width="2"/></svg>
    </button>
check: In Chrome, right-click the button, choose Inspect and open the Accessibility tab. The name shown there must say what the button does.

## input-button-name
title: Form buttons without text
users: blind, voice-control, cognitive
fix-by: development
effort: low
why: The button has no text, so a screen reader says only "button". Someone who has filled in a whole form cannot tell which button sends it and which one clears it.
fix:
- Write what the button does in its `value` attribute, for example `value="Send order"`. The browser shows this text on the button.
- If the button shows only an icon from the style sheet, add the name with `aria-label`, for example `aria-label="Search"`.
- To show an icon and text together, use `<button type="submit">` instead of `<input type="submit">`. It can contain both.
- Name the action, such as "Search" or "Book appointment", instead of "OK" or "Go".
wrong:
    <form action="/search">
      <input type="search" name="q" aria-label="Search products">
      <input type="submit" value="" style="width: 80px; height: 32px">
    </form>
right:
    <form action="/search">
      <input type="search" name="q" aria-label="Search products">
      <input type="submit" value="Search" style="width: 80px; height: 32px">
    </form>
check: Turn on a screen reader (Windows: Ctrl+Windows+Enter, Mac: Cmd+F5) and press Tab until you reach the button. You must hear what it does.

## link-name
title: Links without text
users: blind, voice-control, low-vision
fix-by: content, development
effort: low
why: A screen reader finds no text to read, so it says only "link" or spells out parts of the web address. Blind visitors cannot tell where the link goes and have to open it to find out.
fix:
- If an image is the link, describe the target in its `alt` text: "Shopping cart", not "cart icon". In a CMS, use the alternative text field of the image.
- If the link shows only an SVG or font icon, add `aria-label` to the `<a>`, for example `aria-label="Our Facebook page"`.
- If an image and a text beside it link to the same page, put both in one link and set `alt=""` on the image.
- If an empty link is left over from editing, delete it. You can find it in the HTML view of the editor.
wrong:
    <a href="/cart">
      <img src="cart.png" alt="" width="32" height="32">
    </a>
right:
    <a href="/cart">
      <img src="cart.png" alt="Shopping cart" width="32" height="32">
    </a>
check: In Chrome, right-click the link, choose Inspect and open the Accessibility tab. The name shown there must say where the link goes.

## summary-name
title: Expandable sections without a title
users: blind, voice-control, cognitive
fix-by: content, development
effort: low
why: The line that opens the section contains no text. Blind visitors hear that something can be expanded, but not what is inside, so they have to open every section to find the one they need.
fix:
- Write the topic of the section as text inside the `<summary>` element, for example "Returns and refunds".
- If the title stands outside the `<summary>`, move it inside. Visitors can then also click the title to open the section.
- In a CMS, fill in the title of each item in the accordion or FAQ block, and delete items you do not use.
- If the design allows only an icon, add the topic with `aria-label` on the `<summary>`.
wrong:
    <details>
      <summary><svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24"><path d="M5 9l7 7 7-7" fill="none" stroke="currentColor" stroke-width="2"/></svg></summary>
      <p>You can return any item within 30 days.</p>
    </details>
right:
    <details>
      <summary>Returns and refunds <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24"><path d="M5 9l7 7 7-7" fill="none" stroke="currentColor" stroke-width="2"/></svg></summary>
      <p>You can return any item within 30 days.</p>
    </details>
check: Close all sections and read only what is left on the screen. Every line must say what you will find when you open it.

## label-content-name-mismatch
title: Buttons and links with a different name in the code
users: voice-control, low-vision, cognitive
fix-by: development
effort: low
why: People who control the computer by voice say what they see, for example "click Search". If the code gives the button a different name, often nothing happens. People who look at the screen and also use a screen reader see one thing and hear another.
fix:
- Delete the `aria-label` or `aria-labelledby` attribute. The visible text then becomes the name, and that is usually enough.
- If the name needs more words, start it with the exact visible text: `aria-label="Search products"` for a button that shows "Search".
- Keep the visible words together and in the same order inside the longer name.
- When you change or translate the visible text, change the `aria-label` too.
wrong:
    <button type="button" aria-label="Find products">Search</button>
right:
    <button type="button" aria-label="Search products">Search</button>
check: In Chrome, right-click the element, choose Inspect and open the Accessibility tab. The name shown there must contain the words you see on the page, in the same order.

## label-title-only
title: Fields labeled only by a tooltip or a hint
users: keyboard, voice-control, cognitive, low-vision
fix-by: development
effort: low
why: A tooltip appears only while a mouse pointer rests on the field. People who use a phone or the keyboard never see it and are left with an empty box. People who use voice control do not know which name to say.
fix:
- Add a visible `<label>` with the text of the tooltip, connect it to the field with `for` and `id`, and delete the `title` attribute.
- If the field has only a hint connected with `aria-describedby`, keep the hint and add a `<label>` with the name of the field.
- If there is no room for a label, as in a search box next to a "Search" button, put the name in `aria-label` instead of `title`.
wrong:
    <input type="text" id="member-number" name="member-number" title="Membership number">
right:
    <label for="member-number">Membership number</label>
    <input type="text" id="member-number" name="member-number">
check: Look at the form without touching the mouse. You must be able to tell what every field asks for.

## form-field-multiple-labels
title: Fields with more than one label
users: blind, voice-control
fix-by: development
effort: low
why: Screen readers do not agree on what to do with two labels for one field. Some read both, others only one of them. A blind visitor may hear only the hint and never learn what the field asks for.
fix:
- Keep one `<label>` per field, the one with its name.
- Turn the second label, usually a hint or an error message, into a `<span>` or `<p>` with an `id`, and point to it with `aria-describedby` on the field.
- If both texts belong to the name, or if one label is empty and only draws a custom checkbox or switch, put everything in one `<label>`.
- If the same form is on the page twice, for example for desktop and mobile, give each field its own `id` and update the `for` attribute of its label.
wrong:
    <label for="customer-number">Customer number</label>
    <input type="text" id="customer-number" name="customer-number">
    <label for="customer-number">You find it at the top of your invoice</label>
right:
    <label for="customer-number">Customer number</label>
    <input type="text" id="customer-number" name="customer-number" aria-describedby="customer-hint">
    <span id="customer-hint">You find it at the top of your invoice</span>
check: Inspect the field, note its `id` and search the HTML for `for` attributes with that value. There must be one `<label>` in total, counting a label wrapped around the field.

## autocomplete-valid
title: Autofill hints that browsers do not understand
users: cognitive, motor, low-vision
fix-by: development
effort: low
why: A hint in the code tells the browser which personal data a field asks for, so it can offer the saved name or email address. This hint has an unknown value. People who type slowly or have trouble with spelling or memory may have to enter everything by hand.
fix:
- Replace the value of `autocomplete` with the standard name of the data, for example `name`, `given-name`, `family-name`, `email`, `tel`, `address-line1` (street and number) or `postal-code`.
- Look for these common mistakes: `e-mail` must be `email`, `phone` must be `tel`, `zip` must be `postal-code`, `first-name` must be `given-name`.
- For a delivery or billing address, put `shipping` or `billing` and a space before the standard name: `autocomplete="shipping postal-code"`.
- If the field does not ask for the visitor's own data, delete the attribute or write `autocomplete="off"`. Do not invent a value such as `nope` to turn autofill off.
wrong:
    <label for="email">Email</label>
    <input type="email" id="email" name="email" autocomplete="e-mail">
right:
    <label for="email">Email</label>
    <input type="email" id="email" name="email" autocomplete="email">
check: Right-click the field, choose Inspect and read its `autocomplete` value. It must be a standard name with the exact spelling, such as `email`, and fit what the field asks for.

## autocomplete-missing
title: Personal data fields without an autofill hint
criteria: 1.3.5
users: cognitive, motor, low-vision
fix-by: development
effort: low
why: Without a hint in the code, the browser has to guess what the field asks for and may not offer the saved name, email or address. People with a tremor, dyslexia or memory problems then type everything by hand, letter by letter, and make more mistakes.
fix:
- If the field asks for the visitor's own data, add an `autocomplete` attribute with the standard name of that data.
- Use `name` for a full name, `given-name` and `family-name` for its parts, `email`, `tel` or `postal-code`. For the street, use `address-line1`, or `street-address` if it is a multi-line field.
- Do not use `autocomplete="off"` on these fields. It asks the browser not to help.
- If the field asks for someone else's data, such as the recipient of a gift, leave it as it is.
- In a form builder, look for "Autocomplete" or "Autofill" in the advanced settings of the field.
wrong:
    <label for="first-name">First name</label>
    <input type="text" id="first-name" name="first-name">
right:
    <label for="first-name">First name</label>
    <input type="text" id="first-name" name="first-name" autocomplete="given-name">
check: Right-click the field, choose Inspect and look for `autocomplete`. The attribute must be there and name the same data as the label of the field.

## placeholder-only-label
title: Fields whose only label disappears when you type
criteria: 3.3.2
users: cognitive, low-vision
fix-by: design, development
effort: medium
why: The gray text inside the field disappears with the first letter you type. People with memory or attention problems forget what the field asked for, and nobody can check the form before sending it. The pale text is also hard to read for people with low vision.
fix:
- Add a visible `<label>` above or beside the field and connect it: its `for` attribute must be the same as the `id` of the field.
- Delete the `placeholder`, or use it only for an example of the format, such as "AB 1234".
- Put instructions that people need while typing below the field as normal text, and point to them with `aria-describedby`.
- If your form builder has an option to show labels as placeholders, turn it off.
- For a single search field next to a "Search" button, an `aria-label` on the field is enough.
wrong:
    <input type="text" id="coupon" name="coupon" placeholder="Discount code">
right:
    <label for="coupon">Discount code</label>
    <input type="text" id="coupon" name="coupon">
check: Type something into every field, then look at the form again. You must still be able to tell what each field asks for.

## group-without-name
title: Answer choices not connected to their question
criteria: 1.3.1
users: blind, low-vision
fix-by: development
effort: medium
why: The question is visible above the choices, but the code does not connect them. A screen reader reads each choice alone, such as "Yes, radio button". Blind visitors who move through the form with the Tab key never hear what they are answering.
fix:
- Put all choices of the group in a `<fieldset>`, and the question in a `<legend>` as the first element inside it. If the `<fieldset>` is already there, add the missing `<legend>`.
- If you cannot use `<fieldset>`, add `role="radiogroup"` (radio buttons) or `role="group"` (checkboxes) to the wrapper and point `aria-labelledby` to the `id` of the question.
- Keep a separate `<label>` for every choice. The question does not replace it.
- In a form builder, use the field type for radio buttons or checkboxes and enter the question in its label setting, not in a separate text block.
wrong:
    <p>Delivery method</p>
    <label><input type="radio" name="delivery" value="home"> Home delivery</label>
    <label><input type="radio" name="delivery" value="store"> Pick up in the store</label>
right:
    <fieldset>
      <legend>Delivery method</legend>
      <label><input type="radio" name="delivery" value="home"> Home delivery</label>
      <label><input type="radio" name="delivery" value="store"> Pick up in the store</label>
    </fieldset>
check: Turn on a screen reader (Windows: Ctrl+Windows+Enter, Mac: Cmd+F5) and press Tab to the first choice. You must hear the question as well as the choice.

## link-text-generic
title: Links that do not say where they go
criteria: 2.4.4
users: blind, low-vision, cognitive, voice-control
fix-by: content, development
effort: low
why: Many screen reader users open a list of all links on the page to find their way. Ten links called "Read more" tell them nothing. People who magnify the screen often see only the link and not the text around it.
fix:
- Name the target in the link text: "See the winter opening hours" instead of "Read more". Often you can link words that are already in the sentence.
- For a news item or product with a heading, link the heading and remove the separate "Read more" link.
- If the design needs the short text, add the topic inside the link in a visually hidden `<span>`: "Read more" plus "about the winter opening hours".
- If the link is only a symbol such as "»", add words inside the `<a>`, next to the symbol: "Next page »".
- If the same sentence or list item already names the target, the link can stay. A clear text still helps people who jump from link to link.
wrong:
    <p>Our clinic closes earlier in January.</p>
    <p><a href="/opening-hours">Read more</a></p>
right:
    <p>Our clinic closes earlier in January.</p>
    <p><a href="/opening-hours">See the winter opening hours</a></p>
check: Read only the link text, without the words around it. You must be able to say what will open.

## aria-input-field-name
title: Custom form fields without a name
users: blind, voice-control
fix-by: development
effort: low
why: This list, slider or text box is custom-built and not a standard form field. A screen reader announces its type and perhaps its value, such as "combo box, choose a branch", but not its label. The text next to it is not connected, so blind visitors do not know what to choose or enter.
fix:
- Give the visible label text an `id` and point to it with `aria-labelledby` on the element that has the `role`.
- If there is no visible label, add one. Only if there is no room for it, use `aria-label`, for example `aria-label="Minimum price"` on a slider handle.
- If the field comes from a plugin, look in its settings or documentation for an option to set the label.
- Do not use `<label for>` with a `<div>` or `<span>`. It works only with real form fields.
- Where you can, replace the custom field with a real `<select>`, `<input>` or `<textarea>` and a `<label>`. They work with the keyboard and screen readers without extra code.
wrong:
    <span id="branch-label">Pickup branch</span>
    <div role="combobox" tabindex="0" aria-expanded="false" aria-haspopup="listbox">Choose a branch</div>
right:
    <span id="branch-label">Pickup branch</span>
    <div role="combobox" tabindex="0" aria-expanded="false" aria-haspopup="listbox" aria-labelledby="branch-label">Choose a branch</div>
check: In Chrome, right-click the field, choose Inspect and open the Accessibility tab. The name shown there must be the label you see on the page.

## aria-toggle-field-name
title: Custom switches and checkboxes without a name
users: blind, voice-control
fix-by: development
effort: low
why: A screen reader says only "switch, off" or "checkbox, not checked". Blind visitors cannot tell what they are turning on or agreeing to, such as a newsletter or a paid extra. People who use voice control have no name to say.
fix:
- Give the text beside the control an `id` and point to it with `aria-labelledby` on the element that has the `role`.
- If there is no visible text, add it. Only if there is no room for it, use `aria-label`.
- For a choice in a custom list (`role="option"` or `role="radio"`), put its text inside the element.
- Where you can, use a real `<input type="checkbox">` or `<input type="radio">` with a `<label>` and change its look with CSS. The browser then handles the keyboard and the state.
wrong:
    <span id="sale-label">Email me about sales</span>
    <div role="switch" tabindex="0" aria-checked="false" style="width: 48px; height: 28px; background: #555"></div>
right:
    <span id="sale-label">Email me about sales</span>
    <div role="switch" tabindex="0" aria-checked="false" aria-labelledby="sale-label" style="width: 48px; height: 28px; background: #555"></div>
check: Turn on a screen reader (Windows: Ctrl+Windows+Enter, Mac: Cmd+F5) and press Tab to the control. You must hear what it turns on, not only its state.

## aria-command-name
title: Custom buttons and links without a name
users: blind, voice-control, low-vision
fix-by: development
effort: low
why: This element acts as a button, link or menu item but contains no text. Blind visitors hear only "button" or "link" and have to press it to find out what it does. People who use voice control have no name to say.
fix:
- Put visible text inside the element, or add `aria-label` to the element that has the `role`, for example `aria-label="Close chat"`.
- If it contains an `<img>`, write the name in the `alt` attribute of the image.
- Name the action or the target, not the picture: "Close chat", not "cross".
- Where you can, use a real `<button>` or `<a href>` instead of a `<div>` or `<span>` with a `role`. They work with the keyboard without extra code, but they need a name too.
wrong:
    <div role="button" tabindex="0" style="width: 44px; height: 44px">
      <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24"><path d="M5 5l14 14M19 5L5 19" stroke="currentColor" stroke-width="2"/></svg>
    </div>
right:
    <div role="button" tabindex="0" aria-label="Close chat" style="width: 44px; height: 44px">
      <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24"><path d="M5 5l14 14M19 5L5 19" stroke="currentColor" stroke-width="2"/></svg>
    </div>
check: In Chrome, right-click the element, choose Inspect and open the Accessibility tab. The name shown there must say what the element does.

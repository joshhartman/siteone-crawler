## area-alt
title: Clickable areas of an image without a name
users: blind, voice-control
fix-by: content, development
effort: low
why: One picture can hold several clickable areas, for example on a map or a floor plan. Screen readers read out a name for each area. Without it, blind visitors hear only "link" or part of a web address and cannot tell where each area leads.
fix:
- Add an `alt` attribute to every `<area>` that has an `href`. Say where the link goes, such as `alt="Cardiology"`.
- Do not use an empty `alt=""` here. An area that works as a link always needs a name.
- Describe the picture as a whole in the `alt` of the `<img>`. The names of the links belong only to the areas.
- When you redesign the page, replace the areas with a list of normal links. Small areas are hard to tap on a phone.
wrong:
    <img src="hospital-map.png" usemap="#wards" alt="Map of the ground floor" width="300" height="200">
    <map name="wards">
      <area shape="rect" coords="0,0,150,200" href="/cardiology">
      <area shape="rect" coords="150,0,300,200" href="/x-ray">
    </map>
right:
    <img src="hospital-map.png" usemap="#wards" alt="Map of the ground floor" width="300" height="200">
    <map name="wards">
      <area shape="rect" coords="0,0,150,200" href="/cardiology" alt="Cardiology">
      <area shape="rect" coords="150,0,300,200" href="/x-ray" alt="X-ray department">
    </map>
check: Right-click an area and choose Inspect. The alt text shown in the code has to name the page that opens when you click the area.

## image-alt
title: Images without alternative text
users: blind, low-vision
fix-by: content, development
effort: low
why: Screen readers cannot see a picture. They read its alternative text aloud instead. When that text is missing, blind visitors hear a file name or nothing at all, and never learn what the image tells everyone else.
fix:
- Add an `alt` attribute that says in one short sentence what the image tells the visitor.
- In a CMS, open the image and fill in the field named "Alt text" or "Alternative text". If the image comes from the page template, a developer adds the attribute there.
- If the image is only decoration, use an empty attribute with no space in it: `alt=""`. Screen readers then skip the image.
- If the image is the only content of a link or button, describe where it leads or what it does, not how it looks.
wrong:
    <img src="boots.jpg" width="240" height="240">
right:
    <img src="boots.jpg" alt="Brown leather hiking boots with red laces" width="240" height="240">
check: Cover the image with your hand and read only its alternative text. Do you still learn what the image was there to tell you?

## input-image-alt
title: Image buttons without a name
users: blind, voice-control
fix-by: development
effort: low
why: This form button is a picture with no text. Blind visitors hear only "button", "submit" or a file name and have to guess what it does. People who control the computer by voice have no name to say when they want to press it.
fix:
- Add an `alt` attribute that says what the button does, such as `alt="Search"` or `alt="Send order"`.
- Name the action, not the picture: "Search", not "Magnifying glass".
- When you rework the form, use `<button type="submit">` with visible text instead. It needs no alternative text at all.
wrong:
    <form action="/search">
      <label for="query">Search products</label>
      <input type="search" id="query" name="query">
      <input type="image" src="magnifier.png" width="40" height="40">
    </form>
right:
    <form action="/search">
      <label for="query">Search products</label>
      <input type="search" id="query" name="query">
      <input type="image" src="magnifier.png" alt="Search" width="40" height="40">
    </form>
check: Read only the alternative text of the button. You have to know what happens when you press it.

## object-alt
title: Embedded files without a name
users: blind
fix-by: development
effort: low
why: A drawing, a PDF or another file can be embedded in the page as an object. Without a name, blind visitors hear that something is there, but not what it is or whether it is worth opening.
fix:
- Add a `title` attribute to the `<object>` that says what the file contains, such as `title="Price list 2026"`.
- If the file is a picture, use `<img>` with an `alt` text instead. Screen readers handle it more reliably.
- If the file is a PDF, also put a normal link to it next to the object. Many phones cannot show an embedded PDF.
- Do not rely on text between `<object>` and `</object>`. Browsers show it only when the file cannot be loaded.
wrong:
    <object data="floor-plan.svg" type="image/svg+xml" width="300" height="200"></object>
right:
    <object data="floor-plan.svg" type="image/svg+xml" width="300" height="200" title="Floor plan of the city library, ground floor"></object>
check: Right-click next to the embedded file, choose Inspect and find the object tag. Read only its title: it has to tell you what the file contains.

## role-img-alt
title: Symbols and icons marked as images without a description
users: blind
fix-by: development
effort: low
why: This element is marked as an image, so screen readers ignore the characters inside it and look for a description. There is none. Blind visitors hear only "image" and miss the meaning, for example how many stars a product has.
fix:
- Add an `aria-label` to the element with `role="img"` and say what it means, such as `aria-label="Rated 4 out of 5 stars"`.
- If that text is already visible on the page, give it an `id` and refer to it with `aria-labelledby`.
- If the element is only decoration, replace `role="img"` with `aria-hidden="true"`. Screen readers then skip it.
- If it shows a photo as a CSS background, use a real `<img>` with an `alt` text instead.
wrong:
    <p>Garden chair <span role="img">★★★★☆</span></p>
right:
    <p>Garden chair <span role="img" aria-label="Rated 4 out of 5 stars">★★★★☆</span></p>
check: Right-click the element, choose Inspect and open the Accessibility tab. The name shown there has to say what the symbol means.

## svg-img-alt
title: Drawn icons and charts without a description
users: blind
fix-by: development
effort: low
why: The graphic is drawn in the page code (SVG) and marked as an image, but it has no description. Blind visitors hear only "image" or nothing. If the graphic carries information, such as a check mark or a chart, they miss it.
fix:
- Add an `aria-label` to the `<svg>` that says what the graphic means, such as `aria-label="Yes"` for a check mark.
- Or put a `<title>` directly inside the `<svg>`, as its first child. Browsers also show that text as a tooltip.
- If text next to the graphic already says the same, replace `role="img"` with `aria-hidden="true"`. Screen readers then skip it.
- For a chart, state the main result in the label and offer the numbers as text or a table next to it.
wrong:
    <p>Free delivery:
      <svg role="img" width="24" height="24" viewBox="0 0 24 24">
        <path d="M4 12l6 6L20 6" fill="none" stroke="#006400" stroke-width="3"/>
      </svg>
    </p>
right:
    <p>Free delivery:
      <svg role="img" aria-label="Yes" width="24" height="24" viewBox="0 0 24 24">
        <path d="M4 12l6 6L20 6" fill="none" stroke="#006400" stroke-width="3"/>
      </svg>
    </p>
check: Read the sentence aloud and say the description where the graphic stands. It has to make sense without the picture.

## image-redundant-alt
title: Image descriptions that repeat the text next to them
users: blind
fix-by: content, development
effort: low
why: Screen readers read the alternative text of the image and then the text beside it. When both are the same, blind visitors hear every product or link name twice, and a long list takes much longer to get through.
fix:
- If the image adds nothing to the text next to it, use an empty attribute: `alt=""`. Screen readers then skip the image.
- If the image shows something the text does not say, describe only that, such as the color or the view.
- In a CMS, clear the field "Alt text" or select "Decorative image". If a template copies the title into `alt`, change the template.
- Keep the visible text in the link or button. Without that text, the image needs its description again.
wrong:
    <a href="/running-shoes">
      <img src="shoes.jpg" alt="Running shoes" width="200" height="150">
      Running shoes
    </a>
right:
    <a href="/running-shoes">
      <img src="shoes.jpg" alt="" width="200" height="150">
      Running shoes
    </a>
check: Read the alternative text and the text next to the image aloud, one after the other. You must not say the same thing twice.

## alt-text-suspicious
title: Alternative text that is only a file name or a filler word
criteria: 1.1.1
users: blind, low-vision
fix-by: content
effort: low
why: Screen readers read this text aloud in place of the image. A blind visitor hears "IMG 2041 dot J P G" or "photo" and still does not know what the picture shows. Some systems fill in the file name on their own when an image is uploaded.
fix:
- Replace the text with one short sentence that says what the image tells the visitor.
- If the image is a link or a button, say where it leads or what it does.
- For a logo, write the name of the organization, such as `alt="Green Valley Clinic"`, not the word "logo".
- If the image is only decoration, clear the text so that the attribute is empty: `alt=""`.
- In a CMS, correct the field "Alt text" in the page itself too, not only in the media library. Pages often keep their own copy.
wrong:
    <img src="IMG_2041.jpg" alt="IMG_2041.jpg" width="300" height="200">
right:
    <img src="IMG_2041.jpg" alt="Oak dining table set for six people" width="300" height="200">
check: Read only the alternative text to a colleague. Can they tell you what the picture shows?

## video-caption
title: Videos without captions
users: deaf, cognitive
fix-by: content, development
effort: medium
why: Deaf and hard-of-hearing visitors cannot follow what is said in the video. Neither can anyone who watches without sound, for example on a train. Captions show the speech and other meaningful sounds as text at the right moment.
fix:
- If the video has no sound, for example a background video, it needs no captions. Describe what it shows in the text next to it, unless it is only decoration.
- Create a caption file in the WebVTT format (`.vtt`). Many video editors and captioning services export it. Correct automatic captions by hand.
- Add the file inside the `<video>`: `<track kind="captions" src="tour.vtt" srclang="en" label="English">`.
- Write `kind="captions"`, not `kind="subtitles"`. Captions also name speakers and sounds, subtitles cover only the speech.
- If the captions are already part of the picture, watch the video once to confirm that they are complete. Nothing has to change, but the video stays in this report.
wrong:
    <video src="hospital-tour.mp4" width="640" height="360" controls>
    </video>
right:
    <video src="hospital-tour.mp4" width="640" height="360" controls>
      <track kind="captions" src="hospital-tour.vtt" srclang="en" label="English">
    </video>
check: Turn off the sound, switch on the captions in the player and watch for a minute. You have to know what is said and who says it.

## embedded-video
title: Embedded videos whose captions a person has to check
criteria: 1.2.2
users: deaf, cognitive
fix-by: content
effort: medium
why: Deaf and hard-of-hearing visitors need captions to follow a video. This player comes from another website, so the crawler cannot tell whether its captions exist and are correct. Automatic captions often get names, numbers and technical words wrong.
fix:
- Play the video with captions on. Compare them with the speech: names, numbers, who is speaking and meaningful sounds.
- For your own YouTube video, correct the subtitles in YouTube Studio or upload a caption file there. Other video services have a similar setting.
- If the video belongs to someone else and has no good captions, ask the owner to add them or choose another video.
- Also put a link to a transcript, the full text of the video, below the player. It does not replace the captions.
- Write down which videos you have checked. This report lists every embedded player, even one with good captions, because it cannot look inside.
wrong:
    <iframe src="https://www.youtube.com/embed/VIDEO_ID" title="How to book an appointment" width="560" height="315"></iframe>
right:
    <iframe src="https://www.youtube.com/embed/VIDEO_ID" title="How to book an appointment" width="560" height="315"></iframe>
    <p><a href="/help/booking-video-transcript">Transcript of the video about booking an appointment</a></p>
check: Turn off the sound, press the CC button in the player and watch for a minute. Can you follow everything, including names and numbers?

## no-autoplay-audio
title: Sound that starts by itself
users: blind, cognitive
fix-by: development, content
effort: low
why: A screen reader speaks the page aloud. Music or a video that starts on its own drowns it out, so blind visitors cannot hear where the stop button is. Sudden sound also breaks the concentration of many other people.
fix:
- Remove the `autoplay` attribute and add `controls`, so that visitors start and stop the sound themselves.
- If a background video has to start on its own, add the `muted` attribute, even if the file has no sound. Add a pause button if it moves for longer than 5 seconds.
- In a CMS or page builder, switch off the option "Autoplay" of the audio or video block.
- If sound has to start on its own, end it within 3 seconds or put a clearly visible stop button at the top of the page.
wrong:
    <audio src="https://www.example.com/hotel-welcome.mp3" autoplay loop></audio>
right:
    <audio src="https://www.example.com/hotel-welcome.mp3" controls loop></audio>
check: Turn up the speakers, open the page and touch nothing. It has to stay silent until you press play. Try two browsers, because some block such sound.

## blink
title: Blinking text
users: cognitive, low-vision
fix-by: development, content
effort: low
why: Text that blinks keeps pulling the eye away from the rest of the page. People with attention or reading difficulties struggle to read anything else. Current browsers ignore the outdated blink tag, so for most visitors the text gets no emphasis at all.
fix:
- Replace `<blink>` with `<strong>`. The text then stands out and stays still.
- For a stronger effect, use a larger font, a border or a background color with good contrast.
- Do not rebuild the blinking with CSS or JavaScript. If an animation is needed, let it stop on its own within 5 seconds.
wrong:
    <p><blink>Winter sale ends on Sunday</blink></p>
right:
    <p><strong>Winter sale ends on Sunday</strong></p>
check: Search the source code of the page for the blink tag: it must be gone. Then look at the text for ten seconds. It has to stand out and stay still.

## marquee
title: Text that scrolls across the screen
users: cognitive, low-vision, motor
fix-by: development, content
effort: low
why: Moving text leaves no time to read at your own speed. People with reading or attention difficulties, and people who enlarge the screen, miss part of the message. Links inside it are hard to hit for anyone with a tremor.
fix:
- Replace `<marquee>` with a normal element such as `<p>` that shows the whole text at once.
- For several messages, use a list (`<ul>`) in which all of them are visible.
- If the text has to move, keep it still until the visitor presses a play button, and offer a pause button that also works with the keyboard.
wrong:
    <marquee>The clinic is closed on Friday, May 1. For emergencies, call 555-0142.</marquee>
right:
    <p>The clinic is closed on Friday, May 1. For emergencies, call 555-0142.</p>
check: Open the page and wait. Nothing may move for longer than 5 seconds unless a button next to it stops the movement.

## meta-refresh
title: Pages that reload or redirect by themselves
users: blind, cognitive, low-vision, motor
fix-by: development
effort: low
why: The page reloads or moves on after a set time, whether the visitor is finished or not. People who read slowly, listen with a screen reader or type with difficulty lose their place and what they have entered, and have to start again.
fix:
- Delete `<meta http-equiv="refresh">` from the `<head>` of the page.
- If it kept the content fresh, offer a link or button that loads the latest version when the visitor wants it.
- If it sent visitors to a new address, set up a redirect on the server (status 301) or in the redirect settings of your CMS.
- If you cannot change the server, redirect without a delay: `content="0; url=/new-page"`.
wrong:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Departures - City Bus Station</title>
    <meta http-equiv="refresh" content="300"></head>
    <body><main><h1>Departures</h1>
    <p>Line 12 to Old Town leaves at 2:05 PM.</p>
    </main></body>
    </html>
right:
    <!DOCTYPE html>
    <html lang="en">
    <head><title>Departures - City Bus Station</title></head>
    <body><main><h1>Departures</h1>
    <p>Line 12 to Old Town leaves at 2:05 PM.</p>
    </main></body>
    </html>
check: Search the source code of the page for "refresh". Then leave the page open for a few minutes. It must not reload or change its address.

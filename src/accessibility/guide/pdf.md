## pdf-untagged
title: PDF without the hidden structure screen readers need
criteria: 1.3.1, 1.3.2
users: blind, low-vision, cognitive
fix-by: content, design
effort: medium
why: Tags are hidden labels that mark headings, paragraphs, lists and tables in a PDF. Without them, a screen reader has to guess the reading order and may mix up columns. Blind readers cannot jump to a heading or move through a table cell by cell.
fix:
- Go back to the source document, use its real heading, list and table features, and export it as PDF again. Do not use "Print to PDF", because it drops the structure.
- Word: choose File > Save As > PDF. On Windows, open More options > Options and select "Document structure tags for accessibility". On Mac, select "Best for electronic distribution and accessibility".
- LibreOffice: choose File > Export As > Export as PDF and select "Tagged PDF (add document structure)". Google Docs: choose File > Download > PDF Document again, because older downloads may have no tags.
- InDesign: give each paragraph style a PDF tag with "Edit All Export Tags" in the Paragraph Styles panel. Then choose File > Export > Adobe PDF (Interactive) and select "Create Tagged PDF".
- If the source is lost, open the PDF in Acrobat Pro and choose All tools > Prepare for accessibility > Automatically tag PDF. Then correct wrong headings and reading order by hand.
check: Open the PDF in Adobe Acrobat Reader, press Ctrl+D (Cmd+D on Mac) and look at the Description tab. "Tagged PDF" must say "Yes".

## pdf-scanned
title: Scanned PDF that contains only pictures of text
criteria: 1.1.1, 1.4.5
users: blind, low-vision, cognitive
fix-by: content
effort: high
why: The pages are pictures, so there are no words to read aloud, search or copy. A screen reader announces an empty page. People with low vision get blurry letters when they enlarge the text and cannot change its colors.
fix:
- Find the original document and export it instead of scanning a printout. In Word: File > Save As > PDF > More options > Options, select "Document structure tags for accessibility".
- If the original is lost, open the scan in Acrobat Pro, choose All tools > Scan & OCR > In this file, set the language of the text and select "Recognize text".
- Proofread the result with Scan & OCR > Correct recognized text. Look closely at names, numbers and dates.
- Then choose All tools > Prepare for accessibility > Automatically tag PDF. Text recognition gives you the words, but not reliable headings or reading order.
- If the pages really are photos or drawings, tag the file and describe each one with Prepare for accessibility > Add alternate text.
check: Open the PDF in Adobe Acrobat Reader, because some browsers recognize text in pictures on their own. Search for a word you can see on the page. If it is not found, the page is still a picture.

## pdf-title-missing
title: PDF that does not show a document title
criteria: 2.4.2
users: blind, cognitive, low-vision
fix-by: content
effort: low
why: The title names the window or tab, and a screen reader reads it first. Without it, people get a file name such as "doc_final_v3.pdf" and cannot tell what they opened or which of several open documents they need.
fix:
- Word: fill in "Title" under File > Info, then export again with File > Save As > PDF > More options > Options and select "Document properties".
- LibreOffice: fill in the title under File > Properties > Description. Then choose File > Export As > Export as PDF and select "Display document title" on the User Interface tab.
- InDesign: fill in "Document Title" under File > File Info. When you export the PDF, set "Display Title" to "Document Title" on the Advanced tab.
- Without the source, or if the file name still shows, press Ctrl+D (Cmd+D on Mac) in Acrobat Pro. Fill in "Title" on the Description tab, set "Show" to "Document Title" on the Initial View tab and save.
- Write a title that tells the content apart from other files, such as "Price list 2026, City Swimming Pool".
check: Open the PDF in Adobe Acrobat Reader and look at the tab or the title bar. It must show a meaningful title, not the file name.

## pdf-language-missing
title: PDF without a language setting
criteria: 3.1.1
users: blind, low-vision, cognitive
fix-by: content
effort: low
why: Programs that read text aloud choose the voice and pronunciation from the language of the document. Without it, a Spanish brochure may be read with English pronunciation, and listeners cannot understand the words.
fix:
- Word: select all text with Ctrl+A, choose Review > Language > Set Proofing Language and pick the language the text is written in.
- Then export again with File > Save As > PDF > More options > Options and select "Document structure tags for accessibility".
- LibreOffice: choose Tools > Language > For All Text and pick the language. Then choose File > Export As > Export as PDF and select "Tagged PDF (add document structure)".
- Without the source, open the PDF in Acrobat Pro, press Ctrl+D (Cmd+D on Mac), open the Advanced tab, set "Language" under Reading Options and save.
- If Acrobat Pro does not list your language, type its short code into the same field, such as `cs` for Czech.
check: Open the PDF in Adobe Acrobat Reader, press Ctrl+D (Cmd+D on Mac) and open the Advanced tab. "Language" must show the language the text is written in.

## pdf-figure-alt
title: Images in a PDF without alternative text
criteria: 1.1.1
users: blind, low-vision
fix-by: content
effort: low
why: Screen readers read the alternative text aloud in place of the image. Without it, blind readers hear only "graphic" and miss what a chart, map or photo in the document tells everyone else.
fix:
- Word: right-click the image, choose "View Alt Text" and describe in one or two sentences what the image tells the reader. Then export the PDF again.
- If the image is only decoration, select "Mark as decorative" in the same pane. Screen readers then skip it.
- For a chart, write the main result and the key numbers. Put the full data in the text or in a table next to it.
- Google Docs: right-click the image, choose "Alt text", describe it, then choose File > Download > PDF Document.
- Without the source, open the PDF in Acrobat Pro and choose All tools > Prepare for accessibility > Add alternate text. Describe each image or select "Decorative figure".
check: In Adobe Acrobat Reader, rest the mouse on a photo: its alternative text appears in a small box. For drawn charts, read the text under Prepare for accessibility > Add alternate text in Acrobat Pro.

## pdf-headings-missing
title: PDF with several pages but no headings
criteria: 1.3.1
users: blind, low-vision, cognitive
fix-by: content
effort: medium
why: Screen reader users jump from heading to heading to find the part they need. In this file no text is marked as a heading, even if some of it looks like one, so they have to listen from the first page on.
fix:
- Word: click in each section title and pick a style under Home > Styles: "Heading 1" for the main title, "Heading 2" for sections. Bold text and the "Title" style do not count as headings.
- Then export again with File > Save As > PDF > More options > Options and select "Document structure tags for accessibility".
- LibreOffice: use the paragraph styles "Heading 1" and "Heading 2". Google Docs: set the headings under Format > Paragraph styles. Then export the PDF again.
- Without the source, choose All tools > Prepare for accessibility > Fix reading order in Acrobat Pro. Draw a box around each section title and select "Heading 1", "Heading 2" and so on.
- If the text really has no sections, for example a long letter, nothing has to change.
check: In Word, select "Navigation Pane" on the View tab: every section title must be listed. In Acrobat Pro, View > Show/Hide > Side panels > Accessibility tags must list tags such as H1 and H2.

## pdf-table-headers
title: Table in a PDF without header cells
criteria: 1.3.1
users: blind, low-vision
fix-by: content
effort: low
why: A screen reader can read the column header together with each value, such as "Price, 290". When no cell is marked as a header, blind readers hear bare numbers and have to remember which column each one belongs to.
fix:
- Word: click in the first row, select "Header Row" on the Table Design tab and "Repeat Header Rows" on the Table Layout tab. If the first column names the rows, select "First Column" too. Then export the PDF again.
- LibreOffice: give the header cells the paragraph style "Table Heading". Google Docs: right-click the first row and choose "Pin header up to this row". Then export the PDF again.
- Without the source, choose All tools > Prepare for accessibility > Fix reading order in Acrobat Pro, click the table and select "Table Editor".
- In the Table Editor, right-click each header cell, choose "Table Cell Properties", select "Header Cell" and set the scope to "Column" or "Row".
- If the table only places blocks of text side by side, it needs no header cells. Use text columns in the source document instead of a table.
check: In Acrobat Pro, open the table in the Table Editor (Prepare for accessibility > Fix reading order). Header cells must be labeled TH, all other cells TD.

## pdf-bookmarks-missing
title: Long PDF without bookmarks
criteria: none
users: keyboard, blind, low-vision, cognitive
fix-by: content
effort: low
why: Bookmarks are the clickable table of contents beside the pages. This PDF has more than 20 pages but no bookmarks. To find one section, people have to scroll or press Page Down again and again, which is slow without a mouse and tiring at high zoom.
fix:
- Word: give the section titles heading styles, then choose File > Save As > PDF > More options > Options and select "Create bookmarks using" with "Headings".
- LibreOffice: use heading styles, then choose File > Export As > Export as PDF and select "Export outlines" on the General tab.
- Without the source, open the Bookmarks panel in Acrobat Pro, choose "New Bookmarks From Structure" in its Options menu and pick the heading tags, such as H1 and H2.
- If the PDF has no heading tags, add bookmarks by hand: select a section title on its page and press Ctrl+B (Cmd+B on Mac).
- To show the bookmarks when the file opens, press Ctrl+D (Cmd+D on Mac) in Acrobat Pro and set "Navigation tab" on the Initial View tab to "Bookmarks Panel and Page".
check: Open the PDF and show the bookmarks panel (called document outline in some browsers). Select two or three entries: each must lead to the right section.

## pdf-assistive-blocked
title: PDF security settings that block screen readers
criteria: 4.1.2
users: blind, low-vision, cognitive
fix-by: content
effort: low
why: The file is protected so that other programs may not read its text. A screen reader that respects this setting reads nothing or only a warning. Blind readers can be locked out, while everyone else can read the pages.
fix:
- Open the PDF in Acrobat Pro, press Ctrl+D (Cmd+D on Mac), open the Security tab, select "Change Settings" and enter the permissions password if asked.
- Select "Enable text access for screen reader devices for the visually impaired" and save the file. Printing and editing can stay restricted.
- If the file needs no protection, set "Security Method" on the same tab to "No Security" and save.
- If nobody knows the password, export the PDF again from the source document without restrictions and replace the file on the website.
- LibreOffice: if you set a permission password on the Security tab of the PDF export, keep "Enable text access for accessibility tools" selected.
check: Open the PDF in Adobe Acrobat Reader, press Ctrl+D (Cmd+D on Mac) and open the Security tab. "Content Copying for Accessibility" must say "Allowed".

## pdf-unreadable
title: PDF that could not be opened and was not checked
criteria: none
users: blind, low-vision
fix-by: content
effort: low
why: Nothing in this file was checked, so it may be fine or it may have problems. The file may be damaged, protected with a password, too large or not downloaded completely. If visitors cannot open it either, nobody gets the information in it.
fix:
- Open the PDF from your website, not from your own disk, in a browser and in Adobe Acrobat Reader. If you see an error or a login page instead, correct the link or upload the missing file.
- If it opens, check it by hand in Acrobat Pro with All tools > Prepare for accessibility > Check for accessibility.
- If it is damaged, export it again from the source document (Word: File > Save As > PDF) and replace the file on the website.
- If it asks for a password that visitors do not need, press Ctrl+D (Cmd+D on Mac) in Acrobat Pro, open the Security tab, set "Security Method" to "No Security" and upload the saved file.
- If it is larger than 100 MB, it is too large for this check. Make it smaller with All tools > Compress a PDF in Acrobat Pro, or split it into several files.
check: Open the PDF from the website in a private browser window. All pages must appear, and you must be able to select the text.

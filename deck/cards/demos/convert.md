---
title: "Demo: convert a document"
summary: Drop a PDF or an image and see emon's semantic HTML and JSON Model, made in your browser.
tags: [demos, browser, javascript, ocr]
slug: demos/convert
---

# Demo: convert a document

emon runs in this page in WebAssembly, inside a Worker. The file stays in your
browser: emon reads it by range from the `File` you picked. A PDF with a healthy
text layer never loads pdfium (about 5 MiB, for drawing pages) or Tesseract
(about 10 MiB, for reading pictures of text). Scans and photos load them on
first use.

<deck-demo id="convert" src="/demos/convert.js"></deck-demo>

## Good to know

- **Browsers.** emon's module needs WebAssembly's standardised exception
  handling: Chrome 137, Firefox 131, Safari 18.4 or newer. Large pages are
  limited to 64 megapixels when drawn.
- **Fonts.** pdfium draws a font that a PDF names but does not embed from its
  own built-in set, so lettering inside a figure may differ a little from a
  desktop viewer. The HTML's text is the PDF's own.
- **OCR** in this demo uses Tesseract with the English model only.
- **Free software.** emon is MIT-licensed. pdfium, Tesseract and the other
  components this page loads are listed with their licences in
  [THIRD_PARTY_NOTICES](/runtime/THIRD_PARTY_NOTICES.txt); the
  [build manifest](/runtime/build.json) lists versions and checksums.

The same conversion from code: see [JavaScript](?c=hosts/js) and the
[Model](?c=model).

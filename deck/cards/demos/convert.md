---
title: "Demo: convert a document"
summary: Drop a PDF or an image and see emon's semantic HTML and JSON Model, made in your browser.
tags: [demos, browser, javascript, ocr]
slug: demos/convert
---

# Demo: convert a document

emon runs in this page in WebAssembly, inside a Worker. The file stays in your
browser: emon reads it by range from the `File` you picked. The demo loads pdfium for rendering and Tesseract for recognition on demand. OCR effort ranges from 0 (skip) to 4 (check every page). The default 2 checks scans, substantial images and weak or hidden text. For field values and their sources, try [interpretation](?c=demos/interpret).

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

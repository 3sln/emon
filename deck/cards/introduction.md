---
title: Introduction
summary: PDFs and images in, semantic HTML and a JSON Model out. Built for scraping.
tags: [getting started, overview]
slug: introduction
---

# emon

**PDFs and images in, semantic HTML out. Built for scraping.**

emon reads a PDF, or a PNG, JPEG or TIFF image of a page, and gives you what a scraper wants: the text in reading order, headings and sections, lists, tables with their header rows and spans, figures with captions, footnotes, links, and the page and place everything came from. Scans are read with OCR. The result is semantic HTML or a JSON [Model](?c=model) you can walk, with a confidence on every node.

- **Local by design.** Nothing is uploaded. In the browser emon runs as WebAssembly; elsewhere it is a library or a command-line tool on your machine. No telemetry.
- **One specification, every host.** The core is written once in [kin](https://github.com/3sln/kin) and generated into Rust, Go, Java and C#. The browser (WebAssembly), the C library, the babashka pod and the CLI are the Rust build. Every host gives the same bytes for the same input, and the project's gates hold them to it.
- **Evidence, not guesses.** Each node carries its page, region (`at`), source (`src`), a calibrated confidence (`conf`) and warning `flags`. What emon dropped (watermarks, page numbers, repeated header rows) is listed in a ledger.
- **MIT licensed.** No GPL-family code is in any build.

## Try it

- [Convert a document](?c=demos/convert): drop a PDF or image into the in-browser demo.
- [Financial marks](?c=demos/financial-marks): tag labels such as "Total" or "Amount due" in a converted document with the opt-in financial embedding.

## What you get

A PDF table with grouped headers. Plain text extraction (`pdftotext -layout`) gives aligned spaces:

```text
         Product                            2024                      2025
                                    Units          Revenue    Units          Revenue
 Alpha                              1000           $20,000    1100            $23,000
 Beta                               1120            $21,311   1190            $24,197
```

emon gives a table, with both header rows and their spans intact:

```html
<table>
  <thead>
    <tr>
      <th scope="col" rowspan="2">Product</th>
      <th scope="col" colspan="2">2024</th>
      <th scope="col" colspan="2">2025</th>
    </tr>
    <tr>
      <th scope="col">Units</th>
      <th scope="col">Revenue</th>
      <th scope="col">Units</th>
      <th scope="col">Revenue</th>
    </tr>
  </thead>
```

Footnotes become `<aside role="doc-footnote">` linked from `<a role="doc-noteref">`, columns are read in order, running headers and page numbers leave the flow, and a page with no text layer is read with OCR.

## How it works

Conversion is a pure function of the input and the answers to its requests. The engine *plans*: it asks for byte ranges, a page render or an OCR reading. The host *fulfils* each request through a port (pdfium draws pages, an [OCR engine](?c=ocr) reads them). The engine then builds the Model, and a writer turns it into HTML or JSON. Answers can be recorded as a transcript and replayed byte for byte on any host.

A born-digital PDF (one with a real text layer) needs nothing but the library. Scans, images and figure assets need a renderer, and reading scans needs an OCR engine. A host without them still works and answers `unsupported` for what needs them.

## How accurate is it

The bar is *useful for scraping*: the words come out right and in reading order, the structure is mostly what a person would see, and where emon is unsure it says so through `conf` and `flags`.

- **Born-digital PDFs are the strong case**: text, reading order across columns, headings, lists, ruled and unruled tables, footnotes, drop caps, watermarks.
- **Scans are weaker**: OCR makes character errors, ruled tables in scans lose some column boundaries, and faint stamps are missed.
- **Charts are pictures**: their labels are kept as text, not as data.
- **Not supported**: JBIG2 and JPEG 2000 images (the rest of the page converts), drawn form boxes without an AcroForm, and XFA-only forms.
- **Not goals**: signature validation, hOCR or Markdown exporters, Word, Excel or EPUB inputs.

The project scores itself against ground truth on every change (character error rate, reading order, table tree-edit similarity, heading and figure precision and recall), and the scoreboard only moves up.

## Where next

- [Getting started](?c=getting-started): install and a first conversion in every host.
- [Hosts](?c=hosts): one card per language.
- [Command line](?c=cli), [Options](?c=options), [The Model](?c=model), [OCR engines](?c=ocr).
- [Marks](?c=marks) and [financial marks](?c=financial-marks): tag labels in a Model for a crawler to use.
- The normative specification is [SPEC.md](https://github.com/3sln/emon/blob/main/SPEC.md).

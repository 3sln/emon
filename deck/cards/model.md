---
title: The Model
summary: The JSON tree emon builds, its conventions and key fields, and how HTML comes from it.
tags: [model, json, html, reference]
slug: model
---

# The Model

emon converts a document in two steps. First it builds a **Model**: one tree of blocks (sections, headings, paragraphs, lists, tables, figures, notes) with the page, the place on the page, the sources and a confidence for every node. Then a writer turns it into text. The JSON writer is a faithful dump; the HTML writer is a pure function of the Model that adds nothing it does not hold.

The JSON form is described by [schema/emon-1.json](https://github.com/3sln/emon/blob/main/schema/emon-1.json) (JSON Schema 2020-12). Model versions are `1.0` to `1.7`; a minor version only adds, and a reader must ignore keys it does not know. The full field tables, generated from the schema, are in [docs/model.md](https://github.com/3sln/emon/blob/main/docs/model.md).

## Reading it

Every host hands you the Model as an object you can walk (`root()`, `kind()`, `text()`, `children()`, `attr(name)`, regions and sources: see the [host cards](?c=hosts)) and can serialise it as JSON or HTML.

| What you want | Where |
|---|---|
| the words, in reading order | `text` of each leaf block (`paragraph`, `heading`, `cell`, ...), walking `children` |
| where a node is | `at`: regions `[page, x0, y0, x1, y1]` in points, origin top-left, y down, rotation applied |
| how sure emon is | `conf`, 0..1000, calibrated: of nodes of a kind with `conf` near 900, about 90 % are right |
| where the text came from | `src`: `text` (PDF text layer), `ocr`, `trace`, `vector`, `struct`, `annot`, `outline`, `infer` |
| what to double-check | `flags` (`low-conf`, `ocr-only`, `text-layer-suspect`, `reconstructed`, ...), and `conf` below your threshold |
| what was left out | `dropped` (the ledger), and `furniture` (running headers and footers) |

## Conventions

- **`text` first.** A leaf block carries `text`, its plain text in reading order. `inlines` appears only when it carries information (a style, a link, a note reference, a line break, a drop cap). A scraper never has to walk `inlines` to get the words.
- **Absent is omitted**, never `null` (except `settings.locale`).
- **Ids** are integers, unique, in document order, and stable for the same input and settings: you can cite `id 57` across runs and hosts.
- **Geometry** is in points with at most two decimals, in page space as displayed (rotation, crop box and EXIF orientation applied).
- **Text** is Unicode NFC, ligatures expanded, soft hyphens removed, right-to-left text in logical order. A line-end hyphen is kept unless a `locale` hint allows joining.
- **Canonical bytes.** The same Model always serialises to the same bytes, on every host.

## The document

The top level holds `emon` (the version), `body` (the `document` node), `pages` (size, rotation, `kind` of `vector`, `scanned`, `mixed` or `image`, and the text layer's `health`), `furniture`, `dropped`, `settings`, and when present `meta` (the PDF's metadata), `source`, `assets`, `readers` (the OCR engines that composed readings) and `profile` (`thermal-receipt` for roll-format point-of-sale receipts).

## Block kinds

| Kind | Contains | HTML |
|---|---|---|
| `section` | `heading`, blocks, nested sections | `<section>` |
| `heading` | inlines; `level`, `number` | `<h1>` to `<h6>` (deeper levels add `aria-level`) |
| `paragraph` | inlines | `<p>` |
| `list`, `item` | items; `ordered`, `marker`, `value` | `<ul>` / `<ol>`, `<li>` |
| `table`, `rowgroup`, `row`, `cell` | `header`, `rowspan`, `colspan`, `continued` | `<table>`, `<thead>`/`<tbody>`/`<tfoot>`, `<tr>`, `<th scope>`/`<td>` |
| `caption` | inlines; `label` | `<caption>` or `<figcaption>` |
| `figure` | `caption`; `subkind`, `labels`, `asset` | `<figure role="img">`, an `<img>` only with an asset |
| `seal` | `name`, `date`, `signed` | `<figure data-emon-kind="stamp">` |
| `note` | blocks; `role`, `marker` | `<aside role="doc-footnote">` |
| `field` | `name`, `type`, `value`, `checked` | `<span data-emon="field">`, never a live `<input>` |
| `furniture` | `role`, `pages` | `<aside data-emon="furniture">` or `<footer data-emon="furniture">` |
| `break` | `page`, `label` | an empty page-milestone `<span>` |
| `separator` | `text`, `at` | `<hr>` for a printed rule in a receipt |
| `deflist`, `term`, `definition` | `Label: value` rows: a `term` (its colon as printed), then its `definition` | `<dl>`, `<dt>`, `<dd>` |
| `toc`, `entry` | Table of contents (Model `1.7`) with entry titles, levels and page labels | `<nav aria-label="Contents">` with nested ordered lists |

Running page numbers can become page labels even when the PDF tags them as content. A repeated title beside the number can leave the body with it. Check `furniture` for retained templates and `dropped` for omitted text.

`formula`, `code` and `quote` are specified but deferred.

## Text breaks, lines and metadata

Three additions serve crawlers that work on short printed labels:

- **`textBreaks`** (Model `1.4`): on a paragraph, heading or cell, sorted Unicode-scalar offsets inside `text` where a strong horizontal gap separated OCR words on one line. The text itself is unchanged.
- **`lines`** (Model `1.5`, with `detail: lines`): on a heading, paragraph or cell whose text is its own, one `[start, end, page, x0, y0, x1, y1]` per printed line: scalar offsets into `text` and the line's box. A `deflist` also requires at least `1.5`.
- **`metadata`** holds a list of records on a node. The [semantic index](?c=interpretation) addresses a record by node ID and position.

## From the Model to HTML

The HTML is semantic and unstyled. It uses the element a reader would expect and puts what HTML has no word for in `data-emon-*` attributes. A table from `samples/invoice.pdf`:

```html
<table>
  <thead>
    <tr>
      <th scope="col">Item</th>
      <th scope="col" data-emon-align="start">Description</th>
      <th scope="col">Qty</th>
      <th scope="col">Unit price</th>
      <th scope="col">Amount</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td>A-100</td>
      <td data-emon-align="start">Copper pipe 15mm x 3m</td>
      <td data-emon-align="end">40</td>
      <td data-emon-align="end">6.50</td>
      <td data-emon-align="end">260.00</td>
    </tr>
  </tbody>
</table>
```

The HTML options (ids, geometry, confidence, the ledger) are listed in [Options](?c=options).

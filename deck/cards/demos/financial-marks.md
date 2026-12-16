---
title: "Demo: multilingual financial marks"
summary: Mark totals, taxes, balances, dates and times on receipts, invoices and statements in seven languages, and tune the tags live.
tags: [demos, marks, financial, crawl, i18n]
slug: demos/financial-marks
---

# Demo: multilingual financial marks

A crawler that reads receipts, invoices and bank statements needs to find the
captions it cares about (*Total*, *Gesamtbetrag*, *合計*, *Nouveau solde*) in
whatever language and layout a document uses. This demo runs the whole loop in
your browser:

1. **emon converts** the document into a Model (WebAssembly, in a Worker).
2. **The marks pass** picks short label-like runs as candidates and asks the
   **opt-in financial label embedding** about each one. A tag applies when a
   candidate reaches the cutoff of one of its include terms and stays below
   every exclude term.
3. **A small integrator written for this demo** picks a value for each marked
   label: the rest of the block, the nearest block to its right, or the block
   below, when it looks like an amount, a date or a time.

Steps 1 and 2 are emon. Step 3 is the part your application owns: emon gives
evidence, not answers. See [Marks](?c=marks) and
[Financial marks](?c=financial-marks).

> **Opt-in and local.** The financial embedding (`@3sln/emon-marks-financial`,
> 19 dimensions, 76 KiB of int8 weights) is a separate add-on, not part of
> emon's core. Here it is fetched once and runs in this page. Documents are not
> uploaded.

<deck-demo id="financial-marks" src="/demos/financial-marks.js"></deck-demo>

## What to try

- **Tags.** The defaults use English terms only, so every German, French,
  Spanish, Finnish, Japanese and Chinese match comes from the model. Add
  *Rechnungsdatum*, *Uhrzeit*, *总计* or *Välisumma* as include terms and watch
  the **Crawl** score change.
- **Candidates.** Type any phrase into the probe to see how close each
  candidate is to it. Lower or raise a cutoff and see which labels cross it.
- **Crawl** converts every sample and scores the extracted fields against each
  document's answer key.
- **Your own document.** Upload a PDF or an image. OCR in this demo is English
  only; born-digital PDFs work in any language.

## The samples

Fifteen synthetic documents: receipts, invoices and bank statements in English,
German, French, Spanish, Finnish, Japanese and Chinese. Every business, person
and figure in them is invented. They are printed from HTML by headless Chrome
(`bb deck-samples`), so they are born-digital PDFs.

The cosines in the tables are recomputed with the same embedding; the
recognizer itself reports tags only. The answer key is for this demo. Choose
real operating points on your own validation documents.

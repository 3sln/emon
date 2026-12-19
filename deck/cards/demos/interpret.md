---
title: "Demo: interpret a document"
summary: Inspect fields and tables, trace them to document nodes and check 15 samples in seven languages.
tags: [demos, interpretation, financial, i18n]
slug: demos/interpret
---

# Interpret a document

Choose a receipt, invoice or statement, or open your own document. Add a locale hint if you have one. **Interpret** runs the candidate SDK in a local worker with the full dictionary and OCR level 2. Image recognition uses English Tesseract. The multilingual samples use PDF text.

<deck-demo id="interpret" src="/demos/interpret.js"></deck-demo>

Expand a node to see its metadata. **JSON** shows the [document and index](?c=interpretation), including source boxes and PDF references where available.

**Crawl** checks the sample PDFs without locale hints. It compares 56 printed values, ignoring spacing and Unicode compatibility differences. The reference date can be an issue date, the balance a closing balance and the total an amount due. Expand each result to see mismatches. These synthetic examples are development checks. They measure neither unseen documents nor line item accuracy.

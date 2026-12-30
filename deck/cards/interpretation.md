---
title: Interpretation
summary: Find fields, scoped tables and their sources using the semantic index.
tags: [model, interpretation, dictionary, javascript]
slug: interpretation
---

# Interpretation

Use [conversion](?c=demos/convert) for HTML or a reconstructed [Model](?c=model). Use [interpretation](?c=demos/interpret) when you also want to find values by meaning. This preview supports document resolution in JavaScript, Rust, Go, Java and C#.

The **document** keeps layout, text and node metadata. The **index** lists facets in order. Each facet gives a key, a document node ID and the position of a metadata record on that node. Keys can repeat. Keep the parent and node references when grouping transactions or line items across sections. A table can carry a role and column annotations. Unclassified content remains readable.

## Browser example

Serve the package’s `interpret.wasm` as a static file. Pass a browser File as `file` and omit the locale hint when unknown.

```js
import { Emon } from '@3sln/emon'
import { resolveDocument } from '@3sln/emon/interpret'
import { EVERYTHING } from '@3sln/emon/lexicons/everything'

const emon = await Emon.load(fetch('/interpret.wasm'))
const { document: doc, index } = await resolveDocument(emon, file, EVERYTHING, {
  localeGuess: 'fi-FI'
})
const nodes = new Map()
function visit(node) {
  if (node.id != null) nodes.set(node.id, node)
  node.children?.forEach(visit)
  node.inlines?.forEach(visit)
}
visit(doc.body)
doc.furniture.forEach(visit)
for (const facet of index.facets) {
  const record = nodes.get(facet.node).metadata[facet.metadata]
  console.log(facet.key, record)
}
```

This example uses the PDF text layer. For scans, register [rendering and OCR adapters](?c=hosts/js). For a smaller dictionary, import individual shards and pass an array of strings in place of `EVERYTHING`.

```js
import { SHARD as labels } from '@3sln/emon/lexicons/sv/generic'
import { SHARD as receipt } from '@3sln/emon/lexicons/sv/receipt'
import { SHARD as dates } from '@3sln/emon/lexicons/sv/document'
const shards = [labels, receipt, dates]
```

See the [interpretation guide](https://github.com/3sln/emon/blob/main/docs/interpretation.md) for custom dictionaries, normalized OCR and Rust examples.

## Reviewing a value

On receipts, a company suffix can help identify the merchant. An `organization` record keeps the original `value` and adds `canonical` when the suffix has been normalized, for example from `SA DE CV` to `S.A. DE C.V.`.

Inspect the printed value alongside the inferred amount, currency or date when available. Check the locale evidence in `index.context`. Word references link to `index.sources` by word ID. Some values have several boxes or PDF operators. Sensitivity tags help identify fields for review. They cannot guarantee that every private detail has been found.

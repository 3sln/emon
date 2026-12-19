# Emon financial marks

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

The optional JavaScript add-on ships a financial label embedding. Configure
your own tags and per-phrase similarity cutoffs, then register the recognizer
under a name of your choice.

```js
import { annotate } from '@3sln/emon-marks';
import {
  createFinancialEmbeddingRecognizer,
  loadBundledFinancialEmbedding,
} from '@3sln/emon-marks-financial';

const embedding = await loadBundledFinancialEmbedding();
const financial = createFinancialEmbeddingRecognizer(embedding, {
  mark: {
    payable: {
      include: [
        { text: 'Amount Due', minCosine: 0.8 },
        { text: 'Grand Total', minCosine: 0.85 },
      ],
      exclude: [{ text: 'Subtotal', minCosine: 0.9 }],
    },
    total: { include: [{ text: 'Total', minCosine: 0.8 }] },
  },
});

const annotated = await annotate(model, { recognizers: { financial } });
```

A tag applies when at least one include term reaches its cutoff and every
exclude term falls below its cutoff. A candidate can receive multiple tags.
Marks identify the named recognizer and span in the original text. A crawler
can use the marks together with other evidence from the document. The cutoffs
in this example are illustrative.

For a separate artifact, use `loadEmbedding(manifest, weights)`. The loader
validates the projection shape and checks the SHA-256 of the int8 weights.
The same embedding encodes both candidate text and configured terms.

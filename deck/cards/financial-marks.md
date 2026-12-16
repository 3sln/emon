---
title: Financial marks
summary: The opt-in financial label embedding. Tag labels like Total or Amount Due by similarity, with your own terms and cutoffs.
tags: [marks, financial, embedding, add-on, crawling]
slug: financial-marks
---

# Financial marks

Financial marks is an **opt-in add-on**, not part of the emon core. It ships a small learned label embedding and a [mark recognizer](?c=marks) built on it. You configure the tags and the phrases that define each one, and the recognizer tags printed labels whose meaning is close to them, across wordings, languages and OCR noise. It runs locally, like the rest of emon; nothing is sent anywhere.

Try it in the [financial marks demo](?c=demos/financial-marks).

## The model

- A **19-dimensional projection** of hashed text features (4096 signed buckets) into a unit vector, with 77,824 signed int8 weight bytes. The manifest format is `emon-label-embedding/1`, and loaders check the SHA-256 of the weights.
- The same embedding encodes both the candidate text and your configured terms, so similarity is a cosine between the two.
- It was trained and evaluated on receipt totals and transaction dates and times. The training corpus study is `financial/label-training/financial-sale-time-v1`, and the shipped files match its selected artifact byte for byte. It is MIT licensed.

## Rules: include, exclude, minCosine

Each tag has a list of `include` terms and an optional list of `exclude` terms. Every term has its own `minCosine` cutoff in [-1, 1].

A candidate receives a tag when **at least one include term reaches its cutoff and every exclude term stays below its cutoff**. Each tag is checked independently, so one label can receive several tags (`Grand Total` may be both `payable` and `total`). Use exclude terms to keep near neighbours out, such as `Subtotal` from a total.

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

The cutoffs here are illustrative. Choose operating points on independent validation data for the phrases you use. For a separate projection artifact, use `loadEmbedding(manifest, weights)` instead of the bundled one.

## What a mark is, and is not

A mark identifies a label: the recognizer's name, the tag, and the span in the original text as read. It does not pick the amount. On a line reading `Transaction time: 14:35`, a matching rule marks `Transaction time`. Your crawler then uses the marks together with the document structure and neighbouring values (the cell to the right, the number on the same line, the table's footer row) to decide what to extract. OCR and candidate selection can still miss printed captions.

## Packages

Use the same preview version for the core SDK and the add-on.

| SDK | Package | Entry point |
|---|---|---|
| JavaScript | `@3sln/emon-marks-financial` (with `@3sln/emon-marks`) | `createFinancialEmbeddingRecognizer`, `loadBundledFinancialEmbedding` |
| Dart and Flutter | `emon_marks_financial` (with `emon_marks`) | `createFinancialEmbeddingRecognizer`, `loadBundledFinancialEmbedding` |
| Go | `github.com/3sln/emon/go-financial-marks` | `financialmarks.NewDefaultEmbeddingRecognizer` |
| Rust | `emon-financial-marks` | `FinancialEmbeddingRecognizer::new`, `annotate_embedding_model` |
| Java | `com.3sln:emon-marks-financial` | `FinancialEmbeddingRecognizer.createDefault` |
| .NET | `Emon.Marks.Financial` | `FinancialEmbeddingRecognizer.CreateDefault` |
| C | `emon_financial_marks.h`, a static library beside the C bundle | `emon_financial_create_default`, `emon_financial_annotate` |

### Install from the preview archives

| SDK | Install from the release assets |
|---|---|
| JavaScript | Install both `3sln-emon-marks` tarballs with `npm install ./<tarball> ./<financial-tarball>`. |
| Dart and Flutter | Extract both Dart tarballs and use local path dependencies for `emon_marks` and `emon_marks_financial`. |
| Go | Extract `emon-go-financial-marks-v<version>-proxy.zip`. Use its `go-proxy` directory as a file proxy with a fallback to `https://proxy.golang.org`, then require `github.com/3sln/emon/go-financial-marks` at the preview version. |
| Rust | Extract the `.crate` and add a Cargo path dependency pointing to that directory. |
| Java | Extract the Maven bundle and point your build at the local Maven repository it contains. |
| .NET | Use the directory containing the downloaded `.nupkg` as a NuGet package source and reference `Emon.Marks.Financial` at the preview version. |
| C | Extract the archive for your desktop target and link the add-on library beside the matching Emon C bundle. |

Verify downloads with `financial-marks-SHA256SUMS`; `financial-model-inputs.json` records the source commit and both model hashes.

## Other SDKs

```go
import financialmarks "github.com/3sln/emon/go-financial-marks"

recognizer, err := financialmarks.NewDefaultEmbeddingRecognizer(map[string]financialmarks.EmbeddingRule{
    "checkout.total": {
        Include: []financialmarks.EmbeddingTerm{{Text: "Amount Due", MinCosine: 0.90}},
        Exclude: []financialmarks.EmbeddingTerm{{Text: "Subtotal", MinCosine: 0.95}},
    },
})
if err != nil {
    return err
}
annotated, err := recognizer.Annotate(model)
```

```rust
use std::collections::BTreeMap;

use emon_financial_marks::{
    annotate_embedding_model, load_bundled_financial_embedding, EmbeddingRule,
    EmbeddingTerm, FinancialEmbeddingRecognizer, MarkSource,
};

let mark = BTreeMap::from([(
    "receipt/total".into(),
    EmbeddingRule {
        include: vec![EmbeddingTerm { text: "Amount Due".into(), min_cosine: 0.8 }],
        exclude: vec![EmbeddingTerm { text: "Subtotal".into(), min_cosine: 0.9 }],
    },
)]);
let recognizer = FinancialEmbeddingRecognizer::new(load_bundled_financial_embedding()?, mark)?;
let annotated = annotate_embedding_model(&model, &recognizer, MarkSource::new("financial")?)?;
```

```java
var recognizer = FinancialEmbeddingRecognizer.createDefault(Map.of(
    "total", new Rule(List.of(new Term("Total due", 0.90)),
                      List.of(new Term("Tax total", 0.88)))));
var marked = recognizer.adapter("financial").annotate(model);
```

```csharp
var recognizer = FinancialEmbeddingRecognizer.CreateDefault(
    new Dictionary<string, FinancialEmbeddingRule> {
        ["total"] = new(new[] { new FinancialEmbeddingTerm("Total due", 0.90) },
                        new[] { new FinancialEmbeddingTerm("Tax total", 0.88) }),
    });
var marked = recognizer.Annotate(model, "financial");
```

```c
const emon_financial_term terms[] = {
    {.tag = "receipt/total", .text = "Amount Due", .min_cosine = 0.8, .exclude = 0},
    {.tag = "receipt/total", .text = "Subtotal", .min_cosine = 0.9, .exclude = 1},
};
emon_financial_error error;
emon_financial_recognizer *recognizer = NULL;
int result = emon_financial_create_default("financial", terms,
    sizeof(terms) / sizeof(*terms), &recognizer, &error);
```

Every SDK refreshes only the marks of the source it annotates under and preserves marks from other sources. Offsets count Unicode scalars.

## Development

Building, staging and comparing marked receipt reports are covered in [tools/financial_marks/README.md](https://github.com/3sln/emon/blob/main/tools/financial_marks/README.md) and the model's [release/financial-model/README.md](https://github.com/3sln/emon/blob/main/release/financial-model/README.md).

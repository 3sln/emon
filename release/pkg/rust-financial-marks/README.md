# Emon financial marks for Rust

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

The optional add-on bundles a financial label embedding. Configure your own
tags and per-term cosine cutoffs, then annotate a Model under a named source.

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

A candidate receives every tag whose include term reaches its cutoff without an
exclude term reaching its cutoff. The cutoffs are illustrative. Annotation
preserves the printed text and refreshes only the selected source's body marks.

For an external projection, use `FinancialEmbedding::load` with the
`emon-label-embedding/1` manifest and signed int8 weights. It checks the
shape and SHA-256. Call `embed` for a unit vector or `matching_tags` on a
configured recognizer to score a text directly.

```sh
bb package --host rust-marks --financial-pack /path/to/embedding --check --require-all
```

# Emon financial marks for Go

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

This optional module supplies a financial label embedding and a recognizer for
application-defined tags. The recognizer reads printed label spans.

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

Each tag needs at least one include term. A candidate matches when it reaches
any include cutoff and stays below every exclude cutoff for that tag. One
label can receive multiple tags. The cutoffs above are example application
settings.

`Marks` returns replacement overlay records for an Emon Model 1.x JSON
document. It preserves existing marks from other sources. Offsets count
Unicode scalars in the block's original text. On a line reading
`Transaction time: 14:35`, a matching rule marks `Transaction time`.
The annotated model and the original can be used independently.

## Projections

`LoadDefaultEmbedding()` returns the bundled projection. To use an external
projection, pass an `emon-label-embedding/1` JSON manifest and signed int8
weights to `LoadEmbedding(manifest, weights)`. The loader verifies SHA-256
and accepts either a shared weight scale or one scale per axis, with optional
bias. Use `projection.Recognizer(source, rules)` to configure its provenance
and application rules.

The projection identifies its model via `Model()` and its output length via
`Dimensions()`. `Embed(text)` returns a fresh, caller-owned unit vector or
`nil` when the input has no nonzero projection. Compare vectors from the same
projection model.

## Local staging

Build a local Go file proxy from the checkout using the pinned projection:

```sh
python3 release/pkg/go-financial-marks/stage.py \
  --pack corpus/financial/label-training/absolute-cosine-financial-v1/base-related \
  --proxy "$proxy" --version "$version"
```

Supply the matching core Go module to the proxy alongside the optional
module. Use `--core-version` when the core and optional versions differ.
In the source checkout, `go test ./...` tests the standalone loader and
recognizer. The checkout also retains the historical classifier reference
tests.

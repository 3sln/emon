# Financial marking development

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../docs/interpretation.md) for the current approach.

The embedding recognizer in the opt-in financial add-on accepts
a unit-vector model and a map of caller-defined tags. Set a minimum cosine
similarity on each `include` or `exclude` term. The recognizer emits a tag
when the candidate reaches the cutoff of any include term and stays below
the cutoff of every exclude term. It checks each tag independently. The
crawler can use the resulting marks alongside the document structure and
neighboring values when choosing what to extract.

```js
const financial = createFinancialEmbeddingRecognizer(embedding, {
  mark: {
    'receipt/total': {
      include: [
        { text: 'Amount Due', minCosine: 0.8 },
        { text: 'Grand Total', minCosine: 0.85 },
      ],
      exclude: [{ text: 'Subtotal', minCosine: 0.9 }],
    },
    'receipt/payable': {
      include: [{ text: 'Payable Total', minCosine: 0.85 }],
    },
  },
});
const marked = await annotate(model, { recognizers: { financial } });
```

These example cutoffs illustrate the options. Set operating points with
independent validation data for the model and phrases in use.

Compare two marked receipt reports from the same pinned suite with
`node tools/financial_marks/compare-receipts.mjs REFERENCE.json CANDIDATE.json`.
The results include exact marks, confirmed wrong or absent-label marks, and
separate counts for unjudged marks and available exact candidates. Each field
is reported overall and by locale.

## Stage the opt-in add-ons

Pass a directory containing `manifest.json` in the
`emon-label-embedding/1` format and `weights.i8`.

```sh
bb package --host js-marks --host dart-marks --financial-pack model-directory --check --require-all
```

The same verified embedding stages with `--host go-marks`, `--host rust-marks`,
`--host java-marks`, `--host csharp-marks`, and `--host c-marks`. The consumer
checks load the bundled model and exercise independent tags and exclude terms.

The **Stage and verify financial embedding add-ons** workflow packages the
projection in `release/financial-model` at the selected Emon commit. After
the SDK and desktop C package checks pass, the release attaches separate
downloads for each SDK and C target and for the standalone model. Verify
downloads with `financial-marks-SHA256SUMS`. The
`financial-model-inputs.json` asset records the source commit and both
model hashes. Preview.7 packaged these downloads together in
`emon-financial-marks-0.3.0-preview.7.zip`.

## Install from the preview archives

Use the same preview version for the core SDK and its optional add-ons.

| SDK | Install from the release assets |
|---|---|
| JavaScript | Install both `3sln-emon-marks` tarballs with `npm install ./<tarball> ./<financial-tarball>`. |
| Dart and Flutter | Extract both Dart tarballs and use local path dependencies for `emon_marks` and `emon_marks_financial`. |
| Go | Extract `emon-go-financial-marks-v<version>-proxy.zip`. Use its `go-proxy` directory as a file proxy with a fallback to `https://proxy.golang.org`, then require `github.com/3sln/emon/go-financial-marks` at the preview version. |
| Rust | Extract the `.crate` and add a Cargo path dependency pointing to that directory. |
| Java | Extract the Maven bundle and point your build at the local Maven repository it contains. |
| .NET | Use the directory containing the downloaded `.nupkg` as a NuGet package source and reference `Emon.Marks.Financial` at the preview version. |
| C | Extract the archive for your desktop target and link the add-on library beside the matching Emon C bundle. |

## Historical classifier benchmark

The corpus pins the historical classifier's inputs, model, code, and
reports. `pack.py` can reconstruct the benchmark artifact with format
`emon-financial-label-pack/1` from the original trained heads. The frozen
reference is also available in
`corpus/financial/label-training/absolute-cosine-financial-v1/classifier-reference`.

Compare exact payable-total, transaction-date, and transaction-time marks
with the baseline on the same held-out Models. Track wrong and absent-label
marks separately from exact recall. Choose similarity cutoffs on independent
development data.

The shipped recognizers score with kin and report the configured matched term
with the tag and confidence. A mark with a term selects Model 1.6. OCR scoring
variants are enabled by default and can be disabled with the recognizer's
`ocrFold` option or the corresponding native constructor.

For checkout tests, run `bb marks-go` before the standalone Go package tests.
Run `bb marks-wasm` before the JS and Dart web package tests. The Wasm build
uses Rust 1.92.0 with the `wasm32-unknown-unknown` target. Set
`EMON_MARKS_TOOLCHAIN` to use an installed toolchain with that target.

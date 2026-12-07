# Receipt conversion performance handoff

This standalone experiment compares Emon's public conversion API with a newly written, single-pass Google ML Kit reference on identical receipt bytes. It also includes a portable experimental receipt-field selector. No proprietary application parser is included.

The default fixture is one publicly licensed Portuguese receipt compressed with the application's actual acquisition recipe. The unchanged original is available for a separate resolution comparison. See [fixture attribution](fixtures/NOTICE.md), the [fixture manifest](fixtures/manifest.json), and [code provenance](PROVENANCE.md).

## Run the current baseline and reference

Requirements: Python 3, FVM, the Flutter SDK selected by the benchmark's `.fvmrc`, an Android SDK, and an Android device or emulator you control. Model provisioning can require network access. Do not reuse another developer's device without permission.

From this directory:

```sh
python bench/prepare.py
cd bench/emon
fvm install
fvm flutter pub get
fvm flutter test integration_test/benchmark_test.dart -d <owned-android-device> --no-pub --reporter expanded > baseline.log
```

Run the sibling reference app on the same device:

```sh
cd ../mlkit_reference
fvm install
fvm flutter pub get
fvm flutter test integration_test/benchmark_test.dart -d <owned-android-device> --no-pub --reporter expanded > reference.log
```

Return to this directory and compare the recorded samples:

```sh
python bench/compare_results.py bench/emon/baseline.log bench/mlkit_reference/reference.log
```

Read the [full benchmark instructions](bench/RUN.md) before changing provider, SDK or input conditions. Preparation verifies the fixture SHA and copies identical bytes into both apps. It defaults to the existing compressed JPEG; it does not regenerate it.

For a separate raw-input experiment, use `python bench/prepare.py --fixture pt01-original`. Do not mix raw and compressed samples in one comparison. The optional `COMPRESS_INPUT=true` benchmark setting is only for the original fixture and measures the actual Android plugin recipe separately; it is unnecessary for the default already compressed fixture.

## Compare an optimized implementation

An optimized SDK is **not implemented or measured in this handoff**. Supply the implementation's actual published package or native build using the Emon benchmark's documented configuration. Record a distinct `VARIANT_LABEL` and the required `CANDIDATE_REVISION`, preserve the baseline outputs, and rerun with the same fixture, device, provisioning and timing boundaries. Changing a label alone does not change the implementation.

## Interpret the measurements

The harness separates provisioning, opening/setup, conversion or recognition, serialization and cleanup. Emon's conversion includes layout and document construction; the clean-room reference performs one recognition pass. Financial marking and the experimental field selector are separate operations. An OCR callback duration is wall time through the adapter, not pure neural inference CPU time.

The [sanitized historical observations](results/README.md) retain the initial investigation's individual samples and callback dimensions. On one debug emulator and one app-resolution receipt, Emon's three warm conversions had a median of 16.368 seconds; the private application's three warm extractor calls had a median of 9.128 seconds. These are historical observations from different provider configurations, not new measurements of the clean-room reference, a physical-device benchmark, or an optimized build. Both historical pipelines missed this receipt's correct total.

The runnable reference is intentionally new code. It does not reproduce the private application's field-selection algorithm or inherit its accuracy and timing results. The public [experimental CLJC selector](extractors) is also distinct: it consumes parsed JSON and financial label marks, with application-specific category configuration removed. Its tests and reproduction commands are documented there.

Preparation checks the standalone source, host-side accounting and bounded functional smoke cases. These checks do not establish a new comparative performance result; the recorded timing series comes from the earlier instrumented experiment described in the results notes. See the [benchmark validation notes](bench/VALIDATION.md) for the exact checks completed.

## Redistribution boundary

Publish or archive **only this directory**, after reviewing the [file inventory](FILE-MANIFEST.json). The surrounding experiment workspace contains private application code and local evidence that are excluded from this handoff. No blanket licence for that application code is implied. The two receipt images are third-party CC BY 4.0 material, with required attribution and derivative details included. See [PROVENANCE.md](PROVENANCE.md) for the source-code and dependency boundary.

New benchmark logs or native JSON can contain recognized receipt text and local environment details. Review them before sharing. The supplied historical JSON contains only allowlisted measurements; raw OCR and native document dumps are excluded.

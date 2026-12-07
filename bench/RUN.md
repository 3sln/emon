# Standalone Android benchmarks

These are newly authored public-SDK harnesses on standard Flutter-generated Android scaffolds. They contain no private application's parser, keyword lists, category assets, backend dependencies or build scripts. The ML Kit reference measures one recognition call and exports text/boxes; it is **not** the proprietary production extractor. Historical production timings elsewhere in this bundle are opaque observations, not results claimed for this reference.

## Prepare and run

Flutter is pinned by `.fvmrc` to 3.44.2 (Dart 3.12.2). Use FVM. Choose an Android device you control; these commands do not create or stop any emulator.

From the bundle root:

```sh
python bench/prepare.py
cd bench/emon
fvm install
fvm flutter pub get
fvm flutter test integration_test/benchmark_test.dart -d DEVICE --no-pub --reporter expanded > baseline.log
cd ../mlkit_reference
fvm flutter pub get
fvm flutter test integration_test/benchmark_test.dart -d DEVICE --no-pub --reporter expanded > reference.log
cd ../..
python bench/compare_results.py bench/emon/baseline.log bench/mlkit_reference/reference.log
```

`REPEATS=4` means one initial and three warm observations in the same app/process; each emon pass opens/closes a fresh core worker. Google model installation is explicitly awaited and timed outside emon's conversion. First recognition initialization can still differ from warm reads. For a bounded functional smoke add `--dart-define=REPEATS=1`. A physical device/release-like build is needed for representative mobile performance; debug emulator timings are diagnostic.

The default input is the exact previously measured app-compressed JPEG. SHA256 is verified in preparation and at runtime. To use the raw photo, run `python bench/prepare.py --fixture pt01-original` before building both apps. Add `--dart-define=COMPRESS_INPUT=true` to both apps only when intentionally measuring the plugin recipe from the original: JPEG quality 50, minimum width/height 1000, remaining defaults. Compression is separately timed before OCR. Both actual resulting byte hashes are recorded and must match before calling the comparison same-input. Do not double-compress the already prepared app JPEG by accident.

Alternatively `fvm flutter run -d DEVICE` starts a minimal local screen with a Run benchmark button. This screen reports JSON; it has no backend or receipt-upload service.

## Measurement contract

`BENCH_RESULT` contains every attempted pass, native version/provider identity, exact input hash, setup/model-install time, conversion/recognition time, JSON time, notes and failures. Emon also includes all public OCR callback hints, PNG sizes, intervals and the seven native Model.stats counters. Callback intervals are unioned to avoid double-counting parallel reads. Outside-callback wall time includes bridge/image/native work; it is not automatically a Rust CPU attribution. Failure stops further repetitions and leaves complete=false. No automatic retry converts a failure into a successful accuracy observation.

The .9 Android default is unbundled ML Kit through Play services. Its provider identity is recorded at runtime. The Google reference directly depends on bundled Latin 16.0.1 via google_mlkit_text_recognition 0.15.1. That official bundled artifact itself has a Play-services 19.0.1 transitive dependency; flat dependency presence is not a test of delivery variant. These pipelines differ in scope, provider/delivery and image entry point, so total runtime alone cannot isolate Google's learned-model speed. Financial annotation and receipt selection are absent from both timed loops.

## Baseline versus a maintainer's optimized SDK

The baseline locks hosted emon packages to 0.3.0-preview.9. There is **no invented optimized implementation** in this handoff. A maintainer supplies the candidate SDK/native build. Keep fixtures, device, build mode and caller code fixed, record the candidate revision, and use a separate checkout/copy/output log for it.

For a compatible C-only change, the published core supports this real build-hook setting in the benchmark app's pubspec.yaml (the directory must be the SDK's target-specific C package, built for the device ABI):

```yaml
hooks:
  user_defines:
    emon_core:
      native_dir: /path/to/compatible/target-specific-emon-c-package
```

See [the exact .9 core documentation](https://github.com/3sln/emon/blob/v0.3.0-preview.9/host/dart/emon_core/README.md). For Dart-side SDK changes, use normal Pub path dependency overrides pointing at a maintainer's checkout, never copied package-cache sources. For example, a compatible core-only change can use an untracked pubspec_overrides.yaml:

```yaml
dependency_overrides:
  emon_core:
    path: /path/to/emon/host/dart/emon_core
```

Select all changed SDK packages consistently when a change crosses package boundaries, and configure its native bundle as required by that SDK. Run pub get in that candidate copy and preserve its lock. Label the run explicitly:

```sh
fvm flutter test integration_test/benchmark_test.dart -d DEVICE --reporter expanded --dart-define=VARIANT_LABEL=candidate --dart-define=CANDIDATE_REVISION=COMMIT_OR_BUILD_ID > candidate.log
```

A non-baseline label requires CANDIDATE_REVISION; the actual native version and provider identity are still recorded. Changing app image resolution is preprocessing, **not** a native SDK optimization. No hidden optimized-mode flags or request budgets are invented here.

## Native JSON → optional financial marks → three portable modes

Emon's complete native JSON string and its hash are preserved per pass. Export it without rewriting the data:

```sh
python bench/extract_native.py bench/emon/baseline.log native.json
cd bench/annotate
fvm dart pub get
fvm dart run bin/annotate.dart ../../native.json ../../extractors/config/financial-rules.json ../../marked.json
cd ../../extractors
bb --classpath src bin/extract.clj ../marked.json config/semantic-tags-only-options.json
bb --classpath src bin/extract.clj ../marked.json config/label-text-only-options.json
bb --classpath src bin/extract.clj ../marked.json config/hybrid-options.json
```

The optional host annotator uses the actual published .9 financial recognizer and emits provenance/timings separately from native conversion. Host annotation timings are not device timings. The portable extractor is the sanitized experimental consumer; its limitations and provenance are documented in extractors/README.md. No historical or future optimized-SDK result is fabricated by this toolchain.

## Host checks and generated files

```sh
cd bench/common
fvm flutter pub get
fvm flutter test
cd ../emon
fvm flutter analyze
cd ../mlkit_reference
fvm flutter analyze
```

The common tests cover interval overlap/clipping and median accounting. Device smoke validation is reported separately from historical experiment runs. Local caches/build products, local.properties, IDE state, keystores, overrides and output logs are excluded from the public handoff. The scaffold icons and Gradle wrapper are unmodified files generated by Flutter 3.44.2; they are not application assets. Dependencies are fetched normally by Pub rather than vendored from a cache.

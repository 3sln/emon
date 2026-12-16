## 0.0.0-dev

- `hooks` and `code_assets` are now `^2.0.0` and `>=1.1.0 <3.0.0`: `flutter pub add` resolves on Flutter 3.44 (which pins `meta` 1.18.0) without a `meta` override (issue #1).
- The web backend: the same API on Dart web and Flutter web, over emon's wasm build and the JS SDK (`WebAssets`); `bb dart-web` tests it in headless Chrome.
- Several photos as one document: `EmonInput.images([...])` (upload order is authoritative), and the `capture` option (`auto`, `scan`, `photos`) for seam matching and clipped lines.
- Packs: `onPackNeeded` requests name each file's SHA-256, size and ordered URLs (the emon-packs mirror, the GitHub `packs` release, then your own `packMirrors`); per-pack status (`missing`, `queued`, `downloading`, `verifying`, `ready`, `failed`) and `packs.summary()` / `summaryChanges` for app UIs; a default loader that keeps only the latest revision of each pack.
- Where two or more engines read a page and disagree, the model says so (`ocr-readings`: `disagree` by default, `all`, `off`), and `ocr-compose` (`keep`, the default, or `vote`) decides whether the calibrated composition changes the page.
- OCR adapters register by role; the legacy `emon_ppocr_*_v1` native exports are gone.
- The native bundles carry a reduced ONNX Runtime on mobile (iOS and Android PP-OCR adapters are about half the size).
- `EmonFlutter.packStatus` is a `ValueListenable<PackSummary>` ("OCR is loading" indicators); `packMirrors` and `packMirrorsReplace` add or replace the pack mirrors.
- Model 1.5: rows printed as `Label: value` are a `deflist` of `term` and `definition` nodes (HTML `<dl>`), `detail=lines` gives a block its `lines` (each line's span of the text and its box), and no control character reaches the Model's text.

## 0.3.0-preview.1

- First preview.

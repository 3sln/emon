# emon_flutter

[emon](https://github.com/3sln/emon) for Flutter: PDF and image to semantic HTML and JSON with OCR that works out of the box.

```dart
final emon = await EmonFlutter.open();
final model = await emon.convert(EmonInput.file(path));
final html = await model.html();
```

* **Android**: ML Kit text recognition (the plugin `emon_ocr_mlkit`, models bundled in the app: no Play services, no download), with Tesseract when ML Kit cannot run. Add recognisers for other scripts in
  `android/gradle.properties` (`emonMlkitScripts=latin,chinese,japanese`).
* **Windows**: Windows.Media.Ocr (nothing to download), with Tesseract selectable.
* **iOS, macOS, Linux**: Tesseract, with Apple Vision (`OcrEngine.appleVision`) selectable on the Apple platforms.
* **Packs** (language models) are fetched on first use into the app's own files directory, by `dart:io`. `EmonFlutter.downloads` is a `ChangeNotifier` that follows every download; `engines()`, `prepare()`,
  `emon.packs.ensure()` and `onPackNeeded` let your UI decide what is fetched (DEVLOG D896).
* `EmonFlutter.packStatus` is a `ValueListenable<PackSummary>` for an "OCR is loading" indicator; `packMirrors` adds your own pack host after the defaults, and `onPackNeeded`'s request lists each file's SHA-256, size and URLs.
* `example/` (in the repository: `host/dart/examples/emon_flutter_example`) converts a bundled PDF and a photo of a receipt, shows the HTML, lets you pick the engine and shows download progress.

## On the web

The same API runs on Flutter web and Dart web over emon's wasm build and the JS SDK: pass `web: WebAssets(...)` (see `emon_core`'s README) to `EmonFlutter.open`. Nothing is downloaded by the library on the web, and tesseract.js loads its own models from where you serve them.

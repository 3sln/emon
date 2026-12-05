# emon_flutter

[emon](https://github.com/3sln/emon) for Flutter: PDF and image to semantic HTML and JSON with OCR that works out of the box.

```dart
final emon = await EmonFlutter.open();
final model = await emon.convert(EmonInput.file(path));
final html = await model.html();
```

* **Android** uses ML Kit through Google Play services. Play services installs the model on first OCR use. When it cannot supply the model, OCR returns an error or uses Tesseract if the app has made that adapter available. Set `emonMlkitVariant=bundled` in `android/gradle.properties` for offline ML Kit or `emonMlkitScripts=latin,chinese,japanese` for more scripts.
* **Windows** uses Windows.Media.Ocr.
* **iOS and macOS** use Apple Vision.
* **Linux** includes Tesseract by default and loads its language data on first use.
* **Packs** (language models) are fetched on first use into the app's own files directory, by `dart:io`. `EmonFlutter.downloads` is a `ChangeNotifier` that follows every download; `engines()`, `prepare()`,
  `emon.packs.ensure()` and `onPackNeeded` let your UI decide what is fetched (DEVLOG D896).
* `EmonFlutter.packStatus` is a `ValueListenable<PackSummary>` for an "OCR is loading" indicator; `packMirrors` adds your own pack host after the defaults, and `onPackNeeded`'s request lists each file's SHA-256, size and URLs.
* `example/` (in the repository: `host/dart/examples/emon_flutter_example`) converts a bundled PDF and a photo of a receipt, shows the HTML, lets you pick the engine and shows download progress.

Apps can call `MlKitAdapter.isAvailable()` on Android before opening Emon and read `unavailableReason` on the same adapter to decide what to show. After the user sets up the service, reopen `EmonFlutter`. For Emon model downloads, use `onPackNeeded` to ask before fetching language data.

To ship an additional native OCR engine in a build, set its `bundle` build-hook option in the app's `pubspec.yaml`. Enable Android Internet permission if Emon will fetch language data.

```yaml
hooks:
  user_defines:
    emon_ocr_tesseract:
      bundle: true
    emon_ocr_ppocr:
      bundle: true
```

An Android app can keep Tesseract out of its base APK by delivering the native adapter in an app-owned on-demand Play feature. Pass the app's feature installer to Emon:

```dart
final emon = await EmonFlutter.open(
  installTesseract: () async {
    final path = await installOcrFeatureAndResolveLibrary();
    if (path == null) return null;
    return NativeAdapter(name: 'tesseract', path: path);
  },
);
```

The example's `installOcrFeatureAndResolveLibrary` is supplied by the app. Its result must be a trusted, loadable path to the installed `libemon_ocr_tesseract.so` for the device's ABI. When automatic Android OCR cannot use ML Kit, Emon invokes the installer, registers the library, and uses its checksum-verified pack loader to fetch the language data. Concurrent conversions share one in-flight installation. Explicit Tesseract also uses the installer when it needs the library. Explicit ML Kit keeps the ML Kit error. A library already installed before opening can be passed through `nativeAdapters`.

## On the web

The same API runs on Flutter web and Dart web over emon's wasm build and the JS SDK: pass `web: WebAssets(...)` (see `emon_core`'s README) to `EmonFlutter.open`. Nothing is downloaded by the library on the web, and tesseract.js loads its own models from where you serve them.

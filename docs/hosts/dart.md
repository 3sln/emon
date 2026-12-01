# emon for Dart and Flutter

A pure-Dart API over the [C library](c.md), shaped like the [JS SDK](js.md), with prebuilt libraries fetched by Dart build hooks (Dart 3.10 / Flutter 3.38 or newer). Targets: macOS, Linux, Windows,
Android (arm64, armv7, x86_64) and iOS (device, Apple-silicon simulator). Web is not covered.

| package | what it is |
|---|---|
| `emon_core` | the API, the C library and pdfium (a build hook), engines, packs. **No OCR engine.** MIT only |
| `emon_ocr_tesseract`, `emon_ocr_ppocr`, `emon_ocr_vision`, `emon_ocr_winocr` | one OCR adapter library each, bundled by a hook; depend only on `emon_core` |
| `emon_ocr_mlkit` | ML Kit text recognition, an Android Flutter plugin |
| `emon` | the pure-Dart turnkey: `emon_core` + the platform's adapters, packs fetched on demand |
| `emon_flutter` | the Flutter turnkey: `emon` + ML Kit on Android + a `ChangeNotifier` for pack downloads |

## First conversion

<!-- snippet: docs/snippets/dart/quickstart.dart -->
```dart
import 'dart:io';

import 'package:emon_core/emon_core.dart';

Future<void> main() async {
  final emon = await Emon.open();
  final model = await emon.convert(EmonInput.file('report.pdf'));
  File('report.html').writeAsStringSync(await model.html());
  await model.dispose();
  await emon.close();
}
```

Conversions run on a background isolate. A `Model` gives `json()`, `html()`, `evidence()`, `assets` and, with `ConvertOptions(record: true)`, `transcript()` (replayable on any host with `ConvertOptions(transcript: ...)`).
Errors are `EmonError`, with the stable `name` to route on (`password-required`, `input-bytes`, `transcript-miss`, ...).

## OCR out of the box

<!-- snippet: docs/snippets/dart/native.dart -->
```dart
import 'dart:io';

import 'package:emon/emon.dart';

Future<void> main() async {
  // the turnkey: Tesseract through its adapter library, pdfium, and the packs it reads with (fetched on first use; here they are already beside the app)
  final emon = await openEmon(packs: PackMode.never);
  final html = await emon.convertToHtml(EmonInput.file('scan.pdf'));
  File('scan.html').writeAsStringSync(html);
  await emon.close();
}
```

`openEmon` (package `emon`) and `EmonFlutter.open` (package `emon_flutter`) register the adapters of the platform and fetch packs on demand. The default engine is Windows.Media.Ocr on Windows and Tesseract elsewhere (kin's turnkey table; Apple Vision becomes Apple's default with P13.21b);
Apple Vision, Tesseract on Windows and PP-OCR are chosen with `ConvertOptions(ocrEngine: ...)`. `emon_flutter` makes ML Kit the Android default (kin's table says the same for Android) (`emon_ocr_mlkit`: Latin bundled; Chinese, Japanese, Korean and Devanagari
by `emonMlkitScripts` in `gradle.properties`) and falls back to Tesseract when it cannot run.

## Engines and packs are the app's to steer (DEVLOG D896)

<!-- unverified: shown for shape; the package's own tests (host/dart/emon_core/test/packs_test.dart) run each call against real engines -->
```dart
final engines = await emon.engines();                      // every engine: built-in, installed, downloadable (size, licence) or unavailable (reason)
final plan = await emon.prepare(const ConvertOptions(locale: 'de-DE'));   // the packs a conversion needs, and which are missing
await emon.packs.ensure(plan.missingPackIds, onProgress: print);          // fetch ahead of time; cancel with a CancelToken
emon.packs.events.listen(print);                           // every download: the library's, the app's, ML Kit's through Play services
// onPackNeeded: for each pack a conversion lacks the app answers fetch, provide (bytes or a path), decline or substitute
final emon2 = await Emon.open(onPackNeeded: (r) async => await askUser(r.pack) ? const PackDecision.fetch() : const PackDecision.decline());
```

Packs are downloaded by `dart:io` (the platform's trust store, including a device's managed roots), never by the native library; the C library verifies each against the SHA-256 catalogue before an engine reads it.
Core and bare adapters never fetch (`PackMode.never` is `Emon.open`'s default); `EMON_OFFLINE=1` always wins over a hook.

## Self-hosting packs and showing their status (DEVLOG D933)

A pack is a few model files (an engine's models; `tess-fast-eng` is `eng.traineddata`). Each file has a plain name, a SHA-256 and a size, and **whatever comes back from any source is verified against that SHA-256 and size before it is used**.

**Where the files are.** The library asks, in this order: the content-addressed mirror `https://emon-packs.3sln.com/sha256/<hex>`, then the GitHub `packs` release asset `https://github.com/3sln/emon/releases/download/packs/<id>@<rev>-<file>` (the fallback; release assets are not a CDN), then your own mirrors. The request your hook gets names, for each file of the pack, its name, SHA-256 (lower-case hex), size and these URLs in order.

**To host the files yourself:** download them from the GitHub `packs` release, serve them from your server or CDN under `/sha256/<hex>` (or any layout you like), then either add the base URL (or a template with `{sha}`, `{id}`, `{rev}`, `{file}`) as a mirror, so the default loader tries it after the defaults (or instead of them), or answer the hook yourself with bytes or a path (your own download, your own assets), or `fetch`.

**The default loader** (the turnkey layer; the core library has no HTTP client) downloads with `dart:io`'s `HttpClient`, tries the URLs in order, verifies, writes atomically into the app support directory (`appPackDirectory()` in `emon_flutter`: Android `files/emon/packs`, iOS and macOS `Library/Application Support/emon/packs`, which the system does not purge as it does a cache directory; elsewhere the user cache, `$EMON_PACK_CACHE` first) as `<id>@<rev>/<file>`, and, once a new revision of a pack is whole and verified, deletes that pack's older revisions (a failed or partial download deletes nothing). Two conversions that need the same pack download it once, and every step is on `packs.events`. **To override it:** `Emon.open(onPackNeeded: ...)` decides per pack (provide your own bytes or path, or `fetch`); `packMirrors: [...]` adds mirrors after the defaults and `packMirrorsReplace: true` replaces them (`$EMON_PACKS_URL` is a comma list that replaces). The web build fetches nothing.

**Status.** Each pack is `missing`, `queued`, `downloading` (bytes done of total, from which mirror), `verifying`, `ready` (at its revision) or `failed` (why, and whether the next request tries again), for the library's downloads, your `ensure` and the bytes or path your hook provides alike. `emon.packs.status()` and `status(id)` are snapshots; `packs.statusChanges` is a `Stream<PackStatus>` and `packs.summaryChanges` a `Stream<PackSummary>` (`isBusy`, `activeDownloads`, `progress`), both usable from a `StreamBuilder` with `initialData: packs.summary()`; `await emon.engineReady('tesseract')` is the "OCR ready" signal. `emon_flutter` adds `EmonFlutter.packStatus`, a `ValueListenable<PackSummary>` (no widget comes with the library).

<!-- unverified: shown for shape; each host's pack tests run these calls (D933) -->
```dart
final emon = await EmonFlutter.open(
  packMirrors: ['https://packs.example.com'], // https://packs.example.com/sha256/<hex>, after the defaults
  onPackNeeded: (request) {
    for (final f in request.files) {
      debugPrint('${f.name} ${f.sha256} ${f.bytes} ${f.urls}'); // best first
    }
    return PackDecision.provide(path: '/data/packs/${request.pack.id}'); // or PackDecision.fetch()
  },
);

// an "OCR is loading" indicator
ValueListenableBuilder<PackSummary>(
  valueListenable: emon.packStatus,
  builder: (context, s, _) => s.isBusy ? LinearProgressIndicator(value: s.progress) : const Icon(Icons.check),
)

// or a StreamBuilder over the core's stream
StreamBuilder<PackSummary>(
  stream: emon.emon.packs.summaryChanges,
  initialData: emon.emon.packs.summary(),
  builder: (context, snap) => Text(snap.data!.isBusy ? 'Loading OCR models...' : 'OCR ready'),
)
```

## Where the libraries come from

A published package's hook downloads `emon-c-<version>-<triple>.tar.gz` from the GitHub release of the same version and checks it against a SHA-256 table generated into the package at release time (`bb dart --sha-table`).
In a checkout, point each package at a local directory of archives (`bb package --host c`, `bb mobile --triple T`): in the app's `pubspec.yaml`, `hooks: user_defines: <package>: native_dir: <dir>`.

## Development

`bb dart --bindings --check` (ffigen over `emon.h`), `bb dart --packs --check`, `bb dart --analyze`, `bb dart --test` (needs `dist/c`), `bb package --host dart --check` (stamped archives and a clean consumer).

---
title: Dart and Flutter
summary: Pure-Dart packages over the C library, with prebuilt libraries fetched by build hooks, for desktop, Android and iOS.
tags: [hosts, dart, flutter]
slug: hosts/dart
---

# emon for Dart and Flutter

A pure-Dart API over the [C library](?c=hosts/c), shaped like the [JS SDK](?c=hosts/js), with prebuilt libraries fetched by
Dart build hooks. **Dart 3.10 / Flutter 3.38 or newer.** Targets: macOS, Linux, Windows, Android (arm64, armv7, x86_64) and
iOS (device, Apple-silicon simulator). Web is not covered.

| package | what it is |
|---|---|
| `emon_core` | the API, the C library and pdfium (a build hook), engines, packs. **No OCR engine.** MIT only |
| `emon_ocr_tesseract`, `emon_ocr_ppocr`, `emon_ocr_vision`, `emon_ocr_winocr` | one OCR adapter library each, bundled by a hook; depend only on `emon_core` |
| `emon_ocr_mlkit` | ML Kit text recognition, an Android Flutter plugin |
| `emon` | the pure-Dart turnkey: `emon_core` + the platform's adapters, packs fetched on demand |
| `emon_flutter` | the Flutter turnkey: `emon` + ML Kit on Android + a `ChangeNotifier` for pack downloads |

```sh
dart pub add emon_core:0.0.0-dev    # or emon, or (Flutter) emon_flutter
```

## First conversion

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

Conversions run on a background isolate. A `Model` gives `json()`, `html()`, `evidence()`, `assets` and, with
`ConvertOptions(record: true)`, `transcript()`, which replays on any host with `ConvertOptions(transcript: ...)`. See
[model](?c=model) for the JSON and [options](?c=options) for what a conversion can be told.

## Errors

Errors are `EmonError`, with the stable `name` to route on (`password-required`, `input-bytes`, `transcript-miss`, ...).
The names are listed on the [options](?c=options) card.

## OCR out of the box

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

`openEmon` (package `emon`) and `EmonFlutter.open` (package `emon_flutter`) register the platform's adapters and fetch
language data on demand. The defaults:

| Platform | Default OCR |
|---|---|
| Windows | Windows.Media.Ocr |
| macOS, iOS | Apple Vision |
| Linux | Tesseract |
| Android (Flutter) | ML Kit through Google Play services |

Android apps can opt into an installed Tesseract adapter as a fallback. Outside Linux, Tesseract is enabled with the app's
`hooks.user_defines.emon_ocr_tesseract.bundle: true` or supplied as a `NativeAdapter`; PP-OCR uses the same opt-in via
`emon_ocr_ppocr`. More on engines: [OCR](?c=ocr).

## Engines and packs are the app's to steer

```dart
final engines = await emon.engines();                      // every engine: built-in, installed, downloadable (size, licence) or unavailable (reason)
final plan = await emon.prepare(const ConvertOptions(locale: 'de-DE'));   // the packs a conversion needs, and which are missing
await emon.packs.ensure(plan.missingPackIds, onProgress: print);          // fetch ahead of time; cancel with a CancelToken
emon.packs.events.listen(print);                           // every download: the library's, the app's, ML Kit's through Play services
// onPackNeeded: for each pack a conversion lacks the app answers fetch, provide (bytes or a path), decline or substitute
final emon2 = await Emon.open(onPackNeeded: (r) async => await askUser(r.pack) ? const PackDecision.fetch() : const PackDecision.decline());
```

- Packs are downloaded by `dart:io` (the platform's trust store, including a device's managed roots), never by the native
  library; the C library verifies each against the SHA-256 catalogue before an engine reads it.
- Core and bare adapters never fetch (`PackMode.never` is `Emon.open`'s default); `EMON_OFFLINE=1` always wins over a hook.
- `packMirrors: [...]` adds mirrors after the defaults, `packMirrorsReplace: true` replaces them.
- Status: `emon.packs.status()`, the `packs.statusChanges` and `packs.summaryChanges` streams, and
  `await emon.engineReady('tesseract')` as the "OCR ready" signal. `emon_flutter` adds `EmonFlutter.packStatus`, a
  `ValueListenable<PackSummary>`. In Flutter, packs live in the app support directory (`appPackDirectory()`), which the
  system does not purge.

## Where the libraries come from

A published package's hook downloads `emon-c-<version>-<triple>.tar.gz` from the GitHub release of the same version and
checks it against a SHA-256 table generated into the package at release time. In a checkout, point each package at a local
directory of archives in the app's `pubspec.yaml`: `hooks: user_defines: <package>: native_dir: <dir>`. The platform
requirements (Android API 24+, iOS 13.0+) are those of the [C archives](?c=hosts/c).

## Marks

`emon_marks` and `emon_marks_financial` attach label marks to a Model; see [marks](?c=marks) and
[financial marks](?c=financial-marks).

## Full reference

The full page is [docs/hosts/dart.md](https://github.com/3sln/emon/blob/main/docs/hosts/dart.md); the packages are under
[host/dart](https://github.com/3sln/emon/tree/main/host/dart). Other hosts: [hosts](?c=hosts).

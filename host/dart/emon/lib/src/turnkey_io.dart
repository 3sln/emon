/// The native turnkey: the platform's adapters and defaults (see `package:emon/emon.dart`).
library;

import 'dart:io';

import 'package:emon_core/emon_core.dart';
import 'package:emon_ocr_ppocr/emon_ocr_ppocr.dart';
import 'package:emon_ocr_tesseract/emon_ocr_tesseract.dart';
import 'package:emon_ocr_vision/emon_ocr_vision.dart';
import 'package:emon_ocr_winocr/emon_ocr_winocr.dart';

export 'package:emon_core/emon_core.dart';

/// The built-in platform recogniser and any optional adapters enabled at build time.
List<NativeAdapter> platformAdapters() => [
      if (tesseractAvailable) tesseractAdapter(),
      if (Platform.isMacOS || Platform.isIOS) visionAdapter(),
      if (Platform.isWindows) winocrAdapter(),
      if (ppocrAvailable) ppocrAdapter(),
    ];

/// The default OCR engine for the platform in the standalone Dart package.
OcrEngine get defaultPlatformEngine => switch (Platform.operatingSystem) {
      'windows' => OcrEngine.windowsMediaOcr,
      'macos' || 'ios' => OcrEngine.appleVision,
      _ => OcrEngine.tesseract,
    };

/// Open emon with the engines of this platform.
///
/// [engine] is the OCR engine conversions use unless their options name another (default: [defaultPlatformEngine]). [packs] says whether packs are fetched (default: on demand; core and
/// bare adapters never fetch). [web] is where the web backend's files are (unused natively). Everything else is [Emon.open]'s.
Future<Emon> openEmon({
  OcrEngine? engine,
  PackMode packs = PackMode.auto,
  String? packDirectory,
  PackNeededHook? onPackNeeded,
  List<String>? packMirrors,
  bool packMirrorsReplace = false,
  List<OcrAdapter> adapters = const [],
  List<NativeAdapter> nativeAdapters = const [],
  bool pdfium = true,
  WebAssets? web,
}) {
  return Emon.open(
    nativeAdapters: [...platformAdapters(), ...nativeAdapters],
    adapters: adapters,
    pdfium: pdfium,
    packDirectory: packDirectory,
    packMode: packs,
    packMirrors: packMirrors,
    packMirrorsReplace: packMirrorsReplace,
    onPackNeeded: onPackNeeded,
    defaultEngine: engine ?? defaultPlatformEngine,
    web: web,
  );
}

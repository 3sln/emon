/// emon, turnkey: PDF and image to semantic HTML and JSON, with OCR that works on this platform out of the box.
///
/// ```dart
/// import 'package:emon/emon.dart';
///
/// final emon = await openEmon();                                      // engines of the platform, packs fetched on first use
/// final model = await emon.convert(EmonInput.file('scan.pdf'));
/// print(await model.html());
/// ```
///
/// This package is [emon_core] plus the OCR adapters of each platform and the defaults of kin's turnkey table (DEVLOG D898):
///
/// | platform | default engine | selectable explicitly |
/// |---|---|---|
/// | Linux | Tesseract | PP-OCR when enabled |
/// | Android | Tesseract when enabled (ML Kit in `emon_flutter`) | PP-OCR when enabled |
/// | macOS, iOS | Apple Vision | Tesseract or PP-OCR when enabled |
/// | Windows | Windows.Media.Ocr | Tesseract or PP-OCR when enabled |
/// | web (Dart web, Flutter web) | tesseract.js, when [WebAssets] configure it (the JS SDK's engine; it loads its own models) | engines written in Dart |
///
/// On the web the same calls run over emon's wasm build and the JS SDK, through `dart:js_interop` (conditional imports: no code changes per platform); pass `web: WebAssets(...)` to say where
/// the SDK, `emon.wasm` and the engines' files are served. Packs (the language models an engine reads with) are fetched when a conversion first needs them, over the platform's own HTTPS stack. App code decides: [Emon.engines], [Emon.prepare],
/// [Packs.ensure], [PackNeededHook] and [Packs.events] (DEVLOG D896).
library;

export 'package:emon_core/emon_core.dart';

export 'src/turnkey_io.dart' if (dart.library.js_interop) 'src/turnkey_web.dart';

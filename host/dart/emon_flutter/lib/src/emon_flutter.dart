import 'package:emon/emon.dart';
import 'package:emon_ocr_mlkit/emon_ocr_mlkit.dart';
import 'package:flutter/foundation.dart';

import 'app_dirs.dart';
import 'downloads.dart';

/// An app's on-demand delivery of the Android Tesseract library.
///
/// Return the trusted local adapter installed by the app, or null if delivery
/// is unavailable. Emon fetches the adapter's language data separately.
typedef TesseractInstaller = Future<NativeAdapter?> Function();

/// [Emon] with Flutter's defaults, and the state a UI needs.
///
/// * **Engines.** Android uses ML Kit. Apps can add Tesseract as an optional
///   fallback and can override the default with [engine].
/// * **Packs** are fetched on demand into the app's support directory, by `dart:io` (the platform's trust store), and [downloads] follows them.
class EmonFlutter extends ChangeNotifier {
  EmonFlutter._(this.emon, this._engine, this.mlkit, this.downloads, this.packStatus, this._automaticEngine, this._installTesseract);

  /// The engines, packs, conversions: everything of `package:emon`.
  final Emon emon;

  /// The ML Kit adapter on Android (null elsewhere, or when it is not usable here).
  final MlKitAdapter? mlkit;

  /// Every pack download, as a [ChangeNotifier].
  final PackDownloads downloads;

  /// The state of every pack as a [ValueListenable] of the aggregate (`isBusy`, `progress`), for a `ValueListenableBuilder`; each pack's status is [PackStatusNotifier.statuses].
  final PackStatusNotifier packStatus;

  final TesseractInstaller? _installTesseract;
  Future<bool>? _fallbackInstallation;
  bool _disposed = false;
  OcrEngine _engine;
  bool _automaticEngine;

  /// The OCR engine conversions use unless their options name another.
  OcrEngine get engine => _engine;
  set engine(OcrEngine value) {
    _automaticEngine = false;
    if (value == _engine) return;
    _engine = value;
    notifyListeners();
  }

  /// Open emon for this app.
  ///
  /// [engine] overrides the platform's default. [packs] is how packs are fetched (default: on demand). [packDirectory] defaults to [appPackDirectory]. On Flutter web [web] says where the SDK, `emon.wasm` and the
  /// engines' files are served (see [WebAssets]; with Flutter assets, `assets/packages/emon_flutter/...` or your own `web/emon/`); the web backend fetches no pack and has no pack directory.
  /// [nativeAdapters] can include an adapter installed by the app before opening Emon.
  /// On Android, [installTesseract] can supply the adapter when OCR needs it
  /// through an app-owned delivery mechanism such as an on-demand Play feature.
  static Future<EmonFlutter> open({
    OcrEngine? engine,
    PackMode packs = PackMode.auto,
    String? packDirectory,
    PackNeededHook? onPackNeeded,
    List<String>? packMirrors,
    bool packMirrorsReplace = false,
    List<NativeAdapter> nativeAdapters = const [],
    TesseractInstaller? installTesseract,
    WebAssets? web,
  }) async {
    final dir = packDirectory ?? appPackDirectory();
    final android = !kIsWeb && defaultTargetPlatform == TargetPlatform.android;
    MlKitAdapter? mlkit;
    if (android) {
      final candidate = MlKitAdapter();
      if (await candidate.isAvailable()) mlkit = candidate;
    }
    final chosen = engine ?? (android ? OcrEngine.mlkitText : defaultPlatformEngine);
    final emon = await openEmon(
      engine: chosen,
      packs: packs,
      packDirectory: dir,
      onPackNeeded: onPackNeeded,
      packMirrors: packMirrors,
      packMirrorsReplace: packMirrorsReplace,
      adapters: [?mlkit],
      nativeAdapters: nativeAdapters,
      web: web,
    );
    return EmonFlutter._(emon, chosen, mlkit, PackDownloads(emon.packs), PackStatusNotifier(emon.packs), engine == null, android ? installTesseract : null);
  }

  /// The engines of this platform with their state (built-in, installed, downloadable with size, unavailable with the reason): the data of an engine picker.
  Future<List<EngineInfo>> engines() => emon.engines();

  /// Convert with [engine] unless [options] name another.
  Future<Model> convert(EmonInput input, [ConvertOptions options = const ConvertOptions()]) async {
    final selected = options.ocrEngine ?? _engine;
    final mayFallback = _automaticEngine && options.ocrEngine == null && selected == OcrEngine.mlkitText;
    try {
      return await emon.convert(input, options.ocrEngine == null ? options.copyWith(ocrEngine: selected) : options);
    } on EmonError catch (error) {
      final mlkitUnavailable = error.name == 'adapter-unavailable' || (mlkit == null && error.name == 'ocr-unavailable');
      final explicitTesseract = selected == OcrEngine.tesseract && error.name == 'ocr-unavailable' && _installTesseract != null;
      if (!(mayFallback && mlkitUnavailable || explicitTesseract) || !await _ensureTesseract()) rethrow;
      return emon.convert(input, options.copyWith(ocrEngine: OcrEngine.tesseract));
    }
  }

  Future<bool> _ensureTesseract() async {
    final installation = _fallbackInstallation ??= _ensureTesseractOnce();
    try {
      return await installation;
    } finally {
      if (identical(_fallbackInstallation, installation)) _fallbackInstallation = null;
    }
  }

  Future<bool> _ensureTesseractOnce() async {
    if (_disposed) return false;
    const tesseract = OcrEngine.tesseract;
    final available = (await emon.engines()).any((engine) => engine.name == tesseract.engineName && engine.registered);
    if (available || _disposed) return available;
    final adapter = await _installTesseract?.call();
    if (adapter == null || _disposed) return false;
    if (adapter.name != tesseract.engineName) {
      throw EmonError('usage', 'installTesseract must supply a Tesseract adapter.', EmonErrorCategory.usage);
    }
    await emon.registerNativeAdapter(adapter);
    return true;
  }

  /// The packs a conversion with these options needs (nothing is fetched).
  Future<PrepareResult> prepare([ConvertOptions options = const ConvertOptions()]) => emon.prepare(options.ocrEngine == null ? options.copyWith(ocrEngine: _engine) : options);

  @override
  void dispose() {
    _disposed = true;
    downloads.dispose();
    packStatus.dispose();
    super.dispose();
    emon.close();
  }
}

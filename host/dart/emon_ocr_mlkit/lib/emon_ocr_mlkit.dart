/// ML Kit text recognition for emon, on Android.
///
/// ```dart
/// final emon = await Emon.open(adapters: [MlKitAdapter()]);
/// final model = await emon.convert(EmonInput.file(path), const ConvertOptions(ocrEngine: OcrEngine.mlkitText));
/// ```
///
/// WHAT IT SAYS IT IS (DEVLOG D883, D898). ML Kit gives, for each text block, line and word, a box (and a rotated quad for lines), a confidence for lines and words, and the language of each. The adapter
/// states exactly those capabilities: blocks, line quads, line and word confidence, word language. It states no orientation and script detection, no baselines or row metrics, no dictionary flag,
/// no symbols: a page turned a quarter is not detected (kin's own policy handles orientation), and an engine with no such evidence is never an incumbent. Its confidences are uncalibrated.
///
/// Latin is enabled by default. Add Chinese, Japanese, Korean or Devanagari in
/// `android/gradle.properties` with `emonMlkitScripts=latin,chinese,japanese`.
///
/// Google Play services delivers the default variant's models on first use.
/// Downloads are reported on `Packs.events` with IDs `mlkit-text-<script>`.
/// Set `emonMlkitVariant=bundled` in `gradle.properties` for offline ML Kit
/// without Play services.
library;

import 'dart:async';
import 'dart:typed_data';

import 'package:emon_core/emon_core.dart';
import 'package:flutter/services.dart';

import 'src/scripts.dart';

export 'src/scripts.dart' show mlkitLanguageOfEmon, mlkitScriptFor;

/// The recognisers an app may include (the `emonMlkitScripts` of `gradle.properties`).
const List<String> mlkitScripts = ['latin', 'chinese', 'japanese', 'korean', 'devanagari'];

/// ML Kit text recognition as an emon OCR engine.
class MlKitAdapter extends OcrAdapter implements ConversionScopedOcrAdapter {
  MlKitAdapter({MethodChannel? channel, EventChannel? events})
      : _channel = channel ?? const MethodChannel('com.3sln.emon/mlkit'),
        _events = events ?? const EventChannel('com.3sln.emon/mlkit/events');

  final MethodChannel _channel;
  final EventChannel _events;
  StreamSubscription<dynamic>? _eventSub;
  Map<String, Object?> _native = const {};
  bool _available = false;
  (String, int)? _retainedBitmap;

  @override
  String get name => 'mlkit-text';

  /// Declared capabilities: blocks, line quads, line and word confidence, word language. Nothing is claimed that ML Kit does not measure here.
  static const int capabilities = OilCap.blocks | OilCap.quad | OilCap.lconf | OilCap.wconf | OilCap.wlang;

  @override
  OcrAdapterInfo get info => OcrAdapterInfo(
        engine: 4, // EMON_OEN_MLKIT_TEXT
        caps: capabilities,
        native: capabilities, // ML Kit measures all of them
        config: 'mlkit-text;TextRecognition;recognizer=by-script;lang=request-else-latin',
        observed: observedIdentity,
        acceptsTransportPng: true,
      );

  /// What produced the readings: the library, its variant and version, the recognisers included, the device's Android. Stable for the life of the adapter.
  String get observedIdentity {
    final n = _native;
    return 'mlkit-text; ${n['library'] ?? 'com.google.mlkit:text-recognition'} ${n['version'] ?? 'unknown'}; variant=${n['variant'] ?? 'unknown'}; scripts=${(n['scripts'] as List?)?.join('+') ?? ''}; android=${n['sdk'] ?? ''}';
  }

  /// The recognisers this build has.
  List<String> get scripts => (_native['scripts'] as List?)?.cast<String>() ?? const [];

  /// 'bundled' (models in the app) or 'unbundled' (models in Google Play services).
  String get variant => (_native['variant'] as String?) ?? 'unknown';

  /// Whether Google Play services can serve ML Kit on this device.
  ///
  /// Call [isAvailable] before reading this value.
  bool get playServices => (_native['playServices'] as bool?) ?? false;

  /// Why the most recent native availability check failed, when reported.
  String? get unavailableReason => _native['reason'] as String?;

  @override
  Future<bool> isAvailable() async {
    try {
      final r = await _channel.invokeMapMethod<String, Object?>('info');
      if (r == null) return false;
      _native = r;
      _available = r['available'] == true;
    } on PlatformException {
      _available = false;
    } on MissingPluginException {
      _available = false;
    }
    return _available;
  }

  @override
  void attach(void Function(PackEvent event) events) {
    _eventSub?.cancel();
    _eventSub = _events.receiveBroadcastStream().listen((Object? m) {
      if (m is! Map) return;
      final kind = switch (m['kind']) {
        'start' => PackEventKind.start,
        'progress' => PackEventKind.progress,
        'done' => PackEventKind.done,
        'cancelled' => PackEventKind.cancelled,
        _ => PackEventKind.failed,
      };
      events(PackEvent(kind, m['pack'] as String? ?? 'mlkit-text', 'mlkit-text', (m['done'] as num?)?.toInt() ?? 0, (m['total'] as num?)?.toInt() ?? 0, PackInitiator.library, m['message'] as String? ?? ''));
    }, onError: (Object _) {});
  }

  /// Download the recognisers' models now (the unbundled variant: Play services fetches them; progress is on [Packs.events]). The bundled variant has them already.
  Future<void> install([List<String>? scripts]) async {
    await _channel.invokeMethod<void>('install', {'scripts': scripts ?? const ['latin']});
  }

  @override
  Future<OcrReading?> read(OcrRequest request) async {
    final script = mlkitScriptFor(request.languages);
    if (script == null || !scripts.contains(script)) {
      throw EmonError('adapter-unavailable', 'ML Kit has no recogniser for the requested languages.', EmonErrorCategory.unsupported);
    }
    final r = request.region;
    final conversion = request.conversion;
    final key = conversion == null ? null : (conversion, request.bitmap);
    Future<Map<Object?, Object?>?> recognize(Uint8List? png) => _channel.invokeMapMethod<Object?, Object?>('recognize', {
      'png': png,
      'conversion': conversion,
      'bitmap': request.bitmap,
      'region': r == null ? null : [r.x, r.y, r.w, r.h],
      'script': script,
      'single': request.isSingle,
    });
    Map<Object?, Object?>? out;
    try {
      if (key != null && key == _retainedBitmap) {
        out = await recognize(null);
        if (out?['bitmapMissing'] == true) out = await recognize(request.png);
      } else {
        out = await recognize(request.png);
      }
    } on PlatformException catch (error) {
      if (error.code != 'mlkit-unavailable') rethrow;
      throw EmonError('adapter-unavailable', error.message ?? 'ML Kit could not load its model.', EmonErrorCategory.unsupported);
    }
    _retainedBitmap = out?['bitmapRetained'] == true ? key : null;
    if (out == null || out['unsupported'] != null) return null;
    final reading = readingOfMap(out);
    // a re-read of one cell or word that found nothing did not read: unread, not a blank claim
    if (reading.lines.isEmpty && (request.region != null || request.isSingle)) return null;
    return reading;
  }

  @override
  Future<void> endConversion(String conversion) async {
    if (_retainedBitmap?.$1 == conversion) _retainedBitmap = null;
    try {
      await _channel.invokeMethod<void>('endConversion', conversion);
    } on MissingPluginException {
      // Older plugin hosts handle each request independently.
    }
  }

  @override
  Future<void> close() async {
    await _eventSub?.cancel();
    _eventSub = null;
  }
}

/// ML Kit's answer as a reading (what the Kotlin side sends): boxes `[x, y, w, h]`, quads of 8 numbers, confidences 0..1000, languages as BCP-47 tags.
OcrReading readingOfMap(Map<Object?, Object?> m) {
  Box box(Object? b) {
    final l = (b as List).map((e) => (e as num).round()).toList();
    return Box(l[0], l[1], l[2], l[3]);
  }

  final blocks = [for (final b in (m['blocks'] as List? ?? const []).cast<Map>()) OcrBlock(box(b['box']))];
  final lines = <OcrLine>[];
  for (final l in (m['lines'] as List? ?? const []).cast<Map>()) {
    final words = [
      for (final w in (l['words'] as List? ?? const []).cast<Map>())
        OcrWord(w['text'] as String, box(w['box']), confidence: (w['conf'] as num?)?.round() ?? -1, language: mlkitLanguageOfEmon(w['lang'] as String?)),
    ];
    final quad = (l['quad'] as List?)?.map((e) => (e as num).round()).toList();
    lines.add(OcrLine(words, box: box(l['box']), confidence: (l['conf'] as num?)?.round() ?? -1, quad: quad, block: (l['block'] as num?)?.toInt() ?? -1));
  }
  return OcrReading(blocks: blocks, lines: lines, language: mlkitLanguageOfEmon(m['lang'] as String?));
}

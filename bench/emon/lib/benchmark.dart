// ignore_for_file: avoid_print
// Stdout markers are the intentional machine-readable benchmark protocol.
import 'dart:convert';
import 'dart:io';
import 'package:crypto/crypto.dart';
import 'package:emon/emon.dart';
import 'package:emon_ocr_mlkit/emon_ocr_mlkit.dart';
import 'package:receipt_bench_common/receipt_bench_common.dart';

// New benchmark instrumentation. Every SDK request and reading is forwarded unchanged.
class MeasuredMlKit extends MlKitAdapter {
  MeasuredMlKit(this.clock);
  final Stopwatch clock;
  final calls = <Map<String, Object?>>[];
  @override
  Future<OcrReading?> read(OcrRequest request) async {
    final region = request.region;
    final row = <String, Object?>{
      'ordinal': calls.length,
      'id': request.id,
      'bitmap': request.bitmap,
      'width': request.width,
      'height': request.height,
      'png_bytes': request.png.lengthInBytes,
      'region': region == null
          ? null
          : [region.x, region.y, region.w, region.h],
      'psm': request.psm,
      'flags': request.flags,
      'dpi': request.dpi,
      'languages': request.languages,
      'start_us': clock.elapsedMicroseconds,
      'start_epoch_us': DateTime.now().microsecondsSinceEpoch,
    };
    calls.add(row);
    print('BENCH_OCR_START ${jsonEncode(row)}');
    try {
      final reading = await super.read(request);
      row['returned_null'] = reading == null;
      row['lines'] = reading?.lines.length ?? 0;
      row['words'] =
          reading?.lines.fold<int>(0, (n, line) => n + line.words.length) ?? 0;
      return reading;
    } catch (error) {
      row['error'] = '$error';
      rethrow;
    } finally {
      row['end_us'] = clock.elapsedMicroseconds;
      row['end_epoch_us'] = DateTime.now().microsecondsSinceEpoch;
      row['duration_us'] = (row['end_us'] as int) - (row['start_us'] as int);
      print('BENCH_OCR_END ${jsonEncode(row)}');
    }
  }
}

Future<Map<String, Object?>> runBenchmark() async {
  final input = await loadBenchInput();
  final passes = <Map<String, Object?>>[];
  for (var index = 0; index < repeatCount; index++) {
    final clock = Stopwatch()..start();
    final adapter = MeasuredMlKit(clock);
    final row = <String, Object?>{
      'index': index,
      'phase': index == 0 ? 'initial' : 'warm',
      'fresh_emon': true,
      'model_install_outside_convert': true,
    };
    final directory = await Directory.systemTemp.createTemp(
      'public-emon-bench-',
    );
    Emon? engine;
    Model? model;
    dynamic events;
    final packEvents = <Map<String, Object?>>[];
    var start = 0, end = 0;
    try {
      final setup = Stopwatch()..start();
      engine = await openEmon(
        engine: OcrEngine.mlkitText,
        adapters: [adapter],
        packs: PackMode.auto,
        packDirectory: directory.path,
      );
      row['native_version'] = engine.version;
      if (variantLabel == 'baseline' && engine.version != '0.3.0-preview.9') {
        throw StateError(
          'Baseline expected native0.3.0-preview.9, found ${engine.version}',
        );
      }
      events = engine.packs.events.listen(
        (event) => packEvents.add({
          'clock_us': clock.elapsedMicroseconds,
          'event': '$event',
        }),
      );
      final install = Stopwatch()..start();
      await adapter.install(const ['latin']);
      install.stop();
      row['model_install_us'] = install.elapsedMicroseconds;
      row['provider_identity'] = adapter.observedIdentity;
      const options = ConvertOptions(
        ocr: OcrMode.always,
        ocrEngine: OcrEngine.mlkitText,
      );
      row['prepare'] = '${await engine.prepare(options)}';
      if (!await engine.engineReady('mlkit-text')) {
        throw StateError('MLKit is not registered/ready');
      }
      setup.stop();
      row['setup_us'] = setup.elapsedMicroseconds;
      start = clock.elapsedMicroseconds;
      row['convert_start_epoch_us'] = DateTime.now().microsecondsSinceEpoch;
      try {
        model = await engine.convert(EmonInput.bytes(input.bytes), options);
      } finally {
        end = clock.elapsedMicroseconds;
        row['convert_us'] = end - start;
      }
      final stats = model.stats;
      row['model_stats'] = {
        'requests': stats.requests,
        'attempts': stats.attempts,
        'fetchRounds': stats.fetchRounds,
        'bytesRequests': stats.bytesRequests,
        'sourceReads': stats.sourceReads,
        'bytesFetched': stats.bytesFetched,
        'inputBytes': stats.inputBytes,
      };
      final jsonWatch = Stopwatch()..start();
      final native = await model.json();
      jsonWatch.stop();
      row['model_json_us'] = jsonWatch.elapsedMicroseconds;
      row['native_json'] = native;
      row['native_json_sha256'] = sha256
          .convert(utf8.encode(native))
          .toString();
      row['notes'] = await engine.notes();
    } catch (error, stack) {
      row['error'] = '$error';
      row['stack'] = '$stack';
    } finally {
      final cleanup = Stopwatch()..start();
      if (model != null) await model.dispose();
      if (events != null) await events.cancel();
      if (engine != null) await engine.close();
      await directory.delete(recursive: true);
      cleanup.stop();
      row['cleanup_us'] = cleanup.elapsedMicroseconds;
      row['callbacks'] = adapter.calls;
      row['callback_summary'] = summarizeIntervals(adapter.calls, start, end);
      row['pack_events'] = packEvents;
    }
    passes.add(row);
    print('BENCH_PASS ${jsonEncode(row)}');
    if (row.containsKey('error')) {
      break; // Never hide a failed attempt by rerunning it.
    }
  }
  final warm = passes
      .where((p) => p['phase'] == 'warm' && !p.containsKey('error'))
      .toList();
  final result = <String, Object?>{
    'schema_version': 1,
    'implementation': 'emon-public-sdk',
    'variant_label': variantLabel,
    'candidate_revision': candidateRevision,
    'fixture': input.metadata,
    'independent_receipts': 1,
    'scope':
        'Native conversion/JSON only; no financial marking or field extraction.',
    'sdk_baseline': '0.3.0-preview.9',
    'os': Platform.operatingSystem,
    'dart': Platform.version,
    'passes': passes,
    'complete':
        passes.length == repeatCount &&
        passes.every((p) => !p.containsKey('error')),
    'warm_convert_median_us': warm.isEmpty
        ? null
        : median([for (final p in warm) p['convert_us'] as num]),
  };
  print('BENCH_RESULT ${jsonEncode(result)}');
  return result;
}

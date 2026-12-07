// ignore_for_file: avoid_print
// Stdout markers are the intentional machine-readable benchmark protocol.
import 'dart:convert';
import 'dart:io';
import 'dart:ui';
import 'package:google_mlkit_text_recognition/google_mlkit_text_recognition.dart';
import 'package:receipt_bench_common/receipt_bench_common.dart';

List<double> rectangle(Rect rect) => [
  rect.left,
  rect.top,
  rect.right,
  rect.bottom,
];

// Clean-room reference: one public Google SDK call, no application parser,
// amount/date rules, proprietary labels, or emon dependency.
Future<Map<String, Object?>> runBenchmark() async {
  final input = await loadBenchInput();
  final directory = await Directory.systemTemp.createTemp(
    'public-mlkit-reference-',
  );
  final file = await File(
    '${directory.path}/fixture.jpeg',
  ).writeAsBytes(input.bytes);
  final passes = <Map<String, Object?>>[];
  try {
    for (var index = 0; index < repeatCount; index++) {
      final row = <String, Object?>{
        'index': index,
        'phase': index == 0 ? 'initial' : 'warm',
        'direct_dependency': 'com.google.mlkit:text-recognition:16.0.1',
        'model_delivery': 'bundled Latin payload; no download step',
        'ocr_calls': 1,
      };
      final setup = Stopwatch()..start();
      final recognizer = TextRecognizer(script: TextRecognitionScript.latin);
      setup.stop();
      row['setup_us'] = setup.elapsedMicroseconds;
      try {
        final watch = Stopwatch()..start();
        final text = await recognizer.processImage(
          InputImage.fromFilePath(file.path),
        );
        watch.stop();
        row['ocr_us'] = watch.elapsedMicroseconds;
        final serialization = Stopwatch()..start();
        row['recognized_text'] = text.text;
        row['blocks'] = [
          for (final block in text.blocks)
            {
              'text': block.text,
              'box': rectangle(block.boundingBox),
              'lines': [
                for (final line in block.lines)
                  {
                    'text': line.text,
                    'box': rectangle(line.boundingBox),
                    'confidence': line.confidence,
                    'elements': [
                      for (final element in line.elements)
                        {
                          'text': element.text,
                          'box': rectangle(element.boundingBox),
                          'confidence': element.confidence,
                        },
                    ],
                  },
              ],
            },
        ];
        serialization.stop();
        row['result_mapping_us'] = serialization.elapsedMicroseconds;
      } catch (error, stack) {
        row['error'] = '$error';
        row['stack'] = '$stack';
      } finally {
        final close = Stopwatch()..start();
        await recognizer.close();
        close.stop();
        row['close_us'] = close.elapsedMicroseconds;
      }
      passes.add(row);
      print('BENCH_PASS ${jsonEncode(row)}');
      if (row.containsKey('error')) break;
    }
  } finally {
    await directory.delete(recursive: true);
  }
  final warm = passes
      .where((p) => p['phase'] == 'warm' && !p.containsKey('error'))
      .toList();
  final result = <String, Object?>{
    'schema_version': 1,
    'implementation': 'single-pass-google-mlkit-reference',
    'variant_label': variantLabel,
    'candidate_revision': candidateRevision,
    'fixture': input.metadata,
    'scope':
        'Clean-room OCR reference, NOT the proprietary production receipt extractor.',
    'independent_receipts': 1,
    'os': Platform.operatingSystem,
    'dart': Platform.version,
    'plugin': 'google_mlkit_text_recognition 0.15.1',
    'passes': passes,
    'complete':
        passes.length == repeatCount &&
        passes.every((p) => !p.containsKey('error')),
    'warm_ocr_median_us': warm.isEmpty
        ? null
        : median([for (final p in warm) p['ocr_us'] as num]),
  };
  print('BENCH_RESULT ${jsonEncode(result)}');
  return result;
}

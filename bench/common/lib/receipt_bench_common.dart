import 'dart:convert';
import 'dart:typed_data';
import 'dart:ui' as ui;
import 'package:crypto/crypto.dart';
import 'package:flutter/services.dart';
import 'package:flutter_image_compress/flutter_image_compress.dart';

const repeatCount = int.fromEnvironment('REPEATS', defaultValue: 4);
const variantLabel = String.fromEnvironment(
  'VARIANT_LABEL',
  defaultValue: 'baseline',
);
const candidateRevision = String.fromEnvironment('CANDIDATE_REVISION');

class BenchInput {
  BenchInput(this.bytes, this.metadata);
  final Uint8List bytes;
  final Map<String, Object?> metadata;
}

Future<BenchInput> loadBenchInput() async {
  if (repeatCount < 1 || repeatCount > 4)
    throw ArgumentError('REPEATS must be 1..4');
  if (variantLabel != 'baseline' && candidateRevision.isEmpty) {
    throw ArgumentError(
      'A non-baseline VARIANT_LABEL requires CANDIDATE_REVISION',
    );
  }
  final metadata =
      jsonDecode(await rootBundle.loadString('assets/fixture.json'))
          as Map<String, dynamic>;
  final data = await rootBundle.load('assets/fixture.jpeg');
  final original = data.buffer.asUint8List(
    data.offsetInBytes,
    data.lengthInBytes,
  );
  if (sha256.convert(original).toString() != metadata['sha256']) {
    throw StateError('Asset SHA256 differs from prepared fixture manifest');
  }
  const compress = bool.fromEnvironment('COMPRESS_INPUT');
  final watch = Stopwatch()..start();
  final bytes = compress
      ? await FlutterImageCompress.compressWithList(
          original,
          quality: 50,
          minWidth: 1000,
          minHeight: 1000,
          format: CompressFormat.jpeg,
        )
      : original;
  watch.stop();
  int? width = metadata['width'] as int?;
  int? height = metadata['height'] as int?;
  if (compress) {
    final codec = await ui.instantiateImageCodec(bytes);
    final frame = await codec.getNextFrame();
    width = frame.image.width;
    height = frame.image.height;
    frame.image.dispose();
    codec.dispose();
  }
  return BenchInput(bytes, {
    'fixture': metadata,
    'input_sha256': sha256.convert(bytes).toString(),
    'input_bytes': bytes.length,
    'width': width,
    'height': height,
    'compress_input': compress,
    'compression_us': compress ? watch.elapsedMicroseconds : 0,
    'compression_recipe': compress
        ? {
            'plugin': '2.5.1',
            'common': '1.1.1',
            'quality': 50,
            'minWidth': 1000,
            'minHeight': 1000,
            'format': 'jpeg',
            'other_arguments': 'defaults',
          }
        : null,
  });
}

Map<String, Object?> summarizeIntervals(
  List<Map<String, Object?>> calls,
  int start,
  int end,
) {
  final intervals = <List<int>>[];
  var sum = 0, maximum = 0;
  for (final call in calls) {
    final finish = call['end_us'] as int?;
    if (finish == null) continue;
    final begin = call['start_us'] as int;
    final left = begin < start ? start : begin;
    final right = finish > end ? end : finish;
    if (right <= left) continue;
    intervals.add([left, right]);
    sum += right - left;
    if (right - left > maximum) maximum = right - left;
  }
  intervals.sort((a, b) => a[0].compareTo(b[0]));
  var union = 0;
  int? left;
  var right = 0;
  for (final interval in intervals) {
    if (left == null) {
      left = interval[0];
      right = interval[1];
    } else if (interval[0] <= right) {
      if (interval[1] > right) right = interval[1];
    } else {
      union += right - left;
      left = interval[0];
      right = interval[1];
    }
  }
  if (left != null) union += right - left;
  return {
    'completed_callbacks': intervals.length,
    'callback_sum_us': sum,
    'callback_union_us': union,
    'callback_max_us': maximum,
    'outside_callback_union_us': end - start - union,
  };
}

num median(List<num> values) {
  if (values.isEmpty) throw ArgumentError('No observations');
  final sorted = [...values]..sort();
  final middle = sorted.length ~/ 2;
  return sorted.length.isOdd
      ? sorted[middle]
      : (sorted[middle - 1] + sorted[middle]) / 2;
}

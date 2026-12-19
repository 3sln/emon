import 'dart:convert';

import 'package:emon_marks/label_kernel.dart' as kernel;

const financialLabelLimit = 120;

String normalizeLabel(String text) =>
    String.fromCharCodes(kernel.labelNormalize(utf8.encode(text)));

Map<int, int> labelFeatures(String text, int buckets) {
  final pairs = labelFeaturesRaw(text, buckets);
  return {for (var i = 0; i < pairs.length; i += 2) pairs[i]: pairs[i + 1]};
}

List<int> labelFeaturesRaw(String text, int buckets) =>
    kernel.labelFeatures(utf8.encode(text), buckets);

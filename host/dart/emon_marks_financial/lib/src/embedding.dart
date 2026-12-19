import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:crypto/crypto.dart';

import 'package:emon_marks/label_kernel.dart';

const _format = 'emon-label-embedding/1';
final _modelId = RegExp(r'^[A-Za-z0-9][A-Za-z0-9._:/-]*(?![\s\S])');
final _checksum = RegExp(r'^[0-9a-f]{64}(?![\s\S])');

bool _boundedInteger(Object? value, int limit) =>
    value is num && value >= 1 && value <= limit && value == value.toInt();

bool _positive(Object? value) => value is num && value.isFinite && value > 0;

/// Load a portable financial label embedding from its JSON and signed int8
/// weight bytes. Verifies the SHA-256 and retains a private copy of the weights.
FinancialEmbedding loadFinancialEmbedding({
  required Map<String, Object?> manifest,
  required Uint8List weights,
}) {
  final model = manifest['model'];
  final bucketCount = manifest['buckets'];
  final dimensionCount = manifest['dimensions'];
  final checksum = manifest['weights_sha256'];
  if (manifest['format'] != _format ||
      model is! String ||
      !_modelId.hasMatch(model) ||
      !_boundedInteger(bucketCount, 65536) ||
      !_boundedInteger(dimensionCount, 256) ||
      checksum is! String ||
      !_checksum.hasMatch(checksum)) {
    throw const FormatException('Invalid financial embedding manifest');
  }
  final buckets = (bucketCount as num).toInt();
  final dimensions = (dimensionCount as num).toInt();
  if ((buckets & (buckets - 1)) != 0) {
    throw const FormatException('Invalid financial embedding manifest');
  }

  final scale = manifest['weight_scale'];
  final scales = manifest['weight_scales'];
  final bias = manifest['bias'];
  final List<double> multipliers;
  if (manifest.containsKey('weight_scales')) {
    if (manifest.containsKey('weight_scale') ||
        scales is! List ||
        scales.length != dimensions ||
        !scales.every(_positive)) {
      throw const FormatException(
        'Invalid financial embedding manifest scales',
      );
    }
    multipliers = [for (final value in scales.cast<num>()) value.toDouble()];
  } else {
    if (!_positive(scale)) {
      throw const FormatException(
        'Invalid financial embedding manifest scales',
      );
    }
    multipliers = List.filled(dimensions, (scale as num).toDouble());
  }
  final List<double> offsets;
  if (manifest.containsKey('bias')) {
    if (bias is! List ||
        bias.length != dimensions ||
        bias.any((value) => value is! num || !value.isFinite)) {
      throw const FormatException('Invalid financial embedding manifest bias');
    }
    offsets = [for (final value in bias.cast<num>()) value.toDouble()];
  } else {
    offsets = List.filled(dimensions, 0.0);
  }

  if (weights.lengthInBytes != buckets * dimensions) {
    throw const FormatException('Invalid financial embedding weight length');
  }
  final bytes = Uint8List.fromList(weights);
  if (sha256.convert(bytes).toString() != checksum) {
    throw const FormatException('Financial embedding weight checksum mismatch');
  }

  const q24 = 16777216;
  const biasLimit = 0x7fffffff / q24;
  final largest = multipliers.reduce(math.max);
  final parameters = Int32List(dimensions * 2);
  for (var i = 0; i < dimensions; i++) {
    final scale = multipliers[i] / largest;
    final offset = offsets[i] / largest;
    if (scale < 1 / 4096)
      throw FormatException('weight_scales[$i] outside fixed-point profile');
    if (offset.abs() > biasLimit)
      throw FormatException('bias[$i] outside fixed-point profile');
    parameters[2 * i] = (scale * q24).round();
    parameters[2 * i + 1] = (offset * q24).round();
  }
  return FinancialEmbedding._(model, buckets, dimensions, parameters, bytes);
}

/// A verified projection in the same embedding space as the JS artifact.
final class FinancialEmbedding {
  FinancialEmbedding._(
    this.model,
    this._buckets,
    this.dimensions,
    this._parameters,
    this._weights,
  );

  final String model;
  final int dimensions;
  final int _buckets;
  final Int32List _parameters;
  final Uint8List _weights;

  Int32List vectors(String text, bool ocrFold) =>
      labelVectors(utf8.encode(text), _buckets, _weights, _parameters, ocrFold);

  /// Return a fresh, immutable unit vector, or null for no nonzero projection.
  List<double>? embed(String text) {
    final vector = vectors(text, false);
    return vector.isEmpty
        ? null
        : List<double>.unmodifiable([
            for (final value in vector) value / 1073741824,
          ]);
  }
}

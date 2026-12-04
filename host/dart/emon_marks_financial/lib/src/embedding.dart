import 'dart:math' as math;
import 'dart:typed_data';

import 'package:crypto/crypto.dart';

import 'features.dart';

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

  // A common rescaling leaves the final unit vector unchanged and keeps
  // intermediate coordinates finite at extreme manifest scales.
  final magnitude = math.max(
    multipliers.reduce(math.max),
    offsets.map((value) => value.abs()).reduce(math.max),
  );
  for (var i = 0; i < dimensions; i++) {
    multipliers[i] /= magnitude;
    offsets[i] /= magnitude;
  }
  return FinancialEmbedding._(
    model,
    buckets,
    dimensions,
    multipliers,
    offsets,
    Int8List.view(bytes.buffer),
  );
}

/// A verified projection in the same embedding space as the JS artifact.
final class FinancialEmbedding {
  FinancialEmbedding._(
    this.model,
    this._buckets,
    this.dimensions,
    this._multipliers,
    this._offsets,
    this._weights,
  );

  final String model;
  final int dimensions;
  final int _buckets;
  final List<double> _multipliers;
  final List<double> _offsets;
  final Int8List _weights;

  /// Return a fresh, immutable unit vector, or null for no nonzero projection.
  List<double>? embed(String text) {
    final vector = Float64List(dimensions);
    var inputSquared = 0;
    for (final entry in labelFeatures(text, _buckets).entries) {
      final count = entry.value;
      inputSquared += count * count;
      final row = entry.key * dimensions;
      for (var i = 0; i < dimensions; i++) {
        vector[i] += count * _weights[row + i];
      }
    }
    if (inputSquared == 0) return null;

    final inputNorm = math.sqrt(inputSquared);
    var highest = 0.0;
    for (var i = 0; i < dimensions; i++) {
      vector[i] = vector[i] / inputNorm * _multipliers[i] + _offsets[i];
      highest = math.max(highest, vector[i].abs());
    }
    if (highest == 0) return null;

    // Normalize with a scaled norm so tiny nonzero projections survive.
    var outputSquared = 0.0;
    for (var i = 0; i < dimensions; i++) {
      vector[i] /= highest;
      outputSquared += vector[i] * vector[i];
    }
    final outputNorm = math.sqrt(outputSquared);
    return List<double>.unmodifiable([
      for (final value in vector) value / outputNorm,
    ]);
  }
}

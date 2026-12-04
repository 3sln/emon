import 'dart:math' as math;
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:emon_marks_financial/src/features.dart';

final _checksum = RegExp(r'^[0-9a-f]{64}(?![\s\S])');

List<double> _probabilities(List<double> logits) {
  if (logits.length == 1) return [1 / (1 + math.exp(-logits[0]))];
  final highest = logits.reduce(math.max);
  final terms = [for (final logit in logits) math.exp(logit - highest)];
  final total = terms.reduce((a, b) => a + b);
  return [for (final term in terms) term / total];
}

/// A validated int8 label scorer. It shares the JavaScript model artifact format.
final class LabelModel {
  LabelModel._(
    this.roles,
    this._buckets,
    this._bias,
    this._scale,
    this._weights,
  );

  factory LabelModel.load(Map<String, Object?> manifest, Uint8List input) {
    final roles = manifest['roles'];
    final bias = manifest['bias'];
    final buckets = manifest['buckets'];
    final scale = manifest['weight_scale'];
    final checksum = manifest['sha256'];
    if (roles is! List ||
        roles.isEmpty ||
        roles.length > 64 ||
        roles.toSet().length != roles.length ||
        roles.any((role) => role is! String || role.isEmpty) ||
        bias is! List ||
        bias.length != roles.length ||
        bias.any((value) => value is! num || !value.isFinite) ||
        buckets is! int ||
        buckets < 1 ||
        buckets > 65536 ||
        (buckets & (buckets - 1)) != 0 ||
        scale is! num ||
        !scale.isFinite ||
        scale <= 0 ||
        checksum is! String ||
        !_checksum.hasMatch(checksum)) {
      throw const FormatException('Invalid financial mark model manifest');
    }
    if (input.length != buckets * roles.length) {
      throw const FormatException('Invalid financial mark model weight length');
    }
    final bytes = Uint8List.fromList(input);
    if (sha256.convert(bytes).toString() != checksum) {
      throw const FormatException('Financial mark model checksum mismatch');
    }
    return LabelModel._(
      List.unmodifiable(roles.cast<String>()),
      buckets,
      [for (final value in bias.cast<num>()) value.toDouble()],
      scale.toDouble(),
      Int8List.view(bytes.buffer),
    );
  }

  final List<String> roles;
  final int _buckets;
  final List<double> _bias;
  final double _scale;
  final Int8List _weights;

  List<double>? score(String text) {
    final sums = List<int>.filled(roles.length, 0);
    var squared = 0;
    for (final entry in labelFeatures(text, _buckets).entries) {
      final count = entry.value;
      squared += count * count;
      final offset = entry.key * sums.length;
      for (var role = 0; role < sums.length; role++) {
        sums[role] += count * _weights[offset + role];
      }
    }
    if (squared == 0) return null;
    final scale = _scale / math.sqrt(squared);
    return _probabilities([
      for (var i = 0; i < sums.length; i++) sums[i] * scale + _bias[i],
    ]);
  }
}

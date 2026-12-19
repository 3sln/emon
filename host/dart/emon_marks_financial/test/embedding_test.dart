import 'dart:math' as math;
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:emon_marks_financial/emon_marks_financial.dart';
import 'package:test/test.dart';

const _manifest = <String, Object?>{
  'format': 'emon-label-embedding/1',
  'model': 'fixture/embedding.v1',
  'buckets': 8,
  'dimensions': 3,
  'weights_sha256':
      'bb9088087ca29d9835198535aa3e8e6288c0fa0690b901a1736d6837a94a61f3',
};

Uint8List _weights() =>
    Uint8List.fromList([for (var i = 0; i < 24; i++) (i * 53 + 191) % 256]);

void main() {
  test('unit vectors agree with JS and Python for both projection forms', () {
    final weights = _weights();
    final scales = [0.013, 0.025, 0.09];
    final bias = [0.2, -0.1, 0.3];
    final scalar = loadFinancialEmbedding(
      manifest: {..._manifest, 'weight_scale': 0.013},
      weights: weights,
    );
    final axis = loadFinancialEmbedding(
      manifest: {..._manifest, 'weight_scales': scales, 'bias': bias},
      weights: weights,
    );
    expect(axis.model, 'fixture/embedding.v1');
    expect(axis.dimensions, 3);
    weights.fillRange(0, weights.length, 0);
    scales[0] = 10;
    bias[0] = 10;

    // Q30 vectors from the standalone kernel.
    for (final (label, scalarExpected, axisExpected) in [
      (
        'Total',
        [0.5866817459464073, -0.7503259126096964, -0.3046566927805543],
        [0.271772351115942, -0.5861913952976465, -0.7632297873497009],
      ),
      (
        'YHTEENSÄ',
        [-0.38770843483507633, 0.8953003948554397, 0.21936128474771976],
        [-0.10239363834261894, 0.686580658890307, 0.7198074124753475],
      ),
      (
        'KAẞENBON',
        [0.26818744000047445, -0.9363442799076438, 0.22657220624387264],
        [0.1512602809816599, -0.7196914283558726, 0.6776169752702117],
      ),
      (
        '合　計',
        [0.22835638280957937, 0.811514450237155, -0.5378641448915005],
        [0.08326103631407022, 0.38788834773004055, -0.9179382100701332],
      ),
      (
        '𠀀 𠀀',
        [-0.09369128104299307, -0.5942001799121499, 0.7988417772576213],
        [0.005494323559105396, -0.2062634350731969, 0.9784811530262232],
      ),
    ]) {
      expect(scalar.embed(label), [
        for (final value in scalarExpected) closeTo(value, 1e-12),
      ], reason: label);
      final vector = axis.embed(label)!;
      expect(vector, [
        for (final value in axisExpected) closeTo(value, 1e-12),
      ], reason: label);
      expect(
        math.sqrt(vector.fold(0.0, (sum, v) => sum + v * v)),
        closeTo(1, 2e-6),
      );
      expect(identical(axis.embed(label), vector), isFalse);
      expect(() => vector[0] = 0, throwsUnsupportedError);
    }
    expect(axis.embed(''), isNull);
    expect(axis.embed('🧾'), isNull);
    expect(axis.embed('𠀀' * 121), isNull);
  });

  test(
    'the Q24 scale floor rejects extreme ratios and tiny bias quantizes to zero',
    () {
      final weights = Uint8List(16);
      final manifest = {
        ..._manifest,
        'dimensions': 2,
        'weights_sha256': sha256.convert(weights).toString(),
        'weight_scales': [1, 1e-310],
      };
      expect(
        () => loadFinancialEmbedding(manifest: manifest, weights: weights),
        throwsFormatException,
      );
      final affine = loadFinancialEmbedding(
        manifest: {
          ...manifest,
          'weight_scales': [1, 1],
          'bias': [0, 1e-310],
        },
        weights: weights,
      );
      expect(affine.embed('Total'), isNull);
      expect(affine.embed('!?'), isNull);
    },
  );

  test('rejects invalid format, ranges, scale shapes, bias and weights', () {
    const valid = {..._manifest, 'weight_scale': 0.013};
    for (final invalid in <Map<String, Object?>>[
      {'format': 'wrong'},
      {'model': 'id\n'},
      {'buckets': 3},
      {'dimensions': 257},
      {'dimensions': 2.5},
      {'weight_scale': null},
      {'weight_scale': double.infinity},
      {
        'weight_scales': [0.013, 0.025, 0.09],
      },
      {'bias': null},
      {
        'bias': [0, double.nan, 0],
      },
      {
        'bias': [0],
      },
      {'weights_sha256': '${_manifest['weights_sha256']}\n'},
      {'weights_sha256': '0' * 64},
    ]) {
      expect(
        () => loadFinancialEmbedding(
          manifest: {...valid, ...invalid},
          weights: _weights(),
        ),
        throwsFormatException,
        reason: '$invalid',
      );
    }
    expect(
      () => loadFinancialEmbedding(
        manifest: {
          ..._manifest,
          'weight_scales': [0.013, 0.025, 0],
        },
        weights: _weights(),
      ),
      throwsFormatException,
    );
    expect(
      () => loadFinancialEmbedding(manifest: valid, weights: Uint8List(23)),
      throwsFormatException,
    );
  });
}

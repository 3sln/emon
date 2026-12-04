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

    // Cross-checked with JS loadEmbedding and Python hashlib.blake2s,
    // independently of the Dart scoring implementation.
    for (final (label, scalarExpected, axisExpected) in [
      (
        'Total',
        [0.5866817029596678, -0.7503258574944119, -0.30465667067638535],
        [0.27177259632694384, -0.5861916162813352, -0.7632293527421411],
      ),
      (
        'YHTEENSÄ',
        [-0.3877084276460375, 0.8953003822615735, 0.2193613472207844],
        [-0.10239328009824931, 0.686580326433485, 0.7198076628830861],
      ),
      (
        'KAẞENBON',
        [0.26818748346044, -0.936344231047226, 0.22657218430278556],
        [0.15126056965681037, -0.7196914030500157, 0.6776167976393421],
      ),
      (
        '合　計',
        [0.22835636063102013, 0.8115143394325509, -0.5378641552052953],
        [0.0832612763162782, 0.3878882073728122, -0.9179380689606954],
      ),
      (
        '𠀀 𠀀',
        [-0.0936913130414975, -0.5942001695526552, 0.7988417217222419],
        [0.005494323743969634, -0.20626351831904563, 0.978481054194329],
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
        closeTo(1, 1e-12),
      );
      expect(identical(axis.embed(label), vector), isFalse);
      expect(() => vector[0] = 0, throwsUnsupportedError);
    }
    expect(axis.embed(''), isNull);
    expect(axis.embed('🧾'), isNull);
    expect(axis.embed('𠀀' * 121), isNull);
  });

  test('zero and extremely small projections have the JS semantics', () {
    final weights = Uint8List(16);
    final manifest = {
      ..._manifest,
      'dimensions': 2,
      'weights_sha256': sha256.convert(weights).toString(),
      'weight_scales': [1, 1e-310],
    };
    expect(
      loadFinancialEmbedding(
        manifest: manifest,
        weights: weights,
      ).embed('Total'),
      isNull,
    );
    final affine = loadFinancialEmbedding(
      manifest: {
        ...manifest,
        'bias': [0, 1e-310],
      },
      weights: weights,
    );
    expect(affine.embed('Total'), [0, 1]);
    expect(affine.embed('!?'), isNull);
  });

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

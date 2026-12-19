import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:emon_marks/label_kernel.dart';
import 'package:test/test.dart';

List<int> numbers(String field, int radix) => field.isEmpty
    ? []
    : field.split(' ').map((value) => int.parse(value, radix: radix)).toList();

void main() {
  test('shared label kernel fixture', () {
    final weights = Uint8List.fromList(r'Ph9ghF8$Q@up9&+J(]~A)8Z='.codeUnits);
    final params = Int32List.fromList([
      16777216,
      0,
      8388608,
      -4194304,
      12582912,
      2097152,
    ]);
    for (final row in File(
      '../../../test/marks/label-features.txt',
    ).readAsLinesSync()) {
      final fields = row.split('|');
      if (fields[0] == 'H') {
        expect(
          labelDigest(Uint8List.fromList(numbers(fields[1], 16))).toSigned(32),
          int.parse(fields[2]),
        );
      } else if (fields[0] == 'L') {
        final text = utf8.encode(String.fromCharCodes(numbers(fields[1], 16)));
        expect(labelNormalize(text), numbers(fields[2], 16));
        expect(
          labelVectors(text, 8, weights, params, false),
          numbers(fields[5], 10),
        );
      }
    }
  });
}

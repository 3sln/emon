import 'dart:convert';

import 'package:unorm_dart/unorm_dart.dart' as unicode;

import 'blake2s.dart';
import 'case_fold.dart';

final _wordScalar = RegExp(r'[\p{L}\p{N}\p{M}]', unicode: true);
const financialLabelLimit = 120;

bool _eastAsian(int scalar) =>
    (scalar >= 0x3040 && scalar <= 0x30ff) ||
    (scalar >= 0x3400 && scalar <= 0x9fff) ||
    (scalar >= 0x20000 && scalar <= 0x3134f);

List<String> _words(String text) {
  final scalars = <int>[];
  const space = 32;
  for (final original in unicode.nfkc(text).runes) {
    final folded =
        caseFold[original] ?? String.fromCharCode(original).toLowerCase();
    for (final char in folded.runes) {
      if (_wordScalar.hasMatch(String.fromCharCode(char))) {
        if (scalars.length >= 2 &&
            scalars.last == space &&
            _eastAsian(char) &&
            _eastAsian(scalars[scalars.length - 2])) {
          scalars.removeLast();
        }
        scalars.add(char);
      } else if (scalars.isNotEmpty && scalars.last != space) {
        scalars.add(space);
      }
    }
  }
  if (scalars.isEmpty) return const [];
  return String.fromCharCodes(scalars).trimRight().split(' ');
}

String normalizeLabel(String text) => _words(text).join(' ');

Map<int, int> labelFeatures(String text, int buckets) {
  if (text.runes.length > financialLabelLimit) return const {};
  final tokens = _words(text);
  final keys = <String>{};
  for (var j = 0; j < tokens.length; j++) {
    final token = tokens[j];
    keys.add('w:$token');
    if (j > 0) keys.add('p:${tokens[j - 1]} $token');
    final wrapped = '^$token\$'.runes.toList();
    for (var n = 2; n <= 4; n++) {
      for (var i = 0; i + n <= wrapped.length; i++) {
        keys.add('c:${String.fromCharCodes(wrapped, i, i + n)}');
      }
    }
  }
  final counts = <int, int>{};
  for (final key in keys) {
    final hash = blake2s32(utf8.encode(key));
    final bucket = hash & (buckets - 1);
    final sign = (hash >>> 31) == 0 ? -1 : 1;
    counts[bucket] = (counts[bucket] ?? 0) + sign;
  }
  return counts;
}

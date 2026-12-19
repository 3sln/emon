import 'dart:convert';
import 'dart:typed_data';

import '../label_kernel.dart';

typedef CandidateText = ({String text, int start, int length});

Iterable<CandidateText> labelsIn(
  String text, {
  Object? textBreaks,
  Object? lines,
  Object? regions,
  bool isCell = false,
}) sync* {
  final chars = text.runes.toList();
  final breaks = textBreaks is List && textBreaks.every(_integer)
      ? Int32List.fromList(textBreaks.cast<int>())
      : Int32List(0);
  final pairs = labelSpans(
    utf8.encode(text),
    breaks,
    _geometry(lines, 2),
    _geometry(regions, 0),
    isCell,
  );
  for (var i = 0; i < pairs.length; i += 2) {
    final start = pairs[i];
    final length = pairs[i + 1];
    yield (
      text: String.fromCharCodes(chars, start, start + length),
      start: start,
      length: length,
    );
  }
}

bool _integer(Object? value) =>
    value is int && value >= -0x80000000 && value <= 0x7fffffff;

Int32List _geometry(Object? rows, int pageColumn) {
  if (rows is! List) return Int32List(0);
  final cells = <int>[];
  for (final row in rows) {
    if (row is! List || row.length != pageColumn + 5) return Int32List(0);
    for (var i = 0; i < row.length; i++) {
      final value = row[i];
      if (value is! num || !value.isFinite || value.abs() > 0x20000000)
        return Int32List(0);
      final cell = i <= pageColumn ? value : (value * 100).round();
      if (!_integer(cell)) return Int32List(0);
      cells.add(cell as int);
    }
  }
  return Int32List.fromList(cells);
}

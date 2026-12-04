const aliasLimit = 120;
const _candidateLimit = aliasLimit * 2 + 64;

final _letter = RegExp(r'\p{L}', unicode: true);
final _number = RegExp(r'\p{N}', unicode: true);
final _indent = RegExp(r'^[\s,;|·—–]+', unicode: true);
final _colon = RegExp(r'[:：]', unicode: true);
final _labelEnd = RegExp(r'[:：.．]$', unicode: true);
final _line = RegExp(r'[^\r\n]+', unicode: true);

const _currency =
    r'(?:USD|EUR|GBP|SEK|NOK|DKK|ISK|AUD|CAD|IDR|MYR|RM|RP|SGD|JPY|CNY|HKD|CHF)';
const _parenCurrency = r'\(\s*' + _currency + r'\.?\s*\)';
const _amount =
    r'[+−-]?\p{Nd}+(?:[.,\u00a0\u202f ]\p{Nd}{3})*(?:\s*[.,]\s*\p{Nd}{1,3})?';
final _labeledAmount = RegExp(
  r'^(.*?)(?:\s+(?:(?:' +
      _currency +
      r'\.?|' +
      _parenCurrency +
      r')\s*)?|\s*\p{Sc}\s*)' +
      _amount +
      r'(?:\s*\p{Sc}|\s+' +
      _currency +
      r'\.?)?$',
  caseSensitive: false,
  unicode: true,
);
final _currencyHint = RegExp(
  r'\s+' + _parenCurrency + r'$',
  caseSensitive: false,
  unicode: true,
);

// Separate labels on a merged line at structured numeric runs. Bounds keep
// malformed OCR strings with repeated separators from causing unbounded backtracking.
final _numericRun = RegExp(
  r'(?<![\p{L}\p{N}])\p{Nd}{1,16}(?:(?:[./-]\p{Nd}{1,16}){2,8}|(?::\p{Nd}{1,16}){1,8})'
  r'(?:[A-Za-z]\p{Nd}{1,16}(?::\p{Nd}{1,16}){1,8})?(?![\p{L}\p{N}:])',
  unicode: true,
);
final _trailingRunSeparator = RegExp(r'[ \t][—–][ \t]+(?![\s\S])');
final _referenceBeforeLabel = RegExp(
  r'(?<![^ \t])([\p{L}\p{N}./:-]+)[ \t]+(?=[ \t—–|]*\p{L})',
  unicode: true,
);
final _slashField = RegExp(
  r'(?<![\p{L}\p{N}/.:-])\p{Nd}{1,16}[ \t]+\/[ \t]+'
  r'([\p{L}\p{M}]{2,24}(?:[ \t]+[\p{L}\p{M}]{2,24}){0,3})[ \t]*[:：]?[ \t]*(?![\s\S])',
  unicode: true,
);
final _equalsField = RegExp(
  r'(?:^|=)[ \t]*([\p{L}\p{M}]{2,}(?:[ \t]+[\p{L}\p{M}]+){0,3})[ \t]+(?==)',
  unicode: true,
);
final _quantityPrefix = RegExp(r'^\p{Nd}{1,2}[ \t]+(?=\p{L})', unicode: true);
final _lineBreak = RegExp(r'[\r\n]');
final _columnLabel = RegExp(
  r'^([\p{L}\p{M}]{2,24})[ \t]*(?![\s\S])',
  unicode: true,
);
final _pairedValues = RegExp(
  r'^[\p{L}\p{M}]{2,24}(?:[ \t]+[\p{L}\p{M}]{2,24}){0,5}[ \t]+'
  r'\p{Nd}{1,4}(?:[./-]\p{Nd}{1,4}){2}[ \t]+'
  r'\p{Nd}{1,2}:\p{Nd}{2}(?::\p{Nd}{2})?[ \t]+(?=\p{Nd})',
  unicode: true,
);
typedef CandidateText = ({String text, int start, int length});

CandidateText? _label(String raw, int offset, {bool beforeNumericRun = false}) {
  var afterReference = 0;
  if (beforeNumericRun) {
    // OCR may join a reference number and the next printed field.
    for (final reference in _referenceBeforeLabel.allMatches(raw)) {
      if (_number.hasMatch(reference.group(1)!)) afterReference = reference.end;
    }
  }
  final discarded = raw.substring(0, afterReference);
  raw = raw.substring(afterReference);
  final indent = _indent.matchAsPrefix(raw)?.end ?? 0;
  final trimmed = raw.substring(indent);
  final field = beforeNumericRun
      ? trimmed.replaceFirst(_trailingRunSeparator, '')
      : trimmed;
  final colon = field.indexOf(_colon);
  final left = (colon < 0 ? field : field.substring(0, colon)).trimRight();
  if (left.length > _candidateLimit) return null;
  final text =
      _labeledAmount.firstMatch(left)?.group(1) ??
      (colon < 0 ? left : left.replaceFirst(_currencyHint, ''));
  final length = text.runes.length;
  if (length == 0 || length > aliasLimit || !_letter.hasMatch(text)) {
    return null;
  }
  return (
    text: text,
    start:
        offset + discarded.runes.length + raw.substring(0, indent).runes.length,
    length: length,
  );
}

Iterable<CandidateText> labelsIn(
  String text, {
  Object? textBreaks,
  bool isCell = false,
}) sync* {
  final chars = textBreaks is List && textBreaks.isNotEmpty
      ? text.runes.toList()
      : const <int>[];
  final breaks = _validBreaks(textBreaks, chars.length);
  final prefix = breaks.isNotEmpty && isCell && !_lineBreak.hasMatch(text)
      ? _quantityPrefix.firstMatch(text)?.group(0)
      : null;
  final suffix = prefix != null && prefix.runes.length == breaks.first
      ? _labelsInFragment(text.substring(prefix.length), breaks.first).toList()
      : const <CandidateText>[];
  // When a quantity is separated from its label, use the shorter span.
  final suffixEnds = {
    for (final candidate in suffix)
      if (candidate.start == breaks.first) candidate.start + candidate.length,
  };
  final ordinary = _labelsInFragment(text, 0).where(
    (candidate) =>
        candidate.start != 0 || !suffixEnds.contains(candidate.length),
  );
  final spans = <(int, int)>{};
  for (final candidates in [
    ordinary,
    _equalsFields(text),
    suffix,
    _layoutLabels(chars, breaks),
    _pairedLeadingLabels(chars, breaks),
  ]) {
    for (final candidate in candidates) {
      if (spans.add((candidate.start, candidate.length))) yield candidate;
    }
  }
}

Iterable<CandidateText> _equalsFields(String text) sync* {
  var previous = 0;
  var scalar = 0;
  for (final match in _line.allMatches(text)) {
    scalar += text.substring(previous, match.start).runes.length;
    previous = match.start;
    final line = match.group(0)!;
    final fields = _equalsField.allMatches(line).toList();
    if (fields.length < 2) continue;
    for (final field in fields) {
      final label = field.group(1)!;
      final length = label.runes.length;
      if (length > aliasLimit) continue;
      final offset = field.start + field.group(0)!.lastIndexOf(label);
      yield (
        text: label,
        start: scalar + line.substring(0, offset).runes.length,
        length: length,
      );
    }
  }
}

List<int> _validBreaks(Object? textBreaks, int length) {
  if (textBreaks is! List || textBreaks.isEmpty) return const [];
  var previous = 0;
  for (final offset in textBreaks) {
    if (offset is! int || offset <= previous || offset >= length) {
      return const [];
    }
    previous = offset;
  }
  return textBreaks.cast<int>();
}

Iterable<CandidateText> _layoutLabels(List<int> chars, List<int> breaks) sync* {
  if (breaks.isEmpty) return;
  var start = 0;
  for (final end in [...breaks, chars.length]) {
    for (final candidate in _labelsInFragment(
      String.fromCharCodes(chars, start, end),
      start,
    )) {
      var tail = candidate.start + candidate.length;
      while (tail < end && (chars[tail] == 32 || chars[tail] == 9)) {
        tail++;
      }
      if (!_labelEnd.hasMatch(candidate.text) &&
          !(tail < end && (chars[tail] == 58 || chars[tail] == 0xff1a))) {
        continue;
      }
      yield candidate;
    }
    start = end;
  }
}

Iterable<CandidateText> _pairedLeadingLabels(
  List<int> chars,
  List<int> breaks,
) sync* {
  // The first two header cells can be distinct even when later columns merge.
  if (breaks.length < 3) return;
  final second = breaks[0];
  final tail = breaks[1];
  if (!_pairedValues.hasMatch(String.fromCharCodes(chars, tail))) return;
  final firstLabel = _columnLabel
      .firstMatch(String.fromCharCodes(chars, 0, second))
      ?.group(1);
  final secondLabel = _columnLabel
      .firstMatch(String.fromCharCodes(chars, second, tail))
      ?.group(1);
  if (firstLabel == null || secondLabel == null) return;
  yield (text: firstLabel, start: 0, length: firstLabel.runes.length);
  yield (text: secondLabel, start: second, length: secondLabel.runes.length);
}

Iterable<CandidateText> _labelsInFragment(String text, int scalarStart) sync* {
  var previous = 0;
  var scalar = scalarStart;
  for (final match in _line.allMatches(text)) {
    scalar += text.substring(previous, match.start).runes.length;
    final line = match.group(0)!;
    var offset = 0;
    for (final val in _numericRun.allMatches(line)) {
      final raw = line.substring(offset, val.start);
      final label = _label(raw, scalar, beforeNumericRun: true);
      if (label != null) yield label;
      // A spaced slash can separate a numeric reference from a printed label.
      final field = _slashField.firstMatch(raw);
      if (field != null) {
        final text = field.group(1)!;
        final start = field.start + field.group(0)!.lastIndexOf(text);
        yield (
          text: text,
          start: scalar + raw.substring(0, start).runes.length,
          length: text.runes.length,
        );
      }
      scalar += raw.runes.length + val.group(0)!.runes.length;
      offset = val.end;
    }
    final tail = line.substring(offset);
    final label = _label(tail, scalar);
    if (label != null) yield label;
    scalar += tail.runes.length;
    previous = match.end;
  }
}

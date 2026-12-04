/// The result types the native and the web backends share.
library;

/// A source-linked annotation attached to a text span in a Model block.
///
/// [start] and [length] are Unicode scalar offsets in the block's plain text.
class ModelMark {
  const ModelMark({required this.tag, required this.source, required this.start, required this.length, this.confidence});

  final String tag;
  final String source;
  final int start;
  final int length;
  final double? confidence;

  Map<String, Object?> toMap() => {'tag': tag, 'source': source, 'start': start, 'length': length, if (confidence != null) 'confidence': confidence};

  void validate() {
    final identifier = RegExp(r'^[A-Za-z0-9][A-Za-z0-9._:/-]*$');
    if (!identifier.hasMatch(tag) || !identifier.hasMatch(source) || start < 0 || start > 0x7fffffff || length < 1 || length > 0x7fffffff ||
        (confidence != null && (!confidence!.isFinite || confidence! < 0 || confidence! > 1))) {
      throw ArgumentError('invalid Model mark');
    }
  }
}

/// The result of `Emon.intake`: what a file says it is, with no page read.
class IntakeResult {
  const IntakeResult({required this.format, required this.version, required this.pages, required this.encrypted, required this.bytes, required this.line});

  /// `pdf`, `png`, `jpeg`, `tiff`.
  final String format;
  final (int, int) version;
  final int pages;
  final bool encrypted;
  final int bytes;

  /// The line the library gave: `pdf 1.4 pages=3 encrypted=false bytes=1234`.
  final String line;
}

/// What the loop did: how many attempts, fetch rounds and requests the conversion took.
class ConvertStats {
  const ConvertStats(this._m);
  final Map<String, int> _m;

  int get attempts => _m['attempts'] ?? 0;
  int get fetchRounds => _m['fetchRounds'] ?? 0;
  int get bytesRequests => _m['bytesRequests'] ?? 0;
  int get requests => _m['requests'] ?? 0;
  int get sourceReads => _m['sourceReads'] ?? 0;
  int get bytesFetched => _m['bytesFetched'] ?? 0;
  int get inputBytes => _m['inputBytes'] ?? 0;
}

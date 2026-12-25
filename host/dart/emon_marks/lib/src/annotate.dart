import 'dart:async';

import 'package:emon_core/emon_core.dart' show Model, ModelMark;

import 'candidates.dart';

/// Raw label aliases grouped by the tag to emit.
typedef MarkAliases = Map<String, List<String>>;

/// A parsed Emon Model as returned by [Model.object].
typedef ModelJson = Map<String, Object?>;

/// A recognizer initialized for one annotation pass.
typedef RecognizeMarks =
    FutureOr<List<MarkRecognition>> Function(MarkCandidate candidate);

/// The input supplied to a recognizer.
enum MarkInput {
  /// Candidate label spans before punctuation and structured numeric runs.
  label,

  /// Each full text block, allowing recognizers to locate their own spans.
  block,
}

/// A candidate's text and its Unicode-scalar span in a Model block.
final class MarkCandidate {
  MarkCandidate._({
    required this.nodeId,
    required this.kind,
    required this.path,
    required this.profile,
    required CandidateText candidate,
  }) : text = candidate.text,
       start = candidate.start,
       length = candidate.length;

  final int nodeId;
  final String kind;
  final List<int> path;
  final String? profile;
  final String text;
  final int start;
  final int length;
}

/// An optional subspan relative to a candidate, measured in Unicode scalars.
final class MarkSpan {
  const MarkSpan({required this.start, required this.length});

  final int start;
  final int length;
}

/// A tag and optional calibrated confidence emitted by a recognizer.
final class MarkRecognition {
  const MarkRecognition({
    required this.tag,
    this.span,
    this.confidence,
    this.term,
  });

  final String tag;
  final MarkSpan? span;
  final double? confidence;
  final String? term;
}

/// A pluggable recognizer. [initialize] is called once per annotation pass.
final class MarkRecognizer {
  MarkRecognizer({
    required Iterable<String> outputTags,
    required this.initialize,
    this.input = MarkInput.label,
  }) : outputTags = Set.unmodifiable(outputTags) {
    if (this.outputTags.isEmpty ||
        this.outputTags.any((tag) => !_id.hasMatch(tag))) {
      throw ArgumentError.value(
        outputTags,
        'outputTags',
        'Expected valid output tags',
      );
    }
  }

  /// The complete set of tags this recognizer may emit.
  final Set<String> outputTags;

  /// Prepare this recognizer for one document.
  final FutureOr<RecognizeMarks> Function(ModelJson document) initialize;
  final MarkInput input;
}

final _id = RegExp(r'^[A-Za-z0-9][A-Za-z0-9._:/-]*(?![\s\S])');
final _version = RegExp(r'^1\.(0|[1-9][0-9]*)(?![\s\S])');
const _textKinds = {'heading', 'paragraph', 'cell', 'term', 'definition', 'entry'};

/// A named set of independently configured recognizers.
final class MarkAnnotator {
  MarkAnnotator({required Map<String, MarkRecognizer> recognizers})
    : _recognizers = Map.unmodifiable(recognizers) {
    if (_recognizers.isEmpty) {
      throw ArgumentError('At least one named mark recognizer is required');
    }
    for (final source in _recognizers.keys) {
      if (!_id.hasMatch(source)) {
        throw ArgumentError('Invalid mark recognizer name: $source');
      }
    }
  }

  final Map<String, MarkRecognizer> _recognizers;

  /// Return an independently disposable live Model with refreshed marks.
  Future<Model> annotateModel(Model model) async {
    final document = await model.object();
    if (document is! ModelJson) {
      throw const FormatException('Expected a Model 1.x JSON document');
    }
    final live = <int, List<CandidateText>>{};
    if (_recognizers.values.any(
      (recognizer) => recognizer.input == MarkInput.label,
    )) {
      for (final span in await model.markCandidates()) {
        (live[span.nodeId] ??= []).add((
          text: span.text,
          start: span.start,
          length: span.length,
        ));
      }
    }
    final result = await _annotate(document, live);
    for (final item
        in (document['furniture'] as List? ?? const []).cast<ModelJson>()) {
      for (final (node, _) in _blocks(item)) {
        final marks = node['marks'];
        if (marks is List && marks.isNotEmpty) {
          result[node['id'] as int] = marks
              .cast<ModelJson>()
              .map(_savedMark)
              .toList();
        }
      }
    }
    return model.withMarks(result);
  }

  /// Return a copy of parsed Model JSON with refreshed marks.
  Future<ModelJson> annotateModelJson(ModelJson document) async {
    final output = _copyJson(document) as ModelJson;
    final refreshed = await _annotate(output);
    for (final (node, _) in _blocks(output['body'] as ModelJson)) {
      if (!_textKinds.contains(node['kind'])) continue;
      final marks = refreshed[node['id']];
      if (marks == null) {
        node.remove('marks');
      } else {
        node['marks'] = [for (final mark in marks) mark.toMap()];
      }
    }
    final minor = int.parse((output['emon'] as String).substring(2));
    if (minor < 6 &&
        refreshed.values.any(
          (marks) => marks.any((mark) => mark.term != null),
        )) {
      output['emon'] = '1.6';
    } else if (refreshed.isNotEmpty &&
        const {'1.0', '1.1', '1.2'}.contains(output['emon'])) {
      output['emon'] = '1.3';
    }
    return output;
  }

  Future<Map<int, List<ModelMark>>> _annotate(
    ModelJson document, [
    Map<int, List<CandidateText>>? live,
  ]) async {
    final version = document['emon'];
    final body = document['body'];
    if (version is! String ||
        !_version.hasMatch(version) ||
        body is! ModelJson ||
        body['kind'] != 'document') {
      throw const FormatException('Expected a Model 1.x JSON document');
    }

    final initialized = await Future.wait([
      for (final entry in _recognizers.entries)
        Future<RecognizeMarks>.sync(() => entry.value.initialize(document)),
    ]);
    final providers = [
      for (final (index, entry) in _recognizers.entries.indexed)
        (
          source: entry.key,
          outputTags: entry.value.outputTags,
          input: entry.value.input,
          recognize: initialized[index],
        ),
    ];
    final profile = document['profile'];
    final results = <int, List<ModelMark>>{};
    for (final (node, path) in _blocks(body)) {
      final kind = node['kind'];
      final text = node['text'];
      final nodeId = node['id'];
      if (kind is! String || !_textKinds.contains(kind)) continue;
      if (nodeId is! int || nodeId < 0 || nodeId > 0x7fffffff) {
        throw const FormatException('Invalid Model block ID');
      }

      final marks = <ModelMark>[
        for (final existing
            in (node['marks'] as List? ?? const []).cast<ModelJson>())
          if (!_recognizers.containsKey(existing['source']))
            _savedMark(existing),
      ];
      if (text is String && text.isNotEmpty) {
        final labels = providers.any((p) => p.input == MarkInput.label)
            ? (live != null
                  ? live[nodeId] ?? const <CandidateText>[]
                  : labelsIn(
                      text,
                      textBreaks: node['textBreaks'],
                      lines: node['lines'],
                      regions: node['at'],
                      isCell: kind == 'cell',
                    ).toList())
            : const <CandidateText>[];
        final blocks = providers.any((p) => p.input == MarkInput.block)
            ? [(text: text, start: 0, length: text.runes.length)]
            : const <CandidateText>[];
        final contributions = await Future.wait([
          for (final provider in providers)
            _recognize(
              provider.input == MarkInput.block ? blocks : labels,
              nodeId: nodeId,
              kind: kind,
              path: path,
              profile: profile is String ? profile : null,
              source: provider.source,
              outputTags: provider.outputTags,
              recognize: provider.recognize,
            ),
        ]);
        for (final contribution in contributions) {
          marks.addAll(contribution);
        }
      }
      if (marks.isNotEmpty) {
        final ordered = marks.indexed.toList()
          ..sort((a, b) {
            final start = a.$2.start.compareTo(b.$2.start);
            return start == 0 ? a.$1.compareTo(b.$1) : start;
          });
        results[nodeId] = [for (final (_, mark) in ordered) mark];
      }
    }
    return results;
  }

  Future<List<ModelMark>> _recognize(
    List<CandidateText> candidates, {
    required int nodeId,
    required String kind,
    required List<int> path,
    required String? profile,
    required String source,
    required Set<String> outputTags,
    required RecognizeMarks recognize,
  }) async {
    final marks = <ModelMark>[];
    final seen = <(int, int, String)>{};
    for (final span in candidates) {
      final candidate = MarkCandidate._(
        nodeId: nodeId,
        kind: kind,
        path: path,
        profile: profile,
        candidate: span,
      );
      for (final result in await recognize(candidate)) {
        if (!outputTags.contains(result.tag)) {
          throw ArgumentError(
            'Mark recognizer $source returned an undeclared tag: ${result.tag}',
          );
        }
        final confidence = result.confidence;
        if (confidence != null &&
            (!confidence.isFinite || confidence < 0 || confidence > 1)) {
          throw RangeError('Mark confidence must be a number between 0 and 1');
        }
        final start = result.span?.start ?? 0;
        final length = result.span?.length ?? span.length;
        if (start < 0 || length < 1 || length > span.length - start) {
          throw RangeError(
            'Mark recognizer $source returned a span outside its candidate',
          );
        }
        final offset = span.start + start;
        if (!seen.add((offset, length, result.tag))) continue;
        marks.add(
          ModelMark(
            tag: result.tag,
            source: source,
            start: offset,
            length: length,
            confidence: confidence,
            term: result.term,
          ),
        );
      }
    }
    return marks;
  }
}

ModelMark _savedMark(ModelJson mark) => ModelMark(
  tag: mark['tag'] as String,
  source: mark['source'] as String,
  start: mark['start'] as int,
  length: mark['length'] as int,
  confidence: (mark['confidence'] as num?)?.toDouble(),
  term: mark['term'] as String?,
);

Iterable<(ModelJson, List<int>)> _blocks(ModelJson root) sync* {
  final pending = <(ModelJson, List<int>)>[(root, const [])];
  while (pending.isNotEmpty) {
    final (node, path) = pending.removeLast();
    yield (node, path);
    final children = node['children'] as List? ?? const [];
    for (var i = children.length - 1; i >= 0; i--) {
      pending.add((children[i] as ModelJson, List.unmodifiable([...path, i])));
    }
  }
}

Object? _copyJson(Object? value) => switch (value) {
  ModelJson map => {
    for (final entry in map.entries) entry.key: _copyJson(entry.value),
  },
  List array => [for (final element in array) _copyJson(element)],
  _ => value,
};

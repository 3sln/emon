import 'package:emon_marks/emon_marks.dart';

import 'embedding.dart';

/// Wording and an inclusive cosine cutoff for one recognition term.
final class FinancialEmbeddingTerm {
  const FinancialEmbeddingTerm({required this.text, required this.minCosine});

  final String text;
  final double minCosine;
}

/// Emit the configured tag when any include term matches and no exclude
/// term matches.
final class FinancialEmbeddingRule {
  const FinancialEmbeddingRule({
    required this.include,
    this.exclude = const [],
  });

  final List<FinancialEmbeddingTerm> include;
  final List<FinancialEmbeddingTerm> exclude;
}

typedef _EncodedTerm = ({List<double> vector, double minCosine});

List<_EncodedTerm> _encodeTerms(
  FinancialEmbedding embedding,
  List<FinancialEmbeddingTerm> terms,
  String name, {
  bool allowEmpty = true,
}) {
  if (!allowEmpty && terms.isEmpty) {
    throw ArgumentError('Expected terms for $name');
  }
  final encoded = <_EncodedTerm>[];
  for (final term in terms) {
    if (term.text.trim().isEmpty) {
      throw ArgumentError('Expected term text for $name');
    }
    if (!term.minCosine.isFinite || term.minCosine < -1 || term.minCosine > 1) {
      throw ArgumentError('Expected a cosine cutoff in [-1, 1] for $name');
    }
    final vector = embedding.embed(term.text);
    if (vector == null) throw ArgumentError('Cannot embed a term for $name');
    encoded.add((vector: vector, minCosine: term.minCosine));
  }
  return encoded;
}

bool _matches(List<double> candidate, _EncodedTerm term) {
  var similarity = 0.0;
  for (var i = 0; i < candidate.length; i++) {
    similarity += candidate[i] * term.vector[i];
  }
  return similarity.clamp(-1.0, 1.0) >= term.minCosine;
}

/// Build a label recognizer from application-owned tags and a projection.
///
/// Terms are encoded once at construction. Each label candidate is evaluated
/// independently using its text, and may emit more than one configured tag.
MarkRecognizer createFinancialEmbeddingRecognizer(
  FinancialEmbedding embedding, {
  required Map<String, FinancialEmbeddingRule> mark,
}) {
  if (mark.isEmpty) throw ArgumentError('Expected a nonempty mark map');
  final rules = [
    for (final MapEntry(key: tag, value: rule) in mark.entries)
      (
        tag: tag,
        include: _encodeTerms(
          embedding,
          rule.include,
          '$tag include',
          allowEmpty: false,
        ),
        exclude: _encodeTerms(embedding, rule.exclude, '$tag exclude'),
      ),
  ];
  return MarkRecognizer(
    outputTags: rules.map((rule) => rule.tag),
    initialize: (_) => (MarkCandidate candidate) {
      final vector = embedding.embed(candidate.text);
      if (vector == null) return const <MarkRecognition>[];
      return [
        for (final rule in rules)
          if (rule.include.any((term) => _matches(vector, term)) &&
              !rule.exclude.any((term) => _matches(vector, term)))
            MarkRecognition(tag: rule.tag),
      ];
    },
  );
}

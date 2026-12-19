import 'dart:typed_data';

import 'package:emon_marks/label_kernel.dart';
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

typedef _EncodedTerm = ({Int32List vector, double minCosine, String text});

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
    final vector = embedding.vectors(term.text, false);
    if (vector.isEmpty) throw ArgumentError('Cannot embed a term for $name');
    encoded.add((vector: vector, minCosine: term.minCosine, text: term.text));
  }
  return encoded;
}

double _score(Int32List candidate, _EncodedTerm term) =>
    labelCosine(candidate, term.vector) / 1073741824;

/// Build a label recognizer from application-owned tags and a projection.
///
/// Terms are encoded once at construction. Each label candidate is evaluated
/// independently using its text, and may emit more than one configured tag.
MarkRecognizer createFinancialEmbeddingRecognizer(
  FinancialEmbedding embedding, {
  required Map<String, FinancialEmbeddingRule> mark,
  bool ocrFold = true,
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
      final vector = embedding.vectors(candidate.text, ocrFold);
      if (vector.isEmpty) return const <MarkRecognition>[];
      final matches = <MarkRecognition>[];
      for (final rule in rules) {
        if (rule.exclude.any((term) => _score(vector, term) >= term.minCosine))
          continue;
        _EncodedTerm? nearest;
        var best = -2.0;
        for (final term in rule.include) {
          final score = _score(vector, term);
          if (score >= term.minCosine && score > best) {
            nearest = term;
            best = score;
          }
        }
        if (nearest != null) {
          matches.add(
            MarkRecognition(
              tag: rule.tag,
              confidence: best.clamp(0.0, 1.0),
              term: nearest.text,
            ),
          );
        }
      }
      return matches;
    },
  );
}

/// An opt-in financial label model for Emon documents.
library;

import 'dart:convert';
import 'src/bundled_model.dart';
import 'src/embedding.dart';

export 'src/embedding.dart' show FinancialEmbedding, loadFinancialEmbedding;
export 'src/embedding_recognizer.dart'
    show
        FinancialEmbeddingRule,
        FinancialEmbeddingTerm,
        createFinancialEmbeddingRecognizer;

/// Load and verify the embedding shipped in the optional add-on.
FinancialEmbedding loadBundledFinancialEmbedding() {
  final bundled = bundledFinancialModel;
  if (bundled == null) {
    throw StateError('This development package has no bundled embedding');
  }
  return loadFinancialEmbedding(
    manifest:
        jsonDecode(utf8.decode(base64Decode(bundled.manifest)))
            as Map<String, Object?>,
    weights: base64Decode(bundled.weights),
  );
}

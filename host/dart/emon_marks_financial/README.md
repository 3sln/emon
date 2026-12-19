# Emon financial marks for Dart and Flutter

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

The optional Dart and Flutter add-on includes the same int8 financial
embedding as the JavaScript package. Choose the tags and per-phrase cutoffs
your application needs.

```dart
import 'package:emon_marks/emon_marks.dart';
import 'package:emon_marks_financial/emon_marks_financial.dart';

final embedding = loadBundledFinancialEmbedding();
final recognizer = createFinancialEmbeddingRecognizer(
  embedding,
  mark: const {
    'receipt/total': FinancialEmbeddingRule(
      include: [FinancialEmbeddingTerm(text: 'Amount Due', minCosine: 0.8)],
      exclude: [FinancialEmbeddingTerm(text: 'Subtotal', minCosine: 0.9)],
    ),
  },
);
final annotator = MarkAnnotator(recognizers: {'financial': recognizer});
final annotated = await annotator.annotateModel(model);
final json = await annotated.json();
final html = await annotated.html();
await annotated.dispose();
```

A candidate receives each tag for which it reaches an include cutoff and stays
below every exclude cutoff. The cutoffs are illustrative. The printed text
and nearby values remain available for the application to interpret.

Use `loadFinancialEmbedding(manifest: manifest, weights: weights)` for
a separate projection artifact. The loader checks the SHA-256 of the int8
weights. Use `embedding.embed(text)` to get a unit vector, or `null`
when the text has no nonzero projection.

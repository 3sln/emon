# Emon marks for Dart and Flutter

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

`emon_marks` adds named, opt-in recognition passes to an Emon Model. Recognizers
receive text from heading, paragraph, cell, term, and definition nodes. Label input offers spans
before punctuation and structured numeric runs. The recognizer receives the
printed label text and its span.
Whole-block input lets a recognizer locate its own label or value spans. The
package accepts app-supplied recognition callbacks.

```dart
import 'package:emon_marks/emon_marks.dart';

const aliases = {'total': ['Grand total', 'Amount due']};
final annotator = MarkAnnotator(
  recognizers: {
    'merchant-labels': MarkRecognizer(
      outputTags: aliases.keys,
      initialize: (document) => (candidate) => [
        for (final entry in aliases.entries)
          if (entry.value.contains(candidate.text)) MarkRecognition(tag: entry.key),
      ],
    ),
  },
);

final marked = await annotator.annotateModel(model);
try {
  final json = await marked.json();
  final html = await marked.html();
} finally {
  await marked.dispose();
}
```

For parsed Model JSON, use `await annotator.annotateModelJson(document)`. Each
run refreshes the registered sources and preserves other sources' marks.
Each recognizer declares its own output tags and receives the Model document
once during initialization.
The original Model or JSON remains available. Offsets and lengths are Unicode
scalars. Confidence is optional and must be a calibrated number between zero
and one.

For repository tests, point `EMON_NATIVE_DIR` at a current unpacked `emon-c`
build or use the native package mechanism documented by `emon_core`.

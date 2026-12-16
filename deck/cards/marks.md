---
title: Marks
summary: Annotation passes that tag short printed labels in a Model, as evidence for an integrator or crawler.
tags: [marks, annotation, crawling, javascript, dart]
slug: marks
---

# Marks

A **mark** is a tag on a span of a block's text: "these five characters read like a *total* label". Marks are produced by an annotation pass that runs named **recognizers** over a converted Model, before you render it as JSON or HTML.

Marks are evidence, not extraction. emon's core does not decide which number is the total of a receipt or the balance of a statement. A mark says where a likely label is printed; the integrator (a crawler, an extraction rule, a person) combines it with the document structure (the table row, the cell beside it, the heading above) and neighbouring values to decide what to extract. Marks can overlap, and a label can carry several tags.

The annotation package is `@3sln/emon-marks` in JavaScript and `emon_marks` in Dart. It is opt-in and separate from the core SDK. The opt-in [financial marks](?c=financial-marks) add-on supplies a learned recognizer for financial labels, with packages for every SDK.

## How it fits together

1. **Candidates.** The pass walks every `heading`, `paragraph`, `cell`, `term` and `definition` with text. For each, it proposes short runs of printed words as candidates. A run ends at a line or layout break (the Model's `textBreaks`), the start of a printed line that does not continue a wrap (with `detail: lines`), a wide gap, strong punctuation (`:`, `=`, `|`, `;`, `,`, ...), a currency symbol, or a value (digits with their separators). Nothing has to follow a run, so a caption is a candidate whether or not an amount is printed after it. Digits glued to letters stay in the word, so OCR misreads such as `T0TAL` and codes such as `TID3287` are not split. The span finder is the core's, the same on every host: `Model.markCandidates()` (`mark_candidates` in Rust, `MarkCandidates` in Go and C#, `emon_model_mark_candidates` in C) gives a live Model's candidates, and the pass uses them when it is given a live Model.
2. **Prose is skipped.** A candidate has at most 6 words and 48 scalars, and a block that reads like prose (a run of more than 10 words, or many words and few values) yields no candidates. Marks target short labels, not text embedded in paragraphs.
3. **Recognizers** receive each candidate (its text, span, node id, kind, path and the document `profile`) and return zero or more tags, optionally with a calibrated `confidence` from 0 to 1 and a subspan. A recognizer that declares `input: 'block'` receives whole blocks instead and finds its own spans.
4. **Marks** are written to the block's `marks` array with the tag, the recognizer's name as `source`, and `start` and `length` in Unicode scalars. The Model version becomes `1.3`. A rerun replaces only the marks of the recognizers it runs; marks from other sources are kept.

## annotate()

```js
import { annotate, createOcrMarkRecognizer } from '@3sln/emon-marks';

const annotated = await annotate(model, {
  recognizers: {
    literals: createOcrMarkRecognizer({ payable: ['Amount Due', 'Grand Total'] }),
  },
});
const html = annotated.html();
annotated.dispose();
```

`annotate` accepts a live Model (it returns a new live Model) or parsed Model JSON (it returns an annotated copy). The keys of `recognizers` are the source names recorded in the output.

## createOcrMarkRecognizer

A literal recognizer: a map from tag to the label wordings that should receive it. Text is compared after NFKC, lowercasing and dropping punctuation. Besides exact matches it accepts **one conservative OCR edit** for labels of five letters or more: a common confusion (`0`/`o`, `1`/`i`, `1`/`l`, `5`/`s`, `8`/`b`, `rn`/`m`, `vv`/`w`, `cl`/`d`, `l`/`i`) or one missing or extra space. So with `Total Due` and `Grand Total` configured, `T0TAL DUE` and `Grandtotal` match. When a wording matches more than one tag, it emits none.

## Custom recognizers

A recognizer is an object with the tags it may emit and an `initialize` function, called once per pass with the Model JSON, that returns the per-candidate function:

```js
const dates = {
  outputTags: ['receipt.date'],
  initialize(document) {
    return ({ text }) => /^(date|datum|fecha)$/i.test(text) ? [{ tag: 'receipt.date' }] : [];
  },
};

const marked = await annotate(model, { recognizers: { dates } });
```

The pass checks every result: an undeclared tag, a confidence outside 0..1, or a span outside the candidate is an error. The TypeScript types (`MarkRecognizer`, `MarkCandidate`, `MarkRecognition`, `ModelMark`) ship in `index.d.ts`.

## Dart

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
```

For parsed JSON, use `annotator.annotateModelJson(document)`.

## In the HTML and JSON

JSON stores marks on their blocks; HTML writes the same records as JSON in a `data-emon-marks` attribute on the corresponding element. See [The Model](?c=model) for the `marks` and `textBreaks` fields, and the live [financial marks demo](?c=demos/financial-marks).

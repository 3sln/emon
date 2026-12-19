# Emon marks

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

Run named recognizers on an Emon Model before rendering JSON or HTML.
Configure each recognizer when creating it. The annotation pass initializes it
with the Model and checks its emitted tags against its declared output tags.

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

The same function accepts parsed Emon Model JSON and returns an annotated
copy. You can register your own recognizers or use the separate financial
marks package for learned financial label recognition.

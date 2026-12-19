# Emon financial marks for C

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../../docs/interpretation.md) for the current approach.

The optional static add-on links beside the Emon C library. Include
`emon_financial_marks.h` and supply your own tags and term cutoffs.

```c
const emon_financial_term terms[] = {
    {.tag = "receipt/total", .text = "Amount Due", .min_cosine = 0.8, .exclude = 0},
    {.tag = "receipt/total", .text = "Subtotal", .min_cosine = 0.9, .exclude = 1},
};
emon_financial_error error;
emon_financial_recognizer *recognizer = NULL;
int result = emon_financial_create_default("financial", terms,
    sizeof(terms) / sizeof(*terms), &recognizer, &error);
if (result == 0) {
    emon_model *annotated = NULL;
    result = emon_financial_annotate(recognizer, model, &annotated, &error);
    if (result == 0) {
        /* Serialize annotated as HTML or JSON through the core SDK. */
        emon_free_model(annotated);
    }
    emon_financial_free(recognizer);
}
```

Each tag needs an include term. A label receives the tag if an include term
reaches its cutoff and every exclude term stays below its cutoff. A label can
receive multiple tags. The cutoffs here illustrate the API.

The constructor owns the model and configuration it uses, so the caller can
release its inputs afterward. Pass manifest and weight byte spans to
`emon_financial_create` to use a separate verified projection. An annotation
returns a new Model, refreshes only the selected source, and preserves
existing marks from other sources.

Build a local archive and install it beside the matching core C archive.

```sh
bb package --host c-marks --financial-pack /path/to/embedding --check --require-all
```

For MSVC archives, link the Rust system libraries listed in
`lib/native-static-libs.txt`. On macOS and Linux the package consumer check
shows the system libraries used for linking.

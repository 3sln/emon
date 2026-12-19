#ifndef EMON_FINANCIAL_MARKS_H
#define EMON_FINANCIAL_MARKS_H

#include "emon.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct emon_financial_recognizer emon_financial_recognizer;

/* Every term has its own inclusive cosine cutoff in [-1, 1].
 * Set exclude to 0 for an include term and 1 for an exclude term. */
typedef struct emon_financial_term {
    const char *tag;
    const char *text;
    double min_cosine;
    int exclude;
} emon_financial_term;

#define EMON_FINANCIAL_ERR_USAGE     1
#define EMON_FINANCIAL_ERR_PACK      2
#define EMON_FINANCIAL_ERR_MODEL     3
#define EMON_FINANCIAL_ERR_INTERNAL  4

typedef struct emon_financial_error {
    int code;                /* zero on success */
    char message[512];       /* NUL-terminated UTF-8, storage supplied by caller */
} emon_financial_error;

/* Return 0 or the negative error code. Error storage is optional and overwritten on each call.
 * A supplied output slot is set to NULL on failure. Inputs are borrowed for the call.
 * Pass the embedding's manifest.json and weights.i8 as byte spans.
 * Each tag needs at least one include term. A tag applies when any include
 * cutoff is reached and no exclude cutoff is reached.
 * NULL source selects "financial". Tags and source follow the core Model mark identifier grammar. */
int emon_financial_create(const uint8_t *manifest, size_t manifest_len,
    const uint8_t *weights, size_t weights_len, const char *source,
    const emon_financial_term *terms, size_t n, emon_financial_recognizer **out,
    emon_financial_error *err);

/* Use the embedding included in the add-on archive. */
int emon_financial_create_default(const char *source, const emon_financial_term *terms,
    size_t n, emon_financial_recognizer **out, emon_financial_error *err);

/* Select OCR scoring variants explicitly. The original constructors enable them. */
int emon_financial_create_with_ocr_fold(const uint8_t *manifest, size_t manifest_len,
    const uint8_t *weights, size_t weights_len, const char *source,
    const emon_financial_term *terms, size_t n, int ocr_fold, emon_financial_recognizer **out,
    emon_financial_error *err);
int emon_financial_create_default_with_ocr_fold(const char *source, const emon_financial_term *terms,
    size_t n, int ocr_fold, emon_financial_recognizer **out, emon_financial_error *err);

/* Discover printed labels and fork the live Model. Refresh this source's body marks and retain
 * existing marks from other sources. Free *out independently with emon_free_model. */
int emon_financial_annotate(const emon_financial_recognizer *recognizer, const emon_model *model,
    emon_model **out, emon_financial_error *err);

void emon_financial_free(emon_financial_recognizer *recognizer); /* NULL is allowed */

#ifdef __cplusplus
}
#endif

#endif

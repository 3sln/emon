#include "emon_financial_marks.h"

#include <float.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct file_bytes {
    uint8_t *data;
    size_t len;
} file_bytes;

static void check(int ok, const char *message) {
    if (!ok) {
        fprintf(stderr, "%s\n", message);
        exit(EXIT_FAILURE);
    }
}

static file_bytes read_bytes(const char *path) {
    FILE *f = fopen(path, "rb");
    if (!f) {
        perror(path);
        exit(EXIT_FAILURE);
    }
    check(fseek(f, 0, SEEK_END) == 0, "could not size fixture");
    long end = ftell(f);
    check(end > 0 && fseek(f, 0, SEEK_SET) == 0, "invalid fixture size");
    uint8_t *data = malloc((size_t)end);
    check(data != NULL && fread(data, 1, (size_t)end, f) == (size_t)end, "could not read fixture");
    check(fclose(f) == 0, "could not close fixture");
    return (file_bytes){data, (size_t)end};
}

static int contains(const emon_buf *buf, const char *needle) {
    return buf->data && strstr((const char *)buf->data, needle) != NULL;
}

static int same(const emon_buf *a, const emon_buf *b) {
    return a->len == b->len && (!a->len || memcmp(a->data, b->data, a->len) == 0);
}

static void explicit_pack(const char *manifest_path, const char *weights_path,
                          const emon_financial_term *terms, size_t term_count) {
    file_bytes manifest = read_bytes(manifest_path);
    file_bytes weights = read_bytes(weights_path);
    emon_financial_error err;
    emon_financial_recognizer *recognizer = NULL;
    check(emon_financial_create(manifest.data, manifest.len, weights.data, weights.len, "finance/c\n",
        terms, term_count, &recognizer, &err) == -EMON_FINANCIAL_ERR_USAGE && !recognizer,
        "invalid source was accepted");
    weights.data[weights.len - 1] ^= 1;
    check(emon_financial_create(manifest.data, manifest.len, weights.data, weights.len, "finance/c",
        terms, term_count, &recognizer, &err) == -EMON_FINANCIAL_ERR_PACK && !recognizer && err.message[0],
        "bad fingerprint was accepted");
    weights.data[weights.len - 1] ^= 1;
    check(emon_financial_create(manifest.data, manifest.len, weights.data, weights.len, "finance/c",
        terms, term_count, &recognizer, &err) == 0 && recognizer && err.code == 0 && !err.message[0],
        err.message);
    emon_financial_free(recognizer);
    const emon_financial_term invalid[] = {{"excluded", "Invoice", 0.95, 1}};
    check(emon_financial_create(manifest.data, manifest.len, weights.data, weights.len,
        NULL, invalid, 1, &recognizer, &err) == -EMON_FINANCIAL_ERR_USAGE && !recognizer,
        "a tag without an include term was accepted");
    free(manifest.data);
    free(weights.data);
}

static void label_fixture(const char *path) {
    if (!path) return;
    FILE *fixture = fopen(path, "r");
    check(fixture != NULL, "cannot read shared label fixture");
    const char key[] = "L|54 30 54 41 4c|";
    char line[8192];
    int found = 0;
    while (fgets(line, sizeof(line), fixture)) {
        if (strncmp(line, key, sizeof(key) - 1) != 0) continue;
        int32_t expected[3], actual[3];
        check(sscanf(strrchr(line, '|') + 1, "%" SCNd32 " %" SCNd32 " %" SCNd32,
            &expected[0], &expected[1], &expected[2]) == 3, "invalid shared Q30 fixture");
        const uint8_t weights[] = "Ph9ghF8$Q@up9&+J(]~A)8Z=";
        const int32_t params[] = {16777216, 0, 8388608, -4194304, 12582912, 2097152};
        check(emon_label_vectors((const uint8_t *)"T0TAL", 5, 8, weights, sizeof(weights) - 1,
            params, sizeof(params) / sizeof(params[0]), 0, actual, 3) == 3
            && memcmp(actual, expected, sizeof(expected)) == 0, "C label kernel differs from the shared fixture");
        found = 1;
        break;
    }
    fclose(fixture);
    check(found, "shared label fixture did not contain T0TAL");
}

int main(int argc, char **argv) {
    label_fixture(getenv("EMON_LABEL_FIXTURE"));
    check(argc == 2 || argc == 4, "usage: live [MANIFEST WEIGHTS] INVOICE");
    file_bytes pdf = read_bytes(argv[argc - 1]);
    const emon_financial_term terms[] = {
        {"invoice", "Invoice", 0.95, 0},
        {"heading", "Invoice", 0.95, 0},
        {"excluded", "Invoice", 0.95, 0},
        {"excluded", "Invoice", 0.95, 1},
        {"date", "Date", 0.95, 0},
    };
    const size_t term_count = sizeof(terms) / sizeof(*terms);
    if (argc == 4) {
        explicit_pack(argv[1], argv[2], terms, term_count);
    }
    emon_financial_error err;
    emon_error core = {0};
    emon_financial_recognizer *recognizer = NULL;
    check(emon_financial_create_default("finance/c", terms, term_count, &recognizer, &err)
        == 0 && recognizer && err.code == 0 && !err.message[0], err.message);

    const emon_input input = {.data = pdf.data, .len = pdf.len};
    emon_model *original = NULL;
    int rc = emon_convert(&input, "ocr=0", NULL, &original, &core);
    check(rc == 0 && original, core.message ? core.message : "conversion failed");
    free(pdf.data);
    emon_free_error(&core);

    emon_buf before = {0};
    check(emon_model_json(original, 0, &before, NULL) == 0 && !contains(&before, "\"marks\":"), "unexpected original marks");
    const emon_mark marks[] = {
        {.node_id = 3, .start = 0, .length = 7, .tag = "review", .source = "external/review",
            .confidence = 0.875, .has_confidence = 1},
        {.node_id = 3, .start = 0, .length = 7, .tag = "precise", .source = "external/review",
            .confidence = DBL_TRUE_MIN, .has_confidence = 1},
        {.node_id = 3, .start = 0, .length = 7, .tag = "stale", .source = "finance/c"},
    };
    emon_model *previous = NULL;
    check(emon_model_with_marks(original, marks, sizeof(marks) / sizeof(*marks), &previous, NULL) == 0 && previous,
        "could not set input marks");
    emon_model *marked = previous;
    check(emon_financial_annotate(NULL, previous, &marked, &err) == -EMON_FINANCIAL_ERR_USAGE && !marked,
        "invalid annotator did not clear output");
    check(emon_financial_annotate(recognizer, previous, &marked, &err) == 0 && marked, err.message);
    emon_model *repeated = NULL;
    check(emon_financial_annotate(recognizer, marked, &repeated, &err) == 0 && repeated, err.message);
    emon_financial_free(recognizer);

    emon_buf after = {0}, previous_json = {0};
    check(emon_model_json(original, 0, &after, NULL) == 0 && same(&before, &after), "the original Model changed");
    check(emon_model_json(previous, 0, &previous_json, NULL) == 0 && contains(&previous_json, "\"tag\":\"stale\""),
        "the input Model changed");
    emon_free_buf(&before);
    emon_free_buf(&after);
    emon_free_buf(&previous_json);
    emon_free_model(previous);
    emon_free_model(original);

    emon_buf json = {0}, html = {0}, repeated_json = {0};
    check(emon_model_json(marked, 0, &json, NULL) == 0 && contains(&json, "\"emon\":\"1.6\"")
        && contains(&json, "\"term\":\"Invoice\"")
        && contains(&json, "\"tag\":\"invoice\",\"source\":\"finance/c\",\"start\":0,\"length\":7")
        && contains(&json, "\"tag\":\"date\",\"source\":\"finance/c\",\"start\":0,\"length\":4")
        && contains(&json, "\"tag\":\"review\",\"source\":\"external/review\",\"start\":0,\"length\":7,\"confidence\":0.875")
        && contains(&json, "\"tag\":\"heading\",\"source\":\"finance/c\",\"start\":0,\"length\":7")
        && !contains(&json, "\"tag\":\"excluded\"")
        && !contains(&json, "\"tag\":\"stale\""), "marked JSON does not reflect refreshed and retained marks");
    char tiny[512];
    int len = snprintf(tiny, sizeof(tiny),
        "\"tag\":\"precise\",\"source\":\"external/review\",\"start\":0,\"length\":7,\"confidence\":0.%0323d5", 0);
    check(len > 0 && (size_t)len < sizeof(tiny) && contains(&json, tiny), "tiny retained confidence lost precision");
    check(emon_model_html(marked, "ids", &html, NULL) == 0
        && contains(&html, "id=\"emon-3\" data-emon-marks=\"[{&quot;tag&quot;:&quot;review&quot;")
        && contains(&html, "&quot;tag&quot;:&quot;invoice&quot;,&quot;source&quot;:&quot;finance/c&quot;")
        && contains(&html, ">INVOICE</h1>"), "marked HTML lost text, ids, or marks");
    check(emon_model_json(repeated, 0, &repeated_json, NULL) == 0 && same(&json, &repeated_json), "rerun duplicated or changed marks");

    emon_free_buf(&json);
    emon_free_buf(&html);
    emon_free_buf(&repeated_json);
    emon_free_model(marked);
    emon_free_model(repeated);
    puts("Live C financial marks passed");
    return EXIT_SUCCESS;
}

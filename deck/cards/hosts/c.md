---
title: C
summary: libemon and emon.h, the Rust host behind a C ABI; OCR engines as adapter libraries, pdfium and model packs in the archive.
tags: [hosts, c]
slug: hosts/c
---

# emon for C

`libemon` and its header [`emon.h`](https://github.com/3sln/emon/blob/main/host/c/include/emon.h): the Rust host behind a C
ABI. OCR engines are not in it: they are **adapters** behind a second header,
[`emon_adapter.h`](https://github.com/3sln/emon/blob/main/host/c/include/emon_adapter.h), registered in an `emon_engines`
that you give to the conversion calls. Get `emon-c-0.0.0-dev-<triple>.tar.gz` from the
[GitHub releases](https://github.com/3sln/emon/releases):

```text
include/emon.h
include/emon_adapter.h             the adapter ABI (version 1)
lib/libemon.dylib | .so | .dll     the core library: no Tesseract, no Leptonica
lib/libemon.a                      the static core library (desktop)
lib/libpdfium.dylib | .so          pdfium, loaded at run time
lib/emon/adapters/libemon_ocr_tesseract.dylib | .so | emon_ocr_tesseract.dll
                                   Tesseract 5.5.3 and Leptonica, as an adapter library
share/emon/packs/tess-fast-eng/eng.traineddata
share/emon/packs/tess-osd/osd.traineddata
                                   the English and orientation model packs
```

Link with `-I include -L lib -lemon` (and `-Wl,-rpath,<lib dir>` to run it in place). The core library needs no C++
runtime: only `-lpthread -ldl -lm` on Linux for the static one, `-framework Security -framework CoreFoundation -liconv -lm`
on macOS. C11; the header is C++ safe. On Windows (x64, 10 or newer) the library uses the static C runtime (`/MT`); build a
program that links the static library with `/MT` too.

## First conversion

```c
/* pdf, len: the document's bytes (emon copies them) */
emon_input in = {0};
in.data = pdf;
in.len = len;
emon_buf html = {0};
emon_error err = {0};
if (emon_convert_html(&in, NULL, NULL, NULL, &html, &err) < 0) {
    fprintf(stderr, "%s: %s\n", err.name, err.message);
    emon_free_error(&err);
    return 1;
}
FILE *out = fopen("report.html", "wb");
fwrite(html.data, 1, html.len, out); /* html.data[html.len] is a NUL */
fclose(out);
emon_free_buf(&html);
```

## Reading and interpretation

Use `EMON_OPEN_READING` with `emon_open` and the usual step loop. At
`EMON_DONE`, choose `emon_finish_reading` for normalized words or
`emon_finish_resolution` for the document and index. Close the session
and release the JSON buffer with `emon_free_buf`. A custom renderer can
query `emon_render_overlay` for confirmed watermark ranges.

For PDF text alone, `emon_resolve_pdf` accepts up to 16 MiB.
`emon_interpret_ocr` accepts normalized observations in the format in
`emon.h`. Interpretation takes a compiled dictionary and an optional
locale hint. Pass UTF-8 strings terminated by NUL.

## The shape of the API

| You | C |
|---|---|
| give a document | `emon_input`: `data`/`len` (copied), or `source`, a lazy `emon_source` (`length` and a `read_at(ctx, offset, buf, len)` callback, called on emon's worker thread); `password`/`password_len` |
| say what to do | the `options` argument, `key=value` lines separated by LF, `NULL` for defaults ([options](?c=options)); `emon_check_options` validates a text; `emon_is_option_key` asks about a name |
| convert | one-shot: `emon_convert` (a Model handle), `emon_convert_json`, `emon_convert_html`, `emon_intake` (stage 0 alone); or the step API: `emon_open`, `emon_step`, `emon_provide`, `emon_finish` |
| read the result | `emon_model_json`, `emon_model_html` (a comma list of HTML words), `emon_model_evidence`, `emon_model_stats`, `emon_model_asset_count` / `_info` / `_bytes`. The Model is given as JSON, HTML and assets ([model](?c=model)) |
| route on a failure | every function answers 0 (or a positive status) or `-code` and fills the `emon_error` you pass: `code` is a category (`EMON_ERR_*`), `name` the stable name, `message` the sentence. Start it zeroed; `emon_free_error` it |
| free | emon allocates, you free with the matching `emon_free_*`. An `emon_buf` has a NUL after its `len` bytes |

A panic inside emon is the error `internal`; it never crosses the boundary. A handle (`emon_session`, `emon_model`) is used
by one thread at a time. The engine works on its own 32 MiB-stack thread.

## A tour

```c
/* pdf, len: the document's bytes */
printf("emon %s, native ports: %u\n", emon_version(), emon_capabilities());

/* One text says what to do, limits included (docs/options.md). */
const char *options = "ocr=0\nlimit.pages=500";
emon_error err = {0};
if (emon_check_options(options, &err) < 0) {
    fprintf(stderr, "bad options: %s\n", err.message);
    emon_free_error(&err);
    return 2;
}

emon_input in = {0};
in.data = pdf;
in.len = len;

/* Stage 0 alone is cheap: "pdf 1.4 pages=3 encrypted=false bytes=1234". */
emon_buf line = {0};
if (emon_intake(&in, options, &line, &err) == 0) {
    printf("%s\n", (const char *)line.data);
    emon_free_buf(&line);
}

emon_model *model = NULL;
if (emon_convert(&in, options, NULL, &model, &err) < 0) {
    /* err.name is the stable name to route on, err.code its category */
    fprintf(stderr, "%s (%s): %s\n", err.name, emon_error_category(err.code), err.message);
    emon_free_error(&err);
    return 1;
}
emon_buf json = {0};
if (emon_model_json(model, 0, &json, &err) == 0) {
    printf("%zu bytes of JSON, %d assets\n", json.len, emon_model_asset_count(model));
    emon_free_buf(&json);
}
emon_free_model(model);
```

## Scans: engines, adapters and packs

`emon_engines_defaults` registers what sits next to the library, as the archive lays it out: adapters in
`lib/emon/adapters/`, packs in `share/emon/packs/`, pdfium in `lib/` (`$EMON_PDFIUM_LIB`, `$EMON_ADAPTER_DIR` and
`$EMON_MODELS` name others). Finding nothing is not an error: a core-only library converts born-digital documents and
leaves scans unread. `emon_engines_defaults_for(engines, options, &err)` skips the bundled Tesseract adapter when the
options select no Tesseract role (for example `ocr-engines=ppocr-alone`).

```c
/* pdf, len: a scanned document's bytes */
emon_error err = {0};
/* The turnkey engines: what is next to the library. pdfium (lib/libpdfium.*), the adapter libraries (lib/emon/adapters/: Tesseract) and the
   packs (share/emon/packs/: English and orientation), found as the archive lays them out; $EMON_PDFIUM_LIB, $EMON_ADAPTER_DIR and $EMON_MODELS name others. */
emon_engines *engines = NULL;
if (emon_engines_new(&engines, &err) < 0 || emon_engines_defaults(engines, &err) < 0) {
    fprintf(stderr, "%s: %s\n", err.name, err.message);
    emon_free_error(&err);
    return 1;
}
if (!(emon_capabilities() & EMON_CAP_PDFIUM)) {
    fprintf(stderr, "pdfium was not found next to the library\n");
    return 1;
}

emon_input in = {0};
in.data = pdf;
in.len = len;
emon_buf html = {0};
if (emon_convert_html(&in, NULL, engines, NULL, &html, &err) < 0) { /* the engines: pdfium draws, the Tesseract adapter reads */
    fprintf(stderr, "%s: %s\n", err.name, err.message);
    emon_free_error(&err);
    return 1;
}
FILE *out = fopen("scan.html", "wb");
fwrite(html.data, 1, html.len, out);
fclose(out);
emon_free_buf(&html);
emon_engines_free(engines);
```

- **Registration fails at registration**, with a name: `adapter-abi-unsupported`, `adapter-runtime-missing`,
  `adapter-open-failed`, `adapter-remote-refused`, `pack-dir-missing`. A reading that breaks what its adapter declared is
  `ocr-adapter-invalid` (reported as `fulfil-failed`) and fails the conversion.
- **Packs are always verified** against the catalogue's SHA-256 and size. A missing pack leaves the page unread with
  `pack-missing:<id>`. Set the directory and mode with `emon_engines_packs(engines, dir, mode, &err)`
  (`EMON_PACKS_NEVER`, `EMON_PACKS_CACHE`, `EMON_PACKS_AUTO`); the library has no HTTP client, so answer
  `emon_on_pack_needed` with `EMON_PACK_PROVIDE` from your own download or assets. `EMON_OFFLINE=1` beats mode and hook.
- `emon_engines_describe` lists every engine and its state as JSON; `emon_prepare(engines, options, &json, &err)` says
  which packs a conversion needs, with a `verdict` (`ready`, `partial`, `downloadable`, `blocked`).
- **Platform OCR**: macOS and iOS archives add `libemon_ocr_vision.dylib` (Apple Vision), used only with
  `ocr-engine=apple-vision`; on Windows `emon_ocr_winocr.dll` (`ocr-engine=windows-media-ocr`). See [OCR](?c=ocr).
- Your own adapter is one struct of callbacks (`describe`, `supports`, `read` or `start`/`complete`, `close`), registered
  with `emon_engines_add_ocr`. A full registry walk-through is
  [docs/snippets/c/engines.c](https://github.com/3sln/emon/blob/main/docs/snippets/c/engines.c).

## The step API

`emon_open` / `emon_step` / `emon_provide` / `emon_finish` is an inverted loop for a caller that owns the byte source (a
range reader, an object store). The engine never calls out: `emon_step` returns `EMON_NEED_BYTES` (ranges to read and
`emon_provide`), `EMON_NEED_REQUESTS` (ports you owe only with `js-ocr=1` / `js-render=1`) or `EMON_WAITING` (an async
adapter is working; block in `emon_wait`). Given engines, it answers their OCR requests itself. See
[docs/snippets/c/session.c](https://github.com/3sln/emon/blob/main/docs/snippets/c/session.c).

## Limits and caveats

- Limits: `limit.NAME` options, or `EMON_LIMIT_*` for the process (the option wins). `parallel=N` spreads the one-shot
  calls over N worker threads; output bytes are the serial run's.
- `emon_capabilities()` reports `EMON_CAP_PDFIUM` and `EMON_CAP_CODECS`; OCR is not a bit, ask `emon_engines_describe`.
- **Android and iOS** archives (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`,
  `aarch64-apple-ios`, `aarch64-apple-ios-sim`) carry the shared library only, no `libemon.a`. Android needs API 24+ and
  the libraries are 16 KB page aligned; iOS needs 13.0+, and pdfium needs 17.0+ (on older devices born-digital conversion
  still works). The [Dart](?c=hosts/dart) packages bundle these.
- Record and replay: `record=1`, `emon_transcript`, `emon_replay_file`; a transcript replays on any host to the same bytes.

## Full reference

The full API index is in [docs/hosts/c.md](https://github.com/3sln/emon/blob/main/docs/hosts/c.md). Other hosts:
[hosts](?c=hosts).

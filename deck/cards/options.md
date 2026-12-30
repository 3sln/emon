---
title: Options, limits and errors
summary: The key=value option text every host shares, the named limits, and the stable error names.
tags: [options, reference, errors, limits]
slug: options
---

# Options, limits and errors

Every host takes what a conversion should do in the same words. One text says it: each line is `KEY=VALUE`, split at the first `=`; the last line that sets a key wins (except `limit.NAME` and `producer.NAME`, which accumulate). An unknown key, an out-of-range value or a word not in the list is refused with a sentence. The text is parsed by the engine itself, the same code in every host.

The complete tables are generated from `api/surface.edn` and `kin/config.kin` and live in [docs/options.md](https://github.com/3sln/emon/blob/main/docs/options.md). This card covers the ones you will reach for.

| Host | How the text gets in |
|---|---|
| CLI | `key=value` arguments of `emon convert`, and flags for the common ones ([CLI](?c=cli)) |
| Rust | `emon::parse_options(text)`, or fill `Options` and `Config` by hand |
| Go | `emon.ParseOptions(text)`, or `emon.DefaultOptions()` and `emon.DefaultConfig()` |
| Java | `Options.parse(text)`, or `Options.defaults()` and `Options.Config.defaults()` |
| C# | `Options.Parse(text)`, or `Options.Defaults()` and `Options.Config.Defaults()` |
| JavaScript | an options object with camelCase names (`assetDpi`, `ocrScope`, `limits: { pages: 50 }`); no `parallel` |
| C | the `options` argument of every call, lines separated by LF |
| babashka pod | the second argument of `emon/convert` |

## Common options

| Key | Values (default) | What it does |
|---|---|---|
| `ocr` | integer 0–4 (2) | Use integer OCR effort from `0` to `4`. Level `0` skips OCR. Level `1` reads scans and dominant images. The default `2` also checks substantial images and weak or hidden text. Level `3` includes smaller images, uncertain fonts and potential outlined text. Level `4` also checks healthy digital text. |
| `ocr-scope` | `witness`, `full` (`full`) | What `ocr=4` reads of a born-digital page. `witness` reads a few lines of each font as witnesses, a fraction of the time, escalating to `full` when they disagree. |
| `ocr-engine` | `tesseract`, `apple-vision`, `windows-media-ocr`, `mlkit-text`, `ppocr` (`tesseract`) | The OCR port to use. See [OCR engines](?c=ocr). |
| `ocr-readings` | `disagree`, `all`, `off` (`disagree`) | Where two engines disagree, whether the Model records every reading as a `variant`. |
| `assets` | `none`, `images`, `figures` (`none`) | Pixels for figures, seals and signatures. `figures` crops from a render and needs a renderer. |
| `asset-dpi` | integer (`150`) | Resolution of the renders cropped for `assets=figures`. |
| `furniture` | `policy`, `keep`, `drop` (`policy`) | Running headers, footers and page numbers: `policy` drops redundant text and keeps the rest outside the body. `keep` leaves it in the body. `drop` removes it and records it in the ledger. |
| `capture` | `auto`, `scan`, `photos` (`auto`) | For raster pages: `auto` checks consecutive images for overlap and clipped text, so overlapping photos of a long receipt are joined. |
| `locale` | BCP 47 tag | A language hint, written to `settings.locale`. |
| `parallel` | integer (`1`) | Workers one conversion may spread fulfilment over. The Model is byte-identical at any N. |
| `record` | `1` or `0` (`0`) | Keep a transcript of the port answers so the conversion can be replayed without the ports. |
| `limit.NAME` | `limit.NAME=N` | Set a named limit for this conversion (`limit.pages=50`). |

A password is not an option: it travels with its input and is never written to a Model, evidence dump or transcript.

## Limits

Every bound on hostile input has a name, a default and a range. Set one per conversion with `limit.NAME=N`, or, in the native hosts, per process with `EMON_LIMIT_` and the name in capitals (`EMON_LIMIT_PAGES=50`). An option beats the environment, which beats the default.

Reaching a bound is one of two things. A **breach** ends the conversion with an error named after the limit (`input-bytes`, `pages`, `objects`, `pixels`, `stream-bytes`, `total-bytes`, `operators`, `ocr-requests`, `stage-ms`). A **budget** only stops that piece of work: a footnote past `limit.note-bodies` is dropped, a form nested past `limit.form-depth` is skipped with a warning, and the conversion goes on.

## Errors

A failed conversion has a **name** that does not change between releases and hosts: route on the name, not the sentence. The C library also groups names in numbered categories; other hosts carry the same names under their own types (an enum or variant in Rust, Go, Java and C#, `error.code` in JavaScript, `ex-data` in the pod).

| Name | Meaning |
|---|---|
| `usage` | A bad argument or option text. |
| `no-input` | Nothing was given to convert. |
| a limit's name | A named limit was reached. |
| `password-required`, `password-incorrect` | The PDF is encrypted and the password is missing or wrong. |
| `encryption-unsupported` | A security handler emon does not read. |
| `unsupported-format` | Not a PDF, PNG, JPEG or TIFF. |
| `no-startxref`, `bad-xref`, `no-root`, `no-pages`, `undecodable`, `unsupported-image`, ... | A damaged PDF or an undecodable image. |
| `source-changed`, `io` | The byte source returned fewer bytes than promised, or its read failed. |
| `unsupported` | Specified, not implemented. |
| `transcript-miss`, ... | Plan/fulfil loop errors, met in replays and with custom ports. |
| `internal` | A bug, never the document's fault. Please [report it](https://github.com/3sln/emon/issues). |

## HTML options

The HTML writer's default is clean HTML: no ids, no geometry, policy furniture, page milestones on. Opt in with words such as `ids`, `geometry` (`data-emon-at`), `confidence=N` (`data-emon-conf` below N), `pretty`, `ledger` (dropped items as inert `<template>`s), `drop-furniture`, `readings`, and `assets=inline|external|omit` with `prefix=`. In the language hosts they are fields of the HTML options (`HtmlOptions`, `Options.Html`).

## Outputs and multi-photo inputs

Outputs are `html`, `json` (compact or indented), `intake` (format, version, page count, encryption and size only; cheap) and `evidence` (with `keep-evidence=1`, a debugging aid).

To convert several photos as one document, use Rust `Input::images`, Go `ImagesInput`, Java `Input.images`, C# `Input.Images`, Dart `EmonInput.images`, C `emon_convert_images`, an array of inputs in JavaScript, or an `:images` vector in the pod. Supply photos in upload order: emon never reorders them, compares only consecutive ones, and keeps both copies of an uncertain overlap (`possible-duplicate` in evidence).

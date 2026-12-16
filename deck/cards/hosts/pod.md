---
title: babashka pod
summary: emon-pod, the Rust host as a babashka pod; EDN in and out, with pdfium, Tesseract and English models in the archive.
tags: [hosts, pod, babashka, clojure]
slug: hosts/pod
---

# emon as a babashka pod

`emon-pod` is the Rust host as a [babashka pod](https://github.com/babashka/pods): babashka starts it, talks to it over
stdin and stdout, and the namespace `emon` appears in your script. Arguments and results are EDN.

Get `emon-pod-0.0.0-dev-<triple>.tar.gz` from the [GitHub releases](https://github.com/3sln/emon/releases) and put
`emon-pod` on your `PATH` (or give `pods/load-pod` its path). The archive holds the whole pipeline:

```text
emon-pod                           the pod (Tesseract 5.5.3 and Leptonica are linked into it)
lib/libpdfium.dylib | .so          pdfium (chromium/8076), loaded at run time
share/emon/tessdata/               the English and orientation models (eng, osd)
```

Keep the archive's directories together and nothing needs to be set.

## First conversion

```clojure
(require '[babashka.pods :as pods])

(pods/load-pod "emon-pod") ; found on the PATH; or give the path to the binary
(spit "report.html" (:html (emon/convert "report.pdf")))
```

`(emon/convert "report.pdf")` reads the file lazily, a chunk at a time, and returns a map; `:html` is the HTML.

## The vars

| Var | |
|---|---|
| `(emon/convert INPUT [OPTIONS [SPEC]])` | convert one document or image |
| `(emon/intake INPUT [OPTIONS])` | stage 0 alone: `{:format :version :pages :encrypted :bytes}` |
| `(emon/check-options OPTIONS)` | `true`, or an error carrying the engine's sentence |
| `(emon/option-key? NAME)` | whether `NAME` is a key of the options grammar |
| `(emon/capabilities)` | `{:version :pdfium :tesseract :codecs}` |

`INPUT` is a path string (read lazily), or a map `{:path P}` or `{:bytes BASE64}` with an optional `:password` (a pod carries
EDN, so bytes travel as base64). `OPTIONS` is the `key=value` text of [options](?c=options), lines separated by `\n`, or
`nil`.

`SPEC` says what to return; the default is `{:model :json :html true :assets :bytes}`, and a value you list gives back only
that:

| Key | Values |
|---|---|
| `:model` | `:json`, `:json-pretty`, or `:edn` (the [Model](?c=model) as EDN data, with keywords for names) |
| `:html` | `true` (clean HTML), or a string of HTML words: `"ids,geometry"` |
| `:evidence` | `true`, the text layer's evidence dump (needs the option `keep-evidence=1`) |
| `:assets` | `:bytes` (each asset's bytes as base64) or `:info` (without) |
| `:native` | `true`: use the pod's own pdfium and Tesseract, so pages that need drawing are drawn and scans are read |
| `:pdfium`, `:tessdata` | where pdfium (a file or its directory) and the models (a directory) are, when not beside the pod |

The result map has `:model`, `:html`, `:evidence`, `:assets` (each `{:id :name :media-type :origin :sha256 :width :height
:size :bytes}`), `:intake` and `:stats`.

## A tour

```clojure
(require '[babashka.pods :as pods])

(pods/load-pod "emon-pod") ; found on the PATH; or give the path to the binary

(prn (emon/capabilities)) ; {:version "X.Y.Z", :pdfium true, :tesseract true, :codecs false} from the release archive

;; Stage 0 alone is cheap: format, version, pages, encryption.
(prn (emon/intake "report.pdf")) ; {:format "pdf", :version "1.4", :pages 1, :encrypted false, :bytes 39570} for one sample

;; One text says what to do, limits included (docs/options.md); the third argument says what to return.
(let [r (emon/convert "report.pdf" "ocr=never\nlimit.pages=500"
                      {:model :edn :html "pretty" :assets :info})]
  (println (count (:html r)) "bytes of HTML," (count (:assets r)) "assets"))

;; A failure is an exception whose ex-data has the stable name to route on.
(try
  (emon/convert "report.pdf" "limit.pages=0")
  (catch Exception e
    (prn (ex-data e)))) ; {:name "pages", :code 3, :category "limit"}
```

## Errors

A failure is an exception whose message is the engine's sentence and whose `ex-data` has `:name` (the stable name to route
on), `:code` (the category, the same numbers as the C library's `EMON_ERR_*`) and `:category`. The names and categories are
on the [options](?c=options) card. A limit that is reached is an answer, and prints nothing on the pod's standard error.

## Scans and figures

```clojure
(require '[babashka.pods :as pods])

(pods/load-pod "emon-pod") ; found on the PATH; or give the path to the binary

;; pdfium and the English and orientation models travel in the archive (lib/ and share/emon/tessdata beside the pod).
(prn (emon/capabilities)) ; {:version "X.Y.Z", :pdfium true, :tesseract true, :codecs false}

;; :native true brings them in: pdfium draws the pages, Tesseract reads them.
(spit "scan.html" (:html (emon/convert "scan.pdf" nil {:html true :native true})))
```

Where pdfium and the models are looked for, in order (a place you *name* that is wrong is an error, never replaced by the
next): the call's `:pdfium` and `:tessdata`; `$EMON_PDFIUM_LIB` and `$EMON_TESSDATA`; `lib/libpdfium.*` and
`share/emon/tessdata` beside the pod (or one directory above it); for the models, last, `$TESSDATA_PREFIX` and the
system's usual places. There is no JPEG 2000 or JBIG2 decoder (`:codecs false`). More languages: [OCR](?c=ocr).

## Caveats

- **macOS**: a downloaded pod is quarantined until you run `xattr -dr com.apple.quarantine <dir>` (the files are not signed).
- The conversion runs in the pod process on a thread with a 32 MiB stack; only the protocol goes to the pod's standard
  output, diagnostics go to its standard error.
- Limits can also be set for the process with `EMON_LIMIT_*` in the pod's environment.

## Full reference

The full API index is in [docs/hosts/pod.md](https://github.com/3sln/emon/blob/main/docs/hosts/pod.md). Other hosts:
[hosts](?c=hosts).

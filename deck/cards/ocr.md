---
title: OCR engines
summary: Tesseract by default, the platform's own recogniser on request, and experimental PP-OCR.
tags: [ocr, tesseract, apple vision, windows ocr, ppocr]
slug: ocr
---

# OCR engines

emon reads scans and images through an OCR *port*: the engine asks for a reading, and an adapter answers it. The `ocr-engine` option selects the adapter; `ocr` decides when pages are read (see [Options](?c=options)). Every reading can be recorded and replayed byte for byte on any host, including hosts that do not have the engine.

| `ocr-engine` | Runs on | Models | Status |
|---|---|---|---|
| `tesseract` | everywhere | `tessdata_fast` `.traineddata` | the default |
| `apple-vision` | macOS 12+, iOS 13+ | built into the OS | explicit; turnkey default on Apple platforms |
| `windows-media-ocr` | Windows 10+ | the installed OCR language packs | explicit; turnkey default on Windows |
| `mlkit-text` | Android, via the Flutter plugin `emon_ocr_mlkit` | ML Kit | explicit; turnkey default in `emon_flutter` |
| `ppocr` | macOS, Linux, Windows; JS opt-in | separate add-on download | experimental, Latin script |

The platform engines are never chosen for an app that chooses nothing, except by a turnkey package (the Dart `emon` and `emon_flutter` packages). Linux stays on Tesseract.

## Tesseract

Tesseract fast is the default reader. The CLI, the C library and the pod bundle the `eng` and `osd` models; the library hosts take a Tesseract adapter (see each [host card](?c=hosts)) and a tessdata directory. Choose languages with `--lang eng+deu` on the CLI or the OCR request's language list; fetch more pinned, SHA-256 checked models with `bb tessdata-fetch --langs eng,osd,spa,fra` from a checkout. In JavaScript the adapter is `@3sln/emon/tesseract` over tesseract.js.

## The platform's own OCR

Apple Vision and Windows.Media.Ocr add nothing to an app's size and need no model download.

```sh
emon convert --ocr-engine apple-vision scan.pdf        # macOS
emon convert --ocr-engine windows-media-ocr scan.pdf   # Windows
```

In the C library the adapters (`libemon_ocr_vision.dylib`, `emon_ocr_winocr.dll`) sit in `lib/emon/adapters/` beside Tesseract's, and `emon_engines_defaults` finds them. An engine that cannot run on the platform is `unavailable` in `engines()`.

**Apple Vision falls back to Tesseract** for a page when Vision gave no reading, read fewer than 35 letters and digits (a script it has no recogniser for), read an implausible mix of scripts, the page shows a seal or stamp, or the page is a table of numbers that is not a receipt (an invoice, a statement). Chinese, Japanese, Korean, Russian, Ukrainian and Thai pages stay with Vision. The policy depends only on Vision's answer and the pixels, so a replay makes the same choice. Tesseract's packs are then a conditional, on-demand download.

What they report differs from Tesseract:

| | Apple Vision | Windows.Media.Ocr |
|---|---|---|
| words and boxes | yes | yes |
| lines | yes, with quad and angle | yes, the union of word boxes |
| confidence | per line, quantized | none |
| alternatives | the line's other candidates | none |
| orientation and script detection | none | none |

**Calibration.** An engine's own confidence is not a probability. emon fits and freezes, per engine, a map from raw confidence to how often a word is right. Apple Vision has one. Windows.Media.Ocr reports no confidence, so its readings stay uncalibrated: it may vote, but never inserts or replaces a reading.

**Languages.** Vision on macOS 14.6 reads English, French, Italian, German, Spanish, Portuguese, Chinese, Japanese, Korean, Russian, Ukrainian, Thai and Vietnamese, but no Arabic, Hebrew, Indic, Greek and some other scripts. Windows reads the languages whose OCR pack is installed (`Add-WindowsCapability -Online -Name Language.OCR~~~en-US~0.0.1.0`). A language with no recogniser leaves the page unread, never blank.

## PP-OCR (experimental)

PP-OCRv5 mobile English is an opt-in, separately downloaded add-on for Latin script, qualified on macOS arm64. Tesseract remains the default; PP adds a reading that enters emon's guarded fusion. It never replaces born-digital text.

Download `emon-ppocr-<version>-<triple>.tar.gz` (`.zip` on Windows) from the same release as your CLI or library, verify it against `SHA256SUMS`, and extract it somewhere permanent. It holds ONNX Runtime 1.22.0 CPU, the emon PP adapter, three pinned ONNX graphs, dictionaries and an English lexicon. Nothing downloads at conversion time.

```sh
export EMON_PPOCR_LIB=/opt/pp/lib/libemon_ppocr_adapter.dylib   # .so on Linux, .dll on Windows
export EMON_PPOCR_MODELS=/opt/pp/models
export TESSDATA_PREFIX=/opt/pp/models
emon convert --ocr-engine=ppocr input.png          # PP beside Tesseract
emon convert --ocr-engines=ppocr-alone input.png   # PP as the sole reader
```

- **Hosts.** The pod uses the same variables. C loads the PP adapter with `emon_engines_load` beside Tesseract's. Rust uses `engines.load_ppocr()` and `OcrEngine::PpOcr`. Go (`engines.Load`), Java (`OcrEngines.load`) and C# (`OcrEngines.Load`) register the adapter library beside the Tesseract adapter; keep Tesseract registered, since PP adds a reading to it.
- **JavaScript.** The optional package `@3sln/emon-ppocr` with exactly `onnxruntime-web@1.22.0` and `tesseract.js-core@7.0.0`. You host the runtime files and supply model URLs or bytes; there is no default CDN. See [docs/ppocr-web.md](https://github.com/3sln/emon/blob/main/docs/ppocr-web.md) for the full example.
- **Errors.** Missing models report `ppocr-models-missing`; a missing adapter or runtime reports `ppocr-runtime-missing`. Replaying a PP recording needs no models or libraries.
- **Tradeoffs.** Receipt recall improves (SROIE recall .705 to .757, CORD .563 to .697) but the precision floors failed and some raster pages took over 3x the CPU. The add-on is about 25 MiB compressed on macOS arm64. These failed criteria are why PP is not the default.

Details: [docs/ppocr.md](https://github.com/3sln/emon/blob/main/docs/ppocr.md), [docs/platform-ocr.md](https://github.com/3sln/emon/blob/main/docs/platform-ocr.md).

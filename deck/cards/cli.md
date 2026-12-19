---
title: Command line
summary: The emon CLI, with pdfium, Tesseract and the English models bundled.
tags: [cli, install, reference]
slug: cli
---

# The command-line tool

`emon` converts a PDF or an image of a document into semantic HTML or the JSON Model. One archive per platform holds everything it needs: the binary, pdfium (renders pages), Tesseract and Leptonica (linked into the binary) and the English and orientation models. Nothing else has to be installed.

Platforms: macOS arm64 and x64, Linux x64 and arm64 (glibc 2.39 or newer), Windows x64 (Windows 10 or newer). The Windows build links its C and C++ runtime, so no Visual C++ Redistributable is needed.

## Install

Download `emon-<version>-<platform>.tar.gz` (`.zip` on Windows) and its `.sha256` from [GitHub Releases](https://github.com/3sln/emon/releases), check it, and unpack it anywhere:

```sh
shasum -a 256 -c emon-<version>-<platform>.tar.gz.sha256
tar -xzf emon-<version>-<platform>.tar.gz
emon-<version>-<platform>/bin/emon version
```

`<platform>` is the Rust target triple, such as `aarch64-apple-darwin`. Keep `bin/`, `lib/` and `share/` together: the binary finds the others relative to itself. On macOS the release is not notarised; run `xattr -dr com.apple.quarantine emon-<version>-<platform>` once.

```text
bin/emon                         (bin/emon.exe and bin/pdfium.dll on Windows)
lib/libpdfium.dylib | .so        pdfium, the pinned build
share/emon/tessdata/             eng.traineddata, osd.traineddata
LICENSE  THIRD_PARTY_NOTICES.md  README.md
```

## Commands

```text
emon convert INPUT [-o FILE] [--format html|json|model] [--assets omit|inline|dir]
                   [--ocr 0|1|2|3|4] [--lang eng+deu] [--tessdata DIR] [--pdfium PATH]
                   [--password TEXT] [key=value ...]
emon version
emon licenses
emon help
```

`INPUT` is a PDF or an image file (`-` reads standard input). The result goes to `FILE`, else to standard output; errors and notes go to standard error.

| Flag | Meaning |
|---|---|
| `--format` | `html` (default); `json`, the Model as canonical compact JSON; `model`, the same Model indented. |
| `--assets` | `omit`: figures left out. `inline`: figures, seals and signatures as PNGs inside the HTML. `dir`: files in `FILE.assets/` beside `-o FILE`. |
| `--ocr` | Use integer OCR effort from `0` to `4`. Level `0` skips OCR. Level `1` reads scans and dominant images. The default `2` also checks substantial images and weak or hidden text. Level `3` includes smaller images, uncertain fonts and potential outlined text. Level `4` also checks healthy digital text. |
| `--lang` | Tesseract models joined by `+` (`eng+deu`). Not given: every model in the models directory. |
| `--tessdata` | The models directory, in place of the bundled one. |
| `--pdfium` | The pdfium library file, or the directory holding it. |
| `--password` | The document's password. |
| `key=value` | Any engine option, such as `ocr-scope=witness`, `asset-dpi=300`, `limit.pages=20`, `locale=de`, `parallel=4`. An unknown key is refused, and so is an option given both as a flag and as `key=value`. See [Options](?c=options). |

Other OCR engines are selected with options: `--ocr-engine apple-vision` (macOS), `--ocr-engine windows-media-ocr` (Windows), and the experimental `--ocr-engine=ppocr` or `--ocr-engines=ppocr-alone` after installing the PP-OCR add-on. See [OCR engines](?c=ocr).

`emon version` prints the emon version, the pinned pdfium build, the Tesseract and Leptonica versions and where it found pdfium and the models. `emon licenses` prints the licence of every component in the archive.

**Exit status:** 0 done; 2 usage; 3 a bundled file is missing (pdfium, the models, a `--lang` model); 4 a named emon error (`error: NAME` on standard error); 1 anything else.

## Where it looks

| What | In order |
|---|---|
| pdfium | `--pdfium`; `$EMON_PDFIUM_LIB`; `../lib/` beside the executable; the executable's directory |
| models | `--tessdata`; `$EMON_TESSDATA`; `../share/emon/tessdata/` beside the executable |

An invalid path you supply is an error. `TESSDATA_PREFIX` is ignored. If pdfium or the default models cannot load, the CLI still converts embedded PDF text and reports the problem; if that leaves a raster document unread, it exits 3 before writing output.

## More languages

Tesseract models are `<code>.traineddata` files (ISO 639-3: `deu`, `fra`, `chi_sim`, ...) from [tessdata_fast](https://github.com/tesseract-ocr/tessdata_fast) or `tessdata_best`. Put them in `share/emon/tessdata/`, or make a directory with the models you want **and `osd.traineddata`**:

```sh
emon convert letter.pdf --tessdata ~/tessdata --lang eng+deu
```

Without `--lang` every model in the directory is loaded, so name the languages a document needs. From a source checkout, `bb tessdata-fetch` downloads the pinned, SHA-256 checked models into `.cache/tessdata/` (`--langs eng,osd,spa,fra` for a subset).

For a missing catalogue model the CLI checks its pack cache and `EMON_MODELS` before downloading over HTTPS (size and SHA-256 checked). `EMON_PACKS_URL` selects another HTTPS mirror; for offline use put the model files in `EMON_MODELS` and set `EMON_OFFLINE=1`.

## Notes

- JBIG2 and JPEG 2000 decoders are never in the archive; such an image converts without its pixels.
- pdfium draws non-embedded PDF fonts with the platform's fonts, so rendered figures (and OCR read from them) can differ a little between platforms.
- Build from source: `bb native`, `bb pdfium-fetch`, then `bb cli`; `bb cli --check` unpacks the archive and runs it.

Full text: [docs/cli.md](https://github.com/3sln/emon/blob/main/docs/cli.md).

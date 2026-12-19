# emon, the command-line tool

[Experimental PP-OCR](ppocr.md) is a separate opt-in download; enable it with
`emon convert --ocr-engine=ppocr INPUT` after configuring the add-on.
Use `emon convert --ocr-engines=ppocr-alone INPUT` to select PP-OCR as the sole reader.

On a Mac, `emon convert --ocr-engine apple-vision INPUT` reads scans with Apple's Vision framework (the pages kin sends to Tesseract, and only those, are read by it: its models are looked for as for Tesseract, and with none Vision reads alone), and on Windows `--ocr-engine windows-media-ocr`
with `Windows.Media.Ocr`: no model to download for the OS engine, explicit only, never chosen for you ([the platform's own OCR](platform-ocr.md)).

`emon` converts a PDF or an image of a document into semantic HTML or the JSON Model. One archive per
platform holds everything it needs: the binary, pdfium (renders pages), Tesseract and Leptonica (read
scans; linked into the binary) and the English and orientation models. Nothing else has to be installed.

Platforms: macOS arm64 and x64, Linux x64 and arm64 (glibc 2.39 or newer), Windows x64 (Windows 10 or newer).

The Windows build needs no redistributable: the C and C++ runtime is linked into `emon.exe` (the Visual C++ runtime is not
needed, and the "Visual C++ Redistributable" does not have to be installed). It uses only the DLLs that ship with Windows 10 and newer.

## Install

Download `emon-<version>-<platform>.tar.gz` (`.zip` on Windows) and its `.sha256` from the GitHub release,
check it, and unpack it anywhere:

    shasum -a 256 -c emon-<version>-<platform>.tar.gz.sha256
    tar -xzf emon-<version>-<platform>.tar.gz
    emon-<version>-<platform>/bin/emon version

(`<platform>` is the Rust target triple, such as `aarch64-apple-darwin`; `<version>` the release's.)
The directory is the install: keep `bin/`, `lib/` and `share/` together (the binary finds the others
relative to itself, through symlinks too). On macOS a downloaded binary is quarantined until you run
`xattr -dr com.apple.quarantine emon-<version>-<platform>` (the release is not notarised).

    bin/emon                         (bin/emon.exe and bin/pdfium.dll on Windows)
    lib/libpdfium.dylib | .so        pdfium, the pinned build
    share/emon/tessdata/             eng.traineddata, osd.traineddata
    LICENSE  THIRD_PARTY_NOTICES.md  README.md (this file)

## Commands

    emon convert INPUT [-o FILE] [--format html|json|model] [--assets omit|inline|dir]
                       [--ocr 0|1|2|3|4] [--lang eng+deu] [--tessdata DIR] [--pdfium PATH]
                       [--password TEXT] [key=value ...]
    emon version
    emon licenses
    emon help

`INPUT` is a PDF or an image file (`-` reads standard input). The result goes to `FILE`, else to
standard output; errors and notes go to standard error.

| Flag | Meaning |
|---|---|
| `--format` | `html` (the default); `json`, the Model as canonical compact JSON; `model`, the same Model indented. |
| `--assets` | `omit`: figures left out. `inline`: figures, seals and signatures as PNGs inside the HTML. `dir`: as files in `FILE.assets/` beside `-o FILE`, the HTML naming them. Not given: the engine's own default. |
| `--ocr` | Use integer OCR effort from `0` to `4`. Level `0` skips OCR. Level `1` reads scans and dominant images. The default `2` also checks substantial images and weak or hidden text. Level `3` includes smaller images, uncertain fonts and potential outlined text. Level `4` also checks healthy digital text. |
| `--lang` | The Tesseract models to read with, joined by `+` (`eng+deu`). Not given: every model in the models directory. |
| `--tessdata` | The models directory, in place of the bundled one. |
| `--pdfium` | The pdfium library file, or the directory holding it. |
| `--password` | The document's password. |
| `key=value` | Any option of the engine's grammar, parsed by the engine itself: `ocr-scope=witness`, `asset-dpi=300`, `limit.pages=20`, `locale=de`, `assets=figures`, `parallel=4`. An unknown key is refused. The same option given as a flag and as `key=value` is refused. |

`emon version` prints the emon version, the pinned pdfium build, the Tesseract and Leptonica versions
and where it found the pdfium library and the models. `emon licenses` prints `THIRD_PARTY_NOTICES.md`:
the licence of every component in the archive.

Exit status: 0 done; 2 usage; 3 a bundled file is missing (pdfium, the models, a `--lang` model); 4 a
named emon error (`error: NAME` on standard error); 1 anything else.

Every `key=value` option, limit and error name is listed in
[docs/options.md](https://github.com/3sln/emon/blob/main/docs/options.md), and the JSON the `json` format writes in
[docs/model.md](https://github.com/3sln/emon/blob/main/docs/model.md) (the links are absolute because this file is also the README of the archive).
The project's front page is <https://github.com/3sln/emon>; there is a browser demo at <https://emon.3sln.com/>.

## Where it looks

| What | In order |
|---|---|
| pdfium | `--pdfium`; `$EMON_PDFIUM_LIB`; `../lib/` beside the executable; the executable's directory |
| models | `--tessdata`; `$EMON_TESSDATA`; `../share/emon/tessdata/` beside the executable |

An invalid path you supply as a flag or variable is an error. `TESSDATA_PREFIX` is ignored.
If the bundled pdfium library or default OCR models cannot load, the CLI can still convert
embedded PDF text and reports the problem on standard error. If that failure leaves a raster
document unread, the CLI exits 3 before writing the output.

## More languages

From a source checkout, `bb tessdata-fetch` downloads all 21 pinned models into `.cache/tessdata/`.
Use `bb tessdata-fetch --langs eng,osd,spa,fra` for a subset. Each download is SHA-256 checked against
`tools/tessdata/models.edn` at an immutable tessdata_fast revision; the models are Apache-2.0.
Pass the fetched directory with `--tessdata .cache/tessdata` and choose models with `--lang spa+eng`.
The default release bundle keeps `eng` and `osd` only.

For a missing catalogue model, the CLI checks its pack cache and `EMON_MODELS` before using system curl
over HTTPS. The core checks the catalogue size and SHA-256 before installing downloaded files. Set
`EMON_PACKS_URL` to use another HTTPS mirror. For offline use, place the catalogue's model files in
the directory named by `EMON_MODELS` and set `EMON_OFFLINE=1`. An explicit `--tessdata` or
`EMON_TESSDATA` selects a local model directory directly.

Tesseract models are `<code>.traineddata` files (ISO 639-3: `deu`, `fra`, `chi_sim`...), from
[tessdata_fast](https://github.com/tesseract-ocr/tessdata_fast) (small), or `tessdata_best`. Either put
them in `share/emon/tessdata/` beside the bundled two, or make a directory with the models you want
**and `osd.traineddata`** and point at it:

    emon convert letter.pdf --tessdata ~/tessdata --lang eng+deu

Without `--lang` every model in the directory is loaded, so a large directory is slower; name the
languages a document needs. An absent model is exit 3 naming the file.

## Notes

- Never in the archive: JBIG2 (jbig2dec) and JPEG 2000 (OpenJPEG). A page whose image is JBIG2 or
  JPEG 2000 is converted without that image's pixels.
- pdfium pages are drawn with the platform's fonts for PDF fonts that are not embedded, so rendered
  figures of such documents differ a little between platforms (OCR text is read from those pixels).
- Build from source: `bb native` (the static libraries), `bb pdfium-fetch`, then `bb cli`; `bb cli --check`
  unpacks the archive and runs it (DEVLOG D541).

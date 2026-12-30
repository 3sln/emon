<img src="docs/assets/emon-logo.svg" width="120" alt="emon">

# emon

emon reads PDFs, scans and photos on your device and turns them into **semantic HTML or structured JSON**.
It puts paragraphs in reading order, identifies headings, lists, tables and figures, and separates running
headers, footers and page numbers. You can navigate a report by heading, read a paper across columns or
extract a table from a form.

> [!CAUTION]
> emon is pre-release software. APIs, output formats and results can change between previews.
> Keep it out of production and don't base decisions on its output. Use it at your own risk.

[Try it in your browser](https://emon.3sln.com/?c=demos/convert) ·
[Compare samples side by side](samples/index.html) · [Use the command line](docs/cli.md) ·
[Interpret financial documents](docs/interpretation.md)

- **Input** — PDFs with or without a text layer, PNG, JPEG and TIFF images, including multi-page TIFFs.
  OCR reads scanned pages and photos locally.
- **Accessible HTML** — Table headers stay associated with their columns, captions accompany figures
  and footnote references link to their notes.
- **JSON** — The [Model](docs/model.md) records document structure, page locations, confidence scores
  and warnings so you can check the result against the source.
- **Financial documents** — The [interpretation API](docs/interpretation.md#document-and-index) can suggest
  merchant names, dates, totals and line items from receipts and invoices, and identify transaction ledgers
  and balances on bank statements. Check the source words for each value. Sensitive field detection
  does not redact the document.

## What you get

In [this PDF](samples/table-spans.pdf), each year spans two columns. Here’s how `pdftotext -layout` shows them.

```text
         Product                            2024                      2025
                                    Units          Revenue    Units          Revenue
 Alpha                              1000           $20,000    1100            $23,000
 Beta                               1120            $21,311   1190            $24,197
```

emon preserves both header rows and their spans in [the HTML](samples/table-spans.html).
This excerpt adds indentation for readability.

<!-- excerpt: samples/table-spans.html | <table> | </thead> -->
```html
<table>
  <thead>
    <tr>
      <th scope="col" rowspan="2">Product</th>
      <th scope="col" colspan="2">2024</th>
      <th scope="col" colspan="2">2025</th>
    </tr>
    <tr>
      <th scope="col">Units</th>
      <th scope="col">Revenue</th>
      <th scope="col">Units</th>
      <th scope="col">Revenue</th>
    </tr>
  </thead>
```

Open the [sample viewer](samples/index.html) from a checkout to compare each source with its HTML.
The [sample notes](samples/README.md) explain what to look for in the [source files and JSON](samples/).

## Install and first conversion

The examples target **`0.3.0-preview.19`** from [version.edn](version.edn). Choose the CLI or the library
for your language. The examples convert `report.pdf` to `report.html`. The Go excerpt omits the package
and function declarations, and the C excerpt assumes you have read the file into memory.

### Command line

One archive per platform holds everything, pdfium and Tesseract included. Download
`emon-<version>-<platform>.tar.gz` (`.zip` on Windows) from the [GitHub releases](https://github.com/3sln/emon/releases)
and unpack it. Keep the archive directories together and add the extracted `bin` directory to your PATH.
See [docs/cli.md](docs/cli.md) for platforms, checksums and language models.

<!-- unverified: requires the platform archive, docs/cli.md describes what `bb cli --check` runs -->
```sh
emon convert report.pdf -o report.html
emon convert report.pdf --format json -o report.json
emon convert scan.png -o scan.html
```

### Rust

`cargo add emon@0.3.0-preview.19` ([docs/hosts/rust.md](docs/hosts/rust.md))

<!-- snippet: docs/snippets/rust/quickstart.rs -->
```rust
use emon::{Config, Engine, HtmlOptions, Input, Options, Output};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::new(Config::default());
    let model = engine.convert(Input::bytes(std::fs::read("report.pdf")?), &Options::default())?;
    std::fs::write("report.html", model.serialize(&Output::Html(HtmlOptions::default())))?;
    Ok(())
}
```

### Go

`go get github.com/3sln/emon/go@v0.3.0-preview.19` ([docs/hosts/go.md](docs/hosts/go.md)). On macOS, a program that imports `adapterlib` (the cgo loader of OCR adapter libraries) is killed
at launch unless it is built with `-ldflags=-w` (or signed again with `codesign -s - -f`); the Go page says why.

<!-- snippet: docs/snippets/go/quickstart.go -->
```go
import (
	"os"

	emon "github.com/3sln/emon/go"
)

data, err := os.ReadFile("report.pdf")
if err != nil {
	panic(err)
}
engine := emon.NewEngine(emon.DefaultConfig())
model, err := engine.Convert([]emon.Input{emon.BytesInput(data)}, emon.DefaultOptions())
if err != nil {
	panic(err) // *emon.Error: err.(*emon.Error).Name() is the stable name
}
err = os.WriteFile("report.html", []byte(model.ToHTML(emon.DefaultHTMLOptions())), 0o644)
```

### Java

Maven `com.3sln:emon:0.3.0-preview.19`, JDK 22 or newer ([docs/hosts/java.md](docs/hosts/java.md))

<!-- snippet: docs/snippets/java/Quickstart.java -->
```java
import emon.api.*;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

public class Quickstart {
    public static void main(String[] args) throws Exception {
        Engine engine = new Engine(Options.Config.defaults());
        Model model = engine.convert(List.of(Input.bytes(Files.readAllBytes(Path.of("report.pdf")))), Options.defaults());
        Files.writeString(Path.of("report.html"), model.toHtml(new Options.Html()));
    }
}
```

### C#

`dotnet add package Emon --version 0.3.0-preview.19`, .NET 8 or newer ([docs/hosts/csharp.md](docs/hosts/csharp.md))

<!-- snippet: docs/snippets/csharp/Quickstart.cs -->
```csharp
using System.Collections.Generic;
using System.IO;

var engine = new emon.Api.Engine(emon.Api.Options.Config.Defaults());
var inputs = new List<emon.Api.Input> { emon.Api.Input.Bytes(File.ReadAllBytes("report.pdf")) };
var model = engine.Convert(inputs, emon.Api.Options.Defaults());
File.WriteAllText("report.html", model.ToHtml(new emon.Api.Options.Html()));
```

### JavaScript, in Node and in the browser

`npm install @3sln/emon@0.3.0-preview.19` ([docs/hosts/js.md](docs/hosts/js.md)). Node 22 or newer; below Node 25 run it with
`node --experimental-wasm-exnref`. Browsers need WebAssembly exception handling (Chrome 137, Firefox 131,
Safari 18.4). In a browser, `Emon.load(fetch('/emon.wasm'))` and `emon.convert(file)` with a `File` or `Blob` do the same.

<!-- snippet: docs/snippets/js/quickstart.mjs -->
```js
import { readFile, writeFile } from 'node:fs/promises';
import { Emon } from '@3sln/emon';

const wasm = await readFile(new URL(import.meta.resolve('@3sln/emon/emon.wasm')));
const emon = await Emon.load(wasm);
const model = await emon.convert(await readFile('report.pdf'));
await writeFile('report.html', model.html());
model.dispose();
```

For rendering, install `@3sln/pdfium-wasm@0.3.0-preview.19`. For OCR, also install `tesseract.js`
and configure its language data. The [JavaScript guide](docs/hosts/js.md) shows how to register both
adapters. For [interpretation](docs/interpretation.md#browser-recognition-and-resolution), load
`@3sln/emon/interpret.wasm`, which also supports conversion.

### Dart and Flutter

Use `dart pub add emon_core:0.3.0-preview.19` for this example. For built-in OCR setup, use
`emon` in Dart or `emon_flutter` in Flutter. See [Dart and Flutter](docs/hosts/dart.md)
for supported platforms and model downloads.

<!-- snippet: docs/snippets/dart/quickstart.dart -->
```dart
import 'dart:io';

import 'package:emon_core/emon_core.dart';

Future<void> main() async {
  final emon = await Emon.open();
  final model = await emon.convert(EmonInput.file('report.pdf'));
  File('report.html').writeAsStringSync(await model.html());
  await model.dispose();
  await emon.close();
}
```

### C

The `emon-c-<version>-<triple>.tar.gz` archive of the [releases](https://github.com/3sln/emon/releases) holds
`include/emon.h`, `include/emon_adapter.h`, the core library `lib/libemon.{so,dylib,a}` (no OCR engine in it), and beside it pdfium
(`lib/libpdfium.*`), the Tesseract adapter library (`lib/emon/adapters/`) and the English and orientation model packs
(`share/emon/packs/`), so a scan converts with `emon_engines_defaults`. Link with `-lemon` ([docs/hosts/c.md](docs/hosts/c.md)).

<!-- snippet: docs/snippets/c/quickstart.c -->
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

### babashka pod

The `emon-pod-<version>-<triple>.tar.gz` archive of the [releases](https://github.com/3sln/emon/releases) holds the
`emon-pod` binary, with `lib/libpdfium.*` and `share/emon/tessdata/` beside it, so a scan converts with `{:native true}`
([docs/hosts/pod.md](docs/hosts/pod.md)).

<!-- snippet: docs/snippets/pod/quickstart.clj -->
```clojure
(require '[babashka.pods :as pods])

(pods/load-pod "emon-pod") ; found on the PATH; or give the path to the binary
(spit "report.html" (:html (emon/convert "report.pdf")))
```

## What each host needs at run time

A **born-digital PDF** (one with a real text layer) converts with nothing but the library. Pages that have to be
**drawn** (scans, images, figures, and OCR of a text page) need a *renderer*, and reading a scan needs an *OCR
engine*. The engine asks for them through two ports and links neither, so a host without them still works and answers
`unsupported` for what needs them (the text layer then stands alone).

| Host | Renderer: pdfium | OCR: Tesseract | Where they come from |
|---|---|---|---|
| CLI | bundled | bundled (English and orientation models) | nothing to install |
| Rust | a `Renderer` you give it, or the `pdfium` adapter (`--cfg pdfium`, links `libpdfium`) | an `Ocr` you give it, or the `tesseract` feature (links `libtesseract`, `libleptonica`) | [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases), your package manager |
| Go | `github.com/3sln/emon/go/pdfium`, loaded at run time (needs cgo) | the `libemon_ocr_tesseract` adapter, registered with `emon.NewEngines()` and loaded by `adapterlib` (needs cgo) | the same |
| Java | `emon.ffi.Pdfium.open`, loaded at run time (`--enable-native-access=ALL-UNNAMED`) | the `libemon_ocr_tesseract` adapter, registered with `new OcrEngines().defaults(options)` | the same |
| C# | `emon.Ffi.Pdfium.Open`, loaded at run time | the `libemon_ocr_tesseract` adapter, registered with `new OcrEngines().Defaults(options)` | the same |
| JavaScript | `@3sln/emon/pdfium` over pdfium's WebAssembly build, `npm install @3sln/pdfium-wasm@0.3.0-preview.19` | `@3sln/emon/tesseract`'s `tesseractAdapter` over [tesseract.js](https://github.com/naptha/tesseract.js), registered with `emon.engines()` | `npm install @3sln/pdfium-wasm@0.3.0-preview.19 tesseract.js` |
| Dart and Flutter | bundled with `emon_core` | platform defaults in `emon` and `emon_flutter` | [Dart build hooks and on-demand packs](docs/hosts/dart.md) |
| C | bundled (`lib/libpdfium.*`, loaded at run time), with `emon_engines_defaults` | bundled (the adapter library `libemon_ocr_tesseract`; English and orientation model packs) | nothing to install |
| pod | bundled (`lib/libpdfium.*`), with `:native true` | bundled (English and orientation models) | nothing to install |

The CLI defaults to Tesseract. [Platform OCR](docs/platform-ocr.md) options include Apple Vision,
Windows.Media.Ocr and ML Kit on Android through Flutter. Experimental PaddleOCR support is available
as a separate [PP-OCR add-on](docs/ppocr.md) or [JavaScript package](docs/ppocr-web.md).

The pdfium that emon is tested with is `chromium/8076` of
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries). Tesseract models are the
`.traineddata` files of [tessdata_fast](https://github.com/tesseract-ocr/tessdata_fast); the CLI, the C library and the pod
bundle `eng` and `osd`.

Fetch additional pinned, SHA-256 checked Apache-2.0 language models with
`bb tessdata-fetch` (all 21 supported models), or `bb tessdata-fetch --langs eng,osd,spa,fra`.
Use the downloaded directory with `emon convert scan.pdf --tessdata .cache/tessdata --lang spa+eng`.

The live Rust test driver accepts `--tessdata=.cache/tessdata --lang=spa+eng`.
Release builds omit JBIG2 and JPEG 2000 decoders.

## Options, the Model, the API

- [docs/options.md](docs/options.md): every `key=value` option, limit and HTML word, with defaults and ranges; the error names.
- [docs/model.md](docs/model.md): the JSON Model ([schema/emon-1.json](schema/emon-1.json)) and how HTML is made from it.
- [docs/hosts/](docs/hosts/): one page per host: [Rust](docs/hosts/rust.md), [Go](docs/hosts/go.md),
  [Java](docs/hosts/java.md), [C#](docs/hosts/csharp.md), [JavaScript](docs/hosts/js.md), [C](docs/hosts/c.md),
  [Dart and Flutter](docs/hosts/dart.md), [pod](docs/hosts/pod.md): opening, converting, ports, errors, limits, and the full API index.
- [docs/cli.md](docs/cli.md): the command-line tool. [docs/releasing.md](docs/releasing.md): how a release is made.
- [CONTRIBUTING.md](CONTRIBUTING.md): building, testing, and the decision log. A clean clone builds with `bb` and `git` alone: kin is fetched at the SHA pinned in `deps.edn`; a local kin checkout is opt-in.

## How accurate is it

The bar is **useful for scraping**: the words come out right and in reading order, the structure (headings, lists,
tables, notes) is mostly what a person would see, and where emon is unsure it says so (`conf`, `flags`) instead of
guessing quietly. It is not a visual reproduction and it is not perfect. The project measures itself against ground
truth on every change: character error rate and reading order for text; tree-edit similarity for tables;
precision and recall for headings, running furniture, figures and seals. The ratchet (`test/scoreboard.edn`) only
moves up, and the same corpora were scored for pdfplumber, pymupdf4llm, docling and Tesseract for reference.

What to expect, from the samples ([samples/README.md](samples/README.md) lists them all):

- **Born-digital PDFs are the strong case**: text, reading order across columns, headings, lists, ruled and unruled
  tables, footnotes, drop caps, watermarks (kept out of the body, listed in the ledger).
- **Scans are weaker**: OCR makes character errors (`friend` read `frlend`), and Tesseract has only the models you
  give it (`eng` and `osd` in the CLI). Ruled tables in scans lose some column boundaries; faint stamps are missed;
  a thumbnail-sized image gives little.
- **Headings in documents whose type sizes are all close** can over-nest (levels are capped at 6 in HTML).
- **Charts are pictures**: their labels are kept as runs of text, not as data.

### Not supported, or not yet

- **JBIG2 and JPEG 2000 images** inside PDFs are `unsupported` in every release (the JBIG2 decoder emon was tested with
  is AGPL and is not shipped, and no JPEG 2000 decoder ships either): the image has no pixels, which matters only for a
  *scan stored in one of those formats*; the rest of the page converts.
- **Drawn form boxes**: the fields of an AcroForm (checkboxes, radio buttons, text, combo and list fields) are in the
  Model as `field` inlines of the block that holds their label (D548), but a box that is only drawn, on a scan or
  as vector lines with no AcroForm behind it, is read as text and shapes, not as a field. XFA-only forms are not read.
- **Other limits** — Code blocks, block quotes and formulas are not identified as distinct blocks.
  Digital signatures are reported without verification. Word, Excel and EPUB inputs are unsupported.

## Licence

emon is MIT licensed ([LICENSE](LICENSE)). The software it contains or loads has its own licences, listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md): pdfium (BSD-3-Clause, Apache-2.0, and others), Tesseract (Apache-2.0),
Leptonica (BSD-2-Clause), tesseract.js (Apache-2.0), and the Unicode and Adobe data emon's tables are generated from.
`emon licenses` prints them from the command-line tool. No GPL-family code is in any build.

Maintainer: [@raystubbs](https://github.com/raystubbs). Report problems at <https://github.com/3sln/emon/issues>.

---
title: Getting started
summary: Install emon and convert report.pdf to report.html in every host.
tags: [getting started, install, quickstart]
slug: getting-started
---

# Getting started

Every host converts `report.pdf` to `report.html` in a few lines. These programs are the snippets that `bb package --check` installs from the built artifacts and runs, so they work as printed (Go is shown without `package main` and `func main()`, and C without the code that reads the file). These examples target preview version `0.0.0-dev`.

Start with a born-digital PDF: it needs nothing but the package. Add pdfium and an OCR engine when you need page rendering and OCR (see "What each host needs at run time" at the end of this card).

## Command line

One archive per platform holds everything, pdfium and Tesseract included. Download `emon-<version>-<platform>.tar.gz` (`.zip` on Windows) from [GitHub Releases](https://github.com/3sln/emon/releases), unpack it, add its `bin` directory to your PATH and run the following commands.

```sh
emon convert report.pdf -o report.html
emon convert report.pdf --format json -o report.json
emon convert scan.png -o scan.html
```

More in [Command line](?c=cli).

## Rust

`cargo add emon@0.0.0-dev` (Rust 2021 edition). See [Rust](?c=hosts/rust).

```rust
use emon::{Config, Engine, HtmlOptions, Input, Options, Output};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::new(Config::default());
    let model = engine.convert(Input::bytes(std::fs::read("report.pdf")?), &Options::default())?;
    std::fs::write("report.html", model.serialize(&Output::Html(HtmlOptions::default())))?;
    Ok(())
}
```

## Go

`go get github.com/3sln/emon/go@v0.0.0-dev` (no third-party Go dependencies). See [Go](?c=hosts/go). On macOS, a program that imports `adapterlib` (the cgo loader of OCR adapter libraries) must be built with `-ldflags=-w`, or re-signed with `codesign -s - -f`.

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

## Java

Maven, JDK 22 or newer. See [Java](?c=hosts/java).

```xml
<dependency>
  <groupId>com.3sln</groupId>
  <artifactId>emon</artifactId>
  <version>0.0.0-dev</version>
</dependency>
```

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

## C#

`dotnet add package Emon --version 0.0.0-dev` (.NET 8 or newer). See [C#](?c=hosts/csharp).

```csharp
using System.Collections.Generic;
using System.IO;

var engine = new emon.Api.Engine(emon.Api.Options.Config.Defaults());
var inputs = new List<emon.Api.Input> { emon.Api.Input.Bytes(File.ReadAllBytes("report.pdf")) };
var model = engine.Convert(inputs, emon.Api.Options.Defaults());
File.WriteAllText("report.html", model.ToHtml(new emon.Api.Options.Html()));
```

## JavaScript, in Node and the browser

`npm install @3sln/emon@0.0.0-dev`. Node 22 or newer; below Node 25 run with `node --experimental-wasm-exnref`. Browsers need WebAssembly exception handling (Chrome 137, Firefox 131, Safari 18.4). See [JavaScript](?c=hosts/js).

```js
import { readFile, writeFile } from 'node:fs/promises';
import { Emon } from '@3sln/emon';

const wasm = await readFile(new URL(import.meta.resolve('@3sln/emon/emon.wasm')));
const emon = await Emon.load(wasm);
const model = await emon.convert(await readFile('report.pdf'));
await writeFile('report.html', model.html());
model.dispose();
```

In a browser, `Emon.load(fetch('/emon.wasm'))` and `emon.convert(file)` with a `File` or `Blob` do the same. Scans and figures need the adapters `@3sln/emon/pdfium` (over `npm install @3sln/pdfium-wasm@0.0.0-dev`, an optional peer dependency) and `@3sln/emon/tesseract` (over `tesseract.js`).

## Dart and Flutter

The pure-Dart API over the C library, with prebuilt libraries fetched by Dart build hooks (Dart 3.10 / Flutter 3.38 or newer). `emon_core` has no OCR engine; the `emon` and `emon_flutter` turnkey packages add the platform's adapters. See [Dart](?c=hosts/dart).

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

## C

The `emon-c-<version>-<triple>.tar.gz` archive on [GitHub Releases](https://github.com/3sln/emon/releases) holds `include/emon.h`, `include/emon_adapter.h`, `lib/libemon.{so,dylib,a}`, pdfium, the Tesseract adapter library and the English and orientation model packs. Build with `cc example.c -Iinclude -Llib -lemon -o example`. See [C](?c=hosts/c).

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

## babashka pod

The `emon-pod-<version>-<triple>.tar.gz` archive on [GitHub Releases](https://github.com/3sln/emon/releases) holds the `emon-pod` binary with pdfium and the Tesseract models beside it, so a scan converts with `{:native true}`. See [babashka pod](?c=hosts/pod).

```clojure
(require '[babashka.pods :as pods])

(pods/load-pod "emon-pod") ; found on the PATH; or give the path to the binary
(spit "report.html" (:html (emon/convert "report.pdf")))
```

## What each host needs at run time

A born-digital PDF converts with the library alone. Pages that have to be *drawn* (scans, images, figure assets, OCR of a text page) need a renderer, and reading a scan needs an OCR engine. The engine asks for them through two ports and links neither.

| Host | Renderer: pdfium | OCR: Tesseract |
|---|---|---|
| CLI | bundled | bundled (English and orientation models) |
| Rust | a `Renderer` you give it, or the `pdfium` adapter (`--cfg pdfium`) | an `Ocr` you give it, or the `tesseract` feature |
| Go | `github.com/3sln/emon/go/pdfium` (cgo) | the `libemon_ocr_tesseract` adapter via `emon.NewEngines()` (cgo) |
| Java | `emon.ffi.Pdfium.open` (`--enable-native-access=ALL-UNNAMED`) | the adapter via `new OcrEngines().defaults(options)` |
| C# | `emon.Ffi.Pdfium.Open` | the adapter via `new OcrEngines().Defaults(options)` |
| JavaScript | `@3sln/emon/pdfium` over `@3sln/pdfium-wasm` | `@3sln/emon/tesseract` over tesseract.js, via `emon.engines()` |
| Dart and Flutter | bundled with `emon_core` | optional adapter, enabled by default on Linux with `emon` |
| C | bundled, with `emon_engines_defaults` | bundled adapter and model packs |
| pod | bundled, with `:native true` | bundled (English and orientation models) |

emon is tested with pdfium `chromium/8076` of [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries). Tesseract models are the `.traineddata` files of [tessdata_fast](https://github.com/tesseract-ocr/tessdata_fast). Other OCR engines (Apple Vision, Windows.Media.Ocr, ML Kit, PP-OCR) are described in [OCR engines](?c=ocr).

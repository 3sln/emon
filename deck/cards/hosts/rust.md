---
title: Rust
summary: The reference host, the crate emon; pure Rust for born-digital PDFs, with optional pdfium and Tesseract adapters.
tags: [hosts, rust]
slug: hosts/rust
---

# emon for Rust

The crate [`emon`](https://crates.io/crates/emon) is the reference host: every other host is held to its bytes. Rust 2021
edition. The default build has no native dependency; it converts born-digital PDFs on its own, and the optional adapters
below draw and read the rest.

```sh
cargo add emon@0.0.0-dev
```

## First conversion

```rust
use emon::{Config, Engine, HtmlOptions, Input, Options, Output};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::new(Config::default());
    let model = engine.convert(Input::bytes(std::fs::read("report.pdf")?), &Options::default())?;
    std::fs::write("report.html", model.serialize(&Output::Html(HtmlOptions::default())))?;
    Ok(())
}
```

`Engine::new(Config)` is made once and reused; `convert` takes an input and an `Options` and gives a `Model`, which is
serialised with `serialize(&Output::Html(..))` or `to_html` / `to_json`. This program is compiled and run against the
built crate by `bb package --check`.

## The shape of the API

| You | Rust |
|---|---|
| say what to do | `Options` (what a conversion does) and `Config` (ports, limits, chunk size); or one `key=value` text through `parse_options(text) -> Result<Parsed, String>` ([options](?c=options)) |
| give a document | `Input::bytes(Vec<u8>)`, `Input::seekable(R: Read + Seek)` (read lazily), `Input::spooled(R: Read, max)`, `Input::new(impl ByteSource)`, then `.with_password(..)`. A `Vec<Input>` makes one document of several inputs |
| convert | `Engine::convert(inputs, &Options) -> Result<Model, Error>`; `convert_stats` adds `RunStats`; `intake` is stage 0 alone; `record` and `replay` keep and re-run a transcript |
| read the result | `Model::root()`, `find(Kind)`, `pages()`, `furniture()`, `dropped()`, `assets()`; a `Node` has `kind()`, `text()`, `children()`, `regions()`, `conf()`, `attr(name)`, `parent()` ([model](?c=model)) |
| write the result | `Model::to_html(&HtmlOptions)`, `to_json(&JsonOptions)`, `serialize(&Output)`; `Model::evidence()` with `keep_evidence` |
| route on a failure | `Error::name()`, or a `match` on the variants of `Error` |

Coordinates in `Region` and `Page` are integers in centipoints (1/100 point), top-left origin; the JSON and HTML write
points. A byte source is any `ByteSource` (`len`, `read_at`): the library never opens a path or touches the network.

## A tour

```rust
use emon::{parse_options, Engine, Input, Kind};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // One text says what to do, limits included (docs/options.md).
    let parsed = parse_options("ocr=never\nlimit.pages=500")?;
    let engine = Engine::new(parsed.config);

    // An input is a byte source. A file (Read + Seek) is read lazily, a chunk at a time, only where the engine looks.
    // Stage 0 alone is cheap: format, version, pages, encryption.
    let file = Input::seekable(std::fs::File::open("report.pdf")?)?;
    for intake in engine.intake(file)? {
        println!("{} {}.{}, {} pages", intake.format, intake.version.0, intake.version.1, intake.pages);
    }

    // A failure has a stable name to route on: "password-required", "pages", "bad-xref", ...
    let bytes = std::fs::read("report.pdf")?; // or the bytes you already have
    let model = match engine.convert(Input::bytes(bytes), &parsed.options) {
        Ok(model) => model,
        Err(e) => {
            eprintln!("{}: {}", e.name(), e);
            std::process::exit(1);
        }
    };

    // Walk the Model: every heading, with its page.
    for h in model.find(Kind::named("heading").unwrap()) {
        let page = h.regions().first().map_or(0, |r| r.page);
        println!("page {}: {}", page, h.text());
    }
    println!("{} pages, {} nodes, {} dropped", model.pages().len(), model.node_count(), model.dropped().len());
    Ok(())
}
```

## Errors

`Error` is an enum: `NoInput`, `Limit { name, limit, actual }`, `PasswordRequired { input }`, `PasswordIncorrect { input }`,
`EncryptionUnsupported { input }`, `UnsupportedFormat { input }`, `Damaged { input, status }`, `SourceChanged { input }`,
`Io { input, message }`, `Unsupported(..)`, `Plan(..)`, `Internal(..)`. `Error::name()` is the stable name listed in
[options](?c=options); `input` is the position of the input in the list.

## Limits and options

Limits go in the options text (`limit.pages=500`) or, as `(kind, value)` pairs, in `Config::limits`. They can also be set
for the process with `EMON_LIMIT_*`; a value in `Config` or in the options text beats it. `parallel=N` spreads one
conversion over N threads of emon's own, and the Model is the serial run's bytes. Every key is on the
[options](?c=options) card.

## Scans: pdfium and Tesseract

A page is drawn by a `Renderer` and read by an `Ocr`, both in `Config` (`renderer: Option<Arc<dyn Renderer>>`,
`ocr: Option<OcrPort>`). With neither, those requests are answered `unsupported` and the text layer stands alone, so a
born-digital PDF needs neither. The crate ships two **provisional** adapters (outside the API freeze), compiled only when
asked:

- `emon::pdfium::Pdfium`, under `RUSTFLAGS="--cfg pdfium"`, linking `libpdfium`. `--cfg pdfium_dl` loads it at run time
  instead, with `emon::pdfium::load("/path/to/libpdfium.so")`.
- `emon::tess::TessOcr`, under the cargo feature `tesseract`, linking `libtesseract` and `libleptonica`.
  `TessOcr::new(None)` finds the models in `$TESSDATA_PREFIX` and the usual places; `TessOcr::with_languages(dir, &langs)`
  names the models (`eng`, `deu`, ...).

```rust
use emon::{pdfium::Pdfium, tess::TessOcr, Config, Engine, HtmlOptions, Input, OcrPort, Options, Output};
use std::sync::Arc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config = Config::default();
    config.renderer = Some(Arc::new(Pdfium::new())); // built with --cfg pdfium: links libpdfium
    config.ocr = Some(OcrPort(Arc::new(TessOcr::new(None)?))); // built with --features tesseract: links libtesseract and libleptonica
    let engine = Engine::new(config);
    let model = engine.convert(Input::bytes(std::fs::read("scan.pdf")?), &Options::default())?;
    std::fs::write("scan.html", model.serialize(&Output::Html(HtmlOptions::default())))?;
    Ok(())
}
```

Build it with `RUSTFLAGS="--cfg pdfium -L native=/path/to/pdfium/lib -L native=/opt/homebrew/lib"` (on macOS add
`-C link-arg=-Wl,-rpath,/path/to/pdfium/lib`). pdfium builds are at
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (tested with `chromium/8076`);
Tesseract and Leptonica come from your package manager, with the `eng` and `osd` models. See [OCR](?c=ocr) for engines
and languages.

To bring your own engine, implement `Renderer` (`render(source, password, &RenderRequest) -> Result<Bitmap, RenderError>`,
RGB pixels) or `Ocr`. JBIG2 and JPEG 2000 images are not decoded: `Config::pdf_codecs` is the hook, and nothing ships to
fill it.

## Caveats

- `Engine`, the ports and the byte sources are `Send + Sync`; give each thread a conversion of its own.
- The library has no HTTP client. Model packs are verified against their SHA-256 and size wherever they come from;
  `packs().set_fetcher(f)` and `packs().set_mirrors(list, replace)` plug in your own transport and mirrors.
- `Model::with_marks` attaches label marks to a Model; see [marks](?c=marks) and [financial marks](?c=financial-marks).

## Full reference

The full API index (366 frozen entries, 41 provisional) is in
[docs/hosts/rust.md](https://github.com/3sln/emon/blob/main/docs/hosts/rust.md). Other hosts: [hosts](?c=hosts).

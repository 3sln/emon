# emon for Rust

The crate [`emon`](https://crates.io/crates/emon) is the reference host: every other host is held to its bytes.
Rust 2021 edition. The default build has no native dependency; it converts born-digital PDFs on its own, and the
optional adapters below draw and read the rest. Install with `cargo add emon`.

## Layered SDK preview

Use [reading and interpretation](../interpretation.md) for access to the original
words, field candidates and optional locale dictionaries. The following example
runs against the packaged crate. Use a configured OCR adapter for scans.

<!-- snippet: docs/snippets/rust/interpret.rs -->
```rust
use emon::{Engine, Input, Options, HtmlOptions};
use emon::interpretation::Dictionary;
use emon::lexicons::{fi, sv};

fn process(engine: &Engine, bytes: Vec<u8>) -> Result<String, emon::Error> {
    let mut dictionary = Dictionary::from_shards([
        fi::generic::SHARD, fi::receipt::SHARD,
        sv::generic::SHARD, sv::receipt::SHARD,
        "011fiFI\tOma summa\n",
    ]).expect("valid application vocabulary");
    let input = Input::bytes(bytes).with_locale_guess("fi-FI");
    let reading = engine.recognize(input, &Options::default())?;
    let mut layout = reading.reconstruct()?;
    let result = layout.interpret(&mut dictionary);
    for row in result.rows() {
        println!("{} = {}", row.label, row.value);
        if row.conflict {
            for other in &row.alternatives {
                println!("  also read {} at {:?}", other.value, other.value_words);
            }
        }
    }
    let _html = result.to_html(&HtmlOptions::default());
    Ok(result.to_json())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::new(emon::Config::default());
    let json = process(&engine, std::fs::read("report.pdf")?)?;
    assert!(json.contains("\"emon-interpretation\":2"));
    Ok(())
}
```

## First conversion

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

`Engine::new(Config)` is made once and reused; `convert` takes an input and an `Options` and gives a `Model`; the
Model is serialised with `serialize(&Output::Html(..))` or `to_html` / `to_json`. This program is compiled and run
against the built crate by `bb package --check`.

## The shape of the API

| You | Rust |
|---|---|
| say what to do | `Options` (what a conversion does) and `Config` (ports, limits, chunk size); or one `key=value` text through `parse_options(text) -> Result<Parsed, String>`, where `Parsed { options, config, .. }` ([docs/options.md](../options.md)) |
| give a document | `Input`: `Input::bytes(Vec<u8>)`, `Input::seekable(R: Read + Seek)` (read lazily), `Input::spooled(R: Read, max)` (read into memory up to `max`), `Input::new(impl ByteSource)`, then `.with_password(..)`. `convert` and `intake` take anything `Into<Inputs>`: one `Input`, a `Vec<Input>` (several inputs make one document), a `Vec<u8>` or a `&[u8]` |
| convert | `Engine::convert(inputs, &Options) -> Result<Model, Error>`; `convert_stats` also gives the `RunStats`; `intake` is stage 0 alone (format, version, page count, encryption); `record` and `replay` keep and re-run a transcript of the port answers |
| read the result | `Model::root()`, `find(Kind)`, `pages()`, `furniture()`, `dropped()`, `assets()`; a `Node` has `kind()`, `text()`, `children()`, `inlines()`, `regions()`, `sources()`, `conf()`, `flags()`, `attr(name)`, `parent()` |
| write the result | `Model::to_html(&HtmlOptions)`, `to_json(&JsonOptions)`, `serialize(&Output)`; `Model::evidence()` with `keep_evidence` |
| route on a failure | `Error::name()`, a `match` on the variants of `Error` |

Coordinates in `Region` and `Page` are integers in centipoints (1/100 point), top-left origin; the JSON and the HTML
write points. A byte source is any `ByteSource` (`len`, `read_at`); the library never opens a path or touches the
network.

## A tour

<!-- snippet: docs/snippets/rust/tour.rs -->
```rust
use emon::{parse_options, Engine, Input, Kind};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // One text says what to do, limits included (docs/options.md).
    let parsed = parse_options("ocr=0\nlimit.pages=500")?;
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

An `Error` is an enum: `NoInput`, `Limit { name, limit, actual }`, `PasswordRequired { input }`,
`PasswordIncorrect { input }`, `EncryptionUnsupported { input }`, `UnsupportedFormat { input }`,
`Damaged { input, status }`, `SourceChanged { input }`, `Io { input, message }`, `Unsupported(..)`, `Plan(..)`,
`Internal(..)`. `Error::name()` is the stable name of [docs/options.md](../options.md#errors); `input` is the
position of the input in the list. Limits are in the options text (`limit.pages=500`) or, as `(kind, value)` pairs,
in `Config::limits`.

## Pages that need drawing and reading: pdfium and Tesseract

A page is drawn by a `Renderer` and read by an `Ocr`; both are traits in `Config` (`renderer: Option<Arc<dyn Renderer>>`,
`ocr: Option<OcrPort>`). With neither, a request for them is answered `unsupported` and the text layer stands alone,
so a born-digital PDF needs neither. The crate ships two adapters, which are **provisional** (outside the freeze of
`api/surface.edn`) and compiled only when asked:

- `emon::pdfium::Pdfium`, under `RUSTFLAGS="--cfg pdfium"`, linking `libpdfium` (the `-L` path is yours).
  `--cfg pdfium_dl` loads the library at run time instead, with `emon::pdfium::load("/path/to/libpdfium.so")`; the
  command-line tool uses that.
- `emon::tess::TessOcr`, under the cargo feature `tesseract` (`emon = { version = "0.1", features = ["tesseract"] }`),
  linking `libtesseract` and `libleptonica`. `TessOcr::new(None)` finds the models in `$TESSDATA_PREFIX` and the usual
  places; `TessOcr::with_languages(dir, &langs)` takes the models to read with, a `&[String]` such as `eng`, `deu`.

This program converts a scan with both. It is built and run against the built crate by `bb package --check` on a machine
that has pdfium and Tesseract installed (it prints a NOTE and skips them on one that does not, as a CI runner does):

<!-- snippet: docs/snippets/rust/native.rs -->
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

Build it with `RUSTFLAGS="--cfg pdfium -L native=/path/to/pdfium/lib -L native=/opt/homebrew/lib"`
(adjust the paths; on macOS add `-C link-arg=-Wl,-rpath,/path/to/pdfium/lib`). pdfium builds are at
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (emon is tested with `chromium/8076`);
Tesseract and Leptonica from your package manager, with the `eng` and `osd` models. To bring your own engine instead,
implement `Renderer` (`render(source, password, &RenderRequest) -> Result<Bitmap, RenderError>`, RGB pixels) or `Ocr`
(its answers are the flat records of `emon.ocrport`; prefer the adapter). JBIG2 and JPEG 2000 images are not decoded:
`Config::pdf_codecs` is the hook, and nothing ships to fill it.

## Notes

- `Engine`, the ports and the byte sources are `Send + Sync` by their trait bounds; give each thread a conversion of its own.
  `parallel=N` spreads the work of one conversion over N threads of emon's own (the Model is the serial run's bytes).
- Limits can also be set for the process with `EMON_LIMIT_*` ([docs/options.md](../options.md#limits)); a value in `Config` or
  in the options text beats it.
- The `no_retarget` test setting of `Options` is not in the published crate (`bb package --check` proves it).

## Self-hosting packs and showing their status (DEVLOG D933)

A pack is a few model files (an engine's models; `tess-fast-eng` is `eng.traineddata`). Each file has a plain name, a SHA-256 and a size, and **whatever comes back from any source is verified against that SHA-256 and size before it is used**.

**Where the files are.** The library asks, in this order: the content-addressed mirror `https://emon-packs.3sln.com/sha256/<hex>`, then the GitHub `packs` release asset `https://github.com/3sln/emon/releases/download/packs/<id>@<rev>-<file>` (the fallback; release assets are not a CDN), then your own mirrors. The request your hook gets names, for each file of the pack, its name, SHA-256 (lower-case hex), size and these URLs in order.

**To host the files yourself:** download them from the GitHub `packs` release, serve them from your server or CDN under `/sha256/<hex>` (or any layout you like), then either add the base URL (or a template with `{sha}`, `{id}`, `{rev}`, `{file}`) as a mirror, so the default loader tries it after the defaults (or instead of them), or answer the hook yourself with bytes or a path (your own download, your own assets), or `fetch`.

**Downloading** is a host's: the Rust library has no HTTP client (D913). The CLI downloads with the system `curl` (HTTPS only), tries the URLs in order, and the library verifies, writes atomically into the pack store (`$EMON_PACK_CACHE`, else the user cache directory) as `<id>@<rev>/<file>`, and, once a new revision of a pack is whole and verified, deletes that pack's older revisions (a failed or partial download deletes nothing). **To override it:** `packs().set_fetcher(f)` sets your own transport (it is given each file and tells which URL it tries); `packs().set_mirrors(list, replace)` adds mirrors or replaces the defaults (`$EMON_PACKS_URL` is a comma list that replaces); `emon::packs::file_urls` is the one definition of the URL order.

**Status.** Each pack is `missing`, `queued`, `downloading` (bytes done of total, from which mirror), `verifying`, `ready` (at its revision) or `failed` (why, and whether the next request tries again), for the library's downloads, your `ensure` and the bytes or path your hook provides alike. `packs().status(None)` and `status(Some(id))` are snapshots, `set_status_hook` the callback, `summary()` has `busy`, `active_downloads` and `progress()`; `engines.engine_ready()` lists which engines can read now.

<!-- unverified: shown for shape; each host's pack tests run these calls (D933) -->
```rust
let packs = engines.packs();
packs.set_mirrors(vec!["https://packs.example.com".to_string()], false); // https://packs.example.com/sha256/<hex>, after the defaults
// the hook (`emon::packs::PackNeededFn`) is given `PackRequest.files`: each file's name, sha256, bytes and urls (best first)
```

<!-- bb docs:begin api-index -->
<details><summary>The public API of the rust host: 770 entries, and 41 provisional (generated from <code>api/surface.edn</code>)</summary>

Frozen: `bb api-diff` fails on a removal or a change (DEVLOG D527). One row per name; members are `Owner.member` or `Owner#member` or `Owner::member`.

| Name | Signature |
|---|---|
| `emon::Asset` | `struct<'a> derive(Clone,Copy) +private` |
| `emon::Asset::bytes` | `fn (&self) -> Vec<u8>` |
| `emon::Asset::dpi` | `fn (&self) -> Option<i32>` |
| `emon::Asset::flags` | `fn (&self) -> Vec<String>` |
| `emon::Asset::from` | `fn (&self) -> String` |
| `emon::Asset::height` | `fn (&self) -> i32` |
| `emon::Asset::id` | `fn (&self) -> i32` |
| `emon::Asset::impl std::fmt::Debug` | `impl` |
| `emon::Asset::media_type` | `fn (&self) -> String` |
| `emon::Asset::name` | `fn (&self) -> String` |
| `emon::Asset::object` | `fn (&self) -> Option<i32>` |
| `emon::Asset::origin` | `fn (&self) -> String` |
| `emon::Asset::sha256` | `fn (&self) -> String` |
| `emon::Asset::uses` | `fn (&self) -> Vec<AssetUse>` |
| `emon::Asset::width` | `fn (&self) -> i32` |
| `emon::AssetFile` | `struct derive(Clone,Debug,PartialEq)` |
| `emon::AssetFile::bytes` | `field Vec<u8>` |
| `emon::AssetFile::media_type` | `field String` |
| `emon::AssetFile::name` | `field String` |
| `emon::AssetUse` | `struct derive(Clone,Debug,PartialEq)` |
| `emon::AssetUse::node` | `field i32` |
| `emon::AssetUse::region` | `field Region` |
| `emon::Assets` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::Assets::Figures` | `variant` |
| `emon::Assets::Images` | `variant` |
| `emon::Assets::None` | `variant` |
| `emon::Attr` | `enum derive(Clone,Debug,PartialEq)` |
| `emon::Attr::Bool` | `variant (bool)` |
| `emon::Attr::Int` | `variant (i32)` |
| `emon::Attr::Node` | `variant (i32)` |
| `emon::Attr::Text` | `variant (String)` |
| `emon::ByteSource` | `trait: Send + Sync` |
| `emon::ByteSource::as_slice` | `fn provided (&self) -> Option<&[u8]>` |
| `emon::ByteSource::grouped_images` | `fn provided (&self) -> Option<Vec<Input>>` |
| `emon::ByteSource::len` | `fn required (&self) -> u64` |
| `emon::ByteSource::read_at` | `fn required (&self, u64, &mut [u8]) -> io::Result<usize>` |
| `emon::BytesSource` | `struct (Vec<u8>)` |
| `emon::BytesSource::impl ByteSource` | `impl` |
| `emon::BytesSource::new` | `fn (&[u8]) -> BytesSource` |
| `emon::Capture` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::Capture::Auto` | `variant` |
| `emon::Capture::Photos` | `variant` |
| `emon::Capture::Scan` | `variant` |
| `emon::Clip` | `struct derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::Clip::h` | `field i32` |
| `emon::Clip::w` | `field i32` |
| `emon::Clip::x` | `field i32` |
| `emon::Clip::y` | `field i32` |
| `emon::CodecFail` | `enum derive(Clone,Debug,PartialEq)` |
| `emon::CodecFail::Failed` | `variant (String)` |
| `emon::CodecFail::Limit` | `variant (u64)` |
| `emon::CodecFail::Unsupported` | `variant (String)` |
| `emon::Config` | `struct derive(Clone,Debug)` |
| `emon::Config::chunk_size` | `field usize` |
| `emon::Config::fetch_rounds` | `field i32` |
| `emon::Config::impl Default` | `impl` |
| `emon::Config::limits` | `field Vec<(i32,i32)>` |
| `emon::Config::max_rounds` | `field i32` |
| `emon::Config::ocr` | `field Option<OcrPort>` |
| `emon::Config::parallel` | `field i32` |
| `emon::Config::pdf_codecs` | `field Option<Arc<dyn PdfCodecs>>` |
| `emon::Config::renderer` | `field Option<Arc<dyn Renderer>>` |
| `emon::Config::simulate_async` | `field bool` |
| `emon::Detail` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::Detail::Blocks` | `variant` |
| `emon::Detail::Lines` | `variant` |
| `emon::Dropped` | `struct derive(Clone,Debug,PartialEq)` |
| `emon::Dropped::page` | `field i32` |
| `emon::Dropped::reason` | `field String` |
| `emon::Dropped::region` | `field Region` |
| `emon::Dropped::text` | `field String` |
| `emon::Engine` | `struct +private` |
| `emon::Engine::convert` | `fn (&self, impl Into<Inputs>, &Options) -> Result<Model, Error>` |
| `emon::Engine::convert_stats` | `fn (&self, impl Into<Inputs>, &Options) -> Result<(Model, RunStats), Error>` |
| `emon::Engine::intake` | `fn (&self, impl Into<Inputs>) -> Result<Vec<Intake>, Error>` |
| `emon::Engine::new` | `fn (Config) -> Engine` |
| `emon::Engine::recognize` | `fn (&self, impl Into<Document>, &Options) -> Result<Reading, Error>` |
| `emon::Engine::record` | `fn (&self, impl Into<Inputs>, &Options) -> Result<(Model, Transcript), Error>` |
| `emon::Engine::register_photos` | `fn (&self, &[Input]) -> Option<RegisteredPhotos>` |
| `emon::Engine::replay` | `fn (&self, impl Into<Inputs>, &Options, &Transcript) -> Result<Model, Error>` |
| `emon::Engine::replay_reading` | `fn (&self, impl Into<Document>, &Options, &Transcript) -> Result<Reading, Error>` |
| `emon::Engine::resolve_photos` | `fn (&self, &[Input], &Options, Option<&str>, &mut Dictionary, u8) -> Result<Resolution, Error>` |
| `emon::Error` | `enum derive(Clone,Debug,PartialEq)` |
| `emon::Error::Damaged` | `variant { input: usize,status: String }` |
| `emon::Error::EncryptionUnsupported` | `variant { input: usize }` |
| `emon::Error::Internal` | `variant (String)` |
| `emon::Error::Io` | `variant { input: usize,message: String }` |
| `emon::Error::Limit` | `variant { name: String,limit: i64,actual: i64 }` |
| `emon::Error::NoInput` | `variant` |
| `emon::Error::PasswordIncorrect` | `variant { input: usize }` |
| `emon::Error::PasswordRequired` | `variant { input: usize }` |
| `emon::Error::Plan` | `variant (PlanError)` |
| `emon::Error::SourceChanged` | `variant { input: usize }` |
| `emon::Error::Unsupported` | `variant (&'static str)` |
| `emon::Error::UnsupportedFormat` | `variant { input: usize }` |
| `emon::Error::impl From<PlanError>` | `impl` |
| `emon::Error::impl std::error::Error` | `impl` |
| `emon::Error::impl std::fmt::Display` | `impl` |
| `emon::Error::name` | `fn (&self) -> String` |
| `emon::Furniture` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::Furniture::Drop` | `variant` |
| `emon::Furniture::Keep` | `variant` |
| `emon::Furniture::Policy` | `variant` |
| `emon::HtmlAssets` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::HtmlAssets::External` | `variant` |
| `emon::HtmlAssets::Inline` | `variant` |
| `emon::HtmlAssets::Omit` | `variant` |
| `emon::HtmlOptions` | `struct derive(Clone,Debug)` |
| `emon::HtmlOptions::align_style` | `field bool` |
| `emon::HtmlOptions::asset_prefix` | `field String` |
| `emon::HtmlOptions::assets` | `field HtmlAssets` |
| `emon::HtmlOptions::confidence_below` | `field Option<u32>` |
| `emon::HtmlOptions::furniture_drop` | `field bool` |
| `emon::HtmlOptions::geometry` | `field bool` |
| `emon::HtmlOptions::ids` | `field bool` |
| `emon::HtmlOptions::impl Default` | `impl` |
| `emon::HtmlOptions::initials_plain` | `field bool` |
| `emon::HtmlOptions::ledger` | `field bool` |
| `emon::HtmlOptions::milestones` | `field bool` |
| `emon::HtmlOptions::pretty` | `field bool` |
| `emon::HtmlOptions::readings` | `field bool` |
| `emon::Input` | `struct derive(Clone)` |
| `emon::Input::bytes` | `fn (Vec<u8>) -> Input` |
| `emon::Input::images` | `fn (impl IntoIterator<Item = Input>) -> io::Result<Input>` |
| `emon::Input::impl From<&[u8]>` | `impl` |
| `emon::Input::impl From<Vec<u8>>` | `impl` |
| `emon::Input::impl std::fmt::Debug` | `impl` |
| `emon::Input::new` | `fn (impl ByteSource + 'static) -> Input` |
| `emon::Input::password` | `field Option<Vec<u8>>` |
| `emon::Input::seekable` | `fn <R: Read + Seek + Send + 'static>(R) -> io::Result<Input>` |
| `emon::Input::source` | `field Arc<dyn ByteSource>` |
| `emon::Input::spooled` | `fn <R: Read>(R, u64) -> io::Result<Input>` |
| `emon::Input::with_locale_guess` | `fn (self, impl Into<String>) -> Document` |
| `emon::Input::with_password` | `fn (mut self, impl Into<Vec<u8>>) -> Input` |
| `emon::Inputs` | `struct (pub Vec<Input>)` |
| `emon::Inputs::impl From<&[u8; N]>` | `impl` |
| `emon::Inputs::impl From<&[u8]>` | `impl` |
| `emon::Inputs::impl From<Input>` | `impl` |
| `emon::Inputs::impl From<Vec<Input>>` | `impl` |
| `emon::Inputs::impl From<Vec<u8>>` | `impl` |
| `emon::Intake` | `struct derive(Clone,Debug,PartialEq)` |
| `emon::Intake::bytes` | `field u64` |
| `emon::Intake::encrypted` | `field bool` |
| `emon::Intake::format` | `field &'static str` |
| `emon::Intake::pages` | `field usize` |
| `emon::Intake::version` | `field (i32,i32)` |
| `emon::JsonOptions` | `struct derive(Clone,Copy,Debug,Default)` |
| `emon::JsonOptions::pretty` | `field bool` |
| `emon::Kind` | `struct (pub i32) derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::Kind::name` | `fn (&self) -> String` |
| `emon::Kind::named` | `fn (&str) -> Option<Kind>` |
| `emon::KindMux` | `struct +private` |
| `emon::KindMux::impl Default` | `impl` |
| `emon::KindMux::impl Fulfiller` | `impl` |
| `emon::KindMux::new` | `fn () -> KindMux` |
| `emon::KindMux::with` | `fn (mut self, &[i32], Box<dyn Fulfiller>) -> KindMux` |
| `emon::Mark` | `struct derive(Clone,Debug,PartialEq)` |
| `emon::Mark::confidence` | `field Option<f64>` |
| `emon::Mark::length` | `field i32` |
| `emon::Mark::node_id` | `field i32` |
| `emon::Mark::source` | `field String` |
| `emon::Mark::start` | `field i32` |
| `emon::Mark::tag` | `field String` |
| `emon::MarkCandidate` | `struct derive(Clone,Debug,Eq,PartialEq)` |
| `emon::MarkCandidate::length` | `field i32` |
| `emon::MarkCandidate::node_id` | `field i32` |
| `emon::MarkCandidate::start` | `field i32` |
| `emon::MarkCandidate::text` | `field String` |
| `emon::MarkError` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::MarkError::InvalidConfidence` | `variant` |
| `emon::MarkError::InvalidIdentifier` | `variant` |
| `emon::MarkError::InvalidNode` | `variant (i32)` |
| `emon::MarkError::InvalidSpan` | `variant (i32)` |
| `emon::MarkError::OverlayTooLarge` | `variant` |
| `emon::MarkError::impl std::error::Error` | `impl` |
| `emon::MarkError::impl std::fmt::Display` | `impl` |
| `emon::Model` | `struct +private` |
| `emon::Model::add_metadata` | `fn (&mut self, i32, &interpretation::Annotations) -> bool` |
| `emon::Model::asset` | `fn (&self, i32) -> Option<Asset<'_>>` |
| `emon::Model::asset_files` | `fn (&self) -> Vec<AssetFile>` |
| `emon::Model::assets` | `fn (&self) -> Vec<Asset<'_>>` |
| `emon::Model::dropped` | `fn (&self) -> Vec<Dropped>` |
| `emon::Model::evidence` | `fn (&self) -> Option<&str>` |
| `emon::Model::find` | `fn (&self, Kind) -> Vec<Node<'_>>` |
| `emon::Model::furniture` | `fn (&self) -> Vec<Node<'_>>` |
| `emon::Model::mark_candidates` | `fn (&self) -> Vec<MarkCandidate>` |
| `emon::Model::node` | `fn (&self, i32) -> Option<Node<'_>>` |
| `emon::Model::node_count` | `fn (&self) -> usize` |
| `emon::Model::pages` | `fn (&self) -> Vec<Page>` |
| `emon::Model::root` | `fn (&self) -> Node<'_>` |
| `emon::Model::serialize` | `fn (&self, &Output) -> String` |
| `emon::Model::source` | `fn (&self) -> &Intake` |
| `emon::Model::to_html` | `fn (&self, &HtmlOptions) -> String` |
| `emon::Model::to_json` | `fn (&self, &JsonOptions) -> String` |
| `emon::Model::with_mark_terms` | `fn <'a>(&self, impl IntoIterator<Item = (&'a Mark, Option<&'a str>)>) -> Result<Self, MarkError>` |
| `emon::Model::with_marks` | `fn (&self, &[Mark]) -> Result<Self, MarkError>` |
| `emon::Node` | `struct<'a> derive(Clone,Copy) +private` |
| `emon::Node::asset` | `fn (&self) -> Option<Asset<'a>>` |
| `emon::Node::attr` | `fn (&self, &str) -> Option<Attr>` |
| `emon::Node::blocks` | `fn (&self) -> Vec<Node<'a>>` |
| `emon::Node::children` | `fn (&self) -> Vec<Node<'a>>` |
| `emon::Node::conf` | `fn (&self) -> i32` |
| `emon::Node::flags` | `fn (&self) -> i32` |
| `emon::Node::id` | `fn (&self) -> i32` |
| `emon::Node::impl std::fmt::Debug` | `impl` |
| `emon::Node::index` | `fn (&self) -> usize` |
| `emon::Node::inlines` | `fn (&self) -> Vec<Node<'a>>` |
| `emon::Node::is_inline` | `fn (&self) -> bool` |
| `emon::Node::kind` | `fn (&self) -> Kind` |
| `emon::Node::metadata` | `fn (&self) -> Vec<interpretation::Annotations>` |
| `emon::Node::noasset` | `fn (&self) -> Option<String>` |
| `emon::Node::parent` | `fn (&self) -> Option<Node<'a>>` |
| `emon::Node::regions` | `fn (&self) -> Vec<Region>` |
| `emon::Node::sources` | `fn (&self) -> Vec<String>` |
| `emon::Node::text` | `fn (&self) -> String` |
| `emon::Ocr` | `trait: Send + Sync` |
| `emon::Ocr::fulfil` | `fn required (&self, &plan::Request, &plan::Bitmaps, bool) -> Result<plan::Answer, PlanError>` |
| `emon::Ocr::producer` | `fn provided (&self) -> Vec<(String, String)>` |
| `emon::OcrCompose` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::OcrCompose::Keep` | `variant` |
| `emon::OcrCompose::Vote` | `variant` |
| `emon::OcrEngine` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::OcrEngine::AppleVision` | `variant` |
| `emon::OcrEngine::MlkitText` | `variant` |
| `emon::OcrEngine::PpOcr` | `variant` |
| `emon::OcrEngine::PpOcrAlone` | `variant` |
| `emon::OcrEngine::Tesseract` | `variant` |
| `emon::OcrEngine::WindowsMediaOcr` | `variant` |
| `emon::OcrEngine::uses_pp` | `fn (self) -> bool` |
| `emon::OcrEngine::uses_tesseract` | `fn (self) -> bool` |
| `emon::OcrPort` | `struct (pub Arc<dyn Ocr>) derive(Clone)` |
| `emon::OcrPort::impl std::fmt::Debug` | `impl` |
| `emon::OcrReadings` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::OcrReadings::All` | `variant` |
| `emon::OcrReadings::Disagree` | `variant` |
| `emon::OcrReadings::Off` | `variant` |
| `emon::OcrScope` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::OcrScope::Full` | `variant` |
| `emon::OcrScope::Witness` | `variant` |
| `emon::Options` | `struct derive(Clone,Debug)` |
| `emon::Options::asset_bytes` | `field i32` |
| `emon::Options::asset_dpi` | `field i32` |
| `emon::Options::asset_pixels` | `field i32` |
| `emon::Options::asset_signatures` | `field bool` |
| `emon::Options::assets` | `field Assets` |
| `emon::Options::assets_bytes` | `field i32` |
| `emon::Options::capture` | `field Capture` |
| `emon::Options::detail` | `field Detail` |
| `emon::Options::furniture` | `field Furniture` |
| `emon::Options::impl Default` | `impl` |
| `emon::Options::keep_evidence` | `field bool` |
| `emon::Options::locale` | `field Option<String>` |
| `emon::Options::ocr` | `field i32` |
| `emon::Options::ocr_compose` | `field OcrCompose` |
| `emon::Options::ocr_engine` | `field OcrEngine` |
| `emon::Options::ocr_readings` | `field OcrReadings` |
| `emon::Options::ocr_scope` | `field OcrScope` |
| `emon::Output` | `enum derive(Clone,Debug)` |
| `emon::Output::Html` | `variant (HtmlOptions)` |
| `emon::Output::Json` | `variant (JsonOptions)` |
| `emon::Page` | `struct derive(Clone,Debug,PartialEq)` |
| `emon::Page::height` | `field i32` |
| `emon::Page::kind` | `field String` |
| `emon::Page::label` | `field Option<String>` |
| `emon::Page::number` | `field i32` |
| `emon::Page::rotation` | `field i32` |
| `emon::Page::width` | `field i32` |
| `emon::Parsed` | `struct derive(Clone,Debug)` |
| `emon::Parsed::config` | `field Config` |
| `emon::Parsed::js_ocr` | `field bool` |
| `emon::Parsed::js_render` | `field bool` |
| `emon::Parsed::options` | `field Options` |
| `emon::Parsed::producer` | `field Vec<(String,String)>` |
| `emon::Parsed::record` | `field bool` |
| `emon::PdfCodecs` | `trait: Send + Sync + std::fmt::Debug` |
| `emon::PdfCodecs::jbig2` | `fn required (&self, &[u8], &[u8], u64) -> Result<Pix, CodecFail>` |
| `emon::PdfCodecs::jpx` | `fn required (&self, &[u8], u64) -> Result<Pix, CodecFail>` |
| `emon::Pix` | `struct derive(Clone,Debug,PartialEq)` |
| `emon::Pix::bilevel` | `field bool` |
| `emon::Pix::ch` | `field i32` |
| `emon::Pix::h` | `field i32` |
| `emon::Pix::px` | `field Vec<u8>` |
| `emon::Pix::w` | `field i32` |
| `emon::Region` | `struct derive(Clone,Copy,Debug,PartialEq)` |
| `emon::Region::page` | `field i32` |
| `emon::Region::x0` | `field i32` |
| `emon::Region::x1` | `field i32` |
| `emon::Region::y0` | `field i32` |
| `emon::Region::y1` | `field i32` |
| `emon::RenderError` | `enum derive(Clone,Debug,Eq,PartialEq)` |
| `emon::RenderError::Failed` | `variant (String)` |
| `emon::RenderError::Unsupported` | `variant (String)` |
| `emon::RenderError::impl std::error::Error` | `impl` |
| `emon::RenderError::impl std::fmt::Display` | `impl` |
| `emon::RenderFulfiller` | `struct +private` |
| `emon::RenderFulfiller::for_input` | `fn (Arc<dyn Renderer>, usize, RenderInput) -> RenderFulfiller` |
| `emon::RenderFulfiller::fulfil` | `fn (&self, &Request) -> Result<Answer, PlanError>` |
| `emon::RenderFulfiller::impl Fulfiller` | `impl` |
| `emon::RenderFulfiller::new` | `fn (Arc<dyn Renderer>, Vec<RenderInput>) -> RenderFulfiller` |
| `emon::RenderInput` | `struct derive(Clone)` |
| `emon::RenderInput::password` | `field Option<Vec<u8>>` |
| `emon::RenderInput::source` | `field Arc<dyn ByteSource>` |
| `emon::RenderRequest` | `struct derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::RenderRequest::clip` | `field Option<Clip>` |
| `emon::RenderRequest::dpi` | `field i32` |
| `emon::RenderRequest::layer` | `field i32` |
| `emon::RenderRequest::page` | `field i32` |
| `emon::Renderer` | `trait: Send + Sync + std::fmt::Debug` |
| `emon::Renderer::exact_crop` | `fn provided (&self) -> bool` |
| `emon::Renderer::layers` | `fn provided (&self) -> u32` |
| `emon::Renderer::render` | `fn required (&self, &dyn ByteSource, Option<&[u8]>, &RenderRequest) -> Result<Bitmap, RenderError>` |
| `emon::RunStats` | `struct derive(Clone,Debug,Default,PartialEq)` |
| `emon::RunStats::attempts` | `field i32` |
| `emon::RunStats::bytes_fetched` | `field u64` |
| `emon::RunStats::bytes_requests` | `field i32` |
| `emon::RunStats::fetch_rounds` | `field i32` |
| `emon::RunStats::finish_us` | `field u64` |
| `emon::RunStats::fulfil_us` | `field [u64; 8]` |
| `emon::RunStats::input_bytes` | `field u64` |
| `emon::RunStats::page_requests` | `field Vec<i32>` |
| `emon::RunStats::page_rounds` | `field Vec<i32>` |
| `emon::RunStats::pages_us` | `field u64` |
| `emon::RunStats::pass_us` | `field u64` |
| `emon::RunStats::requests` | `field i32` |
| `emon::RunStats::source_reads` | `field u32` |
| `emon::SeekSource` | `struct<R: Read + Seek + Send> +private` |
| `emon::SeekSource::impl ByteSource` | `impl` |
| `emon::SeekSource::new` | `fn (R) -> io::Result<SeekSource<R>>` |
| `emon::SpoolSource` | `struct (Vec<u8>)` |
| `emon::SpoolSource::impl ByteSource` | `impl` |
| `emon::SpoolSource::spool` | `fn <R: Read>(R, u64) -> io::Result<SpoolSource>` |
| `emon::Transcript` | `struct derive(Clone,Debug,Default)` |
| `emon::Transcript::check_inputs` | `fn (&self, &[(i32, i32)]) -> Result<(), PlanError>` |
| `emon::Transcript::engines` | `field Vec<(i32,i32,i32)>` |
| `emon::Transcript::entries` | `field Vec<Entry>` |
| `emon::Transcript::from_files` | `fn (&BTreeMap<String, Vec<u8>>) -> Result<Transcript, PlanError>` |
| `emon::Transcript::inputs` | `field Vec<(i32,i32)>` |
| `emon::Transcript::producer` | `field Vec<(String,String)>` |
| `emon::Transcript::to_files` | `fn (&self) -> Vec<(String, Vec<u8>)>` |
| `emon::interpretation::Annotation` | `enum derive(Clone,Debug,Eq,PartialEq)` |
| `emon::interpretation::Annotation::Integer` | `variant (i32)` |
| `emon::interpretation::Annotation::Text` | `variant (String)` |
| `emon::interpretation::Annotations` | `type = std::collections::BTreeMap<String,Annotation>` |
| `emon::interpretation::Dictionary` | `struct +private` |
| `emon::interpretation::Dictionary::from_shards` | `fn <I,S>(I) -> Result<Self, String> where I: IntoIterator<Item = S>, S: AsRef<str>,` |
| `emon::interpretation::Dictionary::parse` | `fn (&str) -> Result<Self, String>` |
| `emon::interpretation::Document` | `type = Model` |
| `emon::interpretation::Facet` | `struct derive(Clone,Debug,Eq,PartialEq)` |
| `emon::interpretation::Facet::key` | `field String` |
| `emon::interpretation::Facet::metadata` | `field usize` |
| `emon::interpretation::Facet::node` | `field i32` |
| `emon::interpretation::Facet::parent` | `field Option<usize>` |
| `emon::interpretation::Index` | `struct +private` |
| `emon::interpretation::Index::facets` | `field Vec<Facet>` |
| `emon::interpretation::Index::find` | `fn <'a>(&'a self, &'a str) -> impl Iterator<Item = &'a Facet>` |
| `emon::interpretation::Index::price_rows` | `field Option<processing::PriceRows>` |
| `emon::interpretation::Index::to_json` | `fn (&self) -> String` |
| `emon::interpretation::Interpretation` | `struct<'a> +private` |
| `emon::interpretation::Interpretation::annotations` | `field String` |
| `emon::interpretation::Interpretation::candidates` | `fn (&self) -> impl Iterator<Item = Row> + '_` |
| `emon::interpretation::Interpretation::model` | `field &'a Model` |
| `emon::interpretation::Interpretation::rows` | `fn (&self) -> impl Iterator<Item = Row> + '_` |
| `emon::interpretation::Interpretation::sections` | `fn (&self) -> impl Iterator<Item = SemanticSection> + '_` |
| `emon::interpretation::Interpretation::to_html` | `fn (&self, &HtmlOptions) -> String` |
| `emon::interpretation::Interpretation::to_json` | `fn (&self) -> String` |
| `emon::interpretation::Resolution` | `struct +private` |
| `emon::interpretation::Resolution::document` | `field Document` |
| `emon::interpretation::Resolution::index` | `field Index` |
| `emon::interpretation::Resolution::to_html` | `fn (&self, &HtmlOptions) -> String` |
| `emon::interpretation::Resolution::to_json` | `fn (&self) -> String` |
| `emon::interpretation::Row` | `struct derive(Clone,Debug,Eq,PartialEq)` |
| `emon::interpretation::Row::alternatives` | `field Vec<Row>` |
| `emon::interpretation::Row::conflict` | `field bool` |
| `emon::interpretation::Row::continuation_word` | `field Option<i32>` |
| `emon::interpretation::Row::decimal` | `field Option<String>` |
| `emon::interpretation::Row::edits` | `field i32` |
| `emon::interpretation::Row::field_id` | `field i32` |
| `emon::interpretation::Row::field_key` | `field String` |
| `emon::interpretation::Row::label` | `field String` |
| `emon::interpretation::Row::label_words` | `field std::ops::Range<i32>` |
| `emon::interpretation::Row::ocr_confidence` | `field i32` |
| `emon::interpretation::Row::role` | `field String` |
| `emon::interpretation::Row::score` | `field i32` |
| `emon::interpretation::Row::score_margin` | `field Option<i32>` |
| `emon::interpretation::Row::selected` | `field bool` |
| `emon::interpretation::Row::sensitivity` | `field String` |
| `emon::interpretation::Row::support` | `field Option<Support>` |
| `emon::interpretation::Row::support_word` | `field Option<i32>` |
| `emon::interpretation::Row::value` | `field String` |
| `emon::interpretation::Row::value_words` | `field std::ops::Range<i32>` |
| `emon::interpretation::SemanticCell` | `struct derive(Clone,Debug,Eq,PartialEq)` |
| `emon::interpretation::SemanticCell::column` | `field String` |
| `emon::interpretation::SemanticCell::continuation` | `field Option<std::ops::Range<i32>>` |
| `emon::interpretation::SemanticCell::field_id` | `field Option<i32>` |
| `emon::interpretation::SemanticCell::value` | `field String` |
| `emon::interpretation::SemanticCell::words` | `field std::ops::Range<i32>` |
| `emon::interpretation::SemanticColumn` | `struct derive(Clone,Debug,Eq,PartialEq)` |
| `emon::interpretation::SemanticColumn::annotations` | `field Annotations` |
| `emon::interpretation::SemanticColumn::key` | `field String` |
| `emon::interpretation::SemanticRow` | `struct derive(Clone,Debug,Eq,PartialEq)` |
| `emon::interpretation::SemanticRow::annotations` | `field Annotations` |
| `emon::interpretation::SemanticRow::cell` | `fn (&self, &str) -> Option<&SemanticCell>` |
| `emon::interpretation::SemanticRow::cells` | `field Vec<SemanticCell>` |
| `emon::interpretation::SemanticRow::children` | `field Vec<SemanticRow>` |
| `emon::interpretation::SemanticSection` | `struct derive(Clone,Debug,Eq,PartialEq)` |
| `emon::interpretation::SemanticSection::page` | `field i32` |
| `emon::interpretation::SemanticSection::tables` | `field Vec<SemanticTable>` |
| `emon::interpretation::SemanticTable` | `struct derive(Clone,Debug,Eq,PartialEq)` |
| `emon::interpretation::SemanticTable::annotations` | `field Annotations` |
| `emon::interpretation::SemanticTable::columns` | `field Vec<SemanticColumn>` |
| `emon::interpretation::SemanticTable::rows` | `field Vec<SemanticRow>` |
| `emon::interpretation::Support` | `enum derive(Clone,Copy,Debug,Eq,PartialEq)` |
| `emon::interpretation::Support::CashMinusChange` | `variant` |
| `emon::interpretation::Support::MatchesCash` | `variant` |
| `emon::interpretation::Support::MatchesPaymentTotal` | `variant` |
| `emon::interpretation::Support::MatchesQuantitySum` | `variant` |
| `emon::interpretation::Support::MatchesRowCount` | `variant` |
| `emon::interpretation::Support::Settlement` | `variant` |
| `emon::interpretation::Support::SubtotalWithAdjustments` | `variant` |
| `emon::is_option_key` | `fn (&str) -> bool` |
| `emon::label_cosine` | `fn (&[i32], &[i32]) -> Option<i32>` |
| `emon::label_parameters` | `fn (&[f64], &[f64]) -> Result<Vec<i32>, String>` |
| `emon::label_vectors` | `fn (&str, i32, &[u8], &[i32], bool) -> Vec<i32>` |
| `emon::lexicons::DOCUMENT` | `const &[&str] = &[ ar::document::SHARD, da::document::SHARD, de::document::SHARD, en::document::SHARD, es::document:...` |
| `emon::lexicons::EVERYTHING` | `const &[&str] = &[ ar::generic::SHARD, ar::receipt::SHARD, ar::statement::SHARD, ar::identity::SHARD, ar::document::...` |
| `emon::lexicons::FINANCE` | `const &[&str] = &[ ar::generic::SHARD, ar::receipt::SHARD, ar::statement::SHARD, ar::document::SHARD, da::generic::S...` |
| `emon::lexicons::IDENTITY` | `const &[&str] = &[ ar::identity::SHARD, da::identity::SHARD, de::identity::SHARD, en::identity::SHARD, en_my::identi...` |
| `emon::lexicons::INVOICES` | `const &[&str] = &[ ar::generic::SHARD, ar::document::SHARD, da::generic::SHARD, da::document::SHARD, de::generic::SH...` |
| `emon::lexicons::RECEIPTS` | `const &[&str] = &[ ar::generic::SHARD, ar::receipt::SHARD, ar::document::SHARD, da::generic::SHARD, da::receipt::SHA...` |
| `emon::lexicons::STATEMENTS` | `const &[&str] = &[ ar::generic::SHARD, ar::statement::SHARD, ar::document::SHARD, da::generic::SHARD, da::statement:...` |
| `emon::lexicons::ar::DOCUMENT` | `const &[&str] = &[super::ar::document::SHARD]` |
| `emon::lexicons::ar::FINANCE` | `const &[&str] = &[super::ar::generic::SHARD, super::ar::receipt::SHARD, super::ar::statement::SHARD, super::ar::docu...` |
| `emon::lexicons::ar::IDENTITY` | `const &[&str] = &[super::ar::identity::SHARD]` |
| `emon::lexicons::ar::INVOICES` | `const &[&str] = &[super::ar::generic::SHARD, super::ar::document::SHARD]` |
| `emon::lexicons::ar::RECEIPTS` | `const &[&str] = &[super::ar::generic::SHARD, super::ar::receipt::SHARD, super::ar::document::SHARD]` |
| `emon::lexicons::ar::STATEMENTS` | `const &[&str] = &[super::ar::generic::SHARD, super::ar::statement::SHARD, super::ar::document::SHARD]` |
| `emon::lexicons::ar::document::SHARD` | `const &str = ""` |
| `emon::lexicons::ar::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::ar::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::ar::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::ar::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::da::DOCUMENT` | `const &[&str] = &[super::da::document::SHARD]` |
| `emon::lexicons::da::FINANCE` | `const &[&str] = &[super::da::generic::SHARD, super::da::receipt::SHARD, super::da::statement::SHARD, super::da::docu...` |
| `emon::lexicons::da::IDENTITY` | `const &[&str] = &[super::da::identity::SHARD]` |
| `emon::lexicons::da::INVOICES` | `const &[&str] = &[super::da::generic::SHARD, super::da::document::SHARD]` |
| `emon::lexicons::da::RECEIPTS` | `const &[&str] = &[super::da::generic::SHARD, super::da::receipt::SHARD, super::da::document::SHARD]` |
| `emon::lexicons::da::STATEMENTS` | `const &[&str] = &[super::da::generic::SHARD, super::da::statement::SHARD, super::da::document::SHARD]` |
| `emon::lexicons::da::document::SHARD` | `const &str = ""` |
| `emon::lexicons::da::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::da::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::da::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::da::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::de::DOCUMENT` | `const &[&str] = &[super::de::document::SHARD]` |
| `emon::lexicons::de::FINANCE` | `const &[&str] = &[super::de::generic::SHARD, super::de::receipt::SHARD, super::de::statement::SHARD, super::de::docu...` |
| `emon::lexicons::de::IDENTITY` | `const &[&str] = &[super::de::identity::SHARD]` |
| `emon::lexicons::de::INVOICES` | `const &[&str] = &[super::de::generic::SHARD, super::de::document::SHARD]` |
| `emon::lexicons::de::RECEIPTS` | `const &[&str] = &[super::de::generic::SHARD, super::de::receipt::SHARD, super::de::document::SHARD]` |
| `emon::lexicons::de::STATEMENTS` | `const &[&str] = &[super::de::generic::SHARD, super::de::statement::SHARD, super::de::document::SHARD]` |
| `emon::lexicons::de::document::SHARD` | `const &str = ""` |
| `emon::lexicons::de::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::de::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::de::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::de::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::en::DOCUMENT` | `const &[&str] = &[super::en::document::SHARD]` |
| `emon::lexicons::en::FINANCE` | `const &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::statement::SHARD, super::en::docu...` |
| `emon::lexicons::en::IDENTITY` | `const &[&str] = &[super::en::identity::SHARD]` |
| `emon::lexicons::en::INVOICES` | `const &[&str] = &[super::en::generic::SHARD, super::en::document::SHARD]` |
| `emon::lexicons::en::RECEIPTS` | `const &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::document::SHARD]` |
| `emon::lexicons::en::STATEMENTS` | `const &[&str] = &[super::en::generic::SHARD, super::en::statement::SHARD, super::en::document::SHARD]` |
| `emon::lexicons::en::document::SHARD` | `const &str = ""` |
| `emon::lexicons::en::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::en::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::en::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::en::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::en_gb::DOCUMENT` | `const &[&str] = &[super::en::document::SHARD]` |
| `emon::lexicons::en_gb::FINANCE` | `const &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::statement::SHARD, super::en::docu...` |
| `emon::lexicons::en_gb::IDENTITY` | `const &[&str] = &[super::en::identity::SHARD]` |
| `emon::lexicons::en_gb::INVOICES` | `const &[&str] = &[super::en::generic::SHARD, super::en::document::SHARD, super::en_gb::generic::SHARD]` |
| `emon::lexicons::en_gb::RECEIPTS` | `const &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::document::SHARD, super::en_gb::ge...` |
| `emon::lexicons::en_gb::STATEMENTS` | `const &[&str] = &[super::en::generic::SHARD, super::en::statement::SHARD, super::en::document::SHARD, super::en_gb::...` |
| `emon::lexicons::en_gb::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::en_my::DOCUMENT` | `const &[&str] = &[super::en::document::SHARD]` |
| `emon::lexicons::en_my::FINANCE` | `const &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::statement::SHARD, super::en::docu...` |
| `emon::lexicons::en_my::IDENTITY` | `const &[&str] = &[super::en::identity::SHARD, super::en_my::identity::SHARD]` |
| `emon::lexicons::en_my::INVOICES` | `const &[&str] = &[super::en::generic::SHARD, super::en::document::SHARD]` |
| `emon::lexicons::en_my::RECEIPTS` | `const &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::document::SHARD, super::en_my::re...` |
| `emon::lexicons::en_my::STATEMENTS` | `const &[&str] = &[super::en::generic::SHARD, super::en::statement::SHARD, super::en::document::SHARD]` |
| `emon::lexicons::en_my::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::en_my::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::en_us::DOCUMENT` | `const &[&str] = &[super::en::document::SHARD]` |
| `emon::lexicons::en_us::FINANCE` | `const &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::statement::SHARD, super::en::docu...` |
| `emon::lexicons::en_us::IDENTITY` | `const &[&str] = &[super::en::identity::SHARD]` |
| `emon::lexicons::en_us::INVOICES` | `const &[&str] = &[super::en::generic::SHARD, super::en::document::SHARD, super::en_us::generic::SHARD]` |
| `emon::lexicons::en_us::RECEIPTS` | `const &[&str] = &[super::en::generic::SHARD, super::en::receipt::SHARD, super::en::document::SHARD, super::en_us::ge...` |
| `emon::lexicons::en_us::STATEMENTS` | `const &[&str] = &[super::en::generic::SHARD, super::en::statement::SHARD, super::en::document::SHARD, super::en_us::...` |
| `emon::lexicons::en_us::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::es::DOCUMENT` | `const &[&str] = &[super::es::document::SHARD]` |
| `emon::lexicons::es::FINANCE` | `const &[&str] = &[super::es::generic::SHARD, super::es::receipt::SHARD, super::es::statement::SHARD, super::es::docu...` |
| `emon::lexicons::es::IDENTITY` | `const &[&str] = &[super::es::identity::SHARD]` |
| `emon::lexicons::es::INVOICES` | `const &[&str] = &[super::es::generic::SHARD, super::es::document::SHARD]` |
| `emon::lexicons::es::RECEIPTS` | `const &[&str] = &[super::es::generic::SHARD, super::es::receipt::SHARD, super::es::document::SHARD]` |
| `emon::lexicons::es::STATEMENTS` | `const &[&str] = &[super::es::generic::SHARD, super::es::statement::SHARD, super::es::document::SHARD]` |
| `emon::lexicons::es::document::SHARD` | `const &str = ""` |
| `emon::lexicons::es::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::es::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::es::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::es::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::es_mx::DOCUMENT` | `const &[&str] = &[super::es::document::SHARD]` |
| `emon::lexicons::es_mx::FINANCE` | `const &[&str] = &[super::es::generic::SHARD, super::es::receipt::SHARD, super::es::statement::SHARD, super::es::docu...` |
| `emon::lexicons::es_mx::IDENTITY` | `const &[&str] = &[super::es::identity::SHARD]` |
| `emon::lexicons::es_mx::INVOICES` | `const &[&str] = &[super::es::generic::SHARD, super::es::document::SHARD, super::es_mx::generic::SHARD]` |
| `emon::lexicons::es_mx::RECEIPTS` | `const &[&str] = &[super::es::generic::SHARD, super::es::receipt::SHARD, super::es::document::SHARD, super::es_mx::ge...` |
| `emon::lexicons::es_mx::STATEMENTS` | `const &[&str] = &[super::es::generic::SHARD, super::es::statement::SHARD, super::es::document::SHARD, super::es_mx::...` |
| `emon::lexicons::es_mx::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::fi::DOCUMENT` | `const &[&str] = &[super::fi::document::SHARD]` |
| `emon::lexicons::fi::FINANCE` | `const &[&str] = &[super::fi::generic::SHARD, super::fi::receipt::SHARD, super::fi::statement::SHARD, super::fi::docu...` |
| `emon::lexicons::fi::IDENTITY` | `const &[&str] = &[super::fi::identity::SHARD]` |
| `emon::lexicons::fi::INVOICES` | `const &[&str] = &[super::fi::generic::SHARD, super::fi::document::SHARD]` |
| `emon::lexicons::fi::RECEIPTS` | `const &[&str] = &[super::fi::generic::SHARD, super::fi::receipt::SHARD, super::fi::document::SHARD]` |
| `emon::lexicons::fi::STATEMENTS` | `const &[&str] = &[super::fi::generic::SHARD, super::fi::statement::SHARD, super::fi::document::SHARD]` |
| `emon::lexicons::fi::document::SHARD` | `const &str = ""` |
| `emon::lexicons::fi::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::fi::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::fi::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::fi::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::fr::DOCUMENT` | `const &[&str] = &[super::fr::document::SHARD]` |
| `emon::lexicons::fr::FINANCE` | `const &[&str] = &[super::fr::generic::SHARD, super::fr::receipt::SHARD, super::fr::statement::SHARD, super::fr::docu...` |
| `emon::lexicons::fr::IDENTITY` | `const &[&str] = &[super::fr::identity::SHARD]` |
| `emon::lexicons::fr::INVOICES` | `const &[&str] = &[super::fr::generic::SHARD, super::fr::document::SHARD]` |
| `emon::lexicons::fr::RECEIPTS` | `const &[&str] = &[super::fr::generic::SHARD, super::fr::receipt::SHARD, super::fr::document::SHARD]` |
| `emon::lexicons::fr::STATEMENTS` | `const &[&str] = &[super::fr::generic::SHARD, super::fr::statement::SHARD, super::fr::document::SHARD]` |
| `emon::lexicons::fr::document::SHARD` | `const &str = ""` |
| `emon::lexicons::fr::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::fr::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::fr::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::fr::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::hi::DOCUMENT` | `const &[&str] = &[super::hi::document::SHARD]` |
| `emon::lexicons::hi::FINANCE` | `const &[&str] = &[super::hi::generic::SHARD, super::hi::receipt::SHARD, super::hi::statement::SHARD, super::hi::docu...` |
| `emon::lexicons::hi::IDENTITY` | `const &[&str] = &[super::hi::identity::SHARD]` |
| `emon::lexicons::hi::INVOICES` | `const &[&str] = &[super::hi::generic::SHARD, super::hi::document::SHARD]` |
| `emon::lexicons::hi::RECEIPTS` | `const &[&str] = &[super::hi::generic::SHARD, super::hi::receipt::SHARD, super::hi::document::SHARD]` |
| `emon::lexicons::hi::STATEMENTS` | `const &[&str] = &[super::hi::generic::SHARD, super::hi::statement::SHARD, super::hi::document::SHARD]` |
| `emon::lexicons::hi::document::SHARD` | `const &str = ""` |
| `emon::lexicons::hi::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::hi::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::hi::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::hi::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::id::DOCUMENT` | `const &[&str] = &[super::id::document::SHARD]` |
| `emon::lexicons::id::FINANCE` | `const &[&str] = &[super::id::generic::SHARD, super::id::receipt::SHARD, super::id::statement::SHARD, super::id::docu...` |
| `emon::lexicons::id::IDENTITY` | `const &[&str] = &[super::id::identity::SHARD]` |
| `emon::lexicons::id::INVOICES` | `const &[&str] = &[super::id::generic::SHARD, super::id::document::SHARD]` |
| `emon::lexicons::id::RECEIPTS` | `const &[&str] = &[super::id::generic::SHARD, super::id::receipt::SHARD, super::id::document::SHARD]` |
| `emon::lexicons::id::STATEMENTS` | `const &[&str] = &[super::id::generic::SHARD, super::id::statement::SHARD, super::id::document::SHARD]` |
| `emon::lexicons::id::document::SHARD` | `const &str = ""` |
| `emon::lexicons::id::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::id::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::id::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::id::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::is::DOCUMENT` | `const &[&str] = &[super::is::document::SHARD]` |
| `emon::lexicons::is::FINANCE` | `const &[&str] = &[super::is::generic::SHARD, super::is::receipt::SHARD, super::is::statement::SHARD, super::is::docu...` |
| `emon::lexicons::is::IDENTITY` | `const &[&str] = &[super::is::identity::SHARD]` |
| `emon::lexicons::is::INVOICES` | `const &[&str] = &[super::is::generic::SHARD, super::is::document::SHARD]` |
| `emon::lexicons::is::RECEIPTS` | `const &[&str] = &[super::is::generic::SHARD, super::is::receipt::SHARD, super::is::document::SHARD]` |
| `emon::lexicons::is::STATEMENTS` | `const &[&str] = &[super::is::generic::SHARD, super::is::statement::SHARD, super::is::document::SHARD]` |
| `emon::lexicons::is::document::SHARD` | `const &str = ""` |
| `emon::lexicons::is::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::is::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::is::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::is::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::it::DOCUMENT` | `const &[&str] = &[super::it::document::SHARD]` |
| `emon::lexicons::it::FINANCE` | `const &[&str] = &[super::it::generic::SHARD, super::it::receipt::SHARD, super::it::statement::SHARD, super::it::docu...` |
| `emon::lexicons::it::IDENTITY` | `const &[&str] = &[super::it::identity::SHARD]` |
| `emon::lexicons::it::INVOICES` | `const &[&str] = &[super::it::generic::SHARD, super::it::document::SHARD]` |
| `emon::lexicons::it::RECEIPTS` | `const &[&str] = &[super::it::generic::SHARD, super::it::receipt::SHARD, super::it::document::SHARD]` |
| `emon::lexicons::it::STATEMENTS` | `const &[&str] = &[super::it::generic::SHARD, super::it::statement::SHARD, super::it::document::SHARD]` |
| `emon::lexicons::it::document::SHARD` | `const &str = ""` |
| `emon::lexicons::it::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::it::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::it::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::it::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::ja::DOCUMENT` | `const &[&str] = &[super::ja::document::SHARD]` |
| `emon::lexicons::ja::FINANCE` | `const &[&str] = &[super::ja::generic::SHARD, super::ja::receipt::SHARD, super::ja::statement::SHARD, super::ja::docu...` |
| `emon::lexicons::ja::IDENTITY` | `const &[&str] = &[super::ja::identity::SHARD]` |
| `emon::lexicons::ja::INVOICES` | `const &[&str] = &[super::ja::generic::SHARD, super::ja::document::SHARD]` |
| `emon::lexicons::ja::RECEIPTS` | `const &[&str] = &[super::ja::generic::SHARD, super::ja::receipt::SHARD, super::ja::document::SHARD]` |
| `emon::lexicons::ja::STATEMENTS` | `const &[&str] = &[super::ja::generic::SHARD, super::ja::statement::SHARD, super::ja::document::SHARD]` |
| `emon::lexicons::ja::document::SHARD` | `const &str = ""` |
| `emon::lexicons::ja::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::ja::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::ja::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::ja::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::ko::DOCUMENT` | `const &[&str] = &[super::ko::document::SHARD]` |
| `emon::lexicons::ko::FINANCE` | `const &[&str] = &[super::ko::generic::SHARD, super::ko::receipt::SHARD, super::ko::statement::SHARD, super::ko::docu...` |
| `emon::lexicons::ko::IDENTITY` | `const &[&str] = &[super::ko::identity::SHARD]` |
| `emon::lexicons::ko::INVOICES` | `const &[&str] = &[super::ko::generic::SHARD, super::ko::document::SHARD]` |
| `emon::lexicons::ko::RECEIPTS` | `const &[&str] = &[super::ko::generic::SHARD, super::ko::receipt::SHARD, super::ko::document::SHARD]` |
| `emon::lexicons::ko::STATEMENTS` | `const &[&str] = &[super::ko::generic::SHARD, super::ko::statement::SHARD, super::ko::document::SHARD]` |
| `emon::lexicons::ko::document::SHARD` | `const &str = ""` |
| `emon::lexicons::ko::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::ko::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::ko::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::ko::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::ms::DOCUMENT` | `const &[&str] = &[super::ms::document::SHARD]` |
| `emon::lexicons::ms::FINANCE` | `const &[&str] = &[super::ms::generic::SHARD, super::ms::receipt::SHARD, super::ms::statement::SHARD, super::ms::docu...` |
| `emon::lexicons::ms::IDENTITY` | `const &[&str] = &[super::ms::identity::SHARD]` |
| `emon::lexicons::ms::INVOICES` | `const &[&str] = &[super::ms::generic::SHARD, super::ms::document::SHARD]` |
| `emon::lexicons::ms::RECEIPTS` | `const &[&str] = &[super::ms::generic::SHARD, super::ms::receipt::SHARD, super::ms::document::SHARD]` |
| `emon::lexicons::ms::STATEMENTS` | `const &[&str] = &[super::ms::generic::SHARD, super::ms::statement::SHARD, super::ms::document::SHARD]` |
| `emon::lexicons::ms::document::SHARD` | `const &str = ""` |
| `emon::lexicons::ms::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::ms::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::ms::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::ms::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::nb::DOCUMENT` | `const &[&str] = &[super::nb::document::SHARD]` |
| `emon::lexicons::nb::FINANCE` | `const &[&str] = &[super::nb::generic::SHARD, super::nb::receipt::SHARD, super::nb::statement::SHARD, super::nb::docu...` |
| `emon::lexicons::nb::IDENTITY` | `const &[&str] = &[super::nb::identity::SHARD]` |
| `emon::lexicons::nb::INVOICES` | `const &[&str] = &[super::nb::generic::SHARD, super::nb::document::SHARD]` |
| `emon::lexicons::nb::RECEIPTS` | `const &[&str] = &[super::nb::generic::SHARD, super::nb::receipt::SHARD, super::nb::document::SHARD]` |
| `emon::lexicons::nb::STATEMENTS` | `const &[&str] = &[super::nb::generic::SHARD, super::nb::statement::SHARD, super::nb::document::SHARD]` |
| `emon::lexicons::nb::document::SHARD` | `const &str = ""` |
| `emon::lexicons::nb::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::nb::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::nb::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::nb::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::nl::DOCUMENT` | `const &[&str] = &[super::nl::document::SHARD]` |
| `emon::lexicons::nl::FINANCE` | `const &[&str] = &[super::nl::generic::SHARD, super::nl::receipt::SHARD, super::nl::statement::SHARD, super::nl::docu...` |
| `emon::lexicons::nl::IDENTITY` | `const &[&str] = &[super::nl::identity::SHARD]` |
| `emon::lexicons::nl::INVOICES` | `const &[&str] = &[super::nl::generic::SHARD, super::nl::document::SHARD]` |
| `emon::lexicons::nl::RECEIPTS` | `const &[&str] = &[super::nl::generic::SHARD, super::nl::receipt::SHARD, super::nl::document::SHARD]` |
| `emon::lexicons::nl::STATEMENTS` | `const &[&str] = &[super::nl::generic::SHARD, super::nl::statement::SHARD, super::nl::document::SHARD]` |
| `emon::lexicons::nl::document::SHARD` | `const &str = ""` |
| `emon::lexicons::nl::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::nl::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::nl::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::nl::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::nn::DOCUMENT` | `const &[&str] = &[super::nn::document::SHARD]` |
| `emon::lexicons::nn::FINANCE` | `const &[&str] = &[super::nn::generic::SHARD, super::nn::receipt::SHARD, super::nn::statement::SHARD, super::nn::docu...` |
| `emon::lexicons::nn::IDENTITY` | `const &[&str] = &[super::nn::identity::SHARD]` |
| `emon::lexicons::nn::INVOICES` | `const &[&str] = &[super::nn::generic::SHARD, super::nn::document::SHARD]` |
| `emon::lexicons::nn::RECEIPTS` | `const &[&str] = &[super::nn::generic::SHARD, super::nn::receipt::SHARD, super::nn::document::SHARD]` |
| `emon::lexicons::nn::STATEMENTS` | `const &[&str] = &[super::nn::generic::SHARD, super::nn::statement::SHARD, super::nn::document::SHARD]` |
| `emon::lexicons::nn::document::SHARD` | `const &str = ""` |
| `emon::lexicons::nn::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::nn::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::nn::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::nn::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::pt::DOCUMENT` | `const &[&str] = &[super::pt::document::SHARD]` |
| `emon::lexicons::pt::FINANCE` | `const &[&str] = &[super::pt::generic::SHARD, super::pt::receipt::SHARD, super::pt::statement::SHARD, super::pt::docu...` |
| `emon::lexicons::pt::IDENTITY` | `const &[&str] = &[super::pt::identity::SHARD]` |
| `emon::lexicons::pt::INVOICES` | `const &[&str] = &[super::pt::generic::SHARD, super::pt::document::SHARD]` |
| `emon::lexicons::pt::RECEIPTS` | `const &[&str] = &[super::pt::generic::SHARD, super::pt::receipt::SHARD, super::pt::document::SHARD]` |
| `emon::lexicons::pt::STATEMENTS` | `const &[&str] = &[super::pt::generic::SHARD, super::pt::statement::SHARD, super::pt::document::SHARD]` |
| `emon::lexicons::pt::document::SHARD` | `const &str = ""` |
| `emon::lexicons::pt::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::pt::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::pt::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::pt::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::ru::DOCUMENT` | `const &[&str] = &[super::ru::document::SHARD]` |
| `emon::lexicons::ru::FINANCE` | `const &[&str] = &[super::ru::generic::SHARD, super::ru::receipt::SHARD, super::ru::statement::SHARD, super::ru::docu...` |
| `emon::lexicons::ru::IDENTITY` | `const &[&str] = &[super::ru::identity::SHARD]` |
| `emon::lexicons::ru::INVOICES` | `const &[&str] = &[super::ru::generic::SHARD, super::ru::document::SHARD]` |
| `emon::lexicons::ru::RECEIPTS` | `const &[&str] = &[super::ru::generic::SHARD, super::ru::receipt::SHARD, super::ru::document::SHARD]` |
| `emon::lexicons::ru::STATEMENTS` | `const &[&str] = &[super::ru::generic::SHARD, super::ru::statement::SHARD, super::ru::document::SHARD]` |
| `emon::lexicons::ru::document::SHARD` | `const &str = ""` |
| `emon::lexicons::ru::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::ru::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::ru::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::ru::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::sv::DOCUMENT` | `const &[&str] = &[super::sv::document::SHARD]` |
| `emon::lexicons::sv::FINANCE` | `const &[&str] = &[super::sv::generic::SHARD, super::sv::receipt::SHARD, super::sv::statement::SHARD, super::sv::docu...` |
| `emon::lexicons::sv::IDENTITY` | `const &[&str] = &[super::sv::identity::SHARD]` |
| `emon::lexicons::sv::INVOICES` | `const &[&str] = &[super::sv::generic::SHARD, super::sv::document::SHARD]` |
| `emon::lexicons::sv::RECEIPTS` | `const &[&str] = &[super::sv::generic::SHARD, super::sv::receipt::SHARD, super::sv::document::SHARD]` |
| `emon::lexicons::sv::STATEMENTS` | `const &[&str] = &[super::sv::generic::SHARD, super::sv::statement::SHARD, super::sv::document::SHARD]` |
| `emon::lexicons::sv::document::SHARD` | `const &str = ""` |
| `emon::lexicons::sv::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::sv::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::sv::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::sv::statement::SHARD` | `const &str = ""` |
| `emon::lexicons::zh::DOCUMENT` | `const &[&str] = &[super::zh::document::SHARD]` |
| `emon::lexicons::zh::FINANCE` | `const &[&str] = &[super::zh::generic::SHARD, super::zh::receipt::SHARD, super::zh::statement::SHARD, super::zh::docu...` |
| `emon::lexicons::zh::IDENTITY` | `const &[&str] = &[super::zh::identity::SHARD]` |
| `emon::lexicons::zh::INVOICES` | `const &[&str] = &[super::zh::generic::SHARD, super::zh::document::SHARD]` |
| `emon::lexicons::zh::RECEIPTS` | `const &[&str] = &[super::zh::generic::SHARD, super::zh::receipt::SHARD, super::zh::document::SHARD]` |
| `emon::lexicons::zh::STATEMENTS` | `const &[&str] = &[super::zh::generic::SHARD, super::zh::statement::SHARD, super::zh::document::SHARD]` |
| `emon::lexicons::zh::document::SHARD` | `const &str = ""` |
| `emon::lexicons::zh::generic::SHARD` | `const &str = ""` |
| `emon::lexicons::zh::identity::SHARD` | `const &str = ""` |
| `emon::lexicons::zh::receipt::SHARD` | `const &str = ""` |
| `emon::lexicons::zh::statement::SHARD` | `const &str = ""` |
| `emon::mark_candidates` | `fn (i32, &str, &[i32]) -> Vec<MarkCandidate>` |
| `emon::parse_options` | `fn (&str) -> Result<Parsed, String>` |
| `emon::plan::Answer` | `struct derive(Clone,Debug)` |
| `emon::plan::Answer::bitmap` | `field Option<Arc<Bitmap>>` |
| `emon::plan::Answer::id` | `fn (&self) -> i32` |
| `emon::plan::Answer::kind` | `fn (&self) -> i32` |
| `emon::plan::Answer::rec` | `field Vec<i32>` |
| `emon::plan::Answer::status` | `fn (&self) -> i32` |
| `emon::plan::Bitmaps` | `type = BTreeMap<i32,Arc<Bitmap>>` |
| `emon::plan::Entry` | `struct derive(Clone,Debug)` |
| `emon::plan::Entry::ans` | `field Vec<i32>` |
| `emon::plan::Entry::bitmap` | `field Option<Arc<Bitmap>>` |
| `emon::plan::Entry::req` | `field Vec<i32>` |
| `emon::plan::Entry::round` | `field i32` |
| `emon::plan::Fulfiller` | `trait` |
| `emon::plan::Fulfiller::next` | `fn required (&mut self) -> Result<Answer, PlanError>` |
| `emon::plan::Fulfiller::start` | `fn required (&mut self, &Request, &Bitmaps) -> Result<(), PlanError>` |
| `emon::plan::PlanError` | `enum derive(Clone,Debug,PartialEq)` |
| `emon::plan::PlanError::Bad` | `variant (String)` |
| `emon::plan::PlanError::Fulfil` | `variant (String)` |
| `emon::plan::PlanError::Limit` | `variant { name: String,limit: i32,actual: i32 }` |
| `emon::plan::PlanError::Stalled` | `variant` |
| `emon::plan::PlanError::TranscriptBad` | `variant (String)` |
| `emon::plan::PlanError::TranscriptMiss` | `variant (Vec<i32>)` |
| `emon::plan::PlanError::Unit` | `variant (i32)` |
| `emon::plan::PlanError::impl std::fmt::Display` | `impl` |
| `emon::plan::PlanError::name` | `fn (&self) -> String` |
| `emon::plan::Request` | `struct derive(Clone,Debug,PartialEq)` |
| `emon::plan::Request::arg` | `fn (&self, usize) -> i32` |
| `emon::plan::Request::field` | `fn (&self, i32) -> i32` |
| `emon::plan::Request::id` | `fn (&self) -> i32` |
| `emon::plan::Request::kind` | `fn (&self) -> i32` |
| `emon::plan::Request::new` | `fn (Vec<i32>) -> Request` |
| `emon::plan::Request::payload` | `field Arc<Vec<u8>>` |
| `emon::plan::Request::rec` | `field Vec<i32>` |
| `emon::port::Bitmap` | `struct derive(Clone,Debug,PartialEq) +private` |
| `emon::port::Bitmap::channels` | `fn (&self) -> i32` |
| `emon::port::Bitmap::from_bytes` | `fn (i32, i32, i32, &[u8]) -> Bitmap` |
| `emon::port::Bitmap::height` | `fn (&self) -> i32` |
| `emon::port::Bitmap::impl Sync` | `impl` |
| `emon::port::Bitmap::new` | `fn (i32, i32, i32) -> Bitmap` |
| `emon::port::Bitmap::to_bytes` | `fn (&self) -> Vec<u8>` |
| `emon::port::Bitmap::width` | `fn (&self) -> i32` |
| `emon::processing::Layout` | `struct +private` |
| `emon::processing::Layout::interpret` | `fn (&mut self, &mut Dictionary) -> Interpretation<'_>` |
| `emon::processing::Layout::model` | `field Model` |
| `emon::processing::Layout::word_source_json` | `fn (&mut self, i32) -> Option<String>` |
| `emon::processing::Layout::word_text` | `fn (&self, i32) -> Option<String>` |
| `emon::processing::PriceReread` | `struct<'a>` |
| `emon::processing::PriceReread::bounds` | `field [i32; 4]` |
| `emon::processing::PriceReread::confidence` | `field i32` |
| `emon::processing::PriceReread::line` | `field i32` |
| `emon::processing::PriceReread::text` | `field &'a str` |
| `emon::processing::PriceRows` | `struct +private` |
| `emon::processing::PriceRows::original_count` | `field i32` |
| `emon::processing::PriceRows::source_id` | `fn (&self, i32) -> Option<i32>` |
| `emon::processing::PriceRows::to_json` | `fn (&self) -> String` |
| `emon::processing::PurchaseReread` | `struct<'a>` |
| `emon::processing::PurchaseReread::items` | `field &'a [(PriceReread<'a>,PriceReread<'a>)]` |
| `emon::processing::PurchaseReread::subtotal` | `field PriceReread<'a>` |
| `emon::processing::PurchaseReread::subtotal_word` | `field i32` |
| `emon::processing::PurchaseReread::total` | `field PriceReread<'a>` |
| `emon::processing::PurchaseReread::total_label` | `field PriceReread<'a>` |
| `emon::processing::links` | `fn (&Layout) -> impl Iterator<Item = (i32, i32, i32, i32)> + '_` |
| `emon::reading::Document` | `struct +private` |
| `emon::reading::Document::impl From<Input>` | `impl` |
| `emon::reading::Reading` | `struct +private` |
| `emon::reading::Reading::reconstruct` | `fn (mut self) -> Result<Layout, Error>` |
| `emon::reading::Reading::resolve` | `fn (self, &mut Dictionary) -> Result<Resolution, Error>` |
| `emon::reading::Reading::resolve_with_captures` | `fn (self, &mut Dictionary, Self, &[[i32; 4]], u8) -> Result<Resolution, Error>` |
| `emon::reading::Reading::resolve_with_price_rows` | `fn (self, &mut Dictionary, i32, &[processing::PriceReread<'_>]) -> Result<Resolution, Error>` |
| `emon::reading::Reading::resolve_with_purchase_rows` | `fn (mut self, &mut Dictionary, &processing::PurchaseReread<'_>) -> Result<Resolution, Error>` |
| `emon::reading::Reading::stats` | `field RunStats` |
| `emon::reading::Reading::to_json` | `fn (&mut self) -> String` |
| `emon::reading::Reading::word_count` | `fn (&self) -> i32` |
| `emon::reading::Reading::word_text` | `fn (&self, i32) -> Option<String>` |
| `emon::reading::RegisteredPhotos` | `struct +private` |
| `emon::reading::RegisteredPhotos::maps` | `field Vec<[i32; 4]>` |
| `emon::reading::RegisteredPhotos::png` | `field Vec<u8>` |
| `mod lexicons` | `pub mod` |

**Provisional** (shipped, not frozen: live adapters and driver flags)

| Name | Signature |
|---|---|
| `mod par` | `pub mod #[cfg(not(target_arch = "wasm32"))]` |
| `mod pdfcodecs` | `pub mod #[cfg(codecs)]` |
| `mod pdfium` | `pub mod #[cfg(pdfium)]` |
| `mod tess` | `pub mod #[cfg(all(feature = "tesseract", not(target_arch = "wasm32")))]` |
| `par::Exec` | `struct` |
| `par::Exec::local` | `field Box<dyn Fn(&Request,&Bitmaps) -> Result<Answer,PlanError> + Send + Sync>` |
| `par::Exec::ocr` | `field bool` |
| `par::Exec::render` | `field Option<RenderFulfiller>` |
| `par::Exec::run` | `fn (&self, &Request, &Bitmaps) -> Result<Answer, PlanError>` |
| `par::Job` | `struct +private` |
| `par::Look` | `trait` |
| `par::Look::dry` | `fn required (&mut self, usize, &mut Cells, &mut Cells, &BitmapSet, &mut Buf) -> i32` |
| `par::Look::page` | `fn required (&self) -> Option<usize>` |
| `par::Look::pages` | `fn required (&self) -> usize` |
| `par::Par` | `struct +private` |
| `par::Par::impl Drop` | `impl` |
| `par::Par::new` | `fn (Exec, usize, usize, Vec<(i32, i32)>, PlanConfig) -> Par` |
| `par::RoundFulfiller` | `struct<'a> +private` |
| `par::RoundFulfiller::impl Fulfiller` | `impl` |
| `par::RoundFulfiller::new` | `fn (&'a mut Par, &'a mut dyn Look) -> RoundFulfiller<'a>` |
| `pdfcodecs::Codecs` | `struct derive(Clone,Copy,Debug,Default)` |
| `pdfcodecs::Codecs::impl PdfCodecs` | `impl` |
| `pdfcodecs::Codecs::new` | `fn () -> Codecs` |
| `pdfium::Pdfium` | `struct derive(Debug)` |
| `pdfium::Pdfium::impl Default` | `impl` |
| `pdfium::Pdfium::impl Renderer` | `impl` |
| `pdfium::Pdfium::new` | `fn () -> Pdfium` |
| `tess::Tess` | `struct +private` |
| `tess::Tess::dpi` | `field i32` |
| `tess::Tess::fulfil` | `fn (&mut self, &Request, &Bitmaps, bool) -> Result<Answer, PlanError>` |
| `tess::Tess::impl Send` | `impl` |
| `tess::Tess::new` | `fn (&str, i32) -> Tess` |
| `tess::Tess::notes` | `field Vec<String>` |
| `tess::Tess::only` | `field Option<Vec<String>>` |
| `tess::Tess::producer` | `fn (&self) -> Vec<(String, String)>` |
| `tess::TessOcr` | `struct +private` |
| `tess::TessOcr::impl crate::engine::Ocr` | `impl` |
| `tess::TessOcr::new` | `fn (Option<&str>) -> Result<TessOcr, String>` |
| `tess::TessOcr::with_languages` | `fn (&str, &[String]) -> Result<TessOcr, String>` |
| `tess::leptonica_version` | `fn () -> String` |
| `tess::version` | `fn () -> String` |

</details>
<!-- bb docs:end api-index -->

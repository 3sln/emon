// THE ENGINE API, Rust host (DEVLOG P1.10; SPEC 13, 13.1, 3.9; D058, D074, D075, D040, D089-D091, D117).
//
//     let engine = Engine::new(Config::default());
//     let model = engine.convert(Input::bytes(pdf), &Options::default())?;       // or Input::seekable(file)?
//     let json = model.to_json(&JsonOptions::default());
//     let html = model.to_html(&HtmlOptions::default());
//     for p in model.root().children() { println!("{}", p.text()); }
//
// WHAT THE SLICE DOES (P1.10 is the first vertical slice): a born-digital PDF's text layer -> lines ->
// paragraphs -> Model -> JSON/HTML. It does NOT yet do (each is an error or an absent field, never a
// quiet approximation; D1xx records where):
//   * several inputs as one document (`convert` of more than one input is `Error::Unsupported`; `intake`
//     takes any number; P6.1 left image sets and PDF+image mixes to the follow-up, D187).
//
// IMAGES ARE READ (P6.1, D187-D190; this was `unsupported-format` in D144): a PNG, JPEG or TIFF (by
// signature, in kin) becomes one `image` page per frame, a multi-page TIFF becoming several. The host's
// `ImageDecode` port (`imgdec.rs`) is asked through the plan/fulfil loop, so `record` writes the pixels as
// canonical PNG and `replay` needs no codec. There is no OCR yet (P6.5): an image page has no text. What is
// not an image or a PDF is still `unsupported-format`; an image the port cannot read is `undecodable` (damaged)
// or `unsupported-image` (a coding it does not read: D187).
//   * `assets` `figures` (D117, P8.5): the asset unit runs after the document unit (D351) and renders or crops every other figure
//     (a `crop` through the Renderer; a raster input's frame cut); at `images` a figure or seal that is one embedded image gets its bytes or its pixels as PNG (P3.13),
//   * document metadata in the header (`source`, `meta`) and every structure above the paragraph.
//
// THE LOOP IS A MACHINE (P9.3, D356): `Run` below is one input's conversion a step at a time (the document pass, the asset unit,
// a unit per page, the document unit), over `plan::Machine`; `Engine::convert` drives it synchronously, the browser's WASM
// binding (`host/wasm`) lets its JS side own the loop and awaits what `step` says it needs (bytes, answers).
//
// THE LOOP IS WIRED (D058 revised, D089-D091). `convert` runs `plan::run` over one unit (everything kin
// does for one input: open, text layer, paragraphs, Model). The unit gets a fresh `Src` view and fresh
// arenas per attempt; when it answers `need-bytes` the loop fetches what the cache missed (doubling
// read-ahead, coalesced, `FETCH_ROUNDS`) and re-runs it; when it answers `requests` the loop starts them:
// a PDF issues ZERO requests in this slice, so no Renderer or Ocr is called, and an image issues `decode`
// requests only (the `ImageDecode` port). A sync source is
// read inline and never misses; `Config::simulate_async` makes the cache behave like a browser `Blob`
// (misses, fetch rounds), which is what `--chunk=N --async` of the driver runs, and the Model it keeps
// is the in-memory run's, byte for byte.
//
// NOTHING IN THIS FILE NAMES A FILESYSTEM (D058): inputs are `source::ByteSource`s.

use crate::emon::enctx::{Arenas, Cfg, Doc, EvArenas, MarkOverlay, Pass, Scratch};
use crate::emon::engine::{at_failed, at_intake, at_internal, at_miss, at_requests, en_asset_figures, en_asset_unit, en_attempt, en_finish, en_fmt_images, en_fmt_jpeg, en_fmt_pdf, en_fmt_png, en_page, en_seal};
use crate::emon::html::*;
use crate::emon::json::*;
use crate::emon::marks::mo_add_term;
pub use crate::label::{label_cosine, label_parameters, label_vectors};
use crate::emon::markspan::ms_model_candidates;
use crate::emon::model::*;
use crate::imgdec;
use crate::pdfimg::{self, PdfCodecs};
use crate::plan::{self, Answer, Fulfiller, Misses, NoMisses, PlanError, Range, Replayer, Request, SyncFulfiller};
use crate::port::{self, cells_at, cells_len, cells_push, cells_set, BitmapSet, Buf, Cells, Src, SrcBacking};
use crate::render::{RenderFulfiller, RenderInput, Renderer};
use crate::source::{ByteSource, Input, Inputs};
use std::collections::{BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub use crate::plan::Transcript;

// ------------------------------------------------------------------ errors

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    // No input was given.
    NoInput,
    // A named bound (SPEC 7.4): `input-bytes`, `pages`, `objects`, ... or the loop's `max-rounds`, `fetch-rounds`.
    Limit { name: String, limit: i64, actual: i64 },
    // D040: the three encryption errors are distinct from each other and from every other failure.
    PasswordRequired { input: usize },
    PasswordIncorrect { input: usize },
    EncryptionUnsupported { input: usize },
    // Not a PDF (no `%PDF-` header) and not a PNG, JPEG or TIFF either.
    UnsupportedFormat { input: usize },
    // A PDF kin could not open (its named status: `no-startxref`, `bad-xref`, `no-root`, `no-pages`, ...), or an image the
    // host could not read (`undecodable`) or reads no coding of (`unsupported-image`).
    Damaged { input: usize, status: String },
    // A source that answered fewer bytes than its length said, or an error from its read.
    SourceChanged { input: usize },
    Io { input: usize, message: String },
    // Specified, not implemented in this slice.
    Unsupported(&'static str),
    // The plan/fulfil loop's own errors (a transcript miss, a bad record, ...).
    Plan(PlanError),
    // The Model kin built failed its own check, or kin panicked: a bug, never the document's fault.
    Internal(String),
}

impl Error {
    // The stable name a crawler routes on.
    pub fn name(&self) -> String {
        match self {
            Error::NoInput => "no-input".to_string(),
            Error::Limit { name, .. } => name.clone(),
            Error::PasswordRequired { .. } => "password-required".to_string(),
            Error::PasswordIncorrect { .. } => "password-incorrect".to_string(),
            Error::EncryptionUnsupported { .. } => "encryption-unsupported".to_string(),
            Error::UnsupportedFormat { .. } => "unsupported-format".to_string(),
            Error::Damaged { status, .. } => status.clone(),
            Error::SourceChanged { .. } => "source-changed".to_string(),
            Error::Io { .. } => "io".to_string(),
            Error::Unsupported(_) => "unsupported".to_string(),
            Error::Plan(p) => p.name().to_string(),
            Error::Internal(_) => "internal".to_string(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NoInput => write!(f, "no-input: nothing to convert"),
            Error::Limit { name, limit, actual } => write!(f, "{}: the limit is {} and this input reached {}", name, limit, actual),
            Error::PasswordRequired { input } => write!(f, "password-required: input {} is encrypted and needs a password", input),
            Error::PasswordIncorrect { input } => write!(f, "password-incorrect: the password does not open input {}", input),
            Error::EncryptionUnsupported { input } => write!(f, "encryption-unsupported: input {} uses a security handler emon does not read", input),
            Error::UnsupportedFormat { input } => write!(f, "unsupported-format: input {} is not a PDF, PNG, JPEG or TIFF", input),
            Error::Damaged { input, status } => write!(f, "{}: input {} could not be opened", status, input),
            Error::SourceChanged { input } => write!(f, "source-changed: input {} gave fewer bytes than its length", input),
            Error::Io { input, message } => write!(f, "io: input {}: {}", input, message),
            Error::Unsupported(what) => write!(f, "unsupported: {}", what),
            Error::Plan(p) => write!(f, "{}", p),
            Error::Internal(m) => write!(f, "internal: {}", m),
        }
    }
}

impl std::error::Error for Error {}

impl From<PlanError> for Error {
    fn from(p: PlanError) -> Error {
        match p {
            PlanError::Limit { name, limit, actual } => Error::Limit { name, limit: limit as i64, actual: actual as i64 },
            other => Error::Plan(other),
        }
    }
}

// ----------------------------------------------------------------- options

/// Optional OCR port selection; Tesseract remains the default. `PpOcr` adds a PP-OCR reading beside Tesseract's; `PpOcrAlone` (P13.4) has PP-OCR
/// read every request, and kin joins its detector segments into rows. Apple Vision and Windows.Media.Ocr read alone, when named (K8, D901): their
/// requests say so, and the registry sends them to the platform's adapter. ML Kit (K7) is the Android plugin's: the caller answers its requests (`js-ocr=1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcrEngine { Tesseract, PpOcr, PpOcrAlone, AppleVision, WindowsMediaOcr, MlkitText }
impl OcrEngine {
    pub(crate) fn code(self) -> i32 { match self { Self::Tesseract => 0, Self::PpOcr => 1, Self::PpOcrAlone => crate::emon::engines::eng_ppocr_alone(), Self::AppleVision => 3, Self::WindowsMediaOcr => 4, Self::MlkitText => 5 } }
    fn from_code(code: i32) -> Self {
        if code == crate::emon::engines::eng_ppocr_alone() { return Self::PpOcrAlone; }
        match code { 1 => Self::PpOcr, 3 => Self::AppleVision, 4 => Self::WindowsMediaOcr, 5 => Self::MlkitText, _ => Self::Tesseract }
    }
    pub(crate) fn registry_engine(self) -> i32 { crate::emon::engines::pk_option_engine(self.code()) }
    /// Whether this selection uses Tesseract as its primary reader or page fallback.
    pub fn uses_tesseract(self) -> bool { crate::emon::engines::pk_uses_tesseract(self.registry_engine()) == 1 }
    /// True when the PP-OCR port has to be loaded (either way of selecting it).
    pub fn uses_pp(self) -> bool { matches!(self, Self::PpOcr | Self::PpOcrAlone) }
}

// THE `Ocr` PORT (SPEC 7.2; D008, D095, D211): fulfils one `ocr` request. A host brings its engine (Tesseract through
// `tess.rs` under the `tesseract` feature; anything else that answers in the layout of `emon.ocr`). It is LIVE only: a
// gate replays a transcript and never calls it. With no port a request is answered `unsupported`, a page
// then has no text, and nothing is guessed.
pub trait Ocr: Send + Sync {
    // The answer to `req` (whose bitmap is in `bitmaps`). `keep_binary`: the caller records, so the engine's
    // thresholded image, when it has one, goes in the answer's `bitmap` (the record says it has one either way).
    fn fulfil(&self, req: &plan::Request, bitmaps: &plan::Bitmaps, keep_binary: bool) -> Result<plan::Answer, PlanError>;
    // What this engine is, for the transcript's `:producer` (D214): name/value strings.
    fn producer(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

// An `Ocr` port as a `Config` holds it.
#[derive(Clone)]
pub struct OcrPort(pub Arc<dyn Ocr>);

impl std::fmt::Debug for OcrPort {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("OcrPort")
    }
}

// SPEC 13's `assets` (D117): `None` (the default: nothing runs, every output is what it was without the feature), `Images` (a
// figure or seal that is one embedded image gets it), `Figures` (also the others, cropped or rendered: P8.5, through the asset unit,
// D351).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assets {
    None,
    Images,
    Figures,
}

impl Assets {
    // The level kin's `emon.asset` reads: 0 none, 1 images, 2 figures.
    pub(crate) fn level(&self) -> i32 {
        match self {
            Assets::None => 0,
            Assets::Images => 1,
            Assets::Figures => 2,
        }
    }

    fn from_level(level: i32) -> Assets {
        match level {
            1 => Assets::Images,
            2 => Assets::Figures,
            _ => Assets::None,
        }
    }
}

// SPEC 13's `furniture` (D017, D153): `Policy` drops what the output already says and keeps the rest as asides, `Keep` leaves
// every running header, footer and page number in the flow, `Drop` takes them all out (the ledger says what).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Furniture {
    Policy,
    Keep,
    Drop,
}

impl Furniture {
    // The `mode` of `kin/furniture.kin`'s `fu-find`.
    pub(crate) fn mode(&self) -> i32 {
        match self {
            Furniture::Policy => 0,
            Furniture::Keep => 1,
            Furniture::Drop => 2,
        }
    }

    fn from_mode(mode: i32) -> Furniture {
        match mode {
            1 => Furniture::Keep,
            2 => Furniture::Drop,
            _ => Furniture::Policy,
        }
    }
}

// What a conversion is asked to do. `Default` is SPEC 13's defaults.
#[derive(Debug, Clone)]
pub struct Options {
    pub capture: Capture,
    /// Where engines that read a page disagree, whether the Model says so (`ocr-readings`, P13.9).
    pub ocr_readings: OcrReadings,
    /// Whether the composition of the engines' readings changes the page (`ocr-compose`, P13.9).
    pub ocr_compose: OcrCompose,
    /// Whether each heading, paragraph and cell carries its `lines` (`detail`, D995).
    pub detail: Detail,
    /// Written to the Model's `settings.locale`. Interpretation uses an explicit language or language-region before the input guess.
    pub locale: Option<String>,
    /// OCR effort from 0 to 4. Defaults to 2.
    pub ocr: i32,
    /// Optional OCR engine identity; defaults to Tesseract.
    pub ocr_engine: OcrEngine,
    pub assets: Assets,
    // The settings that go with `assets` (SPEC 10.11), written to the Model's header when it is on: the render-crop resolution
    // (150, 36..600), pixels per asset (2048 squared), encoded bytes per asset (4 MiB) and per document (32 MiB), and whether a
    // handwritten signature's or initials' pixels are kept (off: they are a forgery kit).
    pub asset_dpi: i32,
    pub asset_pixels: i32,
    pub asset_bytes: i32,
    pub assets_bytes: i32,
    pub asset_signatures: bool,
    pub furniture: Furniture,
    // Keep the text layer's evidence dump (`Model::evidence`): a test and debugging aid.
    pub keep_evidence: bool,
    // SPEC 13's `ocr-scope` (P7.S, D200): under `ocr: 4` a born-digital page is read whole with its text (`Full`, the default) or as the render
    // without its text plus witness lines of its text layer's fonts (`Witness`, a fraction of the OCR time). Written to the Model's `settings` when not `Full`.
    pub ocr_scope: OcrScope,
    // A HIDDEN TEST SETTING (P7.4): leave every pixel unread by the page units, as the Engine was before the ink layers and the targeted passes (a measurement's
    // baseline; an embedder never needs it). The output of a run with no Renderer and no OCR engine is the same either way.
    // NOT PUBLIC API (P11.4, D542): the field exists only under the crate's `__test_hooks` feature, which the gates' builds turn on and a
    // published crate never does, so a release's `Options` has no such field.
    #[cfg(feature = "__test_hooks")]
    pub no_retarget: bool,
    // Experimental comparison-driver option state, outside the stable typed API.
    #[cfg(feature = "__test_hooks")]
    pub tables_scored: bool,
}

/// `ocr-readings` (P13.9): `Disagree` (the default) puts `readers`, the `ocr-disagree` flag and `variant` inlines on a Model where engines disagree; `Off` none of it; `All` adds segmentation-only differences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcrReadings {
    Disagree,
    Off,
    All,
}

impl OcrReadings {
    fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Off,
            2 => Self::All,
            _ => Self::Disagree,
        }
    }
}

/// `ocr-compose` (P13.9): `Keep` (the default) leaves the incumbent's reading and records kin's decision; `Vote` applies the ladder where PP-OCR reads beside Tesseract (D931).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcrCompose {
    Keep,
    Vote,
}

impl OcrCompose {
    fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Vote,
            _ => Self::Keep,
        }
    }
}

/// `detail` (D995): `Blocks` (the default) writes each block's text and regions; `Lines` adds, to each heading, paragraph and cell with
/// text of its own, its `lines`: start and end offsets in its text, the page and the box of each line (Model 1.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Blocks,
    Lines,
}

impl Detail {
    fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Lines,
            _ => Self::Blocks,
        }
    }
}

/// Capture mode for raster pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capture {
    Auto,
    Scan,
    Photos,
}

impl Capture {
    fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Scan,
            2 => Self::Photos,
            _ => Self::Auto,
        }
    }
}

// SPEC 13's defaults are kin's (`emon.config`'s `cf-defaults`): the default Options are the parse of the empty text.
impl Default for Options {
    fn default() -> Options {
        options_of(&parse_cfg("").expect("the empty options text parses"))
    }
}

// SPEC 13's `ocr-scope` (D200): what `ocr: 4` reads of a born-digital page. `Full` (the default) the whole render with its text; `Witness` the render
// without its text and a few witness lines of every font (a font whose witnesses disagree with its text escalates the page to `Full`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcrScope {
    Full,
    Witness,
}

impl OcrScope {
    // The `scope` of kin's `rp-plan`: 0 full, 1 witness.
    pub(crate) fn code(&self) -> i32 {
        match self {
            OcrScope::Full => 0,
            OcrScope::Witness => 1,
        }
    }

    fn from_code(code: i32) -> OcrScope {
        if code == 1 {
            OcrScope::Witness
        } else {
            OcrScope::Full
        }
    }
}

// The ports and bounds an Engine is made with. Limits are SPEC 7.4's `port::limit_of` kinds
// (0 input-bytes, 3 objects, 8 pages, ...): an entry here beats the environment's `EMON_LIMIT_*`.
#[derive(Debug, Clone)]
pub struct Config {
    pub limits: Vec<(i32, i32)>,
    // Chunk size of the source cache (SPEC 13.1: 64 KiB by default).
    pub chunk_size: usize,
    // Make the cache behave like an ASYNC source (a browser Blob): a read of a chunk that is not resident
    // misses, the unit stops with `need-bytes`, and the loop fetches and re-runs it. The output is
    // identical; the rounds and bytes fetched are in `RunStats`. Real Rust sources are sync.
    pub simulate_async: bool,
    pub max_rounds: i32,
    pub fetch_rounds: i32,
    // The `parallel` option (P10.2, SPEC 12.1, D505): how many workers a conversion may spread its fulfilment over. 1, the default, is serial and starts no
    // thread; the limit `workers` caps it (kin's `pl-workers` is the clamp). It changes how the work is spread and nothing in the Model, the transcript or the
    // accounting.
    pub parallel: i32,
    // The `Ocr` port, if the embedder has one (D211). None: no live OCR; a replay needs none.
    pub ocr: Option<OcrPort>,
    // The `Renderer` port (D007, D127): what fulfils `render` and `crop` requests when the Engine converts
    // or records. `None` (the default): none is configured, and a request for one is answered `unsupported` (D199;
    // an Engine with no Renderer is a gate with no engine). A replay never calls it (D008). `pdfium::Pdfium` is the default engine (`--cfg pdfium`).
    pub renderer: Option<Arc<dyn Renderer>>,
    // The JPX and JBIG2 decoders of the `decode-img` request (P6.1a, D117, D336): what an embedder brings for the two PDF image
    // codecs no pure library here reads (`pdfcodecs::Codecs`, OpenJPEG and jbig2dec, under `--cfg codecs`). `None` (the default):
    // those two are answered `unsupported` and the image is `noasset: "codec"`. DCT and CCITT are the host's own. A replay never
    // calls it (D008).
    pub pdf_codecs: Option<Arc<dyn PdfCodecs>>,
}

impl Default for Config {
    fn default() -> Config {
        config_of(&parse_cfg("").expect("the empty options text parses"))
    }
}

// ------------------------------------------------------------------------------------------------ options from text (P10.10)
//
// ONE `key=value` GRAMMAR, PARSED BY KIN (`emon.config`) INTO A `Cfg`: the browser binding, the drivers, and later the C binding and the pod say
// what a conversion is asked to do in the same text. `Options` and `Config` stay the idiomatic typed structs; these functions are the thin wrapper
// that reads one back out of the `Cfg` kin filled. A key's name, a word's spelling, a default and a range are not known here.

// What a text asks for: the Options and the Config (limits, chunk size, the loop's bounds), and the browser binding's own switches.
#[derive(Debug, Clone)]
pub struct Parsed {
    pub options: Options,
    pub config: Config,
    // `record=1`: keep a transcript of the conversion
    pub record: bool,
    // `js-ocr=1`: the host owes the `ocr` requests
    pub js_ocr: bool,
    // `js-render=1`: the host owes the `render` and `crop` requests (P11.4c)
    pub js_render: bool,
    // `producer.NAME=VALUE`, in order: what the transcript says produced it
    pub producer: Vec<(String, String)>,
}

fn cells_of_str(s: &str) -> Cells {
    let mut c = Cells::new();
    for ch in s.chars() {
        cells_push(&mut c, ch as i32);
    }
    c
}

fn string_of_cells(c: &Cells, from: i32, n: i32) -> String {
    (from..from + n).map(|i| char::from_u32(cells_at(c, i) as u32).unwrap_or('\u{FFFD}')).collect()
}

fn parse_cfg(text: &str) -> Result<Cfg, String> {
    let mut t = cells_of_str(text);
    let mut c = Cfg::new();
    if crate::emon::config::cf_parse(&mut t, &mut c) != 0 {
        return Err(c.msg);
    }
    Ok(c)
}

fn options_of(c: &Cfg) -> Options {
    Options {
        capture: Capture::from_code(c.capture),
        ocr_readings: OcrReadings::from_code(c.oread),
        ocr_compose: OcrCompose::from_code(c.ocomp),
        detail: Detail::from_code(c.detail),
        locale: if c.haveloc == 1 { Some(string_of_cells(&c.lcl, 0, cells_len(&c.lcl))) } else { None },
        ocr: c.ocr,
        ocr_engine: OcrEngine::from_code(c.oengine),
        assets: Assets::from_level(c.level),
        asset_dpi: c.dpi,
        asset_pixels: c.pixels,
        asset_bytes: c.abyte,
        assets_bytes: c.tbyte,
        asset_signatures: c.sigs != 0,
        furniture: Furniture::from_mode(c.furn),
        keep_evidence: c.keep != 0,
        ocr_scope: OcrScope::from_code(c.scope),
        #[cfg(feature = "__test_hooks")]
        no_retarget: false,
        #[cfg(feature = "__test_hooks")]
        tables_scored: c.tabl == 1,
    }
}

fn config_of(c: &Cfg) -> Config {
    let limits = (0..cells_len(&c.lims) / 2).map(|i| (cells_at(&c.lims, 2 * i), cells_at(&c.lims, 2 * i + 1))).collect();
    Config { limits, chunk_size: c.chunk as usize, simulate_async: false, max_rounds: c.maxr, fetch_rounds: c.fetchr, parallel: c.par, ocr: None, renderer: None, pdf_codecs: None }
}

// `key=value` lines, parsed by kin: the settings of SPEC 13 by their names, `limit.NAME=N` for the limits, the loop's bounds, and the ports the
// host has. An Err is the sentence a driver prints after `usage`.
pub fn parse_options(text: &str) -> Result<Parsed, String> {
    let c = parse_cfg(text)?;
    let options = options_of(&c);
    if options.ocr_engine == OcrEngine::PpOcr && !cfg!(ppocr) && !crate::PPOCR_NATIVE_HOST
        && !(cfg!(feature = "tesseract") && !cfg!(target_arch = "wasm32")) {
        return Err("ocr-engine=ppocr is unsupported in this Rust build".into());
    }
    if options.ocr_engine == OcrEngine::PpOcrAlone && cfg!(target_arch = "wasm32") {
        return Err("ocr-engines=ppocr-alone requires a native PP adapter".into());
    }
    let mut producer = Vec::new();
    let mut at = 0;
    while at < cells_len(&c.prod) {
        let (kl, vl) = (cells_at(&c.prod, at), cells_at(&c.prod, at + 1));
        producer.push((string_of_cells(&c.prod, at + 2, kl), string_of_cells(&c.prod, at + 2 + kl, vl)));
        at += 2 + kl + vl;
    }
    Ok(Parsed { options, config: config_of(&c), record: c.rec != 0, js_ocr: c.jsocr != 0, js_render: c.jsrender != 0, producer })
}

// Whether `name` (a driver's `--name=`) is a key of the grammar, which kin owns.
pub fn is_option_key(name: &str) -> bool {
    let mut t = cells_of_str(name);
    let n = cells_len(&t);
    crate::emon::config::cf_is_key(&mut t, 0, n) == 1
}

// JSON options (SPEC 4): the indented form or the compact one.
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonOptions {
    pub pretty: bool,
}

// HTML options (SPEC 5.2, D133). `Default` is clean HTML: no ids, no geometry, milestones on, furniture
// templates kept, the ledger off. The option bits are `kin/html.kin`'s (`ho-*`).
#[derive(Debug, Clone)]
pub struct HtmlOptions {
    pub ids: bool,
    pub geometry: bool,
    // `data-emon-conf` on nodes whose confidence (0..=1000) is under this.
    pub confidence_below: Option<u32>,
    pub ledger: bool,
    pub pretty: bool,
    pub furniture_drop: bool,
    pub milestones: bool,
    pub initials_plain: bool,
    pub align_style: bool,
    /// Write the readings that disagree (`ocr-readings`) as inert `<template>`s inside a `variant` span (P13.9).
    pub readings: bool,
    // What the HTML does with the Model's assets (SPEC 10.11): `Inline` (the default) writes `data:` URIs, `External` writes
    // `asset_prefix` + the file name (the caller writes `Model::asset_files()` beside it), `Omit` writes the placeholders as if
    // no asset existed. A Model without assets gives the same HTML under all three.
    pub assets: HtmlAssets,
    pub asset_prefix: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlAssets {
    Inline,
    External,
    Omit,
}

impl Default for HtmlOptions {
    fn default() -> HtmlOptions {
        HtmlOptions { ids: false, geometry: false, confidence_below: None, ledger: false, pretty: false, furniture_drop: false, milestones: true, initials_plain: false, align_style: false, readings: false, assets: HtmlAssets::Inline, asset_prefix: String::new() }
    }
}

impl HtmlOptions {
    fn bits(&self) -> (i32, i32) {
        let mut o = 0;
        if self.ids { o |= ho_ids(); }
        if self.geometry { o |= ho_geometry(); }
        if self.confidence_below.is_some() { o |= ho_confidence(); }
        if self.ledger { o |= ho_ledger(); }
        if self.pretty { o |= ho_pretty(); }
        if self.furniture_drop { o |= ho_furniture_drop(); }
        if !self.milestones { o |= ho_no_milestones(); }
        if self.initials_plain { o |= ho_initials_plain(); }
        if self.align_style { o |= ho_align_style(); }
        if self.readings { o |= ho_readings(); }
        match self.assets {
            HtmlAssets::Inline => {}
            HtmlAssets::External => o |= ho_assets_external(),
            HtmlAssets::Omit => o |= ho_assets_omit(),
        }
        (o, self.confidence_below.unwrap_or(0).min(1000) as i32)
    }
}

// An output format, for callers (and the driver) that choose one by value.
#[derive(Debug, Clone)]
pub enum Output {
    Json(JsonOptions),
    Html(HtmlOptions),
}

// ---------------------------------------------------------- the source cache
//
// A `SrcBacking` over a `ByteSource`: aligned chunks (SPEC 13.1), resident or not. SYNC: a read of a
// chunk that is not resident fills it inline and answers. SIMULATED ASYNC: it records the chunk as
// pending and misses; `fetch` (what the loop's `bytes` request does) makes the pending chunks resident
// with a read-ahead that doubles per round, coalescing a run of chunks into one read of the source.
// A read that fails, or returns fewer bytes than the length said, is remembered as `source-changed`.

struct CacheState {
    chunks: Vec<Option<Box<[u8]>>>,
    // 1 for each resident chunk, for kin's planner of the fetches (`fp-plan`)
    res: Cells,
    pending: BTreeSet<usize>,
    wanted: BTreeSet<usize>,
    failure: Option<String>,
    short: bool,
    bytes: u64,
    reads: u32,
    hints: u32,
}

pub struct ChunkCache {
    src: Arc<dyn ByteSource>,
    len: usize,
    chunk: usize,
    deferred: bool,
    st: Mutex<CacheState>,
}

impl ChunkCache {
    fn new(src: Arc<dyn ByteSource>, len: usize, chunk: usize, deferred: bool) -> ChunkCache {
        let n = (len + chunk - 1) / chunk;
        ChunkCache {
            src,
            len,
            chunk,
            deferred,
            st: Mutex::new(CacheState { chunks: vec![None; n], res: zeros(n), pending: BTreeSet::new(), wanted: BTreeSet::new(), failure: None, short: false, bytes: 0, reads: 0, hints: 0 }),
        }
    }

    fn nchunks(&self) -> usize {
        (self.len + self.chunk - 1) / self.chunk
    }

    // Read chunks first..=last from the source into the cache, in one read of the source.
    fn load(&self, st: &mut CacheState, first: usize, last: usize) -> bool {
        let lo = first * self.chunk;
        let hi = std::cmp::min((last + 1) * self.chunk, self.len);
        let mut buf = vec![0u8; hi - lo];
        let mut got = 0usize;
        while got < buf.len() {
            match self.src.read_at((lo + got) as u64, &mut buf[got..]) {
                Ok(0) => {
                    st.short = true;
                    st.failure = Some(format!("the source gave {} bytes at offset {} and its length said {}", got, lo, buf.len()));
                    return false;
                }
                Ok(n) => got += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    st.failure = Some(e.to_string());
                    return false;
                }
            }
        }
        st.reads += 1;
        st.bytes += buf.len() as u64;
        for c in first..=last {
            let a = c * self.chunk - lo;
            let b = std::cmp::min(a + self.chunk, buf.len());
            st.chunks[c] = Some(buf[a..b].to_vec().into_boxed_slice());
            cells_set(&mut st.res, c as i32, 1);
        }
        true
    }

    // True when chunk c is resident now (a sync cache fills it here; an async one records the miss).
    fn touch(&self, st: &mut CacheState, c: usize) -> bool {
        if st.chunks[c].is_some() {
            return true;
        }
        if st.failure.is_some() {
            return false;
        }
        if self.deferred {
            st.pending.insert(c);
            return false;
        }
        self.load(st, c, c)
    }

    // The ranges to fetch for fetch round `round`: every pending (or hinted) chunk and 2^round - 1 chunks
    // each side of it, the resident ones left out, a run of chunks one range. THE PLAN IS KIN'S (`fp-plan`): the host says what
    // was missed and what is resident, and takes the ranges.
    pub fn plan_fetch(&self, input: i32, round: i32) -> Vec<Range> {
        let mut st = self.st.lock().unwrap();
        let mut pend = Cells::new();
        for &c in st.pending.iter() {
            cells_push(&mut pend, c as i32);
        }
        let mut hint = Cells::new();
        for &c in st.wanted.iter() {
            cells_push(&mut hint, c as i32);
        }
        st.pending.clear();
        st.wanted.clear();
        let mut out = Cells::new();
        crate::emon::planloop::fp_plan(&mut pend, &mut hint, &mut st.res, self.chunk as i32, self.len as i32, input, round, &mut out);
        (0..cells_len(&out) / 3).map(|i| Range { input: cells_at(&out, 3 * i), offset: cells_at(&out, 3 * i + 1), length: cells_at(&out, 3 * i + 2) }).collect()
    }

    // Make [offset, offset + length) resident: what a `bytes` request does. Err is the source's failure.
    pub fn fetch(&self, offset: i32, length: i32) -> Result<(), ()> {
        let mut st = self.st.lock().unwrap();
        if length <= 0 {
            return Ok(());
        }
        let first = offset as usize / self.chunk;
        let last = (offset as usize + length as usize - 1) / self.chunk;
        // runs of chunks that are not resident, each one read of the source
        let mut c = first;
        while c <= last {
            if st.chunks[c].is_some() {
                c += 1;
                continue;
            }
            let mut e = c;
            while e < last && st.chunks[e + 1].is_none() {
                e += 1;
            }
            if !self.load(&mut st, c, e) {
                return Err(());
            }
            c = e + 1;
        }
        Ok(())
    }

    pub fn failure(&self) -> Option<(bool, String)> {
        let st = self.st.lock().unwrap();
        st.failure.clone().map(|m| (st.short, m))
    }

    pub fn bytes_read(&self) -> u64 {
        self.st.lock().unwrap().bytes
    }
    pub fn reads(&self) -> u32 {
        self.st.lock().unwrap().reads
    }
    pub fn hints(&self) -> u32 {
        self.st.lock().unwrap().hints
    }

    // The input's length in bytes.
    pub fn length(&self) -> usize {
        self.len
    }

    // A PUSHED cache (P9.3, the browser): one nothing can read FROM. An embedder whose reads are promises cannot give the
    // engine a `read_at` that blocks, so the engine only ever misses (`deferred`), says what (`plan_fetch`, `missing`) and the
    // embedder pushes the bytes in (`provide`) before it runs the unit again: the host loop of D058, owned from outside.
    pub fn pushed(len: usize, chunk: usize) -> Arc<ChunkCache> {
        struct Nothing(u64);
        impl ByteSource for Nothing {
            fn len(&self) -> u64 {
                self.0
            }
            fn read_at(&self, _off: u64, _buf: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::WouldBlock, "a pushed source is read only where it was provided"))
            }
        }
        Arc::new(ChunkCache::new(Arc::new(Nothing(len as u64)), len, chunk.max(1), true))
    }

    // Make resident the chunks that `data` (the bytes at `offset`) covers whole. A range that starts or ends inside a chunk
    // leaves that chunk to a later read: the ranges `plan_fetch` and `missing` give are chunk-aligned (the last ends at the
    // length).
    pub fn provide(&self, offset: usize, data: &[u8]) {
        let mut st = self.st.lock().unwrap();
        if self.len == 0 || offset >= self.len {
            return;
        }
        st.reads += 1;
        st.bytes += data.len() as u64;
        let end = std::cmp::min(offset + data.len(), self.len);
        let first = (offset + self.chunk - 1) / self.chunk;
        for c in first..self.nchunks() {
            let lo = c * self.chunk;
            let hi = std::cmp::min(lo + self.chunk, self.len);
            if hi > end {
                break;
            }
            if st.chunks[c].is_none() {
                st.chunks[c] = Some(data[lo - offset..hi - offset].to_vec().into_boxed_slice());
                cells_set(&mut st.res, c as i32, 1);
            }
        }
    }

    // The runs of chunks that are not resident among those [offset, offset + length) touches, as ranges (the browser's
    // `decode` and `decode-img` requests name a span of the input the host must have before it can answer).
    pub fn missing(&self, input: i32, offset: u64, length: u64) -> Vec<Range> {
        let st = self.st.lock().unwrap();
        if length == 0 || offset >= self.len as u64 {
            return Vec::new();
        }
        let first = offset as usize / self.chunk;
        let last = (std::cmp::min(offset + length, self.len as u64) as usize - 1) / self.chunk;
        let mut out: Vec<Range> = Vec::new();
        let mut c = first;
        while c <= last {
            if st.chunks[c].is_some() {
                c += 1;
                continue;
            }
            let mut e = c;
            while e < last && st.chunks[e + 1].is_none() {
                e += 1;
            }
            let off = c * self.chunk;
            let end = std::cmp::min((e + 1) * self.chunk, self.len);
            out.push(Range { input, offset: off as i32, length: (end - off) as i32 });
            c = e + 1;
        }
        out
    }

    // SPEC 13.1: intake round 0 reads the first and the last chunk (the header, `startxref`, the trailer).
    pub fn prefetch_ranges(&self, input: i32) -> Vec<Range> {
        if self.len == 0 {
            return Vec::new();
        }
        let n = self.nchunks();
        let mut out = self.missing(input, 0, std::cmp::min(self.chunk, self.len) as u64);
        out.extend(self.missing(input, ((n - 1) * self.chunk) as u64, (self.len - (n - 1) * self.chunk) as u64));
        out.dedup();
        out
    }

    // The embedder's read failed (`short`: it gave fewer bytes than its length said, the `source-changed` of D058): the run ends
    // with that error, as it does when a native source fails.
    pub fn fail(&self, short: bool, message: &str) {
        let mut st = self.st.lock().unwrap();
        st.short = short;
        st.failure = Some(message.to_string());
    }
}

// What is resident, read in place: the decode requests' codecs read the input through this (a pushed cache), never through a
// source that could miss. A read that starts at a chunk that is not resident is `WouldBlock`.
impl ByteSource for ChunkCache {
    fn len(&self) -> u64 {
        self.len as u64
    }
    fn read_at(&self, off: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        if off >= self.len as u64 || buf.is_empty() {
            return Ok(0);
        }
        let st = self.st.lock().unwrap();
        let mut got = 0usize;
        let mut at = off as usize;
        while got < buf.len() && at < self.len {
            let c = at / self.chunk;
            match &st.chunks[c] {
                Some(ch) => {
                    let o = at - c * self.chunk;
                    let n = std::cmp::min(buf.len() - got, ch.len() - o);
                    buf[got..got + n].copy_from_slice(&ch[o..o + n]);
                    got += n;
                    at += n;
                }
                None => break,
            }
        }
        if got == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock, "that part of the source is not resident"));
        }
        Ok(got)
    }
}

impl SrcBacking for ChunkCache {
    fn len(&self) -> i32 {
        self.len as i32
    }
    fn at(&self, i: i32) -> i32 {
        let c = i as usize / self.chunk;
        let mut st = self.st.lock().unwrap();
        if !self.touch(&mut st, c) {
            return -1;
        }
        st.chunks[c].as_ref().unwrap()[i as usize - c * self.chunk] as i32
    }
    fn span(&self, s: i32, buf: &mut [u8]) -> bool {
        if buf.is_empty() {
            return true;
        }
        let mut st = self.st.lock().unwrap();
        let s = s as usize;
        let first = s / self.chunk;
        let last = (s + buf.len() - 1) / self.chunk;
        let mut ok = true;
        for c in first..=last {
            if self.touch(&mut st, c) {
                let ch = st.chunks[c].as_ref().unwrap();
                let lo = std::cmp::max(s, c * self.chunk);
                let hi = std::cmp::min(s + buf.len(), c * self.chunk + ch.len());
                buf[lo - s..hi - s].copy_from_slice(&ch[lo - c * self.chunk..hi - c * self.chunk]);
            } else {
                ok = false;
            }
        }
        ok
    }
    fn hint(&self, s: i32, e: i32) {
        let mut st = self.st.lock().unwrap();
        st.hints += 1;
        if self.deferred && e > s && self.len > 0 {
            let first = std::cmp::max(s, 0) as usize / self.chunk;
            let last = std::cmp::min((e - 1) as usize, self.len - 1) / self.chunk;
            for c in first..=last {
                if st.chunks[c].is_none() {
                    st.wanted.insert(c);
                }
            }
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// An in-memory source is read in place: no cache, no copy, no miss.
struct SliceBacking(Arc<dyn ByteSource>);

impl SrcBacking for SliceBacking {
    fn len(&self) -> i32 {
        self.0.len() as i32
    }
    fn at(&self, i: i32) -> i32 {
        self.0.as_slice().unwrap()[i as usize] as i32
    }
    fn span(&self, s: i32, buf: &mut [u8]) -> bool {
        let s = s as usize;
        buf.copy_from_slice(&self.0.as_slice().unwrap()[s..s + buf.len()]);
        true
    }
    fn hint(&self, _s: i32, _e: i32) {}
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

struct CacheMisses {
    cache: Arc<ChunkCache>,
    input: i32,
}

impl Misses for CacheMisses {
    fn take(&mut self, round: i32) -> Vec<Range> {
        self.cache.plan_fetch(self.input, round)
    }
}

// ------------------------------------------------------------ raster intake
//
// An input that kin's `rs-sniff` says is a PNG, a JPEG or a TIFF (SPEC 2.0, D187) is not a PDF: its unit is
// `emon.rasterin`'s `rs-unit`, which asks the host's `ImageDecode` port (`imgdec.rs`) for each frame through
// the plan/fulfil loop and builds one `image` page per frame. THIS IS SEPARATE FROM `attempt()`, which is the
// PDF unit and is not called for an image. OCR is not wired (P6.5), so an image page has no text.

// An `imgdec::Source` over a span of an input's `ByteSource`: what the decode request names (input, offset,
// length), read in place; nothing is copied until the codec asks for a range.
struct Span {
    src: Arc<dyn ByteSource>,
    off: u64,
    len: u64,
}

impl imgdec::Source for Span {
    fn size(&self) -> u64 {
        self.len
    }
    fn read_at(&self, off: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        if off >= self.len {
            return Ok(0);
        }
        let n = std::cmp::min(buf.len() as u64, self.len - off) as usize;
        self.src.read_at(self.off + off, &mut buf[..n])
    }
}

// OCR wall time, in microseconds, of the FIRST pass of a page (`pi-ocr`, page-local id 16) and of the TARGETED passes (P7.4: every other `ocr`
// request), summed over a process's requests: what `--stats` of the driver prints and `bb fusion-bench` reads. Counters, not a result: the Engine's
// output never depends on them.
pub static OCR_US: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

// The LIVE ports' fulfiller (SPEC 7.2): `ImageDecode` (D187) answers `decode` requests for this input from the host's
// codecs; `Ocr` (D211) answers `ocr` requests from the embedder's engine, or `unsupported` when it has none. No
// Renderer is configured (P6.2). `keep` holds the pixels in a decode answer (a recording wants them, as canonical
// PNG, and so does a live OCR engine; a plain conversion needs only the numbers); `recording` also keeps the OCR
// engine's thresholded image, which only a transcript wants (D211).
pub fn port_fulfiller(source: Arc<dyn ByteSource>, idx: usize, keep: bool, recording: bool, ocr: Option<OcrPort>, codecs: Option<Arc<dyn PdfCodecs>>) -> impl Fn(&Request, &plan::Bitmaps) -> Result<Answer, PlanError> + Send + Sync {
    use crate::emon::plan as kp;
    move |req: &Request, bm: &plan::Bitmaps| -> Result<Answer, PlanError> {
        // WHICH PORT a request goes to, or that none is configured, is kin's (`pl-route`); this host has no renderer
        // (D199: the Engine's own `Ports` sends a render to one when it has one)
        match plan::route(req.kind(), ocr.is_some(), false) {
            plan::Route::DecodeImg => return decode_img(req, &source, idx, codecs.as_deref()),
            plan::Route::Unsupported => return Ok(plan::unsupported_answer(req)),
            plan::Route::Ocr => {
                return match &ocr {
                    // an engine that panics on a page is a failed OCR of it, not a crashed process
                    Some(p) => match std::panic::catch_unwind(AssertUnwindSafe(|| {
                        let t0 = std::time::Instant::now();
                        let r = p.0.fulfil(req, bm, recording);
                        OCR_US[if req.id() % 256 == 16 { 0 } else { 1 }].fetch_add(t0.elapsed().as_micros() as u64, Ordering::Relaxed);
                        r
                    })) {
                        Ok(r) => r,
                        Err(_) => {
                            let mut c = Cells::new();
                            kp::an_fail(&mut c, plan::KIND_OCR, req.id(), plan::STATUS_FAILED);
                            Ok(Answer { rec: to_vec(&c), bitmap: None })
                        }
                    },
                    None => Ok(plan::unsupported_answer(req)),
                };
            }
            plan::Route::Decode => {}
            plan::Route::Render | plan::Route::None => return Err(PlanError::Fulfil("no port is configured for this request kind".to_string())),
        }
        let (input, off, len, filter, frame) =
            (req.field(kp::dc_input()), req.field(kp::dc_offset()), req.field(kp::dc_length()), req.field(kp::dc_filter()), req.field(kp::dc_frame()));
        if input != idx as i32 || off < 0 || len < 0 || off as u64 + len as u64 > source.len() {
            return Err(PlanError::Fulfil("a decode request names bytes the input does not have".to_string()));
        }
        let mut c = Cells::new();
        let fail = |c: &mut Cells, status: i32| {
            crate::emon::plan::an_fail(c, plan::KIND_DECODE, req.id(), status);
            Ok(Answer { rec: to_vec(c), bitmap: None })
        };
        // a DCT stream is a JPEG file: the span is read in place (a scanned PDF page's image, D212); the other PDF
        // image filters (JPX, JBIG2, CCITT) are P6.1a's
        if filter != crate::emon::plan::flt_none() && filter != crate::emon::plan::flt_dct() {
            return fail(&mut c, crate::emon::plan::ps_unsupported());
        }
        let span = Span { src: source.clone(), off: off as u64, len: len as u64 };
        // a codec that panics on damage is a damaged image, not a crashed process
        let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| imgdec::decode(&span, frame)))
            .unwrap_or_else(|_| Err(imgdec::Fail::Failed("the decoder panicked".to_string())));
        match decoded {
            Ok(d) => {
                crate::emon::plan::an_decode(&mut c, req.id(), d.w, d.h, d.ch, d.dpi100, d.bilevel as i32, d.frames);
                let bitmap = match (&d.pixels, keep && (filter != crate::emon::plan::flt_dct() || ocr.is_some())) {
                    (Some(px), true) => Some(Arc::new(port::Bitmap::from_bytes(d.w, d.h, d.ch, px))),
                    _ => None,
                };
                Ok(Answer { rec: to_vec(&c), bitmap })
            }
            Err(imgdec::Fail::Failed(_)) => fail(&mut c, plan::STATUS_FAILED),
            Err(imgdec::Fail::Unsupported(_)) => fail(&mut c, crate::emon::plan::ps_unsupported()),
            Err(imgdec::Fail::Limit(n)) => Ok(Answer { rec: vec![5, plan::KIND_DECODE, req.id(), crate::emon::plan::ps_limit(), std::cmp::min(n, i32::MAX as u64) as i32], bitmap: None }),
        }
    }
}

// A span of the input, whole or an error (the `decode-img` request names bytes of the input by offset and length).
fn read_span(source: &Arc<dyn ByteSource>, off: i64, len: i64) -> Result<Vec<u8>, PlanError> {
    if off < 0 || len < 0 || off as u64 + len as u64 > source.len() {
        return Err(PlanError::Fulfil("a decode-img request names bytes the input does not have".to_string()));
    }
    let mut v = vec![0u8; len as usize];
    let mut got = 0usize;
    while got < v.len() {
        let n = source.read_at(off as u64 + got as u64, &mut v[got..]).map_err(|e| PlanError::Fulfil(format!("a read of the source failed: {}", e)))?;
        if n == 0 {
            return Err(PlanError::Fulfil("the source is shorter than it said".to_string()));
        }
        got += n;
    }
    Ok(v)
}

// The bytes a `decode-img` request names (kin's `dq-where` / `dq-offset` / `dq-length`): a span of this input (where is its
// index), or of the unit's PAYLOAD (where -2); -1 names none (P6.1a, D291).
fn named_bytes(req: &Request, source: &Arc<dyn ByteSource>, idx: usize, at: (i32, i32, i32)) -> Result<Vec<u8>, PlanError> {
    let (wh, off, len) = (req.field(at.0), req.field(at.1), req.field(at.2));
    match wh {
        -1 => Ok(Vec::new()),
        -2 => {
            if off < 0 || len < 0 || off as u64 + len as u64 > req.payload.len() as u64 {
                return Err(PlanError::Fulfil("a decode-img request names payload bytes the unit did not make".to_string()));
            }
            Ok(req.payload[off as usize..(off + len) as usize].to_vec())
        }
        w if w == idx as i32 => read_span(source, off as i64, len as i64),
        _ => Err(PlanError::Fulfil("a decode-img request names an input this run does not have".to_string())),
    }
}

// The `decode-img` request (kind 6; P6.1a, D117, D291): one PDF image's codestream to its 8-bit pixels (`pdfimg`). The answer
// always carries the pixels (kin adopts them); a transcript stores them, never the codestream.
fn decode_img(req: &Request, source: &Arc<dyn ByteSource>, idx: usize, codecs: Option<&dyn PdfCodecs>) -> Result<Answer, PlanError> {
    use crate::emon::plan as kp;
    let f = |k: i32| req.field(k);
    let a = pdfimg::Args { filter: f(kp::dq_filter()), w: f(kp::dq_w()), h: f(kp::dq_h()), comps: f(kp::dq_comps()), bpc: f(kp::dq_bpc()), k: f(kp::dq_k()), columns: f(kp::dq_columns()), rows: f(kp::dq_rows()), flags: f(kp::dq_ccitt()) };
    let data = named_bytes(req, source, idx, (kp::dq_where(), kp::dq_offset(), kp::dq_length()))?;
    let globals = named_bytes(req, source, idx, (kp::dq_gwhere(), kp::dq_goffset(), kp::dq_glength()))?;
    let mut c = Cells::new();
    let fail = |c: &mut Cells, status: i32| {
        crate::emon::plan::an_fail(c, plan::KIND_DECODE_IMG, req.id(), status);
        Ok(Answer { rec: to_vec(c), bitmap: None })
    };
    // a codec that panics on damage is a damaged image, not a crashed process
    let decoded = std::panic::catch_unwind(AssertUnwindSafe(|| pdfimg::decode(&a, &data, &globals, codecs, port::limit_of(9) as u64)))
        .unwrap_or_else(|_| Err(pdfimg::CodecFail::Failed("the decoder panicked".to_string())));
    match decoded {
        Ok(p) => {
            crate::emon::plan::an_decode_img(&mut c, req.id(), p.w, p.h, p.ch, p.bilevel as i32);
            Ok(Answer { rec: to_vec(&c), bitmap: Some(Arc::new(port::Bitmap::from_bytes(p.w, p.h, p.ch, &p.px))) })
        }
        Err(pdfimg::CodecFail::Failed(_)) => fail(&mut c, plan::STATUS_FAILED),
        Err(pdfimg::CodecFail::Unsupported(_)) => fail(&mut c, crate::emon::plan::ps_unsupported()),
        Err(pdfimg::CodecFail::Limit(n)) => Ok(Answer { rec: vec![5, plan::KIND_DECODE_IMG, req.id(), crate::emon::plan::ps_limit(), std::cmp::min(n, i32::MAX as u64) as i32], bitmap: None }),
    }
}

// One attempt's end, for either kind of input: it missed, it asked for something, or it finished.
enum RStep {
    Miss,
    Requests,
    Done(Outcome),
    // the document pass is done and the page units are next (P7.U)
    Doc(Box<UnitDoc>),
}

// The locale hint's code points (kin's `loc`: what `emon.scan` reads the OCR language from); empty for none.
fn locale_cells(opts: &Options) -> Cells {
    let mut c = Cells::new();
    if let Some(l) = &opts.locale {
        for ch in l.chars() {
            cells_push(&mut c, ch as i32);
        }
    }
    c
}

// What the document pass leaves for the page units and the document unit (P7.U, D195): kin's contexts (`emon.enctx`), and what the input said it is.
// `doc.kind` says whether it is a PDF (the text layer's arenas, the catalogue's extras, the plan of what each page's unit will ask) or a raster input.
struct UnitDoc {
    #[cfg(target_arch = "wasm32")]
    #[cfg(emon_interpret)]
    port_crops: (Cells, Cells),
    #[cfg(all(feature = "vision", not(target_arch = "wasm32")))]
    prices: Option<crate::vision::price_rows::Plan>,
    m: Arenas,
    ev: EvArenas,
    doc: Doc,
    info: Intake,
}

#[cfg(all(feature = "vision", not(target_arch = "wasm32")))]
fn capture_prices(unit: &mut UnitDoc, image: &port::Bitmap) -> Option<crate::vision::price_rows::Plan> {
    use crate::emon::recovery::rc_live_plan;
    let (runs, words) = (&mut unit.ev.oruns, &mut unit.ev.owords);
    if !crate::vision::price_rows::accepts(runs) {
        return None;
    }
    let mut boxes = Cells::new();
    let height = rc_live_plan(image, &mut unit.m.pages, runs, words, &mut unit.doc.et, &mut boxes);
    crate::vision::price_rows::capture(image, height, &boxes)
}

#[cfg(all(test, feature = "vision", not(target_arch = "wasm32")))]
pub(crate) fn price_crops(image: &port::Bitmap, words: &mut Cells, text: &mut Cells)
    -> Option<crate::vision::price_rows::Plan> {
    let mut boxes = Cells::new();
    let height = crate::emon::recovery::rc_plan(image, words, text, &mut boxes);
    crate::vision::price_rows::capture(image, height, &boxes)
}

// What kin's document pass says the input is (`Doc`'s `kind`, `ifmt`, `ipages`, `imajor`, `iminor`, `ienc`).
fn intake_of(doc: &Doc, len: u64) -> Intake {
    let format = if doc.ifmt == en_fmt_pdf() {
        "pdf"
    } else if doc.ifmt == en_fmt_png() {
        "png"
    } else if doc.ifmt == en_fmt_jpeg() {
        "jpeg"
    } else if doc.ifmt == en_fmt_images() {
        "images"
    } else {
        "tiff"
    };
    Intake { format, version: (doc.imajor, doc.iminor), pages: doc.ipages.max(0) as usize, encrypted: doc.ienc == 1, bytes: len }
}

// One page's (a raster input's frame's) unit (P7.U, D195): its own requests and answers and its `BitmapSet`; it writes nothing until its answers are in,
// and never reads the input. One call of kin's.
// `dry` makes it a DRY attempt (P10.2, `pu-dry`): the part before the first write, which a parallel host runs for the pages ahead to learn what they will ask.
fn unit_page(d: &mut UnitDoc, i: usize, idx: usize, len: u64, opts: &Options, dry: bool, answers: &mut Cells, rq: &mut Cells, bms: &BitmapSet) -> i32 {
    let mut c = cfg_of(opts);
    c.dry = dry as i32;
    en_page(&mut c, &mut d.doc, &mut d.ev, i as i32, idx as i32, len as i32, answers, rq, bms)
}

// The document unit (stage 3) over the text layer and whatever the page units added to it: fusion, the evidence, furniture, tables, headings,
// paragraphs and columns, the Model. All of it is kin's (`emon.engine`), whatever the kind of the input.
type Finish = fn(Box<UnitDoc>, &Options) -> Outcome;
fn finish_doc(d: Box<UnitDoc>, opts: &Options) -> Outcome {
    finish_with_flow(d, opts, |_, _| {})
}

fn finish_with_flow(d: Box<UnitDoc>, opts: &Options, visit: impl FnOnce(&mut Doc, &Scratch)) -> Outcome {
    let UnitDoc { mut m, mut ev, mut doc, info, .. } = *d;
    let mut s = Scratch::new();
    let r = en_finish(&mut cfg_of(opts), &mut doc, &mut ev, &mut m, &mut s);
    if matches!(r, 0 | 1) { visit(&mut doc, &s); }
    finished(r, doc, m, info, opts)
}

// What kin's document unit answered (`emon.engine`: 0 built, 1 built with the asset unit still to run, 2 `pl-check`, 3 `model-check`, 4 `model-check-assets`).
fn finished(r: i32, mut doc: Doc, m: Arenas, info: Intake, opts: &Options) -> Outcome {
    match r {
        0 | 1 => {
            let evidence = if opts.keep_evidence { Some(std::mem::take(&mut doc.evidence)) } else { None };
            // `figures` leaves the asset stage to the asset unit (D351): what it needs
            let pending = if r == 1 { Some(PendingAssets { cand: std::mem::take(&mut doc.cand), cbytes: std::mem::take(&mut doc.cbytes), rfrom: doc.rfrom, spans: std::mem::take(&mut doc.spans) }) } else { None };
            Outcome::Built(Built { arenas: m, evidence, intake: info, pending })
        }
        2 => Outcome::Failed(Error::Internal(format!("pl-check {}", doc.fcode))),
        3 => Outcome::Failed(Error::Internal(format!("model-check {} at node {}", doc.fcode, doc.fnode))),
        _ => Outcome::Failed(Error::Internal(format!("model-check-assets {} at {}", doc.fcode, doc.fnode))),
    }
}

// The Options the document unit reads (`emon.enctx`'s `Cfg`).
fn cfg_of(opts: &Options) -> Cfg {
    let mut c = Cfg::new();
    c.ocr = opts.ocr;
    c.oengine = opts.ocr_engine.code();
    c.capture = opts.capture as i32;
    c.oread = opts.ocr_readings as i32;
    c.ocomp = opts.ocr_compose as i32;
    c.detail = opts.detail as i32;
    c.scope = opts.ocr_scope.code();
    c.furn = opts.furniture.mode();
    c.level = opts.assets.level();
    c.dpi = opts.asset_dpi;
    c.pixels = opts.asset_pixels;
    c.abyte = opts.asset_bytes;
    c.tbyte = opts.assets_bytes;
    c.sigs = if opts.asset_signatures { 1 } else { 0 };
    c.keep = opts.keep_evidence as i32;
    #[cfg(feature = "__test_hooks")]
    {
        c.nort = opts.no_retarget as i32;
        c.tabl = opts.tables_scored as i32;
    }
    if opts.locale.is_some() {
        c.haveloc = 1;
        c.lcl = locale_cells(opts);
    }
    c
}

// The checks of a finished Model: `model-check`, and `model-check-assets` when `assets` is on (kin's `en-seal`).
fn seal_arenas(m: &mut Arenas, opts: &Options) -> Option<Error> {
    let (mut chk, mut out) = (Cells::new(), Cells::new());
    match en_seal(m, &mut chk, &mut out, opts.assets.level()) {
        0 => None,
        1 => Some(Error::Internal(format!("model-check {} at node {}", cells_at(&out, 0), cells_at(&out, 1)))),
        _ => Some(Error::Internal(format!("model-check-assets {} at {}", cells_at(&out, 0), cells_at(&out, 1)))),
    }
}

// ONE ATTEMPT OF THE DOCUMENT PASS for one input, from scratch on a fresh view and fresh contexts: kin's `en-attempt` (a PNG, JPEG or TIFF by its sniff is
// read by the raster unit, anything else by the PDF one, which refuses what is not a PDF by name). A miss at any checkpoint ends it at once: what a missed
// attempt computed is never looked at, and a failure or a panic in one that missed is a miss, never reported (SPEC 13.1).
fn dispatch(view: &Src, pw: &Src, answers: &mut Cells, rq: &mut Cells, idx: usize, opts: &Options, intake_only: bool, len: u64, trace: bool) -> RStep {
    let (mut m, mut ev, mut doc) = (Arenas::new(), EvArenas::new(), Doc::new());
    if trace { cells_push(&mut doc.origins, 1); }
    let r = en_attempt(view, pw, &mut cfg_of(opts), &mut doc, &mut ev, &mut m, &mut Pass::new(), answers, rq, idx as i32, intake_only as i32);
    if r == at_miss() {
        RStep::Miss
    } else if r == at_requests() {
        RStep::Requests
    } else if r == at_failed() {
        RStep::Done(Outcome::Failed(status_name(idx, doc.fcode)))
    } else if r == at_internal() {
        RStep::Done(Outcome::Failed(Error::Internal(format!("the raster unit answered status {}", doc.fcode))))
    } else if r == at_intake() {
        RStep::Done(Outcome::Intake(intake_of(&doc, len)))
    } else {
        let info = intake_of(&doc, len);
        RStep::Doc(Box::new(UnitDoc { m, ev, doc, info,
            #[cfg(target_arch = "wasm32")]
            #[cfg(emon_interpret)]
            port_crops: Default::default(),
            #[cfg(all(feature = "vision", not(target_arch = "wasm32")))] prices: None }))
    }
}

// ------------------------------------------------------------------- stats

// What the loop did, for the driver and the async gate. Not part of the Model (the Model is the same
// whichever way the bytes arrived).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunStats {
    // the document pass's attempts, fetch rounds and bytes requests; `requests` counts every request of every unit
    pub attempts: i32,
    pub fetch_rounds: i32,
    pub bytes_requests: i32,
    pub requests: i32,
    pub source_reads: u32,
    pub bytes_fetched: u64,
    pub input_bytes: u64,
    // per page unit (P7.U): the rounds it took and the requests it made, in page order
    pub page_rounds: Vec<i32>,
    pub page_requests: Vec<i32>,
    // P7.S (D210, `bb fusion-bench`): wall time in microseconds. `fulfil_us` is what the host's ports took, summed over every request of the input, by request
    // kind (index: 1 render, 2 decode, 3 `ocr` of a page's first pass, 4 bytes, 5 crop, 6 decode-img; 7 the `ocr` requests of every later pass). `pass_us` is the
    // document pass (a loop of its own), `pages_us` every page unit with the ports' time in it, `finish_us` the document unit (stage 3), so the page units' kin
    // time is `pages_us` less the ports' time in them. Counters: the Model never depends on them.
    pub fulfil_us: [u64; 8],
    pub pass_us: u64,
    pub pages_us: u64,
    pub finish_us: u64,
}

// The LIVE port set: a request goes where kin says (`pl-route`, P10.8): a `render` or `crop` to the configured Renderer, everything
// else to the host's own fulfiller (`port_fulfiller`), which also answers `unsupported` where no port is configured (D199).
struct Ports {
    render: Option<RenderFulfiller>,
    local: Box<dyn Fulfiller>,
    ocr: bool,
    // true when the request in that place went to the renderer
    order: VecDeque<bool>,
}

impl Fulfiller for Ports {
    fn start(&mut self, req: &plan::Request, bitmaps: &plan::Bitmaps) -> Result<(), PlanError> {
        match self.render.as_mut() {
            Some(r) if plan::route(req.kind(), self.ocr, true) == plan::Route::Render => {
                r.start(req, bitmaps)?;
                self.order.push_back(true);
            }
            _ => {
                self.local.start(req, bitmaps)?;
                self.order.push_back(false);
            }
        }
        Ok(())
    }
    fn next(&mut self) -> Result<plan::Answer, PlanError> {
        match (self.order.pop_front(), self.render.as_mut()) {
            (Some(true), Some(r)) => r.next(),
            (Some(_), _) => self.local.next(),
            (None, _) => Err(PlanError::Fulfil("next without a started request".to_string())),
        }
    }
}

// The ports' fulfiller, timed by request kind (`RunStats::fulfil_us`).
struct TimedPorts<'a> {
    inner: &'a mut dyn Fulfiller,
    us: [u64; 8],
}

impl<'a> Fulfiller for TimedPorts<'a> {
    fn start(&mut self, req: &plan::Request, bitmaps: &plan::Bitmaps) -> Result<(), PlanError> {
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = std::time::Instant::now();
        let r = self.inner.start(req, bitmaps);
        let k = if req.kind() == plan::KIND_OCR && req.id() % 256 != 16 { 7 } else { (req.kind().max(0) as usize).min(6) };
        #[cfg(not(target_arch = "wasm32"))]
        { self.us[k] += t0.elapsed().as_micros() as u64; }
        r
    }
    fn next(&mut self) -> Result<plan::Answer, PlanError> {
        self.inner.next()
    }
}

// ------------------------------------------------------------------- intake

// Stage 0, cheap: what the file says it is (SPEC 13). Opening it reads the header, the trailer and the
// cross reference and the page tree, no page.
#[derive(Debug, Clone, PartialEq)]
pub struct Intake {
    pub format: &'static str,
    pub version: (i32, i32),
    pub pages: usize,
    pub encrypted: bool,
    pub bytes: u64,
}

// ------------------------------------------------------------------- engine

pub struct Engine {
    cfg: Config,
}

// The result of one input's unit, kept from the attempt that did not miss.
struct Built {
    arenas: Arenas,
    evidence: Option<String>,
    intake: Intake,
    // At `assets: figures` the document unit stops before the asset stage (D351): what the asset unit still needs. None otherwise.
    pending: Option<PendingAssets>,
}

// The asset unit's input at the level `figures` (SPEC 10.11, D351): the candidate rows and their bytes the document pass made, and
// `rfrom`, 0 for a PDF or the `afm` of a raster input's format.
#[derive(Clone)]
struct PendingAssets {
    cand: Cells,
    cbytes: Buf,
    rfrom: i32,
    spans: Cells,
}

enum Outcome {
    Observed(Box<UnitDoc>),
    // the unit has not finished (or stopped with a miss)
    None,
    Built(Built),
    Intake(Intake),
    Failed(Error),
}

// A document's status as the Engine names it (kin's `ds`): which of its errors it is, and for a damaged input its name.
fn damaged(input: usize, code: i32) -> Error {
    let mut status = String::new();
    crate::emon::planloop::ds_emit_name(&mut status, crate::emon::planloop::ds_known(code));
    Error::Damaged { input, status }
}

fn status_name(input: usize, status: i32) -> Error {
    match crate::emon::planloop::ds_class(status) {
        1 => Error::UnsupportedFormat { input },
        2 => Error::PasswordRequired { input },
        3 => Error::PasswordIncorrect { input },
        4 => Error::EncryptionUnsupported { input },
        _ => damaged(input, status),
    }
}

// A kin limit breach unwinds with a `port::LimitBreach` (kind, limit, actual), caught by its type; its name is the table's in kin (`emon.limits`). Any
// other panic is `internal`, with its message.
fn panic_error(p: Box<dyn std::any::Any + Send>) -> Error {
    if let Some(b) = p.downcast_ref::<port::LimitBreach>() {
        return Error::Limit { name: b.name(), limit: b.limit as i64, actual: b.actual as i64 };
    }
    Error::Internal(panic_message(p))
}

// The document unit under `catch_unwind`: what a panic in it becomes is what a panic in a page unit becomes (`panic_error`).
fn finish_guarded(f: impl FnOnce() -> Outcome) -> Outcome {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(o) => o,
        Err(p) => Outcome::Failed(panic_error(p)),
    }
}

fn panic_message(p: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = p.downcast_ref::<&str>() {
        s.to_string()
    } else {
        "a panic".to_string()
    }
}

// How the loop runs: live (no transcript), recording one, or replaying one.
enum Mode<'a> {
    Live,
    Record(&'a mut Transcript),
    Replay(&'a Transcript),
}

// A residency map of `n` chunks, none resident.
fn zeros(n: usize) -> Cells {
    let mut c = Cells::new();
    for _ in 0..n {
        cells_push(&mut c, 0);
    }
    c
}

fn to_vec(c: &Cells) -> Vec<i32> {
    (0..cells_len(c)).map(|i| cells_at(c, i)).collect()
}

fn text_of(cells: &mut Cells, start: i32, len: i32) -> String {
    let mut s = String::new();
    for i in start..start + len {
        s.push(char::from_u32(text_at(cells, i) as u32).unwrap_or('\u{FFFD}'));
    }
    s
}

// THE ASSET UNIT (P6.1a, D117, D291, SPEC 10.11): the candidates of the document's image placements, in its own plan/fulfil loop, one call of kin's
// (`en-asset-unit`). It re-opens the document (the document pass's arenas are gone) and collects the placements the document pass kept; a codec image whose
// pixels are the host's is asked for through `rq`. Answers 0 (the candidates are in `d.doc.cand`, `d.doc.cbytes`), 1 (it asked) or 7 (the source missed).
fn asset_unit(view: &Src, pw: &Src, idx: usize, d: &mut UnitDoc, opts: &Options, answers: &mut Cells, rq: &mut Cells, bms: &BitmapSet, payload: &mut Buf) -> i32 {
    en_asset_unit(view, pw, &mut cfg_of(opts), &mut d.doc, &mut Pass::new(), idx as i32, answers, rq, bms, payload)
}

impl ChunkCache {
    // SPEC 13.1: intake round 0 prefetches the first and the last chunk (the header, `startxref`, the trailer).
    fn prefetch_ends(&self) {
        if self.len == 0 {
            return;
        }
        let n = self.nchunks();
        let _ = self.fetch(0, std::cmp::min(self.chunk, self.len) as i32);
        let _ = self.fetch(((n - 1) * self.chunk) as i32, (self.len - (n - 1) * self.chunk) as i32);
    }
}

impl Engine {
    pub fn new(cfg: Config) -> Engine {
        Engine { cfg }
    }

    // Stage 0 of each input: format, version, page count, whether it is encrypted. Any number of inputs.
    pub fn intake(&self, inputs: impl Into<Inputs>) -> Result<Vec<Intake>, Error> {
        let inputs = inputs.into().0;
        if inputs.is_empty() {
            return Err(Error::NoInput);
        }
        let mut out = Vec::new();
        for (i, input) in inputs.iter().enumerate() {
            match self.run_input(i, input, &Options::default(), true, Mode::Live)? {
                (Outcome::Intake(x), _) => out.push(x),
                _ => return Err(Error::Internal("intake gave no intake".to_string())),
            }
        }
        Ok(out)
    }

    // Stages 0-3 for the inputs: a Model. Several inputs are not yet one document (see the header).
    pub fn convert(&self, inputs: impl Into<Inputs>, opts: &Options) -> Result<Model, Error> {
        self.convert_stats(inputs, opts).map(|(m, _)| m)
    }

    // The same, and what the loop did (attempts, fetch rounds, bytes fetched).
    pub fn convert_stats(&self, inputs: impl Into<Inputs>, opts: &Options) -> Result<(Model, RunStats), Error> {
        self.convert_with(inputs.into().0, opts, Mode::Live)
    }

    // Convert and RECORD the plan/fulfil transcript (SPEC 13). This slice issues no requests, so it has no
    // entries, but it has the input's index and length, which a replay is checked against.
    pub fn record(&self, inputs: impl Into<Inputs>, opts: &Options) -> Result<(Model, Transcript), Error> {
        let mut t = Transcript::default();
        let (m, _) = self.convert_with(inputs.into().0, opts, Mode::Record(&mut t))?;
        Ok((m, t))
    }

    // Convert from a transcript: no Renderer or Ocr is called; a request it has no answer for is an error.
    pub fn replay(&self, inputs: impl Into<Inputs>, opts: &Options, transcript: &Transcript) -> Result<Model, Error> {
        // An additive PP recording also contains all incumbent Tesseract keys.
        // Refuse that engine mismatch before those keys can be consumed and the
        // PP key is reported merely as an unused entry. Untagged born-digital
        // recordings remain interchangeable because PP never read their pages.

        self.convert_with(inputs.into().0, opts, Mode::Replay(transcript)).map(|(m, _)| m)
    }

    fn convert_with(&self, inputs: Vec<Input>, opts: &Options, mode: Mode) -> Result<(Model, RunStats), Error> {
        if inputs.is_empty() {
            return Err(Error::NoInput);
        }
        if inputs.len() > 1 {
            return Err(Error::Unsupported("several inputs as one document are not wired yet (`intake` takes any number; convert one at a time)"));
        }
        match self.run_input(0, &inputs[0], opts, false, mode)? {
            (Outcome::Built(b), stats) => Ok((Model::from_built(b), stats)),
            _ => Err(Error::Internal("the unit finished with no Model".to_string())),
        }
    }

    // The loop over one input: limits first, a `Src` over its source, the unit run until an attempt
    // does not miss, and the stats.
    fn run_input(&self, idx: usize, input: &Input, opts: &Options, intake_only: bool, mode: Mode) -> Result<(Outcome, RunStats), Error> {
        port::with_limits(&self.cfg.limits, || self.run_input_bounded(idx, input, opts, intake_only, mode, false, finish_doc))
    }

    // The synchronous driver of a `Run` (the native hosts' loop; the browser's is `host/wasm`).
    fn run_input_bounded(&self, idx: usize, input: &Input, opts: &Options, intake_only: bool, mode: Mode, trace: bool, finish: Finish) -> Result<(Outcome, RunStats), Error> {
        let mut run = self.make_run(idx, input, opts, intake_only, finish)?;
        run.trace = trace;
        #[cfg(all(feature = "vision", not(target_arch = "wasm32")))]
        { run.capture_prices = trace && matches!(mode, Mode::Live) && opts.ocr_readings != OcrReadings::Off && cfg_of(opts).nort == 0; }
        let len = run.len;
        let this_input = vec![(idx as i32, len as i32)];
        let mut replayer: Option<Replayer> = None;
        // The live port set (D127, D211): `render` and `crop` go to the configured Renderer, reading the same input
        // through the same byte source; with none they, like the other kinds, fall to the host's own fulfiller, which
        // answers them `unsupported` (D199). Pixels are kept in the answers when a transcript is being recorded or an
        // OCR engine will read them.
        let is_recording = matches!(mode, Mode::Record(_));
        let nop = SyncFulfiller::new(port_fulfiller(input.source.clone(), idx, is_recording || self.cfg.ocr.is_some(), is_recording, self.cfg.ocr.clone(), self.cfg.pdf_codecs.clone()));
        let render = self.cfg.renderer.as_ref().map(|r| RenderFulfiller::for_input(r.clone(), idx, RenderInput { source: input.source.clone(), password: input.password.clone() }).with_overlays(&run.overlays));
        let mut live = Ports { render, local: Box::new(nop), ocr: self.cfg.ocr.is_some(), order: VecDeque::new() };
        let mut recording: Option<&mut Transcript> = None;
        match mode {
            Mode::Live => {}
            Mode::Record(t) => {
                t.inputs = this_input.clone();
                if let Some(p) = &self.cfg.ocr {
                    t.producer = p.0.producer();
                    t.engines = plan::engine_rows_for(&t.producer, opts.ocr_engine.registry_engine());
                }
                recording = Some(t);
            }
            Mode::Replay(t) => {
                t.check_inputs(&this_input)?;
                replayer = Some(Replayer::new(t));
            }
        }
        let replaying = replayer.is_some();
        let inner: &mut dyn Fulfiller = match replayer.as_mut() {
            Some(r) => r,
            None => &mut live,
        };
        // PARALLEL (P10.2, SPEC 12.1): `parallel` workers fulfil a round's requests at once and the pages ahead of the loop's are looked at meanwhile (`par.rs`).
        // A replay answers from the transcript and has nothing to run: it stays serial. The browser has no threads.
        #[cfg(not(target_arch = "wasm32"))]
        let mut par: Option<crate::par::Par> = {
            use crate::emon::planloop as lp;
            let workers = lp::pl_workers(self.cfg.parallel, port::limit_of(16)).max(1) as usize;
            if workers > 1 && !replaying {
                let exec = crate::par::Exec {
                    render: self.cfg.renderer.as_ref().map(|r| RenderFulfiller::for_input(r.clone(), idx, RenderInput { source: input.source.clone(), password: input.password.clone() }).with_overlays(&run.overlays)),
                    local: Box::new(port_fulfiller(input.source.clone(), idx, is_recording || self.cfg.ocr.is_some(), is_recording, self.cfg.ocr.clone(), self.cfg.pdf_codecs.clone())),
                    ocr: self.cfg.ocr.is_some(),
                };
                let pcfg = plan::Config { max_rounds: self.cfg.max_rounds, fetch_rounds: self.cfg.fetch_rounds };
                Some(crate::par::Par::new(exec, workers, lp::pl_ahead(workers as i32).max(0) as usize, self.cfg.limits.clone(), pcfg))
            } else {
                None
            }
        };
        // THE LOOP: the document pass (everything that reads the input; its misses fetch and re-run it), the asset unit, one unit
        // per page, then the document unit: `Run::step` walks them, and what it needs of this host is bytes and answers. The
        // wall time of each stretch is kept for `RunStats` (P7.S; the Run itself reads no clock, the browser has none).
        let mut ports = TimedPorts { inner, us: [0; 8] };
        let (mut pass_us, mut pages_us) = (0u64, 0u64);
        loop {
            #[cfg(not(target_arch = "wasm32"))]
            let t0 = std::time::Instant::now();
            let in_pass = run.in_document_pass();
            let next = run.step()?;
            let mut done = false;
            match next {
                plan::Next::Done => done = true,
                plan::Next::Fetch(reqs) => {
                    for r in &reqs {
                        run.fetch_from_source(r.field(crate::emon::plan::bq_offset()), r.field(crate::emon::plan::bq_length()))?;
                    }
                }
                plan::Next::Requests(..) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    let entries = match par.as_mut() {
                        Some(p) => run.fulfil_par(p)?,
                        None => run.fulfil(&mut ports)?,
                    };
                    #[cfg(target_arch = "wasm32")]
                    let entries = run.fulfil(&mut ports)?;
                    if let Some(t) = recording.as_deref_mut() {
                        t.entries.extend(entries);
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            let us = t0.elapsed().as_micros() as u64;
            #[cfg(target_arch = "wasm32")]
            let us = 0;
            if in_pass {
                pass_us += us;
            } else {
                pages_us += us;
            }
            if done {
                break;
            }
        }
        run.set_timing(pass_us, pages_us, ports.us);
        if let Some(r) = replayer.as_mut() {
            r.check_done().map_err(Error::Plan)?;
        }
        run.finish()
    }

    // A `Run` over `input`: the input-bytes bound is checked against the LENGTH before any byte is read (SPEC 13.1), then a `Src`
    // over the source (read in place when it is in memory, through the chunk cache otherwise).
    fn make_run(&self, idx: usize, input: &Input, opts: &Options, intake_only: bool, finish: Finish) -> Result<Run, Error> {
        if !(0..=4).contains(&opts.ocr) {
            return Err(Error::Unsupported("ocr is out of range 0..4"));
        }
        port::with_limits(&self.cfg.limits, || {
            let len = input.source.len();
            let limit = std::cmp::min(port::limit_of(0) as i64, i32::MAX as i64);
            if len as i64 > limit || len > i32::MAX as u64 {
                return Err(Error::Limit { name: "input-bytes".to_string(), limit, actual: len as i64 });
            }
            let ulen = len as usize;
            let simulate = self.cfg.simulate_async;
            let (backing, cache): (Arc<dyn SrcBacking>, Option<Arc<ChunkCache>>) = if !simulate && input.source.as_slice().is_some() {
                (Arc::new(SliceBacking(input.source.clone())), None)
            } else {
                let c = Arc::new(ChunkCache::new(input.source.clone(), ulen, self.cfg.chunk_size.max(1), simulate));
                (c.clone(), Some(c))
            };
            if simulate {
                if let Some(c) = &cache {
                    c.prefetch_ends();
                }
            }
            Ok(self.run_over(idx, backing, cache, len, input.password.clone(), opts, intake_only, finish))
        })
    }

    // A `Run` over a PUSHED cache (P9.3, the browser): the embedder gives the bytes the cache missed (`ChunkCache::provide`)
    // between `step`s, and owns the loop.
    pub fn start_pushed(&self, idx: usize, cache: Arc<ChunkCache>, password: Option<Vec<u8>>, opts: &Options, intake_only: bool) -> Result<Run, Error> {
        port::with_limits(&self.cfg.limits, || {
            let len = cache.len as u64;
            let limit = std::cmp::min(port::limit_of(0) as i64, i32::MAX as i64);
            if len as i64 > limit || len > i32::MAX as u64 {
                return Err(Error::Limit { name: "input-bytes".to_string(), limit, actual: len as i64 });
            }
            Ok(self.run_over(idx, cache.clone(), Some(cache), len, password, opts, intake_only, finish_doc))
        })
    }

    fn run_over(&self, idx: usize, backing: Arc<dyn SrcBacking>, cache: Option<Arc<ChunkCache>>, len: u64, password: Option<Vec<u8>>, opts: &Options, intake_only: bool, finish: Finish) -> Run {
        let misses: Box<dyn Misses> = match &cache {
            Some(c) => Box::new(CacheMisses { cache: c.clone(), input: idx as i32 }),
            None => Box::new(NoMisses),
        };
        let pcfg = plan::Config { max_rounds: self.cfg.max_rounds, fetch_rounds: self.cfg.fetch_rounds };
        Run {
            overlays: Default::default(),
            trace: false,
            #[cfg(target_arch = "wasm32")]
            #[cfg(emon_interpret)]
            resolve_pages: false,
            #[cfg(all(feature = "vision", not(target_arch = "wasm32")))] capture_prices: false,
            finish,
            idx,
            opts: opts.clone(),
            intake_only,
            len,
            limits: self.cfg.limits.clone(),
            machine: plan::Machine::new(&pcfg),
            base: Src::new(backing),
            pw: Src::of_bytes(password.unwrap_or_default()),
            cache,
            misses,
            outcome: Outcome::None,
            docslot: None,
            failed: None,
            fig_pend: None,
            fig_done: None,
            stats: RunStats { input_bytes: len, ..RunStats::default() },
        }
    }
}

// ----------------------------------------------------------- the run, a step at a time (P9.3)
//
// One input's conversion as a MACHINE: `step` runs kin until it needs something of the host, and says what (bytes the `Src`
// missed, or requests to fulfil); the host does it, however it likes (a native host inside the call, a browser after an
// `await`), reports back (`ChunkCache::provide` / `fetch_from_source`, `answered`) and steps again. The phases are the ones the
// loop always had: the document pass (everything that reads the input: it misses, is discarded and re-run), the asset unit
// (it reads the input too), one unit per page (P7.U, D195: its own answers, requests and `BitmapSet`, dropped when the unit
// ends, so a conversion holds one page's bitmaps; a page unit never reads the input), then the document unit, stage 3.

// THE SCHEDULE IS KIN'S (`en-next`, P10.6 S4, P10.8): which unit runs next is `Plan::phase` (`ph-doc`, `ph-asset`, `ph-pages` and the page,
// `ph-finish`, `ph-figures`, `ph-done`), advanced by the Machine, and this Run is the driver of each unit.

pub struct Run {
    #[cfg(target_arch = "wasm32")]
    #[cfg(emon_interpret)]
    pub(crate) resolve_pages: bool,
    #[cfg(all(feature = "vision", not(target_arch = "wasm32")))] capture_prices: bool,
    pub(crate) overlays: crate::render::Overlays,
    trace: bool,
    finish: Finish,
    idx: usize,
    opts: Options,
    intake_only: bool,
    len: u64,
    limits: Vec<(i32, i32)>,
    machine: plan::Machine,
    base: Src,
    pw: Src,
    cache: Option<Arc<ChunkCache>>,
    misses: Box<dyn Misses>,
    outcome: Outcome,
    docslot: Option<Box<UnitDoc>>,
    failed: Option<Error>,
    fig_pend: Option<PendingAssets>,
    fig_done: Option<Arenas>,
    stats: RunStats,
}

impl Run {
    // Whether the next `step` is still the document pass (P7.S's timing; a host that keeps a clock asks).
    pub fn in_document_pass(&self) -> bool {
        self.machine.phase() == crate::emon::planloop::ph_doc()
    }

    // The wall time a host measured (`RunStats`): the document pass, every later stretch (the document unit's own time, which
    // the Run took itself on a native build, is taken out of the pages'), and the ports' time by request kind.
    pub fn set_timing(&mut self, pass_us: u64, pages_us: u64, fulfil_us: [u64; 8]) {
        self.stats.pass_us = pass_us;
        self.stats.pages_us = pages_us.saturating_sub(self.stats.finish_us);
        self.stats.fulfil_us = fulfil_us;
    }

    // The input's length (what the source said, which a pushed cache was made with).
    pub fn len(&self) -> u64 {
        self.len
    }

    // A source that failed is the answer, whatever the loop made of the miss it caused.
    fn source_failure(&self) -> Option<Error> {
        let c = self.cache.as_ref()?;
        let (short, msg) = c.failure()?;
        Some(if short { Error::SourceChanged { input: self.idx } } else { Error::Io { input: self.idx, message: msg } })
    }

    // The source's failure, when it has failed (a pushed cache's host said its read failed or came up short).
    pub fn source_error(&self) -> Option<Error> {
        self.source_failure()
    }

    // An error of the loop, or the source's failure when it has one.
    pub fn error_of(&self, e: PlanError) -> Error {
        self.source_failure().unwrap_or_else(|| e.into())
    }

    // Read what the cache missed from the source it was made over (a native host's fetch, inside its loop).
    pub fn fetch_from_source(&mut self, offset: i32, length: i32) -> Result<(), Error> {
        if let Some(c) = &self.cache {
            if c.fetch(offset, length).is_err() {
                return Err(self.error_of(PlanError::Fulfil("a read of the source failed".to_string())));
            }
        }
        Ok(())
    }

    // The requests of the round in progress (what the last `step` handed back), sorted by id.
    pub fn requests(&self) -> &[plan::Request] {
        self.machine.requests()
    }

    // A bitmap any request of the round may name: answered so far, or one kin made.
    pub fn bitmap(&self, id: i32) -> Option<Arc<crate::port::Bitmap>> {
        self.machine.bitmap(id)
    }

    // Every bitmap the round's fulfillers may name.
    pub fn bitmaps(&self) -> &plan::Bitmaps {
        self.machine.bitmaps()
    }

    // The answers to the requests of the last `step`, one each, in any order; the entries a transcript records, in id order.
    pub fn answered(&mut self, got: Vec<Answer>) -> Result<Vec<plan::Entry>, Error> {
        let r = self.machine.answered(got);
        r.map_err(|e| self.error_of(e))
    }

    // Start every request of the round with `f` and take every completion: the round is answered.
    pub fn fulfil(&mut self, f: &mut dyn Fulfiller) -> Result<Vec<plan::Entry>, Error> {
        let r = self.machine.fulfil(f);
        r.map_err(|e| self.error_of(e))
    }

    // The same on a pool of workers (P10.2, `par.rs`): every request of the round runs at once, the answers are taken in the order they were started, and while
    // the loop is on a page unit the pages ahead of it are looked at (dry attempts, run here, on this thread) so that their requests are being answered meanwhile.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn fulfil_par(&mut self, par: &mut crate::par::Par) -> Result<Vec<plan::Entry>, Error> {
        use crate::emon::planloop as lp;
        struct Ahead<'a> {
            doc: &'a mut Option<Box<UnitDoc>>,
            opts: &'a Options,
            idx: usize,
            len: u64,
            cur: Option<usize>,
            pages: usize,
        }
        impl<'a> crate::par::Look for Ahead<'a> {
            fn page(&self) -> Option<usize> {
                self.cur
            }
            fn pages(&self) -> usize {
                self.pages
            }
            // A dry attempt writes nothing (`pu-dry`); a panic in one ends the chain and is dropped, the real unit meets what caused it in its own turn.
            fn dry(&mut self, page: usize, answers: &mut Cells, rq: &mut Cells, bms: &BitmapSet, _payload: &mut Buf) -> i32 {
                let (idx, len, opts) = (self.idx, self.len, self.opts);
                match self.doc.as_mut() {
                    Some(d) => match catch_unwind(AssertUnwindSafe(|| unit_page(d, page, idx, len, opts, true, answers, rq, bms))) {
                        Ok(1) => plan::UNIT_REQUESTS,
                        _ => plan::UNIT_DONE,
                    },
                    None => plan::UNIT_DONE,
                }
            }
        }
        let (kind, pages) = self.doc_kind();
        let cur = if self.machine.phase() == lp::ph_pages() && kind != 0 { Some(self.machine.page()) } else { None };
        let r = {
            let mut look = Ahead { doc: &mut self.docslot, opts: &self.opts, idx: self.idx, len: self.len, cur, pages };
            let mut rf = crate::par::RoundFulfiller::new(par, &mut look);
            self.machine.fulfil(&mut rf)
        };
        r.map_err(|e| self.error_of(e))
    }

    // One answer to the round, whenever it arrives (a host that awaits offers each as it comes), and `commit` when every request has one.
    pub fn offer(&mut self, a: Answer) -> Result<(), Error> {
        let r = self.machine.offer(a);
        r.map_err(|e| self.error_of(e))
    }

    pub fn commit(&mut self) -> Result<Vec<plan::Entry>, Error> {
        let r = self.machine.commit();
        r.map_err(|e| self.error_of(e))
    }

    // Whether the round has an answer to request `id`.
    pub fn has_answer(&mut self, id: i32) -> bool {
        self.machine.has(id)
    }

    // What the document pass built, for the schedule: 0 nothing, 1 a PDF, 2 a raster input; and its page count.
    fn doc_kind(&self) -> (i32, usize) {
        match &self.docslot {
            Some(d) => (d.doc.kind, d.info.pages),
            None => (0, 0),
        }
    }

    // The unit that just finished is folded into the totals, and the schedule moves on.
    fn advance(&mut self) {
        let (kind, np) = self.doc_kind();
        let assets = self.opts.assets != Assets::None;
        self.machine.end_unit();
        self.machine.next_phase(kind, assets, false, np);
    }

    // Run kin until it needs something. `Done`: every unit has finished, `finish` is next.
    pub fn step(&mut self) -> Result<plan::Next, Error> {
        let limits = self.limits.clone();
        port::with_limits(&limits, || self.step_inner())
    }

    fn step_inner(&mut self) -> Result<plan::Next, Error> {
        use crate::emon::planloop as lp;
        loop {
            let phase = self.machine.phase();
            if phase == lp::ph_doc() {
                let (idx, len, intake_only) = (self.idx, self.len, self.intake_only);
                let mut unit = |answers: &mut Cells, rq: &mut Cells, _bms: &BitmapSet, _payload: &mut Buf| -> i32 {
                    let view = self.base.view();
                    match catch_unwind(AssertUnwindSafe(|| dispatch(&view, &self.pw, answers, rq, idx, &self.opts, intake_only, len, self.trace))) {
                        Ok(RStep::Miss) => plan::UNIT_NEED_BYTES,
                        Ok(RStep::Requests) => plan::UNIT_REQUESTS,
                        Ok(RStep::Done(o)) => {
                            self.outcome = o;
                            plan::UNIT_DONE
                        }
                        Ok(RStep::Doc(d)) => {
                            let _ = self.overlays.set(crate::render::overlay_ranges(&d.doc.overlays, len));
                            self.docslot = Some(d);
                            plan::UNIT_DONE
                        }
                        Err(p) => {
                            if view.missed() {
                                plan::UNIT_NEED_BYTES
                            } else {
                                self.outcome = Outcome::Failed(panic_error(p));
                                plan::UNIT_DONE
                            }
                        }
                    }
                };
                let r = self.machine.attempt(&mut unit, &mut *self.misses);
                let next = r.map_err(|e| self.error_of(e))?;
                if let Some(e) = self.source_failure() {
                    return Err(e);
                }
                if !matches!(next, plan::Next::Done) {
                    return Ok(next);
                }
                // THE ASSET UNIT follows a PDF with `assets` on (P6.1a, D117): its image placements become asset candidates, and a codec
                // image's pixels are asked of the host (`decode-img`, one round for them all)
                self.advance();
            } else if phase == lp::ph_asset() {
                let idx = self.idx;
                let mut unit_a = |answers: &mut Cells, rq: &mut Cells, bms: &BitmapSet, payload: &mut Buf| -> i32 {
                    let view = self.base.view();
                    let doc = match &mut self.docslot {
                        Some(doc) => doc,
                        None => {
                            self.outcome = Outcome::Failed(Error::Internal("the asset unit has no document".to_string()));
                            return plan::UNIT_DONE;
                        }
                    };
                    match catch_unwind(AssertUnwindSafe(|| asset_unit(&view, &self.pw, idx, doc, &self.opts, answers, rq, bms, payload))) {
                        Ok(0) => plan::UNIT_DONE,
                        Ok(1) => plan::UNIT_REQUESTS,
                        Ok(_) if view.missed() => plan::UNIT_NEED_BYTES,
                        Ok(7) => plan::UNIT_NEED_BYTES,
                        Ok(s) => {
                            self.outcome = Outcome::Failed(Error::Internal(format!("the asset unit answered status {}", s)));
                            plan::UNIT_DONE
                        }
                        Err(p) => {
                            if view.missed() {
                                plan::UNIT_NEED_BYTES
                            } else {
                                self.outcome = Outcome::Failed(panic_error(p));
                                plan::UNIT_DONE
                            }
                        }
                    }
                };
                let r = self.machine.attempt(&mut unit_a, &mut *self.misses);
                let next = r.map_err(|e| self.error_of(e))?;
                if let Some(e) = self.source_failure() {
                    return Err(e);
                }
                if !matches!(next, plan::Next::Done) {
                    return Ok(next);
                }
                self.advance();
                if let Outcome::Failed(e) = std::mem::replace(&mut self.outcome, Outcome::None) {
                    return Err(e);
                }
            } else if phase == lp::ph_pages() {
                let i = self.machine.page();
                let (idx, len) = (self.idx, self.len);
                let mut unit_p = |answers: &mut Cells, rq: &mut Cells, bms: &BitmapSet, _payload: &mut Buf| -> i32 {
                    let r = catch_unwind(AssertUnwindSafe(|| match &mut self.docslot {
                        Some(doc) => {
                            #[cfg(target_arch = "wasm32")]
                            #[cfg(emon_interpret)]
                            if self.resolve_pages {
                                let (boxes, extra) = &mut doc.port_crops;
                                return crate::emon::recovery::rc_page(
                                    &mut cfg_of(&self.opts), &mut doc.doc, &mut doc.ev, &mut doc.m,
                                    i as i32, idx as i32, len as i32, answers, rq, bms, boxes, extra,
                                );
                            }
                            let status = unit_page(doc, i, idx, len, &self.opts, false, answers, rq, bms);
                            #[cfg(all(feature = "vision", not(target_arch = "wasm32")))]
                            if status == 0 && self.capture_prices && doc.info.pages == 1 &&
                                matches!(doc.info.format, "png" | "jpeg") {
                                let id = crate::emon::plan::pu_id(i as i32, crate::emon::plan::pi_decode());
                                doc.prices = capture_prices(doc, port::bms_get(bms, id));
                            }
                            status
                        },
                        None => 99,
                    }));
                    match r {
                        Ok(0) => plan::UNIT_DONE,
                        Ok(1) => plan::UNIT_REQUESTS,
                        Ok(s) if s == lp::ds_undecodable() || s == lp::ds_unsupported_image() => {
                            self.failed = Some(damaged(idx, s));
                            plan::UNIT_DONE
                        }
                        Ok(s) => {
                            self.failed = Some(Error::Internal(format!("a page unit answered status {}", s)));
                            plan::UNIT_DONE
                        }
                        Err(p) => {
                            self.failed = Some(panic_error(p));
                            plan::UNIT_DONE
                        }
                    }
                };
                let mut no_misses = NoMisses;
                let next = self.machine.attempt(&mut unit_p, &mut no_misses).map_err(Error::from)?;
                if !matches!(next, plan::Next::Done) {
                    return Ok(next);
                }
                if let Some(e) = self.failed.take() {
                    return Err(e);
                }
                self.advance();
            } else if phase == lp::ph_finish() {
                #[cfg(not(target_arch = "wasm32"))]
                let t_fin = std::time::Instant::now();
                // the document unit is kin too: a panic in it (a bug, or a limit breach) is the Engine's named error, never the embedder's (P10.5, D386)
                let opts = &self.opts;
                self.outcome = match self.docslot.take() {
                    Some(doc) => finish_guarded(|| (self.finish)(doc, opts)),
                    None => Outcome::None,
                };
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.stats.finish_us = t_fin.elapsed().as_micros() as u64;
                }
                // THE FIGURES UNIT (P8.5, D351): a Built Model with assets still pending goes on to it.
                let mut pending = false;
                if let Outcome::Built(b) = &mut self.outcome {
                    if let Some(pend) = b.pending.take() {
                        self.fig_pend = Some(pend);
                        pending = true;
                    }
                }
                self.machine.next_phase(0, false, pending, 0);
            } else if phase == lp::ph_figures() {
                let (idx, len) = (self.idx, self.len);
                let mut unit_f = |answers: &mut Cells, rq: &mut Cells, bms: &BitmapSet, _payload: &mut Buf| -> i32 {
                    let (base, pend) = match (&self.outcome, &self.fig_pend) {
                        (Outcome::Built(b), Some(p)) => (&b.arenas, p),
                        _ => {
                            self.failed = Some(Error::Internal("the figures unit has no Model".to_string()));
                            return plan::UNIT_DONE;
                        }
                    };
                    let opts = &self.opts;
                    let r = catch_unwind(AssertUnwindSafe(|| {
                        let mut t = base.clone();
                        let mut p = pend.clone();
                        asset_stage_figures(&mut t, &mut p, opts, idx as i32, len as i32, answers, rq, bms);
                        t
                    }));
                    match r {
                        Ok(t) => {
                            if cells_len(rq) > 0 {
                                plan::UNIT_REQUESTS
                            } else {
                                self.fig_done = Some(t);
                                plan::UNIT_DONE
                            }
                        }
                        Err(p) => {
                            self.failed = Some(panic_error(p));
                            plan::UNIT_DONE
                        }
                    }
                };
                let mut no_misses = NoMisses;
                let next = self.machine.attempt(&mut unit_f, &mut no_misses).map_err(Error::from)?;
                if !matches!(next, plan::Next::Done) {
                    return Ok(next);
                }
                if let Some(e) = self.failed.take() {
                    return Err(e);
                }
                self.advance();
                self.fig_pend = None;
                match (self.fig_done.take(), &mut self.outcome) {
                    (Some(a), Outcome::Built(b)) => b.arenas = a,
                    _ => return Err(Error::Internal("the figures unit finished with no Model".to_string())),
                }
                if let Outcome::Built(b) = &mut self.outcome {
                    if let Some(e) = seal_arenas(&mut b.arenas, &self.opts) {
                        return Err(e);
                    }
                }
            } else {
                return Ok(plan::Next::Done);
            }
        }
    }

    // The end: the Model (or the intake) the units built, and what the loop did.
    fn finish(mut self) -> Result<(Outcome, RunStats), Error> {
        let t = self.machine.totals();
        self.stats.attempts = t.attempts;
        self.stats.fetch_rounds = t.fetch_rounds;
        self.stats.bytes_requests = t.bytes_requests;
        self.stats.requests = t.requests;
        self.stats.page_rounds = t.page_rounds;
        self.stats.page_requests = t.page_requests;
        self.stats.source_reads = self.cache.as_ref().map(|c| c.reads()).unwrap_or(0);
        self.stats.bytes_fetched = self.cache.as_ref().map(|c| c.bytes_read()).unwrap_or(0);
        match self.outcome {
            Outcome::Failed(e) => Err(e),
            Outcome::None => Err(Error::Internal("the unit finished with nothing".to_string())),
            o => Ok((o, self.stats)),
        }
    }

    // The Model of a finished `step` loop of a conversion.
    pub fn into_model(self) -> Result<(Model, RunStats), Error> {
        match self.finish()? {
            (Outcome::Built(b), stats) => Ok((Model::from_built(b), stats)),
            _ => Err(Error::Internal("the unit finished with no Model".to_string())),
        }
    }

    // The stage-0 answer of a finished `step` loop of an intake.
    pub fn into_intake(self) -> Result<(Intake, RunStats), Error> {
        match self.finish()? {
            (Outcome::Intake(x), stats) => Ok((x, stats)),
            _ => Err(Error::Internal("intake gave no intake".to_string())),
        }
    }
}

// ------------------------------------------------------------------- Model
//
// The Model is the seven arenas of SPEC 3.8, owned; `Node` is a (Model, index) pair and never copies
// (SPEC 3.9). Every accessor is a kin one (`node-kind`, `node-first-child`, ...): this layer renames
// and iterates, it decides nothing. kin's Rust read parameters are `&mut Cells`, so the arenas sit
// behind a shared lock; once sealed they are read-only. Each Model owns its mark overlay.

pub mod reading {
    use super::*;

    /// Language-region hint for interpretation only. Does not affect OCR planning.
    pub struct Document {
        input: Input,
        guess: Option<String>,
    }

    impl From<Input> for Document {
        fn from(input: Input) -> Self {
            Self { input, guess: None }
        }
    }

    impl Input {
        pub fn with_locale_guess(self, tag: impl Into<String>) -> Document {
            Document {
                input: self,
                guess: Some(tag.into()),
            }
        }
    }
    impl Engine {
        /// Stop after the page units. The returned reading owns the observations,
        /// including distinct retries. Reconstruction needs no further OCR.
        pub fn recognize(
            &self,
            input: impl Into<Document>,
            opts: &Options,
        ) -> Result<Reading, Error> {
            self.recognize_with(input.into(), opts, None)
        }

        pub fn replay_reading(
            &self,
            input: impl Into<Document>,
            opts: &Options,
            transcript: &Transcript,
        ) -> Result<Reading, Error> {
            self.recognize_with(input.into(), opts, Some(transcript))
        }

        fn recognize_with(
            &self,
            document: Document,
            opts: &Options,
            transcript: Option<&Transcript>,
        ) -> Result<Reading, Error> {
            if opts.assets == Assets::Figures {
                return Err(Error::Unsupported(
                    "figure rendering requires the full conversion loop",
                ));
            }
            let Document { input, guess } = document;
            let mode = transcript.map_or(Mode::Live, Mode::Replay);
            let (out, stats) = port::with_limits(&self.cfg.limits, || {
                self.run_input_bounded(0, &input, opts, false, mode, true, |doc, _| {
                    Outcome::Observed(doc)
                })
            })?;
            let mut reading = Reading::from_outcome(out, stats, guess, opts.clone(), self.cfg.limits.clone())?;
            // Defer all extra work until resolution. Transcript replay and
            // raw OCR must never silently request another recognition.
            if transcript.is_none() && opts.ocr >= 2 && opts.capture != Capture::Scan
                && opts.ocr_readings != OcrReadings::Off && cfg_of(opts).nort == 0
                && matches!(opts.ocr_engine, OcrEngine::AppleVision | OcrEngine::Tesseract)
                && reading.word_count() > 0 {
                if let Some(photos) = input.source.grouped_images() {
                    reading.photos = Some(Box::new((Engine::new(self.cfg.clone()), photos)));
                }
            }
            Ok(reading)
        }
    }

    impl Run {
        #[cfg(target_arch = "wasm32")]
        #[cfg(emon_interpret)]
        pub(crate) fn optional_crop(&self, id: i32) -> bool {
            self.resolve_pages && crate::emon::recovery::rc_optional_crop(id) == 1
        }

        pub(crate) fn observe_pages(&mut self) {
            self.trace = true;
            self.finish = |doc, _| Outcome::Observed(doc);
        }

        pub(crate) fn into_reading(self, guess: Option<String>, limits: Vec<(i32, i32)>) -> Result<Reading, Error> {
            let opts = self.opts.clone();
            let (out, stats) = self.finish()?;
            Reading::from_outcome(out, stats, guess, opts, limits)
        }
    }

    impl Reading {
        fn from_outcome(out: Outcome, stats: RunStats, guess: Option<String>, opts: Options,
                        limits: Vec<(i32, i32)>) -> Result<Self, Error> {
            let Outcome::Observed(mut unit) = out else {
                return Err(Error::Internal("no page observations".into()));
            };
            let mut words = Cells::new();
            let pdf = unit.doc.kind == crate::emon::engine::en_kind_pdf();
            if pdf {
                crate::emon::reading::rd_index_pdf(&mut unit.doc.origins, &mut unit.doc.pg, &mut unit.doc.wd);
            }
            crate::emon::reading::rd_copy(
                &mut unit.ev.oruns,
                &mut unit.ev.owords,
                &mut unit.doc.wd,
                pdf as i32,
                &mut words,
            );
            Ok(Reading {
                photos: None,
                unit,
                words,
                guess,
                opts,
                limits,
                stats,
            })
        }
    }

    pub(super) fn word_text(words: &Cells, text: &Cells, id: i32) -> Option<String> {
        if id < 0 || id >= cells_len(words) / 19 {
            return None;
        }
        let start = cells_at(words, id * 19 + crate::emon::evidence::hd_tstart());
        let len = cells_at(words, id * 19 + crate::emon::evidence::hd_tlen());
        Some(string_of_cells(text, start, len))
    }

    /// A single registered canvas for OCR and the corresponding photo-to-canvas
    /// transforms in centipoints. The PNG carries no invented source resolution.
    pub struct RegisteredPhotos {
        pub(super) width: i32,
        pub png: Vec<u8>,
        pub maps: Vec<[i32; 4]>,
    }

    impl Engine {
        /// Attempt registration in upload order. None means keep the ordinary
        /// image sequence, including on a partial match or a workspace limit.
        pub fn register_photos(&self, photos: &[Input]) -> Option<RegisteredPhotos> {
            self.register_at(photos, None)
        }
        pub(super) fn register_at(
            &self,
            photos: &[Input],
            target: Option<i32>,
        ) -> Option<RegisteredPhotos> {
            port::with_limits(&self.cfg.limits, || {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| register(photos, target)))
                    .ok()
                    .flatten()
            })
        }
    }

    fn register(photos: &[Input], target: Option<i32>) -> Option<RegisteredPhotos> {
        use crate::emon::rasterin::{rs_default_dpi100, rs_eff_dpi100};
        use crate::emon::registration::{rg_layout, rg_luma, rg_paint, rg_preview, rg_register};
        use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
        use port::Bitmap;
        if !(2..=8).contains(&photos.len()) {
            return None;
        }
        let mut sources = vec![];
        let mut previous = None;
        let (mut sizes, mut pairs, mut maps, mut points, mut pair, mut depth) = (
            Cells::new(),
            Cells::new(),
            Cells::new(),
            Cells::new(),
            Cells::new(),
            Cells::new(),
        );
        // Bound retained gray frames independently of the general decode limit.
        // Only one input has an RGB decode in flight at any time.
        let mut remaining = 32_000_000i64;
        let mut bytes = port::limit_of(0) as u64;
        for photo in photos {
            let span = Span {
                src: photo.source.clone(),
                off: 0,
                len: photo.source.len(),
            };
            bytes = bytes.checked_sub(span.len)?;
            if photo.password.is_some() {
                return None;
            }
            let head = imgdec::decode(&span, -1).ok()?;
            let (w, h) = (head.w, head.h);
            let pixels = i64::from(w) * i64::from(h);
            if head.frames != 1
                || !(64..=8192).contains(&w)
                || !(64..=32768).contains(&h)
                || pixels > remaining.min(16_000_000)
            {
                return None;
            }
            remaining -= pixels;
            let rows = (h * 256 + w / 2) / w;
            if !(64..=4096).contains(&rows) {
                return None;
            }
            let frame = imgdec::decode(&span, 0).ok()?;
            if (frame.w, frame.h, frame.frames) != (w, h, 1) {
                return None;
            }
            let gray = {
                let raw = Bitmap::from_bytes(w, h, frame.ch, &frame.pixels?);
                if frame.ch == 1 {
                    raw
                } else {
                    let dst = Bitmap::new(w, h, 1);
                    if rg_luma(&raw, &dst) != 1 {
                        return None;
                    }
                    dst
                }
            };
            let preview = Bitmap::new(256, rows, 1);
            if rg_preview(&gray, &preview) != 1 {
                return None;
            }
            if let Some(prev) = previous {
                if rg_register(&prev, &preview, &mut points, &mut pair) != 1 {
                    return None;
                }
                for i in 0..4 {
                    cells_push(&mut pairs, cells_at(&pair, i));
                }
            }
            previous = Some(preview);
            cells_push(&mut sizes, w);
            cells_push(&mut sizes, h);
            sources.push((gray, rs_eff_dpi100(frame.dpi100)));
        }
        let width = target.unwrap_or_else(|| cells_at(&sizes, 0).min(1400));
        if rg_layout(&mut sizes, &mut pairs, width, &mut maps) != 1 {
            return None;
        }
        let end = cells_len(&maps) - 2;
        let (w, h) = (cells_at(&maps, end), cells_at(&maps, end + 1));
        if w <= 0 || h <= 0 || w * h > port::limit_of(9).min(12_000_000) {
            return None;
        }
        let mut transforms = Vec::new();
        for (page, (_, dpi)) in sources.iter().enumerate() {
            // Registration uses 24 centipoints per pixel. Physical OCR spans
            // instead use the effective resolution of each oriented photo.
            let mut m = [0, 1, 2, 3].map(|i| cells_at(&maps, page as i32 * 4 + i));
            for n in &mut m[..2] {
                *n = i32::try_from(i64::from(*n) * i64::from(*dpi) / i64::from(rs_default_dpi100()))
                    .ok()?;
            }
            if !valid_map(&m) {
                return None;
            }
            transforms.push(m);
        }
        let mut canvas = Vec::with_capacity((w * h) as usize);
        for start in (0..h).step_by(32) {
            let strip = Bitmap::new(w, (h - start).min(32), 1);
            for (page, (src, _)) in sources.iter().enumerate() {
                if rg_paint(src, &strip, &mut maps, page as i32, start, &mut depth) != 1 {
                    return None;
                }
            }
            canvas.extend(strip.to_bytes());
        }
        drop(sources);
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&canvas, w as u32, h as u32, ExtendedColorType::L8)
            .ok()?;
        Some(RegisteredPhotos {
            png,
            maps: transforms,
            width,
        })
    }

    pub(super) fn valid_map(&[a, b, x, y]: &[i32; 4]) -> bool {
        (1..=2_500_000).contains(&a)
            && b.unsigned_abs() <= 500_000
            && x.unsigned_abs() <= 98_304
            && y.unsigned_abs() <= 786_432
    }

    /// Pre-document evidence. Word IDs are local to this reading.
    pub struct Reading {
        pub(super) photos: Option<Box<(Engine, Vec<Input>)>>,
        pub(super) guess: Option<String>,
        pub(super) unit: Box<UnitDoc>,
        pub(super) words: Cells,
        pub(super) opts: Options,
        pub(super) limits: Vec<(i32, i32)>,
        pub stats: RunStats,
    }

    impl Reading {
        pub fn word_count(&self) -> i32 {
            cells_len(&self.words) / 19
        }

        pub fn word_text(&self, id: i32) -> Option<String> {
            word_text(&self.words, &self.unit.doc.et, id)
        }

        pub fn to_json(&mut self) -> String {
            let mut out = String::new();
            crate::emon::reading::rd_emit(
                &mut out,
                &mut self.words,
                &mut self.unit.doc.et,
                &mut self.unit.ev.oruns,
                &mut self.unit.ev.owords,
                &mut self.unit.doc.origins,
            );
            out
        }
    }
}

pub mod processing {
    use super::reading::Reading;
    use super::*;

    /// One observation in a single auxiliary OCR pass. Boxes are page
    /// centipoints, top-left origin. Confidence is in 0..=1000.
    pub struct PriceReread<'a> {
        pub text: &'a str,
        pub bounds: [i32; 4],
        pub confidence: i32,
        pub line: i32,
    }

    /// A single reread pass of a complete purchase table and its summary.
    /// Item tuples are (description, price) in printed order. The subtotal
    /// label is an existing primary word ID. All other cells are new crops.
    pub struct PurchaseReread<'a> {
        pub items: &'a [(PriceReread<'a>, PriceReread<'a>)],
        pub subtotal_word: i32,
        pub subtotal: PriceReread<'a>,
        pub total_label: PriceReread<'a>,
        pub total: PriceReread<'a>,
    }

    /// The source of each projected word and the observations it competes with.
    /// IDs below original_count name reading words, the rest index the supplied
    /// rereads starting at original_count. Only affected evidence is serialized.
    pub struct PriceRows {
        pub original_count: i32,
        pub(super) source_ids: Cells,
        pub(super) evidence: String,
    }

    impl PriceRows {
        pub fn source_id(&self, word: i32) -> Option<i32> {
            (0..cells_len(&self.source_ids)).contains(&word).then(|| cells_at(&self.source_ids, word))
        }

        pub fn to_json(&self) -> String {
            self.evidence.clone()
        }
    }

    pub(super) fn project_prices(words: &mut Cells, text: &mut Cells, run: i32, height: i32,
                                 rereads: &[PriceReread<'_>]) -> Option<PriceRows> {
        if !(2..=32).contains(&rereads.len()) { return None; }
        let mut extra = Cells::new();
        for r in rereads {
            let size = r.text.chars().take(33).count();
            if size > 32 { return None; }
            for x in r.bounds { cells_push(&mut extra, x); }
            cells_push(&mut extra, r.confidence);
            cells_push(&mut extra, r.line);
            cells_push(&mut extra, size as i32);
            for cp in r.text.chars() { cells_push(&mut extra, cp as i32); }
        }
        apply_projection(words, text, |evidence, w, s, projected, ids| {
            crate::emon::recovery::rc_prices(evidence, w, s, run, height, &mut extra, projected, ids)
        })
    }

    pub(super) fn apply_projection(words: &mut Cells, text: &mut Cells,
        project: impl FnOnce(&mut String, &mut Cells, &mut Cells, &mut Cells, &mut Cells) -> i32,
    ) -> Option<PriceRows> {
        let n = crate::emon::reading::rd_count(words);
        let (mut projected, mut source_ids) = (Cells::new(), Cells::new());
        let mut evidence = String::new();
        if project(&mut evidence, words, text, &mut projected, &mut source_ids) == 0 {
            return None;
        }
        *words = projected;
        Some(PriceRows { original_count: n, source_ids, evidence })
    }

    impl Reading {
        pub fn reconstruct(mut self) -> Result<Layout, Error> {
            let mut links = Cells::new();
            let mut text = self.unit.doc.et.clone();
            let origins = std::mem::replace(&mut self.unit.doc.origins, Cells::new());
            let result = port::with_limits(&self.limits, || {
                finish_guarded(|| {
                    use crate::emon::evidence::{hd_feat, hd_page, hd_tstart, wd_get};
                    let d = &mut self.unit.doc;
                    crate::emon::physical::rd_mask_pdf(&mut self.words, &mut d.wd, &mut d.gl, &mut d.mk);
                    finish_with_flow(self.unit, &self.opts, |doc, scratch| {
                        // Fused words and raw observations share the evidence text arena.
                        // Join on its offset, never on box intersection with the watermark.
                        let n = cells_len(&scratch.bh);
                        if n > 0 {
                            let mut excluded = Vec::with_capacity(n as usize);
                            for i in 0..n {
                                let w = cells_at(&scratch.bh, i);
                                excluded.push((wd_get(&mut doc.fw, w, hd_page()), wd_get(&mut doc.fw, w, hd_tstart())));
                            }
                            excluded.sort_unstable();
                            for i in 0..cells_len(&self.words) / 19 {
                                let key = (cells_at(&self.words, i * 19 + hd_page()), cells_at(&self.words, i * 19 + hd_tstart()));
                                if excluded.binary_search(&key).is_ok() {
                                    crate::port::cells_set(&mut self.words, i * 19 + hd_feat(), -7);
                                }
                            }
                        }
                    })
                })
            });
            let model = match result {
                Outcome::Built(b) => Model::from_built(b),
                Outcome::Failed(e) => return Err(e),
                _ => return Err(Error::Internal("missing reconstruction".into())),
            };
            crate::emon::physical::rd_layout(&mut self.words, &mut text, &mut links);
            Ok(Layout {
                model,
                words: self.words,
                origins,
                text,
                links,
                guess: self.guess,
                locale: self.opts.locale,
            })
        }
    }

    /// The ordinary Model plus alternative physical links. Reinterpretation needs no input bytes.
    pub struct Layout {
        pub model: Model,
        pub(super) words: Cells,
        pub(super) text: Cells,
        pub(super) origins: Cells,
        pub(super) links: Cells,
        pub(super) locale: Option<String>,
        pub(super) guess: Option<String>,
    }

    impl Layout {
        /// Page box and original PDF text-show references, when available.
        pub fn word_source_json(&mut self, id: i32) -> Option<String> {
            let mut out = String::new();
            (crate::emon::reading::rd_source(&mut out, &mut self.words, &mut self.origins, id) == 1).then_some(out)
        }

        pub fn word_text(&self, id: i32) -> Option<String> {
            reading::word_text(&self.words, &self.text, id)
        }
    }

    #[cfg(test)]
    #[test]
    fn row_projection_keeps_original_boxes_and_text_and_restores_abstentions() {
        let mut text = cells_of_str("54,0000054");
        let mut words = Cells::new();
        for (run, right, start, size) in [(0, 700, 0, 8), (1, 300, 8, 2)] {
            for v in [1, 100, 0, right, 200, 0, 0, 0, 0, 0, 0, start, size, 1, 920, 0, run, 0, run] {
                cells_push(&mut words, v);
            }
        }
        let rereads = [
            PriceReread { text: "104,000", bounds: [210, 100, 700, 200], confidence: 920, line: 2 },
            PriceReread { text: "54, 000", bounds: [100, 0, 700, 100], confidence: 880, line: 1 },
        ];
        assert!(project_prices(&mut words, &mut text, 4, 300, &rereads).is_none());
        assert_eq!((cells_len(&words), cells_len(&text)), (38, 10));
        let rows = project_prices(&mut words, &mut text, 4, 100, &rereads).unwrap();
        assert_eq!(rows.source_id(0), Some(3));
        assert_eq!(rows.source_id(1), Some(2));
        assert_eq!(rows.source_id(2), None);
        assert_eq!(reading::word_text(&words, &text, 0).unwrap(), "54,000");
        let json = rows.to_json();
        assert_eq!(crate::emon::reading::rd_source_run(&mut words, 0), 4);
        assert!(json.contains(r#""box":[100,0,700,200],"text":"54,00000""#));
        assert!(json.contains(r#""box":[100,0,300,200],"text":"54""#));
        assert!(json.contains(r#""box":[100,0,700,100],"text":"54, 000""#));
    }

    /// Geometry candidates using half-open reading word ranges.
    pub fn links(layout: &Layout) -> impl Iterator<Item = (i32, i32, i32, i32)> + '_ {
        (0..cells_len(&layout.links)).step_by(4).map(|i| {
            (
                cells_at(&layout.links, i),
                cells_at(&layout.links, i + 1),
                cells_at(&layout.links, i + 2),
                cells_at(&layout.links, i + 3),
            )
        })
    }
}

pub mod interpretation {
    #[cfg(all(test, feature = "__test_hooks", feature = "vision"))]
    include!("joint_document.rs");

    use super::processing::Layout;
    use super::*;

    /// An explicitly supplied pack. The SDK links no locale vocabulary by default.
    pub struct Dictionary {
        keys: Cells,
        index: Cells,
    }

    impl Dictionary {
        /// Combine independent UTF-8 shards into one exact and fuzzy index.
        /// All senses compete on context. Input order never breaks a semantic tie.
        pub fn from_shards<I, S>(shards: I) -> Result<Self, String>
        where
            I: IntoIterator<Item = S>,
            S: AsRef<str>,
        {
            let mut pack = String::new();
            let mut seen = std::collections::BTreeSet::new();
            for shard in shards {
                for line in shard.as_ref().lines() {
                    if line.is_empty() {
                        return Err("empty vocabulary record".into());
                    }
                    if seen.contains(line) {
                        continue;
                    }
                    if pack.len().saturating_add(line.len()) >= 4 * 1024 * 1024 {
                        return Err("pack exceeds 4 MiB".into());
                    }
                    seen.insert(line.to_owned());
                    pack.push_str(line);
                    pack.push('\n');
                }
            }
            Self::parse(&pack)
        }

        pub fn parse(pack: &str) -> Result<Self, String> {
            if pack.len() > 4 * 1024 * 1024 {
                return Err("pack exceeds 4 MiB".into());
            }
            let mut dict = Self {
                keys: Cells::new(),
                index: Cells::new(),
            };
            let n = crate::emon::lexicon::lx_build(
                &mut cells_of_str(pack),
                &mut dict.keys,
                &mut dict.index,
                &mut Cells::new(),
            );
            if n < 0 {
                return Err(format!("invalid vocabulary at line {}", -n));
            }
            Ok(dict)
        }
    }

    // Shared by the C and Wasm bindings. Import only observations, never
    // offsets into internal arenas. Validate every variable-length record.
    pub(crate) fn interpret_cells(tail: &[i32], pack: &str, hint: &str) -> Result<String, String> {
        if tail.len() > 262144 || pack.len() > 4194304 || hint.len() > 32 {
            return Err("oversized OCR input, dictionary or locale".into());
        }
        let mut input = Cells::new();
        for &v in tail {
            cells_push(&mut input, v);
        }
        let mut out = String::new();
        match crate::emon::recovery::rc_interpret(
            &mut out, &mut input, &mut cells_of_str(pack), &mut cells_of_str(hint),
            &mut Cells::new(), &mut Cells::new(), 0, 0, 0, &mut Cells::new(), &mut Cells::new(),
        ) {
            -2 => Err("invalid vocabulary".into()),
            -1 => Err("invalid word observation".into()),
            _ => Ok(out),
        }
    }

    /// Evidence supporting a row, in descending order of constraint strength.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Support {
        CashMinusChange,
        SubtotalWithAdjustments,
        MatchesCash,
        Settlement,
        MatchesQuantitySum,
        MatchesRowCount,
        MatchesPaymentTotal,
    }

    /// Label and value indices address the original reading. Ranges exclude the end.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Row {
        pub role: String,
        /// Identifier shared with alternatives, scoped to this interpretation.
        pub field_id: i32,
        /// Semantic key. Multiple fields can have the same key.
        pub field_key: String,
        /// A review hint, never clearance to disclose a value.
        pub sensitivity: String,
        pub label_words: std::ops::Range<i32>,
        pub value_words: std::ops::Range<i32>,
        /// Additional printed digits separated from value_words in reading order.
        pub continuation_word: Option<i32>,
        pub edits: i32,
        /// Relative ranking within a row. This is not a probability.
        pub score: i32,
        pub selected: bool,
        pub support: Option<Support>,
        /// Word supplying the complete amount when the labelled value is clipped.
        /// The original fragment remains in value_words and the alternatives.
        pub support_word: Option<i32>,
        /// Printed label and selected value, with the original ranges above.
        pub label: String,
        pub value: String,
        /// Canonical decimal for an amount or rate in percentage points. Printed text stays in value.
        pub decimal: Option<String>,
        /// Lowest OCR confidence among the value words, in the reading's units.
        pub ocr_confidence: i32,
        /// Score over the closest competitor. None when there was no competitor.
        pub score_margin: Option<i32>,
        /// At least one alternative disagrees about the role, value or local currency.
        pub conflict: bool,
        /// Other observations of this field, in source order, without further nesting.
        pub alternatives: Vec<Row>,
    }


    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Annotation { Text(String), Integer(i32) }
    pub type Annotations = std::collections::BTreeMap<String, Annotation>;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SemanticCell {
        pub column: String,
        pub value: String,
        pub words: std::ops::Range<i32>,
        /// Second source span when numeric columns interrupt a wrapped name.
        pub continuation: Option<std::ops::Range<i32>>,
        pub field_id: Option<i32>,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SemanticRow {
        pub annotations: Annotations,
        pub cells: Vec<SemanticCell>,
        pub children: Vec<SemanticRow>,
    }
    impl SemanticRow {
        pub fn cell(&self, key: &str) -> Option<&SemanticCell> {
            self.cells.iter().find(|c| c.column == key)
        }
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SemanticColumn { pub key: String, pub annotations: Annotations }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SemanticTable {
        pub annotations: Annotations,
        pub columns: Vec<SemanticColumn>,
        pub rows: Vec<SemanticRow>,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SemanticSection { pub page: i32, pub tables: Vec<SemanticTable> }

    pub struct Interpretation<'a> {
        pub model: &'a Model,
        pub annotations: String,
        rows: Cells,
        tape: Cells,
        groups: Cells,
        words: &'a Cells,
        text: &'a Cells,
        order: i32,
    }

    impl Interpretation<'_> {
        /// Materialize one section at a time from the same descriptors as the JSON writer.
        pub fn sections(&self) -> impl Iterator<Item = SemanticSection> + '_ {
            use Annotation::{Integer, Text};
            let get = |i| cells_at(&self.tape, i);
            let name = |id| {
                let mut s = String::new();
                crate::emon::semantic::si_role_emit_name(&mut s, id);
                s
            };
            let mut start = 0;
            std::iter::from_fn(move || {
                if start >= cells_len(&self.tape) { return None; }
                let page = get(start + 1);
                let mut table = SemanticTable {
                    annotations: Annotations::from([("role".into(), Text(name(get(start + 2))))]),
                    columns: vec![], rows: vec![],
                };
                let mut i = start + 4;
                while i < get(start + 3) {
                    let kind = ["text", "number", "amount"][get(i + 1) as usize];
                    let mut annotations = Annotations::from([("type".into(), Text(kind.into()))]);
                    let code = get(i + 2);
                    currency(&mut annotations, code);
                    if get(i + 3) != 0 { annotations.insert("defaultSign".into(), Integer(get(i + 3))); }
                    if get(i + 4) >= 0 { annotations.insert("headerWord".into(), Integer(get(i + 4))); }
                    table.columns.push(SemanticColumn { key: name(get(i)), annotations });
                    i += 5;
                }
                while i < get(start) {
                    let mut row = SemanticRow { annotations: Annotations::new(), cells: vec![], children: vec![] };
                    let mut j = i + 2;
                    while j < get(i) {
                        let column = name(get(j));
                        let words = get(j + 1)..get(j + 2);
                        let continuation = (get(j + 3) == -2).then(|| get(j + 4)..get(j + 5));
                        let mut value = words.clone().chain(continuation.clone().into_iter().flatten())
                            .filter_map(|id| reading::word_text(self.words, self.text, id))
                            .collect::<Vec<_>>().join(if column == "description" { " " } else { "" });
                        // A reconciled line price can end with a one-scalar tax marker.
                        if get(j + 3) == -3 { value.pop(); }
                        let field_id = (get(j + 3) >= 0).then_some(get(j + 3));
                        j += if continuation.is_some() { 6 } else { 4 };
                        row.cells.push(SemanticCell { column, value, words, continuation, field_id });
                    }
                    if get(i + 1) < 0 {
                        row.annotations.insert("inferredQuantity".into(), Integer(-get(i + 1)));
                        row.annotations.insert("quantityInference".into(), Text("line-total-divided-by-unit-price".into()));
                    }
                    if get(i + 1) == 1 {
                        row.annotations.insert("role".into(), Text("modifier".into()));
                        table.rows.last_mut().unwrap().children.push(row);
                    } else { table.rows.push(row); }
                    i = get(i);
                }
                start = get(start);
                Some(SemanticSection { page, tables: vec![table] })
            })
        }

        fn row(&self, i: i32) -> Row {
            let field = |offset| cells_at(&self.rows, i + offset);
            let decision = |offset| cells_at(&self.groups, (i / 11) * 5 + offset);
            let mut role = String::new();
            crate::emon::semantic::si_role_emit_name(&mut role, field(0));
            let mut sensitivity = String::new();
            crate::emon::semantic::si_sensitivity_name(&mut sensitivity, field(0));
            let printed = |range: std::ops::Range<i32>, separator: &str| {
                range.filter_map(|id| reading::word_text(self.words, self.text, id))
                    .collect::<Vec<_>>().join(separator)
            };
            let support_word = (field(9) == 10).then(|| field(2));
            let continuation_word = (field(9) == crate::emon::semantic::si_separated_request()).then(|| field(2));
            let source = support_word.map_or(field(6)..field(10), |word| word..word + 1);
            let mut value = printed(source, if (15..55).contains(&field(0)) { " " } else { "" });
            if let Some(word) = continuation_word {
                value.push_str(&printed(word..word + 1, ""));
            }
            let mut label = printed(field(4)..field(5), " ");
            // Fused labels and values share a source word. The offset counts
            // Unicode scalars, so a UTF-8 byte slice would be incorrect.
            if field(2) < -100 {
                let end = (-100 - field(2)) as usize;
                label = value.chars().skip(end + 1).collect();
                value = value.chars().take(end).collect();
            } else if field(2) < -2 {
                let offset = (-2 - field(2)) as usize;
                if field(5) == field(6) + 1 {
                    let suffix = value.chars().count().saturating_sub(offset);
                    label = label.chars().take(label.chars().count().saturating_sub(suffix)).collect();
                }
                value = value.chars().skip(offset).collect();
            }
            let mut decimal = String::new();
            let parsed = crate::emon::semantic::si_decimal(&mut decimal, field(0), field(8));
            Row {
                decimal: (parsed == 1).then_some(decimal),
                field_id: decision(0) / 11,
                field_key: role.clone(),
                sensitivity,
                role,
                label_words: field(4)..field(5),
                value_words: field(6)..field(10),
                continuation_word,
                support_word,
                label,
                value,
                edits: field(1),
                score: field(3),
                selected: decision(0) == i,
                support: match field(9) {
                    1 | 10 => Some(Support::CashMinusChange),
                    2 | 9 => Some(Support::SubtotalWithAdjustments),
                    k if k == crate::emon::semantic::si_separated_request() => Some(Support::SubtotalWithAdjustments),
                    3 => Some(Support::MatchesCash),
                    4 => Some(Support::Settlement),
                    5 => Some(Support::MatchesQuantitySum),
                    6 => Some(Support::MatchesRowCount),
                    7 => Some(Support::MatchesPaymentTotal),
                    _ => None,
                },
                ocr_confidence: decision(3),
                score_margin: (decision(2) >= 0).then_some(decision(2)),
                conflict: decision(4) != 0,
                alternatives: Vec::new(),
            }
        }

        /// One pick per group. Competing readings are attached to the pick.
        pub fn rows(&self) -> impl Iterator<Item = Row> + '_ {
            (0..cells_len(&self.rows)).step_by(11).filter_map(|i| {
                let group = (i / 11) * 5;
                if cells_at(&self.groups, group) != i {
                    return None;
                }
                let mut row = self.row(i);
                let mut next = cells_at(&self.groups, group + 1);
                while next >= 0 {
                    row.alternatives.push(self.row(next));
                    next = cells_at(&self.groups, (next / 11) * 5 + 1);
                }
                Some(row)
            })
        }

        /// Flat evidence in source order, including passed-over observations.
        pub fn candidates(&self) -> impl Iterator<Item = Row> + '_ {
            (0..cells_len(&self.rows)).step_by(11).map(|i| self.row(i))
        }

        pub fn to_json(&self) -> String {
            format!(
                "{{\"model\":{},\"interpretation\":{}}}",
                self.model.to_json(&JsonOptions::default()),
                self.annotations
            )
        }

        pub fn to_html(&self, options: &HtmlOptions) -> String {
            self.model.render_html(options, ho_temporal(self.order))
        }
    }

    /// A locator into the document. Parent indices refer to the ordered facet list.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Facet {
        pub key: String,
        pub node: i32,
        pub metadata: usize,
        pub parent: Option<usize>,
    }

    mod capture {
        use super::*;
        use crate::emon::continuity::{ct_lexical, ct_price_links, ct_reconcile};
        use std::collections::{BTreeMap, BTreeSet};

        pub(super) fn items(t: &SemanticTable) -> bool {
            matches!(t.annotations.get("role"),Some(Annotation::Text(s)) if s=="line_items")
        }

        pub(super) fn amount(s: &str, digits: u8) -> Option<i32> {
            let value = crate::emon::continuity::ct_amount(&mut cells_of_str(s), digits.into());
            (value >= 0).then_some(value)
        }

        pub(super) fn fraction(s: &str) -> i32 {
            crate::emon::continuity::ct_fraction(&mut cells_of_str(s))
        }

        fn ids(c: &SemanticCell) -> impl Iterator<Item = i32> {
            c.words
                .clone()
                .chain(c.continuation.clone().into_iter().flatten())
        }

        fn bounds(w: &Cells, c: Option<&SemanticCell>) -> [i32; 4] {
            let mut b = [i32::MAX, i32::MAX, 0, 0];
            for i in c.into_iter().flat_map(ids) {
                for j in 0..2 {
                    b[j] = b[j].min(cells_at(w, i * 19 + j as i32 + 1));
                    b[j + 2] = b[j + 2].max(cells_at(w, i * 19 + j as i32 + 3));
                }
            }
            if b[0] == i32::MAX {
                [0; 4]
            } else {
                b
            }
        }

        #[derive(Default)]
        struct Inputs {
            names: BTreeMap<String, i32>,
            spellings: Vec<String>,
            boxes: Cells,
        }
        impl Inputs {
            fn row(
                &mut self,
                out: &mut Cells,
                rect: [i32; 4],
                name: &str,
                price: i32,
                price_box: [i32; 4],
            ) {
                let lower = name.to_lowercase();
                let key: String = lower.chars().filter(|c| c.is_alphanumeric()).collect();
                let id = if key.is_empty() {
                    0
                } else {
                    *self.names.entry(key).or_insert_with(|| {
                        self.spellings.push(
                            lower
                                .split(|c: char| !c.is_alphanumeric())
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join(" "),
                        );
                        self.spellings.len() as i32
                    })
                };
                for v in rect.into_iter().chain([id, price]) {
                    cells_push(out, v);
                }
                for v in price_box {
                    cells_push(&mut self.boxes, v);
                }
            }
            fn terms(&self) -> Cells {
                let mut t = Cells::new();
                cells_push(&mut t, self.spellings.len() as i32 + 1);
                for _ in &self.spellings {
                    cells_push(&mut t, 0);
                }
                for (n, s) in self.spellings.iter().enumerate() {
                    let offset = cells_len(&t);
                    cells_set(&mut t, n as i32 + 1, offset);
                    cells_push(&mut t, s.chars().count() as i32);
                    for c in s.chars() {
                        cells_push(&mut t, c as i32);
                    }
                }
                t
            }
        }

        pub(super) enum Choice {
            Original,
            Joined,
            Selected(Selection),
        }
        #[derive(Default)]
        pub(super) struct Selection {
            pub offsets: BTreeMap<i32, usize>,
            pub replacements: BTreeMap<(usize, String), SemanticCell>,
            pub inserts: BTreeMap<usize, Vec<SemanticRow>>,
            pub sources: String,
        }

        pub(super) fn choose(
            result: &Interpretation,
            original: &mut Layout,
            dictionary: &mut Dictionary,
            maps: &[[i32; 4]],
            digits: u8,
        ) -> Choice {
            // Kin matches geometry in one coordinate system. Keep table boundaries
            // for local row numbering and reject a gap between distinct tables.
            let mut plan = Selection::default();
            let mut rows = vec![];
            for (id, t) in result.sections().flat_map(|s| s.tables).enumerate() {
                if !items(&t) {
                    continue;
                }
                if rows.len() + t.rows.len() > 256 {
                    return Choice::Joined;
                }
                plan.offsets.insert(id as i32, rows.len());
                rows.extend(t.rows);
            }
            let other = original.interpret(dictionary);
            let physical: Vec<_> = other
                .sections()
                .flat_map(|s| s.tables)
                .filter(items)
                .flat_map(|t| t.rows)
                .filter(|r| r.cell("description").is_some_and(|c| !c.words.is_empty()))
                .take(513)
                .collect();
            if physical.is_empty() || physical.len() > 512 {
                return Choice::Joined;
            }
            let mut input = Inputs::default();
            let (mut joined, mut photos, mut transforms) = (Cells::new(), Cells::new(), Cells::new());
            for v in maps.iter().flatten() {
                cells_push(&mut transforms, *v);
            }
            let w = other.words;
            let page = |c: &SemanticCell| cells_at(w, c.words.start * 19);
            let run = |c: &SemanticCell| cells_at(w, c.words.start * 19 + 16);
            for (list, words, out, is_source) in [
                (&rows, result.words, &mut joined, false),
                (&physical, w, &mut photos, true),
            ] {
                for r in list {
                    let d = r.cell("description");
                    let p = r.cell("line_total");
                    input.row(
                        out,
                        bounds(words, d),
                        d.map_or("", |c| &c.value),
                        p.and_then(|c| amount(&c.value, digits)).unwrap_or(-1),
                        bounds(words, p),
                    );
                    if is_source {
                        cells_push(out, page(d.unwrap()) - 1);
                    }
                }
            }
            // A retry can corroborate a primary reading but never supplies a selected span.
            let mut runs: BTreeMap<(i32, i32), Vec<i32>> = BTreeMap::new();
            for i in 0..cells_len(w) / 19 {
                runs.entry((cells_at(w, i * 19), cells_at(w, i * 19 + 16)))
                    .or_default()
                    .push(i);
            }
            for r in &physical {
                let d = r.cell("description").unwrap();
                let rect = bounds(w, Some(d));
                let price = r.cell("line_total");
                let pb = bounds(w, price);
                for (&(_, pass), words) in runs.range((page(d), i32::MIN)..=(page(d), i32::MAX)) {
                    if pass == run(d) {
                        continue;
                    }
                    let inside = |b: [i32; 4], sep: &str| {
                        words
                            .iter()
                            .copied()
                            .filter(|i| {
                                (0..2).all(|j| {
                                    let mid = cells_at(w, i * 19 + 1 + j) as i64
                                        + cells_at(w, i * 19 + 3 + j) as i64;
                                    mid >= 2 * b[j as usize] as i64
                                        && mid <= 2 * b[j as usize + 2] as i64
                                })
                            })
                            .filter_map(|i| reading::word_text(w, other.text, i))
                            .collect::<Vec<_>>()
                            .join(sep)
                    };
                    let name = inside(rect, " ");
                    if name.is_empty() {
                        continue;
                    }
                    if cells_len(&photos) >= 3584 {
                        return Choice::Joined;
                    }
                    let retry = price
                        .filter(|c| run(c) != pass)
                        .and_then(|_| amount(&inside(pb, ""), digits))
                        .unwrap_or(0);
                    input.row(&mut photos, rect, &name, -retry - 1, [0; 4]);
                    cells_push(&mut photos, page(d) - 1);
                }
            }
            let [subtotal, tax, gross] = Basket::summary(result, digits, &mut Cells::new());
            let (mut links, mut picks) = (Cells::new(), Cells::new());
            match ct_reconcile(
                &mut joined,
                &mut photos,
                &mut transforms,
                subtotal,
                tax,
                gross,
                &mut links,
                &mut picks,
            ) {
                2 => return Choice::Original,
                1 => {}
                _ => return Choice::Joined,
            }
            ct_lexical(
                &mut joined,
                &mut photos,
                &mut input.terms(),
                &mut links,
                &mut picks,
            );
            ct_price_links(
                &mut joined,
                &mut photos,
                &mut transforms,
                &mut input.boxes,
                &mut links,
                &mut picks,
            );
            let source = |i| {
                usize::try_from(cells_at(&picks, i))
                    .ok()
                    .and_then(|j| physical.get(j / 7))
            };
            for (i, r) in rows.iter().enumerate() {
                for (j, key) in ["description", "line_total"].iter().enumerate() {
                    if let (Some(c), Some(old)) = (
                        source((i * 2 + j) as i32).and_then(|r| r.cell(key)),
                        r.cell(key),
                    ) {
                        if c.value != old.value && old.field_id.is_none() {
                            plan.replacements.insert((i, key.to_string()), c.clone());
                        }
                    }
                }
            }
            for k in ((rows.len() * 2) as i32..cells_len(&picks)).step_by(2) {
                if let Some(r) = source(k + 1) {
                    let before = cells_at(&picks, k) as usize / 6;
                    if before >= rows.len() || plan.offsets.values().any(|&start| start == before) {
                        continue;
                    }
                    plan.inserts.entry(before).or_default().insert(0, r.clone());
                }
            }
            // A registration without corrections must serialize exactly like
            // ordinary resolution, including the order of metadata keys.
            if plan.replacements.is_empty() && plan.inserts.is_empty() {
                return Choice::Joined;
            }
            let used: BTreeSet<_> = plan
                .replacements
                .values()
                .chain(
                    plan.inserts
                        .values()
                        .flatten()
                        .flat_map(|r| std::iter::once(r).chain(&r.children))
                        .flat_map(|r| &r.cells),
                )
                .flat_map(ids)
                .collect();
            for id in used {
                if !plan.sources.is_empty() {
                    plan.sources.push(',');
                }
                crate::emon::reading::rd_source(
                    &mut plan.sources,
                    &mut original.words,
                    &mut original.origins,
                    id,
                );
            }
            Choice::Selected(plan)
        }
    }

    pub struct Index {
        capture_sources: String,
        pub facets: Vec<Facet>,
        context: String,
        sources: String,
        pub price_rows: Option<processing::PriceRows>,
    }

    impl Index {
        pub fn find<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Facet> {
            self.facets.iter().filter(move |f| f.key == key)
        }

        pub fn to_json(&self) -> String {
            let mut out = String::new();
            self.write_json(&mut out);
            out
        }

        fn write_json(&self, out: &mut String) {
            use std::fmt::Write;
            write!(out, r#"{{"context":{},"sources":[{}],"facets":["#, self.context, self.sources).unwrap();
            for (i, f) in self.facets.iter().enumerate() {
                if i > 0 { out.push(','); }
                out.push_str(r#"{"key":"#);
                let mut key = cells_of_str(&f.key);
                let len = cells_len(&key);
                js_str(out, &mut key, 0, len);
                write!(out, r#","node":{},"metadata":{}"#, f.node, f.metadata).unwrap();
                if let Some(parent) = f.parent { write!(out, r#","parent":{parent}"#).unwrap(); }
                out.push('}');
            }
            out.push(']');
            if !self.capture_sources.is_empty() {
                write!(out, r#","captureSources":[{}]"#, self.capture_sources).unwrap();
            }
            if let Some(rows) = &self.price_rows {
                out.push_str(r#","priceRows":"#);
                out.push_str(&rows.evidence);
            }
            out.push('}');
        }
    }

    /// The same structural model used by reconstruction and rendering.
    pub type Document = Model;

    pub struct Resolution {
        pub document: Document,
        pub index: Index,
        order: i32,
    }

    impl Resolution {
        pub fn to_json(&self) -> String {
            // Append both parts to one buffer, including for transfer out of Wasm.
            let mut out = String::from(r#"{"document":"#);
            self.document.write_json(&mut out, &JsonOptions::default());
            out.push_str(r#","index":"#);
            self.index.write_json(&mut out);
            out.push('}');
            out
        }

        pub fn to_html(&self, options: &HtmlOptions) -> String {
            self.document.render_html(options, ho_temporal(self.order))
        }
    }

    fn currency(meta: &mut Annotations, code: i32) {
        if code <= 0 { return; }
        let source = ["", "local", "document", "locale", "locale-guess"][(code >> 21) as usize];
        meta.insert("currencySource".into(), Annotation::Text(source.into()));
        let iso = [14, 7, 0].iter().map(|n| ((code >> n) & 127) as u8 as char).collect();
        meta.insert("currency".into(), Annotation::Text(iso));
    }

    fn record(kind: &str, key: &str) -> Annotations {
        Annotations::from([
            ("kind".into(), Annotation::Text(kind.into())),
            ("key".into(), Annotation::Text(key.into())),
        ])
    }

    fn put_string(arena: &mut Cells, s: &str) {
        cells_push(arena, s.chars().count() as i32);
        for ch in s.chars() { cells_push(arena, ch as i32); }
    }

    pub(super) fn put_metadata(a: &mut Arenas, node: i32, meta: &Annotations) {
        let start = cells_len(&a.text);
        for (key, value) in meta {
            put_string(&mut a.text, key);
            match value {
                Annotation::Text(s) => put_string(&mut a.text, s),
                Annotation::Integer(v) => {
                    cells_push(&mut a.text, -1);
                    cells_push(&mut a.text, *v);
                }
            }
        }
        let len = cells_len(&a.text) - start;
        node_add_attr_text(&mut a.nodes, &mut a.attrs, node, fk_metadata(), start, len);
    }

    pub(super) fn metadata(a: &mut Arenas, n: i32) -> Vec<Annotations> {
        let mut out = vec![];
        let mut attr = node_attr(&mut a.nodes, &mut a.attrs, n, fk_metadata());
        while attr >= 0 {
            let mut at = attr_value(&mut a.attrs, attr);
            let end = at + attr_len(&mut a.attrs, attr);
            let mut meta = Annotations::new();
            while at < end {
                let len = cells_at(&a.text, at);
                let key = string_of_cells(&a.text, at + 1, len);
                at += 1 + len;
                let len = cells_at(&a.text, at);
                let value = if len == -1 {
                    at += 2;
                    Annotation::Integer(cells_at(&a.text, at - 1))
                } else {
                    at += 1 + len;
                    Annotation::Text(string_of_cells(&a.text, at - len, len))
                };
                meta.insert(key, value);
            }
            out.push(meta);
            attr = attr_find_next(&mut a.attrs, attr, fk_metadata());
        }
        out
    }

    // Build links after structural refinement, when node IDs are stable.
    struct Binding<'a> {
        signals: &'a mut Cells,
        refs: &'a mut Cells,
        used: Vec<bool>,
        counts: Cells,
        ledger_fields: Cells,
        facets: Vec<(i32, i32, Facet)>,
        // D1276: yyyymmdd the statement's month-and-day rows take their year from, or 0.
        anchor: i32,
        // D1278: the document's date order (1 day first, 2 month first), 0 when unknown.
        order: i32,
    }

    impl Binding<'_> {
        fn owner(&mut self, words: std::ops::Range<i32>) -> i32 {
            let mut node = None;
            for w in words {
                self.used[w as usize] = true;
                let id = cells_at(self.refs, w);
                node = Some(if node.is_none_or(|n| n == id) { id } else { -1 });
            }
            node.unwrap_or(-1)
        }

        fn attach(&mut self, a: &mut Arenas, n: i32, mut meta: Annotations, facet: Option<(i32, i32, String)>) {
            if n < 0 { meta.insert("binding".into(), Annotation::Text("unbound".into())); }
            let node = n.max(0);
            let count = cells_at(&self.counts, node);
            if let Some((word, field, key)) = facet {
                self.facets.push((word, field, Facet { key, node, metadata: count as usize, parent: None }));
            }
            put_metadata(a, node, &meta);
            cells_set(&mut self.counts, node, count + 1);
        }

        // D1274: a card statement's table has yearless dates and one amount column, and no balance to verify.
        fn card_column(card: &Cells, pos: i32, signed: bool) -> Annotations {
            use Annotation::{Integer, Text};
            let key = if pos == cells_at(card, 0) { "date" } else if pos == cells_at(card, 1) { "post_date" }
                else if pos == cells_at(card, 2) { "description" } else if pos == cells_at(card, 3) { "amount" }
                else { return record("column", "column"); };
            let mut meta = record("column", key);
            meta.insert("type".into(), Text((match key { "date" | "post_date" => "date", "amount" => "amount", _ => "text" }).into()));
            if key == "amount" && signed {
                meta.insert("defaultSign".into(), Integer(-1));
                meta.insert("check".into(), Text("card_convention".into()));
            }
            meta
        }

        // Unsigned amounts are spent and a payment is marked: the card convention. Both must be seen, over all the
        // document's card tables (a continued page may hold no payment). Answers (plain, minus) for one table.
        fn card_signed(a: &mut Arenas, table: i32, card: &Cells, width: i32) -> (i32, i32) {
            use crate::emon::semantic::{si_grid_missing, si_grid_money, si_grid_mmdd, si_grid_row};
            let (date, amount) = (cells_at(card, 0), cells_at(card, 3));
            let (mut plain, mut minus) = (0, 0);
            let mut open = false;
            let mut group = node_first_child(&mut a.nodes, table);
            while group >= 0 {
                if node_kind(&mut a.nodes, group) == nk_rowgroup() && node_sub(&mut a.nodes, group) == rl_body() {
                    let mut row = node_first_child(&mut a.nodes, group);
                    while row >= 0 {
                        if si_grid_row(&mut a.nodes, &mut a.attrs, row, width) == 1 {
                            let (mut d, mut p, mut m, mut pos) = (-1, -1, -1, 0);
                            let mut cell = node_first_child(&mut a.nodes, row);
                            while cell >= 0 {
                                if pos == date { d = cell; } if pos == cells_at(card, 1) { p = cell; } if pos == amount { m = cell; }
                                pos += 1; cell = node_next(&mut a.nodes, cell);
                            }
                            // D1284: a payment is dated by its post date alone.
                            let dated = (d >= 0 && si_grid_mmdd(&mut a.nodes, &mut a.text, d) > 0)
                                || (p >= 0 && si_grid_mmdd(&mut a.nodes, &mut a.text, p) > 0);
                            // D1280: or the line under a dated row, which prints a split record's amount.
                            let under = !dated && open;
                            if m >= 0 && (dated || under) {
                                let v = si_grid_money(&mut a.nodes, &mut a.text, m);
                                if v != si_grid_missing() { if v < 0 { minus += 1; } else { plain += 1; } }
                                open = dated && v == si_grid_missing();
                            } else { open = dated; }
                        }
                        row = node_next(&mut a.nodes, row);
                    }
                }
                group = node_next(&mut a.nodes, group);
            }
            (plain, minus)
        }

        fn card_values(&mut self, a: &mut Arenas, group: i32, id: i32, width: i32, card: &Cells, offset: &mut i32) {
            use crate::emon::semantic::{si_grid_missing, si_grid_money, si_grid_mmdd, si_grid_row};
            use Annotation::{Integer, Text};
            let decimal = |v: i64| format!("{}{}.{:02}", if v < 0 { "-" } else { "" }, v.abs()/100, v.abs()%100);
            let mut row = node_first_child(&mut a.nodes, group);
            while row >= 0 {
                if si_grid_row(&mut a.nodes, &mut a.attrs, row, width) == 1 {
                    let mut cells = Vec::new();
                    let mut cell = node_first_child(&mut a.nodes, row);
                    while cell >= 0 { cells.push(cell); cell = node_next(&mut a.nodes, cell); }
                    let date = cells[cells_at(card, 0) as usize];
                    let mut amount = cells[cells_at(card, 3) as usize];
                    let mut v = si_grid_money(&mut a.nodes, &mut a.text, amount);
                    // D1280: a record split over two rows prints its amount on the second, which has no date.
                    let below = node_next(&mut a.nodes, row);
                    if v == si_grid_missing() && below >= 0 && si_grid_row(&mut a.nodes, &mut a.attrs, below, width) == 1 {
                        let under_date = crate::emon::semantic::si_grid_cell(&mut a.nodes, below, cells_at(card, 0));
                        let under = crate::emon::semantic::si_grid_cell(&mut a.nodes, below, cells_at(card, 3));
                        if under >= 0 && (under_date < 0 || node_text_len(&mut a.nodes, under_date) == 0) {
                            let w = si_grid_money(&mut a.nodes, &mut a.text, under);
                            if w != si_grid_missing() { amount = under; v = w; }
                        }
                    }
                    // D1284: a record without its sale date (a payment) is dated by its post date.
                    let mut date = date;
                    if si_grid_mmdd(&mut a.nodes, &mut a.text, date) == 0 && cells_at(card, 1) >= 0 {
                        date = cells[cells_at(card, 1) as usize];
                    }
                    if si_grid_mmdd(&mut a.nodes, &mut a.text, date) > 0 && v != si_grid_missing() {
                        for (key, slot) in [("date", 0), ("post_date", 1), ("description", 2), ("amount", 3)] {
                            let pos = cells_at(card, slot);
                            if pos < 0 { continue; }
                            let c = if key == "amount" { amount } else if key == "date" { date } else { cells[pos as usize] };
                            let Some((span_start, len)) = Self::cell_span(a, c) else { continue; };
                            let mut meta = record("cell", key);
                            meta.insert("tableId".into(), Integer(id));
                            meta.insert("row".into(), Integer(*offset));
                            let mut foreign = Cells::new();
                            if key == "amount" {
                                meta.insert("amount".into(), Text(decimal(v)));
                            } else if key == "description" && crate::emon::semantic::si_card_foreign(
                                &mut a.text, span_start, span_start + len, &mut foreign,
                            ) == 1 {
                                // D1279: the foreign charge printed under the description is its own cells.
                                let start = span_start;
                                let at = |i: usize| cells_at(&foreign, i as i32);
                                meta.insert("value".into(), Text(string_of_cells(&a.text, start, at(0) - start)));
                                let digits: String = string_of_cells(&a.text, at(1), at(2) - at(1))
                                    .chars().filter(|ch| ch.is_ascii_digit() || *ch == '.').collect();
                                let mut parts = vec![("original_amount", "amount", digits),
                                    ("original_currency", "value", string_of_cells(&a.text, at(3), 3))];
                                if at(4) >= 0 {
                                    parts.push(("exchange_rate", "value", string_of_cells(&a.text, at(4), at(5) - at(4))));
                                }
                                for (name, field, text) in parts {
                                    let mut extra = record("cell", name);
                                    extra.insert("tableId".into(), Integer(id));
                                    extra.insert("row".into(), Integer(*offset));
                                    extra.insert(field.into(), Text(text));
                                    self.attach(a, c, extra, None);
                                }
                            } else {
                                let start = span_start;
                                let mut value = string_of_cells(&a.text, start, len);
                                // D1280: a state or country code in its own column after the description (`MX`, `TX`).
                                if key == "description" && pos + 1 < cells_at(card, 3) && ((pos + 1) as usize) < cells.len() {
                                    let s2 = cells[(pos + 1) as usize];
                                    let code = string_of_cells(&a.text, node_text_start(&mut a.nodes, s2), node_text_len(&mut a.nodes, s2));
                                    if (2..=3).contains(&code.len()) && code.chars().all(|ch| ch.is_ascii_uppercase()) {
                                        value.push(' ');
                                        value.push_str(&code);
                                    }
                                }
                                meta.insert("value".into(), Text(value));
                                if key != "description" {
                                    let md = si_grid_mmdd(&mut a.nodes, &mut a.text, c);
                                    if md > 0 { meta.insert("monthDay".into(), Text(format!("{:02}-{:02}", md / 100, md % 100))); }
                                    let iso = crate::emon::semantic::si_card_iso(self.anchor, md);
                                    if iso > 0 {
                                        meta.insert("iso".into(), Text(format!("{}-{:02}-{:02}", iso / 10000, iso / 100 % 100, iso % 100)));
                                    }
                                }
                            }
                            self.attach(a, c, meta, None);
                        }
                        *offset += 1;
                    }
                }
                row = node_next(&mut a.nodes, row);
            }
        }

        // D1282: a table's header text (its head group's rows, cells joined by a space), when it has one.
        fn head_text(a: &mut Arenas, table: i32) -> Option<String> {
            let mut group = node_first_child(&mut a.nodes, table);
            while group >= 0 {
                if node_kind(&mut a.nodes, group) == nk_rowgroup() && node_sub(&mut a.nodes, group) == rl_head() {
                    let mut out = String::new();
                    let mut stack = vec![group];
                    let mut spans = Vec::new();
                    while let Some(n) = stack.pop() {
                        let l = node_text_len(&mut a.nodes, n);
                        if l > 0 { spans.push(node_text_start(&mut a.nodes, n)); spans.push(l); }
                        let mut k = node_first_child(&mut a.nodes, n);
                        let mut kids = Vec::new();
                        while k >= 0 { kids.push(k); k = node_next(&mut a.nodes, k); }
                        stack.extend(kids.into_iter().rev());
                    }
                    for pair in spans.chunks(2) {
                        if !out.is_empty() { out.push(' '); }
                        out.push_str(&string_of_cells(&a.text, pair[0], pair[1]));
                    }
                    let out = out.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
                    return if out.len() >= 8 { Some(out) } else { None };
                }
                group = node_next(&mut a.nodes, group);
            }
            None
        }

        // D1280: a cell's text span, its own or its inline children's (a web address becomes a link node:
        // `TEMU.COM WWW.TEMU.COM` is text, a link and text). None when the cell holds no text.
        fn cell_span(a: &mut Arenas, c: i32) -> Option<(i32, i32)> {
            let len = node_text_len(&mut a.nodes, c);
            if len > 0 { return Some((node_text_start(&mut a.nodes, c), len)); }
            let (mut lo, mut hi) = (i32::MAX, i32::MIN);
            let mut stack = vec![c];
            while let Some(n) = stack.pop() {
                let l = node_text_len(&mut a.nodes, n);
                if l > 0 {
                    let st = node_text_start(&mut a.nodes, n);
                    lo = lo.min(st); hi = hi.max(st + l);
                }
                let mut k = node_first_child(&mut a.nodes, n);
                while k >= 0 { stack.push(k); k = node_next(&mut a.nodes, k); }
            }
            if lo < hi { Some((lo, hi - lo)) } else { None }
        }

        // D1278: a ledger's date and description columns, where the ledger's own reading left a plain column.
        fn ledger_column(column: Annotations, roles: &Cells, pos: i32) -> Annotations {
            use Annotation::Text;
            let plain = matches!(column.get("key"), Some(Text(k)) if k == "column");
            if !plain || cells_len(roles) < 2 { return column; }
            let (key, kind) = if pos == cells_at(roles, 0) { ("date", "date") }
                else if pos == cells_at(roles, 1) { ("description", "text") } else { return column; };
            let mut meta = record("column", key);
            meta.insert("type".into(), Text(kind.into()));
            meta
        }

        // D1278: date and description cells on the ledger's rows, numbered as `ledger_values` numbers them.
        fn ledger_roles(&mut self, a: &mut Arenas, group: i32, id: i32, width: i32, roles: &Cells, mut offset: i32) {
            use Annotation::{Integer, Text};
            if cells_len(roles) < 2 || (cells_at(roles, 0) < 0 && cells_at(roles, 1) < 0) { return; }
            // D1289: a ledger may set a record over several lines, its date and amounts centred on them (a savings
            // statement's `Preauthorized Deposit from ACME BANK checking account` over `XXXXXXXX1234 Reversal`, over `Effective:
            // 11/10/2031`). A line without a date or an amount belongs to the record nearer it: the gap inside a record
            // is smaller than the one between records. Its description is its lines in order.
            struct Line { row: i32, dated: bool, priced: bool, text: String, page: i32, y: i32 }
            let mut lines: Vec<Line> = Vec::new();
            let mut row = node_first_child(&mut a.nodes, group);
            while row >= 0 {
                let next = crate::emon::semantic::si_grid_next(&mut a.nodes, row);
                // Every row, a spanning cell too: the line above the dated one may span the empty columns.
                let (mut dated, mut priced, mut text) = (false, false, String::new());
                let (mut page, mut y) = (-1, 0);
                let mut cell = node_first_child(&mut a.nodes, row);
                let mut pos = 0;
                while cell >= 0 {
                    if page < 0 && node_text_len(&mut a.nodes, cell) > 0 && node_region_count(&mut a.nodes, cell) > 0 {
                        let r = node_region_head(&mut a.nodes, cell);
                        page = region_page(&mut a.regions, r);
                        y = (region_y0(&mut a.regions, r) + region_y1(&mut a.regions, r)) / 2;
                    }
                    if pos == cells_at(roles, 0) {
                        dated = crate::emon::semantic::si_grid_dated(&mut a.nodes, &mut a.text, cell) == 1;
                    } else if pos == cells_at(roles, 1) {
                        if let Some((start, len)) = Self::cell_span(a, cell) { text = string_of_cells(&a.text, start, len); }
                    } else if node_text_len(&mut a.nodes, cell) > 0
                        && crate::emon::semantic::si_grid_money(&mut a.nodes, &mut a.text, cell) != crate::emon::semantic::si_grid_missing() {
                        priced = true;
                    }
                    pos += node_attr_int_or(&mut a.nodes, &mut a.attrs, cell, fk_colspan(), 1);
                    cell = node_next(&mut a.nodes, cell);
                }
                lines.push(Line { row, dated, priced, text: text.trim().to_string(), page, y });
                row = next;
            }
            let n = lines.len();
            let is_record = |l: &Line| l.dated && l.priced;
            let loose = |l: &Line| !l.dated && !l.priced && !l.text.is_empty() && l.page >= 0;
            let gap = |i: usize, j: usize| if lines[i].page == lines[j].page && lines[i].page >= 0 { (lines[i].y - lines[j].y).abs() } else { i32::MAX };
            let mut owner: Vec<Option<usize>> = (0..n).map(|i| if is_record(&lines[i]) { Some(i) } else { None }).collect();
            // A loose line leans to its nearer neighbour; a run of them follows to the record each side ends at.
            let mut lean: Vec<i32> = vec![0; n];
            for i in 0..n {
                if !loose(&lines[i]) { continue; }
                let up = if i > 0 && (loose(&lines[i - 1]) || is_record(&lines[i - 1])) { gap(i, i - 1) } else { i32::MAX };
                let down = if i + 1 < n && (loose(&lines[i + 1]) || is_record(&lines[i + 1])) { gap(i, i + 1) } else { i32::MAX };
                if up == i32::MAX && down == i32::MAX { continue; }
                lean[i] = if down < up { 1 } else { -1 };
            }
            for i in 0..n {
                if lean[i] == 0 { continue; }
                let mut j = i as i64;
                let mut steps = 0;
                while steps < 8 {
                    j += lean[j as usize] as i64;
                    if j < 0 || j as usize >= n { break; }
                    if is_record(&lines[j as usize]) { owner[i] = Some(j as usize); break; }
                    if lean[j as usize] == 0 { break; }
                    steps += 1;
                }
            }
            let mut joined: std::collections::HashMap<i32, String> = std::collections::HashMap::new();
            let mut taken = std::collections::HashSet::new();
            for r in 0..n {
                if !is_record(&lines[r]) { continue; }
                let members: Vec<usize> = (0..n).filter(|&i| owner[i] == Some(r)).collect();
                if members.len() < 2 { continue; }
                let parts: Vec<String> = members.iter().map(|&i| lines[i].text.clone()).filter(|t| !t.is_empty()).collect();
                for &i in &members { if i != r { taken.insert(lines[i].row); } }
                joined.insert(lines[r].row, parts.join(" "));
            }
            let mut row = node_first_child(&mut a.nodes, group);
            while row >= 0 {
                let next = crate::emon::semantic::si_grid_next(&mut a.nodes, row);
                if crate::emon::semantic::si_grid_row(&mut a.nodes, &mut a.attrs, row, width) == 1 {
                    let mut cell = node_first_child(&mut a.nodes, row);
                    let mut pos = 0;
                    while cell >= 0 {
                        let key = if pos == cells_at(roles, 0) { "date" } else if pos == cells_at(roles, 1) { "description" } else { "" };
                        let whole = if key == "description" { joined.get(&row).cloned() } else { None };
                        if key == "description" && (taken.contains(&row) || (whole.is_some() && node_text_len(&mut a.nodes, cell) == 0)) {
                            if let Some(value) = whole.clone() {
                                let mut meta = record("cell", key);
                                meta.insert("tableId".into(), Integer(id));
                                meta.insert("row".into(), Integer(offset));
                                meta.insert("value".into(), Text(value));
                                self.attach(a, cell, meta, None);
                            }
                            pos += node_attr_int_or(&mut a.nodes, &mut a.attrs, cell, fk_colspan(), 1);
                            cell = node_next(&mut a.nodes, cell);
                            continue;
                        }
                        let span = if key.is_empty() { None } else { Self::cell_span(a, cell) };
                        if let Some((start, len)) = span {
                            let mut meta = record("cell", key);
                            meta.insert("tableId".into(), Integer(id));
                            meta.insert("row".into(), Integer(offset));
                            meta.insert("value".into(), Text(whole.unwrap_or_else(|| string_of_cells(&a.text, start, len))));
                            if key == "date" {
                                let md = crate::emon::semantic::si_grid_mmdd(&mut a.nodes, &mut a.text, cell);
                                if md > 0 { meta.insert("monthDay".into(), Text(format!("{:02}-{:02}", md / 100, md % 100))); }
                                let iso = crate::emon::semantic::si_grid_date(&mut a.nodes, &mut a.text, cell, self.order, self.anchor);
                                if iso > 0 {
                                    meta.insert("iso".into(), Text(format!("{}-{:02}-{:02}", iso / 10000, iso / 100 % 100, iso % 100)));
                                }
                            }
                            let keep = if key == "date" {
                                crate::emon::semantic::si_grid_dated(&mut a.nodes, &mut a.text, cell) == 1
                            } else {
                                string_of_cells(&a.text, start, len).chars().filter(|ch| ch.is_alphabetic()).take(3).count() >= 3
                            };
                            if keep {
                                self.attach(a, cell, meta, None);
                            }
                        }
                        pos += node_attr_int_or(&mut a.nodes, &mut a.attrs, cell, fk_colspan(), 1);
                        cell = node_next(&mut a.nodes, cell);
                    }
                }
                row = next;
                offset += 1;
            }
        }

        fn grid_column(a: &mut Arenas, schema: &Cells, pos: i32) -> Annotations {
            use Annotation::{Integer, Text};
            if cells_len(schema) == 0 { return record("column", "column"); }
            if cells_len(schema) == 7 && pos == cells_at(schema, 4) {
                let mut meta = record("column", "direction");
                for (key, index) in [("positiveToken", 5), ("negativeToken", 6)] {
                    let node = cells_at(schema, index);
                    let start = node_text_start(&mut a.nodes, node);
                    let len = node_text_len(&mut a.nodes, node);
                    meta.insert(key.into(), Text(string_of_cells(&a.text, start, len)));
                }
                return meta;
            }
            let (up, down) = (cells_at(schema, 1), cells_at(schema, 2));
            let key = if pos == cells_at(schema, 0) {
                "balance"
            } else if pos != up && pos != down {
                return record("column", "column");
            } else if up == down || up < 0 || down < 0 {
                "amount"
            } else if pos == up { "credit" } else { "debit" };
            let mut meta = record("column", key);
            meta.insert("type".into(), Text("amount".into()));
            if key == "credit" || key == "debit" {
                meta.insert("defaultSign".into(), Integer(if key == "credit" { 1 } else { -1 }));
            }
            meta
        }

        // Numeric metadata is derived only from a recognized physical grid.
        // Never replace the text used for rendering or the original cell geometry.
        fn ledger_values(&mut self, a: &mut Arenas, group: i32, id: i32, width: i32, schema: &Cells, offset: &mut i32) {
            use crate::emon::semantic::{si_grid_missing, si_grid_money, si_grid_reverse};
            use Annotation::{Integer, Text};
            let (balance, up, down) = (cells_at(schema, 0), cells_at(schema, 1), cells_at(schema, 2));
            let split = up >= 0 && down >= 0 && up != down;
            let decimal = |v: i64| format!("{}{}.{:02}", if v < 0 { "-" } else { "" }, v.abs()/100, v.abs()%100);
            let mut prev = -1;
            let mut previous_balance = None;
            let mut row = node_first_child(&mut a.nodes, group);
            while row >= 0 {
                let next = crate::emon::semantic::si_grid_next(&mut a.nodes, row);
                let mut current = -1;
                let mut marker = -1;
                let mut blank_columns = 0;
                let mut movement = -1;
                let mut following = -1;
                let mut next_balance = -1;
                for r in [row, next] {
                    if r < 0 || crate::emon::semantic::si_grid_row(&mut a.nodes, &mut a.attrs, r, width) == 0 { continue; }
                    let mut cell = node_first_child(&mut a.nodes, r);
                    let mut pos = 0;
                    while cell >= 0 {
                        if r == row {
                            let slot = cell * 4 + 2;
                            if slot < cells_len(self.signals) {
                                let word = cells_at(self.signals, slot);
                                if word != -1 { marker = if marker == -1 { word } else { -2 }; }
                            }
                            if (pos == up || pos == down) && node_text_len(&mut a.nodes, cell) == 0 {
                                blank_columns += 1;
                            }
                        }
                        if pos == balance || pos == up || pos == down {
                            let v = si_grid_money(&mut a.nodes, &mut a.text, cell);
                            if v != si_grid_missing() {
                                if pos == balance {
                                    if r == row { current = cell; } else { next_balance = cell; }
                                } else if r == row {
                                    movement = if movement == -1 { cell } else { -2 };
                                    let key = if !split { "amount" } else if pos == up { "credit" } else { "debit" };
                                    let mut meta = record("cell", key);
                                    meta.insert("tableId".into(), Integer(id));
                                    meta.insert("row".into(), Integer(*offset));
                                    meta.insert("amount".into(), Text(decimal(v)));
                                    self.attach(a, cell, meta, None);
                                } else {
                                    following = if following == -1 { cell } else { -2 };
                                }
                            }
                        }
                        pos += node_attr_int_or(&mut a.nodes, &mut a.attrs, cell, fk_colspan(), 1);
                        cell = node_next(&mut a.nodes, cell);
                    }
                }
                if current >= 0 {
                    let v = si_grid_money(&mut a.nodes, &mut a.text, current);
                    let reason = si_grid_reverse(&mut a.nodes, &mut a.text, self.signals, current, prev,
                        movement, next_balance, following);
                    let picked = if reason != 0 { -v } else { v };
                    if marker >= 0 && movement == -1 && blank_columns == (if split { 2 } else { 1 }) {
                        let mut status = record("transaction_status", "failed");
                        status.insert("tableId".into(), Integer(id));
                        status.insert("row".into(), Integer(*offset));
                        status.insert("valueWord".into(), Integer(marker));
                        status.insert("valueEnd".into(), Integer(marker + 1));
                        self.used[marker as usize] = true;
                        if previous_balance == Some(picked) {
                            status.insert("netChange".into(), Text("0.00".into()));
                            status.insert("check".into(), Text("unchanged_balance".into()));
                        }
                        self.attach(a, row, status, None);
                    }
                    previous_balance = Some(picked);
                    let mut meta = record("cell", "balance");
                    meta.insert("tableId".into(), Integer(id));
                    meta.insert("row".into(), Integer(*offset));
                    meta.insert("amount".into(), Text(decimal(picked)));
                    if reason != 0 {
                        meta.insert("alternativeAmount".into(), Text(decimal(v)));
                        let check = if reason == 2 { "off_baseline_dash" } else { "running_balance" };
                        meta.insert("check".into(), Text(check.into()));
                        if reason == 2 {
                            let word = cells_at(self.signals, current * 4);
                            let dash = cells_at(self.signals, current * 4 + 1);
                            meta.insert("valueWord".into(), Integer(word));
                            meta.insert("valueEnd".into(), Integer(word + 1));
                            meta.insert("dashWord".into(), Integer(dash));
                            self.used[word as usize] = true;
                            self.used[dash as usize] = true;
                        }
                    }
                    self.attach(a, current, meta, None);
                } else { previous_balance = None; }
                prev = current;
                row = next;
                *offset += 1;
            }
        }

        // D1287: a bank statement heads each account's ledger with its name and number (`Primary - 47502913866`). The
        // heading opens that account; the ledgers under it are its transactions.
        fn heading_accounts(&mut self, a: &mut Arenas) {
            use Annotation::Text;
            let mut first = std::collections::BTreeMap::new();
            for word in 0..cells_len(self.refs) {
                let n = cells_at(self.refs, word);
                if n < 0 || node_kind(&mut a.nodes, n) != nk_heading() || cells_at(&self.counts, n) != 0 { continue; }
                first.entry(n).or_insert(word);
            }
            for (n, word) in first {
                let Some((start, len)) = Self::cell_span(a, n) else { continue; };
                let text = string_of_cells(&a.text, start, len);
                let Some((name, number)) = text.trim().rsplit_once(" - ") else { continue; };
                let (name, number) = (name.trim(), number.trim());
                if number.len() < 8 || number.len() > 17 || !number.chars().all(|c| c.is_ascii_digit()) { continue; }
                if name.is_empty() || name.chars().filter(|c| c.is_alphabetic()).count() < 2 { continue; }
                let mut meta = record("field", "account_number");
                meta.insert("value".into(), Text(number.into()));
                meta.insert("name".into(), Text(name.into()));
                meta.insert("sensitivity".into(), Text("sensitive".into()));
                meta.insert("check".into(), Text("heading".into()));
                self.attach(a, n, meta, Some((word, -1, "account_number".into())));
            }
        }

        // Retain physical tables even when no specialist recognized their purpose.
        // Use the first bound word for ordering and reuse the actual header cells.
        fn structural_tables(&mut self, a: &mut Arenas, mut id: i32, scope: i32) {
            use Annotation::Integer;
            let mut tables = std::collections::BTreeMap::new();
            for n in 0..node_count(&mut a.nodes) {
                if node_kind(&mut a.nodes, n) == nk_table() && cells_at(&self.counts, n) == 0 {
                    tables.insert(n, i32::MAX);
                }
            }
            if tables.is_empty() { return; }
            for word in 0..cells_len(self.refs) {
                let cell = cells_at(self.refs, word);
                if cell < 0 || node_kind(&mut a.nodes, cell) != nk_cell() { continue; }
                let row = node_parent(&mut a.nodes, cell);
                let group = node_parent(&mut a.nodes, row);
                let table = node_parent(&mut a.nodes, group);
                if let Some(first) = tables.get_mut(&table) {
                    *first = (*first).min(word);
                }
            }
            let mut schema = Cells::new();
            let (mut plain, mut minus) = (0, 0);
            let mut cards = 0;
            for &table in tables.keys() {
                let mut card = Cells::new();
                if crate::emon::semantic::si_grid_ledger(&mut a.nodes, &mut a.attrs, &mut a.text, table, scope, &mut schema) == 1 { continue; }
                if crate::emon::semantic::si_grid_card(&mut a.nodes, &mut a.attrs, &mut a.text, table, scope, &mut card) == 1 {
                    cards += 1;
                    let width = node_attr_int_or(&mut a.nodes, &mut a.attrs, table, fk_columns(), 0);
                    let (p, m) = Self::card_signed(a, table, &card, width);
                    plain += p; minus += m;
                }
            }
            // D1280: a minus amount anywhere in the document's tables (`Payments -$500.00` in the account summary) shows
            // the convention when the card tables hold no payment.
            if plain > 0 && minus == 0 {
                for n in 0..node_count(&mut a.nodes) {
                    if node_kind(&mut a.nodes, n) != nk_cell() { continue; }
                    let v = crate::emon::semantic::si_grid_money(&mut a.nodes, &mut a.text, n);
                    if v != crate::emon::semantic::si_grid_missing() && v < 0 { minus = 1; break; }
                }
            }
            let card_convention = minus >= 1 && plain > minus;
            // D1282: a table headed as a ledger the running balance confirms, in the same document, is part of that
            // ledger (a savings account with an opening and a closing row, too short for the running check).
            let mut ledgers: Vec<(String, Cells)> = Vec::new();
            for &table in tables.keys() {
                let mut own = Cells::new();
                if crate::emon::semantic::si_grid_ledger(&mut a.nodes, &mut a.attrs, &mut a.text, table, scope, &mut own) == 1 {
                    if let Some(head) = Self::head_text(a, table) { ledgers.push((head, own)); }
                }
            }
            for (table, first) in tables {
                let mut ledger = crate::emon::semantic::si_grid_ledger(
                    &mut a.nodes, &mut a.attrs, &mut a.text, table, scope, &mut schema,
                ) == 1;
                let mut borrowed = false;
                if !ledger {
                    if let Some(head) = Self::head_text(a, table) {
                        if let Some((_, own)) = ledgers.iter().find(|(h, _)| *h == head) {
                            schema = Cells::new();
                            for i in 0..cells_len(own) { cells_push(&mut schema, cells_at(own, i)); }
                            ledger = true;
                            borrowed = true;
                        }
                    }
                }
                let mut roles = Cells::new();
                if ledger {
                    crate::emon::semantic::si_grid_ledger_roles(
                        &mut a.nodes, &mut a.attrs, &mut a.text, table, &mut schema, &mut roles,
                    );
                }
                let mut card = Cells::new();
                // D1285: beside the document's card table, a table of fewer records in its shape is one too (Citi prints
                // its payments under their own heading, a one-row table above the purchases).
                let carded = !ledger && crate::emon::semantic::si_grid_card_min(
                    &mut a.nodes, &mut a.attrs, &mut a.text, table, scope, if cards > 0 { 1 } else { 3 }, &mut card,
                ) == 1;
                let width = node_attr_int_or(&mut a.nodes, &mut a.attrs, table, fk_columns(), 0);
                let signed = carded && card_convention;
                let key = if ledger || carded { "transactions" } else { "table" };
                let mut meta = record("table", key);
                if carded { meta.insert("datedRows".into(), Integer(cells_at(&card, 4))); }
                if ledger && !borrowed {
                    meta.insert("balanceMatches".into(), Integer(cells_at(&schema, 3)));
                }
                if borrowed { meta.insert("check".into(), Annotation::Text("ledger_heading".into())); }
                let mut headers = false;
                let mut offset = 0;
                meta.insert("tableId".into(), Integer(id));
                self.attach(a, table, meta, Some((first, -1, key.into())));
                let mut group = node_first_child(&mut a.nodes, table);
                while group >= 0 {
                    if ledger && node_kind(&mut a.nodes, group) == nk_rowgroup()
                        && node_sub(&mut a.nodes, group) == rl_body()
                        && crate::emon::semantic::si_body_continuation(&mut a.nodes, group) == 0 {
                        let width = node_attr_int_or(&mut a.nodes, &mut a.attrs, table, fk_columns(), 0);
                        let start = offset;
                        self.ledger_values(a, group, id, width, &schema, &mut offset);
                        self.ledger_roles(a, group, id, width, &roles, start);
                    }
                    if carded && node_kind(&mut a.nodes, group) == nk_rowgroup()
                        && node_sub(&mut a.nodes, group) == rl_body() {
                        self.card_values(a, group, id, width, &card, &mut offset);
                    }
                    let head = node_kind(&mut a.nodes, group) == nk_rowgroup()
                        && node_sub(&mut a.nodes, group) == rl_head();
                    // Multiple header rows may interact through row spans.
                    // Preserve that hierarchy in the tree without guessing a flat schema.
                    if head && node_child_count(&mut a.nodes, group) == 1 {
                        headers = true;
                        let row = node_first_child(&mut a.nodes, group);
                        let mut cell = node_first_child(&mut a.nodes, row);
                        let mut pos = 0;
                        while cell >= 0 {
                            let span = node_attr_int_or(&mut a.nodes, &mut a.attrs, cell, fk_colspan(), 1);
                            let mut column = if carded { Self::card_column(&card, pos, signed) }
                                else { Self::ledger_column(Self::grid_column(a, &schema, pos), &roles, pos) };
                            column.insert("tableId".into(), Integer(id));
                            column.insert("physicalColumn".into(), Integer(pos));
                            column.insert("headerNode".into(), Integer(cell));
                            if span > 1 { column.insert("colspan".into(), Integer(span)); }
                            self.attach(a, table, column, None);
                            pos += span;
                            cell = node_next(&mut a.nodes, cell);
                        }
                    }
                    group = node_next(&mut a.nodes, group);
                }
                if (ledger || carded) && !headers {
                    for pos in 0..width {
                        let mut column = if carded { Self::card_column(&card, pos, signed) }
                            else { Self::ledger_column(Self::grid_column(a, &schema, pos), &roles, pos) };
                        column.insert("tableId".into(), Integer(id));
                        column.insert("physicalColumn".into(), Integer(pos));
                        self.attach(a, table, column, None);
                    }
                }
                id += 1;
            }
        }

        fn cell_owner(&mut self, cell: &SemanticCell) -> i32 {
            let owner = self.owner(cell.words.clone());
            if let Some(extra) = &cell.continuation {
                if self.owner(extra.clone()) != owner { return -1; }
            }
            owner
        }

        fn capture_cells(&mut self, a: &mut Arenas, t: SemanticTable, id: i32, plan: &capture::Selection) {
            use Annotation::{Integer, Text};
            // Anchor the table using the stitched geometry only. An inserted
            // row has evidence on a photo but no corresponding layout node.
            let offset = plan.offsets[&id];
            let rows = (0..=t.rows.len()).flat_map(|i| {
                let added = plan.inserts.get(&(offset + i)).into_iter().flatten();
                added.map(move |r| (i, r, true)).chain(t.rows.get(i).map(|r| (i, r, false)))
            });
            for (row_id, (i, row, added)) in rows.enumerate() {
                for (depth, part) in std::iter::once(row).chain(&row.children).enumerate() {
                    for c in &part.cells {
                        let node = if added { -1 } else { self.cell_owner(c) };
                        let picked = if added { Some(c) } else if depth == 0 {
                            plan.replacements.get(&(offset + i, c.column.clone()))
                        } else { None };
                        let mut meta = record("cell", &c.column);
                        meta.insert("tableId".into(), Integer(id));
                        meta.insert("row".into(), Integer(row_id as i32));
                        if depth > 0 { meta.insert("child".into(), Integer(depth as i32 - 1)); }
                        if picked.is_some() {
                            meta.insert("sourceSpace".into(), Text("capture".into()));
                            if !added {
                                meta.insert("compositeValue".into(), Text(c.value.clone()));
                                meta.insert("compositeWord".into(), Integer(c.words.start));
                                meta.insert("compositeEnd".into(), Integer(c.words.end));
                                if let Some(extra) = &c.continuation {
                                    meta.insert("compositeContinuationWord".into(), Integer(extra.start));
                                    meta.insert("compositeContinuationEnd".into(), Integer(extra.end));
                                }
                            }
                        }
                        let c = picked.unwrap_or(c);
                        if let Some(field) = c.field_id.filter(|_| picked.is_none()) {
                            meta.insert("fieldId".into(), Integer(field));
                        } else {
                            meta.insert("value".into(), Text(c.value.clone()));
                        }
                        meta.insert("valueWord".into(), Integer(c.words.start));
                        meta.insert("valueEnd".into(), Integer(c.words.end));
                        if let Some(extra) = &c.continuation {
                            meta.insert("continuationWord".into(), Integer(extra.start));
                            meta.insert("continuationEnd".into(), Integer(extra.end));
                        }
                        self.attach(a, node, meta, None);
                    }
                }
            }
        }
    }

    impl Engine {
        /// Experimental. Resolve ordered, overlapping photographs of one receipt.
        /// A failed join or unavailable extra OCR pass retains the original reading.
        /// See Reading::resolve_with_captures for supported amount formats.
        pub fn resolve_photos(
            &self,
            photos: &[Input],
            opts: &Options,
            guess: Option<&str>,
            dictionary: &mut Dictionary,
            digits: u8,
        ) -> Result<Resolution, Error> {
            if !matches!(digits, 0 | 2) {
                return Err(Error::Unsupported("expected 0 or 2 fractional digits"));
            }
            let input = Input::images(photos.iter().cloned())
                .map_err(|_| Error::Unsupported("expected single-frame images"))?;
            let document = match guess {
                Some(tag) => input.with_locale_guess(tag),
                None => reading::Document::from(input),
            };
            let mut original = self.recognize(document, opts)?;
            original.photos = None;
            self.resolve_sequence(original, photos, dictionary, Some(digits))
        }

        fn resolve_sequence(&self, original: reading::Reading, photos: &[Input],
                            dictionary: &mut Dictionary, encoding: Option<u8>) -> Result<Resolution, Error> {
            let opts = original.opts.clone();
            let guess = original.guess.clone();
            let document = |input: Input| match guess.as_deref() {
                Some(tag) => input.with_locale_guess(tag),
                None => reading::Document::from(input),
            };
            if opts.ocr == 0 || opts.capture == Capture::Scan {
                return original.resolve(dictionary);
            }
            let read = |width| {
                let canvas = self.register_at(photos, width)?;
                let joined = self
                    .recognize(document(Input::bytes(canvas.png)), &opts)
                    .ok()?;
                if joined.word_count() == 0 {
                    return None;
                }
                Some((joined.reconstruct().ok()?, canvas.maps, canvas.width))
            };
            let Some((mut layout, mut maps, width)) = read(None) else {
                return original.resolve(dictionary);
            };
            let mut physical = original.reconstruct()?;
            // Read each layout once for the decision. Only the winning layout
            // needs a binding pass. Explicit encoding skips automatic selection.
            let (digits, mut baskets) = if let Some(digits) = encoding {
                (digits, None)
            } else {
                let before = physical.interpret(dictionary);
                let after = layout.interpret(dictionary);
                let digits = if Basket::has_decimals(&after) || Basket::has_decimals(&before) { 2 } else { 0 };
                (digits, Some((Basket::read(before, digits), Basket::read(after, digits))))
            };
            // A second full OCR pass is exceptional. Require arithmetic evidence
            // before replacing the complete canvas, its geometry and its sources.
            if crate::emon::continuity::ct_retry_candidate(width, digits.into()) == 1 {
                use crate::emon::continuity::{ct_retry_balanced, ct_retry_width};
                let explicit;
                let first = if let Some((_, after)) = &baskets {
                    after
                } else {
                    explicit = Basket::read(layout.interpret(dictionary), digits);
                    &explicit
                };
                let rows = cells_len(&first.prices);
                let target = ct_retry_width(width, digits.into(), rows, first.malformed, first.gross);
                if target > 0 {
                    if let Some((mut retry, transforms, _)) = read(Some(target)) {
                        let mut b = Basket::read(retry.interpret(dictionary), digits);
                        if ct_retry_balanced(&mut b.prices, b.net, b.tax, b.gross, rows) == 1 {
                            layout = retry;
                            maps = transforms;
                            if let Some((_, after)) = &mut baskets { *after = b; }
                        }
                    }
                }
            }
            if let Some((mut before, mut after)) = baskets {
                if crate::emon::continuity::ct_auto_use(
                    &mut after.prices, &mut before.totals, &mut after.totals,
                    after.net, after.tax, cells_len(&before.prices),
                ) == 0 {
                    return reading::Reading::bind(physical, dictionary, None, None);
                }
            }
            reading::Reading::bind(layout, dictionary, None, Some((physical, &maps, digits)))
        }
    }

    struct Basket {
        totals: Cells,
        prices: Cells,
        malformed: i32,
        net: i32,
        tax: i32,
        gross: i32,
    }

    impl Basket {
        fn summary(result: &Interpretation<'_>, digits: u8, observed: &mut Cells) -> [i32; 3] {
            let mut totals = [None; 3];
            for row in result.rows() {
                let index = match row.role.as_str() {
                    "subtotal" => 0,
                    "tax" => 1,
                    "total" => 2,
                    _ => continue,
                };
                let amount = capture::amount(&row.value, digits).unwrap_or(-1);
                if index == 2 { cells_push(observed, amount); }
                totals[index] = Some(if totals[index].is_some_and(|v| v != amount) {
                    -1
                } else {
                    amount
                });
            }
            totals.map(|v| v.unwrap_or(-1))
        }

        // Two-place summary amounts disambiguate OCR tax markers mistaken
        // for a third digit. Some receipts show decimals only on item rows.
        fn has_decimals(result: &Interpretation<'_>) -> bool {
            let decimal = |value: &str| capture::fraction(value) == 2;
            result.rows().any(|r| matches!(r.role.as_str(), "total" | "tax" | "subtotal" | "cash" | "change")
                && decimal(&r.value))
                || result.sections().flat_map(|s| s.tables).filter(capture::items)
                    .flat_map(|t| t.rows).any(|r| r.cell("line_total").is_some_and(|c| decimal(&c.value)))
        }

        fn read(result: Interpretation<'_>, digits: u8) -> Self {
            let mut observed = Cells::new();
            let mut prices = Cells::new();
            let mut malformed = 0;
            for table in result
                .sections()
                .flat_map(|s| s.tables)
                .filter(capture::items)
            {
                for row in table.rows {
                    let value = row.cell("line_total").map_or("", |c| c.value.as_str());
                    if capture::fraction(value) == 3 {
                        malformed += 1;
                    }
                    cells_push(&mut prices, capture::amount(value, digits).unwrap_or(-1));
                }
            }
            let [net, tax, gross] = Self::summary(&result, digits, &mut observed);
            Self {
                totals: observed,
                prices,
                malformed,
                net,
                tax,
                gross,
            }
        }
    }

    struct PurchaseProjection {
        words: Cells,
        ids: Cells,
        displaced: Cells,
    }

    // Marshal the proposed observations into the reading arena. Rejected
    // proposals roll back both arenas before ordinary resolution resumes.
    fn purchase_region(
        reading: &mut reading::Reading,
        dictionary: &mut Dictionary,
        region: &processing::PurchaseReread<'_>,
    ) -> Option<PurchaseProjection> {
        use crate::emon::{evidence::*, model::{page_h, page_w}, recovery::rc_resolve};
        if reading.unit.info.pages != 1
            || !matches!(reading.unit.info.format, "jpeg" | "png")
            || !(2..=14).contains(&region.items.len())
        {
            return None;
        }
        let n = reading.word_count();
        let doc = &mut reading.unit.doc;
        let text = &mut doc.et;
        let start = cells_len(text);
        let w = &mut reading.words;
        let run = or_count(&mut reading.unit.ev.oruns);
        let crops = region.items.iter().flat_map(|(a, b)| [a, b])
            .chain([&region.subtotal, &region.total_label, &region.total]);
        let mut letters = Cells::new();
        let complete = crops.enumerate().all(|(i, c)| {
            if c.text.len() > 256 {
                return false;
            }
            if i < 2 * region.items.len() && i % 2 == 0 {
                cells_push(&mut letters, c.text.chars().filter(|c| c.is_alphabetic()).count() as i32);
            }
            let mut head = [0; 19];
            head[hd_page() as usize] = 1;
            head[1..5].copy_from_slice(&c.bounds);
            head[hd_line() as usize] = c.line;
            head[hd_conf() as usize] = c.confidence;
            head[16] = run;
            head[18] = i as i32;
            head[hd_tstart() as usize] = cells_len(text);
            for ch in c.text.chars() {
                cells_push(text, ch as i32);
            }
            head[hd_tlen() as usize] = cells_len(text) - head[hd_tstart() as usize];
            for v in head {
                cells_push(w, v);
            }
            true
        });
        let pages = &mut reading.unit.m.pages;
        let (mut wd, mut ln) = (Cells::new(), Cells::new());
        let (mut words, mut ids, mut displaced) = (Cells::new(), Cells::new(), Cells::new());
        if complete && rc_resolve(w, text, n, region.subtotal_word, page_w(pages, 0),
            page_h(pages, 0), &mut letters, &mut dictionary.keys, &mut dictionary.index,
            &mut doc.wd, &mut doc.ln, &mut wd, &mut ln, &mut words, &mut ids, &mut displaced) > 0 {
            doc.wd = wd;
            doc.ln = ln;
            return Some(PurchaseProjection { words, ids, displaced });
        }
        port::cells_drop(w, n * 19);
        port::cells_drop(text, start);
        None
    }

    impl reading::Reading {
        /// Experimental. Apply one caller-supplied reread of a merged, balanced
        /// purchase block on a single PNG or JPEG. Invalid candidates use the
        /// unmodified reading. No additional OCR is scheduled.
        pub fn resolve_with_purchase_rows(
            mut self,
            dictionary: &mut Dictionary,
            region: &processing::PurchaseReread<'_>,
        ) -> Result<Resolution, Error> {
            use crate::emon::physical::rd_layout;
            let n = self.word_count();
            let Some(PurchaseProjection { words: projected, mut ids, mut displaced }) =
                purchase_region(&mut self, dictionary, region) else {
                return self.resolve_with_price_rows(dictionary, 0, &[]);
            };
            let mut evidence = String::new();
            crate::emon::recovery::rc_purchase_evidence(&mut evidence, &mut self.words,
                &mut self.unit.doc.et, n, &mut ids, &mut displaced);
            let mut layout = self.reconstruct()?;
            layout.words = projected;
            port::cells_drop(&mut layout.links, 0);
            rd_layout(&mut layout.words, &mut layout.text, &mut layout.links);
            let rows = processing::PriceRows {
                original_count: n,
                source_ids: ids,
                evidence,
            };
            Self::bind(layout, dictionary, Some(rows), None)
        }
    }

    impl reading::Reading {
        /// Resolve in a fresh document. A live Apple Vision reading may reread
        /// bounded price crops. Pass an empty slice to resolve_with_price_rows
        /// to suppress this refinement.
        /// Live ordered photos can be registered and reread when resolving.
        /// Set capture to Scan to preserve separate pages.
        pub fn resolve(self, dictionary: &mut Dictionary) -> Result<Resolution, Error> {
            let mut reading = self;
            if let Some(plan) = reading.photos.take() {
                let (engine, photos) = *plan;
                return engine.resolve_sequence(reading, &photos, dictionary, None);
            }
            #[cfg(all(feature = "vision", not(target_arch = "wasm32")))]
            if let Some(plan) = &reading.unit.prices {
                let height = plan.height;
                if let Some(observations) = plan.read() {
                    let rereads: Vec<_> = observations.iter().map(|o| o.borrow()).collect();
                    return reading.resolve_live_rows(dictionary, height, &rereads);
                }
            }
            #[cfg(target_arch = "wasm32")]
            #[cfg(emon_interpret)]
            if cells_len(&reading.unit.port_crops.1) > 0 {
                let (mut boxes, mut extra) = std::mem::take(&mut reading.unit.port_crops);
                let run = crate::emon::evidence::or_count(&mut reading.unit.ev.oruns);
                return reading.resolve_projection(dictionary, |layout| {
                    processing::apply_projection(&mut layout.words, &mut layout.text, |out, w, s, projected, ids| {
                        crate::emon::recovery::rc_port_prices(out, w, s, run, &mut boxes, &mut extra, projected, ids, 0)
                    })
                });
            }
            reading.resolve_with_price_rows(dictionary, 0, &[])
        }

        /// Explicit single-page OCR refinement. Supply one pass of bounded
        /// price rereads and the typical text height in page centipoints.
        /// Ineligible or ambiguous regions fall back to ordinary interpretation.
        pub fn resolve_with_price_rows(self, dictionary: &mut Dictionary, height: i32,
                                       rereads: &[processing::PriceReread<'_>]) -> Result<Resolution, Error> {
            self.resolve_live_rows(dictionary, height.max(0), rereads)
        }

        fn resolve_live_rows(mut self, dictionary: &mut Dictionary, height: i32,
                             rereads: &[processing::PriceReread<'_>]) -> Result<Resolution, Error> {
            let run = crate::emon::evidence::or_count(&mut self.unit.ev.oruns);
            self.resolve_projection(dictionary, |layout| {
                processing::project_prices(&mut layout.words, &mut layout.text, run, height, rereads)
            })
        }

        fn resolve_projection(self, dictionary: &mut Dictionary,
            project: impl FnOnce(&mut Layout) -> Option<processing::PriceRows>,
        ) -> Result<Resolution, Error> {
            let mut layout = self.reconstruct()?;
            let price_rows = project(&mut layout);
            if price_rows.is_some() {
                port::cells_drop(&mut layout.links, 0);
                crate::emon::physical::rd_layout(&mut layout.words, &mut layout.text, &mut layout.links);
            }
            Self::bind(layout, dictionary, price_rows, None)
        }

        /// Experimental. Resolve a registered single receipt with its original
        /// captures in page order. Each [a,b,dx,dy] maps a photo into this
        /// reading (millionths for scale/rotation, centipoints for offsets).
        /// Supply 0 for grouped whole amounts or 2 for dot-decimal amounts.
        /// Both readings must already contain all desired OCR passes.
        pub fn resolve_with_captures(self, dictionary: &mut Dictionary, captures: Self,
            maps: &[[i32; 4]], digits: u8) -> Result<Resolution, Error> {
            if !matches!(digits, 0 | 2) || !(2..=8).contains(&maps.len())
                || !maps.iter().all(reading::valid_map) {
                return Err(Error::Unsupported("expected registered captures and 0 or 2 fractional digits"));
            }
            let joined = self.reconstruct()?;
            let photos = captures.reconstruct()?;
            if joined.model.with(|a| page_count(&mut a.pages)) != 1
                || photos.model.with(|a| page_count(&mut a.pages)) != maps.len() as i32 {
                return Err(Error::Unsupported("expected one composite and one transform per capture"));
            }
            Self::bind(joined, dictionary, None, Some((photos, maps, digits)))
        }

        fn bind(mut layout: Layout, dictionary: &mut Dictionary, price_rows: Option<processing::PriceRows>,
                captures: Option<(Layout, &[[i32; 4]], u8)>) -> Result<Resolution, Error> {
            let mut refs = Cells::new();
            let mut signals = Cells::new();
            let mut result = layout.analyze(dictionary, true, &mut refs, &mut signals);
            let plan = if let Some((mut original, maps, digits)) = captures {
                match capture::choose(&result, &mut original, dictionary, maps, digits) {
                    capture::Choice::Original => return Self::bind(original, dictionary, None, None),
                    capture::Choice::Joined => None,
                    capture::Choice::Selected(plan) => Some(plan),
                }
            } else { None };
            let scope = crate::emon::semantic::si_grid_scope(&mut dictionary.keys, &mut result.rows);
            use crate::emon::recovery::{rc_facet_order, rc_ledger_fields};
            let mut ledger_fields = Cells::new();
            rc_ledger_fields(&mut result.tape, cells_len(&result.rows) / 11, &mut ledger_fields);
            let mut counts = Cells::new();
            port::cells_grow(&mut counts, result.model.node_count() as i32, 0);
            let mut binding = Binding {
                signals: &mut signals,
                used: vec![false; cells_len(&refs) as usize], refs: &mut refs,
                counts, facets: vec![],
                ledger_fields, anchor: 0, order: 0,
            };
            // Only capture corrections need materialized rows. Ordinary sections
            // bind directly from the descriptor tape used by the context writer.
            let mut overlays = std::collections::BTreeMap::new();
            if let Some(p) = &plan {
                for (id, table) in result.sections().flat_map(|s| s.tables).enumerate() {
                    if p.offsets.contains_key(&(id as i32)) {
                        overlays.insert(id as i32, (table, p));
                    }
                }
            }
            let Interpretation { mut rows, mut groups, mut tape, annotations: context, order, .. } = result;
            layout.model.with(|a| {
                let mut raw = Cells::new();
                let mut locator = Cells::new();
                let mut at = 0;
                let mut id = 0;
                while at < cells_len(&tape) {
                    let overlay = overlays.remove(&id);
                    let node = crate::emon::recovery::rc_table(
                        a, &mut binding.counts, binding.refs, &mut layout.words, &mut layout.text,
                        &mut tape, at, id, -1, i32::from(overlay.is_some()), &mut raw, &mut locator,
                    );
                    let mut key = String::new();
                    crate::emon::semantic::si_role_emit_name(&mut key, cells_at(&tape, at + 2));
                    let metadata = cells_at(&locator, 1) as usize;
                    binding.facets.push((cells_at(&locator, 2), -1, Facet { key, node, metadata, parent: None }));
                    for j in (3..cells_len(&locator)).step_by(2) {
                        binding.owner(cells_at(&locator, j)..cells_at(&locator, j + 1));
                    }
                    if let Some((table, selection)) = overlay {
                        binding.capture_cells(a, table, id, selection);
                    }
                    id += 1;
                    at = cells_at(&tape, at);
                }
                binding.anchor = crate::emon::semantic::si_statement_anchor(
                    &mut layout.words, &mut layout.text, &mut rows, &mut groups, &mut raw, 0,
                );
                binding.order = crate::emon::semantic::si_date_order(&mut a.nodes, &mut a.text);
                if binding.anchor == 0 {
                    binding.anchor = crate::emon::semantic::si_range_anchor(&mut a.nodes, &mut a.text, binding.order);
                }
                binding.structural_tables(a, id, scope);
                binding.heading_accounts(a);
                for i in (0..cells_len(&rows)).step_by(11) {
                    // Include source geometry for rejected readings too.
                    for (from, to) in [(4, 5), (6, 10)] {
                        binding.owner(cells_at(&rows, i + from)..cells_at(&rows, i + to));
                    }
                    let tail = crate::emon::semantic::si_value_tail(&mut rows, i);
                    if tail >= 0 { binding.owner(tail..tail + 1); }
                    let field = i / 11;
                    if cells_at(&groups, field * 5) != i { continue; }
                    let node = crate::emon::recovery::rc_field_group(
                        a, &mut binding.counts, binding.refs, &mut layout.words, &mut layout.text,
                        &mut rows, &mut groups, i, -1, &mut raw, &mut locator,
                    );
                    if cells_at(&binding.ledger_fields, field) == 0 {
                        let mut key = String::new();
                        crate::emon::semantic::si_role_emit_name(&mut key, cells_at(&rows, i));
                        let metadata = cells_at(&locator, 1) as usize;
                        binding.facets.push((cells_at(&rows, i + 6), field, Facet { key, node, metadata, parent: None }));
                    }
                }
            });
            let mut words = Cells::new();
            let mut roles = Cells::new();
            let mut suffixes: Vec<String> = Vec::new();
            for (word, field, facet) in &binding.facets {
                cells_push(&mut words, *word);
                let mut role = if *field >= 0 {
                    cells_at(&rows, *field * 11)
                } else if facet.key == "transactions" {
                    crate::emon::semantic::si_transactions()
                } else if facet.key == "account_number" {
                    crate::emon::semantic::si_account_number()
                } else { 0 };
                // D1286: a statement prints its suffix on every page; the same one opens no second account.
                if role == crate::emon::semantic::si_account_suffix() {
                    let value = super::reading::word_text(&layout.words, &layout.text, *word).unwrap_or_default();
                    if suffixes.contains(&value) { role = 0; } else { suffixes.push(value); }
                }
                cells_push(&mut roles, role);
            }
            let mut facet_order = Cells::new();
            let mut parents = Cells::new();
            let count = rc_facet_order(&mut words, &mut roles, &mut facet_order, &mut parents);
            let mut facets = Vec::with_capacity(count as usize);
            layout.model.with(|a| {
                for i in 0..cells_len(&facet_order) {
                    let (_, field, facet) = &mut binding.facets[cells_at(&facet_order, i) as usize];
                    let parent = cells_at(&parents, i);
                    if parent == facets.len() as i32 {
                        let mut scope = record("group", "account");
                        scope.insert("fieldId".into(), Annotation::Integer(*field));
                        if facet.node == 0 {
                            scope.insert("binding".into(), Annotation::Text("unbound".into()));
                        }
                        let metadata = cells_at(&binding.counts, facet.node);
                        put_metadata(a, facet.node, &scope);
                        facets.push(Facet { key: "account".into(), node: facet.node, metadata: metadata as usize, parent: None });
                        cells_set(&mut binding.counts, facet.node, metadata + 1);
                    }
                    facets.push(Facet {
                        key: std::mem::take(&mut facet.key), node: facet.node,
                        metadata: facet.metadata, parent: usize::try_from(parent).ok(),
                    });
                }
            });
            let mut sources = String::new();
            for (word, used) in binding.used.into_iter().enumerate() {
                if used {
                    if !sources.is_empty() { sources.push(','); }
                    crate::emon::reading::rd_source(&mut sources, &mut layout.words, &mut layout.origins, word as i32);
                }
            }
            Ok(Resolution {
                document: layout.model, order,
                index: Index { facets, context, sources, price_rows,
                    capture_sources: plan.map(|p| p.sources).unwrap_or_default() },
            })
        }
    }

    impl Layout {
        pub fn interpret(&mut self, dictionary: &mut Dictionary) -> Interpretation<'_> {
            self.analyze(dictionary, false, &mut Cells::new(), &mut Cells::new())
        }

        fn analyze(&mut self, dictionary: &mut Dictionary, resolve: bool, refs: &mut Cells, signals: &mut Cells) -> Interpretation<'_> {
            let mut annotations = String::new();
            let mut rows = Cells::new();
            let mut groups = Cells::new();
            let mut items = Cells::new();
            let mut children = Cells::new();
            let mut tape = Cells::new();
            let mut locale = cells_of_str(self.locale.as_deref().unwrap_or(""));
            let mut guess = cells_of_str(self.guess.as_deref().unwrap_or(""));
            let order = self.model.with(|a| {
                let mode = if !resolve { 0 } else if cells_len(&a.uses) == 0 { 1 } else { 2 };
                let order = crate::emon::semantic::si_process(
                    &mut annotations,
                    &mut self.words,
                    &mut self.text,
                    &mut self.links,
                    &mut dictionary.keys,
                    &mut dictionary.index,
                    &mut locale,
                    &mut guess,
                    &mut a.nodes,
                    &mut a.attrs,
                    &mut a.text,
                    &mut rows,
                    &mut items,
                    &mut Cells::new(),
                    &mut tape,
                    &mut Cells::new(),
                    &mut children,
                    &mut groups,
                    &mut self.origins,
                    &mut a.regions, &mut a.pages, &mut a.ledger, &mut a.layout, mode, refs,
                );
                if resolve && crate::emon::semantic::si_statement_fields(&mut rows) == 1 {
                    crate::emon::semantic::si_grid_signals(&mut self.words, &mut self.text, refs,
                        &mut a.nodes, &mut dictionary.keys, &mut dictionary.index, signals);
                }
                order
            });
            Interpretation {
                model: &self.model,
                annotations,
                rows,
                tape,
                groups,
                words: &self.words,
                text: &self.text,
                order,
            }
        }
    }
}

pub struct Model {
    core: Arc<ModelCore>,
    marks: Option<Mutex<MarkOverlay>>,
}

struct ModelCore {
    arenas: Mutex<Arenas>,
    evidence: Option<String>,
    intake: Intake,
}

/// A mark on a heading, paragraph, or cell. Offsets count Unicode scalar values
/// in the node's plain text.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub node_id: i32,
    pub start: i32,
    pub length: i32,
    pub tag: String,
    pub source: String,
    pub confidence: Option<f64>,
}

/// A mark candidate: a short printed text of a heading, paragraph or cell that a mark recognizer is offered
/// (SPEC 4.4). `start` and `length` count Unicode scalar values in the node's plain text; `text` is that span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkCandidate {
    pub node_id: i32,
    pub start: i32,
    pub length: i32,
    pub text: String,
}

/// The mark candidates of one block of text: its short runs of words between line breaks, the `text_breaks`
/// (scalar offsets, as the Model JSON's `textBreaks`), wide gaps, strong punctuation and values. Each carries
/// `node_id` as given. Breaks that do not rise strictly inside the text are ignored.
pub fn mark_candidates(node_id: i32, text: &str, text_breaks: &[i32]) -> Vec<MarkCandidate> {
    crate::label::label_spans(text, text_breaks).into_iter()
        .map(|(start, length, text)| MarkCandidate { node_id, start, length, text })
        .collect()
}

/// An invalid entry in a Model's mark overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkError {
    InvalidNode(i32),
    InvalidSpan(i32),
    InvalidIdentifier,
    InvalidConfidence,
    OverlayTooLarge,
}

impl std::fmt::Display for MarkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidNode(id) => write!(f, "node {id} cannot carry marks"),
            Self::InvalidSpan(id) => write!(f, "mark span falls outside the text of node {id}"),
            Self::InvalidIdentifier => f.write_str("invalid mark tag or source identifier"),
            Self::InvalidConfidence => f.write_str("mark confidence must be a finite number between 0 and 1"),
            Self::OverlayTooLarge => f.write_str("mark overlay exceeds the supported size"),
        }
    }
}

impl std::error::Error for MarkError {}

fn mark_identifier(s: &str) -> bool {
    let mut bytes = s.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b"._:/-".contains(&b))
}

fn mark_text(text: &mut Cells, value: &str) -> Result<(i32, i32), MarkError> {
    let start = cells_len(text);
    let len = i32::try_from(value.len()).map_err(|_| MarkError::OverlayTooLarge)?;
    start.checked_add(len).ok_or(MarkError::OverlayTooLarge)?;
    for cp in value.chars() {
        cells_push(text, cp as i32);
    }
    Ok((start, cells_len(text) - start))
}

// A node's kind, by kin's own table (`emon.model` `nk`): `name()` is the JSON `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind(pub i32);

impl Kind {
    pub fn name(&self) -> String {
        let mut s = String::new();
        nk_emit_name(&mut s, self.0);
        s
    }
    // The kind with this JSON name (`"paragraph"`), if there is one.
    pub fn named(name: &str) -> Option<Kind> {
        (1..=nk_initial()).map(Kind).find(|k| k.name() == name)
    }
}


// P8.5 (SPEC 10.11, D351): the asset stage at the level `figures`, one attempt of the asset unit, on copies the caller made. It writes
// the Model's settings and every figure's and seal's asset or reason, and any `crop` or `decode` request it has no answer to into `rq`
// (then its results are meaningless: the loop answers and runs it again).
fn asset_stage_figures(m: &mut Arenas, p: &mut PendingAssets, opts: &Options, input: i32, nbytes: i32, ans: &mut Cells, rq: &mut Cells, bms: &BitmapSet) {
    en_asset_figures(&mut cfg_of(opts), m, &mut p.cand, &mut p.cbytes, p.rfrom, &mut p.spans, &mut Pass::new(), input, nbytes, ans, rq, bms);
}

// A page of the Model's page table (SPEC 3.7). Sizes are in centipoints (1/100 point), as displayed.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub number: i32,
    pub label: Option<String>,
    pub width: i32,
    pub height: i32,
    pub rotation: i32,
    pub kind: String,
}

// A region of a node: a page and a box in centipoints, origin top left of the displayed page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub page: i32,
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

// An attribute's typed value (kin's `av-*`).
#[derive(Debug, Clone, PartialEq)]
pub enum Attr {
    Int(i32),
    Text(String),
    // another node, by index
    Node(i32),
    Bool(bool),
}

// An entry of the ledger of dropped content (SPEC 3.7).
#[derive(Debug, Clone, PartialEq)]
pub struct Dropped {
    pub reason: String,
    pub page: i32,
    pub region: Region,
    pub text: String,
}

impl Model {
    fn from_built(b: Built) -> Self {
        Self {
            core: Arc::new(ModelCore { arenas: Mutex::new(b.arenas), intake: b.intake, evidence: b.evidence }),
            marks: None,
        }
    }

    fn with<R>(&self, f: impl FnOnce(&mut Arenas) -> R) -> R {
        f(&mut self.core.arenas.lock().unwrap())
    }

    /// The mark candidates of every heading, paragraph and cell, in node order: what `mark_candidates` gives
    /// for each one's text and the layout breaks the Model holds for it.
    pub fn mark_candidates(&self) -> Vec<MarkCandidate> {
        self.with(|a| {
            let (mut out, mut breaks, mut work) = (Cells::new(), Cells::new(), Cells::new());
            let count = ms_model_candidates(&mut a.nodes, &mut a.attrs, &mut a.regions, &mut a.text, &mut out, &mut breaks, &mut work);
            (0..count)
                .map(|k| {
                    let (node_id, start, length) = (cells_at(&out, 3 * k), cells_at(&out, 3 * k + 1), cells_at(&out, 3 * k + 2));
                    let text = text_of(&mut a.text, node_text_start(&mut a.nodes, node_id) + start, length);
                    MarkCandidate { node_id, start, length, text }
                })
                .collect()
        })
    }

    /// Return a new Model with these marks, replacing any existing overlay.
    /// Marks are ordered by span start per node, with input order breaking ties.
    pub fn with_marks(&self, marks: &[Mark]) -> Result<Self, MarkError> {
        self.with_mark_terms(marks.iter().map(|mark| (mark, None)))
    }

    /// Replace marks, optionally recording the matched wording of each mark.
    pub fn with_mark_terms<'a>(&self, marks: impl IntoIterator<Item = (&'a Mark, Option<&'a str>)>) -> Result<Self, MarkError> {
        let mut sorted: Vec<_> = marks.into_iter().collect();
        sorted.sort_by_key(|(mark, _)| (mark.node_id, mark.start));
        let has_marks = !sorted.is_empty();
        let mut overlay = MarkOverlay::new();
        let mut previous_node = None;
        let mut text_length = 0;
        let node_count = self.node_count();
        for (mark, term) in sorted {
            let id = mark.node_id;
            if previous_node != Some(id) {
                if id < 0 || id as usize >= node_count {
                    return Err(MarkError::InvalidNode(id));
                }
                let node = Node { m: self, n: id };
                let kind = node.kind().0;
                if kind != nk_heading() && kind != nk_paragraph() && kind != nk_cell() && kind != nk_term() && kind != nk_definition() {
                    return Err(MarkError::InvalidNode(id));
                }
                text_length = node.text().chars().count();
                previous_node = Some(id);
            }
            let end = mark.start.checked_add(mark.length);
            if mark.start < 0 || mark.length <= 0 || end.is_none_or(|end| end as usize > text_length) {
                return Err(MarkError::InvalidSpan(id));
            }
            if !mark_identifier(&mark.tag) || !mark_identifier(&mark.source) {
                return Err(MarkError::InvalidIdentifier);
            }
            let confidence = match mark.confidence {
                None => None,
                Some(value) if (0.0..=1.0).contains(&value) => Some(if value == 0.0 { "0".into() } else { value.to_string() }),
                Some(_) => return Err(MarkError::InvalidConfidence),
            };
            let (tag, tag_len) = mark_text(&mut overlay.text, &mark.tag)?;
            let (source, source_len) = mark_text(&mut overlay.text, &mark.source)?;
            let (conf, conf_len) = match confidence {
                Some(value) => mark_text(&mut overlay.text, &value)?,
                None => (-1, 0),
            };
            let (term, term_len) = match term {
                Some(value) => mark_text(&mut overlay.text, value)?,
                None => (-1, 0),
            };
            if mo_add_term(&mut overlay, id, mark.start, mark.length, tag, tag_len, source, source_len, conf, conf_len, term, term_len) != 0 {
                return Err(MarkError::OverlayTooLarge);
            }
        }
        Ok(Self {
            core: Arc::clone(&self.core),
            marks: has_marks.then(|| Mutex::new(overlay)),
        })
    }

    pub fn root(&self) -> Node<'_> {
        Node { m: self, n: 0 }
    }

    // What stage 0 said of the input this Model was made from.
    pub fn source(&self) -> &Intake {
        &self.core.intake
    }

    /// Append a namespaced application record without changing existing facet offsets.
    pub fn add_metadata(&mut self, id: i32, record: &interpretation::Annotations) -> bool {
        self.with(|a| {
            if id < 0 || id >= node_count(&mut a.nodes) || record.is_empty() { return false; }
            interpretation::put_metadata(a, id, record);
            true
        })
    }

    pub fn node(&self, id: i32) -> Option<Node<'_>> {
        (id >= 0 && (id as usize) < self.node_count()).then_some(Node { m: self, n: id })
    }

    pub fn node_count(&self) -> usize {
        self.with(|a| node_count(&mut a.nodes) as usize)
    }

    pub fn pages(&self) -> Vec<Page> {
        self.with(|a| {
            (0..page_count(&mut a.pages))
                .map(|p| {
                    let ls = page_label_start(&mut a.pages, p);
                    let ll = page_label_len(&mut a.pages, p);
                    let mut kind = String::new();
                    pk_emit_name(&mut kind, page_kind(&mut a.pages, p));
                    Page {
                        number: page_number(&mut a.pages, p),
                        label: if ls >= 0 { Some(text_of(&mut a.text, ls, ll)) } else { None },
                        width: page_w(&mut a.pages, p),
                        height: page_h(&mut a.pages, p),
                        rotation: page_rot(&mut a.pages, p),
                        kind,
                    }
                })
                .collect()
        })
    }

    // The furniture templates (SPEC 3.7): the top-level `furniture` nodes, in order.
    pub fn furniture(&self) -> Vec<Node<'_>> {
        let ids: Vec<i32> = self.with(|a| (0..node_count(&mut a.nodes)).filter(|&n| node_kind(&mut a.nodes, n) == nk_furniture() && node_parent(&mut a.nodes, n) == -1).collect());
        ids.into_iter().map(|n| Node { m: self, n }).collect()
    }

    // The ledger of dropped content.
    pub fn dropped(&self) -> Vec<Dropped> {
        self.with(|a| {
            (0..ledger_count(&mut a.ledger))
                .map(|l| {
                    let mut reason = String::new();
                    dr_emit_name(&mut reason, ledger_reason(&mut a.ledger, l));
                    let ts = ledger_text_start(&mut a.ledger, l);
                    let tl = ledger_text_len(&mut a.ledger, l);
                    Dropped {
                        reason,
                        page: ledger_page(&mut a.ledger, l),
                        region: Region { page: ledger_page(&mut a.ledger, l), x0: ledger_x0(&mut a.ledger, l), y0: ledger_y0(&mut a.ledger, l), x1: ledger_x1(&mut a.ledger, l), y1: ledger_y1(&mut a.ledger, l) },
                        text: if ts >= 0 { text_of(&mut a.text, ts, tl) } else { String::new() },
                    }
                })
                .collect()
        })
    }

    // Every node of a kind, in document order (the arena is in preorder: `model-check` says so).
    pub fn find(&self, kind: Kind) -> Vec<Node<'_>> {
        let ids: Vec<i32> = self.with(|a| (0..node_count(&mut a.nodes)).filter(|&n| node_kind(&mut a.nodes, n) == kind.0).collect());
        ids.into_iter().map(|n| Node { m: self, n }).collect()
    }

    // The text layer's evidence dump, when `Options::keep_evidence` asked for it.
    pub fn evidence(&self) -> Option<&str> {
        self.core.evidence.as_deref()
    }

    // SPEC 4: canonical JSON.
    pub fn to_json(&self, o: &JsonOptions) -> String {
        let mut out = String::new();
        self.write_json(&mut out, o);
        out
    }

    fn write_json(&self, t: &mut String, o: &JsonOptions) {
        self.with(|a| {
            let pretty = i32::from(o.pretty);
            if let Some(marks) = &self.marks {
                js_emit_marked(t, pretty, &mut a.nodes, &mut a.attrs, &mut a.regions, &mut a.text, &mut a.pages, &mut a.ledger, &mut a.layout, &mut a.assets, &mut a.uses, &mut marks.lock().unwrap());
            } else {
                js_emit(t, pretty, &mut a.nodes, &mut a.attrs, &mut a.regions, &mut a.text, &mut a.pages, &mut a.ledger, &mut a.layout, &mut a.assets, &mut a.uses);
            }
        })
    }

    // SPEC 5: HTML for crawlers.
    pub fn to_html(&self, o: &HtmlOptions) -> String {
        self.render_html(o, 0)
    }

    fn render_html(&self, o: &HtmlOptions, extra: i32) -> String {
        let (bits, below) = o.bits();
        let bits = bits | extra;
        let mut prefix = Cells::new();
        for ch in o.asset_prefix.chars() {
            cells_push(&mut prefix, ch as i32);
        }
        self.with(|a| {
            let mut t = String::new();
            if let Some(marks) = &self.marks {
                html_emit_marked(&mut t, bits, below, &mut a.nodes, &mut a.attrs, &mut a.regions, &mut a.text, &mut a.pages, &mut a.ledger, &mut a.layout, &mut a.assets, &mut a.uses, &mut a.abytes, &mut prefix, &mut marks.lock().unwrap());
            } else {
                html_emit(&mut t, bits, below, &mut a.nodes, &mut a.attrs, &mut a.regions, &mut a.text, &mut a.pages, &mut a.ledger, &mut a.layout, &mut a.assets, &mut a.uses, &mut a.abytes, &mut prefix);
            }
            t
        })
    }

    // The same, by an `Output` value.
    pub fn serialize(&self, o: &Output) -> String {
        match o {
            Output::Json(j) => self.to_json(j),
            Output::Html(h) => self.to_html(h),
        }
    }

    // SPEC 3.9 / 10.11: the asset table, in admission order; empty unless `Options::assets` was on.
    pub fn assets(&self) -> Vec<Asset<'_>> {
        let n = self.with(|a| asset_count(&mut a.assets));
        (0..n).map(|id| Asset { m: self, id }).collect()
    }

    // The asset with this id, if there is one.
    pub fn asset(&self, id: i32) -> Option<Asset<'_>> {
        if id >= 0 && id < self.with(|a| asset_count(&mut a.assets)) { Some(Asset { m: self, id }) } else { None }
    }

    // The sidecar: every asset's (file name, media type, bytes), for the caller to write beside the HTML (`external`).
    pub fn asset_files(&self) -> Vec<AssetFile> {
        self.assets().iter().map(|a| AssetFile { name: a.name(), media_type: a.media_type(), bytes: a.bytes() }).collect()
    }
}

// ------------------------------------------------------------------ assets (P3.13, SPEC 10.11, D117)
//
// An asset is a picture the Model carries beside its tree: a `figure` or `seal` whose content is one image the document embeds
// (its original JPEG bytes, or its pixels as the canonical PNG). The bytes live in the Model (kin's `abytes`); `bytes()` copies
// them out (the arenas sit behind a lock, so a borrow cannot leave it). Nothing here exists unless `Options::assets` was on.

// One use of an asset: the node and the page region its pixels map to.
#[derive(Debug, Clone, PartialEq)]
pub struct AssetUse {
    pub node: i32,
    pub region: Region,
}

// One asset as a file for the caller to write beside the HTML: its name, media type and bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct AssetFile {
    pub name: String,
    pub media_type: String,
    pub bytes: Vec<u8>,
}

// An asset: a view of the Model's table (an index, like a `Node`).
#[derive(Clone, Copy)]
pub struct Asset<'a> {
    m: &'a Model,
    id: i32,
}

impl<'a> std::fmt::Debug for Asset<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Asset({} {})", self.id, self.name())
    }
}

impl<'a> Asset<'a> {
    // The asset's id: its index in `Model::assets()`, in admission order.
    pub fn id(&self) -> i32 {
        self.id
    }
    // The file name, `a<id>.jpg` or `a<id>.png`.
    pub fn name(&self) -> String {
        let jpg = self.m.with(|a| asset_type(&mut a.assets, self.id)) == amt_jpeg();
        format!("a{}.{}", self.id, if jpg { "jpg" } else { "png" })
    }
    // `image/jpeg` or `image/png`.
    pub fn media_type(&self) -> String {
        let mut s = String::new();
        amt_emit_name(&mut s, self.m.with(|a| asset_type(&mut a.assets, self.id)));
        s
    }
    // `embedded` or `decoded` (`cropped` and `rendered` arrive with the `figures` level).
    pub fn origin(&self) -> String {
        let mut s = String::new();
        ao_emit_name(&mut s, self.m.with(|a| asset_origin(&mut a.assets, self.id)));
        s
    }
    // What the pixels were before: `dct`, `flate`, `lzw`, `runlength`, `raw`, ...
    pub fn from(&self) -> String {
        let mut s = String::new();
        afm_emit_name(&mut s, self.m.with(|a| asset_from(&mut a.assets, self.id)));
        s
    }
    // The image XObject's object number, when it has one.
    pub fn object(&self) -> Option<i32> {
        let o = self.m.with(|a| asset_object(&mut a.assets, self.id));
        if o >= 0 { Some(o) } else { None }
    }
    // The SHA-256 of the encoded bytes, 64 lower-case hex digits.
    pub fn sha256(&self) -> String {
        self.m.with(|a| {
            let mut s = String::new();
            for i in 0..8 {
                s.push_str(&format!("{:08x}", asset_sha(&mut a.assets, self.id, i) as u32));
            }
            s
        })
    }
    pub fn width(&self) -> i32 {
        self.m.with(|a| asset_w(&mut a.assets, self.id))
    }
    pub fn height(&self) -> i32 {
        self.m.with(|a| asset_h(&mut a.assets, self.id))
    }
    // The render's resolution; only a rendered asset has one.
    pub fn dpi(&self) -> Option<i32> {
        let d = self.m.with(|a| asset_dpi(&mut a.assets, self.id));
        if d > 0 { Some(d) } else { None }
    }
    // `overlaid`, `clip-bbox`, `transformed`, `icc`, `scaled`, `text-overlap`.
    pub fn flags(&self) -> Vec<String> {
        let bits = self.m.with(|a| asset_flags(&mut a.assets, self.id));
        (0..6)
            .map(|b| 1 << b)
            .filter(|bit| bits & bit != 0)
            .map(|bit| {
                let mut s = String::new();
                afg_emit_name(&mut s, bit);
                s
            })
            .collect()
    }
    // Every node that shows it, with the page region its pixels map to.
    pub fn uses(&self) -> Vec<AssetUse> {
        self.m.with(|a| {
            let mut out = Vec::new();
            let mut u = asset_use_head(&mut a.assets, self.id);
            while u >= 0 {
                out.push(AssetUse {
                    node: use_node(&mut a.uses, u),
                    region: Region { page: use_page(&mut a.uses, u), x0: use_x0(&mut a.uses, u), y0: use_y0(&mut a.uses, u), x1: use_x1(&mut a.uses, u), y1: use_y1(&mut a.uses, u) },
                });
                u = use_next(&mut a.uses, u);
            }
            out
        })
    }
    // The encoded size in bytes (`bytes().len()` without the copy); the browser binding's (`host/wasm`), so unused natively.
    #[allow(dead_code)]
    pub(crate) fn len(&self) -> usize {
        self.m.with(|a| asset_blen(&mut a.assets, self.id)) as usize
    }
    // The encoded bytes (a copy: the Model's arenas sit behind a lock).
    pub fn bytes(&self) -> Vec<u8> {
        self.m.with(|a| {
            let (s, n) = (asset_bstart(&mut a.assets, self.id), asset_blen(&mut a.assets, self.id));
            a.abytes.0[s as usize..(s + n) as usize].to_vec()
        })
    }
}


// A node: the Model and an index. It borrows, it never copies.
#[derive(Clone, Copy)]
pub struct Node<'a> {
    m: &'a Model,
    n: i32,
}

impl<'a> std::fmt::Debug for Node<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Node({} {})", self.n, self.kind().name())
    }
}

impl<'a> Node<'a> {
    fn num(&self, f: impl FnOnce(&mut Cells, i32) -> i32) -> i32 {
        self.m.with(|a| f(&mut a.nodes, self.n))
    }

    // The node's index in the Model (kin's `node-*` accessors take it).
    pub fn index(&self) -> usize {
        self.n as usize
    }
    // The JSON `id`: the index. Inline nodes carry none in JSON (D052) but have an index here.
    pub fn id(&self) -> i32 {
        self.n
    }
    /// All metadata records for this node in insertion order.
    pub fn metadata(&self) -> Vec<interpretation::Annotations> {
        self.m.with(|a| interpretation::metadata(a, self.n))
    }
    pub fn kind(&self) -> Kind {
        Kind(self.num(|c, n| node_kind(c, n)))
    }
    // The confidence, 0..=1000, or -1 when the node has none.
    pub fn conf(&self) -> i32 {
        self.num(|c, n| node_conf(c, n))
    }
    // Provenance (SPEC 3.5), as the JSON `src` names, in kin's bit order.
    pub fn sources(&self) -> Vec<String> {
        let bits = self.num(|c, n| node_src(c, n));
        (0..9)
            .map(|b| 1 << b)
            .filter(|bit| bits & bit != 0)
            .map(|bit| {
                let mut s = String::new();
                sr_emit_name(&mut s, bit);
                s
            })
            .collect()
    }
    // Warning bits (SPEC 3.3), raw: kin's `fl-*`.
    pub fn flags(&self) -> i32 {
        self.num(|c, n| node_flags(c, n))
    }
    pub fn parent(&self) -> Option<Node<'a>> {
        let p = self.num(|c, n| node_parent(c, n));
        if p < 0 { None } else { Some(Node { m: self.m, n: p }) }
    }
    // Every child in document order: blocks and inlines alike (`inlines` and `blocks` split them).
    pub fn children(&self) -> Vec<Node<'a>> {
        let mut out = Vec::new();
        let mut c = self.num(|c, n| node_first_child(c, n));
        while c >= 0 {
            out.push(Node { m: self.m, n: c });
            c = self.m.with(|a| node_next(&mut a.nodes, c));
        }
        out
    }
    pub fn is_inline(&self) -> bool {
        self.m.with(|a| node_is_inline(&mut a.nodes, self.n)) == 1
    }
    pub fn inlines(&self) -> Vec<Node<'a>> {
        self.children().into_iter().filter(|c| c.is_inline()).collect()
    }
    pub fn blocks(&self) -> Vec<Node<'a>> {
        self.children().into_iter().filter(|c| !c.is_inline()).collect()
    }
    // The node's plain text: its own run when it has one, else (D052, as the JSON's `text`) the text of
    // its inline children, a line break as a newline, a span or link by descent. Empty for a node with neither.
    pub fn text(&self) -> String {
        let mut s = String::new();
        if self.num(|c, n| node_has_text(c, n)) == 1 {
            let (st, ln) = (self.num(|c, n| node_text_start(c, n)), self.num(|c, n| node_text_len(c, n)));
            return self.m.with(|a| text_of(&mut a.text, st, ln));
        }
        self.derive(&mut s);
        s
    }
    fn derive(&self, s: &mut String) {
        for c in self.children() {
            let k = c.kind();
            if k.0 == nk_linebreak() {
                s.push('\n');
            }
            if nk_is_inline(k.0) == 1 {
                if c.num(|x, n| node_has_text(x, n)) == 1 {
                    let (st, ln) = (c.num(|x, n| node_text_start(x, n)), c.num(|x, n| node_text_len(x, n)));
                    s.push_str(&self.m.with(|a| text_of(&mut a.text, st, ln)));
                }
                c.derive(s);
            }
        }
    }
    // The regions the node covers, one per page (or column fragment): centipoints.
    pub fn regions(&self) -> Vec<Region> {
        self.m.with(|a| {
            let mut out = Vec::new();
            let mut r = node_region_head(&mut a.nodes, self.n);
            for _ in 0..node_region_count(&mut a.nodes, self.n) {
                out.push(Region { page: region_page(&mut a.regions, r), x0: region_x0(&mut a.regions, r), y0: region_y0(&mut a.regions, r), x1: region_x1(&mut a.regions, r), y1: region_y1(&mut a.regions, r) });
                r = region_next(&mut a.regions, r);
            }
            out
        })
    }

    // The asset this `figure` or `seal` shows, if it has one (SPEC 10.11).
    pub fn asset(&self) -> Option<Asset<'a>> {
        match self.attr("asset") {
            Some(Attr::Int(id)) => self.m.asset(id),
            _ => None,
        }
    }
    // Why it has no asset (`withheld`, `part`, `vector`, `composite`, `colorspace`, `codec`, `render`, `too-large`,
    // `budget`), when `Options::assets` was on and it has none.
    pub fn noasset(&self) -> Option<String> {
        self.m.with(|a| {
            let at = attr_find(&mut a.attrs, node_attr_head(&mut a.nodes, self.n), fk_noasset());
            if at < 0 {
                return None;
            }
            let mut s = String::new();
            nz_emit_name(&mut s, attr_value(&mut a.attrs, at));
            Some(s)
        })
    }
    // An attribute by its JSON name (`level`, `align`, `locale`, ...), typed; None when absent.
    pub fn attr(&self, name: &str) -> Option<Attr> {
        if name == "metadata" { return None; }
        self.m.with(|a| {
            let mut at = node_attr_head(&mut a.nodes, self.n);
            while at >= 0 {
                let mut key = String::new();
                fk_emit_name(&mut key, attr_key(&mut a.attrs, at));
                if key == name {
                    let (v, l) = (attr_value(&mut a.attrs, at), attr_len(&mut a.attrs, at));
                    return Some(match attr_vkind(&mut a.attrs, at) {
                        k if k == av_text() => Attr::Text(text_of(&mut a.text, v, l)),
                        k if k == av_node() => Attr::Node(v),
                        k if k == av_bool() => Attr::Bool(v != 0),
                        _ => Attr::Int(v),
                    });
                }
                at = attr_next(&mut a.attrs, at);
            }
            None
        })
    }
}

// The document unit is kin too, and a panic in it is the Engine's named error, as in a page unit (P10.5, D386): a bug is `internal`, a kin limit
// breach is a `limit` error with its name, and neither is the embedder's panic. (`cargo test --lib`: the integration tests cannot reach it.)
#[cfg(test)]
mod finish_guard_tests {
    use super::*;

    #[test]
    fn a_panic_in_the_document_unit_is_the_engines_named_error() {
        std::panic::set_hook(Box::new(|_| {}));
        match finish_guarded(|| panic!("attempt to add with overflow")) {
            Outcome::Failed(Error::Internal(m)) => assert!(m.contains("overflow")),
            _ => panic!("a panic in the document unit is not an internal error"),
        }
        // a breach is a typed payload (kind, limit, actual): the bound in force is the override's, the name is kin's table's
        let breached = port::with_limits(&[(3, 10)], || {
            finish_guarded(|| {
                port::limit_breach(3, 11);
                Outcome::None
            })
        });
        match breached {
            Outcome::Failed(Error::Limit { name, limit, actual }) => assert_eq!((name.as_str(), limit, actual), ("objects", 10, 11)),
            _ => panic!("a limit breach in the document unit is not a named limit error"),
        }
        // the words of a message are nothing: a panic that only says so is `internal`
        match finish_guarded(|| panic!("the objects limit is 10 and this input reached 11. Raise it with EMON_LIMIT_OBJECTS")) {
            Outcome::Failed(Error::Internal(_)) => {}
            _ => panic!("a message is not a breach"),
        }
        assert!(matches!(finish_guarded(|| Outcome::None), Outcome::None));
    }
}

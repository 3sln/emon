// The Engine API's native tests (DEVLOG P1.10), run by `bb slice` (`kin/scripts/slice`) against the assembled
// crate (`kin/scripts/emon-rs-build`). They read fixtures from the repository's `test/`: a TEST may read files,
// the library may not (D058). What they hold:
//
//   * the three byte-source adapters (bytes, Read + Seek, spooled Read) give IDENTICAL JSON and HTML;
//   * a 512-byte ASYNC source (misses, fetch rounds, re-runs) gives the in-memory run's output, byte for byte,
//     over the slice's fixtures AND every PDF fixture of `test/pdf` (damaged, repaired, incremental,
//     encrypted ones included: an Err must be the same Err);
//   * D040's three encryption errors, distinct; a password opens what it opens, and equals the plain twin;
//   * the input-bytes limit is checked against the LENGTH before any byte is read; a source that lies
//     about its length is `source-changed`;
//   * several inputs as one document are refused, not approximated; `assets` (P3.13) is opt-in, a JPEG passes through, a
//     Flate image is a PNG, a codec image says why not, and a 512-byte async source gives the same files;
//   * record and replay; the walkable Model; and that the library names no filesystem;
//   * the Renderer port (P6.2, D127): a fake engine through `RenderFulfiller` and through the Engine's Config;
//   * the step-wise `Run` over a pushed cache (P9.3, D356): what the browser build does, an embedder that owns the loop, gives the
//     in-memory run's Model at every chunk size, and a failed read it reports ends the run with the source's error.
use emon::{Assets, ByteSource, Config, Engine, Error, HtmlOptions, Input, JsonOptions, Kind, Ocr, OcrPort, Options, SeekSource};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    match std::env::var("EMON_ROOT") {
        Ok(r) => PathBuf::from(r),
        Err(_) => Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(".."),
    }
}

fn read(rel: &str) -> Vec<u8> {
    let p = root().join(rel);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {}", p.display(), e))
}

const SLICE: [&str; 7] = ["h-plain", "h-keyword", "h-inverted-numbered", "h-numbered", "initial-image", "initial-vector", "furn-informative"];

fn synth(name: &str) -> Vec<u8> {
    read(&format!("test/corpus/synth/pdf/{}.pdf", name))
}

fn json(m: &emon::Model) -> String {
    m.to_json(&JsonOptions { pretty: true })
}

// a plain `Read`: no seek
struct Forward(Cursor<Vec<u8>>);
impl Read for Forward {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(b)
    }
}

fn async_engine(chunk: usize) -> Engine {
    Engine::new(Config { chunk_size: chunk, simulate_async: true, ..Config::default() })
}

#[test]
fn the_three_adapters_give_identical_json_and_html() {
    for name in SLICE {
        let bytes = synth(name);
        let e = Engine::new(Config::default());
        let o = Options::default();
        let by_bytes = e.convert(Input::bytes(bytes.clone()), &o).unwrap();
        let by_slice = e.convert(&bytes[..], &o).unwrap();
        let by_seek = e.convert(Input::seekable(Cursor::new(bytes.clone())).unwrap(), &o).unwrap();
        let by_spool = e.convert(Input::spooled(Forward(Cursor::new(bytes.clone())), 1 << 30).unwrap(), &o).unwrap();
        // a seekable source through a tiny SYNC cache: chunks filled inline, no miss ever
        let tiny = Engine::new(Config { chunk_size: 64, ..Config::default() });
        let by_chunks = tiny.convert(Input::new(SeekSource::new(Cursor::new(bytes.clone())).unwrap()), &o).unwrap();
        let want = json(&by_bytes);
        let want_html = by_bytes.to_html(&HtmlOptions::default());
        assert!(want.contains("\"paragraph\""), "{} has paragraphs", name);
        for (what, m) in [("slice", &by_slice), ("seek", &by_seek), ("spool", &by_spool), ("sync chunks", &by_chunks)] {
            assert_eq!(json(m), want, "{}: {} JSON", name, what);
            assert_eq!(m.to_html(&HtmlOptions::default()), want_html, "{}: {} HTML", name, what);
        }
    }
}

#[test]
fn a_512_byte_async_source_equals_the_in_memory_run_with_rounds_and_bytes_reported() {
    for name in SLICE {
        let bytes = synth(name);
        let o = Options::default();
        let (mem, ms) = Engine::new(Config::default()).convert_stats(Input::bytes(bytes.clone()), &o).unwrap();
        assert_eq!((ms.attempts, ms.fetch_rounds), (1, 0), "in memory: one attempt, no fetch");
        let (asy, st) = async_engine(512).convert_stats(Input::bytes(bytes.clone()), &o).unwrap();
        assert_eq!(json(&asy), json(&mem), "{}: JSON", name);
        assert_eq!(asy.to_html(&HtmlOptions::default()), mem.to_html(&HtmlOptions::default()), "{}: HTML", name);
        assert!(st.fetch_rounds >= 1 && st.attempts == st.fetch_rounds + 1, "{}: it missed and re-ran: {:?}", name, st);
        assert!(st.bytes_fetched <= bytes.len() as u64, "{}: never more than the input: {:?}", name, st);
        assert!(st.fetch_rounds <= 24, "{}: inside FETCH_ROUNDS", name);
        eprintln!("{}: {} bytes, {:?}", name, bytes.len(), st);
        // the same through a Read + Seek source
        let seek = async_engine(512).convert(Input::seekable(Cursor::new(bytes.clone())).unwrap(), &o).unwrap();
        assert_eq!(json(&seek), json(&mem), "{}: async over Read + Seek", name);
    }
}

fn result_of(e: &Engine, bytes: Vec<u8>, pw: Option<&str>) -> Result<String, String> {
    let mut input = Input::bytes(bytes);
    if let Some(p) = pw {
        input = input.with_password(p.as_bytes().to_vec());
    }
    match e.convert(input, &Options::default()) {
        Ok(m) => Ok(m.to_json(&JsonOptions::default())),
        Err(e) => Err(e.name()),
    }
}

#[test]
fn every_pdf_fixture_is_the_same_result_in_memory_and_from_a_512_byte_async_source() {
    let mem = Engine::new(Config::default());
    let asy = async_engine(512);
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in ["test/pdf", "test/pdf/p3", "test/content", "test/fuzz"] {
        if let Ok(rd) = std::fs::read_dir(root().join(dir)) {
            for f in rd.flatten() {
                if f.path().extension().map(|x| x == "pdf").unwrap_or(false) {
                    files.push(f.path());
                }
            }
        }
    }
    files.sort();
    assert!(files.len() > 60, "found the fixtures: {}", files.len());
    let (mut ok, mut err) = (0, 0);
    for f in &files {
        let b = std::fs::read(f).unwrap();
        let a = result_of(&mem, b.clone(), None);
        let c = result_of(&asy, b, None);
        assert_eq!(a, c, "{}: in memory and async 512", f.display());
        match a {
            Ok(_) => ok += 1,
            Err(_) => err += 1,
        }
    }
    eprintln!("{} fixtures: {} converted, {} refused with a named error, each the same both ways", files.len(), ok, err);
    assert!(ok > 20);
}

#[test]
fn encryption_errors_are_distinct_and_a_password_opens_what_it_opens() {
    let e = Engine::new(Config::default());
    let plain = result_of(&e, read("test/pdf/p3/plain.pdf"), None).unwrap();
    let locked = read("test/pdf/p3/crypt-aes-128-user.pdf");
    assert_eq!(result_of(&e, locked.clone(), None), Err("password-required".to_string()));
    assert_eq!(result_of(&e, locked.clone(), Some("wrong-password")), Err("password-incorrect".to_string()));
    assert_eq!(result_of(&e, locked.clone(), Some("user-secret")), Ok(plain.clone()), "the user password: the plain twin's Model");
    assert_eq!(result_of(&e, locked, Some("owner-secret")), Ok(plain.clone()), "the owner password too");
    assert_eq!(result_of(&e, read("test/pdf/p3/crypt-aes-128-empty.pdf"), None), Ok(plain), "the empty user password is tried by itself");
    assert_eq!(result_of(&e, read("test/pdf/p3/unsupported-pubsec.pdf"), None), Err("encryption-unsupported".to_string()));
    // and over an async source, the password never read from the file's chunks
    let asy = async_engine(512);
    assert_eq!(result_of(&asy, read("test/pdf/p3/crypt-aes-256-r6-user.pdf"), None), Err("password-required".to_string()));
    assert_eq!(result_of(&asy, read("test/pdf/p3/crypt-aes-256-r6-user.pdf"), Some("nope")), Err("password-incorrect".to_string()));
    // a password is never in the Debug of an Input
    assert!(!format!("{:?}", Input::bytes(vec![1]).with_password(b"hunter2".to_vec())).contains("hunter2"));
}

// A source that must not be read: a length check that happens first never reads it.
struct Unreadable(u64);
impl ByteSource for Unreadable {
    fn len(&self) -> u64 {
        self.0
    }
    fn read_at(&self, _off: u64, _buf: &mut [u8]) -> std::io::Result<usize> {
        panic!("a source over the input-bytes limit was read")
    }
}

// A source whose length says more than it has.
struct Liar(Vec<u8>, u64);
impl ByteSource for Liar {
    fn len(&self) -> u64 {
        self.1
    }
    fn read_at(&self, off: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        if off as usize >= self.0.len() {
            return Ok(0);
        }
        let n = std::cmp::min(buf.len(), self.0.len() - off as usize);
        buf[..n].copy_from_slice(&self.0[off as usize..off as usize + n]);
        Ok(n)
    }
}

#[test]
fn the_input_bytes_limit_is_checked_against_the_length_before_a_byte_is_read() {
    let e = Engine::new(Config { limits: vec![(0, 1000)], ..Config::default() });
    match e.convert(Input::new(Unreadable(5000)), &Options::default()) {
        Err(Error::Limit { name, limit, actual }) => assert_eq!((name.as_str(), limit, actual), ("input-bytes", 1000, 5000)),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // the default is SPEC 7.4's 1 GiB: a length above it is refused too
    match Engine::new(Config::default()).convert(Input::new(Unreadable(5 << 30)), &Options::default()) {
        Err(Error::Limit { name, .. }) => assert_eq!(name, "input-bytes"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // a spool that runs past its bound is the same named limit
    let big = Cursor::new(vec![0u8; 5000]);
    let err = Input::spooled(big, 1000).err().expect("refused");
    assert!(err.to_string().starts_with("input-bytes"));
    // a limit deeper in kin is named too (pages), and does not leak into the next conversion
    let few = Engine::new(Config { limits: vec![(8, 1)], ..Config::default() });
    match few.convert(Input::bytes(read("test/pdf/p3/plain.pdf")), &Options::default()) {
        Err(Error::Limit { name, .. }) => assert_eq!(name, "pages"),
        other => panic!("{:?}", other.map(|_| ())),
    }
    assert!(Engine::new(Config::default()).convert(Input::bytes(read("test/pdf/p3/plain.pdf")), &Options::default()).is_ok());
}

#[test]
fn a_source_that_gives_fewer_bytes_than_its_length_is_source_changed() {
    let b = synth("h-plain");
    for (name, e) in [("sync", Engine::new(Config { chunk_size: 4096, ..Config::default() })), ("async", async_engine(512))] {
        let r = e.convert(Input::new(Liar(b.clone(), b.len() as u64 + 10_000)), &Options::default());
        assert_eq!(r.err().map(|e| e.name()), Some("source-changed".to_string()), "{}", name);
    }
}

#[test]
fn what_is_not_implemented_is_refused() {
    let e = Engine::new(Config::default());
    let b = synth("h-plain");
    let r = e.convert(vec![Input::bytes(b.clone()), Input::bytes(b.clone())], &Options::default());
    assert_eq!(r.err().map(|e| e.name()), Some("unsupported".to_string()));
    assert_eq!(e.convert(Vec::<Input>::new(), &Options::default()).err().map(|e| e.name()), Some("no-input".to_string()));
    assert_eq!(e.convert(Input::bytes(read("test/pdf/notpdf.pdf")), &Options::default()).err().map(|e| e.name()), Some("unsupported-format".to_string()));
    // With no OCR port, both policies preserve the text layer.
    let always = e.convert(Input::bytes(b.clone()), &Options { ocr: 4, ..Options::default() }).unwrap();
    let never = e.convert(Input::bytes(b), &Options { ocr: 0, ..Options::default() }).unwrap();
    assert_eq!(json(&always), json(&never));
}

#[test]
fn intake_takes_any_number_of_inputs() {
    let e = Engine::new(Config::default());
    let v = e.intake(vec![Input::bytes(synth("h-plain")), Input::bytes(read("test/pdf/p3/crypt-aes-128-empty.pdf"))]).unwrap();
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].format, v[0].pages, v[0].encrypted), ("pdf", 2, false));
    assert_eq!((v[1].pages, v[1].encrypted), (3, true));
    let locked = e.intake(Input::bytes(read("test/pdf/p3/crypt-aes-128-user.pdf")));
    assert_eq!(locked.err().map(|e| e.name()), Some("password-required".to_string()));
    let m = e.convert(synth("h-plain"), &Options::default()).unwrap();
    assert_eq!((m.source().pages, m.source().encrypted), (2, false));
}

#[test]
fn record_and_replay_with_a_born_digital_page_asking_for_its_rasters() {
    let e = Engine::new(Config::default());
    let b = synth("h-plain");
    let (digital, skipped) = e.record(Input::bytes(b.clone()), &Options::default()).unwrap();
    assert!(skipped.entries.is_empty(), "healthy text needs no raster under the default");
    let always = Options { ocr: 4, ..Options::default() };
    let (m, t) = e.record(Input::bytes(b.clone()), &always).unwrap();
    assert_eq!(json(&digital), json(&m));
    // at level 4 a born-digital page asks for its two rasters, the page with its text and without it; with no Renderer
    // each is answered `unsupported` and transcribed (two pages, four entries, no bitmap), and nothing is OCR'd
    assert_eq!(t.entries.len(), 4);
    assert!(t.entries.iter().all(|x| x.bitmap.is_none()));
    // at level 0 it asks for nothing
    let (_, tn) = e.record(Input::bytes(b.clone()), &Options { ocr: 0, ..Options::default() }).unwrap();
    assert!(tn.entries.is_empty());
    assert_eq!(t.inputs, vec![(0, b.len() as i32)]);
    let r = e.replay(Input::bytes(b.clone()), &always, &t).unwrap();
    assert_eq!(json(&r), json(&m));
    // a transcript is of the input it was recorded from
    let other = synth("h-keyword");
    assert_eq!(e.replay(Input::bytes(other), &always, &t).err().map(|e| e.name()), Some("transcript-bad".to_string()));
}

#[test]
fn the_model_can_be_walked() {
    let e = Engine::new(Config::default());
    let m = e.convert(Input::bytes(synth("h-plain")), &Options { locale: Some("en-GB".to_string()), ..Options::default() }).unwrap();
    let root = m.root();
    assert_eq!(root.kind().name(), "document");
    assert_eq!(root.attr("locale"), Some(emon::Attr::Text("en-GB".to_string())));
    assert!(m.to_json(&JsonOptions::default()).contains("\"locale\":\"en-GB\""));
    // the title is a heading (the heading analysis, D172) at the head of a section of level 1
    let top = root.children();
    assert_eq!(top[0].kind().name(), "section");
    let sec = top[0].index();
    let kids = top[0].children();
    assert!(kids.len() > 2);
    assert_eq!(kids[0].kind().name(), "heading");
    assert_eq!(kids[0].text(), "Field Notes on Soil Moisture");
    assert_eq!(kids[0].sources(), vec!["text".to_string(), "infer".to_string()]);
    assert_eq!(kids[0].conf(), 500);
    assert_eq!(kids[0].parent().map(|p| p.index()), Some(sec));
    let regions = kids[0].regions();
    assert_eq!(regions.len(), 1);
    assert_eq!((regions[0].page, regions[0].x0, regions[0].y0), (1, 7200, 9781));
    let para = Kind::named("paragraph").unwrap();
    assert_eq!(Kind::named("nonsense"), None);
    let all = m.find(para);
    assert!(all.len() >= kids.iter().filter(|k| k.kind() == para).count());
    assert!(all.windows(2).all(|w| w[0].index() < w[1].index()), "document order");
    let pages = m.pages();
    assert_eq!(pages.len(), 2);
    assert_eq!((pages[0].number, pages[0].width, pages[0].height, pages[0].kind.as_str()), (1, 61200, 79200, "vector"));
    assert!(m.furniture().is_empty() && m.dropped().is_empty());
    // the walk and the JSON say the same text, paragraph by paragraph
    let texts: Vec<String> = kids.iter().filter(|k| k.kind() == para).map(|k| k.text()).collect();
    let js = m.to_json(&JsonOptions::default());
    for t in &texts {
        assert!(js.contains(&format!("\"text\":\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\""))), "JSON has {:?}", t);
    }
    // the keep-evidence option
    let ev = e.convert(Input::bytes(synth("h-plain")), &Options { keep_evidence: true, ..Options::default() }).unwrap();
    assert!(ev.evidence().unwrap().starts_with("{\"emon-evidence\""), "{:?}", &ev.evidence().unwrap()[..40]);
    assert!(m.evidence().is_none());
}

#[test]
fn mark_candidates_of_a_block_and_of_a_model() {
    use emon::{mark_candidates, MarkCandidate};

    let c = |start, length, text: &str| MarkCandidate { node_id: 7, start, length, text: text.into() };
    assert_eq!(
        mark_candidates(7, "Receipt Date: 27/11/2026  TOTAL (€) 6,60", &[8]),
        [c(0, 7, "Receipt"), c(8, 4, "Date"), c(26, 9, "TOTAL (€)")]
    );
    assert_eq!(mark_candidates(7, "Receipt Date", &[8, 8]), [c(0, 12, "Receipt Date")], "malformed breaks are ignored");
    let model = Engine::new(Config::default()).convert(Input::bytes(synth("initial-cjk")), &Options::default()).unwrap();
    let heading = model.find(Kind::named("heading").unwrap())[0];
    let candidates = model.mark_candidates();
    assert_eq!(candidates[0], MarkCandidate { node_id: heading.id(), start: 0, length: 5, text: "港町の一日".into() });
    let per_node: Vec<MarkCandidate> = ["heading", "paragraph", "cell"]
        .iter()
        .flat_map(|k| model.find(Kind::named(k).unwrap()))
        .flat_map(|n| mark_candidates(n.id(), &n.text(), &[]))
        .collect();
    assert_eq!(per_node.len(), candidates.len(), "a Model without layout breaks offers what its blocks offer");
}

#[test]
fn marking_a_live_model_preserves_the_source_and_validates_scalar_spans() {
    use emon::{Mark, MarkError};

    let options = Options { keep_evidence: true, ..Options::default() };
    let original = Engine::new(Config::default()).convert(Input::bytes(synth("initial-cjk")), &options).unwrap();
    let heading = original.find(Kind::named("heading").unwrap())[0];
    assert_eq!(heading.text(), "港町の一日");
    let first = Mark {
        node_id: heading.id(),
        start: 1,
        length: 1,
        tag: "initial".into(),
        source: "test/native.v1".into(),
        confidence: Some(1e-7),
    };
    let later = Mark { start: 4, tag: "last".into(), confidence: None, ..first.clone() };
    let overlapping = Mark { tag: "second".into(), confidence: Some(-0.0), ..first.clone() };

    assert!(matches!(original.with_marks(&[Mark { start: 5, ..first.clone() }]), Err(MarkError::InvalidSpan(_))));
    assert!(matches!(original.with_marks(&[Mark { node_id: 0, ..first.clone() }]), Err(MarkError::InvalidNode(0))));
    assert!(matches!(original.with_marks(&[Mark { source: "unsafe\nkey".into(), ..first.clone() }]), Err(MarkError::InvalidIdentifier)));
    assert!(matches!(original.with_marks(&[Mark { confidence: Some(f64::NAN), ..first.clone() }]), Err(MarkError::InvalidConfidence)));

    let json_options = JsonOptions::default();
    let html_options = HtmlOptions::default();
    let old_json = original.to_json(&json_options);
    let old_html = original.to_html(&html_options);
    let new_model = original.with_marks(&[later, first, overlapping]).unwrap();
    assert_eq!(new_model.source(), original.source());
    assert_eq!(new_model.evidence(), original.evidence());
    assert_eq!(new_model.find(Kind::named("heading").unwrap())[0].text(), heading.text());
    assert_eq!(original.to_json(&json_options), old_json);
    assert_eq!(original.to_html(&html_options), old_html);
    drop(original);

    let marked = new_model.to_json(&json_options);
    let tags: Vec<_> = ["initial", "second", "last"].into_iter().map(|tag| {
        marked.find(&format!("\"tag\":\"{}\"", tag)).unwrap()
    }).collect();
    assert!(tags.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(marked.contains("\"confidence\":0.0000001"));
    assert!(marked.contains("\"confidence\":0}"));
    assert!(new_model.to_html(&html_options).contains("data-emon-marks="));

    let cleared = new_model.with_marks(&[]).unwrap();
    assert_eq!(cleared.to_json(&json_options), old_json);
    assert_eq!(cleared.to_html(&html_options), old_html);
    assert_eq!(new_model.to_json(&json_options), marked);
}

#[test]
fn the_library_names_no_filesystem() {
    // D058: nothing under host/rust/src (the Engine, its sources, the loop, the ports) opens a file or names a path.
    // `tess.rs` (the Tesseract adapter's tessdata directory) and `testport.rs` (test support) are not the library.
    for f in ["lib.rs", "engine.rs", "source.rs", "plan.rs", "port.rs", "render.rs", "pdfium.rs"] {
        let text = String::from_utf8(read(&format!("host/rust/src/{}", f))).unwrap();
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            for bad in ["std::fs", "std::path", "Path", "File::open", "read_dir"] {
                assert!(!code.contains(bad), "{}:{} names `{}`: {}", f, i + 1, bad, line);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- raster intake
// (P6.1, D187-D190) An image input is read through the `ImageDecode` port: one `image` page per frame.

fn image(name: &str) -> Vec<u8> {
    read(&format!("test/image/{}", name))
}

#[test]
fn an_image_becomes_pages_and_a_multi_page_tiff_several() {
    let e = Engine::new(Config::default());
    let m = e.convert(Input::bytes(image("png-phys300.png")), &Options::default()).unwrap();
    let pages = m.pages();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].kind, "image");
    // 48 x 36 pixels at 300 dpi: 11.52 x 8.64 pt, in centipoints
    assert_eq!((pages[0].width, pages[0].height), (1152, 864));
    assert_eq!(m.source().format, "png");
    let j = m.to_json(&JsonOptions::default());
    assert!(j.contains("\"source\":{\"format\":\"png\",\"pages\":1}"), "{}", j);
    assert!(j.contains("\"dpi\":300,\"px\":[48,36]"), "{}", j);
    assert!(!j.contains("dpi-unknown"), "{}", j);
    // no stated resolution: read as 300 and flagged
    let m = e.convert(Input::bytes(image("png-rgb8.png")), &Options::default()).unwrap();
    assert!(m.to_json(&JsonOptions::default()).contains("dpi-unknown"));
    // a multi-page TIFF: three frames of three sizes, in order
    let m = e.convert(Input::bytes(image("tiff-multi3-rgb-lzw.tif")), &Options::default()).unwrap();
    let px: Vec<(i32, i32)> = m.pages().iter().map(|p| (p.width, p.height)).collect();
    assert_eq!(px, vec![(1152, 864), (960, 720), (792, 600)]);
    assert_eq!(m.pages().iter().map(|p| p.number).collect::<Vec<_>>(), vec![1, 2, 3]);
    // with no Ocr port an image page has no text: the body is the page milestones the paragraph stage writes between pages (P6.5)
    assert!(m.root().children().iter().all(|n| n.kind().name() == "break"));
}

#[test]
fn stage_zero_of_an_image_reads_no_pixels() {
    let e = Engine::new(Config::default());
    let v = e.intake(vec![Input::bytes(image("tiff-multi3-g4.tif")), Input::bytes(image("jpeg-420.jpg")), Input::bytes(synth("h-plain"))]).unwrap();
    assert_eq!((v[0].format, v[0].pages), ("tiff", 3));
    assert_eq!((v[1].format, v[1].pages), ("jpeg", 1));
    assert_eq!((v[2].format, v[2].pages), ("pdf", 2));
}

#[test]
fn separate_image_sources_make_one_document() {
    let bytes = || Input::images([
        Input::bytes(image("png-phys300.png")),
        Input::bytes(image("jpeg-420.jpg")),
    ]).unwrap();
    let engine = Engine::new(Config::default());
    let intake = engine.intake(bytes()).unwrap();
    assert_eq!((intake[0].format, intake[0].pages), ("images", 2));
    let model = engine.convert(bytes(), &Options::default()).unwrap();
    assert_eq!(model.pages().iter().map(|page| page.number).collect::<Vec<_>>(), vec![1, 2]);
    let streamed = async_engine(512).convert(bytes(), &Options::default()).unwrap();
    assert_eq!(json(&model), json(&streamed));
    let multi_frame = Input::images([Input::bytes(image("tiff-multi3-rgb-lzw.tif"))]).unwrap();
    assert!(engine.convert(multi_frame, &Options::default()).is_err());
}

#[test]
fn an_image_records_its_pixels_and_replays_without_a_codec() {
    let e = Engine::new(Config::default());
    let o = Options::default();
    let (m, t) = e.record(Input::bytes(image("tiff-multi3-gray-none.tif")), &o).unwrap();
    // the document pass asks each frame's HEADER (frame 0 first, then frames 1 and 2 together: rounds 0 and 1, no pixels),
    // then each frame is its own page unit (P7.U, D207): its decode (round 0, the bitmap kept) and its OCR (round 1: no Ocr
    // port is configured, so it is answered `unsupported`, P6.5, D211)
    assert_eq!(t.entries.len(), 9);
    assert_eq!(t.entries.iter().map(|x| x.round).collect::<Vec<_>>(), vec![0, 1, 1, 0, 1, 0, 1, 0, 1]);
    assert_eq!(t.entries.iter().map(|x| x.req[1]).collect::<Vec<_>>(), vec![2, 2, 2, 2, 3, 2, 3, 2, 3]);
    assert_eq!(t.entries.iter().map(|x| x.req[2]).collect::<Vec<_>>(), vec![1, 2, 3, 260, 272, 516, 528, 772, 784]);
    assert!(t.entries.iter().filter(|x| x.req[1] == 2 && x.req[7] >= 0).all(|x| x.bitmap.is_some()));
    assert!(t.entries.iter().filter(|x| x.req[1] == 2 && x.req[7] < 0).all(|x| x.bitmap.is_none()));
    assert!(t.entries.iter().filter(|x| x.req[1] == 3).all(|x| x.bitmap.is_none() && x.ans[3] == 2));
    // the transcript's files survive a round trip (the pixels as canonical PNG), and replaying them gives the same Model
    let files: std::collections::BTreeMap<String, Vec<u8>> = t.to_files().into_iter().collect();
    let t2 = emon::Transcript::from_files(&files).unwrap();
    let r = e.replay(Input::bytes(image("tiff-multi3-gray-none.tif")), &o, &t2).unwrap();
    assert_eq!(json(&m), json(&r));
    // a replay of another image misses: the request is not in the transcript
    let miss = e.replay(Input::bytes(image("tiff-multi3-rgb-lzw.tif")), &o, &t2);
    assert!(miss.is_err());
    // a plain conversion keeps no pixels, and says the same thing
    assert_eq!(json(&e.convert(Input::bytes(image("tiff-multi3-gray-none.tif")), &o).unwrap()), json(&m));
}

// ------------------------------------------------------------------------------------- OCR (P6.5, D211-D216)
//
// A FAKE `Ocr` port: it answers every request with the word `Hello` in one line, through the same kin builders a real engine's
// adapter uses, so the whole path (the request kin builds, the answer kin reads, the evidence, the pipeline's lines, the Model's
// provenance) runs without Tesseract. What the real engine does to a real page is `bb ocr` (a replayed transcript) and `bb ocr-live`.
struct FakeOcr;
impl Ocr for FakeOcr {
    fn fulfil(&self, req: &emon::plan::Request, _bm: &emon::plan::Bitmaps, _keep: bool) -> Result<emon::plan::Answer, emon::plan::PlanError> {
        use emon::emon::oil;
        let mut c = emon::port::Cells::new();
        let at = oil::oil_tess_begin(&mut c, req.id(), 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0);
        oil::oil_tess_block(&mut c, at, 10, 10, 100, 30, -1, 0, 0, 0, 0);
        oil::oil_line(&mut c, at, 10, 10, 100, 30, 0, 1, -1, 0, 10, 35, 110, 35, -1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        let w = oil::oil_word(&mut c, at, 10, 10, 100, 30, 0, 900, 0, 0, -1, 1);
        for ch in "Hello".chars() {
            oil::oil_word_cp(&mut c, at, w, ch as i32);
        }
        oil::oil_end(&mut c, at);
        let rec = (0..emon::port::cells_len(&c)).map(|i| emon::port::cells_at(&c, i)).collect();
        Ok(emon::plan::Answer { rec, bitmap: None })
    }
    fn producer(&self) -> Vec<(String, String)> {
        vec![("engine".to_string(), "fake".to_string())]
    }
}

// Keep the scan fixed and supply controlled OCR boxes, including two large
// horizontal overlays crossing several normal lines. No external OCR needed.
#[test]
fn repeated_ocr_overlays_leave_body_text_and_raw_observations_intact() {
    struct Overlay;
    impl Ocr for Overlay {
        fn fulfil(&self, req: &emon::plan::Request, _bm: &emon::plan::Bitmaps, _keep: bool) -> Result<emon::plan::Answer, emon::plan::PlanError> {
            use emon::emon::oil;
            let mut c = emon::port::Cells::new();
            let at = oil::oil_tess_begin(&mut c, req.id(), 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0);
            oil::oil_tess_block(&mut c, at, 100, 200, 600, 900, -1, 0, 0, 0, 0);
            let lines = [("Alpha", 300, 24), ("Bravo", 350, 24), ("Charlie", 400, 24),
                         ("Delta", 650, 24), ("Echo", 700, 24), ("Foxtrot", 750, 24),
                         ("DRAFT", 285, 160), ("DRAFT", 635, 160)];
            for &(_, y, h) in &lines {
                let w = if h > 100 { 500 } else { 120 };
                oil::oil_line(&mut c, at, 150, y, w, h, 0, 1, -1, 0, 150, y+h, 150+w, y+h, -1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            }
            for (i, &(text, y, h)) in lines.iter().enumerate() {
                let w = oil::oil_word(&mut c, at, 150, y, if h > 100 { 500 } else { 120 }, h, i as i32, 950, 0, 0, -1, 1);
                for ch in text.chars() { oil::oil_word_cp(&mut c, at, w, ch as i32); }
            }
            oil::oil_end(&mut c, at);
            let rec = (0..emon::port::cells_len(&c)).map(|i| emon::port::cells_at(&c, i)).collect();
            Ok(emon::plan::Answer { rec, bitmap: None })
        }
        fn producer(&self) -> Vec<(String, String)> { vec![("engine".into(), "overlay".into())] }
    }
    let e = Engine::new(Config { ocr: Some(OcrPort(std::sync::Arc::new(Overlay))), ..Config::default() });
    let input = read("test/fusion/graphics/scan--table-simple-ruled/bitmap-0000.png");
    let reading = e.recognize(Input::bytes(input), &Options::default()).unwrap();
    let id = (0..reading.word_count()).find(|&i| reading.word_text(i).as_deref()==Some("DRAFT")).unwrap();
    let layout = reading.reconstruct().unwrap();
    assert_eq!(layout.word_text(id).as_deref(), Some("DRAFT"));
    let html = layout.model.to_html(&HtmlOptions::default());
    for word in ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot"] {
        assert!(html.contains(word), "{}", html);
    }
    assert!(!html.contains("DRAFT"), "{}", html);
    let j = json(&layout.model);
    assert!(j.contains("watermark") && j.contains("Alpha") && j.contains("Foxtrot"), "{}", j);
}

fn with_ocr() -> Engine {
    Engine::new(Config { ocr: Some(OcrPort(std::sync::Arc::new(FakeOcr))), ..Config::default() })
}

#[test]
fn an_image_is_read_by_the_ocr_port_and_its_transcript_replays_without_it() {
    let bytes = image("png-phys300.png");
    let o = Options::default();
    let (m, t) = with_ocr().record(Input::bytes(bytes.clone()), &o).unwrap();
    let j = json(&m);
    assert!(j.contains("\"text\": \"Hello\""), "{}", j);
    assert!(j.contains("\"ocr\": 2"), "settings.ocr is written when OCR gave the text: {}", j);
    assert!(j.contains("\"ocr\"") && j.contains("\"ocr-only\""), "{}", j);
    assert_eq!(m.pages()[0].kind, "image");
    // the header, then the page unit's decode and ocr (D564: the fake engine reads one word of a tiny raster, which the unit reads again enlarged, and
    // the unsure line again alone: three readings); the transcript says whose engine answered
    assert_eq!(t.entries.iter().map(|x| x.req[1]).collect::<Vec<_>>(), vec![2, 2, 3, 3, 3]);
    assert_eq!(t.producer, vec![("engine".to_string(), "fake".to_string())]);
    // a replay needs no port, and gives the same Model; the files of the transcript survive a round trip
    let files: std::collections::BTreeMap<String, Vec<u8>> = t.to_files().into_iter().collect();
    assert!(String::from_utf8_lossy(&files["transcript.edn"]).contains(":producer {:engine \"fake\"}"));
    let t2 = emon::Transcript::from_files(&files).unwrap();
    assert_eq!(t2.producer, t.producer);
    let r = Engine::new(Config::default()).replay(Input::bytes(bytes.clone()), &o, &t2).unwrap();
    assert_eq!(json(&r), j);
    // `never` asks for nothing: no OCR request, no text and no setting
    let (m_never, t_never) = with_ocr().record(Input::bytes(bytes.clone()), &Options { ocr: 0, ..Options::default() }).unwrap();
    assert_eq!(t_never.entries.iter().map(|x| x.req[1]).collect::<Vec<_>>(), vec![2, 2]);
    assert!(!json(&m_never).contains("Hello") && !json(&m_never).contains("\"ocr\""));
    // with no port the request is answered `unsupported` and the page has no text, as before OCR existed
    let m_none = Engine::new(Config::default()).convert(Input::bytes(bytes), &o).unwrap();
    assert_eq!(json(&m_none), json(&m_never));
}

#[test]
fn a_scanned_pdf_page_is_ocred_and_a_born_digital_one_keeps_its_text_layer() {
    let scan = read("test/corpus/synth/scan/h-keyword.pdf");
    let o = Options::default();
    let (m, t) = with_ocr().record(Input::bytes(scan.clone()), &o).unwrap();
    // Decode, then the discovery pass. The fake OCR reads only Hello, so traced
    // ink elsewhere on this real scan now asks for bounded line crops (D670).
    let kinds: Vec<_> = t.entries.iter().map(|x| (x.round, x.req[1])).collect();
    assert_eq!(&kinds[..2], &[(0, 2), (1, 3)]);
    assert!(kinds.len() <= 18, "at most sixteen missing-line retries");
    for entry in &t.entries[2..] {
        assert_eq!((entry.round, entry.req[1], entry.req[4]), (2, 3, 7));
        assert!(entry.req[8] > 0 && entry.req[9] > 0, "a nonempty crop");
    }
    assert_eq!(t.entries[0].req[6], 1, "the DCT filter");
    assert!(t.entries[0].bitmap.is_some(), "an engine will read the pixels, so the transcript keeps them");
    let j = json(&m);
    assert!(j.contains("\"kind\": \"scanned\"") && j.contains("Hello"), "{}", j);
    // a replay needs no port
    let files: std::collections::BTreeMap<String, Vec<u8>> = t.to_files().into_iter().collect();
    let t2 = emon::Transcript::from_files(&files).unwrap();
    assert_eq!(json(&Engine::new(Config::default()).replay(Input::bytes(scan.clone()), &o, &t2).unwrap()), j);
    // no port: the page is there and has no text, and the Model says nothing about OCR
    let none = json(&Engine::new(Config::default()).convert(Input::bytes(scan), &o).unwrap());
    assert!(!none.contains("Hello") && !none.contains("\"ocr\"") && none.contains("\"kind\": \"vector\""), "{}", none);
    // The default should skip healthy text even with an OCR port installed.
    let born = synth("h-plain");
    let (mb, tb) = with_ocr().record(Input::bytes(born.clone()), &o).unwrap();
    assert!(tb.entries.is_empty(), "healthy text should need no render or OCR at the default effort");
    assert_eq!(json(&mb), json(&Engine::new(Config::default()).convert(Input::bytes(born), &o).unwrap()));
}

#[test]
fn an_image_through_a_source_that_misses_is_the_in_memory_one() {
    for name in ["png-rgba8.png", "jpeg-444.jpg", "tiff-multi3-g4.tif", "tiff-tiled16.tif"] {
        let bytes = image(name);
        let a = Engine::new(Config::default()).convert(Input::bytes(bytes.clone()), &Options::default()).unwrap();
        let b = async_engine(64).convert(Input::bytes(bytes), &Options::default()).unwrap();
        assert_eq!(json(&a), json(&b), "{}", name);
    }
}

#[test]
fn an_image_that_cannot_be_read_is_refused_by_name() {
    let e = Engine::new(Config::default());
    let name = |f: &str| e.convert(Input::bytes(image(f)), &Options::default()).err().map(|e| e.name());
    assert_eq!(name("tiff-jpeg.tif"), Some("unsupported-image".to_string()));
    assert_eq!(name("jpeg-cmyk.jpg"), Some("unsupported-image".to_string()));
    assert_eq!(name("png-truncated.png"), Some("undecodable".to_string()));
    assert_eq!(name("tiff-truncated.tif"), Some("undecodable".to_string()));
    // the pixels bound is a named limit, checked from the header before a pixel is decoded
    let small = Engine::new(Config { limits: vec![(9, 1000)], ..Config::default() });
    let r = small.convert(Input::bytes(image("png-rgb8.png")), &Options::default());
    assert_eq!(r.err().map(|e| e.name()), Some("pixels".to_string()));
}

// ------------------------------------------------------------------ the Renderer port (P6.2, D127)

use emon::plan::{Fulfiller, Request};
use emon::{Clip, RenderError, RenderFulfiller, RenderInput, RenderRequest, Renderer};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

// A fake engine: a 20 x 30 RGB page whose pixel (x, y) is a function of x, y, the layer and the first byte
// of the input it READ through the byte source; layer 3 is unsupported, page 9 is not there. It counts calls.
#[derive(Debug, Default)]
struct Fake {
    calls: AtomicUsize,
    saw_clip: AtomicUsize,
}
impl Renderer for Fake {
    fn render(&self, input: &dyn ByteSource, _pw: Option<&[u8]>, req: &RenderRequest) -> Result<emon::port::Bitmap, RenderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if req.clip.is_some() {
            self.saw_clip.fetch_add(1, Ordering::SeqCst);
        }
        if req.layer == 3 {
            return Err(RenderError::Unsupported("no watermark layer".to_string()));
        }
        if req.page == 9 {
            return Err(RenderError::Failed("no such page".to_string()));
        }
        let mut first = [0u8; 1];
        assert_eq!(input.read_at(0, &mut first).unwrap(), 1);
        let mut px = Vec::new();
        for y in 0..30u32 {
            for x in 0..20u32 {
                let v = (x * 7 + y * 3 + req.layer as u32 * 50 + first[0] as u32) as u8;
                px.extend_from_slice(&[v, v ^ 0x55, 255 - v]);
            }
        }
        Ok(emon::port::Bitmap::from_bytes(20, 30, 3, &px))
    }
}

fn ask(f: &mut RenderFulfiller, rec: Vec<i32>) -> emon::plan::Answer {
    let r = Request::new(rec);
    f.start(&r, &Default::default()).unwrap();
    f.next().unwrap()
}

#[test]
fn a_render_fulfiller_answers_renders_and_crops_and_failures_as_records() {
    let fake = Arc::new(Fake::default());
    let pdf = synth("h-plain");
    let mut f = RenderFulfiller::new(fake.clone(), vec![RenderInput { source: Arc::new(pdf.clone()), password: None }]);
    // render: [len kind id input page dpi layer]; the answer is [len kind id status w h channels dpi]
    let a = ask(&mut f, vec![7, 1, 1, 0, 0, 72, 0]);
    assert_eq!(a.rec, vec![8, 1, 1, 0, 20, 30, 3, 72]);
    let whole = a.bitmap.clone().unwrap();
    // a crop of the same page: answered with a crop record, the very pixels of the cut, from ONE engine call
    let c = ask(&mut f, vec![11, 5, 2, 0, 0, 72, 0, 4, 5, 8, 9]);
    assert_eq!(c.rec, vec![8, 5, 2, 0, 8, 9, 3, 72]);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "a page and its crops are rendered once");
    assert_eq!(fake.saw_clip.load(Ordering::SeqCst), 0, "an engine without exact crops is never handed a clip");
    let cut = emon::render::cut(&whole, Clip { x: 4, y: 5, w: 8, h: 9 }).unwrap();
    assert_eq!(c.bitmap.unwrap().to_bytes(), cut.to_bytes());
    let wb = whole.to_bytes();
    assert_eq!(&cut.to_bytes()[..3], &wb[(5 * 20 + 4) * 3..(5 * 20 + 4) * 3 + 3]);
    // another layer is another render, and the input was READ through the source (its first byte is in the pixels)
    let l1 = ask(&mut f, vec![7, 1, 3, 0, 0, 72, 1]);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 2);
    assert_ne!(l1.bitmap.unwrap().to_bytes(), wb);
    assert_eq!(wb[0], pdf[0], "pixel (0,0) of layer 0 is the input's first byte");
    // failures are answers: header and status only, and no bitmap
    let un = ask(&mut f, vec![7, 1, 4, 0, 0, 72, 3]);
    assert_eq!((un.rec.clone(), un.bitmap.is_none()), (vec![4, 1, 4, 2], true));
    let nopage = ask(&mut f, vec![7, 1, 5, 0, 9, 72, 0]);
    assert_eq!(nopage.rec, vec![4, 1, 5, 1]);
    let outside = ask(&mut f, vec![11, 5, 6, 0, 0, 72, 0, 15, 0, 10, 10]);
    assert_eq!((outside.rec, outside.bitmap.is_none()), (vec![4, 5, 6, 1], true));
    let unsupported_crop = ask(&mut f, vec![11, 5, 7, 0, 0, 72, 3, 0, 0, 1, 1]);
    assert_eq!(unsupported_crop.rec, vec![4, 5, 7, 2]);
    // a request for an input the run does not have, or a malformed one, is the loop's error and not an answer
    let bad_input = Request::new(vec![7, 1, 8, 4, 0, 72, 0]);
    f.start(&bad_input, &Default::default()).unwrap();
    assert!(matches!(f.next(), Err(emon::plan::PlanError::Fulfil(_))));
    let short = Request::new(vec![6, 1, 9, 0, 0, 72]);
    f.start(&short, &Default::default()).unwrap();
    assert!(matches!(f.next(), Err(emon::plan::PlanError::Fulfil(_))));
}

#[cfg(pdfium)]
#[test]
fn pdfium_ocr_rasters_match_the_clean_page_for_both_kinds_of_watermark() {
    let engine = Engine::new(Config { renderer: Some(Arc::new(emon::pdfium::Pdfium::new())), ..Config::default() });
    let render = |bytes| {
        let (_, trace) = engine.record(Input::bytes(bytes), &Options::default()).unwrap();
        let rasters: Vec<_> = trace.entries.iter().filter_map(|entry| entry.bitmap.as_ref().map(|b| b.to_bytes())).collect();
        assert_eq!(rasters.len(), 2);
        rasters
    };
    let front = read("test/render/watermark.pdf");
    let start = front.windows(14).position(|s| s == b"/OC /Layer BDC").unwrap();
    let end = front.windows(3).position(|s| s == b"EMC").unwrap() + 3;
    let mut clean = front.clone();
    clean[start..end].fill(b' ');
    let mut form = clean.clone();
    form[start..start+6].copy_from_slice(b"/Fm Do");
    let mut ordinary = front.clone();
    let pos = ordinary.windows(9).position(|s| s == b"Watermark").unwrap();
    ordinary[pos..pos+9].copy_from_slice(b"Inventory");
    let expected = render(clean);
    assert!(render(front) == expected);
    assert!(render(form) == expected);
    assert!(render(ordinary)[0] != expected[0]);
}

// Read the same PDF as the renderer, using deliberately unaligned chunks.
// The watermark view must neither move the xref nor change any other object.
#[test]
fn ocr_renderer_sees_only_confirmed_groups_disabled_and_retries_the_original() {
    #[derive(Debug)]
    struct Probe {
        original: Vec<u8>,
        filtered: Vec<u8>,
        seen: AtomicUsize,
        retries: AtomicUsize,
    }
    impl Renderer for Probe {
        fn layers(&self) -> u32 { 7 }
        fn render(&self, file: &dyn ByteSource, _: Option<&[u8]>, req: &RenderRequest) -> Result<emon::port::Bitmap, RenderError> {
            let mut bytes = vec![0; file.len() as usize];
            for (i, part) in bytes.chunks_mut(7).enumerate() {
                assert_eq!(file.read_at((i * 7) as u64, part).unwrap(), part.len());
            }
            if bytes != self.original {
                assert_eq!(bytes, self.filtered);
                self.seen.fetch_or(1 << req.layer, Ordering::SeqCst);
                return Err(RenderError::Failed("simulated renderer failure".into()));
            }
            self.retries.fetch_or(1 << req.layer, Ordering::SeqCst);
            Ok(emon::port::Bitmap::new(20, 30, 3))
        }
    }
    for (name, expected) in [("Watermark", 3), ("Inventory", 0)] {
        let mut bytes = read("test/render/watermark.pdf");
        let start = bytes.windows(9).position(|s| s == b"Watermark").unwrap();
        bytes[start..start+9].copy_from_slice(name.as_bytes());
        let mut filtered = bytes.clone();
        let dict = b"<< /Type /OCG /Name";
        let offset = bytes.windows(dict.len()).position(|s| s == dict).unwrap();
        let len = bytes[offset..].windows(7).position(|s| s == b"\nendobj").unwrap();
        let off = b"<</Type/OCG/Usage<</View<</ViewState/OFF>>>>>>";
        filtered[offset..offset+len].fill(b' ');
        filtered[offset..offset+off.len()].copy_from_slice(off);
        let probe = Arc::new(Probe { original: bytes.clone(), filtered, seen: AtomicUsize::new(0), retries: AtomicUsize::new(0) });
        let engine = Engine::new(Config { renderer: Some(probe.clone()), parallel: 2, ..Config::default() });
        let model = engine.convert(Input::bytes(bytes), &Options { ocr: 4, ..Options::default() }).unwrap();
        assert_eq!(probe.seen.load(Ordering::SeqCst), expected);
        assert_eq!(probe.retries.load(Ordering::SeqCst), 3);
        assert_eq!(model.to_html(&HtmlOptions::default()).contains("BAD12345"), expected == 0);
    }
}

#[test]
fn an_engine_with_a_renderer_is_the_same_engine_and_a_born_digital_page_is_rendered_twice() {
    // The Engine's port set (D127): `render` and `crop` go to Config.renderer. At level 4 (P7.S) a born-digital page asks for its two
    // rasters, so the renderer is called twice a page; with no OCR engine there is nothing to fuse and the Model is byte-for-byte the one of
    // an Engine with no renderer.
    let fake = Arc::new(Fake::default());
    let with = Engine::new(Config { renderer: Some(fake.clone()), ..Config::default() });
    let without = Engine::new(Config::default());
    for name in SLICE {
        let bytes = synth(name);
        let a = with.convert(Input::bytes(bytes.clone()), &Options { ocr: 4, ..Options::default() }).unwrap();
        let b = without.convert(Input::bytes(bytes), &Options { ocr: 4, ..Options::default() }).unwrap();
        assert_eq!(json(&a), json(&b), "{}", name);
    }
    let n = fake.calls.load(Ordering::SeqCst);
    assert!(n > 0 && n % 2 == 0, "the renderer was called {} times: two rasters a born-digital page", n);
}

// ---------------------------------------------------------------------------- assets (P3.13, SPEC 10.11, D117)

#[test]
fn assets_are_opt_in_and_a_jpeg_passes_through_and_a_flate_image_becomes_a_png() {
    let e = Engine::new(Config::default());
    let figure = Kind::named("figure").unwrap();
    // off: no assets and nothing about them in the JSON; the figure is there all the same (P8.1: a placeholder at every level)
    let off = e.convert(Input::bytes(read("test/assets/dct-rgb.pdf")), &Options::default()).unwrap();
    assert!(off.assets().is_empty() && off.find(figure).len() == 1);
    assert!(!json(&off).contains("\"assets\"") && !off.to_html(&HtmlOptions::default()).contains("<img"));
    // a DCT image: its own bytes, a JPEG
    let o = Options { assets: Assets::Images, ..Options::default() };
    let m = e.convert(Input::bytes(read("test/assets/dct-rgb.pdf")), &o).unwrap();
    let a = m.assets();
    assert_eq!(a.len(), 1);
    let a0 = a[0];
    assert_eq!((a0.id(), a0.name().as_str(), a0.media_type().as_str(), a0.origin().as_str(), a0.from().as_str()), (0, "a0.jpg", "image/jpeg", "embedded", "dct"));
    assert_eq!((a0.width(), a0.height(), a0.uses().len(), a0.sha256().len()), (24, 16, 1, 64));
    assert_eq!(&a0.bytes()[..2], &[0xFF, 0xD8]);
    let figs = m.find(figure);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].asset().map(|x| x.id()), Some(0));
    assert_eq!(a0.uses()[0].node, figs[0].id());
    assert_eq!(m.asset_files()[0].name, "a0.jpg");
    // the HTML in the three modes
    let h = |a, p: &str| m.to_html(&HtmlOptions { assets: a, asset_prefix: p.to_string(), ..HtmlOptions::default() });
    assert!(h(emon::HtmlAssets::Inline, "").contains("<img src=\"data:image/jpeg;base64,/9j/"));
    assert!(h(emon::HtmlAssets::External, "img/").contains("<img src=\"img/a0.jpg\""));
    assert!(!h(emon::HtmlAssets::Omit, "").contains("<img"));
    // a Flate image is a canonical PNG, decoded
    let p = e.convert(Input::bytes(read("test/assets/flate-rgb8.pdf")), &o).unwrap();
    let pa = p.assets();
    assert_eq!((pa[0].media_type().as_str(), pa[0].origin().as_str(), pa[0].from().as_str()), ("image/png", "decoded", "flate"));
    assert_eq!(&pa[0].bytes()[..4], &[0x89, 0x50, 0x4E, 0x47]);
    // an image no browser can be relied on to show says why not
    let c = e.convert(Input::bytes(read("test/assets/jpx.pdf")), &o).unwrap();
    assert!(c.assets().is_empty());
    assert_eq!(c.find(figure)[0].noasset().as_deref(), Some("codec"));
    // `figures` keeps an image that is whole and alone as it is (P8.5): the same asset as `images`, the header's level apart
    let f = e.convert(Input::bytes(read("test/assets/dct-rgb.pdf")), &Options { assets: Assets::Figures, ..Options::default() }).unwrap();
    assert_eq!(json(&f), json(&m).replace("\"assets\": \"images\"", "\"assets\": \"figures\""));
    // a document with no image: the table is there and empty
    let n = e.convert(Input::bytes(synth("h-plain")), &o).unwrap();
    assert!(n.assets().is_empty() && json(&n).contains("\"assets\": []"));
}

// A Letter page's renderer for the level `figures` (P8.5, D351): the whole page is floor(612 d / 72 + 1/2) by floor(792 d / 72 + 1/2)
// RGB pixels at d dpi, pixel (x, y) a function of x and y alone, so that a crop's pixels are known without a rasteriser.
#[derive(Debug, Default)]
struct LetterPage {
    calls: AtomicUsize,
}
fn letter_px(x: u32, y: u32) -> [u8; 3] {
    [(x * 7 + y * 13) as u8, (x ^ y) as u8, ((x + y) * 3) as u8]
}
impl Renderer for LetterPage {
    fn render(&self, _input: &dyn ByteSource, _pw: Option<&[u8]>, req: &RenderRequest) -> Result<emon::port::Bitmap, RenderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(req.layer, 0, "a figure is rendered with its text");
        let d = req.dpi as u32;
        let (w, h) = ((1224 * d + 72) / 144, (1584 * d + 72) / 144);
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(&letter_px(x, y));
            }
        }
        Ok(emon::port::Bitmap::from_bytes(w as i32, h as i32, 3, &px))
    }
}

#[test]
fn at_figures_a_vector_figure_is_a_crop_of_the_page_and_replays_without_a_renderer() {
    // fig-vector-chart: a bar chart and a diagram, vector art with no image under either: both are rendered. The record, the replay
    // and the run with no renderer agree where they can (D351): the replay is the live run to the byte, and without a renderer a
    // figure says `render`.
    let fake = Arc::new(LetterPage::default());
    let live = Engine::new(Config { renderer: Some(fake.clone()), ..Config::default() });
    // (`ocr: 0`: at level 4 a born-digital page is itself rendered for OCR since P7.S, and this test counts the renders a figure asks)
    let o = Options { assets: Assets::Figures, ocr: 0, ..Options::default() };
    let pdf = read("test/assets/fig/fig-vector-chart.pdf");
    let (m, t) = live.record(Input::bytes(pdf.clone()), &o).unwrap();
    let a = m.assets();
    assert_eq!(a.len(), 2, "the chart and the diagram");
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "the page is rendered once for its two crops");
    for x in &a {
        assert_eq!((x.origin().as_str(), x.from().as_str(), x.dpi(), x.media_type().as_str()), ("rendered", "render", Some(150), "image/png"));
    }
    // every crop is the rectangle of the page its figure's region says: the region padded by 2 pt, floor and ceiling, held to the page
    for x in &a {
        let r = x.uses()[0].region;
        let (px0, py0) = (((r.x0 - 200).max(0) as i64 * 150 / 7200) as u32, ((r.y0 - 200).max(0) as i64 * 150 / 7200) as u32);
        let (px1, py1) = (((((r.x1 + 200).min(61200) as i64 * 150) + 7199) / 7200) as u32, ((((r.y1 + 200).min(79200) as i64 * 150) + 7199) / 7200) as u32);
        let mut want = Vec::new();
        for y in py0..py1 {
            for xx in px0..px1 {
                want.extend_from_slice(&letter_px(xx, y));
            }
        }
        let got = emon::plan::png_decode(&x.bytes()).unwrap();
        assert_eq!((x.width() as u32, x.height() as u32), (px1 - px0, py1 - py0));
        assert_eq!(got.to_bytes(), want, "the crop is the pixels of its rectangle, cut from the page");
    }
    // the replay needs no renderer and gives the same JSON, HTML in three modes and asset files
    let r = Engine::new(Config::default()).replay(Input::bytes(pdf.clone()), &o, &t).unwrap();
    assert_eq!(json(&r), json(&m));
    assert_eq!(r.asset_files(), m.asset_files());
    for (as_, p) in [(emon::HtmlAssets::Inline, ""), (emon::HtmlAssets::External, "img/"), (emon::HtmlAssets::Omit, "")] {
        let h = |x: &emon::Model| x.to_html(&HtmlOptions { assets: as_, asset_prefix: p.to_string(), ..HtmlOptions::default() });
        assert_eq!(h(&r), h(&m));
    }
    // no renderer: the crops are answered `unsupported` and the figures say `render` (and no page is touched)
    let none = Engine::new(Config::default()).convert(Input::bytes(pdf.clone()), &o).unwrap();
    let figure = Kind::named("figure").unwrap();
    assert!(none.assets().is_empty());
    assert!(none.find(figure).iter().any(|f| f.noasset().as_deref() == Some("render")));
    // and the default run is what it was: no assets, no provisional figures (the caption's own figure is the old behaviour), and the
    // same JSON with a renderer as without
    let never = Options { ocr: 0, ..Options::default() };
    let off = live.convert(Input::bytes(pdf.clone()), &never).unwrap();
    assert!(off.assets().is_empty() && !json(&off).contains("\"assets\""));
    assert_eq!(json(&off), json(&Engine::new(Config::default()).convert(Input::bytes(pdf), &Options::default()).unwrap()));
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "nothing is rendered unless the level is `figures`");
}

#[test]
fn assets_through_a_512_byte_async_source_are_the_in_memory_ones() {
    let o = Options { assets: Assets::Images, ..Options::default() };
    for name in ["dct-rgb", "flate-rgb8", "place-twice", "smask", "indexed16"] {
        let b = read(&format!("test/assets/{}.pdf", name));
        let mem = Engine::new(Config::default()).convert(Input::bytes(b.clone()), &o).unwrap();
        let asy = async_engine(512).convert(Input::bytes(b), &o).unwrap();
        assert_eq!(json(&asy), json(&mem), "{}", name);
        assert_eq!(asy.asset_files(), mem.asset_files(), "{}", name);
        assert_eq!(asy.to_html(&HtmlOptions::default()), mem.to_html(&HtmlOptions::default()), "{}", name);
    }
}

// ---------------------------------------------------------------------------- decode-img (P6.1a, D117, D291)

// A JBIG2 and JPX decoder that records what it was handed and answers a fixed bitmap: the request names the image's bytes (the
// input's own) and the globals (kin's, in the unit's payload), and the fulfiller must be given both.
#[derive(Debug, Default)]
struct SeenCodecs(std::sync::Mutex<Vec<(usize, usize)>>);
impl emon::PdfCodecs for SeenCodecs {
    fn jpx(&self, _data: &[u8], _max: u64) -> Result<emon::Pix, emon::CodecFail> {
        Err(emon::CodecFail::Unsupported("no".to_string()))
    }
    fn jbig2(&self, data: &[u8], globals: &[u8], _max: u64) -> Result<emon::Pix, emon::CodecFail> {
        self.0.lock().unwrap().push((data.len(), globals.len()));
        Ok(emon::Pix { w: 64, h: 32, ch: 1, px: (0..64 * 32).map(|i| if i % 3 == 0 { 0 } else { 255 }).collect(), bilevel: true })
    }
}

#[test]
fn a_codec_image_is_decoded_by_the_host_and_the_payload_reaches_the_fulfiller() {
    let o = Options { assets: Assets::Images, ..Options::default() };
    let figure = Kind::named("figure").unwrap();
    // DCT that cannot pass through (a /Decode) and CCITT: the host's own codecs, no port configured
    for (name, from, w, h) in [("dct-decode", "dct", 24, 16), ("dct-a85-decode", "dct", 24, 16), ("ccitt-g4", "ccitt", 70, 24), ("ccitt-g4-align", "ccitt", 70, 24)] {
        let m = Engine::new(Config::default()).convert(Input::bytes(read(&format!("test/assets/{}.pdf", name))), &o).unwrap();
        let a = m.assets();
        assert_eq!(a.len(), 1, "{}", name);
        assert_eq!((a[0].media_type().as_str(), a[0].origin().as_str(), a[0].from().as_str(), a[0].width(), a[0].height()), ("image/png", "decoded", from, w, h), "{}", name);
        assert_eq!(&a[0].bytes()[..4], &[0x89, 0x50, 0x4E, 0x47], "{}", name);
    }
    // JBIG2 with its globals: with no codecs the answer is `unsupported` and the image `codec`; with them the fulfiller sees the image's
    // bytes (the input's own) and the globals (the unit's payload), and the asset is a PNG
    let none = Engine::new(Config::default()).convert(Input::bytes(read("test/assets/jbig2-globals.pdf")), &o).unwrap();
    assert!(none.assets().is_empty());
    assert_eq!(none.find(figure)[0].noasset().as_deref(), Some("codec"));
    let seen = std::sync::Arc::new(SeenCodecs::default());
    let e = Engine::new(Config { pdf_codecs: Some(seen.clone()), ..Config::default() });
    let m = e.convert(Input::bytes(read("test/assets/jbig2-globals.pdf")), &o).unwrap();
    let a = m.assets();
    assert_eq!(a.len(), 1);
    assert_eq!((a[0].from().as_str(), a[0].width(), a[0].height(), a[0].origin().as_str()), ("jbig2", 64, 32, "decoded"));
    let s = seen.0.lock().unwrap().clone();
    assert_eq!(s.len(), 1);
    assert!(s[0].0 > 20, "the image's bytes: {:?}", s);
    assert_eq!(s[0].1, 21, "the globals: a global symbol dictionary (11 + 10 bytes)");
    // a transcript of that run holds the request and the pixels, never the codestream, and replays without the codecs
    let (m2, t) = e.record(Input::bytes(read("test/assets/jbig2-globals.pdf")), &o).unwrap();
    assert_eq!(json(&m2), json(&m));
    let files = t.to_files();
    assert!(files.iter().any(|(n, b)| n == "transcript.edn" && String::from_utf8_lossy(b).contains(":kind :decode-img")));
    let r = Engine::new(Config::default()).replay(Input::bytes(read("test/assets/jbig2-globals.pdf")), &o, &t).unwrap();
    assert_eq!(json(&r), json(&m));
    assert_eq!(r.asset_files(), m.asset_files());
}

#[test]
fn a_transcript_of_decoded_images_replays_to_the_same_files_through_an_async_source() {
    let o = Options { assets: Assets::Images, ..Options::default() };
    for name in ["dct-decode", "ccitt-g4", "ccitt-g4-mask", "dct-smask"] {
        let b = read(&format!("test/assets/{}.pdf", name));
        let (live, t) = Engine::new(Config::default()).record(Input::bytes(b.clone()), &o).unwrap();
        let asy = async_engine(512).replay(Input::bytes(b), &o, &t).unwrap();
        assert_eq!(json(&asy), json(&live), "{}", name);
        assert_eq!(asy.asset_files(), live.asset_files(), "{}", name);
    }
}

// THE STEP-WISE RUN (P9.3, D356): an embedder that owns the loop (the browser build: a JS `read` is a promise) steps the engine and
// pushes in the bytes it missed. What `emon_step` does in the wasm module, here without the module.
fn drive_pushed(bytes: &[u8], chunk: usize, o: &Options) -> Result<(emon::Model, emon::RunStats, i32), Error> {
    use emon::engine::ChunkCache;
    use emon::plan::Next;
    let engine = Engine::new(Config::default());
    let cache = ChunkCache::pushed(bytes.len(), chunk);
    let mut run = engine.start_pushed(0, cache.clone(), None, o, false)?;
    let give = |off: i32, len: i32| cache.provide(off as usize, &bytes[off as usize..(off + len) as usize]);
    for r in cache.prefetch_ranges(0) {
        give(r.offset, r.length);
    }
    let mut rounds = 0;
    loop {
        match run.step()? {
            Next::Done => break,
            Next::Fetch(reqs) => {
                rounds += 1;
                for r in reqs {
                    give(r.field(emon::emon::plan::bq_offset()), r.field(emon::emon::plan::bq_length()));
                }
            }
            Next::Requests(..) => panic!("a born-digital PDF with no assets asks for nothing"),
        }
    }
    let (m, st) = run.into_model()?;
    Ok((m, st, rounds))
}

#[test]
fn a_run_stepped_by_its_embedder_over_a_pushed_cache_is_the_in_memory_run() {
    for name in SLICE {
        let bytes = synth(name);
        // `ocr: 0`: at level 4 a born-digital page asks for a render (P7.S), which the stepped loop is not given here
        let o = Options { ocr: 0, ..Options::default() };
        let mem = Engine::new(Config::default()).convert(Input::bytes(bytes.clone()), &o).unwrap();
        for chunk in [512usize, 4096, 65536] {
            let (m, st, rounds) = drive_pushed(&bytes, chunk, &o).unwrap();
            assert_eq!(json(&m), json(&mem), "{} at chunk {}: JSON", name, chunk);
            assert_eq!(m.to_html(&HtmlOptions::default()), mem.to_html(&HtmlOptions::default()), "{} at chunk {}: HTML", name, chunk);
            assert_eq!(st.fetch_rounds, rounds, "{}: the rounds the embedder served are the loop's", name);
            assert!(st.bytes_fetched <= bytes.len() as u64, "{}: never more than the input", name);
            if chunk == 512 {
                assert!(rounds >= 1 && st.attempts == rounds + 1, "{}: at 512 bytes it missed and re-ran: {:?}", name, st);
            }
        }
    }
}

#[test]
fn a_pushed_cache_whose_embedder_reports_a_failed_read_ends_the_run_with_the_source_error() {
    use emon::engine::ChunkCache;
    use emon::plan::Next;
    let bytes = synth("h-plain");
    for (short, name) in [(true, "source-changed"), (false, "io")] {
        let engine = Engine::new(Config::default());
        let cache = ChunkCache::pushed(bytes.len(), 512);
        let mut run = engine.start_pushed(0, cache.clone(), None, &Options::default(), false).unwrap();
        // nothing was provided: the first attempt misses and asks
        assert!(matches!(run.step().unwrap(), Next::Fetch(_)));
        cache.fail(short, "the network went away");
        let e = run.step().err().expect("the failure is the answer");
        assert_eq!(e.name(), name);
    }
    // the input-bytes limit is checked against the length before a byte is provided
    let engine = Engine::new(Config { limits: vec![(0, 100)], ..Config::default() });
    let cache = ChunkCache::pushed(bytes.len(), 512);
    assert_eq!(engine.start_pushed(0, cache, None, &Options::default(), false).err().map(|e| e.name()).as_deref(), Some("input-bytes"));
}

#[test]
fn a_pushed_cache_says_what_it_misses_and_keeps_only_what_covers_a_whole_chunk() {
    use emon::engine::ChunkCache;
    let c = ChunkCache::pushed(1000, 256);
    assert_eq!(c.prefetch_ranges(0).iter().map(|r| (r.offset, r.length)).collect::<Vec<_>>(), vec![(0, 256), (768, 232)]);
    // bytes that do not cover a chunk whole leave it missing; whole chunks stay
    c.provide(0, &[7u8; 100]);
    assert_eq!(c.missing(0, 0, 1000).iter().map(|r| (r.offset, r.length)).collect::<Vec<_>>(), vec![(0, 1000)]);
    c.provide(0, &[7u8; 512]);
    assert_eq!(c.missing(0, 0, 1000).iter().map(|r| (r.offset, r.length)).collect::<Vec<_>>(), vec![(512, 488)]);
    let mut b = [0u8; 600];
    assert_eq!(c.read_at(0, &mut b).unwrap(), 512, "a read stops where the bytes stop");
    assert!(c.read_at(600, &mut b).is_err(), "a read of a missing chunk is WouldBlock, never a guess");
    c.provide(768, &[9u8; 232]);
    assert_eq!(c.missing(0, 0, 1000).iter().map(|r| (r.offset, r.length)).collect::<Vec<_>>(), vec![(512, 256)]);
}

// ---------------------------------------------------------------------------- parallel execution (P10.2, D505-D508)
//
// `parallel=N`: N workers fulfil a round's requests at once, and the page units AHEAD of the loop's are looked at (dry attempts) so that what they will
// ask is being answered meanwhile. None of it may show in the result: the Model, the transcript (every entry) and the number of times a port is
// called are the serial run's, at every N. A request the look-ahead asked is used by the unit that asks it; a request nobody looked ahead for is answered
// as in a serial run; the limit overrides of the conversion are in force on the workers.

// the transcript's entries, comparably
fn entries_of(t: &emon::Transcript) -> Vec<(i32, Vec<i32>, Vec<i32>)> {
    t.entries.iter().map(|x| (x.round, x.req.clone(), x.ans.clone())).collect()
}

// An OCR engine that takes its time and counts the readings going at once and in all.
#[derive(Default)]
struct SlowOcr {
    now: AtomicUsize,
    peak: AtomicUsize,
    calls: AtomicUsize,
}
impl Ocr for SlowOcr {
    fn fulfil(&self, req: &emon::plan::Request, bm: &emon::plan::Bitmaps, keep: bool) -> Result<emon::plan::Answer, emon::plan::PlanError> {
        let n = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(n, Ordering::SeqCst);
        self.calls.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(60));
        let r = FakeOcr.fulfil(req, bm, keep);
        self.now.fetch_sub(1, Ordering::SeqCst);
        r
    }
    fn producer(&self) -> Vec<(String, String)> {
        vec![("engine".to_string(), "fake".to_string())]
    }
}

#[test]
fn parallel_workers_give_the_serial_model_and_transcript_and_overlap_the_ocr_of_a_multi_page_scan() {
    let tiff = image("tiff-multi3-rgb-lzw.tif");
    let o = Options::default();
    let one = Arc::new(SlowOcr::default());
    let serial = Engine::new(Config { ocr: Some(OcrPort(one.clone())), ..Config::default() });
    let (m0, t0) = serial.record(Input::bytes(tiff.clone()), &o).unwrap();
    assert_eq!(one.peak.load(Ordering::SeqCst), 1, "a serial run reads one page at a time");
    // D564: a frame is read, read again enlarged and its unsure line again: three readings a page
    let serial_calls = one.calls.load(Ordering::SeqCst);
    assert_eq!(serial_calls, 9);
    for n in [2, 3, 4, 8] {
        let slow = Arc::new(SlowOcr::default());
        let e = Engine::new(Config { ocr: Some(OcrPort(slow.clone())), parallel: n, ..Config::default() });
        let (m, t) = e.record(Input::bytes(tiff.clone()), &o).unwrap();
        assert_eq!(json(&m), json(&m0), "parallel={}", n);
        assert_eq!(entries_of(&t), entries_of(&t0), "parallel={}", n);
        assert_eq!(slow.calls.load(Ordering::SeqCst), serial_calls, "parallel={}: every page is read once: a look ahead's answer is used, not asked again", n);
        assert!(slow.peak.load(Ordering::SeqCst) >= 2, "parallel={}: the pages ahead are read while the loop is on one (peak {})", n, slow.peak.load(Ordering::SeqCst));
        assert!(slow.peak.load(Ordering::SeqCst) <= n as usize, "parallel={}: at most N at once (peak {})", n, slow.peak.load(Ordering::SeqCst));
    }
    // limit.workers is the most the option is served with: 1 is serial whatever is asked
    let capped = Arc::new(SlowOcr::default());
    let e = Engine::new(Config { ocr: Some(OcrPort(capped.clone())), parallel: 8, limits: vec![(16, 1)], ..Config::default() });
    assert_eq!(json(&e.convert(Input::bytes(tiff), &o).unwrap()), json(&m0));
    assert_eq!(capped.peak.load(Ordering::SeqCst), 1, "limit.workers=1 is serial");
}

#[test]
fn parallel_workers_with_a_renderer_and_an_ocr_port_are_the_serial_run_over_born_digital_pages_and_a_scan() {
    // Default effort must exercise both healthy text and the fallback for broken fonts.
    let o = Options::default();
    let mut docs: Vec<(String, Vec<u8>)> = SLICE.iter().map(|n| (n.to_string(), synth(n))).collect();
    docs.push(("tl-broken-unmapped".to_string(), synth("tl-broken-unmapped")));
    docs.push(("h-keyword scan".to_string(), read("test/corpus/synth/scan/h-keyword.pdf")));
    docs.push(("multi-frame tiff".to_string(), image("tiff-multi3-rgb-lzw.tif")));
    for (name, bytes) in docs {
        let fake0 = Arc::new(Fake::default());
        let ocr0 = Arc::new(SlowOcr::default());
        let serial = Engine::new(Config { renderer: Some(fake0.clone()), ocr: Some(OcrPort(ocr0.clone())), ..Config::default() });
        let (m0, t0) = serial.record(Input::bytes(bytes.clone()), &o).unwrap();
        if name == "tl-broken-unmapped" {
            assert_eq!(fake0.calls.load(Ordering::SeqCst), 4);
            assert!(ocr0.calls.load(Ordering::SeqCst) > 0);
        }
        for n in [2, 4, 8] {
            let fake = Arc::new(Fake::default());
            let ocr = Arc::new(SlowOcr::default());
            let e = Engine::new(Config { renderer: Some(fake.clone()), ocr: Some(OcrPort(ocr.clone())), parallel: n, ..Config::default() });
            let (m, t) = e.record(Input::bytes(bytes.clone()), &o).unwrap();
            assert_eq!(json(&m), json(&m0), "{} at parallel={}", name, n);
            assert_eq!(entries_of(&t), entries_of(&t0), "{} at parallel={}", name, n);
            assert_eq!(fake.calls.load(Ordering::SeqCst), fake0.calls.load(Ordering::SeqCst), "{} at parallel={}: the renderer is called as often", name, n);
            assert_eq!(ocr.calls.load(Ordering::SeqCst), ocr0.calls.load(Ordering::SeqCst), "{} at parallel={}: and the OCR engine", name, n);
        }
    }
}

// A codec that says which pixel bound it was given: the one the workers see.
#[derive(Debug, Default)]
struct BoundCodecs(std::sync::Mutex<Vec<u64>>);
impl emon::PdfCodecs for BoundCodecs {
    fn jpx(&self, _data: &[u8], max: u64) -> Result<emon::Pix, emon::CodecFail> {
        self.0.lock().unwrap().push(max);
        Err(emon::CodecFail::Unsupported("no".to_string()))
    }
    fn jbig2(&self, _data: &[u8], _globals: &[u8], max: u64) -> Result<emon::Pix, emon::CodecFail> {
        self.0.lock().unwrap().push(max);
        Err(emon::CodecFail::Unsupported("no".to_string()))
    }
}

#[test]
fn the_limit_overrides_of_a_conversion_are_in_force_on_its_workers_and_only_there() {
    // `limit.pixels` is read where a port decodes (kind 9): on a worker thread, under the table the conversion was given. Thread-local overrides (D436)
    // do not follow a task by themselves, so the pool installs the conversion's table on every job.
    let o = Options { assets: Assets::Images, ..Options::default() };
    let doc = read("test/assets/jbig2-globals.pdf");
    for n in [1, 4] {
        let codecs = Arc::new(BoundCodecs::default());
        let e = Engine::new(Config { pdf_codecs: Some(codecs.clone()), limits: vec![(9, 12345)], parallel: n, ..Config::default() });
        e.convert(Input::bytes(doc.clone()), &o).unwrap();
        assert_eq!(codecs.0.lock().unwrap().clone(), vec![12345], "parallel={}: the codec was given the conversion's bound", n);
    }
    // a conversion with no override on the same threads' next job sees none: two engines side by side, one bounded, one not
    let tight = Arc::new(BoundCodecs::default());
    let free = Arc::new(BoundCodecs::default());
    let et = Engine::new(Config { pdf_codecs: Some(tight.clone()), limits: vec![(9, 777)], parallel: 4, ..Config::default() });
    let ef = Engine::new(Config { pdf_codecs: Some(free.clone()), parallel: 4, ..Config::default() });
    std::thread::scope(|s| {
        let a = s.spawn(|| (0..4).for_each(|_| drop(et.convert(Input::bytes(doc.clone()), &o).unwrap())));
        let b = s.spawn(|| (0..4).for_each(|_| drop(ef.convert(Input::bytes(doc.clone()), &o).unwrap())));
        a.join().unwrap();
        b.join().unwrap();
    });
    assert_eq!(tight.0.lock().unwrap().clone(), vec![777; 4], "the bounded engine's workers saw its bound, every time");
    assert_eq!(free.0.lock().unwrap().clone(), vec![268435456; 4], "the other's saw the default, never the first's");
}

// A renderer that panics on one page, as a port may.
#[derive(Debug)]
struct PanicOnPage(i32);
impl Renderer for PanicOnPage {
    fn render(&self, _input: &dyn ByteSource, _pw: Option<&[u8]>, req: &RenderRequest) -> Result<emon::port::Bitmap, RenderError> {
        if req.page == self.0 {
            panic!("the renderer broke on page {}", req.page);
        }
        Ok(emon::port::Bitmap::from_bytes(2, 2, 3, &[7u8; 12]))
    }
}

#[test]
fn a_port_that_panics_panics_the_conversion_in_a_parallel_run_as_in_a_serial_one() {
    let bytes = synth("tl-broken-unmapped");
    for n in [1, 4] {
        let e = Engine::new(Config { renderer: Some(Arc::new(PanicOnPage(0))), parallel: n, ..Config::default() });
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.convert(Input::bytes(bytes.clone()), &Options::default())));
        assert!(r.is_err(), "parallel={}: the panic reaches the caller", n);
    }
}

// ---------------------------------------------------------------------------- the step session with a renderer (P11.4c)
//
// `js-render=1`: the `render` and `crop` requests are the CALLER's (the browser's pdfium, `host/js/src/pdfium.js`), answered with `Session::answer_render`
// from the whole page's RGB pixels. A session that is given the pixels a renderer port would have made is the Engine with that renderer: the same Model.

use emon::session::{Fault, Session, Step};

fn open_session(bytes: &[u8], options: &str) -> Session {
    match Session::open(bytes.len() as u64, Some(bytes.len()), false, None, options) {
        Ok(s) => s,
        Err(_) => panic!("the session did not open: {}", options),
    }
}

// Step until the session owes the caller something (the bytes it misses are provided from `bytes`); None when it is done.
fn owed(s: &mut Session, bytes: &[u8]) -> Option<Vec<Vec<i32>>> {
    loop {
        match s.step() {
            Ok(Step::Done) => return None,
            Ok(Step::Bytes(r)) => {
                for (o, l) in r {
                    s.provide(o as usize, &bytes[o as usize..(o + l) as usize]);
                }
            }
            Ok(Step::Requests(v)) => return Some(v),
            // only an async adapter's work makes a session wait, and this one has no adapters
            Ok(Step::Waiting) => panic!("a session without adapters does not wait"),
            Err(e) => panic!("step: {}", e.name()),
        }
    }
}

fn usage(r: Result<(), Fault>) -> String {
    match r {
        Err(Fault::Usage(m)) => m,
        Err(Fault::Engine(e)) => panic!("an engine error, not a usage one: {}", e.name()),
        Ok(()) => panic!("the call was accepted"),
    }
}

// The argument a request record has for kin's field `f`.
fn arg(rec: &[i32], f: i32) -> i32 {
    rec[3 + f as usize]
}

// A Letter page at `dpi`, pixel (x, y) a function of x, y and the layer: what an engine with no text layer would make of it.
fn page_rgb(dpi: i32, layer: i32) -> (i32, i32, Vec<u8>) {
    let d = dpi as u32;
    let (w, h) = ((1224 * d + 72) / 144, (1584 * d + 72) / 144);
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let p = letter_px(x, y);
            px.extend_from_slice(&[p[0].wrapping_add(layer as u8), p[1], p[2]]);
        }
    }
    (w as i32, h as i32, px)
}

#[derive(Debug, Default)]
struct AnyLayer;
impl Renderer for AnyLayer {
    fn render(&self, _input: &dyn ByteSource, _pw: Option<&[u8]>, req: &RenderRequest) -> Result<emon::port::Bitmap, RenderError> {
        let (w, h, px) = page_rgb(req.dpi, req.layer);
        Ok(emon::port::Bitmap::from_bytes(w, h, 3, &px))
    }
    fn layers(&self) -> u32 {
        0b00111
    }
}

#[test]
fn a_session_with_js_render_answered_with_the_renderers_pixels_is_the_engine_with_that_renderer() {
    use emon::emon::plan::{rd_dpi, rd_layer};
    // an unmapped font triggers the default raster fallback (renders, with and without its text); a figure document asks for crops
    for (name, pdf, options, o) in [
        ("renders", synth("tl-broken-unmapped"), "js-render=1\n", Options::default()),
        ("crops", read("test/assets/fig/fig-vector-chart.pdf"), "js-render=1\nocr=0\nassets=figures\n", Options { assets: Assets::Figures, ocr: 0, ..Options::default() }),
    ] {
        let mut s = open_session(&pdf, options);
        let mut asked = 0;
        while let Some(reqs) = owed(&mut s, &pdf) {
            for rec in reqs {
                assert!(rec[1] == emon::plan::KIND_RENDER || rec[1] == emon::plan::KIND_CROP, "{}: only renders and crops are owed (no ocr port)", name);
                let (w, h, px) = page_rgb(arg(&rec, rd_dpi()), arg(&rec, rd_layer()));
                assert!(s.answer_render(rec[2], w, h, &px).is_ok(), "{}: request {}", name, rec[2]);
                asked += 1;
            }
        }
        assert!(asked > 0, "{}: the renderer was asked", name);
        let (m, _) = match s.finish() {
            Ok(r) => r,
            Err(_) => panic!("finish"),
        };
        let live = Engine::new(Config { renderer: Some(Arc::new(AnyLayer)), ..Config::default() }).convert(Input::bytes(pdf.clone()), &o).unwrap();
        assert_eq!(json(&m), json(&live), "{}: the session's Model is the renderer port's", name);
        assert_eq!(m.asset_files(), live.asset_files(), "{}: and its asset files", name);
        assert_eq!(m.to_html(&HtmlOptions::default()), live.to_html(&HtmlOptions::default()), "{}: and its HTML", name);
        if name == "crops" {
            assert_eq!(m.assets().len(), 2, "the chart and the diagram are PNGs cut from the page");
        }
    }
    // without `js-render` nothing is owed: a render is answered `unsupported` inside the session, as before
    let pdf = synth("h-plain");
    let mut s = open_session(&pdf, "");
    assert!(owed(&mut s, &pdf).is_none());
}

#[test]
fn a_session_refuses_a_render_answer_that_is_not_what_it_owes() {
    use emon::emon::plan::rd_dpi;
    let pdf = read("test/assets/fig/fig-vector-chart.pdf");
    let options = "js-render=1\nocr=0\nassets=figures\n";
    let mut s = open_session(&pdf, options);
    // nothing is owed before the first step
    assert!(usage(s.answer_render(1, 1, 1, &[0, 0, 0])).contains("no requests are owed"));
    let reqs = owed(&mut s, &pdf).expect("a figure document asks for its crops");
    assert!(reqs.len() >= 2 && reqs.iter().all(|r| r[1] == emon::plan::KIND_CROP));
    let (rec, rest) = (reqs[0].clone(), reqs[1..].to_vec());
    let dpi = arg(&rec, rd_dpi());
    let (w, h, px) = page_rgb(dpi, 0);
    // a request that was not asked
    assert!(usage(s.answer_render(99999, w, h, &px)).contains("not owed"));
    // a bitmap that is not width x height x 3 bytes, or has no area
    assert!(usage(s.answer_render(rec[2], w, h, &px[..px.len() - 1])).contains("bitmap"));
    assert!(usage(s.answer_render(rec[2], w, h + 1, &px)).contains("bitmap"));
    assert!(usage(s.answer_render(rec[2], 0, h, &[])).contains("bitmap"));
    assert!(usage(s.answer_render(rec[2], -1, -1, &[])).contains("bitmap"));
    // one answer each
    assert!(s.answer_render(rec[2], w, h, &px).is_ok());
    assert!(usage(s.answer_render(rec[2], w, h, &px)).contains("not owed"));
    // the others are answered with a page too small to hold their rectangles: a crop outside the page is a `failed` answer (as natively), not an error
    for r in rest {
        assert!(s.answer_render(r[2], 2, 2, &[255u8; 12]).is_ok());
    }
    while let Some(more) = owed(&mut s, &pdf) {
        for r in more {
            assert!(s.answer_render(r[2], 2, 2, &[255u8; 12]).is_ok());
        }
    }
    let (m, _) = match s.finish() {
        Ok(r) => r,
        Err(_) => panic!("finish"),
    };
    assert!(m.assets().len() < 2, "a crop that fell outside the page made no asset");
    // the pixels bound is kin's table and the conversion's own `limit.pixels`
    let s = open_session(&pdf, options);
    assert_eq!(s.limit(9), emon::port::limit_default(9).unwrap());
    let mut s = open_session(&pdf, "js-render=1\nocr=0\nassets=figures\nlimit.pixels=1000\n");
    assert_eq!(s.limit(9), 1000);
    let reqs = owed(&mut s, &pdf).unwrap();
    assert!(usage(s.answer_render(reqs[0][2], 40, 40, &[0u8; 4800])).contains("pixels limit"));
    assert!(s.answer_render(reqs[0][2], 30, 33, &[0u8; 2970]).is_ok(), "990 pixels are within 1000");
}

#[test]
fn optional_ocr_engine_identity_separates_transcripts_and_replay_never_calls_a_port() {
    let bytes = image("png-phys300.png");
    let default = Options::default();
    let optional = Options { ocr_engine: emon::OcrEngine::PpOcr, ..Options::default() };
    let (expected, transcript) = with_ocr().record(Input::bytes(bytes.clone()), &optional).unwrap();
    let requested = |r: &[i32]| { let mut c = emon::port::Cells::new(); for &v in r { emon::port::cells_push(&mut c, v); } emon::emon::ocrport::op_request_engine(&mut c) };
    assert!(transcript.entries.iter().any(|e| e.req[1] == 3 && requested(&e.req) == 2));
    assert!(transcript.entries.iter().any(|e| e.req[1] == 3 && requested(&e.req) == 1));
    let replay = Engine::new(Config::default()).replay(Input::bytes(bytes.clone()), &optional, &transcript).unwrap();
    assert_eq!(json(&expected), json(&replay));
    let mut other_model = transcript.clone();
    let entry = other_model.entries.iter_mut().find(|e| e.req[1] == 3 && requested(&e.req) == 2).unwrap();
    *entry.req.last_mut().unwrap() ^= 1;
    let miss = Engine::new(Config::default()).replay(Input::bytes(bytes.clone()), &optional, &other_model).err().unwrap();
    assert_eq!(miss.name(), "transcript-miss");
    let miss = Engine::new(Config::default()).replay(Input::bytes(bytes.clone()), &default, &transcript).err().unwrap();
    assert_eq!(miss.name(), "transcript-miss");
    let (_, legacy) = with_ocr().record(Input::bytes(bytes.clone()), &default).unwrap();
    let miss = Engine::new(Config::default()).replay(Input::bytes(bytes), &optional, &legacy).err().unwrap();
    assert_eq!(miss.name(), "transcript-miss");
}

#[test]
fn optional_ocr_leaves_born_digital_auto_models_and_evidence_unchanged() {
    let bytes = synth("h-plain");
    let default = Options { keep_evidence: true, ..Options::default() };
    let optional = Options { ocr_engine: emon::OcrEngine::PpOcr, ..default.clone() };
    let a = with_ocr().convert(Input::bytes(bytes.clone()), &default).unwrap();
    let (b, recording) = with_ocr().record(Input::bytes(bytes.clone()), &optional).unwrap();
    assert_eq!(json(&a), json(&b));
    assert_eq!(a.evidence(), b.evidence());
    let replay = Engine::new(Config::default()).replay(Input::bytes(bytes), &default, &recording).unwrap();
    assert_eq!(json(&a), json(&replay), "a selector that issued no PP request does not change the recording's engine");
}

#[cfg(ppocr)]
#[test]
fn optional_ocr_refuses_tesseract_best_and_unavailable_scripts_without_inference() {
    use emon::port::{Cells, cells_at, cells_len};
    let port = emon::ppocr::PpOcr::new(std::path::Path::new("../../.cache/ppocr")).unwrap();
    for (flags, language) in [(4, [101, 110, 103, 0]), (0, [97, 114, 97, 0])] {
        let mut r = Cells::new();
        let at = emon::emon::plan::rq_ocr(&mut r, 2, 1, 3, flags, 0, 0, 0, 0);
        emon::emon::plan::rq_ocr_lang(&mut r, language[0], language[1], language[2], language[3]);
        emon::emon::plan::rq_ocr_end(&mut r, at);
        emon::emon::ocrengine::oe_tag(&mut r, &mut Cells::new(), 1);
        let request = emon::plan::Request::new((0..cells_len(&r)).map(|i| cells_at(&r, i)).collect());
        let answer = port.fulfil(&request, &emon::plan::Bitmaps::new(), false).unwrap();
        assert_eq!(answer.status(), 2, "no bitmap is supplied: inference cannot run");
    }
}

#[test]
fn optional_ocr_evidence_names_no_engine_when_reading_is_unsupported() {
    struct Unavailable;
    impl Ocr for Unavailable {
        fn fulfil(&self, req: &emon::plan::Request, _: &emon::plan::Bitmaps, _: bool) -> Result<emon::plan::Answer, emon::plan::PlanError> {
            let mut out = emon::port::Cells::new();
            emon::emon::plan::an_fail(&mut out, 3, req.id(), 2);
            Ok(emon::plan::Answer { rec: (0..emon::port::cells_len(&out)).map(|i| emon::port::cells_at(&out, i)).collect(), bitmap: None })
        }
    }
    let e = Engine::new(Config { ocr: Some(OcrPort(std::sync::Arc::new(Unavailable))), ..Config::default() });
    let o = Options { ocr_engine: emon::OcrEngine::PpOcr, keep_evidence: true, ..Options::default() };
    let m = e.convert(Input::bytes(image("png-phys300.png")), &o).unwrap();
    let ev = m.evidence().unwrap();
    // OIL: the engine table lists the engines that answered, so an unsupported read names none and writes no key at all
    assert!(!ev.contains("ocr-engine"));
    assert!(!ev.contains("ppocr"));
}

#[test]
fn unknown_ocr_baseline_reaches_represented_html_and_replays() {
    struct UnknownBaseline;
    impl Ocr for UnknownBaseline {
        fn fulfil(&self, req: &emon::plan::Request, _: &emon::plan::Bitmaps, _: bool) -> Result<emon::plan::Answer, emon::plan::PlanError> {
            use emon::port::{Cells, cells_at, cells_len};
            let mut out = Cells::new();
            use emon::emon::oil;
            let at = oil::oil_begin(&mut out, req.id(), 1, 8192 + 16384 + 256, 8192 + 16384 + 256, 1, 1, 0, 0);
            oil::oil_line(&mut out, at, 5, 5, 30, 12, -1, 1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            let word = oil::oil_word(&mut out, at, 5, 5, 30, 12, 0, 950, 1701734144, 0, -1, 3);
            for cp in "BASELINE".chars() { oil::oil_word_cp(&mut out, at, word, cp as i32); }
            oil::oil_end(&mut out, at);
            Ok(emon::plan::Answer { rec: (0..cells_len(&out)).map(|i| cells_at(&out, i)).collect(), bitmap: None })
        }
    }
    let engine = Engine::new(Config { ocr: Some(OcrPort(std::sync::Arc::new(UnknownBaseline))), ..Config::default() });
    let options = Options { no_retarget: true, ..Options::default() };
    let bytes = image("png-phys300.png");
    let (model, transcript) = engine.record(Input::bytes(bytes.clone()), &options).unwrap();
    let html = model.to_html(&HtmlOptions::default());
    assert!(html.contains("BASELINE"), "selected evidence alone is insufficient: the word must be represented");
    let replay = Engine::new(Config::default()).replay(Input::bytes(bytes), &options, &transcript).unwrap();
    assert_eq!(replay.to_html(&HtmlOptions::default()), html);
}

#[test]
fn reconciled_line_prices_keep_the_printed_marker_in_the_source() {
    let mut pdf = synth("receipt-europe");
    let start = pdf.windows(2).position(|s| s == b"BT").unwrap();
    let end = pdf.windows(9).position(|s| s == b"endstream").unwrap();
    let stream = b"BT /F1 10 Tf 12 600 Td (00011 Milk) Tj ET
BT /F1 10 Tf 165 600 Td (3.00A) Tj ET
BT /F1 10 Tf 12 584 Td (00022 Rice) Tj ET
BT /F1 10 Tf 165 584 Td (2.00T) Tj ET
BT /F1 10 Tf 12 568 Td (00033 Tea) Tj ET
BT /F1 10 Tf 165 568 Td (1.007) Tj ET
BT /F1 10 Tf 12 552 Td (Subtotal) Tj ET
BT /F1 10 Tf 165 552 Td (6.00) Tj ET
BT /F1 10 Tf 12 536 Td (Tax) Tj ET
BT /F1 10 Tf 165 536 Td (0.60) Tj ET
BT /F1 10 Tf 12 520 Td (Total) Tj ET
BT /F1 10 Tf 165 520 Td (6.60) Tj ET";
    pdf[start..end].fill(b' ');
    pdf[start..start + stream.len()].copy_from_slice(stream);
    let reading = Engine::new(Config::default()).recognize(Input::bytes(pdf), &Options::default()).unwrap();
    let mut layout = reading.reconstruct().unwrap();
    let mut dict = emon::interpretation::Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let result = layout.interpret(&mut dict);
    let rows: Vec<_> = result.sections().flat_map(|s| s.tables).flat_map(|t| t.rows).collect();
    assert_eq!(rows.len(), 3);
    let price = rows[2].cell("line_total").unwrap();
    assert_eq!(price.value, "1.00");
    assert_eq!(price.words, 8..9);
    assert_eq!(layout.word_text(8).unwrap(), "1.007");
}

#[test]
fn wrapped_description_skips_intervening_numeric_sources() {
    let mut pdf = synth("receipt-europe");
    let start = pdf.windows(2).position(|s| s == b"BT").unwrap();
    let end = pdf.windows(9).position(|s| s == b"endstream").unwrap();
    let stream = b"BT /F1 10 Tf 12 600 Td (Green) Tj ET
BT /F1 10 Tf 110 600 Td (2) Tj ET
BT /F1 10 Tf 165 600 Td (8.00) Tj ET
BT /F1 10 Tf 12 587 Td (Tea) Tj ET
BT /F1 10 Tf 12 574 Td (Soup) Tj ET
BT /F1 10 Tf 110 574 Td (1) Tj ET
BT /F1 10 Tf 165 574 Td (5.00) Tj ET
BT /F1 10 Tf 12 554 Td (Total) Tj ET
BT /F1 10 Tf 165 554 Td (13.00) Tj ET
BT /F1 10 Tf 12 534 Td (Cash) Tj ET
BT /F1 10 Tf 165 534 Td (13.00) Tj ET";
    pdf[start..end].fill(b' ');
    pdf[start..start + stream.len()].copy_from_slice(stream);
    let reading = Engine::new(Config::default()).recognize(Input::bytes(pdf.clone()), &Options::default()).unwrap();
    let mut layout = reading.reconstruct().unwrap();
    let mut dict = emon::interpretation::Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let result = layout.interpret(&mut dict);
    let rows = result.sections().next().unwrap().tables.remove(0).rows;
    let name = rows[0].cell("description").unwrap();
    assert_eq!(name.value, "Green Tea");
    assert_eq!(name.words, 0..1);
    assert_eq!(name.continuation, Some(3..4));
    assert_eq!(rows[0].cell("quantity").unwrap().words, 1..2);
    assert_eq!(rows[0].cell("line_total").unwrap().words, 2..3);
    assert_eq!(rows[1].cell("description").unwrap().value, "Soup");
    assert!(result.annotations.contains(r#""continuationWord":3,"continuationEnd":4"#));

    let reading = Engine::new(Config::default()).recognize(Input::bytes(pdf), &Options::default()).unwrap();
    let resolved = reading.resolve(&mut dict).unwrap().to_json();
    assert!(resolved.contains(r#""continuationWord":3"#));
    assert!(resolved.contains(r#""continuationEnd":4"#));
    assert!(resolved.contains(r#""value":"Green Tea""#));
}

#[test]
fn missing_count_is_a_row_hint_without_a_printed_cell() {
    use emon::interpretation::{Annotation, Dictionary};
    let mut pdf = synth("receipt-europe");
    let start = pdf.windows(7).position(|w| w == b"Soup  2").unwrap();
    // Blank the count and multiplication sign without changing PDF offsets.
    pdf[start + 6..start + 9].fill(b' ');
    let engine = Engine::new(Config::default());
    let reading = engine.recognize(Input::bytes(pdf), &Options::default()).unwrap();
    let mut layout = reading.reconstruct().unwrap();
    let mut dict = Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let result = layout.interpret(&mut dict);
    let soup = result.sections().flat_map(|s| s.tables).flat_map(|t| t.rows)
        .find(|row| row.cell("description").unwrap().value == "Soup").unwrap();
    assert!(soup.cell("quantity").is_none());
    assert_eq!(soup.annotations["inferredQuantity"], Annotation::Integer(2));
    assert!(result.annotations.contains(r#""inferredQuantity":2"#));
}

#[test]
fn receipt_count_offsets_preserve_the_label_in_both_orders() {
    for (printed, label, expected) in [
        ("Items :3  ", "Items", "3"),
        ("3.00xItems", "Items", "3.00"),
        ("Jml item:3", "Jml item:", "3"),
    ] {
        let mut pdf = synth("receipt-europe");
        let before = b"Total EUR ";
        let start = pdf.windows(before.len()).position(|w| w == before).unwrap();
        pdf[start..start + before.len()].copy_from_slice(printed.as_bytes());
        let engine = Engine::new(Config::default());
        let reading = engine.recognize(Input::bytes(pdf), &Options::default()).unwrap();
        let mut layout = reading.reconstruct().unwrap();
        let mut dict = emon::interpretation::Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
        let result = layout.interpret(&mut dict);
        let count = result.rows().find(|row| row.role == "item_count").unwrap();
        assert_eq!(count.label, label);
        assert_eq!(count.value, expected);
        assert_eq!(count.label_words == count.value_words, printed.contains('x'));
    }
}

#[test]
fn split_receipt_price_keeps_both_word_ids() {
    let mut pdf = synth("receipt-europe");
    // Keep the PDF stream length and xref offsets intact.
    let before = b"Td (8.00) Tj";
    let start = pdf.windows(before.len()).position(|w| w == before).unwrap();
    pdf[start..start + before.len()].copy_from_slice(b"Td(8. 00) Tj");
    let before = b"Td (2026-10-22) Tj";
    let start = pdf.windows(before.len()).position(|w| w == before).unwrap();
    pdf[start..start + before.len()].copy_from_slice(b"Td(Date:1/1/24) Tj");
    let engine = Engine::new(Config::default());
    let reading = engine.recognize(Input::bytes(pdf), &Options::default()).unwrap();
    let mut layout = reading.reconstruct().unwrap();
    let mut dict = emon::interpretation::Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let result = layout.interpret(&mut dict);
    let soup = result.sections().flat_map(|s| s.tables).flat_map(|t| t.rows).find(|item| item.cell("description").unwrap().value == "Soup").unwrap();
    assert_eq!(soup.cell("line_total").unwrap().value, "8.00");
    assert_eq!(soup.cell("line_total").unwrap().words.end - soup.cell("line_total").unwrap().words.start, 2);
    let date = result.rows().find(|row| row.role == "date").unwrap();
    assert_eq!(date.label, "Date:");
    assert_eq!(date.value, "1/1/24");
    assert_eq!(date.label_words, date.value_words);
}

#[test]
fn interpretation_exposes_printed_picks_and_flat_source_evidence() {
    let engine = Engine::new(Config::default());
    let reading = engine.recognize(Input::bytes(synth("receipt-europe")), &Options::default()).unwrap();
    let mut layout = reading.reconstruct().unwrap();
    let mut dict = emon::interpretation::Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let result = layout.interpret(&mut dict);
    let items: Vec<_> = result.sections().next().unwrap().tables.remove(0).rows;
    assert_eq!(items.len(), 2);
    assert_eq!(items[1].cell("description").unwrap().value, "Soup");
    assert_eq!(items[1].cell("quantity").unwrap().value, "2");
    assert_eq!(items[1].cell("unit_price").unwrap().value, "4.00");
    assert_eq!(items[1].cell("line_total").unwrap().value, "8.00");
    let total = result.rows().find(|r| r.role == "total").unwrap();
    assert_eq!(total.label, "Total");
    assert_eq!(total.value, "12,80");
    assert_eq!(total.decimal.as_deref(), Some("12.80"));
    assert!(total.selected && !total.conflict && total.alternatives.is_empty());
    assert_eq!(total.score_margin, None);
    assert_eq!(result.candidates().count(), result.rows().map(|r| 1 + r.alternatives.len()).sum::<usize>());
    assert_eq!(result.candidates().filter(|r| r.selected).count(), result.rows().count());
    assert!(result.annotations.contains("\"scoreMargin\":null,\"conflict\":false,\"alternatives\":[]"));
    assert_eq!(total.field_key, "total");
    assert_eq!(total.sensitivity, "potentially_sensitive");
    let id = total.value_words.start;
    let source = layout.word_source_json(id).unwrap();
    assert!(source.contains("pdf-text") && source.contains("decodedOffset"));
}

#[test]
fn unpriced_modifier_preserves_its_own_pdf_words() {
    let mut pdf = synth("receipt-europe");
    // Replace the discount row without moving the xref table.
    for (before, after) in [
        ("12 540 Td (Discount )", "12 546 Td (+Pepper  )"),
        ("540 Td (-1.00)", "546 Td (     )"),
    ] {
        let start = pdf.windows(before.len()).position(|w| w == before.as_bytes()).unwrap();
        pdf[start..start + before.len()].copy_from_slice(after.as_bytes());
    }
    let reading = Engine::new(Config::default()).recognize(Input::bytes(pdf), &Options::default()).unwrap();
    let mut layout = reading.reconstruct().unwrap();
    let mut dict = emon::interpretation::Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let result = layout.interpret(&mut dict);
    let items: Vec<_> = result.sections().next().unwrap().tables.remove(0).rows;
    assert_eq!(items.len(), 2);
    assert!(items[0].children.is_empty());
    assert_eq!(items[1].children.len(), 1, "{}", result.annotations);
    let option = &items[1].children[0];
    assert_eq!(option.cell("description").unwrap().value, "+Pepper");
    assert!(option.cell("line_total").is_none() && option.cell("quantity").is_none());
    assert!(option.cell("description").unwrap().words.start >= items[1].cell("description").unwrap().words.end);
    assert!(result.annotations.contains(r#""children":[{"annotations":{"role":"modifier"}"#));
    assert!(layout.word_source_json(option.cell("description").unwrap().words.start).unwrap().contains("pdf-text"));
}

#[test]
fn resolved_nodes_hold_the_indexed_record_and_custom_metadata() {
    use emon::interpretation::{Annotation, Annotations, Dictionary};
    let engine = Engine::new(Config::default());
    let reading = engine.recognize(Input::bytes(synth("receipt-europe")), &Options::default()).unwrap();
    let mut dict = Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let mut result = reading.resolve(&mut dict).unwrap();
    let total = result.index.find("total").next().unwrap();
    let id = total.node;
    assert!(id > 0);
    let meta = result.document.node(id).unwrap().metadata();
    assert_eq!(meta[total.metadata]["amount"], Annotation::Text("12.80".into()));
    let extra = Annotations::from([
        ("app.review".into(), Annotation::Text("approved \"€\"\n".into())),
        ("priority".into(), Annotation::Integer(-1)),
    ]);
    assert!(!result.document.add_metadata(-1, &extra));
    assert!(result.document.add_metadata(id, &extra));
    assert!(result.document.add_metadata(0, &extra));
    assert_eq!(result.document.node(id).unwrap().metadata().last(), Some(&extra));
    assert_eq!(result.document.root().metadata().last(), Some(&extra));
    let json = result.to_json();
    assert_eq!(json, format!(r#"{{"document":{},"index":{}}}"#,
        result.document.to_json(&JsonOptions::default()), result.index.to_json()));
    for key in ["rows", "alternatives", "sections", "sources", "facets"] {
        assert!(result.index.to_json().contains(&format!(r#""{key}":["#)), "{key}");
    }
    assert!(json.contains(r#""app.review":"approved \"€\"\n""#));
    assert_eq!(result.document.node(id).unwrap().metadata()[total.metadata], meta[total.metadata]);
}

#[test]
fn ocr_effort_is_a_scale_with_balanced_default() {
    assert_eq!(Options::default().ocr, 2);
    for level in 0..=4 {
        assert_eq!(emon::parse_options(&format!("ocr={level}")).unwrap().options.ocr, level);
    }
    assert!(emon::parse_options("ocr=5").is_err());
}

// Two distinct pages with identical item geometry simulate a fully overlapping
// region. Reuse the receipt stream so this test needs neither OCR nor photos.
fn duplicate_receipt_pages() -> Vec<u8> {
    let src = synth("receipt-europe");
    let start = src.windows(7).position(|s| s == b"stream\n").unwrap() + 7;
    let end = src.windows(9).position(|s| s == b"endstream").unwrap();
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 226.77 650] /Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>";
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut xref = "xref\n0 7\n0000000000 65535 f \n".to_string();
    for (i, obj) in [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        page, page,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        &format!("<< /Length {} >>\nstream", end - start),
    ].iter().enumerate() {
        xref.push_str(&format!("{:010} 00000 n \n", pdf.len()));
        pdf.extend(format!("{} 0 obj\n{obj}\n", i + 1).bytes());
        if i == 5 {
            pdf.extend(&src[start..end]);
            pdf.extend(b"endstream\n");
        }
        pdf.extend(b"endobj\n");
    }
    pdf.extend(format!("{xref}trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", pdf.len()).bytes());
    pdf
}

#[test]
fn registered_receipt_sources_preserve_the_stitched_alternative() {
    use emon::interpretation::{Annotation::Text, Dictionary};
    let engine = Engine::new(Config::default());
    let read = |pdf| engine.recognize(Input::bytes(pdf), &Options::default()).unwrap();
    let mut dict = Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let maps = [[1_000_000, 0, 0, 0]; 2];
    let mut joined = synth("receipt-europe");
    let i = joined.windows(4).position(|s| s == b"Soup").unwrap();
    joined[i..i+4].copy_from_slice(b"S0up");
    let result = read(joined).resolve_with_captures(&mut dict, read(duplicate_receipt_pages()), &maps, 2).unwrap();
    assert_eq!(result.index.find("line_items").count(), 1);
    let cells: Vec<_> = (0..result.document.node_count() as i32)
        .flat_map(|n| result.document.node(n).unwrap().metadata())
        .filter(|m| m.contains_key("sourceSpace")).collect();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0]["value"], Text("Soup".into()));
    assert_eq!(cells[0]["compositeValue"], Text("S0up".into()));
    assert!(result.index.to_json().contains(r#""captureSources":[{"word":"#));
}

#[test]
fn registered_receipt_fallback_is_an_intact_resolution() {
    use emon::interpretation::Dictionary;
    let engine = Engine::new(Config::default());
    let read = |pdf| engine.recognize(Input::bytes(pdf), &Options::default()).unwrap();
    let mut dict = Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let maps = [[1_000_000, 0, 0, 0]; 2];
    let captures = || read(duplicate_receipt_pages());
    let empty = read(synth("initial-vector"));
    let fallback = empty.resolve_with_captures(&mut dict, captures(), &maps, 2).unwrap();
    assert_eq!(fallback.to_json(), captures().resolve(&mut dict).unwrap().to_json());
    let unchanged = read(synth("receipt-europe")).resolve_with_captures(&mut dict, captures(), &maps, 2).unwrap();
    assert_eq!(unchanged.to_json(), read(synth("receipt-europe")).resolve(&mut dict).unwrap().to_json());
    let one = read(synth("receipt-europe"));
    assert!(read(synth("receipt-europe")).resolve_with_captures(&mut dict, one, &maps, 2).is_err());
}

// Synthetic continuous page, with the same seeded overlap as the Kin law.
// Encode through the real image port to cover decoding and strip boundaries.
fn overlapping_photos() -> (Vec<u8>, Vec<Input>) {
    let mut seed = 913;
    let pixels: Vec<_> = (0..256 * 240).map(|_| {
        seed = (seed * 173 + 31) % 1_000_003;
        seed as u8
    }).collect();
    let photos = [0, 80].map(|row| {
        let bitmap = emon::port::Bitmap::from_bytes(256, 160, 1, &pixels[row * 256..(row + 160) * 256]);
        Input::bytes(emon::plan::png_encode(&bitmap))
    });
    (pixels, photos.into())
}

#[test]
fn registered_photos_are_continuous_and_partial_matches_abstain() {
    let engine = with_ocr();
    let (pixels, photos) = overlapping_photos();
    let joined = engine.register_photos(&photos).unwrap();
    assert_eq!(joined.maps, [[1_000_000, 0, 0, 0], [1_000_000, 0, 0, 1920]]);
    let bitmap = emon::plan::png_decode(&joined.png).unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (256, 240));
    assert_eq!(bitmap.to_bytes(), pixels);
    assert!(engine.register_photos(&photos[..1]).is_none());
    let mut mixed = photos;
    mixed.push(Input::bytes(image("png-phys300.png")));
    assert!(engine.register_photos(&mixed).is_none());
}

#[test]
fn photo_resolution_only_joins_supported_sequences() {
    let engine = with_ocr();
    let (_, mut photos) = overlapping_photos();
    let mut dict = emon::interpretation::Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
    let opts = Options::default();
    let resolve = |images: &[Input], opts: &Options, dict: &mut emon::interpretation::Dictionary| {
        engine.resolve_photos(images, opts, Some("en-US"), dict, 2).unwrap()
    };
    let result = resolve(&photos, &opts, &mut dict);
    assert_eq!(result.document.pages().len(), 1);
    let scan = Options { capture: emon::Capture::Scan, ..Options::default() };
    assert_eq!(resolve(&photos, &scan, &mut dict).document.pages().len(), 2);
    photos.reverse();
    let input = Input::images(photos.clone()).unwrap().with_locale_guess("en-US");
    let original = engine.recognize(input, &opts).unwrap().resolve(&mut dict).unwrap();
    assert_eq!(resolve(&photos, &opts, &mut dict).to_json(), original.to_json());
}

#[test]
fn automatic_receipt_registration_is_deferred_and_never_runs_in_replay() {
    use emon::interpretation::Dictionary;
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
    struct Till(Arc<AtomicUsize>);
    impl Ocr for Till {
        fn fulfil(&self, req: &emon::plan::Request, _: &emon::plan::Bitmaps, _: bool)
            -> Result<emon::plan::Answer, emon::plan::PlanError> {
            use emon::emon::oil;
            self.0.fetch_add(1, Ordering::SeqCst);
            let mut c = emon::port::Cells::new();
            let at = oil::oil_tess_begin(&mut c, req.id(), 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0);
            oil::oil_tess_block(&mut c, at, 10, 10, 230, 120, -1, 0, 0, 0, 0);
            let lines = [["Bread", "3.00"], ["Soup", "8.00"], ["Subtotal", "11.00"], ["Total", "11.00"]];
            for i in 0..4 {
                let y = 10 + i * 30;
                oil::oil_line(&mut c, at, 10, y, 230, 18, 0, 1, -1, 0, 10, y+16, 240, y+16, -1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            }
            for (i, pair) in lines.iter().enumerate() {
                for (x, text) in [10, 180].into_iter().zip(pair) {
                    let word = oil::oil_word(&mut c, at, x, 10 + i as i32 * 30, 60, 18, i as i32, 950, 0, 0, -1, 1);
                    for ch in text.chars() { oil::oil_word_cp(&mut c, at, word, ch as i32); }
                }
            }
            oil::oil_end(&mut c, at);
            let rec = (0..emon::port::cells_len(&c)).map(|i| emon::port::cells_at(&c, i)).collect();
            Ok(emon::plan::Answer { rec, bitmap: None })
        }
        fn producer(&self) -> Vec<(String, String)> { FakeOcr.producer() }
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let port = OcrPort(Arc::new(Till(calls.clone())));
    let engine = Engine::new(Config { ocr: Some(port), ..Config::default() });
    let (_, photos) = overlapping_photos();
    let input = Input::images(photos).unwrap();
    for ocr_engine in [emon::OcrEngine::Tesseract, emon::OcrEngine::AppleVision] {
        calls.store(0, Ordering::SeqCst);
        let opts = Options { ocr_engine, ..Options::default() };
        let mut dict = Dictionary::from_shards(emon::lexicons::EVERYTHING).unwrap();
        let (_, transcript) = engine.record(input.clone(), &opts).unwrap();
        let ordinary = calls.swap(0, Ordering::SeqCst);
        let reading = engine.recognize(input.clone(), &opts).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), ordinary);
        let joined = reading.resolve(&mut dict).unwrap();
        assert!(calls.load(Ordering::SeqCst) > ordinary);
        assert_eq!(joined.document.pages().len(), 1);
        assert!(joined.index.find("line_items").next().is_some());
        calls.store(0, Ordering::SeqCst);
        let replay = engine.replay_reading(input.clone(), &opts, &transcript).unwrap();
        assert_eq!(replay.resolve(&mut dict).unwrap().document.pages().len(), 2);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        for scan in [
            Options { capture: emon::Capture::Scan, ..opts.clone() },
            Options { ocr: 1, ..opts.clone() },
            Options { ocr_readings: emon::OcrReadings::Off, ..opts.clone() },
        ] {
            let reading = engine.recognize(input.clone(), &scan).unwrap();
            let before = calls.load(Ordering::SeqCst);
            assert_eq!(reading.resolve(&mut dict).unwrap().document.pages().len(), 2);
            assert_eq!(calls.load(Ordering::SeqCst), before);
        }
    }
}

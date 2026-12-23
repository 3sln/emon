//! Apple Vision (`VNRecognizeTextRequest`) as an `Ocr` port and the OIL answer it gives (K8, D901; D883, D895; dart1 section 4.2). macOS and iOS: the same framework, the same API.
//!
//! The Objective-C is `host/vision/emon_vision.m`, a thin shim that hands Vision a bitmap and returns plain C rows (a line's text, confidence, quad, its words with their boxes, its
//! other candidates). Everything that is OIL is here: the mapping below, the capabilities, the observed identity. Nothing of it needs a pack, a model or the network.
//!
//! WHAT VISION GIVES AND WHAT THE ANSWER SAYS (the mapping table is in `.claude/coord/k8v-report.md`):
//!   line         the recognised line: the observation's quad (`quad`), its top edge's angle (`angle`), its confidence (`lconf`; Vision gives one per LINE, quantized, so there is no
//!                `wconf`: every word of the line carries its line's, `ck` 2), `lg` 2 (an OS API line: it joins small gaps and splits at columns)
//!   word         the line's top candidate cut at whitespace, each word's box from `boundingBox(for: range)` (the shim falls back to cutting the quad by character position)
//!   alternatives the line's other candidates that split into the same number of words, where a word differs: word alternatives (`walts`), with the candidate's confidence, only
//!                when the request asks for symbols and alternatives (flag bit 1), as Tesseract's do
//!   language     the word language is the request's when it names one language (`wlang`, derived); Vision reports no language. A request that names none is read with Vision's
//!                every language `supportedRecognitionLanguages` has at the accurate level (P13.21b); the observed identity says how many
//! WHAT IT DOES NOT: blocks, paragraphs, block kinds, a baseline, row metrics, orientation or script detection (OSD: the answer has no `orient` or `script`, so kin judges the script
//! by its own census, D883 ruling 4, and a rotated page is not detected), a reading order (`order`: the lines are in Vision's order and kin sorts them by geometry), style, point
//! size, a dictionary flag, symbols, a thresholded image.
//! A SMALL CROP (a re-read of one cell or word) is padded with its own border colour and scaled up before Vision sees it: Vision answers nothing for a 46 x 45 pixel crop (dart1
//! section 3). A crop that still reads nothing is UNREAD, not blank (a one-line re-read that finds no text did not read; the page is not claimed empty by it).
use crate::adapter::PortInfo;
use crate::engine::Ocr;
use crate::platform::{config_text as kin_config, decode, fail, names_other_engine, prepare, unread, Prepared};
use crate::plan::{Answer, Bitmaps, PlanError, Request};
use crate::port::{cells_at, cells_len, cells_push, Cells};
use std::ffi::{c_char, CStr};
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy)]
struct EvQuad {
    x: [f64; 4],
    y: [f64; 4],
}
#[repr(C)]
struct EvWord {
    text: *mut c_char,
    quad: EvQuad,
    precise: i32,
}
#[repr(C)]
struct EvCand {
    text: *mut c_char,
    confidence: f32,
}
#[repr(C)]
struct EvLine {
    text: *mut c_char,
    confidence: f32,
    quad: EvQuad,
    nwords: i32,
    words: *mut EvWord,
    ncands: i32,
    cands: *mut EvCand,
}
#[repr(C)]
struct EvResult {
    nlines: i32,
    lines: *mut EvLine,
}

extern "C" {
    fn emon_vision_identity(out: *mut c_char, cap: usize);
    fn emon_vision_languages(out: *mut c_char, cap: usize) -> i32;
    fn emon_vision_can_detect() -> i32;
    fn emon_vision_read(
        pixels: *const u8,
        width: i32,
        height: i32,
        channels: i32,
        stride: i32,
        langs: *const *const c_char,
        nlangs: i32,
        lmode: i32,
        fast: i32,
        correct: i32,
        ncands: i32,
        out: *mut EvResult,
        err: *mut c_char,
        errcap: usize,
    ) -> i32;
    fn emon_vision_free(r: *mut EvResult);
}

/// The capabilities this engine declares (kin's `oc` bits): quad, angle, line confidence, word language, word alternatives. The same number as the engine table's ceiling.
pub const CAPS: u32 = 32 | 64 | 128 | 8192 | 1048576;
/// Of them, what Vision measures and the adapter does not derive: the quad and the line confidence.
pub const MEASURED: u32 = 32 | 128;

fn text_of(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().to_string()
    }
}

/// The requested configuration text kin builds for this engine (`oe-vision-config`).
pub fn config_text() -> String {
    kin_config(crate::emon::oil::oen_apple_vision())
}

pub struct VisionOcr {
    observed: String,
    supported: Vec<String>,
    /// the OS can detect a page's language (macOS 13+, iOS 16+)
    detect: bool,
    lock: Mutex<()>,
}

impl VisionOcr {
    pub fn new() -> Result<VisionOcr, String> {
        let mut id = vec![0 as c_char; 512];
        unsafe { emon_vision_identity(id.as_mut_ptr(), id.len()) };
        let mut observed = text_of(id.as_ptr());
        let mut langs = vec![0 as c_char; 2048];
        let supported = if unsafe { emon_vision_languages(langs.as_mut_ptr(), langs.len()) } == 0 {
            text_of(langs.as_ptr()).split(',').map(|s| s.to_string()).filter(|s| !s.is_empty()).collect()
        } else {
            vec!["en-US".to_string()]
        };
        // A request that names no language is read in two steps where the OS can detect a page's language (macOS 13+, iOS 16+): Vision detects it, which reads a Chinese or Japanese page (the
        // Latin-only set of K8 and an English-first set of every supported language both read half of one, or none); and when what it read is Latin, the page is read again with every language
        // the OS supports, English first, which reads receipts best (CORD word recall .828 and 32 of 151 line items against .815 and 31 by detection: P13.21b, D907). On an older OS it reads with
        // every supported language. No language is assumed (D038); the observed identity says which strategy ran.
        let detect = unsafe { emon_vision_can_detect() } == 1;
        if detect {
            observed.push_str(&format!("; locales=detect-then-all-supported({})", supported.len()));
        } else {
            observed.push_str(&format!("; locales=all-supported({})", supported.len()));
        }
        Ok(VisionOcr { observed, supported, detect, lock: Mutex::new(()) })
    }

    pub fn observed(&self) -> &str {
        &self.observed
    }

    pub fn info(&self) -> PortInfo {
        PortInfo {
            name: "apple-vision".to_string(),
            engine: crate::emon::oil::oen_apple_vision() as u32,
            caps: CAPS,
            measured: MEASURED,
            needs: 0,
            flags: 0, // not THREADSAFE: emon calls it one thread at a time, and the port holds a lock of its own besides
            config: config_text(),
            observed: self.observed.clone(),
            producer: Ocr::producer(self),
        }
    }
}

fn pm(conf: f32) -> i32 {
    crate::emon::oil::oil_pm((conf.clamp(0.0, 1.0) * 10000.0).round() as i32, 10)
}

// One line, read as a `Vec` of owned rows.
struct Line {
    conf: i32,
    quad: [(i32, i32); 4],
    words: Vec<(String, [i32; 4])>,
    cands: Vec<(String, i32)>,
}

impl VisionOcr {
    // One reading of a prepared bitmap: the rows, owned, in the request bitmap's pixels. `detect` lets Vision detect the page's language, else it reads with `tags`.
    fn read_lines(&self, p: &Prepared, bw: i32, bh: i32, detect: bool, tags: &[String], want_alts: bool) -> Result<Vec<Line>, PlanError> {
        let cstrs: Vec<std::ffi::CString> = tags.iter().map(|t| std::ffi::CString::new(t.as_str()).unwrap_or_default()).collect();
        let ptrs: Vec<*const c_char> = cstrs.iter().map(|c| c.as_ptr()).collect();
        let mut res = EvResult { nlines: 0, lines: std::ptr::null_mut() };
        let mut err = vec![0 as c_char; 256];
        let rc = {
            let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            unsafe {
                emon_vision_read(
                    p.pixels.as_ptr(),
                    p.width,
                    p.height,
                    p.channels,
                    p.width * p.channels,
                    if ptrs.is_empty() { std::ptr::null() } else { ptrs.as_ptr() },
                    ptrs.len() as i32,
                    detect as i32,
                    0,
                    1,
                    if want_alts { 4 } else { 0 },
                    &mut res,
                    err.as_mut_ptr(),
                    err.len(),
                )
            }
        };
        if rc != 0 {
            return Err(fail(&format!("Apple Vision: {}", text_of(err.as_ptr()))));
        }
        let mut lines: Vec<Line> = Vec::new();
        for i in 0..res.nlines.max(0) as usize {
            let l = unsafe { &*res.lines.add(i) };
            let q = l.quad;
            let quad = [0, 1, 2, 3].map(|k| (p.px(q.x[k], bw, true), p.px(q.y[k], bh, false)));
            let mut words = Vec::new();
            for k in 0..l.nwords.max(0) as usize {
                let wd = unsafe { &*l.words.add(k) };
                let xs = [0, 1, 2, 3].map(|j| p.px(wd.quad.x[j], bw, true));
                let ys = [0, 1, 2, 3].map(|j| p.px(wd.quad.y[j], bh, false));
                let (x0, x1) = (*xs.iter().min().unwrap_or(&0), *xs.iter().max().unwrap_or(&0));
                let (y0, y1) = (*ys.iter().min().unwrap_or(&0), *ys.iter().max().unwrap_or(&0));
                words.push((text_of(wd.text), [x0, y0, x1 - x0, y1 - y0]));
            }
            let mut cands = Vec::new();
            for k in 0..l.ncands.max(0) as usize {
                let c = unsafe { &*l.cands.add(k) };
                cands.push((text_of(c.text), pm(c.confidence)));
            }
            lines.push(Line { conf: pm(l.confidence), quad, words, cands });
        }
        unsafe { emon_vision_free(&mut res) };
        Ok(lines)
    }
}

/// How much of a reading's letters are Latin (per mille): none at all counts as all (a blank or digits-only reading is read in English first). Vision's detection of a Latin page and its
/// reading of a page it cannot read (Cyrillic, Thai, Hangul and kana among Latin) are told apart by this.
fn latin_share(lines: &[Line]) -> i32 {
    let (mut latin, mut total) = (0u32, 0u32);
    for l in lines {
        for (w, _) in &l.words {
            for c in w.chars().filter(|c| c.is_alphabetic()) {
                total += 1;
                if (c as u32) < 0x250 || (0x1E00..0x1F00).contains(&(c as u32)) {
                    latin += 1;
                }
            }
        }
    }
    if total == 0 { 1000 } else { (latin * 1000 / total) as i32 }
}

impl Ocr for VisionOcr {
    fn producer(&self) -> Vec<(String, String)> {
        vec![("engine".to_string(), "apple-vision".to_string()), ("observed".to_string(), self.observed.clone())]
    }

    fn fulfil(&self, req: &Request, bitmaps: &Bitmaps, _keep_binary: bool) -> Result<Answer, PlanError> {
        // another engine's request (the Tesseract fallback of a page, `emon.ofall`) is not ours: unread, as the registry answers an engine nobody registered
        if names_other_engine(req, crate::emon::oil::oen_apple_vision()) {
            return Ok(unread(req));
        }
        // the request names this engine and this configuration, or it is not ours to read
        let mut d = decode(req, bitmaps, crate::emon::oil::oen_apple_vision(), &config_text(), "Apple Vision")?;
        let langs = d.langs(crate::emon::oil::oen_apple_vision());
        // the tags Vision has at its current revision, in the request's order; a request that names none is read with every language the OS supports (no language is assumed, D038)
        let tags: Vec<String> = if langs.named == 0 {
            self.supported.clone()
        } else {
            langs.tags.iter().filter(|t| self.supported.iter().any(|s| s == *t)).cloned().collect()
        };
        if langs.named > 0 && tags.is_empty() {
            return Ok(unread(req)); // `lang-unavailable`: Vision reads none of the languages asked
        }
        let lang = langs.one;
        let want_alts = d.flags & crate::emon::ocr::ocf_symbols() != 0;
        let (single, cropped) = (d.single(), d.cropped());
        let (b, psm, flags) = (d.bitmap.clone(), d.psm, d.flags);
        let p = prepare(&b, d.rect);
        let (bw, bh) = (b.width(), b.height());
        let lines: Vec<Line> = if langs.named == 0 && self.detect {
            let first = self.read_lines(&p, bw, bh, true, &[], want_alts)?;
            if latin_share(&first) >= 850 { self.read_lines(&p, bw, bh, false, &self.supported, want_alts)? } else { first }
        } else {
            self.read_lines(&p, bw, bh, false, &tags, want_alts)?
        };
        // a re-read of a cell or a word that finds nothing did not read: it is unread, never a blank claim
        if lines.is_empty() && (cropped || single) {
            return Ok(unread(req));
        }

        let caps = if want_alts { CAPS } else { CAPS & !1048576 };
        let mut out = Cells::new();
        let at = crate::emon::oil::oil_begin(&mut out, req.id(), crate::emon::oil::oen_apple_vision(), caps as i32, MEASURED as i32, crate::emon::oil::oil_seg_from_tess(psm), 2, lang, 2);
        if at < 0 {
            return Err(fail("invalid-native-oil"));
        }
        let mut observed = Cells::new();
        for ch in self.observed.chars() {
            cells_push(&mut observed, ch as i32);
        }
        let observed_len = cells_len(&observed);
        crate::emon::oil::oil_observed(&mut out, at, &mut observed, 0, observed_len);
        for l in &lines {
            let xs = l.quad.map(|p| p.0);
            let ys = l.quad.map(|p| p.1);
            let (x0, x1) = (*xs.iter().min().unwrap_or(&0), *xs.iter().max().unwrap_or(&0));
            let (y0, y1) = (*ys.iter().min().unwrap_or(&0), *ys.iter().max().unwrap_or(&0));
            let angle = crate::emon::evidence::ev_angle(l.quad[1].0 - l.quad[0].0, l.quad[1].1 - l.quad[0].1);
            let angle = if angle > 18000 { angle - 36000 } else { angle };
            let q = &l.quad;
            crate::emon::oil::oil_line(&mut out, at, x0, y0, x1 - x0, y1 - y0, -1, l.words.len() as i32, l.conf, -1, 0, 0, 0, 0, 0, 0, 0, q[0].0, q[0].1, q[1].0, q[1].1, q[2].0, q[2].1, q[3].0, q[3].1, angle);
        }
        for (li, l) in lines.iter().enumerate() {
            // the candidates that split into as many words as the top one
            let alts: Vec<(Vec<&str>, i32)> = if want_alts { l.cands.iter().map(|(t, c)| (t.split_whitespace().collect::<Vec<_>>(), *c)).filter(|(v, _)| v.len() == l.words.len()).collect() } else { Vec::new() };
            for (wi, (text, bx)) in l.words.iter().enumerate() {
                let k = crate::emon::oil::oil_word(&mut out, at, bx[0], bx[1], bx[2], bx[3], li as i32, l.conf, lang, 0, -1, 0);
                for cp in text.chars() {
                    crate::emon::oil::oil_word_cp(&mut out, at, k, cp as i32);
                }
                let mut seen: Vec<&str> = vec![text.as_str()];
                for (words, conf) in &alts {
                    let a = words[wi];
                    if seen.contains(&a) {
                        continue;
                    }
                    seen.push(a);
                    let alt = crate::emon::oil::oil_walt(&mut out, at, k, *conf);
                    for cp in a.chars() {
                        crate::emon::oil::oil_walt_cp(&mut out, alt, cp as i32);
                    }
                }
            }
        }
        crate::emon::oil::oil_end_source(&mut out, at, flags);
        let mut validation = Cells::new();
        if crate::emon::oil::oil_record_check_bitmap(&mut out, at, bw, bh, &mut validation) != 0 {
            return Err(fail("invalid-native-oil"));
        }
        Ok(Answer { rec: (0..cells_len(&out)).map(|i| cells_at(&out, i)).collect(), bitmap: None })
    }
}
// Price-column crops are retained only until resolution. No image or OCR
// work crosses the transcript boundary. Kin decides whether to use a pair.
pub(crate) mod price_rows {
    use super::*;
    use crate::port::{bitmap_u8, Bitmap};
    use crate::processing::PriceReread;

    struct Crop {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        pixels: Vec<u8>,
    }
    pub(crate) struct Plan {
        pub height: i32,
        channels: i32,
        crops: Vec<Crop>,
    }

    pub(crate) fn accepts(runs: &mut Cells) -> bool {
        use crate::emon::evidence::{or_count, or_get, orf_engine};
        or_count(runs) > 0 && or_get(runs, 0, orf_engine()) == crate::emon::oil::oen_apple_vision()
    }

    pub(crate) fn capture(image: &Bitmap, height: i32, boxes: &Cells) -> Option<Plan> {
        if height == 0 {
            return None;
        }
        let channels = image.channels();
        let mut crops = Vec::new();
        for i in (0..cells_len(boxes)).step_by(4) {
            let [x, y, right, bottom] = [0, 1, 2, 3].map(|k| cells_at(boxes, i + k));
            let (w, h) = (right - x, bottom - y);
            let mut pixels = Vec::with_capacity((w * h * channels) as usize);
            for row in y..bottom {
                for col in x..right {
                    for c in 0..channels {
                        pixels.push(bitmap_u8(image, col, row, c) as u8);
                    }
                }
            }
            crops.push(Crop { x, y, w, h, pixels });
        }
        Some(Plan { height, channels, crops })
    }

    pub(crate) struct Observation {
        pub text: String,
        pub bounds: [i32; 4],
        pub confidence: i32,
        pub line: i32,
    }
    impl Observation {
        pub fn borrow(&self) -> PriceReread<'_> {
            PriceReread {
                text: &self.text,
                bounds: self.bounds,
                confidence: self.confidence,
                line: self.line,
            }
        }
    }
    impl Plan {
        pub fn read(&self) -> Option<Vec<Observation>> {
            // Fixed numeric recognizers for both decimal conventions. These
            // are independent of document language and never set its locale.
            let langs = [b"es-MX\0".as_ptr().cast(), b"en-US\0".as_ptr().cast()];
            let mut out = Vec::new();
            for (line, c) in self.crops.iter().enumerate() {
                let mut res = EvResult {
                    nlines: 0,
                    lines: std::ptr::null_mut(),
                };
                let mut err = [0; 256];
                let rc = unsafe {
                    emon_vision_read(
                        c.pixels.as_ptr(),
                        c.w,
                        c.h,
                        self.channels,
                        c.w * self.channels,
                        langs.as_ptr(),
                        2,
                        0,
                        0,
                        0,
                        0,
                        &mut res,
                        err.as_mut_ptr(),
                        err.len(),
                    )
                };
                if rc != 0 {
                    return None;
                }
                for i in 0..res.nlines.max(0).min(33) as usize {
                    let l = unsafe { &*res.lines.add(i) };
                    if self.height < 0 {
                        // Keep word geometry for a column strip. Whole lines include the product name.
                        for j in 0..l.nwords.max(0).min(33) as usize {
                            let word = unsafe { &*l.words.add(j) };
                            let text = text_of(word.text);
                            if text.chars().count() != 1 { continue; }
                            let x = word.quad.x.map(|v| c.x * 24 + (v.clamp(0., c.w as f64) * 24.).round() as i32);
                            let y = word.quad.y.map(|v| c.y * 24 + (v.clamp(0., c.h as f64) * 24.).round() as i32);
                            out.push(Observation {
                                text,
                                bounds: [*x.iter().min().unwrap(), *y.iter().min().unwrap(),
                                         *x.iter().max().unwrap(), *y.iter().max().unwrap()],
                                confidence: pm(l.confidence),
                                line: i as i32,
                            });
                        }
                        continue;
                    }
                    let x = l
                        .quad
                        .x
                        .map(|v| c.x * 24 + (v.clamp(0., c.w as f64) * 24.).round() as i32);
                    let y = l
                        .quad
                        .y
                        .map(|v| c.y * 24 + (v.clamp(0., c.h as f64) * 24.).round() as i32);
                    out.push(Observation {
                        text: text_of(l.text),
                        bounds: [
                            *x.iter().min().unwrap(),
                            *y.iter().min().unwrap(),
                            *x.iter().max().unwrap(),
                            *y.iter().max().unwrap(),
                        ],
                        confidence: pm(l.confidence),
                        line: line as i32,
                    });
                }
                unsafe { emon_vision_free(&mut res) }
                if out.len() > 32 {
                    return None;
                }
            }
            Some(out)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::port::bitmap_set_u8;

        struct Token { bounds: [i32; 4], text: String }

        fn token(bounds: [i32; 4], text: &str) -> Token {
            Token { bounds, text: text.into() }
        }

        fn capture(image: &Bitmap, tokens: &[Token]) -> Option<Plan> {
            let (mut words, mut text) = (Cells::new(), Cells::new());
            for t in tokens {
                let mut word = [0; 32];
                word[1..5].copy_from_slice(&t.bounds.map(|x| x * 24));
                word[11] = cells_len(&text);
                word[12] = t.text.chars().count() as i32;
                word[14] = 1000;
                for x in word { cells_push(&mut words, x); }
                for c in t.text.chars() { cells_push(&mut text, c as i32); }
            }
            crate::engine::price_crops(image, &mut words, &mut text)
        }

        #[test]
        fn bounded_crops_require_two_ink_rows_and_a_price_column() {
            let image = Bitmap::from_bytes(200, 120, 1, &vec![255; 24000]);
            let mut words = vec![
                token([10,10,50,20],"Item"), token([10,30,50,40],"Total"),
                token([10,45,50,55],"Cash"), token([135,10,180,20],"12.00"),
                token([135,28,180,58],"12.0000"),
            ];
            assert!(capture(&image,&words).is_none());
            for top in [30,45] {
                for y in top..top+9 { for x in 140..179 { bitmap_set_u8(&image,x,y,0,0); } }
            }
            let plan=capture(&image,&words).unwrap();
            assert_eq!(plan.height,240);
            assert_eq!(plan.crops.len(),2);
            assert_eq!(plan.crops[0].y,29);
            assert_eq!(plan.crops[1].y,44);
            words.push(token([140,30,179,39],"12.00"));
            assert!(capture(&image,&words).is_none());
            words.pop();
            words[3].text="12345".into();
            words[4].text="123456".into();
            assert!(capture(&image,&words).is_none());
        }
    }
}

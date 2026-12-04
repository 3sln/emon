use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::slice;
use std::thread;

use emon_financial_marks::{
    EmbeddingRule, EmbeddingTerm, FinancialEmbedding, FinancialEmbeddingRecognizer,
};
use serde_core::Deserialize;
use serde_json::Value;

const USAGE: c_int = 1;
const PACK: c_int = 2;
const MODEL: c_int = 3;
const INTERNAL: c_int = 4;

#[repr(C)]
pub struct FinancialTerm {
    tag: *const c_char,
    text: *const c_char,
    min_cosine: f64,
    exclude: c_int,
}

#[repr(C)]
pub struct FinancialError {
    code: c_int,
    message: [c_char; 512],
}

pub struct RecognizerHandle {
    scorer: FinancialEmbeddingRecognizer,
    source: String,
}

// Only the types and entry points from the public emon.h Model ABI are needed.
#[repr(C)]
pub struct ModelHandle {
    _opaque: [u8; 0],
}

#[repr(C)]
#[derive(Default)]
struct CoreBuffer {
    data: *mut u8,
    len: usize,
}

impl Drop for CoreBuffer {
    fn drop(&mut self) {
        unsafe { emon_free_buf(self) };
    }
}

#[repr(C)]
#[derive(Default)]
struct CoreError {
    code: c_int,
    name: *mut c_char,
    message: *mut c_char,
}

impl CoreError {
    fn message(&self, fallback: &str) -> String {
        if self.message.is_null() {
            fallback.into()
        } else {
            unsafe { CStr::from_ptr(self.message).to_string_lossy().into_owned() }
        }
    }
}

impl Drop for CoreError {
    fn drop(&mut self) {
        unsafe { emon_free_error(self) };
    }
}

#[repr(C)]
struct CoreMark {
    node_id: i32,
    start: i32,
    length: i32,
    tag: *const c_char,
    source: *const c_char,
    confidence: f64,
    has_confidence: c_int,
}

extern "C" {
    fn emon_model_json(
        model: *const ModelHandle,
        pretty: c_int,
        out: *mut CoreBuffer,
        err: *mut CoreError,
    ) -> c_int;
    fn emon_model_with_marks(
        model: *const ModelHandle,
        marks: *const CoreMark,
        n: usize,
        out: *mut *mut ModelHandle,
        err: *mut CoreError,
    ) -> c_int;
    fn emon_free_buf(buffer: *mut CoreBuffer);
    fn emon_free_error(error: *mut CoreError);
}

struct Failure(c_int, String);

impl Failure {
    fn usage(message: impl Into<String>) -> Self {
        Self(USAGE, message.into())
    }

    fn model(message: impl Into<String>) -> Self {
        Self(MODEL, message.into())
    }

    fn internal(message: impl Into<String>) -> Self {
        Self(INTERNAL, message.into())
    }
}

fn write_result(err: *mut FinancialError, code: c_int, message: &str) -> c_int {
    if let Some(err) = unsafe { err.as_mut() } {
        *err = FinancialError {
            code,
            message: [0; 512],
        };
        let mut end = message.len().min(err.message.len() - 1);
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        unsafe { ptr::copy_nonoverlapping(message.as_ptr(), err.message.as_mut_ptr().cast(), end) };
    }
    -code
}

fn guarded(err: *mut FinancialError, operation: impl FnOnce() -> Result<(), Failure>) -> c_int {
    match catch_unwind(AssertUnwindSafe(operation)) {
        Ok(Ok(())) => write_result(err, 0, ""),
        Ok(Err(Failure(code, message))) => write_result(err, code, &message),
        Err(_) => write_result(err, INTERNAL, "the financial annotations pass failed"),
    }
}

unsafe fn input_slice<'a, T>(ptr: *const T, len: usize) -> Option<&'a [T]> {
    if len == 0 {
        return Some(&[]);
    }
    if ptr.is_null() || len > isize::MAX as usize / std::mem::size_of::<T>() {
        return None;
    }
    Some(unsafe { slice::from_raw_parts(ptr, len) })
}

unsafe fn input_text<'a>(text: *const c_char) -> Option<&'a str> {
    if text.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(text) }.to_str().ok()
}

fn identifier(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b"._:/-".contains(&b))
}

/// # Safety
/// Every nonnull input pointer must be valid for the documented read or write.
#[no_mangle]
pub unsafe extern "C" fn emon_financial_create(
    manifest: *const u8,
    manifest_len: usize,
    weights: *const u8,
    weights_len: usize,
    source: *const c_char,
    terms: *const FinancialTerm,
    n: usize,
    out: *mut *mut RecognizerHandle,
    err: *mut FinancialError,
) -> c_int {
    guarded(err, || {
        let out = unsafe { out.as_mut() }
            .ok_or_else(|| Failure::usage("missing recognizer output slot"))?;
        *out = ptr::null_mut();
        let manifest = unsafe { input_slice(manifest, manifest_len) }
            .ok_or_else(|| Failure::usage("invalid manifest byte span"))?;
        let weights = unsafe { input_slice(weights, weights_len) }
            .ok_or_else(|| Failure::usage("invalid weights byte span"))?;
        let terms = unsafe { input_slice(terms, n) }
            .filter(|terms| !terms.is_empty())
            .ok_or_else(|| Failure::usage("expected a nonempty terms array"))?;
        let source = unsafe { source_name(source) }?;

        let mut rules = BTreeMap::<String, EmbeddingRule>::new();
        for term in terms {
            let tag = unsafe { input_text(term.tag) }
                .filter(|text| identifier(text))
                .ok_or_else(|| Failure::usage("invalid mark tag identifier"))?;
            let text = unsafe { input_text(term.text) }
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| Failure::usage("invalid mark term"))?;
            let rule = rules.entry(tag.to_owned()).or_default();
            let target = match term.exclude {
                0 => &mut rule.include,
                1 => &mut rule.exclude,
                _ => return Err(Failure::usage("exclude must be 0 or 1")),
            };
            target.push(EmbeddingTerm {
                text: text.to_owned(),
                min_cosine: term.min_cosine,
            });
        }

        let embedding = FinancialEmbedding::load(manifest, weights)
            .map_err(|e| Failure(PACK, e.to_string()))?;
        let scorer = FinancialEmbeddingRecognizer::new(embedding, rules)
            .map_err(|e| Failure::usage(e.to_string()))?;
        *out = Box::into_raw(Box::new(RecognizerHandle {
            scorer,
            source: source.into(),
        }));
        Ok(())
    })
}

/// # Safety
/// Every nonnull input pointer must be valid for the documented read or write.
#[no_mangle]
pub unsafe extern "C" fn emon_financial_create_default(
    source: *const c_char,
    terms: *const FinancialTerm,
    n: usize,
    out: *mut *mut RecognizerHandle,
    err: *mut FinancialError,
) -> c_int {
    if let Some((manifest, weights)) = bundled_bytes() {
        unsafe {
            emon_financial_create(
                manifest.as_ptr(),
                manifest.len(),
                weights.as_ptr(),
                weights.len(),
                source,
                terms,
                n,
                out,
                err,
            )
        }
    } else {
        unsafe { missing_bundle(out, err) }
    }
}

unsafe fn source_name<'a>(source: *const c_char) -> Result<&'a str, Failure> {
    if source.is_null() {
        Ok("financial")
    } else {
        unsafe { input_text(source) }
            .filter(|text| identifier(text))
            .ok_or_else(|| Failure::usage("invalid mark source identifier"))
    }
}

fn bundled_bytes() -> Option<(&'static [u8], &'static [u8])> {
    #[cfg(feature = "bundled-pack")]
    {
        Some((
            include_bytes!(concat!(env!("OUT_DIR"), "/manifest.json")),
            include_bytes!(concat!(env!("OUT_DIR"), "/weights.i8")),
        ))
    }
    #[cfg(not(feature = "bundled-pack"))]
    {
        None
    }
}

unsafe fn missing_bundle(out: *mut *mut RecognizerHandle, err: *mut FinancialError) -> c_int {
    guarded(err, || {
        let out = unsafe { out.as_mut() }
            .ok_or_else(|| Failure::usage("missing recognizer output slot"))?;
        *out = ptr::null_mut();
        Err(Failure(
            PACK,
            "this add-on has no embedded financial embedding".into(),
        ))
    })
}

struct OwnedMark {
    node_id: i32,
    start: i32,
    length: i32,
    tag: CString,
    source: CString,
    confidence: Option<f64>,
}

impl OwnedMark {
    fn new(
        node_id: i32,
        start: i32,
        length: i32,
        tag: &str,
        source: &str,
        confidence: Option<f64>,
    ) -> Result<Self, Failure> {
        Ok(Self {
            node_id,
            start,
            length,
            tag: CString::new(tag).map_err(|_| Failure::model("invalid tag in Model marks"))?,
            source: CString::new(source)
                .map_err(|_| Failure::model("invalid source in Model marks"))?,
            confidence,
        })
    }

    fn as_core(&self) -> CoreMark {
        CoreMark {
            node_id: self.node_id,
            start: self.start,
            length: self.length,
            tag: self.tag.as_ptr(),
            source: self.source.as_ptr(),
            confidence: self.confidence.unwrap_or_default(),
            has_confidence: c_int::from(self.confidence.is_some()),
        }
    }
}

fn integer(value: &Value, key: &str) -> Result<i32, Failure> {
    value[key]
        .as_i64()
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| Failure::model(format!("invalid {key} in Model JSON")))
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, Failure> {
    value[key]
        .as_str()
        .ok_or_else(|| Failure::model(format!("invalid {key} in Model JSON")))
}

fn text_breaks(node: &Value) -> Option<Vec<usize>> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    let values = node.get("textBreaks")?.as_array()?;
    if values.is_empty() {
        return None;
    }
    values
        .iter()
        .map(|value| {
            let number = value.as_u64().or_else(|| {
                let float = value.as_f64()?;
                (float.is_finite()
                    && float >= 0.0
                    && float <= MAX_SAFE_INTEGER
                    && float.fract() == 0.0)
                    .then_some(float as u64)
            })?;
            usize::try_from(number).ok()
        })
        .collect()
}

fn collect_marks(json: &[u8], handle: &RecognizerHandle) -> Result<Vec<OwnedMark>, Failure> {
    let mut decoder = serde_json::Deserializer::from_slice(json);
    // The canonical Model's 200-level tree expands into two nested JSON values per level.
    // Both parsing and destruction happen on the annotation worker's own stack.
    decoder.disable_recursion_limit();
    let model = Value::deserialize(&mut decoder).map_err(|e| Failure::model(e.to_string()))?;
    decoder.end().map_err(|e| Failure::model(e.to_string()))?;
    let mut pending = Vec::new();
    if let Some(furniture) = model["furniture"].as_array() {
        pending.extend(furniture.iter().rev().map(|node| (node, false)));
    }
    let body = &model["body"];
    if body["kind"].as_str() != Some("document") {
        return Err(Failure::model("the Model has no document body"));
    }
    pending.push((body, true));

    let mut output = Vec::new();
    while let Some((node, is_body)) = pending.pop() {
        if let Some(children) = node["children"].as_array() {
            pending.extend(children.iter().rev().map(|node| (node, is_body)));
        }
        if !matches!(
            node["kind"].as_str(),
            Some("heading" | "paragraph" | "cell")
        ) {
            continue;
        }
        let id = integer(node, "id")?;
        if let Some(marks) = node["marks"].as_array() {
            for mark in marks {
                let source = text(mark, "source")?;
                if !is_body || source != handle.source {
                    output.push(OwnedMark::new(
                        id,
                        integer(mark, "start")?,
                        integer(mark, "length")?,
                        text(mark, "tag")?,
                        source,
                        mark["confidence"].as_f64(),
                    )?);
                }
            }
        }
        if is_body {
            if let Some(text) = node["text"].as_str() {
                let mut seen = std::collections::HashSet::new();
                let breaks = text_breaks(node);
                let is_cell = node["kind"].as_str() == Some("cell");
                for mark in handle
                    .scorer
                    .recognize_model_text(id, text, breaks.as_deref(), is_cell)
                {
                    if seen.insert((mark.start, mark.length, mark.tag.clone())) {
                        output.push(OwnedMark::new(
                            id,
                            mark.start,
                            mark.length,
                            &mark.tag,
                            &handle.source,
                            mark.confidence,
                        )?);
                    }
                }
            }
        }
    }
    Ok(output)
}

fn marks_on_worker(json: &[u8], handle: &RecognizerHandle) -> Result<Vec<OwnedMark>, Failure> {
    thread::scope(|scope| {
        thread::Builder::new()
            .name("emon-financial-marks".into())
            .stack_size(8 * 1024 * 1024)
            .spawn_scoped(scope, || collect_marks(json, handle))
            .map_err(|err| Failure::internal(format!("starting annotation worker: {err}")))?
            .join()
            .map_err(|_| Failure::internal("the annotation worker failed"))?
    })
}

/// # Safety
/// The recognizer and Model must be valid live handles. The Model must not be
/// in use by another thread. Nonnull output pointers must be writable.
#[no_mangle]
pub unsafe extern "C" fn emon_financial_annotate(
    recognizer: *const RecognizerHandle,
    model: *const ModelHandle,
    out: *mut *mut ModelHandle,
    err: *mut FinancialError,
) -> c_int {
    guarded(err, || {
        let out =
            unsafe { out.as_mut() }.ok_or_else(|| Failure::usage("missing Model output slot"))?;
        *out = ptr::null_mut();
        let handle =
            unsafe { recognizer.as_ref() }.ok_or_else(|| Failure::usage("missing recognizer"))?;
        if model.is_null() {
            return Err(Failure::usage("missing Model"));
        }

        let mut core_error = CoreError::default();
        let mut buffer = CoreBuffer::default();
        if unsafe { emon_model_json(model, 0, &mut buffer, &mut core_error) } != 0 {
            return Err(Failure::model(
                core_error.message("could not read the Model"),
            ));
        }
        let json = unsafe { input_slice(buffer.data, buffer.len) }
            .ok_or_else(|| Failure::model("missing Model JSON"))?;
        let owned = marks_on_worker(json, handle)?;
        let marks: Vec<_> = owned.iter().map(OwnedMark::as_core).collect();
        let data = if marks.is_empty() {
            ptr::null()
        } else {
            marks.as_ptr()
        };
        if unsafe { emon_model_with_marks(model, data, marks.len(), out, &mut core_error) } != 0 {
            return Err(Failure::model(
                core_error.message("could not attach Model marks"),
            ));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{collect_marks, text_breaks, RecognizerHandle};
    use emon_financial_marks::{
        EmbeddingRule, EmbeddingTerm, FinancialEmbedding, FinancialEmbeddingRecognizer,
    };
    use serde_json::{json, Value};
    use sha2::{Digest, Sha256};

    fn recognizer() -> RecognizerHandle {
        let mut entropy = 314_159u32;
        let weights: Vec<_> = (0..512 * 16)
            .map(|_| {
                entropy ^= entropy << 13;
                entropy ^= entropy >> 17;
                entropy ^= entropy << 5;
                entropy as u8
            })
            .collect();
        let sha = Sha256::digest(&weights)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let manifest = json!({
            "format": "emon-label-embedding/1",
            "model": "c-candidate-fixture",
            "buckets": 512,
            "dimensions": 16,
            "weight_scale": 0.01,
            "weights_sha256": sha
        });
        let embedding =
            FinancialEmbedding::load(manifest.to_string().as_bytes(), &weights).unwrap();
        let include = [
            "Total",
            "Total due",
            "2 Total due",
            "Dato",
            "Hora",
            "Ho\u{0307}ra",
            "Ostopäivä",
        ]
        .into_iter()
        .map(|text| EmbeddingTerm {
            text: text.to_owned(),
            min_cosine: 0.999999,
        })
        .collect();
        let mark = BTreeMap::from([(
            "payable_total".into(),
            EmbeddingRule {
                include,
                exclude: Vec::new(),
            },
        )]);
        RecognizerHandle {
            scorer: FinancialEmbeddingRecognizer::new(embedding, mark).unwrap(),
            source: "finance/test".into(),
        }
    }

    fn model_with_node(kind: &str, text: &str, breaks: Option<Value>) -> Vec<u8> {
        let mut node = json!({"id": 7, "kind": kind, "text": text});
        if let Some(breaks) = breaks {
            node["textBreaks"] = breaks;
        }
        json!({"body":{"kind":"document","children":[node]}})
            .to_string()
            .into_bytes()
    }

    #[test]
    fn text_breaks_accept_only_safe_integer_arrays() {
        assert_eq!(
            text_breaks(&json!({"textBreaks": [3, 8.0]})),
            Some(vec![3, 8])
        );
        assert_eq!(text_breaks(&json!({"textBreaks": [3, 8.5]})), None);
        assert_eq!(text_breaks(&json!({"textBreaks": [3, null]})), None);
        assert_eq!(text_breaks(&json!({"textBreaks": []})), None);
        assert_eq!(text_breaks(&json!({})), None);
    }

    #[test]
    fn model_candidate_policy_is_shared_and_cell_quantity_guarded() {
        let scorer = recognizer();
        let cell = model_with_node("cell", "2 Total due 35.00", Some(json!([2])));
        let marks = collect_marks(&cell, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].start, 2);
        assert_eq!(marks[0].length, 9);
        assert_eq!(marks[0].tag.to_str().unwrap(), "payable_total");

        let paragraph = model_with_node("paragraph", "2 Total due 35.00", Some(json!([2])));
        let marks =
            collect_marks(&paragraph, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
        assert_eq!(marks.len(), 1);
        assert_eq!((marks[0].start, marks[0].length), (0, 11));

        let invalid_break = model_with_node("cell", "2 Total due 35.00", Some(json!([1])));
        let marks = collect_marks(&invalid_break, &scorer)
            .unwrap_or_else(|failure| panic!("{}", failure.1));
        assert_eq!(marks.len(), 1);
        assert_eq!((marks[0].start, marks[0].length), (0, 11));

        let multiline = model_with_node("cell", "2 Total due\n35.00", Some(json!([2])));
        let marks =
            collect_marks(&multiline, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
        assert_eq!(marks.len(), 1);
        assert_eq!((marks[0].start, marks[0].length), (0, 11));

        let dotted = model_with_node("cell", "Cashier: Total. 31", Some(json!([9, 15])));
        let marks =
            collect_marks(&dotted, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
        assert!(marks.iter().any(|mark| mark.start == 9
            && mark.length == 6
            && mark.tag.to_str().unwrap() == "payable_total"));

        for text in [
            "Cashier: Total: 31",
            "Cashier: Total\r: 31",
            "Cashier: Total\n: 31",
        ] {
            let boundary = model_with_node("cell", text, Some(json!([9, 14])));
            let marks =
                collect_marks(&boundary, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
            assert!(!marks
                .iter()
                .any(|mark| mark.tag.to_str().unwrap() == "payable_total"));
        }

        let equals = model_with_node("cell", "Total = Subtotal = VAT =", None);
        let marks =
            collect_marks(&equals, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].length, 5);
        assert_eq!(marks[0].tag.to_str().unwrap(), "payable_total");
    }

    #[test]
    fn paired_leading_label_candidates_use_valid_scalar_layout_context() {
        let scorer = recognizer();
        let text = "Dato\tHo\u{0307}ra\tKøbsdato 06.03.2026 12:35 42";
        let model = model_with_node("paragraph", text, Some(json!([5, 11, 20])));
        let marks =
            collect_marks(&model, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
        assert_eq!(marks.len(), 2);
        assert_eq!(
            marks
                .iter()
                .map(|mark| (mark.start, mark.length))
                .collect::<Vec<_>>(),
            [(0, 4), (5, 5)]
        );

        for (text, breaks) in [
            ("Dato\tHora\tKøbsdato 06.03.2026 12:35 42", json!([5, 10])),
            (
                "Dato\tHora\tKøbsdato 06.03.2026 12:35 x",
                json!([5, 10, 18]),
            ),
            (
                "Dato\tHora\tKøbsdato\n06.03.2026 12:35 42",
                json!([5, 10, 18]),
            ),
            (
                "Dato\tHora\u{00a0}Købsdato 06.03.2026 12:35 42",
                json!([5, 10, 20]),
            ),
        ] {
            let model = model_with_node("paragraph", text, Some(breaks));
            let marks =
                collect_marks(&model, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
            assert!(!marks.iter().any(|mark| mark.length == 4 && mark.start == 0));
            assert!(!marks.iter().any(|mark| mark.length == 4 && mark.start == 5));
        }
    }

    #[test]
    fn slash_reference_label_is_added_before_structured_numeric_run() {
        let scorer = recognizer();
        let text = "Kuitti nro: 13041 / Ostopäivä 27.03.2023";
        let model = model_with_node("paragraph", text, None);
        let marks =
            collect_marks(&model, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
        let start = text.find("Ostopäivä").unwrap() as i32;
        assert!(marks.iter().any(|mark| {
            mark.start == start && mark.length == 9 && mark.tag.to_str().unwrap() == "payable_total"
        }));

        for text in [
            "Kuitti nro: 13041/Ostopäivä 27.03.2023",
            "Kuitti nro: 13041 / Ostopäivä",
            "Kuitti nro: 13041 / Ostopäivä 27.03",
            "Kuitti nro: ABC13041 / Ostopäivä 27.03.2023",
            "Kuitti nro: 12345678901234567 / Ostopäivä 27.03.2023",
        ] {
            let model = model_with_node("paragraph", text, None);
            let marks =
                collect_marks(&model, &scorer).unwrap_or_else(|failure| panic!("{}", failure.1));
            assert!(!marks
                .iter()
                .any(|mark| mark.length == 9 && mark.tag.to_str().unwrap() == "payable_total"));
        }
    }
}

/// # Safety
/// The recognizer is null or is a live handle returned by emon_financial_create.
#[no_mangle]
pub unsafe extern "C" fn emon_financial_free(recognizer: *mut RecognizerHandle) {
    if !recognizer.is_null() {
        drop(unsafe { Box::from_raw(recognizer) });
    }
}

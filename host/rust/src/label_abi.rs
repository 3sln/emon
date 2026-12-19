// Shared by native C, the core Wasm SDK, and the standalone marks Wasm.
use crate::label::{label_cosine, label_vectors, saved_label_spans};

unsafe fn input<'a, T>(ptr: *const T, len: usize) -> Option<&'a [T]> {
    if len == 0 {
        return Some(&[]);
    }
    if ptr.is_null() || len > isize::MAX as usize / std::mem::size_of::<T>() {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(ptr, len) })
}

unsafe fn output(ptr: *mut i32, capacity: usize, values: &[i32]) -> i32 {
    let Ok(length) = i32::try_from(values.len()) else { return -1 };
    if !values.is_empty() && !ptr.is_null() && values.len() <= capacity {
        unsafe { std::ptr::copy_nonoverlapping(values.as_ptr(), ptr, values.len()) };
    }
    length
}

#[no_mangle]
pub unsafe extern "C" fn emon_label_vectors(
    text: *const u8, text_len: usize, buckets: i32, weights: *const u8, weights_len: usize,
    params: *const i32, params_len: usize, ocr_fold: i32, out: *mut i32, capacity: usize,
) -> i32 {
    let Some(text) = unsafe { input(text, text_len) }.and_then(|v| std::str::from_utf8(v).ok()) else { return -1 };
    let Some(weights) = (unsafe { input(weights, weights_len) }) else { return -1 };
    let Some(params) = (unsafe { input(params, params_len) }) else { return -1 };
    let values = label_vectors(text, buckets, weights, params, ocr_fold != 0);
    unsafe { output(out, capacity, &values) }
}

#[no_mangle]
pub unsafe extern "C" fn emon_label_cosine(
    vectors: *const i32, vectors_len: usize, term: *const i32, term_len: usize,
) -> i32 {
    let Some(vectors) = (unsafe { input(vectors, vectors_len) }) else { return i32::MIN };
    let Some(term) = (unsafe { input(term, term_len) }) else { return i32::MIN };
    label_cosine(vectors, term).unwrap_or(i32::MIN)
}

#[no_mangle]
pub unsafe extern "C" fn emon_saved_label_spans(
    text: *const u8, text_len: usize, breaks: *const i32, breaks_len: usize, lines: *const i32,
    lines_len: usize, regions: *const i32, regions_len: usize, cell: i32, out: *mut i32, capacity: usize,
) -> i32 {
    let Some(text) = unsafe { input(text, text_len) }.and_then(|v| std::str::from_utf8(v).ok()) else { return -1 };
    let Some(breaks) = (unsafe { input(breaks, breaks_len) }) else { return -1 };
    let Some(lines) = (unsafe { input(lines, lines_len) }) else { return -1 };
    let Some(regions) = (unsafe { input(regions, regions_len) }) else { return -1 };
    let spans = saved_label_spans(text, breaks, lines, regions, cell != 0);
    let values: Vec<_> = spans.into_iter().flat_map(|(start, length, _)| [start, length]).collect();
    unsafe { output(out, capacity, &values) }
}

#[no_mangle]
pub unsafe extern "C" fn emon_label_normalize(text: *const u8, len: usize, out: *mut i32, capacity: usize) -> i32 {
    let Some(text) = unsafe { input(text, len) }.and_then(|v| std::str::from_utf8(v).ok()) else { return -1 };
    let values: Vec<_> = crate::label::normalize_label(text).chars().map(|cp| cp as i32).collect();
    unsafe { output(out, capacity, &values) }
}

#[no_mangle]
pub unsafe extern "C" fn emon_label_features(text: *const u8, len: usize, buckets: i32, out: *mut i32, capacity: usize) -> i32 {
    let Some(text) = unsafe { input(text, len) }.and_then(|v| std::str::from_utf8(v).ok()) else { return -1 };
    if !(1..=65536).contains(&buckets) || (buckets & (buckets - 1)) != 0 { return -1 }
    let values: Vec<_> = crate::label::label_features(text, buckets).into_iter().flat_map(|(bucket, count)| [bucket, count]).collect();
    unsafe { output(out, capacity, &values) }
}

#[no_mangle]
pub unsafe extern "C" fn emon_label_digest(bytes: *const u8, len: usize) -> u32 {
    unsafe { input(bytes, len) }.map(crate::label::label_digest).unwrap_or_default()
}

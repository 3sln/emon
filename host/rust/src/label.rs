// Host boundary for the fixed-point label pipeline, shared by the standalone bundle.
use crate::emon::labelembed::{le_blake2s32, le_candidate, le_embed, le_features, le_max_cosine, le_normalize};
use crate::emon::markspan::ms_candidates;
use crate::port::{cells_at, cells_len, cells_push, Cells};

pub const Q30: f64 = 1_073_741_824.0;

fn cells(values: impl IntoIterator<Item = i32>) -> Cells {
    let mut out = Cells::new();
    for value in values {
        cells_push(&mut out, value);
    }
    out
}

fn values(out: &Cells) -> Vec<i32> {
    (0..cells_len(out)).map(|i| cells_at(out, i)).collect()
}

pub fn label_parameters(scales: &[f64], bias: &[f64]) -> Result<Vec<i32>, String> {
    if scales.is_empty() || scales.len() != bias.len() {
        return Err("invalid financial embedding axes".into());
    }
    let largest = scales.iter().copied().fold(0.0, f64::max);
    let mut parameters = Vec::with_capacity(scales.len() * 2);
    for (axis, (&scale, &bias)) in scales.iter().zip(bias).enumerate() {
        let scale = scale / largest;
        let bias = bias / largest;
        const Q24: f64 = 16_777_216.0;
        if !(1.0 / 4096.0..=1.0).contains(&scale) {
            return Err(format!("weight_scales[{axis}] outside fixed-point profile"));
        }
        let bound = f64::from(i32::MAX) / Q24;
        if !(-bound..=bound).contains(&bias) {
            return Err(format!("bias[{axis}] outside fixed-point profile"));
        }
        parameters.push((scale * Q24).round() as i32);
        parameters.push((bias * Q24).round() as i32);
    }
    Ok(parameters)
}

/// Q30 vectors for the literal text and, optionally, its OCR scoring variants.
pub fn label_vectors(text: &str, buckets: i32, weights: &[u8], parameters: &[i32], ocr_fold: bool) -> Vec<i32> {
    let dims = parameters.len() / 2;
    if !(1..=256).contains(&dims) || parameters.len() % 2 != 0
        || !(1..=65536).contains(&buckets) || (buckets & (buckets - 1)) != 0
        || weights.len() != buckets as usize * dims
    {
        return Vec::new();
    }
    let mut src = cells(text.chars().take(121).map(|ch| ch as i32));
    let n = cells_len(&src);
    let mut params = cells(parameters.iter().copied());
    let (mut out, mut pairs, mut words, mut work) = (Cells::new(), Cells::new(), Cells::new(), Cells::new());
    if ocr_fold {
        le_candidate(&mut src, 0, n, buckets, weights, &mut params, dims as i32,
            &mut out, &mut Cells::new(), &mut Cells::new(), &mut pairs, &mut words, &mut work);
    } else {
        le_embed(&mut src, 0, n, buckets, weights, &mut params, dims as i32, &mut out, &mut pairs, &mut words, &mut work);
    }
    values(&out)
}

/// Maximum cosine in Q30. An empty or malformed vector set yields no score.
pub fn label_cosine(candidates: &[i32], term: &[i32]) -> Option<i32> {
    let dims = term.len();
    if !(1..=256).contains(&dims) || candidates.is_empty() || candidates.len() % dims != 0 {
        return None;
    }
    Some(le_max_cosine(&mut cells(candidates.iter().copied()), 0, (candidates.len() / dims) as i32,
        &mut cells(term.iter().copied()), 0, dims as i32))
}

pub fn normalize_label(text: &str) -> String {
    let mut src = cells(text.chars().map(|ch| ch as i32));
    let mut out = Cells::new();
    let n = cells_len(&src);
    le_normalize(&mut src, 0, n, &mut out, &mut Cells::new());
    values(&out).into_iter().filter_map(|cp| char::from_u32(cp as u32)).collect()
}

pub fn label_features(text: &str, buckets: i32) -> Vec<(i32, i32)> {
    let mut src = cells(text.chars().take(121).map(|ch| ch as i32));
    let n = cells_len(&src);
    let mut out = Cells::new();
    le_features(&mut src, 0, n, buckets, &mut out, &mut Cells::new(), &mut Cells::new());
    values(&out).chunks_exact(2).map(|row| (row[0], row[1])).collect()
}

pub fn label_digest(input: &[u8]) -> u32 {
    le_blake2s32(&mut cells(input.iter().copied().map(i32::from)), 0, input.len() as i32) as u32
}

pub fn label_spans(text: &str, breaks: &[i32]) -> Vec<(i32, i32, String)> {
    let chars: Vec<_> = text.chars().collect();
    let mut src = cells(chars.iter().map(|&ch| ch as i32));
    let mut breaks = cells(breaks.iter().copied());
    let mut out = Cells::new();
    let (n, bn) = (cells_len(&src), cells_len(&breaks));
    ms_candidates(&mut src, 0, n, &mut breaks, 0, bn, &mut out, &mut Cells::new());
    values(&out).chunks_exact(2).map(|row| {
        let (start, len) = (row[0], row[1]);
        (start, len, chars[start as usize..(start + len) as usize].iter().collect())
    }).collect()
}

pub fn saved_label_spans(text: &str, breaks: &[i32], lines: &[i32], regions: &[i32], cell: bool) -> Vec<(i32, i32, String)> {
    let mut src = cells(text.chars().map(|ch| ch as i32));
    let mut breaks = cells(breaks.iter().copied());
    let mut lines = cells(lines.iter().copied());
    let mut regions = cells(regions.iter().copied());
    let mut out = Cells::new();
    crate::emon::markspan::ms_saved_breaks(&mut src, &mut breaks, &mut lines, &mut regions, cell, &mut out);
    label_spans(text, &values(&out))
}

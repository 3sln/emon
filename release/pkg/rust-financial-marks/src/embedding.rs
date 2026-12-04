use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::model::{features, LABEL_LIMIT};
use crate::PackError;

const FORMAT: &str = "emon-label-embedding/1";

/// An immutable signed int8 projection that embeds text as a unit vector.
#[derive(Clone, Debug)]
pub struct FinancialEmbedding {
    model: String,
    buckets: usize,
    multipliers: Vec<f64>,
    offsets: Vec<f64>,
    weights: Vec<i8>,
}

impl FinancialEmbedding {
    /// Verify the JSON manifest and copy the row-major signed weights.
    pub fn load(manifest: &[u8], weights: &[u8]) -> Result<Self, PackError> {
        let manifest: Value = serde_json::from_slice(manifest).map_err(|_| invalid_manifest())?;
        if manifest["format"].as_str() != Some(FORMAT) {
            return Err(invalid_manifest());
        }
        let model = manifest["model"]
            .as_str()
            .filter(|model| {
                let mut bytes = model.bytes();
                bytes
                    .next()
                    .is_some_and(|byte| byte.is_ascii_alphanumeric())
                    && bytes.all(|byte| byte.is_ascii_alphanumeric() || b"._:/-".contains(&byte))
            })
            .ok_or_else(invalid_manifest)?;
        let buckets = shape_size(&manifest["buckets"], 65_536)
            .filter(|buckets| buckets.is_power_of_two())
            .ok_or_else(invalid_manifest)?;
        let dimensions = shape_size(&manifest["dimensions"], 256).ok_or_else(invalid_manifest)?;
        let checksum = manifest["weights_sha256"]
            .as_str()
            .filter(|digest| {
                digest.len() == 64
                    && digest
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            })
            .ok_or_else(invalid_manifest)?;

        let scales = match (manifest.get("weight_scale"), manifest.get("weight_scales")) {
            (Some(scale), None) => finite(scale).map(|scale| vec![scale; dimensions]),
            (None, Some(scales)) => axes(scales, dimensions),
            _ => None,
        }
        .filter(|scales| scales.iter().all(|&scale| scale > 0.0))
        .ok_or_else(|| PackError("invalid financial embedding manifest scales".into()))?;
        let bias = match manifest.get("bias") {
            Some(bias) => axes(bias, dimensions)
                .ok_or_else(|| PackError("invalid financial embedding manifest bias".into()))?,
            None => vec![0.0; dimensions],
        };
        if weights.len() != buckets * dimensions {
            return Err(PackError(
                "invalid financial embedding weight length".into(),
            ));
        }
        let digest = Sha256::digest(weights)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        if digest != checksum {
            return Err(PackError(
                "financial embedding weight checksum mismatch".into(),
            ));
        }

        // Divide every coordinate by one common magnitude before projection.
        let magnitude = scales
            .iter()
            .copied()
            .chain(bias.iter().map(|value| value.abs()))
            .fold(0.0, f64::max);
        Ok(Self {
            model: model.to_owned(),
            buckets,
            multipliers: scales.into_iter().map(|value| value / magnitude).collect(),
            offsets: bias.into_iter().map(|value| value / magnitude).collect(),
            weights: weights.iter().map(|&byte| byte as i8).collect(),
        })
    }

    /// The model identifier recorded in the manifest.
    pub fn model_id(&self) -> &str {
        &self.model
    }

    /// The length of each returned vector.
    pub fn dimensions(&self) -> usize {
        self.multipliers.len()
    }

    /// Project hashed label features or return `None` for empty or zero projections.
    pub fn embed(&self, text: &str) -> Option<Vec<f64>> {
        if text.chars().count() > LABEL_LIMIT {
            return None;
        }
        let mut sums = vec![0i64; self.dimensions()];
        let mut input_squared = 0i64;
        for (bucket, count) in features(text, self.buckets) {
            input_squared += count * count;
            let row = bucket * sums.len();
            for (axis, sum) in sums.iter_mut().enumerate() {
                *sum += count * i64::from(self.weights[row + axis]);
            }
        }
        if input_squared == 0 {
            return None;
        }
        let input_norm = (input_squared as f64).sqrt();
        let mut projected: Vec<_> = sums
            .into_iter()
            .enumerate()
            .map(|(axis, sum)| {
                (sum as f64 / input_norm) * self.multipliers[axis] + self.offsets[axis]
            })
            .collect();
        let norm = projected.iter().copied().fold(0.0, f64::hypot);
        if norm == 0.0 {
            return None;
        }
        for value in &mut projected {
            *value /= norm;
        }
        Some(projected)
    }
}

fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|value| value.is_finite())
}

fn shape_size(value: &Value, max: usize) -> Option<usize> {
    let value = finite(value)?;
    (value.fract() == 0.0 && (1.0..=max as f64).contains(&value)).then_some(value as usize)
}

fn axes(value: &Value, dimensions: usize) -> Option<Vec<f64>> {
    let items = value.as_array().filter(|items| items.len() == dimensions)?;
    items.iter().map(finite).collect()
}

fn invalid_manifest() -> PackError {
    PackError("invalid financial embedding manifest".into())
}

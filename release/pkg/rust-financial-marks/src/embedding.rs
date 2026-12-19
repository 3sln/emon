use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::label::{label_parameters, label_vectors, Q30};
use crate::PackError;

const FORMAT: &str = "emon-label-embedding/1";

/// An immutable signed int8 projection that embeds text as a unit vector.
#[derive(Clone, Debug)]
pub struct FinancialEmbedding {
    model: String,
    buckets: usize,
    parameters: Vec<i32>,
    weights: Vec<u8>,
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

        let parameters = label_parameters(&scales, &bias).map_err(PackError)?;
        Ok(Self { model: model.to_owned(), buckets, parameters, weights: weights.to_vec() })
    }

    /// The model identifier recorded in the manifest.
    pub fn model_id(&self) -> &str {
        &self.model
    }

    /// The length of each returned vector.
    pub fn dimensions(&self) -> usize {
        self.parameters.len() / 2
    }

    /// Project hashed label features or return `None` for empty or zero projections.
    pub fn embed(&self, text: &str) -> Option<Vec<f64>> {
        let vector = self.vectors(text, false);
        (!vector.is_empty()).then(|| vector.into_iter().map(|value| f64::from(value) / Q30).collect())
    }

    pub(crate) fn vectors(&self, text: &str, ocr_fold: bool) -> Vec<i32> {
        label_vectors(text, self.buckets as i32, &self.weights, &self.parameters, ocr_fold)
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

#[cfg(test)]
mod tests {
    use crate::label::{label_digest, label_vectors, normalize_label};

    #[test]
    fn shared_label_fixture() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../test/marks/label-features.txt");
        if std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kin").exists() {
            return; // The published crate's tests do not require the repository.
        }
        let fixture = std::fs::read_to_string(path).unwrap();
        let parse = |field: &str, radix| {
            field.split_whitespace().map(|value| i32::from_str_radix(value, radix).unwrap()).collect::<Vec<_>>()
        };
        for row in fixture.lines() {
            let fields: Vec<_> = row.split('|').collect();
            match fields[0] {
                "H" => {
                    let bytes: Vec<_> = parse(fields[1], 16).into_iter().map(|n| n as u8).collect();
                    assert_eq!(label_digest(&bytes) as i32, fields[2].parse::<i32>().unwrap());
                }
                "L" => {
                    let text = |field| parse(field, 16).into_iter().map(|n| char::from_u32(n as u32).unwrap()).collect::<String>();
                    let label = text(fields[1]);
                    assert_eq!(normalize_label(&label), text(fields[2]));
                    assert_eq!(label_vectors(&label, 8, b"Ph9ghF8$Q@up9&+J(]~A)8Z=",
                        &[16777216, 0, 8388608, -4194304, 12582912, 2097152], false), parse(fields[5], 10), "{label}");
                }
                _ => (),
            }
        }
    }
}

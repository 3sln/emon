use std::collections::HashSet;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::model::LabelModel;
use crate::PackError;

const FORMAT: &str = "emon-financial-label-pack/1";
const HEAD_ORDER: [&str; 3] = ["financial_roles", "transaction_date", "transaction_time"];

#[derive(Clone, Debug)]
pub struct TemporalHead {
    pub model: LabelModel,
    pub min_probability: f64,
}

#[derive(Clone, Debug)]
pub struct FinancialPack {
    pub id: String,
    pub financial_roles: LabelModel,
    pub payable_min_probability: f64,
    pub payable_min_margin: f64,
    pub transaction_date: Option<TemporalHead>,
    pub transaction_time: Option<TemporalHead>,
}

impl FinancialPack {
    pub fn load(manifest_bytes: &[u8], weights: &[u8]) -> Result<Self, PackError> {
        let manifest: Value = serde_json::from_slice(manifest_bytes)
            .map_err(|_| PackError("invalid financial mark pack manifest".into()))?;
        let object = manifest
            .as_object()
            .ok_or_else(|| PackError("invalid financial mark pack manifest".into()))?;
        if object.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(PackError("invalid financial mark pack manifest".into()));
        }
        let id = object
            .get("model")
            .and_then(Value::as_str)
            .filter(|x| !x.is_empty())
            .ok_or_else(|| PackError("invalid financial mark pack manifest".into()))?
            .to_owned();
        let heads = object
            .get("heads")
            .and_then(Value::as_object)
            .ok_or_else(|| PackError("invalid financial mark pack manifest".into()))?;
        if !heads.contains_key("financial_roles")
            || heads
                .keys()
                .any(|name| !HEAD_ORDER.contains(&name.as_str()))
        {
            return Err(PackError("invalid financial mark pack manifest".into()));
        }
        let mut end = 0usize;
        let mut parsed = Vec::new();
        for name in HEAD_ORDER {
            let Some(head) = heads.get(name) else {
                continue;
            };
            let offset = integer(head.get("offset"))?;
            let length = integer(head.get("length"))?;
            if offset != end || length == 0 || length > weights.len().saturating_sub(end) {
                return Err(PackError(format!(
                    "invalid financial mark pack head range: {name}"
                )));
            }
            let next = end.checked_add(length).ok_or_else(|| {
                PackError(format!("invalid financial mark pack head range: {name}"))
            })?;
            let model = head
                .get("model")
                .ok_or_else(|| PackError(format!("invalid financial mark pack head: {name}")))?;
            let loaded = load_head(model, &weights[end..next])?;
            parsed.push((name, loaded));
            end = next;
        }
        if end != weights.len() {
            return Err(PackError(
                "unexpected trailing bytes in financial mark pack".into(),
            ));
        }
        let (payable, payable_prob, payable_margin) = match parsed.remove(0) {
            ("financial_roles", (model, threshold)) => {
                let payable = model.roles.iter().position(|role| role == "payable_total");
                if payable.is_none() || model.roles.len() < 2 {
                    return Err(PackError(
                        "financial mark model needs payable_total and a competing role".into(),
                    ));
                }
                let probability = number(model_manifest_field(
                    object,
                    heads,
                    "financial_roles",
                    "payable_min_probability",
                )?)?;
                let margin = number(model_manifest_field(
                    object,
                    heads,
                    "financial_roles",
                    "payable_min_margin",
                )?)?;
                ensure_unit(probability, "invalid payable acceptance threshold")?;
                ensure_unit(margin, "invalid payable acceptance threshold")?;
                let _ = threshold;
                (model, probability, margin)
            }
            _ => unreachable!(),
        };
        let mut transaction_date = None;
        let mut transaction_time = None;
        for (name, (model, threshold)) in parsed {
            let role = name;
            let (expected, slot) = match role {
                "transaction_date" => ("transaction_date", &mut transaction_date),
                "transaction_time" => ("transaction_time", &mut transaction_time),
                _ => unreachable!(),
            };
            if model.roles.as_slice() != [expected] {
                return Err(PackError(format!(
                    "financial mark model is missing the {expected} head"
                )));
            }
            *slot = Some(TemporalHead {
                model,
                min_probability: threshold
                    .ok_or_else(|| PackError(format!("invalid {expected} acceptance threshold")))?,
            });
        }
        Ok(Self {
            id,
            financial_roles: payable,
            payable_min_probability: payable_prob,
            payable_min_margin: payable_margin,
            transaction_date,
            transaction_time,
        })
    }
}

type LoadedHead = (LabelModel, Option<f64>);

fn load_head(value: &Value, weights: &[u8]) -> Result<LoadedHead, PackError> {
    let roles = value
        .get("roles")
        .and_then(Value::as_array)
        .ok_or_else(invalid_head)?;
    if roles.is_empty() || roles.len() > 64 {
        return Err(invalid_head());
    }
    let roles: Vec<String> = roles
        .iter()
        .map(|role| {
            role.as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(invalid_head)
        })
        .collect::<Result<_, _>>()?;
    if roles.iter().collect::<HashSet<_>>().len() != roles.len() {
        return Err(invalid_head());
    }
    let buckets = integer(value.get("buckets"))?;
    if buckets == 0 || buckets > 65_536 || !buckets.is_power_of_two() {
        return Err(invalid_head());
    }
    let bias_value = value
        .get("bias")
        .and_then(Value::as_array)
        .ok_or_else(invalid_head)?;
    if bias_value.len() != roles.len() {
        return Err(invalid_head());
    }
    let bias: Vec<f64> = bias_value
        .iter()
        .map(|x| number(x))
        .collect::<Result<_, _>>()?;
    let scale = number(value.get("weight_scale").ok_or_else(invalid_head)?)?;
    if scale <= 0.0 || weights.len() != buckets.checked_mul(roles.len()).ok_or_else(invalid_head)? {
        return Err(PackError(
            "invalid financial mark model weight length".into(),
        ));
    }
    let checksum = value
        .get("sha256")
        .and_then(Value::as_str)
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
        .ok_or_else(invalid_head)?;
    let digest = Sha256::digest(weights)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if digest != checksum {
        return Err(PackError("financial mark model checksum mismatch".into()));
    }
    let threshold = if roles.len() == 1 {
        let field = value
            .get("min_probability")
            .ok_or_else(|| PackError("invalid temporal acceptance threshold".into()))?;
        let number = number(field)?;
        ensure_unit(number, "invalid temporal acceptance threshold")?;
        Some(number)
    } else {
        None
    };
    Ok((
        LabelModel::new(
            roles,
            buckets,
            bias,
            scale,
            weights.iter().map(|&byte| byte as i8).collect(),
        ),
        threshold,
    ))
}

fn model_manifest_field<'a>(
    root: &'a serde_json::Map<String, Value>,
    heads: &'a serde_json::Map<String, Value>,
    head: &str,
    field: &str,
) -> Result<&'a Value, PackError> {
    let _ = root;
    heads
        .get(head)
        .and_then(|x| x.get("model"))
        .and_then(|x| x.get(field))
        .ok_or_else(|| PackError("invalid payable acceptance thresholds".into()))
}

fn integer(value: Option<&Value>) -> Result<usize, PackError> {
    value
        .and_then(Value::as_u64)
        .and_then(|x| usize::try_from(x).ok())
        .ok_or_else(invalid_head)
}

fn number(value: &Value) -> Result<f64, PackError> {
    value
        .as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(invalid_head)
}

fn ensure_unit(value: f64, reason: &str) -> Result<(), PackError> {
    if !(0.0..=1.0).contains(&value) {
        Err(PackError(reason.into()))
    } else {
        Ok(())
    }
}

fn invalid_head() -> PackError {
    PackError("invalid financial mark model manifest".into())
}

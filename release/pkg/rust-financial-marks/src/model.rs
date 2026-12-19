use crate::label::label_features;

#[cfg(feature = "classifier-reference")]
#[derive(Clone, Debug)]
pub struct LabelModel {
    pub roles: Vec<String>,
    buckets: usize,
    bias: Vec<f64>,
    scale: f64,
    weights: Vec<i8>,
}

#[cfg(feature = "classifier-reference")]
impl LabelModel {
    pub(crate) fn new(
        roles: Vec<String>,
        buckets: usize,
        bias: Vec<f64>,
        scale: f64,
        weights: Vec<i8>,
    ) -> Self {
        Self {
            roles,
            buckets,
            bias,
            scale,
            weights,
        }
    }

    pub fn score(&self, text: &str) -> Option<Vec<f64>> {
        if text.chars().count() > LABEL_LIMIT {
            return None;
        }
        let features = label_features(text, self.buckets as i32);
        if features.is_empty() {
            return None;
        }
        let mut sums = vec![0i64; self.roles.len()];
        let mut sum_squares = 0i64;
        for (bucket, count) in features {
            sum_squares += i64::from(count) * i64::from(count);
            let offset = bucket as usize * sums.len();
            for (role, sum) in sums.iter_mut().enumerate() {
                *sum += i64::from(count) * i64::from(self.weights[offset + role]);
            }
        }
        if sum_squares == 0 {
            return None;
        }
        let normalizer = self.scale / (sum_squares as f64).sqrt();
        let logits: Vec<_> = sums
            .iter()
            .enumerate()
            .map(|(i, sum)| *sum as f64 * normalizer + self.bias[i])
            .collect();
        Some(probabilities(&logits))
    }
}

const LABEL_LIMIT: usize = 120;

#[cfg(feature = "classifier-reference")]
fn probabilities(logits: &[f64]) -> Vec<f64> {
    if logits.len() == 1 {
        return vec![1.0 / (1.0 + (-logits[0]).exp())];
    }
    let max = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let terms: Vec<_> = logits.iter().map(|value| (value - max).exp()).collect();
    let total: f64 = terms.iter().sum();
    terms.into_iter().map(|term| term / total).collect()
}

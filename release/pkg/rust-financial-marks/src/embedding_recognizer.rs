use std::collections::BTreeMap;

use crate::recognize::label_candidates_for_model;
use crate::{FinancialEmbedding, FinancialMark, PackError};

#[derive(Clone, Debug)]
pub struct EmbeddingTerm {
    pub text: String,
    pub min_cosine: f64,
}

#[derive(Clone, Debug, Default)]
pub struct EmbeddingRule {
    pub include: Vec<EmbeddingTerm>,
    pub exclude: Vec<EmbeddingTerm>,
}

#[derive(Clone, Debug)]
struct EncodedTerm {
    vector: Vec<f64>,
    min_cosine: f64,
}

impl EncodedTerm {
    fn matches(&self, candidate: &[f64]) -> bool {
        let cosine: f64 = candidate.iter().zip(&self.vector).map(|(x, y)| x * y).sum();
        cosine.clamp(-1.0, 1.0) >= self.min_cosine
    }
}

#[derive(Clone, Debug)]
struct EncodedRule {
    include: Vec<EncodedTerm>,
    exclude: Vec<EncodedTerm>,
}

#[derive(Clone, Debug)]
pub struct FinancialEmbeddingRecognizer {
    embedding: FinancialEmbedding,
    rules: BTreeMap<String, EncodedRule>,
}

impl FinancialEmbeddingRecognizer {
    /// Pre-encode the include and exclude terms for each caller-defined tag.
    pub fn new(
        embedding: FinancialEmbedding,
        mark: BTreeMap<String, EmbeddingRule>,
    ) -> Result<Self, PackError> {
        if mark.is_empty() {
            return Err(PackError("expected at least one mark tag".into()));
        }
        let encode = |tag: &str, terms: Vec<EmbeddingTerm>| {
            terms
                .into_iter()
                .map(|term| {
                    if !(-1.0..=1.0).contains(&term.min_cosine) {
                        return Err(PackError(format!("invalid cosine cutoff for {tag:?}")));
                    }
                    let vector = embedding
                        .embed(&term.text)
                        .ok_or_else(|| PackError(format!("cannot embed a term for {tag:?}")))?;
                    Ok(EncodedTerm {
                        vector,
                        min_cosine: term.min_cosine,
                    })
                })
                .collect::<Result<Vec<_>, _>>()
        };
        let mut rules = BTreeMap::new();
        for (tag, rule) in mark {
            let mut bytes = tag.bytes();
            if !bytes
                .next()
                .is_some_and(|byte| byte.is_ascii_alphanumeric())
                || !bytes.all(|byte| byte.is_ascii_alphanumeric() || b"._:/-".contains(&byte))
            {
                return Err(PackError(format!("invalid mark tag identifier {tag:?}")));
            }
            if rule.include.is_empty() {
                return Err(PackError(format!("expected include terms for {tag:?}")));
            }
            let include = encode(&tag, rule.include)?;
            let exclude = encode(&tag, rule.exclude)?;
            rules.insert(tag, EncodedRule { include, exclude });
        }
        Ok(Self { embedding, rules })
    }

    pub fn output_tags(&self) -> impl Iterator<Item = &str> {
        self.rules.keys().map(String::as_str)
    }

    /// Return every tag with a matching include and no matching exclude.
    pub fn matching_tags(&self, text: &str) -> Vec<&str> {
        let Some(candidate) = self.embedding.embed(text) else {
            return Vec::new();
        };
        self.rules
            .iter()
            .filter(|(_, rule)| {
                rule.include.iter().any(|term| term.matches(&candidate))
                    && !rule.exclude.iter().any(|term| term.matches(&candidate))
            })
            .map(|(tag, _)| tag.as_str())
            .collect()
    }

    /// Mark structural label candidates in a Model text block.
    pub fn recognize_model_text(
        &self,
        node_id: i32,
        text: &str,
        text_breaks: Option<&[usize]>,
        is_cell: bool,
    ) -> Vec<FinancialMark> {
        let mut marks = Vec::new();
        for candidate in label_candidates_for_model(node_id, text, text_breaks, is_cell) {
            marks.extend(self.matching_tags(&candidate.text).into_iter().map(|tag| {
                FinancialMark {
                    node_id,
                    start: candidate.start,
                    length: candidate.length,
                    tag: tag.to_owned(),
                    source: "financial".into(),
                    confidence: None,
                }
            }));
        }
        marks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sha2::{Digest, Sha256};

    fn fixture() -> FinancialEmbedding {
        let weights = [16_u8; 16];
        let manifest = json!({
            "format": "emon-label-embedding/1",
            "model": "fixture",
            "buckets": 16,
            "dimensions": 1,
            "weight_scale": 1,
            "bias": [1.0],
            "weights_sha256": Sha256::digest(weights).iter().map(|byte| format!("{byte:02x}")).collect::<String>()
        });
        FinancialEmbedding::load(manifest.to_string().as_bytes(), &weights).unwrap()
    }

    #[test]
    fn matching_tags_are_independent_and_excludes_veto_at_the_cutoff() {
        let term = EmbeddingTerm {
            text: "Amount Due".into(),
            min_cosine: 1.0,
        };
        let include = EmbeddingRule {
            include: vec![term.clone()],
            exclude: vec![],
        };
        let veto = EmbeddingRule {
            include: include.include.clone(),
            exclude: vec![term],
        };
        let mark = BTreeMap::from([
            ("payable".into(), include.clone()),
            ("total".into(), include),
            ("excluded".into(), veto),
        ]);
        let recognizer = FinancialEmbeddingRecognizer::new(fixture(), mark).unwrap();
        assert_eq!(
            recognizer.output_tags().collect::<Vec<_>>(),
            ["excluded", "payable", "total"]
        );
        assert_eq!(recognizer.matching_tags("Amount Due"), ["payable", "total"]);
        assert!(recognizer.matching_tags("🧾").is_empty());
    }
}

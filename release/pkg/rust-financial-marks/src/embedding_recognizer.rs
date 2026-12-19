use std::collections::BTreeMap;

use crate::label::{label_cosine, Q30};
use crate::recognize::label_candidates_for_model;
use crate::{FinancialEmbedding, FinancialMark, LabelCandidate, PackError};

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

/// A tag a text matched: `confidence` is the cosine of its nearest matching include term, clamped to [0, 1],
/// and `term` is that term's text.
#[derive(Clone, Debug, PartialEq)]
pub struct EmbeddingMatch {
    pub tag: String,
    pub confidence: f64,
    pub term: String,
}

#[derive(Clone, Debug)]
struct EncodedTerm {
    text: String,
    vector: Vec<i32>,
    min_cosine: f64,
}

impl EncodedTerm {
    fn cosine(&self, candidate: &[i32]) -> f64 {
        f64::from(label_cosine(candidate, &self.vector).unwrap_or(-1_073_741_824)) / Q30
    }

    fn matches(&self, candidate: &[i32]) -> bool {
        self.cosine(candidate) >= self.min_cosine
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
    ocr_fold: bool,
}

impl FinancialEmbeddingRecognizer {
    /// Pre-encode the include and exclude terms for each caller-defined tag.
    pub fn new(
        embedding: FinancialEmbedding,
        mark: BTreeMap<String, EmbeddingRule>,
    ) -> Result<Self, PackError> {
        Self::with_ocr_fold(embedding, mark, true)
    }

    pub fn with_ocr_fold(
        embedding: FinancialEmbedding,
        mark: BTreeMap<String, EmbeddingRule>,
        ocr_fold: bool,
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
                    let vector = embedding.vectors(&term.text, false);
                    if vector.is_empty() {
                        return Err(PackError(format!("cannot embed a term for {tag:?}")));
                    }
                    Ok(EncodedTerm {
                        text: term.text,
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
        Ok(Self { embedding, rules, ocr_fold })
    }

    pub fn output_tags(&self) -> impl Iterator<Item = &str> {
        self.rules.keys().map(String::as_str)
    }

    /// Return every tag with a matching include and no matching exclude.
    pub fn matching_tags(&self, text: &str) -> Vec<&str> {
        let candidate = self.embedding.vectors(text, self.ocr_fold);
        if candidate.is_empty() {
            return Vec::new();
        }
        self.rules
            .iter()
            .filter(|(_, rule)| {
                rule.include.iter().any(|term| term.matches(&candidate))
                    && !rule.exclude.iter().any(|term| term.matches(&candidate))
            })
            .map(|(tag, _)| tag.as_str())
            .collect()
    }

    /// The tags `matching_tags` gives, each with its confidence and nearest matching include term.
    pub fn matches(&self, text: &str) -> Vec<EmbeddingMatch> {
        let candidate = self.embedding.vectors(text, self.ocr_fold);
        if candidate.is_empty() {
            return Vec::new();
        }
        let mut found = Vec::new();
        for (tag, rule) in &self.rules {
            if rule.exclude.iter().any(|term| term.matches(&candidate)) {
                continue;
            }
            let nearest = rule
                .include
                .iter()
                .filter(|term| term.matches(&candidate))
                .map(|term| (term.cosine(&candidate), term))
                .fold(None, |best: Option<(f64, &EncodedTerm)>, next| match best {
                    Some(best) if best.0 >= next.0 => Some(best),
                    _ => Some(next),
                });
            if let Some((cosine, term)) = nearest {
                found.push(EmbeddingMatch {
                    tag: tag.clone(),
                    confidence: cosine.clamp(0.0, 1.0),
                    term: term.text.clone(),
                });
            }
        }
        found
    }

    /// Mark structural label candidates in a Model text block.
    pub fn recognize_model_text(
        &self,
        node_id: i32,
        text: &str,
        text_breaks: Option<&[usize]>,
        _is_cell: bool,
    ) -> Vec<FinancialMark> {
        self.recognize_candidates(&label_candidates_for_model(node_id, text, text_breaks))
    }

    /// Mark caller-supplied spans (an integrator's own candidates, in place of or beside the structural ones):
    /// each matching tag marks its candidate's span, with the match's confidence.
    pub fn recognize_candidates(&self, candidates: &[LabelCandidate]) -> Vec<FinancialMark> {
        let mut marks = Vec::new();
        for candidate in candidates {
            marks.extend(
                self.matches(&candidate.text)
                    .into_iter()
                    .map(|found| FinancialMark {
                        node_id: candidate.node_id,
                        start: candidate.start,
                        length: candidate.length,
                        tag: found.tag,
                        source: "financial".into(),
                        confidence: Some(found.confidence),
                        term: Some(found.term),
                    }),
            );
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

    #[test]
    fn matches_carry_the_nearest_term_and_caller_spans_are_marked() {
        let term = |text: &str, min_cosine| EmbeddingTerm {
            text: text.into(),
            min_cosine,
        };
        // The one-dimensional fixture embeds `Total` to 1 and `Amount Due` to -1.
        let mark = BTreeMap::from([
            (
                "total".to_string(),
                EmbeddingRule {
                    include: vec![term("Amount Due", -1.0), term("Total", 0.5)],
                    exclude: vec![],
                },
            ),
            (
                "any".to_string(),
                EmbeddingRule {
                    include: vec![term("Amount Due", -1.0)],
                    exclude: vec![],
                },
            ),
        ]);
        let recognizer = FinancialEmbeddingRecognizer::new(fixture(), mark).unwrap();
        let found = |tag: &str, confidence, term: &str| EmbeddingMatch {
            tag: tag.into(),
            confidence,
            term: term.into(),
        };
        assert_eq!(
            recognizer.matches("Total"),
            [
                found("any", 0.0, "Amount Due"),
                found("total", 1.0, "Total")
            ]
        );
        assert_eq!(
            recognizer.matches("Amount Due"),
            [
                found("any", 1.0, "Amount Due"),
                found("total", 1.0, "Amount Due")
            ]
        );
        let spans = [LabelCandidate {
            node_id: 4,
            text: "Total".into(),
            start: 3,
            length: 5,
        }];
        let marks: Vec<_> = recognizer
            .recognize_candidates(&spans)
            .into_iter()
            .map(|m| (m.node_id, m.start, m.length, m.tag, m.confidence))
            .collect();
        assert_eq!(
            marks,
            [
                (4, 3, 5, "any".to_string(), Some(0.0)),
                (4, 3, 5, "total".to_string(), Some(1.0))
            ]
        );
        assert!(recognizer.recognize_candidates(&[]).is_empty());
    }
}

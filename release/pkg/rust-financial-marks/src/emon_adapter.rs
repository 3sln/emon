use emon::{JsonOptions, Mark, MarkError, Model};
use serde_json::Value;

#[cfg(feature = "classifier-reference")]
use crate::FinancialRecognizer;
use crate::{FinancialEmbeddingRecognizer, FinancialMark, LabelCandidate};

#[cfg(feature = "classifier-reference")]
const DEFAULT_SOURCE: MarkSource<'static> = MarkSource("financial");
#[cfg(feature = "classifier-reference")]
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// A validated provenance name for one financial annotation pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkSource<'a>(&'a str);

impl<'a> MarkSource<'a> {
    /// Validate an identifier using the Model mark source grammar.
    pub fn new(name: &'a str) -> Result<Self, MarkError> {
        let mut bytes = name.bytes();
        if bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
            && bytes.all(|byte| byte.is_ascii_alphanumeric() || b"._:/-".contains(&byte))
        {
            Ok(Self(name))
        } else {
            Err(MarkError::InvalidIdentifier)
        }
    }
}

/// Traverse model text blocks and refresh body marks from the default `financial` source.
#[cfg(feature = "classifier-reference")]
pub fn annotate_model(model: &Model, recognizer: &FinancialRecognizer) -> Result<Model, MarkError> {
    annotate_model_with_source(model, recognizer, DEFAULT_SOURCE)
}

/// Annotate a new model and refresh only the named source's body marks.
#[cfg(feature = "classifier-reference")]
pub fn annotate_model_with_source(
    model: &Model,
    recognizer: &FinancialRecognizer,
    source: MarkSource<'_>,
) -> Result<Model, MarkError> {
    let marks = project_marks(model, source, |node, out| {
        collect_labels(node, recognizer, source, out);
    });
    model.with_mark_terms(marks.iter().map(|(mark, term)| (mark, term.as_deref())))
}

/// Refresh one source using the standalone embedding and application tag rules.
pub fn annotate_embedding_model(
    model: &Model,
    recognizer: &FinancialEmbeddingRecognizer,
    source: MarkSource<'_>,
) -> Result<Model, MarkError> {
    // D1000: the core's own candidates (`Model::mark_candidates`: its textBreaks, its lines that do not continue a wrap,
    // terms and definitions), so this add-on offers the spans every host does.
    let candidates: Vec<LabelCandidate> = model
        .mark_candidates()
        .into_iter()
        .map(|c| LabelCandidate { node_id: c.node_id, text: c.text, start: c.start, length: c.length })
        .collect();
    let mut marks = project_marks(model, source, |_, _| {});
    marks.extend(
        recognizer
            .recognize_candidates(&candidates)
            .into_iter()
            .map(|mark| to_emon_mark(mark, source)),
    );
    model.with_mark_terms(marks.iter().map(|(mark, term)| (mark, term.as_deref())))
}

/// Refresh one source from caller-supplied spans (an integrator's own candidates) with the embedding rules.
pub fn annotate_embedding_model_with_candidates(
    model: &Model,
    recognizer: &FinancialEmbeddingRecognizer,
    candidates: &[LabelCandidate],
    source: MarkSource<'_>,
) -> Result<Model, MarkError> {
    let mut marks = project_marks(model, source, |_, _| {});
    marks.extend(
        recognizer
            .recognize_candidates(candidates)
            .into_iter()
            .map(|mark| to_emon_mark(mark, source)),
    );
    model.with_mark_terms(marks.iter().map(|(mark, term)| (mark, term.as_deref())))
}

/// Apply caller-provided label spans under the default `financial` source.
#[cfg(feature = "classifier-reference")]
pub fn annotate_model_with_candidates(
    model: &Model,
    recognizer: &FinancialRecognizer,
    candidates: &[LabelCandidate],
) -> Result<Model, MarkError> {
    annotate_model_with_candidates_and_source(model, recognizer, candidates, DEFAULT_SOURCE)
}

/// Apply caller-provided label spans and refresh only the named source's body marks.
#[cfg(feature = "classifier-reference")]
pub fn annotate_model_with_candidates_and_source(
    model: &Model,
    recognizer: &FinancialRecognizer,
    candidates: &[LabelCandidate],
    source: MarkSource<'_>,
) -> Result<Model, MarkError> {
    let mut marks = project_marks(model, source, |_, _| {});
    marks.extend(
        recognizer
            .marks(candidates.iter())
            .into_iter()
            .map(|mark| to_emon_mark(mark, source)),
    );
    model.with_mark_terms(marks.iter().map(|(mark, term)| (mark, term.as_deref())))
}

fn project_marks(
    model: &Model,
    source: MarkSource<'_>,
    mut collect_new: impl FnMut(&Value, &mut Vec<(Mark, Option<String>)>),
) -> Vec<(Mark, Option<String>)> {
    let projection: Value = serde_json::from_str(&model.to_json(&JsonOptions::default()))
        .expect("Emon Model JSON projection must be valid JSON");
    let mut marks = Vec::new();
    if let Some(furniture) = projection["furniture"].as_array() {
        for node in furniture {
            visit_projection(node, &mut |child| retain_marks(child, None, &mut marks));
        }
    }
    visit_projection(&projection["body"], &mut |node| {
        retain_marks(node, Some(source), &mut marks);
        collect_new(node, &mut marks);
    });
    marks
}

fn visit_projection(node: &Value, visit: &mut impl FnMut(&Value)) {
    visit(node);
    if let Some(children) = node["children"].as_array() {
        for child in children {
            visit_projection(child, visit);
        }
    }
}

#[cfg(feature = "classifier-reference")]
fn collect_labels(
    node: &Value,
    recognizer: &FinancialRecognizer,
    source: MarkSource<'_>,
    out: &mut Vec<(Mark, Option<String>)>,
) {
    if let Some((node_id, text, is_cell)) = model_label_block(node) {
        let breaks = text_breaks(&node["textBreaks"]);
        out.extend(
            recognizer
                .recognize_model_text(node_id, text, breaks.as_deref(), is_cell)
                .into_iter()
                .map(|mark| to_emon_mark(mark, source)),
        );
    }
}

#[cfg(feature = "classifier-reference")]
fn model_label_block(node: &Value) -> Option<(i32, &str, bool)> {
    let kind = node["kind"].as_str()?;
    if !matches!(kind, "heading" | "paragraph" | "cell" | "term" | "definition") {
        return None;
    }
    let id = i32::try_from(node["id"].as_i64()?).ok()?;
    Some((id, node["text"].as_str()?, kind == "cell"))
}

fn retain_marks(node: &Value, refresh_source: Option<MarkSource<'_>>, out: &mut Vec<(Mark, Option<String>)>) {
    let Some(node_id) = node["id"].as_i64().and_then(|id| i32::try_from(id).ok()) else {
        return;
    };
    let Some(existing) = node["marks"].as_array() else {
        return;
    };
    for mark in existing {
        let (Some(start), Some(length), Some(tag), Some(source)) = (
            mark["start"]
                .as_i64()
                .and_then(|value| i32::try_from(value).ok()),
            mark["length"]
                .as_i64()
                .and_then(|value| i32::try_from(value).ok()),
            mark["tag"].as_str(),
            mark["source"].as_str(),
        ) else {
            continue;
        };
        if refresh_source.is_some_and(|refresh| refresh.0 == source) {
            continue;
        }
        out.push((Mark {
            node_id,
            start,
            length,
            tag: tag.to_owned(),
            source: source.to_owned(),
            confidence: mark["confidence"].as_f64(),
        }, mark["term"].as_str().map(str::to_owned)));
    }
}

#[cfg(feature = "classifier-reference")]
fn text_breaks(value: &Value) -> Option<Vec<usize>> {
    let values = value.as_array()?;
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

fn to_emon_mark(mark: FinancialMark, source: MarkSource<'_>) -> (Mark, Option<String>) {
    (Mark {
        node_id: mark.node_id,
        start: mark.start,
        length: mark.length,
        tag: mark.tag,
        source: source.0.to_owned(),
        confidence: mark.confidence,
    }, mark.term)
}

#[cfg(all(test, feature = "classifier-reference"))]
mod tests {
    use std::collections::HashMap;

    use serde_json::json;
    use sha2::{Digest, Sha256};

    use super::{collect_labels, retain_marks, DEFAULT_SOURCE};
    use crate::{FinancialPack, FinancialRecognizer, MarkAliases};
    use emon::Mark;

    fn date_recognizer() -> FinancialRecognizer {
        let weights = [0u8, 0u8];
        let sha = Sha256::digest(weights)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let manifest = json!({
            "format": "emon-financial-label-pack/1",
            "model": "adapter-fixture",
            "heads": {
                "financial_roles": {
                    "offset": 0,
                    "length": 2,
                    "model": {
                        "roles": ["unknown", "payable_total"],
                        "buckets": 1,
                        "bias": [0.0, 0.0],
                        "weight_scale": 1.0,
                        "sha256": sha,
                        "payable_min_probability": 0.9,
                        "payable_min_margin": 0.8
                    }
                },
                "transaction_date": {
                    "offset": 2,
                    "length": 1,
                    "model": {
                        "roles": ["transaction_date"],
                        "buckets": 1,
                        "bias": [1.0],
                        "weight_scale": 1.0,
                        "min_probability": 0.5,
                        "sha256": Sha256::digest([0u8]).iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect::<String>()
                    }
                }
            }
        });
        let pack = FinancialPack::load(manifest.to_string().as_bytes(), &[0, 0, 0]).unwrap();
        let aliases: MarkAliases =
            HashMap::from([("transaction_date".into(), vec!["Date".into()])]);
        FinancialRecognizer::new(pack, &aliases)
    }

    #[test]
    fn layout_breaks_are_applied_to_saved_projection_without_shifting_emoji_offsets() {
        let text = "🧾 Cashier: USER Date: 12/05/2026";
        let start = text.chars().position(|ch| ch == 'D').unwrap();
        let node = json!({
            "id": 17,
            "kind": "paragraph",
            "text": text,
            "textBreaks": [start]
        });
        let mut marks = Vec::new();
        collect_labels(&node, &date_recognizer(), DEFAULT_SOURCE, &mut marks);
        // The one-bucket fixture head accepts any word, so USER is marked too. Offsets count
        // scalars, and no mark covers the date value.
        let found: Vec<_> = marks
            .iter()
            .map(|mark| (mark.0.start, mark.0.length, mark.0.tag.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (11, 4, "transaction_date"),
                (start as i32, 4, "transaction_date")
            ]
        );

        let malformed = json!({
            "id": 17,
            "kind": "paragraph",
            "text": text,
            "textBreaks": [start, start]
        });
        let mut fallback = Vec::new();
        collect_labels(
            &malformed,
            &date_recognizer(),
            DEFAULT_SOURCE,
            &mut fallback,
        );
        let mut unsplit = Vec::new();
        let plain = json!({ "id": 17, "kind": "paragraph", "text": text });
        collect_labels(&plain, &date_recognizer(), DEFAULT_SOURCE, &mut unsplit);
        let spans = |marks: &[Mark]| {
            marks
                .iter()
                .map(|mark| (mark.0.start, mark.0.length, mark.0.tag.clone()))
                .collect::<Vec<_>>()
        };
        // Without the layout gap, the value USER and the label Date read as one run.
        assert_eq!(spans(&unsplit), [(11, 9, "transaction_date".to_owned())]);
        assert_eq!(
            spans(&fallback),
            spans(&unsplit),
            "a malformed break group must fall back to the unsplit text"
        );
    }

    #[test]
    fn retained_marks_keep_other_sources_and_furniture_owned_marks() {
        let body = json!({
            "id": 1,
            "marks": [
                {"tag":"old", "source":DEFAULT_SOURCE.0, "start":0, "length":4},
                {"tag":"user", "source":"external/review", "start":0, "length":4, "confidence":0.75}
            ]
        });
        let mut retained = Vec::<(Mark, Option<String>)>::new();
        retain_marks(&body, Some(DEFAULT_SOURCE), &mut retained);
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].0.source, "external/review");
        assert_eq!(retained[0].0.confidence, Some(0.75));

        let furniture = json!({
            "id": 2,
            "marks": [{"tag":"furniture", "source":DEFAULT_SOURCE.0, "start":0, "length":4}]
        });
        retained.clear();
        retain_marks(&furniture, None, &mut retained);
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].0.tag, "furniture");
    }
}

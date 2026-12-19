#[cfg(feature = "classifier-reference")]
use std::collections::{BTreeSet, HashMap};
#[cfg(feature = "classifier-reference")]
use crate::{normalize_label, FinancialPack, PackError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelCandidate {
    pub node_id: i32,
    pub text: String,
    pub start: i32,
    pub length: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FinancialMark {
    pub node_id: i32,
    pub tag: String,
    pub source: String,
    pub start: i32,
    pub length: i32,
    pub confidence: Option<f64>,
    pub term: Option<String>,
}

#[cfg(feature = "classifier-reference")]
pub type MarkAliases = HashMap<String, Vec<String>>;
#[cfg(feature = "classifier-reference")]
pub type MarkRoleTags = HashMap<String, String>;

#[cfg(feature = "classifier-reference")]
#[derive(Clone, Debug)]
pub struct FinancialRecognizer {
    pack: FinancialPack,
    exact: HashMap<String, BTreeSet<String>>,
    tags_by_role: HashMap<String, BTreeSet<String>>,
}

#[cfg(feature = "classifier-reference")]
impl FinancialRecognizer {
    /// Configure classifier outputs by learned role and application tag.
    pub fn from_roles(pack: FinancialPack, role_tags: &MarkRoleTags) -> Result<Self, PackError> {
        if role_tags.is_empty() {
            return Err(PackError("expected at least one financial role tag".into()));
        }
        let mut tags_by_role = HashMap::new();
        for (role, tag) in role_tags {
            let available = match role.as_str() {
                "payable_total" => pack.financial_roles.roles.iter().any(|value| value == role),
                "transaction_date" => pack.transaction_date.is_some(),
                "transaction_time" => pack.transaction_time.is_some(),
                _ => false,
            };
            if !available {
                return Err(PackError(format!("unsupported financial role {role:?}")));
            }
            let mut bytes = tag.bytes();
            if !bytes
                .next()
                .is_some_and(|byte| byte.is_ascii_alphanumeric())
                || bytes.any(|byte| !byte.is_ascii_alphanumeric() && !b"._:/-".contains(&byte))
            {
                return Err(PackError(format!("invalid mark tag identifier {tag:?}")));
            }
            tags_by_role.insert(role.clone(), BTreeSet::from([tag.clone()]));
        }
        Ok(Self {
            pack,
            exact: HashMap::new(),
            tags_by_role,
        })
    }

    pub fn new(pack: FinancialPack, aliases: &MarkAliases) -> Self {
        let mut exact = HashMap::<String, BTreeSet<String>>::new();
        let mut tags_by_role = HashMap::<String, BTreeSet<String>>::new();
        for (tag, values) in aliases {
            for value in values {
                exact
                    .entry(normalize_label(value))
                    .or_default()
                    .insert(tag.clone());
                if let Some(role) = accepted_role(&pack, value) {
                    tags_by_role.entry(role).or_default().insert(tag.clone());
                }
            }
        }
        Self {
            pack,
            exact,
            tags_by_role,
        }
    }

    pub fn recognize(&self, candidate: &LabelCandidate) -> Option<FinancialMark> {
        if candidate.node_id < 0
            || candidate.start < 0
            || candidate.length < 1
            || !candidate.text.chars().any(char::is_alphabetic)
        {
            return None;
        }
        let key = normalize_label(&candidate.text);
        let tags = if let Some(tags) = self.exact.get(&key) {
            Some(tags)
        } else if self.tags_by_role.is_empty() {
            None
        } else {
            accepted_role(&self.pack, &candidate.text).and_then(|role| self.tags_by_role.get(&role))
        }?;
        if tags.len() != 1 {
            return None;
        }
        Some(FinancialMark {
            node_id: candidate.node_id,
            tag: tags.first()?.clone(),
            source: "financial".to_owned(),
            start: candidate.start,
            length: candidate.length,
            confidence: None,
            term: None,
        })
    }

    pub fn marks<'a>(
        &self,
        candidates: impl IntoIterator<Item = &'a LabelCandidate>,
    ) -> Vec<FinancialMark> {
        candidates
            .into_iter()
            .filter_map(|candidate| self.recognize(candidate))
            .collect()
    }

    /// Recognize printed label candidates in a block. Values are never passed to the scorer.
    pub fn recognize_text(&self, node_id: i32, text: &str) -> Vec<FinancialMark> {
        let candidates = label_candidates(node_id, text);
        self.marks(candidates.iter())
    }

    /// Recognize labels in text fragments separated by canonical scalar `textBreaks` offsets.
    pub fn recognize_text_with_breaks(
        &self,
        node_id: i32,
        text: &str,
        text_breaks: Option<&[usize]>,
    ) -> Vec<FinancialMark> {
        let candidates = label_candidates_with_breaks(node_id, text, text_breaks);
        self.marks(candidates.iter())
    }

    /// Recognize model text. Candidates no longer depend on the node kind; `_is_cell` is kept
    /// for source compatibility.
    pub fn recognize_model_text(
        &self,
        node_id: i32,
        text: &str,
        text_breaks: Option<&[usize]>,
        _is_cell: bool,
    ) -> Vec<FinancialMark> {
        let candidates = label_candidates_for_model(node_id, text, text_breaks);
        self.marks(candidates.iter())
    }
}

/// Find short printed label candidates in a block. Values are only boundaries: the text sent
/// to the scorer never contains them, and no value has to follow a candidate.
pub fn label_candidates(node_id: i32, text: &str) -> Vec<LabelCandidate> {
    label_candidates_for_model(node_id, text, None)
}

/// Find label candidates while treating canonical `textBreaks` offsets as boundaries.
/// Offsets count Unicode scalar values. Invalid or malformed offsets are ignored as a group,
/// and the original text is then read without layout breaks.
pub fn label_candidates_with_breaks(
    node_id: i32,
    text: &str,
    text_breaks: Option<&[usize]>,
) -> Vec<LabelCandidate> {
    label_candidates_for_model(node_id, text, text_breaks)
}

pub(crate) fn label_candidates_for_model(
    node_id: i32,
    text: &str,
    text_breaks: Option<&[usize]>,
) -> Vec<LabelCandidate> {
    if node_id < 0 {
        return Vec::new();
    }
    let breaks: Vec<_> = text_breaks.unwrap_or_default().iter()
        .map(|&offset| i32::try_from(offset).unwrap_or(-1)).collect();
    crate::label::label_spans(text, &breaks).into_iter()
        .map(|(start, length, text)| LabelCandidate { node_id, text, start, length })
        .collect()
}


#[cfg(feature = "classifier-reference")]
fn accepted_role(pack: &FinancialPack, text: &str) -> Option<String> {
    let scores = pack.financial_roles.score(text)?;
    let payable = pack
        .financial_roles
        .roles
        .iter()
        .position(|role| role == "payable_total")?;
    let rival = scores
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != payable)
        .map(|(_, score)| *score)
        .fold(f64::NEG_INFINITY, f64::max);
    let probability = scores[payable];
    let payable_ok = probability > rival
        && probability >= pack.payable_min_probability
        && probability - rival >= pack.payable_min_margin;
    let mut found = payable_ok.then(|| "payable_total".to_owned());
    for (name, head) in [
        ("transaction_date", pack.transaction_date.as_ref()),
        ("transaction_time", pack.transaction_time.as_ref()),
    ] {
        if let Some(head) = head {
            let accepts = head
                .model
                .score(text)
                .is_some_and(|scores| scores[0] >= head.min_probability);
            if accepts {
                if found.is_some() {
                    return None;
                }
                found = Some(name.to_owned());
            }
        }
    }
    found
}

/// Find candidates in a saved Model block. Geometry rows use integer centipoints.
pub fn saved_label_candidates(
    node_id: i32,
    text: &str,
    breaks: &[i32],
    lines: &[i32],
    regions: &[i32],
    cell: bool,
) -> Vec<LabelCandidate> {
    if node_id < 0 {
        return Vec::new();
    }
    crate::label::saved_label_spans(text, breaks, lines, regions, cell)
        .into_iter()
        .map(|(start, length, text)| LabelCandidate { node_id, text, start, length })
        .collect()
}

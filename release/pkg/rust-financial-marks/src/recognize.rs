use std::collections::HashSet;
#[cfg(feature = "classifier-reference")]
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use regex::Regex;

use crate::model::is_letter;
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
            || !candidate.text.chars().any(is_letter)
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

    /// Recognize model text while applying cell-only quantity-prefix handling.
    /// Existing callers can continue using `recognize_text_with_breaks` when node kind is unknown.
    pub fn recognize_model_text(
        &self,
        node_id: i32,
        text: &str,
        text_breaks: Option<&[usize]>,
        is_cell: bool,
    ) -> Vec<FinancialMark> {
        let candidates = label_candidates_for_model(node_id, text, text_breaks, is_cell);
        self.marks(candidates.iter())
    }
}

/// Find printed label spans around punctuation and numeric runs. Numeric values are only
/// boundaries: the candidate sent to the scorer contains printed label text only.
pub fn label_candidates(node_id: i32, text: &str) -> Vec<LabelCandidate> {
    label_candidates_fragment(node_id, text, 0)
}

/// Find printed-label candidates while respecting canonical `textBreaks` offsets.
/// Offsets count Unicode scalar values. Invalid or malformed offsets are ignored as a group,
/// and the original text is then processed as one fragment.
pub fn label_candidates_with_breaks(
    node_id: i32,
    text: &str,
    text_breaks: Option<&[usize]>,
) -> Vec<LabelCandidate> {
    label_candidates_for_model(node_id, text, text_breaks, false)
}

pub(crate) fn label_candidates_for_model(
    node_id: i32,
    text: &str,
    text_breaks: Option<&[usize]>,
    is_cell: bool,
) -> Vec<LabelCandidate> {
    let Some(breaks) = text_breaks.filter(|breaks| !breaks.is_empty()) else {
        return label_candidates(node_id, text);
    };
    let scalar_len = text.chars().count();
    let mut previous = 0;
    if breaks.iter().any(|&offset| {
        let invalid = offset <= previous || offset >= scalar_len;
        previous = offset;
        invalid
    }) {
        return label_candidates(node_id, text);
    }
    if node_id < 0 {
        return Vec::new();
    }

    let chars: Vec<char> = text.chars().collect();
    let mut spans = HashSet::new();
    let mut ordinary_spans = HashSet::new();
    let mut out = Vec::new();
    for candidate in label_candidates(node_id, text) {
        let span = (candidate.start, candidate.length);
        ordinary_spans.insert(span);
        if spans.insert(span) {
            out.push(candidate);
        }
    }
    let mut start = 0;
    for &end in breaks.iter().chain(std::iter::once(&scalar_len)) {
        let fragment: String = chars[start..end].iter().collect();
        for candidate in label_candidates_fragment(node_id, &fragment, start) {
            let mut tail = (candidate.start + candidate.length) as usize;
            while tail < end && matches!(chars[tail], ' ' | '\t') {
                tail += 1;
            }
            let ends_in_delimiter = [':', '：', '.', '．']
                .iter()
                .any(|delimiter| candidate.text.ends_with(*delimiter));
            let anchored = ends_in_delimiter
                || (tail < end && chars.get(tail).is_some_and(|ch| matches!(ch, ':' | '：')));
            if anchored && spans.insert((candidate.start, candidate.length)) {
                out.push(candidate);
            }
        }
        start = end;
    }
    if is_cell {
        append_quantity_prefix_candidates(
            node_id,
            text,
            breaks,
            &ordinary_spans,
            &mut out,
            &mut spans,
        );
    }
    append_paired_leading_labels(node_id, &chars, breaks, &mut out, &mut spans);
    out
}

fn append_paired_leading_labels(
    node_id: i32,
    chars: &[char],
    breaks: &[usize],
    out: &mut Vec<LabelCandidate>,
    spans: &mut HashSet<(i32, i32)>,
) {
    if breaks.len() < 3 || node_id < 0 {
        return;
    }
    let first_end = breaks[0];
    let second_end = breaks[1];
    let first: String = chars[..first_end]
        .iter()
        .collect::<String>()
        .trim_end_matches([' ', '\t'])
        .to_owned();
    let second: String = chars[first_end..second_end]
        .iter()
        .collect::<String>()
        .trim_end_matches([' ', '\t'])
        .to_owned();
    if !column_word().is_match(&first)
        || !(2..=24).contains(&first.chars().count())
        || !column_word().is_match(&second)
        || !(2..=24).contains(&second.chars().count())
    {
        return;
    }
    let tail: String = chars[second_end..].iter().collect();
    if !paired_header_values().is_match(&tail) {
        return;
    }
    for candidate in [
        LabelCandidate {
            node_id,
            length: first.chars().count() as i32,
            start: 0,
            text: first,
        },
        LabelCandidate {
            node_id,
            length: second.chars().count() as i32,
            start: first_end as i32,
            text: second,
        },
    ] {
        if spans.insert((candidate.start, candidate.length)) {
            out.push(candidate);
        }
    }
}

fn column_word() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(r"^[\p{L}\p{M}]{2,24}$").unwrap())
}

fn paired_header_values() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"^[\p{L}\p{M}]{2,24}(?:[ \t]+[\p{L}\p{M}]{2,24}){0,5}[ \t]+\p{Nd}{1,4}(?:[./-]\p{Nd}{1,4}){2}[ \t]+\p{Nd}{1,2}:\p{Nd}{2}(?::\p{Nd}{2})?[ \t]+\p{Nd}",
        )
        .unwrap()
    })
}

fn label_candidates_fragment(node_id: i32, text: &str, scalar_start: usize) -> Vec<LabelCandidate> {
    if node_id < 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut line_start = scalar_start;
    for original_line in text.split_inclusive(['\r', '\n']) {
        let line = original_line
            .strip_suffix(['\r', '\n'])
            .unwrap_or(original_line);
        let mut offset = 0usize;
        for value in numeric_run().find_iter(line) {
            let is_word = |ch| is_letter(ch) || char::is_numeric(ch);
            if line[..value.start()]
                .chars()
                .next_back()
                .is_some_and(is_word)
                || line[value.end()..]
                    .chars()
                    .next()
                    .is_some_and(|ch| is_word(ch) || ch == ':')
            {
                continue;
            }
            if let Some(candidate) =
                window_label(node_id, line, offset, value.start(), line_start, true)
            {
                out.push(candidate);
            }
            if let Some(candidate) =
                slash_reference_label(node_id, line, offset, value.start(), line_start)
            {
                out.push(candidate);
            }
            offset = value.end();
        }
        if let Some(candidate) = window_label(node_id, line, offset, line.len(), line_start, false)
        {
            out.push(candidate);
        }
        out.extend(equals_label_candidates(node_id, line, line_start));
        line_start += original_line.chars().count();
    }
    deduplicate(out)
}

fn slash_reference_label(
    node_id: i32,
    line: &str,
    offset: usize,
    end: usize,
    line_start: usize,
) -> Option<LabelCandidate> {
    let prefix = line.get(offset..end)?;
    let captures = slash_reference_field().captures(prefix)?;
    let whole = captures.get(0)?;
    let label = captures.name("label")?;
    let absolute_start = offset + whole.start();
    if line[..absolute_start]
        .chars()
        .next_back()
        .is_some_and(|ch| ch.is_alphanumeric() || matches!(ch, '/' | '.' | ':' | '-'))
    {
        return None;
    }
    Some(LabelCandidate {
        node_id,
        text: label.as_str().to_owned(),
        start: (line_start + line[..offset + label.start()].chars().count()) as i32,
        length: label.as_str().chars().count() as i32,
    })
}

fn slash_reference_field() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"\p{Nd}{1,16}[ \t]+/[ \t]+(?P<label>[\p{L}\p{M}]{2,24}(?:[ \t]+[\p{L}\p{M}]{2,24}){0,3})[ \t]*[:：]?[ \t]*$",
        )
        .unwrap()
    })
}

fn deduplicate(candidates: Vec<LabelCandidate>) -> Vec<LabelCandidate> {
    let mut spans = HashSet::new();
    candidates
        .into_iter()
        .filter(|candidate| spans.insert((candidate.start, candidate.length)))
        .collect()
}

fn equals_label_candidates(node_id: i32, line: &str, line_start: usize) -> Vec<LabelCandidate> {
    let mut fields = Vec::new();
    let mut search = 0;
    while let Some(captures) = equals_field().captures_at(line, search) {
        let Some(whole) = captures.get(0) else {
            break;
        };
        let Some(label) = captures.name("label") else {
            break;
        };
        let start = line[..label.start()].chars().count();
        let length = label.as_str().chars().count();
        fields.push(LabelCandidate {
            node_id,
            text: label.as_str().to_owned(),
            start: (line_start + start) as i32,
            length: length as i32,
        });
        if whole.end() == 0 {
            break;
        }
        search = whole.end() - 1;
    }
    if fields.len() >= 2 {
        fields
    } else {
        Vec::new()
    }
}

fn append_quantity_prefix_candidates(
    node_id: i32,
    text: &str,
    breaks: &[usize],
    ordinary_spans: &HashSet<(i32, i32)>,
    out: &mut Vec<LabelCandidate>,
    spans: &mut HashSet<(i32, i32)>,
) {
    if text.contains('\n') || text.contains('\r') {
        return;
    }
    let Some(prefix) = quantity_prefix().find(text) else {
        return;
    };
    let prefix_len = prefix.as_str().chars().count();
    if breaks.first().copied() != Some(prefix_len)
        || !text[prefix.end()..].chars().next().is_some_and(is_letter)
    {
        return;
    }
    let fragment = &text[prefix.end()..];
    let suffix_candidates = label_candidates_fragment(node_id, fragment, prefix_len);
    let suffix_ends: HashSet<i32> = suffix_candidates
        .iter()
        .filter(|candidate| candidate.start == prefix_len as i32)
        .map(|candidate| candidate.start + candidate.length)
        .collect();
    let overlapping_ordinary: HashSet<(i32, i32)> = ordinary_spans
        .iter()
        .copied()
        .filter(|(start, length)| *start == 0 && suffix_ends.contains(&(*start + *length)))
        .collect();
    if !overlapping_ordinary.is_empty() {
        out.retain(|candidate| {
            !overlapping_ordinary.contains(&(candidate.start, candidate.length))
        });
        for span in overlapping_ordinary {
            spans.remove(&span);
        }
    }
    for candidate in suffix_candidates {
        if spans.insert((candidate.start, candidate.length)) {
            out.push(candidate);
        }
    }
}

fn window_label(
    node_id: i32,
    line: &str,
    offset: usize,
    end: usize,
    line_start: usize,
    before_numeric_run: bool,
) -> Option<LabelCandidate> {
    let raw = line.get(offset..end)?;
    let start = if before_numeric_run {
        reference_label_start(raw)
    } else {
        0
    };
    let raw = raw.get(start..)?;
    let trimmed = raw.trim_start_matches(|ch: char| {
        ch.is_whitespace() || matches!(ch, ',' | ';' | '|' | '·' | '—' | '–')
    });
    let trimmed_start = offset + start + raw.len() - trimmed.len();
    let trimmed = if before_numeric_run {
        static DASH: OnceLock<Regex> = OnceLock::new();
        DASH.get_or_init(|| Regex::new(r"[ \t]+[—–][ \t]+$").unwrap())
            .find(trimmed)
            .map_or(trimmed, |dash| &trimmed[..dash.start()])
    } else {
        trimmed
    };
    let colon = trimmed
        .char_indices()
        .find(|(_, ch)| *ch == ':' || *ch == '：')
        .map(|(index, _)| index);
    let left = colon.map_or(trimmed, |index| &trimmed[..index]).trim_end();
    if left.chars().count() > 2 * 120 + 64 {
        return None;
    }
    let text = if let Some(captures) = labeled_amount().captures(left) {
        captures.get(1).map_or(left, |prefix| prefix.as_str())
    } else {
        left.strip_suffix("(EUR)")
            .or_else(|| left.strip_suffix("(USD)"))
            .unwrap_or(left)
            .trim_end()
    };
    let length = text.chars().count();
    if length == 0 || length > 120 || !text.chars().any(is_letter) {
        return None;
    }
    let text_byte_start = trimmed_start + left.find(text).unwrap_or(0);
    let scalar_start = line[..text_byte_start].chars().count();
    Some(LabelCandidate {
        node_id,
        text: text.to_owned(),
        start: (line_start + scalar_start) as i32,
        length: length as i32,
    })
}

fn reference_label_start(raw: &str) -> usize {
    let chars: Vec<char> = raw.chars().collect();
    let mut candidate = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        if i > 0 && chars[i - 1] != ' ' && chars[i - 1] != '\t' {
            i += 1;
            continue;
        }
        let word_start = i;
        while i < chars.len()
            && (chars[i].is_alphanumeric() || matches!(chars[i], '.' | '/' | ':' | '-'))
        {
            i += 1;
        }
        let word_end = i;
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        let after_space = i;
        while i < chars.len()
            && (chars[i] == ' ' || chars[i] == '\t' || matches!(chars[i], '—' | '–' | '|'))
        {
            i += 1;
        }
        if word_end > word_start
            && chars[word_start..word_end].iter().any(|ch| ch.is_numeric())
            && after_space > word_end
            && chars.get(i).is_some_and(|ch| is_letter(*ch))
        {
            candidate = chars[..after_space].iter().map(|ch| ch.len_utf8()).sum();
        }
        if i <= word_start {
            i = word_start + 1;
        }
    }
    candidate
}

fn numeric_run() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"\p{Nd}{1,16}(?:(?:[./-]\p{Nd}{1,16}){2,8}|(?::\p{Nd}{1,16}){1,8})(?:[A-Za-z]\p{Nd}{1,16}(?::\p{Nd}{1,16}){1,8})?",
        )
        .unwrap()
    })
}

fn equals_field() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:^|=)[ \t]*(?P<label>[\p{L}\p{M}]{2,}(?:[ \t]+[\p{L}\p{M}]+){0,3})[ \t]+=")
            .unwrap()
    })
}

fn quantity_prefix() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\p{Nd}{1,2}[ \t]+").unwrap())
}

fn labeled_amount() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?iu)^(.*?)(?:\s+(?:(?:USD|EUR|GBP|SEK|NOK|DKK|ISK|AUD|CAD|IDR|MYR|RM|RP|SGD|JPY|CNY|HKD|CHF)\.?\s*|\(\s*(?:USD|EUR|GBP|SEK|NOK|DKK|ISK|AUD|CAD|IDR|MYR|RM|RP|SGD|JPY|CNY|HKD|CHF)\.?\s*\))?\s*|\s*\p{Sc}\s*)[+−-]?\p{Nd}+(?:[.,\u{00a0}\u{202f} ]\p{Nd}{3})*(?:\s*[.,]\s*\p{Nd}{1,3})?(?:\s*\p{Sc}|\s+(?:USD|EUR|GBP|SEK|NOK|DKK|ISK|AUD|CAD|IDR|MYR|RM|RP|SGD|JPY|CNY|HKD|CHF)\.?)?$").unwrap())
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

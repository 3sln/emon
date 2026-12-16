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

// Candidate labels are short runs of printed words. A run ends at a line or layout break, a wide
// gap, strong punctuation, or a value (digits with their punctuation and currency symbols).
// Long runs are not candidates, and a block that reads as prose yields none. This mirrors
// `candidatesForBlock` in release/pkg/marks/recognize.js.
const MAX_LABEL_WORDS: usize = 6;
const MAX_LABEL_SCALARS: usize = 48;
const PROSE_RUN_WORDS: usize = 10;
// A long block with few values reads as prose even when numbers split its runs.
const PROSE_BLOCK_WORDS: usize = 10;
const PROSE_WORDS_PER_VALUE: usize = 4;
const STRONG: &[char] = &[
    ':', '：', '=', '|', '¦', ';', '；', ',', '，', '、', '。', '·', '•', '*', '—', '–', '\t',
];
const NUMERIC_PUNCTUATION: &[char] = &['.', ',', ':', '/', '-', '+', '%', '\''];
const CONNECTORS: &[&str] = &["&", "/", "+", "-"];
const CURRENCY_WORDS: &[&str] = &[
    "usd", "eur", "gbp", "sek", "nok", "dkk", "isk", "aud", "cad", "idr", "myr", "rm", "rp", "sgd",
    "jpy", "cny", "hkd", "chf", "kr",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Word,
    Space,
    Boundary,
}

struct Word {
    start: usize,
    end: usize,
    lettered: bool,
    word: bool,
}

fn is_digit(ch: char) -> bool {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| Regex::new(r"^\p{Nd}$").unwrap());
    ch.is_numeric() && regex.is_match(ch.encode_utf8(&mut [0; 4]))
}

/// A cased letter (Lu, Ll, Lt, Lm): only these glue to digits, so 2025年8月2日 holds three values.
fn is_cased(ch: char) -> bool {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| Regex::new(r"^[\p{Lu}\p{Ll}\p{Lt}\p{Lm}]$").unwrap());
    regex.is_match(ch.encode_utf8(&mut [0; 4]))
}

/// White space as JavaScript's `\s` has it: U+FEFF is, U+0085 is not.
fn is_space(ch: char) -> bool {
    (ch.is_whitespace() && ch != '\u{85}') || ch == '\u{feff}'
}

fn is_currency_symbol(ch: char) -> bool {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    let regex = REGEX.get_or_init(|| Regex::new(r"^\p{Sc}$").unwrap());
    !ch.is_ascii_alphanumeric() && regex.is_match(ch.encode_utf8(&mut [0; 4]))
}

fn is_currency_word(text: &str) -> bool {
    let lower = text.to_lowercase();
    let code = lower.strip_prefix(['(', '[']).unwrap_or(&lower);
    let code = code.strip_suffix('.').unwrap_or(code);
    let code = code.strip_suffix([')', ']']).unwrap_or(code);
    CURRENCY_WORDS.contains(&code)
}

fn leading_kept(ch: char) -> bool {
    is_letter(ch) || ch.is_numeric() || matches!(ch, '(' | '[')
}

fn trailing_kept(ch: char) -> bool {
    is_letter(ch) || ch.is_numeric() || matches!(ch, '.' | ')' | ']' | '%')
}

/// The letters touching a digit run, lowercased, or "" when none touch it.
fn adjacent_letters(chars: &[char], from: usize, forward: bool) -> String {
    let letters: Vec<char> = if forward {
        chars[from..]
            .iter()
            .copied()
            .take_while(|ch| is_letter(*ch))
            .collect()
    } else {
        let mut back: Vec<char> = chars[..from]
            .iter()
            .rev()
            .copied()
            .take_while(|ch| is_letter(*ch))
            .collect();
        back.reverse();
        back
    };
    letters.into_iter().collect::<String>().to_lowercase()
}

/// Classify each scalar as part of a word, a soft space or a boundary, and count values.
fn scalar_classes(chars: &[char]) -> (Vec<Class>, usize) {
    let space = |index: Option<usize>| {
        index
            .and_then(|i| chars.get(i))
            .is_some_and(|ch| is_space(*ch))
    };
    let mut classes: Vec<Class> = (0..chars.len())
        .map(|i| {
            let ch = chars[i];
            if ch == '\n' || ch == '\r' || STRONG.contains(&ch) {
                Class::Boundary
            } else if is_space(ch) {
                if space(i.checked_sub(1)) || space(Some(i + 1)) {
                    Class::Boundary
                } else {
                    Class::Space
                }
            } else {
                Class::Word
            }
        })
        .collect();
    // A value is digits with their punctuation and currency symbols. Digits glued to letters
    // without punctuation stay in the word: OCR confusions such as T0TAL and reference codes
    // such as TID3287 are not values beside a label.
    let mut values = 0;
    let mut i = 0;
    while i < chars.len() {
        if !is_digit(chars[i]) {
            i += 1;
            continue;
        }
        let mut start = i;
        let mut end = i;
        while end < chars.len()
            && (is_digit(chars[end]) || NUMERIC_PUNCTUATION.contains(&chars[end]))
        {
            end += 1;
        }
        while end > i + 1 && !is_digit(chars[end - 1]) {
            end -= 1;
        }
        let punctuated = chars[start..end].iter().any(|ch| !is_digit(*ch));
        let before = adjacent_letters(chars, start, false);
        let after = adjacent_letters(chars, end, true);
        let glued = (start > 0 && is_cased(chars[start - 1])
            || chars.get(end).is_some_and(|ch| is_cased(*ch)))
            && !CURRENCY_WORDS.contains(&before.as_str())
            && !CURRENCY_WORDS.contains(&after.as_str());
        if punctuated || !glued {
            let attached = |ch: char| NUMERIC_PUNCTUATION.contains(&ch) || is_currency_symbol(ch);
            while start > 0 && attached(chars[start - 1]) {
                start -= 1;
            }
            while end < chars.len() && attached(chars[end]) {
                end += 1;
            }
            classes[start..end].fill(Class::Boundary);
            values += 1;
        }
        i = end.max(i + 1);
    }
    (classes, values)
}

fn label_runs(
    chars: &[char],
    from: usize,
    to: usize,
    classes: &[Class],
    runs: &mut Vec<Vec<Word>>,
) {
    let mut run: Vec<Word> = Vec::new();
    let flush = |run: &mut Vec<Word>, runs: &mut Vec<Vec<Word>>| {
        while run.last().is_some_and(|word| !word.lettered) {
            run.pop();
        }
        if !run.is_empty() {
            runs.push(std::mem::take(run));
        }
    };
    let mut i = from;
    while i < to {
        match classes[i] {
            Class::Boundary => {
                flush(&mut run, runs);
                i += 1;
                continue;
            }
            Class::Space => {
                i += 1;
                continue;
            }
            Class::Word => {}
        }
        let mut end = i;
        while end < to && classes[end] == Class::Word {
            end += 1;
        }
        let text: String = chars[i..end].iter().collect();
        let lettered = text.chars().any(is_letter);
        let unit = !lettered && text.chars().any(is_currency_symbol);
        let joins = (unit || CONNECTORS.contains(&text.as_str()))
            && run.last().is_some_and(|word| word.lettered);
        if lettered || joins {
            run.push(Word {
                start: i,
                end,
                lettered: lettered || unit,
                word: lettered,
            });
        } else {
            flush(&mut run, runs);
        }
        i = end;
    }
    flush(&mut run, runs);
}

fn run_candidates(node_id: i32, chars: &[char], run: &[Word], out: &mut Vec<LabelCandidate>) {
    let mut start = run[0].start;
    let mut end = run[run.len() - 1].end;
    while start < end && !leading_kept(chars[start]) {
        start += 1;
    }
    while end > start && !trailing_kept(chars[end - 1]) {
        end -= 1;
    }
    let emit = |to: usize, out: &mut Vec<LabelCandidate>| {
        let text: String = chars[start..to].iter().collect();
        let length = to - start;
        if text.chars().filter(|ch| is_letter(*ch)).count() >= 2 && length <= MAX_LABEL_SCALARS {
            out.push(LabelCandidate {
                node_id,
                text,
                start: start as i32,
                length: length as i32,
            });
        }
    };
    emit(end, out);
    // A trailing currency code can be printed as part of a caption or beside the amount.
    let words: Vec<usize> = (0..run.len()).filter(|&index| run[index].word).collect();
    if let [.., _, last] = words[..] {
        let word: String = chars[run[last].start..run[last].end].iter().collect();
        if is_currency_word(&word) {
            let mut to = run[last - 1].end;
            while to > start && !trailing_kept(chars[to - 1]) {
                to -= 1;
            }
            emit(to, out);
        }
    }
}

pub(crate) fn label_candidates_for_model(
    node_id: i32,
    text: &str,
    text_breaks: Option<&[usize]>,
) -> Vec<LabelCandidate> {
    if node_id < 0 {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut boundaries = Vec::new();
    if let Some(breaks) = text_breaks.filter(|breaks| !breaks.is_empty()) {
        let mut previous = 0;
        if breaks.iter().all(|&offset| {
            let valid = offset > previous && offset < chars.len();
            previous = offset;
            valid
        }) {
            boundaries.extend_from_slice(breaks);
        }
    }
    boundaries.push(chars.len());
    let (classes, values) = scalar_classes(&chars);
    let mut runs = Vec::new();
    let mut from = 0;
    for to in boundaries {
        label_runs(&chars, from, to, &classes, &mut runs);
        from = to;
    }
    let word_count = |run: &[Word]| run.iter().filter(|word| word.word).count();
    if runs.iter().any(|run| word_count(run) > PROSE_RUN_WORDS) {
        return Vec::new();
    }
    let words: usize = runs.iter().map(|run| word_count(run)).sum();
    if words >= PROSE_BLOCK_WORDS && words > PROSE_WORDS_PER_VALUE * values {
        return Vec::new();
    }
    let mut out = Vec::new();
    for run in runs.iter().filter(|run| word_count(run) <= MAX_LABEL_WORDS) {
        run_candidates(node_id, &chars, run, &mut out);
    }
    let mut spans = HashSet::new();
    out.retain(|candidate| spans.insert((candidate.start, candidate.length)));
    out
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

const TEXT_KINDS = new Set(['heading', 'paragraph', 'cell', 'term', 'definition']);
const IDENTIFIER = /^[A-Za-z0-9][A-Za-z0-9._:/-]*(?![\s\S])/;
const LABEL_LIMIT = 120;
const OCR_CONFUSIONS = [
  ['0', 'o'], ['1', 'i'], ['1', 'l'], ['5', 's'], ['8', 'b'],
  ['rn', 'm'], ['vv', 'w'], ['cl', 'd'], ['l', 'i'],
];

// Candidate labels are short runs of printed words. A run ends at a line or
// layout break, a wide gap, strong punctuation, or a value (digits with their
// punctuation and currency symbols). Nothing has to follow a run, so a caption
// is a candidate whether or not a value is printed after it. Long runs are not
// candidates, and a block that reads as prose yields none. Recognizers that
// need other spans can read whole blocks with `input: 'block'`.
const MAX_LABEL_WORDS = 6;
const MAX_LABEL_SCALARS = 48;
const PROSE_RUN_WORDS = 10;
// A long block with few values reads as prose even when numbers split its runs.
const PROSE_BLOCK_WORDS = 10;
const PROSE_WORDS_PER_VALUE = 4;
const STRONG = new Set([':', '：', '=', '|', '¦', ';', '；', ',', '，', '、', '。', '·', '•', '*', '—', '–', '\t']);
const NUMERIC_PUNCTUATION = new Set(['.', ',', ':', '/', '-', '+', '%', '\'']);
const CONNECTORS = new Set(['&', '/', '+', '-']);
const CURRENCY_WORDS = new Set(['usd', 'eur', 'gbp', 'sek', 'nok', 'dkk', 'isk', 'aud', 'cad', 'idr', 'myr', 'rm', 'rp', 'sgd', 'jpy', 'cny', 'hkd', 'chf', 'kr']);
const LETTER = /\p{L}/u;
// Cased letters glue to digits (T0TAL, TID3287); ideographs and other letters do not (2025年8月2日).
const CASED = /[\p{Lu}\p{Ll}\p{Lt}\p{Lm}]/u;
const DIGIT = /\p{Nd}/u;
const SPACE = /\s/u;
const CURRENCY_SYMBOL = /\p{Sc}/u;
const currencyCode = (word) => word.toLowerCase().replace(/^[([]/u, '').replace(/[)\]]?\.?$/u, '');
const LEADING_TRIM = /[\p{L}\p{N}([]/u;
const TRAILING_TRIM = /[\p{L}\p{N}.)\]%]/u;

// The letters touching a digit run, lowercased, or '' when none touch it.
function adjacentLetters(chars, from, step) {
  let letters = '';
  for (let i = step < 0 ? from - 1 : from; i >= 0 && i < chars.length && LETTER.test(chars[i]); i += step) {
    letters = step < 0 ? chars[i] + letters : letters + chars[i];
  }
  return letters.toLowerCase();
}

// Classify each scalar: 0 word, 1 soft space, 2 boundary. Also count values.
function scalarClasses(chars) {
  const classes = new Uint8Array(chars.length);
  let values = 0;
  for (let i = 0; i < chars.length; i++) {
    const ch = chars[i];
    if (ch === '\n' || ch === '\r' || STRONG.has(ch)) classes[i] = 2;
    else if (SPACE.test(ch)) classes[i] = SPACE.test(chars[i - 1] ?? '') || SPACE.test(chars[i + 1] ?? '') ? 2 : 1;
  }
  // A value is digits with their punctuation and currency symbols. Digits glued
  // to letters without punctuation stay in the word: OCR confusions such as
  // T0TAL and reference codes such as TID3287 are not values beside a label.
  for (let i = 0; i < chars.length; i++) {
    if (!DIGIT.test(chars[i])) continue;
    let start = i;
    let end = i;
    while (end < chars.length && (DIGIT.test(chars[end]) || NUMERIC_PUNCTUATION.has(chars[end]))) end++;
    while (end > i + 1 && !DIGIT.test(chars[end - 1])) end--;
    const punctuated = chars.slice(start, end).some((ch) => !DIGIT.test(ch));
    const before = adjacentLetters(chars, start, -1);
    const after = adjacentLetters(chars, end, 1);
    const glued = (CASED.test(chars[start - 1] ?? '') || CASED.test(chars[end] ?? ''))
      && !CURRENCY_WORDS.has(before) && !CURRENCY_WORDS.has(after);
    if (punctuated || !glued) {
      while (start > 0 && (NUMERIC_PUNCTUATION.has(chars[start - 1]) || CURRENCY_SYMBOL.test(chars[start - 1]))) start--;
      while (end < chars.length && (NUMERIC_PUNCTUATION.has(chars[end]) || CURRENCY_SYMBOL.test(chars[end]))) end++;
      classes.fill(2, start, end);
      values++;
    }
    i = end - 1;
  }
  return { classes, values };
}

function* labelRuns(chars, from, to, classes) {
  let run = [];
  const flush = function* () {
    while (run.length && !run.at(-1).lettered) run.pop();
    if (run.length) yield run;
    run = [];
  };
  let i = from;
  while (i < to) {
    if (classes[i] === 2) {
      yield* flush();
      i++;
      continue;
    }
    if (classes[i] === 1) {
      i++;
      continue;
    }
    let end = i;
    while (end < to && classes[end] === 0) end++;
    const text = chars.slice(i, end).join('');
    const lettered = LETTER.test(text);
    const unit = !lettered && CURRENCY_SYMBOL.test(text);
    if (lettered || ((unit || CONNECTORS.has(text)) && run.length && run.at(-1).lettered)) {
      run.push({ start: i, end, text, lettered: lettered || unit, word: lettered });
    } else {
      yield* flush();
    }
    i = end;
  }
  yield* flush();
}

function* runCandidates(chars, run) {
  let start = run[0].start;
  let end = run.at(-1).end;
  while (start < end && !LEADING_TRIM.test(chars[start])) start++;
  while (end > start && !TRAILING_TRIM.test(chars[end - 1])) end--;
  const words = run.filter(({ word }) => word);
  const emit = (to) => {
    const text = chars.slice(start, to).join('');
    const letters = text.match(/\p{L}/gu)?.length ?? 0;
    const length = to - start;
    return letters >= 2 && length <= MAX_LABEL_SCALARS ? { text, start, length } : undefined;
  };
  const whole = emit(end);
  if (whole) yield whole;
  // A trailing currency code can be printed as part of a caption or beside the amount.
  const last = words.at(-1);
  if (words.length > 1 && CURRENCY_WORDS.has(currencyCode(last.text))) {
    const previous = run[run.indexOf(last) - 1];
    let to = previous.end;
    while (to > start && !TRAILING_TRIM.test(chars[to - 1])) to--;
    const shorter = emit(to);
    if (shorter) yield shorter;
  }
}

function* candidatesForBlock({ text, textBreaks }) {
  const chars = [...text];
  const boundaries = [];
  if (Array.isArray(textBreaks) && textBreaks.length && Array.from(textBreaks).every((offset, i) =>
    Number.isSafeInteger(offset) && offset > (i ? textBreaks[i - 1] : 0) && offset < chars.length)) {
    boundaries.push(...textBreaks);
  }
  boundaries.push(chars.length);
  const { classes, values } = scalarClasses(chars);
  const runs = [];
  let from = 0;
  for (const to of boundaries) {
    for (const run of labelRuns(chars, from, to, classes)) runs.push(run);
    from = to;
  }
  const wordCount = (run) => run.filter(({ word }) => word).length;
  if (runs.some((run) => wordCount(run) > PROSE_RUN_WORDS)) return;
  const words = runs.reduce((sum, run) => sum + wordCount(run), 0);
  if (words >= PROSE_BLOCK_WORDS && words > PROSE_WORDS_PER_VALUE * values) return;
  const spans = new Set();
  for (const run of runs) {
    if (wordCount(run) > MAX_LABEL_WORDS) continue;
    for (const candidate of runCandidates(chars, run)) {
      const key = `${candidate.start}:${candidate.length}`;
      if (spans.has(key)) continue;
      spans.add(key);
      yield candidate;
    }
  }
}

function normalize(text) {
  return (text.normalize('NFKC').toLowerCase().match(/[\p{L}\p{M}\p{N}]+/gu) ?? []).join(' ');
}

function copyMark(mark) {
  if (!mark || typeof mark !== 'object' || Array.isArray(mark)) {
    throw new TypeError('mark must be an object mapping tags to label arrays');
  }
  return Object.freeze(Object.fromEntries(Object.entries(mark).map(([tag, terms]) => {
    if (!IDENTIFIER.test(tag) || !Array.isArray(terms) || !terms.length || [...terms].some(
      (term) => typeof term !== 'string' || [...term].length > LABEL_LIMIT || !normalize(term),
    )) {
      throw new TypeError(`invalid mark definition for ${tag}`);
    }
    return [tag, Object.freeze([...terms])];
  })));
}

function insert(index, wording, tag) {
  if (!index.has(wording)) index.set(wording, new Set());
  index.get(wording).add(tag);
}

function* singleOcrErrors(label) {
  for (const pair of OCR_CONFUSIONS) {
    for (const [from, to] of [pair, [...pair].reverse()]) {
      for (let i = label.indexOf(from); i !== -1; i = label.indexOf(from, i + 1)) {
        yield label.slice(0, i) + to + label.slice(i + from.length);
      }
    }
  }
  const chars = [...label];
  for (let i = 1; i < chars.length; i += 1) {
    if (chars[i] === ' ') yield chars.slice(0, i).concat(chars.slice(i + 1)).join('');
    else if (chars[i - 1] !== ' ') yield [...chars.slice(0, i), ' ', ...chars.slice(i)].join('');
  }
}

/** Compile a recognizer for exact and single OCR-correction matches. */
export function createOcrMarkRecognizer(aliases) {
  const mark = copyMark(aliases);
  return {
    outputTags: Object.freeze(Object.keys(mark)),
    initialize() {
      const exact = new Map();
      const fuzzy = new Map();
      for (const [tag, terms] of Object.entries(mark)) {
        for (const term of terms) {
          const label = normalize(term);
          insert(exact, label, tag);
          if ((label.match(/\p{L}/gu) ?? []).length >= 5) {
            for (const spelling of singleOcrErrors(label)) insert(fuzzy, spelling, tag);
          }
        }
      }
      return ({ text }) => {
        const label = normalize(text);
        const tags = exact.get(label) ?? fuzzy.get(label);
        return tags?.size === 1 ? [{ tag: tags.values().next().value }] : [];
      };
    },
  };
}

export async function prepareMarks(custom = {}, document) {
  if (!custom || typeof custom !== 'object' || Array.isArray(custom)) {
    throw new TypeError('markRecognizers must be an object mapping names to recognizers');
  }
  const providers = Object.entries(custom);
  if (!providers.length) throw new TypeError('mark requires at least one named mark recognizer');
  const configured = providers.map(([name, recognizer]) => {
    if (!IDENTIFIER.test(name) || typeof recognizer?.initialize !== 'function') {
      throw new TypeError(`invalid mark recognizer: ${name}`);
    }
    if (recognizer.input !== undefined && recognizer.input !== 'label' && recognizer.input !== 'block') {
      throw new TypeError(`mark recognizer ${name} input must be label or block`);
    }
    const tags = recognizer.outputTags;
    if (!Array.isArray(tags) || !tags.length
        || [...tags].some((tag) => typeof tag !== 'string' || !IDENTIFIER.test(tag))) {
      throw new TypeError(`mark recognizer ${name} must declare valid outputTags`);
    }
    return { source: name, recognizer, tags: new Set(tags) };
  });
  const recognizers = await Promise.all(configured.map(async ({ source, recognizer, tags }) => {
    const recognize = await recognizer.initialize(document);
    if (typeof recognize !== 'function') throw new TypeError(`mark recognizer ${source} must return a function`);
    return { source, recognize, tags, input: recognizer.input ?? 'label' };
  }));
  return { recognizers };
}

async function recognizeSpans(spans, context, { source, recognize, tags }) {
  const annotations = [];
  const seen = new Set();
  for (const candidate of spans) {
    const found = await recognize({ ...candidate, ...context, path: [...context.path] });
    if (!Array.isArray(found)) throw new TypeError(`mark recognizer ${source} must return an array`);
    for (const result of found) {
      const { tag, confidence, span = { start: 0, length: candidate.length } } = result ?? {};
      if (!tags.has(tag)) {
        throw new TypeError(`mark recognizer ${source} returned an undeclared tag`);
      }
      if (confidence !== undefined && (!Number.isFinite(confidence) || confidence < 0 || confidence > 1)) {
        throw new RangeError('mark confidence must be a number between 0 and 1');
      }
      const { start, length } = span ?? {};
      if (!Number.isInteger(start) || !Number.isInteger(length)
          || start < 0 || length < 1 || length > candidate.length - start) {
        throw new RangeError(`mark recognizer ${source} returned a span outside its candidate`);
      }
      const offset = candidate.start + start;
      const key = `${offset} ${length} ${tag}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const annotation = { tag, source, start: offset, length };
      if (confidence !== undefined) annotation.confidence = confidence;
      annotations.push(annotation);
    }
  }
  return annotations;
}

// `coreCandidates` (D1000): the live Model's own candidates by node id (`model.markCandidates()`), which also end runs at
// the starts of a block's `lines` that do not continue a wrap; a parsed JSON document is read with the port below.
export async function applyMarks(document, { recognizers }, coreCandidates) {
  const marks = new Map();
  const useLabels = recognizers.some(({ input }) => input === 'label');
  const useBlocks = recognizers.some(({ input }) => input === 'block');
  const pending = [{ node: document.body, path: [] }];
  while (pending.length) {
    const { node, path } = pending.pop();
    for (let i = (node.children?.length ?? 0) - 1; i >= 0; i -= 1) {
      pending.push({ node: node.children[i], path: [...path, i] });
    }
    if (!TEXT_KINDS.has(node.kind) || typeof node.text !== 'string' || !node.text.length) continue;
    const labels = !useLabels ? [] : coreCandidates
      ? (coreCandidates.get(node.id) ?? []).map(({ text, start, length }) => ({ text, start, length }))
      : [...candidatesForBlock(node)];
    const block = useBlocks ? [{ text: node.text, start: 0, length: [...node.text].length }] : [];
    const context = { nodeId: node.id, kind: node.kind, path };
    if (typeof document.profile === 'string') context.profile = document.profile;
    const results = await Promise.all(recognizers.map((provider) => recognizeSpans(
      provider.input === 'block' ? block : labels, context, provider,
    )));
    const annotations = results.flat().sort((left, right) => left.start - right.start);
    if (annotations.length) marks.set(node.id, annotations);
  }
  return marks;
}

const TEXT_KINDS = new Set(['heading', 'paragraph', 'cell']);
const IDENTIFIER = /^[A-Za-z0-9][A-Za-z0-9._:/-]*(?![\s\S])/;
const LABEL_LIMIT = 120;
const CANDIDATE_LIMIT = LABEL_LIMIT * 2 + 64; // UTF-16 units, including room for a trailing amount.
const OCR_CONFUSIONS = [
  ['0', 'o'], ['1', 'i'], ['1', 'l'], ['5', 's'], ['8', 'b'],
  ['rn', 'm'], ['vv', 'w'], ['cl', 'd'], ['l', 'i'],
];
const CURRENCY = String.raw`(?:USD|EUR|GBP|SEK|NOK|DKK|ISK|AUD|CAD|IDR|MYR|RM|RP|SGD|JPY|CNY|HKD|CHF)`;
const PAREN_CURRENCY = String.raw`\(\s*${CURRENCY}\.?\s*\)`;
const AMOUNT = String.raw`[+−-]?\p{Nd}+(?:[.,\u00a0\u202f ]\p{Nd}{3})*(?:\s*[.,]\s*\p{Nd}{1,3})?`;
const LABELED_AMOUNT = new RegExp(
  String.raw`^(.*?)(?:\s+(?:(?:${CURRENCY}\.?|${PAREN_CURRENCY})\s*)?|\s*\p{Sc}\s*)${AMOUNT}(?:\s*\p{Sc}|\s+${CURRENCY}\.?)?$`,
  'iu',
);
const TRAILING_CURRENCY_HINT = new RegExp(String.raw`\s+${PAREN_CURRENCY}$`, 'iu');
// Separate labels on a merged line at structured numeric runs. Ordinary decimal
// amounts are handled by the amount suffix rule. Bounds keep malformed OCR
// strings with repeated separators from causing unbounded backtracking.
const NUMERIC_RUN = /(?<![\p{L}\p{N}])\p{Nd}{1,16}(?:(?:[./-]\p{Nd}{1,16}){2,8}|(?::\p{Nd}{1,16}){1,8})(?:[A-Za-z]\p{Nd}{1,16}(?::\p{Nd}{1,16}){1,8})?(?![\p{L}\p{N}:])/gu;
const TRAILING_RUN_SEPARATOR = /[ \t][—–][ \t]+(?![\s\S])/u;
const REFERENCE_BEFORE_LABEL = /(?<![^ \t])([\p{L}\p{N}./:-]+)[ \t]+(?=[ \t—–|]*\p{L})/gu;
const SLASH_FIELD = /(?<![\p{L}\p{N}/.:-])\p{Nd}{1,16}[ \t]+\/[ \t]+([\p{L}\p{M}]{2,24}(?:[ \t]+[\p{L}\p{M}]{2,24}){0,3})[ \t]*[:：]?[ \t]*(?![\s\S])/u;
const EQUALS_FIELD = /(?:^|=)[ \t]*([\p{L}\p{M}]{2,}(?:[ \t]+[\p{L}\p{M}]+){0,3})[ \t]+(?==)/gu;
const QUANTITY_PREFIX = /^\p{Nd}{1,2}[ \t]+(?=\p{L})/u;
const COLUMN_LABEL = /^([\p{L}\p{M}]{2,24})[ \t]*(?![\s\S])/u;
const PAIRED_VALUES = /^[\p{L}\p{M}]{2,24}(?:[ \t]+[\p{L}\p{M}]{2,24}){0,5}[ \t]+\p{Nd}{1,4}(?:[./-]\p{Nd}{1,4}){2}[ \t]+\p{Nd}{1,2}:\p{Nd}{2}(?::\p{Nd}{2})?[ \t]+(?=\p{Nd})/u;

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

function windowLabel(line, offset, end, lineStart, beforeNumericRun = false) {
  let start = offset;
  if (beforeNumericRun) {
    // OCR can join a reference number and the next printed field onto one line.
    for (const reference of line.slice(offset, end).matchAll(REFERENCE_BEFORE_LABEL)) {
      if (/\p{N}/u.test(reference[1])) start = offset + reference.index + reference[0].length;
    }
  }
  const raw = line.slice(start, end);
  const trimmed = raw.replace(/^[\s,;|·—–]+/u, '');
  const field = beforeNumericRun ? trimmed.replace(TRAILING_RUN_SEPARATOR, '') : trimmed;
  const colon = field.search(/[:：]/u);
  const left = (colon < 0 ? field : field.slice(0, colon)).trimEnd();
  if (left.length > CANDIDATE_LIMIT) return undefined;
  const text = left.match(LABELED_AMOUNT)?.[1] ?? (colon < 0 ? left : left.replace(TRAILING_CURRENCY_HINT, ''));
  const length = [...text].length;
  if (!length || length > LABEL_LIMIT || !/\p{L}/u.test(text)) return undefined;
  const indentEnd = start + raw.length - trimmed.length;
  return { text, start: lineStart + [...line.slice(0, indentEnd)].length, length };
}

function* candidateSpans(text, scalarStart = 0) {
  let lastIndex = 0;
  let lineStart = scalarStart;
  for (const line of text.matchAll(/[^\r\n]+/gu)) {
    lineStart += [...text.slice(lastIndex, line.index)].length;
    lastIndex = line.index;
    let offset = 0;
    for (const value of line[0].matchAll(NUMERIC_RUN)) {
      const label = windowLabel(line[0], offset, value.index, lineStart, true);
      if (label) yield label;
      // A spaced slash can separate a numeric reference from a printed label.
      const field = line[0].slice(offset, value.index).match(SLASH_FIELD);
      if (field) {
        const start = offset + field.index + field[0].lastIndexOf(field[1]);
        yield { text: field[1], start: lineStart + [...line[0].slice(0, start)].length, length: [...field[1]].length };
      }
      offset = value.index + value[0].length;
    }
    const label = windowLabel(line[0], offset, line[0].length, lineStart);
    if (label) yield label;
  }
}

function* equalsFields(text) {
  let lastIndex = 0;
  let lineStart = 0;
  for (const line of text.matchAll(/[^\r\n]+/gu)) {
    lineStart += [...text.slice(lastIndex, line.index)].length;
    lastIndex = line.index;
    if (!line[0].includes('=')) continue;
    const fields = [...line[0].matchAll(EQUALS_FIELD)];
    if (fields.length < 2) continue;
    for (const field of fields) {
      const label = field[1];
      const offset = field.index + field[0].indexOf(label);
      const length = [...label].length;
      if (length <= LABEL_LIMIT) {
        yield { text: label, start: lineStart + [...line[0].slice(0, offset)].length, length };
      }
    }
  }
}

function* layoutCandidates(chars, textBreaks) {
  if (!chars) return;
  // Layout can reveal extra fields without truncating a candidate the ordinary
  // pass already sees. Require printed punctuation on newly exposed labels.
  let start = 0;
  for (const end of [...textBreaks, chars.length]) {
    for (const candidate of candidateSpans(chars.slice(start, end).join(''), start)) {
      let tail = candidate.start + candidate.length;
      while (tail < end && (chars[tail] === ' ' || chars[tail] === '\t')) tail++;
      if (!/[:：.．]$/u.test(candidate.text)
          && !(tail < end && (chars[tail] === ':' || chars[tail] === '：'))) continue;
      yield candidate;
    }
    start = end;
  }
}

function* pairedLeadingLabels(chars, breaks) {
  // The first two header cells can be distinct even when later columns merge.
  if (!chars || breaks.length < 3) return;
  const [second, tail] = breaks;
  if (!PAIRED_VALUES.test(chars.slice(tail).join(''))) return;
  const firstLabel = chars.slice(0, second).join('').match(COLUMN_LABEL)?.[1];
  const secondLabel = chars.slice(second, tail).join('').match(COLUMN_LABEL)?.[1];
  if (!firstLabel || !secondLabel) return;
  yield { text: firstLabel, start: 0, length: [...firstLabel].length };
  yield { text: secondLabel, start: second, length: [...secondLabel].length };
}

function* candidatesForBlock({ kind, text, textBreaks }) {
  let chars;
  if (Array.isArray(textBreaks) && textBreaks.length) {
    const scalars = [...text];
    if (Array.from(textBreaks).every((offset, i) => Number.isSafeInteger(offset)
        && offset > (i ? textBreaks[i - 1] : 0) && offset < scalars.length)) chars = scalars;
  }
  const prefix = chars && kind === 'cell' && !/[\r\n]/u.test(text) ? text.match(QUANTITY_PREFIX)?.[0] : undefined;
  const suffix = prefix && [...prefix].length === textBreaks[0]
    ? [...candidateSpans(text.slice(prefix.length), textBreaks[0])] : [];
  // A separated quantity and its label can otherwise produce two marks with
  // the same end. Prefer the label when the only difference is the prefix.
  const suffixEnds = new Set(suffix.filter(({ start }) => start === textBreaks[0])
    .map(({ start, length }) => start + length));
  const spans = new Set();
  const ordinary = [...candidateSpans(text)].filter(({ start, length }) => start !== 0 || !suffixEnds.has(length));
  for (const candidates of [
    ordinary, equalsFields(text), suffix, layoutCandidates(chars, textBreaks), pairedLeadingLabels(chars, textBreaks),
  ]) {
    for (const candidate of candidates) {
      const key = `${candidate.start}:${candidate.length}`;
      if (spans.has(key)) continue;
      spans.add(key);
      yield candidate;
    }
  }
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

export async function applyMarks(document, { recognizers }) {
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
    const labels = useLabels ? [...candidatesForBlock(node)] : [];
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

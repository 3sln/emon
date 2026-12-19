import { loadLabelKernel } from './label-bundle.js';
const TEXT_KINDS = new Set(['heading', 'paragraph', 'cell', 'term', 'definition']);
const IDENTIFIER = /^[A-Za-z0-9][A-Za-z0-9._:/-]*(?![\s\S])/;
const LABEL_LIMIT = 120;

const OCR_CONFUSIONS = [
  ['0', 'o'], ['1', 'i'], ['1', 'l'], ['5', 's'], ['8', 'b'],
  ['rn', 'm'], ['vv', 'w'], ['cl', 'd'], ['l', 'i'],
];

function copyMark(mark) {
  if (!mark || typeof mark !== 'object' || Array.isArray(mark)) {
    throw new TypeError('mark must be an object mapping tags to label arrays');
  }
  return Object.freeze(Object.fromEntries(Object.entries(mark).map(([tag, terms]) => {
    if (!IDENTIFIER.test(tag) || !Array.isArray(terms) || !terms.length || [...terms].some(
      (term) => typeof term !== 'string' || [...term].length > LABEL_LIMIT || !term.trim(),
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
    async initialize() {
      const { normalize } = await loadLabelKernel();
      const exact = new Map();
      const fuzzy = new Map();
      for (const [tag, terms] of Object.entries(mark)) {
        for (const term of terms) {
          const label = normalize(term);
          if (!label) throw new TypeError(`invalid mark definition for ${tag}`);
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
      const { tag, confidence, term, span = { start: 0, length: candidate.length } } = result ?? {};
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
      if (term !== undefined) {
        if (typeof term !== 'string') throw new TypeError('mark term must be a string');
        annotation.term = term;
      }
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
  const kernel = useLabels && !coreCandidates ? await loadLabelKernel() : null;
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
      : kernel.spans(node);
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

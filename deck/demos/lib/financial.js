// The financial-marks demo's logic, without any UI: mark a Model with the opt-in financial embedding, list the
// candidates the marks pass offered, score them, and pick values for the marked labels.
//
// The marking is the package's (annotate + createFinancialEmbeddingRecognizer, public API only). The value picking
// is NOT part of emon: it is a small integrator written for this demo, to show what a crawler does with marks. It
// looks for the value in the rest of the marked block, then in the nearest block to the right on the same line,
// then just below, and accepts only text shaped like the field (an amount, a date, a time).
import { annotate } from '../../../release/pkg/marks/index.js';
import { createFinancialEmbeddingRecognizer, loadEmbedding } from '../../../release/pkg/financial-marks/embedding-package.js';

/** Fetch and verify the projection the runtime staged (deck/runtime/financial-model). */
export async function fetchEmbedding(base) {
  const [manifest, weights] = await Promise.all([fetch(new URL('manifest.json', base)), fetch(new URL('weights.i8', base))]);
  if (!manifest.ok || !weights.ok) throw new Error(`could not load the financial embedding (${manifest.status}, ${weights.status})`);
  return loadEmbedding(await manifest.json(), await weights.arrayBuffer());
}

/** What each tag's value looks like. Tags not listed take any short text. */
export const SHAPES = {
  money: /^(?:[-−+]\s*)?(?:(?:[A-Z]{3}|[€£$¥￥])\s?)?[-−+]?\d{1,3}(?:[.,   ]\d{3})*(?:[.,]\d{2})?(?:\s?(?:€|[A-Z]{3}|円|元))?$/u,
  date: /^(?:\d{4}-\d{1,2}-\d{1,2}|\d{1,2}[./-]\d{1,2}[./-]\d{2,4}|\d{4}年\s?\d{1,2}月\s?\d{1,2}日|\d{1,2}\s+\p{L}+\s+\d{4}|\d{4}\/\d{1,2}\/\d{1,2})$/u,
  time: /^\d{1,2}[:：]\d{2}(?:[:：]\d{2})?$/u,
};
const hasMoneyMark = (s) => /[.,]\d{2}(?:\D*)$|[€£$¥￥円元]|[A-Z]{3}/u.test(s);

/** The demo's starting tags: English terms only, so the cross-lingual matches are the model's own. */
export const DEFAULT_TAGS = {
  total: {
    shape: 'money',
    include: [{ text: 'Total', minCosine: 0.8 }, { text: 'Grand Total', minCosine: 0.8 }, { text: 'Amount due', minCosine: 0.8 }],
    exclude: [{ text: 'Subtotal', minCosine: 0.75 }],
  },
  subtotal: { shape: 'money', include: [{ text: 'Subtotal', minCosine: 0.8 }] },
  tax: { shape: 'money', include: [{ text: 'VAT', minCosine: 0.8 }, { text: 'Sales tax', minCosine: 0.8 }] },
  balance: { shape: 'money', include: [{ text: 'Closing balance', minCosine: 0.85 }], exclude: [{ text: 'Opening balance', minCosine: 0.9 }] },
  date: { shape: 'date', include: [{ text: 'Date', minCosine: 0.65 }], exclude: [{ text: 'Due date', minCosine: 0.85 }] },
  time: { shape: 'time', include: [{ text: 'Time', minCosine: 0.75 }] },
};

export const TAG_COLORS = ['#d9480f', '#1971c2', '#2f9e44', '#9c36b5', '#e8590c', '#0c8599', '#c2255c', '#5c940d'];

const dot = (a, b) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) s += a[i] * b[i];
  return Math.max(-1, Math.min(1, s));
};

function walk(node, f, parent = null) {
  f(node, parent);
  for (const c of node.children || []) walk(c, f, node);
}

/** Index a Model's blocks by id, with their page boxes ([page, x0, y0, x1, y1], the union of `at`). */
export function indexBlocks(model) {
  const blocks = new Map();
  walk(model.body, (n, parent) => {
    const at = n.at || [];
    let box = null;
    for (const [p, x0, y0, x1, y1] of at) {
      if (!box) box = [p, x0, y0, x1, y1];
      else if (box[0] === p) box = [p, Math.min(box[1], x0), Math.min(box[2], y0), Math.max(box[3], x1), Math.max(box[4], y1)];
    }
    blocks.set(n.id, { id: n.id, kind: n.kind, text: n.text, box, parent: parent?.id ?? null });
  });
  return blocks;
}

/** Strip the demo-only `shape` from the tags and keep only valid, nonempty terms. */
export function recognizerConfig(tags) {
  const mark = {};
  for (const [tag, rule] of Object.entries(tags)) {
    const clean = (terms) => (terms || []).filter((t) => t && typeof t.text === 'string' && t.text.trim() && Number.isFinite(t.minCosine));
    const include = clean(rule.include);
    if (!include.length) continue;
    mark[tag] = { include, exclude: clean(rule.exclude) };
  }
  return mark;
}

/**
 * Mark a Model (parsed emon JSON) and explain the result.
 * -> { marked, candidates: [{ nodeId, kind, text, start, length, scores: {tag: {best, term, excludedBy}}, tags: [] }], marks: [...] }
 */
export async function markModel(model, embedding, tags) {
  const mark = recognizerConfig(tags);
  const seen = [];
  // A recognizer that emits nothing and keeps what it was offered: the marks pass has no public candidate list (an API gap).
  const recorder = { outputTags: ['candidate'], initialize: () => (candidate) => (seen.push(candidate), []) };
  const recognizers = { candidates: recorder };
  if (Object.keys(mark).length) recognizers.financial = createFinancialEmbeddingRecognizer(embedding, { mark });
  const marked = await annotate(model, { recognizers });

  // The recognizer returns no similarity (another API gap), so the demo recomputes the cosines with the same embedding.
  const termVectors = Object.fromEntries(
    Object.entries(mark).map(([tag, rule]) => [tag, {
      include: rule.include.map((t) => ({ ...t, v: embedding.embed(t.text) })),
      exclude: rule.exclude.map((t) => ({ ...t, v: embedding.embed(t.text) })),
    }]),
  );
  const marksByNode = new Map();
  walk(marked.body, (n) => {
    const own = (n.marks || []).filter((m) => m.source === 'financial');
    if (own.length) marksByNode.set(n.id, own);
  });
  const candidates = seen.map((c) => {
    const v = embedding.embed(c.text);
    const scores = {};
    for (const [tag, rule] of Object.entries(termVectors)) {
      let best = -1, term = null, excludedBy = null;
      if (v) {
        for (const t of rule.include) { const s = t.v ? dot(v, t.v) : -1; if (s > best) { best = s; term = t; } }
        for (const t of rule.exclude) if (t.v && dot(v, t.v) >= t.minCosine) excludedBy = t.text;
      }
      scores[tag] = { best, term: term?.text ?? null, cutoff: term?.minCosine ?? null, excludedBy };
    }
    const tagsHere = (marksByNode.get(c.nodeId) || []).filter((m) => m.start === c.start && m.length === c.length).map((m) => m.tag);
    return { ...c, scores, tags: tagsHere };
  });
  const marks = [];
  for (const [nodeId, list] of marksByNode) for (const m of list) marks.push({ nodeId, ...m });
  return { marked, candidates, marks };
}

const SEPARATOR = /^[\s:：#=.\-–—|]+/u;

function matchesShape(text, shape) {
  const t = text.trim();
  if (!t || t.length > 40) return false;
  if (!shape) return t.length <= 32;
  if (!SHAPES[shape].test(t)) return false;
  return shape !== 'money' || hasMoneyMark(t);
}

/** The demo integrator: find a value for one marked label. -> { text, nodeId, how } | null */
export function findValue(blocks, mark, shape, candidates = []) {
  const label = blocks.get(mark.nodeId);
  if (!label) return null;
  const chars = [...(label.text || '')];
  // The rest of the block, up to the next candidate label in it ("Datum: 09.05.2026 Uhrzeit: 17:26" holds two pairs).
  const end = mark.start + mark.length;
  const next = candidates.filter((c) => c.nodeId === mark.nodeId && c.start >= end).reduce((m, c) => Math.min(m, c.start), chars.length);
  const rest = chars.slice(end, next).join('').replace(/[\u0000-\u001f]/g, ' ').replace(SEPARATOR, '').trim();
  if (rest && matchesShape(rest, shape)) return { text: rest, nodeId: label.id, how: 'same block' };
  // A value followed or preceded by other words: try the first few words, then the last one ("VAT 20% 1.94").
  const words = rest.split(/\s+/).filter(Boolean);
  for (let k = Math.min(4, words.length - 1); k >= 1; k--) {
    const head = words.slice(0, k).join(' ');
    if (matchesShape(head, shape)) return { text: head, nodeId: label.id, how: 'same block' };
  }
  const tail = words[words.length - 1];
  if (tail && tail !== rest && matchesShape(tail, shape)) return { text: tail, nodeId: label.id, how: 'same block' };
  // OCR and some PDFs join a label and its value into one candidate ("日付 2026年05月20日"): look inside the span too.
  const inside = chars.slice(mark.start, end).join('').replace(/[\u0000-\u001f]/g, ' ').split(/\s+/).filter(Boolean);
  for (let k = inside.length - 1; k >= 1; k--) {
    const value = inside.slice(k).join(' ');
    if (matchesShape(value, shape)) return { text: value, nodeId: label.id, how: 'inside label' };
  }
  if (!label.box) return null;
  const [page, x0, y0, x1, y1] = label.box;
  const mid = (y0 + y1) / 2, h = Math.max(4, y1 - y0);
  let right = null, below = null;
  for (const b of blocks.values()) {
    if (!b.box || b.id === label.id || !b.text || b.box[0] !== page) continue;
    if (!matchesShape(b.text, shape)) continue;
    const [, bx0, by0, bx1, by1] = b.box;
    const bmid = (by0 + by1) / 2;
    if (Math.abs(bmid - mid) <= h * 0.6 && bx0 >= x1 - 2) {
      const d = bx0 - x1;
      if (!right || d < right.d) right = { b, d };
    } else if (by0 >= y1 - 2 && by0 - y1 < h * 2.5 && bx1 > x0 && bx0 < x1 + 40) {
      const d = by0 - y1;
      if (!below || d < below.d) below = { b, d };
    }
  }
  if (right) return { text: right.b.text.trim(), nodeId: right.b.id, how: 'right' };
  if (below) return { text: below.b.text.trim(), nodeId: below.b.id, how: 'below' };
  return null;
}

/**
 * Extract one value per tag: the best-scoring mark of that tag whose value can be found.
 * -> { [tag]: { label, value, score, term, nodeId, valueNodeId, how } }
 */
export function extractFields(model, result, tags) {
  const blocks = indexBlocks(model);
  const fields = {};
  for (const tag of Object.keys(recognizerConfig(tags))) {
    const options = result.candidates
      .filter((c) => c.tags.includes(tag))
      .map((c) => ({ c, value: findValue(blocks, c, tags[tag].shape, result.candidates) }))
      .filter((o) => o.value);
    // Highest similarity first; a later label wins a near tie (totals and closing balances come last).
    options.sort((a, b) => (Math.abs(b.c.scores[tag].best - a.c.scores[tag].best) > 0.02 ? b.c.scores[tag].best - a.c.scores[tag].best : b.c.nodeId - a.c.nodeId));
    const best = options[0];
    if (best) {
      fields[tag] = {
        label: best.c.text, value: best.value.text, score: best.c.scores[tag].best, term: best.c.scores[tag].term,
        nodeId: best.c.nodeId, start: best.c.start, length: best.c.length, valueNodeId: best.value.nodeId, how: best.value.how,
      };
    }
  }
  return fields;
}

const norm = (s) => String(s).replace(/[\s  ]/g, '').replace('−', '-');
/** Compare extracted fields with a sample's answer key. -> { [field]: 'hit' | 'wrong' | 'miss' } plus 'extra' for unexpected */
export function score(fields, expect = {}) {
  const out = {};
  for (const [k, v] of Object.entries(expect)) out[k] = !fields[k] ? 'miss' : norm(fields[k].value) === norm(v) ? 'hit' : 'wrong';
  return out;
}

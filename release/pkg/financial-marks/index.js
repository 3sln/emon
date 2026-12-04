import { loadModel, normalizeLabel } from './model.js';
import { receiptLabelSubspan } from './receipt-label.js';

const PACK_FORMAT = 'emon-financial-label-pack/1';
const HEADS = ['financial_roles', 'transaction_date', 'transaction_time'];
const IDENTIFIER = /^[A-Za-z0-9][A-Za-z0-9._:/-]*(?![\s\S])/;
const LABEL_LIMIT = 120;

function requireConfiguration(roleTags, mark) {
  if ((roleTags === undefined) === (mark === undefined)) {
    throw new TypeError('configure the financial recognizer with exactly one of roleTags or mark');
  }
}

function configEntries(value, name) {
  if (!value || typeof value !== 'object' || Array.isArray(value) || Object.getOwnPropertySymbols(value).length) {
    throw new TypeError(`${name} must be a nonempty object`);
  }
  const entries = Object.entries(value);
  if (!entries.length) throw new TypeError(`${name} must be a nonempty object`);
  return entries;
}

/** Load the model shipped with this add-on in Node or a browser. */
export async function loadBundledFinancialMarkPack({ roleTags, mark } = {}) {
  requireConfiguration(roleTags, mark);
  const manifestUrl = new URL('./model/manifest.json', import.meta.url);
  const weightsUrl = new URL('./model/weights.i8', import.meta.url);
  if (manifestUrl.protocol === 'file:' && globalThis.process?.versions?.node) {
    const { readFile } = await import('node:fs/promises');
    const [manifest, weights] = await Promise.all([readFile(manifestUrl, 'utf8'), readFile(weightsUrl)]);
    return loadFinancialMarkPack({ manifest: JSON.parse(manifest), weights, roleTags, mark });
  }
  const [manifest, weights] = await Promise.all([fetch(manifestUrl), fetch(weightsUrl)]);
  if (!manifest.ok || !weights.ok) {
    throw new Error(`Could not load the bundled financial mark model (${manifest.status}, ${weights.status})`);
  }
  return loadFinancialMarkPack({ manifest: await manifest.json(), weights: await weights.arrayBuffer(), roleTags, mark });
}

/** Load a complete versioned financial mark pack. All head checksums are verified. */
export async function loadFinancialMarkPack({ manifest, weights, roleTags, mark }) {
  const { format, model, heads } = manifest ?? {};
  if (format !== PACK_FORMAT || typeof model !== 'string' || !model
      || !heads || typeof heads !== 'object' || Array.isArray(heads)
      || !Object.hasOwn(heads, 'financial_roles')
      || Object.keys(heads).some((name) => !HEADS.includes(name))
      || !(weights instanceof Uint8Array || weights instanceof ArrayBuffer)) {
    throw new TypeError('invalid financial mark pack manifest');
  }
  const bytes = weights instanceof ArrayBuffer ? new Uint8Array(weights) : weights;
  const unpacked = {};
  let end = 0;
  for (const name of HEADS) {
    if (!Object.hasOwn(heads, name)) continue;
    const { offset, length, model: head } = heads[name] ?? {};
    if (offset !== end || !Number.isSafeInteger(length) || length < 1 || length > bytes.length - end) {
      throw new TypeError(`invalid financial mark pack head range: ${name}`);
    }
    end += length;
    unpacked[name] = { manifest: head, weights: bytes.subarray(offset, end) };
  }
  if (end !== bytes.length) throw new TypeError('unexpected trailing bytes in financial mark pack');
  const { financial_roles: payable, ...temporal } = unpacked;
  return createFinancialMarkRecognizer({ ...payable, temporal, roleTags, mark });
}

function bind(index, value, tag) {
  if (!index.has(value)) index.set(value, new Set());
  index.get(value).add(tag);
}

function configuredTags(roleTags, temporal) {
  const available = new Set(['payable_total', ...temporal.map(([role]) => role)]);
  const entries = configEntries(roleTags, 'roleTags');
  for (const [role, tag] of entries) {
    if (!available.has(role)) throw new TypeError(`financial recognizer has no supported head for ${role}`);
    if (typeof tag !== 'string' || !IDENTIFIER.test(tag)) throw new TypeError(`invalid output tag for ${role}`);
  }
  return new Map(entries);
}

function configuredAliases(mark) {
  const entries = configEntries(mark, 'mark');
  return entries.map(([tag, aliases]) => {
    if (!IDENTIFIER.test(tag) || !Array.isArray(aliases) || !aliases.length) {
      throw new TypeError(`invalid mark aliases for ${tag}`);
    }
    const terms = [...aliases];
    if (terms.some((text) => typeof text !== 'string' || [...text].length > LABEL_LIMIT || !normalizeLabel(text))) {
      throw new TypeError(`invalid mark aliases for ${tag}`);
    }
    return [tag, terms];
  });
}

function recognition(tag, label) {
  if (tag === undefined) return [];
  return label ? [{ tag, span: { start: label.start, length: label.length } }] : [{ tag }];
}

function payableThreshold(manifest) {
  const probability = manifest.payable_min_probability;
  const margin = manifest.payable_min_margin;
  if (!Number.isFinite(probability) || probability < 0 || probability > 1
      || !Number.isFinite(margin) || margin < 0 || margin > 1) {
    throw new TypeError('invalid payable acceptance thresholds');
  }
  return { probability, margin };
}

async function temporalAcceptance(role, { manifest, weights }) {
  const cutoff = manifest?.min_probability;
  if (!Number.isFinite(cutoff) || cutoff < 0 || cutoff > 1) {
    throw new TypeError(`invalid ${role} acceptance threshold`);
  }
  const model = await loadModel(manifest, weights);
  if (model.roles.length !== 1 || model.roles[0] !== role) {
    throw new TypeError(`financial mark model is missing the ${role} head`);
  }
  return (text) => (model.score(text)?.[0] ?? -1) >= cutoff;
}

/** Load a verified int8 financial label model as an Emon mark recognizer. */
export async function createFinancialMarkRecognizer({ manifest, weights, temporal = {}, roleTags, mark }) {
  requireConfiguration(roleTags, mark);
  const temporalEntries = Object.entries(temporal);
  const mapped = roleTags === undefined ? undefined : configuredTags(roleTags, temporalEntries);
  const aliases = mapped ? undefined : configuredAliases(mark);
  const threshold = payableThreshold(manifest);
  const [model, ...temporalHeads] = await Promise.all([
    loadModel(manifest, weights),
    ...temporalEntries.map(async ([role, head]) => {
      if (role !== 'transaction_date' && role !== 'transaction_time') {
        throw new TypeError(`unsupported temporal role: ${role}`);
      }
      return [role, await temporalAcceptance(role, head)];
    }),
  ]);
  const payable = model.roles.indexOf('payable_total');
  if (payable < 0 || model.roles.length < 2) {
    throw new TypeError('financial mark model needs a payable role and a competing role');
  }

  function acceptedPayable(text) {
    const scores = model.score(text);
    if (!scores) return false;
    const probability = scores[payable];
    const rival = Math.max(...scores.filter((_, role) => role !== payable));
    return probability > rival && probability >= threshold.probability && probability - rival >= threshold.margin;
  }

  const heads = [['payable_total', acceptedPayable], ...temporalHeads];

  function acceptedRole(text) {
    let role;
    for (const [name, accepts] of heads) {
      if (!accepts(text)) continue;
      if (role !== undefined) return undefined;
      role = name;
    }
    return role;
  }

  if (mapped) return {
    outputTags: Object.freeze([...new Set(mapped.values())]),
    initialize(document) {
      return (candidate) => {
        const label = receiptLabelSubspan(candidate, document);
        const wording = label?.text ?? candidate.text;
        return /\p{L}/u.test(wording) ? recognition(mapped.get(acceptedRole(wording)), label) : [];
      };
    },
  };

  const exact = new Map();
  const tagsByRole = new Map();
  for (const [tag, terms] of aliases) {
    for (const alias of terms) {
      bind(exact, normalizeLabel(alias), tag);
      const role = acceptedRole(alias);
      if (role !== undefined) bind(tagsByRole, role, tag);
    }
  }
  return {
    outputTags: Object.freeze(aliases.map(([tag]) => tag)),
    initialize(document) {
      return (candidate) => {
        const { text } = candidate;
        if (!/\p{L}/u.test(text)) return [];
        const direct = exact.get(normalizeLabel(text));
        if (direct !== undefined) return direct.size === 1 ? recognition(direct.values().next().value) : [];
        const label = receiptLabelSubspan(candidate, document);
        const wording = label?.text ?? text;
        const narrowed = label && exact.get(normalizeLabel(wording));
        const tags = narrowed ?? (tagsByRole.size ? tagsByRole.get(acceptedRole(wording)) : undefined);
        return tags?.size === 1 ? recognition(tags.values().next().value, label) : [];
      };
    },
  };
}

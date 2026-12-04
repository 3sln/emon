import { features } from './features.js';

const FORMAT = 'emon-label-embedding/1';
const MODEL_ID = /^[A-Za-z0-9][A-Za-z0-9._:/-]*(?![\s\S])/u;
const HASH = /^[0-9a-f]{64}(?![\s\S])/u;

/** Verify a financial embedding projection and retain a private copy of its weights. */
export async function loadEmbedding(manifest, input) {
  const { format, model, buckets, dimensions, weight_scale: scale, weight_scales: scales, bias, weights_sha256: sha256 } = manifest ?? {};
  if (format !== FORMAT || typeof model !== 'string' || !MODEL_ID.test(model)
      || !Number.isSafeInteger(buckets) || buckets < 1 || buckets > 65536 || (buckets & (buckets - 1)) !== 0
      || !Number.isSafeInteger(dimensions) || dimensions < 1 || dimensions > 256
      || typeof sha256 !== 'string' || !HASH.test(sha256)) {
    throw new TypeError('invalid financial embedding manifest');
  }
  const positive = value => Number.isFinite(value) && value > 0;
  const validScales = scales === undefined
    ? positive(scale)
    : scale === undefined && Array.isArray(scales) && scales.length === dimensions && [...scales].every(positive);
  if (!validScales) {
    throw new TypeError('invalid financial embedding manifest scales');
  }
  if (bias !== undefined && (!Array.isArray(bias) || bias.length !== dimensions || ![...bias].every(Number.isFinite))) {
    throw new TypeError('invalid financial embedding manifest bias');
  }
  if (!(input instanceof Uint8Array || input instanceof ArrayBuffer) || input.byteLength !== buckets * dimensions) {
    throw new TypeError('invalid financial embedding weight length');
  }
  // Scaling every coordinate by a shared constant leaves its unit vector unchanged.
  const projectionScales = scales ?? Array(dimensions).fill(scale);
  const intercept = bias ?? Array(dimensions).fill(0);
  const magnitude = Math.max(...projectionScales, ...intercept.map(Math.abs));
  const multipliers = projectionScales.map(value => value / magnitude);
  const offsets = intercept.map(value => value / magnitude);
  const bytes = input instanceof ArrayBuffer ? new Uint8Array(input.slice(0)) : Uint8Array.from(input);
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
  const hex = Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
  if (hex !== sha256) throw new Error('financial embedding weight checksum mismatch');
  const weights = new Int8Array(bytes.buffer);

  return Object.freeze({
    model,
    dimensions,
    /** Return a fresh unit vector, or undefined when there is no nonzero projection. */
    embed(text) {
      const vector = new Float64Array(dimensions);
      let inputSquared = 0;
      for (const [bucket, count] of features(text, buckets)) {
        inputSquared += count * count;
        const row = bucket * dimensions;
        for (let dimension = 0; dimension < dimensions; dimension += 1) {
          vector[dimension] += count * weights[row + dimension];
        }
      }
      if (!inputSquared) return undefined;
      const inputNorm = Math.sqrt(inputSquared);
      const projected = vector.map((value, index) => value / inputNorm * multipliers[index] + offsets[index]);
      const norm = Math.hypot(...projected);
      return norm ? projected.map(value => value / norm) : undefined;
    },
  });
}

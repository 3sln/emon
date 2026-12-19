import { labelParameters, Q30 } from './labels.js';
import { loadLabelKernel } from './label-bundle.js';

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
  const params = labelParameters(scales ?? Array(dimensions).fill(scale), bias ?? Array(dimensions).fill(0));
  const bytes = input instanceof ArrayBuffer ? new Uint8Array(input.slice(0)) : Uint8Array.from(input);
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
  const hex = Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
  if (hex !== sha256) throw new Error('financial embedding weight checksum mismatch');
  const kernel = await loadLabelKernel();
  const vectors = (text, ocrFold) => typeof text === 'string'
    ? kernel.vectors(text, buckets, bytes, params, ocrFold)
    : new Int32Array();
  return Object.freeze({
    model,
    dimensions,
    vectors,
    cosine: kernel.cosine,
    /** Return a fresh unit vector, or undefined when there is no nonzero projection. */
    embed(text) {
      const vector = vectors(text, false);
      return vector.length ? Float64Array.from(vector, value => value / Q30) : undefined;
    },
  });
}

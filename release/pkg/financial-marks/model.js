import { features } from './features.js';

export { features, normalizeLabel } from './features.js';

function probabilities(logits) {
  if (logits.length === 1) return [1 / (1 + Math.exp(-logits[0]))];
  const max = Math.max(...logits);
  const terms = logits.map((logit) => Math.exp(logit - max));
  const sum = terms.reduce((total, term) => total + term, 0);
  return terms.map((term) => term / sum);
}

export async function loadModel(manifest, input) {
  const { roles, buckets, bias, weight_scale: scale, sha256 } = manifest ?? {};
  if (!Array.isArray(roles) || !roles.length || roles.length > 64 || new Set(roles).size !== roles.length
      || [...roles].some((role) => typeof role !== 'string' || !role.length)
      || !Array.isArray(bias) || bias.length !== roles.length || [...bias].some((value) => !Number.isFinite(value))
      || !Number.isInteger(buckets) || buckets < 1 || buckets > 65536 || (buckets & (buckets - 1)) !== 0
      || !Number.isFinite(scale) || scale <= 0
      || typeof sha256 !== 'string' || !/^[0-9a-f]{64}$/u.test(sha256)) {
    throw new TypeError('invalid financial mark model manifest');
  }
  if (!(input instanceof Uint8Array || input instanceof ArrayBuffer)
      || input.byteLength !== buckets * roles.length) {
    throw new TypeError('invalid financial mark model weight length');
  }
  const names = [...roles];
  const intercept = [...bias];
  const bytes = input instanceof ArrayBuffer ? new Uint8Array(input.slice(0)) : Uint8Array.from(input);
  const digest = await globalThis.crypto.subtle.digest('SHA-256', bytes);
  const hex = Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
  if (hex !== sha256) throw new Error('financial mark model checksum mismatch');
  const weights = new Int8Array(bytes.buffer);

  return Object.freeze({
    roles: Object.freeze(names),
    score(text) {
      const counts = features(text, buckets);
      let sumSquares = 0;
      const sums = new Array(names.length).fill(0);
      for (const [bucket, count] of counts) {
        sumSquares += count * count;
        for (let role = 0; role < sums.length; role += 1) {
          sums[role] += count * weights[bucket * sums.length + role];
        }
      }
      if (sumSquares === 0) return null;
      const normalization = scale / Math.sqrt(sumSquares);
      return probabilities(sums.map((sum, i) => sum * normalization + intercept[i]));
    },
  });
}

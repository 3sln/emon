import { blake2s32 } from './blake2s.js';
import { CASE_FOLD } from './case-fold.js';

const WORD_SCALAR = /[\p{L}\p{N}\p{M}]/u;
const encoder = new TextEncoder();
const LABEL_LIMIT = 120;

function eastAsian(char) {
  const n = char.codePointAt(0);
  return (n >= 0x3040 && n <= 0x30ff) || (n >= 0x3400 && n <= 0x9fff) || (n >= 0x20000 && n <= 0x3134f);
}

function words(text) {
  const result = [];
  for (const original of text.normalize('NFKC')) {
    for (const char of CASE_FOLD[original] ?? original.toLowerCase()) {
      if (WORD_SCALAR.test(char)) {
        if (result.length >= 2 && result.at(-1) === ' ' && eastAsian(char) && eastAsian(result.at(-2))) {
          result.pop();
        }
        result.push(char);
      } else if (result.length && result.at(-1) !== ' ') {
        result.push(' ');
      }
    }
  }
  return result.length ? result.join('').trimEnd().split(' ') : [];
}

export function normalizeLabel(text) {
  return words(text).join(' ');
}

export function features(text, buckets) {
  if (typeof text !== 'string' || [...text].length > LABEL_LIMIT) return new Map();
  const tokens = words(text);
  const keys = new Set();
  for (let j = 0; j < tokens.length; j += 1) {
    const word = tokens[j];
    keys.add(`w:${word}`);
    if (j > 0) keys.add(`p:${tokens[j - 1]} ${word}`);
    const wrapped = ['^', ...word, '$'];
    for (let n = 2; n <= 4; n += 1) {
      for (let i = 0; i + n <= wrapped.length; i += 1) {
        keys.add('c:' + wrapped.slice(i, i + n).join(''));
      }
    }
  }
  const counts = new Map();
  for (const key of keys) {
    const hash = blake2s32(encoder.encode(key));
    const bucket = hash & (buckets - 1);
    const sign = hash >>> 31 ? 1 : -1;
    counts.set(bucket, (counts.get(bucket) ?? 0) + sign);
  }
  return counts;
}

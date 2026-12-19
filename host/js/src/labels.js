const encoder = new TextEncoder();
export const Q30 = 2 ** 30;

export function labelParameters(scales, bias) {
  const largest = Math.max(...scales);
  const q24 = 2 ** 24;
  const bound = (2 ** 31 - 1) / q24;
  const round = value => Math.sign(value) * Math.round(Math.abs(value));
  return Int32Array.from(scales.flatMap((scale, axis) => {
    const multiplier = scale / largest;
    const offset = bias[axis] / largest;
    if (multiplier < 2 ** -12) throw new RangeError(`weight_scales[${axis}] outside fixed-point profile`);
    if (Math.abs(offset) > bound) throw new RangeError(`bias[${axis}] outside fixed-point profile`);
    return [round(multiplier * q24), round(offset * q24)];
  }));
}

export function labelKernel(x) {
  function withMemory(inputs, capacity, call) {
    const held = [];
    function allocate(size) {
      if (!size) return 0;
      const ptr = x.emon_alloc(size) >>> 0;
      held.push([ptr, size]);
      return ptr;
    }
    try {
      const args = inputs.flatMap(input => {
        const ptr = allocate(input.byteLength);
        if (input.byteLength) {
          new Uint8Array(x.memory.buffer, ptr, input.byteLength)
            .set(new Uint8Array(input.buffer, input.byteOffset, input.byteLength));
        }
        return [ptr, input.length];
      });
      const out = allocate(capacity * 4);
      const size = call(args, out);
      if (capacity === 0) return size;
      if (size < 0 || size > capacity) throw new RangeError('invalid label kernel output length');
      return new Int32Array(x.memory.buffer, out, size).slice();
    } finally {
      for (const [ptr, size] of held.reverse()) x.emon_free(ptr, size);
    }
  }

  return {
    vectors(text, buckets, weights, params, ocrFold = false) {
      return withMemory([encoder.encode(text), weights, params], (params.length / 2) * (ocrFold ? 5 : 1),
        ([p, n, w, wn, q, qn], out) => x.emon_label_vectors(p, n, buckets, w, wn, q, qn, Number(ocrFold), out,
          (params.length / 2) * (ocrFold ? 5 : 1)));
    },
    cosine(vectors, term) {
      const score = withMemory([vectors, term], 0, args => x.emon_label_cosine(...args));
      return score === -(2 ** 31) ? undefined : score / Q30;
    },
    normalize(text) {
      const input = [encoder.encode(text)];
      const call = (args, out, capacity = 0) => x.emon_label_normalize(...args, out, capacity);
      const count = withMemory(input, 0, call);
      if (!count) return '';
      return Array.from(withMemory(input, count, (args, out) => call(args, out, count)), cp => String.fromCodePoint(cp)).join('');
    },
    features(text, buckets) {
      const input = [encoder.encode(text)];
      const call = (args, out, capacity = 0) => x.emon_label_features(...args, buckets, out, capacity);
      const count = withMemory(input, 0, call);
      if (count <= 0) return new Map();
      const pairs = withMemory(input, count, (args, out) => call(args, out, count));
      const result = new Map();
      for (let i = 0; i < pairs.length; i += 2) result.set(pairs[i], pairs[i + 1]);
      return result;
    },
    digest(bytes) {
      return withMemory([bytes], 0, args => x.emon_label_digest(...args)) >>> 0;
    },
    spans({ text, textBreaks, lines, at, kind }) {
      const chars = Array.from(text);
      const breaks = Array.isArray(textBreaks) && textBreaks.every(Number.isSafeInteger)
        ? Int32Array.from(textBreaks) : new Int32Array();
      function geometry(rows, offsets) {
        const width = offsets + 5;
        if (!Array.isArray(rows) || !rows.every(row => Array.isArray(row) && row.length === width
            && row.every((v, i) => Number.isFinite(v) && (i > offsets || Number.isSafeInteger(v))))) {
          return new Int32Array();
        }
        return Int32Array.from(rows.flatMap(row => row.map((v, i) => i <= offsets ? v : Math.round(v * 100))));
      }
      if (!chars.length) return [];
      const capacity = chars.length * 4;
      const spans = withMemory([encoder.encode(text), breaks, geometry(lines, 2), geometry(at, 0)], capacity,
        (args, out) => x.emon_saved_label_spans(...args, Number(kind === 'cell'), out, capacity));
      const candidates = [];
      for (let i = 0; i < spans.length; i += 2) {
        const [start, length] = [spans[i], spans[i + 1]];
        candidates.push({ text: chars.slice(start, start + length).join(''), start, length });
      }
      return candidates;
    },
  };
}

// Opt-in processing of normalized OCR. Reuse the existing instance and its heap.
export function interpretOcr(emon, reading, shards, { localeGuess = '' } = {}) {
  const w = emon.w;
  if (typeof w.x.emon_interpret_ocr !== 'function') {
    throw new Error('Load @3sln/emon/interpret.wasm to enable interpretation');
  }
  if (!Array.isArray(reading.words) || reading.words.length > 8192) throw new RangeError('OCR word limit');
  if (typeof localeGuess !== 'string' || localeGuess.length > 32) throw new TypeError('Invalid locale guess');
  const sealed = new Set((reading.runs ?? []).filter(r => r.pass === 'seal-strip').map(r => r.id));
  let size = 0;
  for (const word of reading.words) {
    if (typeof word.text !== 'string' || !word.text.length || word.text.length > 2048) throw new RangeError('Invalid OCR text');
    size += 10 + word.text.length;
    if (size > 262144) throw new RangeError('OCR input limit');
  }
  const cells = new Int32Array(size);
  let i = 0;
  for (const word of reading.words) {
    if (!Array.isArray(word.box) || word.box.length !== 4) throw new TypeError('Invalid word box');
    for (const v of [word.page, word.line, ...word.box, word.confidence, word.run]) {
      if (!Number.isInteger(v) || v < -1 || v > 10000000) throw new TypeError('Invalid OCR coordinate or metadata');
      cells[i++] = v;
    }
    cells[i++] = Number(sealed.has(word.run));
    const length = i++;
    for (const ch of word.text) cells[i++] = ch.codePointAt(0);
    cells[length] = i - length - 1;
  }
  const pack = compose(shards);
  try {
    const rc = w.withBytes(new Uint8Array(cells.buffer, 0, i * 4), ptr =>
      w.withText(pack, (p, n) => w.withText(localeGuess, (h, len) =>
        w.x.emon_interpret_ocr(ptr, i, p, n, h, len))));
    if (rc < 0) throw new Error(rc === -1 ? 'Invalid normalized OCR or dictionary' : w.outText());
    return JSON.parse(w.outText());
  } finally {
    w.outFree();
  }
}

function compose(shards) {
  // A single exported SHARD is itself iterable. Keep its records intact.
  if (typeof shards === 'string') shards = [shards];
  let pack = '';
  for (const shard of shards) {
    if (typeof shard !== 'string' || shard.length + pack.length > 4194304) throw new RangeError('Invalid dictionary shard');
    pack += shard.endsWith('\n') ? shard : shard + '\n';
  }
  return pack;
}

// Opt-in experiment for born-digital PDFs. No image OCR or external requests.
export function resolvePdf(emon, pdf, shards, { localeGuess = '' } = {}) {
  const w = emon.w;
  if (typeof w.x.emon_resolve_pdf !== 'function') throw new Error('Load @3sln/emon/interpret.wasm to enable interpretation');
  if (!(pdf instanceof Uint8Array) || pdf.length > 16777216) throw new RangeError('Expected PDF bytes up to 16 MiB');
  if (typeof localeGuess !== 'string' || localeGuess.length > 32) throw new TypeError('Invalid locale guess');
  const pack = compose(shards);
  try {
    const status = w.withBytes(pdf, (ptr, len) =>
      w.withText(pack, (p, n) => w.withText(localeGuess, (h, size) =>
        w.x.emon_resolve_pdf(ptr, len, p, n, h, size))));
    if (status < 0) throw new Error(w.outText());
    return JSON.parse(w.outText());
  } finally {
    w.outFree();
  }
}

// Continue directly from live observations, preserving PDF provenance and
// layout evidence without copying a normalized reading through JavaScript.
export async function resolveDocument(emon, input, shards, options = {}) {
  const w = emon.w;
  if (typeof w.x.emon_finish_resolution !== 'function') throw new Error('Load @3sln/emon/interpret.wasm to enable interpretation');
  const { localeGuess = '' } = options;
  if (typeof localeGuess !== 'string' || localeGuess.length > 32) throw new TypeError('Invalid locale guess');
  const pack = compose(shards);
  return emon._observe(input, options, session =>
    w.withText(pack, (p, n) => w.withText(localeGuess, (h, size) =>
      w.x.emon_finish_resolution(session, p, n, h, size))), 3);
}

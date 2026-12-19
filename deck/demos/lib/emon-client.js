// The page side of the deck's emon worker (../../worker/emon-worker.js): one shared Worker for every demo on the page.
// Ported from the old demo page (demo/app.js). Nothing is uploaded: the File is read by range inside the Worker.
//
//   import { convert, supported } from './lib/emon-client.js';
//   const { json, html, stats } = await convert(file, { ocr: 2, figures: false }, (stage) => ...);

/** Where `bb demo` (or `bb deck`) staged interpret.wasm, the SDK, pdfium, Tesseract and the model, relative to the deck's page. */
export const runtimeUrl = (path = '') => new URL(`runtime/${path}`, document.baseURI).href;

// emon's module uses WebAssembly's standardised exception handling (`try_table`): Chrome 137, Firefox 131, Safari 18.4.
const TRY_TABLE = new Uint8Array([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0, 1, 4, 1, 0x60, 0, 0, 3, 2, 1, 0, 0x0a, 0x0e, 1, 0x0c, 0, 0x02, 0x40, 0x1f, 0x40, 1, 2, 0, 1, 0x0b, 0x0b, 0x0b]);
export const supported = typeof WebAssembly === 'object' && typeof Worker === 'function' && WebAssembly.validate(TRY_TABLE);
export const unsupportedText = 'This browser cannot run emon: its WebAssembly module uses the standardised exception handling that Chrome 137, Firefox 131 and Safari 18.4 (and newer) have.';

export function stageText(m) {
  if (m.text === 'loading emon') return 'Loading emon';
  if (m.text === 'converting') return 'Converting';
  if (m.text === 'rendering') return 'Rendering pages with pdfium (first use: loading it)';
  if (m.text === 'recognising') return `Reading text with Tesseract (${m.count} ${m.count === 1 ? 'page or region' : 'pages and regions'})${m.onPage ? ' (on the page thread)' : ''}`;
  return 'Working';
}

let worker = null;
let ready = null;
let nested = true;
let nextId = 1;
const jobs = new Map();

// OCR on the page's thread, for a Worker that cannot start one (tesseract.js keeps its engine in a Worker of its own)
let pageOcr = null;
async function pageThreadOcr() {
  if (pageOcr) return pageOcr;
  const { tesseractAdapter } = await import(/* @vite-ignore */ runtimeUrl('sdk/tesseract.js'));
  pageOcr = tesseractAdapter({
    createWorker: async (...a) => (await import(/* @vite-ignore */ runtimeUrl('vendor/tesseract/tesseract.esm.min.js'))).default.createWorker(...a),
    languages: ['eng'],
    workerOptions: { workerPath: runtimeUrl('vendor/tesseract/worker.min.js'), corePath: runtimeUrl('vendor/tesseract/core'), langPath: runtimeUrl('vendor/tesseract/lang'), cacheMethod: 'none', gzip: true, workerBlobURL: false },
  });
  return pageOcr;
}

async function answerOcr(m) {
  const r = m.req;
  const req = { id: m.id, psm: r.psm, flags: r.flags, dpi: r.dpi, rect: r.rect, symbols: r.symbols, models: () => r.langs, wordLang: () => r.wordLang, blockType: (p) => r.types[p], bitmap: () => r.png };
  try {
    worker.postMessage({ type: 'ocr-result', id: m.id, result: await (await pageThreadOcr()).read(req) });
  } catch (e) {
    worker.postMessage({ type: 'ocr-error', id: m.id, message: String(e?.message || e) });
  }
}

/** Start the Worker (once per page). Resolves when emon's Worker is up. */
export function start() {
  if (ready) return ready;
  ready = new Promise((resolve, reject) => {
    worker = new Worker(new URL('worker/emon-worker.js', document.baseURI).href, { type: 'module' });
    worker.onerror = (e) => {
      const error = new Error(e.message || 'the emon worker failed to start');
      reject(error);
      for (const j of jobs.values()) j.reject(error);
      jobs.clear();
      ready = null;
    };
    worker.onmessage = (ev) => {
      const m = ev.data;
      if (m.type === 'ready') {
        nested = m.nested;
        resolve({ nested });
      } else if (m.type === 'stage') jobs.get(m.id)?.stage?.(stageText(m));
      else if (m.type === 'ocr') answerOcr(m);
      else if (m.type === 'done' || m.type === 'error') {
        const j = jobs.get(m.id);
        jobs.delete(m.id);
        if (!j) return;
        if (m.type === 'done') j.resolve(m);
        else j.reject(Object.assign(new Error(m.message), { code: m.code }));
      }
    };
  });
  return ready;
}

/** Convert a File or Blob (or an array of images, as one document). -> { html, json, stats } */
export async function convert(file, options = {}, stage) {
  if (!supported) throw Object.assign(new Error(unsupportedText), { code: 'unsupported-browser' });
  await start();
  const id = nextId++;
  return new Promise((resolve, reject) => {
    jobs.set(id, { resolve, reject, stage });
    worker.postMessage({ type: 'convert', id, file, options: { ocr: options.ocr ?? 2, figures: !!options.figures, interpret: !!options.interpret, localeGuess: options.localeGuess } });
  });
}

/** Fetch a file under the deck as a File with the right type. */
export async function fetchFile(url, name = url.split('/').pop()) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`could not fetch ${name} (${response.status})`);
  const blob = await response.blob();
  const type = /\.pdf$/i.test(name) ? 'application/pdf' : /\.png$/i.test(name) ? 'image/png' : /\.tiff?$/i.test(name) ? 'image/tiff' : 'image/jpeg';
  return new File([blob], name, { type });
}

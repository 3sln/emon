// THE DECK'S EMON WORKER: the demo site's worker (demo/worker.js, DEVLOG P11.4c) moved under the deck. emon, pdfium and
// Tesseract run here, off the page's thread; it loads the runtime `bb demo` (or `bb deck`) stages in ../runtime/ by relative path
// (an import map does not reach a Worker). The page side is ../demos/lib/emon-client.js.
//
// THE THREE PORTS. emon's engine owns the loop and asks for what it cannot do: bytes of the document (read by range from the File), the rasters of a page
// (`ports.render`: pdfium's WebAssembly build, `../runtime/vendor/pdfium/`, loaded when the first one is asked) and the reading of a scan (`ports.ocr`: tesseract.js,
// `../runtime/vendor/tesseract/`, loaded when the first one is asked). A born-digital document with healthy text loads neither.
//
// NESTED WORKERS. tesseract.js runs its engine in a Worker of its own, and a Worker starting a Worker is not everywhere (Safari had none before 15.5). When
// this one cannot, the page does the OCR: this file asks it with the request's PNG and the few numbers kin's policy computed from the module (the models, the
// language of the words, the block types), and it answers with the recogniser's result (`app.js`, the same `tesseractAdapter`).
import { Emon, EmonError } from '../runtime/sdk/index.js';
import { pdfiumRenderer } from '../runtime/sdk/pdfium.js';
import { tesseractAdapter } from '../runtime/sdk/tesseract.js';

const url = (p) => new URL(p, import.meta.url).href;
const nested = typeof Worker === 'function' && !new URL(self.location.href).searchParams.has('ocr-main');

let emonP = null;
let dictionary;
async function loadDictionary() {
  if (dictionary) return dictionary;
  const response = await fetch(url('../runtime/everything.lex'));
  if (!response.ok) throw new Error('Could not load the dictionary');
  dictionary = await response.text();
  return dictionary;
}
const loadEmon = () => (emonP ||= Emon.load(fetch(url('../runtime/interpret.wasm'))));

// pdfium: the factory `bb pdfium-fetch --platform wasm` made, and the .wasm; both fetched by the first render
const renderer = pdfiumRenderer({ module: () => import('../runtime/vendor/pdfium/pdfium.mjs'), wasm: url('../runtime/vendor/pdfium/pdfium.wasm') });

// tesseract.js, loaded by the first OCR request
const createWorker = async (...a) => (await import('../runtime/vendor/tesseract/tesseract.esm.min.js')).default.createWorker(...a);
const local = tesseractAdapter({
  createWorker,
  languages: ['eng'],
  workerOptions: { workerPath: url('../runtime/vendor/tesseract/worker.min.js'), corePath: url('../runtime/vendor/tesseract/core'), langPath: url('../runtime/vendor/tesseract/lang'), cacheMethod: 'none', gzip: true, workerBlobURL: false },
});

// OCR on the page's thread: the request crosses as plain data
const asked = new Map();
let nextAsk = 1;
const remote = async (req) => {
  const id = nextAsk++;
  const langs = req.models(['eng']);
  const png = req.bitmap();
  const msg = {
    psm: req.psm,
    flags: req.flags,
    dpi: req.dpi,
    rect: req.rect,
    symbols: req.symbols,
    langs,
    wordLang: langs.length ? req.wordLang('eng') : '',
    // kin's table from Tesseract's block types (PolyBlockType 0..15) to a line's type
    types: Array.from({ length: 16 }, (_, i) => req.blockType(i)),
    png,
  };
  return new Promise((resolve, reject) => {
    asked.set(id, { resolve, reject });
    postMessage({ type: 'ocr', id, req: msg }, [png.buffer]);
  });
};

let job = null; // the conversion in progress: its id, for the stages

const stage = (text, extra = {}) => job && postMessage({ type: 'stage', id: job, text, ...extra });

// the ports, watched so the page can say what is going on
let opened = false;
const watchedRenderer = {
  layers: renderer.layers,
  producer: renderer.producer,
  async open(doc, limits) {
    if (!opened) stage('rendering');
    opened = true;
    return renderer.open(doc, limits);
  },
  terminate: () => renderer.terminate(),
};
async function convert({ id, file, options }) {
  job = id;
  opened = false;
  let recognising = 0;
  let ocrRead = false;
  let ocrFailure;
  const ocr = async (req) => {
    recognising += 1;
    stage('recognising', { count: recognising, onPage: !nested });
    try {
      const result = await (nested ? local.read : remote)(req);
      ocrRead ||= result != null;
      return result;
    } catch (error) {
      ocrFailure ??= String(error?.message || error);
      throw error;
    }
  };
  const t0 = performance.now();
  try {
    stage('loading emon');
    const emon = await loadEmon();
    stage('converting');
    if (options.interpret) {
      const { resolveDocument } = await import('../runtime/sdk/interpret.js');
      const result = await resolveDocument(emon, file, [await loadDictionary()], {
        ocr: options.ocr, localeGuess: options.localeGuess, ports: { render: watchedRenderer, ocr },
      });
      postMessage({ type: 'done', id, result, ms: Math.round(performance.now() - t0), ocrFailure });
      return;
    }
    const model = await emon.convert(file, {
      ocr: options.ocr,
      assets: options.figures ? 'figures' : undefined,
      ports: { render: watchedRenderer, ocr },
    });
    try {
      const json = model.json({ pretty: true });
      // A reader can successfully find no words. Fail only when OCR failed to
      // read and the rest of conversion produced no content to show.
      if (ocrFailure !== undefined && !ocrRead) {
        const { body, furniture } = JSON.parse(json);
        if (!body.children?.some((node) => node.kind !== 'break') && furniture.length === 0) {
          throw new EmonError('ocr-unavailable', ocrFailure);
        }
      }
      const html = model.html({ assets: 'inline' });
      const stats = { ...model.stats, assets: model.assets.length, ms: Math.round(performance.now() - t0), pdfiumLoaded: opened, ocrRequests: recognising, ocrOnPageThread: recognising > 0 && !nested };
      postMessage({ type: 'done', id, html, json, stats });
    } finally {
      model.dispose();
    }
  } catch (e) {
    const unsupported = typeof WebAssembly !== 'undefined' && e instanceof WebAssembly.CompileError;
    postMessage({ type: 'error', id, code: unsupported ? 'unsupported-browser' : (e && e.code) || 'error', message: String((e && e.message) || e) });
  } finally {
    job = null;
  }
}

let queue = Promise.resolve();
self.onmessage = (ev) => {
  const m = ev.data;
  if (m.type === 'convert') queue = queue.then(() => convert(m));
  else if (m.type === 'ocr-result' || m.type === 'ocr-error') {
    const a = asked.get(m.id);
    asked.delete(m.id);
    if (a) m.type === 'ocr-result' ? a.resolve(m.result) : a.reject(new Error(m.message));
  }
};

postMessage({ type: 'ready', nested });

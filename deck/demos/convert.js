// The browser converter: the old demo page (demo/app.js) as a deck demo. Drop a PDF or an image, or pick a sample;
// emon converts it in a Worker in this page and shows the document beside its HTML, its JSON Model and the details.
import { h, store, mount } from './lib/dom.js';
import { convert, fetchFile, runtimeUrl, supported, unsupportedText } from './lib/emon-client.js';
import { pdfPages, PDF_CSS } from './lib/pdf-pages.js';

const SAMPLES = [
  { file: 'invoice.pdf', label: 'Invoice', note: 'born-digital: its own text, no pdfium and no OCR' },
  { file: 'bank-statement.pdf', label: 'Bank statement', note: 'three pages, tables' },
  { file: 'columns-two.pdf', label: 'Two columns', note: 'reading order down each column' },
  { file: 'table-multipage.pdf', label: 'Table over four pages', note: 'a table that continues, header and all' },
  { file: 'figures-charts.pdf', label: 'Charts and figures', note: 'figures become images: pdfium renders them', figures: true },
  { file: 'scan-plain.pdf', label: 'Scanned page', note: 'a picture of text: Tesseract reads it' },
  { file: 'receipts-long-1.jpg', more: ['receipts-long-2.jpg', 'receipts-long-3.jpg'], name: 'receipts-long', label: 'One receipt, 3 photos', note: 'one long receipt photographed in three overlapping shots' },
  { file: 'receipts-batch-1.jpg', more: ['receipts-batch-2.jpg', 'receipts-batch-3.jpg'], name: 'receipts-batch', label: 'Three receipts', note: 'an expense batch: three receipts, one photo each' },
];

// emon's HTML is unstyled; the viewer frame gets a few lines of styling.
const VIEWER_CSS = 'html{font:15px/1.5 system-ui,sans-serif;color:#222;background:#fff}body{margin:1em 1.5em;max-width:60em}h1,h2,h3,h4{line-height:1.25}table{border-collapse:collapse;margin:1em 0}th,td{border:1px solid #bbb;padding:.2em .5em;vertical-align:top}th{background:#f0f0f0}figure{margin:1em 0}img{max-width:100%;height:auto}';
const styled = (html) => {
  const i = html.indexOf('<head>');
  const style = `<style>${VIEWER_CSS}</style>`;
  return i >= 0 ? html.slice(0, i + 6) + style + html.slice(i + 6) : style + html;
};
const size = (n) => (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MiB` : n >= 1024 ? `${(n / 1024).toFixed(1)} KiB` : `${n} bytes`);

export default (driver) => {
  // Panels are registered last-first with explicit orders: deck makes the last one registered active, and the first
  // panel here is the one to open on.
  const queue = [];
  const panel = (name, render, options = {}) => queue.push([name, render, options]);
  const s = store({ status: supported ? 'Pick a file or a sample. emon loads while you choose.' : unsupportedText, error: !supported, busy: false, input: null, name: '', result: null, ocr: 2, figures: false });
  const urls = new Set();
  driver.signal.addEventListener('abort', () => { for (const u of urls) URL.revokeObjectURL(u); });
  const blobUrl = (data, type) => { const u = URL.createObjectURL(new Blob([data], { type })); urls.add(u); return u; };

  async function run(input, name) {
    if (s.get().busy) return;
    s.set({ busy: true, error: false, status: `Reading ${name}`, result: null });
    try {
      const r = await convert(input, { ocr: s.get().ocr, figures: s.get().figures }, (t) => s.set({ status: `${name}: ${t}` }));
      s.set({ busy: false, input, name, result: r, status: `${name}: done in ${(r.stats.ms / 1000).toFixed(1)} s. Everything ran in this page; nothing was uploaded.` });
    } catch (e) {
      s.set({ busy: false, error: true, status: e.code === 'unsupported-browser' ? unsupportedText : `${name}: ${e.code ? `${e.code}: ` : ''}${e.message}` });
    }
  }
  async function sample(x) {
    s.set({ figures: !!x.figures });
    const files = await Promise.all([x.file, ...(x.more || [])].map((f) => fetchFile(runtimeUrl(`samples/${f}`), f)));
    return run(x.more ? files : files[0], x.name || x.file);
  }

  panel('Convert', (root, signal) => {
    const file = h('input', { type: 'file', hidden: true, accept: 'application/pdf,image/png,image/jpeg,image/tiff,.pdf,.png,.jpg,.jpeg,.tif,.tiff', onchange: () => file.files[0] && run(file.files[0], file.files[0].name) });
    const drop = h('div', { class: 'drop', role: 'button', tabindex: 0, onclick: () => file.click(), onkeydown: (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); file.click(); } },
      ondragover: (e) => { e.preventDefault(); drop.classList.add('over'); }, ondragenter: (e) => { e.preventDefault(); drop.classList.add('over'); },
      ondragleave: () => drop.classList.remove('over'),
      ondrop: (e) => { e.preventDefault(); drop.classList.remove('over'); const f = e.dataTransfer.files[0]; if (f) run(f, f.name); } },
      h('strong', {}, 'Drop a PDF or an image here'), ' or choose a file', h('div', { class: 'small muted' }, 'PDF, PNG, JPEG or TIFF'));
    const ocr = h('select', { onchange: () => s.set({ ocr: Number(ocr.value) }) },
      h('option', { value: '0' }, '0 — Skip OCR'),
      h('option', { value: '1' }, '1 — Scans and dominant images'),
      h('option', { value: '2' }, '2 — Include substantial images and weak text'),
      h('option', { value: '3' }, '3 — Include small images and potential outlined text'),
      h('option', { value: '4' }, '4 — Check every page, including pages containing digital text'));
    const figures = h('input', { type: 'checkbox', onchange: () => s.set({ figures: figures.checked }) });
    const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
    const buttons = SAMPLES.map((x) => h('button', { title: x.note, onclick: () => sample(x).catch((e) => s.set({ error: true, status: e.message })) }, x.label));
    const source = h('div', { class: 'source' });
    mount(root, CSS + PDF_CSS, h('div', { class: 'wrap' }, drop, file,
      h('div', { class: 'row' }, h('span', {}, 'Or try a sample:'), buttons),
      h('details', {}, h('summary', {}, 'Options'),
        h('label', { class: 'row' }, 'Text recognition (OCR) ', ocr),
        h('label', { class: 'row' }, figures, ' Figures as images (pdfium draws each chart, logo and diagram)')),
      status, h('progress', { hidden: true }), source));
    const progress = root.querySelector('progress');
    let shown = null;
    let drawing = null;
    signal.addEventListener('abort', () => drawing?.abort());
    s.use(signal, (st) => {
      status.textContent = st.status;
      status.className = st.error ? 'status error' : 'status';
      progress.hidden = !st.busy;
      ocr.value = st.ocr;
      figures.checked = st.figures;
      for (const b of buttons) b.disabled = st.busy || !supported;
      if (shown === st.input) return;
      shown = st.input;
      drawing?.abort();
      drawing = new AbortController();
      source.replaceChildren(...(st.input ? (Array.isArray(st.input) ? st.input : [st.input]) : []).map((f) =>
        f.type === 'application/pdf' ? pdfPages(f, { title: `The document: ${st.name}`, href: blobUrl(f, 'application/pdf'), signal: drawing.signal }) : h('img', { alt: `The document: ${st.name}`, src: blobUrl(f, f.type || 'image/png') })));
    });
  });

  panel('HTML', (root, signal) => {
    const frame = h('iframe', { sandbox: '', title: 'emon’s HTML for the document' });
    const dl = h('a', { download: 'document.html' }, 'Download HTML');
    mount(root, CSS, h('div', { class: 'wrap' }, h('div', { class: 'row small' }, dl, h('span', { class: 'muted' }, 'Sandboxed, without scripts; figures are inline images.')), frame));
    s.use(signal, (st) => {
      frame.srcdoc = st.result ? styled(st.result.html) : '<p style="font:14px system-ui;color:#888">Convert a document first.</p>';
      if (st.result) { dl.href = blobUrl(st.result.html, 'text/html'); dl.download = `${st.name.replace(/\.[^.]+$/, '')}.html`; }
    });
  }, { pane: 'right' });

  panel('JSON', (root, signal) => {
    const pre = h('pre');
    const dl = h('a', { download: 'document.json' }, 'Download JSON');
    mount(root, CSS, h('div', { class: 'wrap' }, h('div', { class: 'row small' }, dl, h('span', { class: 'muted' }, 'emon’s Model: the same on every platform emon runs on.')), pre));
    s.use(signal, (st) => {
      pre.textContent = st.result ? st.result.json : '';
      if (st.result) { dl.href = blobUrl(st.result.json, 'application/json'); dl.download = `${st.name.replace(/\.[^.]+$/, '')}.json`; }
    });
  }, { pane: 'right' });

  panel('Details', (root, signal) => {
    const dl = h('dl');
    mount(root, CSS, h('div', { class: 'wrap' }, dl));
    s.use(signal, (st) => {
      const r = st.result;
      if (!r) return dl.replaceChildren(h('p', { class: 'muted' }, 'Convert a document first.'));
      const st2 = r.stats;
      const bytes = (Array.isArray(st.input) ? st.input : [st.input]).reduce((n, f) => n + f.size, 0);
      const rows = [
        ['document', `${st.name} (${size(bytes)})`],
        ['time', `${(st2.ms / 1000).toFixed(2)} s, in your browser`],
        ['read from the file', `${size(st2.bytesRead)} in ${st2.reads} reads`],
        ['conversion attempts', `${st2.attempts} (a unit that missed bytes is run again), ${st2.fetchRounds} fetch rounds`],
        ['pdfium', st2.pdfiumLoaded ? 'used: pages rendered for figures or for reading' : 'not loaded: nothing here needed a render'],
        ['Tesseract', st2.ocrRequests ? `${st2.ocrRequests} recognitions${st2.ocrOnPageThread ? ' (on the page thread)' : ''}` : 'not loaded: nothing here needed OCR'],
        ['figure images', String(st2.assets)],
        ['notes', st2.notes?.length ? st2.notes.join('; ') : 'none'],
      ];
      dl.replaceChildren(...rows.flatMap(([k, v]) => [h('dt', {}, k), h('dd', {}, v)]));
    });
  }, { pane: 'right' });
  queue.forEach(([, , options], i) => { options.order = 3 + i; });
  for (const [name, render, options] of queue.reverse()) driver.panel(name, render, options);
};

const CSS = `
.drop { border: 2px dashed #8887; border-radius: 10px; padding: 18px; text-align: center; cursor: pointer; }
.drop.over, .drop:focus { border-color: #1971c2; outline: none; background: #1971c214; }
details { margin: 8px 0; }
.source iframe, iframe { width: 100%; height: 540px; border: 1px solid #8884; border-radius: 6px; background: #fff; }
.source img { max-width: 100%; display: block; margin: 6px 0; }
progress { width: 100%; }
dt { font-weight: 600; margin-top: 6px; }
dd { margin: 0 0 0 12px; }
`;

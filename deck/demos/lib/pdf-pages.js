// A PDF's pages drawn on canvases with pdfium's WebAssembly build (the runtime's), not the browser's PDF viewer. A browser that does not
// embed PDFs (Chrome set to download them, Chrome on Android, a locked-down profile) shows an inert box with an "Open" button for an
// <iframe> of a PDF; the pixels pdfium makes show everywhere the demo runs at all.
import { h } from './dom.js';
import { runtimeUrl } from './emon-client.js';

let renderer = null;
const pdfium = async () => {
  if (!renderer) {
    const { pdfiumRenderer } = await import(/* @vite-ignore */ runtimeUrl('sdk/pdfium.js'));
    renderer = pdfiumRenderer({
      module: () => import(/* @vite-ignore */ runtimeUrl('vendor/pdfium/pdfium.mjs')),
      wasm: runtimeUrl('vendor/pdfium/pdfium.wasm'),
    });
  }
  return renderer;
};

// One document at a time: pdfium is single-threaded and the renderer's calls must not overlap.
let queue = Promise.resolve();

/**
 * A view of a PDF's pages: an element that fills in, page by page, as pdfium draws them.
 * @param {Blob|ArrayBuffer|Uint8Array|string} pdf the document, or its URL
 * @param {{ title?: string, href?: string, signal?: AbortSignal, maxPages?: number, dpi?: number }} [o]
 */
export function pdfPages(pdf, { title = 'The document', href, signal, maxPages = 40, dpi = 110 } = {}) {
  const status = h('p', { class: 'small muted' }, 'Drawing the pages with pdfium…');
  const pages = h('div', { class: 'pdf-pages', role: 'group', 'aria-label': title });
  const open = href ? h('a', { href, target: '_blank', rel: 'noopener' }, 'Open the PDF') : null;
  const view = h('div', { class: 'pdf-view' }, h('div', { class: 'row small' }, status, open), pages);
  queue = queue.then(() => draw(pdf, { title, signal, maxPages, dpi, pages, status })).catch((e) => {
    status.textContent = `The pages could not be drawn (${e && e.message ? e.message : e}).`;
    status.className = 'small error';
  });
  return view;
}

async function draw(pdf, { title, signal, maxPages, dpi, pages, status }) {
  if (signal?.aborted) return;
  const bytes = await toBytes(pdf);
  if (signal?.aborted) return;
  const doc = await (await pdfium()).open({ size: bytes.length, bytes, read: async () => bytes }, { pixels: 64 * 2 ** 20 });
  try {
    let n = 0;
    for (; n < maxPages; n++) {
      if (signal?.aborted) return;
      const r = await doc.render({ page: n, dpi, layer: 0 });
      if (!r || r.status) {
        if (n === 0) throw new Error(r && r.reason ? r.reason : 'no page');
        break;
      }
      pages.append(canvas(r, `${title}, page ${n + 1}`));
      // give the page a frame to show before the next render
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
    const more = n === maxPages && !(await doc.render({ page: n, dpi: 1, layer: 0 })).status;
    status.textContent = more ? `The first ${n} pages (download the PDF for the rest).` : `${n} page${n === 1 ? '' : 's'}, drawn by pdfium.`;
  } finally {
    doc.close();
  }
}

function canvas({ width, height, rgb }, label) {
  const c = h('canvas', { width, height, role: 'img', 'aria-label': label });
  const img = new ImageData(width, height);
  const out = img.data;
  for (let i = 0, j = 0; i < rgb.length; i += 3, j += 4) {
    out[j] = rgb[i];
    out[j + 1] = rgb[i + 1];
    out[j + 2] = rgb[i + 2];
    out[j + 3] = 255;
  }
  c.getContext('2d').putImageData(img, 0, 0);
  return c;
}

async function toBytes(pdf) {
  if (pdf instanceof Uint8Array) return pdf;
  if (pdf instanceof ArrayBuffer) return new Uint8Array(pdf);
  if (typeof Blob !== 'undefined' && pdf instanceof Blob) return new Uint8Array(await pdf.arrayBuffer());
  const r = await fetch(pdf);
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return new Uint8Array(await r.arrayBuffer());
}

export const PDF_CSS = `
.pdf-view { display: flex; flex-direction: column; gap: 6px; }
.pdf-pages { display: flex; flex-direction: column; gap: 10px; max-height: 600px; overflow: auto; padding: 8px; border: 1px solid #8884; border-radius: 6px; background: #8881; }
.pdf-pages canvas { display: block; width: 100%; height: auto; background: #fff; box-shadow: 0 1px 3px #0003; }
`;

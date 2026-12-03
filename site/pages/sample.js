import fs from 'node:fs';
import { tr } from './i18n.js';
import { html, rich } from './html.js';

const t = tr.scope('samples');
const demo = tr.scope('demo');
const dataText = (fn, id) => fn(id);

function outputDownloads(stem) {
 return html`<a href="/samples/${stem}.html" download>${demo('Download HTML')}</a>
  <a href="/samples/${stem}.json" download>${demo('Download JSON')}</a>`;
}

function output(stem, assets = false, previewStyles) {
 const source = fs.readFileSync(`samples/${stem}.html`, 'utf8');
 const styledSource = previewStyles ? source.replace('</head>',
  () => `${html`<link rel="stylesheet" href="${previewStyles}">`}</head>`) : '';
 const model = t('JSON Model');
 return html`
  <iframe sandbox src="/samples/${stem}${assets ? '.assets' : ''}.html"${styledSource ? html` srcdoc="${styledSource}"` : ''}
    title="${t('emon output')}" loading="lazy"></iframe>
  <details><summary>${t('HTML source')}</summary>
    <pre tabindex="0" aria-label="HTML"><code>${source}</code></pre>
  </details>
  <details><summary>${model}</summary>
    <iframe sandbox src="/samples/${stem}.json" title="${model}" loading="lazy"></iframe>
  </details>`;
}

function ocrOutputs(sample, previewStyles) {
 const variants = [
  { id: 'output-tesseract', stem: sample.id, label: demo('Tesseract'), assets: sample.assets },
  { id: 'output-ppocr', stem: `${sample.id}.ppocr`, label: t('PP-OCR alone') },
 ];
 return html`<div class="sample-outputs" data-tabs>
  <div class="tab-list" aria-label="${demo('Text recognition (OCR)')}">
    ${variants.map(({ id, label }) => html`<a href="#${id}" data-tab>${label}</a>`)}
  </div>
  ${variants.map(({ id, stem, label, assets }) => html`<div id="${id}" class="sample-output-panel" data-panel>
    <h3>${label}</h3>
    <div class="button-row">${outputDownloads(stem)}</div>
    ${output(stem, assets, previewStyles)}
  </div>`)}
 </div>`;
}

export default function sample(site) {
 const s = site.sample;
 const renders = site.renders?.[s.id]?.pages ?? [];
 return html`
  <div class="page-intro">
    <a href="${site.href('/samples/')}" class="text-link">← ${t('All samples')}</a>
    <h1>${dataText(t, s.title)}</h1><p class="lede">${dataText(t, s.note)}</p>
    <p>${t('Look at:')} ${rich(dataText(t, s['look-at'] || s.note))}</p>
    <div class="button-row">
      ${(s.srcs || [s.src]).map((f, i) => html`<a class="button secondary" href="/samples/${f}" download>${t('Download source')}${s.srcs ? ` ${i + 1}` : ''}</a>`)}
      ${s.ppocr ? '' : html`<a href="/samples/${s.id}.html" download>HTML ↓</a><a href="/samples/${s.id}.json" download>JSON ↓</a>`}
      ${s.assets ? html`<a href="/samples/${s.id}.assets.html">${t('HTML with figures')}</a>` : ''}
    </div>
  </div>
  <div class="compare-layout">
    <section>
      <h2>${t('Source document')}</h2>
      <div class="document-pages">${renders.length
        ? renders.map((p, i) => html`<img src="${p.src}" width="${p.width}" height="${p.height}" alt="${t('Source page {number}', { number: i + 1 })}" loading="lazy">`)
        : html`<p class="preview-placeholder">${t('Preview unavailable. Download the source to view the document.')}</p>`}
      </div>
    </section>
    <section class="output-pane">
      <h2>${t('Semantic HTML')}</h2>
      ${s.ppocr ? ocrOutputs(s, site.assets?.['sample-output'] ?? '/assets/sample-output.css') : output(s.id, s.assets)}
    </section>
  </div>`;
}

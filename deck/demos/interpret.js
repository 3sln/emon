import { h, store, mount } from './lib/dom.js';
import { convert, fetchFile, supported, unsupportedText } from './lib/emon-client.js';
import { facets, compare } from './lib/facets.js';

const sampleUrl = file => new URL(`samples/financial/${file}`, document.baseURI).href;
const table = (head, rows) => h('table', {},
  h('thead', {}, h('tr', {}, head.map(x => h('th', {}, x)))),
  h('tbody', {}, rows.map(row => h('tr', {}, row.map(x => h('td', {}, x))))));
const details = (title, data) => h('details', {}, h('summary', {}, title),
  h('pre', {}, JSON.stringify(data, null, 2)));
const checks = rows => table(['Field', 'Expected', 'Read'], rows.map(r => [
  r.key, r.expected, h('span', { class: r.hit ? 'ok' : 'error' }, r.value ?? 'Missing'),
]));

export default (driver) => {
  const s = store({ catalog: [], status: 'Loading samples…', busy: true, reports: [] });
  async function read(doc, file, localeGuess) {
    const input = file || await fetchFile(sampleUrl(doc.file), doc.file);
    return convert(input, { interpret: true, localeGuess }, stage => s.set({ status: doc.title + ' · ' + stage }));
  }
  async function run(doc, file, guess) {
    s.set({ busy: true, error: null, current: doc, result: null });
    try {
      const { result, ms, ocrFailure } = await read(doc, file, guess);
      s.set({ result, entries: facets(result), status: `Interpreted in ${ms} ms`, error: ocrFailure });
    } catch (e) {
      s.set({ error: e.message, status: 'Interpretation failed' });
    } finally { s.set({ busy: false }); }
  }
  async function crawl() {
    s.set({ busy: true, reports: [], error: null });
    const reports = [];
    try {
      for (const doc of s.get().catalog) {
        if (driver.signal.aborted) return;
        const { result } = await read(doc);
        reports.push({ doc, rows: compare(facets(result), doc.expect) });
        s.set({ reports });
      }
      s.set({ status: 'Finished checking samples' });
    } catch (e) { s.set({ error: e.message, status: 'Check failed' }); }
    finally { s.set({ busy: false }); }
  }
  const panels = [
    ['Explore', (root, signal) => {
      const select = h('select', { 'aria-label': 'Sample' });
      const file = h('input', { type: 'file', accept: '.pdf,.jpg,.jpeg,.tiff,.tif,.png' });
      const guess = h('input', { type: 'text', maxlength: 32, placeholder: 'e.g. fi-FI', size: 12 });
      const go = h('button', { onclick: () => {
        const input = file.files[0];
        run(input ? { title: input.name } : s.get().catalog[select.selectedIndex], input, guess.value.trim());
      } }, 'Interpret');
      select.onchange = () => { file.value = ''; };
      const view = h('div');
      mount(root, 'input, select {max-width:100%} td {overflow-wrap:anywhere}', h('div', { class: 'wrap' },
        h('div', { class: 'row' }, select, h('label', {}, 'Or choose a local file ', file)),
        h('div', { class: 'row' }, h('label', {}, 'Locale hint ', guess), go), view));
      s.use(signal, ({ busy, catalog, status, error, result, current, entries }) => {
        if (!select.options.length) select.append(...catalog.map(d => h('option', {}, d.lang + ' · ' + d.title)));
        go.disabled = file.disabled = select.disabled = guess.disabled = busy || !supported || !catalog.length;
        view.replaceChildren(h('p', { class: error ? 'error' : 'status' }, error || status));
        if (!result) return;
        const { genre, family, locale, limited } = result.index.context;
        view.append(h('strong', {}, current.title), h('p', {}, [family, genre, locale, limited && 'Partial result'].filter(Boolean).join(' · ')),
          table(['Facet', 'Printed value', 'Metadata'], entries.map(({ key, node, record }) =>
            [key, record.value ?? record.kind, details('Node ' + node, record)])));
        if (current.expect) view.append(details('Sample reference', current.expect));
      });
    }],
    ['Crawl', (root, signal) => {
      const go = h('button', { onclick: crawl }, 'Crawl every sample');
      const view = h('div');
      mount(root, '', h('div', { class: 'wrap' }, go, view));
      s.use(signal, ({ busy, reports, status, error, catalog }) => {
        go.disabled = busy || !catalog.length || !supported;
        const rows = reports.flatMap(r => r.rows);
        view.replaceChildren(h('p', {}, error || status),
          h('strong', {}, `${rows.filter(r => r.hit).length} / ${rows.length} fields on ${reports.length} of ${catalog.length} documents`),
          ...reports.map(({ doc, rows }) => h('details', {}, h('summary', {},
            `${doc.lang} · ${doc.title} · ${rows.filter(r => r.hit).length}/${rows.length}`), checks(rows))));
      });
    }],
    ['JSON', (root, signal) => {
      const pre = h('pre');
      mount(root, '', h('div', { class: 'wrap' }, pre));
      s.use(signal, ({ result }) => { pre.textContent = result ? JSON.stringify(result, null, 2) : ''; });
    }],
  ];
  panels.reverse().forEach(([name, render], i) => driver.panel(name, render, { order: 5 - i, ...(i === 2 ? {} : { pane: 'right' }) }));
  if (!supported) return s.set({ status: unsupportedText, busy: false });
  fetch(sampleUrl('catalog.json')).then(r => r.json()).then(catalog => {
    s.set({ catalog });
    if (!driver.signal.aborted) return run(catalog[0]);
  }).catch(e => s.set({ error: e.message, busy: false }));
};

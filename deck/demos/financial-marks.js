// The financial-marks demo: convert a document with emon (in a Worker, in this page), mark it with the opt-in
// financial label embedding, and pick values next to the marks. Edit the tags and everything re-runs.
//
// What is emon's: the conversion (emon.wasm), the candidate labels and the marks (@3sln/emon-marks with
// @3sln/emon-marks-financial). What is this demo's: the layout view, the cosine read-out and the value picking in
// ./lib/financial.js, which stand in for the integrator or crawler an application would write.
import { h, store, mount } from './lib/dom.js';
import { convert, fetchFile, runtimeUrl, supported, unsupportedText } from './lib/emon-client.js';
import { DEFAULT_TAGS, TAG_COLORS, SHAPES, fetchEmbedding, markModel, extractFields, indexBlocks, score } from './lib/financial.js';

const STORAGE = 'emon-deck/financial-tags/v1';
const LANGS = { en: 'English', de: 'Deutsch', fr: 'Français', es: 'Español', fi: 'Suomi', ja: '日本語', zh: '中文' };
const KINDS = { receipt: 'Receipt', invoice: 'Invoice', statement: 'Statement' };

const clone = (x) => JSON.parse(JSON.stringify(x));
const loadTags = () => {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE));
    if (saved && typeof saved === 'object' && Object.keys(saved).length) return saved;
  } catch {}
  return clone(DEFAULT_TAGS);
};
const colorOf = (tags, tag) => TAG_COLORS[Object.keys(tags).indexOf(tag) % TAG_COLORS.length] || '#555';
const fmt = (x) => (x == null || x < -1 ? '–' : x.toFixed(2));

export default (driver) => {
  // Panels are registered last-first with explicit orders: deck makes the last one registered active, and the first
  // panel here is the one to open on.
  const queue = [];
  const panel = (name, render, options = {}) => queue.push([name, render, options]);
  const s = store({
    catalog: [], current: null, models: new Map(), results: new Map(), tags: loadTags(),
    status: 'Loading the samples and the model…', error: null, busy: false, hover: null,
    show: { candidates: true, marks: true, values: true }, probe: '',
  });
  let embedding = null;

  // ------------------------------------------------------------------------------------------------- the pipeline
  const remark = async (ids = [...s.get().models.keys()]) => {
    if (!embedding) return;
    const { tags, models } = s.get();
    const results = new Map(s.get().results);
    for (const id of ids) {
      const model = models.get(id);
      if (!model) continue;
      try {
        const r = await markModel(model, embedding, tags);
        results.set(id, { ...r, fields: extractFields(model, r, tags) });
      } catch (e) {
        results.set(id, { error: String(e?.message || e), candidates: [], marks: [], fields: {} });
      }
    }
    if (!driver.signal.aborted) s.set({ results });
  };

  const load = async (id, file) => {
    const doc = s.get().catalog.find((d) => d.id === id);
    if (s.get().models.has(id)) {
      s.set({ current: id, status: `${doc?.title ?? id}: converted earlier in this page.` });
      return;
    }
    s.set({ current: id, busy: true, error: null, status: `Reading ${doc?.title ?? id}…` });
    try {
      const input = file || (await fetchFile(new URL(`samples/financial/${doc.file}`, document.baseURI).href, doc.file));
      const t0 = performance.now();
      const r = await convert(input, { ocr: 'auto' }, (stage) => s.set({ status: `${doc?.title ?? id}: ${stage}` }));
      const models = new Map(s.get().models).set(id, JSON.parse(r.json));
      s.set({ models });
      await remark([id]);
      s.set({ busy: false, status: `${doc?.title ?? id}: converted and marked in ${((performance.now() - t0) / 1000).toFixed(2)} s, in this page.` });
    } catch (e) {
      s.set({ busy: false, error: e.code === 'unsupported-browser' ? unsupportedText : `${doc?.title ?? id}: ${e.message}` });
    }
  };

  const setTags = (tags) => {
    s.set({ tags });
    try { localStorage.setItem(STORAGE, JSON.stringify(tags)); } catch {}
    clearTimeout(setTags.t);
    setTags.t = setTimeout(() => remark(), 150);
  };

  (async () => {
    try {
      const [catalog, emb] = await Promise.all([
        fetch(new URL('samples/financial/catalog.json', document.baseURI)).then((r) => r.json()),
        fetchEmbedding(runtimeUrl('financial-model/')),
      ]);
      embedding = emb;
      s.set({ catalog, status: supported ? 'Pick a document.' : unsupportedText });
      if (supported && catalog.length && !driver.signal.aborted) await load(catalog[0].id);
    } catch (e) {
      s.set({ error: `Could not start: ${e.message}. Run \`bb deck\` (or \`bb demo\`) to stage the runtime.` });
    }
  })();

  // ------------------------------------------------------------------------------------------------- Document
  panel('Document', (root, signal) => {
    const picker = h('div');
    const view = h('div', { class: 'page-wrap' });
    const status = h('p', { class: 'status', role: 'status' });
    const fileInput = h('input', { type: 'file', accept: 'application/pdf,image/png,image/jpeg,image/tiff,.pdf,.png,.jpg,.jpeg,.tif,.tiff', hidden: true, onchange: () => {
      const f = fileInput.files[0];
      if (!f) return;
      const id = `upload:${f.name}:${f.size}`;
      const catalog = s.get().catalog.filter((d) => d.id !== id).concat({ id, lang: '?', kind: 'upload', title: f.name, upload: true });
      s.set({ catalog });
      load(id, f);
    } });
    mount(root, DOC_CSS, h('div', { class: 'wrap' },
      h('p', { class: 'note' }, 'The financial label embedding is an opt-in add-on, not part of emon’s core. Conversion and marking run in this page; nothing is uploaded.'),
      picker, h('div', { class: 'row' },
        h('button', { onclick: () => fileInput.click(), disabled: !supported }, 'Your own PDF or image…'),
        h('span', { class: 'muted small' }, 'OCR is English-only in this demo; born-digital PDFs in any language work.'), fileInput),
      status, view));

    s.use(signal, (st) => {
      status.className = st.error ? 'status error' : 'status';
      status.textContent = st.error || st.status;
      const byLang = {};
      for (const d of st.catalog) (byLang[d.lang] ||= []).push(d);
      picker.replaceChildren(...Object.entries(byLang).map(([lang, docs]) => h('div', { class: 'row' },
        h('span', { class: 'lang' }, LANGS[lang] || (lang === '?' ? 'Uploads' : lang)),
        docs.map((d) => h('button', { 'aria-pressed': String(st.current === d.id), disabled: st.busy || !supported, title: d.title, onclick: () => load(d.id) },
          d.upload ? d.title : `${KINDS[d.kind] || d.kind} · ${d.title}`)))));
      view.replaceChildren(renderPage(st));
    });
  });

  function renderPage(st) {
    const model = st.models.get(st.current);
    const result = st.results.get(st.current);
    if (!model) return h('p', { class: 'muted' }, st.busy ? 'Converting…' : '');
    const blocks = indexBlocks(model);
    const marked = new Map(); // nodeId -> [{tag, ...}]
    for (const m of result?.marks || []) (marked.get(m.nodeId) || marked.set(m.nodeId, []).get(m.nodeId)).push(m);
    const valueOf = new Map(); // nodeId -> tag
    for (const [tag, f] of Object.entries(result?.fields || {})) valueOf.set(f.valueNodeId, tag);
    const candidateNodes = new Set((result?.candidates || []).map((c) => c.nodeId));
    const width = 520;
    const pages = model.pages || [];
    return h('div', {}, pages.map((pg) => {
      const k = width / pg.w;
      const page = h('div', { class: 'page', style: { width: `${width}px`, height: `${pg.h * k}px` } });
      for (const b of blocks.values()) {
        if (!b.box || b.box[0] !== pg.n || !b.text) continue;
        const [, x0, y0, x1, y1] = b.box;
        const marks = marked.get(b.id) || [];
        const valueTag = valueOf.get(b.id);
        const cls = ['blk'];
        const style = { left: `${x0 * k}px`, top: `${y0 * k}px`, width: `${Math.max(4, (x1 - x0) * k)}px`, height: `${Math.max(4, (y1 - y0) * k)}px`, fontSize: `${Math.min(11, Math.max(6, (y1 - y0) * k * 0.72))}px` };
        if (st.show.candidates && candidateNodes.has(b.id)) cls.push('cand');
        if (st.show.marks && marks.length) {
          const c = colorOf(st.tags, marks[0].tag);
          style.background = `${c}33`;
          style.outline = `2px solid ${c}`;
        }
        if (st.show.values && valueTag && !(st.show.marks && marks.length)) {
          const c = colorOf(st.tags, valueTag);
          style.outline = `2px dashed ${c}`;
          style.background = `${c}14`;
        }
        if (st.hover === b.id) cls.push('hover');
        const title = [b.text, ...marks.map((m) => `mark: ${m.tag} [${m.start}+${m.length}]`), valueTag ? `value of: ${valueTag}` : null].filter(Boolean).join('\n');
        page.append(h('div', { class: cls.join(' '), style, title }, h('span', {}, b.text.replace(/[\u0000-\u001f]/g, ' ')),
          st.show.marks && marks.length ? h('span', { class: 'tagchips' }, [...new Set(marks.map((m) => m.tag))].map((t) => h('span', { class: 'chip', style: { background: colorOf(st.tags, t) } }, t))) : null));
      }
      return page;
    }), h('div', { class: 'row small' },
      ['candidates', 'marks', 'values'].map((key) => h('label', {}, h('input', { type: 'checkbox', checked: st.show[key], onchange: (e) => s.set({ show: { ...s.get().show, [key]: e.target.checked } }) }), ` ${key}`)),
      h('span', { class: 'muted' }, '· drawn from the Model’s geometry (block boxes), not a rendering of the PDF')));
  }

  // ------------------------------------------------------------------------------------------------- Fields
  panel('Fields', (root, signal) => {
    const body = h('div');
    mount(root, '', h('div', { class: 'wrap' }, body));
    s.use(signal, (st) => {
      const result = st.results.get(st.current);
      const doc = st.catalog.find((d) => d.id === st.current);
      if (!result) return body.replaceChildren(h('p', { class: 'muted' }, 'No document yet.'));
      const verdict = score(result.fields, doc?.expect);
      const tags = Object.keys(st.tags);
      body.replaceChildren(...[
        result.error ? h('p', { class: 'error' }, result.error) : null,
        h('table', {}, h('thead', {}, h('tr', {}, ['Tag', 'Value', 'Label (marked)', 'Cosine', 'Nearest term', 'Found', doc?.expect ? 'Answer key' : null].filter(Boolean).map((t) => h('th', {}, t)))),
          h('tbody', {}, tags.map((tag) => {
            const f = result.fields[tag];
            const expected = doc?.expect?.[tag];
            const v = verdict[tag];
            return h('tr', { onmouseenter: () => f && s.set({ hover: f.valueNodeId }), onmouseleave: () => s.set({ hover: null }) },
              h('td', {}, h('span', { class: 'chip', style: { background: colorOf(st.tags, tag) } }, tag)),
              h('td', {}, f ? h('strong', {}, f.value) : h('span', { class: 'muted' }, '—')),
              h('td', {}, f ? f.label.replace(/[\u0000-\u001f]/g, ' ') : ''),
              h('td', {}, f ? fmt(f.score) : ''),
              h('td', { class: 'muted' }, f?.term ?? ''),
              h('td', { class: 'muted small' }, f?.how ?? ''),
              doc?.expect ? h('td', { class: v === 'hit' ? 'ok' : v ? 'error' : 'muted' }, expected == null ? (f ? 'not expected' : '') : `${v === 'hit' ? '✓' : v === 'wrong' ? '✗' : 'missed'} ${expected}`) : null);
          }))),
        h('p', { class: 'note' }, 'Cosine is the candidate’s similarity to the closest include term, recomputed with the same embedding (the recognizer itself reports only the tag). The value is picked by this demo: the rest of the marked block, the nearest block to the right on the same line, or the one just below, if it is shaped like the field. An application would use its own rules here.'),
        h('p', { class: 'small muted' }, `${result.candidates.length} candidates, ${result.marks.length} marks.`)].filter(Boolean));
    });
  }, { pane: 'right' });

  // ------------------------------------------------------------------------------------------------- Tags
  panel('Tags', (root, signal) => {
    const body = h('div');
    mount(root, TAGS_CSS, h('div', { class: 'wrap' },
      h('p', { class: 'small muted' }, 'A tag applies to a candidate when it reaches the cutoff of any include term and stays below the cutoff of every exclude term. Terms can be in any language; the defaults are English only, so every other language is matched by the model. Try “Gesamtbetrag”, “合計”, “Rechnungsdatum” or “Uhrzeit”. Changes re-run at once and are kept in this browser.'),
      body));
    let rendered = null;
    s.use(signal, (st) => {
      if (rendered === st.tags) return; // keep focus while typing: only rebuild when the tags object is replaced from outside
      rendered = st.tags;
      body.replaceChildren(renderTags(st.tags));
    });
    function update(f) {
      const tags = clone(s.get().tags);
      f(tags);
      rendered = tags;
      setTags(tags);
    }
    function termRow(tag, list, i, term) {
      return h('div', { class: 'term' },
        h('input', { type: 'text', value: term.text, 'aria-label': `${tag} ${list} term`, oninput: (e) => update((t) => { t[tag][list][i].text = e.target.value; }) }),
        h('label', { class: 'small muted' }, 'min cos ',
          h('input', { type: 'number', min: -1, max: 1, step: 0.01, value: term.minCosine, 'aria-label': `${tag} ${list} cutoff`, oninput: (e) => { const v = Number(e.target.value); if (Number.isFinite(v)) update((t) => { t[tag][list][i].minCosine = Math.max(-1, Math.min(1, v)); }); } })),
        h('button', { title: 'Remove', onclick: () => { update((t) => t[tag][list].splice(i, 1)); body.replaceChildren(renderTags(s.get().tags)); } }, '×'));
    }
    function renderTags(tags) {
      const newTag = h('input', { type: 'text', placeholder: 'new tag, e.g. invoice/number', 'aria-label': 'new tag name' });
      return h('div', {},
        Object.entries(tags).map(([tag, rule]) => h('fieldset', {},
          h('legend', {}, h('span', { class: 'chip', style: { background: colorOf(tags, tag) } }, tag), ' ',
            h('select', { 'aria-label': `${tag} value shape`, onchange: (e) => update((t) => { t[tag].shape = e.target.value || undefined; }) },
              [['', 'any text'], ...Object.keys(SHAPES).map((k) => [k, k])].map(([v, l]) => h('option', { value: v, selected: (rule.shape || '') === v }, `value: ${l}`))),
            ' ', h('button', { class: 'small', onclick: () => { update((t) => { delete t[tag]; }); body.replaceChildren(renderTags(s.get().tags)); } }, 'remove tag')),
          ['include', 'exclude'].map((list) => h('div', {},
            h('div', { class: 'small muted' }, list),
            (rule[list] || []).map((term, i) => termRow(tag, list, i, term)),
            h('button', { class: 'small', onclick: () => { update((t) => { (t[tag][list] ||= []).push({ text: '', minCosine: list === 'include' ? 0.8 : 0.85 }); }); body.replaceChildren(renderTags(s.get().tags)); } }, `+ ${list} term`))))),
        h('div', { class: 'row' }, newTag,
          h('button', { onclick: () => { const name = newTag.value.trim(); if (!/^[A-Za-z0-9][A-Za-z0-9._:/-]*$/.test(name) || s.get().tags[name]) return; update((t) => { t[name] = { include: [{ text: name.split('/').pop(), minCosine: 0.8 }], exclude: [] }; }); body.replaceChildren(renderTags(s.get().tags)); } }, 'Add tag'),
          h('button', { onclick: () => { const t = clone(DEFAULT_TAGS); rendered = t; setTags(t); body.replaceChildren(renderTags(t)); } }, 'Reset to defaults')));
    }
  }, { pane: 'right' });

  // ------------------------------------------------------------------------------------------------- Candidates
  panel('Candidates', (root, signal) => {
    const probe = h('input', { type: 'text', placeholder: 'Probe a phrase in any language, e.g. Kontostand', style: { width: '100%' }, oninput: () => s.set({ probe: probe.value }) });
    const body = h('div');
    mount(root, '', h('div', { class: 'wrap' },
      h('p', { class: 'small muted' }, 'Every label candidate the marks pass offered the recognizer for this document, with its best cosine per tag (bold: tagged). A probe phrase adds a column with each candidate’s similarity to it.'),
      probe, body));
    s.use(signal, (st) => {
      const result = st.results.get(st.current);
      if (!result) return body.replaceChildren();
      const tags = Object.keys(st.tags).filter((t) => result.candidates[0]?.scores[t]);
      const pv = st.probe.trim() && embedding ? embedding.embed(st.probe.trim()) : null;
      const sim = (c) => {
        if (!pv) return null;
        const v = embedding.embed(c.text);
        return v ? v.reduce((a, x, i) => a + x * pv[i], 0) : null;
      };
      let rows = result.candidates.map((c) => ({ c, p: sim(c) }));
      if (pv) rows = rows.sort((a, b) => (b.p ?? -2) - (a.p ?? -2));
      body.replaceChildren(h('table', {},
        h('thead', {}, h('tr', {}, h('th', {}, 'Candidate'), pv ? h('th', {}, 'probe') : null, tags.map((t) => h('th', {}, h('span', { class: 'chip', style: { background: colorOf(st.tags, t) } }, t))))),
        h('tbody', {}, rows.map(({ c, p }) => h('tr', { onmouseenter: () => s.set({ hover: c.nodeId }), onmouseleave: () => s.set({ hover: null }) },
          h('td', {}, c.text.replace(/[\u0000-\u001f]/g, '␣'), h('span', { class: 'muted small' }, ` ${c.kind}`)),
          pv ? h('td', {}, h('strong', {}, fmt(p))) : null,
          tags.map((t) => {
            const sc = c.scores[t];
            const on = c.tags.includes(t);
            return h('td', { title: sc.excludedBy ? `excluded by “${sc.excludedBy}”` : sc.term ? `nearest: ${sc.term} (cutoff ${sc.cutoff})` : '' },
              on ? h('strong', { style: { color: colorOf(st.tags, t) } }, fmt(sc.best)) : h('span', { class: 'muted' }, fmt(sc.best) + (sc.excludedBy ? ' ⊘' : '')));
          }))))));
    });
  }, { pane: 'right' });

  // ------------------------------------------------------------------------------------------------- Crawl
  panel('Crawl', (root, signal) => {
    const body = h('div');
    const run = h('button', { onclick: async () => {
      run.disabled = true;
      const keep = s.get().current;
      for (const d of s.get().catalog.filter((d) => !d.upload)) {
        if (signal.aborted) return;
        if (!s.get().models.has(d.id)) await load(d.id);
      }
      if (keep) s.set({ current: keep });
      run.disabled = false;
    } }, 'Crawl every sample');
    mount(root, '', h('div', { class: 'wrap' },
      h('p', { class: 'small muted' }, 'Convert and mark every bundled document, then score the extracted fields against each sample’s answer key. Edit the tags and the table updates. This is the loop for choosing terms and cutoffs; use your own documents for real operating points.'),
      h('div', { class: 'row' }, run), body));
    s.use(signal, (st) => {
      const docs = st.catalog.filter((d) => d.expect);
      const fields = [...new Set(docs.flatMap((d) => Object.keys(d.expect)))];
      let hit = 0, total = 0, done = 0;
      const perField = Object.fromEntries(fields.map((f) => [f, { hit: 0, n: 0 }]));
      const rows = docs.map((d) => {
        const r = st.results.get(d.id);
        const v = r ? score(r.fields, d.expect) : null;
        if (v) {
          done++;
          for (const [f, x] of Object.entries(v)) { total++; perField[f].n++; if (x === 'hit') { hit++; perField[f].hit++; } }
        }
        return h('tr', {},
          h('td', {}, h('button', { class: 'small', onclick: () => load(d.id) }, d.id)),
          fields.map((f) => {
            if (!(f in d.expect)) return h('td', { class: 'muted' }, '');
            if (!v) return h('td', { class: 'muted' }, '…');
            const got = r.fields[f]?.value;
            return h('td', { title: `expected ${d.expect[f]}${got ? `, got ${got}` : ''}`, style: { color: v[f] === 'hit' ? '#2f9e44' : '#c92a2a' } }, v[f] === 'hit' ? '✓' : v[f] === 'wrong' ? `✗ ${got}` : '–');
          }));
      });
      body.replaceChildren(
        h('p', {}, done ? h('strong', {}, `${hit} / ${total} fields (${((hit / Math.max(1, total)) * 100).toFixed(0)}%) on ${done} of ${docs.length} documents`) : 'Not crawled yet.'),
        h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, 'Document'), fields.map((f) => h('th', {}, f, h('div', { class: 'muted small' }, perField[f].n ? `${perField[f].hit}/${perField[f].n}` : ''))))), h('tbody', {}, rows)));
    });
  }, { pane: 'right' });

  // ------------------------------------------------------------------------------------------------- JSON
  panel('Marked JSON', (root, signal) => {
    const pre = h('pre');
    mount(root, '', h('div', { class: 'wrap' }, h('p', { class: 'small muted' }, 'The annotated Model: each mark records its tag, the recognizer’s name (financial) and its span in the block’s text.'), pre));
    s.use(signal, (st) => {
      const r = st.results.get(st.current);
      pre.textContent = r?.marked ? JSON.stringify(r.marked, null, 1).slice(0, 200000) : '';
    });
  }, { pane: 'right' });
  queue.forEach(([, , options], i) => { options.order = 3 + i; });
  for (const [name, render, options] of queue.reverse()) driver.panel(name, render, options);
};

const DOC_CSS = `
.lang { min-width: 5.5em; font-weight: 600; font-size: 13px; }
.row button { font-size: 12.5px; }
.page-wrap { overflow: auto; }
.page { position: relative; background: #fff; color: #222; box-shadow: 0 1px 4px #0003; margin: 8px 0; border-radius: 2px; }
.blk { position: absolute; overflow: visible; line-height: 1.05; white-space: nowrap; border-radius: 2px; }
.blk > span:first-child { display: block; overflow: hidden; text-overflow: clip; }
.blk.cand { box-shadow: inset 0 0 0 1px #8889; }
.blk.hover { outline: 3px solid #fab005 !important; z-index: 2; }
.tagchips { position: absolute; right: 100%; top: -2px; margin-right: 3px; display: flex; gap: 2px; }
.tagchips .chip { font-size: 9px; padding: 0 4px; line-height: 1.4; }
`;
const TAGS_CSS = `
fieldset { border: 1px solid #8884; border-radius: 8px; margin: 0 0 10px; padding: 6px 10px 10px; }
legend { padding: 0 4px; }
.term { display: flex; gap: 6px; align-items: center; margin: 3px 0; }
.term input[type=text] { flex: 1; min-width: 8em; }
.term input[type=number] { width: 5em; }
`;

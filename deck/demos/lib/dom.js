// A few lines of DOM for the demos: h('div', {class: 'x', onclick}, ...children), and a store panels share.

export function h(tag, attrs = {}, ...children) {
  const el = attrs.svg ? document.createElementNS('http://www.w3.org/2000/svg', tag) : document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v == null || v === false || k === 'svg') continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
    else if (k === 'value' && 'value' in el) el.value = v;
    else if (k === 'checked' || k === 'disabled' || k === 'selected') el[k] = !!v;
    else el.setAttribute(k, v === true ? '' : String(v));
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) el.append(c instanceof Node ? c : String(c));
  return el;
}

/** A value with listeners; `use(signal, f)` calls f now and on every change until the signal aborts. */
export function store(initial) {
  let state = initial;
  const listeners = new Set();
  return {
    get: () => state,
    set(patch) {
      state = { ...state, ...(typeof patch === 'function' ? patch(state) : patch) };
      for (const l of [...listeners]) l(state);
    },
    use(signal, f) {
      listeners.add(f);
      signal?.addEventListener('abort', () => listeners.delete(f));
      f(state);
    },
  };
}

/** A panel's shadow root with the shared demo styles. */
export function mount(root, css, ...children) {
  root.replaceChildren(h('style', {}, BASE_CSS + (css || '')), ...children);
}

export const BASE_CSS = `
.wrap { font: 14px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; color: var(--text-color, #1d1d1f); }
* { box-sizing: border-box; }
.wrap { padding: 12px; max-height: 760px; overflow: auto; text-align: left; }
button, select, input { font: inherit; }
button { padding: 4px 10px; border-radius: 6px; border: 1px solid #8886; background: #8881; color: inherit; cursor: pointer; }
button:hover { background: #8883; }
button[aria-pressed="true"] { background: #1971c2; color: #fff; border-color: #1971c2; }
button:disabled { opacity: .5; cursor: default; }
input[type=text], input[type=number], select { padding: 3px 6px; border: 1px solid #8886; border-radius: 5px; background: transparent; color: inherit; }
table { border-collapse: collapse; width: 100%; font-size: 13px; }
th, td { text-align: left; padding: 4px 6px; border-bottom: 1px solid #8883; vertical-align: top; }
th { font-weight: 600; }
.muted { color: #888; }
.small { font-size: 12px; }
.row { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; margin: 6px 0; }
.status { margin: 8px 0; min-height: 1.4em; }
.error { color: #c92a2a; }
.ok { color: #2f9e44; }
.chip { display: inline-block; padding: 0 6px; border-radius: 9px; font-size: 12px; color: #fff; }
pre { white-space: pre-wrap; word-break: break-word; font: 12px/1.4 ui-monospace, Menlo, monospace; margin: 0; }
.note { font-size: 12.5px; color: #666; border-left: 3px solid #8885; padding: 2px 8px; margin: 8px 0; }
`;

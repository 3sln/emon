import { applyMarks, prepareMarks } from './recognize.js';

export { createOcrMarkRecognizer } from './recognize.js';

/** Annotate a copy of an Emon Model document, preserving marks from other sources. */
export async function annotate(input, { recognizers } = {}) {
  const live = typeof input?.object === 'function' && typeof input?.withMarks === 'function';
  const document = live ? input.object() : input;
  if (typeof document?.emon !== 'string' || !/^1\.(0|[1-9][0-9]*)$/u.test(document.emon)
      || document.body?.kind !== 'document') {
    throw new TypeError('annotation requires a Model 1.x JSON document');
  }
  const output = live ? document : structuredClone(document);
  const prepared = await prepareMarks(recognizers, output);
  let core;
  if (live && typeof input.markCandidates === 'function') {
    core = new Map();
    for (const c of input.markCandidates()) {
      if (!core.has(c.nodeId)) core.set(c.nodeId, []);
      core.get(c.nodeId).push(c);
    }
  }
  const marks = await applyMarks(output, prepared, core);
  const sources = new Set(prepared.recognizers.map(({ source }) => source));
  const combined = new Map();
  const pending = [output.body];
  while (pending.length) {
    const node = pending.pop();
    const kept = (node.marks ?? []).filter(({ source }) => !sources.has(source));
    const next = kept.concat(marks.get(node.id) ?? []);
    if (next.length) {
      next.sort((a, b) => a.start - b.start);
      if (live) combined.set(node.id, next);
      else node.marks = next;
    } else if (!live) delete node.marks;
    for (const child of node.children ?? []) pending.push(child);
  }
  if (live) {
    for (const item of output.furniture ?? []) pending.push(item);
    while (pending.length) {
      const node = pending.pop();
      if (node.marks?.length) combined.set(node.id, node.marks);
      for (const child of node.children ?? []) pending.push(child);
    }
    return input.withMarks(combined);
  }
  const minor = Number(output.emon.slice(2));
  if (minor < 6 && [...marks.values()].some(rows => rows.some(mark => mark.term !== undefined))) output.emon = '1.6';
  else if (marks.size && minor < 3) output.emon = '1.3';
  return output;
}

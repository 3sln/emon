// Run from the repo root after kin/scripts/emon-rs-build, passing a composed lexicon.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readdirSync } from 'node:fs';
import { isDeepStrictEqual } from 'node:util';

const [pack, driver = '.cache/emon-rs/target/release/emon-rs'] = process.argv.slice(2);
assert(pack, 'Pass the path to the everything lexicon');
const folder = 'test/corpus/synth/pdf';
const report = {documents: 0, facets: 0, unbound: 0, changed: []};
for (const file of readdirSync(folder).filter(f => f.endsWith('.pdf')).sort()) {
  const render = mode => execFileSync(driver,
    ['--out='+mode, '--lexicon='+pack, folder+'/'+file], {maxBuffer:32*1024*1024, encoding: "utf8"});
  const run = mode => JSON.parse(render(mode));
  const {document, index} = run('resolved');
  const nodes = new Map();
  function walk(node) {
    assert(!nodes.has(node.id), file);
    nodes.set(node.id, node);
    node.children?.forEach(walk);
  }
  walk(document.body);
  document.furniture.forEach(walk);
  for (const [j, facet] of index.facets.entries()) {
    const record = nodes.get(facet.node).metadata[facet.metadata];
    assert.equal(record.key, facet.key, file);
    if ('parent' in facet) assert(facet.parent >= 0 && facet.parent < j, file);
    if (record.binding === 'unbound') {
      assert.equal(facet.node, 0, file);
      report.unbound++;
    }
    report.facets++;
  }
  for (const node of nodes.values()) {
    for (const m of node.metadata ?? []) {
      for (const key of ['sourceNode', 'nextNode', 'headerNode', 'labelNode']) {
        if (key in m) assert(nodes.has(m[key]), file+' '+key);
      }
    }
    delete node.metadata;
  }
  const base = run('reconstructed');
  if (!isDeepStrictEqual(document, base)) {
    report.changed.push(file);
    const tags = [];
    function structure(n) {
      const tag = {deflist: 'dl', term: 'dt', definition: 'dd', table: 'table', row: 'tr'}[n.kind];
      if (tag) tags.push(tag);
      if (n.kind === 'rowgroup' && n.role === 'body') tags.push('tbody');
      n.children?.forEach(structure);
    }
    structure(document.body);
    const html = render('resolved-html');
    assert.deepEqual([...html.matchAll(/<(dl|dt|dd|table|tbody|tr)\b/g)].map(m => m[1]), tags, file);
    if (file === 'invoice.pdf') assert(tags.includes('dt') && tags.includes('dd'), file);
    // Repartitioning a cell must preserve all printed tokens in order.
    function tokens(node) {
      return [node.text ?? '', ...(node.children ?? []).map(tokens)].join(' ').replace(/\s+/gu, ' ').trim();
    }
    assert.equal(tokens(document.body), tokens(base.body), file);
  }
  report.documents++;
}
console.log(report);

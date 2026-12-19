// Count first-pass requests without running a recognition engine or renderer.
// Invoke from the repository root after bb package --host js.
import {readFileSync, readdirSync} from 'node:fs';
import assert from 'node:assert/strict';
import {assemble} from '../../test/driver/wasm/fixtures.mjs';
import {Emon} from '../../host/js/src/index.js';

const emon = await Emon.load(readFileSync(process.argv[2] ?? 'dist/stage/js/emon.wasm'));
for (const kind of ['pdf', 'scan']) {
  const root = 'test/corpus/synth/' + kind;
  const plans = new Map();
  for (const ocr of [0, 1, 2, 3, 4, undefined]) {
    const plan = [];
    plans.set(ocr, plan);
    const counts = {kind, ocr, documents:0, pages:0, renderedPages:0, requests:0, directDocuments:0, skipped:0};
    for (const name of readdirSync(root).filter(n => n.endsWith('.pdf'))) {
      const input = readFileSync(root + '/' + name);
      const [info] = await emon.intake(input);
      const pages = new Set();
      let reads = 0;
      const render = {
        layers: 7,
        async open() {
          return {
            async render({page}) {
              counts.requests++;
              pages.add(page);
              return {status:'unsupported'};
            },
            close() {},
          };
        },
      };
      await emon.recognize(input, {ocr, ports:{render, ocr:async () => { reads++; return null; }}});
      plan.push([name, [...pages], reads]);
      counts.pages += info.pages;
      counts.documents++;
      counts.renderedPages += pages.size;
      if (!pages.size && reads) counts.directDocuments++;
      if (!pages.size && !reads) counts.skipped++;
    }
    if (typeof ocr === 'number') console.log(JSON.stringify(counts));
    else assert.deepEqual(plan, plans.get(2));
    if (ocr === 0) assert.equal(counts.skipped, counts.documents);
    if (kind === 'scan' && ocr === 2) assert.equal(counts.directDocuments, counts.documents);
  }
}

// A 288 dpi image occupies 6.3% of this page. Its pixel origin in page
// coordinates is (10000, 30825) centipoints.
const jpeg = readFileSync('test/corpus/synth/html/img/mixed-table-image.jpg');
const heading = 'BT /F 14 Tf 60 740 Td (Sample digital document) Tj ET\n';
const image = 'q 329 0 0 91.75 100 400 cm /I Do Q\n';
const paths = Array.from({length:10}, (_, i) =>
  `q 1 0 0 1 ${40+i*20} 600 cm 0 0 m 3 10 l 5 9 l 6 2 l 9 5 l 2 1 l 1 2 l h f Q\n`).join('');
async function probe(content, ocr, fail = false) {
  const input = assemble([
    {dict:'<< /Type /Catalog /Pages 2 0 R >>'},
    {dict:'<< /Type /Pages /Kids [3 0 R] /Count 1 >>'},
    {dict:'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F 4 0 R >> /XObject << /I 5 0 R >> >> /Contents 6 0 R >>'},
    {dict:'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>'},
    {dict:'<< /Type /XObject /Subtype /Image /Width 1316 /Height 367 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length LEN >>', stream:jpeg},
    {dict:'<< /Length LEN >>', stream:Buffer.from(content)},
  ]);
  const calls = [];
  const ports = {
    render: {layers:7, async open() {
      return {async render() { calls.push('render'); return {status:'unsupported'}; }, close() {}};
    }},
    async ocr() {
      calls.push('ocr');
      if (fail) return null;
      return {
        blocks:[{box:[0,0,48,36]}],
        lines:[{box:[2,4,42,8], baseline:[2,12,44,12], block:0, paragraph:0, type:0}],
        words:[{text:'Total', box:[2,4,20,8], conf:900, line:0, block:0}],
      };
    },
  };
  const {words} = await emon.recognize(input, {ocr, ports});
  return {words, calls};
}
const mixed = heading + image;
const direct = await probe(mixed);
assert.deepEqual(direct.calls, ['ocr']);
assert.deepEqual(direct.words.find(w => w.text === 'Total').box, [10050,30925,10550,31125]);
assert(direct.words.some(w => w.text === 'digital' && w.source.kind === 'pdf-text'));
assert.deepEqual((await probe(mixed, 0)).calls, []);
assert.deepEqual((await probe(mixed, 1)).calls, []);
assert.deepEqual((await probe(mixed, 2, true)).calls, ['ocr', 'render', 'render']);
assert.deepEqual((await probe(mixed.replace('400 cm', '660 cm'), 2)).calls, ['render', 'render']);
assert.deepEqual((await probe(paths, 2)).calls, []);
assert.deepEqual((await probe(paths, 3)).calls, ['render']);
assert.deepEqual((await probe(heading + paths, 3)).calls, ['render', 'render']);
for (const level of [3, 4]) {
  const fallback = await probe(mixed, level);
  assert.deepEqual(fallback.calls, ['render', 'render', 'ocr']);
  assert.deepEqual(fallback.words, direct.words);
}
for (const level of [-1, 2.5, 5, 'auto', 'never', 'always', '2', {effort:2}]) {
  await assert.rejects(probe(mixed, level), {code:'usage'});
}

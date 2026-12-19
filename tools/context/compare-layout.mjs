// Compare complete synthetic PDF Models with just the additive cell styling removed.
import {execFileSync} from 'node:child_process';
import fs from 'node:fs';
import assert from 'node:assert/strict';

const [main, other, candidate = '.cache'] = process.argv.slice(2);
const directory = 'test/corpus/synth/pdf/';
// A page-final price used to be glued to the next page's first item.
// Derive the expected paragraphs, boxes and page break from the baseline.
function separatePagePrices(model) {
  const blocks = model.body.children;
  let splits = 0;
  for (let i = 0; i < blocks.length; ++i) {
    const old = blocks[i];
    if (!old.inlines?.some(n => n.kind === 'break')) continue;
    const [price, boundary, description] = old.inlines;
    assert.equal(old.inlines.length, 3);
    assert.equal(boundary.kind, 'break');
    assert.equal(old.text, price.text + description.text);
    assert.match(price.text, /^\d+[.,]\d{2} $/);
    const {inlines, ...paragraph} = old;
    const figure = blocks[i+1];
    assert.equal(figure.kind, 'figure');
    const [before, after] = old.at;
    blocks.splice(i, 2,
      {...paragraph, text:price.text.trim(), align:'end', at:[before]},
      {...boundary}, figure,
      {...paragraph, text:description.text, align:'start', at:[after]});
    splits++;
  }
  assert.equal(splits, 2);
  let id = 1;
  for (const n of [...blocks, ...model.furniture]) n.id = id++;
  return model;
}

const counts = [0, 0, 0];
let identicalModels = 0, correctedPageJoins = 0;
const files = fs.readdirSync(directory).filter(p => p.endsWith('.pdf'));
assert(files.length > 0);
for (const file of files) {
  const models = [main, other, candidate].map((cache, index) => {
    const bytes = execFileSync(cache + '/emon-rs/target/release/emon-rs',
      ['--out=json', '--ocr=0', directory + file], {maxBuffer: 50e6});
    return JSON.stringify(JSON.parse(bytes), (key, value) => {
      if (!/^border(Top|Right|Left|Bottom)$/.test(key)) return value;
      counts[index]++;
      return undefined;
    });
  });
  if (file === 'receipt-long.pdf') {
    for (const baseline of models.slice(0, 2)) {
      assert.deepEqual(JSON.parse(models[2]), separatePagePrices(JSON.parse(baseline)));
    }
    correctedPageJoins += 2;
    continue;
  }
  assert(models[0] === models[2], file + ' changed relative to main');
  assert(models[1] === models[2], file + ' changed relative to the previous candidate');
  identicalModels++;
}
console.log({identicalModels, correctedPageJoins, edges: counts});

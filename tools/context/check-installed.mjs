// Executed inside a clean, offline npm consumer by bb package --host js --check.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { Emon } from '@3sln/emon';
import { interpretOcr, resolvePdf, resolveDocument } from '@3sln/emon/interpret';
import { SHARD } from '@3sln/emon/lexicons/fi/generic';
import { EVERYTHING } from '@3sln/emon/lexicons/everything';

const load = path => readFile(new URL(import.meta.resolve(path)));
const reader = await WebAssembly.compile(await load('@3sln/emon/emon.wasm'));
const exports = WebAssembly.Module.exports(reader).map(e => e.name);
assert(!exports.includes('emon_interpret_ocr'));
assert(!exports.includes('emon_resolve_pdf'));
assert(!exports.includes('emon_finish_resolution'));
const basic = await Emon.load(reader);

const emon = await Emon.load(await load('@3sln/emon/interpret.wasm'));
const reading = label => ({
  words: [label, '12,34'].map((text, i) => ({
    text, page: 1, line: 0, run: 0, confidence: 980,
    box: [100 + i * 6000, 100, 5100 + i * 6000, 1000],
  })),
});
assert(EVERYTHING.includes(SHARD));
assert.deepEqual([...new Set(EVERYTHING.join('').trimEnd().split('\n'))].sort(),
  (await readFile('expected.lex', 'utf8')).trimEnd().split('\n').sort());
const withoutCustom = interpretOcr(emon, reading('Koesumma'), [SHARD], {localeGuess: 'fi-FI'});
assert(!withoutCustom.rows.some(r => r.selected && r.role === 'total'));
for (const [label, shards] of [['Yhteensä', SHARD], ['Koesumma', [SHARD, '010fi--\tkoesumma']]]) {
  const result = interpretOcr(emon, reading(label), shards, {localeGuess: 'fi-FI'});
  assert.equal(result.locale, 'fi-FI');
  assert(result.rows.some(r => r.selected && r.role === 'total' && r.value === '12,34'));
}

const {document, index} = resolvePdf(emon, await readFile('receipt.pdf'), EVERYTHING);
assert.equal(document.body.kind, 'document');
for (const key of ['line_items', 'total', 'tax']) assert(index.facets.some(f => f.key === key), key);

const nodes = new Map();
function visit(node) {
  nodes.set(node.id, node);
  node.children?.forEach(visit);
}
visit(document.body);
document.furniture.forEach(visit);
for (const facet of index.facets) {
  assert.equal(nodes.get(facet.node).metadata[facet.metadata].key, facet.key);
}
assert(index.context.rows.some(r => r.fieldKey === 'total' && Array.isArray(r.alternatives)));
const tables = index.context.sections.flatMap(section => section.tables);
const items = index.facets.find(facet => facet.key === 'line_items');
const itemTable = nodes.get(items.node).metadata[items.metadata];
assert.equal(itemTable.kind, 'table');
const table = tables[itemTable.tableId];
assert.equal(table.annotations.role, 'line_items');
const records = [...nodes.values()].flatMap(node => node.metadata ?? [])
  .filter(record => record.tableId === itemTable.tableId);
assert.deepEqual(records.filter(record => record.kind === 'column').map(record => record.key),
  table.columns.map(column => column.key));
const cells = records.filter(record => record.kind === 'cell');
assert(cells.length > 0);
for (const record of cells) {
  const parent = table.rows[record.row];
  const row = record.child == null ? parent : parent.children[record.child];
  const cell = row.cells.find(candidate => candidate.column === record.key);
  assert.equal(record.valueWord, cell.valueWord);
  assert.equal(record.valueEnd, cell.valueEnd);
  assert.equal(record.fieldId, cell.fieldId);
  assert.equal(record.fieldId == null ? record.value :
    index.context.rows.find(field => field.fieldId === record.fieldId).value, cell.value);
}
const pdf = await readFile('receipt.pdf');
const bytes = await resolveDocument(emon, pdf, EVERYTHING, {lazy: true, ocr: 0, output: 'utf8'});
assert.deepEqual(JSON.parse(new TextDecoder().decode(bytes)), {document, index});
const raw = await basic.recognize(pdf, {lazy: true, ocr: 0});
assert(raw.words.some(w => w.run === -1 && w.source.operators?.length));
await assert.rejects(resolveDocument(basic, pdf, EVERYTHING), /interpret.wasm/);
await assert.rejects(resolveDocument(emon, pdf, ['invalid']), /dictionary|lexicon|line|shard/i);
assert.deepEqual(await resolveDocument(emon, pdf, EVERYTHING, {lazy: true, ocr: 0}), {document, index});

// An OCR adapter can make multiple requests per recognition. Without a merged price,
// resolution must issue exactly the same sequence, and a transcript must issue none.
const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAADAAAAAkCAAAAADqLubWAAAAHElEQVR42mP4TyJgGNUwqmFUw6iGUQ2jGoaGBgCg6bmb04n7TwAAAABJRU5ErkJggg==', 'base64');
const calls = [];
const options = {ocr: 4, ports: {ocr: async req => {
  calls.push(req.id);
  return {
    blocks: [{box: [0, 0, 48, 36]}],
    lines: [{box: [2, 4, 42, 8], baseline: [2, 12, 44, 12], block: 0, paragraph: 0, type: 0}],
    words: ['Total', '12.34'].map((text, i) => ({text, box: [2 + i * 22, 4, 20, 8], conf: 900, line: 0, block: 0})),
  };
}}};
const observed = await basic.recognize(png, options);
const requests = calls.splice(0);
assert(requests.length > 0);
assert.equal(observed.unit, 'centipoint');
assert.deepEqual(observed.words.map(w => w.text), ['Total', '12.34']);
assert(interpretOcr(emon, observed, EVERYTHING).rows.some(r => r.selected && r.value === '12.34'));
const resolved = await resolveDocument(emon, png, EVERYTHING, options);
assert.deepEqual(calls, requests);
assert(resolved.index.facets.some(f => f.key === 'total'));
assert(resolved.index.sources.some(s => s.kind === 'ocr'));
const model = await basic.convert(png, {...options, record: true});
const replay = {ocr: 4, transcript: model.transcript()};
model.dispose();
assert.deepEqual(await basic.recognize(png, replay), observed);
assert.deepEqual(await resolveDocument(emon, png, EVERYTHING, replay), resolved);

// A single transferable buffer can leave the worker without constructing a JS tree.
for (const [bytes, expected] of [
  [await basic.recognize(png, {...replay, output: 'utf8'}), observed],
  [await resolveDocument(emon, png, EVERYTHING, {...replay, output: 'utf8'}), resolved],
]) {
  assert(bytes instanceof Uint8Array && bytes.byteLength === bytes.buffer.byteLength);
  const moved = structuredClone(bytes, {transfer: [bytes.buffer]});
  assert.equal(bytes.byteLength, 0);
  assert.deepEqual(JSON.parse(new TextDecoder().decode(moved)), expected);
}

// Two separated ink bands under one tall primary observation. Port
// coordinates are local to each PNG, even when the answers arrive reversed.
const bands = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAMgAAAB4CAAAAACS+eI3AAAAxUlEQVR4nOzZMQqEMBBA0d0l97/y2lpYCAp5DP/VFvkEzMCs/2eG3+4DvKUQTSGaQjSFaArRFKIpRFOIphBNIZpCNIVoCtEUolm7D3D2vffZ5QJhzI0UoilEU4hmTAj1ID5ZlY+5kUI0hWiov1ZjfCGgQjSFaMaEUA9iY3whoEI0hWgK0RSiKURTiKYQTSGaQjSFaArRFKIpRFOIphBNIZpCNIVoCtEUoilEU4imEE0hmkI0hWgK0RSiKURTiKYQzREAAP//gEcF+H9AUacAAAAASUVORK5CYII=', 'base64');
let crops = 0;
let mode = 'good';
const cropOptions = {lazy: true, ports: {ocr: async req => {
  const bytes = req.bitmap();
  const header = new DataView(bytes.buffer, bytes.byteOffset);
  const width = header.getUint32(16), height = header.getUint32(20);
  let tokens, conf = 990;
  if (width === 200 && height === 120 && req.psm === 3) {
    tokens = [['Item',10,10,40,10], ['12.00',135,10,45,10], ['Total',10,30,40,10],
      ['12.0000',135,28,45,30], ['Cash',10,45,40,10]];
  } else if (width === 60 && height === 11 && req.psm === 7) {
    const first = ++crops % 2 === 1;
    if (first) await new Promise(resolve => setTimeout(resolve, 5));
    if (!first && mode === 'error') throw Error('optional read failed');
    if (!first && mode === 'weak') conf = 899;
    tokens = [[first ? '12.00' : '20.00',mode === 'invalid' ? 90 : 10,1,39,9]];
  } else return null;
  return {
    blocks: [{box: [0,0,width,height]}],
    lines: tokens.map(([, ...box]) => ({box, block: 0, paragraph: 0, type: 0})),
    words: tokens.map(([text, ...box], line) => ({text, box, conf, line, block: 0})),
  };
}}};
const rawBands = await emon.recognize(bands, cropOptions);
assert(rawBands.words.some(w => w.text === '12.0000'));
const unchanged = await resolveDocument(emon, bands, EVERYTHING, {...cropOptions, ocrReadings: 'off'});
assert.equal(crops, 0);
const split = await resolveDocument(emon, bands, EVERYTHING, cropOptions);
assert.equal(crops, 2);
const prices = split.index.priceRows;
assert.deepEqual(prices.sourceIds, [0,1,2,5,6,4]);
assert.deepEqual(prices.observations.map(o => [o.kind, o.text]), [
  ['merged','12.0000'], ['upper','12.00'], ['lower','20.00'],
]);
assert.deepEqual(prices.observations[1].box, [3360,720,4296,936]);
assert.deepEqual(prices.observations[2].box, [3360,1080,4296,1296]);
const total = split.index.context.rows.find(row => row.selected && row.fieldKey === 'total');
assert.equal(total.value, '12.00');
assert.equal(total.sources[0].run, prices.observations[1].run);
assert.equal(total.sources[0].run, 1);
const encoded = await resolveDocument(emon, bands, EVERYTHING, {...cropOptions, output: 'utf8'});
assert.deepEqual(JSON.parse(new TextDecoder().decode(encoded)), split);
for (mode of ['error','weak','invalid']) {
  assert.deepEqual(await resolveDocument(emon, bands, EVERYTHING, cropOptions), unchanged);
}
assert.equal(crops, 10);
const recorded = await basic.convert(bands, {...cropOptions, record: true});
const bandTranscript = recorded.transcript();
recorded.dispose();
assert.deepEqual(await resolveDocument(emon, bands, EVERYTHING, {transcript: bandTranscript}), unchanged);
assert.equal(crops, 10);

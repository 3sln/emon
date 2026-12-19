import assert from 'node:assert/strict';
import test from 'node:test';
import { loadEmbedding } from '../../../release/pkg/financial-marks/embedding.js';

const manifest = {
  format: 'emon-label-embedding/1',
  model: 'projection-fixture',
  buckets: 16,
  dimensions: 4,
  weight_scale: 0.017,
  weights_sha256: 'd05c9e03509d9dca5373479b0cad2e776e1eda37e12952d6c0d891b6fbfaedf2',
};
const fixture = () => Uint8Array.from({ length: 64 }, (_, i) => (i * 53 + 191) % 256);

test('row-major int8 projection matches independent kin Q30 vectors', async () => {
  const projection = await loadEmbedding(manifest, fixture().buffer);
  assert.equal(projection.model, manifest.model);
  assert.equal(projection.dimensions, 4);
  // Python used unicodedata NFKC/casefold, hashlib.blake2s, signed byte
  // projection sums, and math.sqrt for the output norm.
  for (const [text, expected] of [
    ['Total', [-0.5515216048806906, -0.09311403706669807, -0.09311403706669807, 0.8237010985612869]],
    ['TOTAL A PAGAR', [-0.7269746121019125, 0.1781190810725093, 0.022782613523304462, 0.6627688501030207]],
    ['Samlet beløb', [-0.0571745028719306, -0.34304701909422874, 0.8347477484494448, -0.42690289951860905]],
    ['YHTEENSA\u0308', [0.8442814731970429, -0.05524941999465227, -0.07078841514885426, -0.5283233597874641]],
    ['KAẞENBON', [0.04772793687880039, 0.67879918217659, -0.7265273481607437, -0.09545610193163157]],
    ['合　計', [0.23663157504051924, 0.38078645057976246, 0.5249413251876831, -0.7234942335635424]],
    ['𠀀 𠀀', [-0.6225290102884173, 0.052423412911593914, 0.7273760121315718, 0.2839606162160635]],
    ['14:35', [-0.2620238810777664, 0.7635446609929204, 0.2715089153498411, -0.5240477630868554]],
  ]) {
    const vector = projection.embed(text);
    assert.ok(vector instanceof Float64Array);
    assert.equal(vector.length, expected.length);
    expected.forEach((value, index) => assert.ok(Math.abs(vector[index] - value) < 1e-12, text));
    assert.ok(Math.abs(Math.hypot(...vector) - 1) < 2e-6, text);
  }
  assert.deepEqual(projection.embed('Ｔｏｔａｌ'), projection.embed('Total'));
  for (const input of ['', '🧾', null, '𠀀'.repeat(121)]) {
    assert.equal(projection.embed(input), undefined);
  }
});

test('the loader copies a weight view and returns fresh vectors', async () => {
  const backing = new Uint8Array(68);
  backing.set(fixture(), 3);
  const pending = loadEmbedding(manifest, backing.subarray(3, 67));
  backing.fill(0);
  const projection = await pending;
  const original = projection.embed('Total');
  const result = projection.embed('Total');
  result.fill(0);
  assert.deepEqual(projection.embed('Total'), original);

  const differentlyScaled = await loadEmbedding({ ...manifest, weight_scale: Number.MAX_VALUE }, fixture());
  assert.deepEqual(differentlyScaled.embed('Total'), original);
  const zero = await loadEmbedding({
    ...manifest, weights_sha256: 'f5a5fd42d16a20302798ef6ed309979b43003d2320d9f0e8ea9831a92759fb4b',
  }, new Uint8Array(64));
  assert.equal(zero.embed('Total'), undefined);
});

test('the loader rejects invalid format, shape, scale, and checksum', async () => {
  for (const invalid of [
    { format: 'emon-financial-label-pack/1' }, { model: 'bad\n' }, { model: '' },
    { buckets: 0 }, { buckets: 6 }, { buckets: 65537 }, { dimensions: 1.5 }, { dimensions: 257 },
    { weight_scale: 0 }, { weight_scale: Infinity }, { weights_sha256: 'x'.repeat(64) },
    { weights_sha256: manifest.weights_sha256 + '\n' },
    { bias: [0, 0, 0] }, { bias: [0, 0, 0, NaN] },
    { weight_scales: [1, 1, 1, 1] },
    { weight_scale: undefined, weight_scales: [0, 1, 1, 1] },
  ]) {
    await assert.rejects(loadEmbedding({ ...manifest, ...invalid }, fixture()), /embedding manifest/u);
  }
  await assert.rejects(loadEmbedding(manifest, fixture().subarray(1)), /weight length/u);
  await assert.rejects(loadEmbedding(manifest, new DataView(fixture().buffer)), /weight length/u);
  await assert.rejects(loadEmbedding(manifest, new Uint8Array(64)), /checksum mismatch/u);
});

test('per-dimension quantization and bias match the independent ridge equation', async () => {
  const projection = await loadEmbedding({
    ...manifest,
    weight_scale: undefined,
    weight_scales: [0.031, 0.1, 0.05, 0.012],
    bias: [0.075, -0.2, 0.99, 0],
  }, fixture());
  for (const [text, expected] of [
    ['Total', [-0.7493293583393097, -0.4809623630717397, 0.08928501326590776, 0.44632858596742153]],
    ['TOTAL A PAGAR', [-0.747845440171659, 0.565009000711143, 0.22186919674277306, 0.2688235342502594]],
    ['Samlet beløb', [-0.014147074893116951, -0.5658916458487511, 0.8205427788197994, -0.07922475412487984]],
  ]) {
    const vector = projection.embed(text);
    expected.forEach((value, index) => assert.ok(Math.abs(vector[index] - value) < 1e-12, text));
  }
  assert.equal(projection.embed('---'), undefined);
});

test('the embedding recognizer reports the nearest matching term and its cosine as confidence', async () => {
  const { createFinancialEmbeddingRecognizer } = await import('../../../release/pkg/financial-marks/embedding-recognizer.js');
  const projection = await loadEmbedding(manifest, fixture().buffer);
  const score = term => projection.cosine(projection.vectors('Total', true), projection.vectors(term, false));
  const near = score('TOTAL A PAGAR');
  const far = score('Samlet beløb');
  const recognize = createFinancialEmbeddingRecognizer(projection, { mark: {
    total: { include: [{ text: 'Samlet beløb', minCosine: -1 }, { text: 'TOTAL A PAGAR', minCosine: near }] },
    vetoed: { include: [{ text: 'Total', minCosine: 0.5 }], exclude: [{ text: 'Total', minCosine: 0.5 }] },
  } }).initialize({});
  assert.deepEqual(recognize({ text: 'Total' }), [{ tag: 'total', confidence: Math.max(0, near), term: 'TOTAL A PAGAR' }]);
  assert.ok(near > far);
  assert.deepEqual(recognize({ text: '🧾' }), []);
});

test('the standalone Wasm kernel reads the shared label fixture', async () => {
  const { readFile } = await import('node:fs/promises');
  const { loadLabelKernel } = await import('../../../release/pkg/marks/label-bundle.js');
  const fixture = await readFile(new URL('../../marks/label-features.txt', import.meta.url), 'utf8');
  const kernel = await loadLabelKernel();
  const weights = new TextEncoder().encode('Ph9ghF8$Q@up9&+J(]~A)8Z=');
  const params = Int32Array.of(16777216, 0, 8388608, -4194304, 12582912, 2097152);
  const numbers = (field, radix) => field ? field.split(' ').map(value => parseInt(value, radix)) : [];
  for (const row of fixture.split('\n')) {
    const fields = row.split('|');
    if (fields[0] === 'H') assert.equal(kernel.digest(Uint8Array.from(numbers(fields[1], 16))) | 0, Number(fields[2]));
    if (fields[0] !== 'L') continue;
    const text = String.fromCodePoint(...numbers(fields[1], 16));
    assert.equal(kernel.normalize(text), String.fromCodePoint(...numbers(fields[2], 16)));
    assert.deepEqual([...kernel.vectors(text, 8, weights, params)], numbers(fields[5], 10));
  }
});

test('the shipped scorer defaults to OCR variants and can use the literal text alone', async () => {
  const { readFile } = await import('node:fs/promises');
  const { createFinancialEmbeddingRecognizer } = await import('../../../release/pkg/financial-marks/embedding-recognizer.js');
  const directory = new URL('../../../release/financial-model/', import.meta.url);
  const embedding = await loadEmbedding(JSON.parse(await readFile(new URL('manifest.json', directory), 'utf8')),
    await readFile(new URL('weights.i8', directory)));
  const mark = { total: { include: [{ text: 'Total', minCosine: 0.98 }] } };
  const candidate = { text: 'T0TAL' };
  assert.deepEqual(createFinancialEmbeddingRecognizer(embedding, { mark }).initialize()(candidate),
    [{ tag: 'total', confidence: 1, term: 'Total' }]);
  assert.deepEqual(createFinancialEmbeddingRecognizer(embedding, { mark, ocrFold: false }).initialize()(candidate), []);
});

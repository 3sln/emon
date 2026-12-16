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

test('row-major int8 projection matches independent Python unit vectors', async () => {
  const projection = await loadEmbedding(manifest, fixture().buffer);
  assert.equal(projection.model, manifest.model);
  assert.equal(projection.dimensions, 4);
  // Python used unicodedata NFKC/casefold, hashlib.blake2s, signed byte
  // projection sums, and math.sqrt for the output norm.
  for (const [text, expected] of [
    ['Total', [-0.551521597251425, -0.09311403589959123, -0.09311403589959123, 0.8237010868040763]],
    ['TOTAL A PAGAR', [-0.7269745582474839, 0.17811912253357157, 0.022782678463596363, 0.6627688280318942]],
    ['Samlet beløb', [-0.057174499862691304, -0.34304699917614784, 0.834747697995293, -0.42690293230809506]],
    ['YHTEENSA\u0308', [0.8442813447092694, -0.055249494950299835, -0.07078841540507166, -0.5283232954622422]],
    ['KAẞENBON', [0.04772806710598294, 0.6787991766184239, -0.7265272437244069, -0.09545613421196587]],
    ['合　計', [0.2366315616796612, 0.3807864210937077, 0.5249412805077541, -0.7234942000780445]],
    ['𠀀 𠀀', [-0.6225289909534403, 0.05242349397502655, 0.7273759789034933, 0.2839605923647271]],
    ['14:35', [-0.26202385848165016, 0.763544637385442, 0.27150888503302206, -0.5240477169633003]],
  ]) {
    const vector = projection.embed(text);
    assert.ok(vector instanceof Float64Array);
    assert.equal(vector.length, expected.length);
    expected.forEach((value, index) => assert.ok(Math.abs(vector[index] - value) < 1e-12, text));
    assert.ok(Math.abs(Math.hypot(...vector) - 1) < 1e-12, text);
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
    ['Total', [-0.7493290877315237, -0.4809622427823542, 0.08928522897035238, 0.44632878820990474]],
    ['TOTAL A PAGAR', [-0.7478452572206578, 0.5650089313679258, 0.22186998397320346, 0.26882352750228744]],
    ['Samlet beløb', [-0.014147286173468812, -0.5658914469387525, 0.8205425980611912, -0.07922480257142536]],
  ]) {
    const vector = projection.embed(text);
    expected.forEach((value, index) => assert.ok(Math.abs(vector[index] - value) < 1e-12, text));
  }
  assert.equal(projection.embed('---'), undefined);
});

test('the embedding recognizer reports the nearest matching term and its cosine as confidence', async () => {
  const { createFinancialEmbeddingRecognizer } = await import('../../../release/pkg/financial-marks/embedding-recognizer.js');
  const projection = await loadEmbedding(manifest, fixture().buffer);
  const dot = (a, b) => a.reduce((sum, value, i) => sum + value * b[i], 0);
  const near = dot(projection.embed('Total'), projection.embed('TOTAL A PAGAR'));
  const far = dot(projection.embed('Total'), projection.embed('Samlet beløb'));
  const recognize = createFinancialEmbeddingRecognizer(projection, { mark: {
    total: { include: [{ text: 'Samlet beløb', minCosine: -1 }, { text: 'TOTAL A PAGAR', minCosine: near }] },
    vetoed: { include: [{ text: 'Total', minCosine: 0.5 }], exclude: [{ text: 'Total', minCosine: 0.5 }] },
  } }).initialize({});
  assert.deepEqual(recognize({ text: 'Total' }), [{ tag: 'total', confidence: Math.max(0, near), term: 'TOTAL A PAGAR' }]);
  assert.ok(near > far);
  assert.deepEqual(recognize({ text: '🧾' }), []);
});

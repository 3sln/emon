import assert from 'node:assert/strict';
import test from 'node:test';
import { blake2s32 } from '../../../release/pkg/financial-marks/blake2s.js';
import { loadModel } from '../../../release/pkg/financial-marks/model.js';
import { createFinancialMarkRecognizer, loadBundledFinancialMarkPack, loadFinancialMarkPack } from '../../../release/pkg/financial-marks/index.js';
import { annotate } from '../../../release/pkg/marks/index.js';
import { applyMarks, prepareMarks } from '../../../release/pkg/marks/recognize.js';

const manifest = {
  buckets: 8,
  roles: ['unknown', 'payable_total', 'tax'],
  bias: [0.2, -0.1, 0.3],
  weight_scale: 0.013,
  sha256: 'bb9088087ca29d9835198535aa3e8e6288c0fa0690b901a1736d6837a94a61f3',
};
const fixture = () => Uint8Array.from({ length: 24 }, (_, i) => (i * 53 + 191) % 256);

test('the four-byte BLAKE2s digest matches independent single and multi-block references', () => {
  const encoder = new TextEncoder();
  for (const [input, expected] of [
    ['', 1188227382], ['Total', 900183289], ['a'.repeat(64), 186755839],
    ['a'.repeat(65), 2396155345], ['a'.repeat(513), 107455126],
  ]) {
    assert.equal(blake2s32(encoder.encode(input)), expected);
  }
});

test('int8 scores match the Python reference for multilingual word and character features', async () => {
  const model = await loadModel(manifest, fixture());
  // Reference scores from Python hashlib BLAKE2s and Unicode casefold.
  for (const [input, expected] of [
    ['Total', [0.7871840171174231, 0.04806056767678067, 0.16475541520579612]],
    ['Samlet beløb', [0.7040926366932252, 0.043491770025995566, 0.2524155932807793]],
    ['Att betala', [0.4425808143216439, 0.06829174079183722, 0.48912744488651894]],
    ['YHTEENSÄ', [0.12270216261532439, 0.5574385473816027, 0.31985929000307295]],
    ['TOTAL A PAGAR', [0.5342328828111885, 0.24306571868146765, 0.2227013985073439]],
    ['KAẞENBON', [0.4677629076220764, 0.049046306050258094, 0.48319078632766554]],
    ['合　計', [0.2693750630563864, 0.6699986959976102, 0.060626240946003336]],
    ['𠀀 𠀀', [0.16944659433793052, 0.056647585271913665, 0.7739058203901559]],
  ]) {
    const values = model.score(input);
    assert.equal(values.length, expected.length);
    expected.forEach((score, i) => assert.ok(Math.abs(values[i] - score) < 1e-12, input));
  }
  assert.equal(model.score('🧾'), null);
  assert.equal(model.score('a'.repeat(121)), null);
});

test('model validation rejects corrupt weights and the binary head uses a sigmoid', async () => {
  const weights = fixture();
  const loaded = loadModel(manifest, weights);
  weights.fill(0);
  assert.ok((await loaded).score('Total')[0] > 0.78);
  await assert.rejects(loadModel(manifest, weights), /checksum mismatch/);
  await assert.rejects(loadModel(manifest, weights.subarray(1)), /weight length/);
  const binary = await loadModel({
    ...manifest, roles: ['transaction_date'], bias: [Math.log(3)], buckets: 1,
    sha256: '6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d',
  }, new Uint8Array(1));
  assert.ok(Math.abs(binary.score('Samlet beløb')[0] - 0.75) < 1e-12);
});

test('the separate package registers through the SDK and keeps the original label text', async () => {
  const financial = await createFinancialMarkRecognizer({
    manifest: { ...manifest, payable_min_probability: 0.5, payable_min_margin: 0.2 },
    weights: fixture(),
    mark: { payable: ['YHTEENSÄ'], tax: ['Tax'] },
  });
  const labels = ['合計：5.00', 'Tax: 1.00', 'Unknown'];
  const body = { kind: 'document', children: labels.map((text, i) => ({ id: i + 1, kind: 'paragraph', text })) };
  const prepared = await prepareMarks({ financial }, { body });
  const marks = await applyMarks({ body }, prepared);
  assert.deepEqual([...marks], [
    [1, [{ source: 'financial', tag: 'payable', start: 0, length: 2 }]],
    [2, [{ source: 'financial', tag: 'tax', start: 0, length: 3 }]],
  ]);
  assert.deepEqual(body.children.map(({ text }) => text), labels);
});

test('a learned time head matches a printed label independently of its value', async () => {
  const weights = new Uint8Array(25);
  weights.set(fixture());
  const pack = { format: 'emon-financial-label-pack/1', model: 'fixture-v1', heads: {
    financial_roles: {
      offset: 0, length: 24, model: { ...manifest, payable_min_probability: 1, payable_min_margin: 1 },
    },
    transaction_time: {
      offset: 24, length: 1, model: {
        buckets: 1, roles: ['transaction_time'], bias: [Math.log(3)], weight_scale: 0.1,
        sha256: '6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d', min_probability: 0.7,
      },
    },
  } };
  const config = { mark: { time: ['Transaction time'] } };
  const financial = await loadFinancialMarkPack({ manifest: pack, weights, ...config });
  const sharedTag = await loadFinancialMarkPack({
    manifest: pack, weights, roleTags: { payable_total: 'field', transaction_time: 'field' },
  });
  assert.deepEqual(sharedTag.outputTags, ['field']);
  assert.deepEqual(await (await sharedTag.initialize({}))({ text: 'Hora' }), [{ tag: 'field' }]);
  const overlap = structuredClone(pack);
  overlap.heads.transaction_time.offset = 23;
  await assert.rejects(loadFinancialMarkPack({ manifest: overlap, weights, ...config }), /head range/);
  const tampered = weights.slice();
  tampered[24] = 1;
  await assert.rejects(loadFinancialMarkPack({ manifest: pack, weights: tampered, ...config }), /checksum mismatch/);
  const texts = ['Hora: 14:35', '14:35', '27/11/2026 14:35', 'Hora', 'Hora: [illegible]'];
  const children = texts.map((text, id) => ({ id, kind: 'paragraph', text }));
  const document = { body: { kind: 'document', children } };
  const prepared = await prepareMarks({ financial }, document);
  const marks = await applyMarks(document, prepared);
  const time = [{ tag: 'time', source: 'financial', start: 0, length: 4 }];
  // The one-bucket fixture head accepts any lettered candidate, and short text
  // after a colon is a candidate whether or not it is a value.
  const illegible = { tag: 'time', source: 'financial', start: 6, length: 11 };
  assert.deepEqual([...marks], [[0, time], [3, time], [4, [...time, illegible]]]);
  assert.deepEqual(children.map(({ text }) => text), texts);
});

test('explicit financial classes emit application tags without alias input', async () => {
  const roleTags = { payable_total: 'checkout.total' };
  const options = { manifest: { ...manifest, payable_min_probability: 0.5, payable_min_margin: 0.2 }, weights: fixture() };
  const financial = await createFinancialMarkRecognizer({ ...options, roleTags });
  roleTags.payable_total = 'different';
  assert.deepEqual(financial.outputTags, ['checkout.total']);
  assert.ok(Object.isFrozen(financial.outputTags));
  const document = { emon: '1.4', profile: 'thermal-receipt', body: { id: 0, kind: 'document', children: [
    { id: 1, kind: 'paragraph', text: 'Tax: 1.00' },
    { id: 2, kind: 'table', children: [{ id: 3, kind: 'rowgroup', children: [{ id: 4, kind: 'row', children: [
      { id: 5, kind: 'cell', text: '合計 TTEMS 4', textBreaks: [3, 9] },
      { id: 6, kind: 'cell', text: '5.00' },
    ] }] }] },
  ] } };
  const recognize = await financial.initialize({ ...document, mark: { contradictory: ['Tax', '合計'] } });
  assert.deepEqual(await recognize({ text: 'Tax' }), []);
  assert.deepEqual(await recognize({ text: '合計' }), [{ tag: 'checkout.total' }]);
  const annotated = await annotate(document, { recognizers: { financial } });
  assert.equal(annotated.body.children[0].marks, undefined);
  assert.deepEqual(annotated.body.children[1].children[0].children[0].children[0].marks, [
    { source: 'financial', tag: 'checkout.total', start: 0, length: 2 },
  ]);

  await assert.rejects(createFinancialMarkRecognizer(options), /exactly one/);
  await assert.rejects(loadBundledFinancialMarkPack(), /exactly one/);
  await assert.rejects(createFinancialMarkRecognizer({ ...options, roleTags, mark: { payable: ['Total'] } }), /exactly one/);
  await assert.rejects(createFinancialMarkRecognizer({ ...options, roleTags: {} }), /nonempty/);
  await assert.rejects(createFinancialMarkRecognizer({ ...options, roleTags: { tax: 'tax' } }), /no supported head/);
  await assert.rejects(createFinancialMarkRecognizer({ ...options, roleTags: { transaction_date: 'date' } }), /no supported head/);
  await assert.rejects(createFinancialMarkRecognizer({ ...options, roleTags: { payable_total: 'invalid tag' } }), /invalid output tag/);
  await assert.rejects(createFinancialMarkRecognizer({ ...options, mark: { payable: [] } }), /invalid mark aliases/);
});

test('layout breaks and punctuation narrow receipt labels for every recognizer', async () => {
  const options = { manifest: { ...manifest, payable_min_probability: 1, payable_min_margin: 1 }, weights: fixture() };
  const cellRow = (id, text, textBreaks, amount = '7.00') => ({ kind: 'row', id, children: [
    { kind: 'cell', id: id + 1, text, textBreaks },
    { kind: 'cell', id: id + 2, text: amount },
  ] });
  const paragraph = (id, text, textBreaks) => ({ id, kind: 'paragraph', text, textBreaks });
  const model = { emon: '1.4', profile: 'thermal-receipt', body: { id: 0, kind: 'document', children: [
    { id: 1, kind: 'table', children: [{ id: 2, kind: 'rowgroup', children: [
      cellRow(10, 'TOTAL TTEMS 4', [6, 12]),
      cellRow(20, 'TOTAL GST 4', [6, 10], '0.46'),
      cellRow(30, 'TOTAL PAID 4', [6, 11], '30.00'),
      cellRow(40, 'TOTAL ITEMS 4', [6, 12], '7 bottles'),
      cellRow(50, 'TOTAL TTEMS 4', [6, 6]),
    ] }] },
    paragraph(70, '١ ART, POTAL A PAGAR : 89,10', [23]),
    paragraph(71, '1 ART, POTAL A PAGAR : 89,10', []),
    paragraph(72, '1 ART, TOTAL PAGADO : 30,00', [22]),
    paragraph(73, '1 ART, TOTAL GST : 0,46', [19]),
    paragraph(74, '1 ART, TOTAL AHORRO : 9,90', [22]),
  ] } };
  const aliases = { payable: ['TOTAL', 'POTAL A PAGAR'] };
  const financial = await createFinancialMarkRecognizer({ ...options, mark: aliases });
  const observe = (spans) => ({ outputTags: ['observed'], initialize: () => (candidate) => { spans.push(candidate); return []; } });
  const spansWithoutFinancial = [];
  const spansWithFinancial = [];
  const snapshot = structuredClone(model);
  await annotate(model, { recognizers: { observer: observe(spansWithoutFinancial) } });
  const annotated = await annotate(model, { recognizers: { financial, observer: observe(spansWithFinancial) } });
  assert.deepEqual(spansWithFinancial, spansWithoutFinancial);
  assert.deepEqual(model, snapshot);

  function* labels(node) {
    for (const { tag, source, start, length } of node.marks ?? []) {
      yield { id: node.id, tag, source, start, length, text: [...node.text].slice(start, start + length).join('') };
    }
    for (const child of node.children ?? []) yield* labels(child);
  }
  assert.deepEqual([...labels(annotated.body)], [
    { id: 11, tag: 'payable', source: 'financial', start: 0, length: 5, text: 'TOTAL' },
    { id: 21, tag: 'payable', source: 'financial', start: 0, length: 5, text: 'TOTAL' },
    { id: 31, tag: 'payable', source: 'financial', start: 0, length: 5, text: 'TOTAL' },
    { id: 41, tag: 'payable', source: 'financial', start: 0, length: 5, text: 'TOTAL' },
    { id: 70, tag: 'payable', source: 'financial', start: 7, length: 13, text: 'POTAL A PAGAR' },
    { id: 71, tag: 'payable', source: 'financial', start: 7, length: 13, text: 'POTAL A PAGAR' },
  ]);
  const withoutProfile = { ...model };
  delete withoutProfile.profile;
  const unprofiled = await annotate(withoutProfile, { recognizers: { financial } });
  assert.deepEqual([...labels(unprofiled.body)].map(({ id }) => id), [11, 21, 31, 41, 70, 71]);

  // Text joined across a layout break or a comma is never a single candidate.
  // Node 51 has malformed breaks, so its line is read without layout gaps.
  const wholeLabelRecognizer = await createFinancialMarkRecognizer({
    ...options, mark: { ...aliases, full: ['TOTAL TTEMS', '١ ART, POTAL A PAGAR'] },
  });
  const whole = await annotate(model, { recognizers: { financial: wholeLabelRecognizer } });
  assert.deepEqual([...labels(whole.body)].filter(({ tag }) => tag === 'full').map(({ id, text }) => ({ id, text })), [
    { id: 51, text: 'TOTAL TTEMS' },
  ]);
});

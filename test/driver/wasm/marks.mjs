import assert from 'node:assert/strict';
import test from 'node:test';
import { applyMarks, createOcrMarkRecognizer, prepareMarks } from '../../../release/pkg/marks/recognize.js';
import { annotate } from '../../../release/pkg/marks/index.js';

function documentWith(...texts) {
  return { body: { kind: 'document', children: texts.map((text, i) => ({
    id: i + 1, kind: 'paragraph', text,
  })) } };
}

async function markDocument(document, recognizers) {
  return applyMarks(document, await prepareMarks(recognizers, document));
}

function literalMarks(document, aliases) {
  return markDocument(document, { literal: createOcrMarkRecognizer(aliases) });
}

test('only unique exact matches or a single OCR correction produce a mark', async () => {
  const document = documentWith(
    'T0TAL: 49.00', 'TOTA L EUR 49.00', 'T0TA1: 49.00', 'TOT',
    'Total Paid 49.00', 'Total VAT 2.50', 'TOTA1S', 'Totais', 'ＧＲＡＮＤ ＴＯＴＡＬ',
    'Grand Total (RM): 46.65', 'Total RM42. 88', 'Total$16.00',
  );
  const original = structuredClone(document);
  const marks = await markDocument(document, { ocr: createOcrMarkRecognizer({
    total: ['Total', 'Grand Total'],
    paid: ['Total Paid'],
    plural: ['Totals'],
    pluralPt: ['Totais'],
  }) });
  assert.deepEqual([...marks], [
    [1, [{ tag: 'total', source: 'ocr', start: 0, length: 5 }]],
    [2, [{ tag: 'total', source: 'ocr', start: 0, length: 6 }]],
    [5, [{ tag: 'paid', source: 'ocr', start: 0, length: 10 }]],
    [8, [{ tag: 'pluralPt', source: 'ocr', start: 0, length: 6 }]],
    [9, [{ tag: 'total', source: 'ocr', start: 0, length: 11 }]],
    [10, [{ tag: 'total', source: 'ocr', start: 0, length: 11 }]],
    [11, [{ tag: 'total', source: 'ocr', start: 0, length: 5 }]],
    [12, [{ tag: 'total', source: 'ocr', start: 0, length: 5 }]],
  ]);
  assert.deepEqual(document, original);
});

test('async recognizers receive scalar spans and can omit or supply confidence', async () => {
  const document = documentWith('🧾\n  税金：５円');
  const custom = {
    outputTags: ['tax', 'fiscal'],
    async initialize(input) {
      assert.equal(input, document);
      return async (candidate) => {
        assert.deepEqual(candidate, {
          nodeId: 1, kind: 'paragraph', path: [0], text: '税金', start: 4, length: 2,
        });
        return [{ tag: 'tax', confidence: 0 }, { tag: 'fiscal' }, { tag: 'tax', confidence: 1 }];
      };
    },
  };
  const marks = await markDocument(document, { custom });
  assert.deepEqual(marks.get(1), [
    { tag: 'tax', source: 'custom', start: 4, length: 2, confidence: 0 },
    { tag: 'fiscal', source: 'custom', start: 4, length: 2 },
  ]);
});

test('named recognizers can run together and preserve their own confidence', async () => {
  const document = documentWith('Tax');
  const plugin = (confidence) => ({ outputTags: ['tax'], initialize: () => () => [{ tag: 'tax', confidence }] });
  const marks = await markDocument(document, { first: plugin(0.3), second: plugin(0.8) });
  assert.deepEqual(marks.get(1).map((mark) => [mark.source, mark.confidence]), [['first', 0.3], ['second', 0.8]]);
});

test('a block recognizer can annotate values and coexist with label recognizers', async () => {
  const text = '🧾\n2026-11-27 14:35\nTax';
  const document = documentWith(text, '14:35');
  document.profile = 'thermal-receipt';
  const temporal = {
    outputTags: ['date', 'time'],
    input: 'block',
    initialize: () => (candidate) => {
      assert.equal(candidate.start, 0);
      assert.equal(candidate.profile, 'thermal-receipt');
      assert.equal(candidate.length, [...candidate.text].length);
      if (candidate.nodeId === 2) return [{ tag: 'time' }];
      assert.equal(candidate.text, text);
      return [
        { tag: 'date', span: { start: 2, length: 10 } },
        { tag: 'time', span: { start: 13, length: 5 } },
        { tag: 'time', span: { start: 13, length: 5 } },
      ];
    },
  };
  const marks = await markDocument(document, {
    literal: createOcrMarkRecognizer({ tax: ['Tax'] }), temporal,
  });
  assert.deepEqual([...marks], [
    [1, [
      { tag: 'date', source: 'temporal', start: 2, length: 10 },
      { tag: 'time', source: 'temporal', start: 13, length: 5 },
      { tag: 'tax', source: 'literal', start: 19, length: 3 },
    ]],
    [2, [{ tag: 'time', source: 'temporal', start: 0, length: 5 }]],
  ]);
});

test('value shapes separate printed labels in fused lines without producing value marks', async () => {
  const labelText = '🧾 Tran date 27/11/2026; Tran time 2:35 PM';
  const document = documentWith(labelText, '2026-11-27T14:35', '14:35', 'Printed date: 28/11/2026');
  const marks = await literalMarks(document, { date: ['🧾 Tran date'], time: ['Tran time'] });
  assert.deepEqual([...marks.keys()], [1]);
  assert.deepEqual(marks.get(1).map(({ start, length, tag }) => [
    tag, [...labelText].slice(start, start + length).join(''),
  ]), [
    ['date', '🧾 Tran date'],
    ['time', 'Tran time'],
  ]);
});

test('a spaced dash separates a label only immediately before a structured numeric run', async () => {
  const document = documentWith(
    '🧾\r\nKl. — 19:53',
    'Atención\t–\t2026/02/01',
    'Sales — East 19:53',
    'Label —',
    'Label— 19:53',
    'Label —19:53',
    'Label —: 19:53',
    'Label — 49.50',
  );
  const candidates = [];
  await markDocument(document, { trace: {
    outputTags: ['trace'],
    initialize: () => ({ nodeId, text, start, length }) => {
      candidates.push([nodeId, text, start, length]);
      return [];
    },
  } });
  assert.deepEqual(candidates, [
    [1, 'Kl.', 3, 3],
    [2, 'Atención', 0, 8],
    [3, 'Sales — East', 0, 12],
    [4, 'Label —', 0, 7],
    [5, 'Label—', 0, 6],
    [6, 'Label —', 0, 7],
    [7, 'Label —', 0, 7],
    [8, 'Label —', 0, 7],
  ]);
});

test('a fused reference ends before the next explicitly printed field', async () => {
  const documents = ['Invoice: CR 1234/5678 —Date: 27/11/2026', 'Invoice: CR 1234/5678 Print Date: 28/11/2026'];
  const document = documentWith(...documents);
  const marks = await literalMarks(document, { date: ['Date'] });
  const start = documents[0].indexOf('Date');
  assert.deepEqual([...marks], [[1, [{ source: 'literal', tag: 'date', start, length: 4 }]]]);
});

test('a printed label is a candidate regardless of the next cell', async () => {
  const label = 'Fecha: 31/12/2011 Hora:';
  const cell = (id, text) => ({ id, kind: 'cell', text });
  const row = (...children) => ({ kind: 'row', children });
  const document = { body: { kind: 'document', children: [
    row(cell(1, label), cell(2, '12:41')),
    row(cell(3, label), cell(4, '12:41 Turno')),
    row(cell(5, label)),
    row(cell(6, '12:41')),
  ] } };
  const marks = await literalMarks(document, { time: ['Hora'] });
  const time = [{ source: 'literal', tag: 'time', start: 18, length: 4 }];
  assert.deepEqual([...marks], [[1, time], [3, time], [5, time]]);
});

test('layout offsets separate printed fields and preserve scalar positions', async () => {
  const text = '🧾 Cashier: USER Time: 12:41';
  const start = [...text.slice(0, text.indexOf('Time'))].length;
  const document = documentWith(text, text, text, 'Print Time: 12:41');
  document.body.children[0].textBreaks = [start];
  document.body.children[1].textBreaks = [start, start];
  document.body.children[2].textBreaks = [start, [...text].length];
  const marks = await markDocument(document, {
    literal: createOcrMarkRecognizer({ time: ['Time'] }),
    whole: {
      outputTags: ['observe'],
      input: 'block',
      initialize: () => (candidate) => {
        assert.equal(candidate.text, document.body.children[candidate.nodeId - 1].text);
        return [];
      },
    },
  });
  assert.deepEqual([...marks], [[1, [{ source: 'literal', tag: 'time', start, length: 4 }]]]);
});

test('layout offsets retain ordinary candidates and require punctuation on additional ones', async () => {
  const document = documentWith('Receipt Date: 27/11/2026', 'note X', 'Clerk: USER Time:');
  document.body.children[0].textBreaks = [8];
  document.body.children[1].textBreaks = [5];
  document.body.children[2].textBreaks = [12];
  const marks = await literalMarks(document, { date: ['Receipt Date'], short: ['X'], time: ['Time'] });
  assert.deepEqual([...marks], [
    [1, [{ source: 'literal', tag: 'date', start: 0, length: 12 }]],
    [3, [{ source: 'literal', tag: 'time', start: 12, length: 4 }]],
  ]);
});

test('paired headers expose only separately spaced labels above structured values', async () => {
  const text = 'Dato Tid Butik KS BON NR 10.07.22 18:42:22 94 66 11';
  const document = documentWith(
    text, text, text.replace('18:42:22', '154222'), text.replace('Tid ', 'Tid\n'),
  );
  for (const [index, node] of document.body.children.entries()) {
    node.textBreaks = index === 1 ? [5, 9] : [5, 9, 43];
  }
  const marks = await literalMarks(document, { date: ['Dato'], time: ['Tid'] });
  assert.deepEqual([...marks], [[1, [
    { source: 'literal', tag: 'date', start: 0, length: 4 },
    { source: 'literal', tag: 'time', start: 5, length: 3 },
  ]]]);
});

test('a spaced slash before a value exposes the label and preserves the reference', async () => {
  const document = documentWith(
    'Kuitti nro: 13041 / Ostopäivä 27.03.2023',
    '🧾 Kuitti nro: 13041 / Ostopäivä 27.03.2023',
    'Kuitti nro: X13041 / Ostopäivä 27.03.2023',
    'Kuitti nro: 13041/Ostopäivä 27.03.2023',
  );
  const marks = await literalMarks(document, { date: ['Ostopäivä'], ref: ['Kuitti nro'] });
  assert.deepEqual(marks.get(1), [
    { source: 'literal', tag: 'ref', start: 0, length: 10 },
    { source: 'literal', tag: 'date', start: 20, length: 9 },
  ]);
  assert.deepEqual(marks.get(2).filter(({ tag }) => tag === 'date'), [
    { source: 'literal', tag: 'date', start: 22, length: 9 },
  ]);
  assert.ok(![3, 4].some(id => (marks.get(id) ?? []).some(({ tag }) => tag === 'date')));
});

test('joined equals fields and a separate quantity expose only the printed label spans', async () => {
  const document = documentWith(
    '🧾\nEkstra = Totalt =',
    'x = Totalt =',
    'Ekstra =\nTotalt =',
    '２ Total (Iva incluido)',
    '２ Total (Iva incluido)',
    '２ Total (Iva incluido)',
    '２ Total (Iva incluido)\nOtro',
  );
  for (const index of [3, 4, 5, 6]) document.body.children[index].textBreaks = [2];
  for (const index of [3, 5, 6]) document.body.children[index].kind = 'cell';
  document.body.children[5].textBreaks = [2, 2];
  const aliases = ['Totalt', 'Total (Iva incluido)'];
  const marks = await markDocument(document, {
    literal: {
      outputTags: ['total'],
      initialize: () => ({ text }) => aliases.includes(text) ? [{ tag: 'total' }] : [],
    },
  });
  assert.deepEqual([...marks], [
    [1, [{ source: 'literal', tag: 'total', start: 11, length: 6 }]],
    [4, [{ source: 'literal', tag: 'total', start: 2, length: 20 }]],
  ]);
});

test('a separated quantity cannot produce an overlapping mark for the same label', async () => {
  const document = documentWith('2 Total', '2 Total', '2 Total');
  for (const node of document.body.children) node.kind = 'cell';
  document.body.children[0].textBreaks = [2];
  document.body.children[2].textBreaks = [2, 2];
  const marks = await literalMarks(document, { total: ['2 Total', 'Total'] });
  assert.deepEqual([...marks], [
    [1, [{ source: 'literal', tag: 'total', start: 2, length: 5 }]],
    [2, [{ source: 'literal', tag: 'total', start: 0, length: 7 }]],
    [3, [{ source: 'literal', tag: 'total', start: 0, length: 7 }]],
  ]);
});

test('invalid mark options and plugin results fail visibly', async () => {
  const document = documentWith('Tax');
  assert.throws(() => createOcrMarkRecognizer({ 'tax\n': ['Tax'] }), /invalid mark definition/);
  assert.throws(() => createOcrMarkRecognizer({ tax: Array(1) }), /invalid mark definition/);
  await assert.rejects(prepareMarks({}), /at least one named mark recognizer/);
  const badTag = {
    outputTags: ['tax'],
    initialize: () => () => [{ tag: 'other' }],
  };
  const badScore = {
    outputTags: ['tax'],
    initialize: () => () => [{ tag: 'tax', confidence: 1.5 }],
  };
  await assert.rejects(markDocument(document, {
    badTag, other: createOcrMarkRecognizer({ other: ['Other'] }),
  }), /undeclared tag/);
  await assert.rejects(markDocument(document, { badScore }), /confidence/);
  await assert.rejects(prepareMarks({ 'bad name': badTag }), /invalid mark recognizer/);
  await assert.rejects(prepareMarks({ missingTags: { initialize: () => () => [] } }), /outputTags/);
  await assert.rejects(prepareMarks({ emptyTags: { ...badTag, outputTags: [] } }), /outputTags/);
  await assert.rejects(prepareMarks({
    ambiguous: { ...badTag, input: 'document' },
  }), /input must be label or block/);
  await assert.rejects(markDocument(document, {
    badSpan: { outputTags: ['tax'], input: 'block', initialize: () => () => [{ tag: 'tax', span: { start: 2, length: 2 } }] },
  }), /span outside its candidate/);
});

test('standalone annotation refreshes selected sources and preserves the saved Model', async () => {
  const document = { emon: '1.2', profile: 'thermal-receipt', ...documentWith('Tax') };
  const recognizer = createOcrMarkRecognizer({ tax: ['Tax'] });
  const first = await annotate(document, { recognizers: { literal: recognizer, review: recognizer } });
  assert.equal(first.emon, '1.3');
  assert.equal(document.body.children[0].marks, undefined);
  const same = await annotate(first, { recognizers: { review: recognizer } });
  assert.deepEqual(same, first);
  const changed = await annotate(first, { recognizers: { review: createOcrMarkRecognizer({ tax: ['VAT'] }) } });
  assert.deepEqual(changed.body.children[0].marks, [
    { tag: 'tax', source: 'literal', start: 0, length: 3 },
  ]);
  assert.equal(first.body.children[0].marks.length, 2);
});

test('a live annotation pass retains marks on document furniture', async () => {
  const original = { emon: '1.3', ...documentWith('Tax') };
  const footerMark = { tag: 'tax', source: 'financial', start: 0, length: 3 };
  original.furniture = [{ id: 2, role: 'footer', children: [
    { id: 3, kind: 'paragraph', text: 'Tax', marks: [footerMark] },
  ] }];
  const live = { object: () => original, withMarks: (marks) => marks };
  const marks = await annotate(live, {
    recognizers: { financial: createOcrMarkRecognizer({ tax: ['VAT'] }) },
  });
  assert.deepEqual([...marks], [[3, [footerMark]]]);
});

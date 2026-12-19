import { deepEqual, throws } from 'node:assert/strict';
import { test } from 'node:test';
import { annotate } from '../../release/pkg/marks/index.js';
import { createFinancialEmbeddingRecognizer } from '../../release/pkg/financial-marks/embedding-recognizer.js';

const vectors = {
  'Amount Due': [1, 0],
  'Payable balance': [0.8, 0.6],
  'Total': [0.96, 0.28],
  'Subtotal': [0.6, 0.8],
};
const embedding = {
  vectors: text => vectors[text],
  cosine: (candidate, term) => candidate.reduce((sum, value, i) => sum + value * term[i], 0),
};
const term = (text, minCosine) => ({ text, minCosine });
// a recognition carries the nearest include term's cosine as `confidence` and that term's text as `term`
const rounded = (marks) => marks.map(({ tag, confidence, term }) => ({ tag, confidence: Math.round(confidence * 1000) / 1000, term }));

test('one label can emit multiple independently configured tags', async () => {
  const recognizer = createFinancialEmbeddingRecognizer(embedding, {
    mark: {
      'receipt/total': { include: [term('Subtotal', 0.9), term('Amount Due', 0.96)] },
      payable: { include: [term('Payable balance', 0.92)] },
      strict: { include: [term('Payable balance', 0.95)] },
    },
  });
  deepEqual(recognizer.outputTags, ['receipt/total', 'payable', 'strict']);
  deepEqual(rounded(recognizer.initialize()({ text: 'Total' })), [
    { tag: 'receipt/total', confidence: 0.96, term: 'Amount Due' },
    { tag: 'payable', confidence: 0.936, term: 'Payable balance' },
  ]);
  deepEqual(recognizer.initialize()({ text: '1234' }), []);
  const original = {
    emon: '1.2',
    body: { kind: 'document', id: 0, children: [{ kind: 'paragraph', id: 1, text: 'Total: 46.80' }] },
  };
  const marked = await annotate(original, { recognizers: { financial: recognizer } });
  deepEqual(marked.body.children[0].marks, [
    { tag: 'receipt/total', source: 'financial', start: 0, length: 5, confidence: 0.96, term: 'Amount Due' },
    { tag: 'payable', source: 'financial', start: 0, length: 5, confidence: 0.936, term: 'Payable balance' },
  ]);
  deepEqual(original.body.children[0].marks, undefined);
});

test('any matching exclude term vetoes only its own tag, including at its cutoff', () => {
  const recognize = createFinancialEmbeddingRecognizer(embedding, {
    mark: {
      broad: { include: [term('Amount Due', 0.9)] },
      narrow: {
        include: [term('Amount Due', 0.9)],
        exclude: [term('Subtotal', 0.85), term('Amount Due', 0.99)],
      },
      vetoed: {
        include: [term('Amount Due', 0.9)],
        exclude: [term('Subtotal', 0.85), term('Amount Due', 0.96)],
      },
      alsoVetoed: {
        include: [term('Amount Due', 0.9)],
        exclude: [term('Subtotal', 0.75), term('Payable balance', 0.99)],
      },
    },
  }).initialize();
  deepEqual(recognize({ text: 'Total' }).map(({ tag }) => tag), ['broad', 'narrow']);
  deepEqual(recognize({ text: 'Subtotal' }), []);
});

test('invalid and unembeddable terms fail at construction', () => {
  const configure = (include, exclude) =>
    createFinancialEmbeddingRecognizer(embedding, { mark: { total: { include, exclude } } });
  throws(() => configure([]), /total include/);
  throws(() => configure([term('Total')]), /cosine cutoff/);
  throws(() => configure([term('Total', 0.8)], [term('Subtotal', 2)]), /cosine cutoff/);
  throws(() => configure([term('Total', 0.8)], [term('', 0.9)]), /term text/);
  throws(() => configure([term('1234', 0.8)]), /Cannot embed/);
});

test('candidate text gets the same tags across headings and nearby values', async () => {
  const recognize = createFinancialEmbeddingRecognizer(embedding, {
    mark: {
      first: { include: [term('Total', 0.9)] },
      second: { include: [term('Amount Due', 0.9)] },
    },
  });
  const children = [
    { kind: 'heading', id: 1, level: 2, text: 'Total' },
    { kind: 'paragraph', id: 2, text: 'Total: 25.50' },
    { kind: 'paragraph', id: 3, text: 'Total: 20:35' },
    { kind: 'paragraph', id: 4, text: 'Total: 82971045' },
  ];
  const result = await annotate({ emon: '1.2', body: { kind: 'document', id: 0, children } }, {
    recognizers: { financial: recognize },
  });
  deepEqual(result.body.children.map(node => node.marks.map(({ tag, start, length }) =>
    ({ tag, start, length }))), children.map(() => [
    { tag: 'first', start: 0, length: 5 }, { tag: 'second', start: 0, length: 5 },
  ]));
});

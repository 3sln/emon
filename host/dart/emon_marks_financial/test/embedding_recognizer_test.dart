import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:emon_marks/emon_marks.dart';
import 'package:emon_marks_financial/emon_marks_financial.dart';
import 'package:test/test.dart';

FinancialEmbedding _projection({bool unitBias = false}) {
  final weights = unitBias
      ? Uint8List(16)
      : Uint8List.fromList([for (var i = 0; i < 64; i++) (i * 53 + 191) % 256]);
  return loadFinancialEmbedding(
    manifest: {
      'format': 'emon-label-embedding/1',
      'model': 'projection-fixture',
      'buckets': 16,
      'dimensions': unitBias ? 1 : 4,
      'weight_scale': 0.017,
      if (unitBias) 'bias': [1],
      'weights_sha256': sha256.convert(weights).toString(),
    },
    weights: weights,
  );
}

FinancialEmbeddingTerm _term(String text, double cutoff) =>
    FinancialEmbeddingTerm(text: text, minCosine: cutoff);

ModelJson _document(List<ModelJson> children) => {
  'emon': '1.2',
  'body': {'id': 0, 'kind': 'document', 'children': children},
};

ModelJson _block(int id, String text, {String kind = 'paragraph'}) => {
  'id': id,
  'kind': kind,
  if (kind == 'heading') 'level': 2,
  'text': text,
};

List<ModelJson> _children(ModelJson document) =>
    ((document['body'] as ModelJson)['children'] as List).cast<ModelJson>();

void main() {
  test('emits all applicable tags using only the candidate label', () async {
    final primary = [_term('Subtotal', 0.9), _term('Total', 0.9)];
    final mark = {
      'receipt/total': FinancialEmbeddingRule(include: primary),
      'payable': FinancialEmbeddingRule(include: [_term('Amount Due', 0.58)]),
      'strict': FinancialEmbeddingRule(include: [_term('Amount Due', 0.6)]),
      'vetoed': FinancialEmbeddingRule(
        include: [_term('Total', 0.9)],
        exclude: [_term('Payment', 0.99), _term('Tax', 0.56)],
      ),
      'narrow': FinancialEmbeddingRule(
        include: [_term('Total', 0.9)],
        exclude: [_term('Payment', 0.99), _term('Tax', 0.59)],
      ),
    };
    final recognizer = createFinancialEmbeddingRecognizer(
      _projection(),
      mark: mark,
    );
    expect(recognizer.outputTags.toList(), [
      'receipt/total',
      'payable',
      'strict',
      'vetoed',
      'narrow',
    ]);
    mark.clear();
    primary.clear();

    final original = _document([
      _block(1, 'Total', kind: 'heading'),
      _block(2, 'Total: 46.80'),
      _block(3, 'Total: 20:35'),
      _block(4, 'Total: 82971045'),
      _block(5, 'Subtotal'),
      _block(6, '🧾'),
    ]);
    final annotated = await MarkAnnotator(
      recognizers: {'financial': recognizer},
    ).annotateModelJson(original);
    expect(annotated['emon'], '1.6');
    final nodes = _children(annotated);
    for (final node in nodes.take(4)) {
      expect(node['marks'], [
        for (final tag in ['receipt/total', 'payable', 'narrow'])
          {
            'tag': tag,
            'source': 'financial',
            'start': 0,
            'length': 5,
            'confidence': tag == 'payable' ? 0.5910963509231806 : 1.0,
            'term': tag == 'payable' ? 'Amount Due' : 'Total',
          },
      ]);
    }
    expect(nodes[4]['marks'], [
      {
        'tag': 'receipt/total',
        'source': 'financial',
        'start': 0,
        'length': 8,
        'confidence': 1.0,
        'term': 'Subtotal',
      },
    ]);
    expect(nodes[5]['marks'], isNull);
    expect(
      _children(original).every((node) => !node.containsKey('marks')),
      true,
    );
  });

  test('include and exclude both match their exact cosine cutoff', () async {
    // A one-axis bias maps every nonempty projection to exactly [1].
    final recognizer = createFinancialEmbeddingRecognizer(
      _projection(unitBias: true),
      mark: {
        'included': FinancialEmbeddingRule(include: [_term('Total', 1)]),
        'vetoed': FinancialEmbeddingRule(
          include: [_term('Total', 1)],
          exclude: [_term('Subtotal', 1)],
        ),
      },
    );
    final annotated = await MarkAnnotator(
      recognizers: {'financial': recognizer},
    ).annotateModelJson(_document([_block(1, 'Amount Due')]));
    expect(_children(annotated).single['marks'], [
      {
        'tag': 'included',
        'source': 'financial',
        'start': 0,
        'length': 10,
        'confidence': 1.0,
        'term': 'Total',
      },
    ]);
  });

  test('validates configuration and every term when constructed', () {
    final embedding = _projection();
    final include = [_term('Total', 0.9)];
    final invalid = [
      <String, FinancialEmbeddingRule>{},
      {'bad\n': FinancialEmbeddingRule(include: include)},
      {'total': const FinancialEmbeddingRule(include: [])},
      for (final cutoff in [double.nan, double.infinity, -1.1, 1.1])
        {
          'total': FinancialEmbeddingRule(
            include: include,
            exclude: [_term('Subtotal', cutoff)],
          ),
        },
      for (final text in ['', '  ', '🧾', 'a' * 121])
        {
          'total': FinancialEmbeddingRule(
            include: include,
            exclude: [_term(text, 0.9)],
          ),
        },
    ];
    for (final mark in invalid) {
      expect(
        () => createFinancialEmbeddingRecognizer(embedding, mark: mark),
        throwsArgumentError,
      );
    }
  });
}

import 'dart:convert';
import 'dart:typed_data';

import 'package:emon_marks/emon_marks.dart';
import 'package:emon_marks/label_kernel.dart' show labelDigest;
import 'package:test/test.dart';

import 'support/classifier_model.dart';
import 'support/classifier_reference.dart';

const manifest = <String, Object?>{
  'buckets': 8,
  'roles': ['unknown', 'payable_total', 'tax'],
  'bias': [0.2, -0.1, 0.3],
  'weight_scale': 0.013,
  'sha256': 'bb9088087ca29d9835198535aa3e8e6288c0fa0690b901a1736d6837a94a61f3',
};
Uint8List fixture() =>
    Uint8List.fromList([for (var i = 0; i < 24; i++) (i * 53 + 191) % 256]);

void main() {
  test('BLAKE2s-32 matches single- and multi-block reference digests', () {
    for (final (input, expected) in [
      ('', 1188227382),
      ('Total', 900183289),
      ('a' * 64, 186755839),
      ('a' * 65, 2396155345),
    ]) {
      expect(labelDigest(utf8.encode(input)), expected);
    }
  });

  test(
    'the Dart scorer agrees with the independently pinned model fixtures',
    () {
      final weights = fixture();
      final model = LabelModel.load(manifest, weights);
      weights.fillRange(0, weights.length, 0);
      expect(() => LabelModel.load(manifest, weights), throwsFormatException);
      for (final (text, expected) in [
        (
          'Total',
          [0.7871840171174231, 0.04806056767678067, 0.16475541520579612],
        ),
        (
          'Samlet beløb',
          [0.7040926366932252, 0.043491770025995566, 0.2524155932807793],
        ),
        (
          'Att betala',
          [0.4425808143216439, 0.06829174079183722, 0.48912744488651894],
        ),
        (
          'YHTEENSÄ',
          [0.12270216261532439, 0.5574385473816027, 0.31985929000307295],
        ),
        (
          'TOTAL A PAGAR',
          [0.5342328828111885, 0.24306571868146765, 0.2227013985073439],
        ),
        (
          'KAẞENBON',
          [0.4677629076220764, 0.049046306050258094, 0.48319078632766554],
        ),
        ('合　計', [0.2693750630563864, 0.6699986959976102, 0.060626240946003336]),
        (
          '𠀀 𠀀',
          [0.16944659433793052, 0.056647585271913665, 0.7739058203901559],
        ),
      ]) {
        expect(model.score(text), [
          for (final score in expected) closeTo(score, 1e-12),
        ], reason: text);
      }
      expect(model.score('🧾'), isNull);
    },
  );

  test(
    'the financial model plugs into the standalone Dart annotation pass',
    () async {
      final pack = <String, Object?>{
        'format': 'emon-financial-label-pack/1',
        'model': 'fixture-v1',
        'heads': {
          'financial_roles': {
            'offset': 0,
            'length': 24,
            'model': {
              ...manifest,
              'payable_min_probability': 0.5,
              'payable_min_margin': 0.2,
            },
          },
        },
      };
      final recognizer = loadFinancialMarkPack(
        manifest: pack,
        weights: fixture(),
        mark: {
          'total': ['YHTEENSÄ'],
        },
      );
      expect(
        () => loadFinancialMarkPack(
          manifest: pack,
          weights: Uint8List(25),
          roleTags: {'payable_total': 'total'},
        ),
        throwsFormatException,
      );
      final annotator = MarkAnnotator(recognizers: {'financial': recognizer});
      final children = <ModelJson>[
        {'id': 1, 'kind': 'paragraph', 'text': '合計：5.00'},
        {'id': 2, 'kind': 'paragraph', 'text': '14:35'},
      ];
      final document = <String, Object?>{
        'emon': '1.2',
        'body': {'id': 0, 'kind': 'document', 'children': children},
      };
      final result = await annotator.annotateModelJson(document);
      final annotated = (result['body'] as ModelJson)['children'] as List;
      expect((annotated[0] as ModelJson)['marks'], [
        {'tag': 'total', 'source': 'financial', 'start': 0, 'length': 2},
      ]);
      expect((annotated[1] as ModelJson)['marks'], isNull);
      expect(children[0]['marks'], isNull);
    },
  );

  test(
    'role mapping is explicit and scoped to the financial recognizer',
    () async {
      final head = FinancialHead(
        manifest: {
          ...manifest,
          'payable_min_probability': 0.5,
          'payable_min_margin': 0.2,
        },
        weights: fixture(),
      );
      final roleTags = {'payable_total': 'amount_due'};
      final financial = createFinancialMarkRecognizer(
        payable: head,
        roleTags: roleTags,
      );
      roleTags['payable_total'] = 'modified';
      expect(financial.outputTags, {'amount_due'});
      expect(
        () => financial.outputTags.add('modified'),
        throwsUnsupportedError,
      );
      final annotator = MarkAnnotator(
        recognizers: {
          'financial': financial,
          'literal': MarkRecognizer(
            outputTags: const {'store'},
            initialize: (_) =>
                (candidate) => [
                  if (candidate.text == 'Store')
                    const MarkRecognition(tag: 'store'),
                ],
          ),
        },
      );
      final children = <ModelJson>[
        {'id': 1, 'kind': 'paragraph', 'text': '合計：5.00'},
        {'id': 2, 'kind': 'paragraph', 'text': 'Store: Example'},
      ];
      final result = await annotator.annotateModelJson({
        'emon': '1.3',
        'body': {'id': 0, 'kind': 'document', 'children': children},
      });
      final annotated = (result['body'] as ModelJson)['children'] as List;
      expect((annotated[0] as ModelJson)['marks'], [
        {'tag': 'amount_due', 'source': 'financial', 'start': 0, 'length': 2},
      ]);
      expect((annotated[1] as ModelJson)['marks'], [
        {'tag': 'store', 'source': 'literal', 'start': 0, 'length': 5},
      ]);
      expect(
        () => createFinancialMarkRecognizer(
          payable: head,
          roleTags: {'tax': 'vat'},
        ),
        throwsArgumentError,
      );
      expect(
        () => createFinancialMarkRecognizer(payable: head),
        throwsArgumentError,
      );
      expect(
        () => createFinancialMarkRecognizer(
          payable: head,
          mark: {
            'total': ['Total'],
          },
          roleTags: roleTags,
        ),
        throwsArgumentError,
      );
    },
  );
}

import 'dart:convert';
import 'dart:io';

import 'package:emon_marks/emon_marks.dart';
import 'package:test/test.dart';

ModelJson receipt() =>
    jsonDecode(File('test/fixtures/receipt.json').readAsStringSync())
        as ModelJson;

ModelJson block(ModelJson model, int index) =>
    ((model['body'] as ModelJson)['children'] as List)[index] as ModelJson;

String scalarSpan(String text, ModelJson span) {
  final start = span['start'] as int;
  return String.fromCharCodes(
    text.runes.skip(start).take(span['length'] as int),
  );
}

void main() {
  test('a recognizer cannot borrow another source’s output tag', () async {
    final declarations = {'date'};
    final provider = MarkRecognizer(
      outputTags: declarations,
      initialize: (_) =>
          (_) => const [MarkRecognition(tag: 'time')],
    );
    declarations.add('time');
    expect(provider.outputTags, {'date'});
    expect(() => provider.outputTags.add('time'), throwsUnsupportedError);
    final annotator = MarkAnnotator(
      recognizers: {
        'first': provider,
        'second': MarkRecognizer(
          outputTags: const {'time'},
          initialize: (_) =>
              (_) => const <MarkRecognition>[],
        ),
      },
    );
    await expectLater(
      annotator.annotateModelJson(receipt()),
      throwsArgumentError,
    );
  });

  test('label candidates exclude structured numeric runs', () async {
    final document = receipt();
    (document['body'] as ModelJson)['children'] = [
      {'id': 1, 'kind': 'paragraph', 'text': 'Hora: 14:35'},
      {'id': 2, 'kind': 'paragraph', 'text': 'Clerk: USER Hora: 14:35'},
      {'id': 3, 'kind': 'paragraph', 'text': '14:35'},
    ];
    final seen = <String>[];
    final annotator = MarkAnnotator(
      recognizers: {
        'labels': MarkRecognizer(
          outputTags: const {'time'},
          initialize: (_) => (MarkCandidate candidate) {
            seen.add(candidate.text);
            return <MarkRecognition>[];
          },
        ),
      },
    );
    await annotator.annotateModelJson(document);
    expect(seen, ['Hora', 'Clerk', 'USER Hora']);
  });

  test(
    'a spaced dash separates a label before a structured numeric run',
    () async {
      final document = receipt();
      const texts = [
        '🧾\r\nKl. — 19:53',
        'Atención\t–\t2026/02/01',
        'Sales — East 19:53',
        'Label —',
        'Label— 19:53',
        'Label —19:53',
        'Label —: 19:53',
        'Label — 49.50',
      ];
      (document['body'] as ModelJson)['children'] = [
        for (final (index, text) in texts.indexed)
          {'id': index + 1, 'kind': 'paragraph', 'text': text},
      ];
      final seen = <(int, String, int, int)>[];
      final annotator = MarkAnnotator(
        recognizers: {
          'trace': MarkRecognizer(
            outputTags: const {'trace'},
            initialize: (_) => (MarkCandidate candidate) {
              seen.add((
                candidate.nodeId,
                candidate.text,
                candidate.start,
                candidate.length,
              ));
              return const <MarkRecognition>[];
            },
          ),
        },
      );
      await annotator.annotateModelJson(document);
      expect(seen, [
        (1, 'Kl.', 3, 3),
        (2, 'Atención', 0, 8),
        (3, 'Sales', 0, 5),
        (3, 'East', 8, 4),
        (4, 'Label', 0, 5),
        (5, 'Label', 0, 5),
        (6, 'Label', 0, 5),
        (7, 'Label', 0, 5),
        (8, 'Label', 0, 5),
      ]);
    },
  );

  test(
    'a reference before a time or date leaves the printed label intact',
    () async {
      final document = receipt();
      final body = document['body'] as ModelJson;
      const fused = 'Invoice: CR 1234/5678 —Date: 27/11/2026';
      body['children'] = [
        {'id': 1, 'kind': 'paragraph', 'text': fused},
        {
          'id': 2,
          'kind': 'paragraph',
          'text': 'Invoice: CR 1234/5678 Print Date: 28/11/2026',
        },
      ];
      const aliases = {
        'date': ['Date'],
      };
      final annotator = MarkAnnotator(
        recognizers: {
          'labels': MarkRecognizer(
            outputTags: aliases.keys,
            initialize: (_) =>
                (candidate) => <MarkRecognition>[
                  if (aliases['date']!.contains(candidate.text))
                    const MarkRecognition(tag: 'date'),
                ],
          ),
        },
      );
      final marked = await annotator.annotateModelJson(document);
      final marks = (block(marked, 0)['marks'] as List).cast<ModelJson>();
      expect(marks, hasLength(1));
      expect(scalarSpan(fused, marks.single), 'Date');
      expect(block(marked, 1), isNot(contains('marks')));
    },
  );

  test('a printed label is a candidate regardless of the next cell', () async {
    const label = 'Fecha: 31/12/2011 Hora:';
    ModelJson cell(int id, String text) => {
      'id': id,
      'kind': 'cell',
      'text': text,
    };
    ModelJson row(List<ModelJson> cells) => {'kind': 'row', 'children': cells};
    final document = receipt();
    (document['body'] as ModelJson)['children'] = [
      row([cell(1, label), cell(2, '12:41')]),
      row([cell(3, label), cell(4, '12:41 Turno')]),
      row([cell(5, label)]),
      row([cell(6, '12:41')]),
    ];
    final seen = <int>[];
    final annotator = MarkAnnotator(
      recognizers: {
        'temporal': MarkRecognizer(
          outputTags: const {'time'},
          initialize: (_) => (candidate) {
            if (candidate.text != 'Hora') {
              return <MarkRecognition>[];
            }
            seen.add(candidate.nodeId);
            return const [MarkRecognition(tag: 'time')];
          },
        ),
      },
    );
    final marked = await annotator.annotateModelJson(document);
    final first = (block(marked, 0)['children'] as List).first as ModelJson;
    final marks = (first['marks'] as List).cast<ModelJson>();
    expect(seen, [1, 3, 5]);
    expect(scalarSpan(label, marks.single), 'Hora');
  });

  test('a definition list offers its terms and definitions', () async {
    final document = receipt();
    (document['body'] as ModelJson)['children'] = [
      {
        'kind': 'deflist',
        'children': [
          {'id': 1, 'kind': 'term', 'text': 'Hora:'},
          {'id': 2, 'kind': 'definition', 'text': 'Turno'},
        ],
      },
    ];
    final seen = <(int, String)>[];
    final annotator = MarkAnnotator(
      recognizers: {
        'temporal': MarkRecognizer(
          outputTags: const {'time'},
          initialize: (_) => (candidate) {
            seen.add((candidate.nodeId, candidate.text));
            return <MarkRecognition>[];
          },
        ),
      },
    );
    await annotator.annotateModelJson(document);
    expect(seen, [(1, 'Hora'), (2, 'Turno')]);
  });

  test('a table of contents offers its entries', () async {
    final document = receipt();
    (document['body'] as ModelJson)['children'] = [
      {
        'kind': 'toc',
        'children': [
          {'id': 1, 'kind': 'entry', 'level': 1, 'label': '3', 'text': 'Taxes'},
        ],
      },
    ];
    final seen = <(int, String)>[];
    final annotator = MarkAnnotator(
      recognizers: {
        'temporal': MarkRecognizer(
          outputTags: const {'time'},
          initialize: (_) => (candidate) {
            seen.add((candidate.nodeId, candidate.text));
            return <MarkRecognition>[];
          },
        ),
      },
    );
    await annotator.annotateModelJson(document);
    expect(seen, [(1, 'Taxes')]);
  });

  test(
    'layout offsets separate fields and preserve original scalar positions',
    () async {
      const text = '🧾 Cashier: USER Time: 12:41';
      final start = text.substring(0, text.indexOf('Time')).runes.length;
      final model = receipt();
      (model['body'] as ModelJson)['children'] = [
        {
          'id': 1,
          'kind': 'paragraph',
          'text': text,
          'textBreaks': [start],
        },
        {
          'id': 2,
          'kind': 'paragraph',
          'text': text,
          'textBreaks': [start, start],
        },
        {'id': 3, 'kind': 'paragraph', 'text': 'Print Time: 12:41'},
      ];
      const aliases = {
        'time': ['Time'],
      };
      final result = await MarkAnnotator(
        recognizers: {
          'labels': MarkRecognizer(
            outputTags: aliases.keys,
            initialize: (_) => (MarkCandidate candidate) {
              return aliases['time']!.contains(candidate.text)
                  ? const [MarkRecognition(tag: 'time')]
                  : const <MarkRecognition>[];
            },
          ),
        },
      ).annotateModelJson(model);
      final marks = (block(result, 0)['marks'] as List).cast<ModelJson>();
      expect(scalarSpan(text, marks.single), 'Time');
      expect(marks.single['start'], start);
      expect(block(result, 1)['marks'], isNull);
      expect(block(result, 2)['marks'], isNull);
      expect(block(result, 0)['text'], text);
    },
  );

  test('paired headers expose separately spaced labels', () async {
    const text = 'Dato Tid Butik KS BON NR 10.07.22 18:42:22 94 66 11';
    final model = receipt();
    final texts = [
      text,
      text,
      text.replaceFirst('18:42:22', '154222'),
      text.replaceFirst('Tid ', 'Tid\n'),
    ];
    (model['body'] as ModelJson)['children'] = [
      for (final (index, value) in texts.indexed)
        {
          'id': index + 1,
          'kind': 'paragraph',
          'text': value,
          'textBreaks': index == 1 ? [5, 9] : [5, 9, 43],
        },
    ];
    const aliases = {
      'date': ['Dato'],
      'time': ['Tid'],
    };
    final result = await MarkAnnotator(
      recognizers: {
        'labels': MarkRecognizer(
          outputTags: aliases.keys,
          initialize: (_) =>
              (MarkCandidate candidate) => [
                for (final entry in aliases.entries)
                  if (entry.value.contains(candidate.text))
                    MarkRecognition(tag: entry.key),
              ],
        ),
      },
    ).annotateModelJson(model);
    final marks = (block(result, 0)['marks'] as List).cast<ModelJson>();
    expect(marks.map((mark) => scalarSpan(text, mark)), ['Dato', 'Tid']);
    expect(marks.map((mark) => mark['start']), [0, 5]);
    for (var index = 1; index < texts.length; index++) {
      final marks = (block(result, index)['marks'] as List).cast<ModelJson>();
      expect(marks.map((mark) => mark['start']), [0, 5]);
    }
  });

  test('a spaced slash before a value preserves both printed labels', () async {
    final model = receipt();
    final texts = [
      'Kuitti nro: 13041 / Ostopäivä 27.03.2023',
      '🧾 Kuitti nro: 13041 / Ostopäivä 27.03.2023',
      'Kuitti nro: X13041 / Ostopäivä 27.03.2023',
      'Kuitti nro: 13041/Ostopäivä 27.03.2023',
    ];
    (model['body'] as ModelJson)['children'] = [
      for (final (index, text) in texts.indexed)
        {'id': index + 1, 'kind': 'paragraph', 'text': text},
    ];
    const aliases = {
      'date': ['Ostopäivä'],
      'ref': ['Kuitti nro'],
    };
    final result = await MarkAnnotator(
      recognizers: {
        'labels': MarkRecognizer(
          outputTags: aliases.keys,
          initialize: (_) =>
              (MarkCandidate candidate) => [
                for (final entry in aliases.entries)
                  if (entry.value.contains(candidate.text))
                    MarkRecognition(tag: entry.key),
              ],
        ),
      },
    ).annotateModelJson(model);
    final first = (block(result, 0)['marks'] as List).cast<ModelJson>();
    expect(first.map((mark) => scalarSpan(texts[0], mark)), [
      'Kuitti nro',
      'Ostopäivä',
    ]);
    for (var index = 1; index < texts.length; index++) {
      final dates = (block(result, index)['marks'] as List? ?? [])
          .cast<ModelJson>()
          .where((mark) => mark['tag'] == 'date');
      expect(dates.map((mark) => mark['start']), switch (index) {
        1 => [22],
        3 => [18],
        _ => isEmpty,
      });
    }
  });

  test('joined fields and a separate quantity retain scalar spans', () async {
    final receiptModel = receipt();
    const key = '２ Total (Iva incluido)';
    (receiptModel['body'] as ModelJson)['children'] = [
      {'id': 1, 'kind': 'paragraph', 'text': '🧾\nEkstra = Totalt ='},
      {'id': 2, 'kind': 'paragraph', 'text': 'x = Totalt ='},
      {'id': 3, 'kind': 'paragraph', 'text': 'Ekstra =\nTotalt ='},
      {
        'id': 4,
        'kind': 'cell',
        'text': key,
        'textBreaks': [2],
      },
      {
        'id': 5,
        'kind': 'paragraph',
        'text': key,
        'textBreaks': [2],
      },
      {
        'id': 6,
        'kind': 'cell',
        'text': key,
        'textBreaks': [2, 2],
      },
      {
        'id': 7,
        'kind': 'cell',
        'text': '$key\nOtro',
        'textBreaks': [2],
      },
    ];
    const aliases = {
      'total': ['Totalt', 'Total (Iva incluido)'],
    };
    final marked = await MarkAnnotator(
      recognizers: {
        'literal': MarkRecognizer(
          outputTags: aliases.keys,
          initialize: (_) =>
              (candidate) => [
                if (aliases['total']!.contains(candidate.text))
                  const MarkRecognition(tag: 'total'),
              ],
        ),
      },
    ).annotateModelJson(receiptModel);
    for (final (index, start, expected) in [
      (0, 11, 'Totalt'),
      (1, 4, 'Totalt'),
      (2, 9, 'Totalt'),
      for (final index in [3, 4, 5, 6]) (index, 2, 'Total (Iva incluido)'),
    ]) {
      final node = block(marked, index);
      final mark = (node['marks'] as List).single as ModelJson;
      expect(mark['start'], start);
      expect(scalarSpan(node['text'] as String, mark), expected);
    }
  });

  test('a separated quantity cannot add an overlapping mark', () async {
    final doc = receipt();
    (doc['body'] as ModelJson)['children'] = [
      {
        'id': 1,
        'kind': 'cell',
        'text': '2 Total',
        'textBreaks': [2],
      },
      {'id': 2, 'kind': 'cell', 'text': '2 Total'},
      {
        'id': 3,
        'kind': 'cell',
        'text': '2 Total',
        'textBreaks': [2, 2],
      },
    ];
    const aliases = {
      'total': ['2 Total', 'Total'],
    };
    final marked = await MarkAnnotator(
      recognizers: {
        'literal': MarkRecognizer(
          outputTags: aliases.keys,
          initialize: (_) =>
              (candidate) => [
                if (aliases['total']!.contains(candidate.text))
                  const MarkRecognition(tag: 'total'),
              ],
        ),
      },
    ).annotateModelJson(doc);
    for (final (index, expected) in [
      (0, 'Total'),
      (1, 'Total'),
      (2, 'Total'),
    ]) {
      final node = block(marked, index);
      expect(
        scalarSpan('2 Total', (node['marks'] as List).single as ModelJson),
        expected,
      );
    }
  });

  test(
    'public alias configuration and Unicode labels in parsed receipt JSON',
    () async {
      var initializes = 0;
      final candidates = <MarkCandidate>[];
      const aliases = {
        'date': ['Date'],
        'time': ['Time'],
        'total': ['Grand total'],
      };
      final annotator = MarkAnnotator(
        recognizers: {
          'labels': MarkRecognizer(
            outputTags: aliases.keys,
            initialize: (doc) async {
              initializes++;
              expect(doc['profile'], 'thermal-receipt');
              return (candidate) {
                candidates.add(candidate);
                return [
                  for (final entry in aliases.entries)
                    if (entry.value.contains(candidate.text))
                      MarkRecognition(tag: entry.key),
                ];
              };
            },
          ),
        },
      );

      final original = receipt();
      final marked = await annotator.annotateModelJson(original);
      final paragraph = block(marked, 1);
      final marks = (paragraph['marks'] as List).cast<ModelJson>();
      final text = paragraph['text'] as String;
      expect(initializes, 1);
      expect(marked['emon'], '1.3');
      expect(original['emon'], '1.2');
      expect(block(original, 1)['marks'], hasLength(2));
      expect(block(marked, 2), isNot(contains('marks')));
      expect(
        marks.map(
          (m) => (m['tag'], m['source'], m['start'], scalarSpan(text, m)),
        ),
        [
          ('legacy', 'merchant', 0, '😀'),
          ('date', 'labels', 5, 'Date'),
          ('time', 'labels', 22, 'Time'),
          ('total', 'labels', 36, 'Grand total'),
        ],
      );
      expect(candidates.where((c) => c.nodeId == 2).map((c) => c.path), [
        [1],
        [1],
        [1],
      ]);
      expect(candidates.map((c) => c.profile).toSet(), {'thermal-receipt'});
      expect(await annotator.annotateModelJson(marked), marked);
      expect(initializes, 2);
    },
  );

  test(
    'block recognizers can emit a scalar subspan and abstain on rerun',
    () async {
      var enabled = true;
      final annotator = MarkAnnotator(
        recognizers: {
          'values': MarkRecognizer(
            outputTags: const {'date'},
            input: MarkInput.block,
            initialize: (_) => (candidate) async {
              if (candidate.nodeId != 2 || !enabled) return <MarkRecognition>[];
              const date = MarkRecognition(
                tag: 'date',
                confidence: 0.75,
                span: MarkSpan(start: 11, length: 10),
              );
              return [date, date];
            },
          ),
        },
      );
      final original = receipt();
      final marked = await annotator.annotateModelJson(original);
      final marks = (block(marked, 1)['marks'] as List).cast<ModelJson>();
      expect(marks.map((mark) => mark['source']), [
        'merchant',
        'labels',
        'values',
      ]);
      final mark = marks.last;
      expect(
        scalarSpan(block(marked, 1)['text'] as String, mark),
        '12/05/2026',
      );
      expect(mark['confidence'], 0.75);
      enabled = false;
      final rerun = await annotator.annotateModelJson(marked);
      expect(block(rerun, 1)['marks'], block(original, 1)['marks']);
    },
  );

  test(
    'rejects out-of-bounds spans, unrequested tags and invalid confidence',
    () async {
      final rejected = [
        (const MarkRecognition(tag: 'unrequested'), isA<ArgumentError>()),
        (
          const MarkRecognition(
            tag: 'date',
            span: MarkSpan(start: -1, length: 1),
          ),
          isA<RangeError>(),
        ),
        (
          const MarkRecognition(
            tag: 'date',
            span: MarkSpan(start: 0, length: 100),
          ),
          isA<RangeError>(),
        ),
        (
          const MarkRecognition(tag: 'date', confidence: double.nan),
          isA<RangeError>(),
        ),
      ];
      for (final (recognition, error) in rejected) {
        final annotator = MarkAnnotator(
          recognizers: {
            'labels': MarkRecognizer(
              outputTags: const {'date'},
              initialize: (_) =>
                  (_) => [recognition],
            ),
          },
        );
        await expectLater(
          annotator.annotateModelJson(receipt()),
          throwsA(error),
        );
      }
      expect(
        () => MarkAnnotator(
          recognizers: {
            'labels': MarkRecognizer(
              outputTags: const {'date\n'},
              initialize: (_) =>
                  (_) => <MarkRecognition>[],
            ),
          },
        ),
        throwsArgumentError,
      );
    },
  );
}

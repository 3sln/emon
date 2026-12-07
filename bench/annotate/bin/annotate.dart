import 'dart:convert';
import 'dart:io';
import 'package:crypto/crypto.dart';
import 'package:emon_marks/emon_marks.dart';
import 'package:emon_marks_financial/emon_marks_financial.dart';

Future<void> main(List<String> args) async {
  if (args.length != 3)
    throw ArgumentError('native.json financial-rules.json marked.json');
  final input = await File(args[0]).readAsBytes();
  final configBytes = await File(args[1]).readAsBytes();
  final config = jsonDecode(utf8.decode(configBytes)) as Map<String, dynamic>;
  final load = Stopwatch()..start();
  final embedding = loadBundledFinancialEmbedding();
  final rules = <String, FinancialEmbeddingRule>{};
  for (final entry in (config['mark'] as Map<String, dynamic>).entries) {
    List<FinancialEmbeddingTerm> terms(dynamic xs) => [
      for (final term in (xs as List? ?? []))
        FinancialEmbeddingTerm(
          text: term['text'] as String,
          minCosine: (term['minCosine'] as num).toDouble(),
        ),
    ];
    rules[entry.key] = FinancialEmbeddingRule(
      include: terms(entry.value['include']),
      exclude: terms(entry.value['exclude']),
    );
  }
  final annotator = MarkAnnotator(
    recognizers: {
      config['source'] as String: createFinancialEmbeddingRecognizer(
        embedding,
        mark: rules,
      ),
    },
  );
  load.stop();
  final document = jsonDecode(utf8.decode(input)) as Map<String, Object?>;
  final watch = Stopwatch()..start();
  final result = await annotator.annotateModelJson(document);
  watch.stop();
  final bytes = utf8.encode(jsonEncode(result));
  await File(args[2]).writeAsBytes(bytes);
  final metadata = {
    'sdk': '0.3.0-preview.9',
    'input_sha256': sha256.convert(input).toString(),
    'rules_sha256': sha256.convert(configBytes).toString(),
    'output_sha256': sha256.convert(bytes).toString(),
    'embedding_model': embedding.model,
    'model_and_recognizer_setup_us': load.elapsedMicroseconds,
    'annotation_us': watch.elapsedMicroseconds,
    'scope':
        'Actual optional financial marks pass, outside native conversion timing; no receipt selection.',
  };
  await File(
    args[2] + '.provenance.json',
  ).writeAsString(const JsonEncoder.withIndent('  ').convert(metadata));
  print(jsonEncode(metadata));
}

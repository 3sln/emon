import 'dart:convert';
import 'dart:io';

import 'package:emon_flutter/emon_flutter.dart';
import 'package:flutter/widgets.dart';

final working = Directory('/data/user/0/com.example.emon_jvm_target_probe/files');
final output = Directory('${working.path}/results');

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const Directionality(
    textDirection: TextDirection.ltr,
    child: Center(child: Text('Emon fixture runner')),
  ));
  await output.create(recursive: true);
  try {
    final cases = jsonDecode(await File('${working.path}/cases.json').readAsString())
        as List<dynamic>;
    for (final entry in cases) {
      await runCase(Map<String, dynamic>.from(entry as Map));
    }
    await File('${output.path}/DONE').writeAsString('ok');
  } catch (error, stack) {
    await File('${output.path}/DONE').writeAsString('$error\n$stack');
  }
}

Future<void> runCase(Map<String, dynamic> spec) async {
  final dest = Directory('${output.path}/${spec['name']}');
  await dest.create(recursive: true);
  final engine = spec['engine'] == 'ppocr-alone'
      ? OcrEngine.ppocrAlone
      : OcrEngine.mlkitText;
  final record = spec['record'] as bool? ?? true;
  final options = ConvertOptions(ocr: OcrMode.always, record: record, keepEvidence: record);
  final report = <String, Object?>{'case': spec, 'engine': engine.engineName};
  EmonFlutter? emon;
  Model? model;
  try {
    emon = await EmonFlutter.open(
      engine: engine,
      packs: PackMode.never,
      packDirectory: '${working.path}/packs',
    );
    report['nativeVersion'] = emon.emon.version;
    final prepared = await emon.prepare(options);
    report['prepare'] = prepared.verdict.name;
    report['missing'] = prepared.missingPackIds;
    report['ready'] = await emon.emon.engineReady(engine.engineName);
    report['before'] = await emon.emon.notes();
    final frames = <EmonInput>[
      for (final frame in spec['frames'] as List)
        EmonInput.bytes(await File('${working.path}/inputs/$frame').readAsBytes()),
    ];
    model = await emon.convert(frames.length == 1 ? frames.single : EmonInput.images(frames), options);
    await File('${dest.path}/model.html').writeAsString(await model.html());
    await File('${dest.path}/model.json').writeAsString(await model.json(pretty: true));
    if (record) {
      await File('${dest.path}/evidence.json').writeAsString(await model.evidence());
      for (final entry in (await model.transcript()).entries) {
        final file = File('${dest.path}/transcript/${entry.key}');
        await file.parent.create(recursive: true);
        await file.writeAsBytes(entry.value);
      }
    }
  } catch (error, stack) {
    report['error'] = '$error';
    report['stack'] = '$stack';
  } finally {
    if (emon != null) {
      report['notes'] = await emon.emon.notes();
    }
    await model?.dispose();
    await emon?.emon.close();
    await File('${dest.path}/report.json')
        .writeAsString(const JsonEncoder.withIndent('  ').convert(report));
  }
}

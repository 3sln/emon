import 'package:emon_core/emon_core.dart';
import 'package:emon_ocr_mlkit/emon_ocr_mlkit.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('which recogniser reads which languages', () {
    expect(mlkitScriptFor(const []), 'latin');
    expect(mlkitScriptFor(const ['eng']), 'latin');
    expect(mlkitScriptFor(const ['deu', 'fra']), 'latin');
    expect(mlkitScriptFor(const ['chs']), 'chinese');
    expect(mlkitScriptFor(const ['jpn']), 'japanese');
    expect(mlkitScriptFor(const ['kor']), 'korean');
    expect(mlkitScriptFor(const ['hin']), 'devanagari');
    expect(mlkitScriptFor(const ['Latn']), 'latin');
    expect(mlkitScriptFor(const ['rus']), isNull, reason: 'no Cyrillic recogniser: the page is unread, never blank');
    expect(mlkitScriptFor(const ['ara', 'heb']), isNull);
    expect(mlkitLanguageOfEmon('en'), 'eng');
    expect(mlkitLanguageOfEmon('zh-Hant'), 'cht');
    expect(mlkitLanguageOfEmon('und'), isNull);
  });

  test('the adapter says what it is and reads through the channel', () async {
    TestWidgetsFlutterBinding.ensureInitialized();
    const channel = MethodChannel('com.3sln.emon/mlkit');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, (call) async {
      if (call.method == 'info') {
        return {'available': true, 'variant': 'bundled', 'version': '16.0.1', 'scripts': ['latin'], 'sdk': 35};
      }
      return {
        'blocks': [
          {'box': [10, 10, 100, 30]},
        ],
        'lines': [
          {
            'box': [10, 10, 100, 30],
            'quad': [10, 10, 110, 10, 110, 40, 10, 40],
            'conf': 910,
            'block': 0,
            'words': [
              {'text': 'Hello', 'box': [10, 10, 50, 30], 'conf': 950, 'lang': 'en'},
            ],
          },
        ],
        'lang': 'en',
      };
    });
    final a = MlKitAdapter();
    expect(await a.isAvailable(), isTrue);
    expect(a.info.engine, 4);
    expect(a.info.caps, MlKitAdapter.capabilities);
    expect(a.observedIdentity, contains('variant=bundled'));
    expect(a.info.config, startsWith('mlkit-text;'));
    final r = await a.read(OcrRequest(id: 1, psm: 3, flags: 0, dpi: 150, region: null, languages: const [], png: Uint8List(0), width: 200, height: 100));
    expect(r!.lines.single.words.single.text, 'Hello');
    expect(r.lines.single.words.single.language, 'eng');
    expect(r.lines.single.confidence, 910);
    await expectLater(
      a.read(OcrRequest(id: 2, psm: 3, flags: 0, dpi: 150, region: null, languages: const ['rus'], png: Uint8List(0), width: 200, height: 100)),
      throwsA(isA<EmonError>().having((e) => e.name, 'name', 'adapter-unavailable')),
    );
  });

  test('the adapter reuses a retained bitmap and resends it after eviction', () async {
    TestWidgetsFlutterBinding.ensureInitialized();
    const channel = MethodChannel('test/mlkit-bitmap');
    final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    final sent = <bool>[];
    String? held;
    messenger.setMockMethodCallHandler(channel, (call) async {
      if (call.method == 'info') return {'available': true, 'scripts': ['latin']};
      if (call.method == 'endConversion') {
        expect(call.arguments, 'second');
        held = null;
        return null;
      }
      final args = call.arguments as Map;
      final hasPng = args['png'] != null;
      final conversion = args['conversion'] as String;
      sent.add(hasPng);
      if (!hasPng && held != conversion) return {'bitmapMissing': true};
      held = conversion;
      return {'bitmapRetained': true};
    });
    addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
    final adapter = MlKitAdapter(channel: channel);
    expect(await adapter.isAvailable(), isTrue);
    Future<void> read(String scope) async {
      await adapter.read(OcrRequest(id: 1, psm: 3, flags: 0, dpi: 0, region: null, languages: const [], png: Uint8List(1), width: 200, height: 100, bitmap: 1, conversion: scope));
    }

    await read('first');
    await read('first');
    held = null; // A different adapter on the same channel replaced the native slot.
    await read('first');
    await read('second');
    await adapter.endConversion('second');
    await read('second');
    expect(sent, [true, false, false, true, true, true]);
  });
}

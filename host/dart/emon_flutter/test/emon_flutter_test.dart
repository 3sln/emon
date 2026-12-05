import 'dart:io';

import 'package:emon_flutter/emon_flutter.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('downloads follow Packs.events for a widget', () async {
    debugDefaultTargetPlatformOverride = Platform.isMacOS ? TargetPlatform.macOS : TargetPlatform.linux;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final emon = await EmonFlutter.open(packDirectory: '${_tmp()}/packs', packs: PackMode.never);
    final seen = <int>[];
    emon.downloads.addListener(() => seen.add(emon.downloads.all.length));
    expect(emon.downloads.isDownloading, isFalse);
    expect(emon.engine, Platform.isMacOS || Platform.isIOS ? OcrEngine.appleVision : OcrEngine.tesseract, reason: 'not Android: the platform default');
    emon.engine = OcrEngine.ppocr;
    expect(emon.engine, OcrEngine.ppocr);
    emon.dispose();
  });

  test('the Android default requests an Emon pack if Play services cannot load its model', () async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    const channel = MethodChannel('com.3sln.emon/mlkit');
    final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    var recognitions = 0;
    messenger.setMockMethodCallHandler(channel, (call) async {
      if (call.method == 'info') {
        return {'available': true, 'variant': 'unbundled', 'playServices': true, 'scripts': ['latin']};
      }
      expect(call.method, 'recognize');
      recognitions++;
      throw PlatformException(code: 'mlkit-unavailable', message: 'Model installation failed');
    });
    addTearDown(() {
      debugDefaultTargetPlatformOverride = null;
      messenger.setMockMethodCallHandler(channel, null);
    });

    final requested = <String>[];
    final emon = await EmonFlutter.open(
      packDirectory: '${_tmp()}/packs',
      onPackNeeded: (request) async {
        requested.add(request.pack.id);
        return PackDecision.provide(bytes: Uint8List(1));
      },
    );
    addTearDown(emon.dispose);
    expect(emon.engine, OcrEngine.mlkitText);
    expect(recognitions, 0, reason: 'opening does not install models');

    final pdf = EmonInput.file('../examples/emon_flutter_example/assets/born-digital.pdf');
    final digital = await emon.convert(pdf, const ConvertOptions(ocr: OcrMode.always));
    expect(await digital.html(), contains('Field Notes on Soil Moisture'));
    await digital.dispose();
    expect(requested, isEmpty);

    final image = EmonInput.file('../examples/emon_flutter_example/assets/receipt.png');
    await expectLater(
      emon.convert(image, const ConvertOptions(ocrEngine: OcrEngine.mlkitText)),
      throwsA(isA<EmonError>().having((e) => e.name, 'name', 'adapter-unavailable')),
    );
    expect(requested, isEmpty);

    await expectLater(
      emon.convert(image),
      throwsA(isA<EmonError>().having((e) => e.name, 'name', 'pack-hash-mismatch:tess-fast-eng')),
    );
    expect(requested, contains('tess-fast-eng'));
  });
}

String _tmp() => Directory.systemTemp.createTempSync('emon-flutter-test-').path;

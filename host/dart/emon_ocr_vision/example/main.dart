// Open emon with the Apple Vision adapter (iOS, macOS) and convert a file.
//
//   dart run example/main.dart INPUT
import 'dart:io';

import 'package:emon_core/emon_core.dart';
import 'package:emon_ocr_vision/emon_ocr_vision.dart';

Future<void> main(List<String> args) async {
  if (args.length != 1) {
    stderr.writeln('usage: dart run example/main.dart INPUT');
    exit(2);
  }
  final emon = await Emon.open(nativeAdapters: [visionAdapter()], packMode: PackMode.auto);
  try {
    stdout.write(await emon.convertToHtml(EmonInput.file(args.first)));
  } finally {
    await emon.close();
  }
}

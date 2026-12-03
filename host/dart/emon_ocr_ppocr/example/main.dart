// Open emon with the PP-OCR adapter and convert a file.
//
//   dart run example/main.dart INPUT
import 'dart:io';

import 'package:emon_core/emon_core.dart';
import 'package:emon_ocr_ppocr/emon_ocr_ppocr.dart';

Future<void> main(List<String> args) async {
  if (args.length != 1) {
    stderr.writeln('usage: dart run example/main.dart INPUT');
    exit(2);
  }
  final emon = await Emon.open(nativeAdapters: [ppocrAdapter()], packMode: PackMode.auto);
  try {
    stdout.write(await emon.convertToHtml(EmonInput.file(args.first)));
  } finally {
    await emon.close();
  }
}

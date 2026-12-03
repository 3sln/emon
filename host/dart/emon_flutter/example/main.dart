// Convert a PDF or image to HTML with the platform's OCR engine.
//
// A full Flutter app lives in the repository: host/dart/examples/emon_flutter_example.
import 'package:emon_flutter/emon_flutter.dart';

Future<String> convertToHtml(String path) async {
  final emon = await EmonFlutter.open();
  try {
    final model = await emon.convert(EmonInput.file(path));
    final html = await model.html();
    await model.dispose();
    return html;
  } finally {
    emon.dispose();
  }
}

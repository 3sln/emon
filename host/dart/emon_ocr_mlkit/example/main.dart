// Open emon with the ML Kit adapter (Android) and convert a file.
import 'package:emon_core/emon_core.dart';
import 'package:emon_ocr_mlkit/emon_ocr_mlkit.dart';

Future<String> convertToHtml(String path) async {
  final emon = await Emon.open(adapters: [MlKitAdapter()], packMode: PackMode.auto);
  try {
    return await emon.convertToHtml(EmonInput.file(path));
  } finally {
    await emon.close();
  }
}

import 'dart:convert';

import 'errors.dart';

/// A turnkey conversion can fall back to embedded PDF text or another OCR engine.
/// Raise an OCR failure only if it left a raster input without any document content.
void checkOcrResult(String json, EmonError failure, {bool standaloneImages = true}) {
  final model = jsonDecode(json) as Map<String, dynamic>;
  final body = model['body'] as Map<String, dynamic>;
  final children = (body['children'] as List? ?? const []).cast<Map<String, dynamic>>();
  if (children.any((node) => node['kind'] != 'break')) return;

  final dropped = (model['dropped'] as List).cast<Map<String, dynamic>>();
  // A completed read can legitimately find no text, even if another attempt failed.
  final completed = {
    for (final entry in dropped)
      if (entry['reason'] == 'ocr-empty') entry['page'],
  };
  final pages = (model['pages'] as List).cast<Map<String, dynamic>>();
  if ((standaloneImages && pages.any((page) => page['kind'] == 'image' && !completed.contains(page['n']))) ||
      dropped.any((entry) => entry['reason'] == 'background' && !completed.contains(entry['page']))) {
    throw failure;
  }
}

import 'dart:typed_data';

import 'package:emon_marks/emon_marks.dart';
import 'package:emon_marks_financial/src/features.dart';

import 'classifier_model.dart';

const _packFormat = 'emon-financial-label-pack/1';
const _heads = ['financial_roles', 'transaction_date', 'transaction_time'];

/// Load a versioned shared financial mark pack and verify its model weights.
MarkRecognizer loadFinancialMarkPack({
  required Map<String, Object?> manifest,
  required Uint8List weights,
  MarkAliases? mark,
  Map<String, String>? roleTags,
}) {
  final id = manifest['model'];
  final heads = manifest['heads'];
  if (manifest['format'] != _packFormat ||
      id is! String ||
      id.isEmpty ||
      heads is! Map ||
      !heads.containsKey('financial_roles') ||
      heads.keys.any((name) => !_heads.contains(name))) {
    throw const FormatException('Invalid financial mark pack manifest');
  }
  final unpacked = <String, FinancialHead>{};
  var end = 0;
  for (final name in _heads) {
    if (!heads.containsKey(name)) continue;
    final head = heads[name];
    if (head is! Map) {
      throw FormatException('Invalid financial mark pack head: $name');
    }
    final offset = head['offset'];
    final length = head['length'];
    final model = head['model'];
    if (offset is! int ||
        offset != end ||
        length is! int ||
        length < 1 ||
        length > weights.length - end ||
        model is! Map<String, Object?>) {
      throw FormatException('Invalid financial mark pack head range: $name');
    }
    end += length;
    unpacked[name] = FinancialHead(
      manifest: model,
      weights: Uint8List.sublistView(weights, offset, end),
    );
  }
  if (end != weights.length) {
    throw const FormatException(
      'Unexpected trailing bytes in financial mark pack',
    );
  }
  final payable = unpacked.remove('financial_roles')!;
  return createFinancialMarkRecognizer(
    payable: payable,
    temporal: unpacked,
    mark: mark,
    roleTags: roleTags,
  );
}

/// The JSON manifest and signed int8 weights for one exported model head.
final class FinancialHead {
  const FinancialHead({required this.manifest, required this.weights});

  final Map<String, Object?> manifest;
  final Uint8List weights;
}

double _threshold(Map<String, Object?> manifest, String field) {
  final value = manifest[field];
  if (value is! num || !value.isFinite || value < 0 || value > 1) {
    throw FormatException('Invalid financial mark threshold: $field');
  }
  return value.toDouble();
}

void _bind(Map<String, Set<String>> index, String label, String tag) {
  (index[label] ??= {}).add(tag);
}

final _letter = RegExp(r'\p{L}', unicode: true);

/// Load matching weight artifacts once, then register the recognizer by name.
///
/// The payable head handles payable labels. Optional temporal heads recognize
/// printed transaction date and time labels. Supply [mark] to associate raw
/// aliases with output tags, or [roleTags] to map supported roles directly.
MarkRecognizer createFinancialMarkRecognizer({
  required FinancialHead payable,
  Map<String, FinancialHead> temporal = const {},
  MarkAliases? mark,
  Map<String, String>? roleTags,
}) {
  final model = LabelModel.load(payable.manifest, payable.weights);
  final payableIndex = model.roles.indexOf('payable_total');
  if (payableIndex < 0 || model.roles.length < 2) {
    throw const FormatException(
      'Financial mark model needs a payable role and a competing role',
    );
  }
  final probability = _threshold(payable.manifest, 'payable_min_probability');
  final margin = _threshold(payable.manifest, 'payable_min_margin');

  bool acceptsPayable(String text) {
    final scores = model.score(text);
    if (scores == null) return false;
    final top = scores[payableIndex];
    if (top < probability) return false;
    for (var i = 0; i < scores.length; i++) {
      if (i != payableIndex && (top <= scores[i] || top - scores[i] < margin)) {
        return false;
      }
    }
    return true;
  }

  final heads = <String, bool Function(String)>{
    'payable_total': acceptsPayable,
  };
  for (final entry in temporal.entries) {
    final role = entry.key;
    if (role != 'transaction_date' && role != 'transaction_time') {
      throw FormatException('Unsupported temporal role: $role');
    }
    final head = LabelModel.load(entry.value.manifest, entry.value.weights);
    if (head.roles.length != 1 || head.roles.single != role) {
      throw FormatException('Financial mark model is missing the $role head');
    }
    final cutoff = _threshold(entry.value.manifest, 'min_probability');
    heads[role] = (text) => (head.score(text)?.single ?? -1) >= cutoff;
  }

  String? acceptedRole(String text) {
    String? role;
    for (final entry in heads.entries) {
      if (!entry.value(text)) continue;
      if (role != null) return null;
      role = entry.key;
    }
    return role;
  }

  if ((mark == null) == (roleTags == null)) {
    throw ArgumentError('Supply exactly one of mark or roleTags');
  }
  final exact = <String, Set<String>>{};
  final tagsByRole = <String, Set<String>>{};
  if (mark != null) {
    for (final entry in mark.entries) {
      if (entry.value.isEmpty) {
        throw ArgumentError('Invalid mark definition for ${entry.key}');
      }
      for (final alias in entry.value) {
        final normalized = normalizeLabel(alias);
        if (alias.runes.length > financialLabelLimit || normalized.isEmpty) {
          throw ArgumentError('Invalid mark definition for ${entry.key}');
        }
        _bind(exact, normalized, entry.key);
        final role = acceptedRole(alias);
        if (role != null) _bind(tagsByRole, role, entry.key);
      }
    }
  } else {
    for (final entry in roleTags!.entries) {
      if (!heads.containsKey(entry.key)) {
        throw ArgumentError('Unsupported financial role: ${entry.key}');
      }
      _bind(tagsByRole, entry.key, entry.value);
    }
  }

  return MarkRecognizer(
    outputTags: mark?.keys ?? roleTags!.values,
    initialize: (_) => (MarkCandidate candidate) {
      final text = candidate.text;
      if (!_letter.hasMatch(text)) return const <MarkRecognition>[];
      final tags =
          exact[normalizeLabel(text)] ??
          (tagsByRole.isEmpty ? null : tagsByRole[acceptedRole(text)]);
      return tags?.length == 1
          ? [MarkRecognition(tag: tags!.single)]
          : const <MarkRecognition>[];
    },
  );
}

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.g.dart' as c;

Int32List labelVectors(
  Uint8List text,
  int buckets,
  Uint8List weights,
  Int32List params,
  bool ocrFold,
) => using((arena) {
  final capacity = (params.length ~/ 2) * (ocrFold ? 5 : 1);
  final out = arena<Int32>(capacity);
  final count = c.emon_label_vectors(
    _bytes(arena, text),
    text.length,
    buckets,
    _bytes(arena, weights),
    weights.length,
    _ints(arena, params),
    params.length,
    ocrFold ? 1 : 0,
    out,
    capacity,
  );
  return _output(out, count, capacity);
});

int labelCosine(Int32List vectors, Int32List term) => using(
  (arena) => c.emon_label_cosine(
    _ints(arena, vectors),
    vectors.length,
    _ints(arena, term),
    term.length,
  ),
);

Int32List labelSpans(
  Uint8List text,
  Int32List breaks,
  Int32List lines,
  Int32List regions,
  bool cell,
) => using((arena) {
  final capacity = text.length * 4;
  final out = arena<Int32>(capacity);
  final count = c.emon_saved_label_spans(
    _bytes(arena, text),
    text.length,
    _ints(arena, breaks),
    breaks.length,
    _ints(arena, lines),
    lines.length,
    _ints(arena, regions),
    regions.length,
    cell ? 1 : 0,
    out,
    capacity,
  );
  return _output(out, count, capacity);
});

Pointer<Uint8> _bytes(Arena arena, Uint8List data) {
  if (data.isEmpty) return nullptr;
  final ptr = arena<Uint8>(data.length);
  ptr.asTypedList(data.length).setAll(0, data);
  return ptr;
}

Pointer<Int32> _ints(Arena arena, Int32List data) {
  if (data.isEmpty) return nullptr;
  final ptr = arena<Int32>(data.length);
  ptr.asTypedList(data.length).setAll(0, data);
  return ptr;
}

Int32List _output(Pointer<Int32> ptr, int length, int capacity) {
  if (length < 0 || length > capacity)
    throw StateError('Invalid label kernel output length');
  return Int32List.fromList(ptr.asTypedList(length));
}

int labelDigest(Uint8List bytes) =>
    using((arena) => c.emon_label_digest(_bytes(arena, bytes), bytes.length));

Int32List labelNormalize(Uint8List text) => using((arena) {
  final input = _bytes(arena, text);
  final length = c.emon_label_normalize(input, text.length, nullptr, 0);
  if (length <= 0) return Int32List(0);
  final out = arena<Int32>(length);
  return _output(
    out,
    c.emon_label_normalize(input, text.length, out, length),
    length,
  );
});

Int32List labelFeatures(Uint8List text, int buckets) => using((arena) {
  final input = _bytes(arena, text);
  final length = c.emon_label_features(input, text.length, buckets, nullptr, 0);
  if (length <= 0) return Int32List(0);
  final out = arena<Int32>(length);
  return _output(
    out,
    c.emon_label_features(input, text.length, buckets, out, length),
    length,
  );
});

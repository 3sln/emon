import 'dart:convert';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:typed_data';

import 'marks_wasm.g.dart';

@JS('WebAssembly.Module')
extension type _WasmModule._(JSObject _) implements JSObject {
  external _WasmModule(JSUint8Array bytes);
}

@JS('WebAssembly.Instance')
extension type _WasmInstance._(JSObject _) implements JSObject {
  external _WasmInstance(_WasmModule module);
  external JSObject get exports;
}

final _exports = _WasmInstance(
  _WasmModule(base64Decode(marksWasm).toJS),
).exports;

int _call(String name, List<int> args) => _exports.callMethodVarArgs<JSNumber>(
  name.toJS,
  [for (final arg in args) arg.toJS],
).toDartInt;

ByteBuffer get _memory => _exports
    .getProperty<JSObject>('memory'.toJS)
    .getProperty<JSArrayBuffer>('buffer'.toJS)
    .toDart;

Int32List labelVectors(
  Uint8List text,
  int buckets,
  Uint8List weights,
  Int32List params,
  bool ocrFold,
) => _transfer(
  [text, weights, params],
  (params.length ~/ 2) * (ocrFold ? 5 : 1),
  (args, out, capacity) => _call('emon_label_vectors', [
    ...args.take(2),
    buckets,
    ...args.skip(2),
    ocrFold ? 1 : 0,
    out,
    capacity,
  ]),
);

int labelCosine(Int32List vectors, Int32List term) => _usingMemory(
  [vectors, term],
  0,
  (args, _, _) => _call('emon_label_cosine', args),
);

Int32List labelSpans(
  Uint8List text,
  Int32List breaks,
  Int32List lines,
  Int32List regions,
  bool cell,
) => _transfer(
  [text, breaks, lines, regions],
  text.length * 4,
  (args, out, capacity) =>
      _call('emon_saved_label_spans', [...args, cell ? 1 : 0, out, capacity]),
);

typedef _Operation = int Function(List<int> args, int out, int capacity);

Int32List _transfer(
  List<TypedData> inputs,
  int capacity,
  _Operation operation,
) => _usingMemory(inputs, capacity, (args, out, capacity) {
  final count = operation(args, out, capacity);
  if (count < 0 || count > capacity)
    throw StateError('Invalid label kernel output length');
  return Int32List.fromList(Int32List.view(_memory, out, count));
});

T _usingMemory<T>(
  List<TypedData> inputs,
  int capacity,
  T Function(List<int>, int, int) call,
) {
  final held = <(int, int)>[];
  int allocate(int size) {
    if (size == 0) return 0;
    final ptr = _call('emon_alloc', [size]).toUnsigned(32);
    held.add((ptr, size));
    return ptr;
  }

  try {
    final args = <int>[];
    for (final input in inputs) {
      final ptr = allocate(input.lengthInBytes);
      if (input.lengthInBytes != 0) {
        Uint8List.view(_memory, ptr, input.lengthInBytes).setAll(
          0,
          Uint8List.view(
            input.buffer,
            input.offsetInBytes,
            input.lengthInBytes,
          ),
        );
      }
      args.addAll([
        ptr,
        input is Int32List ? input.length : input.lengthInBytes,
      ]);
    }
    return call(args, allocate(capacity * 4), capacity);
  } finally {
    for (final (ptr, size) in held.reversed) {
      _exports.callMethod<JSAny?>('emon_free'.toJS, ptr.toJS, size.toJS);
    }
  }
}

int labelDigest(Uint8List bytes) => _usingMemory(
  [bytes],
  0,
  (args, _, _) => _call('emon_label_digest', args),
).toUnsigned(32);

Int32List labelNormalize(Uint8List text) =>
    _counted('emon_label_normalize', text, const []);

Int32List labelFeatures(Uint8List text, int buckets) =>
    _counted('emon_label_features', text, [buckets]);

Int32List _counted(String operation, Uint8List text, List<int> config) {
  final count = _usingMemory(
    [text],
    0,
    (args, _, _) => _call(operation, [...args, ...config, 0, 0]),
  );
  if (count <= 0) return Int32List(0);
  return _transfer(
    [text],
    count,
    (args, out, capacity) =>
        _call(operation, [...args, ...config, out, capacity]),
  );
}

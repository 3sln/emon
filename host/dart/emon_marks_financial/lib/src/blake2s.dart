import 'dart:math' as math;
import 'dart:typed_data';

// BLAKE2s with the four-byte digest defined by the financial feature format.
const _iv = <int>[
  0x6a09e667,
  0xbb67ae85,
  0x3c6ef372,
  0xa54ff53a,
  0x510e527f,
  0x9b05688c,
  0x1f83d9ab,
  0x5be0cd19,
];
const _permutations = <List<int>>[
  [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
  [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
  [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
  [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
  [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
  [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
  [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
  [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
  [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
  [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

int _rotate(int value, int bits) =>
    (value >>> bits) | ((value << (32 - bits)) & 0xffffffff);

void _mix(Uint32List state, int a, int b, int c, int d, int x, int y) {
  state[a] += state[b] + x;
  state[d] = _rotate(state[d] ^ state[a], 16);
  state[c] += state[d];
  state[b] = _rotate(state[b] ^ state[c], 12);
  state[a] += state[b] + y;
  state[d] = _rotate(state[d] ^ state[a], 8);
  state[c] += state[d];
  state[b] = _rotate(state[b] ^ state[c], 7);
}

int blake2s32(List<int> bytes) {
  final hash = Uint32List.fromList(_iv);
  hash[0] ^= 0x01010004;
  final state = Uint32List(16);
  final message = Uint32List(16);
  for (var offset = 0; ; offset += 64) {
    final end = math.min(offset + 64, bytes.length);
    message.fillRange(0, message.length, 0);
    for (var i = offset; i < end; i++) {
      final position = i - offset;
      message[position >>> 2] |= bytes[i] << ((position & 3) * 8);
    }
    state.setAll(0, hash);
    state.setAll(8, _iv);
    state[12] ^= end;
    state[13] ^= end ~/ 0x100000000;
    if (end == bytes.length) state[14] ^= 0xffffffff;
    for (final s in _permutations) {
      _mix(state, 0, 4, 8, 12, message[s[0]], message[s[1]]);
      _mix(state, 1, 5, 9, 13, message[s[2]], message[s[3]]);
      _mix(state, 2, 6, 10, 14, message[s[4]], message[s[5]]);
      _mix(state, 3, 7, 11, 15, message[s[6]], message[s[7]]);
      _mix(state, 0, 5, 10, 15, message[s[8]], message[s[9]]);
      _mix(state, 1, 6, 11, 12, message[s[10]], message[s[11]]);
      _mix(state, 2, 7, 8, 13, message[s[12]], message[s[13]]);
      _mix(state, 3, 4, 9, 14, message[s[14]], message[s[15]]);
    }
    for (var i = 0; i < hash.length; i++) {
      hash[i] ^= state[i] ^ state[i + 8];
    }
    if (end == bytes.length) return hash[0];
  }
}

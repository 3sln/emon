namespace emon.FinancialMarks;

using System;
using System.Buffers.Binary;
using System.Numerics;

internal static class Blake2s {
    private static readonly uint[] Iv = {
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    };
    private static readonly byte[,] Permutations = {
        {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15},
        {14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3},
        {11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4},
        {7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8},
        {9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13},
        {2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9},
        {12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11},
        {13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10},
        {6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5},
        {10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0},
    };

    internal static uint Hash32(ReadOnlySpan<byte> data) {
        Span<uint> state = stackalloc uint[8];
        Iv.CopyTo(state);
        state[0] ^= 0x01010004; // Unkeyed sequential BLAKE2s with a four-byte digest.
        ulong total = 0;
        while (data.Length > 64) {
            total += 64;
            Compress(state, data[..64], total, false);
            data = data[64..];
        }
        Compress(state, data, total + (uint)data.Length, true);
        return state[0];
    }

    private static void Mix(Span<uint> v, int a, int b, int c, int d, uint x, uint y) {
        unchecked {
            v[a] += v[b] + x;
            v[d] = BitOperations.RotateRight(v[d] ^ v[a], 16);
            v[c] += v[d];
            v[b] = BitOperations.RotateRight(v[b] ^ v[c], 12);
            v[a] += v[b] + y;
            v[d] = BitOperations.RotateRight(v[d] ^ v[a], 8);
            v[c] += v[d];
            v[b] = BitOperations.RotateRight(v[b] ^ v[c], 7);
        }
    }

    private static void Compress(Span<uint> state, ReadOnlySpan<byte> block, ulong total, bool final) {
        Span<byte> bytes = stackalloc byte[64];
        bytes.Clear();
        block.CopyTo(bytes);
        Span<uint> message = stackalloc uint[16];
        for (int i = 0; i < message.Length; i++) {
            message[i] = BinaryPrimitives.ReadUInt32LittleEndian(bytes[(i * 4)..]);
        }
        Span<uint> v = stackalloc uint[16];
        state.CopyTo(v);
        Iv.CopyTo(v[8..]);
        v[12] ^= unchecked((uint)total);
        v[13] ^= (uint)(total >> 32);
        if (final) v[14] = ~v[14];
        for (int p = 0; p < 10; p++) {
            Mix(v, 0, 4, 8, 12, message[Permutations[p, 0]], message[Permutations[p, 1]]);
            Mix(v, 1, 5, 9, 13, message[Permutations[p, 2]], message[Permutations[p, 3]]);
            Mix(v, 2, 6, 10, 14, message[Permutations[p, 4]], message[Permutations[p, 5]]);
            Mix(v, 3, 7, 11, 15, message[Permutations[p, 6]], message[Permutations[p, 7]]);
            Mix(v, 0, 5, 10, 15, message[Permutations[p, 8]], message[Permutations[p, 9]]);
            Mix(v, 1, 6, 11, 12, message[Permutations[p, 10]], message[Permutations[p, 11]]);
            Mix(v, 2, 7, 8, 13, message[Permutations[p, 12]], message[Permutations[p, 13]]);
            Mix(v, 3, 4, 9, 14, message[Permutations[p, 14]], message[Permutations[p, 15]]);
        }
        for (int i = 0; i < state.Length; i++) state[i] ^= v[i] ^ v[i+8];
    }
}

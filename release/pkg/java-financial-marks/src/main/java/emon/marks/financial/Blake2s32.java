package emon.marks.financial;

import java.util.Arrays;

/** Sequential unkeyed BLAKE2s with a four-byte digest. */
final class Blake2s32 {
    private static final int[] IV = {
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    };
    private static final int[][] PERMUTATIONS = {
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

    private Blake2s32() {}

    static int digest(byte[] bytes) {
        int[] hash = IV.clone();
        hash[0] ^= 0x01010004;
        int[] state = new int[16];
        int[] message = new int[16];
        for (int offset = 0; ; offset += 64) {
            int end = offset + Math.min(64, bytes.length - offset);
            Arrays.fill(message, 0);
            for (int i = offset; i < end; i++) {
                int position = i - offset;
                message[position >>> 2] |= Byte.toUnsignedInt(bytes[i]) << ((position & 3) * 8);
            }
            System.arraycopy(hash, 0, state, 0, 8);
            System.arraycopy(IV, 0, state, 8, 8);
            state[12] ^= end;
            if (end == bytes.length) {
                state[14] = ~state[14];
            }
            for (int[] s : PERMUTATIONS) {
                mix(state, 0, 4, 8, 12, message[s[0]], message[s[1]]);
                mix(state, 1, 5, 9, 13, message[s[2]], message[s[3]]);
                mix(state, 2, 6, 10, 14, message[s[4]], message[s[5]]);
                mix(state, 3, 7, 11, 15, message[s[6]], message[s[7]]);
                mix(state, 0, 5, 10, 15, message[s[8]], message[s[9]]);
                mix(state, 1, 6, 11, 12, message[s[10]], message[s[11]]);
                mix(state, 2, 7, 8, 13, message[s[12]], message[s[13]]);
                mix(state, 3, 4, 9, 14, message[s[14]], message[s[15]]);
            }
            for (int i = 0; i < hash.length; i++) {
                hash[i] ^= state[i] ^ state[i + 8];
            }
            if (end == bytes.length) {
                return hash[0];
            }
        }
    }

    private static void mix(int[] v, int a, int b, int c, int d, int x, int y) {
        v[a] += v[b] + x;
        v[d] = Integer.rotateRight(v[d] ^ v[a], 16);
        v[c] += v[d];
        v[b] = Integer.rotateRight(v[b] ^ v[c], 12);
        v[a] += v[b] + y;
        v[d] = Integer.rotateRight(v[d] ^ v[a], 8);
        v[c] += v[d];
        v[b] = Integer.rotateRight(v[b] ^ v[c], 7);
    }
}

package financialmarks

import (
	"encoding/binary"
	"math/bits"
)

// BLAKE2s sequential unkeyed mode uses the four-byte digest parameter, not
// the first four bytes of a longer digest. Return those bytes little-endian.
func blake2s32(text string) uint32 {
	state := blakeIV
	state[0] ^= 0x01010004
	var total uint64
	for len(text) > 64 {
		total += 64
		blakeBlock(&state, text[:64], total, false)
		text = text[64:]
	}
	total += uint64(len(text))
	blakeBlock(&state, text, total, true)
	return state[0]
}

var blakeIV = [8]uint32{
	0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
	0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
}

var blakePermutations = [10][16]uint8{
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
}

func blakeMix(v *[16]uint32, a, b, c, d int, x, y uint32) {
	v[a] += v[b] + x
	v[d] = bits.RotateLeft32(v[d]^v[a], -16)
	v[c] += v[d]
	v[b] = bits.RotateLeft32(v[b]^v[c], -12)
	v[a] += v[b] + y
	v[d] = bits.RotateLeft32(v[d]^v[a], -8)
	v[c] += v[d]
	v[b] = bits.RotateLeft32(v[b]^v[c], -7)
}

func blakeBlock(state *[8]uint32, input string, total uint64, last bool) {
	var block [64]byte
	var message [16]uint32
	copy(block[:], input)
	for i := range message {
		message[i] = binary.LittleEndian.Uint32(block[i*4:])
	}
	var v [16]uint32
	copy(v[:8], state[:])
	copy(v[8:], blakeIV[:])
	v[12] ^= uint32(total)
	v[13] ^= uint32(total >> 32)
	if last {
		v[14] = ^v[14]
	}
	for _, p := range blakePermutations {
		blakeMix(&v, 0, 4, 8, 12, message[p[0]], message[p[1]])
		blakeMix(&v, 1, 5, 9, 13, message[p[2]], message[p[3]])
		blakeMix(&v, 2, 6, 10, 14, message[p[4]], message[p[5]])
		blakeMix(&v, 3, 7, 11, 15, message[p[6]], message[p[7]])
		blakeMix(&v, 0, 5, 10, 15, message[p[8]], message[p[9]])
		blakeMix(&v, 1, 6, 11, 12, message[p[10]], message[p[11]])
		blakeMix(&v, 2, 7, 8, 13, message[p[12]], message[p[13]])
		blakeMix(&v, 3, 4, 9, 14, message[p[14]], message[p[15]])
	}
	for i := range state {
		state[i] ^= v[i] ^ v[i+8]
	}
}

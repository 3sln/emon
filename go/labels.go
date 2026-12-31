package emon

import (
	"fmt"
	"math"
	"unicode/utf8"

	"github.com/3sln/emon/go/internal/labelembed"
	"github.com/3sln/emon/go/internal/markspan"
	"github.com/3sln/emon/go/port"
)

const LabelQ30 = 1073741824.0

// LabelParameters converts projection scales and bias to Q24.
func LabelParameters(scales, bias []float64) ([]int32, error) {
	if len(scales) == 0 || len(scales) != len(bias) {
		return nil, fmt.Errorf("invalid financial embedding axes")
	}
	var largest float64
	for _, scale := range scales {
		largest = math.Max(largest, scale)
	}
	params := make([]int32, 2*len(scales))
	const q24 = 16777216.0
	for i, value := range scales {
		scale, offset := value/largest, bias[i]/largest
		if !(scale >= 1.0/4096 && scale <= 1) {
			return nil, fmt.Errorf("weight_scales[%d] outside fixed-point profile", i)
		}
		if !(math.Abs(offset) <= math.MaxInt32/q24) {
			return nil, fmt.Errorf("bias[%d] outside fixed-point profile", i)
		}
		params[2*i], params[2*i+1] = int32(math.Round(scale*q24)), int32(math.Round(offset*q24))
	}
	return params, nil
}

// LabelVectors returns zero or more concatenated Q30 vectors.
func LabelVectors(text string, buckets int, weights []byte, params []int32, ocrFold bool) []int32 {
	if !utf8.ValidString(text) {
		return nil
	}
	dims := len(params) / 2
	if dims < 1 || dims > 256 || len(params)%2 != 0 || buckets < 1 || buckets > 65536 ||
		buckets&(buckets-1) != 0 || len(weights) != buckets*dims {
		return nil
	}
	src := port.NewCells()
	for _, cp := range text {
		port.CellsPush(src, cp)
		if len(src.V) > 120 {
			return nil
		}
	}
	out, pairs, words, work := port.NewCells(), port.NewCells(), port.NewCells(), port.NewCells()
	parameters := &port.Cells{V: params}
	if ocrFold {
		labelembed.LeCandidate(src, 0, port.CellsLen(src), int32(buckets), weights, parameters,
			int32(dims), out, port.NewCells(), port.NewCells(), pairs, words, work)
	} else {
		labelembed.LeEmbed(src, 0, port.CellsLen(src), int32(buckets), weights, parameters, int32(dims), out, pairs, words, work)
	}
	return out.V
}

// LabelCosine returns the maximum Q30 cosine divided by 2^30, or NaN for empty inputs.
func LabelCosine(vectors, term []int32) float64 {
	dims := len(term)
	if dims < 1 || dims > 256 || len(vectors) == 0 || len(vectors)%dims != 0 {
		return math.NaN()
	}
	return float64(labelembed.LeMaxCosine(&port.Cells{V: vectors}, 0, int32(len(vectors)/dims),
		&port.Cells{V: term}, 0, int32(dims))) / LabelQ30
}

// SavedLabelSpans returns start/length pairs. Lines and regions are flattened
// Model rows with coordinates in centipoints.
func SavedLabelSpans(text string, breaks, lines, regions []int32, cell bool) []int32 {
	src := &port.Cells{V: []rune(text)}
	saved, out := port.NewCells(), port.NewCells()
	markspan.MsSavedBreaks(src, &port.Cells{V: breaks}, &port.Cells{V: lines}, &port.Cells{V: regions}, cell, saved)
	markspan.MsCandidates(src, 0, port.CellsLen(src), saved, 0, port.CellsLen(saved), out, port.NewCells())
	return out.V
}

package financialmarks

import (
	"github.com/3sln/emon/go-financial-marks/internal/kin"
	"math"
)

type labelSpan struct {
	text          string
	start, length int32
}

func labelSpans(text string) []labelSpan { return labelSpansForBlock(text, "", nil) }

func labelSpansForBlock(text, kind string, breaks []int) []labelSpan {
	return savedLabelSpans(text, kind, breaks, nil, nil)
}

func savedLabelSpans(text, kind string, breaks []int, lines, regions [][]float64) []labelSpan {
	offsets := make([]int32, len(breaks))
	for i, value := range breaks {
		if value < 0 || value > math.MaxInt32 {
			offsets = nil
			break
		}
		offsets[i] = int32(value)
	}
	chars := []rune(text)
	pairs := kin.SavedLabelSpans(text, offsets, geometry(lines, 2), geometry(regions, 0), kind == "cell")
	spans := make([]labelSpan, 0, len(pairs)/2)
	for i := 0; i < len(pairs); i += 2 {
		start, length := pairs[i], pairs[i+1]
		spans = append(spans, labelSpan{string(chars[start : start+length]), start, length})
	}
	return spans
}

func geometry(rows [][]float64, pageColumn int) []int32 {
	var result []int32
	for _, row := range rows {
		if len(row) != pageColumn+5 {
			return nil
		}
		for i, value := range row {
			if i > pageColumn {
				value = math.Round(value * 100)
			}
			if !(value >= math.MinInt32 && value <= math.MaxInt32 && value == math.Trunc(value)) {
				return nil
			}
			result = append(result, int32(value))
		}
	}
	return result
}

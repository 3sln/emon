package financialmarks

// Compatibility helpers used by the historical classifier and its fixtures.
import (
	"github.com/3sln/emon/go-financial-marks/internal/kin/labelembed"
	"github.com/3sln/emon/go-financial-marks/internal/kin/port"
)

const labelLimit = 120

func normalizeLabel(text string) string {
	src, out := &port.Cells{V: []rune(text)}, port.NewCells()
	labelembed.LeNormalize(src, 0, port.CellsLen(src), out, port.NewCells())
	return string(out.V)
}

func features(text string, buckets int) map[int]int {
	src, out := &port.Cells{V: []rune(text)}, port.NewCells()
	labelembed.LeFeatures(src, 0, port.CellsLen(src), int32(buckets), out, port.NewCells(), port.NewCells())
	counts := make(map[int]int, len(out.V)/2)
	for i := 0; i < len(out.V); i += 2 {
		counts[int(out.V[i])] = int(out.V[i+1])
	}
	return counts
}

func blake2s32(text string) uint32 {
	bytes := port.NewCells()
	for _, value := range []byte(text) {
		port.CellsPush(bytes, int32(value))
	}
	return uint32(labelembed.LeBlake2s32(bytes, 0, port.CellsLen(bytes)))
}

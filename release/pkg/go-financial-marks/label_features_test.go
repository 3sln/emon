package financialmarks

import (
	"os"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/3sln/emon/go-financial-marks/internal/kin"
)

func TestLabelKernelFixture(t *testing.T) {
	fixture, err := os.ReadFile("../../../test/marks/label-features.txt")
	if err != nil {
		t.Fatal(err)
	}
	numbers := func(field string, radix int) []int32 {
		var result []int32
		for _, word := range strings.Fields(field) {
			value, err := strconv.ParseInt(word, radix, 32)
			if err != nil {
				t.Fatal(err)
			}
			result = append(result, int32(value))
		}
		return result
	}
	weights := []byte("Ph9ghF8$Q@up9&+J(]~A)8Z=")
	params := []int32{16777216, 0, 8388608, -4194304, 12582912, 2097152}
	for _, row := range strings.Split(string(fixture), "\n") {
		fields := strings.Split(row, "|")
		switch fields[0] {
		case "H":
			data := []byte{}
			for _, value := range numbers(fields[1], 16) {
				data = append(data, byte(value))
			}
			if got := int32(blake2s32(string(data))); got != numbers(fields[2], 10)[0] {
				t.Errorf("digest: %d", got)
			}
		case "L":
			text := string(numbers(fields[1], 16))
			if got := normalizeLabel(text); got != string(numbers(fields[2], 16)) {
				t.Errorf("normalize %q: %q", text, got)
			}
			if got := kin.LabelVectors(text, 8, weights, params, false); !slices.Equal(got, numbers(fields[5], 10)) {
				t.Errorf("projection %q: %v", text, got)
			}
		}
	}
}

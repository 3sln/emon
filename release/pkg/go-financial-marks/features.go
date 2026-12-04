package financialmarks

import (
	"strings"
	"unicode"
	"unicode/utf8"

	"golang.org/x/text/cases"
	"golang.org/x/text/unicode/norm"
)

const labelLimit = 120

var fold = cases.Fold()

func eastAsian(r rune) bool {
	return r >= 0x3040 && r <= 0x30ff || r >= 0x3400 && r <= 0x9fff || r >= 0x20000 && r <= 0x3134f
}

func normalizeLabel(text string) string {
	var result []rune
	for _, r := range fold.String(norm.NFKC.String(text)) {
		n := len(result)
		if unicode.IsLetter(r) || unicode.IsNumber(r) || unicode.IsMark(r) {
			if n >= 2 && result[n-1] == ' ' && eastAsian(r) && eastAsian(result[n-2]) {
				result = result[:n-1]
			}
			result = append(result, r)
		} else if n > 0 && result[n-1] != ' ' {
			result = append(result, ' ')
		}
	}
	return strings.TrimSuffix(string(result), " ")
}

func features(text string, buckets int) map[int]int {
	if !utf8.ValidString(text) || utf8.RuneCountInString(text) > labelLimit {
		return nil
	}
	normalized := normalizeLabel(text)
	if normalized == "" {
		return nil
	}
	seen := make(map[string]bool)
	counts := make(map[int]int)
	add := func(key string) {
		if seen[key] {
			return
		}
		seen[key] = true
		hash := blake2s32(key)
		bucket := int(hash & uint32(buckets-1))
		if hash>>31 == 1 {
			counts[bucket]++
		} else {
			counts[bucket]--
		}
	}
	words := strings.Split(normalized, " ")
	for i, word := range words {
		add("w:" + word)
		if i > 0 {
			add("p:" + words[i-1] + " " + word)
		}
		wrapped := []rune("^" + word + "$")
		for size := 2; size <= 4; size++ {
			for start := 0; start+size <= len(wrapped); start++ {
				add("c:" + string(wrapped[start:start+size]))
			}
		}
	}
	return counts
}

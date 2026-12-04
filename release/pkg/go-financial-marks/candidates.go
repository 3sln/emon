package financialmarks

import (
	"regexp"
	"strings"
	"unicode"
	"unicode/utf8"
)

const (
	space                 = `[\t-\r \p{Zs}\x{2028}\x{2029}\x{FEFF}]`
	currency              = `(?:USD|EUR|GBP|SEK|NOK|DKK|ISK|AUD|CAD|IDR|MYR|RM|RP|SGD|JPY|CNY|HKD|CHF)`
	parenthesizedCurrency = `\(` + space + `*` + currency + `\.?` + space + `*\)`
	amount                = `[+−-]?\p{Nd}+(?:[.,\x{00a0}\x{202f} ]\p{Nd}{3})*(?:` + space + `*[.,]` + space + `*\p{Nd}{1,3})?`
	candidateLimit        = labelLimit*2 + 64
	segmentLimit          = 16
	separatorLimit        = 8
)

var (
	lines                = regexp.MustCompile(`[^\r\n]+`)
	labeledAmount        = regexp.MustCompile(`(?i)^([^\x{2028}\x{2029}]*?)(?:` + space + `+(?:(?:` + currency + `\.?|` + parenthesizedCurrency + `)` + space + `*)?|` + space + `*\p{Sc}` + space + `*)` + amount + `(?:` + space + `*\p{Sc}|` + space + `+` + currency + `\.?)?$`)
	trailingCurrencyHint = regexp.MustCompile(`(?i)` + space + `+` + parenthesizedCurrency + `$`)
	trailingRunSeparator = regexp.MustCompile(`[ \t][—–][ \t]+$`)
	referencePrefix      = regexp.MustCompile(`[\p{L}\p{N}./:-]+[ \t]+`)
	slashField           = regexp.MustCompile(`(?:^|[^\p{L}\p{N}/.:-])\p{Nd}{1,16}[ \t]+/[ \t]+([\p{L}\p{M}]{2,24}(?:[ \t]+[\p{L}\p{M}]{2,24}){0,3})[ \t]*[:：]?[ \t]*$`)
	equalsLabel          = regexp.MustCompile(`^[ \t]*([\p{L}\p{M}]{2,}(?:[ \t]+[\p{L}\p{M}]+){0,3})[ \t]+$`)
	quantityPrefix       = regexp.MustCompile(`^\p{Nd}{1,2}[ \t]+`)
	columnWord           = regexp.MustCompile(`^[\p{L}\p{M}]{2,24}$`)
	headerValueRows      = regexp.MustCompile(`^[\p{L}\p{M}]{2,24}(?:[ \t]+[\p{L}\p{M}]{2,24}){0,5}[ \t]+\p{Nd}{1,4}(?:[./-]\p{Nd}{1,4}){2}[ \t]+\p{Nd}{1,2}:\p{Nd}{2}(?::\p{Nd}{2})?[ \t]+\p{Nd}`)
)

type labelSpan struct {
	text          string
	start, length int32
}

// Label spans use punctuated numeric runs to delimit merged OCR text.
// Their contents are never interpreted or emitted.
func labelSpans(text string) []labelSpan {
	return labelSpansInFragment(text, 0)
}

func labelSpansForBlock(text, kind string, breaks []int) []labelSpan {
	spans := labelSpans(text)
	hasEquals := strings.ContainsRune(text, '=')
	if len(breaks) == 0 && !hasEquals {
		return spans
	}
	chars := layoutRunes(text, breaks)
	var quantity []labelSpan
	if chars != nil {
		quantity = quantityLabelSpans(text, kind, breaks[0])
		if len(quantity) > 0 && int(quantity[0].start) == breaks[0] {
			// The ordinary span with the same endpoint includes the separate quantity.
			end := quantity[0].start + quantity[0].length
			kept := spans[:0]
			for _, span := range spans {
				if span.start != 0 || span.length != end {
					kept = append(kept, span)
				}
			}
			spans = kept
		}
	}
	seen := make(map[[2]int32]bool, len(spans))
	for _, span := range spans {
		seen[[2]int32{span.start, span.length}] = true
	}
	add := func(span labelSpan) {
		key := [2]int32{span.start, span.length}
		if !seen[key] {
			seen[key] = true
			spans = append(spans, span)
		}
	}
	if hasEquals {
		addEqualsSpans(text, add)
	}
	for _, span := range quantity {
		add(span)
	}
	if chars != nil {
		addLayoutSpans(chars, breaks, add)
		addPairedLeadingLabels(chars, breaks, add)
	}
	return spans
}

func layoutRunes(text string, breaks []int) []rune {
	if len(breaks) == 0 {
		return nil
	}
	chars := []rune(text)
	previous := 0
	for _, offset := range breaks {
		if offset <= previous || offset >= len(chars) {
			return nil
		}
		previous = offset
	}
	return chars
}

func quantityLabelSpans(text, kind string, start int) []labelSpan {
	if kind != "cell" || strings.ContainsAny(text, "\r\n") {
		return nil
	}
	prefix := quantityPrefix.FindStringIndex(text)
	if prefix == nil || utf8.RuneCountInString(text[:prefix[1]]) != start {
		return nil
	}
	label := text[prefix[1]:]
	first, _ := utf8.DecodeRuneInString(label)
	if !unicode.IsLetter(first) {
		return nil
	}
	return labelSpansInFragment(label, start)
}

func addLayoutSpans(chars []rune, breaks []int, add func(labelSpan)) {
	start := 0
	ends := append(append([]int(nil), breaks...), len(chars))
	for _, end := range ends {
		for _, span := range labelSpansInFragment(string(chars[start:end]), start) {
			last, _ := utf8.DecodeLastRuneInString(span.text)
			tail := int(span.start + span.length)
			for tail < end && (chars[tail] == ' ' || chars[tail] == '\t') {
				tail++
			}
			adjacentColon := tail < end && (chars[tail] == ':' || chars[tail] == '：')
			if !strings.ContainsRune(":：.．", last) && !adjacentColon {
				continue
			}
			add(span)
		}
		start = end
	}
}

func addPairedLeadingLabels(chars []rune, breaks []int, add func(labelSpan)) {
	if len(breaks) < 3 {
		return
	}
	second, tail := breaks[0], breaks[1]
	firstWord := strings.TrimRight(string(chars[:second]), " \t")
	secondWord := strings.TrimRight(string(chars[second:tail]), " \t")
	// Two structured values at the start of a numeric row support a paired header.
	if !columnWord.MatchString(firstWord) || !columnWord.MatchString(secondWord) || !headerValueRows.MatchString(string(chars[tail:])) {
		return
	}
	add(labelSpan{text: firstWord, start: 0, length: int32(utf8.RuneCountInString(firstWord))})
	add(labelSpan{text: secondWord, start: int32(second), length: int32(utf8.RuneCountInString(secondWord))})
}

func addEqualsSpans(text string, add func(labelSpan)) {
	lineStart, previousLine := 0, 0
	for _, indices := range lines.FindAllStringIndex(text, -1) {
		lineStart += utf8.RuneCountInString(text[previousLine:indices[0]])
		previousLine = indices[0]
		line := text[indices[0]:indices[1]]
		var fields []labelSpan
		start, segmentStart := 0, lineStart
		for end, cp := range line {
			if cp != '=' {
				continue
			}
			segment := line[start:end]
			if match := equalsLabel.FindStringSubmatchIndex(segment); match != nil {
				label := segment[match[2]:match[3]]
				fields = append(fields, labelSpan{
					text: label, start: int32(segmentStart + utf8.RuneCountInString(segment[:match[2]])),
					length: int32(utf8.RuneCountInString(label)),
				})
			}
			start = end + 1
			segmentStart += utf8.RuneCountInString(segment) + 1
		}
		// Multiple labels on one physical line establish the equals convention.
		if len(fields) > 1 {
			for _, field := range fields {
				if field.length <= labelLimit {
					add(field)
				}
			}
		}
	}
}

func labelSpansInFragment(text string, scalarStart int) []labelSpan {
	var spans []labelSpan
	lineStart, previousLine := scalarStart, 0
	for _, indices := range lines.FindAllStringIndex(text, -1) {
		lineStart += utf8.RuneCountInString(text[previousLine:indices[0]])
		previousLine = indices[0]
		line := text[indices[0]:indices[1]]
		offset := 0
		var previous rune
		for i, cp := range line {
			canStart := i >= offset && unicode.IsDigit(cp) && !unicode.IsLetter(previous) && !unicode.IsNumber(previous)
			previous = cp
			if !canStart {
				continue
			}
			if end := structuredRunEnd(line, i); end > i {
				if label, ok := windowLabel(line, offset, i, lineStart, true); ok {
					spans = append(spans, label)
				}
				// A spaced slash can separate a numeric reference from a printed label.
				if field := slashField.FindStringSubmatchIndex(line[offset:i]); field != nil {
					start, end := offset+field[2], offset+field[3]
					label := line[start:end]
					spans = append(spans, labelSpan{
						text: label, start: int32(lineStart + utf8.RuneCountInString(line[:start])),
						length: int32(utf8.RuneCountInString(label)),
					})
				}
				offset = end
			}
		}
		if label, ok := windowLabel(line, offset, len(line), lineStart, false); ok {
			spans = append(spans, label)
		}
	}
	return spans
}

func structuredRunEnd(line string, start int) int {
	position := digitEnd(line, start)
	if position == len(line) {
		return -1
	}
	colonSeparated := line[position] == ':'
	requiredSeparators := 2
	if colonSeparated {
		requiredSeparators = 1
	}
	end, separators := -1, 0
	for separators < separatorLimit && position < len(line) && isRunSeparator(line[position], colonSeparated) {
		next := digitEnd(line, position+1)
		if next == position+1 {
			break
		}
		position = next
		separators++
		if separators < requiredSeparators {
			continue
		}
		if isRunEnd(line, position) {
			end = position
		}
		if position == len(line) || !asciiLetter(line[position]) {
			continue
		}
		digits := digitEnd(line, position+1)
		if digits == position+1 {
			continue
		}
		for i := 0; i < separatorLimit && digits < len(line) && line[digits] == ':'; i++ {
			next := digitEnd(line, digits+1)
			if next == digits+1 {
				break
			}
			digits = next
			if isRunEnd(line, digits) {
				end = digits
			}
		}
	}
	return end
}

func asciiLetter(ch byte) bool {
	return ch >= 'A' && ch <= 'Z' || ch >= 'a' && ch <= 'z'
}

func isRunSeparator(ch byte, colonSeparated bool) bool {
	if colonSeparated {
		return ch == ':'
	}
	return ch == '.' || ch == '/' || ch == '-'
}

func digitEnd(line string, index int) int {
	for i := 0; i < segmentLimit && index < len(line); i++ {
		r, size := utf8.DecodeRuneInString(line[index:])
		if !unicode.IsDigit(r) {
			break
		}
		index += size
	}
	return index
}

func isRunEnd(line string, index int) bool {
	next, _ := utf8.DecodeRuneInString(line[index:])
	return next != ':' && !unicode.IsLetter(next) && !unicode.IsNumber(next)
}

func spaceRune(r rune) bool {
	// ECMAScript WhiteSpace and LineTerminator, including BOM.
	return r == 0xfeff || r >= '\t' && r <= '\r' || r != 0x85 && unicode.IsSpace(r)
}

func windowLabel(line string, offset, end, lineStart int, beforeRun bool) (labelSpan, bool) {
	raw := line[offset:end]
	start := 0
	if beforeRun {
		for _, reference := range referencePrefix.FindAllStringIndex(raw, -1) {
			left, right := reference[0], reference[1]
			if (left != 0 && raw[left-1] != ' ' && raw[left-1] != '\t') ||
				!strings.ContainsFunc(raw[left:right], unicode.IsNumber) {
				continue
			}
			next, _ := utf8.DecodeRuneInString(strings.TrimLeft(raw[right:], " \t—–|"))
			if unicode.IsLetter(next) {
				start = right
			}
		}
	}
	trimmed := strings.TrimLeftFunc(raw[start:], func(r rune) bool {
		return spaceRune(r) || strings.ContainsRune(",;|·—–", r)
	})
	field := trimmed
	if beforeRun {
		field = trailingRunSeparator.ReplaceAllString(field, "")
	}
	colon := strings.IndexAny(field, ":：")
	left := field
	if colon >= 0 {
		left = field[:colon]
	}
	label := strings.TrimRightFunc(left, spaceRune)
	units := 0
	for _, r := range label {
		units++
		if r >= 0x10000 {
			units++
		}
		if units > candidateLimit {
			return labelSpan{}, false
		}
	}
	if match := labeledAmount.FindStringSubmatch(label); match != nil {
		label = match[1]
	} else if colon >= 0 {
		label = trailingCurrencyHint.ReplaceAllString(label, "")
	}
	length := utf8.RuneCountInString(label)
	if length == 0 || length > labelLimit || !strings.ContainsFunc(label, unicode.IsLetter) {
		return labelSpan{}, false
	}
	indentEnd := end - len(trimmed)
	return labelSpan{
		text:   label,
		start:  int32(lineStart + utf8.RuneCountInString(line[:indentEnd])),
		length: int32(length),
	}, true
}

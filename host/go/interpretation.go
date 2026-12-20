package emon

import (
	"errors"
	"strings"
	"unicode"
	"unicode/utf8"

	"emon/port"
	"emon/recovery"
)

// OcrObservation is a normalized word. Boxes use top-left page centipoints.
// Page is one-based. Run and Line identify OCR evidence within the page.
type OcrObservation struct {
	Text                                                  string
	Page, Line, Left, Top, Right, Bottom, Confidence, Run int32
	SealStrip                                             bool
}

// PurchaseReread describes a single-page block. Crops are alternating
// description and price pairs followed by subtotal amount, total label,
// total amount. SubtotalWord indexes the primary reading. Dimensions are
// in centipoints. Keep the observations for source lookup.
type PurchaseReread struct {
	Width, Height, SubtotalWord int32
	Crops                       []OcrObservation
}

// OcrInterpretation maps annotation word IDs to primary words followed by
// the supplied crops. DisplacedIDs always refer to primary words.
type OcrInterpretation struct {
	Annotations             string
	Applied                 bool
	SourceIDs, DisplacedIDs []int32
}

func observationTape(words []OcrObservation, letters *port.Cells) (*port.Cells, error) {
	tape := port.NewCells()
	for i, word := range words {
		if len(word.Text) > 4096 || !utf8.ValidString(word.Text) {
			return nil, errors.New("invalid OCR text")
		}
		size := utf8.RuneCountInString(word.Text)
		if len(tape.V)+10+size > 262144 {
			return nil, errors.New("OCR input limit")
		}
		seal := int32(0)
		if word.SealStrip {
			seal = 1
		}
		tape.V = append(tape.V, word.Page, word.Line, word.Left, word.Top, word.Right, word.Bottom, word.Confidence, word.Run, seal, int32(size))
		var count int32
		for _, c := range word.Text {
			if letters != nil && unicode.IsLetter(c) {
				count++
			}
			port.CellsPush(tape, int32(c))
		}
		if letters != nil && i%2 == 0 && i < len(words)-3 {
			port.CellsPush(letters, count)
		}
	}
	return tape, nil
}

// InterpretOcr runs shared layout and semantic analysis without making OCR
// requests. Pass a compiled dictionary text pack, optional locale guess (""
// if unknown), and nil for ordinary interpretation. An invalid optional
// proposal falls back to the original words.
func InterpretOcr(words []OcrObservation, pack, localeGuess string, proposal *PurchaseReread) (OcrInterpretation, error) {
	if len(words) > 8192 || len(pack) > 4194304 || len(localeGuess) > 32 || !utf8.ValidString(pack) || !utf8.ValidString(localeGuess) {
		return OcrInterpretation{}, errors.New("invalid OCR input, dictionary or locale")
	}
	input, err := observationTape(words, nil)
	if err != nil {
		return OcrInterpretation{}, err
	}
	text := func(s string) *port.Cells {
		c := port.NewCells()
		for _, v := range s {
			port.CellsPush(c, int32(v))
		}
		return c
	}
	extra, letters := port.NewCells(), port.NewCells()
	var sub, width, height int32
	if proposal != nil && len(proposal.Crops) <= 31 {
		if tape, e := observationTape(proposal.Crops, letters); e == nil {
			extra, sub, width, height = tape, proposal.SubtotalWord, proposal.Width, proposal.Height
		}
	}
	ids, displaced := port.NewCells(), port.NewCells()
	var out strings.Builder
	status := recovery.RcInterpret(&out, input, text(pack), text(localeGuess), extra, letters, sub, width, height, ids, displaced)
	if status < 0 {
		return OcrInterpretation{}, errors.New("invalid word observation or dictionary")
	}
	return OcrInterpretation{Annotations: out.String(), Applied: status == 1, SourceIDs: ids.V, DisplacedIDs: displaced.V}, nil
}

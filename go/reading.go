package emon

// A READING FOR AN ADAPTER THAT IS APP CODE (DEVLOG D935). The OIL answer record is kin's (`oil`, an internal package); an app's adapter, for example one that calls a cloud OCR
// service, says what it read as words in lines and this builds the record through kin's own builders, so the registry's checks (`oil-record-check-bitmap`,
// `ad-answer-check`) hold it exactly as they hold a library's.

import (
	"github.com/3sln/emon/go/internal/adapters"
	"github.com/3sln/emon/go/internal/oil"
	"github.com/3sln/emon/go/internal/plan"
	"github.com/3sln/emon/go/port"
)

// ReadWord is one recognised word: its text, its box in the pixels of the bitmap the request named and its confidence, 0 to 1000 (-1 when the engine has none).
type ReadWord struct {
	Text       string
	X, Y, W, H int32
	Conf       int32
}

// LinesReading is the answer to req: one block of one line for each element of lines, in reading order, its words left to right. No lines is a page the engine read and found blank,
// which is an answer; an engine that could not read says so with `Reading{Status: AdapterFailed, Reason: ...}` instead, and the page is unread.
func LinesReading(req port.PlanRequest, lines [][]ReadWord) Reading {
	c := port.NewCells()
	at := oil.OilTessBegin(c, req.ID(), 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0)
	for _, words := range lines {
		if len(words) == 0 {
			continue
		}
		x0, y0, x1, y1 := words[0].X, words[0].Y, words[0].X+words[0].W, words[0].Y+words[0].H
		for _, w := range words[1:] {
			x0, y0 = min(x0, w.X), min(y0, w.Y)
			x1, y1 = max(x1, w.X+w.W), max(y1, w.Y+w.H)
		}
		oil.OilTessBlock(c, at, x0, y0, x1-x0, y1-y0, -1, 0, 0, 0, 0)
	}
	for _, words := range lines {
		if len(words) > 0 {
			adapters.AdReadingLine(c, at, int32(len(words)))
		}
	}
	n := int32(0)
	for _, words := range lines {
		if len(words) == 0 {
			continue
		}
		for _, w := range words {
			wi := oil.OilWord(c, at, w.X, w.Y, w.W, w.H, n, w.Conf, 0, 0, -1, 1)
			for _, cp := range w.Text {
				oil.OilWordCp(c, at, wi, int32(cp))
			}
		}
		n++
	}
	oil.OilEnd(c, at)
	return Reading{Rec: cellsVec(c)}
}

// RequestBitmap is the image an `ocr` request asks to have read (nil when it names none): 1 channel (grey) or 3 (RGB), `D` tightly packed after `Stride`.
func RequestBitmap(req port.PlanRequest, bm port.PlanBitmaps) *port.Bitmap {
	return bm[req.Field(plan.OcBitmap())]
}

// ReadingCaps is the capabilities `LinesReading` answers declare (words and lines with boxes and confidences). An adapter that answers with it registers `Caps: emon.ReadingCaps()`,
// because an answer is held to what its adapter registered (`ocr-adapter-invalid`).
func ReadingCaps() uint32 {
	c := port.NewCells()
	at := oil.OilTessBegin(c, 0, 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0)
	return uint32(oil.OilGet(c, at, oil.OhCaps()))
}

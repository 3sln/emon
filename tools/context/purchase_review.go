// Offline adapter for the Kin purchase review experiment. No reference labels
// enter this process. stdout contains OCR text and should stay local.
package main

import (
	"bufio"
	"bytes"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"math"
	"os"
	"os/exec"
	"strconv"
	"strings"

	"emon/lexicon"
	"emon/model"
	"emon/physical"
	"emon/port"
	"emon/recovery"
	"emon/semantic"
)

type reading struct{ words, text port.Cells }
type page struct {
	width, height int32
	pixels        []byte
	bridge        string
}
type report struct {
	Boxes           []int32
	Primary, Picked []string
	Requests        []int32
}

func check(err error) {
	if err != nil {
		panic(err)
	}
}
func load(file, bridge string) page {
	f, err := os.Open(file)
	check(err)
	defer f.Close()
	var head [24]byte
	check(binary.Read(f, binary.BigEndian, &head))
	w, h := int32(binary.BigEndian.Uint32(head[16:])), int32(binary.BigEndian.Uint32(head[20:]))
	if string(head[:8]) != "\x89PNG\r\n\x1a\n" || w <= 0 || h <= 0 || w > 8192 || h > 8192 || w*h > 32000000 {
		panic("expected a bounded PNG")
	}
	pixels, err := exec.Command("magick", file, "-depth", "8", "gray:-").Output()
	check(err)
	if len(pixels) != int(w*h) {
		panic("wrong grayscale size")
	}
	return page{w, h, pixels, bridge}
}

func (p page) read(scale, l, t, r, b int32) reading {
	var input bytes.Buffer
	fmt.Fprintln(&input, (r-l)*scale, (b-t)*scale)
	if scale == 1 && l == 0 && t == 0 && r == p.width && b == p.height {
		input.Write(p.pixels)
	} else {
		for y := t; y < b; y++ {
			for j := int32(0); j < scale; j++ {
				for x := l; x < r; x++ {
					for k := int32(0); k < scale; k++ {
						input.WriteByte(p.pixels[y*p.width+x])
					}
				}
			}
		}
	}
	cmd := exec.Command(p.bridge, "--boxes")
	cmd.Stdin = &input
	cmd.Stderr = os.Stderr
	data, err := cmd.Output()
	check(err)
	var doc reading
	for _, word := range strings.Split(strings.TrimSpace(string(data)), "\t") {
		if word == "" {
			continue
		}
		f := strings.Fields(word)
		if len(f) != 11 {
			panic("invalid Vision word")
		}
		num := func(k int) float64 { v, e := strconv.ParseFloat(f[k], 64); check(e); return v }
		var fields [19]int32
		fields[0] = 1
		fields[1], fields[2] = p.width*24, p.height*24
		for j := 2; j < 10; j += 2 {
			x := l*24 + int32(math.Round(num(j)*24/float64(scale)))
			y := t*24 + int32(math.Round(num(j+1)*24/float64(scale)))
			fields[1], fields[2] = min(fields[1], x), min(fields[2], y)
			fields[3], fields[4] = max(fields[3], x), max(fields[4], y)
		}
		fields[11] = int32(len(doc.text.V))
		for _, c := range f[10] {
			doc.text.V = append(doc.text.V, int32(c))
		}
		fields[12] = int32(len(doc.text.V)) - fields[11]
		fields[13], fields[14] = int32(num(0)), int32(math.Round(num(1)*1000))
		doc.words.V = append(doc.words.V, fields[:]...)
	}
	return doc
}

func (p page) review(keys, index *port.Cells) report {
	page := p.read(1, 0, 0, p.width, p.height)
	empty := port.NewCells
	nodes, attrs, tape, links := empty(), empty(), empty(), empty()
	model.ModelInit(nodes, attrs, empty(), empty(), empty(), empty(), empty())
	physical.RdLayout(&page.words, &page.text, links)
	semantic.SiInterpret(&strings.Builder{}, &page.words, &page.text, links, keys, index, empty(), empty(), nodes, attrs, empty(), empty(), empty(), empty(), tape, empty(), empty(), empty(), empty())
	boxes, jobs := empty(), empty()
	count := recovery.RcReviewPlan(&page.words, &page.text, tape, p.width, p.height, boxes)
	var result report
	if count == 0 {
		return result
	}
	result.Boxes = boxes.V
	read := func(view int32) reading {
		if recovery.RcReviewCrop(boxes, p.width, p.height, view, jobs) == 0 {
			return reading{}
		}
		job := jobs.V[len(jobs.V)-7:]
		return p.read(job[1], job[2], job[3], job[4], job[5])
	}
	band := read(1)
	for row := int32(0); row < count; row++ {
		var strip *reading
		for cell := 2 * row; cell < 2*row+2; cell++ {
			text := func(doc *reading) *port.Cells {
				value := empty()
				recovery.RcReviewText(boxes, cell, &doc.words, &doc.text, value)
				return value
			}
			a, b := text(&page), text(&band)
			picked := a
			if recovery.RcReviewStage(a, b, empty(), empty(), 1) == 1 {
				if strip == nil {
					v := read(2 + row)
					strip = &v
				}
				c := text(strip)
				if recovery.RcReviewStage(a, b, c, empty(), 2) == 2 {
					native := read(10 + cell)
					d := text(&native)
					if recovery.RcReviewStage(a, b, c, d, 3) == 3 {
						picked = d
					}
				}
			}
			result.Primary = append(result.Primary, string(a.V))
			result.Picked = append(result.Picked, string(picked.V))
		}
	}
	result.Requests = jobs.V
	return result
}

func main() {
	if len(os.Args) != 3 {
		panic("usage: purchase-review vision-crops dictionary.lex < image-paths")
	}
	raw, err := os.ReadFile(os.Args[2])
	check(err)
	keys, index := port.NewCells(), port.NewCells()
	if lexicon.LxBuild(&port.Cells{V: []rune(string(raw))}, keys, index, port.NewCells()) < 0 {
		panic("bad dictionary")
	}
	lines := bufio.NewScanner(os.Stdin)
	out := json.NewEncoder(os.Stdout)
	for lines.Scan() {
		check(out.Encode(load(lines.Text(), os.Args[1]).review(keys, index)))
	}
	check(lines.Err())
}

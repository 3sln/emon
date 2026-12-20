package emon

import (
	"encoding/json"
	"reflect"
	"strings"
	"testing"
)

func TestInterpretOcr(t *testing.T) {
	const pack = "010en--\ttotal\n020en--\tsubtotal\n"
	word := func(s string, x, y, r, b int32) OcrObservation {
		return OcrObservation{Text: s, Page: 1, Line: y, Left: x, Top: y, Right: r, Bottom: b, Confidence: 990}
	}
	simple := []OcrObservation{word("Total", 0, 0, 4000, 1000), word("8.25", 5000, 0, 8000, 1000)}
	plain, err := InterpretOcr(simple, pack, "en-US", nil)
	if err != nil || !json.Valid([]byte(plain.Annotations)) || !strings.Contains(plain.Annotations, `"role":"total"`) || !strings.Contains(plain.Annotations, "8.25") {
		t.Fatal("normalized total", err)
	}
	if _, err := InterpretOcr(simple, "bad", "", nil); err == nil {
		t.Fatal("bad pack accepted")
	}
	simple[0].Right = 0
	if _, err := InterpretOcr(simple, pack, "", nil); err == nil {
		t.Fatal("bad box accepted")
	}
	primary := []OcrObservation{word("Subtotal", 10, 40, 60, 50), word("merged", 10, 10, 60, 35), word("🍊", 10, 0, 60, 5)}
	block := PurchaseReread{120, 80, 0, []OcrObservation{
		word("Tea", 10, 10, 60, 20), word("1.20T", 80, 10, 110, 20),
		word("Cake", 10, 25, 60, 35), word("2,30", 80, 25, 110, 35),
		word("3.50", 80, 40, 110, 50), word("Total", 10, 55, 60, 65), word("3.50", 80, 55, 110, 65),
	}}
	got, err := InterpretOcr(primary, pack, "en-US", &block)
	if err != nil || !got.Applied || !reflect.DeepEqual(got.SourceIDs, []int32{3, 4, 5, 6, 0, 7, 8, 9, 2}) || !reflect.DeepEqual(got.DisplacedIDs, []int32{1}) || !strings.Contains(got.Annotations, "3.50") {
		t.Fatal("projected rows", got, err)
	}
	var result struct {
		Sections []struct {
			Tables []struct {
				Annotations struct{ Role string }
				Rows        []struct {
					Cells []struct{ Column, Value string }
				}
			}
		}
	}
	if err := json.Unmarshal([]byte(got.Annotations), &result); err != nil {
		t.Fatal(err)
	}
	var pairs []string
	for _, section := range result.Sections {
		for _, table := range section.Tables {
			if table.Annotations.Role != "line_items" {
				continue
			}
			for _, row := range table.Rows {
				for _, cell := range row.Cells {
					if cell.Column == "description" || cell.Column == "line_total" {
						pairs = append(pairs, cell.Value)
					}
				}
			}
		}
	}
	if !reflect.DeepEqual(pairs, []string{"Tea", "1.20", "Cake", "2,30"}) {
		t.Fatal("projected table", pairs)
	}
	block.Crops[6].Text = "4.50"
	fallback, err := InterpretOcr(primary, pack, "en-US", &block)
	original, e := InterpretOcr(primary, pack, "en-US", nil)
	if err != nil || e != nil || !reflect.DeepEqual(fallback, original) {
		t.Fatal("rejected proposal changed result")
	}
}

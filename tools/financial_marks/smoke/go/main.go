package main

import (
	"encoding/json"
	"os"
	"strings"

	emon "github.com/3sln/emon/go"
	financial "github.com/3sln/emon/go-financial-marks"
)

func main() {
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		panic(err)
	}
	manifestBytes, err := os.ReadFile(os.Args[2])
	if err != nil {
		panic(err)
	}
	var manifest struct {
		Model      string `json:"model"`
		Dimensions int    `json:"dimensions"`
	}
	if err := json.Unmarshal(manifestBytes, &manifest); err != nil {
		panic(err)
	}
	projection, err := financial.LoadDefaultEmbedding()
	if err != nil {
		panic(err)
	}
	if projection.Model() != manifest.Model || projection.Dimensions() != manifest.Dimensions {
		panic("expected the pinned bundled financial projection")
	}
	payable := []financial.EmbeddingTerm{{Text: "Amount Due", MinCosine: 0.89}}
	recognizer, err := financial.NewDefaultEmbeddingRecognizer(map[string]financial.EmbeddingRule{
		"payable": {Include: payable},
		"total":   {Include: []financial.EmbeddingTerm{{Text: "Grand Total", MinCosine: 0.80}}},
		"excluded": {
			Include: payable,
			Exclude: []financial.EmbeddingTerm{{Text: "Total due", MinCosine: 0.95}},
		},
	})
	if err != nil {
		panic(err)
	}
	original, err := emon.NewEngine(emon.DefaultConfig()).Convert(
		[]emon.Input{emon.BytesInput(input)}, emon.DefaultOptions(),
	)
	if err != nil {
		panic(err)
	}
	beforeJSON, beforeHTML := original.ToJSON(emon.JSONOptions{}), original.ToHTML(emon.DefaultHTMLOptions())
	marks, err := recognizer.Marks([]byte(beforeJSON))
	if err != nil {
		panic(err)
	}
	if len(marks) != 2 || marks[0].NodeID != marks[1].NodeID ||
		marks[0].Tag != "payable" || marks[1].Tag != "total" {
		panic("expected two projection tags on the invoice's Total due label")
	}
	for i, mark := range marks {
		wantTerm := []string{"Amount Due", "Grand Total"}[i]
		if mark.Source != "financial" || mark.Start != 0 || mark.Length != 9 || mark.Confidence == nil || mark.Term == nil || *mark.Term != wantTerm {
			panic("expected the printed Total due span, with financial provenance")
		}
	}
	marked, err := recognizer.Annotate(original)
	if err != nil {
		panic(err)
	}
	json, html := marked.ToJSON(emon.JSONOptions{}), marked.ToHTML(emon.DefaultHTMLOptions())
	if !strings.Contains(json, `"tag":"payable","source":"financial","start":0,"length":9`) ||
		!strings.Contains(json, `"tag":"total","source":"financial","start":0,"length":9`) ||
		!strings.Contains(html, `data-emon-marks="[{&quot;tag&quot;:&quot;payable&quot;`) ||
		original.ToJSON(emon.JSONOptions{}) != beforeJSON || original.ToHTML(emon.DefaultHTMLOptions()) != beforeHTML {
		panic("expected financial marks in native JSON and HTML and an unchanged original Model")
	}
}

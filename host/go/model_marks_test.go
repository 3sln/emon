package emon

import (
	"html"
	"math"
	"strings"
	"testing"
)

func TestWithMarksForksModelAndValidatesScalarSpans(t *testing.T) {
	engine := NewEngine(DefaultConfig())
	options := DefaultOptions()
	options.KeepEvidence = true
	m, err := engine.Convert(one(BytesInput(synth(t, "initial-cjk"))), options)
	original := must(t, m, err)
	headingKind, _ := KindNamed("heading")
	heading := original.Find(headingKind)[0]
	if heading.Text() != "港町の一日" {
		t.Fatalf("unexpected heading text %q", heading.Text())
	}
	jsonOptions, htmlOptions := JSONOptions{}, DefaultHTMLOptions()
	oldJSON, oldHTML := original.ToJSON(jsonOptions), original.ToHTML(htmlOptions)
	tiny := math.SmallestNonzeroFloat64
	first := Mark{NodeID: heading.ID(), Start: 1, Length: 1, Tag: "initial", Source: "test/go.v1", Confidence: &tiny}
	last := Mark{NodeID: heading.ID(), Start: 4, Length: 1, Tag: "last", Source: "test/go.v1"}
	overlapping := Mark{NodeID: heading.ID(), Start: 1, Length: 1, Tag: "second", Source: "test/go.v1"}

	outOfRange := first
	outOfRange.Start = 5
	invalidNode := first
	invalidNode.NodeID = original.Root().ID()
	invalidTag := first
	invalidTag.Tag = "good\n"
	invalidConfidence := first
	bad := math.NaN()
	invalidConfidence.Confidence = &bad
	for _, invalid := range []Mark{outOfRange, invalidNode, invalidTag, invalidConfidence} {
		if fork, err := original.WithMarks([]Mark{invalid}); err == nil || fork != nil {
			t.Fatalf("accepted invalid mark %+v", invalid)
		}
	}

	fork, err := original.WithMarks([]Mark{last, first, overlapping})
	if err != nil {
		t.Fatal(err)
	}
	tiny = 0.5
	if fork == original || fork.core != original.core || fork.Source() != original.Source() {
		t.Fatal("the fork must share the original sealed document")
	}
	if baseEvidence, _ := original.Evidence(); baseEvidence == "" {
		t.Fatal("the conversion did not retain evidence")
	} else if got, ok := fork.Evidence(); !ok || got != baseEvidence {
		t.Fatal("the fork lost the original evidence")
	}

	markedJSON := fork.ToJSON(jsonOptions)
	_, afterMarks, ok := strings.Cut(markedJSON, `"marks":`)
	markArray, _, end := strings.Cut(afterMarks, "]")
	if !ok || !end {
		t.Fatal("marked JSON did not contain a mark array")
	}
	markArray += "]"
	second, lastIndex := strings.Index(markArray, `"tag":"second"`), strings.Index(markArray, `"tag":"last"`)
	if !strings.Contains(markArray, `"confidence":0.`+strings.Repeat("0", 323)+"5") ||
		!strings.HasPrefix(markArray, `[{"tag":"initial"`) ||
		second < 0 || lastIndex < second {
		t.Fatalf("unexpected marks or order: %s", markArray)
	}
	_, afterAttribute, ok := strings.Cut(fork.ToHTML(htmlOptions), `data-emon-marks="`)
	attribute, _, end := strings.Cut(afterAttribute, `"`)
	if !ok || !end || html.UnescapeString(attribute) != markArray {
		t.Fatal("HTML mark data differs from JSON")
	}
	cleared, err := fork.WithMarks(nil)
	if err != nil {
		t.Fatal(err)
	}
	if original.ToJSON(jsonOptions) != oldJSON || original.ToHTML(htmlOptions) != oldHTML ||
		cleared.ToJSON(jsonOptions) != oldJSON || cleared.ToHTML(htmlOptions) != oldHTML ||
		fork.ToJSON(jsonOptions) != markedJSON {
		t.Fatal("marking or clearing changed another Model")
	}
}

func TestMarkCandidatesOfABlockAndOfAModel(t *testing.T) {
	got := MarkCandidates(7, "Receipt Date: 27/11/2026  TOTAL (€) 6,60", []int32{8})
	want := []MarkCandidate{{7, 0, 7, "Receipt"}, {7, 8, 4, "Date"}, {7, 26, 9, "TOTAL (€)"}}
	if len(got) != len(want) {
		t.Fatalf("got %+v, want %+v", got, want)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Fatalf("got %+v, want %+v", got, want)
		}
	}
	if broken := MarkCandidates(1, "Receipt Date", []int32{8, 8}); len(broken) != 1 || broken[0].Text != "Receipt Date" {
		t.Fatalf("malformed breaks must be ignored: %+v", broken)
	}
	engine := NewEngine(DefaultConfig())
	m, err := engine.Convert(one(BytesInput(synth(t, "initial-cjk"))), DefaultOptions())
	original := must(t, m, err)
	headingKind, _ := KindNamed("heading")
	heading := original.Find(headingKind)[0]
	candidates := original.MarkCandidates()
	if len(candidates) == 0 || candidates[0] != (MarkCandidate{heading.ID(), 0, 5, "港町の一日"}) {
		t.Fatalf("unexpected model candidates %+v", candidates)
	}
	var perNode []MarkCandidate
	for _, kind := range []string{"heading", "paragraph", "cell"} {
		k, _ := KindNamed(kind)
		for _, n := range original.Find(k) {
			perNode = append(perNode, MarkCandidates(n.ID(), n.Text(), nil)...)
		}
	}
	if len(perNode) != len(candidates) {
		t.Fatalf("a Model without layout breaks must offer what its blocks offer: %d, want %d", len(candidates), len(perNode))
	}
}

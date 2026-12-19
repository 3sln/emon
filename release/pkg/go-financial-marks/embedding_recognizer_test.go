package financialmarks

import (
	"crypto/sha256"
	"encoding/hex"
	"math"
	"reflect"
	"strings"
	"testing"
)

func TestEmbeddingRecognizerUsesCandidateTextAndEveryApplicableTag(t *testing.T) {
	fields := fixtureProjectionManifest()
	embedding, err := LoadEmbedding(encodeProjectionManifest(t, fields), fixtureProjectionWeights())
	if err != nil {
		t.Fatal(err)
	}
	primary := []EmbeddingTerm{{Text: "Subtotal", MinCosine: 0.9}, {Text: "Total", MinCosine: 0.9}}
	exclusions := []EmbeddingTerm{{Text: "Payment", MinCosine: 0.99}, {Text: "Tax", MinCosine: 0.56}}
	rules := map[string]EmbeddingRule{
		"receipt/total": {Include: primary},
		"payable":       {Include: []EmbeddingTerm{{Text: "Amount Due", MinCosine: 0.58}}},
		"strict":        {Include: []EmbeddingTerm{{Text: "Amount Due", MinCosine: 0.6}}},
		"vetoed":        {Include: []EmbeddingTerm{{Text: "Total", MinCosine: 0.9}}, Exclude: exclusions},
		"narrow": {
			Include: []EmbeddingTerm{{Text: "Total", MinCosine: 0.9}},
			Exclude: []EmbeddingTerm{{Text: "Payment", MinCosine: 0.99}, {Text: "Tax", MinCosine: 0.59}},
		},
	}
	recognizer, err := embedding.Recognizer("test.projection", rules)
	if err != nil {
		t.Fatal(err)
	}
	clear(primary)
	clear(exclusions)
	clear(rules)

	document := []byte(`{"emon":"1.3","profile":"receipt","body":{"id":0,"kind":"document","children":[
		{"id":1,"kind":"heading","level":2,"text":"Total","marks":[
			{"tag":"old","source":"test.projection","start":0,"length":5},
			{"tag":"other","source":"app","start":0,"length":5}]},
		{"id":2,"kind":"paragraph","text":"Total: 46.80"},
		{"id":3,"kind":"paragraph","text":"Total: 20:35"},
		{"id":4,"kind":"paragraph","text":"Total: 82971045"},
		{"id":5,"kind":"paragraph","text":"Subtotal"},
		{"id":6,"kind":"paragraph","text":"🧾"}]},
		"furniture":[{"id":7,"kind":"paragraph","text":"Total","marks":[
			{"tag":"furniture","source":"test.projection","start":0,"length":5}]}]}`)
	marks, err := recognizer.Marks(document)
	if err != nil {
		t.Fatal(err)
	}
	want := []Mark{{NodeID: 1, Tag: "other", Source: "app", Start: 0, Length: 5}}
	for node := int32(1); node <= 4; node++ {
		for _, tag := range []string{"narrow", "payable", "receipt/total"} {
			want = append(want, Mark{NodeID: node, Tag: tag, Source: "test.projection", Start: 0, Length: 5})
		}
	}
	want = append(want,
		Mark{NodeID: 5, Tag: "receipt/total", Source: "test.projection", Start: 0, Length: 8},
		Mark{NodeID: 7, Tag: "furniture", Source: "test.projection", Start: 0, Length: 5},
	)
	for i := range marks {
		mark := &marks[i]
		if mark.Source == "test.projection" && mark.NodeID != 7 {
			if mark.Confidence == nil || mark.Term == nil || *mark.Confidence < 0 || *mark.Confidence > 1 {
				t.Fatalf("missing score and term: %+v", mark)
			}
			mark.Confidence, mark.Term = nil, nil
		}
	}
	if !reflect.DeepEqual(marks, want) {
		t.Fatalf("Marks = %+v, want %+v", marks, want)
	}
}

func TestEmbeddingRecognizerIncludesAndVetoesAtExactCutoff(t *testing.T) {
	fields := fixtureProjectionManifest()
	weights := make([]byte, 16)
	checksum := sha256.Sum256(weights)
	fields["dimensions"] = 1
	fields["bias"] = []float64{1}
	fields["weights_sha256"] = hex.EncodeToString(checksum[:])
	embedding, err := LoadEmbedding(encodeProjectionManifest(t, fields), weights)
	if err != nil {
		t.Fatal(err)
	}
	// A one-axis bias yields exactly [1] for every nonempty projection.
	recognizer, err := embedding.Recognizer("financial", map[string]EmbeddingRule{
		"included": {Include: []EmbeddingTerm{{Text: "Total", MinCosine: 1}}},
		"vetoed": {
			Include: []EmbeddingTerm{{Text: "Total", MinCosine: 1}},
			Exclude: []EmbeddingTerm{{Text: "Subtotal", MinCosine: 1}},
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	marks, err := recognizer.Marks([]byte(`{"emon":"1.3","body":{"id":0,"kind":"document","children":[{"id":1,"kind":"paragraph","text":"Amount Due"}]}}`))
	confidence, term := 1.0, "Total"
	want := []Mark{{NodeID: 1, Tag: "included", Source: "financial", Start: 0, Length: 10, Confidence: &confidence, Term: &term}}
	if err != nil || !reflect.DeepEqual(marks, want) {
		t.Fatalf("Marks = %+v, %v, want %+v", marks, err, want)
	}
}

func TestEmbeddingRecognizerValidatesEveryTermAtConstruction(t *testing.T) {
	embedding, err := LoadEmbedding(
		encodeProjectionManifest(t, fixtureProjectionManifest()),
		fixtureProjectionWeights(),
	)
	if err != nil {
		t.Fatal(err)
	}
	valid := []EmbeddingTerm{{Text: "Total", MinCosine: 0.9}}
	for _, trial := range []struct {
		source string
		mark   map[string]EmbeddingRule
	}{
		{"bad\n", map[string]EmbeddingRule{"total": {Include: valid}}},
		{"financial", nil},
		{"financial", map[string]EmbeddingRule{"bad tag": {Include: valid}}},
		{"financial", map[string]EmbeddingRule{"total": {}}},
	} {
		if recognizer, err := embedding.Recognizer(trial.source, trial.mark); err == nil || recognizer != nil {
			t.Errorf("accepted invalid source or rules: %q, %v", trial.source, trial.mark)
		}
	}
	for _, invalid := range []EmbeddingTerm{
		{Text: "", MinCosine: 0.8},
		{Text: " ", MinCosine: 0.8},
		{Text: "🧾", MinCosine: 0.8},
		{Text: strings.Repeat("𠀀", 121), MinCosine: 0.8},
		{Text: "Total", MinCosine: math.NaN()},
		{Text: "Total", MinCosine: math.Inf(1)},
		{Text: "Total", MinCosine: -1.1},
		{Text: "Total", MinCosine: 1.1},
	} {
		for _, rule := range []EmbeddingRule{
			{Include: []EmbeddingTerm{invalid}},
			{Include: valid, Exclude: []EmbeddingTerm{invalid}},
		} {
			if recognizer, err := embedding.Recognizer("financial", map[string]EmbeddingRule{"total": rule}); err == nil || recognizer != nil {
				t.Errorf("accepted invalid term: %+v", invalid)
			}
		}
	}
	if recognizer, err := (*Embedding)(nil).Recognizer("financial", map[string]EmbeddingRule{"total": {Include: valid}}); err == nil || recognizer != nil {
		t.Error("accepted nil embedding")
	}
}

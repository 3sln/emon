package financialmarks

import (
	"encoding/json"
	"math"
	"slices"
	"strings"
	"testing"
)

func fixtureProjectionWeights() []byte {
	weights := make([]byte, 64)
	for i := range weights {
		weights[i] = byte(i*53 + 191)
	}
	return weights
}

func fixtureProjectionManifest() map[string]any {
	return map[string]any{
		"format":         "emon-label-embedding/1",
		"model":          "projection-fixture",
		"buckets":        16,
		"dimensions":     4,
		"weight_scale":   0.017,
		"weights_sha256": "d05c9e03509d9dca5373479b0cad2e776e1eda37e12952d6c0d891b6fbfaedf2",
	}
}

func encodeProjectionManifest(t *testing.T, fields map[string]any) []byte {
	t.Helper()
	manifest, err := json.Marshal(fields)
	if err != nil {
		t.Fatal(err)
	}
	return manifest
}

func checkProjection(t *testing.T, embedding *Embedding, text string, expected []float64) {
	t.Helper()
	actual := embedding.Embed(text)
	if len(actual) != len(expected) {
		t.Fatalf("Embed(%q) = %v, want %v", text, actual, expected)
	}
	var squared float64
	for i := range actual {
		if math.Abs(actual[i]-expected[i]) > 1e-12 || math.IsNaN(actual[i]) {
			t.Fatalf("Embed(%q) = %v, want %v", text, actual, expected)
		}
		squared += actual[i] * actual[i]
	}
	if math.Abs(math.Sqrt(squared)-1) > 2e-6 {
		t.Fatalf("Embed(%q) is not a unit vector: %v", text, actual)
	}
}

func TestEmbeddingProjectionParity(t *testing.T) {
	fields := fixtureProjectionManifest()
	embedding, err := LoadEmbedding(encodeProjectionManifest(t, fields), fixtureProjectionWeights())
	if err != nil {
		t.Fatal(err)
	}
	if embedding.Model() != "projection-fixture" || embedding.Dimensions() != 4 {
		t.Fatalf("unexpected embedding identity: %s/%d", embedding.Model(), embedding.Dimensions())
	}
	// Kin Q30 references shared with test/driver/wasm/financial-embedding.mjs.
	for _, row := range []struct {
		text   string
		vector []float64
	}{
		{"Total", []float64{-0.5515216048806906, -0.09311403706669807, -0.09311403706669807, 0.8237010985612869}},
		{"TOTAL A PAGAR", []float64{-0.7269746121019125, 0.1781190810725093, 0.022782613523304462, 0.6627688501030207}},
		{"Samlet beløb", []float64{-0.0571745028719306, -0.34304701909422874, 0.8347477484494448, -0.42690289951860905}},
		{"YHTEENSA\u0308", []float64{0.8442814731970429, -0.05524941999465227, -0.07078841514885426, -0.5283233597874641}},
		{"KAẞENBON", []float64{0.04772793687880039, 0.67879918217659, -0.7265273481607437, -0.09545610193163157}},
		{"合　計", []float64{0.23663157504051924, 0.38078645057976246, 0.5249413251876831, -0.7234942335635424}},
		{"𠀀 𠀀", []float64{-0.6225290102884173, 0.052423412911593914, 0.7273760121315718, 0.2839606162160635}},
		{"14:35", []float64{-0.2620238810777664, 0.7635446609929204, 0.2715089153498411, -0.5240477630868554}},
	} {
		checkProjection(t, embedding, row.text, row.vector)
	}
	if !slices.Equal(embedding.Embed("Ｔｏｔａｌ"), embedding.Embed("Total")) {
		t.Fatal("compatibility width normalization changed the embedding")
	}

	delete(fields, "weight_scale")
	fields["weight_scales"] = []float64{0.031, 0.1, 0.05, 0.012}
	fields["bias"] = []float64{0.075, -0.2, 0.99, 0}
	affine, err := LoadEmbedding(encodeProjectionManifest(t, fields), fixtureProjectionWeights())
	if err != nil {
		t.Fatal(err)
	}
	checkProjection(t, affine, "Total", []float64{-0.7493293583393097, -0.4809623630717397, 0.08928501326590776, 0.44632858596742153})
	checkProjection(t, affine, "TOTAL A PAGAR", []float64{-0.747845440171659, 0.565009000711143, 0.22186919674277306, 0.2688235342502594})
	checkProjection(t, affine, "Samlet beløb", []float64{-0.014147074893116951, -0.5658916458487511, 0.8205427788197994, -0.07922475412487984})
	for _, text := range []string{"", "🧾", "---", strings.Repeat("𠀀", 121), "\xff"} {
		if got := affine.Embed(text); got != nil {
			t.Errorf("Embed(%q) = %v, want nil", text, got)
		}
	}
}

func TestEmbeddingCopiesWeightsAndReturnsDistinctResults(t *testing.T) {
	weights := make([]byte, 68)
	copy(weights[3:], fixtureProjectionWeights())
	fields := fixtureProjectionManifest()
	embedding, err := LoadEmbedding(encodeProjectionManifest(t, fields), weights[3:67])
	if err != nil {
		t.Fatal(err)
	}
	original := embedding.Embed("Total")
	clear(weights)
	changed := embedding.Embed("Total")
	clear(changed)
	if !slices.Equal(embedding.Embed("Total"), original) || slices.Equal(changed, original) {
		t.Fatal("the projection or its previous result shared mutable storage")
	}

	fields["weight_scale"] = math.MaxFloat64
	scaled, err := LoadEmbedding(encodeProjectionManifest(t, fields), fixtureProjectionWeights())
	if err != nil || !slices.Equal(scaled.Embed("Total"), original) {
		t.Fatalf("common scale changed the unit vector: %v", err)
	}

	fields["weights_sha256"] = "f5a5fd42d16a20302798ef6ed309979b43003d2320d9f0e8ea9831a92759fb4b"
	zero, err := LoadEmbedding(encodeProjectionManifest(t, fields), make([]byte, 64))
	if err != nil || zero.Embed("Total") != nil {
		t.Fatalf("zero projection did not abstain: %v", err)
	}

	fields["weight_scale"] = 1
	fields["bias"] = []float64{0, 0, 1e-310, 0}
	tiny, err := LoadEmbedding(encodeProjectionManifest(t, fields), make([]byte, 64))
	if err != nil {
		t.Fatal(err)
	}
	if tiny.Embed("Total") != nil {
		t.Fatal("sub-Q24 bias must round to zero")
	}
}

func TestEmbeddingRejectsInvalidManifestOrWeights(t *testing.T) {
	for _, invalid := range []struct {
		key   string
		value any
	}{
		{"format", "emon-financial-label-pack/1"},
		{"model", "bad\n"}, {"model", ""},
		{"buckets", 0}, {"buckets", 6}, {"buckets", 65537},
		{"dimensions", 1.5}, {"dimensions", 257},
		{"weight_scale", nil}, {"weight_scale", 0}, {"weight_scale", json.RawMessage(`1e999`)},
		{"weight_scales", []int{1, 1, 1, 1}},
		{"bias", nil}, {"bias", []int{0, 0, 0}}, {"bias", []any{0, nil, 0, 0}},
		{"weights_sha256", strings.Repeat("g", 64)}, {"weights_sha256", strings.Repeat("0", 64)},
	} {
		fields := fixtureProjectionManifest()
		fields[invalid.key] = invalid.value
		if result, err := LoadEmbedding(encodeProjectionManifest(t, fields), fixtureProjectionWeights()); result != nil || err == nil {
			t.Errorf("manifest accepted %s=%v", invalid.key, invalid.value)
		}
	}

	fields := fixtureProjectionManifest()
	manifest := encodeProjectionManifest(t, fields)
	if _, err := LoadEmbedding(manifest, fixtureProjectionWeights()[1:]); err == nil {
		t.Error("accepted short weights")
	}
	if _, err := LoadEmbedding(manifest, make([]byte, 64)); err == nil {
		t.Error("accepted weights with wrong checksum")
	}
	delete(fields, "weight_scale")
	for _, invalid := range []any{nil, []float64{1, 1, 1}, []float64{0, 1, 1, 1}, []any{1, nil, 1, 1}} {
		fields["weight_scales"] = invalid
		if _, err := LoadEmbedding(encodeProjectionManifest(t, fields), fixtureProjectionWeights()); err == nil {
			t.Errorf("accepted invalid per-axis scales %v", invalid)
		}
	}
}

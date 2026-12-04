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
	if math.Abs(math.Sqrt(squared)-1) > 1e-12 {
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
	// Independent Python references shared with test/driver/wasm/financial-embedding.mjs.
	for _, row := range []struct {
		text   string
		vector []float64
	}{
		{"Total", []float64{-0.551521597251425, -0.09311403589959123, -0.09311403589959123, 0.8237010868040763}},
		{"TOTAL A PAGAR", []float64{-0.7269745582474839, 0.17811912253357157, 0.022782678463596363, 0.6627688280318942}},
		{"Samlet beløb", []float64{-0.057174499862691304, -0.34304699917614784, 0.834747697995293, -0.42690293230809506}},
		{"YHTEENSA\u0308", []float64{0.8442813447092694, -0.055249494950299835, -0.07078841540507166, -0.5283232954622422}},
		{"KAẞENBON", []float64{0.04772806710598294, 0.6787991766184239, -0.7265272437244069, -0.09545613421196587}},
		{"合　計", []float64{0.2366315616796612, 0.3807864210937077, 0.5249412805077541, -0.7234942000780445}},
		{"𠀀 𠀀", []float64{-0.6225289909534403, 0.05242349397502655, 0.7273759789034933, 0.2839605923647271}},
		{"14:35", []float64{-0.26202385848165016, 0.763544637385442, 0.27150888503302206, -0.5240477169633003}},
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
	checkProjection(t, affine, "Total", []float64{-0.7493290877315237, -0.4809622427823542, 0.08928522897035238, 0.44632878820990474})
	checkProjection(t, affine, "TOTAL A PAGAR", []float64{-0.7478452572206578, 0.5650089313679258, 0.22186998397320346, 0.26882352750228744})
	checkProjection(t, affine, "Samlet beløb", []float64{-0.014147286173468812, -0.5658914469387525, 0.8205425980611912, -0.07922480257142536})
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
	checkProjection(t, tiny, "Total", []float64{0, 0, 1, 0})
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

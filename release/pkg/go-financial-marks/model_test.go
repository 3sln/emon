package financialmarks

import (
	"encoding/json"
	"math"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
)

const weightHash = "bb9088087ca29d9835198535aa3e8e6288c0fa0690b901a1736d6837a94a61f3"
const zeroHash = "6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d"

func pointer(v float64) *float64 { return &v }
func intPointer(v int) *int      { return &v }

func fixture() ([]byte, modelSpec) {
	b := make([]byte, 24)
	for i := range b {
		b[i] = byte(i*53 + 191)
	}
	return b, modelSpec{
		Roles:   []string{"unknown", payableRole, "tax"},
		Buckets: 8, Bias: []*float64{pointer(0.2), pointer(-0.1), pointer(0.3)},
		WeightScale: 0.013, SHA256: weightHash,
		PayableProbability: pointer(0.5), PayableMargin: pointer(0.2),
	}
}

func packFixture(t *testing.T, activateTime bool) ([]byte, []byte) {
	t.Helper()
	weights, spec := fixture()
	heads := map[string]headSpec{rolesHead: {Offset: intPointer(0), Length: len(weights), Model: spec}}
	if activateTime {
		spec.PayableProbability, spec.PayableMargin = pointer(1), pointer(1)
		heads[rolesHead] = headSpec{Offset: intPointer(0), Length: len(weights), Model: spec}
		heads[timeRole] = headSpec{
			Offset: intPointer(len(weights)), Length: 1,
			Model: modelSpec{
				Roles: []string{timeRole}, Buckets: 1, Bias: []*float64{pointer(math.Log(3))},
				WeightScale: 0.1, SHA256: zeroHash, MinProbability: pointer(0.7),
			},
		}
		weights = append(weights, 0)
	}
	pack, err := json.Marshal(map[string]any{"format": packFormat, "model": "fixture-v1", "heads": heads})
	if err != nil {
		t.Fatal(err)
	}
	return pack, weights
}

func TestFourByteBlake2s(t *testing.T) {
	for _, tc := range []struct {
		text string
		want uint32
	}{
		{"", 1188227382}, {"Total", 900183289}, {strings.Repeat("a", 64), 186755839},
		{strings.Repeat("a", 65), 2396155345}, {strings.Repeat("a", 513), 107455126},
	} {
		if got := blake2s32(tc.text); got != tc.want {
			t.Fatalf("BLAKE2s/32 for %d bytes = %d, want %d", len(tc.text), got, tc.want)
		}
	}
}

func TestInt8ScoresMatchReference(t *testing.T) {
	weights, spec := fixture()
	m, err := loadModel(spec, weights)
	if err != nil {
		t.Fatal(err)
	}
	weights[0]++
	if _, err := loadModel(spec, weights); err == nil {
		t.Fatal("accepted corrupt weights")
	}
	if _, err := loadModel(spec, weights[:23]); err == nil {
		t.Fatal("accepted truncated weights")
	}
	for _, tc := range []struct {
		input string
		want  [3]float64
	}{
		{"Total", [3]float64{0.7871840171174231, 0.04806056767678067, 0.16475541520579612}},
		{"Samlet beløb", [3]float64{0.7040926366932252, 0.043491770025995566, 0.2524155932807793}},
		{"Att betala", [3]float64{0.4425808143216439, 0.06829174079183722, 0.48912744488651894}},
		{"YHTEENSÄ", [3]float64{0.12270216261532439, 0.5574385473816027, 0.31985929000307295}},
		{"TOTAL A PAGAR", [3]float64{0.5342328828111885, 0.24306571868146765, 0.2227013985073439}},
		{"KAẞENBON", [3]float64{0.4677629076220764, 0.049046306050258094, 0.48319078632766554}},
		{"合　計", [3]float64{0.2693750630563864, 0.6699986959976102, 0.060626240946003336}},
		{"𠀀 𠀀", [3]float64{0.16944659433793052, 0.056647585271913665, 0.7739058203901559}},
	} {
		got := m.score(tc.input)
		if len(got) != len(tc.want) {
			t.Fatalf("%q: received %d scores, want %d", tc.input, len(got), len(tc.want))
		}
		for i, score := range got {
			if math.IsNaN(score) || math.Abs(score-tc.want[i]) >= 1e-12 {
				t.Fatalf("%q role %d: %.16g != %.16g", tc.input, i, score, tc.want[i])
			}
		}
	}
	if m.score("🧾") != nil || m.score(strings.Repeat("a", 121)) != nil {
		t.Fatal("empty or oversized label received scores")
	}
}

func TestPackAndFinancialMarks(t *testing.T) {
	manifest, weights := packFixture(t, false)
	pack, err := LoadPack(manifest, weights)
	if err != nil {
		t.Fatal(err)
	}
	r, err := pack.Recognizer("financial", map[string][]string{"payable": {"YHTEENSÄ"}, "tax": {"Tax"}})
	if err != nil {
		t.Fatal(err)
	}
	const doc = `{"emon":"1.2","body":{"kind":"document","children":[
		{"id":1,"kind":"paragraph","text":"合計：5.00","marks":[
			{"tag":"old","source":"financial","start":0,"length":1},
			{"tag":"keep","source":"another","start":0,"length":1}
		]},
		{"id":2,"kind":"cell","text":"Tax: 1.00"},{"id":3,"kind":"paragraph","text":"Unknown"}]}}`
	got, err := r.Marks([]byte(doc))
	want := []Mark{
		{NodeID: 1, Tag: "keep", Source: "another", Length: 1},
		{NodeID: 1, Tag: "payable", Source: "financial", Length: 2},
		{NodeID: 2, Tag: "tax", Source: "financial", Length: 3},
	}
	if err != nil || !reflect.DeepEqual(got, want) {
		t.Fatalf("marks = %+v, err = %v", got, err)
	}

	conflicting, err := pack.Recognizer("financial", map[string][]string{"a": {"Tax"}, "b": {"ＴＡＸ"}})
	if err != nil {
		t.Fatal(err)
	}
	conflicted, err := conflicting.Marks([]byte(doc))
	if err != nil || len(conflicted) != 1 || conflicted[0].Source != "another" {
		t.Fatalf("ambiguous alias produced marks: %+v, err = %v", conflicted, err)
	}
}

func TestExplicitRoleRecognizerPreservesOtherSources(t *testing.T) {
	manifest, weights := packFixture(t, false)
	pack, err := LoadPack(manifest, weights)
	if err != nil {
		t.Fatal(err)
	}
	roleTags := map[string]string{payableRole: "checkout.total"}
	recognizer, err := pack.RecognizerForRoles("finance/v1", roleTags)
	if err != nil {
		t.Fatal(err)
	}
	roleTags[payableRole] = "mutated"
	const document = `{"emon":"1.4","body":{"kind":"document","children":[
		{"id":1,"kind":"paragraph","text":"合計：5.00","marks":[
			{"tag":"prior","source":"finance/v1","start":0,"length":1},
			{"tag":"reviewed","source":"review","start":0,"length":1,"confidence":0.6}
		]},
		{"id":2,"kind":"cell","text":"Tax: 1.00"},
		{"id":3,"kind":"paragraph","text":"Total"}
	]},"furniture":[{"id":4,"kind":"paragraph","text":"合計","marks":[
		{"tag":"archive","source":"finance/v1","start":0,"length":1}
	]}]}`
	input := []byte(document)
	got, err := recognizer.Marks(input)
	want := []Mark{
		{NodeID: 1, Tag: "reviewed", Source: "review", Length: 1, Confidence: pointer(0.6)},
		{NodeID: 1, Tag: "checkout.total", Source: "finance/v1", Length: 2},
		{NodeID: 4, Tag: "archive", Source: "finance/v1", Length: 1},
	}
	if err != nil || !reflect.DeepEqual(got, want) || string(input) != document {
		t.Fatalf("marks = %+v, err = %v, want %+v", got, err, want)
	}
	for _, invalid := range []struct {
		source string
		tags   map[string]string
	}{
		{"financial", nil},
		{"financial", map[string]string{dateRole: "app.date"}},
		{"financial", map[string]string{"tax": "app.tax"}},
		{"financial", map[string]string{rolesHead: "app.total"}},
		{"financial", map[string]string{payableRole: "app. total"}},
		{"financial\n", map[string]string{payableRole: "app.total"}},
	} {
		if _, err := pack.RecognizerForRoles(invalid.source, invalid.tags); err == nil {
			t.Errorf("accepted invalid config %+v", invalid)
		}
	}
}

func TestTimeHeadAndPackValidation(t *testing.T) {
	manifest, weights := packFixture(t, true)
	pack, err := LoadPack(manifest, weights)
	if err != nil {
		t.Fatal(err)
	}
	got := pack.heads[1].model.score("Samlet beløb")
	if len(got) != 1 || math.Abs(got[0]-0.75) >= 1e-12 {
		t.Fatalf("unexpected sigmoid output %+v", got)
	}
	for _, corrupt := range []string{
		strings.Replace(string(manifest), `"offset":24`, `"offset":23`, 1),
		strings.Replace(string(manifest), `"offset":24`, `"offset":null`, 1),
		strings.Replace(string(manifest), `"min_probability":0.7`, `"min_probability":null`, 1),
		strings.Replace(string(manifest), `"transaction_time":`, `"unsupported":`, 1),
	} {
		if _, err := LoadPack([]byte(corrupt), weights); err == nil {
			t.Fatalf("accepted invalid manifest %s", corrupt)
		}
	}
	if _, err := LoadPack(manifest, append(weights, 0)); err == nil {
		t.Fatal("accepted trailing bytes")
	}
	weights[24] = 1
	if _, err := LoadPack(manifest, weights); err == nil {
		t.Fatal("accepted a checksum mismatch")
	}

	r, err := pack.Recognizer("financial", map[string][]string{"time": {"Transaction time"}})
	if err != nil {
		t.Fatal(err)
	}
	const doc = `{"emon":"1.3","body":{"kind":"document","children":[
		{"id":1,"kind":"paragraph","text":"Hora: 14:35"},
		{"id":2,"kind":"paragraph","text":"14:35"},
		{"id":3,"kind":"paragraph","text":"27/11/2026 14:35"},
		{"id":4,"kind":"paragraph","text":"Hora"},
		{"id":7,"kind":"paragraph","text":"X12 | Hora: 15:40"}
	]}}`
	gotMarks, err := r.Marks([]byte(doc))
	want := []Mark{
		{NodeID: 1, Tag: "time", Source: "financial", Length: 4},
		{NodeID: 4, Tag: "time", Source: "financial", Length: 4},
		{NodeID: 7, Tag: "time", Source: "financial", Start: 6, Length: 4},
	}
	if err != nil || !reflect.DeepEqual(gotMarks, want) {
		t.Fatalf("marks = %+v, err = %v", gotMarks, err)
	}

	roleRecognizer, err := pack.RecognizerForRoles("app", map[string]string{payableRole: "receipt.field", timeRole: "receipt.field"})
	if err != nil {
		t.Fatal(err)
	}
	gotMarks, err = roleRecognizer.Marks([]byte(doc))
	for i := range want {
		want[i].Tag = "receipt.field"
		want[i].Source = "app"
	}
	if err != nil || !reflect.DeepEqual(gotMarks, want) {
		t.Fatalf("explicit role marks = %+v, err = %v, want %+v", gotMarks, err, want)
	}
}

func TestSharedPackLoads(t *testing.T) {
	dir := os.Getenv("EMON_GO_FINANCIAL_PACK")
	if dir == "" {
		t.Skip("set EMON_GO_FINANCIAL_PACK to check the shared development pack")
	}
	manifest, err := os.ReadFile(filepath.Join(dir, "manifest.json"))
	if err != nil {
		t.Fatal(err)
	}
	weights, err := os.ReadFile(filepath.Join(dir, "weights.i8"))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := LoadPack(manifest, weights); err != nil {
		t.Fatal(err)
	}
}

func TestMergedFieldSyntaxAndNeighborIndependence(t *testing.T) {
	const combined = "Fecha: 31/12/2011 Hora:"
	spans := labelSpans(combined)
	if len(spans) != 2 || spans[1] != (labelSpan{text: "Hora", start: 18, length: 4}) {
		t.Fatalf("split temporal label: %+v", spans)
	}
	manifest, weights := packFixture(t, true)
	pack, err := LoadPack(manifest, weights)
	if err != nil {
		t.Fatal(err)
	}
	r, err := pack.Recognizer("financial", map[string][]string{"time": {"Transaction time"}})
	if err != nil {
		t.Fatal(err)
	}
	const doc = `{"emon":"1.3","body":{"kind":"document","children":[
		{"kind":"row","children":[{"id":1,"kind":"cell","text":"Hora:"},{"id":2,"kind":"cell","text":"12:41"}]},
		{"kind":"row","children":[{"id":3,"kind":"cell","text":"Hora:"},{"id":4,"kind":"cell","text":"12:41 / 123"}]},
		{"kind":"row","children":[{"id":5,"kind":"cell","text":"Hora:"}]},
		{"kind":"row","children":[{"id":6,"kind":"cell","text":"12:41"}]},
		{"kind":"row","children":[{"id":7,"kind":"cell","text":"Hora"},{"id":8,"kind":"cell","text":"12:41"}]}
	]}}`
	marks, err := r.Marks([]byte(doc))
	want := []Mark{
		{NodeID: 1, Tag: "time", Source: "financial", Length: 4},
		{NodeID: 3, Tag: "time", Source: "financial", Length: 4},
		{NodeID: 5, Tag: "time", Source: "financial", Length: 4},
		{NodeID: 7, Tag: "time", Source: "financial", Length: 4},
	}
	if err != nil || !reflect.DeepEqual(marks, want) {
		t.Fatalf("marks = %+v, err = %v", marks, err)
	}
}

func TestStructuredNumericRunSpacedDashSeparator(t *testing.T) {
	for _, test := range []struct {
		text string
		want labelSpan
	}{
		{"🧾\r\nKl. — 19:53", labelSpan{text: "Kl.", start: 3, length: 3}},
		{"Atención\t–\t2026/02/01", labelSpan{text: "Atención", length: 8}},
		{"Sales — East 19:53", labelSpan{text: "Sales — East", length: 12}},
		{"Label —", labelSpan{text: "Label —", length: 7}},
		{"Label— 19:53", labelSpan{text: "Label—", length: 6}},
		{"Label —19:53", labelSpan{text: "Label —", length: 7}},
		{"Label —: 19:53", labelSpan{text: "Label —", length: 7}},
		{"Label — 49.50", labelSpan{text: "Label —", length: 7}},
	} {
		if got := labelSpans(test.text); !reflect.DeepEqual(got, []labelSpan{test.want}) {
			t.Errorf("labelSpans(%q) = %+v, want %+v", test.text, got, test.want)
		}
	}
}

func TestLayoutBreakScalarOffsets(t *testing.T) {
	const text = "🧾 Cashier: USER Time: 12:41"
	spans := labelSpansForBlock(text, "paragraph", []int{16})
	if len(spans) != 2 || spans[1] != (labelSpan{text: "Time", start: 16, length: 4}) {
		t.Fatalf("expected printed Time span at scalar 16: %+v", spans)
	}
	if got := labelSpansForBlock(text, "paragraph", []int{16, 16}); !reflect.DeepEqual(got, labelSpans(text)) {
		t.Fatalf("duplicate hints should leave candidates unchanged: %+v", got)
	}
	if got := labelSpansForBlock("Receipt Date: 27/11/2026", "paragraph", []int{8}); got[0].text != "Receipt Date" {
		t.Fatalf("layout hints replaced the original label: %+v", got)
	}
	if got := labelSpansForBlock("note X", "paragraph", []int{5}); !reflect.DeepEqual(got, labelSpans("note X")) {
		t.Fatalf("undelimited layout fragment should not be a candidate: %+v", got)
	}
}

func TestSpacedSlashBeforeStructuredValue(t *testing.T) {
	want := []labelSpan{{"Kuitti nro", 0, 10}, {"Ostopäivä", 20, 9}}
	got := labelSpans("Kuitti nro: 13041 / Ostopäivä 27.03.2023")
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("spaced slash spans = %#v, want %#v", got, want)
	}
	for _, text := range []string{
		"Kuitti nro: X13041 / Ostopäivä 27.03.2023",
		"Kuitti nro: 13041/Ostopäivä 27.03.2023",
	} {
		for _, candidate := range labelSpans(text) {
			if candidate.text == "Ostopäivä" {
				t.Fatalf("unexpected label candidate %#v in %q", candidate, text)
			}
		}
	}
}

func TestPairedLeadingLabels(t *testing.T) {
	const text = "Dato Tid Butik KS BON NR 10.07.22 18:42:22 94 66 11 SE 50 57 49 11"
	for _, tc := range []struct {
		text   string
		breaks []int
		want   []labelSpan
	}{
		{text, []int{5, 9, 43, 49}, []labelSpan{{"Dato", 0, 4}, {"Tid", 5, 3}}},
		{"𐐀á\tTi\u0301d Butik ١٠.٠٧.٢٢ ١٨:٤٢ ٩٤", []int{3, 8, 14}, []labelSpan{{"𐐀á", 0, 2}, {"Ti\u0301d", 3, 4}}},
		{text, []int{5, 9}, nil},
		{text, []int{5, 9, 9}, nil},
		{"Dato\nTid Butik 10.07.22 18:42:22 94", []int{5, 9, 15}, nil},
		{"Dato Tid\u00a0Butik 10.07.22 18:42:22 94", []int{5, 9, 15}, nil},
		{"Dato Tid Butik 10.07.22\n18:42:22 94", []int{5, 9, 15}, nil},
		{"Dato Tid Butik 10.07.22 18:42:22 SE", []int{5, 9, 15}, nil},
		{"Dat0 Tid Butik 10.07.22 18:42:22 94", []int{5, 9, 15}, nil},
	} {
		var got []labelSpan
		if chars := layoutRunes(tc.text, tc.breaks); chars != nil {
			addPairedLeadingLabels(chars, tc.breaks, func(s labelSpan) { got = append(got, s) })
		}
		if !reflect.DeepEqual(got, tc.want) {
			t.Errorf("%q, breaks %v: got %+v, want %+v", tc.text, tc.breaks, got, tc.want)
		}
	}
	ordinary := labelSpans(text)
	want := append(ordinary, labelSpan{"Dato", 0, 4}, labelSpan{"Tid", 5, 3})
	if got := labelSpansForBlock(text, "paragraph", []int{5, 9, 43, 49}); !reflect.DeepEqual(got, want) {
		t.Fatalf("block got %+v, want ordinary spans and paired labels %+v", got, want)
	}
}

func TestEqualsFieldsRequireTwoSpacedLabelsOnOneLine(t *testing.T) {
	const text = "🧾\nÉtat = 10 = Total dû\t= 20"
	want := append(labelSpans(text),
		labelSpan{text: "État", start: 2, length: 4},
		labelSpan{text: "Total dû", start: 14, length: 8},
	)
	if got := labelSpansForBlock(text, "paragraph", nil); !reflect.DeepEqual(got, want) {
		t.Fatalf("got %+v, want %+v", got, want)
	}
	for _, text := range []string{
		"État = 10\r\nTotal dû = 20",
		"État=Total dû=",
		"x = y = z",
		"État = 10 = Total dû= 20",
	} {
		if got := labelSpansForBlock(text, "paragraph", nil); !reflect.DeepEqual(got, labelSpans(text)) {
			t.Errorf("unexpected extra candidates for %q: %+v", text, got)
		}
	}
}

func TestQuantityPrefixRequiresACellAndValidBreak(t *testing.T) {
	const text = "١٢\tÖsszeg 250"
	want := []labelSpan{{text: "Összeg", start: 3, length: 6}}
	if got := labelSpansForBlock(text, "cell", []int{3}); !reflect.DeepEqual(got, want) {
		t.Fatalf("got %+v, want %+v", got, want)
	}
	for _, tc := range []struct {
		text, kind string
		breaks     []int
	}{
		{text, "paragraph", []int{3}},
		{text, "cell", nil},
		{text, "cell", []int{2}},
		{text, "cell", []int{3, 3}},
		{text, "cell", []int{3, 25}},
		{"١٢٣\tÖsszeg 250", "cell", []int{4}},
		{"١٢\tÖsszeg 250\r\nItem", "cell", []int{3}},
	} {
		if got := labelSpansForBlock(tc.text, tc.kind, tc.breaks); !reflect.DeepEqual(got, labelSpans(tc.text)) {
			t.Errorf("unexpected extra candidates for %+v: %+v", tc, got)
		}
	}

	// Existing geometry and quantity paths can surface the same span.
	const colon = "١٢\tÖsszeg: 250"
	if got := labelSpansForBlock(colon, "cell", []int{3}); !reflect.DeepEqual(got, want) {
		t.Fatalf("got %+v, want one deduplicated candidate in %+v", got, want)
	}
}

func TestMarksUseGuardedFieldCandidates(t *testing.T) {
	classifier := classifierRecognition{exact: map[string]string{"fecha": "date", "amount due": "total"}}
	r := &Recognizer{source: "financial", matchTags: classifier.tags}
	const document = `{"emon":"1.4","body":{"kind":"document","children":[
		{"id":1,"kind":"paragraph","text":"🧾\nFecha = 10 = Amount Due\t= 20"},
		{"id":2,"kind":"cell","text":"١٢\tAmount Due 250","textBreaks":[3]},
		{"id":3,"kind":"paragraph","text":"١٢\tAmount Due 250","textBreaks":[3]},
		{"id":4,"kind":"cell","text":"١٢\tAmount Due 250","textBreaks":[3,3]},
		{"id":5,"kind":"cell","text":"١٢\tAmount Due 250\r\nFooter","textBreaks":[3]},
		{"id":6,"kind":"paragraph","text":"Fecha = 10\r\nAmount Due = 20"}
	]}}`
	matches, err := r.Marks([]byte(document))
	want := []Mark{
		{NodeID: 1, Tag: "date", Source: "financial", Start: 2, Length: 5},
		{NodeID: 1, Tag: "total", Source: "financial", Start: 15, Length: 10},
		{NodeID: 2, Tag: "total", Source: "financial", Start: 3, Length: 10},
		{NodeID: 6, Tag: "date", Source: "financial", Start: 0, Length: 7},
		{NodeID: 6, Tag: "total", Source: "financial", Start: 12, Length: 12},
	}
	if err != nil || !reflect.DeepEqual(matches, want) {
		t.Fatalf("marks = %+v, err = %v, want %+v", matches, err, want)
	}
}

func TestMarksPreferQuantitySuffixAtTheSameEndpoint(t *testing.T) {
	classifier := classifierRecognition{exact: map[string]string{"2 total": "total", "total": "total"}}
	r := &Recognizer{source: "financial", matchTags: classifier.tags}
	const document = `{"emon":"1.4","body":{"kind":"document","children":[
		{"id":1,"kind":"cell","text":"2 Total","textBreaks":[2]},
		{"id":2,"kind":"cell","text":"2 Total"},
		{"id":3,"kind":"cell","text":"2 Total","textBreaks":[2,2]},
		{"id":4,"kind":"paragraph","text":"2 Total","textBreaks":[2]}
	]}}`
	got, err := r.Marks([]byte(document))
	want := []Mark{
		{NodeID: 1, Tag: "total", Source: "financial", Start: 2, Length: 5},
		{NodeID: 2, Tag: "total", Source: "financial", Start: 0, Length: 7},
		{NodeID: 3, Tag: "total", Source: "financial", Start: 0, Length: 7},
		{NodeID: 4, Tag: "total", Source: "financial", Start: 0, Length: 7},
	}
	if err != nil || !reflect.DeepEqual(got, want) {
		t.Fatalf("marks = %+v, err = %v, want %+v", got, err, want)
	}
}

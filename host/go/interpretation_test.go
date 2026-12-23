package emon

import (
	"bytes"
	"image"
	"image/png"

	"encoding/json"
	"reflect"
	"strings"
	"testing"

	"emon/model"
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
func TestResolutionJSON(t *testing.T) {
	const pack = "010en--\ttotal\n020en--\tsubtotal\n"
	e := NewEngine(DefaultConfig())
	input := BytesInput(synth(t, "receipt-modifiers"))
	r, err := e.Resolve(input, DefaultOptions(), pack, "en-US")
	if err != nil {
		t.Fatal(err)
	}
	if !r.Document.AddMetadata(0, map[string]any{"custom": "Å\"🚀", "count": int32(7)}) {
		t.Fatal("metadata")
	}
	type node struct {
		ID       int
		Metadata []map[string]any
		Children []node
	}
	var v struct {
		Document struct {
			Body      node
			Furniture []node
		}
		Index struct {
			Context struct {
				Rows []struct {
					FieldKey, Value, Label, Amount, Currency, Sensitivity string
					Score                                                 int
					Sources                                               []json.RawMessage
				}
				Sections []json.RawMessage
			}
			Facets []struct {
				Key            string
				Node, Metadata int
				Row, Section   *int
			}
			WordNodes []int
		}
	}
	data := r.ToJSON()
	if err := json.Unmarshal([]byte(data), &v); err != nil {
		t.Fatal(err)
	}
	nodes := map[int]node{}
	var visit func(node)
	visit = func(n node) {
		nodes[n.ID] = n
		for _, child := range n.Children {
			visit(child)
		}
	}
	visit(v.Document.Body)
	for _, n := range v.Document.Furniture {
		visit(n)
	}
	m := v.Document.Body.Metadata
	if len(m) == 0 || m[len(m)-1]["custom"] != "Å\"🚀" || m[len(m)-1]["count"] != float64(7) {
		t.Fatal(m)
	}
	total := false
	for i, f := range v.Index.Facets {
		n, ok := nodes[f.Node]
		if !ok || f.Metadata < 0 || f.Metadata >= len(n.Metadata) || n.Metadata[f.Metadata]["facet"] != float64(i) {
			t.Fatal("dangling facet", f)
		}
		if f.Row != nil {
			row := v.Index.Context.Rows[*f.Row]
			if f.Key != row.FieldKey || row.Value == "" || len(row.Sources) == 0 {
				t.Fatal("row", row)
			}
			record := n.Metadata[f.Metadata]
			if record["key"] != f.Key || record["kind"] != "field" || record["value"] != row.Value || record["label"] != row.Label || record["score"] != float64(row.Score) || record["sensitivity"] != row.Sensitivity {
				t.Fatal("metadata disagrees with context", record, row)
			}
			if f.Key == "total" && f.Node > 0 {
				if row.Amount == "" || record["amount"] != row.Amount || record["currency"] != row.Currency {
					t.Fatal("amount metadata", record, row)
				}
				total = true
			}
		} else if f.Section == nil || *f.Section >= len(v.Index.Context.Sections) {
			t.Fatal("section", f)
		}
	}
	for _, id := range v.Index.WordNodes {
		if _, ok := nodes[id]; id != -1 && !ok {
			t.Fatal("missing owner", id)
		}
	}
	if !total || !strings.Contains(data, "pageObject") {
		t.Fatal("missing bound PDF total", r.Index)
	}
	if _, err = e.Resolve(input, DefaultOptions(), "bad", ""); err == nil {
		t.Fatal("invalid dictionary accepted")
	}
}

func TestInlineVariantMetadata(t *testing.T) {
	for _, offset := range []string{"0", "1"} {
		m, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(synth(t, "h-plain"))), DefaultOptions())
		must(t, m, err)
		var id int32
		m.with(func(a *arenas) {
			p := model.NodeNew(a.Nodes, model.NkParagraph(), 0)
			id = model.NodeNew(a.Nodes, model.NkText(), p)
			start, size, _ := appendMarkText(a.Text, "abc")
			model.NodeSetText(a.Nodes, id, start, size)
			start, size, _ = appendMarkText(a.Text, offset+"\x1f1\x1e1\x1f97\x1fX")
			model.NodeAddAttrText(a.Nodes, a.Attrs, id, model.FkVariant(), start, size)
		})
		if !m.AddMetadata(id, map[string]any{"review": "pending"}) {
			t.Fatal("metadata")
		}
		data := m.ToJSON(JSONOptions{})
		if !json.Valid([]byte(data)) || strings.Count(data, "pending") != 1 || !strings.Contains(data, "\"readings\"") {
			t.Fatal(data)
		}
	}
}

func TestStatementFacets(t *testing.T) {
	const pack = "122en--\tbalance\n132en--\tcredit\n142en--\tdebit\n150en--\taccount number\n672en--\topening balance\n"
	r, err := NewEngine(DefaultConfig()).Resolve(BytesInput(synth(t, "bank-statement")), DefaultOptions(), pack, "en-US")
	if err != nil {
		t.Fatal(err)
	}
	var idx struct {
		Facets []struct {
			Key             string
			Parent, Section *int
			Node            int32
			Metadata        int
		}
		Context struct {
			Sections []struct {
				Tables []struct{ Rows []json.RawMessage }
			}
		}
	}
	if err := json.Unmarshal([]byte(r.Index), &idx); err != nil {
		t.Fatal(err)
	}
	account, tables, rows := -1, 0, 0
	for i, f := range idx.Facets {
		n, ok := r.Document.Node(f.Node)
		if !ok || f.Node == 0 || n.Metadata()[f.Metadata]["facet"] != int32(i) {
			t.Fatalf("bad anchor for %s", f.Key)
		}
		switch f.Key {
		case "account":
			if account >= 0 || f.Parent != nil {
				t.Fatal("duplicate or nested account")
			}
			account = i
		case "account_number", "opening_balance", "transactions":
			meta := n.Metadata()[f.Metadata]
			if meta["key"] != f.Key || (f.Key == "account_number" && meta["sensitivity"] != "sensitive") {
				t.Fatal("missing key or sensitivity", meta)
			}
			if account < 0 || f.Parent == nil || *f.Parent != account {
				t.Fatal("missing scope", f.Key)
			}
			if f.Key == "transactions" {
				if f.Section == nil || n.Kind().Name() != "table" {
					t.Fatal("missing transaction table")
				}
				columns := map[string]map[string]any{}
				for _, record := range n.Metadata() {
					if record["kind"] == "column" && record["tableId"] == meta["tableId"] {
						columns[record["key"].(string)] = record
					}
				}
				for j, key := range []string{"debit", "credit", "balance"} {
					col := columns[key]
					if col["type"] != "amount" || col["physicalColumn"] != int32(j+3) || col["headerWord"] == nil {
						t.Fatal("missing ledger column", key, col)
					}
				}
				if columns["debit"]["defaultSign"] != int32(-1) || columns["credit"]["defaultSign"] != int32(1) || columns["balance"]["defaultSign"] != nil {
					t.Fatal("ledger signs", columns)
				}
				tables++
				rows += len(idx.Context.Sections[*f.Section].Tables[0].Rows)
			}
		case "credit", "debit", "balance":
			t.Fatal("duplicate top-level ledger field", f.Key)
		}
	}
	fields := map[any]map[string]any{}
	var cells []map[string]any
	for id := 0; id < r.Document.NodeCount(); id++ {
		node, _ := r.Document.Node(int32(id))
		for _, m := range node.Metadata() {
			if m["kind"] == "field" {
				fields[m["fieldId"]] = m
			}
			if m["kind"] == "cell" {
				cells = append(cells, m)
			}
		}
	}
	if len(cells) != 220 {
		t.Fatal("ledger cells", len(cells))
	}
	for _, c := range cells {
		field := fields[c["fieldId"]]
		if c["value"] != nil || field["key"] != c["key"] || field["valueWord"] != c["valueWord"] || field["valueEnd"] != c["valueEnd"] {
			t.Fatal("invalid ledger reference", c, field)
		}
	}
	if tables != 3 || rows != 110 {
		t.Fatal("ledger sections and rows", tables, rows)
	}
}

func TestLiveQuantityStrip(t *testing.T) {
	img := image.NewGray(image.Rect(0, 0, 200, 120))
	for i := range img.Pix {
		img.Pix[i] = 255
	}
	var input bytes.Buffer
	if err := png.Encode(&input, img); err != nil {
		t.Fatal(err)
	}
	p := &pricePort{quantity: true}
	cfg := DefaultConfig()
	cfg.Ocr = p
	r, err := NewEngine(cfg).Resolve(BytesInput(input.Bytes()), DefaultOptions(), "010en--\ttotal\n040en--\tcash\n621en--\treceipt\n", "en-US")
	if err != nil {
		t.Fatal(err)
	}
	var result struct {
		Context struct {
			Sections []struct {
				Tables []struct {
					Rows []struct {
						Cells []struct {
							Column, Value string
							Box           []int
						}
					}
				}
			}
		}
	}
	if err := json.Unmarshal([]byte(r.Index), &result); err != nil {
		t.Fatal(err)
	}
	var found []int
	for _, section := range result.Context.Sections {
		for _, table := range section.Tables {
			for _, row := range table.Rows {
				for _, c := range row.Cells {
					if c.Column == "quantity" && c.Value == "2" {
						found = c.Box
					}
				}
			}
		}
	}
	if p.crops != 1 || len(found) != 4 || found[0] != 20*24 || found[1] != 40*24 {
		t.Fatalf("quantity strip calls %d, box %v, index %s", p.crops, found, r.Index)
	}
}

func TestLivePriceCrops(t *testing.T) {
	img := image.NewGray(image.Rect(0, 0, 200, 120))
	for i := range img.Pix {
		img.Pix[i] = 255
	}
	for _, top := range []int{30, 45} {
		for y := top; y < top+9; y++ {
			for x := 140; x < 179; x++ {
				img.Pix[y*200+x] = 0
			}
		}
	}
	var pngBytes bytes.Buffer
	if err := png.Encode(&pngBytes, img); err != nil {
		t.Fatal(err)
	}
	cfg := DefaultConfig()
	primary := &pricePort{}
	cfg.Ocr = primary
	if _, err := NewEngine(cfg).Convert(one(BytesInput(pngBytes.Bytes())), DefaultOptions()); err != nil || primary.crops != 0 {
		t.Fatalf("ordinary conversion requested price crops or failed: %d, %v", primary.crops, err)
	}
	resolve := func(p *pricePort, off bool) string {
		cfg := DefaultConfig()
		cfg.Ocr = p
		opts := DefaultOptions()
		if off {
			opts.OcrReadings = OcrReadingsOff
		}
		r, err := NewEngine(cfg).Resolve(BytesInput(pngBytes.Bytes()), opts, "010en--\ttotal\n", "en-US")
		if err != nil {
			t.Fatal(err)
		}
		want := 2
		if off {
			want = 0
		}
		if p.crops != want {
			t.Fatalf("got %d crops, want %d, index %s", p.crops, want, r.Index)
		}
		return r.Index
	}
	var result struct {
		Context struct {
			Rows []struct {
				Value   string
				Run     int
				Sources []struct{ Word, Run int }
			}
		}
		PriceRows struct {
			OriginalCount int
			SourceIDs     []int
			Observations  []struct {
				Kind, Text string
				Box        [4]int
			}
		}
	}
	raw := resolve(&pricePort{}, false)
	if err := json.Unmarshal([]byte(raw), &result); err != nil {
		t.Fatal(err)
	}
	rows := result.Context.Rows
	if len(rows) != 1 || rows[0].Value != "12.00" || rows[0].Run != 1 || len(rows[0].Sources) != 1 || rows[0].Sources[0].Word != 3 || rows[0].Sources[0].Run != 1 {
		t.Fatalf("corrected total must point to the crop run: %+v", rows)
	}
	prices := result.PriceRows
	if prices.OriginalCount != 5 || len(prices.Observations) != 3 || !reflect.DeepEqual(prices.SourceIDs, []int{0, 1, 2, 5, 6, 4}) {
		t.Fatal(raw)
	}
	for i, top := range []int{30, 45} {
		obs := prices.Observations[i+1]
		if obs.Text != "12.00" || obs.Box != [4]int{140 * 24, top * 24, 179 * 24, (top + 9) * 24} {
			t.Fatal(obs)
		}
	}
	original := resolve(&pricePort{}, true)
	if resolve(&pricePort{weak: true}, false) != original {
		t.Fatal("weak price changed the index")
	}
	if resolve(&pricePort{refuse: true}, false) != original {
		t.Fatal("partial crop failure changed the index")
	}
}

func TestTipGuideDoesNotBecomePayment(t *testing.T) {
	const pack = "010en--\ttotal\n020en--\tsubtotal\n060en--\ttip\n"
	for _, tc := range []struct {
		text, paid string
	}{
		{"Subtotal 20.00|Total 20.00|Tip 18% 3.60|Tip 20% 4.00", ""},
		{"Subtotal 20.00|Tip 2.50|Total 22.50|Suggested Tips|Tip 15% 3.00|Tip 20% 4.00", "2.50"},
		{"Subtotal 20.00|Tip 10% 2.00|Total 22.00", "2.00"},
	} {
		var words []OcrObservation
		for i, line := range strings.Split(tc.text, "|") {
			parts := strings.Fields(line)
			for j, part := range parts {
				x, y := int32(j*3600), int32(i*1400)
				if j == len(parts)-1 {
					x = 10000
				}
				words = append(words, OcrObservation{Text: part, Page: 1, Line: y, Left: x, Top: y, Right: x + 3100, Bottom: y + 1000, Confidence: 990})
			}
		}
		got, err := InterpretOcr(words, pack, "en-US", nil)
		if err != nil {
			t.Fatal(err)
		}
		var result struct {
			Rows   []struct{ Role, Value string }
			Labels []struct{ Role string }
		}
		if err := json.Unmarshal([]byte(got.Annotations), &result); err != nil {
			t.Fatal(err)
		}
		for _, label := range result.Labels {
			if label.Role == "tip" {
				t.Errorf("%q retained an unbound tip label", tc.text)
			}
		}
		var tips []string
		for _, row := range result.Rows {
			if row.Role == "tip" {
				tips = append(tips, row.Value)
			}
		}
		if strings.Join(tips, ",") != tc.paid {
			t.Errorf("%q produced tips %v, want %q", tc.text, tips, tc.paid)
		}
	}
}

func TestSuggestedGratuityTotalColumn(t *testing.T) {
	// ExpressExpense SRD 1065. The first example balances exactly with the actual bill.
	const pack = "010en--\ttotal\n061en--\ttip\n061en--\tgratuity\n"
	var words []OcrObservation
	add := func(line, left, right int32, text string) {
		y := line * 30
		words = append(words, OcrObservation{Text: text, Page: 1, Line: line,
			Left: left, Right: right, Top: y, Bottom: y + 20, Confidence: 950})
	}
	add(1, 130, 195, "Total:")
	add(1, 540, 610, "$45.79")
	add(5, 264, 365, "Suggested")
	add(5, 379, 470, "Gratuity")
	add(6, 160, 168, "%")
	add(6, 426, 459, "Tip")
	add(6, 555, 609, "Total")
	add(7, 127, 191, "18.00%")
	add(7, 205, 225, "of")
	add(7, 240, 292, "sale:")
	add(7, 403, 459, "$7.65")
	add(7, 473, 482, "=")
	add(7, 544, 613, "$53.44")
	got, err := InterpretOcr(words, pack, "en-US", nil)
	if err != nil {
		t.Fatal(err)
	}
	var result struct {
		Rows []struct{ Role, Value string }
	}
	if err := json.Unmarshal([]byte(got.Annotations), &result); err != nil {
		t.Fatal(err)
	}
	var amounts []string
	for _, row := range result.Rows {
		if row.Role == "total" || row.Role == "tip" {
			amounts = append(amounts, row.Role+" "+row.Value)
		}
	}
	if !reflect.DeepEqual(amounts, []string{"total $45.79"}) {
		t.Fatalf("unexpected settlement %v", amounts)
	}
}

func TestReceiptCardSuffix(t *testing.T) {
	const pack = "010en--\ttotal\n601en--\tvisa\n601en--\tmastercard\n690en--\tpayment\n621en--\treceipt\n" +
		"871en--\tauth\n871en--\tauthorization\n881en--\tchip\n" +
		"871es--\tautorización\n881es--\tsin contacto\n871fi--\tvarmennus\n881sv--\tkontaktlöst\n"
	for _, tc := range []struct{ lines, card, paid string }{
		{"Total 13.13|Visa 7286|Authorization 123456", "7286", ""},
		{"Total 118.46|Auth 118.46|Mastercard 0148", "0148", ""},
		{"Total 228.92|Visa 8414 Payment 228.92", "8414", ""},
		{"Visa 0642 (Chip) $16.23", "0642", "$16.23"},
		{"Total 13.13|Visa 7286|AUTORIZACIÓN: 123456", "7286", ""},
		{"Total 13.13|Visa 7286|VARMENNUS 123456", "7286", ""},
		{"Visa 0642 sin contacto $16.23", "0642", "$16.23"},
		{"Visa 0642 KONTAKTLÖST $16.23", "0642", "$16.23"},
		{"Visa 0642 sin contrato $16.23", "", "0642"},
		{"Total 13.13|Visa 7286|VARMENNUT 123456", "", "7286"},
		{"Total 1400|Visa 1400|Authorization 123456", "", "1400"},
		{"Total 2400|Visa 1400|Authorization 123456", "", "1400"},
		{"Visa 1400", "", "1400"},
		{"Total 13.13|Visa 7286 (Chip)|$16.23", "", "7286"},
		{"Total 13.13|Visa $7286|Authorization 123456", "", "$7286"},
		{"Total 13.13|Visa 7286", "", "7286"},
	} {
		for _, extra := range []string{"", "220en--\tcard number\n"} {
			var result struct {
				Rows []struct {
					Role, Value, Sensitivity, Amount string
					Selected                         bool
					Sources                          []json.RawMessage
				}
			}
			if err := json.Unmarshal(receiptRowsWithPack(t, tc.lines, pack+extra, false), &result); err != nil {
				t.Fatal(err)
			}
			card, paid, want := "", "", tc.card
			if extra == "" {
				want = ""
			}
			for _, r := range result.Rows {
				switch r.Role {
				case "card_number":
					card += r.Value
					if !r.Selected || r.Amount != "" || r.Sensitivity != "sensitive" || len(r.Sources) != 1 {
						t.Errorf("unexpected card metadata %+v", r)
					}
				case "card_payment":
					paid += r.Value
					if !r.Selected || r.Amount == "" || len(r.Sources) != 1 {
						t.Errorf("unexpected payment metadata %+v", r)
					}
				}
			}
			if card != want || paid != tc.paid {
				t.Errorf("%q with card key %t gave card %q and payment %q, want %q and %q", tc.lines, extra != "", card, paid, want, tc.paid)
			}
		}
	}
}

func receiptRows(t *testing.T, lines string) []byte {
	t.Helper()
	const pack = "010en--\ttotal\n020en--\tsubtotal\n030en--\ttax\n061en--\ttip\n061en--\tgratuity\n621en--\treceipt\n"
	return receiptRowsWithPack(t, lines, pack, true)
}

func receiptRowsWithPack(t *testing.T, lines, pack string, alignPrices bool) []byte {
	t.Helper()
	var words []OcrObservation
	for i, line := range strings.Split("RECEIPT|"+lines, "|") {
		parts := strings.Fields(line)
		for j, part := range parts {
			x, y := int32(j*3600), int32(i*1700)
			if alignPrices && j == len(parts)-1 {
				x = 10000
			}
			words = append(words, OcrObservation{Text: part, Page: 1, Line: y, Left: x, Top: y, Right: x + 3100, Bottom: y + 1000, Confidence: 990})
		}
	}
	got, err := InterpretOcr(words, pack, "en-US", nil)
	if err != nil {
		t.Fatal(err)
	}
	return []byte(got.Annotations)
}

func TestPrintedSubtotal(t *testing.T) {
	for _, tc := range []struct{ lines, want string }{
		{"Cake 4.50|Coffee 2.30|Food Subtotal: 6.80|Tax 0.68", "6.80"},
		{"Austin, TX 78704|Order #: 4876|Cake 4.50|Coffee 2.30|Food Subtotal: 6.80|Tax 0.68", "6.80"},
		{"Cake 4.50|Coffee 2.30|Food Subtotal: 6.81|Tax 0.68", ""},
		{"Cake 4.50|Coffee 2.30|Food Subtotal: 6.80|Tax 0.68|Total 7.49", ""},
		{"Cake 4.50|Food Subtotal: 6.80|Tax 0.68|Total 7.48", "6.80"},
		{"Cake 4.50|Food Subtotal: 6.80|Tax 0.68|Suggested Gratuity|Tip Total|18% 1.22 7.48", ""},
	} {
		var result struct {
			Rows []struct {
				Role, Label, Value string
				Selected           bool
				Sources            []json.RawMessage
			}
		}
		if err := json.Unmarshal(receiptRows(t, tc.lines), &result); err != nil {
			t.Fatal(err)
		}
		got := ""
		for _, r := range result.Rows {
			if r.Role == "subtotal" {
				if !r.Selected || r.Label != "Food Subtotal:" || len(r.Sources) != 1 {
					t.Errorf("%q unexpected subtotal %+v", tc.lines, r)
				}
				got += r.Value
			}
		}
		if got != tc.want {
			t.Errorf("%q subtotal %q, want %q", tc.lines, got, tc.want)
		}
	}
}

func TestReceiptNonProductRows(t *testing.T) {
	for _, tc := range []struct {
		lines string
		want  []string
	}{
		{"Order #: 12345|Cake 4.50|Coffee 2.30", []string{"Cake", "Coffee"}},
		{"Austin, TX 78704|Cake 4.50|Coffee 2.30", []string{"Cake", "Coffee"}},
		{"Cake 4.50|Coffee 2.30|Bar Subtotal: 0.00|Food Subtotal: 6.80|Total 7.48", []string{"Cake", "Coffee"}},
		{"Cake 4.50|Coffee 2.30|Sub Total: 6.80|Tax 0.68|Sub Total: 7.48", []string{"Cake", "Coffee"}},
		{"2 Special Subtotal 5.19|Cake 4.50|Coffee 2.30", []string{"Special Subtotal", "Cake", "Coffee"}},
		{"Subtotal Sandwich 5.19|Cake 4.50|Coffee 2.30", []string{"Subtotal Sandwich", "Cake", "Coffee"}},
		{"Burger 519|Cake 4.50|Coffee 2.30", []string{"Burger", "Cake", "Coffee"}},
	} {
		var result struct {
			Sections []struct {
				Tables []struct {
					Rows []struct {
						Cells []struct{ Column, Value string }
					}
				}
			}
		}
		if err := json.Unmarshal(receiptRows(t, tc.lines), &result); err != nil {
			t.Fatal(err)
		}
		var descriptions []string
		for _, section := range result.Sections {
			for _, table := range section.Tables {
				for _, row := range table.Rows {
					for _, cell := range row.Cells {
						if cell.Column == "description" {
							descriptions = append(descriptions, cell.Value)
						}
					}
				}
			}
		}
		if !reflect.DeepEqual(descriptions, tc.want) {
			t.Errorf("%q gave %v, want %v", tc.lines, descriptions, tc.want)
		}
	}
}

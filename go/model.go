// THE MODEL, Go host (DEVLOG P2.1; SPEC 3.9, 4, 5). The twin of the Model half of `host/rust/src/engine.rs`.
//
// The Model is the seven arenas of SPEC 3.8, owned; `Node` is a (Model, index) pair and never copies
// (SPEC 3.9). Every accessor is a kin one (`node-kind`, `node-first-child`, ...): this layer renames and
// iterates, it decides nothing. Models that share arenas also share their lock, so they may be read from
// several goroutines. Each Model keeps its own mark overlay.

package emon

import (
	"fmt"
	"math"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"sync"
	"unicode/utf8"

	"github.com/3sln/emon/go/internal/enctx"
	"github.com/3sln/emon/go/internal/html"
	"github.com/3sln/emon/go/internal/json"
	"github.com/3sln/emon/go/internal/marks"
	"github.com/3sln/emon/go/internal/markspan"
	"github.com/3sln/emon/go/internal/model"
	"github.com/3sln/emon/go/port"
)

// Model is a converted document.
type Model struct {
	core    *modelCore
	overlay *enctx.MarkOverlay
}

type modelCore struct {
	mu       sync.Mutex
	a        *arenas
	evidence *string
	intake   Intake
}

// Mark labels a span of a heading, paragraph or cell. Start and Length count
// Unicode scalar values in the node's plain text. A nil Confidence omits it.
type Mark struct {
	NodeID     int32
	Start      int32
	Length     int32
	Tag        string
	Source     string
	Confidence *float64
}

// MarkCandidate is a short printed text of a heading, paragraph or cell that a
// mark recognizer is offered (SPEC 4.4). Start and Length count Unicode scalar
// values in the node's plain text; Text is that span.
type MarkCandidate struct {
	NodeID int32
	Start  int32
	Length int32
	Text   string
}

// MarkCandidates is the mark candidates of one block of text: its short runs
// of words between line breaks, the textBreaks (scalar offsets, as the Model
// JSON's textBreaks), wide gaps, strong punctuation and values. Each carries
// nodeID as given. Breaks that do not rise strictly inside the text are ignored.
func MarkCandidates(nodeID int32, text string, textBreaks []int32) []MarkCandidate {
	cps, breaks := port.NewCells(), port.NewCells()
	for _, r := range text {
		port.CellsPush(cps, int32(r))
	}
	for _, b := range textBreaks {
		port.CellsPush(breaks, b)
	}
	out, work := port.NewCells(), port.NewCells()
	count := markspan.MsCandidates(cps, 0, port.CellsLen(cps), breaks, 0, port.CellsLen(breaks), out, work)
	result := make([]MarkCandidate, 0, count)
	for k := int32(0); k < count; k++ {
		start, length := port.CellsAt(out, 2*k), port.CellsAt(out, 2*k+1)
		result = append(result, MarkCandidate{NodeID: nodeID, Start: start, Length: length, Text: textOf(cps, start, length)})
	}
	return result
}

// MarkCandidates is the mark candidates of every heading, paragraph and cell,
// in node order: what MarkCandidates gives for each one's text and the layout
// breaks the Model holds for it.
func (m *Model) MarkCandidates() []MarkCandidate {
	var result []MarkCandidate
	m.with(func(a *arenas) {
		out, breaks, work := port.NewCells(), port.NewCells(), port.NewCells()
		count := markspan.MsModelCandidates(a.Nodes, a.Attrs, a.Regions, a.Text, out, breaks, work)
		result = make([]MarkCandidate, 0, count)
		for k := int32(0); k < count; k++ {
			id, start, length := port.CellsAt(out, 3*k), port.CellsAt(out, 3*k+1), port.CellsAt(out, 3*k+2)
			text := textOf(a.Text, model.NodeTextStart(a.Nodes, id)+start, length)
			result = append(result, MarkCandidate{NodeID: id, Start: start, Length: length, Text: text})
		}
	})
	return result
}

var markIdentifier = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._:/-]*$`)

func appendMarkText(cells *port.Cells, value string) (int32, int32, error) {
	start := port.CellsLen(cells)
	if int64(start)+int64(len(value)) > math.MaxInt32 {
		return 0, 0, fmt.Errorf("mark overlay exceeds the supported size")
	}
	for _, cp := range value {
		port.CellsPush(cells, cp)
	}
	return start, port.CellsLen(cells) - start, nil
}

// Kind is a node's kind, by kin's own table (`emon.model` `nk`): `Name()` is the JSON `kind`.
type Kind int32

// Name is the JSON `kind`.
func (k Kind) Name() string {
	var sb strings.Builder
	model.NkEmitName(&sb, int32(k))
	return sb.String()
}

// KindNamed is the kind with this JSON name (`"paragraph"`), if there is one.
func KindNamed(name string) (Kind, bool) {
	for k := int32(1); k <= model.NkInitial(); k++ {
		if Kind(k).Name() == name {
			return Kind(k), true
		}
	}
	return 0, false
}

// Page is a page of the Model's page table (SPEC 3.7). Sizes are in centipoints (1/100 point), as displayed.
type Page struct {
	Number   int32
	Label    string
	HasLabel bool
	Width    int32
	Height   int32
	Rotation int32
	Kind     string
}

// Region is a region of a node: a page and a box in centipoints, origin top left of the displayed page.
type Region struct {
	Page           int32
	X0, Y0, X1, Y1 int32
}

// AttrKind says which field of an Attr is meant (kin's `av-*`).
type AttrKind int

const (
	AttrInt AttrKind = iota
	AttrText
	// AttrNode is another node, by index.
	AttrNode
	AttrBool
)

// Attr is an attribute's typed value.
type Attr struct {
	Kind AttrKind
	Int  int32
	Text string
	Node int32
	Bool bool
}

// Dropped is an entry of the ledger of dropped content (SPEC 3.7).
type Dropped struct {
	Reason string
	Page   int32
	Region Region
	Text   string
}

func (m *Model) with(f func(a *arenas)) {
	m.core.mu.Lock()
	defer m.core.mu.Unlock()
	f(m.core.a)
}

// WithMarks returns an independent Model with a replacement mark overlay.
// An empty slice clears marks. Marks are ordered by start within each node,
// keeping input order for ties.
func (m *Model) WithMarks(input []Mark) (*Model, error) {
	marks := make([]MarkWithTerm, len(input))
	for i, mark := range input {
		marks[i].Mark = mark
	}
	return m.WithMarkTerms(marks)
}

// MarkWithTerm records the configured wording matched by a mark.
type MarkWithTerm struct {
	Mark
	Term *string
}

// WithMarkTerms replaces the overlay and records any supplied terms.
func (m *Model) WithMarkTerms(input []MarkWithTerm) (*Model, error) {
	if len(input) == 0 {
		return &Model{core: m.core}, nil
	}
	sorted := append([]MarkWithTerm(nil), input...)
	sort.SliceStable(sorted, func(i, j int) bool {
		if sorted[i].NodeID != sorted[j].NodeID {
			return sorted[i].NodeID < sorted[j].NodeID
		}
		return sorted[i].Start < sorted[j].Start
	})
	overlay := enctx.NewMarkOverlay()
	nodeCount := m.NodeCount()
	previousNode, textLength := int32(-1), 0
	for _, mark := range sorted {
		id := mark.NodeID
		if id < 0 || int(id) >= nodeCount {
			return nil, fmt.Errorf("node %d cannot carry marks", id)
		}
		if id != previousNode {
			node := Node{m: m, n: id}
			switch int32(node.Kind()) {
			case model.NkHeading(), model.NkParagraph(), model.NkCell(), model.NkTerm(), model.NkDefinition():
				textLength = utf8.RuneCountInString(node.Text())
			default:
				return nil, fmt.Errorf("node %d cannot carry marks", id)
			}
			previousNode = id
		}
		if mark.Start < 0 || mark.Length <= 0 || int64(mark.Start)+int64(mark.Length) > int64(textLength) {
			return nil, fmt.Errorf("mark span falls outside the text of node %d", id)
		}
		if !markIdentifier.MatchString(mark.Tag) || !markIdentifier.MatchString(mark.Source) {
			return nil, fmt.Errorf("invalid mark tag or source identifier")
		}
		tag, tagLen, err := appendMarkText(overlay.Text, mark.Tag)
		if err != nil {
			return nil, err
		}
		source, sourceLen, err := appendMarkText(overlay.Text, mark.Source)
		if err != nil {
			return nil, err
		}
		conf, confLen := int32(-1), int32(0)
		if mark.Confidence != nil {
			value := *mark.Confidence
			if !(value >= 0 && value <= 1) {
				return nil, fmt.Errorf("mark confidence must be a finite number between 0 and 1")
			}
			if value == 0 {
				value = 0 // Canonicalize negative zero.
			}
			conf, confLen, err = appendMarkText(overlay.Text, strconv.FormatFloat(value, 'f', -1, 64))
			if err != nil {
				return nil, err
			}
		}
		term, termLen := int32(-1), int32(0)
		if mark.Term != nil {
			term, termLen, err = appendMarkText(overlay.Text, *mark.Term)
			if err != nil {
				return nil, err
			}
		}
		if marks.MoAddTerm(overlay, id, mark.Start, mark.Length, tag, tagLen, source, sourceLen, conf, confLen, term, termLen) != 0 {
			return nil, fmt.Errorf("mark overlay exceeds the supported size")
		}
	}
	return &Model{core: m.core, overlay: overlay}, nil
}

// Root is the document node.
func (m *Model) Root() Node { return Node{m: m, n: 0} }

// Source is what stage 0 said of the input this Model was made from.
func (m *Model) Source() Intake { return m.core.intake }

// Node looks up a document node by ID, including nodes outside the body.
func (m *Model) Node(id int32) (Node, bool) {
	if id < 0 || int(id) >= m.NodeCount() {
		return Node{}, false
	}
	return Node{m: m, n: id}, true
}

// AddMetadata appends a nonempty record to the shared document. Keys and
// string values must be UTF-8. Integers must be int or int32 and fit in int32.
// Invalid input leaves the document unchanged.
func (m *Model) AddMetadata(id int32, record map[string]any) bool {
	if len(record) == 0 || id < 0 {
		return false
	}
	keys := make([]string, 0, len(record))
	for key, v := range record {
		if !utf8.ValidString(key) {
			return false
		}
		switch value := v.(type) {
		case string:
			if !utf8.ValidString(value) {
				return false
			}
		case int:
			if value < math.MinInt32 || value > math.MaxInt32 {
				return false
			}
		case int32:
		default:
			return false
		}
		keys = append(keys, key)
	}
	sort.Strings(keys)
	var added bool
	m.with(func(a *arenas) {
		if id >= model.NodeCount(a.Nodes) {
			return
		}
		start := port.CellsLen(a.Text)
		put := func(s string) {
			port.CellsPush(a.Text, int32(utf8.RuneCountInString(s)))
			for _, r := range s {
				port.CellsPush(a.Text, r)
			}
		}
		for _, key := range keys {
			put(key)
			switch v := record[key].(type) {
			case string:
				put(v)
			case int:
				port.CellsPush(a.Text, -1)
				port.CellsPush(a.Text, int32(v))
			case int32:
				port.CellsPush(a.Text, -1)
				port.CellsPush(a.Text, v)
			}
		}
		model.NodeAddAttrText(a.Nodes, a.Attrs, id, model.FkMetadata(), start, port.CellsLen(a.Text)-start)
		added = true
	})
	return added
}

// Metadata returns detached records in insertion order. Numeric values are int32.
func (n Node) Metadata() []map[string]any {
	var records []map[string]any
	n.m.with(func(a *arenas) {
		key := model.FkMetadata()
		for attr := model.NodeAttr(a.Nodes, a.Attrs, n.n, key); attr >= 0; attr = model.AttrFindNext(a.Attrs, attr, key) {
			at := model.AttrValue(a.Attrs, attr)
			end := at + model.AttrLen(a.Attrs, attr)
			read := func() string {
				size := port.CellsAt(a.Text, at)
				at++
				text := textOf(a.Text, at, size)
				at += size
				return text
			}
			record := make(map[string]any)
			for at < end {
				name := read()
				if port.CellsAt(a.Text, at) == -1 {
					record[name] = port.CellsAt(a.Text, at+1)
					at += 2
				} else {
					record[name] = read()
				}
			}
			records = append(records, record)
		}
	})
	return records
}

// NodeCount is the number of nodes.
func (m *Model) NodeCount() int {
	var n int32
	m.with(func(a *arenas) { n = model.NodeCount(a.Nodes) })
	return int(n)
}

// Pages is the page table.
func (m *Model) Pages() []Page {
	var out []Page
	m.with(func(a *arenas) {
		for p := int32(0); p < model.PageCount(a.Pages); p++ {
			ls, ll := model.PageLabelStart(a.Pages, p), model.PageLabelLen(a.Pages, p)
			var kind strings.Builder
			model.PkEmitName(&kind, model.PageKind(a.Pages, p))
			pg := Page{Number: model.PageNumber(a.Pages, p), Width: model.PageW(a.Pages, p), Height: model.PageH(a.Pages, p),
				Rotation: model.PageRot(a.Pages, p), Kind: kind.String()}
			if ls >= 0 {
				pg.Label, pg.HasLabel = textOf(a.Text, ls, ll), true
			}
			out = append(out, pg)
		}
	})
	return out
}

// Furniture is the furniture templates (SPEC 3.7): the top-level `furniture` nodes, in order.
func (m *Model) Furniture() []Node {
	var ids []int32
	m.with(func(a *arenas) {
		for n := int32(0); n < model.NodeCount(a.Nodes); n++ {
			if model.NodeKind(a.Nodes, n) == model.NkFurniture() && model.NodeParent(a.Nodes, n) == -1 {
				ids = append(ids, n)
			}
		}
	})
	return m.nodes(ids)
}

func (m *Model) nodes(ids []int32) []Node {
	out := make([]Node, len(ids))
	for i, n := range ids {
		out[i] = Node{m: m, n: n}
	}
	return out
}

// Dropped is the ledger of dropped content.
func (m *Model) Dropped() []Dropped {
	var out []Dropped
	m.with(func(a *arenas) {
		l := a.Ledger
		for i := int32(0); i < model.LedgerCount(l); i++ {
			var reason strings.Builder
			model.DrEmitName(&reason, model.LedgerReason(l, i))
			ts, tl := model.LedgerTextStart(l, i), model.LedgerTextLen(l, i)
			d := Dropped{Reason: reason.String(), Page: model.LedgerPage(l, i),
				Region: Region{model.LedgerPage(l, i), model.LedgerX0(l, i), model.LedgerY0(l, i), model.LedgerX1(l, i), model.LedgerY1(l, i)}}
			if ts >= 0 {
				d.Text = textOf(a.Text, ts, tl)
			}
			out = append(out, d)
		}
	})
	return out
}

// Find is every node of a kind, in document order (the arena is in preorder: `model-check` says so).
func (m *Model) Find(kind Kind) []Node {
	var ids []int32
	m.with(func(a *arenas) {
		for n := int32(0); n < model.NodeCount(a.Nodes); n++ {
			if model.NodeKind(a.Nodes, n) == int32(kind) {
				ids = append(ids, n)
			}
		}
	})
	return m.nodes(ids)
}

// Evidence is the text layer's evidence dump, when `Options.KeepEvidence` asked for it.
func (m *Model) Evidence() (string, bool) {
	if m.core.evidence == nil {
		return "", false
	}
	return *m.core.evidence, true
}

// ToJSON is SPEC 4's canonical JSON.
func (m *Model) ToJSON(o JSONOptions) string {
	var sb strings.Builder
	m.with(func(a *arenas) {
		var pretty int32
		if o.Pretty {
			pretty = 1
		}
		if m.overlay != nil {
			json.JsEmitMarked(&sb, pretty, a.Nodes, a.Attrs, a.Regions, a.Text, a.Pages, a.Ledger, a.Layout, a.Assets, a.Uses, m.overlay)
		} else {
			json.JsEmit(&sb, pretty, a.Nodes, a.Attrs, a.Regions, a.Text, a.Pages, a.Ledger, a.Layout, a.Assets, a.Uses)
		}
	})
	return sb.String()
}

// ToHTML is SPEC 5's HTML for crawlers.
func (m *Model) ToHTML(o HTMLOptions) string {
	bits, below := o.bits()
	var sb strings.Builder
	prefix := port.NewCells()
	for _, ch := range o.AssetPrefix {
		port.CellsPush(prefix, int32(ch))
	}
	m.with(func(a *arenas) {
		if m.overlay != nil {
			html.HtmlEmitMarked(&sb, bits, below, a.Nodes, a.Attrs, a.Regions, a.Text, a.Pages, a.Ledger, a.Layout, a.Assets, a.Uses, a.Abytes, prefix, m.overlay)
		} else {
			html.HtmlEmit(&sb, bits, below, a.Nodes, a.Attrs, a.Regions, a.Text, a.Pages, a.Ledger, a.Layout, a.Assets, a.Uses, a.Abytes, prefix)
		}
	})
	return sb.String()
}

// Serialize is the same, by an `Output` value.
func (m *Model) Serialize(o Output) string {
	if o.HTML != nil {
		return m.ToHTML(*o.HTML)
	}
	if o.JSON != nil {
		return m.ToJSON(*o.JSON)
	}
	return m.ToJSON(JSONOptions{})
}

// ------------------------------------------------------------------ assets (P3.13, SPEC 10.11, D117)
//
// An asset is a picture the Model carries beside its tree: a `figure` or `seal` whose content is one image the document embeds
// (its original JPEG bytes, or its pixels as the canonical PNG). The bytes live in the Model (kin's `abytes`); Bytes copies them out
// (the arenas sit behind a lock). Nothing here exists unless `Options.Assets` was on.

// AssetUse is one use of an asset: the node and the page region its pixels map to.
type AssetUse struct {
	Node   int32
	Region Region
}

// AssetFile is one asset as a file for the caller to write beside the HTML: its name, media type and bytes.
type AssetFile struct {
	Name      string
	MediaType string
	Bytes     []byte
}

// Asset is a view of the Model's asset table (an index, like a Node).
type Asset struct {
	m  *Model
	id int32
}

func (a Asset) String() string { return "Asset(" + itoa(a.id) + " " + a.Name() + ")" }

func (a Asset) num(f func(c *port.Cells, i int32) int32) int32 {
	var v int32
	a.m.with(func(x *arenas) { v = f(x.Assets, a.id) })
	return v
}

// ID is the asset's id: its index in Model.Assets, in admission order.
func (a Asset) ID() int32 { return a.id }

// Name is the file name, `a<id>.jpg` or `a<id>.png`.
func (a Asset) Name() string {
	if a.num(model.AssetType) == model.AmtJpeg() {
		return "a" + itoa(a.id) + ".jpg"
	}
	return "a" + itoa(a.id) + ".png"
}

// MediaType is `image/jpeg` or `image/png`.
func (a Asset) MediaType() string {
	var sb strings.Builder
	model.AmtEmitName(&sb, a.num(model.AssetType))
	return sb.String()
}

// Origin is `embedded` or `decoded` (`cropped` and `rendered` arrive with the `figures` level).
func (a Asset) Origin() string {
	var sb strings.Builder
	model.AoEmitName(&sb, a.num(model.AssetOrigin))
	return sb.String()
}

// From is what the pixels were before: `dct`, `flate`, `lzw`, `runlength`, `raw`, ...
func (a Asset) From() string {
	var sb strings.Builder
	model.AfmEmitName(&sb, a.num(model.AssetFrom))
	return sb.String()
}

// Object is the image XObject's object number, when it has one.
func (a Asset) Object() (int32, bool) {
	o := a.num(model.AssetObject)
	return o, o >= 0
}

// SHA256 is the SHA-256 of the encoded bytes, 64 lower-case hex digits.
func (a Asset) SHA256() string {
	const digits = "0123456789abcdef"
	var sb strings.Builder
	a.m.with(func(x *arenas) {
		for i := int32(0); i < 8; i++ {
			w := uint32(model.AssetSha(x.Assets, a.id, i))
			for k := 28; k >= 0; k -= 4 {
				sb.WriteByte(digits[(w>>uint(k))&15])
			}
		}
	})
	return sb.String()
}

// Width is the asset's pixel width.
func (a Asset) Width() int32 { return a.num(model.AssetW) }

// Height is the asset's pixel height.
func (a Asset) Height() int32 { return a.num(model.AssetH) }

// DPI is the render's resolution; only a rendered asset has one.
func (a Asset) DPI() (int32, bool) {
	d := a.num(model.AssetDpi)
	return d, d > 0
}

// Flags are `overlaid`, `clip-bbox`, `transformed`, `icc`, `scaled`, `text-overlap`.
func (a Asset) Flags() []string {
	bits := a.num(model.AssetFlags)
	var out []string
	for b := 0; b < 6; b++ {
		bit := int32(1) << b
		if bits&bit != 0 {
			var sb strings.Builder
			model.AfgEmitName(&sb, bit)
			out = append(out, sb.String())
		}
	}
	return out
}

// Uses is every node that shows it, with the page region its pixels map to.
func (a Asset) Uses() []AssetUse {
	var out []AssetUse
	a.m.with(func(x *arenas) {
		for u := model.AssetUseHead(x.Assets, a.id); u >= 0; u = model.UseNext(x.Uses, u) {
			out = append(out, AssetUse{Node: model.UseNode(x.Uses, u),
				Region: Region{model.UsePage(x.Uses, u), model.UseX0(x.Uses, u), model.UseY0(x.Uses, u), model.UseX1(x.Uses, u), model.UseY1(x.Uses, u)}})
		}
	})
	return out
}

// Bytes is the encoded bytes (a copy: the Model's arenas sit behind a lock).
func (a Asset) Bytes() []byte {
	var out []byte
	a.m.with(func(x *arenas) {
		s, n := model.AssetBstart(x.Assets, a.id), model.AssetBlen(x.Assets, a.id)
		out = make([]byte, 0, n)
		for i := s; i < s+n; i++ {
			out = append(out, byte(port.BufAt(x.Abytes, i)))
		}
	})
	return out
}

// Assets is the asset table, in admission order; empty unless `Options.Assets` was on.
func (m *Model) Assets() []Asset {
	var n int32
	m.with(func(a *arenas) { n = model.AssetCount(a.Assets) })
	out := make([]Asset, 0, n)
	for id := int32(0); id < n; id++ {
		out = append(out, Asset{m: m, id: id})
	}
	return out
}

// Asset is the asset with this id, if there is one.
func (m *Model) Asset(id int32) (Asset, bool) {
	var n int32
	m.with(func(a *arenas) { n = model.AssetCount(a.Assets) })
	if id < 0 || id >= n {
		return Asset{}, false
	}
	return Asset{m: m, id: id}, true
}

// AssetFiles is the sidecar: every asset's file name, media type and bytes, for the caller to write beside the HTML (`external`).
func (m *Model) AssetFiles() []AssetFile {
	var out []AssetFile
	for _, a := range m.Assets() {
		out = append(out, AssetFile{Name: a.Name(), MediaType: a.MediaType(), Bytes: a.Bytes()})
	}
	return out
}

// Asset is the asset this `figure` or `seal` shows, if it has one (SPEC 10.11).
func (n Node) Asset() (Asset, bool) {
	at, ok := n.Attr("asset")
	if !ok || at.Kind != AttrInt {
		return Asset{}, false
	}
	return n.m.Asset(at.Int)
}

// NoAsset is why it has no asset (`withheld`, `part`, `vector`, `composite`, `colorspace`, `codec`, `render`, `too-large`,
// `budget`), when `Options.Assets` was on and it has none.
func (n Node) NoAsset() (string, bool) {
	var s string
	var found bool
	n.m.with(func(a *arenas) {
		at := model.AttrFind(a.Attrs, model.NodeAttrHead(a.Nodes, n.n), model.FkNoasset())
		if at < 0 {
			return
		}
		var sb strings.Builder
		model.NzEmitName(&sb, model.AttrValue(a.Attrs, at))
		s, found = sb.String(), true
	})
	return s, found
}

// Node is a node: the Model and an index. It borrows, it never copies.
type Node struct {
	m *Model
	n int32
}

func (n Node) String() string { return "Node(" + itoa(n.n) + " " + n.Kind().Name() + ")" }

func itoa(v int32) string {
	var sb strings.Builder
	port.TextI32(&sb, v)
	return sb.String()
}

func (n Node) num(f func(c *port.Cells, i int32) int32) int32 {
	var v int32
	n.m.with(func(a *arenas) { v = f(a.Nodes, n.n) })
	return v
}

// Index is the node's index in the Model (kin's `node-*` accessors take it).
func (n Node) Index() int { return int(n.n) }

// ID is the JSON `id`: the index. Inline nodes carry none in JSON (D052) but have an index here.
func (n Node) ID() int32 { return n.n }

// Kind is the node's kind.
func (n Node) Kind() Kind { return Kind(n.num(model.NodeKind)) }

// Conf is the confidence, 0..=1000, or -1 when the node has none.
func (n Node) Conf() int32 { return n.num(model.NodeConf) }

// Sources is provenance (SPEC 3.5), as the JSON `src` names, in kin's bit order.
func (n Node) Sources() []string {
	bits := n.num(model.NodeSrc)
	var out []string
	for b := 0; b < 9; b++ {
		bit := int32(1) << b
		if bits&bit != 0 {
			var sb strings.Builder
			model.SrEmitName(&sb, bit)
			out = append(out, sb.String())
		}
	}
	return out
}

// Flags is the warning bits (SPEC 3.3), raw: kin's `fl-*`.
func (n Node) Flags() int32 { return n.num(model.NodeFlags) }

// Parent is the parent node, absent for the root.
func (n Node) Parent() (Node, bool) {
	p := n.num(model.NodeParent)
	if p < 0 {
		return Node{}, false
	}
	return Node{m: n.m, n: p}, true
}

// Children is every child in document order: blocks and inlines alike (`Inlines` and `Blocks` split them).
func (n Node) Children() []Node {
	var out []Node
	c := n.num(model.NodeFirstChild)
	for c >= 0 {
		out = append(out, Node{m: n.m, n: c})
		var next int32
		n.m.with(func(a *arenas) { next = model.NodeNext(a.Nodes, c) })
		c = next
	}
	return out
}

// IsInline is whether the node is an inline.
func (n Node) IsInline() bool { return n.num(model.NodeIsInline) == 1 }

// Inlines is the inline children.
func (n Node) Inlines() []Node {
	var out []Node
	for _, c := range n.Children() {
		if c.IsInline() {
			out = append(out, c)
		}
	}
	return out
}

// Blocks is the block children.
func (n Node) Blocks() []Node {
	var out []Node
	for _, c := range n.Children() {
		if !c.IsInline() {
			out = append(out, c)
		}
	}
	return out
}

func (n Node) own() (string, bool) {
	if n.num(model.NodeHasText) != 1 {
		return "", false
	}
	st, ln := n.num(model.NodeTextStart), n.num(model.NodeTextLen)
	var s string
	n.m.with(func(a *arenas) { s = textOf(a.Text, st, ln) })
	return s, true
}

// Text is the node's plain text: its own run when it has one, else (D052, as the JSON's `text`) the text of
// its inline children, a line break as a newline, a span or link by descent. Empty for a node with neither.
func (n Node) Text() string {
	if s, ok := n.own(); ok {
		return s
	}
	var sb strings.Builder
	n.derive(&sb)
	return sb.String()
}

func (n Node) derive(sb *strings.Builder) {
	for _, c := range n.Children() {
		k := c.Kind()
		if int32(k) == model.NkLinebreak() {
			sb.WriteByte('\n')
		}
		if model.NkIsInline(int32(k)) == 1 {
			if s, ok := c.own(); ok {
				sb.WriteString(s)
			}
			c.derive(sb)
		}
	}
}

// Regions is the regions the node covers, one per page (or column fragment): centipoints.
func (n Node) Regions() []Region {
	var out []Region
	n.m.with(func(a *arenas) {
		r := model.NodeRegionHead(a.Nodes, n.n)
		for i := int32(0); i < model.NodeRegionCount(a.Nodes, n.n); i++ {
			out = append(out, Region{model.RegionPage(a.Regions, r), model.RegionX0(a.Regions, r), model.RegionY0(a.Regions, r),
				model.RegionX1(a.Regions, r), model.RegionY1(a.Regions, r)})
			r = model.RegionNext(a.Regions, r)
		}
	})
	return out
}

// Attr is an attribute by its JSON name (`level`, `align`, `locale`, ...), typed; false when absent.
func (n Node) Attr(name string) (Attr, bool) {
	if name == "metadata" {
		return Attr{}, false
	}
	var out Attr
	var found bool
	n.m.with(func(a *arenas) {
		at := model.NodeAttrHead(a.Nodes, n.n)
		for at >= 0 {
			var key strings.Builder
			model.FkEmitName(&key, model.AttrKey(a.Attrs, at))
			if key.String() == name {
				v, l := model.AttrValue(a.Attrs, at), model.AttrLen(a.Attrs, at)
				switch model.AttrVkind(a.Attrs, at) {
				case model.AvText():
					out = Attr{Kind: AttrText, Text: textOf(a.Text, v, l)}
				case model.AvNode():
					out = Attr{Kind: AttrNode, Node: v}
				case model.AvBool():
					out = Attr{Kind: AttrBool, Bool: v != 0}
				default:
					out = Attr{Kind: AttrInt, Int: v}
				}
				found = true
				return
			}
			at = model.AttrNext(a.Attrs, at)
		}
	})
	return out, found
}

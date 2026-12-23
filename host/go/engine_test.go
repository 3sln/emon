// The Engine API's native tests, Go (DEVLOG P2.1), run by `bb slice` (`kin/scripts/slice`) against the
// assembled module (`kin/scripts/emon-go-build`): the twin of `host/rust/tests/engine.rs`, test for test. They
// read fixtures from the repository's `test/`: a TEST may read files, the library may not (D058). What they hold:
//
//   - the byte-source adapters (bytes, io.ReaderAt, io.ReadSeeker, spooled io.Reader) give IDENTICAL JSON and HTML;
//   - a 512-byte ASYNC source (misses, fetch rounds, re-runs) gives the in-memory run's output, byte for byte,
//     over the slice's fixtures AND every PDF fixture of `test/pdf` (an error must be the same error);
//   - D040's three encryption errors, distinct; a password opens what it opens, and equals the plain twin;
//   - the input-bytes limit is checked against the SIZE before any byte is read; a source that lies about its
//     size is `source-changed`;
//   - several inputs as one document are refused, not approximated; `assets` (P3.13) is opt-in, a JPEG passes through, a
//     Flate image is a PNG, a codec image says why not, and a 512-byte async source gives the same files;
//   - record and replay; the walkable Model; and that the library names no filesystem;
//   - (render_test.go) the Renderer port, P6.2, D127.
package emon

import (
	"bytes"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"regexp"
	"sort"
	"strings"
	"testing"

	"emon/oil"
	"emon/plan"
	"emon/planrun"
	"emon/port"
)

func root() string {
	if r := os.Getenv("EMON_ROOT"); r != "" {
		return r
	}
	return filepath.Join("..", "..")
}

func read(t *testing.T, rel string) []byte {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(root(), rel))
	if err != nil {
		t.Fatal(err)
	}
	return b
}

var slice = []string{"h-plain", "h-keyword", "h-inverted-numbered", "h-numbered", "initial-image", "initial-vector", "furn-informative"}

func synth(t *testing.T, name string) []byte {
	return read(t, "test/corpus/synth/pdf/"+name+".pdf")
}

func js(m *Model) string { return m.ToJSON(JSONOptions{Pretty: true}) }

func asyncEngine(chunk int) *Engine {
	c := DefaultConfig()
	c.ChunkSize, c.SimulateAsync = chunk, true
	return NewEngine(c)
}

func one(in Input) []Input { return []Input{in} }

func must(t *testing.T, m *Model, err error) *Model {
	t.Helper()
	if err != nil {
		t.Fatal(err)
	}
	return m
}

func errName(err error) string {
	var e *Error
	if errors.As(err, &e) {
		return e.Name()
	}
	if err == nil {
		return ""
	}
	return "?" + err.Error()
}

// a plain io.Reader: no seek
type forward struct{ r *bytes.Reader }

func (f forward) Read(b []byte) (int, error) { return f.r.Read(b) }

func TestTheAdaptersGiveIdenticalJSONAndHTML(t *testing.T) {
	for _, name := range slice {
		b := synth(t, name)
		e := NewEngine(DefaultConfig())
		o := DefaultOptions()
		m0, err := e.Convert(one(BytesInput(b)), o)
		by := must(t, m0, err)
		seekIn, err := SeekableInput(bytes.NewReader(b))
		if err != nil {
			t.Fatal(err)
		}
		spoolIn, err := SpooledInput(forward{bytes.NewReader(b)}, 1<<30)
		if err != nil {
			t.Fatal(err)
		}
		tiny := DefaultConfig()
		tiny.ChunkSize = 64
		sections := map[string]Input{
			"readerat": ReaderAtInput(bytes.NewReader(b), int64(len(b))),
			"seek":     seekIn,
			"spool":    spoolIn,
			"copy":     NewInput(NewBytesSource(b)),
		}
		want, wantHTML := js(by), by.ToHTML(DefaultHTMLOptions())
		if !strings.Contains(want, "\"paragraph\"") {
			t.Fatalf("%s has paragraphs", name)
		}
		for what, in := range sections {
			m, err := e.Convert(one(in), o)
			if got := js(must(t, m, err)); got != want {
				t.Errorf("%s: %s JSON differs", name, what)
			}
			if got := m.ToHTML(DefaultHTMLOptions()); got != wantHTML {
				t.Errorf("%s: %s HTML differs", name, what)
			}
		}
		// a seekable source through a tiny SYNC cache: chunks filled inline, no miss ever
		in, _ := SeekableInput(bytes.NewReader(b))
		m, err := NewEngine(tiny).Convert(one(in), o)
		if js(must(t, m, err)) != want {
			t.Errorf("%s: sync chunks differ", name)
		}
	}
}

func TestA512ByteAsyncSourceEqualsTheInMemoryRun(t *testing.T) {
	for _, name := range slice {
		b := synth(t, name)
		o := DefaultOptions()
		mem, ms, err := NewEngine(DefaultConfig()).ConvertStats(one(BytesInput(b)), o)
		must(t, mem, err)
		if ms.Attempts != 1 || ms.FetchRounds != 0 {
			t.Errorf("in memory: one attempt, no fetch: %+v", ms)
		}
		asy, st, err := asyncEngine(512).ConvertStats(one(BytesInput(b)), o)
		must(t, asy, err)
		if js(asy) != js(mem) || asy.ToHTML(DefaultHTMLOptions()) != mem.ToHTML(DefaultHTMLOptions()) {
			t.Errorf("%s: async differs from memory", name)
		}
		if st.FetchRounds < 1 || st.Attempts != st.FetchRounds+1 {
			t.Errorf("%s: it missed and re-ran: %+v", name, st)
		}
		if st.BytesFetched > uint64(len(b)) || st.FetchRounds > 24 {
			t.Errorf("%s: never more than the input, inside FETCH_ROUNDS: %+v", name, st)
		}
		in, _ := SeekableInput(bytes.NewReader(b))
		seek, err := asyncEngine(512).Convert(one(in), o)
		if js(must(t, seek, err)) != js(mem) {
			t.Errorf("%s: async over io.ReadSeeker differs", name)
		}
	}
}

func resultOf(e *Engine, b []byte, pw *string) (string, string) {
	in := BytesInput(b)
	if pw != nil {
		in = in.WithPassword([]byte(*pw))
	}
	m, err := e.Convert(one(in), DefaultOptions())
	if err != nil {
		return "", errName(err)
	}
	return m.ToJSON(JSONOptions{}), ""
}

func TestEveryPDFFixtureIsTheSameResultInMemoryAndAsync(t *testing.T) {
	mem, asy := NewEngine(DefaultConfig()), asyncEngine(512)
	var files []string
	for _, dir := range []string{"test/pdf", "test/pdf/p3", "test/content", "test/fuzz"} {
		m, _ := filepath.Glob(filepath.Join(root(), dir, "*.pdf"))
		files = append(files, m...)
	}
	sort.Strings(files)
	if len(files) <= 60 {
		t.Fatalf("found the fixtures: %d", len(files))
	}
	ok, refused := 0, 0
	for _, f := range files {
		b, err := os.ReadFile(f)
		if err != nil {
			t.Fatal(err)
		}
		a1, e1 := resultOf(mem, b, nil)
		a2, e2 := resultOf(asy, b, nil)
		if a1 != a2 || e1 != e2 {
			t.Errorf("%s: in memory and async 512 differ (%q vs %q)", f, e1, e2)
		}
		if e1 == "" {
			ok++
		} else {
			refused++
		}
	}
	t.Logf("%d fixtures: %d converted, %d refused with a named error, each the same both ways", len(files), ok, refused)
	if ok <= 20 {
		t.Errorf("only %d converted", ok)
	}
}

func TestEncryptionErrorsAreDistinctAndAPasswordOpensWhatItOpens(t *testing.T) {
	e := NewEngine(DefaultConfig())
	s := func(v string) *string { return &v }
	plain, perr := resultOf(e, read(t, "test/pdf/p3/plain.pdf"), nil)
	if perr != "" {
		t.Fatal(perr)
	}
	locked := read(t, "test/pdf/p3/crypt-aes-128-user.pdf")
	if _, n := resultOf(e, locked, nil); n != "password-required" {
		t.Errorf("no password: %q", n)
	}
	if _, n := resultOf(e, locked, s("wrong-password")); n != "password-incorrect" {
		t.Errorf("wrong password: %q", n)
	}
	if j, n := resultOf(e, locked, s("user-secret")); n != "" || j != plain {
		t.Errorf("the user password: the plain twin's Model (%q)", n)
	}
	if j, n := resultOf(e, locked, s("owner-secret")); n != "" || j != plain {
		t.Errorf("the owner password too (%q)", n)
	}
	if j, n := resultOf(e, read(t, "test/pdf/p3/crypt-aes-128-empty.pdf"), nil); n != "" || j != plain {
		t.Errorf("the empty user password is tried by itself (%q)", n)
	}
	if _, n := resultOf(e, read(t, "test/pdf/p3/unsupported-pubsec.pdf"), nil); n != "encryption-unsupported" {
		t.Errorf("pubsec: %q", n)
	}
	asy := asyncEngine(512)
	r6 := read(t, "test/pdf/p3/crypt-aes-256-r6-user.pdf")
	if _, n := resultOf(asy, r6, nil); n != "password-required" {
		t.Errorf("async, no password: %q", n)
	}
	if _, n := resultOf(asy, r6, s("nope")); n != "password-incorrect" {
		t.Errorf("async, wrong password: %q", n)
	}
	// a password is never in the printed form of an Input
	if strings.Contains(BytesInput([]byte{1}).WithPassword([]byte("hunter2")).String(), "hunter2") {
		t.Error("the password is in the Input's String")
	}
}

// A source that must not be read: a size check that happens first never reads it.
type unreadable int64

func (u unreadable) Size() int64 { return int64(u) }
func (u unreadable) ReadAt(p []byte, off int64) (int, error) {
	panic("a source over the input-bytes limit was read")
}

// A source whose size says more than it has.
type liar struct {
	b []byte
	n int64
}

func (l liar) Size() int64 { return l.n }
func (l liar) ReadAt(p []byte, off int64) (int, error) {
	if off >= int64(len(l.b)) {
		return 0, nil
	}
	return copy(p, l.b[off:]), nil
}

func TestTheInputBytesLimitIsCheckedAgainstTheSizeBeforeAByteIsRead(t *testing.T) {
	c := DefaultConfig()
	c.Limits = [][2]int32{{0, 1000}}
	_, err := NewEngine(c).Convert(one(NewInput(unreadable(5000))), DefaultOptions())
	var e *Error
	if !errors.As(err, &e) || e.Kind != ErrLimit || e.Name() != "input-bytes" || e.Limit != 1000 || e.Actual != 5000 {
		t.Errorf("limit 1000, size 5000: %v", err)
	}
	// the default is SPEC 7.4's 1 GiB: a size above it is refused too
	_, err = NewEngine(DefaultConfig()).Convert(one(NewInput(unreadable(5<<30))), DefaultOptions())
	if errName(err) != "input-bytes" {
		t.Errorf("5 GiB: %v", err)
	}
	// a spool that runs past its bound is the same named limit
	if _, err := SpooledInput(bytes.NewReader(make([]byte, 5000)), 1000); err == nil || !strings.HasPrefix(err.Error(), "input-bytes") {
		t.Errorf("spool: %v", err)
	}
	// a limit deeper in kin is named too (pages), and does not leak into the next conversion
	few := DefaultConfig()
	few.Limits = [][2]int32{{8, 1}}
	_, err = NewEngine(few).Convert(one(BytesInput(read(t, "test/pdf/p3/plain.pdf"))), DefaultOptions())
	if errName(err) != "pages" {
		t.Errorf("pages limit: %v", err)
	}
	if _, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(read(t, "test/pdf/p3/plain.pdf"))), DefaultOptions()); err != nil {
		t.Errorf("the limit leaked: %v", err)
	}
}

func TestASourceThatGivesFewerBytesThanItsSizeIsSourceChanged(t *testing.T) {
	b := synth(t, "h-plain")
	c := DefaultConfig()
	c.ChunkSize = 4096
	for name, e := range map[string]*Engine{"sync": NewEngine(c), "async": asyncEngine(512)} {
		_, err := e.Convert(one(NewInput(liar{b, int64(len(b)) + 10000})), DefaultOptions())
		if errName(err) != "source-changed" {
			t.Errorf("%s: %v", name, err)
		}
	}
}

func TestWhatIsNotImplementedIsRefused(t *testing.T) {
	e := NewEngine(DefaultConfig())
	b := synth(t, "h-plain")
	if _, err := e.Convert([]Input{BytesInput(b), BytesInput(b)}, DefaultOptions()); errName(err) != "unsupported" {
		t.Errorf("two inputs: %v", err)
	}
	if _, err := e.Convert(nil, DefaultOptions()); errName(err) != "no-input" {
		t.Errorf("no input: %v", err)
	}
	if _, err := e.Convert(one(BytesInput(read(t, "test/pdf/notpdf.pdf"))), DefaultOptions()); errName(err) != "unsupported-format" {
		t.Errorf("not a PDF: %v", err)
	}
	// With no OCR port, both policies preserve the text layer.
	always, never := DefaultOptions(), DefaultOptions()
	always.Ocr, never.Ocr = 4, 0
	m1, err := e.Convert(one(BytesInput(b)), always)
	m2, err2 := e.Convert(one(BytesInput(b)), never)
	if err != nil || err2 != nil || js(m1) != js(m2) {
		t.Error("the OCR policy changed the Model")
	}
}

func TestIntakeTakesAnyNumberOfInputs(t *testing.T) {
	e := NewEngine(DefaultConfig())
	v, err := e.Intake([]Input{BytesInput(synth(t, "h-plain")), BytesInput(read(t, "test/pdf/p3/crypt-aes-128-empty.pdf"))})
	if err != nil || len(v) != 2 {
		t.Fatalf("%v %v", v, err)
	}
	if v[0].Format != "pdf" || v[0].Pages != 2 || v[0].Encrypted || v[1].Pages != 3 || !v[1].Encrypted {
		t.Errorf("%+v", v)
	}
	if _, err := e.Intake(one(BytesInput(read(t, "test/pdf/p3/crypt-aes-128-user.pdf")))); errName(err) != "password-required" {
		t.Errorf("locked: %v", err)
	}
	m, err := e.Convert(one(BytesInput(synth(t, "h-plain"))), DefaultOptions())
	if must(t, m, err).Source().Pages != 2 || m.Source().Encrypted {
		t.Errorf("%+v", m.Source())
	}
}

func TestRecordAndReplayWithABornDigitalPageAskingForItsRasters(t *testing.T) {
	e := NewEngine(DefaultConfig())
	b := synth(t, "h-plain")
	opts := DefaultOptions()
	opts.Ocr = 4
	m, tr, err := e.Record(one(BytesInput(b)), opts)
	must(t, m, err)
	// at level 4 a born-digital page asks for its two rasters, the page with its text and without it; with no
	// Renderer each is answered `unsupported` and transcribed (two pages, four entries), and nothing is OCR'd
	if len(tr.Entries) != 4 {
		t.Fatalf("entries: %d", len(tr.Entries))
	}
	// at level 0 it asks for nothing
	never := DefaultOptions()
	never.Ocr = 0
	if _, tn, err := e.Record(one(BytesInput(b)), never); err != nil || len(tn.Entries) != 0 {
		t.Fatalf("at level 0: %d entries, %v", len(tn.Entries), err)
	}
	if len(tr.Inputs) != 1 || tr.Inputs[0] != [2]int32{0, int32(len(b))} {
		t.Errorf("inputs %v", tr.Inputs)
	}
	r, err := e.Replay(one(BytesInput(b)), opts, tr)
	if js(must(t, r, err)) != js(m) {
		t.Error("replay differs from record")
	}
	// a transcript is of the input it was recorded from
	if _, err := e.Replay(one(BytesInput(synth(t, "h-keyword"))), opts, tr); errName(err) != "transcript-bad" {
		t.Errorf("another input's transcript: %v", err)
	}
}

func TestTheModelCanBeWalked(t *testing.T) {
	e := NewEngine(DefaultConfig())
	o := DefaultOptions()
	o.Locale = "en-GB"
	m, err := e.Convert(one(BytesInput(synth(t, "h-plain"))), o)
	must(t, m, err)
	root := m.Root()
	if root.Kind().Name() != "document" {
		t.Errorf("root kind %s", root.Kind().Name())
	}
	if a, ok := root.Attr("locale"); !ok || a.Kind != AttrText || a.Text != "en-GB" {
		t.Errorf("locale %+v", a)
	}
	if !strings.Contains(m.ToJSON(JSONOptions{}), "\"locale\":\"en-GB\"") {
		t.Error("the JSON has no locale")
	}
	// the title is a heading (the heading analysis, D172) at the head of a section of level 1
	top := root.Children()
	if len(top) < 1 || top[0].Kind().Name() != "section" {
		t.Fatalf("top %v", top)
	}
	sec := top[0].Index()
	kids := top[0].Children()
	if len(kids) <= 2 || kids[0].Kind().Name() != "heading" || kids[0].Text() != "Field Notes on Soil Moisture" {
		t.Fatalf("children %v", kids)
	}
	if s := kids[0].Sources(); len(s) != 2 || s[0] != "text" || s[1] != "infer" {
		t.Errorf("sources %v", s)
	}
	if kids[0].Conf() != 500 {
		t.Errorf("conf %d", kids[0].Conf())
	}
	if p, ok := kids[0].Parent(); !ok || p.Index() != sec {
		t.Error("parent")
	}
	if _, ok := root.Parent(); ok {
		t.Error("the root has a parent")
	}
	rg := kids[0].Regions()
	if len(rg) != 1 || rg[0].Page != 1 || rg[0].X0 != 7200 || rg[0].Y0 != 9781 {
		t.Errorf("regions %v", rg)
	}
	para, ok := KindNamed("paragraph")
	if _, bad := KindNamed("nonsense"); !ok || bad {
		t.Error("KindNamed")
	}
	all := m.Find(para)
	n := 0
	for _, k := range kids {
		if k.Kind() == para {
			n++
		}
	}
	if len(all) < n {
		t.Error("Find misses paragraphs")
	}
	for i := 1; i < len(all); i++ {
		if all[i-1].Index() >= all[i].Index() {
			t.Error("document order")
		}
	}
	pages := m.Pages()
	if len(pages) != 2 || pages[0].Number != 1 || pages[0].Width != 61200 || pages[0].Height != 79200 || pages[0].Kind != "vector" {
		t.Errorf("pages %+v", pages)
	}
	if len(m.Furniture()) != 0 || len(m.Dropped()) != 0 {
		t.Error("furniture or dropped in a plain page")
	}
	// the walk and the JSON say the same text, paragraph by paragraph
	j := m.ToJSON(JSONOptions{})
	for _, k := range kids {
		if k.Kind() != para {
			continue
		}
		q := strings.ReplaceAll(strings.ReplaceAll(k.Text(), "\\", "\\\\"), "\"", "\\\"")
		if !strings.Contains(j, "\"text\":\""+q+"\"") {
			t.Errorf("JSON lacks %q", k.Text())
		}
	}
	// the keep-evidence option
	o2 := DefaultOptions()
	o2.KeepEvidence = true
	ev, err := e.Convert(one(BytesInput(synth(t, "h-plain"))), o2)
	if s, ok := must(t, ev, err).Evidence(); !ok || !strings.HasPrefix(s, "{\"emon-evidence\"") {
		t.Error("evidence")
	}
	if _, ok := m.Evidence(); ok {
		t.Error("evidence kept without asking")
	}
}

func TestTheModelIsReadableFromManyGoroutines(t *testing.T) {
	m, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(synth(t, "h-plain"))), DefaultOptions())
	must(t, m, err)
	want := m.ToJSON(JSONOptions{})
	done := make(chan string, 8)
	for i := 0; i < 8; i++ {
		go func() {
			for _, k := range m.Root().Children() {
				_ = k.Text()
			}
			done <- m.ToJSON(JSONOptions{})
		}()
	}
	for i := 0; i < 8; i++ {
		if <-done != want {
			t.Error("a concurrent read differs")
		}
	}
}

func TestTheLibraryNamesNoFilesystem(t *testing.T) {
	// D058: nothing under host/go (the Engine, its sources, the loop, the ports) opens a file or names a path.
	// `port/testport.go` (test support) is not the library.
	bad := regexp.MustCompile(`"io/ioutil"|"io/fs"|"path"|"path/filepath"|\bos\.(Open|OpenFile|ReadFile|WriteFile|Create|Stat|ReadDir|Mkdir|Remove|File)\b`)
	for _, f := range []string{"engine.go", "source.go", "model.go", "port/port.go", "port/plan.go", "port/render.go", "pdfium/pdfium.go", "pdfium/callback.go"} {
		src, err := os.ReadFile(f)
		if err != nil {
			src = read(t, "host/go/"+f)
		}
		for i, line := range strings.Split(string(src), "\n") {
			code := strings.SplitN(line, "//", 2)[0]
			if bad.MatchString(code) {
				t.Errorf("%s:%d names a filesystem: %s", f, i+1, line)
			}
		}
	}
}

// ---------------------------------------------------------------------------------------------- raster intake
// (P6.1, D187-D190) An image input is read through the `ImageDecode` port: one `image` page per frame.

func imageFx(t *testing.T, name string) []byte { return read(t, "test/image/"+name) }

func TestAnImageBecomesPagesAndAMultiPageTiffSeveral(t *testing.T) {
	e := NewEngine(DefaultConfig())
	m, err := e.Convert(one(BytesInput(imageFx(t, "png-phys300.png"))), DefaultOptions())
	m = must(t, m, err)
	pages := m.Pages()
	if len(pages) != 1 || pages[0].Kind != "image" {
		t.Fatalf("pages: %+v", pages)
	}
	// 48 x 36 pixels at 300 dpi: 11.52 x 8.64 pt, in centipoints
	if pages[0].Width != 1152 || pages[0].Height != 864 {
		t.Errorf("page size %dx%d", pages[0].Width, pages[0].Height)
	}
	if m.Source().Format != "png" {
		t.Errorf("format %q", m.Source().Format)
	}
	j := m.ToJSON(JSONOptions{})
	if !strings.Contains(j, `"source":{"format":"png","pages":1}`) || !strings.Contains(j, `"dpi":300,"px":[48,36]`) || strings.Contains(j, "dpi-unknown") {
		t.Errorf("json: %s", j)
	}
	// no stated resolution: read as 300 and flagged
	m, err = e.Convert(one(BytesInput(imageFx(t, "png-rgb8.png"))), DefaultOptions())
	if m = must(t, m, err); !strings.Contains(m.ToJSON(JSONOptions{}), "dpi-unknown") {
		t.Error("an image with no resolution is not flagged")
	}
	// a multi-page TIFF: three frames of three sizes, in order
	m, err = e.Convert(one(BytesInput(imageFx(t, "tiff-multi3-rgb-lzw.tif"))), DefaultOptions())
	m = must(t, m, err)
	var got [][3]int32
	for _, p := range m.Pages() {
		got = append(got, [3]int32{p.Number, p.Width, p.Height})
	}
	want := [][3]int32{{1, 1152, 864}, {2, 960, 720}, {3, 792, 600}}
	if len(got) != 3 || got[0] != want[0] || got[1] != want[1] || got[2] != want[2] {
		t.Errorf("pages %v, want %v", got, want)
	}
	// with no Ocr port an image page has no text: the body is the page milestones the paragraph stage writes between pages (P6.5)
	for _, c := range m.Root().Children() {
		if c.Kind().Name() != "break" {
			t.Errorf("an image page has a %s with no OCR port", c.Kind().Name())
		}
	}
}

func TestStageZeroOfAnImageReadsNoPixels(t *testing.T) {
	e := NewEngine(DefaultConfig())
	v, err := e.Intake([]Input{BytesInput(imageFx(t, "tiff-multi3-g4.tif")), BytesInput(imageFx(t, "jpeg-420.jpg")), BytesInput(synth(t, "h-plain"))})
	if err != nil {
		t.Fatal(err)
	}
	if v[0].Format != "tiff" || v[0].Pages != 3 || v[1].Format != "jpeg" || v[1].Pages != 1 || v[2].Format != "pdf" || v[2].Pages != 2 {
		t.Errorf("intake %+v", v)
	}
}

func TestAnImageRecordsItsPixelsAndReplaysWithoutACodec(t *testing.T) {
	e := NewEngine(DefaultConfig())
	in := imageFx(t, "tiff-multi3-gray-none.tif")
	m, tr, err := e.Record(one(BytesInput(in)), DefaultOptions())
	m = must(t, m, err)
	// the document pass asks each frame's HEADER (frame 0, then frames 1 and 2 together: rounds 0 and 1, no pixels), then each
	// frame is its own page unit (P7.U, D207): its decode (round 0, the bitmap kept) and its OCR (round 1: no Ocr port is
	// configured, so it is answered `unsupported`, P6.5, D211)
	if len(tr.Entries) != 9 {
		t.Fatalf("entries: %d", len(tr.Entries))
	}
	ids := []int32{1, 2, 3, 260, 272, 516, 528, 772, 784}
	for i, want := range [][2]int32{{0, 2}, {1, 2}, {1, 2}, {0, 2}, {1, 3}, {0, 2}, {1, 3}, {0, 2}, {1, 3}} {
		if tr.Entries[i].Round != want[0] || tr.Entries[i].Req[1] != want[1] || tr.Entries[i].Req[2] != ids[i] {
			t.Errorf("entry %d: round %d kind %d id %d", i, tr.Entries[i].Round, tr.Entries[i].Req[1], tr.Entries[i].Req[2])
		}
		if (tr.Entries[i].Req[1] == 2 && tr.Entries[i].Req[7] >= 0) != (tr.Entries[i].Bitmap != nil) {
			t.Errorf("entry %d: a decode keeps its pixels and an unsupported OCR has none", i)
		}
		if tr.Entries[i].Req[1] == 3 && tr.Entries[i].Ans[3] != 2 {
			t.Errorf("entry %d: OCR without a port is `unsupported`", i)
		}
	}
	// the transcript's files survive a round trip (the pixels as canonical PNG), and replaying them gives the same Model
	files := map[string][]byte{}
	for _, f := range tr.ToFiles() {
		files[f.Name] = f.Bytes
	}
	t2, err := planrun.TranscriptFromFiles(files)
	if err != nil {
		t.Fatal(err)
	}
	r, err := e.Replay(one(BytesInput(in)), DefaultOptions(), t2)
	if r = must(t, r, err); js(r) != js(m) {
		t.Error("the replay differs from the recording")
	}
	// a replay of another image misses: the request is not in the transcript
	if _, err := e.Replay(one(BytesInput(imageFx(t, "tiff-multi3-rgb-lzw.tif"))), DefaultOptions(), t2); err == nil {
		t.Error("a replay of another image did not miss")
	}
	// a plain conversion keeps no pixels, and says the same thing
	c, err := e.Convert(one(BytesInput(in)), DefaultOptions())
	if c = must(t, c, err); js(c) != js(m) {
		t.Error("convert differs from record")
	}
}

// ------------------------------------------------------------------------------------- OCR (P6.5, D211-D216)
//
// A FAKE `Ocr` port: it answers every request with the word `Hello` in one line, through the same kin builders a real engine's
// adapter uses, so the whole path (the request kin builds, the answer kin reads, the evidence, the pipeline's lines, the Model's
// provenance) runs without Tesseract. What the real engine does to a real page is `bb ocr` (a replayed transcript) and `bb ocr-live`.
type fakeOcr struct{}

func (fakeOcr) Fulfil(req port.PlanRequest, _ port.PlanBitmaps, _ bool) (port.PlanAnswer, error) {
	c := port.NewCells()
	at := oil.OilTessBegin(c, req.ID(), 3, 0, 0, 0, 0, 0, -1, 0, -1, -1, 0)
	oil.OilTessBlock(c, at, 10, 10, 100, 30, -1, 0, 0, 0, 0)
	oil.OilLine(c, at, 10, 10, 100, 30, 0, 1, -1, 0, 10, 35, 110, 35, -1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0)
	w := oil.OilWord(c, at, 10, 10, 100, 30, 0, 900, 0, 0, -1, 1)
	for _, ch := range "Hello" {
		oil.OilWordCp(c, at, w, int32(ch))
	}
	oil.OilEnd(c, at)
	return port.PlanAnswer{Rec: cellsVec(c)}, nil
}

func (fakeOcr) Producer() [][2]string { return [][2]string{{"engine", "fake"}} }

// Use a real PNG and the ordinary OCR port. The first pass merges two
// prices. A later request sees just one band of ink in crop-local pixels.
type pricePort struct {
	fakeOcr
	quantity bool
	crops    int
	refuse   bool
	weak     bool
}

func (p *pricePort) Fulfil(req port.PlanRequest, bm port.PlanBitmaps, keep bool) (port.PlanAnswer, error) {
	b := bm[req.Field(plan.OcBitmap())]
	width, height := port.BitmapW(b), port.BitmapH(b)
	type token struct {
		x, y, w, h int32
		text       string
	}
	var tokens []token
	confidence := int32(990)
	if p.quantity && width == 200 && height == 120 && req.Field(plan.OcPsm()) == 3 {
		tokens = []token{
			{20, 10, 6, 10, "1"}, {38, 10, 34, 10, "Coffee"}, {135, 10, 45, 10, "3.00"},
			{20, 25, 6, 10, "1"}, {38, 25, 34, 10, "Juice"}, {135, 25, 45, 10, "5.00"},
			{38, 40, 34, 10, "Tea"}, {135, 40, 45, 10, "4.00"},
			{20, 55, 6, 10, "1"}, {38, 55, 34, 10, "Cake"}, {135, 55, 45, 10, "6.00"},
			{38, 70, 34, 10, "Total"}, {135, 70, 45, 10, "18.00"},
			{38, 85, 34, 10, "Cash"}, {135, 85, 45, 10, "18.00"},
		}
	} else if p.quantity && width == 80 && height == 95 && req.Field(plan.OcPsm()) == 6 {
		p.crops++
		tokens = []token{{10, 5, 6, 10, "1"}, {10, 20, 6, 10, "1"}, {10, 35, 6, 10, "2"}, {28, 35, 34, 10, "Tea"}, {10, 50, 6, 10, "1"}}
	} else if width == 200 && height == 120 && req.Field(plan.OcPsm()) == 3 {
		tokens = []token{{10, 10, 40, 10, "Item"}, {135, 10, 45, 10, "12.00"}, {10, 30, 40, 10, "Total"}, {135, 28, 45, 30, "12.0000"}, {10, 45, 40, 10, "Cash"}}
	} else if width == 60 && height == 11 && req.Field(plan.OcPsm()) == 7 {
		p.crops++
		if p.refuse && p.crops == 2 {
			return port.PlanAnswer{}, errors.New("crop unavailable")
		}
		if p.weak && p.crops == 2 {
			confidence = 899
		}
		tokens = []token{{10, 1, 39, 9, "12.00"}}
	}
	c := port.NewCells()
	at := oil.OilTessBegin(c, req.ID(), req.Field(plan.OcPsm()), 0, 0, 0, 0, 0, -1, 0, -1, -1, 0)
	if len(tokens) > 0 {
		oil.OilTessBlock(c, at, 0, 0, width, height, -1, 0, 0, 0, 0)
		for i, v := range tokens {
			n := 1
			if p.quantity {
				if i > 0 && tokens[i-1].y == v.y {
					continue
				}
				for i+n < len(tokens) && tokens[i+n].y == v.y {
					n++
				}
				last := tokens[i+n-1]
				v.w = last.x + last.w - v.x
			}
			oil.OilLine(c, at, v.x, v.y, v.w, v.h, 0, int32(n), -1, 0, v.x, v.y+v.h, v.x+v.w, v.y+v.h, -1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0)
		}
		line := int32(-1)
		for i, v := range tokens {
			if !p.quantity || i == 0 || tokens[i-1].y != v.y {
				line++
			}
			w := oil.OilWord(c, at, v.x, v.y, v.w, v.h, line, confidence, 0, 0, -1, 1)
			for _, ch := range v.text {
				oil.OilWordCp(c, at, w, int32(ch))
			}
		}
	}
	oil.OilEnd(c, at)
	return port.PlanAnswer{Rec: cellsVec(c)}, nil
}

func withOcr() *Engine {
	c := DefaultConfig()
	c.Ocr = fakeOcr{}
	return NewEngine(c)
}

func kinds(tr *Transcript) []int32 {
	var k []int32
	for _, en := range tr.Entries {
		k = append(k, en.Req[1])
	}
	return k
}

func TestAnImageIsReadByTheOcrPortAndItsTranscriptReplaysWithoutIt(t *testing.T) {
	in := imageFx(t, "png-phys300.png")
	o := DefaultOptions()
	m, tr, err := withOcr().Record(one(BytesInput(in)), o)
	m = must(t, m, err)
	j := js(m)
	for _, want := range []string{`"text": "Hello"`, `"ocr": 2`, `"ocr-only"`} {
		if !strings.Contains(j, want) {
			t.Errorf("%s is not in %s", want, j)
		}
	}
	// the header, then the page unit's decode and ocr; the transcript says whose engine answered
	// (D564: the fake engine reads one word of a tiny raster, which the unit reads again enlarged, and the unsure line again alone)
	if k := kinds(tr); len(k) != 5 || k[0] != 2 || k[1] != 2 || k[2] != 3 || k[3] != 3 || k[4] != 3 {
		t.Errorf("kinds %v", k)
	}
	if len(tr.Producer) != 1 || tr.Producer[0] != [2]string{"engine", "fake"} {
		t.Errorf("producer %v", tr.Producer)
	}
	// a replay needs no port, and gives the same Model; the files of the transcript survive a round trip
	files := map[string][]byte{}
	for _, f := range tr.ToFiles() {
		files[f.Name] = f.Bytes
	}
	if !strings.Contains(string(files["transcript.edn"]), `:producer {:engine "fake"}`) {
		t.Errorf("the producer is not in the file: %s", files["transcript.edn"])
	}
	t2, err := planrun.TranscriptFromFiles(files)
	if err != nil || len(t2.Producer) != 1 {
		t.Fatalf("%v %v", err, t2)
	}
	r, err := NewEngine(DefaultConfig()).Replay(one(BytesInput(in)), o, t2)
	if js(must(t, r, err)) != j {
		t.Error("the replay differs from the recording")
	}
	// `never` asks for nothing: no OCR request, no text and no setting
	never := o
	never.Ocr = 0
	mn, tn, err := withOcr().Record(one(BytesInput(in)), never)
	jn := js(must(t, mn, err))
	if k := kinds(tn); len(k) != 2 || k[0] != 2 || k[1] != 2 || strings.Contains(jn, "Hello") || strings.Contains(jn, `"ocr"`) {
		t.Errorf("never: %v %s", k, jn)
	}
	// with no port the request is answered `unsupported` and the page has no text, as before OCR existed
	mp, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(in)), o)
	if js(must(t, mp, err)) != jn {
		t.Error("no port is not `never`")
	}
}

func TestAScannedPDFPageIsOcredAndABornDigitalOneKeepsItsTextLayer(t *testing.T) {
	scan := read(t, "test/corpus/synth/scan/h-keyword.pdf")
	o := DefaultOptions()
	m, tr, err := withOcr().Record(one(BytesInput(scan)), o)
	m = must(t, m, err)
	// Decode, discovery, then bounded missing-line crops: fake OCR reads only
	// Hello, leaving the real scan's other traced lines uncovered (D670).
	if k := kinds(tr); len(k) < 2 || len(k) > 18 || k[0] != 2 || k[1] != 3 || tr.Entries[0].Round != 0 || tr.Entries[1].Round != 1 {
		t.Fatalf("kinds %v", k)
	}
	for _, entry := range tr.Entries[2:] {
		if entry.Round != 2 || entry.Req[1] != 3 || entry.Req[4] != 7 || entry.Req[8] <= 0 || entry.Req[9] <= 0 {
			t.Fatalf("invalid missing-line crop: %v", entry.Req)
		}
	}
	if tr.Entries[0].Req[6] != 1 || tr.Entries[0].Bitmap == nil {
		t.Error("the DCT filter, with the pixels an engine will read")
	}
	j := js(m)
	if !strings.Contains(j, `"kind": "scanned"`) || !strings.Contains(j, "Hello") {
		t.Errorf("%s", j)
	}
	files := map[string][]byte{}
	for _, f := range tr.ToFiles() {
		files[f.Name] = f.Bytes
	}
	t2, err := planrun.TranscriptFromFiles(files)
	if err != nil {
		t.Fatal(err)
	}
	r, err := NewEngine(DefaultConfig()).Replay(one(BytesInput(scan)), o, t2)
	if js(must(t, r, err)) != j {
		t.Error("the replay differs from the recording")
	}
	// no port: the page is there and has no text, and the Model says nothing about OCR
	mn, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(scan)), o)
	none := js(must(t, mn, err))
	if strings.Contains(none, "Hello") || strings.Contains(none, `"ocr"`) || !strings.Contains(none, `"kind": "vector"`) {
		t.Errorf("%s", none)
	}
	// The default should skip healthy text even with an OCR port installed.
	born := synth(t, "h-plain")
	mb, tb, err := withOcr().Record(one(BytesInput(born)), o)
	mb = must(t, mb, err)
	if len(tb.Entries) != 0 {
		t.Error("healthy text should need no render or OCR at the default effort")
	}
	mp, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(born)), o)
	if js(must(t, mp, err)) != js(mb) {
		t.Error("the port changed a born-digital Model")
	}
}

func TestAnImageThroughASourceThatMissesIsTheInMemoryOne(t *testing.T) {
	for _, name := range []string{"png-rgba8.png", "jpeg-444.jpg", "tiff-multi3-g4.tif", "tiff-tiled16.tif"} {
		b := imageFx(t, name)
		a, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(b)), DefaultOptions())
		a = must(t, a, err)
		c, err := asyncEngine(64).Convert(one(BytesInput(b)), DefaultOptions())
		if c = must(t, c, err); js(a) != js(c) {
			t.Errorf("%s: the async run differs", name)
		}
	}
}

func TestAnImageThatCannotBeReadIsRefusedByName(t *testing.T) {
	e := NewEngine(DefaultConfig())
	for name, want := range map[string]string{"tiff-jpeg.tif": "unsupported-image", "jpeg-cmyk.jpg": "unsupported-image",
		"png-truncated.png": "undecodable", "tiff-truncated.tif": "undecodable"} {
		if _, err := e.Convert(one(BytesInput(imageFx(t, name))), DefaultOptions()); errName(err) != want {
			t.Errorf("%s: %v, want %s", name, err, want)
		}
	}
	// the pixels bound is a named limit, checked from the header before a pixel is decoded
	c := DefaultConfig()
	c.Limits = append(c.Limits, [2]int32{9, 1000})
	if _, err := NewEngine(c).Convert(one(BytesInput(imageFx(t, "png-rgb8.png"))), DefaultOptions()); errName(err) != "pixels" {
		t.Errorf("the pixels bound: %v", err)
	}
}

// ---------------------------------------------------------------------------- assets (P3.13, SPEC 10.11, D117)

func TestAssetsAreOptInAndAJPEGPassesThroughAndAFlateImageBecomesAPNG(t *testing.T) {
	e := NewEngine(DefaultConfig())
	figure, _ := KindNamed("figure")
	// off: no assets, nothing in the JSON, and no figure is made
	m0, err := e.Convert(one(BytesInput(read(t, "test/assets/dct-rgb.pdf"))), DefaultOptions())
	must(t, m0, err)
	if len(m0.Assets()) != 0 || len(m0.Find(figure)) != 1 || strings.Contains(js(m0), "\"assets\"") || strings.Contains(m0.ToHTML(DefaultHTMLOptions()), "<img") {
		t.Error("assets off is not off")
	}
	// a DCT image: its own bytes, a JPEG
	o := DefaultOptions()
	o.Assets = AssetsImages
	m, err := e.Convert(one(BytesInput(read(t, "test/assets/dct-rgb.pdf"))), o)
	must(t, m, err)
	a := m.Assets()
	if len(a) != 1 {
		t.Fatalf("%d assets", len(a))
	}
	a0 := a[0]
	if a0.ID() != 0 || a0.Name() != "a0.jpg" || a0.MediaType() != "image/jpeg" || a0.Origin() != "embedded" || a0.From() != "dct" {
		t.Errorf("asset %v %s %s %s %s", a0.ID(), a0.Name(), a0.MediaType(), a0.Origin(), a0.From())
	}
	if a0.Width() != 24 || a0.Height() != 16 || len(a0.Uses()) != 1 || len(a0.SHA256()) != 64 {
		t.Errorf("asset %dx%d uses %d sha %q", a0.Width(), a0.Height(), len(a0.Uses()), a0.SHA256())
	}
	if b := a0.Bytes(); len(b) < 2 || b[0] != 0xFF || b[1] != 0xD8 {
		t.Error("not a JPEG")
	}
	figs := m.Find(figure)
	if len(figs) != 1 {
		t.Fatalf("%d figures", len(figs))
	}
	if x, ok := figs[0].Asset(); !ok || x.ID() != 0 || a0.Uses()[0].Node != figs[0].ID() {
		t.Error("the figure is not asset 0")
	}
	if f := m.AssetFiles(); len(f) != 1 || f[0].Name != "a0.jpg" {
		t.Errorf("files %v", f)
	}
	// the HTML in the three modes
	h := func(mode HTMLAssets, prefix string) string {
		ho := DefaultHTMLOptions()
		ho.Assets, ho.AssetPrefix = mode, prefix
		return m.ToHTML(ho)
	}
	if !strings.Contains(h(HTMLAssetsInline, ""), "<img src=\"data:image/jpeg;base64,/9j/") ||
		!strings.Contains(h(HTMLAssetsExternal, "img/"), "<img src=\"img/a0.jpg\"") ||
		strings.Contains(h(HTMLAssetsOmit, ""), "<img") {
		t.Error("the three HTML modes")
	}
	// a Flate image is a canonical PNG, decoded
	p, err := e.Convert(one(BytesInput(read(t, "test/assets/flate-rgb8.pdf"))), o)
	must(t, p, err)
	pa := p.Assets()
	if len(pa) != 1 || pa[0].MediaType() != "image/png" || pa[0].Origin() != "decoded" || pa[0].From() != "flate" || !bytes.HasPrefix(pa[0].Bytes(), []byte{0x89, 0x50, 0x4E, 0x47}) {
		t.Error("a Flate image is not a decoded PNG")
	}
	// an image no browser can be relied on to show says why not
	c, err := e.Convert(one(BytesInput(read(t, "test/assets/jpx.pdf"))), o)
	must(t, c, err)
	if r, ok := c.Find(figure)[0].NoAsset(); len(c.Assets()) != 0 || !ok || r != "codec" {
		t.Errorf("jpx: %q", r)
	}
	// `figures` keeps an image that is whole and alone as it is (P8.5): the same asset as `images`, the header's level apart
	of := o
	of.Assets = AssetsFigures
	f, err := e.Convert(one(BytesInput(read(t, "test/assets/dct-rgb.pdf"))), of)
	must(t, f, err)
	if js(f) != strings.Replace(js(m), "\"assets\": \"images\"", "\"assets\": \"figures\"", 1) {
		t.Error("figures is not images")
	}
	// a document with no image: the table is there and empty
	n, err := e.Convert(one(BytesInput(synth(t, "h-plain"))), o)
	must(t, n, err)
	if len(n.Assets()) != 0 || !strings.Contains(js(n), "\"assets\": []") {
		t.Error("an empty table")
	}
}

func TestAssetsThroughA512ByteAsyncSourceAreTheInMemoryOnes(t *testing.T) {
	o := DefaultOptions()
	o.Assets = AssetsImages
	for _, name := range []string{"dct-rgb", "flate-rgb8", "place-twice", "smask", "indexed16"} {
		b := read(t, "test/assets/"+name+".pdf")
		mem, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(b)), o)
		must(t, mem, err)
		asy, err := asyncEngine(512).Convert(one(BytesInput(b)), o)
		must(t, asy, err)
		if js(asy) != js(mem) || asy.ToHTML(DefaultHTMLOptions()) != mem.ToHTML(DefaultHTMLOptions()) {
			t.Errorf("%s: the async run differs", name)
		}
		fa, fm := asy.AssetFiles(), mem.AssetFiles()
		if len(fa) != len(fm) {
			t.Fatalf("%s: %d files vs %d", name, len(fa), len(fm))
		}
		for i := range fa {
			if fa[i].Name != fm[i].Name || !bytes.Equal(fa[i].Bytes, fm[i].Bytes) {
				t.Errorf("%s: file %d differs", name, i)
			}
		}
	}
}

// ---------------------------------------------------------------------------- decode-img (P6.1a, D117, D291)

// seenCodecs is a JBIG2 and JPX decoder that records what it was handed and answers a fixed bitmap: the request names the image's
// bytes (the input's own) and the globals (kin's, in the unit's payload), and the fulfiller must be given both.
type seenCodecs struct{ seen [][2]int }

func (s *seenCodecs) Jpx(data []byte, max uint64) (*PdfPix, error) { return nil, ErrPdfUnsupported }
func (s *seenCodecs) Jbig2(data, globals []byte, max uint64) (*PdfPix, error) {
	s.seen = append(s.seen, [2]int{len(data), len(globals)})
	px := make([]byte, 64*32)
	for i := range px {
		px[i] = 255
		if i%3 == 0 {
			px[i] = 0
		}
	}
	return &PdfPix{W: 64, H: 32, Ch: 1, Px: px, Bilevel: true}, nil
}

func TestACodecImageIsDecodedByTheHostAndThePayloadReachesTheFulfiller(t *testing.T) {
	o := DefaultOptions()
	o.Assets = AssetsImages
	figure, _ := KindNamed("figure")
	// DCT that cannot pass through (a /Decode) and CCITT: the host's own codecs, no port configured
	for _, c := range []struct {
		name, from string
		w, h       int
	}{{"dct-decode", "dct", 24, 16}, {"dct-a85-decode", "dct", 24, 16}, {"ccitt-g4", "ccitt", 70, 24}, {"ccitt-g4-align", "ccitt", 70, 24}, {"ccitt-g3-1d", "ccitt", 70, 24}, {"ccitt-g3-1d-noeol", "ccitt", 70, 24}, {"ccitt-g3-1d-align", "ccitt", 70, 24}, {"ccitt-g3-1d-align-noeol", "ccitt", 70, 24}, {"ccitt-g3-2d", "ccitt", 70, 24}} {
		m, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(read(t, "test/assets/"+c.name+".pdf"))), o)
		must(t, m, err)
		a := m.Assets()
		if len(a) != 1 || a[0].MediaType() != "image/png" || a[0].Origin() != "decoded" || a[0].From() != c.from || int(a[0].Width()) != c.w || int(a[0].Height()) != c.h || !bytes.HasPrefix(a[0].Bytes(), []byte{0x89, 0x50, 0x4E, 0x47}) {
			t.Errorf("%s: not a decoded PNG of %s", c.name, c.from)
		}
	}
	// what this host does not read says `codec`: JPX, JBIG2 (CCITT Group 3, two-dimensional, byte-aligned or EOL-less, is kin's: P10.11)
	for _, name := range []string{"jpx", "jbig2-globals"} {
		m, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(read(t, "test/assets/"+name+".pdf"))), o)
		must(t, m, err)
		if r, ok := m.Find(figure)[0].NoAsset(); len(m.Assets()) != 0 || !ok || r != "codec" {
			t.Errorf("%s: %q", name, r)
		}
	}
	// JBIG2 with its globals, through an embedder's PdfCodecs: the fulfiller sees the image's bytes and the globals (the payload)
	seen := &seenCodecs{}
	cfg := DefaultConfig()
	cfg.PdfCodecs = seen
	e := NewEngine(cfg)
	m, err := e.Convert(one(BytesInput(read(t, "test/assets/jbig2-globals.pdf"))), o)
	must(t, m, err)
	a := m.Assets()
	if len(a) != 1 || a[0].From() != "jbig2" || a[0].Width() != 64 || a[0].Height() != 32 || a[0].Origin() != "decoded" {
		t.Fatalf("the JBIG2 asset: %d", len(a))
	}
	if len(seen.seen) != 1 || seen.seen[0][0] <= 20 || seen.seen[0][1] != 21 {
		t.Errorf("the fulfiller saw %v; wanted the image's bytes and 21 bytes of globals (a global symbol dictionary)", seen.seen)
	}
	// a transcript of that run replays without the codecs
	m2, tr, err := e.Record(one(BytesInput(read(t, "test/assets/jbig2-globals.pdf"))), o)
	must(t, m2, err)
	r, err := NewEngine(DefaultConfig()).Replay(one(BytesInput(read(t, "test/assets/jbig2-globals.pdf"))), o, tr)
	must(t, r, err)
	if js(r) != js(m) || !reflect.DeepEqual(r.AssetFiles(), m.AssetFiles()) {
		t.Error("the replay is not the run")
	}
}

func TestATranscriptOfDecodedImagesReplaysToTheSameFilesThroughAnAsyncSource(t *testing.T) {
	o := DefaultOptions()
	o.Assets = AssetsImages
	for _, name := range []string{"dct-decode", "ccitt-g4", "ccitt-g4-mask", "dct-smask"} {
		b := read(t, "test/assets/"+name+".pdf")
		live, tr, err := NewEngine(DefaultConfig()).Record(one(BytesInput(b)), o)
		must(t, live, err)
		cfg := DefaultConfig()
		cfg.SimulateAsync, cfg.ChunkSize = true, 512
		asy, err := NewEngine(cfg).Replay(one(BytesInput(b)), o, tr)
		must(t, asy, err)
		if js(asy) != js(live) || !reflect.DeepEqual(asy.AssetFiles(), live.AssetFiles()) {
			t.Errorf("%s: the replay through an async source is not the run", name)
		}
	}
}

// The document unit (stage 3) is kin too, and a panic in it is the Engine's named error, as in a page unit (P10.5, D386): a bug is `internal`,
// a kin limit breach is a `limit` error with its name, and neither is the embedder's panic.
func TestAPanicInTheDocumentUnitIsTheEnginesNamedError(t *testing.T) {
	r := finishGuarded(func() outcome { panic("attempt to add with overflow") })
	if r.err == nil || r.err.Kind != ErrInternal || !strings.Contains(r.err.Message, "overflow") {
		t.Errorf("a panic in the document unit is %+v, wanted an internal error", r.err)
	}
	// a breach is a typed payload (kind, limit, actual): the bound in force is the override's, the name is kin's table's
	port.WithLimits([][2]int32{{3, 10}}, func() {
		r = finishGuarded(func() outcome {
			port.LimitBreach(3, 11)
			return outcome{}
		})
	})
	if r.err == nil || r.err.Kind != ErrLimit || r.err.Status != "objects" || r.err.Limit != 10 || r.err.Actual != 11 {
		t.Errorf("a limit breach in the document unit is %+v, wanted the named objects limit", r.err)
	}
	// the words of a message are nothing: a panic that only says so is internal
	r = finishGuarded(func() outcome {
		panic("the objects limit is 10 and this input reached 11. Raise it with EMON_LIMIT_OBJECTS")
	})
	if r.err == nil || r.err.Kind != ErrInternal {
		t.Errorf("a message that reads like a breach is %+v, wanted an internal error", r.err)
	}
	if ok := finishGuarded(func() outcome { return outcome{} }); ok.err != nil {
		t.Errorf("a document unit that does not panic gave %+v", ok.err)
	}
}

// The Go render port cannot import kin's `plan` (it is imported by it), so it holds the offsets of a render request that kin names (`rd-*`):
// kin's are the truth, and this holds the port's to them (P10.8).
func TestTheRenderPortReadsRequestsByKinsOffsets(t *testing.T) {
	for _, c := range []struct {
		name      string
		host, kin int32
	}{
		{"input", port.PlanRdInput, plan.RdInput()}, {"page", port.PlanRdPage, plan.RdPage()}, {"dpi", port.PlanRdDpi, plan.RdDpi()},
		{"layer", port.PlanRdLayer, plan.RdLayer()}, {"x", port.PlanRdX, plan.RdX()}, {"y", port.PlanRdY, plan.RdY()},
		{"w", port.PlanRdW, plan.RdW()}, {"h", port.PlanRdH, plan.RdH()},
	} {
		if c.host != c.kin {
			t.Errorf("the render request's %s is at %d in the port and %d in kin", c.name, c.host, c.kin)
		}
	}
}

// D995: `detail=lines` gives a paragraph its lines and the Model 1.5; the default writes none, and the rest of the Model is the same.
func TestDetailLinesGivesEachParagraphItsLines(t *testing.T) {
	p, err := ParseOptions("detail=lines")
	if err != nil || p.Options.Detail != DetailLines {
		t.Fatalf("detail=lines parses to %+v, %v", p, err)
	}
	if DefaultOptions().Detail != DetailBlocks {
		t.Error("blocks is the default")
	}
	e := NewEngine(DefaultConfig())
	blocks, err := e.Convert(one(BytesInput(synth(t, "h-plain"))), DefaultOptions())
	must(t, blocks, err)
	lined, err := e.Convert(one(BytesInput(synth(t, "h-plain"))), p.Options)
	must(t, lined, err)
	b, l := blocks.ToJSON(JSONOptions{}), lined.ToJSON(JSONOptions{})
	if strings.Contains(b, "\"lines\":[[") || !strings.Contains(l, "\"lines\":[[0,93,1,72,130.17,536.73,142.66],[94,128,1,72,145.92,236.91,158.41]]") {
		t.Error("the paragraph's lines")
	}
	if !strings.HasPrefix(l, "{\"emon\":\"1.5\",\"settings\":{\"locale\":null,\"detail\":\"lines\"}") {
		t.Errorf("the header %.80s", l)
	}
}

func TestNodeMetadata(t *testing.T) {
	m, err := NewEngine(DefaultConfig()).Convert(one(BytesInput(synth(t, "h-plain"))), DefaultOptions())
	must(t, m, err)
	id := m.Root().Children()[0].ID()
	node, ok := m.Node(id)
	if !ok || node.ID() != id {
		t.Fatal("missing node")
	}
	before := m.ToJSON(JSONOptions{})
	for _, bad := range []int32{-1, int32(m.NodeCount())} {
		if _, ok := m.Node(bad); ok || m.AddMetadata(bad, map[string]any{"k": "v"}) {
			t.Fatal("accepted invalid ID")
		}
	}
	for _, bad := range []map[string]any{nil, {}, {"ok": 1, "bad": true}, {"k": "\xff"}, {"\xff": 0}} {
		if m.AddMetadata(id, bad) {
			t.Fatal("accepted invalid record")
		}
	}
	if before != m.ToJSON(JSONOptions{}) {
		t.Fatal("failed append changed document")
	}
	if !m.AddMetadata(id, map[string]any{"温度": "−3°C", "id": -1}) || !m.AddMetadata(id, map[string]any{"id": int32(7)}) {
		t.Fatal("append failed")
	}
	if _, ok := node.Attr("metadata"); ok {
		t.Fatal("raw metadata exposed as text")
	}
	want := []map[string]any{{"id": int32(-1), "温度": "−3°C"}, {"id": int32(7)}}
	got := node.Metadata()
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("got %#v", got)
	}
	got[0]["id"] = 0
	if !reflect.DeepEqual(node.Metadata(), want) {
		t.Fatal("records share storage")
	}
	if !strings.Contains(m.ToJSON(JSONOptions{}), `"metadata":[{"id":-1,"温度":"−3°C"},{"id":7}]`) {
		t.Fatal("metadata missing or out of order")
	}
}

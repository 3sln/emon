// THE GO DRIVER (DEVLOG P2.1): a test-only CLI over the Engine API, the twin of `test/driver/rust/main.rs`
// with the same flags, the same stdout and the same exit codes, so that `bb identity` can hold them
// byte for byte. Its STDOUT is the only thing gates read; stats and errors go to stderr. It is not the
// library: it reads the file itself and hands the Engine bytes, an `io.ReaderAt`, a seekable `*os.File`
// or a spooled `io.Reader` (D058).
//
//	emon-go [--out=json|html|evidence|intake] [--pretty] [--html=OPTS] [--locale=TAG]
//	        [--ocr=always|auto|never] [--tables=legacy|scored] [--furniture=policy|keep|drop] [--tesseract[=TESSDATA]] [--pdfium[=LIBDIR]] [--assets=none|images|figures] [--password=TEXT]
//	        [--asset-dpi=N] [--asset-pixels=N] [--asset-bytes=N] [--assets-bytes=N] [--asset-signatures=on|off] [--asset-dir=D]
//	        [--source=bytes|readerat|seek|spool] [--chunk=N --async] [--stats]
//	        [--record=DIR | --replay=DIR] [--concurrent=N] [--parallel=N] FILE
//
//	--source=        which adapter reads FILE: `bytes` (in memory), `readerat` (*os.File + size: Go's native
//	                 form, SPEC 13.1), `seek` (io.ReadSeeker), `spool` (io.Reader, spooled)
//	--out=candidates Model.MarkCandidates (D1000), one line each: NODE<TAB>START<TAB>LENGTH<TAB>TEXT (see the Rust driver)
//	--out=bundle     one conversion, every output, for `bb identity` (see the Rust driver: the sections are the same)
//	--out=pixels     one recording as one line per decode entry (see the Rust driver; `bb image` compares them)
//	--dump=DIR       with --out=pixels, also write each frame's pixels to DIR/frame-N.raw
//	--ocr-scope=S    SPEC 13 (P7.S, D200): under `--ocr=always` a born-digital page is read whole with its text (`full`, the default) or as the render
//	                 without its text plus witness lines of its text layer (`witness`). (`--ocr-born-digital`, the hidden setting of P7.3, is gone: the policy is on.)
//	--tesseract[=D]  give the Engine the Tesseract `Ocr` port (D211), reading models from D (default: $TESSDATA_PREFIX and the usual
//	                 places). LIVE: only a build with the `tesseract` tag has it (`EMON_GO_LIVE=1 kin/scripts/emon-go-build`, cgo); no gate
//	                 uses it. Without the flag an `ocr` request is answered `unsupported` and a page that needed OCR has no text.
//	--pdfium[=D]     give the Engine the pdfium `Renderer` (D127, D539), loaded at run time from the pinned build `bb pdfium-fetch` installs (or the
//	                 directory D / $EMON_PDFIUM_LIB). LIVE: only a build with the `pdfium` tag has it (`EMON_GO_LIVE=1 kin/scripts/emon-go-build`, cgo for
//	                 dlopen only: no pdfium is linked); no gate uses it. Without the flag a `render` or `crop` is answered `unsupported` (D199).
//	--fake-ports     TEST ONLY (P10.2): a deterministic Renderer and Ocr stand in for pdfium and Tesseract, so the fulfilment path runs on every document with no
//	                 engine installed (`bb repeat` holds serial and parallel runs of it to the same bytes)
//	--record=DIR     also write the plan/fulfil transcript to DIR (transcript.edn and PNGs)
//	--replay=DIR     convert from the transcript in DIR (no port is called)
//	--concurrent=N   run N conversions at once on one Engine; all N must give the same answer (`bb repeat`). (It was `--parallel=N` until P10.2: that
//	                 is now kin's option, `parallel=N`, N workers inside ONE conversion; `bb repeat` runs both.)
//	--parallel=N     kin's option (SPEC 13, P10.2): spread one conversion's fulfilment over N workers; the output is the serial run's at any N
//
// Exit: 0 ok; 2 usage; 4 a named emon error (`error: NAME` on stderr, nothing on stdout); 1 anything else.
package main

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"sync"

	"emon"
	"emon/oil"
	"emon/planrun"
	"emon/port"
)

// `--fake-ports` (P10.2): a deterministic Renderer and Ocr, so that the fulfilment path (a page unit's renders, decodes and OCR, the pages ahead looked at, a
// round fulfilled by several workers) runs on every document of a gate with no engine installed. The Renderer answers a 20 x 30 RGB page whose pixels are a
// function of the page, the layer, the resolution and the position; the Ocr answers every request with the word `Hello` in one line, through the kin
// builders a real engine's adapter uses. Both are pure functions of the request, as the real engines are (the property `bb repeat` holds them to).
type fakeRenderer struct{}

func (fakeRenderer) Layers() uint32  { return 1 }
func (fakeRenderer) ExactCrop() bool { return false }
func (fakeRenderer) Render(_ port.RenderSource, _ []byte, req port.RenderRequest) (*port.Bitmap, error) {
	var px []byte
	for y := int32(0); y < 30; y++ {
		for x := int32(0); x < 20; x++ {
			v := byte(x*7 + y*3 + req.Layer*50 + req.Page*11 + req.Dpi)
			px = append(px, v, v^0x55, 255-v)
		}
	}
	return port.BitmapFromBytes(20, 30, 3, px), nil
}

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
	return port.PlanAnswer{Rec: append([]int32(nil), c.V...)}, nil
}

func (fakeOcr) Producer() [][2]string { return [][2]string{{"engine", "fake"}} }

func usage(msg string) {
	fmt.Fprintf(os.Stderr, "emon-go: %s\n", msg)
	fmt.Fprintln(os.Stderr, "usage: emon-go [--out=json|html|evidence|intake] [--pretty] [--html=OPTS] [--locale=TAG] [--ocr=always|auto|never] [--tables=legacy|scored] [--furniture=policy|keep|drop] [--ocr-scope=full|witness] [--tesseract[=TESSDATA]] [--pdfium[=LIBDIR]] [--assets=none|images|figures] [--asset-dpi=N] [--asset-pixels=N] [--asset-bytes=N] [--assets-bytes=N] [--asset-signatures=on|off] [--asset-dir=D] [--html-assets=inline|external|omit] [--asset-prefix=P] [--password=TEXT] [--source=bytes|readerat|seek|spool] [--chunk=N --async] [--stats] [--record=DIR | --replay=DIR] [--concurrent=N] [--parallel=N] FILE")
	os.Exit(2)
}

func htmlOptions(list string) emon.HTMLOptions {
	o := emon.DefaultHTMLOptions()
	for _, item := range strings.Split(list, ",") {
		switch {
		case item == "":
		case item == "ids":
			o.IDs = true
		case item == "geometry":
			o.Geometry = true
		case item == "ledger":
			o.Ledger = true
		case item == "pretty":
			o.Pretty = true
		case item == "drop-furniture":
			o.FurnitureDrop = true
		case item == "no-milestones":
			o.Milestones = false
		case item == "initials-plain":
			o.InitialsPlain = true
		case item == "align-style":
			o.AlignStyle = true
		case item == "assets=inline":
			o.Assets = emon.HTMLAssetsInline
		case item == "assets=external":
			o.Assets = emon.HTMLAssetsExternal
		case item == "assets=omit":
			o.Assets = emon.HTMLAssetsOmit
		case strings.HasPrefix(item, "prefix="):
			o.AssetPrefix = strings.TrimPrefix(item, "prefix=")
		case strings.HasPrefix(item, "confidence="):
			n, err := strconv.ParseUint(strings.TrimPrefix(item, "confidence="), 10, 32)
			if err != nil {
				usage("confidence=N wants a number")
			}
			v := uint32(n)
			o.ConfidenceBelow = &v
		default:
			usage("unknown html option " + item)
		}
	}
	return o
}

// intFlag is the number of a `--name=N` flag.
// kinFlag is the `NAME=VALUE` line of `--NAME=VALUE` when NAME is a key of kin's options grammar (`emon.config`), else "".
func kinFlag(a string) string {
	flag, ok := strings.CutPrefix(a, "--")
	if !ok {
		return ""
	}
	name, _, ok := strings.Cut(flag, "=")
	if !ok || !emon.IsOptionKey(name) {
		return ""
	}
	return flag
}

func readDir(dir string) (map[string][]byte, error) {
	ents, err := os.ReadDir(dir)
	if err != nil {
		return nil, err
	}
	files := map[string][]byte{}
	for _, e := range ents {
		b, err := os.ReadFile(filepath.Join(dir, e.Name()))
		if err != nil {
			return nil, err
		}
		files[e.Name()] = b
	}
	return files, nil
}

// result is one conversion's whole answer: the text, or the error.
type result struct {
	text  string
	err   error
	stats emon.RunStats
	trans *emon.Transcript
}

func main() {
	out := "json"
	pretty := false
	html := emon.DefaultHTMLOptions()
	htmlAssets, assetPrefix := -1, ""
	prefixSet := false
	var kinText strings.Builder
	simulateAsync, noRetarget := false, false
	var password *string
	source := "bytes"
	stats := false
	var file, record, replay, dump, assetDir string
	tess, tessdata := false, ""
	pdfiumOn, pdfiumLib := false, ""
	fakePorts := false
	concurrent := 1
	for _, a := range os.Args[1:] {
		switch {
		case strings.HasPrefix(a, "--out="):
			out = strings.TrimPrefix(a, "--out=")
		case a == "--pretty":
			pretty = true
		case strings.HasPrefix(a, "--html="):
			html = htmlOptions(strings.TrimPrefix(a, "--html="))
		case strings.HasPrefix(a, "--html-assets="):
			switch strings.TrimPrefix(a, "--html-assets=") {
			case "inline":
				htmlAssets = int(emon.HTMLAssetsInline)
			case "external":
				htmlAssets = int(emon.HTMLAssetsExternal)
			case "omit":
				htmlAssets = int(emon.HTMLAssetsOmit)
			default:
				usage("--html-assets is inline, external or omit")
			}
		case strings.HasPrefix(a, "--asset-prefix="):
			assetPrefix, prefixSet = strings.TrimPrefix(a, "--asset-prefix="), true
		case strings.HasPrefix(a, "--asset-dir="):
			assetDir = strings.TrimPrefix(a, "--asset-dir=")
		case strings.HasPrefix(a, "--password="):
			p := strings.TrimPrefix(a, "--password=")
			password = &p
		case strings.HasPrefix(a, "--source="):
			source = strings.TrimPrefix(a, "--source=")
		case a == "--async":
			simulateAsync = true
		case a == "--no-retarget":
			noRetarget = true
		case a == "--fake-ports":
			fakePorts = true
		case a == "--tesseract":
			tess = true
		case strings.HasPrefix(a, "--tesseract="):
			tess, tessdata = true, strings.TrimPrefix(a, "--tesseract=")
		case a == "--pdfium":
			pdfiumOn = true
		case strings.HasPrefix(a, "--pdfium="):
			pdfiumOn, pdfiumLib = true, strings.TrimPrefix(a, "--pdfium=")
		case a == "--stats":
			stats = true
		case strings.HasPrefix(a, "--dump="):
			dump = strings.TrimPrefix(a, "--dump=")
		case strings.HasPrefix(a, "--record="):
			record = strings.TrimPrefix(a, "--record=")
		case strings.HasPrefix(a, "--replay="):
			replay = strings.TrimPrefix(a, "--replay=")
		case strings.HasPrefix(a, "--concurrent="):
			n, err := strconv.Atoi(strings.TrimPrefix(a, "--concurrent="))
			if err != nil || n < 1 {
				usage("--concurrent=N wants a positive number")
			}
			concurrent = n
		case kinFlag(a) != "":
			// a key of kin's options grammar (`emon.config`): --ocr=never, --asset-dpi=300, --limit.pages=5, --chunk=512, ...
			kinText.WriteString(kinFlag(a) + "\n")
		case strings.HasPrefix(a, "--"):
			usage("unknown flag " + a)
		case file == "":
			file = a
		default:
			usage("one FILE")
		}
	}
	if file == "" {
		usage("no FILE")
	}
	if record != "" && replay != "" {
		usage("--record and --replay are two ways")
	}
	// THE OPTIONS AND THE ENGINE'S BOUNDS ARE KIN'S GRAMMAR: the flags it knows were collected as `key=value` lines and are parsed once.
	parsed, err := emon.ParseOptions(kinText.String())
	if err != nil {
		usage(err.Error())
	}
	opts, cfg := parsed.Options, parsed.Config
	cfg.SimulateAsync = simulateAsync
	emon.SetNoRetarget(&opts, noRetarget) // a test hook: built with the tag `emontest` (kin/scripts/emon-go-build)
	opts.KeepEvidence = out == "evidence" || out == "bundle"
	if htmlAssets >= 0 {
		html.Assets = emon.HTMLAssets(htmlAssets)
	}
	if prefixSet {
		html.AssetPrefix = assetPrefix
	}

	fail := func(msg string, err error) {
		fmt.Fprintf(os.Stderr, "emon-go: %s: %v\n", msg, err)
		os.Exit(1)
	}

	// THE DRIVER READS THE FILE (the library never does): four ways of handing the Engine the same bytes.
	var input emon.Input
	switch source {
	case "bytes":
		b, err := os.ReadFile(file)
		if err != nil {
			fail(file, err)
		}
		input = emon.BytesInput(b)
	case "readerat":
		f, err := os.Open(file)
		if err != nil {
			fail(file, err)
		}
		defer f.Close()
		st, err := f.Stat()
		if err != nil {
			fail(file, err)
		}
		input = emon.ReaderAtInput(f, st.Size())
	case "seek":
		f, err := os.Open(file)
		if err != nil {
			fail(file, err)
		}
		defer f.Close()
		if input, err = emon.SeekableInput(f); err != nil {
			fail(file, err)
		}
	case "spool":
		f, err := os.Open(file)
		if err != nil {
			fail(file, err)
		}
		defer f.Close()
		// a plain io.Reader: no seek is used
		if input, err = emon.SpooledInput(forward{f}, 1<<30); err != nil {
			fail(file, err)
		}
	default:
		usage("--source is bytes, readerat, seek or spool")
	}
	if password != nil {
		input = input.WithPassword([]byte(*password))
	}
	inputs := []emon.Input{input}
	ppAlone := opts.OcrEngine == 8
	// every engine is a registered adapter (D925): Tesseract's library (not loaded when the selection does not use it, D920) and the PP-OCR one
	var registry *emon.Engines
	if (tess || opts.PpOcr || ppAlone) && replay == "" {
		registry = emon.NewEngines()
		registry.SetLoader(liveLoader())
		registry.SetTessdata(tessdata)
		if err := registry.Defaults(opts); err != nil {
			usage(err.Error())
		}
		if opts.PpOcr || ppAlone {
			lib, models := os.Getenv("EMON_PPOCR_LIB"), os.Getenv("EMON_PPOCR_MODELS")
			if lib == "" {
				lib = ".cache/ppocr/libemon_ppocr_adapter." + map[bool]string{true: "dylib", false: "so"}[runtime.GOOS == "darwin"]
			}
			if models == "" {
				models = ".cache/ppocr"
			}
			if err := registry.Load(lib, "", models); err != nil {
				usage(err.Error())
			}
		}
		cfg.Ocr = registry
	}
	closePp := func() {
		if registry != nil {
			registry.Close()
			registry = nil
		}
	}
	defer closePp()
	if pdfiumOn {
		r, err := livePdfium(pdfiumLib)
		if err != nil {
			usage(err.Error())
		}
		cfg.Renderer = r
	}
	if fakePorts {
		if tess || pdfiumOn {
			usage("--fake-ports is the stand-in for --tesseract and --pdfium: not with them")
		}
		cfg.Ocr, cfg.Renderer = fakeOcr{}, fakeRenderer{}
	}
	engine := emon.NewEngine(cfg)

	errExit := func(err error) {
		closePp()
		var e *emon.Error
		if errors.As(err, &e) {
			fmt.Fprintf(os.Stderr, "error: %s\n%s\n", e.Name(), e.Error())
			if e.Kind == emon.ErrInternal {
				os.Exit(1)
			}
			os.Exit(4)
		}
		fmt.Fprintf(os.Stderr, "error: internal\n%v\n", err)
		os.Exit(1)
	}

	if out == "intake" {
		v, err := engine.Intake(inputs)
		if err != nil {
			errExit(err)
		}
		for _, i := range v {
			fmt.Printf("%s %d.%d pages=%d encrypted=%v bytes=%d\n", i.Format, i.VersionMajor, i.VersionMinor, i.Pages, i.Encrypted, i.Bytes)
		}
		return
	}
	switch out {
	case "json", "html", "evidence", "candidates", "bundle", "pixels":
	default:
		usage("--out is json, html, evidence, candidates, bundle, pixels or intake")
	}

	var tin *emon.Transcript
	if replay != "" {
		files, err := readDir(replay)
		if err != nil {
			fail(replay, err)
		}
		if tin, err = planrun.TranscriptFromFiles(files); err != nil {
			errExit(&emon.Error{Kind: emon.ErrPlan, Plan: err.(*port.PlanError)})
		}
	}

	one := func() result {
		var m *emon.Model
		var r result
		var err error
		if out == "pixels" {
			var t *emon.Transcript
			if _, t, err = engine.Record(inputs, opts); err != nil {
				r.err = err
				return r
			}
			r.text = pixelLines(t, dump)
			return r
		}
		switch {
		case tin != nil:
			m, err = engine.Replay(inputs, opts, tin)
		case record != "":
			m, r.trans, err = engine.Record(inputs, opts)
		default:
			m, r.stats, err = engine.ConvertStats(inputs, opts)
		}
		if err != nil {
			r.err = err
			return r
		}
		if assetDir != "" && concurrent == 1 {
			if err := os.MkdirAll(assetDir, 0o755); err != nil {
				fail(assetDir, err)
			}
			for _, f := range m.AssetFiles() {
				if err := os.WriteFile(filepath.Join(assetDir, f.Name), f.Bytes, 0o644); err != nil {
					fail(assetDir, err)
				}
			}
		}
		r.text = render(engine, inputs, m, out, pretty, html)
		return r
	}

	results := make([]result, concurrent)
	if concurrent == 1 {
		results[0] = one()
	} else {
		var wg sync.WaitGroup
		for i := range results {
			wg.Add(1)
			go func(i int) {
				defer wg.Done()
				results[i] = one()
			}(i)
		}
		wg.Wait()
	}
	for i, r := range results[1:] {
		a, b := results[0], r
		if a.text != b.text || (a.err == nil) != (b.err == nil) || (a.err != nil && a.err.Error() != b.err.Error()) {
			fmt.Fprintf(os.Stderr, "error: nondeterministic\nconversion %d of %d differs from conversion 0\n", i+1, concurrent)
			os.Exit(1)
		}
	}
	r := results[0]
	if r.err != nil {
		errExit(r.err)
	}
	if record != "" {
		if err := os.MkdirAll(record, 0o755); err != nil {
			fail(record, err)
		}
		for _, f := range r.trans.ToFiles() {
			if err := os.WriteFile(filepath.Join(record, f.Name), f.Bytes, 0o644); err != nil {
				fail(record, err)
			}
		}
	}
	if stats {
		s := r.stats
		fmt.Fprintf(os.Stderr, "stats: attempts=%d fetch-rounds=%d bytes-requests=%d source-reads=%d bytes-fetched=%d of %d requests=%d\n",
			s.Attempts, s.FetchRounds, s.BytesRequests, s.SourceReads, s.BytesFetched, s.InputBytes, s.Requests)
		// P7.S (D210): wall time by stage, microseconds (the Rust driver's `time-stats`, same words)
		fmt.Fprintf(os.Stderr, "time-stats: render-us=%d crop-us=%d decode-us=%d ocr-first-us=%d ocr-later-us=%d pass-us=%d pages-us=%d finish-us=%d\n",
			s.FulfilUs[1], s.FulfilUs[5], s.FulfilUs[2], s.FulfilUs[3], s.FulfilUs[7], s.PassUs, s.PagesUs, s.FinishUs)
	}
	fmt.Print(r.text)
}

// pixelLines is the `--out=pixels` text of a recording: its decode entries, in order.
func pixelLines(t *emon.Transcript, dump string) string {
	var sb strings.Builder
	for _, e := range t.Entries {
		if len(e.Req) < 8 || e.Req[1] != 2 || e.Req[7] < 0 {
			continue
		}
		if e.Ans[3] != 0 {
			fmt.Fprintf(&sb, "frame %d status %d\n", e.Req[7], e.Ans[3])
			continue
		}
		h := uint64(0xcbf29ce484222325)
		if e.Bitmap != nil {
			for _, x := range e.Bitmap.D {
				h ^= uint64(x)
				h *= 0x100000001b3
			}
			if dump != "" {
				if err := os.MkdirAll(dump, 0o755); err != nil {
					panic(err)
				}
				if err := os.WriteFile(filepath.Join(dump, fmt.Sprintf("frame-%d.raw", e.Req[7])), e.Bitmap.D, 0o644); err != nil {
					panic(err)
				}
			}
		}
		fmt.Fprintf(&sb, "frame %d w %d h %d ch %d dpi100 %d bilevel %d frames %d fnv %016x\n", e.Req[7], e.Ans[4], e.Ans[5], e.Ans[6], e.Ans[7], e.Ans[8], e.Ans[9], h)
	}
	return sb.String()
}

// render is the text of `--out=NAME` (or the whole bundle) for a converted Model.
func render(engine *emon.Engine, inputs []emon.Input, m *emon.Model, out string, pretty bool, html emon.HTMLOptions) string {
	switch out {
	case "json":
		return m.Serialize(emon.Output{JSON: &emon.JSONOptions{Pretty: pretty}})
	case "html":
		return m.Serialize(emon.Output{HTML: &html})
	case "evidence":
		ev, _ := m.Evidence()
		return ev
	case "candidates":
		var sb strings.Builder
		for _, c := range m.MarkCandidates() {
			fmt.Fprintf(&sb, "%d\t%d\t%d\t%s\n", c.NodeID, c.Start, c.Length, c.Text)
		}
		return sb.String()
	}
	conf := uint32(950)
	full := emon.HTMLOptions{IDs: true, Geometry: true, ConfidenceBelow: &conf, Ledger: true, Pretty: true, Milestones: true}
	var intake string
	if v, err := engine.Intake(inputs); err != nil {
		var e *emon.Error
		name := "internal"
		if errors.As(err, &e) {
			name = e.Name()
		}
		intake = "error: " + name
	} else {
		var lines []string
		for _, i := range v {
			lines = append(lines, fmt.Sprintf("%s %d.%d pages=%d encrypted=%v bytes=%d", i.Format, i.VersionMajor, i.VersionMinor, i.Pages, i.Encrypted, i.Bytes))
		}
		intake = strings.Join(lines, "\n")
	}
	ev, _ := m.Evidence()
	def := emon.DefaultHTMLOptions()
	s := "== json\n" + m.ToJSON(emon.JSONOptions{}) + "\n== json-pretty\n" + m.ToJSON(emon.JSONOptions{Pretty: true}) +
		"\n== html\n" + m.ToHTML(def) + "\n== html-full\n" + m.ToHTML(full) + "\n== evidence\n" + ev + "\n== intake\n" + intake + "\n"
	// SPEC 10.11 / 14.1: with assets on, the HTML in the other two modes and every asset file, byte for byte (hex)
	if _, on := m.Root().Attr("assets"); on {
		external := emon.DefaultHTMLOptions()
		external.Assets, external.AssetPrefix = emon.HTMLAssetsExternal, "assets/"
		omit := emon.DefaultHTMLOptions()
		omit.Assets = emon.HTMLAssetsOmit
		s += "== html-external\n" + m.ToHTML(external) + "\n== html-omit\n" + m.ToHTML(omit) + "\n== assets\n"
		for _, f := range m.AssetFiles() {
			s += fmt.Sprintf("%s %s %d\n%x\n", f.Name, f.MediaType, len(f.Bytes), f.Bytes)
		}
	}
	return s
}

// forward hides everything of an *os.File but Read.
type forward struct{ f *os.File }

func (r forward) Read(b []byte) (int, error) { return r.f.Read(b) }

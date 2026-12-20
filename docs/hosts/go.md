# emon for Go

The module `github.com/3sln/emon/go` (package `emon`). Go 1.21 or newer. The root package is pure Go: it converts
born-digital PDFs with no cgo and no native library. Install with `go get github.com/3sln/emon/go`.

## First conversion

<!-- snippet: docs/snippets/go/quickstart.go -->
```go
import (
	"os"

	emon "github.com/3sln/emon/go"
)

data, err := os.ReadFile("report.pdf")
if err != nil {
	panic(err)
}
engine := emon.NewEngine(emon.DefaultConfig())
model, err := engine.Convert([]emon.Input{emon.BytesInput(data)}, emon.DefaultOptions())
if err != nil {
	panic(err) // *emon.Error: err.(*emon.Error).Name() is the stable name
}
err = os.WriteFile("report.html", []byte(model.ToHTML(emon.DefaultHTMLOptions())), 0o644)
```

`emon.NewEngine(emon.DefaultConfig())` is made once and reused; `Convert` takes inputs and `Options` and gives a
`*Model`; `ToHTML` and `ToJSON` write it. This program is compiled and run against the built module by
`bb package --check`.

## The shape of the API

| You | Go |
|---|---|
| say what to do | `Options` (`DefaultOptions()`) and `Config` (`DefaultConfig()`: ports, limits, chunk size); or one `key=value` text through `emon.ParseOptions(text) (*Parsed, error)`, where `Parsed` has `.Options` and `.Config` ([docs/options.md](../options.md)) |
| give a document | `Input`: `BytesInput([]byte)`, `SeekableInput(io.ReadSeeker)` (read lazily), `ReaderAtInput(io.ReaderAt, size)`, `SpooledInput(io.Reader, max)` (read into memory up to `max`), `NewInput(ByteSource)`, then `.WithPassword([]byte)`. Several inputs make one document |
| convert | `Engine.Convert(inputs, opts) (*Model, error)`; `ConvertStats` also gives the `RunStats`; `Intake` is stage 0 alone (format, version, page count, encryption); `Record` and `Replay` keep and re-run a transcript of the port answers |
| read the result | `Model.Root()`, `Find(Kind)` (`KindNamed("heading")`), `Pages()`, `Furniture()`, `Dropped()`, `Assets()`; a `Node` has `Kind()`, `Text()`, `Children()`, `Inlines()`, `Regions()`, `Sources()`, `Conf()`, `Flags()`, `Attr(name)`, `Parent()` |
| write the result | `Model.ToHTML(HTMLOptions)`, `ToJSON(JSONOptions)`, `Serialize(Output)`; `Model.Evidence()` with `KeepEvidence` |
| route on a failure | `errors.As(err, &e)` with `var e *emon.Error`; `e.Name()` |

Coordinates in `Region` and `Page` are integers in centipoints (1/100 point), top-left origin; the JSON and the HTML
write points. A `ByteSource` is an `io.ReaderAt` with a `Size()`; the library never opens a path or touches the network.

Use `model.Node(id)` to look up a node. Append an application record with
`model.AddMetadata(id, map[string]any{"role": "review", "priority": 2})`.
It returns false for an unknown node, an empty record or an unsupported value.
Use UTF-8 strings and signed 32-bit integers (`int` in range or `int32`).
Views of the same document share additions. `node.Metadata()` returns copies
in insertion order with numeric values as `int32`. JSON includes the records.

## A tour

<!-- snippet: docs/snippets/go/tour.go -->
```go
import (
	"errors"
	"fmt"
	"os"

	emon "github.com/3sln/emon/go"
)

data, err := os.ReadFile("report.pdf")
if err != nil {
	panic(err)
}

// One text says what to do, limits included (docs/options.md).
parsed, err := emon.ParseOptions("ocr=0\nlimit.pages=500")
if err != nil {
	panic(err)
}
engine := emon.NewEngine(parsed.Config)
inputs := []emon.Input{emon.BytesInput(data)} // or the bytes you already have

// An input is a byte source. A file (io.ReadSeeker) is read lazily, a chunk at a time, only where the engine looks.
// Stage 0 alone is cheap: format, version, pages, encryption.
file, err := os.Open("report.pdf")
if err != nil {
	panic(err)
}
defer file.Close()
lazy, err := emon.SeekableInput(file)
if err != nil {
	panic(err)
}
intakes, err := engine.Intake([]emon.Input{lazy})
if err != nil {
	panic(err)
}
for _, in := range intakes {
	fmt.Printf("%s %d.%d, %d pages\n", in.Format, in.VersionMajor, in.VersionMinor, in.Pages)
}

model, err := engine.Convert(inputs, parsed.Options)
if err != nil {
	var e *emon.Error
	if errors.As(err, &e) {
		// e.Name() is the stable name to route on: "password-required", "pages", "bad-xref", ...
		fmt.Fprintln(os.Stderr, e.Name()+": "+e.Error())
		os.Exit(1)
	}
	panic(err)
}

// Walk the Model: every heading, with its page.
heading, _ := emon.KindNamed("heading")
for _, h := range model.Find(heading) {
	page := int32(0)
	if rs := h.Regions(); len(rs) > 0 {
		page = rs[0].Page
	}
	fmt.Printf("page %d: %s\n", page, h.Text())
}
fmt.Printf("%d pages, %d nodes, %d dropped\n", len(model.Pages()), model.NodeCount(), len(model.Dropped()))
```

`*emon.Error` has `Kind` (`ErrNoInput`, `ErrLimit`, `ErrPasswordRequired`, `ErrPasswordIncorrect`,
`ErrEncryptionUnsupported`, `ErrUnsupportedFormat`, `ErrDamaged`, `ErrSourceChanged`, `ErrIO`, `ErrUnsupported`,
`ErrPlan`, `ErrInternal`), `Input` (the position of the input in the list), and for a limit `Status` (its name), `Limit`
and `Actual`. `Name()` is the stable name of [docs/options.md](../options.md#errors). Limits are in the options text
(`limit.pages=500`) or, as `[kind, value]` pairs, in `Config.Limits`. **A conversion that sets limits runs alone in the
process** (Go has no goroutine-local state, so the limits are process-wide and such a conversion holds a lock); conversions
that set none run concurrently.

## Pages that need drawing and reading: pdfium and Tesseract

A page is drawn by a `port.Renderer` and read by an `emon.Ocr`; both are fields of `Config` (`Renderer`, `Ocr`). With
neither, a request for them is answered `unsupported` and the text layer stands alone, so a born-digital PDF needs neither.

- **pdfium**: the package `github.com/3sln/emon/go/pdfium`. It is loaded at run time with `dlopen` (cgo is needed to build it,
  and no pdfium header or `-lpdfium`): `pdfium.Open(dir)` finds `libpdfium` in `dir`, in `$EMON_PDFIUM_LIB`, and in the system's
  search; the error is `*pdfium.Unavailable`. Built with `CGO_ENABLED=0` the package compiles and `Open` answers that error.
  pdfium is not thread-safe, so renders happen one at a time.
- **OCR engines are registered adapters** (D925), the same model as every host's registry and the C ABI's (`host/c/include/emon_adapter.h`). `emon.NewEngines()` is the registry
  and itself the `Ocr` port (`config.Ocr = engines`): `engines.Defaults(options)` loads every `libemon_ocr_*` of `$EMON_ADAPTER_DIR`, or of `lib/emon/adapters` beside
  the program (the C archive lays it out), and **does not load Tesseract's when the selected engine does not use it** (PP-OCR alone); `engines.Load(library, config, packsDir)`
  registers one library by path, `engines.Add(adapter)` an in-process `emon.Adapter`. Every registration is held to kin's engine table and refused by name
  (`adapter-caps-beyond-engine`, `adapter-remote-refused`, ...); a request goes to the adapter registered for the engine it names; an adapter that cannot read leaves the page
  unread, never blank; an answer is held to what the adapter registered (`ocr-adapter-invalid`). `engines.SetTessdata(dir)` names the Tesseract models (else `$EMON_TESSDATA`,
  `$TESSDATA_PREFIX`, `share/emon/tessdata` beside the program); `engines.Describe()` lists the adapters; `engines.Notes()` says why requests were left unread; `engines.Close()`
  ends them. Loading a library is the package `github.com/3sln/emon/go/adapterlib` (cgo, macOS and Linux), which a program names with `engines.SetLoader(adapterlib.Load)`; the root package stays pure Go
  (`CGO_ENABLED=0` and cross-compiles work, and `Add` of an in-process adapter needs no loader). Go links no Tesseract and has no build tag. **On macOS (Apple silicon) a program that imports
  `adapterlib` is killed at launch** (exit 137) unless you build it with `-ldflags=-w` or sign it again, ad hoc: `codesign -s - -f ./yourbinary` (the Go linker rewrites the cgo
  binary the system linker signed, which breaks the signature; `-w` leaves the DWARF out so nothing is rewritten).

This program converts a scan with both. It is built by `bb package --check` against the built module, and on a machine that has pdfium and the Tesseract adapter library
installed (`$EMON_ADAPTER_DIR`) also run (it prints a NOTE and skips that on one that does not, as a CI runner does):

<!-- snippet: docs/snippets/go/native.go -->
```go
import (
	"os"

	emon "github.com/3sln/emon/go"
	"github.com/3sln/emon/go/adapterlib"
	"github.com/3sln/emon/go/pdfium"
)

renderer, err := pdfium.Open("") // "": $EMON_PDFIUM_LIB, then the system's search
if err != nil {
	panic(err) // *pdfium.Unavailable: the library was not found
}
options := emon.DefaultOptions()
engines := emon.NewEngines() // OCR engines are registered adapters, never wired in
engines.SetLoader(adapterlib.Load) // opens adapter libraries (cgo, macOS and Linux)
defer engines.Close()
if err := engines.Defaults(options); err != nil { // lib/emon/adapters beside the program, or $EMON_ADAPTER_DIR
	panic(err)
}
config := emon.DefaultConfig()
config.Renderer = renderer
config.Ocr = engines
engine := emon.NewEngine(config)

data, err := os.ReadFile("scan.pdf")
if err != nil {
	panic(err)
}
model, err := engine.Convert([]emon.Input{emon.BytesInput(data)}, options)
if err != nil {
	panic(err)
}
err = os.WriteFile("scan.html", []byte(model.ToHTML(emon.DefaultHTMLOptions())), 0o644)
```

**Async and remote adapters (D935).** An adapter that answers later is an `emon.AsyncAdapter` (`Start(ctx, req, bitmaps, keepBinary)` returns a channel the `emon.Reading`
arrives on), registered with `engines.AddAsync(adapter)`; it goes through the same registry rules as any adapter (kin's engine table, routing by engine, answers held to what it
registered, unread never blank). `engines.SetTimeout(d)` is kin's `ocr.timeout-ms` (default 60 s): when it runs out, or on `engines.Cancel()` or `Close()`, the `ctx` ends, the
request stops waiting, the page is unread and `engines.Notes()` says `failed timeout` or `failed cancelled`; a late answer is dropped. A **remote** adapter (flag
`emon.AdapterRemote`: the pixels leave the device) is app code: emon does no HTTP, and registers it only after `engines.AllowRemote(true)`. The transcript records its identity
(`AdapterInfo.Producer` and `Observed`) and a replay never calls it, so a replay needs no network. `emon.LinesReading`, `emon.ReadingCaps` and `emon.RequestBitmap` build and
read the records for an adapter that is app code. This program registers a remote adapter that calls a fake OCR service on the loopback (`bb package --check` runs it), records
a conversion and replays it with the service stopped:

<!-- snippet: docs/snippets/go/remote.go -->
```go
package main

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"time"

	emon "github.com/3sln/emon/go"
	"github.com/3sln/emon/go/port"
)

// cloudOCR is a remote adapter: app code that posts the pixels to a service and reads its words back. emon does no HTTP of its own.
type cloudOCR struct {
	url    string
	client *http.Client
}

func (c *cloudOCR) Info() emon.AdapterInfo {
	return emon.AdapterInfo{
		Name: "tesseract", Engine: 1, // answers as the Tesseract role of kin's engine table
		Caps:  emon.ReadingCaps(), // what its answers declare: an answer is held to it
		Flags: emon.AdapterRemote | emon.AdapterThreadsafe,
		// the transcript records who read the page, so a replay is the same bytes with no network
		Observed: "cloud-ocr 2.1",
		Producer: [][2]string{{"engine", "cloud-ocr"}, {"service", "cloud-ocr 2.1"}},
	}
}

func (c *cloudOCR) Close() {}

// Start returns at once; the reading arrives on the channel. ctx ends at the timeout (engines.SetTimeout) or a cancel, and so does the HTTP call.
func (c *cloudOCR) Start(ctx context.Context, req port.PlanRequest, bm port.PlanBitmaps, keepBinary bool) <-chan emon.Reading {
	out := make(chan emon.Reading, 1) // buffered: an answer that comes after the registry gave up is dropped
	img := emon.RequestBitmap(req, bm)
	go func() {
		hr, _ := http.NewRequestWithContext(ctx, "POST", c.url, strings.NewReader(string(img.D)))
		hr.Header.Set("X-Width", fmt.Sprint(img.W))
		hr.Header.Set("X-Height", fmt.Sprint(img.H))
		resp, err := c.client.Do(hr)
		if err != nil { // unread, never blank: a page the service could not read has no text
			out <- emon.Reading{Status: emon.AdapterFailed, Reason: "remote-unreachable"}
			return
		}
		defer resp.Body.Close()
		var body struct{ Lines [][]emon.ReadWord }
		if resp.StatusCode != 200 || json.NewDecoder(resp.Body).Decode(&body) != nil {
			out <- emon.Reading{Status: emon.AdapterFailed, Reason: fmt.Sprintf("remote-status-%d", resp.StatusCode)}
			return
		}
		out <- emon.LinesReading(req, body.Lines)
	}()
	return out
}

func main() {
	// a fake OCR service on the loopback, standing in for the cloud
	service := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		fmt.Fprint(w, `{"Lines":[[{"Text":"Hello","X":2,"Y":4,"W":20,"H":8,"Conf":900},{"Text":"remote","X":24,"Y":4,"W":20,"H":8,"Conf":880}]]}`)
	}))
	defer service.Close()

	engines := emon.NewEngines()
	engines.AllowRemote(true)            // pixels leave the device: the app says so first
	engines.SetTimeout(10 * time.Second) // kin's ocr.timeout-ms
	if err := engines.AddAsync(&cloudOCR{url: service.URL, client: service.Client()}); err != nil {
		panic(err)
	}
	defer engines.Close()
	config := emon.DefaultConfig()
	config.Ocr = engines
	engine := emon.NewEngine(config)

	page, _ := base64.StdEncoding.DecodeString("iVBORw0KGgoAAAANSUhEUgAAADAAAAAkCAAAAADqLubWAAAAHElEQVR42mP4TyJgGNUwqmFUw6iGUQ2jGoaGBgCg6bmb04n7TwAAAABJRU5ErkJggg==")
	model, transcript, err := engine.Record([]emon.Input{emon.BytesInput(page)}, emon.DefaultOptions())
	if err != nil {
		panic(err)
	}
	if !strings.Contains(model.ToJSON(emon.JSONOptions{}), "Hello remote") {
		panic("the service was not read")
	}

	// the transcript names the service; a replay needs no adapter and no network
	service.Close()
	replayed, err := emon.NewEngine(emon.DefaultConfig()).Replay([]emon.Input{emon.BytesInput(page)}, emon.DefaultOptions(), transcript)
	if err != nil || replayed.ToJSON(emon.JSONOptions{}) != model.ToJSON(emon.JSONOptions{}) {
		panic("the replay differs")
	}
	fmt.Println("read by", transcript.Producer, "and replayed with the service down")
}
```

pdfium builds are at [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (emon is tested with
`chromium/8076`); Tesseract and Leptonica come from your package manager, with the `eng` and `osd` models. To bring your own
engine, implement `port.Renderer` (RGB bitmaps) or `emon.Ocr` (its answers are the flat records of `emon.ocrport`; prefer the
adapter). JBIG2 and JPEG 2000 images are not decoded: `Config.PdfCodecs` is the hook, and nothing ships to fill it.

## Notes

- Limits can also be set for the process with `EMON_LIMIT_*` ([docs/options.md](../options.md#limits)); a value in `Config` or in
  the options text beats it.
- `parallel=N` (or `Config.Parallel`) spreads the work of one conversion over N goroutines of emon's own; the Model is the
  serial run's bytes.
- The packages `port` and `planrun` are public because an `Ocr` or a `Renderer` implementer names their types; the generated
  packages are under `internal/` and cannot be imported.

## Self-hosting packs and showing their status (DEVLOG D933)

A pack is a few model files (an engine's models; `tess-fast-eng` is `eng.traineddata`). Each file has a plain name, a SHA-256 and a size, and **whatever comes back from any source is verified against that SHA-256 and size before it is used**.

**Where the files are.** The library asks, in this order: the content-addressed mirror `https://emon-packs.3sln.com/sha256/<hex>`, then the GitHub `packs` release asset `https://github.com/3sln/emon/releases/download/packs/<id>@<rev>-<file>` (the fallback; release assets are not a CDN), then your own mirrors. The request your hook gets names, for each file of the pack, its name, SHA-256 (lower-case hex), size and these URLs in order.

**To host the files yourself:** download them from the GitHub `packs` release, serve them from your server or CDN under `/sha256/<hex>` (or any layout you like), then either add the base URL (or a template with `{sha}`, `{id}`, `{rev}`, `{file}`) as a mirror, so the default loader tries it after the defaults (or instead of them), or answer the hook yourself with bytes or a path (your own download, your own assets), or `fetch`.

**The default loader** (the turnkey layer; the core library has no HTTP client) downloads with `net/http`, tries the URLs in order, verifies, writes atomically into the pack store (`$EMON_PACK_CACHE`, else the user cache directory) as `<id>@<rev>/<file>`, and, once a new revision of a pack is whole and verified, deletes that pack's older revisions (a failed or partial download deletes nothing). Two conversions that need the same pack download it once, and every step is on the pack events. **To override it:** Set your own with `engines.Packs().SetFetcher(f)` (or build one over your own client with `emon.NewHTTPPackFetcher(engines.Packs(), client)`); `engines.Packs().SetMirrors(list, replace)` adds mirrors or replaces the defaults (`$EMON_PACKS_URL` is a comma list that replaces).

**Status.** Each pack is `missing`, `queued`, `downloading` (bytes done of total, from which mirror), `verifying`, `ready` (at its revision) or `failed` (why, and whether the next request tries again), for the library's downloads, your `ensure` and the bytes or path your hook provides alike. `packs.Status()` and `packs.StatusOf(id)` are snapshots, `packs.OnPackStatus(f)` a callback and `packs.WatchStatus(n)` a channel; `packs.Summary()` has `Busy`, `ActiveDownloads` and `Progress()`; `engines.EngineReady("tesseract")` is the "OCR ready" signal.

<!-- unverified: shown for shape; each host's pack tests run these calls (D933) -->
```go
engines := emon.NewEngines()
engines.Packs().SetMirrors([]string{"https://packs.example.com"}, false) // https://packs.example.com/sha256/<hex>, after the defaults
engines.Packs().OnPackNeeded(func(r emon.PackRequest) emon.PackDecision {
	for _, f := range r.Files { // f.Name, f.SHA256, f.Bytes, f.URLs (best first)
		log.Println(f.Name, f.SHA256, f.Bytes, f.URLs)
	}
	return emon.PackDecision{Action: emon.PackProvide, Path: "/srv/packs/" + r.Pack} // or PackFetch
})
updates, stop := engines.Packs().WatchStatus(16)
defer stop()
go func() {
	for st := range updates {
		log.Println(st.ID, st.State, st.Done, "/", st.Total, st.Mirror)
	}
}()
```

<!-- bb docs:begin api-index -->
<details><summary>The public API of the go host: 597 entries, and 8 provisional (generated from <code>api/surface.edn</code>)</summary>

Frozen: `bb api-diff` fails on a removal or a change (DEVLOG D527). One row per name; members are `Owner.member` or `Owner#member` or `Owner::member`.

| Name | Signature |
|---|---|
| `emon.Adapter` | `interface` |
| `emon.Adapter.Close` | `()` |
| `emon.Adapter.Info` | `() AdapterInfo` |
| `emon.Adapter.Read` | `(req port.PlanRequest, bm port.PlanBitmaps, keepBinary bool) (Reading, error)` |
| `emon.AdapterAsync` | `const uint32 = 1` |
| `emon.AdapterFailed` | `const int32 = 2` |
| `emon.AdapterInfo` | `struct` |
| `emon.AdapterInfo.Caps` | `field uint32` |
| `emon.AdapterInfo.Config` | `field string` |
| `emon.AdapterInfo.Engine` | `field uint32` |
| `emon.AdapterInfo.Flags` | `field uint32` |
| `emon.AdapterInfo.Measured` | `field uint32` |
| `emon.AdapterInfo.Name` | `field string` |
| `emon.AdapterInfo.Needs` | `field uint32` |
| `emon.AdapterInfo.Observed` | `field string` |
| `emon.AdapterInfo.Producer` | `field [][2]string` |
| `emon.AdapterOK` | `const int32 = 0` |
| `emon.AdapterRemote` | `const uint32 = 2` |
| `emon.AdapterThreadsafe` | `const uint32 = 4` |
| `emon.AdapterUnsupported` | `const int32 = 1` |
| `emon.Asset` | `struct +unexported` |
| `emon.Asset.Bytes` | `() []byte` |
| `emon.Asset.DPI` | `() (int32, bool)` |
| `emon.Asset.Flags` | `() []string` |
| `emon.Asset.From` | `() string` |
| `emon.Asset.Height` | `() int32` |
| `emon.Asset.ID` | `() int32` |
| `emon.Asset.MediaType` | `() string` |
| `emon.Asset.Name` | `() string` |
| `emon.Asset.Object` | `() (int32, bool)` |
| `emon.Asset.Origin` | `() string` |
| `emon.Asset.SHA256` | `() string` |
| `emon.Asset.String` | `() string` |
| `emon.Asset.Uses` | `() []AssetUse` |
| `emon.Asset.Width` | `() int32` |
| `emon.AssetFile` | `struct` |
| `emon.AssetFile.Bytes` | `field []byte` |
| `emon.AssetFile.MediaType` | `field string` |
| `emon.AssetFile.Name` | `field string` |
| `emon.AssetUse` | `struct` |
| `emon.AssetUse.Node` | `field int32` |
| `emon.AssetUse.Region` | `field Region` |
| `emon.Assets` | `type int` |
| `emon.AssetsFigures` | `const [iota+2]` |
| `emon.AssetsImages` | `const [iota+1]` |
| `emon.AssetsNone` | `const Assets = iota` |
| `emon.AsyncAdapter` | `interface` |
| `emon.AsyncAdapter.Close` | `()` |
| `emon.AsyncAdapter.Info` | `() AdapterInfo` |
| `emon.AsyncAdapter.Start` | `(ctx context.Context, req port.PlanRequest, bm port.PlanBitmaps, keepBinary bool) <-chan Reading` |
| `emon.Attr` | `struct` |
| `emon.Attr.Bool` | `field bool` |
| `emon.Attr.Int` | `field int32` |
| `emon.Attr.Kind` | `field AttrKind` |
| `emon.Attr.Node` | `field int32` |
| `emon.Attr.Text` | `field string` |
| `emon.AttrBool` | `const [iota+4]` |
| `emon.AttrInt` | `const AttrKind = iota` |
| `emon.AttrKind` | `type int` |
| `emon.AttrNode` | `const [iota+3]` |
| `emon.AttrText` | `const [iota+1]` |
| `emon.ByteSource` | `interface` |
| `emon.ByteSource.Size` | `() int64` |
| `emon.ByteSource.io.ReaderAt` | `embedded` |
| `emon.BytesInput` | `(b []byte) Input` |
| `emon.BytesSource` | `type struct` |
| `emon.BytesSource.AsSlice` | `ptr () []byte` |
| `emon.BytesSource.ReadAt` | `ptr (p []byte, off int64) (int, error)` |
| `emon.BytesSource.Size` | `ptr () int64` |
| `emon.Capture` | `type int` |
| `emon.CaptureAuto` | `const Capture = iota` |
| `emon.CapturePhotos` | `const [iota+2]` |
| `emon.CaptureScan` | `const [iota+1]` |
| `emon.Config` | `struct` |
| `emon.Config.ChunkSize` | `field int` |
| `emon.Config.FetchRounds` | `field int32` |
| `emon.Config.Limits` | `field [][2]int32` |
| `emon.Config.MaxRounds` | `field int32` |
| `emon.Config.Ocr` | `field Ocr` |
| `emon.Config.Parallel` | `field int32` |
| `emon.Config.PdfCodecs` | `field PdfCodecs` |
| `emon.Config.Renderer` | `field port.Renderer` |
| `emon.Config.SimulateAsync` | `field bool` |
| `emon.DefaultConfig` | `() Config` |
| `emon.DefaultHTMLOptions` | `() HTMLOptions` |
| `emon.DefaultOptions` | `() Options` |
| `emon.DefaultPackStore` | `() string` |
| `emon.Detail` | `type int` |
| `emon.DetailBlocks` | `const Detail = iota` |
| `emon.DetailLines` | `const [iota+1]` |
| `emon.Dropped` | `struct` |
| `emon.Dropped.Page` | `field int32` |
| `emon.Dropped.Reason` | `field string` |
| `emon.Dropped.Region` | `field Region` |
| `emon.Dropped.Text` | `field string` |
| `emon.Engine` | `struct +unexported` |
| `emon.Engine.Convert` | `ptr (inputs []Input, opts Options) (*Model, error)` |
| `emon.Engine.ConvertStats` | `ptr (inputs []Input, opts Options) (*Model, RunStats, error)` |
| `emon.Engine.Intake` | `ptr (inputs []Input) ([]Intake, error)` |
| `emon.Engine.Record` | `ptr (inputs []Input, opts Options) (*Model, *Transcript, error)` |
| `emon.Engine.Replay` | `ptr (inputs []Input, opts Options, t *Transcript) (*Model, error)` |
| `emon.Engine.Resolve` | `ptr (input Input, opts Options, pack, localeGuess string) (*Resolution, error)` |
| `emon.Engines` | `struct +unexported` |
| `emon.Engines.Add` | `ptr (a Adapter) error` |
| `emon.Engines.AddAsync` | `ptr (a AsyncAdapter) error` |
| `emon.Engines.AllowRemote` | `ptr (allow bool)` |
| `emon.Engines.Cancel` | `ptr ()` |
| `emon.Engines.Close` | `ptr ()` |
| `emon.Engines.Defaults` | `ptr (opts Options) error` |
| `emon.Engines.Describe` | `ptr () []AdapterInfo` |
| `emon.Engines.EngineReady` | `ptr (name string) bool` |
| `emon.Engines.Fulfil` | `ptr (req port.PlanRequest, bm port.PlanBitmaps, keepBinary bool) (port.PlanAnswer, error)` |
| `emon.Engines.Load` | `ptr (path, config, packsDir string) error` |
| `emon.Engines.Notes` | `ptr () []string` |
| `emon.Engines.Packs` | `ptr () *Packs` |
| `emon.Engines.Prepare` | `ptr (opts Options) (string, error)` |
| `emon.Engines.Producer` | `ptr () [][2]string` |
| `emon.Engines.SetAdapterDir` | `ptr (dir string)` |
| `emon.Engines.SetLoader` | `ptr (l Loader)` |
| `emon.Engines.SetRenderer` | `ptr (present bool)` |
| `emon.Engines.SetTessdata` | `ptr (dir string)` |
| `emon.Engines.SetTimeout` | `ptr (d time.Duration)` |
| `emon.Engines.State` | `ptr () string` |
| `emon.ErrDamaged` | `const [iota+11]` |
| `emon.ErrEncryptionUnsupported` | `const [iota+7]` |
| `emon.ErrIO` | `const [iota+15]` |
| `emon.ErrInternal` | `const [iota+21]` |
| `emon.ErrLimit` | `const [iota+3]` |
| `emon.ErrNoInput` | `const ErrorKind = iota` |
| `emon.ErrPasswordIncorrect` | `const [iota+6]` |
| `emon.ErrPasswordRequired` | `const [iota+5]` |
| `emon.ErrPdfUnsupported` | `var = imgUnsupportedf("")` |
| `emon.ErrPlan` | `const [iota+19]` |
| `emon.ErrSourceChanged` | `const [iota+13]` |
| `emon.ErrUnsupported` | `const [iota+17]` |
| `emon.ErrUnsupportedFormat` | `const [iota+9]` |
| `emon.Error` | `struct` |
| `emon.Error.Actual` | `field int64` |
| `emon.Error.Error` | `ptr () string` |
| `emon.Error.Input` | `field int` |
| `emon.Error.Kind` | `field ErrorKind` |
| `emon.Error.Limit` | `field int64` |
| `emon.Error.Message` | `field string` |
| `emon.Error.Name` | `ptr () string` |
| `emon.Error.Plan` | `field *port.PlanError` |
| `emon.Error.Status` | `field string` |
| `emon.Error.Unwrap` | `ptr () error` |
| `emon.ErrorKind` | `type int` |
| `emon.FileURLs` | `(id string, rev int32, file, shaHex string, app []string, replace bool) []string` |
| `emon.Furniture` | `type int` |
| `emon.FurnitureDrop` | `const [iota+2]` |
| `emon.FurnitureKeep` | `const [iota+1]` |
| `emon.FurniturePolicy` | `const Furniture = iota` |
| `emon.HTMLAssets` | `type int` |
| `emon.HTMLAssetsExternal` | `const [iota+1]` |
| `emon.HTMLAssetsInline` | `const HTMLAssets = iota` |
| `emon.HTMLAssetsOmit` | `const [iota+2]` |
| `emon.HTMLOptions` | `struct` |
| `emon.HTMLOptions.AlignStyle` | `field bool` |
| `emon.HTMLOptions.AssetPrefix` | `field string` |
| `emon.HTMLOptions.Assets` | `field HTMLAssets` |
| `emon.HTMLOptions.ConfidenceBelow` | `field *uint32` |
| `emon.HTMLOptions.FurnitureDrop` | `field bool` |
| `emon.HTMLOptions.Geometry` | `field bool` |
| `emon.HTMLOptions.IDs` | `field bool` |
| `emon.HTMLOptions.InitialsPlain` | `field bool` |
| `emon.HTMLOptions.Ledger` | `field bool` |
| `emon.HTMLOptions.Milestones` | `field bool` |
| `emon.HTMLOptions.Pretty` | `field bool` |
| `emon.HTMLOptions.Readings` | `field bool` |
| `emon.ImagesInput` | `(images ...Input) (Input, error)` |
| `emon.Input` | `struct +unexported` |
| `emon.Input.Password` | `field []byte` |
| `emon.Input.Source` | `field ByteSource` |
| `emon.Input.String` | `() string` |
| `emon.Input.WithPassword` | `(password []byte) Input` |
| `emon.Intake` | `struct` |
| `emon.Intake.Bytes` | `field uint64` |
| `emon.Intake.Encrypted` | `field bool` |
| `emon.Intake.Format` | `field string` |
| `emon.Intake.Pages` | `field int` |
| `emon.Intake.VersionMajor` | `field int32` |
| `emon.Intake.VersionMinor` | `field int32` |
| `emon.InterpretOcr` | `(words []OcrObservation, pack, localeGuess string, proposal *PurchaseReread) (OcrInterpretation, error)` |
| `emon.IsOptionKey` | `(name string) bool` |
| `emon.JSONOptions` | `struct` |
| `emon.JSONOptions.Pretty` | `field bool` |
| `emon.Kind` | `type int32` |
| `emon.Kind.Name` | `() string` |
| `emon.KindNamed` | `(name string) (Kind, bool)` |
| `emon.LabelCosine` | `(vectors, term []int32) float64` |
| `emon.LabelParameters` | `(scales, bias []float64) ([]int32, error)` |
| `emon.LabelQ30` | `const = 1073741824.0` |
| `emon.LabelVectors` | `(text string, buckets int, weights []byte, params []int32, ocrFold bool) []int32` |
| `emon.LinesReading` | `(req port.PlanRequest, lines [][]ReadWord) Reading` |
| `emon.Loader` | `type func(path, config, packsDir string) (Adapter, error)` |
| `emon.Mark` | `struct` |
| `emon.Mark.Confidence` | `field *float64` |
| `emon.Mark.Length` | `field int32` |
| `emon.Mark.NodeID` | `field int32` |
| `emon.Mark.Source` | `field string` |
| `emon.Mark.Start` | `field int32` |
| `emon.Mark.Tag` | `field string` |
| `emon.MarkCandidate` | `struct` |
| `emon.MarkCandidate.Length` | `field int32` |
| `emon.MarkCandidate.NodeID` | `field int32` |
| `emon.MarkCandidate.Start` | `field int32` |
| `emon.MarkCandidate.Text` | `field string` |
| `emon.MarkCandidates` | `(nodeID int32, text string, textBreaks []int32) []MarkCandidate` |
| `emon.MarkWithTerm` | `struct` |
| `emon.MarkWithTerm.Mark` | `embedded Mark` |
| `emon.MarkWithTerm.Term` | `field *string` |
| `emon.MirrorGitHub` | `const = ""` |
| `emon.MirrorR2` | `const = ""` |
| `emon.MirrorURL` | `(mirror, id string, rev int32, file, shaHex string) string` |
| `emon.Model` | `struct +unexported` |
| `emon.Model.AddMetadata` | `ptr (id int32, record map[string]any) bool` |
| `emon.Model.Asset` | `ptr (id int32) (Asset, bool)` |
| `emon.Model.AssetFiles` | `ptr () []AssetFile` |
| `emon.Model.Assets` | `ptr () []Asset` |
| `emon.Model.Dropped` | `ptr () []Dropped` |
| `emon.Model.Evidence` | `ptr () (string, bool)` |
| `emon.Model.Find` | `ptr (kind Kind) []Node` |
| `emon.Model.Furniture` | `ptr () []Node` |
| `emon.Model.MarkCandidates` | `ptr () []MarkCandidate` |
| `emon.Model.Node` | `ptr (id int32) (Node, bool)` |
| `emon.Model.NodeCount` | `ptr () int` |
| `emon.Model.Pages` | `ptr () []Page` |
| `emon.Model.Root` | `ptr () Node` |
| `emon.Model.Serialize` | `ptr (o Output) string` |
| `emon.Model.Source` | `ptr () Intake` |
| `emon.Model.ToHTML` | `ptr (o HTMLOptions) string` |
| `emon.Model.ToJSON` | `ptr (o JSONOptions) string` |
| `emon.Model.WithMarkTerms` | `ptr (input []MarkWithTerm) (*Model, error)` |
| `emon.Model.WithMarks` | `ptr (input []Mark) (*Model, error)` |
| `emon.NewBytesSource` | `(b []byte) *BytesSource` |
| `emon.NewEngine` | `(cfg Config) *Engine` |
| `emon.NewEngines` | `() *Engines` |
| `emon.NewHTTPPackFetcher` | `(p *Packs, client *http.Client) PackFetcher` |
| `emon.NewInput` | `(src ByteSource) Input` |
| `emon.NewSeekSource` | `(r io.ReadSeeker) (*SeekSource, error)` |
| `emon.Node` | `struct +unexported` |
| `emon.Node.Asset` | `() (Asset, bool)` |
| `emon.Node.Attr` | `(name string) (Attr, bool)` |
| `emon.Node.Blocks` | `() []Node` |
| `emon.Node.Children` | `() []Node` |
| `emon.Node.Conf` | `() int32` |
| `emon.Node.Flags` | `() int32` |
| `emon.Node.ID` | `() int32` |
| `emon.Node.Index` | `() int` |
| `emon.Node.Inlines` | `() []Node` |
| `emon.Node.IsInline` | `() bool` |
| `emon.Node.Kind` | `() Kind` |
| `emon.Node.Metadata` | `() []map[string]any` |
| `emon.Node.NoAsset` | `() (string, bool)` |
| `emon.Node.Parent` | `() (Node, bool)` |
| `emon.Node.Regions` | `() []Region` |
| `emon.Node.Sources` | `() []string` |
| `emon.Node.String` | `() string` |
| `emon.Node.Text` | `() string` |
| `emon.Ocr` | `interface` |
| `emon.Ocr.Fulfil` | `(req port.PlanRequest, bitmaps port.PlanBitmaps, keepBinary bool) (port.PlanAnswer, error)` |
| `emon.Ocr.Producer` | `() [][2]string` |
| `emon.OcrCompose` | `type int` |
| `emon.OcrComposeKeep` | `const OcrCompose = iota` |
| `emon.OcrComposeVote` | `const [iota+1]` |
| `emon.OcrInterpretation` | `struct` |
| `emon.OcrInterpretation.Annotations` | `field string` |
| `emon.OcrInterpretation.Applied` | `field bool` |
| `emon.OcrInterpretation.DisplacedIDs` | `field []int32` |
| `emon.OcrInterpretation.SourceIDs` | `field []int32` |
| `emon.OcrObservation` | `struct` |
| `emon.OcrObservation.Bottom` | `field int32` |
| `emon.OcrObservation.Confidence` | `field int32` |
| `emon.OcrObservation.Left` | `field int32` |
| `emon.OcrObservation.Line` | `field int32` |
| `emon.OcrObservation.Page` | `field int32` |
| `emon.OcrObservation.Right` | `field int32` |
| `emon.OcrObservation.Run` | `field int32` |
| `emon.OcrObservation.SealStrip` | `field bool` |
| `emon.OcrObservation.Text` | `field string` |
| `emon.OcrObservation.Top` | `field int32` |
| `emon.OcrReadings` | `type int` |
| `emon.OcrReadingsAll` | `const [iota+2]` |
| `emon.OcrReadingsDisagree` | `const OcrReadings = iota` |
| `emon.OcrReadingsOff` | `const [iota+1]` |
| `emon.OcrScope` | `type int` |
| `emon.OcrScopeFull` | `const OcrScope = iota` |
| `emon.OcrScopeWitness` | `const [iota+1]` |
| `emon.Options` | `struct +unexported` |
| `emon.Options.AssetBytes` | `field int32` |
| `emon.Options.AssetDPI` | `field int32` |
| `emon.Options.AssetPixels` | `field int32` |
| `emon.Options.AssetSignatures` | `field bool` |
| `emon.Options.Assets` | `field Assets` |
| `emon.Options.AssetsBytes` | `field int32` |
| `emon.Options.Capture` | `field Capture` |
| `emon.Options.Detail` | `field Detail` |
| `emon.Options.Furniture` | `field Furniture` |
| `emon.Options.KeepEvidence` | `field bool` |
| `emon.Options.Locale` | `field string` |
| `emon.Options.Ocr` | `field int32` |
| `emon.Options.OcrCompose` | `field OcrCompose` |
| `emon.Options.OcrEngine` | `field int32` |
| `emon.Options.OcrReadings` | `field OcrReadings` |
| `emon.Options.OcrScope` | `field OcrScope` |
| `emon.Options.PpOcr` | `field bool` |
| `emon.Output` | `struct` |
| `emon.Output.HTML` | `field *HTMLOptions` |
| `emon.Output.JSON` | `field *JSONOptions` |
| `emon.PackAction` | `type int32` |
| `emon.PackDecision` | `struct` |
| `emon.PackDecision.Action` | `field PackAction` |
| `emon.PackDecision.Data` | `field []byte` |
| `emon.PackDecision.Engine` | `field string` |
| `emon.PackDecision.Path` | `field string` |
| `emon.PackDecline` | `const PackAction = 3` |
| `emon.PackDownloading` | `const PackState = 2` |
| `emon.PackEvent` | `struct` |
| `emon.PackEvent.ByApp` | `field bool` |
| `emon.PackEvent.Done` | `field uint64` |
| `emon.PackEvent.Engine` | `field string` |
| `emon.PackEvent.Kind` | `field PackEventKind` |
| `emon.PackEvent.Message` | `field string` |
| `emon.PackEvent.Pack` | `field string` |
| `emon.PackEvent.Total` | `field uint64` |
| `emon.PackEventCancelled` | `const PackEventKind = 5` |
| `emon.PackEventDone` | `const PackEventKind = 3` |
| `emon.PackEventFailed` | `const PackEventKind = 4` |
| `emon.PackEventKind` | `type int32` |
| `emon.PackEventProgress` | `const PackEventKind = 2` |
| `emon.PackEventStart` | `const PackEventKind = 1` |
| `emon.PackFailed` | `const PackState = 5` |
| `emon.PackFetch` | `const PackAction = 1` |
| `emon.PackFetcher` | `type func(pack PackInfo, file PackFile, progress func(done uint64) (cancel bool)) ([]byte, error)` |
| `emon.PackFile` | `struct` |
| `emon.PackFile.Bytes` | `field uint64` |
| `emon.PackFile.Matches` | `(b []byte) bool` |
| `emon.PackFile.Name` | `field string` |
| `emon.PackFile.SHA` | `field [32]byte` |
| `emon.PackFileRequest` | `struct` |
| `emon.PackFileRequest.Bytes` | `field uint64` |
| `emon.PackFileRequest.Name` | `field string` |
| `emon.PackFileRequest.SHA256` | `field string` |
| `emon.PackFileRequest.URLs` | `field []string` |
| `emon.PackInfo` | `struct` |
| `emon.PackInfo.Bytes` | `field uint64` |
| `emon.PackInfo.Code` | `field int32` |
| `emon.PackInfo.Engine` | `field int32` |
| `emon.PackInfo.EngineName` | `field string` |
| `emon.PackInfo.Files` | `field []PackFile` |
| `emon.PackInfo.ID` | `field string` |
| `emon.PackInfo.Kind` | `field int32` |
| `emon.PackInfo.KindName` | `field string` |
| `emon.PackInfo.Licence` | `field string` |
| `emon.PackInfo.Rev` | `field int32` |
| `emon.PackMissing` | `const PackState = 0` |
| `emon.PackProvide` | `const PackAction = 2` |
| `emon.PackQueued` | `const PackState = 1` |
| `emon.PackReady` | `const PackState = 4` |
| `emon.PackRequest` | `struct` |
| `emon.PackRequest.Bytes` | `field uint64` |
| `emon.PackRequest.Engine` | `field string` |
| `emon.PackRequest.Files` | `field []PackFileRequest` |
| `emon.PackRequest.Kind` | `field string` |
| `emon.PackRequest.Licence` | `field string` |
| `emon.PackRequest.Pack` | `field string` |
| `emon.PackRequest.Reason` | `field string` |
| `emon.PackRequest.RequestEngine` | `field string` |
| `emon.PackRequest.Rev` | `field int32` |
| `emon.PackState` | `type int` |
| `emon.PackState.String` | `() string` |
| `emon.PackStatus` | `struct` |
| `emon.PackStatus.ByApp` | `field bool` |
| `emon.PackStatus.Done` | `field uint64` |
| `emon.PackStatus.Engine` | `field string` |
| `emon.PackStatus.ID` | `field string` |
| `emon.PackStatus.Mirror` | `field string` |
| `emon.PackStatus.Reason` | `field string` |
| `emon.PackStatus.Rev` | `field int32` |
| `emon.PackStatus.State` | `field PackState` |
| `emon.PackStatus.Total` | `field uint64` |
| `emon.PackStatus.WillRetry` | `field bool` |
| `emon.PackSubstitute` | `const PackAction = 4` |
| `emon.PackSummary` | `struct` |
| `emon.PackSummary.ActiveDownloads` | `field int` |
| `emon.PackSummary.Busy` | `field bool` |
| `emon.PackSummary.Done` | `field uint64` |
| `emon.PackSummary.Progress` | `() float64` |
| `emon.PackSummary.Queued` | `field int` |
| `emon.PackSummary.Total` | `field uint64` |
| `emon.PackVerifying` | `const PackState = 3` |
| `emon.Packs` | `struct +unexported` |
| `emon.Packs.AddDir` | `ptr (dir string)` |
| `emon.Packs.Cancel` | `ptr ()` |
| `emon.Packs.Ensure` | `ptr (ids ...string) error` |
| `emon.Packs.Mode` | `ptr () string` |
| `emon.Packs.OnPackEvent` | `ptr (f func(PackEvent) bool)` |
| `emon.Packs.OnPackNeeded` | `ptr (f func(PackRequest) PackDecision)` |
| `emon.Packs.OnPackStatus` | `ptr (f func(PackStatus))` |
| `emon.Packs.SetFetcher` | `ptr (f PackFetcher)` |
| `emon.Packs.SetMirrors` | `ptr (mirrors []string, replace bool)` |
| `emon.Packs.SetMode` | `ptr (mode string) error` |
| `emon.Packs.SetStore` | `ptr (dir string) error` |
| `emon.Packs.Status` | `ptr () []PackStatus` |
| `emon.Packs.StatusOf` | `ptr (id string) (PackStatus, bool)` |
| `emon.Packs.Store` | `ptr () string` |
| `emon.Packs.Summary` | `ptr () PackSummary` |
| `emon.Packs.TakeNotes` | `ptr () []string` |
| `emon.Packs.URLs` | `ptr (info PackInfo, f PackFile) []string` |
| `emon.Packs.View` | `ptr (engine string) (string, error)` |
| `emon.Packs.WatchStatus` | `ptr (buffer int) (<-chan PackStatus, func())` |
| `emon.PacksOffline` | `() bool` |
| `emon.Page` | `struct` |
| `emon.Page.HasLabel` | `field bool` |
| `emon.Page.Height` | `field int32` |
| `emon.Page.Kind` | `field string` |
| `emon.Page.Label` | `field string` |
| `emon.Page.Number` | `field int32` |
| `emon.Page.Rotation` | `field int32` |
| `emon.Page.Width` | `field int32` |
| `emon.ParseMirrors` | `(text string) []string` |
| `emon.ParseOptions` | `(text string) (*Parsed, error)` |
| `emon.Parsed` | `struct` |
| `emon.Parsed.Config` | `field Config` |
| `emon.Parsed.JsOcr` | `field bool` |
| `emon.Parsed.JsRender` | `field bool` |
| `emon.Parsed.Options` | `field Options` |
| `emon.Parsed.Producer` | `field [][2]string` |
| `emon.Parsed.Record` | `field bool` |
| `emon.PdfCodecs` | `interface` |
| `emon.PdfCodecs.Jbig2` | `(data, globals []byte, maxPixels uint64) (*PdfPix, error)` |
| `emon.PdfCodecs.Jpx` | `(data []byte, maxPixels uint64) (*PdfPix, error)` |
| `emon.PdfPix` | `struct` |
| `emon.PdfPix.Bilevel` | `field bool` |
| `emon.PdfPix.Ch` | `field int32` |
| `emon.PdfPix.H` | `field int32` |
| `emon.PdfPix.Px` | `field []byte` |
| `emon.PdfPix.W` | `field int32` |
| `emon.PurchaseReread` | `struct` |
| `emon.PurchaseReread.Crops` | `field []OcrObservation` |
| `emon.PurchaseReread.Height` | `field int32` |
| `emon.PurchaseReread.SubtotalWord` | `field int32` |
| `emon.PurchaseReread.Width` | `field int32` |
| `emon.ReadWord` | `struct` |
| `emon.ReadWord.Conf` | `field int32` |
| `emon.ReadWord.H` | `field int32` |
| `emon.ReadWord.Text` | `field string` |
| `emon.ReadWord.W` | `field int32` |
| `emon.ReadWord.X` | `field int32` |
| `emon.ReadWord.Y` | `field int32` |
| `emon.ReaderAtInput` | `(r io.ReaderAt, size int64) Input` |
| `emon.Reading` | `struct` |
| `emon.Reading.Binary` | `field *port.Bitmap` |
| `emon.Reading.Reason` | `field string` |
| `emon.Reading.Rec` | `field []int32` |
| `emon.Reading.Status` | `field int32` |
| `emon.ReadingCaps` | `() uint32` |
| `emon.Region` | `struct` |
| `emon.Region.Page` | `field int32` |
| `emon.Region.X0` | `field int32` |
| `emon.Region.X1` | `field int32` |
| `emon.Region.Y0` | `field int32` |
| `emon.Region.Y1` | `field int32` |
| `emon.RequestBitmap` | `(req port.PlanRequest, bm port.PlanBitmaps) *port.Bitmap` |
| `emon.Resolution` | `struct` |
| `emon.Resolution.Document` | `field *Model` |
| `emon.Resolution.Index` | `field string` |
| `emon.Resolution.ToJSON` | `ptr () string` |
| `emon.RunStats` | `struct` |
| `emon.RunStats.Attempts` | `field int32` |
| `emon.RunStats.BytesFetched` | `field uint64` |
| `emon.RunStats.BytesRequests` | `field int32` |
| `emon.RunStats.FetchRounds` | `field int32` |
| `emon.RunStats.FinishUs` | `field uint64` |
| `emon.RunStats.FulfilUs` | `field [8]uint64` |
| `emon.RunStats.InputBytes` | `field uint64` |
| `emon.RunStats.PageRequests` | `field []int32` |
| `emon.RunStats.PageRounds` | `field []int32` |
| `emon.RunStats.PagesUs` | `field uint64` |
| `emon.RunStats.PassUs` | `field uint64` |
| `emon.RunStats.Requests` | `field int32` |
| `emon.RunStats.SourceReads` | `field uint32` |
| `emon.SavedLabelSpans` | `(text string, breaks, lines, regions []int32, cell bool) []int32` |
| `emon.SeekSource` | `struct +unexported` |
| `emon.SeekSource.ReadAt` | `ptr (p []byte, off int64) (int, error)` |
| `emon.SeekSource.Size` | `ptr () int64` |
| `emon.SeekableInput` | `(r io.ReadSeeker) (Input, error)` |
| `emon.SliceSource` | `interface` |
| `emon.SliceSource.AsSlice` | `() []byte` |
| `emon.Spool` | `(r io.Reader, max int64) (*SpoolSource, error)` |
| `emon.SpoolSource` | `type struct` |
| `emon.SpoolSource.AsSlice` | `ptr () []byte` |
| `emon.SpoolSource.ReadAt` | `ptr (p []byte, off int64) (int, error)` |
| `emon.SpoolSource.Size` | `ptr () int64` |
| `emon.SpooledInput` | `(r io.Reader, max int64) (Input, error)` |
| `emon.Transcript` | `type = planrun.Transcript` |
| `planrun.File` | `struct` |
| `planrun.File.Bytes` | `field []byte` |
| `planrun.File.Name` | `field string` |
| `planrun.Transcript` | `struct` |
| `planrun.Transcript.CheckInputs` | `ptr (inputs [][2]int32) error` |
| `planrun.Transcript.Engines` | `field [][3]int32` |
| `planrun.Transcript.Entries` | `field []port.PlanEntry` |
| `planrun.Transcript.Inputs` | `field [][2]int32` |
| `planrun.Transcript.Producer` | `field [][2]string` |
| `planrun.Transcript.ToFiles` | `ptr () []File` |
| `planrun.TranscriptFile` | `const = ""` |
| `planrun.TranscriptFromFiles` | `(files map[string][]byte) (*Transcript, error)` |
| `port.Bitmap` | `struct` |
| `port.Bitmap.Ch` | `field int32` |
| `port.Bitmap.D` | `field []byte` |
| `port.Bitmap.H` | `field int32` |
| `port.Bitmap.Stride` | `field int32` |
| `port.Bitmap.W` | `field int32` |
| `port.FulfilError` | `type struct` |
| `port.FulfilError.Error` | `ptr () string` |
| `port.KindMux` | `struct +unexported` |
| `port.KindMux.Next` | `ptr () (PlanAnswer, error)` |
| `port.KindMux.Start` | `ptr (req PlanRequest, bm PlanBitmaps) error` |
| `port.KindMux.With` | `ptr (kinds []int32, f PlanFulfiller) *KindMux` |
| `port.LayerFull` | `const int32 = 0` |
| `port.LayerNoText` | `const int32 = 1` |
| `port.LayerNoWatermark` | `const int32 = 3` |
| `port.LayerTextOnly` | `const int32 = 2` |
| `port.LayerWatermarkOnly` | `const int32 = 4` |
| `port.NewRenderFulfiller` | `(r Renderer, inputs ...RenderInput) *RenderFulfiller` |
| `port.NewRenderFulfillerFor` | `(r Renderer, idx int, in RenderInput) *RenderFulfiller` |
| `port.ParseRender` | `(req PlanRequest) (int, RenderRequest, error)` |
| `port.PlanAnswer` | `struct` |
| `port.PlanAnswer.Bitmap` | `field *Bitmap` |
| `port.PlanAnswer.ID` | `() int32` |
| `port.PlanAnswer.Kind` | `() int32` |
| `port.PlanAnswer.Rec` | `field []int32` |
| `port.PlanAnswer.Status` | `() int32` |
| `port.PlanBitmaps` | `type map[int32]*Bitmap` |
| `port.PlanConfig` | `struct` |
| `port.PlanConfig.FetchRounds` | `field int32` |
| `port.PlanConfig.MaxRounds` | `field int32` |
| `port.PlanEntry` | `struct` |
| `port.PlanEntry.Ans` | `field []int32` |
| `port.PlanEntry.Bitmap` | `field *Bitmap` |
| `port.PlanEntry.Req` | `field []int32` |
| `port.PlanEntry.Round` | `field int32` |
| `port.PlanError` | `struct` |
| `port.PlanError.Actual` | `field int32` |
| `port.PlanError.Error` | `ptr () string` |
| `port.PlanError.Limit` | `field int32` |
| `port.PlanError.Limited` | `field bool` |
| `port.PlanError.Msg` | `field string` |
| `port.PlanError.Name` | `field string` |
| `port.PlanFulfiller` | `interface` |
| `port.PlanFulfiller.Next` | `() (PlanAnswer, error)` |
| `port.PlanFulfiller.Start` | `(req PlanRequest, bm PlanBitmaps) error` |
| `port.PlanMisses` | `interface` |
| `port.PlanMisses.Take` | `(round int32) []PlanRange` |
| `port.PlanRequest` | `struct` |
| `port.PlanRequest.Arg` | `(k int) int32` |
| `port.PlanRequest.Field` | `(f int32) int32` |
| `port.PlanRequest.ID` | `() int32` |
| `port.PlanRequest.Kind` | `() int32` |
| `port.PlanRequest.Payload` | `field []byte` |
| `port.PlanRequest.Rec` | `field []int32` |
| `port.PlanStats` | `struct` |
| `port.PlanStats.Attempts` | `field int32` |
| `port.PlanStats.BytesRequests` | `field int32` |
| `port.PlanStats.FetchRounds` | `field int32` |
| `port.PlanStats.Requests` | `field int32` |
| `port.PlanStats.Rounds` | `field int32` |
| `port.RenderClip` | `type struct` |
| `port.RenderCut` | `(b *Bitmap, c RenderClip) (*Bitmap, error)` |
| `port.RenderError` | `struct` |
| `port.RenderError.Error` | `ptr () string` |
| `port.RenderError.Msg` | `field string` |
| `port.RenderError.Unsupported` | `field bool` |
| `port.RenderFulfiller` | `struct +unexported` |
| `port.RenderFulfiller.Fulfil` | `ptr (req PlanRequest) (PlanAnswer, error)` |
| `port.RenderFulfiller.Inputs` | `field map[int]RenderInput` |
| `port.RenderFulfiller.Next` | `ptr () (PlanAnswer, error)` |
| `port.RenderFulfiller.Renderer` | `field Renderer` |
| `port.RenderFulfiller.Start` | `ptr (req PlanRequest, _ PlanBitmaps) error` |
| `port.RenderInput` | `struct` |
| `port.RenderInput.Password` | `field []byte` |
| `port.RenderInput.Source` | `field RenderSource` |
| `port.RenderRequest` | `struct` |
| `port.RenderRequest.Clip` | `field *RenderClip` |
| `port.RenderRequest.Dpi` | `field int32` |
| `port.RenderRequest.Layer` | `field int32` |
| `port.RenderRequest.Page` | `field int32` |
| `port.RenderSource` | `interface` |
| `port.RenderSource.Size` | `() int64` |
| `port.RenderSource.io.ReaderAt` | `embedded` |
| `port.RenderStatusUnsupported` | `const int32 = 2` |
| `port.Renderer` | `interface` |
| `port.Renderer.ExactCrop` | `() bool` |
| `port.Renderer.Layers` | `() uint32` |
| `port.Renderer.Render` | `(input RenderSource, password []byte, req RenderRequest) (*Bitmap, error)` |

**Provisional** (shipped, not frozen: live adapters and driver flags)

| Name | Signature |
|---|---|
| `pdfium.New` | `() *Pdfium` |
| `pdfium.Open` | `(libDirOrFile string) (*Pdfium, error)` |
| `pdfium.Pdfium` | `type struct` |
| `pdfium.Pdfium.ExactCrop` | `ptr () bool` |
| `pdfium.Pdfium.Layers` | `ptr () uint32` |
| `pdfium.Pdfium.Render` | `ptr (input port.RenderSource, password []byte, req port.RenderRequest) (*port.Bitmap, error)` |
| `pdfium.Unavailable` | `type struct` |
| `pdfium.Unavailable.Error` | `ptr () string` |

</details>
<!-- bb docs:end api-index -->

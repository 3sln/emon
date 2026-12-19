---
title: Go
summary: The module github.com/3sln/emon/go; pure Go for born-digital PDFs, pdfium and OCR adapters loaded at run time.
tags: [hosts, go]
slug: hosts/go
---

# emon for Go

The module `github.com/3sln/emon/go` (package `emon`). Go 1.21 or newer. The root package is pure Go: it converts
born-digital PDFs with no cgo and no native library.

```sh
go get github.com/3sln/emon/go@v0.0.0-dev   # the module tag is go/v0.0.0-dev
```

## First conversion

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

Shown without `package main` and `func main()`. The engine is made once and reused; `Convert` takes inputs and `Options`
and gives a `*Model`; `ToHTML` and `ToJSON` write it.

## The shape of the API

| You | Go |
|---|---|
| say what to do | `Options` (`DefaultOptions()`) and `Config` (`DefaultConfig()`: ports, limits, chunk size); or one `key=value` text through `emon.ParseOptions(text) (*Parsed, error)`, with `.Options` and `.Config` ([options](?c=options)) |
| give a document | `BytesInput([]byte)`, `SeekableInput(io.ReadSeeker)` (read lazily), `ReaderAtInput(io.ReaderAt, size)`, `SpooledInput(io.Reader, max)`, `NewInput(ByteSource)`, then `.WithPassword([]byte)`. Several inputs make one document |
| convert | `Engine.Convert(inputs, opts) (*Model, error)`; `ConvertStats` adds `RunStats`; `Intake` is stage 0 alone; `Record` and `Replay` keep and re-run a transcript |
| read the result | `Model.Root()`, `Find(Kind)` (`KindNamed("heading")`), `Pages()`, `Furniture()`, `Dropped()`, `Assets()`; a `Node` has `Kind()`, `Text()`, `Children()`, `Regions()`, `Conf()`, `Attr(name)`, `Parent()` ([model](?c=model)) |
| write the result | `Model.ToHTML(HTMLOptions)`, `ToJSON(JSONOptions)`, `Serialize(Output)`; `Model.Evidence()` with `KeepEvidence` |
| route on a failure | `errors.As(err, &e)` with `var e *emon.Error`; `e.Name()` |

Coordinates are integers in centipoints (1/100 point), top-left origin; the JSON and HTML write points. A `ByteSource`
is an `io.ReaderAt` with a `Size()`; the library never opens a path or touches the network.

Use `model.Node(id)` to look up a node. Append an application record with
`model.AddMetadata(id, map[string]any{"role": "review", "priority": 2})`.
It returns false for an unknown node, an empty record or an unsupported value.
Use UTF-8 strings and signed 32-bit integers (`int` in range or `int32`).
Views of the same document share additions. `node.Metadata()` returns copies
in insertion order with numeric values as `int32`. JSON includes the records.

## A tour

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

## Errors

`*emon.Error` has `Kind` (`ErrNoInput`, `ErrLimit`, `ErrPasswordRequired`, `ErrPasswordIncorrect`,
`ErrEncryptionUnsupported`, `ErrUnsupportedFormat`, `ErrDamaged`, `ErrSourceChanged`, `ErrIO`, `ErrUnsupported`, `ErrPlan`,
`ErrInternal`), `Input` (the position of the input), and for a limit `Status`, `Limit` and `Actual`. `Name()` is the
stable name listed in [options](?c=options).

## Limits

Limits are in the options text (`limit.pages=500`), as `[kind, value]` pairs in `Config.Limits`, or for the process in
`EMON_LIMIT_*`. **A conversion that sets limits runs alone in the process**: Go has no goroutine-local state, so limits are
process-wide and such a conversion holds a lock. Conversions that set none run concurrently. `parallel=N` (or
`Config.Parallel`) spreads one conversion over N goroutines; the Model is the serial run's bytes.

## Scans: pdfium and OCR adapters

A page is drawn by a `port.Renderer` and read by an `emon.Ocr`, both fields of `Config`. With neither, those requests are
answered `unsupported` and the text layer stands alone.

- **pdfium**: package `github.com/3sln/emon/go/pdfium`, loaded at run time with `dlopen` (cgo to build, no header or
  `-lpdfium`). `pdfium.Open(dir)` looks in `dir`, `$EMON_PDFIUM_LIB` and the system's search; failure is
  `*pdfium.Unavailable`. pdfium is not thread-safe, so renders happen one at a time.
- **OCR engines are registered adapters.** `emon.NewEngines()` is the registry and itself the `Ocr` port.
  `engines.Defaults(options)` loads every `libemon_ocr_*` of `$EMON_ADAPTER_DIR` or `lib/emon/adapters` beside the program;
  `engines.Load(library, config, packsDir)` registers one library; `engines.Add(adapter)` an in-process `emon.Adapter`.
  `engines.SetTessdata(dir)` names the Tesseract models (else `$EMON_TESSDATA`, `$TESSDATA_PREFIX`). Registration errors
  have names (`adapter-caps-beyond-engine`, `adapter-remote-refused`, ...); an adapter that cannot read leaves the page
  unread, never blank.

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

The adapter libraries ship in the [C archive](?c=hosts/c); pdfium builds are at
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (tested with `chromium/8076`). See
[OCR](?c=ocr) for engines and languages.

**Async and remote adapters.** An `emon.AsyncAdapter` (`Start(ctx, req, bitmaps, keepBinary)` returns a channel) is
registered with `engines.AddAsync`; `engines.SetTimeout(d)` bounds it (default 60 s). A remote adapter (flag
`emon.AdapterRemote`) is app code, registered only after `engines.AllowRemote(true)`; a transcript records its identity, so
a replay needs no network. The worked example is
[docs/snippets/go/remote.go](https://github.com/3sln/emon/blob/main/docs/snippets/go/remote.go).

## Platform caveats

- **macOS (Apple silicon): a program that imports `adapterlib` is killed at launch** (exit 137) unless built with
  `-ldflags=-w` or re-signed ad hoc with `codesign -s - -f ./yourbinary`. The Go linker rewrites the cgo binary the system
  linker signed; `-w` leaves out DWARF so nothing is rewritten.
- `adapterlib` needs cgo (macOS and Linux). The root package stays pure Go, so `CGO_ENABLED=0` and cross-compiles work;
  with `CGO_ENABLED=0` the `pdfium` package compiles and `Open` returns `*pdfium.Unavailable`.
- Go links no Tesseract and has no build tag. JBIG2 and JPEG 2000 are not decoded (`Config.PdfCodecs` is the hook).
- Model packs download with `net/http` and are verified by SHA-256; `engines.Packs().SetMirrors(list, replace)` and
  `SetFetcher(f)` override the defaults, and `engines.EngineReady("tesseract")` is the "OCR ready" signal.

## Full reference

The full API index is in [docs/hosts/go.md](https://github.com/3sln/emon/blob/main/docs/hosts/go.md). Other hosts:
[hosts](?c=hosts).

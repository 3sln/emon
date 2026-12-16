---
title: C#
summary: The NuGet package Emon for .NET 8+; no dependency for born-digital PDFs, pdfium and OCR adapters through P/Invoke.
tags: [hosts, csharp]
slug: hosts/csharp
---

# emon for C#

The NuGet package [`Emon`](https://www.nuget.org/packages/Emon), namespace `emon.Api`. **.NET 8 or newer.** The package
has no dependency; it converts born-digital PDFs on its own.

```sh
dotnet add package Emon --version 0.0.0-dev
```

## First conversion

```csharp
using System.Collections.Generic;
using System.IO;

var engine = new emon.Api.Engine(emon.Api.Options.Config.Defaults());
var inputs = new List<emon.Api.Input> { emon.Api.Input.Bytes(File.ReadAllBytes("report.pdf")) };
var model = engine.Convert(inputs, emon.Api.Options.Defaults());
File.WriteAllText("report.html", model.ToHtml(new emon.Api.Options.Html()));
```

One `Engine` serves any number of conversions on any number of threads; `Convert` takes a list of inputs and `Options`
and gives a `Model`; `ToHtml` and `ToJson` write it. The `using` lines are there because the checked project has
`ImplicitUsings` off.

## The shape of the API

| You | C# |
|---|---|
| say what to do | `Options` (`Options.Defaults()`: properties such as `Ocr`, `Assets`, `Furniture`) and `Options.Config` (`Config.Defaults()`: `Renderer`, `Ocr`, `Limits`, `ChunkSize`, `Parallel`); or one `key=value` text through `Options.Parse(text)`, whose `Parsed` has `.Options` and `.Config` ([options](?c=options)) |
| give a document | `Input.Bytes(byte[])` or `ReadOnlyMemory<byte>`, `Input.Seekable(Stream)` (read lazily), `Input.Spooled(Stream, max)`, `Input.Of(IByteSource)`, then `.WithPassword(byte[])`. Several inputs make one document |
| convert | `Engine.Convert(List<Input>, Options)`; `ConvertStats` adds `RunStats`; `Intake` is stage 0 alone; `Record` and `Replay` keep and re-run a transcript |
| read the result | `Model.Root()`, `Find(Model.Kind.Named("heading"))`, `Pages()`, `Furniture()`, `Dropped()`, `Assets()`; a `Node` has `Kind()`, `Text()`, `Children()`, `Regions()`, `Conf()`, `Attr(name)`, `Parent()` ([model](?c=model)) |
| write the result | `Model.ToHtml(Options.Html)`, `ToJson(Options.Json)`, `Serialize(Options.Output)`; `Model.Evidence()` with `KeepEvidence` |
| route on a failure | `catch (EmonError e)`: `e.Name()` |

Coordinates are integers in centipoints (1/100 point), top-left origin; the JSON and HTML write points. The library never
opens a path or touches the network.

## A tour

```csharp
using System;
using System.Collections.Generic;
using System.IO;
using emon.Api;

// One text says what to do, limits included (docs/options.md).
var parsed = Options.Parse("ocr=never\nlimit.pages=500");
var engine = new Engine(parsed.Config);
var inputs = new List<Input> { Input.Bytes(File.ReadAllBytes("report.pdf")) };

// An input is a byte source. A seekable Stream is read lazily, a chunk at a time, only where the engine looks.
// Stage 0 alone is cheap: format, version, pages, encryption.
var lazy = Input.Seekable(File.OpenRead("report.pdf"));
foreach (var intake in engine.Intake(new List<Input> { lazy }))
{
    Console.WriteLine(intake.Line());
}

try
{
    var model = engine.Convert(inputs, parsed.Options);
    // Walk the Model: every heading, with its page.
    foreach (var h in model.Find(Model.Kind.Named("heading")))
    {
        var regions = h.Regions();
        Console.WriteLine("page " + (regions.Count > 0 ? regions[0].Page : 0) + ": " + h.Text());
    }
    Console.WriteLine(model.Pages().Count + " pages, " + model.NodeCount() + " nodes, " + model.Dropped().Count + " dropped");
}
catch (EmonError e)
{
    // e.Name() is the stable name to route on: "password-required", "pages", "bad-xref", ...
    Console.Error.WriteLine(e.Name() + ": " + e.Message);
    Environment.Exit(1);
}
```

## Errors and limits

`EmonError` is an `Exception` with `Kind` (`NoInput`, `Limit`, `PasswordRequired`, `PasswordIncorrect`,
`EncryptionUnsupported`, `UnsupportedFormat`, `Damaged`, `SourceChanged`, `Io`, `Unsupported`, `Plan`, `Internal`), `Input`
(the position of the input), and for a limit `Status`, `Limit` and `Actual`. `Name()` is the stable name listed in
[options](?c=options).

Limits are in the options text (`limit.pages=500`), as `[kind, value]` pairs in `Config.Limits`, or for the process in
`EMON_LIMIT_*`. **A conversion that sets limits runs alone in the process** (limits are process-wide); conversions that
set none run concurrently. `parallel=N` (or `Config.Parallel`) spreads one conversion over N threads.

## Scans: pdfium and OCR adapters

A page is drawn by a renderer and read by an `IOcr`, both fields of `Options.Config`. With neither, those requests are
answered `unsupported` and the text layer stands alone. The adapters in `emon.Ffi` load native libraries at run time
(P/Invoke), so nothing is linked and a missing library is an `emon.Ffi.Unavailable` when you open it. Both are
**provisional**: shipped and tested, outside the API freeze.

- `Pdfium.Open(libDirOrFile)`: `null` looks in `$EMON_PDFIUM_LIB` (a directory or a file), then the system's search.
  pdfium is not thread-safe: renders happen one at a time, behind one lock.
- `new emon.Api.OcrEngines()` is the engine registry and itself the `IOcr` port. `engines.Defaults(options)` loads every
  `libemon_ocr_*` of `$EMON_ADAPTER_DIR` or `lib/emon/adapters` beside the application; `engines.Load(library, config,
  packsDir)` registers one library; `engines.Add(adapter)` an in-process `emon.Api.IAdapter`. `SetTessdata(dir)` names
  the Tesseract models (else `$EMON_TESSDATA`, `$TESSDATA_PREFIX`); `Notes()` says why requests were left unread;
  `Dispose()` ends them. Registration errors have names (`adapter-caps-beyond-engine`, `adapter-remote-refused`, ...).

```csharp
using System.Collections.Generic;
using System.IO;

var config = emon.Api.Options.Config.Defaults();
config.Renderer = emon.Ffi.Pdfium.Open(null); // the library: $EMON_PDFIUM_LIB, then the system's search
using var engines = new emon.Api.OcrEngines();   // OCR engines are registered adapters, never wired in
engines.Defaults(emon.Api.Options.Defaults());   // lib/emon/adapters beside the application, or $EMON_ADAPTER_DIR
config.Ocr = engines;
var engine = new emon.Api.Engine(config);
var inputs = new List<emon.Api.Input> { emon.Api.Input.Bytes(File.ReadAllBytes("scan.pdf")) };
var model = engine.Convert(inputs, emon.Api.Options.Defaults());
File.WriteAllText("scan.html", model.ToHtml(new emon.Api.Options.Html()));
```

C# P/Invokes no `libtesseract`: it loads `libemon_ocr_tesseract` (from the [C archive](?c=hosts/c)) like every other host.
pdfium builds are at [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (tested with
`chromium/8076`). See [OCR](?c=ocr) for engines and languages.

**Async and remote adapters.** An `emon.Api.IAsyncAdapter` (`StartAsync(req, bitmaps, keepBinary, ct)` returns a
`Task<Reading>`) is registered with `engines.AddAsync`; `engines.SetTimeout(ms)` bounds it (default 60 s) and cancels the
`CancellationToken`. A remote adapter (flag `IAdapter.Remote`) is app code, registered only after
`engines.AllowRemote(true)`; a replay of its transcript needs no network. The worked example is
[docs/snippets/csharp/Remote.cs](https://github.com/3sln/emon/blob/main/docs/snippets/csharp/Remote.cs).

## Platform caveats

- Kin's stages recurse deeply, so the Engine runs a conversion on a thread with a 1 GiB stack (it starts one itself
  unless you are already on such a thread).
- The namespace `emon` (not `emon.Api`) holds generated stages; most of it is listed as accidental and may change in any
  release.
- JBIG2 and JPEG 2000 are not decoded.
- Model packs download with `System.Net.Http` and are verified by SHA-256; `engines.Packs.SetMirrors(list, replace)` and
  `SetFetcher(f)` override the defaults, and `engines.EngineReady("tesseract")` is the "OCR ready" signal.

## Full reference

The full API index is in [docs/hosts/csharp.md](https://github.com/3sln/emon/blob/main/docs/hosts/csharp.md). Other
hosts: [hosts](?c=hosts).

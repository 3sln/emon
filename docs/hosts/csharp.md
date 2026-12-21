# emon for C#

The NuGet package [`Emon`](https://www.nuget.org/packages/Emon), namespace `emon.Api`. **.NET 8 or newer.** The package has no
dependency; it converts born-digital PDFs on its own. Install with `dotnet add package Emon`.

## First conversion

<!-- snippet: docs/snippets/csharp/Quickstart.cs -->
```csharp
using System.Collections.Generic;
using System.IO;

var engine = new emon.Api.Engine(emon.Api.Options.Config.Defaults());
var inputs = new List<emon.Api.Input> { emon.Api.Input.Bytes(File.ReadAllBytes("report.pdf")) };
var model = engine.Convert(inputs, emon.Api.Options.Defaults());
File.WriteAllText("report.html", model.ToHtml(new emon.Api.Options.Html()));
```

`new emon.Api.Engine(Config.Defaults())` is made once and reused (one Engine serves any number of conversions on any number of
threads); `Convert` takes a list of inputs and `Options` and gives a `Model`; `ToHtml` and `ToJson` write it. This program is
built and run against the built package by `bb package --check`, as a project with `ImplicitUsings` off (hence the
`using` lines).

## The shape of the API

| You | C# |
|---|---|
| say what to do | `Options` (`Options.Defaults()`: properties such as `Ocr`, `Assets`, `Furniture`) and `Options.Config` (`Config.Defaults()`: `Renderer`, `Ocr`, `Limits`, `ChunkSize`, `Parallel`); or one `key=value` text through `Options.Parse(text)`, whose `Parsed` has `.Options` and `.Config` ([docs/options.md](../options.md)) |
| give a document | `Input`: `Input.Bytes(byte[])` or `ReadOnlyMemory<byte>`, `Input.Seekable(Stream)` (read lazily), `Input.Spooled(Stream, max)` (a forward-only stream, read into memory up to `max`), `Input.Of(IByteSource)`, then `.WithPassword(byte[])`. Several inputs make one document |
| convert | `Engine.Convert(List<Input>, Options)`; `ConvertStats` also gives the `RunStats`; `Intake` is stage 0 alone (format, version, page count, encryption); `Record` and `Replay` keep and re-run a transcript of the port answers |
| read the result | `Model.Root()`, `Find(Model.Kind.Named("heading"))`, `Pages()`, `Furniture()`, `Dropped()`, `Assets()`; a `Node` has `Kind()`, `Text()`, `Children()`, `Inlines()`, `Regions()`, `Sources()`, `Conf()`, `Flags()`, `Attr(name)`, `Parent()` |
| write the result | `Model.ToHtml(Options.Html)`, `ToJson(Options.Json)`, `Serialize(Options.Output)`; `Model.Evidence()` with `KeepEvidence` |
| route on a failure | `catch (EmonError e)`: `e.Name()` |

Coordinates in `Model.Region` and `Model.Page` are integers in centipoints (1/100 point), top-left origin; the JSON and the
HTML write points. The library never opens a path or touches the network. Kin's stages recurse deeply, so the Engine runs a
conversion on a thread with a 1 GiB stack (it starts one itself unless you are already on a thread of your own that big).

## A tour

<!-- snippet: docs/snippets/csharp/Tour.cs -->
```csharp
using System;
using System.Collections.Generic;
using System.IO;
using emon.Api;

// One text says what to do, limits included (docs/options.md).
var parsed = Options.Parse("ocr=0\nlimit.pages=500");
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

`EmonError` is an `Exception` with `Kind` (`NoInput`, `Limit`, `PasswordRequired`, `PasswordIncorrect`,
`EncryptionUnsupported`, `UnsupportedFormat`, `Damaged`, `SourceChanged`, `Io`, `Unsupported`, `Plan`, `Internal`), `Input` (the
position of the input in the list), and for a limit `Status` (its name), `Limit` and `Actual`. `Name()` is the stable name of
[docs/options.md](../options.md#errors). Limits are in the options text (`limit.pages=500`) or, as `[kind, value]` pairs, in
`Config.Limits`. **A conversion that sets limits runs alone in the process** (the limits are process-wide); conversions that set
none run concurrently.

## Pages that need drawing and reading: pdfium and Tesseract

A page is drawn by a renderer and read by an `IOcr`; both are fields of `Options.Config` (`Renderer`, `Ocr`). With neither, a
request for them is answered `unsupported` and the text layer stands alone, so a born-digital PDF needs neither. The adapters in
`emon.Ffi` load the native libraries at run time (P/Invoke), so nothing is linked and a missing library is an
`emon.Ffi.Unavailable` when you open it, not a failed render later.

- `Pdfium.Open(libDirOrFile)`: `null` looks in `$EMON_PDFIUM_LIB` (a directory or a file), then the system's search.
- `new emon.Api.OcrEngines()` is the **engine registry** (D925), the same model as every host's and the C ABI's (`emon_adapter.h`), and itself the `IOcr` port (`config.Ocr = engines`):
  `engines.Defaults(options)` loads every `libemon_ocr_*` of `$EMON_ADAPTER_DIR`, or of `lib/emon/adapters` beside the application, and **does not load Tesseract's when the
  selected engine does not use it** (PP-OCR alone); `engines.Load(library, config, packsDir)` registers one library by path, `engines.Add(adapter)` an in-process
  `emon.Api.IAdapter`. Every registration is held to kin's engine table and refused by name (`adapter-caps-beyond-engine`, `adapter-remote-refused`, ...); a request goes to
  the adapter registered for the engine it names; an adapter that cannot read leaves the page unread, never blank; an answer is held to what the adapter registered
  (`ocr-adapter-invalid`). `SetTessdata(dir)` names the Tesseract models (else `$EMON_TESSDATA`, `$TESSDATA_PREFIX`); `Describe()` lists the adapters; `Notes()` says why requests
  were left unread; `Dispose()` ends them. C# links no Tesseract and P/Invokes no `libtesseract`: it loads `libemon_ocr_tesseract` like every other host.

Both are **provisional**: shipped and tested, outside the freeze of `api/surface.edn`. This program converts a scan with both. It
is built against the built package by `bb package --check`, and on a machine that has pdfium and the Tesseract adapter library installed (`$EMON_ADAPTER_DIR`) also run (it
prints a NOTE and skips that on one that does not, as a CI runner does):

<!-- snippet: docs/snippets/csharp/Native.cs -->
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

**Async and remote adapters (D935).** An adapter that answers later is an `emon.Api.IAsyncAdapter` (`StartAsync(req, bitmaps, keepBinary, ct)` returns a `Task<Reading>`),
registered with `engines.AddAsync(adapter)`; it goes through the same registry rules as any adapter. `engines.SetTimeout(ms)` is kin's `ocr.timeout-ms` (default 60 s): when it
runs out, or on `engines.Cancel()` or `Dispose()`, the registry cancels the `CancellationToken` (pass it to `HttpClient`), the page is unread and `engines.Notes()` says
`failed timeout` or `failed cancelled`. A **remote** adapter (flag `IAdapter.Remote`: the pixels leave the device) is app code: emon does no HTTP, and registers it only after
`engines.AllowRemote(true)`. The transcript records its identity (`Info().Producer`, `Observed`) and a replay never calls it, so a replay needs no network. `Readings.Lines`,
`Readings.Caps` and `Readings.Bitmap` build and read the records for an adapter that is app code. This program registers a remote adapter that calls a fake OCR service on the
loopback (`bb package --check` runs it), records a conversion and replays it with the service stopped:

<!-- snippet: docs/snippets/csharp/Remote.cs -->
```csharp
using System;
using System.Collections.Generic;
using System.Net;
using System.Net.Http;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using emon.Api;

// a fake OCR service on the loopback, standing in for the cloud
int free;
using (var probe = new TcpListener(IPAddress.Loopback, 0)) { probe.Start(); free = ((IPEndPoint) probe.LocalEndpoint).Port; probe.Stop(); }
var service = new HttpListener();
service.Prefixes.Add($"http://127.0.0.1:{free}/ocr/");
service.Start();
_ = Task.Run(() => {
    try {
        while (true) {
            var ctx = service.GetContext();
            byte[] body = Encoding.UTF8.GetBytes("Hello,2,4,20,8,900;remote,24,4,20,8,880"); // text,x,y,w,h,conf; between words
            ctx.Response.OutputStream.Write(body, 0, body.Length);
            ctx.Response.Close();
        }
    } catch (Exception) { /* the listener was stopped */ }
});

using var engines = new OcrEngines();
engines.AllowRemote(true);  // pixels leave the device: the app says so first
engines.SetTimeout(10000);  // kin's ocr.timeout-ms
engines.AddAsync(new CloudOcr($"http://127.0.0.1:{free}/ocr/"));
var config = Options.Config.Defaults();
config.Ocr = engines;
byte[] page = Convert.FromBase64String("iVBORw0KGgoAAAANSUhEUgAAADAAAAAkCAAAAADqLubWAAAAHElEQVR42mP4TyJgGNUwqmFUw6iGUQ2jGoaGBgCg6bmb04n7TwAAAABJRU5ErkJggg==");
var read = new Engine(config).Record(new List<Input> { Input.Bytes(page) }, Options.Defaults());
if (!read.Model.ToJson(new Options.Json()).Contains("Hello remote")) throw new InvalidOperationException("the service was not read");

// the transcript names the service; a replay needs no adapter and no network
service.Stop();
var replayed = new Engine(Options.Config.Defaults()).Replay(new List<Input> { Input.Bytes(page) }, Options.Defaults(), read.Transcript);
if (replayed.ToJson(new Options.Json()) != read.Model.ToJson(new Options.Json())) throw new InvalidOperationException("the replay differs");
Console.WriteLine($"read by {read.Transcript.Producer.Count} producer pairs and replayed with the service down");

/// <summary>A remote adapter: app code that posts the pixels to a service and reads its words back. emon does no HTTP of its own.</summary>
sealed class CloudOcr : IAsyncAdapter {
    readonly HttpClient client = new HttpClient();
    readonly string url;
    public CloudOcr(string url) { this.url = url; }

    public AdapterInfo Info() {
        var i = new AdapterInfo {
            Name = "tesseract", Engine = 1, // answers as the Tesseract role of kin's engine table
            Caps = Readings.Caps(),         // what its answers declare: an answer is held to it
            Flags = IAdapter.Remote | IAdapter.Threadsafe,
            Observed = "cloud-ocr 2.1",     // the transcript records who read the page, so a replay is the same bytes with no network
        };
        i.Producer.Add(new[] { "engine", "cloud-ocr" });
        i.Producer.Add(new[] { "service", "cloud-ocr 2.1" });
        return i;
    }

    // ct is cancelled at the timeout (engines.SetTimeout) or on Cancel(), and so is the HTTP call.
    public async Task<Reading> StartAsync(emon.Planrun.Request req, Dictionary<int, emon.Port.Bitmap> bitmaps, bool keepBinary, CancellationToken ct) {
        emon.Port.Bitmap img = Readings.Bitmap(req, bitmaps);
        var content = new ByteArrayContent(img.D);
        content.Headers.Add("X-Width", img.W.ToString());
        content.Headers.Add("X-Height", img.H.ToString());
        HttpResponseMessage resp;
        try { resp = await client.PostAsync(url, content, ct); }
        catch (HttpRequestException) { return new Reading { Status = IAdapter.Failed, Reason = "remote-unreachable" }; } // unread, never blank
        if (!resp.IsSuccessStatusCode) return new Reading { Status = IAdapter.Failed, Reason = "remote-status-" + (int) resp.StatusCode };
        var line = new List<ReadWord>();
        foreach (string w in (await resp.Content.ReadAsStringAsync(ct)).Split(';')) {
            string[] f = w.Split(',');
            line.Add(new ReadWord(f[0], int.Parse(f[1]), int.Parse(f[2]), int.Parse(f[3]), int.Parse(f[4]), int.Parse(f[5])));
        }
        return Readings.Lines(req, new[] { (IReadOnlyList<ReadWord>) line });
    }

    public void Dispose() { client.Dispose(); }
}
```

pdfium builds are at [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (emon is tested with
`chromium/8076`); Tesseract and Leptonica come from your package manager, with the `eng` and `osd` models. To bring your own
engine, implement `emon.RenderPort.IRenderer` (RGB bitmaps) or `emon.Api.IOcr` (its answers are the flat records of
`emon.ocrport`; prefer the adapter). JBIG2 and JPEG 2000 images are not decoded: `Config.PdfCodecs` is the hook, and nothing
ships to fill it.

## Notes

- Limits can also be set for the process with `EMON_LIMIT_*` ([docs/options.md](../options.md#limits)); a value in `Config` or in
  the options text beats it.
- `parallel=N` (or `Config.Parallel`) spreads the work of one conversion over N threads of emon's own; the Model is the serial
  run's bytes.
- pdfium is not thread-safe: renders happen one at a time, behind one lock.
- The namespace `emon` (not `emon.Api`) holds the generated stages and the plan/fulfil machinery. `api/surface.edn` lists most of
  it as accidental, and it may change in any release.

## Self-hosting packs and showing their status (DEVLOG D933)

A pack is a few model files (an engine's models; `tess-fast-eng` is `eng.traineddata`). Each file has a plain name, a SHA-256 and a size, and **whatever comes back from any source is verified against that SHA-256 and size before it is used**.

**Where the files are.** The library asks, in this order: the content-addressed mirror `https://emon-packs.3sln.com/sha256/<hex>`, then the GitHub `packs` release asset `https://github.com/3sln/emon/releases/download/packs/<id>@<rev>-<file>` (the fallback; release assets are not a CDN), then your own mirrors. The request your hook gets names, for each file of the pack, its name, SHA-256 (lower-case hex), size and these URLs in order.

**To host the files yourself:** download them from the GitHub `packs` release, serve them from your server or CDN under `/sha256/<hex>` (or any layout you like), then either add the base URL (or a template with `{sha}`, `{id}`, `{rev}`, `{file}`) as a mirror, so the default loader tries it after the defaults (or instead of them), or answer the hook yourself with bytes or a path (your own download, your own assets), or `fetch`.

**The default loader** (the turnkey layer; the core library has no HTTP client) downloads with `System.Net.Http`, tries the URLs in order, verifies, writes atomically into the pack store (`$EMON_PACK_CACHE`, else the user cache directory) as `<id>@<rev>/<file>`, and, once a new revision of a pack is whole and verified, deletes that pack's older revisions (a failed or partial download deletes nothing). Two conversions that need the same pack download it once, and every step is on the pack events. **To override it:** Set your own with `engines.Packs.SetFetcher(f)` (or build one over your own `HttpClient`: `new PackDownloader(packs, client).Fetch`); `Packs.SetMirrors(list, replace)` adds mirrors or replaces the defaults (`$EMON_PACKS_URL` is a comma list that replaces).

**Status.** Each pack is `missing`, `queued`, `downloading` (bytes done of total, from which mirror), `verifying`, `ready` (at its revision) or `failed` (why, and whether the next request tries again), for the library's downloads, your `ensure` and the bytes or path your hook provides alike. `Packs.Status()` and `Status(id)` are snapshots, the `StatusChanged` event and `await foreach (var st in Packs.WatchStatus(ct))` the subscription, `Summary()` has `Busy`, `ActiveDownloads` and `Progress`; `engines.EngineReady("tesseract")` is the "OCR ready" signal.

<!-- unverified: shown for shape; each host's pack tests run these calls (D933) -->
```csharp
var engines = new OcrEngines();
engines.Packs.SetMirrors(new[] { "https://packs.example.com" }, false); // https://packs.example.com/sha256/<hex>, after the defaults
engines.Packs.OnPackNeeded(r => {
    foreach (var f in r.Files) Console.WriteLine($"{f.Name} {f.Sha256} {f.Bytes} {string.Join(" ", f.Urls)}"); // best first
    return PackDecision.ProvidePath("/srv/packs/" + r.Pack); // or PackDecision.Fetch()
});
engines.Packs.StatusChanged += st => Console.WriteLine($"{st.Id} {st.State} {st.Done}/{st.Total} {st.Mirror}");
```

<!-- bb docs:begin api-index -->
<details><summary>The public API of the csharp host: 581 entries, and 13 provisional (generated from <code>api/surface.edn</code>)</summary>

Frozen: `bb api-diff` fails on a removal or a change (DEVLOG D527). One row per name; members are `Owner.member` or `Owner#member` or `Owner::member`.

| Name | Signature |
|---|---|
| `emon.Api.AdapterInfo` | `sealed class` |
| `emon.Api.AdapterInfo.Caps` | `int` |
| `emon.Api.AdapterInfo.Config` | `string` |
| `emon.Api.AdapterInfo.Engine` | `int` |
| `emon.Api.AdapterInfo.Flags` | `int` |
| `emon.Api.AdapterInfo.Measured` | `int` |
| `emon.Api.AdapterInfo.Name` | `string` |
| `emon.Api.AdapterInfo.Needs` | `int` |
| `emon.Api.AdapterInfo.Observed` | `string` |
| `emon.Api.AdapterInfo.Producer` | `List<string[]>` |
| `emon.Api.Asset` | `sealed class` |
| `emon.Api.Asset#Bytes()` | `byte[]` |
| `emon.Api.Asset#Dpi()` | `int` |
| `emon.Api.Asset#Flags()` | `List<string>` |
| `emon.Api.Asset#From()` | `string` |
| `emon.Api.Asset#Height()` | `int` |
| `emon.Api.Asset#Id()` | `int` |
| `emon.Api.Asset#MediaType()` | `string` |
| `emon.Api.Asset#Name()` | `string` |
| `emon.Api.Asset#Object()` | `int` |
| `emon.Api.Asset#Origin()` | `string` |
| `emon.Api.Asset#Sha256()` | `string` |
| `emon.Api.Asset#ToString()` | `override string` |
| `emon.Api.Asset#Uses()` | `List<Model.AssetUse>` |
| `emon.Api.Asset#Width()` | `int` |
| `emon.Api.EmonError` | `sealed class : System.Exception` |
| `emon.Api.EmonError#FromPlan(emon.Planrun.PlanError)` | `static EmonError` |
| `emon.Api.EmonError#Name()` | `string` |
| `emon.Api.EmonError.Actual` | `readonly long` |
| `emon.Api.EmonError.ErrorKind` | `enum` |
| `emon.Api.EmonError.ErrorKind.Damaged` | `const` |
| `emon.Api.EmonError.ErrorKind.EncryptionUnsupported` | `const` |
| `emon.Api.EmonError.ErrorKind.Internal` | `const` |
| `emon.Api.EmonError.ErrorKind.Io` | `const` |
| `emon.Api.EmonError.ErrorKind.Limit` | `const` |
| `emon.Api.EmonError.ErrorKind.NoInput` | `const` |
| `emon.Api.EmonError.ErrorKind.PasswordIncorrect` | `const` |
| `emon.Api.EmonError.ErrorKind.PasswordRequired` | `const` |
| `emon.Api.EmonError.ErrorKind.Plan` | `const` |
| `emon.Api.EmonError.ErrorKind.SourceChanged` | `const` |
| `emon.Api.EmonError.ErrorKind.Unsupported` | `const` |
| `emon.Api.EmonError.ErrorKind.UnsupportedFormat` | `const` |
| `emon.Api.EmonError.Input` | `readonly int` |
| `emon.Api.EmonError.Kind` | `readonly ErrorKind` |
| `emon.Api.EmonError.Limit` | `readonly long` |
| `emon.Api.EmonError.Message` | `override string { get; }` |
| `emon.Api.EmonError.Msg` | `readonly string` |
| `emon.Api.EmonError.Plan` | `readonly emon.Planrun.PlanError` |
| `emon.Api.EmonError.Status` | `readonly string` |
| `emon.Api.Engine` | `sealed class` |
| `emon.Api.Engine#.ctor(Options.Config)` | `ctor` |
| `emon.Api.Engine#Convert(List<Input>,Options)` | `Model` |
| `emon.Api.Engine#ConvertStats(List<Input>,Options)` | `Converted` |
| `emon.Api.Engine#Intake(List<Input>)` | `List<Intake>` |
| `emon.Api.Engine#Kinds()` | `static Dictionary<string,Model.Kind>` |
| `emon.Api.Engine#Record(List<Input>,Options)` | `Converted` |
| `emon.Api.Engine#Replay(List<Input>,Options,emon.Planrun.Transcript)` | `Model` |
| `emon.Api.Engine#Resolve(Input,Options,string,string)` | `Interpretation.Resolution` |
| `emon.Api.Engine.Converted` | `sealed class` |
| `emon.Api.Engine.Converted.Model` | `readonly Model` |
| `emon.Api.Engine.Converted.Stats` | `readonly RunStats` |
| `emon.Api.Engine.Converted.Transcript` | `readonly emon.Planrun.Transcript` |
| `emon.Api.IAdapter` | `interface : IAdapterBase` |
| `emon.Api.IAdapter#Read(emon.Planrun.Request,Dictionary<int,emon.Port.Bitmap>,bool)` | `Reading` |
| `emon.Api.IAdapter.Async` | `const int = 1` |
| `emon.Api.IAdapter.Failed` | `const int` |
| `emon.Api.IAdapter.Ok` | `const int = 0` |
| `emon.Api.IAdapter.Remote` | `const int` |
| `emon.Api.IAdapter.Threadsafe` | `const int` |
| `emon.Api.IAdapter.Unsupported` | `const int` |
| `emon.Api.IAdapterBase` | `interface : IDisposable` |
| `emon.Api.IAdapterBase#Info()` | `AdapterInfo` |
| `emon.Api.IAsyncAdapter` | `interface : IAdapterBase` |
| `emon.Api.IAsyncAdapter#StartAsync(emon.Planrun.Request,Dictionary<int,emon.Port.Bitmap>,bool,CancellationToken)` | `Task<Reading>` |
| `emon.Api.IByteSource` | `interface : emon.RenderPort.ISource` |
| `emon.Api.IByteSource#AsSlice()` | `byte[]` |
| `emon.Api.IByteSource#CopyOf(byte[])` | `static IByteSource` |
| `emon.Api.IByteSource#Of(System.IO.Stream)` | `static IByteSource` |
| `emon.Api.IByteSource#Of(System.ReadOnlyMemory<byte>)` | `static IByteSource` |
| `emon.Api.IByteSource#Of(byte[])` | `static IByteSource` |
| `emon.Api.IByteSource#Spool(System.IO.Stream,long)` | `static IByteSource` |
| `emon.Api.IOcr` | `interface` |
| `emon.Api.IOcr#Fulfil(emon.Planrun.Request,System.Collections.Generic.Dictionary<int,emon.Port.Bitmap>,bool)` | `emon.Planrun.Answer` |
| `emon.Api.IOcr#Producer()` | `System.Collections.Generic.List<string[]>` |
| `emon.Api.ImgDec` | `static partial class` |
| `emon.Api.ImgDec#Decode(IByteSource,int)` | `static Decoded` |
| `emon.Api.ImgDec.Decoded` | `sealed class` |
| `emon.Api.ImgDec.Decoded.Bilevel` | `bool` |
| `emon.Api.ImgDec.Decoded.Ch` | `int` |
| `emon.Api.ImgDec.Decoded.Dpi100` | `int` |
| `emon.Api.ImgDec.Decoded.Frames` | `int` |
| `emon.Api.ImgDec.Decoded.H` | `int` |
| `emon.Api.ImgDec.Decoded.Pixels` | `byte[]` |
| `emon.Api.ImgDec.Decoded.W` | `int` |
| `emon.Api.ImgDec.Fail` | `sealed class : Exception` |
| `emon.Api.ImgDec.Fail#.ctor(int,string)` | `ctor` |
| `emon.Api.ImgDec.Fail#.ctor(int,string,long)` | `ctor` |
| `emon.Api.ImgDec.Fail.Kind` | `readonly int` |
| `emon.Api.ImgDec.Fail.Pixels` | `readonly long` |
| `emon.Api.ImgDec.Failed` | `const int = 0` |
| `emon.Api.ImgDec.Limit` | `const int` |
| `emon.Api.ImgDec.PdfPix` | `sealed class` |
| `emon.Api.ImgDec.PdfPix#.ctor(int,int,int,byte[],bool)` | `ctor` |
| `emon.Api.ImgDec.PdfPix.Bilevel` | `bool` |
| `emon.Api.ImgDec.PdfPix.Ch` | `int` |
| `emon.Api.ImgDec.PdfPix.H` | `int` |
| `emon.Api.ImgDec.PdfPix.Px` | `byte[]` |
| `emon.Api.ImgDec.PdfPix.W` | `int` |
| `emon.Api.ImgDec.Unsupported` | `const int` |
| `emon.Api.Input` | `sealed class` |
| `emon.Api.Input#Bytes(System.ReadOnlyMemory<byte>)` | `static Input` |
| `emon.Api.Input#Bytes(byte[])` | `static Input` |
| `emon.Api.Input#Images(Input[])` | `static Input` |
| `emon.Api.Input#Of(IByteSource)` | `static Input` |
| `emon.Api.Input#Seekable(System.IO.Stream)` | `static Input` |
| `emon.Api.Input#Spooled(System.IO.Stream,long)` | `static Input` |
| `emon.Api.Input#ToString()` | `override string` |
| `emon.Api.Input#WithPassword(byte[])` | `Input` |
| `emon.Api.Input.Password` | `readonly byte[]` |
| `emon.Api.Input.Source` | `readonly IByteSource` |
| `emon.Api.Intake` | `sealed class` |
| `emon.Api.Intake#Line()` | `string` |
| `emon.Api.Intake.Bytes` | `readonly long` |
| `emon.Api.Intake.Encrypted` | `readonly bool` |
| `emon.Api.Intake.Format` | `readonly string` |
| `emon.Api.Intake.Pages` | `readonly int` |
| `emon.Api.Intake.VersionMajor` | `readonly int` |
| `emon.Api.Intake.VersionMinor` | `readonly int` |
| `emon.Api.Interpretation` | `static class` |
| `emon.Api.Interpretation#InterpretOcr(IReadOnlyList<Observation>,string,string,PurchaseReread?)` | `static Result` |
| `emon.Api.Interpretation#Observation(string,int,int,int,int,int,int,int,int,bool)` | `sealed record` |
| `emon.Api.Interpretation#PurchaseReread(int,int,int,IReadOnlyList<Observation>)` | `sealed record` |
| `emon.Api.Interpretation#Resolution(Model,string)` | `sealed record` |
| `emon.Api.Interpretation#Result(string,bool,int[],int[])` | `sealed record` |
| `emon.Api.LabelScorer` | `sealed class` |
| `emon.Api.LabelScorer#.ctor(int,byte[],double[],double[])` | `ctor` |
| `emon.Api.LabelScorer#Cosine(int[],int[])` | `static double` |
| `emon.Api.LabelScorer#Vectors(string?,bool)` | `int[]` |
| `emon.Api.LabelScorer.Dimensions` | `int` |
| `emon.Api.LabelScorer.Q30` | `const double = 1073741824.0` |
| `emon.Api.Mark` | `readonly struct` |
| `emon.Api.Mark#.ctor(int,int,int,string,string,double?)` | `ctor` |
| `emon.Api.Mark#.ctor(int,int,int,string,string,double?,string?)` | `ctor` |
| `emon.Api.Mark.Confidence` | `readonly double?` |
| `emon.Api.Mark.Length` | `readonly int` |
| `emon.Api.Mark.NodeId` | `readonly int` |
| `emon.Api.Mark.Source` | `readonly string` |
| `emon.Api.Mark.Start` | `readonly int` |
| `emon.Api.Mark.Tag` | `readonly string` |
| `emon.Api.Mark.Term` | `readonly string?` |
| `emon.Api.Model` | `sealed class` |
| `emon.Api.Model#Asset(int)` | `Asset` |
| `emon.Api.Model#AssetFiles()` | `List<AssetFile>` |
| `emon.Api.Model#Assets()` | `List<Asset>` |
| `emon.Api.Model#Dropped()` | `List<DroppedItem>` |
| `emon.Api.Model#Evidence()` | `string` |
| `emon.Api.Model#Find(Kind)` | `List<Node>` |
| `emon.Api.Model#Furniture()` | `List<Node>` |
| `emon.Api.Model#MarkCandidates()` | `IReadOnlyList<MarkCandidate>` |
| `emon.Api.Model#MarkCandidates(int,string,IReadOnlyList<int>)` | `static IReadOnlyList<MarkCandidate>` |
| `emon.Api.Model#Node(int)` | `Node?` |
| `emon.Api.Model#NodeCount()` | `int` |
| `emon.Api.Model#Pages()` | `List<Page>` |
| `emon.Api.Model#Root()` | `Node` |
| `emon.Api.Model#SavedMarkCandidates(int,string,IReadOnlyList<int>,IReadOnlyList<int>,IReadOnlyList<int>,bool)` | `static IReadOnlyList<MarkCandidate>` |
| `emon.Api.Model#Serialize(Options.Output)` | `string` |
| `emon.Api.Model#Source()` | `Intake` |
| `emon.Api.Model#ToHtml(Options.Html)` | `string` |
| `emon.Api.Model#ToJson(Options.Json)` | `string` |
| `emon.Api.Model#WithMarks(IReadOnlyList<Mark>)` | `Model` |
| `emon.Api.Model.AssetFile` | `sealed class` |
| `emon.Api.Model.AssetFile.Bytes` | `readonly byte[]` |
| `emon.Api.Model.AssetFile.MediaType` | `readonly string` |
| `emon.Api.Model.AssetFile.Name` | `readonly string` |
| `emon.Api.Model.AssetUse` | `sealed class` |
| `emon.Api.Model.AssetUse.Node` | `readonly int` |
| `emon.Api.Model.AssetUse.Region` | `readonly Region` |
| `emon.Api.Model.Attr` | `sealed class` |
| `emon.Api.Model.Attr.Bool` | `bool` |
| `emon.Api.Model.Attr.IntValue` | `int` |
| `emon.Api.Model.Attr.Kind` | `AttrKind` |
| `emon.Api.Model.Attr.Node` | `int` |
| `emon.Api.Model.Attr.Text` | `string` |
| `emon.Api.Model.AttrKind` | `enum` |
| `emon.Api.Model.AttrKind.Bool` | `const` |
| `emon.Api.Model.AttrKind.Int` | `const` |
| `emon.Api.Model.AttrKind.Node` | `const` |
| `emon.Api.Model.AttrKind.Text` | `const` |
| `emon.Api.Model.DroppedItem` | `sealed class` |
| `emon.Api.Model.DroppedItem.Page` | `int` |
| `emon.Api.Model.DroppedItem.Reason` | `string` |
| `emon.Api.Model.DroppedItem.Region` | `Region` |
| `emon.Api.Model.DroppedItem.Text` | `string` |
| `emon.Api.Model.Kind` | `sealed class` |
| `emon.Api.Model.Kind#.ctor(int)` | `ctor` |
| `emon.Api.Model.Kind#Equals(object)` | `override bool` |
| `emon.Api.Model.Kind#GetHashCode()` | `override int` |
| `emon.Api.Model.Kind#Name()` | `string` |
| `emon.Api.Model.Kind#Named(string)` | `static Kind` |
| `emon.Api.Model.Kind.Code` | `readonly int` |
| `emon.Api.Model.Page` | `sealed class` |
| `emon.Api.Model.Page.HasLabel` | `bool` |
| `emon.Api.Model.Page.Height` | `int` |
| `emon.Api.Model.Page.Kind` | `string` |
| `emon.Api.Model.Page.Label` | `string` |
| `emon.Api.Model.Page.Number` | `int` |
| `emon.Api.Model.Page.Rotation` | `int` |
| `emon.Api.Model.Page.Width` | `int` |
| `emon.Api.Model.Region` | `sealed class` |
| `emon.Api.Model.Region.Page` | `readonly int` |
| `emon.Api.Model.Region.X0` | `readonly int` |
| `emon.Api.Model.Region.X1` | `readonly int` |
| `emon.Api.Model.Region.Y0` | `readonly int` |
| `emon.Api.Model.Region.Y1` | `readonly int` |
| `emon.Api.Node` | `sealed class` |
| `emon.Api.Node#Asset()` | `Asset` |
| `emon.Api.Node#Attr(string)` | `Model.Attr` |
| `emon.Api.Node#Blocks()` | `List<Node>` |
| `emon.Api.Node#Children()` | `List<Node>` |
| `emon.Api.Node#Conf()` | `int` |
| `emon.Api.Node#Flags()` | `int` |
| `emon.Api.Node#Id()` | `int` |
| `emon.Api.Node#Index()` | `int` |
| `emon.Api.Node#Inlines()` | `List<Node>` |
| `emon.Api.Node#IsInline()` | `bool` |
| `emon.Api.Node#Kind()` | `Model.Kind` |
| `emon.Api.Node#Metadata()` | `List<Dictionary<string,object>>` |
| `emon.Api.Node#NoAsset()` | `string` |
| `emon.Api.Node#Parent()` | `Node` |
| `emon.Api.Node#Regions()` | `List<Model.Region>` |
| `emon.Api.Node#Sources()` | `List<string>` |
| `emon.Api.Node#Text()` | `string` |
| `emon.Api.Node#ToString()` | `override string` |
| `emon.Api.OcrEngines` | `sealed class : IOcr,IDisposable` |
| `emon.Api.OcrEngines#Add(IAdapter)` | `void` |
| `emon.Api.OcrEngines#AddAsync(IAsyncAdapter)` | `void` |
| `emon.Api.OcrEngines#AllowRemote(bool)` | `void` |
| `emon.Api.OcrEngines#Cancel()` | `void` |
| `emon.Api.OcrEngines#Defaults(Options)` | `void` |
| `emon.Api.OcrEngines#Describe()` | `List<AdapterInfo>` |
| `emon.Api.OcrEngines#Dispose()` | `void` |
| `emon.Api.OcrEngines#EngineReady(string)` | `bool` |
| `emon.Api.OcrEngines#Fulfil(emon.Planrun.Request,Dictionary<int,emon.Port.Bitmap>,bool)` | `emon.Planrun.Answer` |
| `emon.Api.OcrEngines#Load(string,string,string)` | `void` |
| `emon.Api.OcrEngines#Notes()` | `List<string>` |
| `emon.Api.OcrEngines#Prepare(string)` | `string` |
| `emon.Api.OcrEngines#Producer()` | `List<string[]>` |
| `emon.Api.OcrEngines#SetAdapterDir(string)` | `void` |
| `emon.Api.OcrEngines#SetTessdata(string)` | `void` |
| `emon.Api.OcrEngines#SetTimeout(int)` | `void` |
| `emon.Api.OcrEngines#State()` | `string` |
| `emon.Api.OcrEngines.Packs` | `Packs { get; }` |
| `emon.Api.OcrEngines.RendererRegistered` | `bool` |
| `emon.Api.Options` | `sealed class` |
| `emon.Api.Options#Copy()` | `Options` |
| `emon.Api.Options#Defaults()` | `static Options` |
| `emon.Api.Options#IsKey(string)` | `static bool` |
| `emon.Api.Options#Parse(string)` | `static Parsed` |
| `emon.Api.Options.AssetBytes` | `int` |
| `emon.Api.Options.AssetDpi` | `int` |
| `emon.Api.Options.AssetPixels` | `int` |
| `emon.Api.Options.AssetSignatures` | `bool` |
| `emon.Api.Options.Assets` | `AssetsLevel` |
| `emon.Api.Options.AssetsBytes` | `int` |
| `emon.Api.Options.AssetsLevel` | `enum` |
| `emon.Api.Options.AssetsLevel.Figures` | `const` |
| `emon.Api.Options.AssetsLevel.Images` | `const` |
| `emon.Api.Options.AssetsLevel.None` | `const` |
| `emon.Api.Options.Capture` | `CaptureMode` |
| `emon.Api.Options.CaptureMode` | `enum` |
| `emon.Api.Options.CaptureMode.Auto` | `const` |
| `emon.Api.Options.CaptureMode.Photos` | `const` |
| `emon.Api.Options.CaptureMode.Scan` | `const` |
| `emon.Api.Options.Config` | `sealed class` |
| `emon.Api.Options.Config#Defaults()` | `static Config` |
| `emon.Api.Options.Config.ChunkSize` | `int` |
| `emon.Api.Options.Config.FetchRounds` | `int` |
| `emon.Api.Options.Config.Limits` | `int[][]` |
| `emon.Api.Options.Config.MaxRounds` | `int` |
| `emon.Api.Options.Config.Ocr` | `IOcr` |
| `emon.Api.Options.Config.Parallel` | `int` |
| `emon.Api.Options.Config.PdfCodecs` | `IPdfCodecs` |
| `emon.Api.Options.Config.Renderer` | `emon.RenderPort.IRenderer` |
| `emon.Api.Options.Config.SimulateAsync` | `bool` |
| `emon.Api.Options.Detail` | `DetailMode` |
| `emon.Api.Options.DetailMode` | `enum` |
| `emon.Api.Options.DetailMode.Blocks` | `const` |
| `emon.Api.Options.DetailMode.Lines` | `const` |
| `emon.Api.Options.Furniture` | `FurnitureMode` |
| `emon.Api.Options.FurnitureMode` | `enum` |
| `emon.Api.Options.FurnitureMode.Drop` | `const` |
| `emon.Api.Options.FurnitureMode.Keep` | `const` |
| `emon.Api.Options.FurnitureMode.Policy` | `const` |
| `emon.Api.Options.Html` | `sealed class` |
| `emon.Api.Options.Html.AlignStyle` | `bool` |
| `emon.Api.Options.Html.AssetPrefix` | `string` |
| `emon.Api.Options.Html.Assets` | `HtmlAssets` |
| `emon.Api.Options.Html.ConfidenceBelow` | `int?` |
| `emon.Api.Options.Html.FurnitureDrop` | `bool` |
| `emon.Api.Options.Html.Geometry` | `bool` |
| `emon.Api.Options.Html.Ids` | `bool` |
| `emon.Api.Options.Html.InitialsPlain` | `bool` |
| `emon.Api.Options.Html.Ledger` | `bool` |
| `emon.Api.Options.Html.Milestones` | `bool` |
| `emon.Api.Options.Html.Pretty` | `bool` |
| `emon.Api.Options.Html.Readings` | `bool` |
| `emon.Api.Options.HtmlAssets` | `enum` |
| `emon.Api.Options.HtmlAssets.External` | `const` |
| `emon.Api.Options.HtmlAssets.Inline` | `const` |
| `emon.Api.Options.HtmlAssets.Omit` | `const` |
| `emon.Api.Options.IPdfCodecs` | `interface` |
| `emon.Api.Options.IPdfCodecs#Jbig2(byte[],byte[],long)` | `ImgDec.PdfPix` |
| `emon.Api.Options.IPdfCodecs#Jpx(byte[],long)` | `ImgDec.PdfPix` |
| `emon.Api.Options.Json` | `sealed class` |
| `emon.Api.Options.Json#.ctor()` | `ctor` |
| `emon.Api.Options.Json#.ctor(bool)` | `ctor` |
| `emon.Api.Options.Json.Pretty` | `bool` |
| `emon.Api.Options.KeepEvidence` | `bool` |
| `emon.Api.Options.Locale` | `string` |
| `emon.Api.Options.Ocr` | `int` |
| `emon.Api.Options.OcrCompose` | `OcrComposeMode` |
| `emon.Api.Options.OcrComposeMode` | `enum` |
| `emon.Api.Options.OcrComposeMode.Keep` | `const` |
| `emon.Api.Options.OcrComposeMode.Vote` | `const` |
| `emon.Api.Options.OcrEngine` | `int` |
| `emon.Api.Options.OcrReadings` | `OcrReadingsMode` |
| `emon.Api.Options.OcrReadingsMode` | `enum` |
| `emon.Api.Options.OcrReadingsMode.All` | `const` |
| `emon.Api.Options.OcrReadingsMode.Disagree` | `const` |
| `emon.Api.Options.OcrReadingsMode.Off` | `const` |
| `emon.Api.Options.OcrScope` | `OcrScopes` |
| `emon.Api.Options.OcrScopes` | `enum` |
| `emon.Api.Options.OcrScopes.Full` | `const` |
| `emon.Api.Options.OcrScopes.Witness` | `const` |
| `emon.Api.Options.Output` | `sealed class` |
| `emon.Api.Options.Output.Html` | `Html` |
| `emon.Api.Options.Output.Json` | `Json` |
| `emon.Api.Options.Parsed` | `sealed class` |
| `emon.Api.Options.Parsed.Config` | `Config` |
| `emon.Api.Options.Parsed.JsOcr` | `bool` |
| `emon.Api.Options.Parsed.JsRender` | `bool` |
| `emon.Api.Options.Parsed.Options` | `Options` |
| `emon.Api.Options.Parsed.Producer` | `readonly List<string[]>` |
| `emon.Api.Options.Parsed.Record` | `bool` |
| `emon.Api.Options.PpOcr` | `bool` |
| `emon.Api.PackAction` | `enum` |
| `emon.Api.PackAction.Decline` | `const = 3` |
| `emon.Api.PackAction.Fetch` | `const = 1` |
| `emon.Api.PackAction.None` | `const = 0` |
| `emon.Api.PackAction.Provide` | `const = 2` |
| `emon.Api.PackAction.Substitute` | `const = 4` |
| `emon.Api.PackDecision` | `sealed class` |
| `emon.Api.PackDecision#Decline()` | `static PackDecision` |
| `emon.Api.PackDecision#Fetch()` | `static PackDecision` |
| `emon.Api.PackDecision#Provide(byte[])` | `static PackDecision` |
| `emon.Api.PackDecision#ProvidePath(string)` | `static PackDecision` |
| `emon.Api.PackDecision#Substitute(string)` | `static PackDecision` |
| `emon.Api.PackDecision.Action` | `PackAction` |
| `emon.Api.PackDecision.Data` | `byte[]` |
| `emon.Api.PackDecision.Engine` | `string` |
| `emon.Api.PackDecision.Path` | `string` |
| `emon.Api.PackDownloader` | `sealed class` |
| `emon.Api.PackDownloader#.ctor(Packs,HttpClient)` | `ctor` |
| `emon.Api.PackDownloader#Fetch(PackInfo,PackFile,Func<long,bool>)` | `byte[]` |
| `emon.Api.PackEvent` | `sealed class` |
| `emon.Api.PackEvent.ByApp` | `bool` |
| `emon.Api.PackEvent.Done` | `long` |
| `emon.Api.PackEvent.Engine` | `string` |
| `emon.Api.PackEvent.Kind` | `PackEventKind` |
| `emon.Api.PackEvent.Message` | `string` |
| `emon.Api.PackEvent.Pack` | `string` |
| `emon.Api.PackEvent.Total` | `long` |
| `emon.Api.PackEventKind` | `enum` |
| `emon.Api.PackEventKind.Cancelled` | `const = 5` |
| `emon.Api.PackEventKind.Done` | `const = 3` |
| `emon.Api.PackEventKind.Failed` | `const = 4` |
| `emon.Api.PackEventKind.Progress` | `const = 2` |
| `emon.Api.PackEventKind.Start` | `const = 1` |
| `emon.Api.PackFile` | `sealed class` |
| `emon.Api.PackFile#Matches(byte[])` | `bool` |
| `emon.Api.PackFile.Bytes` | `long` |
| `emon.Api.PackFile.Name` | `string` |
| `emon.Api.PackFile.Sha` | `byte[]` |
| `emon.Api.PackFileRequest` | `sealed class` |
| `emon.Api.PackFileRequest.Bytes` | `long` |
| `emon.Api.PackFileRequest.Name` | `string` |
| `emon.Api.PackFileRequest.Sha256` | `string` |
| `emon.Api.PackFileRequest.Urls` | `IReadOnlyList<string>` |
| `emon.Api.PackInfo` | `sealed class` |
| `emon.Api.PackInfo.Bytes` | `long` |
| `emon.Api.PackInfo.EngineName` | `string` |
| `emon.Api.PackInfo.Files` | `List<PackFile>` |
| `emon.Api.PackInfo.Id` | `string` |
| `emon.Api.PackInfo.KindName` | `string` |
| `emon.Api.PackInfo.Licence` | `string` |
| `emon.Api.PackInfo.Rev` | `int` |
| `emon.Api.PackRequest` | `sealed class` |
| `emon.Api.PackRequest.Bytes` | `long` |
| `emon.Api.PackRequest.Engine` | `string` |
| `emon.Api.PackRequest.Files` | `IReadOnlyList<PackFileRequest>` |
| `emon.Api.PackRequest.Kind` | `string` |
| `emon.Api.PackRequest.Licence` | `string` |
| `emon.Api.PackRequest.Pack` | `string` |
| `emon.Api.PackRequest.Reason` | `string` |
| `emon.Api.PackRequest.RequestEngine` | `string` |
| `emon.Api.PackRequest.Rev` | `int` |
| `emon.Api.PackState` | `enum` |
| `emon.Api.PackState.Downloading` | `const = 2` |
| `emon.Api.PackState.Failed` | `const = 5` |
| `emon.Api.PackState.Missing` | `const = 0` |
| `emon.Api.PackState.Queued` | `const = 1` |
| `emon.Api.PackState.Ready` | `const = 4` |
| `emon.Api.PackState.Verifying` | `const = 3` |
| `emon.Api.PackStatus` | `sealed class` |
| `emon.Api.PackStatus.ByApp` | `bool` |
| `emon.Api.PackStatus.Done` | `long` |
| `emon.Api.PackStatus.Engine` | `string` |
| `emon.Api.PackStatus.Id` | `string` |
| `emon.Api.PackStatus.Mirror` | `string` |
| `emon.Api.PackStatus.Reason` | `string` |
| `emon.Api.PackStatus.Rev` | `int` |
| `emon.Api.PackStatus.State` | `PackState` |
| `emon.Api.PackStatus.Total` | `long` |
| `emon.Api.PackStatus.WillRetry` | `bool` |
| `emon.Api.PackSummary` | `sealed class` |
| `emon.Api.PackSummary.ActiveDownloads` | `int` |
| `emon.Api.PackSummary.Busy` | `bool` |
| `emon.Api.PackSummary.Done` | `long` |
| `emon.Api.PackSummary.Progress` | `double` |
| `emon.Api.PackSummary.Queued` | `int` |
| `emon.Api.PackSummary.Total` | `long` |
| `emon.Api.Packs` | `sealed class` |
| `emon.Api.Packs#AddDir(string)` | `void` |
| `emon.Api.Packs#Cancel()` | `void` |
| `emon.Api.Packs#DefaultStore()` | `static string` |
| `emon.Api.Packs#Ensure(string[])` | `void` |
| `emon.Api.Packs#FileUrls(string,int,string,string,IEnumerable<string>,bool)` | `static List<string>` |
| `emon.Api.Packs#MirrorUrl(string,string,int,string,string)` | `static string` |
| `emon.Api.Packs#Offline()` | `static bool` |
| `emon.Api.Packs#OnPackEvent(Func<PackEvent,bool>)` | `void` |
| `emon.Api.Packs#OnPackNeeded(Func<PackRequest,PackDecision>)` | `void` |
| `emon.Api.Packs#ParseMirrors(string)` | `static List<string>` |
| `emon.Api.Packs#PruneOlderRevs(string,string,int)` | `static void` |
| `emon.Api.Packs#SetFetcher(PackFetcher)` | `void` |
| `emon.Api.Packs#SetMirrors(IEnumerable<string>,bool)` | `void` |
| `emon.Api.Packs#SetMode(int)` | `void` |
| `emon.Api.Packs#SetStore(string)` | `void` |
| `emon.Api.Packs#Status()` | `List<PackStatus>` |
| `emon.Api.Packs#Status(string)` | `PackStatus` |
| `emon.Api.Packs#Summary()` | `PackSummary` |
| `emon.Api.Packs#TakeNotes()` | `List<string>` |
| `emon.Api.Packs#Urls(PackInfo,PackFile)` | `List<string>` |
| `emon.Api.Packs#WatchStatus([System.Runtime.CompilerServices.EnumeratorCancellation] System.Threading.CancellationToken)` | `async IAsyncEnumerable<PackStatus>` |
| `emon.Api.Packs.MirrorGitHub` | `const string = ""` |
| `emon.Api.Packs.MirrorR2` | `const string = ""` |
| `emon.Api.Packs.Mode` | `int { get; }` |
| `emon.Api.Packs.StatusChanged` | `event Action<PackStatus>` |
| `emon.Api.Packs.Store` | `string { get; }` |
| `emon.Api.Reading` | `sealed class` |
| `emon.Api.Reading.Binary` | `emon.Port.Bitmap` |
| `emon.Api.Reading.Reason` | `string` |
| `emon.Api.Reading.Rec` | `int[]` |
| `emon.Api.Reading.Status` | `int` |
| `emon.Api.Readings` | `static class` |
| `emon.Api.Readings#Bitmap(emon.Planrun.Request,Dictionary<int,emon.Port.Bitmap>)` | `static emon.Port.Bitmap` |
| `emon.Api.Readings#Caps()` | `static int` |
| `emon.Api.Readings#Lines(emon.Planrun.Request,IEnumerable<IReadOnlyList<ReadWord>>)` | `static Reading` |
| `emon.Api.RunStats` | `sealed class` |
| `emon.Api.RunStats.Attempts` | `int` |
| `emon.Api.RunStats.BytesFetched` | `long` |
| `emon.Api.RunStats.BytesRequests` | `int` |
| `emon.Api.RunStats.FetchRounds` | `int` |
| `emon.Api.RunStats.FinishUs` | `long` |
| `emon.Api.RunStats.FulfilUs` | `readonly long[]` |
| `emon.Api.RunStats.InputBytes` | `long` |
| `emon.Api.RunStats.PageRequests` | `readonly System.Collections.Generic.List<int>` |
| `emon.Api.RunStats.PageRounds` | `readonly System.Collections.Generic.List<int>` |
| `emon.Api.RunStats.PagesUs` | `long` |
| `emon.Api.RunStats.PassUs` | `long` |
| `emon.Api.RunStats.Requests` | `int` |
| `emon.Api.RunStats.SourceReads` | `long` |
| `emon.Planrun.Answer` | `sealed class` |
| `emon.Planrun.Answer#.ctor(int[])` | `ctor` |
| `emon.Planrun.Answer#.ctor(int[],Port.Bitmap)` | `ctor` |
| `emon.Planrun.Answer#Id()` | `int` |
| `emon.Planrun.Answer#Kind()` | `int` |
| `emon.Planrun.Answer#Status()` | `int` |
| `emon.Planrun.Answer.Bitmap` | `readonly Port.Bitmap` |
| `emon.Planrun.Answer.Rec` | `readonly int[]` |
| `emon.Planrun.Entry` | `sealed class` |
| `emon.Planrun.Entry#.ctor(int,int[],int[],Port.Bitmap)` | `ctor` |
| `emon.Planrun.Entry.Ans` | `readonly int[]` |
| `emon.Planrun.Entry.Bitmap` | `readonly Port.Bitmap` |
| `emon.Planrun.Entry.Req` | `readonly int[]` |
| `emon.Planrun.Entry.Round` | `readonly int` |
| `emon.Planrun.File` | `sealed class` |
| `emon.Planrun.File#.ctor(string,byte[])` | `ctor` |
| `emon.Planrun.File.Bytes` | `readonly byte[]` |
| `emon.Planrun.File.Name` | `readonly string` |
| `emon.Planrun.PlanError` | `sealed class : System.Exception` |
| `emon.Planrun.PlanError#.ctor(string,string)` | `ctor` |
| `emon.Planrun.PlanError#.ctor(string,string,bool,int,int)` | `ctor` |
| `emon.Planrun.PlanError.Actual` | `readonly int` |
| `emon.Planrun.PlanError.Limit` | `readonly int` |
| `emon.Planrun.PlanError.Limited` | `readonly bool` |
| `emon.Planrun.PlanError.Msg` | `readonly string` |
| `emon.Planrun.PlanError.Name` | `readonly string` |
| `emon.Planrun.Request` | `sealed class` |
| `emon.Planrun.Request#.ctor(int[])` | `ctor` |
| `emon.Planrun.Request#.ctor(int[],byte[])` | `ctor` |
| `emon.Planrun.Request#Field(int)` | `int` |
| `emon.Planrun.Request#Id()` | `int` |
| `emon.Planrun.Request#Kind()` | `int` |
| `emon.Planrun.Request.Payload` | `readonly byte[]` |
| `emon.Planrun.Request.Rec` | `readonly int[]` |
| `emon.Planrun.Transcript` | `sealed class` |
| `emon.Planrun.Transcript#CheckInputs(List<int[]>)` | `void` |
| `emon.Planrun.Transcript#ToFiles()` | `List<File>` |
| `emon.Planrun.Transcript.Engines` | `List<int[]>` |
| `emon.Planrun.Transcript.Entries` | `readonly List<Entry>` |
| `emon.Planrun.Transcript.Inputs` | `List<int[]>` |
| `emon.Planrun.Transcript.Producer` | `List<string[]>` |
| `emon.Port.Bitmap` | `sealed class` |
| `emon.Port.Bitmap#.ctor(int,int,int,byte[])` | `ctor` |
| `emon.Port.Bitmap.Ch` | `readonly int` |
| `emon.Port.Bitmap.D` | `readonly byte[]` |
| `emon.Port.Bitmap.H` | `readonly int` |
| `emon.Port.Bitmap.Stride` | `readonly int` |
| `emon.Port.Bitmap.W` | `readonly int` |
| `emon.RenderPort` | `static class` |
| `emon.RenderPort#Cut(Port.Bitmap,Clip)` | `static Port.Bitmap` |
| `emon.RenderPort#ParseRender(Planrun.Request)` | `static Parsed` |
| `emon.RenderPort#PixelsOf(double,int)` | `static int` |
| `emon.RenderPort.Clip` | `sealed class` |
| `emon.RenderPort.Clip#.ctor(int,int,int,int)` | `ctor` |
| `emon.RenderPort.Clip.H` | `readonly int` |
| `emon.RenderPort.Clip.W` | `readonly int` |
| `emon.RenderPort.Clip.X` | `readonly int` |
| `emon.RenderPort.Clip.Y` | `readonly int` |
| `emon.RenderPort.Fulfiller` | `sealed class : Planrun.IFulfiller` |
| `emon.RenderPort.Fulfiller#.ctor(IRenderer,Dictionary<int,Input>)` | `ctor` |
| `emon.RenderPort.Fulfiller#ForInput(IRenderer,int,Input)` | `static Fulfiller` |
| `emon.RenderPort.Fulfiller#Fulfil(Planrun.Request)` | `Planrun.Answer` |
| `emon.RenderPort.Fulfiller#Next()` | `Planrun.Answer` |
| `emon.RenderPort.Fulfiller#Start(Planrun.Request,Dictionary<int,Port.Bitmap>)` | `void` |
| `emon.RenderPort.Fulfiller.Inputs` | `readonly Dictionary<int,Input>` |
| `emon.RenderPort.Fulfiller.Renderer` | `readonly IRenderer` |
| `emon.RenderPort.IRenderer` | `interface` |
| `emon.RenderPort.IRenderer#ExactCrop()` | `bool` |
| `emon.RenderPort.IRenderer#Layers()` | `int` |
| `emon.RenderPort.IRenderer#Render(ISource,byte[],Request)` | `Port.Bitmap` |
| `emon.RenderPort.ISource` | `interface` |
| `emon.RenderPort.ISource#ReadAt(long,byte[],int,int)` | `int` |
| `emon.RenderPort.ISource#Size()` | `long` |
| `emon.RenderPort.Input` | `sealed class` |
| `emon.RenderPort.Input#.ctor(ISource,byte[])` | `ctor` |
| `emon.RenderPort.Input.Password` | `readonly byte[]` |
| `emon.RenderPort.Input.Source` | `readonly ISource` |
| `emon.RenderPort.KindMux` | `sealed class : Planrun.IFulfiller` |
| `emon.RenderPort.KindMux#Next()` | `Planrun.Answer` |
| `emon.RenderPort.KindMux#Start(Planrun.Request,Dictionary<int,Port.Bitmap>)` | `void` |
| `emon.RenderPort.KindMux#With(int[],Planrun.IFulfiller)` | `KindMux` |
| `emon.RenderPort.LayerFull` | `const int = 0` |
| `emon.RenderPort.LayerNoText` | `const int = 1` |
| `emon.RenderPort.LayerNoWatermark` | `const int = 3` |
| `emon.RenderPort.LayerTextOnly` | `const int = 2` |
| `emon.RenderPort.LayerWatermarkOnly` | `const int = 4` |
| `emon.RenderPort.Parsed` | `sealed class` |
| `emon.RenderPort.Parsed.Input` | `readonly int` |
| `emon.RenderPort.Parsed.Request` | `readonly Request` |
| `emon.RenderPort.RenderError` | `sealed class : System.Exception` |
| `emon.RenderPort.RenderError#.ctor(bool,string)` | `ctor` |
| `emon.RenderPort.RenderError.Unsupported` | `readonly bool` |
| `emon.RenderPort.Request` | `sealed class` |
| `emon.RenderPort.Request#.ctor(int,int,int,Clip)` | `ctor` |
| `emon.RenderPort.Request#WithoutClip()` | `Request` |
| `emon.RenderPort.Request.Clip` | `readonly Clip` |
| `emon.RenderPort.Request.Dpi` | `readonly int` |
| `emon.RenderPort.Request.Layer` | `readonly int` |
| `emon.RenderPort.Request.Page` | `readonly int` |
| `emon.RenderPort.StatusUnsupported` | `const int = 2` |

**Provisional** (shipped, not frozen: live adapters and driver flags)

| Name | Signature |
|---|---|
| `emon.Ffi.AdapterLib` | `sealed unsafe class : IAdapter` |
| `emon.Ffi.AdapterLib#Dispose()` | `void` |
| `emon.Ffi.AdapterLib#Info()` | `AdapterInfo` |
| `emon.Ffi.AdapterLib#Open(string,string,string)` | `static AdapterLib` |
| `emon.Ffi.AdapterLib#Read(emon.Planrun.Request,Dictionary<int,emon.Port.Bitmap>,bool)` | `Reading` |
| `emon.Ffi.Pdfium` | `sealed unsafe class : RenderPort.IRenderer` |
| `emon.Ffi.Pdfium#ExactCrop()` | `bool` |
| `emon.Ffi.Pdfium#Layers()` | `int` |
| `emon.Ffi.Pdfium#Open(string)` | `static Pdfium` |
| `emon.Ffi.Pdfium#Render(RenderPort.ISource,byte[],RenderPort.Request)` | `Port.Bitmap` |
| `emon.Ffi.Unavailable` | `sealed class : System.Exception` |
| `emon.Ffi.Unavailable#.ctor(string)` | `ctor` |
| `emon.Ffi.Unavailable#.ctor(string,System.Exception)` | `ctor` |

</details>
<!-- bb docs:end api-index -->

---
title: Java
summary: The Maven artifact com.3sln:emon for JDK 22+; plain Java for born-digital PDFs, pdfium and OCR adapters through java.lang.foreign.
tags: [hosts, java]
slug: hosts/java
---

# emon for Java

The Maven artifact `com.3sln:emon`, package `emon.api`. **JDK 22 or newer**: pdfium and the OCR adapters are reached
through `java.lang.foreign`, which is final from 22. The artifact is plain Java with no dependency; it converts
born-digital PDFs on its own.

```xml
<dependency>
  <groupId>com.3sln</groupId>
  <artifactId>emon</artifactId>
  <version>0.0.0-dev</version>
</dependency>
```

## First conversion

```java
import emon.api.*;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

public class Quickstart {
    public static void main(String[] args) throws Exception {
        Engine engine = new Engine(Options.Config.defaults());
        Model model = engine.convert(List.of(Input.bytes(Files.readAllBytes(Path.of("report.pdf")))), Options.defaults());
        Files.writeString(Path.of("report.html"), model.toHtml(new Options.Html()));
    }
}
```

One `Engine` serves any number of conversions on any number of threads; `convert` takes a list of inputs and `Options`
and gives a `Model`; `toHtml` and `toJson` write it.

## The shape of the API

| You | Java |
|---|---|
| say what to do | `Options` (`Options.defaults()`: public fields such as `ocr`, `assets`, `furniture`) and `Options.Config` (`Config.defaults()`: `renderer`, `ocr`, `limits`, `chunkSize`, `parallel`); or one `key=value` text through `Options.parse(text)`, whose `Parsed` has `.options` and `.config` ([options](?c=options)) |
| give a document | `Input.bytes(byte[])`, `Input.seekable(SeekableByteChannel)` (read lazily), `Input.spooled(InputStream, max)`, `Input.of(ByteSource)`, then `.withPassword(byte[])`. Several inputs make one document |
| convert | `Engine.convert(List<Input>, Options) throws EmonError`; `convertStats` adds `RunStats`; `intake` is stage 0 alone; `record` and `replay` keep and re-run a transcript |
| read the result | `Model.root()`, `find(Model.Kind.named("heading"))`, `pages()`, `furniture()`, `dropped()`, `assets()`; a `Node` has `kind()`, `text()`, `children()`, `regions()`, `conf()`, `attr(name)`, `parent()` ([model](?c=model)) |
| write the result | `Model.toHtml(Options.Html)`, `toJson(Options.Json)`, `serialize(Options.Output)`; `Model.evidence()` with `keepEvidence` |
| route on a failure | `catch (EmonError e)`: `e.name()` |

Coordinates are integers in centipoints (1/100 point), top-left origin; the JSON and HTML write points. The library never
opens a path or touches the network.

## A tour

```java
import emon.api.*;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

public class Tour {
    public static void main(String[] args) throws Exception {
        // One text says what to do, limits included (docs/options.md).
        Options.Parsed parsed = Options.parse("ocr=never\nlimit.pages=500");
        Engine engine = new Engine(parsed.config);
        List<Input> inputs = List.of(Input.bytes(Files.readAllBytes(Path.of("report.pdf"))));

        // An input is a byte source. A file channel is read lazily, a chunk at a time, only where the engine looks.
        // Stage 0 alone is cheap: format, version, pages, encryption.
        Input lazy = Input.seekable(Files.newByteChannel(Path.of("report.pdf")));
        for (Intake in : engine.intake(List.of(lazy))) {
            System.out.println(in.line());
        }

        try {
            Model model = engine.convert(inputs, parsed.options);
            // Walk the Model: every heading, with its page.
            for (Node h : model.find(Model.Kind.named("heading"))) {
                int page = h.regions().isEmpty() ? 0 : h.regions().get(0).page;
                System.out.println("page " + page + ": " + h.text());
            }
            System.out.println(model.pages().size() + " pages, " + model.nodeCount() + " nodes, " + model.dropped().size() + " dropped");
        } catch (EmonError e) {
            // e.name() is the stable name to route on: "password-required", "pages", "bad-xref", ...
            System.err.println(e.name() + ": " + e.getMessage());
            System.exit(1);
        }
    }
}
```

## Errors and limits

`EmonError` is a checked exception with `kind` (`NO_INPUT`, `LIMIT`, `PASSWORD_REQUIRED`, `PASSWORD_INCORRECT`,
`ENCRYPTION_UNSUPPORTED`, `UNSUPPORTED_FORMAT`, `DAMAGED`, `SOURCE_CHANGED`, `IO`, `UNSUPPORTED`, `PLAN`, `INTERNAL`), `input`
(the position of the input), and for a limit `status`, `limit` and `actual`. `name()` is the stable name listed in
[options](?c=options).

Limits are in the options text (`limit.pages=500`), as `[kind, value]` pairs in `Config.limits`, or for the process in
`EMON_LIMIT_*`. **A conversion that sets limits runs alone in the process** (limits are process-wide); conversions that
set none run concurrently. `parallel=N` (or `Config.parallel`) spreads one conversion over N threads.

## Scans: pdfium and OCR adapters

A page is drawn by a `Renderer` and read by an `Ocr`, both fields of `Options.Config`. With neither, those requests are
answered `unsupported` and the text layer stands alone. The adapters in `emon.ffi` load native libraries at run time, so
nothing is linked and a missing library is an `emon.ffi.Unavailable` when you open it.

- `Pdfium.open(libDirOrFile)`: `null` looks in `$EMON_PDFIUM_LIB` (a directory or a file), then the system's search.
  pdfium is not thread-safe: renders happen one at a time, behind one lock.
- `new OcrEngines()` is the engine registry and itself the `Ocr` port. `engines.defaults(options)` loads every
  `libemon_ocr_*` of `$EMON_ADAPTER_DIR` or `lib/emon/adapters` beside the application; `engines.load(library, config,
  packsDir)` registers one library; `engines.add(adapter)` an in-process `OcrEngines.Adapter`. `setTessdata(dir)` names
  the Tesseract models (else `$EMON_TESSDATA`, `$TESSDATA_PREFIX`); `notes()` says why requests were left unread.
  Registration errors have names (`adapter-caps-beyond-engine`, `adapter-remote-refused`, ...).

```java
import emon.api.*;
import emon.ffi.Pdfium;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

public class Native {
    public static void main(String[] args) throws Exception {
        Options.Config config = Options.Config.defaults();
        config.renderer = Pdfium.open(null); // the library: $EMON_PDFIUM_LIB, then the system's search
        OcrEngines engines = new OcrEngines(); // OCR engines are registered adapters, never wired in
        engines.defaults(Options.defaults());  // lib/emon/adapters beside the application, or $EMON_ADAPTER_DIR
        config.ocr = engines;
        Engine engine = new Engine(config);
        Model model = engine.convert(List.of(Input.bytes(Files.readAllBytes(Path.of("scan.pdf")))), Options.defaults());
        Files.writeString(Path.of("scan.html"), model.toHtml(new Options.Html()));
        engines.close();
    }
}
```

Java binds no `libtesseract`: it loads `libemon_ocr_tesseract` (from the [C archive](?c=hosts/c)) like every other host.
pdfium builds are at [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (tested with
`chromium/8076`). See [OCR](?c=ocr) for engines and languages.

**Async and remote adapters.** An `OcrEngines.AsyncAdapter` (`start(req, bitmaps, keepBinary)` returns a
`CompletableFuture<Reading>`) is registered with `engines.addAsync`; `engines.setTimeout(ms)` bounds it (default 60 s) and
cancels the future. A remote adapter (flag `OcrEngines.REMOTE`) is app code, registered only after
`engines.allowRemote(true)`; a replay of its transcript needs no network. The worked example is
[docs/snippets/java/Remote.java](https://github.com/3sln/emon/blob/main/docs/snippets/java/Remote.java).

## Platform caveats

- **Run the JVM with `--enable-native-access=ALL-UNNAMED`** to use pdfium or the OCR adapters.
- The package `emon` (not `emon.api`) holds generated stages; it is public only because Java cannot hide a package, and
  it may change in any release.
- JBIG2 and JPEG 2000 are not decoded (`Config.pdfCodecs` is the hook).
- Model packs download with `java.net.http` and are verified by SHA-256; `engines.packs().setMirrors(list, replace)` and
  `setFetcher(f)` override the defaults, and `engines.engineReady("tesseract")` is the "OCR ready" signal.

## Full reference

The full API index is in [docs/hosts/java.md](https://github.com/3sln/emon/blob/main/docs/hosts/java.md). Other hosts:
[hosts](?c=hosts).

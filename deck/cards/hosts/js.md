---
title: JavaScript
summary: The npm package @3sln/emon, the Rust host compiled to WebAssembly, for Node and the browser; pdfium-wasm and tesseract.js adapters.
tags: [hosts, js, javascript, wasm]
slug: hosts/js
---

# emon for JavaScript (Node and the browser)

The npm package [`@3sln/emon`](https://www.npmjs.com/package/@3sln/emon): the Rust host compiled to WebAssembly and a small
SDK around it. It has no dependency, is ESM only, and ships its types (`src/index.d.ts`).

```sh
npm install @3sln/emon@0.0.0-dev
```

- **Node 22 or newer.** The module uses WebAssembly's standard exception handling, which Node below 25 still needs a flag
  for: run `node --experimental-wasm-exnref your.mjs`. Node 25 and newer need none.
- **Browsers**: Chrome 137, Firefox 131, Safari 18.4 or newer. An older browser fails to compile the module (a
  `WebAssembly.CompileError`).
- The module imports nothing and touches no file, network or DOM: the SDK hands it the bytes it asks for.

## First conversion, in Node

```js
import { readFile, writeFile } from 'node:fs/promises';
import { Emon } from '@3sln/emon';

const wasm = await readFile(new URL(import.meta.resolve('@3sln/emon/emon.wasm')));
const emon = await Emon.load(wasm);
const model = await emon.convert(await readFile('report.pdf'));
await writeFile('report.html', model.html());
model.dispose();
```

`Emon.load` takes the module (`@3sln/emon/emon.wasm`) as bytes, a compiled `WebAssembly.Module`, a `Response` or a URL.
**`model.dispose()` frees the Model's WebAssembly memory**: call it, or use `using model = ...` (`Model` has
`[Symbol.dispose]`).

## In a browser

Serve `emon.wasm` as a static file and pass the fetch to `Emon.load`; hand `convert` the `File` or `Blob` as it is, and it
is read by range, never loaded whole:

```js
import { Emon } from '@3sln/emon';

const emon = await Emon.load(fetch('/emon.wasm'));
fileInput.onchange = async () => {
  const model = await emon.convert(fileInput.files[0]);
  frame.srcdoc = model.html({ assets: 'inline' }); // an iframe: the HTML is a document, not a fragment to inject
  model.dispose();
};
```

Run conversions in a Worker so a big document does not block the page; [demo/worker.js](https://github.com/3sln/emon/blob/main/demo/worker.js) is a worked example, including the fall-back to OCR on the page thread.

## The shape of the API

| You | JavaScript |
|---|---|
| load | `const emon = await Emon.load(wasm, { chunk })` (`chunk`: the byte-source chunk size, default 64 KiB) |
| give a document | an `ArrayBuffer`, a typed array, a `Blob` or `File`, a URL (read by `Range` requests), a `ReadableStream` (spooled), or any `{ size, read(offset, length) -> Promise<Uint8Array> }`; with a password, `{ source, password }`. `convert` takes one document; `intake` one or an array |
| say what to do | the options object of `convert(input, options)`: `ocr`, `ocrScope`, `furniture`, `assets`, `assetDpi`, `locale`, `keepEvidence`, `limits: { pages: 500 }`, `ports`, `record`, `transcript`, ... (the names of [options](?c=options) in camelCase; no `parallel`) |
| read the result | `model.object()` is the JSON, parsed ([model](?c=model)); `model.stats`; `model.assets` (`index`, `name`, `type`, `size`, `bytes()`, `blob()`) |
| write the result | `model.html(options)`, `model.json({ pretty })`, `model.htmlWithBlobURLs(options)` (with `revoke()`), `model.evidence()` |
| route on a failure | `e instanceof EmonError`: `e.code` is the stable name; a source that changed or came up short is `SourceChangedError` (`code` `source-changed`) |

The source adapters are exported too: `bytesSource`, `blobSource`, `urlSource(url, { fetch, headers, signal })`,
`streamSource(stream, { max })`, `toSource(x)`.

## A tour

```js
import { readFile } from 'node:fs/promises';
import { Emon, EmonError } from '@3sln/emon';

const emon = await Emon.load(await readFile(new URL(import.meta.resolve('@3sln/emon/emon.wasm'))));
const pdf = await readFile('report.pdf');

// An input is a byte source: bytes, a Blob or File, a URL (read by Range requests), a stream, or your own { size, read }.
// A Blob is read lazily, a chunk at a time, only where the engine looks. Stage 0 alone is cheap: format, version, pages, encryption.
for (const intake of await emon.intake(new Blob([pdf]))) console.log(intake.line);

try {
  // The options are an object; limits are named as in docs/options.md.
  const model = await emon.convert(pdf, { ocr: 'never', limits: { pages: 500 } });
  // Walk the Model: every heading, with its page.
  const walk = function* (n) { yield n; for (const c of n.children ?? []) yield* walk(c); };
  for (const n of walk(model.object().body)) {
    if (n.kind === 'heading') console.log(`page ${n.at?.[0]?.[0] ?? 0}: ${n.text}`);
  }
  console.log(`${model.object().pages.length} pages, ${model.stats.requests} port requests`);
  model.dispose();
} catch (e) {
  if (!(e instanceof EmonError)) throw e;
  // e.code is the stable name to route on: "password-required", "pages", "bad-xref", ...
  console.error(`${e.code}: ${e.message}`);
  process.exit(1);
}
```

In `model.object()`, `at` is in points, not centipoints.

## Scans: pdfium and Tesseract

The module draws nothing and reads no scan. A page that needs it asks for a render or an OCR reading, and the SDK answers
from the `ports` you give it; with none, the request is answered `unsupported` and the text layer stands alone.

- `@3sln/emon/pdfium`: `pdfiumRenderer({ module, wasm, maxPixels })`. With no `module` it imports the optional peer
  dependency [`@3sln/pdfium-wasm`](https://www.npmjs.com/package/@3sln/pdfium-wasm) (pdfium's WebAssembly build, 5 MiB) on
  the first render only. `maxPixels` bounds a page (default 64 Mpx). `render.terminate()` frees it.
- **OCR engines are registered adapters.** `emon.engines()` is an empty registry; `await engines.add(adapter)` registers
  one and `engines.port()` is the `ports.ocr` of a conversion. An engine nobody registered answers `unsupported` (the page
  is unread, never blank); `engines.notes()` says why.
- `@3sln/emon/tesseract`: `tesseractAdapter({ createWorker, languages, oem, workerOptions, workers })` over
  [tesseract.js](https://github.com/naptha/tesseract.js); `workerOptions` is where the models and engine WebAssembly are found.

After `npm install @3sln/pdfium-wasm tesseract.js @tesseract.js-data/eng`:

```js
import { readFile, writeFile } from 'node:fs/promises';
import { createWorker } from 'tesseract.js';
import { Emon } from '@3sln/emon';
import { pdfiumRenderer } from '@3sln/emon/pdfium';
import { tesseractAdapter } from '@3sln/emon/tesseract';

const emon = await Emon.load(await readFile(new URL(import.meta.resolve('@3sln/emon/emon.wasm'))));

// pdfium's WebAssembly build: with no arguments, the adapter imports the package @3sln/pdfium-wasm (npm install @3sln/pdfium-wasm) on the first render
const render = pdfiumRenderer();

// OCR engines are registered adapters, never wired in: tesseract.js, with the English model from the npm package @tesseract.js-data/eng
const engines = emon.engines();
await engines.add(tesseractAdapter({
  createWorker,
  languages: ['eng'],
  workerOptions: { langPath: './node_modules/@tesseract.js-data/eng/4.0.0_best_int', gzip: true, cacheMethod: 'none' },
}));
const ocr = engines.port();

const model = await emon.convert(await readFile('scan.pdf'), { ports: { render, ocr } });
await writeFile('scan.html', model.html());
model.dispose();
await render.terminate();
await ocr.terminate();
```

In a browser that does not bundle, serve `pdfium.mjs` and `pdfium.wasm` yourself and pass
`module: () => import('/vendor/pdfium/pdfium.mjs')`, `wasm: '/vendor/pdfium/pdfium.wasm'`, with `workerOptions` pointing at
tesseract.js files you host. See [OCR](?c=ocr) for engines and languages.

**Async and remote adapters.** An adapter's `read(request, { signal })` returns a Promise; `engines.setTimeout(ms)`
(default 60 s) and `engines.cancel()` abort `signal`. A remote adapter (`flags: 2`) registers only after
`engines.allowRemote(true)`, and a replay of its transcript needs no network. The worked example is
[docs/snippets/js/remote.mjs](https://github.com/3sln/emon/blob/main/docs/snippets/js/remote.mjs).

## Marks

`@3sln/emon-marks` attaches label marks to a live Model or to saved Model JSON; see [marks](?c=marks) and
[financial marks](?c=financial-marks).

## Caveats

- A conversion is asynchronous: the engine runs until it needs bytes or a port answer, the SDK awaits it, and the engine
  runs again. The output is byte for byte the native hosts'.
- WebAssembly has no threads here, so there is no `parallel`. JBIG2 and JPEG 2000 are not decoded.
- Model packs are fetched with `fetch` and cached in Cache Storage or IndexedDB (browser) or the file system (Node, Deno,
  Bun), verified by SHA-256. Pack mode stays `never` until you call `engines.packs.setMode('auto')`.
- The WebAssembly instance, a Model's handle and the constructors of `Emon`, `Model` and `Asset` are not public API.

## Full reference

The full API index is in [docs/hosts/js.md](https://github.com/3sln/emon/blob/main/docs/hosts/js.md). Other hosts:
[hosts](?c=hosts).

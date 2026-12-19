# emon for JavaScript (Node and the browser)

The npm package [`@3sln/emon`](https://www.npmjs.com/package/@3sln/emon): the Rust host compiled to WebAssembly and a small
SDK around it. It has no dependency. Install with `npm install @3sln/emon`. ESM only; types are in the package
(`src/index.d.ts`).

- **Node 22 or newer.** emon's module uses WebAssembly's standard exception handling, which Node below 25 still needs a flag
  for: run `node --experimental-wasm-exnref your.mjs`. Node 25 and newer need none.
- **Browsers**: Chrome 137, Firefox 131, Safari 18.4 or newer (exception handling, same reason). An older browser fails to
  compile the module (a `WebAssembly.CompileError`).
- The module imports nothing and touches no file, network or DOM: the SDK hands it the bytes it asks for.

## Choosing a module

Load `@3sln/emon/emon.wasm` for conversion. For [document interpretation](../interpretation.md#browser-interpretation-of-normalized-ocr)
load `@3sln/emon/interpret.wasm` once. It also supports conversion.
The package includes both files. A browser only needs to fetch the one you use.
The interpretation functions and dictionaries have separate imports.

## First conversion, in Node

<!-- snippet: docs/snippets/js/quickstart.mjs -->
```js
import { readFile, writeFile } from 'node:fs/promises';
import { Emon } from '@3sln/emon';

const wasm = await readFile(new URL(import.meta.resolve('@3sln/emon/emon.wasm')));
const emon = await Emon.load(wasm);
const model = await emon.convert(await readFile('report.pdf'));
await writeFile('report.html', model.html());
model.dispose();
```

`Emon.load` takes the module (`emon.wasm`, shipped in the package as `@3sln/emon/emon.wasm`) as bytes, a compiled
`WebAssembly.Module`, a `Response` or a URL; `emon.convert` takes the document and gives a `Model`; `model.html()` and
`model.json()` write it. **`model.dispose()` frees the Model's WebAssembly memory**: call it (or use `using model = ...`, since
`Model` has `[Symbol.dispose]`) when you are done with it. This program is run against the installed package by
`bb package --check`.

## In a browser

Serve `emon.wasm` as a static file and pass the fetch to `Emon.load`. Hand
`convert` a `File` or `Blob` directly so the parser can read ranges. For
[recognition and resolution](../interpretation.md#browser-recognition-and-resolution)
the same inputs work with `recognize` and `resolveDocument`.

For large PDFs, prefer a dedicated worker. When `FileReaderSync` is
available, the bundled PDFium reads file slices as needed. A custom source
can provide `readSync(offset, length)` returning exactly that many bytes as
a `Uint8Array`, alongside the usual async `read`. The parser retains the
chunks it fetches through page reading. A file whose pages use every chunk
can still occupy its full size. A forward-only stream is spooled in memory.

A URL supporting HTTP ranges can avoid unused reads during parsing. PDFium
needs synchronous access, so rendering an async-only source such as a URL
or main-thread Blob stages a full copy in PDFium in chunks of at most 1 MiB.
In-memory input already holds all bytes. Use `lazy: true` for on-demand
parser reads when supplying bytes.

<!-- unverified: runs in a browser. deck/worker/emon-worker.js is the same calls and `bb deck --smoke` runs it in headless Chrome, but that check is not in the fast core or the package gate -->
```js
import { Emon } from '@3sln/emon';

const emon = await Emon.load(fetch('/emon.wasm'));
fileInput.onchange = async () => {
  const model = await emon.convert(fileInput.files[0]);
  frame.srcdoc = model.html({ assets: 'inline' }); // an iframe: the HTML is a document, not a fragment to inject
  model.dispose();
};
```

Run the conversion in a Worker, as the [demo](https://emon.3sln.com/?c=demos/convert) does (`deck/worker/emon-worker.js`), so a big document does not
block the page.

## The shape of the API

| You | JavaScript |
|---|---|
| load | `const emon = await Emon.load(wasm, { chunk })` (`chunk`: the byte-source chunk size, default 64 KiB) |
| give a document | `convert(input)` and `intake(inputs)` take an `ArrayBuffer`, a typed array, a `Blob` or `File`, a URL (a `URL` or a string with a scheme: read by `Range` requests, the validator pinned), a `ReadableStream` (spooled into memory), or any `{ size, read(offset, length) -> Promise<Uint8Array> }`; with a password, `{ source, password }`. `convert` takes one document; `intake` takes one or an array |
| say what to do | the options object of `convert(input, options)`: `ocr`, `ocrScope`, `furniture`, `assets`, `assetDpi`, `assetPixels`, `assetBytes`, `assetsBytes`, `assetSignatures`, `locale`, `keepEvidence`, `maxRounds`, `fetchRounds`, `limits: { pages: 500 }`, `producer`, `lazy`, `ports`, and for transcripts `record` and `transcript` (the names of [docs/options.md](../options.md) in camelCase; there is no `parallel`: WebAssembly has no threads here) |
| read the result | `model.object()` is the JSON, parsed ([docs/model.md](../model.md)); `model.stats`; `model.assets` (`Asset`: `index`, `name`, `type`, `size`, `bytes()`, `blob()`) |
| write the result | `model.html(options)`, `model.json({ pretty })`, `model.htmlWithBlobURLs(options)` (assets as `blob:` URLs, with `revoke()`), `model.evidence()` |
| route on a failure | `e instanceof EmonError`: `e.code` is the stable name; a source that changed or came up short is `SourceChangedError` (`code` `source-changed`) |

The adapters of the sources are exported too: `bytesSource(buf, { lazy })`, `blobSource(blob)`, `urlSource(url, { fetch, headers,
signal, fetchOptions })`, `streamSource(stream, { max })`, `toSource(x)`. An in-memory source is handed to the engine whole; a
`Blob` or a URL is read a chunk at a time, only where the engine looks, with read-ahead that doubles each round.

## Existing annotations

The standalone marks packages are discontinued. Core `model.withMarks()`
still accepts caller-supplied spans and returns a separate Model. Automatic
[interpretation](../interpretation.md) is currently available in Rust.

## A tour

<!-- snippet: docs/snippets/js/tour.mjs -->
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
  const model = await emon.convert(pdf, { ocr: 0, limits: { pages: 500 } });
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

`model.object()` is the tree of [docs/model.md](../model.md): `body.children`, each node with `kind`, `text`, `at` (points, not
centipoints), `src`, `conf`. Limits are in `limits` (`limit.pages=500` in the text form).

## Pages that need drawing and reading: pdfium and Tesseract

The module draws nothing and reads no scan. A page that needs it asks for a *render* or an *OCR reading*, and the SDK answers
from the ports you give it in `ports`; with none, the request is answered `unsupported` and the text layer stands alone, so a
born-digital PDF needs neither. Two adapters ship in the package, and you hand them the engines (neither engine is a dependency
of `@3sln/emon`, so the code you do not use is never downloaded):

- `@3sln/emon/pdfium`: `pdfiumRenderer({ module, wasm, maxPixels })`. **With no `module`, it uses the npm package
  [`@3sln/pdfium-wasm`](https://www.npmjs.com/package/@3sln/pdfium-wasm)** (`npm install @3sln/pdfium-wasm`): pdfium's
  WebAssembly build, `pdfium.mjs` and `pdfium.wasm`, with pdfium's licences. It is an *optional peer dependency*: `@3sln/emon`
  itself has no dependency, and imports the package only on the first render, so a document that asks for no raster never loads
  it (5 MiB of WebAssembly). Its version is emon's. In Node and in a bundler (which must resolve the `new URL('./pdfium.wasm',
  import.meta.url)` inside the package) `pdfiumRenderer()` is all there is to it; a browser page that does not bundle serves
  the two files itself and passes them, as below. Or pass your own build: `module` is pdfium's factory (a function, a promise, or
  `() => import('./pdfium.mjs')`, called once, on the first render); `wasm` is `pdfium.wasm` as bytes, a URL or a `Response`.
  `maxPixels` bounds a page (default 64 Mpx, lower than the native 268 Mpx). The build is pdfium's WebAssembly build from
  [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (`chromium/8076`, the archive
  `pdfium-wasm.tgz`), whose `pdfium.js` is a classic script: emon's adapter wants it wrapped as an ES module,
  `export default function pdfium(Module, node) { ... }` around the same text, which is what the package holds. In a clone of
  this repository, `bb pdfium-fetch --platform wasm` downloads the archive, checks its hash and writes
  `.cache/pdfium/chromium-8076/wasm/lib/pdfium.mjs` and `pdfium.wasm` (and `bb package` makes the npm package from them).
  `render.terminate()` drops the PDFium instance. See [source handling](#in-a-browser)
  for rendering memory costs.
- **OCR engines are registered adapters** (D925), the same model as every host's registry and the C ABI's. `emon.engines()` is an empty registry bound to the loaded module;
  `await engines.add(adapter)` registers one, and `engines.port()` is the `ports.ocr` of a conversion: each request goes to the adapter registered for the engine it names, an
  engine nobody registered answers `unsupported` (the page is unread, never blank), and a rejection answers `failed`. Kin decides: what an adapter may declare (`ad-register-check`,
  refused by name: `adapter-engine-unknown`, `adapter-caps-beyond-engine`, `adapter-remote-refused`, ...) and where a request goes (`ad-route`). `engines.describe()` lists the
  adapters, `engines.notes()` says why requests were left unread, `engines.close()` (or `ocr.terminate()`) ends them. Nothing is registered unless you add it, so a page that
  registers no Tesseract has none.
- `@3sln/emon/tesseract`: `tesseractAdapter({ createWorker, languages, oem, workerOptions, workers })`, the adapter of [tesseract.js](https://github.com/naptha/tesseract.js)
  (`npm install tesseract.js`). `createWorker` is tesseract.js's; `languages` the models (default `['eng']`); `workerOptions` is tesseract.js's (`langPath`, `corePath`,
  `workerPath`, `gzip`, `cacheMethod`), which is where the models and the engine's WebAssembly are found.

In Node, after `npm install @3sln/pdfium-wasm tesseract.js @tesseract.js-data/eng` (the English model; a `langPath` of your own
works as well), this converts a scan. `bb package --check` runs it against the built packages on a machine that has pdfium's
WebAssembly build (`bb pdfium-fetch --platform wasm`) and the `npm ci` of `host/js` done, and prints a NOTE and skips it on one that
does not, as a CI runner does:

<!-- snippet: docs/snippets/js/native.mjs -->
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

**Async and remote adapters (D935).** Every adapter's `read` returns a Promise; one that says `flags: 1` (async) or `2` (remote: the pixels leave the device) is held to
`engines.setTimeout(ms)` (kin's `ocr.timeout-ms`, default 60 s) and `engines.cancel()`. `read`'s second argument carries `signal`, an `AbortSignal` that aborts at the timeout or
the cancel (pass it to `fetch`); the page is then unread (`failed timeout`, `failed cancelled` in `engines.notes()`) and a late answer is dropped. A rejection is unread, never
blank. A remote adapter is app code (emon does no HTTP) and registers only after `engines.allowRemote(true)`, with the same registry rules as any adapter. The transcript records
its `producer` identity and a replay never calls the adapter, so a replay needs no network. This program registers a remote adapter that calls a fake OCR service on the loopback
(`bb package --check` runs it), records a conversion and replays it with the service stopped:

<!-- snippet: docs/snippets/js/remote.mjs -->
```js
import { readFile } from 'node:fs/promises';
import http from 'node:http';
import { Emon } from '@3sln/emon';

// a fake OCR service on the loopback, standing in for the cloud
const service = http.createServer((request, response) => {
  request.resume();
  request.on('end', () => response.end(JSON.stringify({ lines: [[{ text: 'Hello', box: [2, 4, 20, 8], conf: 900 }, { text: 'remote', box: [24, 4, 20, 8], conf: 880 }]] })));
});
await new Promise((resolve) => service.listen(0, '127.0.0.1', resolve));
const url = `http://127.0.0.1:${service.address().port}/ocr`;

// A remote adapter: app code that posts the pixels to a service and reads its words back. emon does no HTTP of its own.
const cloudOcr = {
  name: 'tesseract',
  engine: 1, // answers as the Tesseract role of kin's engine table
  flags: 1 | 2, // async, and remote: the pixels leave the device
  // the transcript records who read the page, so a replay is the same bytes with no network
  producer: { engine: 'cloud-ocr', service: 'cloud-ocr 2.1', observed: 'cloud-ocr 2.1' },
  // `signal` aborts at the timeout (engines.setTimeout) or on engines.cancel(), and so does the fetch
  async read(request, { signal }) {
    const response = await fetch(url, { method: 'POST', body: request.bitmap(), signal });
    if (!response.ok) throw new Error(`remote-status-${response.status}`); // a rejection: the page is unread, never blank
    const { lines } = await response.json();
    const words = lines.flatMap((line, i) => line.map((w) => ({ box: w.box, conf: w.conf, line: i, block: 0, text: w.text })));
    return {
      blocks: [{ box: [0, 0, 48, 36] }],
      lines: lines.map((line) => {
        const [first, last] = [line[0].box, line.at(-1).box];
        return { box: [first[0], first[1], last[0] + last[2] - first[0], first[3]], baseline: [first[0], first[1] + first[3], last[0] + last[2], first[1] + first[3]], block: 0, paragraph: 0, type: 0 };
      }),
      words,
    };
  },
};

const emon = await Emon.load(await readFile(new URL(import.meta.resolve('@3sln/emon/emon.wasm'))));
const engines = emon.engines();
engines.allowRemote(true); // pixels leave the device: the app says so first
engines.setTimeout(10000); // kin's ocr.timeout-ms
await engines.add(cloudOcr);

const page = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAADAAAAAkCAAAAADqLubWAAAAHElEQVR42mP4TyJgGNUwqmFUw6iGUQ2jGoaGBgCg6bmb04n7TwAAAABJRU5ErkJggg==', 'base64');
const model = await emon.convert(new Uint8Array(page), { ocr: 4, record: true, ports: { ocr: engines.port() } });
if (!model.json().includes('Hello remote')) throw new Error('the service was not read');
const json = model.json();
const transcript = model.transcript();
model.dispose();

// the transcript names the service; a replay needs no adapter and no network
await new Promise((resolve) => service.close(resolve));
const replayed = await emon.convert(new Uint8Array(page), { ocr: 4, transcript });
if (replayed.json() !== json) throw new Error('the replay differs');
replayed.dispose();
console.log('read by', engines.producer(), 'and replayed with the service down');
await engines.close();
```

In a browser that does not bundle, serve the package's two files (`node_modules/@3sln/pdfium-wasm/pdfium.mjs` and `pdfium.wasm`) and
the same two calls take URLs: `module: () => import('/vendor/pdfium/pdfium.mjs')`, `wasm: '/vendor/pdfium/pdfium.wasm'`,
and `workerOptions: { workerPath, corePath, langPath, gzip: true, workerBlobURL: false }` pointing at tesseract.js's files you
host. `deck/worker/emon-worker.js` (with `deck/demos/lib/emon-client.js`, its page side) is the worked example, including the fall-back to OCR on the page's thread where a Worker cannot start
Workers of its own. To bring your own engine, a renderer is `{ open(doc, { pixels }) -> { render({ page, dpi, layer }) -> { width,
height, rgb }, close() } }` and an OCR port is `async (request) => result`; see `src/index.d.ts` and the headers of
`src/pdfium.js` and `src/ocr.js`. JBIG2 and JPEG 2000 images are not decoded.

## Notes

- A conversion is asynchronous: the engine runs until it needs bytes or a port answer, says what, the SDK awaits it, and the engine
  runs again. The output is byte for byte the native hosts'.
- `model.json()` and `model.html()` are strings; `model.object()` is the JSON, parsed.
- The WebAssembly instance, a Model's handle and the constructors of `Emon`, `Model` and `Asset` are not public API.

## Self-hosting packs and showing their status (DEVLOG D933)

A pack is a few model files (an engine's models; `tess-fast-eng` is `eng.traineddata`). Each file has a plain name, a SHA-256 and a size, and **whatever comes back from any source is verified against that SHA-256 and size before it is used**.

**Where the files are.** The library asks, in this order: the content-addressed mirror `https://emon-packs.3sln.com/sha256/<hex>`, then the GitHub `packs` release asset `https://github.com/3sln/emon/releases/download/packs/<id>@<rev>-<file>` (the fallback; release assets are not a CDN), then your own mirrors. The request your hook gets names, for each file of the pack, its name, SHA-256 (lower-case hex), size and these URLs in order.

**To host the files yourself:** download them from the GitHub `packs` release, serve them from your server or CDN under `/sha256/<hex>` (or any layout you like), then either add the base URL (or a template with `{sha}`, `{id}`, `{rev}`, `{file}`) as a mirror, so the default loader tries it after the defaults (or instead of them), or answer the hook yourself with bytes or a path (your own download, your own assets), or `fetch`.

**The default loader** (the turnkey layer; the core library has no HTTP client) downloads with `fetch` (the platform's own HTTPS stack), tries the URLs in order, verifies, and, once a new revision of a pack is whole and verified, deletes that pack's older revisions from the cache (a failed or partial download deletes nothing). Two conversions that need the same pack download it once, and every step is on the pack events. **The cache** is chosen once, by feature detection: Cache Storage (`caches`), else IndexedDB, in a browser or worker; else Deno's file system, else Node's or Bun's (the optional `@3sln/emon/deno-pack-cache` and `@3sln/emon/node-pack-cache`, loaded by a dynamic `import()` only there; the `browser` condition of their `exports` is an empty stub, so a bundler for the web never sees `node:`); else none, and the engines' notes say `pack cache: unavailable on this platform` (each pack is fetched and verified every time). The file stores use `$EMON_PACK_CACHE`, else the user cache directory. **To override it:** `engines.packs.setFetcher(fn)` sets your own loader (`null` for none), `httpPackFetcher(engines.packs, { cache, fetch })` builds the default over your own `fetch` or store (`cache: null` for no caching); `engines.packs.setMirrors(list, { replace })` adds mirrors or replaces the defaults (`$EMON_PACKS_URL` in Node is a comma list that replaces). Pack mode stays `never` until you set `auto` or `cache`.

**A custom cache** is two functions over `Uint8Array`, keyed by the pack's `id` and `rev` and the file's `name` (the SDK verifies what `get` returns against the catalogue's size and SHA-256 again, and a failing `put` is not a failed download). Keep only the latest revision: once every file of `pack.files` is stored, drop the pack's older revisions.

<!-- unverified: shown for shape; test/driver/wasm/packcache.mjs runs the stores -->
```js
const store = new Map();
const cache = {
  async get(pack, file) { return store.get(`${pack.id}@${pack.rev}/${file.name}`) ?? null; },
  async put(pack, file, bytes) {
    store.set(`${pack.id}@${pack.rev}/${file.name}`, bytes);
    if (!pack.files.every((f) => store.has(`${pack.id}@${pack.rev}/${f.name}`))) return;
    for (const k of store.keys()) {
      const m = k.startsWith(`${pack.id}@`) && /^(\d+)\//.exec(k.slice(pack.id.length + 1));
      if (m && Number(m[1]) < pack.rev) store.delete(k);
    }
  },
};
engines.packs.setFetcher(httpPackFetcher(engines.packs, { cache }));
```

**Status.** Each pack is `missing`, `queued`, `downloading` (bytes done of total, from which mirror), `verifying`, `ready` (at its revision) or `failed` (why, and whether the next request tries again), for the library's downloads, your `ensure` and the bytes or path your hook provides alike. `packs.status()` and `status(id)` are snapshots; `packs.onPackStatus(fn)`, `for await (const st of packs.statusEvents(signal))` and `packs.statusTarget` (an `EventTarget`: `status` events, `event.detail`) the subscription; `packs.summary()` has `busy`, `activeDownloads` and `progress`; `engines.engineReady("tesseract")` is the "OCR ready" signal.

<!-- unverified: shown for shape; each host's pack tests run these calls (D933) -->
```js
const engines = emon.engines();
engines.packs.setMode('auto');
engines.packs.setMirrors(['https://packs.example.com'], { replace: false }); // https://packs.example.com/sha256/<hex>, after the defaults
engines.packs.onPackNeeded((need) => {
  for (const f of need.files) console.log(f.name, f.sha256, f.bytes, f.urls); // best first
  return { action: 'fetch' }; // or { action: 'provide', data: bytes }
});
engines.packs.statusTarget.addEventListener('status', (e) => console.log(e.detail.id, e.detail.state, e.detail.done, e.detail.total, e.detail.mirror));
```

<!-- bb docs:begin api-index -->
<details><summary>The public API of the js host: 104 entries (generated from <code>api/surface.edn</code>)</summary>

Frozen: `bb api-diff` fails on a removal or a change (DEVLOG D527). One row per name; members are `Owner.member` or `Owner#member` or `Owner::member`.

| Name | Signature |
|---|---|
| `@3sln/emon/deno-pack-cache::defaultCacheDir` | `function()` |
| `@3sln/emon/deno-pack-cache::denoPackCache` | `function(dir = defaultCacheDir())` |
| `@3sln/emon/deno-pack-cache::packCache` | `function()` |
| `@3sln/emon/interpret::interpretOcr` | `function(emon, reading, shards, { localeGuess = '' } = {})` |
| `@3sln/emon/interpret::resolveDocument` | `async function(emon, input, shards, options = {})` |
| `@3sln/emon/interpret::resolvePdf` | `function(emon, pdf, shards, { localeGuess = '' } = {})` |
| `@3sln/emon/node-pack-cache::defaultCacheDir` | `function()` |
| `@3sln/emon/node-pack-cache::nodePackCache` | `function(dir = defaultCacheDir())` |
| `@3sln/emon/node-pack-cache::packCache` | `function()` |
| `@3sln/emon/node-pack-cache::pruneOlderRevs` | `function(dir, id, rev)` |
| `@3sln/emon/pdfium::pdfiumRenderer` | `function({ module, wasm, maxPixels = 64 * 2 ** 20 } = {})` |
| `@3sln/emon/ppocr::ppocrAdapter` | `function({ wasm, loadOrt, wasmPaths, ortWasm, models, lexicon })` |
| `@3sln/emon/ppocr::ppocrEngine` | `function(options)` |
| `@3sln/emon/ppocr::ppocrLexicon` | `function({ createCore, coreOptions, traineddata })` |
| `@3sln/emon/tesseract::tesseractAdapter` | `function({ createWorker, languages = ['eng'], oem = 1, workerOptions = {}, workers = 1 })` |
| `@3sln/emon::Asset` | `class` |
| `@3sln/emon::Asset#blob` | `()` |
| `@3sln/emon::Asset#bytes` | `()` |
| `@3sln/emon::Asset#index` | `property` |
| `@3sln/emon::Asset#name` | `property` |
| `@3sln/emon::Asset#size` | `property` |
| `@3sln/emon::Asset#type` | `property` |
| `@3sln/emon::Emon` | `class` |
| `@3sln/emon::Emon#convert` | `async (input, options = {})` |
| `@3sln/emon::Emon#defaults` | `property` |
| `@3sln/emon::Emon#engines` | `()` |
| `@3sln/emon::Emon#intake` | `async (inputs, options = {})` |
| `@3sln/emon::Emon#labelScorer` | `()` |
| `@3sln/emon::Emon#markCandidates` | `(text, textBreaks = [], nodeId = 0)` |
| `@3sln/emon::Emon#recognize` | `async (input, options = {})` |
| `@3sln/emon::Emon.load` | `static async (wasm, defaults = {})` |
| `@3sln/emon::EmonError` | `class extends Error` |
| `@3sln/emon::EmonError#code` | `property` |
| `@3sln/emon::EmonError#constructor` | `(code, message)` |
| `@3sln/emon::EmonError#name` | `property` |
| `@3sln/emon::Engines` | `class` |
| `@3sln/emon::Engines#add` | `async (adapter)` |
| `@3sln/emon::Engines#allowRemote` | `(allow)` |
| `@3sln/emon::Engines#cancel` | `()` |
| `@3sln/emon::Engines#close` | `async ()` |
| `@3sln/emon::Engines#constructor` | `(w, optionLines = () => '')` |
| `@3sln/emon::Engines#describe` | `()` |
| `@3sln/emon::Engines#engineReady` | `(name, { renderer = false } = {})` |
| `@3sln/emon::Engines#notes` | `()` |
| `@3sln/emon::Engines#packs` | `property` |
| `@3sln/emon::Engines#port` | `()` |
| `@3sln/emon::Engines#prepare` | `(options = {})` |
| `@3sln/emon::Engines#producer` | `()` |
| `@3sln/emon::Engines#setTimeout` | `(ms)` |
| `@3sln/emon::Engines#state` | `({ renderer = false } = {})` |
| `@3sln/emon::MIRROR_GITHUB` | `value` |
| `@3sln/emon::MIRROR_R2` | `value` |
| `@3sln/emon::Model` | `class` |
| `@3sln/emon::Model#[Symbol.dispose]` | `()` |
| `@3sln/emon::Model#assets` | `get accessor` |
| `@3sln/emon::Model#dispose` | `()` |
| `@3sln/emon::Model#evidence` | `()` |
| `@3sln/emon::Model#html` | `(o = {})` |
| `@3sln/emon::Model#htmlWithBlobURLs` | `(o = {})` |
| `@3sln/emon::Model#json` | `({ pretty = false } = {})` |
| `@3sln/emon::Model#markCandidates` | `()` |
| `@3sln/emon::Model#object` | `()` |
| `@3sln/emon::Model#stats` | `property` |
| `@3sln/emon::Model#transcript` | `()` |
| `@3sln/emon::Model#withMarks` | `(marks)` |
| `@3sln/emon::SourceChangedError` | `class extends Error` |
| `@3sln/emon::SourceChangedError#code` | `property` |
| `@3sln/emon::SourceChangedError#constructor` | `(message)` |
| `@3sln/emon::SourceChangedError#name` | `property` |
| `@3sln/emon::blobSource` | `function(blob)` |
| `@3sln/emon::bytesSource` | `function(buf, { lazy = false } = {})` |
| `@3sln/emon::cacheStoragePackCache` | `function(name = 'emon-packs', storage = globalThis.caches)` |
| `@3sln/emon::detectPackCache` | `async function(env = globalThis, load = (n) => import(n === 'deno' ? '@3sln/emon/deno-pack-cache' : '@3sln/emon/node-pack-cache'))` |
| `@3sln/emon::fileUrls` | `function(id, rev, file, shaHex, app = [], replace = false)` |
| `@3sln/emon::httpPackFetcher` | `function(packs, { cache, fetch = globalThis.fetch, note = () => {}, env = globalThis } = {})` |
| `@3sln/emon::indexedDBPackCache` | `function(idb = globalThis.indexedDB, name = 'emon-packs')` |
| `@3sln/emon::mirrorUrl` | `function(mirror, id, rev, file, shaHex)` |
| `@3sln/emon::parseMirrors` | `function(text)` |
| `@3sln/emon::streamSource` | `async function(stream, { max = 2 ** 31 - 1 } = {})` |
| `@3sln/emon::toSource` | `async function(x, opts = {})` |
| `@3sln/emon::urlSource` | `async function(url, { fetch: f = globalThis.fetch.bind(globalThis), headers = {}, signal, fetchOptions = {} } = {})` |
| `@3sln/pdfium-wasm package.json#exports[./package.json]` | `./package.json` |
| `@3sln/pdfium-wasm package.json#exports[./pdfium.mjs]` | `./pdfium.mjs` |
| `@3sln/pdfium-wasm package.json#exports[./pdfium.wasm]` | `./pdfium.wasm` |
| `@3sln/pdfium-wasm package.json#exports[.]` | `default=./index.js,types=./index.d.ts` |
| `@3sln/pdfium-wasm package.json#main` | `index.js` |
| `@3sln/pdfium-wasm package.json#name` | `@3sln/pdfium-wasm` |
| `@3sln/pdfium-wasm::default` | `async function(Module, node)` |
| `@3sln/pdfium-wasm::wasmBinary` | `async function()` |
| `@3sln/pdfium-wasm::wasmUrl` | `value` |
| `package.json#exports[./deno-pack-cache]` | `{"types" "./node/pack-cache-deno.d.ts", "browser" "./node/unavailable.js", "default" "./node/pack-cache-deno.js"}` |
| `package.json#exports[./emon.wasm]` | `./emon.wasm` |
| `package.json#exports[./interpret.wasm]` | `./interpret.wasm` |
| `package.json#exports[./interpret]` | `./src/interpret.js` |
| `package.json#exports[./lexicons/*]` | `./lexicons/*.js` |
| `package.json#exports[./node-pack-cache]` | `{"types" "./node/pack-cache.d.ts", "browser" "./node/unavailable.js", "default" "./node/pack-cache.js"}` |
| `package.json#exports[./package.json]` | `./package.json` |
| `package.json#exports[./pdfium]` | `./src/pdfium.js` |
| `package.json#exports[./ppocr]` | `./src/ppocr.js` |
| `package.json#exports[./tesseract]` | `./src/tesseract.js` |
| `package.json#exports[.]` | `./src/index.js` |
| `package.json#main` | `src/index.js` |
| `package.json#name` | `@3sln/emon` |
| `package.json#peerDependencies[@3sln/pdfium-wasm]` | `optional` |

</details>
<!-- bb docs:end api-index -->

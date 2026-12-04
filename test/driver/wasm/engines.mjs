// The JS engine registry's laws (DEVLOG D925), in Node over the built module: registration is held to kin's engine table and refused by name, a request goes to the adapter
// registered for the engine it names (kin's `ad-route`), an engine nobody registered answers unsupported, the producer combines. The rules are the module's; this holds that the
// host asks them. Not the browser: `node --experimental-wasm-exnref test/driver/wasm/engines.mjs --wasm PATH`.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { createRequire } from 'node:module';
import { Emon } from '../../../host/js/src/index.js';
import { annotate, createOcrMarkRecognizer } from '../../../release/pkg/marks/index.js';
import { tesseractAdapter } from '../../../host/js/src/tesseract.js';

const i = process.argv.indexOf('--wasm');
const wasm = fs.readFileSync(path.resolve(process.argv[i + 1]));
const emon = await Emon.load(wasm);
const w = emon.w;
const request = (engine) => ({ id: 3, engine, bitmap: () => new Uint8Array(0) });
const refused = (p) => p.then(() => 'accepted', (e) => e.message);
let n = 0;
const ok = (what) => console.log('  ok   ' + what) || n++;

{
  const input = fs.readFileSync(new URL('../../corpus/synth/pdf/receipt-europe.pdf', import.meta.url));
  const model = await emon.convert(input, { ocr: 'never' });
  const saved = model.json();
  const html = model.html({ ids: true });
  const document = JSON.parse(saved);
  const recognizer = createOcrMarkRecognizer({ 'financial.tax': ['Tax'] });
  const absent = createOcrMarkRecognizer({ 'financial.tax': ['zzqxjvwv'] });
  let initializations = 0;
  const countInitializations = (modelRecognizer) => ({
    outputTags: modelRecognizer.outputTags,
    async initialize(source) {
      initializations += 1;
      assert.equal(source.body.kind, 'document');
      const recognize = modelRecognizer.initialize(source);
      return (candidate) => recognize(candidate).map((result) => ({ ...result, confidence: Number.MIN_VALUE }));
    },
  });
  const counted = countInitializations(recognizer);
  const marked = await annotate(document, { recognizers: { literal: recognizer, counted } });
  const noMatches = await annotate(document, {
    recognizers: { counted: countInitializations(absent) },
  });
  assert.equal(initializations, 2);
  assert.deepEqual(noMatches, document);
  assert.equal(marked.emon, '1.3');
  function* walk(node) {
    yield node;
    for (const child of node.children ?? []) yield* walk(child);
  }
  const matches = [...walk(marked.body)].filter((node) => node.marks);
  assert.equal(matches.length, 1);
  assert.equal(matches[0].text, 'Tax');
  assert.deepEqual(matches[0].marks, [
    { tag: 'financial.tax', source: 'literal', start: 0, length: 3 },
    { tag: 'financial.tax', source: 'counted', start: 0, length: 3, confidence: Number.MIN_VALUE },
  ]);
  assert.ok(html.includes('id="emon-' + matches[0].id + '"'));
  assert.deepEqual(document, JSON.parse(saved));

  const live = await annotate(model, { recognizers: { literal: recognizer, counted } });
  let cleared;
  try {
    assert.notEqual(live, model);
    assert.deepEqual(live.object(), marked);
    assert.equal(model.json(), saved);
    assert.equal(model.html({ ids: true }), html);
    assert.throws(() => model.withMarks(new Map([[matches[0].id, [
      { tag: 'financial.tax', source: 'invalid', start: 0, length: 999 },
    ]]])), /mark|span/i);
    cleared = await annotate(live, {
      recognizers: { literal: absent, counted: absent },
    });
    assert.equal(cleared.json(), saved);
    assert.equal(cleared.html({ ids: true }), html);
    model.dispose();
    const annotatedHtml = live.html({ ids: true });
    assert.equal(annotatedHtml.replace(/ data-emon-marks="[^"]*"/gu, ''), html);
    const encoded = / data-emon-marks="([^"]+)"/u.exec(annotatedHtml)?.[1];
    assert.deepEqual(JSON.parse(encoded?.replaceAll('&quot;', '"') ?? ''), matches[0].marks);
    assert.match(live.html(), /data-emon-marks="/u);
  } finally {
    cleared?.dispose();
    live.dispose();
    model.dispose();
  }

  const failure = new Error('recognizer failed');
  await assert.rejects(annotate(document, {
    recognizers: { custom: { outputTags: ['tax'], initialize() { throw failure; } } },
  }), (caught) => caught === failure);
  ok('standalone annotation marks saved Models and live Models rendered as JSON or HTML');
}

// registration is kin's rule
let e = emon.engines();
assert.match(await refused(e.add({ name: 'nobody', engine: 99, read: async () => null })), /^adapter-engine-unknown: nobody/);
assert.match(await refused(e.add({ name: 't', engine: 1, caps: -1, read: async () => null })), /^adapter-caps-beyond-engine: t/);
assert.match(await refused(e.add({ name: 't', engine: 1, flags: 2, read: async () => null })), /^adapter-remote-refused: t/);
assert.match(await refused(e.add({ name: 't', engine: 1 })), /^adapter-abi-unsupported: t has no `read`/);
let closed = 0;
assert.match(await refused(e.add({ name: 'bad', engine: 99, read: async () => null, close: () => { closed++; } })), /adapter-engine-unknown/);
assert.equal(closed, 1);
assert.deepEqual(e.describe(), []);
ok('registration is held to kin\'s table, each refusal by name, and a refused adapter is closed');

// allowRemote first
e.allowRemote(true);
await e.add({ name: 'remote', engine: 1, flags: 2, read: async () => null });
assert.equal(e.describe().length, 1);
await e.close();
ok('a remote adapter registers after allowRemote(true)');

// routing by the engine a request names; nobody registered: unsupported
e = emon.engines();
const port0 = e.port();
assert.equal(await port0(request(undefined)), null);
const calls = [];
await e.add({ name: 'tesseract', engine: 1, needs: 1, producer: { engine: 'tesseract.js', host: 'a' }, read: async (r) => { calls.push('t'); return { words: [] }; } });
const port = e.port();
assert.deepEqual(await port(request(undefined)), { words: [] }, 'a request with no trailer is Tesseract\'s');
assert.deepEqual(await port(request(1)), { words: [] });
assert.equal(await port(request(2)), null, 'nobody registered for PP-OCR');
assert.deepEqual(calls, ['t', 't']);
await e.add({ name: 'ppocr', engine: 2, needs: 13, producer: { 'ocr-model': 'm', host: 'b' }, read: async () => { calls.push('p'); return null; } });
assert.equal(await port(request(2)), null);
assert.deepEqual(calls, ['t', 't', 'p']);
ok('a request goes to the adapter registered for its engine; an engine nobody registered is unsupported');

// the producer: the first adapter's pairs, the combined name
assert.deepEqual(e.producer(), { engine: 'tesseract.js', host: 'a', 'ocr-model': 'm', 'ocr-engine': 'tesseract+ppocr' });
assert.equal(port.producer['ocr-engine'], 'tesseract+ppocr');
ok('the producer combines the adapters');

// a rejection is noted and propagates (the loop answers failed)
await e.add({ name: 'mlkit', engine: 4, read: async () => { throw new Error('boom'); } });
await assert.rejects(() => port(request(4)), /boom/);
assert.ok(e.notes().some((l) => l.startsWith('mlkit: failed boom')));
ok('a rejection is noted');

// ASYNC AND REMOTE ADAPTERS (D935): an adapter that answers later, a request that times out or is cancelled (unread, with a reason; its `signal` aborts), and a remote adapter, app
// code that calls a service with `fetch` (here a fake OCR server on the loopback), whose transcript replays byte for byte with the server gone.
{
  const later = (ms, extra = {}) => ({ name: 'tesseract', engine: 1, flags: 1, read: (req, ctx) => new Promise((resolve, reject) => {
    const t = setTimeout(() => resolve({ words: [] }), ms);
    ctx.signal.addEventListener('abort', () => { clearTimeout(t); extra.aborted = String(ctx.signal.reason?.message); reject(ctx.signal.reason); });
  }), ...extra });
  let g = emon.engines();
  await g.add(later(10));
  assert.deepEqual(await g.port()(request(1)), { words: [] }, 'an async adapter completes later');
  assert.equal(g.describe()[0].flags, 1);
  ok('an async adapter registers (flag 1) and completes later');

  const seen = {};
  g = emon.engines();
  g.setTimeout(40);
  await g.add(later(60000, seen));
  await assert.rejects(() => g.port()(request(1)), /timeout/);
  assert.deepEqual(g.notes(), ['tesseract: failed timeout']);
  assert.equal(seen.aborted, 'timeout', 'the adapter\'s signal aborted');
  ok('a request that times out is unread (failed timeout) and the adapter\'s signal aborts');

  const seen2 = {};
  g = emon.engines();
  await g.add(later(60000, seen2));
  const pending = g.port()(request(1));
  await new Promise((r) => setTimeout(r, 20));
  g.cancel();
  await assert.rejects(() => pending, /cancelled/);
  assert.deepEqual(g.notes(), ['tesseract: failed cancelled']);
  assert.equal(seen2.aborted, 'cancelled');
  assert.deepEqual(await g.port()(request(2)), null, 'a later request is not affected');
  ok('a cancelled request is unread (failed cancelled)');

  g = emon.engines();
  assert.match(await refused(g.add({ name: 'cloud', engine: 1, flags: 3, read: async () => null })), /^adapter-remote-refused: cloud/);
  assert.match(await refused(g.add({ name: 'x', engine: 99, flags: 1, read: async () => null })), /^adapter-engine-unknown: x/);
  ok('an async adapter is held to the same registration rules');

  // a remote adapter: app code over fetch; this library does no HTTP
  let hits = 0;
  const server = http.createServer((rq, rs) => {
    hits++;
    rq.resume();
    rq.on('end', () => rs.end(JSON.stringify({ lines: [[{ text: 'Hello', box: [2, 4, 20, 8], conf: 900 }, { text: 'remote', box: [24, 4, 20, 8], conf: 880 }]] })));
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const url = `http://127.0.0.1:${server.address().port}/ocr`;
  const cloud = (u) => ({
    name: 'tesseract', engine: 1, flags: 2 | 1, producer: { engine: 'cloud-ocr', service: 'cloud-ocr 2.1', observed: 'cloud-ocr 2.1' },
    async read(req, { signal }) {
      let body;
      try {
        const resp = await fetch(u, { method: 'POST', body: req.bitmap(), signal });
        if (!resp.ok) throw new Error(`remote-status-${resp.status}`);
        body = await resp.json();
      } catch (err) {
        if (signal.aborted) throw err;
        throw new Error(err.message.startsWith('remote-') ? err.message : 'remote-unreachable');
      }
      const words = [], lines = [];
      body.lines.forEach((line, i) => {
        lines.push({ box: [Math.min(...line.map((w) => w.box[0])), Math.min(...line.map((w) => w.box[1])), line.at(-1).box[0] + line.at(-1).box[2] - line[0].box[0], line[0].box[3]], baseline: [line[0].box[0], line[0].box[1] + line[0].box[3], line.at(-1).box[0] + line.at(-1).box[2], line[0].box[1] + line[0].box[3]], block: 0, paragraph: 0, type: 0 });
        for (const w of line) words.push({ box: w.box, conf: w.conf, line: i, block: 0, text: w.text });
      });
      return { blocks: [{ box: [0, 0, 48, 36] }], lines, words };
    },
  });
  const png = new Uint8Array(fs.readFileSync(path.resolve('test/image/png-phys300.png')));
  const refusedRemote = emon.engines();
  assert.match(await refused(refusedRemote.add(cloud(url))), /^adapter-remote-refused/);
  g = emon.engines();
  g.allowRemote(true);
  await g.add(cloud(url));
  const model = await emon.convert(png, { ocr: 'always', record: true, ports: { ocr: g.port() } });
  const json = model.json({ pretty: true });
  const htmlLive = model.html();
  const files = model.transcript();
  const edn = new TextDecoder().decode(files.get('transcript.edn'));
  assert.ok(hits > 0 && json.includes('Hello remote'), 'the service was read');
  assert.ok(edn.includes('cloud-ocr 2.1') && edn.includes('"service"') || edn.includes(':service "cloud-ocr 2.1"'), 'the transcript says which service read it');
  model.dispose();
  await new Promise((r) => server.close(r)); // the server is gone
  const before = hits;
  const replayed = await emon.convert(png, { ocr: 'always', transcript: files });
  assert.equal(replayed.json({ pretty: true }), json);
  assert.equal(replayed.html(), htmlLive);
  assert.equal(hits, before);
  replayed.dispose();
  // a live conversion with the service down is unread, never blank, and noted
  const down = emon.engines();
  down.allowRemote(true);
  await down.add(cloud(url));
  const none = await emon.convert(png, { ocr: 'always', ports: { ocr: down.port() } });
  assert.ok(!none.json({ pretty: true }).includes('Hello'));
  assert.ok(down.notes().some((l) => l.includes('remote-unreachable')));
  none.dispose();
  ok('a remote adapter over fetch reads; its transcript replays byte for byte with the server down; with it down the page is unread');
}

// tesseract.js's adapter is an adapter of the Tesseract role
const t = tesseractAdapter({ createWorker: async () => { throw new Error('not here'); } });
assert.equal(t.engine, 1);
assert.equal(t.name, 'tesseract');
const e2 = emon.engines();
await e2.add(t);
assert.equal(e2.describe()[0].name, 'tesseract');
ok('tesseractAdapter registers as the Tesseract role');

// THE PACKS (P13.16, D896): the catalogue, the hook, verification, events and the app's download are the JS host's; what to do about a missing pack, `engines()` and `prepare()` are kin's.
{
  const cat = emon.engines().packs.catalogue;
  const pack = cat.packs.find((p) => p.id === 'tess-fast-eng');
  assert.ok(pack && pack.files.length === 1 && /^[0-9a-f]{64}$/.test(pack.files[0].sha), 'the catalogue holds tess-fast-eng with its SHA-256');
  const file = pack.files[0];
  const modelPath = path.resolve(process.env.EMON_TESS_ENG ?? '.cache/native/dl/eng.traineddata');
  const real = fs.existsSync(modelPath) ? new Uint8Array(fs.readFileSync(modelPath)) : null;
  assert.ok(real, `the English model is not at ${modelPath} (EMON_TESS_ENG)`);
  const tampered = real.slice();
  tampered[1000] ^= 1;
  const sawFiles = [];
  const packAdapter = (name = 'tesseract') => ({ name, engine: 1, needs: 1, packs: true, read: async (r, ctx) => { sawFiles.push([name, [...ctx.packs.keys()]]); return { words: [] }; }, close: () => {} });
  const fresh = async (...adapters) => {
    const g = emon.engines();
    for (const a of adapters) await g.add(a);
    return g;
  };
  delete process.env.EMON_OFFLINE;

  // kin's platform and ids reach the host
  assert.equal(cat.class, 'web');
  ok('the catalogue is the module\'s: class web, tess-fast-eng with its SHA-256');

  // mode never (the default): nothing is asked, nothing is fetched; the page is unread, never blank
  let g = await fresh(packAdapter());
  let asked = 0;
  g.packs.onPackNeeded(() => { asked++; return { action: 'provide', data: real }; });
  assert.equal(g.packs.mode, 'never');
  assert.equal(await g.port()(request(1)), null);
  assert.equal(asked, 0, 'never wins over the hook');
  assert.ok(g.notes().some((l) => l.includes('pack-missing:tess-fast-eng')));
  ok('mode never: the hook is not asked and the page is unread with pack-missing');

  // a hook that provides: verified, kept, handed to the adapter
  g = await fresh(packAdapter());
  g.packs.setMode('cache');
  g.packs.onPackNeeded((need) => {
    assert.equal(need.pack, 'tess-fast-eng');
    assert.equal(need.engine, 'tesseract');
    assert.equal(need.bytes, file.bytes);
    assert.equal(need.reason, 'conversion');
    return { action: 'provide', data: real };
  });
  assert.deepEqual(await g.port()(request(1)), { words: [] });
  assert.deepEqual(sawFiles.at(-1), ['tesseract', [file.name]]);
  assert.deepEqual(g.packs.installed(), [pack.code]);
  asked = 0;
  g.packs.onPackNeeded(() => { asked++; });
  await g.port()(request(1));
  assert.equal(asked, 0, 'a pack that is here is not asked for again');
  ok('a provided pack is verified, kept and handed to the adapter; present is used without asking');

  // tampered bytes are never used or kept
  g = await fresh(packAdapter());
  g.packs.setMode('cache');
  g.packs.onPackNeeded(() => ({ action: 'provide', data: tampered }));
  const reads = sawFiles.length;
  assert.equal(await g.port()(request(1)), null);
  assert.equal(sawFiles.length, reads);
  assert.deepEqual(g.packs.installed(), []);
  assert.ok(g.notes().some((l) => l.includes('pack-hash-mismatch:tess-fast-eng')));
  await assert.rejects(() => g.packs.install('tess-fast-eng', real.slice(1)), /pack-hash-mismatch/);
  ok('tampered bytes are refused, nothing is kept, the adapter never reads');

  // decline: unread; EMON_OFFLINE=1 wins over a hook that would provide
  g = await fresh(packAdapter());
  g.packs.setMode('auto');
  g.packs.onPackNeeded(() => ({ action: 'decline' }));
  assert.equal(await g.port()(request(1)), null);
  assert.ok(g.notes().some((l) => l.includes('pack-missing:tess-fast-eng')));
  asked = 0;
  g.packs.onPackNeeded(() => { asked++; return { action: 'provide', data: real }; });
  process.env.EMON_OFFLINE = '1';
  assert.equal(await g.port()(request(1)), null);
  assert.equal(asked, 0, 'offline wins over the hook');
  await assert.rejects(() => g.packs.ensure(['tess-fast-eng']), /EMON_OFFLINE/);
  delete process.env.EMON_OFFLINE;
  ok('decline is unread with pack-missing; EMON_OFFLINE=1 wins over a hook');

  // fetch with no fetcher: the library has no HTTP client
  g = await fresh(packAdapter());
  g.packs.setFetcher(null);
  g.packs.setMode('auto');
  g.packs.onPackNeeded(() => ({ action: 'fetch' }));
  assert.equal(await g.port()(request(1)), null);
  assert.ok(g.notes().some((l) => l.includes('pack-fetch-unavailable:tess-fast-eng')));
  ok('a fetch with no fetcher is pack-fetch-unavailable');

  // the app's download in auto with no hook; one progress stream; cancel
  g = await fresh(packAdapter());
  g.packs.setMode('auto');
  const events = [];
  g.packs.onPackEvent((ev) => { events.push(ev); });
  g.packs.setFetcher(async (info, f, progress) => {
    assert.equal(info.id, 'tess-fast-eng');
    progress(f.bytes >> 1);
    progress(f.bytes);
    return real;
  });
  assert.deepEqual(await g.port()(request(1)), { words: [] });
  assert.deepEqual(events.map((x) => x.kind), ['start', 'progress', 'progress', 'done']);
  assert.ok(events.every((x) => x.pack === 'tess-fast-eng' && x.initiator === 'library' && x.total === pack.bytes));
  assert.equal(events.at(-1).done, pack.bytes);
  ok('auto with no hook fetches through the app\'s fetcher; start, progress and done on one stream');

  g = await fresh(packAdapter());
  g.packs.setMode('auto');
  const ev2 = [];
  g.packs.onPackEvent((ev) => { ev2.push(ev.kind); return ev.kind === 'progress'; });
  g.packs.setFetcher(async (info, f, progress) => { progress(1); return real; });
  await assert.rejects(() => g.packs.ensure(['tess-fast-eng']), /pack-fetch-cancelled:tess-fast-eng/);
  assert.deepEqual(ev2, ['start', 'progress', 'cancelled']);
  assert.deepEqual(g.packs.installed(), []);
  g.packs.onPackEvent(() => {});
  g.packs.setFetcher(async () => tampered);
  await assert.rejects(() => g.packs.ensure(['tess-fast-eng']), /pack-hash-mismatch/);
  g.packs.setFetcher(async () => real);
  const seen = [];
  g.packs.onPackEvent((ev) => { seen.push([ev.kind, ev.initiator]); });
  await g.packs.ensure(['tess-fast-eng']);
  assert.deepEqual(seen.at(-1), ['done', 'app']);
  assert.deepEqual(g.packs.installed(), [pack.code]);
  ok('a listener cancels a fetch; a download that does not verify is not kept; ensure() reports as the app');

  // D933: the hook's request names each file with its SHA-256, size and URLs in priority order; the app's mirrors extend the defaults or replace them
  {
    g = await fresh(packAdapter());
    g.packs.setMode('cache');
    let got = null;
    g.packs.onPackNeeded((need) => { got = need.files; return { action: 'decline' }; });
    const r2 = `https://emon-packs.3sln.com/sha256/${file.sha}`;
    const gh = 'https://github.com/3sln/emon/releases/download/packs/tess-fast-eng@1-eng.traineddata';
    await g.port()(request(1));
    assert.deepEqual(got, [{ name: 'eng.traineddata', sha256: file.sha, bytes: 4113088, urls: [r2, gh] }]);
    g.packs.setMirrors(['https://cdn.example/p/', 'https://x.example/{id}/{rev}/{file}?h={sha}']);
    await g.port()(request(1));
    assert.deepEqual(got[0].urls, [r2, gh, `https://cdn.example/p/sha256/${file.sha}`, `https://x.example/tess-fast-eng/1/eng.traineddata?h=${file.sha}`]);
    g.packs.setMirrors(['https://cdn.example/p'], { replace: true });
    await g.port()(request(1));
    assert.deepEqual(got[0].urls, [`https://cdn.example/p/sha256/${file.sha}`]);
    ok('the hook request: each file with its name, SHA-256, size and URLs in priority order; mirrors extend or replace the defaults');
  }

  // D933: the default loader against a fake server (mirror one is down, mirror two serves it), the status of the pack through it, a mirror that serves other bytes, bytes the app provides, and the cache
  {
    const http = await import('node:http');
    const { httpPackFetcher } = await import('../../../host/js/src/packfetch.js');
    const { nodePackCache, pruneOlderRevs } = await import('../../../host/js/node/pack-cache.js');
    let body = real;
    const hits = { down: 0, good: 0 };
    const srv = http.createServer((req, res) => {
      if (req.url.startsWith('/down')) { hits.down++; res.writeHead(404).end(); return; }
      hits.good++;
      res.writeHead(200, { 'content-length': body.length });
      res.end(Buffer.from(body));
    });
    await new Promise((r) => srv.listen(0, '127.0.0.1', r));
    const base = `http://127.0.0.1:${srv.address().port}`;
    const cacheDir = fs.mkdtempSync(path.join(process.env.TMPDIR ?? '/tmp', 'emon-packs-js-'));
    try {
      const line = (st) => st.state + (st.state === 'downloading' && st.mirror ? '@' + st.mirror.replace(base, 'HOST') : '') + (st.state === 'failed' ? ':' + st.reason.split(':')[0] + ':' + st.willRetry : '');
      const track = (packs) => {
        const seq = [];
        packs.onPackStatus((st) => { const l = line(st); if (st.id === 'tess-fast-eng' && seq.at(-1) !== l) seq.push(l); });
        return seq;
      };
      g = await fresh(packAdapter());
      g.packs.setMode('auto');
      g.packs.setMirrors([`${base}/down/{id}`, `${base}/good/{sha}`], { replace: true });
      g.packs.setFetcher(httpPackFetcher(g.packs, { cache: nodePackCache(cacheDir) }));
      const seq = track(g.packs);
      assert.equal(g.packs.status('tess-fast-eng').state, 'missing');
      const targetSeen = [];
      g.packs.statusTarget.addEventListener('status', (ev) => targetSeen.push(ev.detail.state));
      await g.packs.ensure(['tess-fast-eng']);
      assert.deepEqual(seq, ['queued', 'downloading', `downloading@HOST/down/tess-fast-eng`, `downloading@HOST/good/${file.sha}`, 'verifying', 'ready']);
      assert.deepEqual([hits.down, hits.good], [1, 1]);
      assert.equal(targetSeen.at(-1), 'ready');
      assert.equal(g.packs.status('tess-fast-eng').state, 'ready');
      assert.deepEqual([g.packs.summary().busy, g.packs.summary().progress], [false, 1]);
      assert.ok(fs.existsSync(path.join(cacheDir, 'tess-fast-eng@1', 'eng.traineddata')), 'kept in the cache directory');
      // a second registry is served from the disk cache: no request
      const before = hits.good;
      g = await fresh(packAdapter());
      g.packs.setMode('auto');
      g.packs.setMirrors([`${base}/good/{sha}`], { replace: true });
      g.packs.setFetcher(httpPackFetcher(g.packs, { cache: nodePackCache(cacheDir) }));
      await g.packs.ensure(['tess-fast-eng']);
      assert.equal(hits.good, before, 'the cache answers');
      // a mirror that serves other bytes: failed with why, will retry, nothing kept
      body = tampered;
      const other = fs.mkdtempSync(path.join(process.env.TMPDIR ?? '/tmp', 'emon-packs-js-'));
      try {
        g = await fresh(packAdapter());
        g.packs.setMode('auto');
        g.packs.setMirrors([`${base}/good/{sha}`], { replace: true });
        g.packs.setFetcher(httpPackFetcher(g.packs, { cache: nodePackCache(other) }));
        const seqBad = track(g.packs);
        await assert.rejects(() => g.packs.ensure(['tess-fast-eng']), /pack-fetch-failed:tess-fast-eng/);
        assert.equal(seqBad.at(-1), 'failed:pack-fetch-failed:true');
        assert.match(g.packs.status('tess-fast-eng').reason, /other bytes/);
        assert.equal(g.packs.summary().busy, false);
        assert.ok(!fs.existsSync(path.join(other, 'tess-fast-eng@1')), 'nothing cached');
      } finally {
        fs.rmSync(other, { recursive: true, force: true });
      }
      // bytes the app provides pass through verifying to ready, or to failed
      for (const [data, want] of [[real, ['verifying', 'ready']], [tampered, ['verifying', 'failed:pack-hash-mismatch:false']]]) {
        g = await fresh(packAdapter());
        g.packs.setMode('cache');
        g.packs.onPackNeeded(() => ({ action: 'provide', data }));
        const sq = track(g.packs);
        await g.port()(request(1));
        assert.deepEqual(sq, want);
      }
      // revisions: an older one stays until the new one is whole; only older ones of that pack go
      for (const d of ['tess-fast-eng@0', 'tess-fast-eng@2', 'tess-fast-engx@0', 'tess-osd@0', 'tess-fast-eng']) fs.mkdirSync(path.join(cacheDir, d), { recursive: true });
      await pruneOlderRevs(cacheDir, 'tess-fast-eng', 1);
      const left = fs.readdirSync(cacheDir).sort();
      assert.deepEqual(left, ['tess-fast-eng', 'tess-fast-eng@1', 'tess-fast-eng@2', 'tess-fast-engx@0', 'tess-osd@0']);
      body = real;
      fs.mkdirSync(path.join(cacheDir, 'tess-fast-eng@0'), { recursive: true });
      fs.rmSync(path.join(cacheDir, 'tess-fast-eng@1'), { recursive: true });
      g = await fresh(packAdapter());
      g.packs.setMode('auto');
      g.packs.setMirrors([`${base}/good/{sha}`], { replace: true });
      g.packs.setFetcher(httpPackFetcher(g.packs, { cache: nodePackCache(cacheDir) }));
      await g.packs.ensure(['tess-fast-eng']);
      assert.ok(!fs.existsSync(path.join(cacheDir, 'tess-fast-eng@0')) && fs.existsSync(path.join(cacheDir, 'tess-fast-eng@1', 'eng.traineddata')), 'the older revision goes once the new one is whole');
      ok('the default loader: ordered mirrors, verified, cached; the status goes queued, downloading, verifying, ready; failure says why; provided bytes show verifying; older revisions pruned');
    } finally {
      srv.close();
      fs.rmSync(cacheDir, { recursive: true, force: true });
    }
  }

  // substitute: another adapter of the same engine, else unread
  const who = [];
  const second = { ...packAdapter('tess-alt'), read: async () => { who.push('alt'); return { words: [] }; } };
  g = await fresh(packAdapter(), second);
  g.packs.setMode('cache');
  g.packs.onPackNeeded(() => ({ action: 'substitute', engine: 'tess-alt' }));
  assert.deepEqual(await g.port()(request(1)), { words: [] });
  assert.deepEqual(who, ['alt']);
  g.packs.onPackNeeded(() => ({ action: 'substitute', engine: 'ppocr' }));
  await g.add({ name: 'ppocr', engine: 2, needs: 1, packs: false, read: async () => null });
  assert.equal(await g.port()(request(1)), null);
  assert.ok(g.notes().some((l) => l.includes('pack-substitute-differs:ppocr')));
  ok('a substitute is another adapter of the same engine; any other engine leaves the page unread');

  // engines() and prepare() are kin's, in the C ABI's shapes
  g = await fresh(packAdapter());
  g.packs.setMode('auto');
  let st = g.state();
  assert.equal(st.platform, 'web');
  assert.equal(st.mode, 'auto');
  assert.equal(st.offline, false);
  const tess = st.engines.find((x) => x.name === 'tesseract');
  assert.equal(tess.registered, true);
  assert.equal(tess.state, 'downloadable');
  assert.ok(tess.download_bytes > 0 && tess.needs.some((n) => n.id === 'tess-fast-eng' && n.installed === false));
  const ppo = st.engines.find((x) => x.name === 'ppocr-web');
  assert.equal(ppo.registered, false);
  assert.equal(ppo.reason, 'no adapter is registered for it');
  await g.packs.install('tess-fast-eng', real);
  st = g.state();
  const tess2 = st.engines.find((x) => x.name === 'tesseract');
  assert.equal(tess2.state, 'installed');
  assert.equal(tess2.download_bytes, 0);
  g.packs.setMode('never');
  process.env.EMON_OFFLINE = '1';
  assert.equal(g.state().offline, true);
  delete process.env.EMON_OFFLINE;
  ok('engines() states: registered, downloadable, installed, with sizes and reasons');

  g = await fresh(packAdapter());
  g.packs.setMode('auto');
  let pr = g.prepare({ ocr: 'auto' });
  assert.equal(pr.verdict, 'downloadable');
  assert.deepEqual(pr.languages, ['eng']);
  assert.ok(pr.missing >= 1 && pr.missing_bytes > 0 && pr.packs.some((x) => x.id === 'tess-fast-eng' && x.state === 'missing'));
  await g.packs.install('tess-fast-eng', real);
  pr = g.prepare({ ocr: 'auto' });
  assert.ok(pr.packs.some((x) => x.id === 'tess-fast-eng' && x.state === 'installed'));
  g.packs.setMode('never');
  assert.equal(g.prepare({ ocr: 'never' }).verdict, 'ready');
  assert.equal(g.prepare({ ocr: 'never' }).engines.length, 0);
  ok('prepare(): the verdict and the packs, as kin resolves them');
}


// ONE LIVE CONVERT through the registry: tesseract.js (Node) reads a scan, the registry routes, and the adapter reads with its own `langPath` (an adapter without `packs: true` brings its
// own models, as `tesseractAdapter` always has). Skipped, loudly, where tesseract.js or the sample is not installed.
{
  let T = null;
  try { T = createRequire(path.resolve('host/js/package.json'))('tesseract.js'); } catch { /* not installed */ }
  const sample = path.resolve('samples/image-statement.png');
  const lang = path.resolve('host/js/node_modules/@tesseract.js-data/eng/4.0.0_best_int');
  if (!T?.createWorker || !fs.existsSync(sample) || !fs.existsSync(lang)) {
    console.log('  SKIP live convert -- tesseract.js, its English data or samples/image-statement.png is not here');
  } else {
    const live = emon.engines();
    const adapter = tesseractAdapter({ createWorker: T.createWorker, languages: ['eng'], workerOptions: { langPath: lang, gzip: true, cacheMethod: 'none' } });
    await live.add(adapter);
    const states = live.state().engines.find((x) => x.name === 'tesseract');
    assert.equal(states.registered, true);
    const model = await emon.convert(new Uint8Array(fs.readFileSync(sample)), { ocr: 'always', ports: { ocr: live.port() } });
    const html = await model.html();
    assert.ok(html.length > 500 && /statement|account|balance/i.test(html), 'the scan was read through the registry');
    assert.deepEqual(live.notes(), []);
    await live.close();
    ok('a live convert through the registry (tesseract.js reads the scan)');
  }
}

await e.close();
await e2.close();
console.log(`engines: ${n} groups passed`);

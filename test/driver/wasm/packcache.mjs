// The JS pack cache (D940): the default store is picked by feature detection, the app's own store wins, and a store drops a pack's older revisions only once the new revision is whole and
// verified. No wasm: `node test/driver/wasm/packcache.mjs`. IndexedDB is a small fake of the calls the SDK makes.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { detectPackCache, httpPackFetcher, indexedDBPackCache, cacheStoragePackCache } from '../../../host/js/src/packfetch.js';
import { nodePackCache } from '../../../host/js/node/pack-cache.js';

let n = 0;
const ok = (what) => console.log('  ok   ' + what) || n++;
const sha = (b) => createHash('sha256').update(b).digest('hex');
const A = new Uint8Array([1, 2, 3]);
const B = new Uint8Array([4, 5]);
const pack = (rev) => ({ id: 'p', rev, files: [{ name: 'a', bytes: 3, sha: sha(A) }, { name: 'b', bytes: 2, sha: sha(B) }] });

const fakeIDB = () => {
  const data = new Map();
  const req = (fn) => {
    const r = {};
    queueMicrotask(() => { r.result = fn(); r.onsuccess?.(); });
    return r;
  };
  return {
    open() {
      const r = {};
      queueMicrotask(() => {
        r.result = {
          createObjectStore() {},
          transaction() {
            const tx = {};
            let last;
            tx.objectStore = () => {
              const wrap = (fn) => (...a) => (last = req(() => fn(...a)));
              return { get: wrap((k) => data.get(k)), put: wrap((v, k) => { data.set(k, v); }), delete: wrap((k) => { data.delete(k); }), getAllKeys: wrap(() => [...data.keys()]) };
            };
            setTimeout(() => { tx.result = last?.result; tx.oncomplete?.(); }, 0);
            return tx;
          },
        };
        r.onupgradeneeded?.();
        r.onsuccess?.();
      });
      return r;
    },
    data,
  };
};
// the fake's transaction reports `req.result` through the request object it returned
const idbOf = () => { const f = fakeIDB(); return { f, cache: indexedDBPackCache(f) }; };

// detection, under simulated globals
const never = () => { throw new Error('not loaded'); };
const fsOnly = async (kind) => ({ packCache: () => ({ kind }) });
assert.equal((await detectPackCache({ caches: { open() {} }, indexedDB: fakeIDB() }, never)).kind, 'cache-storage');
assert.equal((await detectPackCache({ indexedDB: fakeIDB() }, never)).kind, 'indexeddb');
assert.equal((await detectPackCache({ Deno: { version: {} }, process: { versions: { node: '22' } } }, fsOnly)).kind, 'deno');
assert.equal((await detectPackCache({ process: { versions: { node: '22' } } }, fsOnly)).kind, 'node');
assert.equal((await detectPackCache({ Bun: {} }, fsOnly)).kind, 'node');
assert.deepEqual(await detectPackCache({}, never), { kind: 'none', cache: null });
assert.equal((await detectPackCache({ process: { versions: { node: '22' } } }, never)).kind, 'none', 'a file-system module that will not load is no cache');
ok('detection picks Cache Storage, IndexedDB, Deno, Node/Bun in that order, and none when nothing is usable');

// the override wins, and with nothing usable there is a note and no caching
const packs = { urls: () => [], noteMirror() {} };
let asked = 0;
const mine = { get: async () => (asked++, A), put: async () => {} };
const progress = () => {};
const f1 = httpPackFetcher(packs, { cache: mine, env: { caches: { open: never } } });
assert.deepEqual(await f1(pack(1), pack(1).files[0], progress), A);
assert.equal(asked, 1, "the app's store answered");
const notes = [];
const f2 = httpPackFetcher(packs, { env: {}, note: (l) => notes.push(l) });
await assert.rejects(() => f2(pack(1), pack(1).files[0], progress), /no pack mirrors/);
assert.equal(notes.length, 1);
assert.match(notes[0], /unavailable/);
ok("the app's store wins over detection; with none usable the fetcher does not cache and notes it");

// prune after verify: the IndexedDB store
{
  const { f, cache } = idbOf();
  await cache.put(pack(1), pack(1).files[0], A);
  await cache.put(pack(1), pack(1).files[1], B);
  await cache.put(pack(3), pack(3).files[0], A);
  assert.deepEqual([...f.data.keys()].sort(), ['p@1/a', 'p@1/b', 'p@3/a'], 'a partial new revision deletes nothing');
  await cache.put(pack(3), pack(3).files[1], B);
  assert.deepEqual([...f.data.keys()].sort(), ['p@3/a', 'p@3/b'], 'the older revision goes once the new one is whole');
  assert.deepEqual(await cache.get(pack(3), pack(3).files[0]), A);
  assert.equal(await cache.get(pack(2), pack(2).files[0]), null);
  ok('IndexedDB store: bytes round trip; older revisions are pruned only when the new one is whole');
}

// prune after verify: Cache Storage (a Map-backed fake)
{
  const m = new Map();
  const c = {
    match: async (u) => (m.has(u) ? new Response(m.get(u)) : undefined),
    put: async (u, r) => { m.set(u, new Uint8Array(await r.arrayBuffer())); },
    keys: async () => [...m.keys()].map((url) => ({ url })),
    delete: async (r) => m.delete(r.url),
  };
  const cache = cacheStoragePackCache('x', { open: async () => c });
  for (const f of pack(1).files) await cache.put(pack(1), f, f.name === 'a' ? A : B);
  await cache.put(pack(2), pack(2).files[0], A);
  assert.equal(m.size, 3);
  await cache.put(pack(2), pack(2).files[1], B);
  assert.equal(m.size, 2);
  assert.deepEqual(await cache.get(pack(2), pack(2).files[1]), B);
  ok('Cache Storage store: older revisions pruned once the new one is whole');
}

// prune after verify: the Node file store
{
  const dir = fs.mkdtempSync(path.join(process.env.TMPDIR ?? os.tmpdir(), 'emon-packcache-'));
  try {
    const cache = nodePackCache(dir);
    for (const f of pack(1).files) await cache.put(pack(1), f, f.name === 'a' ? A : B);
    await cache.put(pack(2), pack(2).files[0], A);
    for (const d of ['px@0', 'q@0']) fs.mkdirSync(path.join(dir, d));
    assert.deepEqual(fs.readdirSync(dir).sort(), ['p@1', 'p@2', 'px@0', 'q@0']);
    await cache.put(pack(2), pack(2).files[1], B);
    assert.deepEqual(fs.readdirSync(dir).sort(), ['p@2', 'px@0', 'q@0'], 'only older revisions of that pack go');
    assert.deepEqual(await cache.get(pack(2), pack(2).files[0]), A);
    assert.equal(await cache.get(pack(9), pack(9).files[0]), null);
    ok('file store: atomic write, read back, older revisions of that pack pruned once the new one is whole');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}
console.log(`packcache: ${n} ok`);

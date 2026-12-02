// THE DEFAULT PACK LOADER, JavaScript host (D933; D913 keeps HTTP out of the pack machinery in `packs.js`, which only calls a fetcher). This is the turnkey layer: `Engines` installs it unless the
// app sets a fetcher of its own (`engines.packs.setFetcher(fn)`, or `setFetcher(null)` for none). It is `httpPackFetcher(packs, options)`, and an app can build one over its own `fetch`.
//
// It downloads with the platform's `fetch` (the browser's or Node's HTTPS stack and trust store), trying the file's URLs in priority order (`packs.urls`: the default mirror, the GitHub release
// asset, then the app's mirrors). It reports progress as the bytes arrive and stops when asked. It checks the size and SHA-256 itself and goes on to the next URL when a mirror gives other bytes;
// the registry verifies again. Plain `http://` is accepted only for a loopback host (a mirror on the development machine); everything else must be `https://`.
//
// THE CACHE (injected; standard types only, D940). `cache` is `{ get(pack, file) -> Promise<Uint8Array | null>, put(pack, file, bytes) -> Promise<void> }`: bytes in and out, keyed by the pack's id and rev, the file's name
// (and its sha, in `file`). A cache is trusted for nothing: what `get` returns is checked against the catalogue's size and SHA-256 again, and a `put` that fails is not a failed download. A cache keeps one
// revision of a pack apart from the others and drops the older revisions once the new one is whole (`put` knows `pack.files`: the "prune after verify"). The app can always pass its own.
// THE DEFAULT is chosen once, by feature detection (`detectPackCache`): Cache Storage (`caches`), else IndexedDB, in a browser or worker; else Deno's file system, else Node's or Bun's (the optional modules
// `@3sln/emon/deno-pack-cache` and `@3sln/emon/node-pack-cache`, loaded by dynamic `import()` only there; the `browser` condition of their `exports` is an empty stub, so a bundler for the web never sees
// `node:`); else NO cache (each pack is fetched and verified every time), with a note "pack cache: unavailable". This file names no file system.
import { sha256Hex } from './packs.js';

const isLoopback = (u) => ['localhost', '127.0.0.1', '[::1]', '::1'].includes(u.hostname);

const CACHE_ORIGIN = 'https://emon-packs.invalid';
const cacheUrl = (id, rev, name) => `${CACHE_ORIGIN}/${encodeURIComponent(id)}@${rev}/${encodeURIComponent(name)}`;

/**
 * A pack cache over Cache Storage (the browser's, a worker's, Deno's): one `Response` per file under a synthetic URL `<id>@<rev>/<file>`. Once every file of a revision is there, the cached files of the older
 * revisions of that pack are deleted (a newer one stays, and a failed or partial download deletes nothing). `null` where there is no `caches`.
 * @param name the cache's name (default `emon-packs`)
 */
export function cacheStoragePackCache(name = 'emon-packs', storage = globalThis.caches) {
  if (!storage?.open) return null;
  const open = () => storage.open(name);
  return {
    kind: 'cache-storage',
    async get(pack, file) {
      const res = await (await open()).match(cacheUrl(pack.id, pack.rev, file.name));
      return res ? new Uint8Array(await res.arrayBuffer()) : null;
    },
    async put(pack, file, bytes) {
      const c = await open();
      await c.put(cacheUrl(pack.id, pack.rev, file.name), new Response(bytes));
      for (const f of pack.files) if (!(await c.match(cacheUrl(pack.id, pack.rev, f.name)))) return;
      const prefix = `${CACHE_ORIGIN}/${encodeURIComponent(pack.id)}@`;
      for (const req of await c.keys()) {
        if (!req.url.startsWith(prefix)) continue;
        const rev = req.url.slice(prefix.length).split('/')[0];
        if (/^\d+$/.test(rev) && Number(rev) < pack.rev) await c.delete(req);
      }
    },
  };
}


const keyOf = (pack, name) => `${pack.id}@${pack.rev}/${name}`;
const revOf = (key, id) => {
  if (!key.startsWith(`${id}@`)) return null;
  const r = key.slice(id.length + 1).split('/')[0];
  return /^\d+$/.test(r) ? Number(r) : null;
};
const whole = async (pack, has) => {
  for (const f of pack.files) if (!(await has(f))) return false;
  return true;
};

/** A pack cache over IndexedDB (`indexedDB`, injectable): one record per file under `<id>@<rev>/<file>`; older revisions of the pack are deleted once the new one is whole. */
export function indexedDBPackCache(idb = globalThis.indexedDB, name = 'emon-packs') {
  if (!idb?.open) return null;
  const db = new Promise((resolve, reject) => {
    const r = idb.open(name, 1);
    r.onupgradeneeded = () => r.result.createObjectStore('files');
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
  const run = async (mode, fn) => {
    const d = await db;
    return new Promise((resolve, reject) => {
      const tx = d.transaction('files', mode);
      const req = fn(tx.objectStore('files'));
      tx.oncomplete = () => resolve(req.result);
      tx.onerror = tx.onabort = () => reject(tx.error);
    });
  };
  return {
    kind: 'indexeddb',
    async get(pack, file) {
      const v = await run('readonly', (st) => st.get(keyOf(pack, file.name)));
      return v ? new Uint8Array(v) : null;
    },
    async put(pack, file, bytes) {
      await run('readwrite', (st) => st.put(bytes.slice().buffer, keyOf(pack, file.name)));
      const keys = await run('readonly', (st) => st.getAllKeys());
      const have = new Set(keys);
      if (!(await whole(pack, async (f) => have.has(keyOf(pack, f.name))))) return;
      for (const k of keys) {
        const r = revOf(k, pack.id);
        if (r !== null && r < pack.rev) await run('readwrite', (st) => st.delete(k));
      }
    },
  };
}

/**
 * The default pack cache by what the runtime has. `env` is the global object (injectable for tests); `load(name)` imports an optional file-system module (`'node'`, `'deno'`).
 * @returns `{ kind: 'cache-storage' | 'indexeddb' | 'deno' | 'node' | 'none', cache }`
 */
export async function detectPackCache(env = globalThis, load = (n) => import(n === 'deno' ? '@3sln/emon/deno-pack-cache' : '@3sln/emon/node-pack-cache')) {
  const cs = cacheStoragePackCache('emon-packs', env.caches);
  if (cs) return { kind: 'cache-storage', cache: cs };
  const idb = indexedDBPackCache(env.indexedDB);
  if (idb) return { kind: 'indexeddb', cache: idb };
  const tryLoad = async (kind) => {
    try {
      const mod = await load(kind);
      const c = mod?.packCache?.(env);
      return c ? { kind, cache: c } : null;
    } catch {
      return null;
    }
  };
  if (env.Deno?.version) {
    const r = await tryLoad('deno');
    if (r) return r;
  }
  if (env.Bun || env.process?.versions?.node) {
    const r = await tryLoad('node');
    if (r) return r;
  }
  return { kind: 'none', cache: null };
}

/**
 * A fetcher `async (pack, file, progress) => Uint8Array` for `packs.setFetcher`.
 * @param packs the registry's `Packs` (its `urls` and `noteMirror`)
 * @param options `{ cache, fetch = globalThis.fetch, note }`: `cache` is the app's store (`null` for none); left out, `detectPackCache()` picks one on first use and `note(line)` hears "pack cache: unavailable" when there is none
 */
export function httpPackFetcher(packs, { cache, fetch = globalThis.fetch, note = () => {}, env = globalThis } = {}) {
  let chosen = cache === undefined ? null : Promise.resolve(cache);
  const getCache = () =>
    (chosen ??= detectPackCache(env).then((d) => {
      if (d.kind === 'none') note('pack cache: unavailable on this platform (no Cache Storage, IndexedDB or file system; each pack is fetched and verified every time)');
      return d.cache;
    }));
  return async (pack, file, progress) => {
    const cache = await getCache();
    const matches = async (b) => b.length === file.bytes && (await sha256Hex(b)) === file.sha;
    if (cache) {
      try {
        const have = await cache.get(pack, file);
        if (have && (await matches(have))) {
          progress(have.length);
          return have;
        }
      } catch {
        /* not cached */
      }
    }
    let last = new Error('no pack mirrors configured');
    for (const raw of packs.urls(pack.id, file.name)) {
      let u;
      try {
        u = new URL(raw);
      } catch {
        last = new Error(`${raw}: not a URL`);
        continue;
      }
      if (!(u.protocol === 'https:' || (u.protocol === 'http:' && isLoopback(u)))) {
        last = new Error(`${raw}: only https URLs are fetched`);
        continue;
      }
      packs.noteMirror(pack.id, raw);
      try {
        const res = await fetch(raw);
        if (res.status !== 200) throw new Error(`answered ${res.status}`);
        const chunks = [];
        let got = 0;
        const reader = res.body.getReader();
        for (;;) {
          const { done, value } = await reader.read();
          if (done) break;
          chunks.push(value);
          got += value.length;
          if (got > file.bytes) throw new Error("gave more bytes than the catalogue's size");
          if (progress(got)) {
            await reader.cancel();
            throw new Error('cancelled');
          }
        }
        const bytes = new Uint8Array(got);
        let at = 0;
        for (const c of chunks) {
          bytes.set(c, at);
          at += c.length;
        }
        if (!(await matches(bytes))) {
          last = new Error(`${raw}: gave other bytes than the catalogue pins`);
          continue;
        }
        if (cache) await cache.put(pack, file, bytes).catch(() => {}); // a cache that cannot be written is not a failed download
        return bytes;
      } catch (e) {
        if (e.message === 'cancelled') throw e;
        last = new Error(`${raw}: ${e.message}`);
      }
    }
    throw last;
  };
}

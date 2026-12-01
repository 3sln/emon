// THE DEFAULT PACK LOADER, JavaScript host (D933; D913 keeps HTTP out of the pack machinery in `packs.js`, which only calls a fetcher). This is the turnkey layer: `Engines` installs it unless the
// app sets a fetcher of its own (`engines.packs.setFetcher(fn)`, or `setFetcher(null)` for none). It is `httpPackFetcher(packs, options)`, and an app can build one over its own `fetch`.
//
// It downloads with the platform's `fetch` (the browser's or Node's HTTPS stack and trust store), trying the file's URLs in priority order (`packs.urls`: the default mirror, the GitHub release
// asset, then the app's mirrors). It reports progress as the bytes arrive and stops when asked. It checks the size and SHA-256 itself and goes on to the next URL when a mirror gives other bytes;
// the registry verifies again. Plain `http://` is accepted only for a loopback host (a mirror on the development machine); everything else must be `https://`.
//
// THE CACHE. In Node the files are also kept on disk (`cacheDir`: `$EMON_PACK_CACHE`, else the user's cache directory; `null` for none): `<cacheDir>/<id>@<rev>/<file>`, written atomically (a temporary
// file, then a rename), verified again when read. Once every file of a revision is there, the directories of the older revisions of that pack are deleted (a newer one stays, and a failed or partial
// download never deletes anything). A browser has no file system: a pack lives in memory for the page's life, and the HTTP cache is the browser's.
import { sha256Hex } from './packs.js';

const isLoopback = (u) => ['localhost', '127.0.0.1', '[::1]', '::1'].includes(u.hostname);

/** The cache directory when nobody names one (Node): `$EMON_PACK_CACHE`, else the platform's user cache directory. `null` where there is no file system. */
export function defaultCacheDir() {
  const proc = globalThis.process;
  if (!proc?.versions?.node || !proc.env) return null;
  const env = proc.env;
  if (env.EMON_PACK_CACHE) return env.EMON_PACK_CACHE;
  if (proc.platform === 'darwin' && env.HOME) return `${env.HOME}/Library/Caches/emon/packs`;
  if (proc.platform === 'win32' && env.LOCALAPPDATA) return `${env.LOCALAPPDATA}\\emon\\packs`;
  if (env.XDG_CACHE_HOME) return `${env.XDG_CACHE_HOME}/emon/packs`;
  return env.HOME ? `${env.HOME}/.cache/emon/packs` : null;
}

/** Deletes the directories of revisions of `id` older than `rev` under `dir`. Called only after `rev` is whole and verified. A newer revision and everything not `<id>@<number>` stays. */
export async function pruneOlderRevs(dir, id, rev) {
  const fs = await import('node:fs/promises');
  let names;
  try {
    names = await fs.readdir(dir);
  } catch {
    return;
  }
  for (const n of names) {
    const m = n.startsWith(`${id}@`) && /^\d+$/.test(n.slice(id.length + 1)) ? Number(n.slice(id.length + 1)) : null;
    if (m !== null && m < rev) await fs.rm(`${dir}/${n}`, { recursive: true, force: true });
  }
}

/**
 * A fetcher `async (pack, file, progress) => Uint8Array` for `packs.setFetcher`.
 * @param packs the registry's `Packs` (its `urls` and `noteMirror`)
 * @param options `{ cacheDir = defaultCacheDir(), fetch = globalThis.fetch }`
 */
export function httpPackFetcher(packs, { cacheDir = defaultCacheDir(), fetch = globalThis.fetch } = {}) {
  return async (pack, file, progress) => {
    const dir = cacheDir ? `${cacheDir}/${pack.id}@${pack.rev}` : null;
    const fs = dir ? await import('node:fs/promises') : null;
    const matches = async (b) => b.length === file.bytes && (await sha256Hex(b)) === file.sha;
    if (dir) {
      try {
        const have = new Uint8Array(await fs.readFile(`${dir}/${file.name}`));
        if (await matches(have)) {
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
        if (dir) await keep(fs, dir, pack, file, bytes);
        return bytes;
      } catch (e) {
        if (e.message === 'cancelled') throw e;
        last = new Error(`${raw}: ${e.message}`);
      }
    }
    throw last;
  };
}

// Write one file atomically; when every file of the revision is there, the older revisions go.
async function keep(fs, dir, pack, file, bytes) {
  try {
    await fs.mkdir(dir, { recursive: true });
    const tmp = `${dir}/${file.name}.part${globalThis.process.pid}`;
    await fs.writeFile(tmp, bytes);
    await fs.rename(tmp, `${dir}/${file.name}`);
    for (const f of pack.files) {
      const st = await fs.stat(`${dir}/${f.name}`).catch(() => null);
      if (!st || st.size !== f.bytes) return;
    }
    await pruneOlderRevs(dir.slice(0, dir.lastIndexOf('/')), pack.id, pack.rev);
  } catch {
    /* a cache that cannot be written is not a failed download */
  }
}

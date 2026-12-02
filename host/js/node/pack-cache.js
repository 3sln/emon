// OPTIONAL, Node and Bun: the file-system pack cache (`@3sln/emon/node-pack-cache`; D940). The SDK loads it by dynamic `import()` only after detecting Node or Bun, never in a browser (the `browser`
// condition of the export is an empty stub), and an app can import it itself or pass its own store to `httpPackFetcher(packs, { cache })`. See `fs-store.js` for the layout.
import * as fs from 'node:fs/promises';
import { fsPackCache, pruneOlderRevs as prune } from './fs-store.js';

const ops = {
  readFile: async (p) => new Uint8Array(await fs.readFile(p)),
  writeFile: (p, b) => fs.writeFile(p, b),
  mkdir: (p) => fs.mkdir(p, { recursive: true }),
  rename: (a, b) => fs.rename(a, b),
  size: async (p) => (await fs.stat(p).catch(() => null))?.size ?? null,
  list: (d) => fs.readdir(d),
  remove: (p) => fs.rm(p, { recursive: true, force: true }),
};

/** The directory when nobody names one: `$EMON_PACK_CACHE`, else the platform's user cache directory; `null` if there is none. */
export function defaultCacheDir(env = globalThis.process?.env, platform = globalThis.process?.platform) {
  if (!env) return null;
  if (env.EMON_PACK_CACHE) return env.EMON_PACK_CACHE;
  if (platform === 'darwin' && env.HOME) return `${env.HOME}/Library/Caches/emon/packs`;
  if (platform === 'win32' && env.LOCALAPPDATA) return `${env.LOCALAPPDATA}\\emon\\packs`;
  if (env.XDG_CACHE_HOME) return `${env.XDG_CACHE_HOME}/emon/packs`;
  return env.HOME ? `${env.HOME}/.cache/emon/packs` : null;
}

/** Deletes the directories of revisions of `id` older than `rev` under `dir`. */
export const pruneOlderRevs = (dir, id, rev) => prune(ops, dir, id, rev);

/** A pack cache in `dir`; null when there is no directory. */
export function nodePackCache(dir = defaultCacheDir()) {
  return dir ? fsPackCache(ops, dir, 'node', String(globalThis.process?.pid ?? 0)) : null;
}

/** What `detectPackCache` calls. */
export const packCache = () => nodePackCache();

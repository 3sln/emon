// OPTIONAL, Deno: the file-system pack cache over Deno's own API (`@3sln/emon/deno-pack-cache`; D940). Loaded by dynamic `import()` after detecting Deno. Directory: `$EMON_PACK_CACHE`, else
// `$XDG_CACHE_HOME/emon/packs`, else `$HOME/.cache/emon/packs` (needs `--allow-env` and `--allow-read --allow-write` for it).
import { fsPackCache } from './fs-store.js';

const D = () => globalThis.Deno;
const ops = {
  readFile: (p) => D().readFile(p),
  writeFile: (p, b) => D().writeFile(p, b),
  mkdir: (p) => D().mkdir(p, { recursive: true }),
  rename: (a, b) => D().rename(a, b),
  size: async (p) => (await D().stat(p).catch(() => null))?.size ?? null,
  list: async (d) => {
    const out = [];
    for await (const e of D().readDir(d)) out.push(e.name);
    return out;
  },
  remove: (p) => D().remove(p, { recursive: true }).catch(() => {}),
};

export function defaultCacheDir() {
  const env = (k) => {
    try {
      return D().env.get(k) || null;
    } catch {
      return null;
    }
  };
  return env('EMON_PACK_CACHE') ?? (env('XDG_CACHE_HOME') ? `${env('XDG_CACHE_HOME')}/emon/packs` : env('HOME') ? `${env('HOME')}/.cache/emon/packs` : null);
}

export function denoPackCache(dir = defaultCacheDir()) {
  return dir ? fsPackCache(ops, dir, 'deno') : null;
}

export const packCache = () => denoPackCache();

// A pack cache over an injected file-system adapter (D940): shared by `pack-cache.js` (Node and Bun) and `pack-cache-deno.js`. It imports nothing.
// `ops`: `{ readFile(path) -> Uint8Array, writeFile(path, bytes), mkdir(path), rename(from, to), size(path) -> number | null, list(dir) -> string[], remove(dir) }`.
// Files are `<dir>/<id>@<rev>/<file>`, written atomically (a temporary file, then a rename); once every file of a revision is there, the directories of the pack's older revisions are deleted
// (a newer one, other packs and anything not `<id>@<number>` stay; a failed or partial download deletes nothing).

/** Deletes the directories of revisions of `id` older than `rev` under `dir`. */
export async function pruneOlderRevs(ops, dir, id, rev) {
  let names;
  try {
    names = await ops.list(dir);
  } catch {
    return;
  }
  for (const n of names) {
    const m = n.startsWith(`${id}@`) && /^\d+$/.test(n.slice(id.length + 1)) ? Number(n.slice(id.length + 1)) : null;
    if (m !== null && m < rev) await ops.remove(`${dir}/${n}`);
  }
}

export function fsPackCache(ops, dir, kind, tag = '0') {
  return {
    kind,
    async get(pack, file) {
      try {
        return await ops.readFile(`${dir}/${pack.id}@${pack.rev}/${file.name}`);
      } catch {
        return null;
      }
    },
    async put(pack, file, bytes) {
      const d = `${dir}/${pack.id}@${pack.rev}`;
      await ops.mkdir(d);
      const tmp = `${d}/${file.name}.part${tag}`;
      await ops.writeFile(tmp, bytes);
      await ops.rename(tmp, `${d}/${file.name}`);
      for (const f of pack.files) if ((await ops.size(`${d}/${f.name}`)) !== f.bytes) return;
      await pruneOlderRevs(ops, dir, pack.id, pack.rev);
    },
  };
}

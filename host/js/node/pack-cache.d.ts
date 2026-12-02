import type { PackCache } from '../src/index.js';
export function defaultCacheDir(): string | null;
export function pruneOlderRevs(dir: string, id: string, rev: number): Promise<void>;
export function nodePackCache(dir?: string | null): PackCache | null;
export function packCache(): PackCache | null;

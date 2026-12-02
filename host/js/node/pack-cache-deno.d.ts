import type { PackCache } from '../src/index.js';
export function defaultCacheDir(): string | null;
export function denoPackCache(dir?: string | null): PackCache | null;
export function packCache(): PackCache | null;

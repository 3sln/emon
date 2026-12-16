import { readFile } from 'node:fs/promises';
import { loadEmbedding } from './embedding.js';
import { createFinancialEmbeddingRecognizer } from './embedding-recognizer.js';

export { loadEmbedding, createFinancialEmbeddingRecognizer };

// THE NODE ENTRY (the package's `node` export condition): the bundled files are read from disk. Browsers and other
// runtimes get `embedding-package.js`, which fetches them.

/** Load the embedding bundled with the optional add-on. */
export async function loadBundledFinancialEmbedding() {
  const [manifest, weights] = await Promise.all([
    readFile(new URL('./model/manifest.json', import.meta.url), 'utf8'), readFile(new URL('./model/weights.i8', import.meta.url)),
  ]);
  return loadEmbedding(JSON.parse(manifest), weights);
}

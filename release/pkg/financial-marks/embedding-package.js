import { loadEmbedding } from './embedding.js';
import { createFinancialEmbeddingRecognizer } from './embedding-recognizer.js';

export { loadEmbedding, createFinancialEmbeddingRecognizer };

// THE BROWSER ENTRY (and any runtime with `fetch`): it names no Node module, so a bundler need not shim one. Node
// resolves `embedding-package.node.js` through the package's `node` export condition, which reads the files directly.

/** Load the embedding bundled with the optional add-on. */
export async function loadBundledFinancialEmbedding() {
  const [manifest, weights] = await Promise.all([
    fetch(new URL('./model/manifest.json', import.meta.url)), fetch(new URL('./model/weights.i8', import.meta.url)),
  ]);
  if (!manifest.ok || !weights.ok) {
    throw new Error(`Could not load the bundled financial embedding (${manifest.status}, ${weights.status})`);
  }
  return loadEmbedding(await manifest.json(), await weights.arrayBuffer());
}

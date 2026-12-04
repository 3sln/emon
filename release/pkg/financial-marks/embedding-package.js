import { loadEmbedding } from './embedding.js';
import { createFinancialEmbeddingRecognizer } from './embedding-recognizer.js';

export { loadEmbedding, createFinancialEmbeddingRecognizer };

/** Load the embedding bundled with the optional add-on in Node or a browser. */
export async function loadBundledFinancialEmbedding() {
  const manifestUrl = new URL('./model/manifest.json', import.meta.url);
  const weightsUrl = new URL('./model/weights.i8', import.meta.url);
  if (manifestUrl.protocol === 'file:' && globalThis.process?.versions?.node) {
    const { readFile } = await import('node:fs/promises');
    const [manifest, weights] = await Promise.all([readFile(manifestUrl, 'utf8'), readFile(weightsUrl)]);
    return loadEmbedding(JSON.parse(manifest), weights);
  }
  const [manifest, weights] = await Promise.all([fetch(manifestUrl), fetch(weightsUrl)]);
  if (!manifest.ok || !weights.ok) {
    throw new Error(`Could not load the bundled financial embedding (${manifest.status}, ${weights.status})`);
  }
  return loadEmbedding(await manifest.json(), await weights.arrayBuffer());
}

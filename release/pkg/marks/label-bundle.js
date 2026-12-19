import { labelKernel } from './labels.js';

let kernel;
export function loadLabelKernel() {
  return kernel ??= (async () => {
    const url = new URL('./marks.wasm', import.meta.url);
    const bytes = url.protocol === 'file:' && globalThis.process?.versions?.node
      ? await (await import('node:fs/promises')).readFile(url).catch(error => {
        if (error.code !== 'ENOENT') throw error;
        return import('node:fs/promises').then(({ readFile }) => readFile(new URL('../../../.cache/marks-kin/marks.wasm', import.meta.url)));
      })
      : await (await fetch(url)).arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes);
    return labelKernel(instance.exports);
  })().catch(error => {
    kernel = undefined;
    throw error;
  });
}

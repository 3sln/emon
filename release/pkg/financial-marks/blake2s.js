import { loadLabelKernel } from './label-bundle.js';
const kernel = await loadLabelKernel();

export const blake2s32 = kernel.digest;

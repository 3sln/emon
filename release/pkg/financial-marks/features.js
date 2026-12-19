// Compatibility exports for the historical classifier and fixture tools.
import { loadLabelKernel } from './label-bundle.js';
const kernel = await loadLabelKernel();

export const features = kernel.features;
export const normalizeLabel = kernel.normalize;

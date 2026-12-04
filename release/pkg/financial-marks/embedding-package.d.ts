import type { MarkRecognizer } from '@3sln/emon-marks';

export interface FinancialEmbedding {
  readonly model: string;
  readonly dimensions: number;
  embed(text: string): Float64Array | undefined;
}

interface EmbeddingManifestBase {
  readonly format: 'emon-label-embedding/1';
  readonly model: string;
  readonly buckets: number;
  readonly dimensions: number;
  readonly weights_sha256: string;
  readonly bias?: readonly number[];
}

export type FinancialEmbeddingManifest = EmbeddingManifestBase & (
  | { readonly weight_scale: number; readonly weight_scales?: never }
  | { readonly weight_scale?: never; readonly weight_scales: readonly number[] }
);

export interface FinancialEmbeddingTerm {
  readonly text: string;
  /** Inclusive cosine cutoff in [-1, 1]. */
  readonly minCosine: number;
}

export interface FinancialEmbeddingRule {
  readonly include: readonly FinancialEmbeddingTerm[];
  readonly exclude?: readonly FinancialEmbeddingTerm[];
}

export type FinancialEmbeddingMarks = Readonly<Record<string, FinancialEmbeddingRule>>;

/** Load a standalone projection and verify its packed int8 weights. */
export function loadEmbedding(manifest: FinancialEmbeddingManifest, weights: ArrayBuffer | Uint8Array): Promise<FinancialEmbedding>;

/** Load the projection bundled with the optional add-on. */
export function loadBundledFinancialEmbedding(): Promise<FinancialEmbedding>;

/** Emit every tag with a matching include term and no matching exclude term. */
export function createFinancialEmbeddingRecognizer(embedding: FinancialEmbedding, options: {
  readonly mark: FinancialEmbeddingMarks;
}): MarkRecognizer;

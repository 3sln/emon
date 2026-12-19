import type { MarkRecognizer } from '@3sln/emon-marks';

export interface FinancialEmbedding {
  readonly model: string;
  readonly dimensions: number;
  embed(text: string): Float64Array | undefined;
  /** Concatenated fixed-point Q30 vectors. */
  vectors(text: string, ocrFold?: boolean): Int32Array;
  /** Maximum cosine across the supplied scoring vectors. */
  cosine(vectors: Int32Array, term: Int32Array): number | undefined;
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

/** What the recognizer returns for a candidate: one entry per matching tag. */
export interface FinancialEmbeddingRecognition {
  readonly tag: string;
  /** The cosine of the nearest matching include term, clamped to [0, 1]. */
  readonly confidence: number;
  /** That include term's text. */
  readonly term: string;
}

/**
 * Emit every tag with a matching include term and no matching exclude term, with the nearest term's cosine as its
 * `confidence`. It reads label candidates; a recognizer that needs other spans can wrap it with `input: 'block'`.
 */
export function createFinancialEmbeddingRecognizer(embedding: FinancialEmbedding, options: {
  readonly mark: FinancialEmbeddingMarks;
  readonly ocrFold?: boolean;
}): MarkRecognizer;

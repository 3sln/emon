// THE CLASSIFIER REFERENCE (index.js), not the published API. `@3sln/emon-marks-financial` exports the embedding recognizer
// (embedding-package.d.ts); this role-based classifier stays in the repository as the reference its tests and the replay
// studies compare against, and its recognitions carry no span or confidence: each tag marks the whole candidate.
import type { MarkRecognizer } from '@3sln/emon-marks';

export type FinancialRole = 'payable_total' | 'transaction_date' | 'transaction_time';
export type FinancialRoleTags = Readonly<Partial<Record<FinancialRole, string>>>;
export type FinancialMarkAliases = Readonly<Record<string, readonly string[]>>;

export type FinancialMarkConfiguration =
  | { readonly roleTags: FinancialRoleTags; readonly mark?: never }
  | { readonly mark: FinancialMarkAliases; readonly roleTags?: never };

export interface FinancialWeightsManifest {
  readonly buckets: number;
  readonly roles: readonly string[];
  readonly bias: readonly number[];
  readonly weight_scale: number;
  readonly sha256: string;
}

export interface FinancialLabelManifest extends FinancialWeightsManifest {
  readonly payable_min_probability: number;
  readonly payable_min_margin: number;
}

export interface FinancialTemporalHead {
  readonly manifest: FinancialWeightsManifest & { readonly min_probability: number };
  readonly weights: ArrayBuffer | Uint8Array;
}

export interface FinancialPackHead<T> {
  readonly offset: number;
  readonly length: number;
  readonly model: T;
}

export interface FinancialPackManifest {
  readonly format: 'emon-financial-label-pack/1';
  readonly model: string;
  readonly heads: {
    readonly financial_roles: FinancialPackHead<FinancialLabelManifest>;
    readonly transaction_date?: FinancialPackHead<FinancialTemporalHead['manifest']>;
    readonly transaction_time?: FinancialPackHead<FinancialTemporalHead['manifest']>;
  };
}

/** Load the verified model bundled with the optional financial add-on. */
export function loadBundledFinancialMarkPack(options: FinancialMarkConfiguration): Promise<MarkRecognizer>;

/** Load one shared financial mark pack, verifying its weights. */
export function loadFinancialMarkPack(options: FinancialMarkConfiguration & {
  readonly manifest: FinancialPackManifest;
  readonly weights: ArrayBuffer | Uint8Array;
}): Promise<MarkRecognizer>;

/** Load a verified int8 financial label model as an Emon mark recognizer (each recognition is `{ tag }`). */
export function createFinancialMarkRecognizer(options: FinancialMarkConfiguration & {
  readonly manifest: FinancialLabelManifest;
  readonly weights: ArrayBuffer | Uint8Array;
  readonly temporal?: Readonly<Partial<Record<'transaction_date' | 'transaction_time', FinancialTemporalHead>>>;
}): Promise<MarkRecognizer>;

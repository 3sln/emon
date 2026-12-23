import type { Emon, Input, InputWithPassword, ReadingOptions } from './index.js';

export interface PrintedField {
  value: string;
  valueWord: number;
  valueEnd: number;
  /** Second half-open word range for a wrapped description or split amount. */
  continuationWord?: number;
  continuationEnd?: number;
  box: number[];
  sources: { word: number; page: number; run: number; box: number[] }[];
}
export type Annotations = Record<string, unknown> & { role?: string };
export interface SemanticCell extends PrintedField {
  column: string;
  fieldId?: number;
}
export interface SemanticRow {
  annotations: Annotations;
  cells: SemanticCell[];
  children?: SemanticRow[];
}
export interface SemanticColumn {
  key: string;
  annotations: Annotations & {
    type?: string;
    currency?: string | null;
    currencySource?: string;
    defaultSign?: -1 | 1;
    headerWord?: number;
  };
}
export interface SemanticTable {
  annotations: Annotations;
  columns: SemanticColumn[];
  rows: SemanticRow[];
}
export interface SemanticSection { page: number; tables: SemanticTable[] }
export interface FieldReading extends PrintedField {
  /** Complete amount supporting a clipped total. valueWord still locates the fragment. */
  supportWord?: number;
  inference?: string;
  fieldId: number;
  fieldKey: string;
  sensitivity: string;
  role: string;
  label: string;
  labelWords: [number, number];
  selected: boolean;
  score: number;
  [key: string]: unknown;
}
export function interpretOcr(emon: Emon, reading: {
  runs?: {id: number; pass: string}[];
  words: {page: number; line: number; box: number[]; confidence: number; run: number; text: string}[];
}, shards: Iterable<string>, options?: {localeGuess?: string}): {
  labels: {role: string; labelWords: [number, number]; label: string}[];
  sections: SemanticSection[];
  rows: (FieldReading & {alternatives: FieldReading[]; scoreMargin: number | null; conflict: boolean})[];
  locale: string | null;
  [key: string]: unknown;
};

export interface DocumentNode {
  id?: number;
  kind: string;
  metadata?: Record<string, string | number>[];
  children?: DocumentNode[];
  inlines?: DocumentNode[];
  [key: string]: unknown;
}
export interface Document {
  body: DocumentNode;
  furniture: {
    id: number;
    template?: string;
    pages?: number[];
    children?: DocumentNode[];
    metadata?: DocumentNode['metadata'];
    [key: string]: unknown;
  }[];
  pages: {n: number; w: number; h: number; [key: string]: unknown}[];
  [key: string]: unknown;
}
export interface Index {
  /** Projected word IDs map to original words or appended price observations. */
  priceRows?: {
    originalCount: number;
    sourceIds: number[];
    observations: {
      id: number; region: number; kind: 'merged' | 'upper' | 'lower' | 'alternative';
      page: number; run: number; line: number; confidence: number; box: number[]; text: string;
    }[];
  };
  facets: {key: string; node: number; metadata: number; parent?: number}[];
  sources: {word: number; page: number; box: number[]; [key: string]: unknown}[];
  context: ReturnType<typeof interpretOcr> & {bindingLimited: boolean};
}
/** Experimental born-digital PDF resolution with the interpretation Wasm build. */
export function resolvePdf(emon: Emon, pdf: Uint8Array, shards: Iterable<string>,
  options?: {localeGuess?: string}): {document: Document; index: Index};

/** Resolve live or replayed pages. Live images may request bounded price rereads. */
export function resolveDocument(emon: Emon, input: Input | InputWithPassword | readonly Input[],
  shards: Iterable<string>, options: ReadingOptions & {localeGuess?: string; output: 'utf8'}): Promise<Uint8Array>;
export function resolveDocument(emon: Emon, input: Input | InputWithPassword | readonly Input[],
  shards: Iterable<string>, options?: ReadingOptions & {localeGuess?: string; output?: 'object'}): Promise<{document: Document; index: Index}>;

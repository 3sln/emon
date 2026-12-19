/** Raw label aliases keyed by the tag to emit. */
export type MarkAliases = Readonly<Record<string, readonly string[]>>;

/** A candidate's text and its Unicode-scalar span in a Model block. */
export interface MarkCandidate {
  readonly nodeId: number;
  readonly kind: string;
  readonly text: string;
  readonly start: number;
  readonly length: number;
  readonly path: readonly number[];
  /** Detected document profile, when available. */
  readonly profile?: string;
}

export interface MarkRecognition {
  readonly tag: string;
  /** Calibrated confidence from 0 to 1, when the recognizer supplies one. */
  readonly confidence?: number;
  readonly term?: string;
  /** Optional subspan of the candidate text, measured in Unicode scalars. */
  readonly span?: { readonly start: number; readonly length: number };
}

/** A tag on a Model node's text. Span offsets count Unicode scalars. */
export interface ModelMark extends Omit<MarkRecognition, 'span'> {
  readonly source: string;
  readonly start: number;
  readonly length: number;
}

export interface ModelBlock {
  readonly id: number;
  readonly kind: string;
  readonly text?: string;
  /** Unicode-scalar offsets of layout breaks within text. */
  readonly textBreaks?: readonly number[];
  readonly children?: readonly ModelBlock[];
  readonly marks?: readonly ModelMark[];
}

export interface ModelJson {
  readonly emon: string;
  readonly body: ModelBlock;
  readonly profile?: string;
}

export interface LiveModel<T> {
  object(): ModelJson;
  withMarks(marks: ReadonlyMap<number, readonly ModelMark[]>): T;
}

export type RecognizeMark = (candidate: MarkCandidate) => readonly MarkRecognition[] | Promise<readonly MarkRecognition[]>;

export interface MarkRecognizer {
  /** Tags this configured recognizer can emit. */
  readonly outputTags: readonly string[];
  /** Whole text blocks let a recognizer find its own spans. Default is `label`. */
  readonly input?: 'label' | 'block';
  /** Called once per annotation pass for this recognizer. */
  initialize(document: ModelJson): RecognizeMark | Promise<RecognizeMark>;
}

/** Registrations keyed by the source name recorded in output. */
export type MarkRecognizers = Readonly<Record<string, MarkRecognizer>>;

/** Try exact raw aliases and one conservative OCR edit. */
export function createOcrMarkRecognizer(mark: MarkAliases): MarkRecognizer;

export interface AnnotateOptions {
  readonly recognizers: MarkRecognizers;
}

/** Return a copy of saved Model JSON with the selected recognizers' marks refreshed. */
export function annotate<T extends ModelJson>(document: T, options: AnnotateOptions): Promise<Omit<T, 'emon' | 'body'> & ModelJson>;
/** Return a live Model with the selected recognizers' marks refreshed. */
export function annotate<T>(model: LiveModel<T>, options: AnnotateOptions): Promise<T>;

export type GlossaryCategoryId = 'audio_basics' | 'app_features';

export interface GlossaryTermCopy {
  readonly term: string;
  readonly badge?: string;
  readonly oneLiner: string;
  readonly detail: string;
  readonly tip?: string;
}

export interface GlossaryTermEntry {
  readonly id: string;
  readonly category: GlossaryCategoryId;
  readonly zh: GlossaryTermCopy;
  readonly en: GlossaryTermCopy;
  readonly keywords: readonly string[];
}

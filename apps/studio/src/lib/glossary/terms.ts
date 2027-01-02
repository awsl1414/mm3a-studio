import type { StudioLocale } from '../i18n/types';
import { APP_FEATURES_GLOSSARY_TERMS } from './app-features';
import { AUDIO_BASICS_GLOSSARY_TERMS } from './audio-basics';
import type { GlossaryCategoryId, GlossaryTermCopy, GlossaryTermEntry } from './types';

export type { GlossaryCategoryId, GlossaryTermCopy, GlossaryTermEntry };

export const GLOSSARY_CATEGORIES: readonly GlossaryCategoryId[] = ['audio_basics', 'app_features'];

export const GLOSSARY_TERMS: readonly GlossaryTermEntry[] = [
  ...AUDIO_BASICS_GLOSSARY_TERMS,
  ...APP_FEATURES_GLOSSARY_TERMS,
];

export const GLOSSARY_CATEGORY_COUNTS: Readonly<Record<GlossaryCategoryId, number>> = {
  audio_basics: GLOSSARY_TERMS.filter((entry) => entry.category === 'audio_basics').length,
  app_features: GLOSSARY_TERMS.filter((entry) => entry.category === 'app_features').length,
};

export function getGlossaryTermCopy(
  entry: GlossaryTermEntry,
  locale: StudioLocale,
): GlossaryTermCopy {
  return locale === 'en-US' ? entry.en : entry.zh;
}

function normalizeSearchToken(raw: string): string {
  // 仅折叠汉字相邻空白（如「Q 值」与「Q值」等价），保留英文单词边界避免跨词误命中
  return raw
    .trim()
    .toLowerCase()
    .replace(/(?<=[\u4e00-\u9fff])\s+|\s+(?=[\u4e00-\u9fff])/g, '');
}

export function matchesGlossaryQuery(entry: GlossaryTermEntry, rawQuery: string): boolean {
  const trimmed = rawQuery.trim().toLowerCase();
  if (!trimmed) return true;
  const compact = normalizeSearchToken(rawQuery);

  const fields = [
    entry.id,
    entry.zh.term,
    entry.zh.badge ?? '',
    entry.zh.oneLiner,
    entry.zh.detail,
    entry.zh.tip ?? '',
    entry.en.term,
    entry.en.badge ?? '',
    entry.en.oneLiner,
    entry.en.detail,
    entry.en.tip ?? '',
    ...entry.keywords,
  ];

  return fields.some((field) => {
    const lower = field.toLowerCase();
    return lower.includes(trimmed) || normalizeSearchToken(lower).includes(compact);
  });
}

export function filterGlossaryTerms(
  category: GlossaryCategoryId,
  rawQuery: string,
): GlossaryTermEntry[] {
  return GLOSSARY_TERMS.filter(
    (entry) => entry.category === category && matchesGlossaryQuery(entry, rawQuery),
  );
}

export function countGlossaryMatches(rawQuery: string): Record<GlossaryCategoryId, number> {
  let audioBasics = 0;
  let appFeatures = 0;
  for (const entry of GLOSSARY_TERMS) {
    if (!matchesGlossaryQuery(entry, rawQuery)) continue;
    if (entry.category === 'audio_basics') {
      audioBasics += 1;
    } else {
      appFeatures += 1;
    }
  }
  return {
    audio_basics: audioBasics,
    app_features: appFeatures,
  };
}

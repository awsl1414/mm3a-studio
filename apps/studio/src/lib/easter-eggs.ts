import type {
  AssistantMood,
  NavSection,
  StudioSnapshotDto,
  StudioThemeId,
  StudioThemeMeta,
  TemporalGreetingId,
} from './types';

export const BADGE_TAP_WINDOW_MS = 2_000;
export const BADGE_TAP_TRIGGER_COUNT = 5;
export const LATE_NIGHT_START_HOUR = 0;
export const LATE_NIGHT_END_HOUR = 5;
export const SECRET_ACOUSTIC_QUOTE_COUNT = 6;

export const STUDIO_THEMES: Record<StudioThemeId, StudioThemeMeta> = {
  'starlight-monitor': { id: 'starlight-monitor' },
  'sakura-sky': { id: 'sakura-sky' },
  'vdsf-overdrive': { id: 'vdsf-overdrive', secret: true },
};

export const KONAMI_SEQUENCE = [
  'arrowup',
  'arrowup',
  'arrowdown',
  'arrowdown',
  'arrowleft',
  'arrowright',
  'arrowleft',
  'arrowright',
  'b',
  'a',
] as const;

/** KMP 前缀表：确保 `↑↑↑↓↓←→←→BA` 等重叠前缀回退到最长有效前后缀长度而非误归 1。 */
const KONAMI_PREFIX_FALLBACK: readonly number[] = (() => {
  const table = new Array<number>(KONAMI_SEQUENCE.length).fill(0);
  let len = 0;
  for (let i = 1; i < KONAMI_SEQUENCE.length; i++) {
    while (len > 0 && KONAMI_SEQUENCE[i] !== KONAMI_SEQUENCE[len]) {
      len = table[len - 1];
    }
    if (KONAMI_SEQUENCE[i] === KONAMI_SEQUENCE[len]) {
      len += 1;
    }
    table[i] = len;
  }
  return table;
})();

export function resolveTemporalGreetingId(now: Date = new Date()): TemporalGreetingId | null {
  const month = now.getMonth() + 1;
  const day = now.getDate();
  const hour = now.getHours();

  if (month === 4 && day === 1) {
    return 'april-fools';
  }
  if (month === 5 && day === 20) {
    return '520-day';
  }
  if (month === 10 && day === 24) {
    return '1024-day';
  }
  if (month === 12 && day === 25) {
    return 'christmas';
  }
  if (hour >= LATE_NIGHT_START_HOUR && hour < LATE_NIGHT_END_HOUR) {
    return 'late-night';
  }
  return null;
}

export function deriveAssistantMood(params: {
  theme: StudioThemeId;
  activeSection: NavSection;
  snapshot: StudioSnapshotDto;
  now?: Date;
}): AssistantMood {
  const { theme, activeSection, snapshot, now = new Date() } = params;
  if (theme === 'vdsf-overdrive') {
    return 'secret_overdrive';
  }
  if (activeSection === 'firmware') {
    return 'ota_escort';
  }
  if (snapshot.capabilities.has_stock_pre_gain_flash_wear_bug) {
    return 'guarding_flash';
  }
  if (activeSection === 'eq_community') {
    return 'tuning';
  }
  const hour = now.getHours();
  if (hour >= LATE_NIGHT_START_HOUR && hour < LATE_NIGHT_END_HOUR) {
    return 'night_owl';
  }
  if (snapshot.monoDownmix || snapshot.lrReverse || snapshot.btGameMode) {
    return 'monitoring';
  }
  return 'calm';
}

export function isEditableEventTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== 'object') {
    return false;
  }
  const el = target as Partial<HTMLElement>;
  const tag = typeof el.tagName === 'string' ? el.tagName.toLowerCase() : '';
  return tag === 'input' || tag === 'textarea' || tag === 'select' || Boolean(el.isContentEditable);
}

export function advanceKonamiProgress(currentIndex: number, key: string): number {
  const normalized = key.toLowerCase();
  let cursor = Math.max(0, Math.min(currentIndex, KONAMI_SEQUENCE.length - 1));
  while (cursor > 0 && normalized !== KONAMI_SEQUENCE[cursor]) {
    cursor = KONAMI_PREFIX_FALLBACK[cursor - 1];
  }
  if (normalized === KONAMI_SEQUENCE[cursor]) {
    return cursor + 1;
  }
  return 0;
}

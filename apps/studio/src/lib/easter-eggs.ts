import { DEFAULT_THEME_ID, MASCOT_LIMITS } from './constants';
import type {
  AmbientVisualEffect,
  AssistantMood,
  FestivalId,
  MascotExpression,
  NavSection,
  SecretKeywordId,
  StudioSnapshotDto,
  StudioThemeId,
  StudioThemeMeta,
  TemporalGreetingId,
} from './types';

export type { FestivalId, SecretKeywordId };

export const BADGE_TAP_WINDOW_MS = 2_000;
export const BADGE_TAP_TRIGGER_COUNT = 5;
export const LATE_NIGHT_START_HOUR = 0;
export const LATE_NIGHT_END_HOUR = 5;
export const SECRET_ACOUSTIC_QUOTE_COUNT = 12;
export const SECRET_KEYWORD_WINDOW_LEN = 12;

/** 核心秘密口令（与共享类型 `SecretKeywordId` 1:1 保持兼容）。 */
export const SECRET_KEYWORDS: readonly SecretKeywordId[] = ['snow', 'xmas', 'gift', 'sakura'];

/** 扩展秘密口令（覆盖常驻氛围口令 3 个 + 一次性节日剧场口令 7 个，共 10 个）。 */
export type ExtendedSecretKeywordId =
  SecretKeywordId | 'aurora' | 'firework' | 'lantern' | 'moon' | '1024' | 'bubble';

export type SecretKeywordCategory = 'persistent' | 'theater';

export interface SecretKeywordMetadata {
  readonly id: ExtendedSecretKeywordId;
  readonly category: SecretKeywordCategory;
  /** 当 `category === 'persistent'` 时启用的常驻氛围模式。 */
  readonly persistentEffect?: Exclude<AmbientVisualEffect, 'off'>;
  /** 当 `category === 'theater'` 时启动的节日剧场（`'active'` 表示当前活跃节日，默认圣诞）。 */
  readonly theaterFestival?: FestivalId | 'active';
}

export const ALL_SECRET_KEYWORDS: readonly ExtendedSecretKeywordId[] = [
  'snow',
  'sakura',
  'aurora',
  'xmas',
  'gift',
  'firework',
  'lantern',
  'moon',
  '1024',
  'bubble',
];

export const EXTENDED_ONLY_SECRET_KEYWORDS: readonly Exclude<
  ExtendedSecretKeywordId,
  SecretKeywordId
>[] = ['aurora', 'firework', 'lantern', 'moon', '1024', 'bubble'];

export const SECRET_KEYWORD_METADATA: Readonly<
  Record<ExtendedSecretKeywordId, SecretKeywordMetadata>
> = {
  snow: { id: 'snow', category: 'persistent', persistentEffect: 'snowfall' },
  sakura: { id: 'sakura', category: 'persistent', persistentEffect: 'sakura-petals' },
  aurora: { id: 'aurora', category: 'persistent', persistentEffect: 'starlight-aurora' },
  xmas: { id: 'xmas', category: 'theater', theaterFestival: 'christmas' },
  gift: { id: 'gift', category: 'theater', theaterFestival: 'active' },
  firework: { id: 'firework', category: 'theater', theaterFestival: 'spring-festival' },
  lantern: { id: 'lantern', category: 'theater', theaterFestival: 'lantern-festival' },
  moon: { id: 'moon', category: 'theater', theaterFestival: 'mid-autumn' },
  '1024': { id: '1024', category: 'theater', theaterFestival: '1024-day' },
  bubble: { id: 'bubble', category: 'theater', theaterFestival: 'childrens-day' },
};

const CORE_KEYWORD_SET = new Set<string>(SECRET_KEYWORDS);

export function isCoreSecretKeyword(keyword: ExtendedSecretKeywordId): keyword is SecretKeywordId {
  return CORE_KEYWORD_SET.has(keyword);
}

/** 全部 15 个国内重点与流行节日列表（按全年时序排列，供设置页预览与剧场调度消费）。 */
export const ALL_FESTIVAL_IDS: readonly FestivalId[] = [
  'new-year',
  'spring-festival',
  'lantern-festival',
  'valentines',
  'april-fools',
  'labor-day',
  '520-day',
  'childrens-day',
  'dragon-boat',
  'qixi',
  'mid-autumn',
  'national-day',
  '1024-day',
  'halloween',
  'christmas',
];

export interface LunarFestivalAnchor {
  /** 农历正月初一（公历 [月(1-12), 日(1-31)]）；春节覆盖除夕(-1)至初七(+6)，元宵节固定为正月初一 + 14 天。 */
  springFestivalStart: readonly [month: number, day: number];
  /** 农历五月初五端午节（公历 [月(1-12), 日(1-31)]）。 */
  dragonBoatDay: readonly [month: number, day: number];
  /** 农历七月初七七夕节（公历 [月(1-12), 日(1-31)]）。 */
  qixiDay: readonly [month: number, day: number];
  /** 农历八月十五中秋节（公历 [月(1-12), 日(1-31)]）。 */
  midAutumnDay: readonly [month: number, day: number];
}

/** 2025–2030 年精确农历重点节日公历对照表（遵循 GB/T 33661 与天文朔望计算）。 */
export const LUNAR_FESTIVAL_TABLE: Readonly<Record<number, LunarFestivalAnchor>> = {
  2025: {
    springFestivalStart: [1, 29],
    dragonBoatDay: [5, 31],
    qixiDay: [8, 29],
    midAutumnDay: [10, 6],
  },
  2026: {
    springFestivalStart: [2, 17],
    dragonBoatDay: [6, 19],
    qixiDay: [8, 19],
    midAutumnDay: [9, 25],
  },
  2027: {
    springFestivalStart: [2, 6],
    dragonBoatDay: [6, 9],
    qixiDay: [8, 8],
    midAutumnDay: [9, 15],
  },
  2028: {
    springFestivalStart: [1, 26],
    dragonBoatDay: [5, 28],
    qixiDay: [8, 26],
    midAutumnDay: [10, 3],
  },
  2029: {
    springFestivalStart: [2, 13],
    dragonBoatDay: [6, 16],
    qixiDay: [8, 16],
    midAutumnDay: [9, 22],
  },
  2030: {
    springFestivalStart: [2, 3],
    dragonBoatDay: [6, 5],
    qixiDay: [8, 5],
    midAutumnDay: [9, 12],
  },
};

const MS_PER_DAY = 86_400_000;

function utcDayIndex(year: number, month: number, day: number): number {
  return Math.floor(Date.UTC(year, month - 1, day) / MS_PER_DAY);
}

/**
 * 解析当前本地日期对应的 15 个经典节日标识：
 * - 农历节日（2025–2030 精确查表）：春节（除夕–初七）、元宵（正月十五）、端午（五月初五）、七夕（七月初七）、中秋（八月十五）
 * - 公历节日：元旦（1/1）、情人节（2/14）、愚人节（4/1）、劳动节（5/1–5/3）、520（5/20）、儿童节（6/1）、国庆节（10/1–10/3）、1024（10/24）、万圣节（10/31）、圣诞节（12/24–12/26）
 */
export function resolveFestivalId(now: Date = new Date()): FestivalId | null {
  const year = now.getFullYear();
  const month = now.getMonth() + 1;
  const day = now.getDate();

  const lunar = LUNAR_FESTIVAL_TABLE[year];
  if (lunar) {
    const todayIdx = utcDayIndex(year, month, day);
    const cnyIdx = utcDayIndex(year, lunar.springFestivalStart[0], lunar.springFestivalStart[1]);
    const cnyOffset = todayIdx - cnyIdx;
    if (cnyOffset >= -1 && cnyOffset <= 6) {
      return 'spring-festival';
    }
    if (cnyOffset === 14) {
      return 'lantern-festival';
    }
    if (todayIdx === utcDayIndex(year, lunar.dragonBoatDay[0], lunar.dragonBoatDay[1])) {
      return 'dragon-boat';
    }
    if (todayIdx === utcDayIndex(year, lunar.qixiDay[0], lunar.qixiDay[1])) {
      return 'qixi';
    }
    if (todayIdx === utcDayIndex(year, lunar.midAutumnDay[0], lunar.midAutumnDay[1])) {
      return 'mid-autumn';
    }
  }

  if (month === 1 && day === 1) {
    return 'new-year';
  }
  if (month === 2 && day === 14) {
    return 'valentines';
  }
  if (month === 4 && day === 1) {
    return 'april-fools';
  }
  if (month === 5 && day >= 1 && day <= 3) {
    return 'labor-day';
  }
  if (month === 5 && day === 20) {
    return '520-day';
  }
  if (month === 6 && day === 1) {
    return 'childrens-day';
  }
  if (month === 10 && day >= 1 && day <= 3) {
    return 'national-day';
  }
  if (month === 10 && day === 24) {
    return '1024-day';
  }
  if (month === 10 && day === 31) {
    return 'halloween';
  }
  if (month === 12 && day >= 24 && day <= 26) {
    return 'christmas';
  }
  return null;
}

export interface SecretKeywordAdvanceResult<T extends string = SecretKeywordId> {
  nextBuffer: string;
  matched: T | null;
}

function advanceKeywordList<T extends string>(
  buffer: string,
  key: string,
  keywords: readonly T[],
): SecretKeywordAdvanceResult<T> {
  if (key === 'Escape') {
    return { nextBuffer: '', matched: null };
  }
  if (key === 'Backspace') {
    return { nextBuffer: buffer.slice(0, -1), matched: null };
  }
  if (key.length !== 1 || !/^[a-z0-9]$/i.test(key)) {
    return { nextBuffer: buffer.slice(-SECRET_KEYWORD_WINDOW_LEN), matched: null };
  }
  const candidate = (buffer + key.toLowerCase()).slice(-SECRET_KEYWORD_WINDOW_LEN);
  for (const keyword of keywords) {
    if (candidate.endsWith(keyword)) {
      return { nextBuffer: '', matched: keyword };
    }
  }
  return { nextBuffer: candidate, matched: null };
}

/**
 * 核心秘密键盘口令状态机（12 字符滑动窗口，匹配 `snow` / `xmas` / `gift` / `sakura`）。
 * 命中后立即清空缓冲区防止重复连发；修饰键与导航键不污染窗口。
 */
export function advanceSecretKeywordBuffer(
  buffer: string,
  key: string,
): SecretKeywordAdvanceResult<SecretKeywordId> {
  return advanceKeywordList(buffer, key, SECRET_KEYWORDS);
}

/** 全量 10 口令状态机（常驻 `snow`/`sakura`/`aurora` + 剧场 `xmas`/`gift`/`firework`/`lantern`/`moon`/`1024`/`bubble`）。 */
export function advanceExtendedSecretKeywordBuffer(
  buffer: string,
  key: string,
): SecretKeywordAdvanceResult<ExtendedSecretKeywordId> {
  return advanceKeywordList(buffer, key, ALL_SECRET_KEYWORDS);
}

/** 仅匹配 6 个新增扩展口令（供画布覆盖层监听，避免与 `ThemeStore` 核心 4 口令重复触发）。 */
export function advanceExtendedOnlySecretKeywordBuffer(
  buffer: string,
  key: string,
): SecretKeywordAdvanceResult<Exclude<ExtendedSecretKeywordId, SecretKeywordId>> {
  return advanceKeywordList(buffer, key, EXTENDED_ONLY_SECRET_KEYWORDS);
}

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
  if (month === 12 && day >= 24 && day <= 26) {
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

const ACTIVE_OTA_PHASES = new Set<string>(['handshaking', 'streaming', 'post_commit_hold']);

/**
 * 融合设备在线状态、静音、VU 活跃度、OTA 阶段、页面上下文、原厂保护、深夜时段与点击抚摸反应，
 * 派生 10 种可视化看板娘表情，同时 100% 兼容原有 `deriveAssistantMood`。
 */
export function deriveMascotExpression(params: {
  baseMood: AssistantMood;
  snapshot: StudioSnapshotDto;
  activeSection: NavSection;
  theme?: StudioThemeId;
  otaPhase?: string;
  vuLevel?: number;
  audioReactive?: boolean;
  tapped?: boolean;
  now?: Date;
}): MascotExpression {
  const {
    baseMood,
    snapshot,
    activeSection,
    theme = DEFAULT_THEME_ID,
    otaPhase,
    vuLevel = 0,
    audioReactive = true,
    tapped = false,
    now,
  } = params;

  if (tapped) {
    return 'happy_tap';
  }
  if (theme === 'vdsf-overdrive' || baseMood === 'secret_overdrive') {
    return 'secret_overdrive';
  }
  const effectiveOtaPhase = otaPhase ?? snapshot.ota.phase;
  if (ACTIVE_OTA_PHASES.has(effectiveOtaPhase) || activeSection === 'firmware') {
    return 'ota_escort';
  }
  if (snapshot.connected && snapshot.muted) {
    return 'muted';
  }
  if (snapshot.connected && snapshot.capabilities.has_stock_pre_gain_flash_wear_bug) {
    return 'guarding_flash';
  }
  if (snapshot.connected && activeSection === 'eq_community') {
    return 'tuning';
  }
  if (
    snapshot.connected &&
    audioReactive &&
    vuLevel >= MASCOT_LIMITS.VU_ACTIVE_THRESHOLD &&
    snapshot.masterVolume > 0
  ) {
    return 'listening';
  }
  if (baseMood === 'night_owl') {
    return 'night_owl';
  }
  if (now) {
    const hour = now.getHours();
    if (snapshot.connected && hour >= LATE_NIGHT_START_HOUR && hour < LATE_NIGHT_END_HOUR) {
      return 'night_owl';
    }
  }
  if (baseMood === 'monitoring') {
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

import { DEFAULT_LOCALE } from './i18n/types';
import { type InitialPlatformOs, inferInitialPlatformOs } from './transport';
import type {
  AppUpdatePreferencesDto,
  AutoEqTargetCurve,
  CommunityPreset,
  CommunityRegion,
  CustomThemeTokens,
  DeviceCapabilities,
  EqPresetMeta,
  FilterType,
  FirmwareTrack,
  FirmwareUpdateStatusDto,
  FrPointDto,
  InputSource,
  InputSourceMeta,
  MascotPersonaId,
  MascotSize,
  NotificationPreferencesDto,
  PeqBand,
  StudioSnapshotDto,
  StudioThemeId,
  TargetCurveItem,
  ThemeBaseScheme,
} from './types';

export { type InitialPlatformOs, inferInitialPlatformOs };

/** 与 `crates/mm3a-protocol/src/constants.rs` 严格对齐的声学与硬件物理边界常量。 */
export const PEQ_LIMITS = {
  BAND_COUNT: 8,
  EXTENDED_BAND_COUNT: 18,
  WORKBENCH_MAX_BANDS: 18,
  FREQ_MIN: 20,
  FREQ_MAX: 20_000,
  Q_MIN: 0.1,
  Q_MAX: 10.0,
  GAIN_MIN: -18.0,
  GAIN_MAX: 12.0,
  PRE_GAIN_MIN: -128.0,
  PRE_GAIN_MAX: 0.0,
  MASTER_VOL_MAX: 16,
  MASTER_VOL_MAX_FINE: 100,
  MASTER_VOL_RANGE_DB: 45.0,
  MASTER_VOL_RANGE_DB_FINE: 50.0,
} as const;

export type Mm3aBandCountPresetId = 3 | 5 | 8 | 10 | 12 | 16 | 18;

export interface Mm3aBandAnchorSpec {
  readonly freq_hz: number;
  readonly filter_type: FilterType;
  readonly q: number;
}

export interface Mm3aBandCountPreset {
  readonly count: Mm3aBandCountPresetId;
  readonly minHardwareBands: number;
  readonly anchors: readonly Mm3aBandAnchorSpec[];
}

/**
 * MM3A 专属 7 档参数均衡段数架构预设（全部以 0.0 dB 平直初始化，独立于 13 套声学风格预设）。
 * 锚点频点结合 MM3A -3 dB @ 60.29 Hz 实测滚降、2.5 kHz 分频与 80–350 Hz 桌面近场驻波区间布点。
 */
export const MM3A_BAND_COUNT_PRESETS: readonly Mm3aBandCountPreset[] = [
  {
    count: 3,
    minHardwareBands: 8,
    anchors: [
      { freq_hz: 65, filter_type: 'LowShelf', q: 0.71 },
      { freq_hz: 1_000, filter_type: 'Peaking', q: 0.8 },
      { freq_hz: 8_000, filter_type: 'HighShelf', q: 0.71 },
    ],
  },
  {
    count: 5,
    minHardwareBands: 8,
    anchors: [
      { freq_hz: 62, filter_type: 'LowShelf', q: 0.71 },
      { freq_hz: 160, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 800, filter_type: 'Peaking', q: 1.0 },
      { freq_hz: 3_000, filter_type: 'Peaking', q: 1.2 },
      { freq_hz: 10_000, filter_type: 'HighShelf', q: 0.71 },
    ],
  },
  {
    count: 8,
    minHardwareBands: 8,
    anchors: [
      { freq_hz: 62, filter_type: 'Peaking', q: 1.0 },
      { freq_hz: 125, filter_type: 'Peaking', q: 1.0 },
      { freq_hz: 250, filter_type: 'Peaking', q: 1.0 },
      { freq_hz: 500, filter_type: 'Peaking', q: 1.0 },
      { freq_hz: 1_000, filter_type: 'Peaking', q: 1.0 },
      { freq_hz: 2_500, filter_type: 'Peaking', q: 1.0 },
      { freq_hz: 6_000, filter_type: 'Peaking', q: 1.0 },
      { freq_hz: 12_000, filter_type: 'Peaking', q: 1.0 },
    ],
  },
  {
    count: 10,
    minHardwareBands: 18,
    anchors: [
      { freq_hz: 31, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 63, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 125, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 250, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 500, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 1_000, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 2_000, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 4_000, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 8_000, filter_type: 'Peaking', q: 1.41 },
      { freq_hz: 16_000, filter_type: 'Peaking', q: 1.41 },
    ],
  },
  {
    count: 12,
    minHardwareBands: 18,
    anchors: [
      { freq_hz: 45, filter_type: 'Peaking', q: 2.0 },
      { freq_hz: 62, filter_type: 'Peaking', q: 2.0 },
      { freq_hz: 85, filter_type: 'Peaking', q: 2.0 },
      { freq_hz: 115, filter_type: 'Peaking', q: 2.0 },
      { freq_hz: 155, filter_type: 'Peaking', q: 2.0 },
      { freq_hz: 210, filter_type: 'Peaking', q: 2.0 },
      { freq_hz: 300, filter_type: 'Peaking', q: 2.0 },
      { freq_hz: 550, filter_type: 'Peaking', q: 1.2 },
      { freq_hz: 1_200, filter_type: 'Peaking', q: 1.2 },
      { freq_hz: 2_600, filter_type: 'Peaking', q: 1.2 },
      { freq_hz: 6_000, filter_type: 'Peaking', q: 1.2 },
      { freq_hz: 12_000, filter_type: 'Peaking', q: 1.2 },
    ],
  },
  {
    count: 16,
    minHardwareBands: 18,
    anchors: [
      { freq_hz: 32, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 50, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 63, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 80, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 100, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 125, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 160, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 200, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 250, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 400, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 630, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 1_000, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 2_000, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 4_000, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 8_000, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 14_000, filter_type: 'Peaking', q: 1.4 },
    ],
  },
  {
    count: 18,
    minHardwareBands: 18,
    anchors: [
      // 25 Hz 槽位预设 Q 0.71，平直 0 dB 初始化并可一键切换 HP 作为次声保护位
      { freq_hz: 25, filter_type: 'Peaking', q: 0.71 },
      { freq_hz: 40, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 55, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 63, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 80, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 100, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 125, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 160, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 200, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 250, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 350, filter_type: 'Peaking', q: 2.5 },
      { freq_hz: 500, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 800, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 1_250, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 2_500, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 4_500, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 8_000, filter_type: 'Peaking', q: 1.4 },
      { freq_hz: 14_000, filter_type: 'Peaking', q: 1.4 },
    ],
  },
] as const;

export function getMm3aBandCountPreset(count: number): Mm3aBandCountPreset | undefined {
  return MM3A_BAND_COUNT_PRESETS.find((preset) => preset.count === count);
}

/** 18 段参数均衡频响图与推子通道条共享的高对比度 18 色语义色板（适配三套主题）。 */
export const BAND_NODE_COLORS = [
  'var(--color-accent-cyan)',
  'var(--color-accent-amber)',
  'var(--color-accent-emerald)',
  'var(--color-accent-rose)',
  '#818cf8',
  '#14b8a6',
  '#f97316',
  '#a855f7',
  '#0284c7',
  '#84cc16',
  '#ec4899',
  '#eab308',
  '#6366f1',
  '#10b981',
  '#ef4444',
  '#06b6d4',
  '#d946ef',
  '#f59e0b',
] as const;

export type HardwarePeqLimitSnapshot = Pick<StudioSnapshotDto, 'capabilities'>;

/**
 * 直接消费设备能力对象中的原生 `capabilities.max_peq_bands`（8 或 18）。
 */
export function resolveHardwarePeqLimit(
  snapshot: HardwarePeqLimitSnapshot | null | undefined,
): number {
  if (!snapshot) return PEQ_LIMITS.BAND_COUNT;
  return Math.max(
    PEQ_LIMITS.BAND_COUNT,
    Math.min(PEQ_LIMITS.EXTENDED_BAND_COUNT, Math.round(snapshot.capabilities.max_peq_bands)),
  );
}

export {
  ABSOLUTE_VOLUME_QUICK_TARGETS,
  computeSteppedVolume,
  type ExtendedVolumeStepDelta,
  getAbsoluteVolumeQuickTargets,
  getVolumeScaleTicks,
  getVolumeStepDeltas,
  resolveMasterVolumeMax,
  VOLUME_STEP_DELTAS,
  VOLUME_STEP_DELTAS_EXTENDED,
  type VolumeQuickTarget,
  type VolumeScaleTick,
  type VolumeStepDelta,
  volumeStepToDb,
} from './volume-scale';

/** 倒计时关机可选预设时长（分钟，强制仅临时生效）。 */
export const OFF_TIMER_PRESET_MINUTES = [15, 30, 60, 90, 120] as const;

export const LR_BALANCE_LIMITS = {
  MIN_DB: -6.0,
  MAX_DB: 6.0,
  STEP_DB: 0.05,
  STEPS_PER_DB: 20,
} as const;

export const LED_DEFAULTS = {
  BRIGHTNESS_MIN: 0,
  BRIGHTNESS_MAX: 255,
  DEFAULT_BRIGHTNESS: 168,
  MIN_RESTORE_BRIGHTNESS: 16,
  DEFAULT_RGB: [248, 250, 252] as const,
  SWATCHES: ['#f8fafc', '#3b82f6', '#22c55e', '#ef4444', '#eab308', '#22d3ee', '#f59e0b'] as const,
} as const;

export const SLEEP_UI_LIMITS = {
  STOCK_DEFAULT_SEC: 1_139,
  STOCK_DEFAULT_MINUTES: Math.round(1_139 / 60),
  DEFAULT_TIMEOUT_SEC: 1_200,
  MIN_CUSTOM_SEC: 60,
  MAX_CUSTOM_SEC: 65_534,
  SLIDER_MIN_MINUTES: 1,
  SLIDER_MAX_MINUTES: 120,
  SLIDER_STEP_MINUTES: 1,
  SECONDS_PER_MINUTE: 60,
} as const;

export const UI_THROTTLE_MS = {
  VOLUME: 50,
  BALANCE: 60,
  LED_BRIGHTNESS: 60,
} as const;

/** 应用内轻薄微反馈胶囊自动消失时长与堆叠上限（唯一常量源）。 */
export const TOAST_TIMING_MS = {
  INFO: 2_800,
  SUCCESS: 2_800,
  WARNING: 4_000,
  ERROR: 4_000,
  QUOTE: 5_500,
} as const;

export const TOAST_MAX_VISIBLE = 2;

export const APP_UPDATE_CONSTANTS = {
  CURRENT_VERSION: '1.0.0',
  GITHUB_REPO: 'awsl1414/mm3a-studio',
  RELEASES_URL: 'https://github.com/awsl1414/mm3a-studio/releases',
  STARTUP_CHECK_DELAY_MS: 4_000,
} as const;

export function createDefaultAppUpdatePreferences(): AppUpdatePreferencesDto {
  return {
    autoCheckOnStartup: true,
    includePrereleases: false,
    skippedVersion: null,
  };
}

export function createDefaultNotificationPreferences(): NotificationPreferencesDto {
  return {
    enabled: true,
    categories: {
      deviceEvents: true,
      otaEvents: true,
      automationAndPower: true,
      careGreetings: true,
      trayHints: true,
    },
    trayMinimizeHintShown: false,
    lastGreetingNoticeKey: null,
  };
}

export const FOT_CONSTANTS = {
  EXPECTED_SIZE: 857_088,
  BLOCKS: 1_674,
  BLOCK_SIZE: 512,
  QUALCOMM_122_SIZE: 1_701_412,
  ROM_PRODUCT_ID: 0xc6a3a868,
  ROM_PRODUCT_ID_OFFSET: 0x20,
  MAGIC_BYTES: [0x46, 0x4f, 0x54, 0x00] as const,
  QUALCOMM_MAGIC: 'APPUHDR5',
  BOOT_TAG: 'QUEN',
  MIN_POST_COMMIT_HOLD_MS: 5_000,
  HOLD_TICK_INTERVAL_MS: 200,
} as const;

export const AUTOEQ_LIMITS = {
  DEFAULT_MAX_BOOST_DB: 6.0,
  MIN_MAX_BOOST_DB: 0.0,
  MAX_MAX_BOOST_DB: 12.0,
  STEP_DB: 0.5,
  MIN_CURVE_POINTS: 2,
} as const;

export const AUTOEQ_TARGET_CURVES: readonly AutoEqTargetCurve[] = [
  'hifi',
  'monitor',
  'movie',
  'vocal',
];

export const COMMUNITY_REGIONS: readonly CommunityRegion[] = ['cn', 'en', 'jp', 'kr'];

/** 与 `crates/mm3a-community/src/auth.rs` 对齐的官方 Hub 邮箱注册字段边界。 */
export const COMMUNITY_REGISTER_LIMITS = {
  USERNAME_MIN: 3,
  USERNAME_MAX: 32,
  EMAIL_MAX: 180,
  PASSWORD_MIN: 6,
  PASSWORD_MAX: 12,
  EMAIL_CODE_COOLDOWN_SEC: 60,
} as const;

/** 与 `apps/studio/src-tauri/src/dto.rs` 白名单完全一致的官方社区网页地址。 */
export const COMMUNITY_WEB_URLS: Readonly<Record<CommunityRegion, string>> = {
  cn: 'https://hub.moondroplab.tech/',
  en: 'https://hub.moondroplab.com/',
  jp: 'https://hub.moondrop.co.jp/',
  kr: 'https://hub.moondroplab.com/',
};

/** 默认内置主题家族标识（与 `DEFAULT_APPEARANCE_MODE` 正交，默认「樱羽晴空」）。 */
export const DEFAULT_THEME_ID: StudioThemeId = 'sakura-sky';

/** 默认外观极性模式（默认跟随系统明暗）。 */
export const DEFAULT_APPEARANCE_MODE = 'system' as const;

/** 内置 3 主题家族 × 浅色/深色双极性语义色卡真相源（与 `app.css` 1:1 对齐）。 */
export const BUILTIN_THEME_PALETTES: Record<
  StudioThemeId,
  Record<ThemeBaseScheme, CustomThemeTokens>
> = {
  'sakura-sky': {
    light: {
      bg: '#f2f2f7',
      surface: '#f5f6fa',
      panel: '#ffffff',
      elevated: '#e5e7ef',
      border: '#d5d9e4',
      ink: '#111318',
      muted: '#4a5162',
      accentCyan: '#0062d1',
      accentRose: '#d9305e',
      accentAmber: '#c83e14',
    },
    dark: {
      bg: '#0e0c14',
      surface: '#231f30',
      panel: '#191622',
      elevated: '#2e293f',
      border: '#3d3652',
      ink: '#f7f3fa',
      muted: '#c4bad4',
      accentCyan: '#67d5f7',
      accentRose: '#f4729b',
      accentAmber: '#f59e4b',
    },
  },
  'starlight-monitor': {
    light: {
      bg: '#f1f4f9',
      surface: '#eef2f7',
      panel: '#ffffff',
      elevated: '#e2e8f2',
      border: '#cfd8e6',
      ink: '#0f172a',
      muted: '#475569',
      accentCyan: '#155eef',
      accentRose: '#0284c7',
      accentAmber: '#d97706',
    },
    dark: {
      bg: '#0b0c10',
      surface: '#22252f',
      panel: '#181a21',
      elevated: '#2e3240',
      border: '#363b4b',
      ink: '#f3f5fa',
      muted: '#b4bcd0',
      accentCyan: '#54bbf0',
      accentRose: '#ee74a0',
      accentAmber: '#f0a83a',
    },
  },
  'vdsf-overdrive': {
    light: {
      bg: '#f4f1fb',
      surface: '#ede8f8',
      panel: '#ffffff',
      elevated: '#e2daf4',
      border: '#cfc4ea',
      ink: '#161029',
      muted: '#4e436b',
      accentCyan: '#0891b2',
      accentRose: '#e11d48',
      accentAmber: '#9333ea',
    },
    dark: {
      bg: '#0c081a',
      surface: '#231b3d',
      panel: '#17122b',
      elevated: '#2f2552',
      border: '#433573',
      ink: '#f7f3ff',
      muted: '#c8baeb',
      accentCyan: '#22d3ee',
      accentRose: '#e879f9',
      accentAmber: '#fbbf24',
    },
  },
};

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
  else if (max === gn) h = (bn - rn) / d + 2;
  else h = (rn - gn) / d + 4;
  return [h / 6, s, l];
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  if (s === 0) {
    const v = l * 255;
    return [v, v, v];
  }
  const hue2rgb = (p: number, q: number, tInput: number) => {
    let t = tInput;
    if (t < 0) t += 1;
    if (t > 1) t -= 1;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  return [hue2rgb(p, q, h + 1 / 3) * 255, hue2rgb(p, q, h) * 255, hue2rgb(p, q, h - 1 / 3) * 255];
}

function adaptAccentForScheme(hex: string, targetScheme: ThemeBaseScheme): string {
  const [h, s, l] = rgbToHsl(...hexToRgb(hex));
  const nextS = Math.min(0.92, Math.max(0.45, s));
  const nextL =
    targetScheme === 'dark'
      ? Math.min(0.76, Math.max(0.58, l < 0.5 ? 1 - l * 0.65 : l))
      : Math.min(0.48, Math.max(0.32, l > 0.5 ? 1 - l * 0.82 : l));
  const [r, g, b] = hslToRgb(h, nextS, nextL);
  return rgbToHex(r, g, b);
}

function mixHex(baseHex: string, tintHex: string, tintRatio: number): string {
  const [br, bg, bb] = hexToRgb(baseHex);
  const [tr, tg, tb] = hexToRgb(tintHex);
  const inv = 1 - tintRatio;
  return rgbToHex(br * inv + tr * tintRatio, bg * inv + tg * tintRatio, bb * inv + tb * tintRatio);
}

/**
 * 一键由当前极性色卡派生互补极性色卡：
 * 保留源主题的色相氛围与强调色家族，同时为目标极性自动校准画布景深与 WCAG AA+ 对比度。
 */
export function deriveComplementaryPalette(
  source: CustomThemeTokens,
  targetScheme: ThemeBaseScheme,
): CustomThemeTokens {
  const seed = BUILTIN_THEME_PALETTES['starlight-monitor'][targetScheme];
  const tintAnchor = source.accentCyan;
  if (targetScheme === 'dark') {
    return {
      bg: mixHex(seed.bg, tintAnchor, 0.05),
      surface: mixHex(seed.surface, tintAnchor, 0.07),
      panel: mixHex(seed.panel, tintAnchor, 0.06),
      elevated: mixHex(seed.elevated, tintAnchor, 0.08),
      border: mixHex(seed.border, tintAnchor, 0.1),
      ink: seed.ink,
      muted: seed.muted,
      accentCyan: adaptAccentForScheme(source.accentCyan, 'dark'),
      accentRose: adaptAccentForScheme(source.accentRose, 'dark'),
      accentAmber: adaptAccentForScheme(source.accentAmber, 'dark'),
    };
  }
  return {
    bg: mixHex(seed.bg, tintAnchor, 0.04),
    surface: mixHex(seed.surface, tintAnchor, 0.05),
    panel: '#ffffff',
    elevated: mixHex(seed.elevated, tintAnchor, 0.06),
    border: mixHex(seed.border, tintAnchor, 0.08),
    ink: seed.ink,
    muted: seed.muted,
    accentCyan: adaptAccentForScheme(source.accentCyan, 'light'),
    accentRose: adaptAccentForScheme(source.accentRose, 'light'),
    accentAmber: adaptAccentForScheme(source.accentAmber, 'light'),
  };
}

export const CUSTOM_THEME_TOKEN_KEYS: ReadonlyArray<keyof CustomThemeTokens> = [
  'bg',
  'surface',
  'panel',
  'elevated',
  'border',
  'ink',
  'muted',
  'accentCyan',
  'accentRose',
  'accentAmber',
];

/** Bluetrum A2DP SEID 编解码映射（与 `crates/mm3a-protocol` 保持一致）。 */
export const BT_CODEC_CODES = {
  IDLE: 0,
  SBC: 1,
  AAC: 2,
  LDAC: 5,
} as const;

export function decodeBtCodecLabel(code: number | null | undefined): string | null {
  if (code === null || code === undefined) return null;
  switch (code) {
    case BT_CODEC_CODES.LDAC:
      return 'LDAC';
    case BT_CODEC_CODES.AAC:
      return 'AAC';
    case BT_CODEC_CODES.SBC:
      return 'SBC';
    case BT_CODEC_CODES.IDLE:
      return 'IDLE';
    default:
      return `SEID#${code}`;
  }
}

export const I2C_LIMITS = {
  BUS_ADDRESSES: ['0x58', '0x5C'] as const,
  BYTE_MIN: 0,
  BYTE_MAX: 255,
  MIXER_PAGE: 0x04,
} as const;

export const SAMPLE_ROOM_FR_CSV = [
  '# Freq(Hz), SPL(dB)',
  '31.5, 76.5',
  '63, 81.2',
  '125, 85.4',
  '160, 86.1',
  '250, 82.6',
  '500, 79.4',
  '1000, 80.0',
  '2500, 78.8',
  '6000, 81.5',
  '12000, 79.2',
].join('\n');

export const SAMPLE_APO_TEXT = [
  'Preamp: -3.2 dB',
  'Filter 1: ON PK Fc 62 Hz Gain 1.5 dB Q 1.20',
  'Filter 2: ON PK Fc 160 Hz Gain -3.4 dB Q 2.40',
  'Filter 3: ON PK Fc 250 Hz Gain -1.8 dB Q 1.60',
  'Filter 4: ON PK Fc 1000 Hz Gain 0.6 dB Q 1.00',
  'Filter 5: ON PK Fc 2500 Hz Gain 1.4 dB Q 1.40',
  'Filter 6: ON HS Fc 8000 Hz Gain 1.2 dB Q 0.71',
].join('\n');

/** 限制自定义头像资产体积（1.5 MB），与独立二进制资产存储上限对齐。 */
export const MAX_CUSTOM_AVATAR_BYTES = 1_500_000;

export const MASCOT_PERSONA_IDS: readonly MascotPersonaId[] = ['mia', 'haru', 'luna'];

export const MASCOT_SIZES: readonly MascotSize[] = ['compact', 'balanced', 'showcase'];

/** 看板娘各尺寸档位的严格固定像素高度，确保跨 7 页 × 双语 × 主题 0 px 跳变。 */
export const MASCOT_SLOT_HEIGHTS: Readonly<Record<MascotSize | 'collapsed', number>> = {
  compact: 108,
  balanced: 132,
  showcase: 152,
  collapsed: 62,
};

export const MASCOT_LIMITS = {
  NAME_MAX_LEN: 16,
  CUSTOM_GREETING_MAX_LEN: 48,
  FLOATING_OPACITY_MIN: 0.65,
  FLOATING_OPACITY_MAX: 1.0,
  DEFAULT_FLOATING_OPACITY: 0.95,
  TAP_REACTION_MS: 1_800,
  VU_ACTIVE_THRESHOLD: 0.08,
  FLOATING_SIZE_PX: 76,
} as const;

/** 硬件实时 VU 峰峰值标尺（0..0xFFFF，削波 >= 0xFE00）与时间弹道常量。 */
export const VU_METER_CONFIG = {
  SEGMENTS: 24,
  PEAK_SCALE: 65_535,
  CLIPPING_RAW_THRESHOLD: 0xfe00,
  FLOOR_DB: -48,
  CEILING_DB: 0,
  AMBER_DB: -9,
  ROSE_DB: -3,
  POLL_INTERVAL_MS: 100,
  BAR_RELEASE_DB_PER_SEC: 36,
  PEAK_HOLD_MS: 700,
  PEAK_FALL_DB_PER_SEC: 20,
  CLIP_HOLD_MS: 1_500,
  SETTLE_EPSILON_DB: 0.05,
  MAX_DT_MS: 100,
} as const;

export const DEFAULT_PEQ_FREQS_HZ = [62, 125, 250, 500, 1_000, 2_500, 6_000, 12_000] as const;

/** 18 段可扩展调音台默认频点表（对齐 MM3A 满段声学锚点分布）。 */
export const EXTENDED_PEQ_DEFAULT_FREQS_HZ = [
  25, 40, 55, 63, 80, 100, 125, 160, 200, 250, 350, 500, 800, 1_250, 2_500, 4_500, 8_000, 14_000,
] as const;

/**
 * MM3A 近场有源监听官方基准原始频响（48 点对数采样，对齐 `MM3A-freq-response.txt` 实测曲线，
 * 以 60.0 dB 参考偏移对齐：`-3 dB @ 60.29 Hz`、`-6 dB @ 51.22 Hz`、`-10 dB @ 43.78 Hz`、`145 Hz..20 kHz = 59.98 dB`）。
 * 在线拉取官方真实 MM3A FR 前或离线环境下作为默认基线。
 */
export const MM3A_BASELINE_FR_POINTS: readonly FrPointDto[] = [
  { freqHz: 20, splDb: 25.58 },
  { freqHz: 21.2, splDb: 26.62 },
  { freqHz: 22.4, splDb: 28.1 },
  { freqHz: 24, splDb: 30.26 },
  { freqHz: 26.5, splDb: 33.61 },
  { freqHz: 29, splDb: 36.7 },
  { freqHz: 32, splDb: 40.05 },
  { freqHz: 35, splDb: 43.05 },
  { freqHz: 38.2, splDb: 45.88 },
  { freqHz: 40, splDb: 47.32 },
  { freqHz: 42.5, splDb: 49.14 },
  { freqHz: 43.7, splDb: 49.95 },
  { freqHz: 45, splDb: 50.77 },
  { freqHz: 47.5, splDb: 52.2 },
  { freqHz: 50, splDb: 53.45 },
  { freqHz: 51.5, splDb: 54.12 },
  { freqHz: 53.8, splDb: 55.04 },
  { freqHz: 56, splDb: 55.8 },
  { freqHz: 58, splDb: 56.41 },
  { freqHz: 60, splDb: 56.93 },
  { freqHz: 61.5, splDb: 57.28 },
  { freqHz: 63, splDb: 57.59 },
  { freqHz: 66, splDb: 58.12 },
  { freqHz: 70, splDb: 58.65 },
  { freqHz: 75, splDb: 59.11 },
  { freqHz: 80, splDb: 59.42 },
  { freqHz: 86.2, splDb: 59.65 },
  { freqHz: 95, splDb: 59.83 },
  { freqHz: 106, splDb: 59.93 },
  { freqHz: 118, splDb: 59.97 },
  { freqHz: 132, splDb: 59.98 },
  { freqHz: 145, splDb: 59.98 },
  { freqHz: 180, splDb: 59.98 },
  { freqHz: 250, splDb: 59.98 },
  { freqHz: 360, splDb: 59.98 },
  { freqHz: 500, splDb: 59.98 },
  { freqHz: 700, splDb: 59.98 },
  { freqHz: 1_000, splDb: 59.98 },
  { freqHz: 1_500, splDb: 59.98 },
  { freqHz: 2_200, splDb: 59.98 },
  { freqHz: 3_200, splDb: 59.98 },
  { freqHz: 5_000, splDb: 59.98 },
  { freqHz: 7_500, splDb: 59.98 },
  { freqHz: 10_000, splDb: 59.98 },
  { freqHz: 13_000, splDb: 59.98 },
  { freqHz: 16_000, splDb: 59.98 },
  { freqHz: 18_000, splDb: 59.98 },
  { freqHz: 20_000, splDb: 59.98 },
] as const;

const STANDARD_TARGET_FREQS_HZ = [
  20, 30, 45, 63, 90, 125, 180, 250, 360, 500, 750, 1_000, 1_500, 2_000, 2_500, 3_200, 4_000, 5_000,
  6_300, 8_000, 10_000, 12_500, 16_000, 20_000,
] as const;

function buildTargetPoints(offsets: readonly number[]): FrPointDto[] {
  return STANDARD_TARGET_FREQS_HZ.map((freqHz, idx) => ({
    freqHz,
    splDb: 60.0 + (offsets[idx] ?? 0),
  }));
}

/** 4 条内置标准目标参考频响（以 60 dB @ 500 Hz 对齐）。 */
export const STANDARD_TARGET_CURVES: readonly TargetCurveItem[] = [
  {
    id: 'std-vdsf-monitor',
    name: 'VDSF Monitor',
    group: 'standard',
    tags: ['Monitor', 'VDSF', 'Flat'],
    points: buildTargetPoints([
      -2.0, -1.0, -0.3, 0.2, 0.2, 0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.1, 0.0, 0.0,
      -0.1, -0.2, -0.4, -0.6, -0.9, -1.2,
    ]),
  },
  {
    id: 'std-hifi',
    name: 'Hi-Fi 音乐',
    group: 'standard',
    tags: ['Hi-Fi', 'Music'],
    points: buildTargetPoints([
      1.6, 2.0, 2.1, 1.9, 1.5, 1.0, 0.5, 0.2, 0.0, 0.0, 0.0, 0.1, 0.2, 0.3, 0.3, 0.2, 0.0, -0.2,
      -0.4, -0.6, -0.7, -0.8, -1.0, -1.2,
    ]),
  },
  {
    id: 'std-cinema',
    name: 'Cinema 影音',
    group: 'standard',
    tags: ['Cinema', 'Movie'],
    points: buildTargetPoints([
      2.6, 3.3, 3.4, 3.0, 2.2, 1.3, 0.5, 0.0, -0.2, 0.0, 0.3, 0.8, 1.1, 1.2, 1.2, 1.0, 0.8, 0.5,
      0.3, 0.2, 0.1, 0.0, -0.3, -0.6,
    ]),
  },
  {
    id: 'std-vocal',
    name: 'Vocal 人声',
    group: 'standard',
    tags: ['Vocal', 'Pop'],
    points: buildTargetPoints([
      -2.2, -1.8, -1.6, -1.4, -1.1, -0.8, -0.5, -0.3, -0.1, 0.0, 0.3, 0.7, 1.3, 1.7, 1.9, 1.7, 1.2,
      0.5, -0.2, -0.4, -0.3, -0.2, -0.4, -0.8,
    ]),
  },
] as const;

export const AUDIO_DEFAULTS = {
  BIT_DEPTH: 24,
  SAMPLE_RATE_48K_HZ: 48_000,
  SAMPLE_RATE_96K_HZ: 96_000,
  DEFAULT_MASTER_VOLUME: 12,
  DEFAULT_MASTER_VOLUME_FINE: 75,
  HID_REPORT_LEN: 64,
} as const;

export const INPUT_SOURCES: readonly InputSourceMeta[] = [
  {
    id: 'Bluetooth',
    shortLabel: 'BT',
    ledColorHex: '#3b82f6',
    ledRgb: [59, 130, 246],
    ledDotClass: 'bg-led-bt',
  },
  {
    id: 'Usb',
    shortLabel: 'USB',
    ledColorHex: '#f8fafc',
    ledRgb: [248, 250, 252],
    ledDotClass: 'bg-led-usb ring-1 ring-studio-muted/35',
  },
  {
    id: 'Aux',
    shortLabel: 'AUX',
    ledColorHex: '#22c55e',
    ledRgb: [34, 197, 94],
    ledDotClass: 'bg-led-aux',
  },
  {
    id: 'Optical',
    shortLabel: 'OPT',
    ledColorHex: '#ef4444',
    ledRgb: [239, 68, 68],
    ledDotClass: 'bg-led-opt',
  },
  {
    id: 'Coax',
    shortLabel: 'COAX',
    ledColorHex: '#eab308',
    ledRgb: [234, 179, 8],
    ledDotClass: 'bg-led-coax',
  },
];

export const INPUT_SOURCE_MAP: Record<InputSource, InputSourceMeta> = Object.fromEntries(
  INPUT_SOURCES.map((item) => [item.id, item]),
) as Record<InputSource, InputSourceMeta>;

export const EQ_PRESETS: readonly EqPresetMeta[] = [
  { id: 'Monitor', gains: [0, 0, 0, 0, 0, 0, 0, 0] },
  { id: 'Music', gains: [1.2, 0.6, -0.4, 0.0, 0.8, 1.2, 0.6, 1.4] },
  { id: 'Cinema', gains: [3.0, 1.8, -0.6, -0.4, 0.6, 1.4, 2.0, 2.4] },
  { id: 'Game', gains: [1.4, -2.2, -2.6, -0.8, 0.8, 2.0, 1.6, 0.8] },
  { id: 'CustomPeq', gains: [0, 0, 0, 0, 0, 0, 0, 0] },
];

export const FILTER_TYPE_OPTIONS: ReadonlyArray<{ id: FilterType; short: string }> = [
  { id: 'Peaking', short: 'PK' },
  { id: 'LowShelf', short: 'LS' },
  { id: 'HighShelf', short: 'HS' },
  { id: 'LowPass', short: 'LP' },
  { id: 'HighPass', short: 'HP' },
  { id: 'Off', short: 'OFF' },
];

export const FIRMWARE_TRACKS: readonly FirmwareTrack[] = [
  'Stock125',
  'V2Lite',
  'V2Full',
  'V2Debug',
];

export const COMMUNITY_PRESETS: readonly CommunityPreset[] = [
  {
    id: 'hub-vdsf-nearfield',
    author: 'MOONDROP Lab',
    downloads: '18.4k',
    likes: 2_410,
    verified: true,
    gains: [1.0, -2.5, -2.8, -0.6, 0.4, 0.5, 0.3, 0.8],
  },
  {
    id: 'hub-late-night-loudness',
    author: 'Acoustics_Lin',
    downloads: '9.2k',
    likes: 1_185,
    verified: true,
    gains: [3.8, 1.9, -0.5, 0.0, 0.4, 1.0, 1.5, 2.4],
  },
  {
    id: 'hub-anime-vocal',
    author: 'KatoMonitor',
    downloads: '6.7k',
    likes: 892,
    verified: false,
    gains: [0.4, -0.8, -1.6, 0.4, 1.5, 2.1, -1.2, 1.4],
  },
];

export function rgbToHex(r: number, g: number, b: number): string {
  const clampByte = (v: number) =>
    Math.max(LED_DEFAULTS.BRIGHTNESS_MIN, Math.min(LED_DEFAULTS.BRIGHTNESS_MAX, Math.round(v)));
  return `#${[clampByte(r), clampByte(g), clampByte(b)]
    .map((n) => n.toString(16).padStart(2, '0'))
    .join('')}`;
}

export function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace('#', '');
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
    return [LED_DEFAULTS.DEFAULT_RGB[0], LED_DEFAULTS.DEFAULT_RGB[1], LED_DEFAULTS.DEFAULT_RGB[2]];
  }
  return [
    Number.parseInt(clean.slice(0, 2), 16),
    Number.parseInt(clean.slice(2, 4), 16),
    Number.parseInt(clean.slice(4, 6), 16),
  ];
}

export function isHighLuminanceHex(hex: string, threshold = 0.78): boolean {
  if (!hex.startsWith('#')) return false;
  const [r, g, b] = hexToRgb(hex);
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255 > threshold;
}

export function clampPreGainDb(db: number): number {
  if (!Number.isFinite(db)) return PEQ_LIMITS.PRE_GAIN_MIN;
  return Math.max(PEQ_LIMITS.PRE_GAIN_MIN, Math.min(PEQ_LIMITS.PRE_GAIN_MAX, db));
}

export function createFlatPeqBands(): PeqBand[] {
  return DEFAULT_PEQ_FREQS_HZ.map((freq_hz, index) => ({
    index,
    freq_hz,
    q: 1.0,
    gain_db: 0.0,
    filter_type: 'Peaking',
  }));
}

/** 生成确定性旁路占位频段（用于 8/18 段硬件下发时清空未用槽位，避免残留系数串入）。 */
export function createBypassPeqBand(index: number): PeqBand {
  return {
    index,
    freq_hz: 1_000,
    q: 0.75,
    gain_db: 0.0,
    filter_type: 'Off',
  };
}

export function capabilitiesForTrack(track: FirmwareTrack): DeviceCapabilities {
  if (track === 'Stock125') {
    return {
      track,
      max_peq_bands: 8,
      master_vol_max: PEQ_LIMITS.MASTER_VOL_MAX,
      firmware_build_rev: null,
      supports_uac_master_vol: false,
      supports_volatile_pre_gain: false,
      supports_explicit_flash_save: false,
      supports_hid_input_switch: false,
      supports_hid_lr_reverse: false,
      supports_hid_auto_sleep: false,
      supports_hid_master_vol: false,
      supports_hid_led_rgb: false,
      supports_hid_snapshot: false,
      supports_hid_boot_config: false,
      supports_ble_gaia_f5: true,
      supports_ble_gaia_f14: true,
      supports_ble_gaia_f16: true,
      supports_ble_gaia_f23: false,
      supports_ble_gaia_f24: true,
      supports_ble_gaia_f30: true,
      supports_ble_gaia_f31: false,
      supports_v2_ota_reboot_guard: false,
      has_stock_pre_gain_flash_wear_bug: true,
      has_stock_off_timer_readback_bug: true,
    };
  }
  if (track === 'V2Lite') {
    return {
      track,
      max_peq_bands: 8,
      master_vol_max: PEQ_LIMITS.MASTER_VOL_MAX,
      firmware_build_rev: null,
      supports_uac_master_vol: true,
      supports_volatile_pre_gain: true,
      supports_explicit_flash_save: true,
      supports_hid_input_switch: true,
      supports_hid_lr_reverse: true,
      supports_hid_auto_sleep: false,
      supports_hid_master_vol: false,
      supports_hid_led_rgb: false,
      supports_hid_snapshot: false,
      supports_hid_boot_config: false,
      supports_ble_gaia_f5: true,
      supports_ble_gaia_f14: true,
      supports_ble_gaia_f16: true,
      supports_ble_gaia_f23: true,
      supports_ble_gaia_f24: true,
      supports_ble_gaia_f30: true,
      supports_ble_gaia_f31: false,
      supports_v2_ota_reboot_guard: true,
      has_stock_pre_gain_flash_wear_bug: false,
      has_stock_off_timer_readback_bug: true,
    };
  }
  return {
    track,
    max_peq_bands: 18,
    master_vol_max: PEQ_LIMITS.MASTER_VOL_MAX,
    firmware_build_rev: null,
    supports_uac_master_vol: true,
    supports_volatile_pre_gain: true,
    supports_explicit_flash_save: true,
    supports_hid_input_switch: true,
    supports_hid_lr_reverse: true,
    supports_hid_auto_sleep: true,
    supports_hid_master_vol: true,
    supports_hid_led_rgb: true,
    supports_hid_snapshot: true,
    supports_hid_boot_config: true,
    supports_ble_gaia_f5: true,
    supports_ble_gaia_f14: true,
    supports_ble_gaia_f16: true,
    supports_ble_gaia_f23: true,
    supports_ble_gaia_f24: true,
    supports_ble_gaia_f30: true,
    supports_ble_gaia_f31: true,
    supports_v2_ota_reboot_guard: true,
    has_stock_pre_gain_flash_wear_bug: false,
    has_stock_off_timer_readback_bug: false,
  };
}

/** 与 `firmware/baselines/manifest.json::v2FirmwareRelease` 对齐的本机内置自定义固件修订元数据。 */
export const BUNDLED_V2_FIRMWARE_META = {
  BUILD_REV: 2,
  RELEASE_TAG: 'v2-r2',
  RELEASED_AT: '2027-01-02',
} as const;

export function createFirmwareUpdateStatus(
  connected: boolean,
  track: FirmwareTrack,
  installedBuildRev: number | null = null,
): FirmwareUpdateStatusDto {
  const bundledBuildRev = BUNDLED_V2_FIRMWARE_META.BUILD_REV;
  const bundledReleaseTag = BUNDLED_V2_FIRMWARE_META.RELEASE_TAG;
  const bundledReleasedAt = BUNDLED_V2_FIRMWARE_META.RELEASED_AT;

  if (!connected) {
    return {
      state: 'unknown_disconnected',
      updateAvailable: false,
      installedBuildRev: null,
      bundledBuildRev,
      bundledReleaseTag,
      bundledReleasedAt,
    };
  }
  if (track === 'Stock125') {
    return {
      state: 'stock_optional_upgrade',
      updateAvailable: false,
      installedBuildRev: null,
      bundledBuildRev,
      bundledReleaseTag,
      bundledReleasedAt,
    };
  }
  const updateAvailable = (installedBuildRev ?? 0) < bundledBuildRev;
  return {
    state: updateAvailable ? 'update_available' : 'up_to_date',
    updateAvailable,
    installedBuildRev,
    bundledBuildRev,
    bundledReleaseTag,
    bundledReleasedAt,
  };
}

/** 与 `crates/mm3a-protocol/src/nvram.rs::V2_FLAG_USB_KEEPALIVE` 对齐：USB 模式下保活 BLE 链路标志位（bit5）。 */
export const V2_FLAG_USB_KEEPALIVE = 0x20;

/** 首次握手完成前的保守离线壳状态（离线展示文案统一由渲染层从 `i18nStore.m` 派生）。 */
export function createDisconnectedSnapshot(): StudioSnapshotDto {
  return {
    revision: 0,
    connected: false,
    connectionPhase: 'disconnected',
    discoveryHint: null,
    transportMode: 'disconnected',
    canControlOffTimer: false,
    deviceName: 'MOONDROP MM3A',
    firmwareVersion: '',
    firmwareTrack: 'Stock125',
    firmwareUpdate: createFirmwareUpdateStatus(false, 'Stock125', null),
    capabilities: capabilitiesForTrack('Stock125'),
    platform: {
      os: inferInitialPlatformOs(),
      formFactor: 'desktop',
      isMobile: false,
      supportsUsbHid: false,
      supportsBle: true,
      supportsTray: false,
      supportsDesktopMascot: false,
      supportsGlobalShortcuts: false,
      supportsDaemonCli: false,
      supportsNativeGlass: false,
      supportsAmbientParticles: false,
      supportsDebugWorkbench: false,
      supportsOfflineFirmwareBuild: false,
    },
    inputSource: 'Usb',
    masterVolume: 0,
    masterVolumeMax: PEQ_LIMITS.MASTER_VOL_MAX,
    volumeDb: -PEQ_LIMITS.MASTER_VOL_RANGE_DB,
    muted: false,
    lrReverse: false,
    lrBalanceDb: 0.0,
    monoDownmix: false,
    btGameMode: false,
    eqPreset: 'Monitor',
    peqBands: createFlatPeqBands(),
    preGainDb: 0.0,
    led: {
      mode: 'stock',
      custom_rgb_enabled: false,
      brightness: LED_DEFAULTS.DEFAULT_BRIGHTNESS,
      r: LED_DEFAULTS.DEFAULT_RGB[0],
      g: LED_DEFAULTS.DEFAULT_RGB[1],
      b: LED_DEFAULTS.DEFAULT_RGB[2],
      persist: true,
    },
    sleep: {
      auto_sleep_enabled: true,
      timeout_sec: SLEEP_UI_LIMITS.DEFAULT_TIMEOUT_SEC,
      off_timer_enabled: false,
      off_timer_minutes: 0,
    },
    bootConfig: {
      boot_default_source: null,
      v2_flags: 0,
      prompt_tone_muted: false,
    },
    ldacEnabled: true,
    multipointEnabled: false,
    promptToneMuted: false,
    stream: {
      transport: 'OFFLINE',
      bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
      sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
      codecLabel: '',
      linkLabel: '35D8:012E',
    },
    vu: null,
    ota: {
      phase: 'idle',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    },
    diagnostics: {
      usbVidPid: '35D8:012E',
      hidReportId: '0x4B',
      hidReportLen: AUDIO_DEFAULTS.HID_REPORT_LEN,
      btChip: 'Bluetrum BT8961B',
      ampRightMasterAddr: '0x58',
      ampLeftSlaveAddr: '0x5C',
      fotExpectedSize: FOT_CONSTANTS.EXPECTED_SIZE,
      romProductId: '0xC6A3A868',
      nvramPage0V2Offset: '0xC0..0xCF',
    },
    preferences: {
      theme: DEFAULT_THEME_ID,
      appearanceMode: DEFAULT_APPEARANCE_MODE,
      locale: DEFAULT_LOCALE,
      activeThemeId: null,
      customThemes: [],
      overdriveUnlocked: false,
      pureMonitorMode: false,
      minimizeToTray: true,
      launchAtLogin: false,
      autoReconnectOnWake: true,
      popoverPinned: false,
      popoverAutoHideOnBlur: false,
      notifications: createDefaultNotificationPreferences(),
      ambientEffect: 'off',
      ambientEffectIntensity: 'balanced',
      festiveEasterEggsEnabled: true,
      glassMode: 'liquid',
      glassIntensity: 'balanced',
      appUpdate: createDefaultAppUpdatePreferences(),
      preferencesRevision: 0,
    },
  };
}

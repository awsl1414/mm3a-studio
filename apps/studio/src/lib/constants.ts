import { DEFAULT_LOCALE } from './i18n/types';
import type {
  AutoEqTargetCurve,
  CommunityPreset,
  CommunityRegion,
  DeviceCapabilities,
  EqPresetMeta,
  FilterType,
  FirmwareTrack,
  InputSource,
  InputSourceMeta,
  PatchProfileId,
  PeqBand,
  StudioSnapshotDto,
} from './types';

/** 与 `crates/mm3a-protocol/src/constants.rs` 严格对齐的声学与硬件物理边界常量。 */
export const PEQ_LIMITS = {
  BAND_COUNT: 8,
  FREQ_MIN: 20,
  FREQ_MAX: 20_000,
  Q_MIN: 0.1,
  Q_MAX: 10.0,
  GAIN_MIN: -18.0,
  GAIN_MAX: 12.0,
  PRE_GAIN_MIN: -128.0,
  PRE_GAIN_MAX: 0.0,
  MASTER_VOL_MAX: 16,
  MASTER_VOL_RANGE_DB: 45.0,
} as const;

export const PRE_GAIN_SLIDER_MIN_DB = -24;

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
  SLIDER_MIN_MINUTES: 5,
  SLIDER_MAX_MINUTES: 120,
  SLIDER_STEP_MINUTES: 5,
  SECONDS_PER_MINUTE: 60,
} as const;

export const UI_THROTTLE_MS = {
  VOLUME: 50,
  BALANCE: 60,
  LED_BRIGHTNESS: 60,
} as const;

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

export const PATCH_PROFILE_IDS: readonly PatchProfileId[] = ['v2-lite', 'v2-full', 'v2-debug'];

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

/** 限制本地自定义头像体积（1.5 MB），避免超出浏览器 localStorage 配额。 */
export const MAX_CUSTOM_AVATAR_BYTES = 1_500_000;

export const VU_METER_CONFIG = {
  SEGMENTS: 24,
  PEAK_SCALE: 32_768,
  FLOOR_DB: -48,
  POLL_INTERVAL_MS: 100,
  AMBER_THRESHOLD_INDEX: 15,
  ROSE_THRESHOLD_INDEX: 20,
  PEAK_DECAY_LIVE: 0.03,
  PEAK_DECAY_PREVIEW: 0.025,
  PEAK_DECAY_SILENT: 0.06,
  PEAK_MIN_VISIBLE: 0.08,
  SILENCE_LEVEL_EPSILON: 0.01,
} as const;

export const DEFAULT_PEQ_FREQS_HZ = [62, 125, 250, 500, 1_000, 2_500, 6_000, 12_000] as const;

export const AUDIO_DEFAULTS = {
  BIT_DEPTH: 24,
  SAMPLE_RATE_48K_HZ: 48_000,
  SAMPLE_RATE_96K_HZ: 96_000,
  DEFAULT_MASTER_VOLUME: 12,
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
    ledDotClass: 'bg-led-usb',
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

export function volumeStepToDb(step: number): number {
  const clamped = Math.max(0, Math.min(PEQ_LIMITS.MASTER_VOL_MAX, Math.round(step)));
  return (
    (clamped / PEQ_LIMITS.MASTER_VOL_MAX) * PEQ_LIMITS.MASTER_VOL_RANGE_DB -
    PEQ_LIMITS.MASTER_VOL_RANGE_DB
  );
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

export function capabilitiesForTrack(track: FirmwareTrack): DeviceCapabilities {
  if (track === 'Stock125') {
    return {
      track,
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

/**
 * 首次握手完成前的保守离线壳状态（默认开启 Flash 保护防止误触发）。
 * 严禁在此处写入本地化占位中文；离线展示文本统一由渲染层按 `!connected` 从 `i18nStore.m` 派生。
 */
export function createDisconnectedSnapshot(): StudioSnapshotDto {
  return {
    revision: 0,
    connected: false,
    transportMode: 'disconnected',
    deviceName: 'MOONDROP MM3A',
    firmwareVersion: '',
    firmwareTrack: 'Stock125',
    capabilities: capabilitiesForTrack('Stock125'),
    platform: {
      os: 'unknown',
      isMobile: false,
      supportsTray: false,
      supportsUsbHid: false,
      supportsBle: true,
      supportsGlobalShortcuts: false,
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
      theme: 'starlight-monitor',
      locale: DEFAULT_LOCALE,
      overdriveUnlocked: false,
      pureMonitorMode: false,
      minimizeToTray: true,
      launchAtLogin: false,
      autoReconnectOnWake: true,
    },
  };
}

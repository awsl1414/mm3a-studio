/**
 * 仅限开发环境浏览器预览（`import.meta.env.DEV`）与 Vitest 测试使用的模拟数据。
 * 生产构建通过条件动态导入彻底裁剪本文件，不会打入 `apps/studio/dist`。
 */

import {
  AUDIO_DEFAULTS,
  BT_CODEC_CODES,
  BUNDLED_V2_FIRMWARE_META,
  capabilitiesForTrack,
  createDefaultAppUpdatePreferences,
  createDefaultNotificationPreferences,
  createFirmwareUpdateStatus,
  createFlatPeqBands,
  DEFAULT_THEME_ID,
  FOT_CONSTANTS,
  LED_DEFAULTS,
  MM3A_BASELINE_FR_POINTS,
  PEQ_LIMITS,
  SLEEP_UI_LIMITS,
  volumeStepToDb,
} from './constants';
import { DEFAULT_LOCALE } from './i18n/types';
import type {
  CommunityPresetRemoteDto,
  CommunityTagDto,
  DebugLogEntry,
  FirmwareTrack,
  FrPointDto,
  I2cRegisterSnapshot,
  OfficialFrCatalogDto,
  PeqBand,
  StudioSnapshotDto,
} from './types';

export function createMockSnapshot(track: FirmwareTrack = 'V2Full'): StudioSnapshotDto {
  const versionMap: Record<FirmwareTrack, string> = {
    Stock125: '1.2.5',
    V2Lite: '1.2.5-v2-lite',
    V2Full: '1.2.5-v2-full',
    V2Debug: '1.2.5-v2-debug',
  };
  const masterVolumeMax =
    track === 'Stock125' ? PEQ_LIMITS.MASTER_VOL_MAX : PEQ_LIMITS.MASTER_VOL_MAX_FINE;
  const masterVolume =
    track === 'Stock125'
      ? AUDIO_DEFAULTS.DEFAULT_MASTER_VOLUME
      : AUDIO_DEFAULTS.DEFAULT_MASTER_VOLUME_FINE;
  const installedBuildRev = track === 'Stock125' ? null : BUNDLED_V2_FIRMWARE_META.BUILD_REV;
  return {
    revision: 1,
    connected: true,
    connectionPhase: 'connected',
    discoveryHint: null,
    transportMode: 'preview',
    canControlOffTimer: true,
    deviceName: 'MOONDROP MM3A',
    firmwareVersion: versionMap[track],
    firmwareTrack: track,
    firmwareUpdate: createFirmwareUpdateStatus(true, track, installedBuildRev),
    capabilities: {
      ...capabilitiesForTrack(track),
      master_vol_max: masterVolumeMax,
      firmware_build_rev: installedBuildRev,
    },
    platform: {
      os: 'linux',
      formFactor: 'desktop',
      isMobile: false,
      supportsUsbHid: true,
      supportsBle: true,
      supportsTray: true,
      supportsDesktopMascot: true,
      supportsGlobalShortcuts: true,
      supportsDaemonCli: true,
      supportsNativeGlass: false,
      supportsAmbientParticles: true,
      supportsDebugWorkbench: true,
      supportsOfflineFirmwareBuild: true,
    },
    inputSource: 'Usb',
    masterVolume,
    masterVolumeMax,
    volumeDb: volumeStepToDb(masterVolume, masterVolumeMax),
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
      boot_default_source: 'Usb',
      v2_flags: 58,
      prompt_tone_muted: true,
    },
    ldacEnabled: true,
    multipointEnabled: false,
    promptToneMuted: true,
    stream: {
      transport: 'USB',
      bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
      sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
      codecLabel: 'UAC 1.0 PCM',
      linkLabel: '35D8:012E',
    },
    vu: {
      left_peak: 13_800,
      right_peak: 13_200,
      average_peak: 13_500,
      sample_rate_hz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
      clipping: false,
      bt_state: 0x01,
      bt_codec: BT_CODEC_CODES.LDAC,
      bt_latency_ms: 60,
      bt_game_mode: false,
      bt_link_count: 1,
    },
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
      appearanceMode: 'system',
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

export const DEV_MOCK_DEBUG_LOGS: readonly DebugLogEntry[] = [
  {
    id: 1,
    timestamp: '10:31:04.112',
    level: 'USB',
    source: 'HID 0x4B',
    message: 'Handshake OK -> device=MM3A vid:pid=35D8:012E fw=1.2.5-v2-full',
  },
  {
    id: 2,
    timestamp: '10:31:04.248',
    level: 'I2C',
    source: 'ACM8625S@0x58',
    message: 'Right/Master Amp DVC=0x48 EQ_BANK=0x02 CLIP=0',
  },
  {
    id: 3,
    timestamp: '10:31:04.254',
    level: 'I2C',
    source: 'ACM8625S@0x5C',
    message: 'Left/Slave Amp DVC=0x48 LR_SWAP=0 PHASE_SYNC=LOCKED',
  },
  {
    id: 4,
    timestamp: '10:31:08.410',
    level: 'WARN',
    source: 'GUARD',
    message: 'BLE FF15 OTA guard armed: reject mislabeled 1.2.2, hold >= 5s after 90 8B FF',
  },
];

export const DEV_MOCK_I2C_REGISTERS: readonly I2cRegisterSnapshot[] = [
  {
    busAddress: '0x58',
    channelLabel: '右声道 · 主箱',
    pageHex: '0x04',
    regHex: '0x04',
    name: 'PAGE_04 / MIXER_CTRL',
    valueHex: '0x1A',
    decoded: '96 kHz PLL 已锁定 · I2S 24-bit',
  },
  {
    busAddress: '0x58',
    channelLabel: '右声道 · 主箱',
    pageHex: '0x04',
    regHex: '0x07',
    name: 'DIG_VOL_R',
    valueHex: '0x48',
    decoded: '-11.3 dB（主箱同步）',
  },
  {
    busAddress: '0x58',
    channelLabel: '右声道 · 主箱',
    pageHex: '0x06',
    regHex: '0x18',
    name: 'DSP_BIQUAD_CTRL',
    valueHex: '0x8F',
    decoded: '2.5 kHz 四阶分频 · 8 段 PEQ 已启用',
  },
  {
    busAddress: '0x5C',
    channelLabel: '左声道 · 副箱',
    pageHex: '0x04',
    regHex: '0x04',
    name: 'PAGE_04 / MIXER_CTRL',
    valueHex: '0x1A',
    decoded: '96 kHz PLL 已锁定 · 副箱混音同步',
  },
  {
    busAddress: '0x5C',
    channelLabel: '左声道 · 副箱',
    pageHex: '0x04',
    regHex: '0x07',
    name: 'DIG_VOL_L',
    valueHex: '0x48',
    decoded: '-11.3 dB（与主箱同步）',
  },
  {
    busAddress: '0x5C',
    channelLabel: '左声道 · 副箱',
    pageHex: '0x00',
    regHex: '0x21',
    name: 'FAULT_STATUS',
    valueHex: '0x00',
    decoded: '正常（无 OVP / OTP / OCP 故障）',
  },
];

interface AnimeAvatarPalette {
  bgStart: string;
  bgEnd: string;
  hair: string;
  hairHighlight: string;
  eyes: string;
  accent: string;
  outfit: string;
}

function buildAnimeAvatarDataUrl(palette: AnimeAvatarPalette): string {
  const svg = [
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96" width="96" height="96">',
    '<defs>',
    `<linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="${palette.bgStart}"/><stop offset="100%" stop-color="${palette.bgEnd}"/></linearGradient>`,
    `<linearGradient id="hair" x1="0" y1="0" x2="0.8" y2="1"><stop offset="0%" stop-color="${palette.hairHighlight}"/><stop offset="100%" stop-color="${palette.hair}"/></linearGradient>`,
    '</defs>',
    '<rect width="96" height="96" rx="48" fill="url(#bg)"/>',
    '<circle cx="76" cy="20" r="2.2" fill="#ffffff" opacity="0.85"/>',
    '<circle cx="19" cy="28" r="1.6" fill="#ffffff" opacity="0.7"/>',
    '<path d="M22 44 C22 23, 35 14, 48 14 C61 14, 74 23, 74 44 L76 74 C66 84, 30 84, 20 74 Z" fill="url(#hair)"/>',
    `<path d="M24 94 C27 77, 36 72, 48 72 C60 72, 69 77, 72 94 Z" fill="${palette.outfit}"/>`,
    '<path d="M43 66 L53 66 L52 76 L44 76 Z" fill="#ffe6dc"/>',
    '<ellipse cx="48" cy="48" rx="18" ry="19.5" fill="#fff0ea"/>',
    `<ellipse cx="38" cy="54" rx="3.5" ry="1.8" fill="${palette.accent}" opacity="0.28"/>`,
    `<ellipse cx="58" cy="54" rx="3.5" ry="1.8" fill="${palette.accent}" opacity="0.28"/>`,
    `<ellipse cx="40.5" cy="49.5" rx="3.1" ry="3.8" fill="${palette.eyes}"/>`,
    `<ellipse cx="55.5" cy="49.5" rx="3.1" ry="3.8" fill="${palette.eyes}"/>`,
    '<circle cx="39.5" cy="48.1" r="1.2" fill="#ffffff"/>',
    '<circle cx="54.5" cy="48.1" r="1.2" fill="#ffffff"/>',
    '<path d="M45 58 Q48 60.6 51 58" fill="none" stroke="#c07c74" stroke-width="1.5" stroke-linecap="round"/>',
    '<path d="M28 42 C31 24, 42 18, 48 18 C54 18, 65 24, 68 42 C63 34, 57 31, 52 38 C49 32, 44 31, 41 39 C37 33, 32 35, 28 42 Z" fill="url(#hair)"/>',
    `<path d="M23 44 C23 23, 35 12, 48 12 C61 12, 73 23, 73 44" fill="none" stroke="${palette.accent}" stroke-width="3.2" stroke-linecap="round"/>`,
    `<rect x="19" y="40" width="7" height="16" rx="3.5" fill="${palette.accent}"/>`,
    `<rect x="70" y="40" width="7" height="16" rx="3.5" fill="${palette.accent}"/>`,
    '<circle cx="22.5" cy="48" r="1.6" fill="#ffffff" opacity="0.85"/>',
    '<circle cx="73.5" cy="48" r="1.6" fill="#ffffff" opacity="0.85"/>',
    '</svg>',
  ].join('');
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export const DEV_MOCK_AVATARS = {
  user: buildAnimeAvatarDataUrl({
    bgStart: '#1d2b57',
    bgEnd: '#4f3a88',
    hair: '#3a4f9a',
    hairHighlight: '#7dd3fc',
    eyes: '#38bdf8',
    accent: '#f472b6',
    outfit: '#26345c',
  }),
  moondropLab: buildAnimeAvatarDataUrl({
    bgStart: '#0f2847',
    bgEnd: '#1e5f8c',
    hair: '#c7d8f0',
    hairHighlight: '#f8fafc',
    eyes: '#0ea5e9',
    accent: '#38bdf8',
    outfit: '#1e3a5f',
  }),
  acousticsLin: buildAnimeAvatarDataUrl({
    bgStart: '#1b1736',
    bgEnd: '#4c2b6d',
    hair: '#4c3575',
    hairHighlight: '#a78bfa',
    eyes: '#c084fc',
    accent: '#f59e0b',
    outfit: '#2f224f',
  }),
  katoMonitor: buildAnimeAvatarDataUrl({
    bgStart: '#3d1935',
    bgEnd: '#8c2d5c',
    hair: '#d96b96',
    hairHighlight: '#fbcfe8',
    eyes: '#f43f5e',
    accent: '#fb7185',
    outfit: '#4a1d3b',
  }),
  tacticalEar: buildAnimeAvatarDataUrl({
    bgStart: '#0d2b2b',
    bgEnd: '#155e63',
    hair: '#1f4e5f',
    hairHighlight: '#5eead4',
    eyes: '#14b8a6',
    accent: '#22d3ee',
    outfit: '#133a40',
  }),
  sinfoniaK: buildAnimeAvatarDataUrl({
    bgStart: '#352212',
    bgEnd: '#7c4a1d',
    hair: '#8a5a32',
    hairHighlight: '#fcd34d',
    eyes: '#d97706',
    accent: '#fbbf24',
    outfit: '#472c18',
  }),
  nearfieldLab: buildAnimeAvatarDataUrl({
    bgStart: '#14213d',
    bgEnd: '#2e4a7d',
    hair: '#2b3a67',
    hairHighlight: '#93c5fd',
    eyes: '#3b82f6',
    accent: '#60a5fa',
    outfit: '#1d2d50',
  }),
  vinylHaze: buildAnimeAvatarDataUrl({
    bgStart: '#2d1c3a',
    bgEnd: '#6b3b5b',
    hair: '#6e3f5b',
    hairHighlight: '#f9a8d4',
    eyes: '#ec4899',
    accent: '#f59e0b',
    outfit: '#3d2448',
  }),
} as const;

export const DEV_MOCK_USER_AVATAR_DATA_URL = DEV_MOCK_AVATARS.user;

export const DEV_MOCK_AVATAR_PATH_MAP: Readonly<Record<string, string>> = {
  '/avatars/user-acoustic.svg': DEV_MOCK_AVATARS.user,
  '/avatars/moondrop-lab.svg': DEV_MOCK_AVATARS.moondropLab,
  '/avatars/acoustics-lin.svg': DEV_MOCK_AVATARS.acousticsLin,
  '/avatars/kato-monitor.svg': DEV_MOCK_AVATARS.katoMonitor,
  '/avatars/tactical-ear.svg': DEV_MOCK_AVATARS.tacticalEar,
  '/avatars/sinfonia-k.svg': DEV_MOCK_AVATARS.sinfoniaK,
  '/avatars/nearfield-lab.svg': DEV_MOCK_AVATARS.nearfieldLab,
  '/avatars/vinyl-haze.svg': DEV_MOCK_AVATARS.vinylHaze,
};

export const DEV_MOCK_COMMUNITY_TAGS: readonly CommunityTagDto[] = [
  { uuid: 'tag-vdsf', title: 'VDSF', tagType: 'style' },
  { uuid: 'tag-nearfield', title: '近场监听', tagType: 'scene' },
  { uuid: 'tag-vocal', title: '人声增强', tagType: 'style' },
  { uuid: 'tag-night', title: '深夜低频', tagType: 'scene' },
  { uuid: 'tag-gaming', title: '游戏电竞', tagType: 'scene' },
  { uuid: 'tag-classical', title: '古典原声', tagType: 'style' },
  { uuid: 'tag-deskfix', title: '桌面修正', tagType: 'correction' },
  { uuid: 'tag-pop', title: '氛围流行', tagType: 'style' },
] as const;

function buildOffsetFrCurve(offsetFn: (freqHz: number) => number): FrPointDto[] {
  return MM3A_BASELINE_FR_POINTS.map((pt) => ({
    freqHz: pt.freqHz,
    splDb: Math.round((60.0 + offsetFn(pt.freqHz)) * 100) / 100,
  }));
}

export const DEV_MOCK_REFERENCE_CURVE_POINTS: Readonly<Record<string, readonly FrPointDto[]>> = {
  'targets/vdsf-2024.frd': buildOffsetFrCurve((f) => {
    if (f < 50) return -1.8 * ((50 - f) / 30);
    if (f < 140) return 0.3;
    if (f > 8_000) return -0.9 * Math.log2(f / 8_000);
    return 0;
  }),
  'targets/harman-2019-inroom.frd': buildOffsetFrCurve((f) => {
    if (f < 200) return 2.4 * Math.max(0, Math.log2(200 / f) / 3.2);
    if (f > 1_000) return -0.75 * Math.log2(f / 1_000);
    return 0;
  }),
  'targets/diffuse-field-studio.frd': buildOffsetFrCurve((f) => {
    if (f < 80) return -0.8 * Math.log2(80 / f);
    if (f >= 2_000 && f <= 5_000) return 0.6;
    if (f > 10_000) return -0.5 * Math.log2(f / 10_000);
    return 0;
  }),
  'targets/mm3a-classic-warm.frd': buildOffsetFrCurve((f) => {
    if (f < 180) return 1.8 * Math.min(1, Math.log2(180 / Math.max(f, 35)) / 2.2);
    if (f >= 2_000 && f <= 4_500) return -0.6;
    if (f > 6_000) return -1.1 * Math.log2(f / 6_000);
    return 0;
  }),
};

export const DEV_MOCK_OFFICIAL_FR_CATALOG: OfficialFrCatalogDto = {
  mm3aOriginalPoints: MM3A_BASELINE_FR_POINTS.map((p) => ({ ...p })),
  referenceCurves: [
    {
      uuid: 'ref-vdsf-2024',
      name: 'VDSF Target 2024',
      file: 'targets/vdsf-2024.frd',
      tags: ['VDSF', 'Reference'],
      sourceType: 'official',
    },
    {
      uuid: 'ref-harman-2019',
      name: 'Harman 2019 In-Room',
      file: 'targets/harman-2019-inroom.frd',
      tags: ['Harman', 'In-Room'],
      sourceType: 'official',
    },
    {
      uuid: 'ref-diffuse-field',
      name: 'Diffuse Field Studio',
      file: 'targets/diffuse-field-studio.frd',
      tags: ['Monitor', 'Flat'],
      sourceType: 'official',
    },
    {
      uuid: 'ref-mm3a-warm',
      name: 'MM3A Classic Warm',
      file: 'targets/mm3a-classic-warm.frd',
      tags: ['Warm', 'Hi-Fi'],
      sourceType: 'official',
    },
  ],
};

function makeCustomBands(
  specs: ReadonlyArray<{
    freq_hz: number;
    gain_db: number;
    q: number;
    filter_type: PeqBand['filter_type'];
  }>,
): PeqBand[] {
  return specs.map((spec, index) => ({
    index,
    freq_hz: spec.freq_hz,
    q: spec.q,
    gain_db: spec.gain_db,
    filter_type: spec.filter_type,
  }));
}

export function createMockCommunityPresets(): CommunityPresetRemoteDto[] {
  return [
    {
      id: 'hub-vdsf-nearfield',
      title: 'VDSF 近场参考 · 60cm 桌面监听',
      summary: '补偿木质桌面 155 Hz 边界反射并保持中高频 VDSF 平直监听结像。',
      tag: 'VDSF',
      tags: ['VDSF', '近场监听', '桌面修正'],
      author: 'MOONDROP Lab',
      region: 'cn',
      downloads: 18_420,
      likes: 2_410,
      liked: false,
      favoritesCount: 1_620,
      favorited: false,
      commentsCount: 184,
      isFeatured: true,
      verified: true,
      authorAvatarUrl: '/avatars/moondrop-lab.svg',
      authorAvatarDataUrl: DEV_MOCK_AVATARS.moondropLab,
      createdAt: '2026-11-18T09:30:00Z',
      bands: makeCustomBands([
        { freq_hz: 52, gain_db: 1.4, q: 0.71, filter_type: 'LowShelf' },
        { freq_hz: 155, gain_db: -2.8, q: 2.2, filter_type: 'Peaking' },
        { freq_hz: 260, gain_db: -1.4, q: 1.6, filter_type: 'Peaking' },
        { freq_hz: 520, gain_db: 0.3, q: 1.0, filter_type: 'Peaking' },
        { freq_hz: 1_200, gain_db: 0.4, q: 1.1, filter_type: 'Peaking' },
        { freq_hz: 2_500, gain_db: 0.7, q: 1.4, filter_type: 'Peaking' },
        { freq_hz: 6_400, gain_db: -0.4, q: 2.0, filter_type: 'Peaking' },
        { freq_hz: 11_500, gain_db: 0.6, q: 0.71, filter_type: 'HighShelf' },
      ]),
      preGainDb: -1.6,
    },
    {
      id: 'hub-late-night-loudness',
      title: '深夜低频沉浸 · ISO 226 等响度',
      summary: '低声压夜晚聆听补偿极低频厚度与空气感，温和耐听不扰邻。',
      tag: '深夜低频',
      tags: ['深夜低频', '氛围流行'],
      author: 'Acoustics_Lin',
      region: 'en',
      downloads: 12_980,
      likes: 1_540,
      liked: false,
      favoritesCount: 1_310,
      favorited: false,
      commentsCount: 96,
      isFeatured: true,
      verified: true,
      authorAvatarUrl: '/avatars/acoustics-lin.svg',
      authorAvatarDataUrl: DEV_MOCK_AVATARS.acousticsLin,
      createdAt: '2026-11-26T22:15:00Z',
      bands: makeCustomBands([
        { freq_hz: 58, gain_db: 4.2, q: 0.7, filter_type: 'LowShelf' },
        { freq_hz: 115, gain_db: 1.6, q: 1.2, filter_type: 'Peaking' },
        { freq_hz: 280, gain_db: -1.2, q: 1.4, filter_type: 'Peaking' },
        { freq_hz: 700, gain_db: -0.5, q: 0.9, filter_type: 'Peaking' },
        { freq_hz: 1_800, gain_db: 0.6, q: 1.1, filter_type: 'Peaking' },
        { freq_hz: 3_400, gain_db: 1.1, q: 1.3, filter_type: 'Peaking' },
        { freq_hz: 7_500, gain_db: -0.8, q: 1.8, filter_type: 'Peaking' },
        { freq_hz: 12_000, gain_db: 2.2, q: 0.71, filter_type: 'HighShelf' },
      ]),
      preGainDb: -4.5,
    },
    {
      id: 'hub-anime-vocal',
      title: '温暖人声流行 · ACG Vocal 甜美调音',
      summary: '轻柔清理 240 Hz 胸腔浑浊，提升 2.4 kHz 歌姬临场感并修饰齿音。',
      tag: '人声增强',
      tags: ['人声增强', '氛围流行'],
      author: 'KatoMonitor',
      region: 'jp',
      downloads: 15_640,
      likes: 2_890,
      liked: false,
      favoritesCount: 2_140,
      favorited: false,
      commentsCount: 248,
      isFeatured: true,
      verified: false,
      authorAvatarUrl: '/avatars/kato-monitor.svg',
      authorAvatarDataUrl: DEV_MOCK_AVATARS.katoMonitor,
      createdAt: '2026-12-03T14:20:00Z',
      bands: makeCustomBands([
        { freq_hz: 65, gain_db: 0.8, q: 0.8, filter_type: 'LowShelf' },
        { freq_hz: 140, gain_db: -0.9, q: 1.4, filter_type: 'Peaking' },
        { freq_hz: 240, gain_db: -1.8, q: 1.6, filter_type: 'Peaking' },
        { freq_hz: 900, gain_db: 0.9, q: 1.0, filter_type: 'Peaking' },
        { freq_hz: 2_400, gain_db: 2.6, q: 1.3, filter_type: 'Peaking' },
        { freq_hz: 4_200, gain_db: 1.2, q: 1.6, filter_type: 'Peaking' },
        { freq_hz: 6_800, gain_db: -2.1, q: 3.2, filter_type: 'Peaking' },
        { freq_hz: 13_000, gain_db: 1.5, q: 0.71, filter_type: 'HighShelf' },
      ]),
      preGainDb: -2.9,
    },
    {
      id: 'hub-fps-footsteps',
      title: 'FPS 脚步定位 · 竞技瞬态增强',
      summary: '收敛轰头低频轰鸣，突出 1.8 kHz–5 kHz 脚步与换弹方位信息。',
      tag: '游戏电竞',
      tags: ['游戏电竞', '人声增强'],
      author: 'TacticalEar',
      region: 'cn',
      downloads: 11_320,
      likes: 1_190,
      liked: false,
      favoritesCount: 940,
      favorited: false,
      commentsCount: 132,
      isFeatured: false,
      verified: true,
      authorAvatarUrl: '/avatars/tactical-ear.svg',
      authorAvatarDataUrl: DEV_MOCK_AVATARS.tacticalEar,
      createdAt: '2026-12-08T18:05:00Z',
      bands: makeCustomBands([
        { freq_hz: 75, gain_db: -4.2, q: 0.71, filter_type: 'LowShelf' },
        { freq_hz: 160, gain_db: -3.0, q: 1.5, filter_type: 'Peaking' },
        { freq_hz: 320, gain_db: -1.6, q: 1.3, filter_type: 'Peaking' },
        { freq_hz: 1_000, gain_db: 0.5, q: 1.0, filter_type: 'Peaking' },
        { freq_hz: 2_000, gain_db: 2.8, q: 1.6, filter_type: 'Peaking' },
        { freq_hz: 4_500, gain_db: 3.4, q: 1.8, filter_type: 'Peaking' },
        { freq_hz: 8_000, gain_db: 1.2, q: 1.4, filter_type: 'Peaking' },
        { freq_hz: 14_000, gain_db: -1.2, q: 0.71, filter_type: 'HighShelf' },
      ]),
      preGainDb: -3.8,
    },
    {
      id: 'hub-classical-hall',
      title: '原声古典厅堂 · 弦乐宽声场',
      summary: '轻度润泽大提琴低中频共鸣，延伸 10 kHz 堂音空气感与纵深层次。',
      tag: '古典原声',
      tags: ['古典原声', 'VDSF'],
      author: 'Sinfonia_K',
      region: 'kr',
      downloads: 8_490,
      likes: 1_670,
      liked: false,
      favoritesCount: 1_480,
      favorited: false,
      commentsCount: 74,
      isFeatured: true,
      verified: true,
      authorAvatarUrl: '/avatars/sinfonia-k.svg',
      authorAvatarDataUrl: DEV_MOCK_AVATARS.sinfoniaK,
      createdAt: '2026-12-12T11:40:00Z',
      bands: makeCustomBands([
        { freq_hz: 48, gain_db: 1.6, q: 0.71, filter_type: 'LowShelf' },
        { freq_hz: 120, gain_db: 1.2, q: 1.3, filter_type: 'Peaking' },
        { freq_hz: 240, gain_db: -0.9, q: 1.5, filter_type: 'Peaking' },
        { freq_hz: 620, gain_db: 0.4, q: 1.0, filter_type: 'Peaking' },
        { freq_hz: 1_600, gain_db: -0.6, q: 1.4, filter_type: 'Peaking' },
        { freq_hz: 3_600, gain_db: 0.8, q: 1.2, filter_type: 'Peaking' },
        { freq_hz: 8_500, gain_db: 1.4, q: 1.1, filter_type: 'Peaking' },
        { freq_hz: 14_500, gain_db: 2.0, q: 0.71, filter_type: 'HighShelf' },
      ]),
      preGainDb: -2.4,
    },
    {
      id: 'hub-desk-mode-fix',
      title: '桌面防驻波修正 · 靠墙 15cm 专版',
      summary: '针对靠墙摆放常见 115 Hz / 185 Hz 双驻波峰做高 Q 精准削峰。',
      tag: '桌面修正',
      tags: ['桌面修正', '近场监听'],
      author: 'NearfieldLab',
      region: 'cn',
      downloads: 10_150,
      likes: 1_320,
      liked: false,
      favoritesCount: 1_190,
      favorited: false,
      commentsCount: 158,
      isFeatured: false,
      verified: true,
      authorAvatarUrl: '/avatars/nearfield-lab.svg',
      authorAvatarDataUrl: DEV_MOCK_AVATARS.nearfieldLab,
      createdAt: '2026-12-16T08:00:00Z',
      bands: makeCustomBands([
        { freq_hz: 45, gain_db: 0.6, q: 0.8, filter_type: 'LowShelf' },
        { freq_hz: 115, gain_db: -5.2, q: 4.2, filter_type: 'Peaking' },
        { freq_hz: 185, gain_db: -3.6, q: 3.6, filter_type: 'Peaking' },
        { freq_hz: 340, gain_db: 1.1, q: 1.8, filter_type: 'Peaking' },
        { freq_hz: 850, gain_db: -0.4, q: 1.4, filter_type: 'Peaking' },
        { freq_hz: 2_600, gain_db: 0.8, q: 1.6, filter_type: 'Peaking' },
        { freq_hz: 5_800, gain_db: 0.3, q: 1.4, filter_type: 'Peaking' },
        { freq_hz: 12_000, gain_db: 0.5, q: 0.71, filter_type: 'HighShelf' },
      ]),
      preGainDb: -1.3,
    },
    {
      id: 'hub-lofi-warm-jazz',
      title: '暖调爵士 & Lo-Fi 律动',
      summary: '饱满醇厚中低频配合柔和高频倾斜，长时间办公伴听轻松不疲惫。',
      tag: '氛围流行',
      tags: ['氛围流行', '深夜低频'],
      author: 'VinylHaze',
      region: 'en',
      downloads: 7_310,
      likes: 980,
      liked: false,
      favoritesCount: 865,
      favorited: false,
      commentsCount: 61,
      isFeatured: false,
      verified: false,
      authorAvatarUrl: '/avatars/vinyl-haze.svg',
      authorAvatarDataUrl: DEV_MOCK_AVATARS.vinylHaze,
      createdAt: '2026-12-20T19:45:00Z',
      bands: makeCustomBands([
        { freq_hz: 70, gain_db: 2.6, q: 0.71, filter_type: 'LowShelf' },
        { freq_hz: 160, gain_db: 1.8, q: 1.1, filter_type: 'Peaking' },
        { freq_hz: 420, gain_db: 0.9, q: 1.0, filter_type: 'Peaking' },
        { freq_hz: 1_100, gain_db: 0.3, q: 1.0, filter_type: 'Peaking' },
        { freq_hz: 2_800, gain_db: -1.2, q: 1.2, filter_type: 'Peaking' },
        { freq_hz: 5_200, gain_db: -1.6, q: 1.4, filter_type: 'Peaking' },
        { freq_hz: 9_000, gain_db: -2.2, q: 0.71, filter_type: 'HighShelf' },
        { freq_hz: 15_000, gain_db: -1.0, q: 1.0, filter_type: 'Peaking' },
      ]),
      preGainDb: -3.2,
    },
  ];
}

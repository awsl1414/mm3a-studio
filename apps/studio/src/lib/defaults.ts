/**
 * 仅限开发环境浏览器预览（`import.meta.env.DEV`）与 Vitest 测试使用的模拟数据。
 * 生产构建通过条件动态导入彻底裁剪本文件，不会打入 `apps/studio/dist`。
 */

import {
  AUDIO_DEFAULTS,
  BT_CODEC_CODES,
  capabilitiesForTrack,
  createFlatPeqBands,
  FOT_CONSTANTS,
  LED_DEFAULTS,
  PEQ_LIMITS,
  SLEEP_UI_LIMITS,
  volumeStepToDb,
} from './constants';
import { DEFAULT_LOCALE } from './i18n/types';
import type {
  CommunityPresetRemoteDto,
  DebugLogEntry,
  FirmwareTrack,
  I2cRegisterSnapshot,
  StudioSnapshotDto,
} from './types';

export function createMockSnapshot(track: FirmwareTrack = 'V2Full'): StudioSnapshotDto {
  const versionMap: Record<FirmwareTrack, string> = {
    Stock125: '1.2.5',
    V2Lite: '1.2.5-v2-lite',
    V2Full: '1.2.5-v2-full',
    V2Debug: '1.2.5-v2-debug',
  };
  return {
    revision: 1,
    connected: true,
    transportMode: 'preview',
    deviceName: 'MOONDROP MM3A',
    firmwareVersion: versionMap[track],
    firmwareTrack: track,
    capabilities: capabilitiesForTrack(track),
    platform: {
      os: 'linux',
      isMobile: false,
      supportsTray: true,
      supportsUsbHid: true,
      supportsBle: true,
      supportsGlobalShortcuts: true,
    },
    inputSource: 'Usb',
    masterVolume: AUDIO_DEFAULTS.DEFAULT_MASTER_VOLUME,
    masterVolumeMax: PEQ_LIMITS.MASTER_VOL_MAX,
    volumeDb: volumeStepToDb(AUDIO_DEFAULTS.DEFAULT_MASTER_VOLUME),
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
      bt_state: 0x02,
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
    channelLabel: 'Right / Master',
    regHex: '0x04',
    name: 'PAGE_04 / MIXER_CTRL',
    valueHex: '0x1A',
    decoded: '96 kHz PLL locked · I2S 24-bit',
  },
  {
    busAddress: '0x58',
    channelLabel: 'Right / Master',
    regHex: '0x07',
    name: 'DIG_VOL_R',
    valueHex: '0x48',
    decoded: '-11.3 dB (Master sync)',
  },
  {
    busAddress: '0x58',
    channelLabel: 'Right / Master',
    regHex: '0x18',
    name: 'DSP_BIQUAD_CTRL',
    valueHex: '0x8F',
    decoded: '2.5 kHz 4th-order XO · 8-band PEQ active',
  },
  {
    busAddress: '0x5C',
    channelLabel: 'Left / Slave',
    regHex: '0x04',
    name: 'PAGE_04 / MIXER_CTRL',
    valueHex: '0x1A',
    decoded: '96 kHz PLL locked · Slave mixer sync',
  },
  {
    busAddress: '0x5C',
    channelLabel: 'Left / Slave',
    regHex: '0x07',
    name: 'DIG_VOL_L',
    valueHex: '0x48',
    decoded: '-11.3 dB (Synced with Master)',
  },
  {
    busAddress: '0x5C',
    channelLabel: 'Left / Slave',
    regHex: '0x21',
    name: 'FAULT_STATUS',
    valueHex: '0x00',
    decoded: 'OK (No OVP / OTP / OCP fault)',
  },
];

export function createMockCommunityPresets(): CommunityPresetRemoteDto[] {
  const mkBands = (gains: readonly number[]) =>
    createFlatPeqBands().map((b, idx) => ({
      ...b,
      gain_db: gains[idx] ?? 0,
    }));

  return [
    {
      id: 'hub-vdsf-nearfield',
      title: 'VDSF Desktop Nearfield · 60cm',
      summary: 'Compensates 160 Hz wooden desk reflection and nearfield angle.',
      tag: 'Official',
      author: 'MOONDROP Lab',
      region: 'cn',
      downloads: 18_420,
      likes: 2_410,
      liked: false,
      verified: true,
      bands: mkBands([1.0, -2.5, -2.8, -0.6, 0.4, 0.5, 0.3, 0.8]),
      preGainDb: -1.4,
    },
    {
      id: 'hub-late-night-loudness',
      title: 'Late-Night Equal-Loudness ISO 226',
      summary: 'Preserves sub-bass weight and crisp vocals at low -30 dB SPL.',
      tag: 'Featured',
      author: 'Acoustics_Lin',
      region: 'en',
      downloads: 9_215,
      likes: 1_185,
      liked: false,
      verified: true,
      bands: mkBands([3.8, 1.9, -0.5, 0.0, 0.4, 1.0, 1.5, 2.4]),
      preGainDb: -4.0,
    },
    {
      id: 'hub-anime-vocal',
      title: 'Crisp Female Vocal (Harman + VDSF)',
      summary: 'Gently trims 250 Hz chestiness, lifts 2.5 kHz presence and tames 6 kHz.',
      tag: 'Vocal',
      author: 'KatoMonitor',
      region: 'jp',
      downloads: 6_740,
      likes: 892,
      liked: false,
      verified: false,
      bands: mkBands([0.4, -0.8, -1.6, 0.4, 1.5, 2.1, -1.2, 1.4]),
      preGainDb: -2.4,
    },
  ];
}

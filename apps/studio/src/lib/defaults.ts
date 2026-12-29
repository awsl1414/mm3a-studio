import type {
  AppSceneRule,
  CommunityPreset,
  DebugLogEntry,
  EqPresetMeta,
  FirmwareInfo,
  FirmwareTrack,
  HotkeyBinding,
  I2cRegisterSnapshot,
  InputSource,
  InputSourceMeta,
  PeqBand,
  StudioSnapshot,
} from './types';

export const INPUT_SOURCES: InputSourceMeta[] = [
  {
    id: 'bt',
    label: '蓝牙',
    shortLabel: 'BT',
    ledName: '蓝灯',
    ledColorHex: '#3b82f6',
    ledDotClass: 'bg-led-bt shadow-[0_0_8px_rgba(59,130,246,0.85)]',
    description: 'LDAC / AAC / 60ms 游戏低延迟',
  },
  {
    id: 'usb',
    label: 'USB DAC',
    shortLabel: 'USB',
    ledName: '白灯',
    ledColorHex: '#f8fafc',
    ledDotClass: 'bg-led-usb shadow-[0_0_8px_rgba(248,250,252,0.85)]',
    description: 'UAC 24-bit / 96 kHz 无损直通',
  },
  {
    id: 'aux',
    label: 'AUX 模拟',
    shortLabel: 'AUX',
    ledName: '绿灯',
    ledColorHex: '#22c55e',
    ledDotClass: 'bg-led-aux shadow-[0_0_8px_rgba(34,197,94,0.85)]',
    description: 'TRS / RCA 线路输入直连',
  },
  {
    id: 'optical',
    label: '光纤',
    shortLabel: 'OPT',
    ledName: '红灯',
    ledColorHex: '#ef4444',
    ledDotClass: 'bg-led-opt shadow-[0_0_8px_rgba(239,68,68,0.85)]',
    description: 'TOSLINK 24-bit 数字光纤',
  },
  {
    id: 'coax',
    label: '同轴',
    shortLabel: 'COAX',
    ledName: '黄灯',
    ledColorHex: '#eab308',
    ledDotClass: 'bg-led-coax shadow-[0_0_8px_rgba(234,179,8,0.85)]',
    description: 'S/PDIF 同轴数字输入',
  },
];

export const INPUT_SOURCE_MAP: Record<InputSource, InputSourceMeta> = Object.fromEntries(
  INPUT_SOURCES.map((item) => [item.id, item]),
) as Record<InputSource, InputSourceMeta>;

export const EQ_PRESETS: EqPresetMeta[] = [
  {
    id: 'monitor_flat',
    label: '监听平直',
    subtitle: '水月雨 VDSF 近场参考',
    gains: [0, 0, 0, 0, 0, 0, 0, 0],
  },
  {
    id: 'vocal_studio',
    label: '人声近场',
    subtitle: '中频密度增强 + 齿音柔化',
    gains: [-1.0, 0.0, 0.8, 1.8, 2.2, 1.2, -0.8, 0.5],
  },
  {
    id: 'desk_boundary',
    label: '桌面去驻波',
    subtitle: '抑制 125–250 Hz 桌面反射峰',
    gains: [1.5, -2.8, -3.4, -1.2, 0.4, 0.6, 0.8, 1.0],
  },
  {
    id: 'cinema_wide',
    label: '影音动态',
    subtitle: '低频延伸与高频空气感',
    gains: [3.2, 2.0, -0.6, -0.4, 0.6, 1.4, 2.2, 2.8],
  },
  {
    id: 'custom_peq',
    label: '自定义 PEQ',
    subtitle: '8 段双二阶参数均衡',
    gains: [1.2, -1.8, -2.2, 0.5, 1.1, 0.8, -0.4, 1.6],
  },
];

export const DEFAULT_PEQ_BANDS: PeqBand[] = [
  { index: 0, freqHz: 62, gainDb: 1.2, q: 1.1, enabled: true },
  { index: 1, freqHz: 125, gainDb: -1.8, q: 2.2, enabled: true },
  { index: 2, freqHz: 250, gainDb: -2.2, q: 1.8, enabled: true },
  { index: 3, freqHz: 500, gainDb: 0.5, q: 1.4, enabled: true },
  { index: 4, freqHz: 1000, gainDb: 1.1, q: 1.2, enabled: true },
  { index: 5, freqHz: 2500, gainDb: 0.8, q: 1.5, enabled: true },
  { index: 6, freqHz: 6000, gainDb: -0.4, q: 1.9, enabled: true },
  { index: 7, freqHz: 12000, gainDb: 1.6, q: 0.9, enabled: true },
];

export function buildFirmwareInfo(track: FirmwareTrack): FirmwareInfo {
  if (track === 'stock_1_2_5') {
    return {
      track: 'stock_1_2_5',
      version: '1.2.5',
      displayLabel: '原厂 1.2.5 · Flash 保护开启',
      flashProtectionEnabled: true,
      customUnlockLevel: 'stock',
      btChip: 'Bluetrum AB5632B',
      ampChip: 'Dual ACM8625S (0x58 / 0x5C)',
    };
  }
  return {
    track: 'custom_v2_full',
    version: '2.0.0-full',
    displayLabel: '自制固件 v2-full · 全功能解锁',
    flashProtectionEnabled: false,
    customUnlockLevel: 'v2-full',
    btChip: 'Bluetrum AB5632B',
    ampChip: 'Dual ACM8625S (0x58 / 0x5C)',
  };
}

export function volumeToDb(volume: number): number {
  if (volume <= 0) return -60.0;
  const clamped = Math.min(100, Math.max(0, volume));
  return Number((((clamped - 100) / 100) * 60).toFixed(1));
}

export function createDefaultSnapshot(track: FirmwareTrack = 'custom_v2_full'): StudioSnapshot {
  return {
    connected: true,
    transportMode: 'demo_preview',
    deviceName: 'MOONDROP MM3A',
    firmware: buildFirmwareInfo(track),
    inputSource: 'usb',
    masterVolume: 72,
    volumeDb: volumeToDb(72),
    muted: false,
    lrBalanceDb: 0.0,
    monoDownmix: false,
    lrReverse: false,
    btGameMode: false,
    eqPreset: 'desk_boundary',
    peqBands: DEFAULT_PEQ_BANDS.map((band) => ({ ...band })),
    led: {
      enabled: true,
      blackout: false,
      brightness: 168,
      colorHex: '#f8fafc',
      followInputColor: true,
    },
    autoSleep: {
      enabled: true,
      timeoutMinutes: 20,
    },
    promptToneMuted: true,
    bootDefaultInput: 'usb',
    ldacEnabled: true,
    multipointEnabled: true,
    stream: {
      transport: 'USB',
      bitDepth: 24,
      sampleRateKhz: 96,
      codecLabel: 'UAC 2.0 PCM',
      usbVidPid: '3353:3713',
    },
  };
}

export const COMMUNITY_PRESETS: CommunityPreset[] = [
  {
    id: 'hub-vdsf-nearfield',
    title: 'VDSF 桌面近场修正 · 60cm 听距',
    author: '水月雨声学实验室',
    tag: '官方认证',
    downloads: '18.4k',
    likes: 2410,
    verified: true,
    summary: '针对标准木质桌面 160 Hz 反射与近场仰角补偿，保持中高频平滑衔接。',
    gains: [1.0, -2.5, -2.8, -0.6, 0.4, 0.5, 0.3, 0.8],
  },
  {
    id: 'hub-late-night-loudness',
    title: '深夜小音量等响度补偿',
    author: 'Acoustics_Lin',
    tag: '社区精选',
    downloads: '9.2k',
    likes: 1185,
    verified: true,
    summary: '依据 ISO 226 等响曲线，在 -30 dB 夜间听音下保留丰满低频与清晰对白。',
    gains: [3.8, 1.9, -0.5, 0.0, 0.4, 1.0, 1.5, 2.4],
  },
  {
    id: 'hub-anime-vocal',
    title: '日系女声清透微调 (Harman + VDSF)',
    author: 'KatoMonitor',
    tag: '人声向',
    downloads: '6.7k',
    likes: 892,
    verified: false,
    summary: '轻度衰减 250 Hz 胸腔厚重感，提升 2.5 kHz 结像并抑制 6 kHz 齿音。',
    gains: [0.4, -0.8, -1.6, 0.4, 1.5, 2.1, -1.2, 1.4],
  },
];

export const INITIAL_DEBUG_LOGS: DebugLogEntry[] = [
  {
    id: 1,
    timestamp: '10:31:04.112',
    level: 'USB',
    source: 'EP0/HID',
    message: 'Handshake OK -> device=MM3A vid:pid=3353:3713 fw=2.0.0-full cap_mask=0x00FF',
  },
  {
    id: 2,
    timestamp: '10:31:04.248',
    level: 'I2C',
    source: 'ACM8625S@0x58',
    message: 'Master AMP (L/HF+LF) DVC=0x48 (-16.8 dB) EQ_BANK=0x02 CLIP_DETECT=0',
  },
  {
    id: 3,
    timestamp: '10:31:04.254',
    level: 'I2C',
    source: 'ACM8625S@0x5C',
    message: 'Slave AMP (R/HF+LF) DVC=0x48 (-16.8 dB) LR_SWAP=0 PHASE_SYNC=LOCKED',
  },
  {
    id: 4,
    timestamp: '10:31:05.002',
    level: 'INFO',
    source: 'RINGBUF',
    message: 'WS2812B 24-bit dimmer active: rgb=#F8FAFC duty=168/255 auto_sleep=20m',
  },
  {
    id: 5,
    timestamp: '10:31:08.410',
    level: 'WARN',
    source: 'GUARD',
    message: 'OTA guard armed: stock 1.2.2 image hash blocked; post-commit >= 5s hold enforced',
  },
];

export const I2C_REGISTERS: I2cRegisterSnapshot[] = [
  {
    busAddress: '0x58',
    channelLabel: '主箱功放 (Left)',
    regHex: '0x04',
    name: 'SYS_CTRL / CLK_CFG',
    valueHex: '0x1A',
    decoded: '96 kHz PLL Locked · I2S 24-bit',
  },
  {
    busAddress: '0x58',
    channelLabel: '主箱功放 (Left)',
    regHex: '0x07',
    name: 'DIG_VOL_L',
    valueHex: '0x48',
    decoded: '-16.80 dB (0.05 dB fine trim)',
  },
  {
    busAddress: '0x58',
    channelLabel: '主箱功放 (Left)',
    regHex: '0x18',
    name: 'DSP_BIQUAD_CTRL',
    valueHex: '0x8F',
    decoded: '8-Band PEQ Active · DRC Soft',
  },
  {
    busAddress: '0x5C',
    channelLabel: '副箱功放 (Right)',
    regHex: '0x04',
    name: 'SYS_CTRL / CLK_CFG',
    valueHex: '0x1A',
    decoded: '96 kHz PLL Locked · Slave Sync',
  },
  {
    busAddress: '0x5C',
    channelLabel: '副箱功放 (Right)',
    regHex: '0x07',
    name: 'DIG_VOL_R',
    valueHex: '0x48',
    decoded: '-16.80 dB (Matched)',
  },
  {
    busAddress: '0x5C',
    channelLabel: '副箱功放 (Right)',
    regHex: '0x21',
    name: 'FAULT_STATUS',
    valueHex: '0x00',
    decoded: 'Normal (No OVP / OTP / OCP)',
  },
];

export const DEFAULT_HOTKEYS: HotkeyBinding[] = [
  { id: 'hk-mute', action: '快速静音 / 取消静音', shortcut: 'Ctrl + Alt + M', enabled: true },
  { id: 'hk-usb', action: '切换至 USB DAC', shortcut: 'Ctrl + Alt + 1', enabled: true },
  { id: 'hk-bt', action: '切换至蓝牙输入', shortcut: 'Ctrl + Alt + 2', enabled: true },
  { id: 'hk-led', action: '夜间指示灯一键熄屏', shortcut: 'Ctrl + Alt + L', enabled: true },
  { id: 'hk-tray', action: '呼出系统托盘快捷面板', shortcut: 'Ctrl + Alt + Space', enabled: false },
];

export const DEFAULT_SCENE_RULES: AppSceneRule[] = [
  {
    id: 'rule-daw',
    appName: 'Ableton Live / REAPER',
    processHint: 'reaper / live',
    inputSource: 'usb',
    eqPreset: 'monitor_flat',
    btGameMode: false,
    enabled: true,
  },
  {
    id: 'rule-fps',
    appName: 'CS2 / Valorant',
    processHint: 'cs2 / valorant',
    inputSource: 'usb',
    eqPreset: 'desk_boundary',
    btGameMode: true,
    enabled: true,
  },
  {
    id: 'rule-media',
    appName: 'mpv / PotPlayer',
    processHint: 'mpv / potplayer',
    inputSource: 'optical',
    eqPreset: 'cinema_wide',
    btGameMode: false,
    enabled: false,
  },
];

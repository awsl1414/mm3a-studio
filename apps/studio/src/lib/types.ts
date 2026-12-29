export type InputSource = 'bt' | 'usb' | 'aux' | 'optical' | 'coax';

export type EqPresetId =
  'monitor_flat' | 'vocal_studio' | 'desk_boundary' | 'cinema_wide' | 'custom_peq';

export type FirmwareTrack = 'stock_1_2_5' | 'custom_v2_full';

export type NavSection =
  'console' | 'eq_community' | 'light_sleep' | 'firmware' | 'debug' | 'automation';

export interface PeqBand {
  index: number;
  freqHz: number;
  gainDb: number;
  q: number;
  enabled: boolean;
}

export interface LedConfig {
  enabled: boolean;
  blackout: boolean;
  brightness: number; // 0..=255 (24-bit WS2812B dimmer on v2-full)
  colorHex: string;
  followInputColor: boolean;
}

export interface AutoSleepConfig {
  enabled: boolean;
  timeoutMinutes: number;
}

export interface AudioStreamInfo {
  transport: string;
  bitDepth: number;
  sampleRateKhz: number;
  codecLabel: string;
  usbVidPid: string;
}

export interface FirmwareInfo {
  track: FirmwareTrack;
  version: string;
  displayLabel: string;
  flashProtectionEnabled: boolean;
  customUnlockLevel: 'stock' | 'v2-lite' | 'v2-full';
  btChip: string;
  ampChip: string;
}

export interface StudioSnapshot {
  connected: boolean;
  transportMode: 'usb_hid' | 'ble_gatt' | 'demo_preview';
  deviceName: string;
  firmware: FirmwareInfo;
  inputSource: InputSource;
  masterVolume: number; // 0..=100
  volumeDb: number; // -60.0..=0.0
  muted: boolean;
  lrBalanceDb: number; // -6.00..=+6.00 in 0.05 dB steps
  monoDownmix: boolean;
  lrReverse: boolean;
  btGameMode: boolean; // 60ms low-latency BT mode
  eqPreset: EqPresetId;
  peqBands: PeqBand[];
  led: LedConfig;
  autoSleep: AutoSleepConfig;
  promptToneMuted: boolean;
  bootDefaultInput: InputSource;
  ldacEnabled: boolean;
  multipointEnabled: boolean;
  stream: AudioStreamInfo;
}

export interface InputSourceMeta {
  id: InputSource;
  label: string;
  shortLabel: string;
  ledName: string;
  ledColorHex: string;
  ledDotClass: string;
  description: string;
}

export interface EqPresetMeta {
  id: EqPresetId;
  label: string;
  subtitle: string;
  gains: number[];
}

export interface CommunityPreset {
  id: string;
  title: string;
  author: string;
  tag: string;
  downloads: string;
  likes: number;
  verified: boolean;
  summary: string;
  gains: number[];
}

export interface DebugLogEntry {
  id: number;
  timestamp: string;
  level: 'INFO' | 'I2C' | 'USB' | 'WARN';
  source: string;
  message: string;
}

export interface I2cRegisterSnapshot {
  busAddress: '0x58' | '0x5C';
  channelLabel: string;
  regHex: string;
  name: string;
  valueHex: string;
  decoded: string;
}

export interface HotkeyBinding {
  id: string;
  action: string;
  shortcut: string;
  enabled: boolean;
}

export interface AppSceneRule {
  id: string;
  appName: string;
  processHint: string;
  inputSource: InputSource;
  eqPreset: EqPresetId;
  btGameMode: boolean;
  enabled: boolean;
}

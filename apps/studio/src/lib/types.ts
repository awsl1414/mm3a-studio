import { isStudioLocale, type StudioLocale } from './i18n/types';

export type { StudioLocale };

export type InputSource = 'Bluetooth' | 'Usb' | 'Aux' | 'Optical' | 'Coax';

export type EqPreset =
  'Monitor' | 'Music' | 'Cinema' | 'Game' | 'HiddenFlat4' | 'HiddenFlat5' | 'CustomPeq';

export type FilterType = 'Off' | 'LowShelf' | 'Peaking' | 'HighShelf' | 'LowPass' | 'HighPass';

export type FirmwareTrack = 'Stock125' | 'V2Lite' | 'V2Full' | 'V2Debug';

export type ErrorCode =
  | 'INVALID_ARGS'
  | 'DEVICE_NOT_FOUND'
  | 'IDENTITY_REJECTED'
  | 'FLASH_PROTECTION_BLOCKED'
  | 'UNSUPPORTED_CAPABILITY'
  | 'PROTOCOL_ERROR'
  | 'FOT_VALIDATION_FAILED'
  | 'OTA_PREFLIGHT_FAILED'
  | 'TRANSPORT_IO'
  | 'DAEMON_UNAVAILABLE'
  | 'INTERNAL_ERROR';

export interface CommandError {
  code: ErrorCode;
  message: string;
  recoverable: boolean;
  details?: Record<string, unknown>;
}

/** 与 `crates/mm3a-protocol/src/types.rs::DeviceCapabilities` 字段 1:1 对齐。 */
export interface DeviceCapabilities {
  track: FirmwareTrack;
  supports_uac_master_vol: boolean;
  supports_volatile_pre_gain: boolean;
  supports_explicit_flash_save: boolean;
  supports_hid_input_switch: boolean;
  supports_hid_lr_reverse: boolean;
  supports_hid_auto_sleep: boolean;
  supports_hid_master_vol: boolean;
  supports_hid_led_rgb: boolean;
  supports_hid_snapshot: boolean;
  supports_hid_boot_config: boolean;
  supports_ble_gaia_f5: boolean;
  supports_ble_gaia_f14: boolean;
  supports_ble_gaia_f16: boolean;
  supports_ble_gaia_f23: boolean;
  supports_ble_gaia_f24: boolean;
  supports_ble_gaia_f30: boolean;
  supports_ble_gaia_f31: boolean;
  supports_v2_ota_reboot_guard: boolean;
  has_stock_pre_gain_flash_wear_bug: boolean;
  has_stock_off_timer_readback_bug: boolean;
}

export interface PlatformCapabilities {
  os: string;
  isMobile: boolean;
  supportsTray: boolean;
  supportsUsbHid: boolean;
  supportsBle: boolean;
  supportsGlobalShortcuts: boolean;
}

/** 与 `crates/mm3a-protocol/src/types.rs::PeqBand` 字段 1:1 对齐。 */
export interface PeqBand {
  index: number;
  freq_hz: number;
  q: number;
  gain_db: number;
  filter_type: FilterType;
}

/** 与 `crates/mm3a-protocol/src/types.rs::LedConfig` 字段 1:1 对齐。 */
export interface LedConfig {
  custom_rgb_enabled: boolean;
  brightness: number;
  r: number;
  g: number;
  b: number;
  persist: boolean;
}

/** 与 `crates/mm3a-protocol/src/types.rs::SleepConfig` 字段 1:1 对齐。 */
export interface SleepConfig {
  auto_sleep_enabled: boolean;
  timeout_sec: number;
  off_timer_enabled: boolean;
  off_timer_minutes: number;
}

/** 与 `crates/mm3a-protocol/src/types.rs::BootConfig` 字段 1:1 对齐。 */
export interface BootConfig {
  boot_default_source: InputSource | null;
  v2_flags: number;
  prompt_tone_muted: boolean;
}

/** 与 `crates/mm3a-protocol/src/types.rs::StereoVuTelemetry` 字段 1:1 对齐。 */
export interface StereoVuTelemetry {
  left_peak: number;
  right_peak: number;
  average_peak: number;
  sample_rate_hz: number | null;
  clipping: boolean;
  bt_state: number | null;
  bt_codec?: number | null;
  bt_latency_ms?: number | null;
  bt_game_mode?: boolean | null;
  bt_link_count?: number | null;
}

export type AutoEqTargetCurve = 'hifi' | 'monitor' | 'movie' | 'vocal';

export interface AutoEqSolveRequest {
  measurementText: string;
  targetCurve: AutoEqTargetCurve;
  maxBoostDb: number;
  sampleRateHz?: number;
}

export interface AutoEqSolveResult {
  bands: PeqBand[];
  recommendedPreGainDb: number;
  rmsErrorBeforeDb: number;
  rmsErrorAfterDb: number;
  pointCount: number;
  targetCurve: AutoEqTargetCurve;
}

export interface ApoImportResult {
  bands: PeqBand[];
  rawPreampDb: number | null;
  safePreGainDb: number;
  clampedPositivePreamp: boolean;
  activeBandCount: number;
}

export type CommunityRegion = 'cn' | 'en' | 'jp' | 'kr';

export type CommunityAuthMode = 'password' | 'code';

export interface CommunitySessionDto {
  signedIn: boolean;
  region: CommunityRegion;
  accountHint: string | null;
  nickname: string | null;
  expiresAtEpochSec: number | null;
}

export interface CommunityLoginRequest {
  region: CommunityRegion;
  authMode: CommunityAuthMode;
  account: string;
  /** 登录密码或一次性验证码；严禁写入日志或持久化 Store。 */
  secret: string;
}

export interface CommunityPresetRemoteDto {
  id: string;
  title: string;
  summary: string;
  tag: string;
  author: string;
  region: CommunityRegion;
  downloads: number;
  likes: number;
  liked: boolean;
  verified: boolean;
  bands: PeqBand[];
  preGainDb: number;
}

export interface PublishPresetRequest {
  title: string;
  summary: string;
  tag: string;
  region: CommunityRegion;
  bands: PeqBand[];
  preGainDb: number;
}

export type PatchProfileId = 'v2-lite' | 'v2-full' | 'v2-debug';

export type OtaTargetProfile = PatchProfileId | 'stock-1.2.5';

export interface BuildPatchFotRequest {
  profile: PatchProfileId;
  baselineFotPath: string;
  xresSilentPack: boolean;
}

export interface PatchFotInspectDto {
  path: string;
  fileName: string;
  sizeBytes: number;
  magicValid: boolean;
  bootTag: string;
  romProductId: string;
  crcValid: boolean;
  sha256: string;
  detectedProfile: OtaTargetProfile | 'unknown';
  xresSilentPack: boolean;
  valid: boolean;
  rejectionReason: string | null;
}

export interface OtaPreflightCheckItemDto {
  id: string;
  passed: boolean;
  detail: string;
}

export interface OtaPreflightDto {
  ready: boolean;
  fotPath: string;
  bleConnected: boolean;
  usbDisconnected: boolean;
  gaiaCoreVerified: boolean;
  batteryOrAcStable: boolean;
  fotVerified: boolean;
  checks: OtaPreflightCheckItemDto[];
  blockingReason: string | null;
}

export interface StartBleOtaRequest {
  fotPath: string;
  targetProfile: OtaTargetProfile;
  safetyChecklist: readonly [boolean, boolean, boolean, boolean, boolean];
}

export interface DebugRamSnapshotDto {
  capturedAt: string;
  firmwareTrack: FirmwareTrack;
  nvramPage0Hex: string;
  v2CfgCrc8Hex: string;
  v2FlagsHex: string;
  activeSourceCode: number;
  btStateCode: number | null;
  btCodecCode: number | null;
  btLatencyMs: number | null;
  btLinkCount: number | null;
  sampleRateHz: number | null;
  registers: I2cRegisterSnapshot[];
}

export interface AudioStreamInfoDto {
  transport: string;
  bitDepth: number;
  sampleRateHz: number;
  codecLabel: string;
  linkLabel: string;
}

export interface OtaStatusDto {
  phase: string;
  blocksSent: number;
  totalBlocks: number;
  minPostCommitHoldMs: number;
  holdRemainingMs: number;
  lastError: string | null;
}

export interface DiagnosticSummaryDto {
  usbVidPid: string;
  hidReportId: string;
  hidReportLen: number;
  btChip: string;
  ampRightMasterAddr: string;
  ampLeftSlaveAddr: string;
  fotExpectedSize: number;
  romProductId: string;
  nvramPage0V2Offset: string;
}

export type StudioThemeId = 'starlight-monitor' | 'sakura-sky' | 'vdsf-overdrive';

export interface VisualPreferencesDto {
  theme: StudioThemeId;
  locale: StudioLocale;
  overdriveUnlocked: boolean;
  pureMonitorMode: boolean;
  minimizeToTray: boolean;
  launchAtLogin: boolean;
  autoReconnectOnWake: boolean;
}

/** 与 `apps/studio/src-tauri/src/state.rs::StudioSnapshotDto` 严格 1:1 对齐。 */
export interface StudioSnapshotDto {
  revision: number;
  connected: boolean;
  transportMode: string;
  deviceName: string;
  firmwareVersion: string;
  firmwareTrack: FirmwareTrack;
  capabilities: DeviceCapabilities;
  platform: PlatformCapabilities;
  inputSource: InputSource;
  masterVolume: number;
  masterVolumeMax: number;
  volumeDb: number;
  muted: boolean;
  lrReverse: boolean;
  lrBalanceDb: number;
  monoDownmix: boolean;
  btGameMode: boolean;
  eqPreset: EqPreset;
  peqBands: PeqBand[];
  preGainDb: number;
  led: LedConfig;
  sleep: SleepConfig;
  bootConfig: BootConfig;
  ldacEnabled: boolean;
  multipointEnabled: boolean;
  promptToneMuted: boolean;
  stream: AudioStreamInfoDto;
  vu: StereoVuTelemetry | null;
  ota: OtaStatusDto;
  diagnostics: DiagnosticSummaryDto;
  preferences: VisualPreferencesDto;
}

export type NavSection =
  'console' | 'eq_community' | 'light_sleep' | 'firmware' | 'debug' | 'automation';

export type AssistantMood =
  | 'calm'
  | 'monitoring'
  | 'tuning'
  | 'guarding_flash'
  | 'ota_escort'
  | 'night_owl'
  | 'secret_overdrive';

export type TemporalGreetingId =
  'april-fools' | '520-day' | '1024-day' | 'christmas' | 'late-night';

export type AvatarErrorCode =
  | 'invalid_file_type'
  | 'file_too_large'
  | 'invalid_data_url'
  | 'read_failed'
  | 'storage_quota_exceeded'
  | 'storage_write_failed';

export type CommunityPresetId =
  'hub-vdsf-nearfield' | 'hub-late-night-loudness' | 'hub-anime-vocal';

export type HotkeyActionKey =
  'toggleMute' | 'switchUsb' | 'switchBluetooth' | 'toggleLedBlackout' | 'openTray';

export type ActionNotice =
  | { kind: 'snapshot_refreshed' }
  | { kind: 'input_switched'; input: InputSource }
  | { kind: 'mute_changed'; muted: boolean }
  | { kind: 'lr_reverse_changed'; reversed: boolean }
  | { kind: 'mono_downmix_changed'; enabled: boolean }
  | { kind: 'bt_game_mode_changed'; enabled: boolean }
  | { kind: 'eq_preset_applied'; preset: EqPreset }
  | { kind: 'community_preset_applied'; presetId: CommunityPresetId }
  | { kind: 'community_remote_preset_applied'; title: string }
  | { kind: 'community_preset_failed' }
  | { kind: 'community_signed_in'; region: CommunityRegion }
  | { kind: 'community_signed_out' }
  | { kind: 'community_preset_published'; title: string }
  | { kind: 'autoeq_applied'; targetCurve: AutoEqTargetCurve }
  | { kind: 'apo_imported'; bandCount: number }
  | { kind: 'apo_exported' }
  | { kind: 'bt_pairing_entered' }
  | { kind: 'bt_pdl_cleared' }
  | { kind: 'bt_pair_cleared_and_powered_off' }
  | { kind: 'multipoint_labs_changed'; enabled: boolean }
  | { kind: 'i2c_register_read'; busAddress: '0x58' | '0x5C'; regHex: string }
  | { kind: 'i2c_register_written'; busAddress: '0x58' | '0x5C'; regHex: string }
  | { kind: 'debug_ram_snapshot_captured' }
  | { kind: 'boot_default_input_changed'; source: InputSource | null }
  | { kind: 'firmware_preview_switched'; track: FirmwareTrack }
  | { kind: 'theme_changed'; theme: StudioThemeId }
  | { kind: 'locale_changed'; locale: StudioLocale }
  | { kind: 'pure_monitor_changed'; enabled: boolean }
  | { kind: 'avatar_updated'; custom: boolean };

export interface StudioThemeMeta {
  id: StudioThemeId;
  secret?: boolean;
}

export interface InputSourceMeta {
  id: InputSource;
  shortLabel: string;
  ledColorHex: string;
  ledRgb: readonly [number, number, number];
  ledDotClass: string;
}

export interface EqPresetMeta {
  id: EqPreset;
  gains: readonly number[];
}

export interface CommunityPreset {
  id: CommunityPresetId;
  author: string;
  downloads: string;
  likes: number;
  verified: boolean;
  gains: readonly number[];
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
  actionKey: HotkeyActionKey;
  shortcut: string;
  enabled: boolean;
}

export interface AppSceneRule {
  id: string;
  appName: string;
  processHint: string;
  inputSource: InputSource;
  eqPreset: EqPreset;
  btGameMode: boolean;
  enabled: boolean;
}

const VALID_INPUT_SOURCES = new Set<string>(['Bluetooth', 'Usb', 'Aux', 'Optical', 'Coax']);
const VALID_EQ_PRESETS = new Set<string>([
  'Monitor',
  'Music',
  'Cinema',
  'Game',
  'HiddenFlat4',
  'HiddenFlat5',
  'CustomPeq',
]);
const VALID_FILTER_TYPES = new Set<string>([
  'Off',
  'LowShelf',
  'Peaking',
  'HighShelf',
  'LowPass',
  'HighPass',
]);
const VALID_FIRMWARE_TRACKS = new Set<string>(['Stock125', 'V2Lite', 'V2Full', 'V2Debug']);
const VALID_THEMES = new Set<string>(['starlight-monitor', 'sakura-sky', 'vdsf-overdrive']);
const VALID_ERROR_CODES = new Set<string>([
  'INVALID_ARGS',
  'DEVICE_NOT_FOUND',
  'IDENTITY_REJECTED',
  'FLASH_PROTECTION_BLOCKED',
  'UNSUPPORTED_CAPABILITY',
  'PROTOCOL_ERROR',
  'FOT_VALIDATION_FAILED',
  'OTA_PREFLIGHT_FAILED',
  'TRANSPORT_IO',
  'DAEMON_UNAVAILABLE',
  'INTERNAL_ERROR',
]);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

export function isCommandError(value: unknown): value is CommandError {
  if (!isRecord(value)) return false;
  return (
    typeof value.code === 'string' &&
    VALID_ERROR_CODES.has(value.code) &&
    typeof value.message === 'string' &&
    value.message.length > 0 &&
    typeof value.recoverable === 'boolean' &&
    (value.details === undefined || isRecord(value.details))
  );
}

export function isDeviceCapabilities(value: unknown): value is DeviceCapabilities {
  if (!isRecord(value)) return false;
  if (typeof value.track !== 'string' || !VALID_FIRMWARE_TRACKS.has(value.track)) return false;
  const boolKeys = [
    'supports_uac_master_vol',
    'supports_volatile_pre_gain',
    'supports_explicit_flash_save',
    'supports_hid_input_switch',
    'supports_hid_lr_reverse',
    'supports_hid_auto_sleep',
    'supports_hid_master_vol',
    'supports_hid_led_rgb',
    'supports_hid_snapshot',
    'supports_hid_boot_config',
    'supports_ble_gaia_f5',
    'supports_ble_gaia_f14',
    'supports_ble_gaia_f16',
    'supports_ble_gaia_f23',
    'supports_ble_gaia_f24',
    'supports_ble_gaia_f30',
    'supports_ble_gaia_f31',
    'supports_v2_ota_reboot_guard',
    'has_stock_pre_gain_flash_wear_bug',
    'has_stock_off_timer_readback_bug',
  ];
  return boolKeys.every((k) => typeof value[k] === 'boolean');
}

export function isVisualPreferencesDto(value: unknown): value is VisualPreferencesDto {
  if (!isRecord(value)) return false;
  return (
    typeof value.theme === 'string' &&
    VALID_THEMES.has(value.theme) &&
    isStudioLocale(value.locale) &&
    typeof value.overdriveUnlocked === 'boolean' &&
    typeof value.pureMonitorMode === 'boolean' &&
    typeof value.minimizeToTray === 'boolean' &&
    typeof value.launchAtLogin === 'boolean' &&
    typeof value.autoReconnectOnWake === 'boolean'
  );
}

export function isPeqBand(value: unknown): value is PeqBand {
  if (!isRecord(value)) return false;
  return (
    typeof value.index === 'number' &&
    typeof value.freq_hz === 'number' &&
    typeof value.q === 'number' &&
    typeof value.gain_db === 'number' &&
    typeof value.filter_type === 'string' &&
    VALID_FILTER_TYPES.has(value.filter_type)
  );
}

export function isStudioSnapshotDto(value: unknown): value is StudioSnapshotDto {
  if (!isRecord(value)) return false;
  if (
    typeof value.revision !== 'number' ||
    typeof value.connected !== 'boolean' ||
    typeof value.transportMode !== 'string' ||
    typeof value.deviceName !== 'string' ||
    typeof value.firmwareVersion !== 'string' ||
    typeof value.firmwareTrack !== 'string' ||
    !VALID_FIRMWARE_TRACKS.has(value.firmwareTrack) ||
    !isDeviceCapabilities(value.capabilities) ||
    !isRecord(value.platform) ||
    typeof value.platform.os !== 'string' ||
    typeof value.platform.isMobile !== 'boolean' ||
    typeof value.platform.supportsTray !== 'boolean' ||
    typeof value.platform.supportsUsbHid !== 'boolean' ||
    typeof value.platform.supportsBle !== 'boolean' ||
    typeof value.platform.supportsGlobalShortcuts !== 'boolean' ||
    typeof value.inputSource !== 'string' ||
    !VALID_INPUT_SOURCES.has(value.inputSource) ||
    typeof value.masterVolume !== 'number' ||
    typeof value.masterVolumeMax !== 'number' ||
    typeof value.volumeDb !== 'number' ||
    typeof value.muted !== 'boolean' ||
    typeof value.lrReverse !== 'boolean' ||
    typeof value.lrBalanceDb !== 'number' ||
    typeof value.monoDownmix !== 'boolean' ||
    typeof value.btGameMode !== 'boolean' ||
    typeof value.eqPreset !== 'string' ||
    !VALID_EQ_PRESETS.has(value.eqPreset) ||
    !Array.isArray(value.peqBands) ||
    !value.peqBands.every(isPeqBand) ||
    typeof value.preGainDb !== 'number' ||
    !isRecord(value.led) ||
    typeof value.led.custom_rgb_enabled !== 'boolean' ||
    typeof value.led.brightness !== 'number' ||
    !isRecord(value.sleep) ||
    typeof value.sleep.auto_sleep_enabled !== 'boolean' ||
    typeof value.sleep.timeout_sec !== 'number' ||
    !isRecord(value.bootConfig) ||
    typeof value.bootConfig.v2_flags !== 'number' ||
    typeof value.ldacEnabled !== 'boolean' ||
    typeof value.multipointEnabled !== 'boolean' ||
    typeof value.promptToneMuted !== 'boolean' ||
    !isRecord(value.stream) ||
    typeof value.stream.sampleRateHz !== 'number' ||
    !isRecord(value.ota) ||
    typeof value.ota.totalBlocks !== 'number' ||
    !isRecord(value.diagnostics) ||
    typeof value.diagnostics.ampRightMasterAddr !== 'string' ||
    !isVisualPreferencesDto(value.preferences)
  ) {
    return false;
  }
  return true;
}

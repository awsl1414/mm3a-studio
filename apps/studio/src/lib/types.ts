import { isStudioLocale } from './i18n/types';
import type * as G from './types.generated';

// 全部跨端 Rust IPC DTO 均由 `scripts/generate_studio_types.mjs` 从 Rust 唯一真相源自动生成。
export * from './types.generated';

// ============================================================================
// 纯前端 UI / 工作台 / 通知胶囊辅助类型（无对应 Rust IPC 结构）
// ============================================================================

export type AiRemoteProviderKind = Exclude<G.AiProviderKind, 'offline_rule'>;

export interface CommunityListParams {
  query?: string | null;
  tagId?: string | null;
  page?: number | null;
  pageSize?: number | null;
  sort?: CommunitySortMode | null;
  featuredOnly?: boolean | null;
}

export type CommunityScope = 'all' | 'featured' | 'favorites' | 'mine';

export type CommunitySortMode = 'recommended' | 'likes' | 'favorites' | 'downloads' | 'comments';

export type WorkspacePeqBand = G.PeqBand & {
  id: string;
  enabled: boolean;
};

export interface StashedEqPreset {
  id: string;
  name: string;
  createdAt: string;
  preGainDb: number;
  bands: WorkspacePeqBand[];
}

export interface TargetCurveItem {
  id: string;
  name: string;
  group: 'standard' | 'official' | 'mine';
  points: G.FrPointDto[];
  file?: string;
  tags?: string[];
}

export type FestivalId =
  | 'new-year'
  | 'spring-festival'
  | 'lantern-festival'
  | 'valentines'
  | 'april-fools'
  | 'labor-day'
  | '520-day'
  | 'childrens-day'
  | 'dragon-boat'
  | 'qixi'
  | 'mid-autumn'
  | 'national-day'
  | '1024-day'
  | 'halloween'
  | 'christmas';

export type SecretKeywordId = 'snow' | 'xmas' | 'gift' | 'sakura';

export interface OtaExitBlockedEventDto {
  reason: string;
  phase: string;
  blocksSent: number;
  totalBlocks: number;
  holdRemainingMs: number;
  minPostCommitHoldMs: number;
}

export type ToastTone = 'info' | 'success' | 'warning' | 'error' | 'quote';

export type ToastContent =
  | { kind: 'notice'; notice: ActionNotice }
  | { kind: 'error'; error: G.CommandError }
  | { kind: 'secret_quote'; index: number }
  | { kind: 'ota_exit_blocked'; holdRemainingMs: number }
  | { kind: 'raw'; text: string };

export interface ToastItem {
  id: string;
  tone: ToastTone;
  content: ToastContent;
  durationMs: number;
  dedupeKey?: string;
  createdAt: number;
}

export type NavSection =
  'console' | 'eq_community' | 'light_sleep' | 'firmware' | 'automation' | 'settings' | 'debug';

export type AssistantMood =
  | 'calm'
  | 'monitoring'
  | 'tuning'
  | 'guarding_flash'
  | 'ota_escort'
  | 'night_owl'
  | 'secret_overdrive';

export type MascotPersonaId = 'mia' | 'haru' | 'luna';

export type MascotSize = 'compact' | 'balanced' | 'showcase';

export type MascotExpression = AssistantMood | 'listening' | 'muted' | 'happy_tap';

export interface MascotFloatingPosition {
  x: number;
  y: number;
}

export interface MascotConfig {
  name: string;
  persona: MascotPersonaId;
  size: MascotSize;
  audioReactive: boolean;
  interactiveBubble: boolean;
  floatingCompanion: boolean;
  floatingOpacity: number;
  customGreeting: string;
  floatingPosition: MascotFloatingPosition | null;
  desktopRoaming?: boolean;
  desktopDockPopover?: boolean;
}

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

export type ActionNotice =
  | { kind: 'snapshot_refreshed' }
  | { kind: 'connection_restored' }
  | { kind: 'connection_not_found' }
  | { kind: 'input_switched'; input: G.InputSource }
  | { kind: 'usb_keep_ble_auto_enabled' }
  | { kind: 'volume_stepped'; delta: number; volume: number; maxVolume?: number }
  | { kind: 'mute_changed'; muted: boolean }
  | { kind: 'lr_reverse_changed'; reversed: boolean }
  | { kind: 'mono_downmix_changed'; enabled: boolean }
  | { kind: 'bt_game_mode_changed'; enabled: boolean }
  | { kind: 'off_timer_changed'; enabled: boolean; minutes: number }
  | { kind: 'eq_preset_applied'; preset: G.EqPreset }
  | { kind: 'quick_peq_pinned'; title: string }
  | { kind: 'quick_peq_unpinned'; title: string }
  | { kind: 'community_preset_applied'; presetId: CommunityPresetId }
  | { kind: 'community_remote_preset_applied'; title: string }
  | { kind: 'community_preset_failed' }
  | { kind: 'community_signed_in'; region: G.CommunityRegion }
  | { kind: 'community_signed_out' }
  | { kind: 'community_registered'; username: string }
  | { kind: 'community_web_opened' }
  | { kind: 'community_preset_published'; title: string }
  | { kind: 'autoeq_applied'; targetCurve: G.AutoEqTargetCurve }
  | { kind: 'room_sweep_completed'; pointCount: number }
  | { kind: 'apo_imported'; bandCount: number }
  | { kind: 'apo_exported' }
  | { kind: 'bt_pairing_entered' }
  | { kind: 'bt_pdl_cleared' }
  | { kind: 'bt_pair_cleared_and_powered_off' }
  | { kind: 'multipoint_labs_changed'; enabled: boolean }
  | { kind: 'i2c_register_read'; busAddress: '0x58' | '0x5C'; regHex: string }
  | { kind: 'i2c_register_written'; busAddress: '0x58' | '0x5C'; regHex: string }
  | { kind: 'debug_ram_snapshot_captured' }
  | { kind: 'debug_agent_armed_changed'; armed: boolean }
  | { kind: 'boot_default_input_changed'; source: G.InputSource | null }
  | { kind: 'usb_keepalive_changed'; enabled: boolean }
  | { kind: 'automation_saved' }
  | { kind: 'hotkey_triggered'; action: G.HotkeyActionKey; maxVolume?: number }
  | { kind: 'scene_rule_triggered'; appName: string }
  | { kind: 'firmware_preview_switched'; track: G.FirmwareTrack }
  | { kind: 'theme_changed'; theme: G.StudioThemeId }
  | { kind: 'glass_mode_changed'; mode: G.GlassSurfaceMode }
  | { kind: 'glass_intensity_changed'; intensity: G.GlassIntensity }
  | { kind: 'locale_changed'; locale: G.StudioLocale }
  | { kind: 'pure_monitor_changed'; enabled: boolean }
  | { kind: 'avatar_updated'; custom: boolean }
  | { kind: 'custom_theme_saved'; name: string }
  | { kind: 'custom_theme_deleted'; name: string }
  | { kind: 'custom_theme_imported'; name: string }
  | { kind: 'custom_theme_exported'; name: string }
  | { kind: 'linux_usb_authorized' }
  | { kind: 'linux_usb_auth_cancelled' }
  | { kind: 'manual_command_copied' }
  | { kind: 'ota_navigation_locked' };

export interface StudioThemeMeta {
  id: G.StudioThemeId;
  secret?: boolean;
}

export interface InputSourceMeta {
  id: G.InputSource;
  shortLabel: string;
  ledColorHex: string;
  ledRgb: readonly [number, number, number];
  ledDotClass: string;
}

export interface EqPresetMeta {
  id: G.EqPreset;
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
  level: 'INFO' | 'I2C' | 'USB' | 'BLE' | 'WARN';
  source: string;
  message: string;
}

// ============================================================================
// Runtime Type Guards（跨 IPC 与持久化边界确定性校验）
// ============================================================================

const words = (list: string): readonly string[] => list.split(' ');
const wordSet = (list: string): ReadonlySet<string> => new Set(words(list));

const VALID_INPUT_SOURCES = wordSet('Bluetooth Usb Aux Optical Coax');
const VALID_EQ_PRESETS = wordSet('Monitor Music Cinema Game HiddenFlat4 HiddenFlat5 CustomPeq');
const VALID_FILTER_TYPES = wordSet('Off LowShelf Peaking HighShelf LowPass HighPass');
const VALID_FIRMWARE_TRACKS = wordSet('Stock125 V2Lite V2Full V2Debug');
const VALID_FIRMWARE_UPDATE_STATES = wordSet(
  'up_to_date update_available unverified_in_background stock_optional_upgrade unknown_disconnected',
);
const VALID_THEMES = wordSet('starlight-monitor sakura-sky vdsf-overdrive');
const VALID_AMBIENT_EFFECTS = wordSet(
  'off snowfall sakura-petals starlight-aurora soundwave-fireflies festive-seasonal',
);
const VALID_AMBIENT_INTENSITIES = wordSet('subtle balanced vivid');
const VALID_LINUX_USB_STATES = wordSet('not_applicable authorized permission_denied rule_missing');
const VALID_APPEARANCE_MODES = wordSet('light dark system');
const VALID_COMMUNITY_REGIONS = wordSet('cn en jp kr');
const VALID_ERROR_CODES = wordSet(
  'INVALID_ARGS DEVICE_NOT_FOUND IDENTITY_REJECTED FLASH_PROTECTION_BLOCKED UNSUPPORTED_CAPABILITY PROTOCOL_ERROR FOT_VALIDATION_FAILED OTA_PREFLIGHT_FAILED OTA_IN_PROGRESS_BLOCKED TRANSPORT_IO DAEMON_UNAVAILABLE INTERNAL_ERROR',
);
const VALID_AI_PROVIDER_KINDS = wordSet(
  'openai_responses openai_chat_completions anthropic_messages google_gemini offline_rule',
);
const VALID_AI_SECRET_STORAGE_BACKENDS = wordSet('os_keyring isolated_file');

export const HEX_COLOR_PATTERN = /^#[0-9a-fA-F]{6}$/;
const CUSTOM_THEME_ID_PATTERN = /^[a-z0-9][a-z0-9_-]{0,63}$/;

const CUSTOM_THEME_TOKEN_KEYS = words(
  'bg surface panel elevated border ink muted accentCyan accentRose accentAmber',
);
const DEVICE_CAPABILITY_BOOL_KEYS = words(
  'supports_uac_master_vol supports_volatile_pre_gain supports_explicit_flash_save supports_hid_input_switch supports_hid_lr_reverse supports_hid_auto_sleep supports_hid_master_vol supports_hid_led_rgb supports_hid_snapshot supports_hid_boot_config supports_ble_gaia_f5 supports_ble_gaia_f14 supports_ble_gaia_f16 supports_ble_gaia_f23 supports_ble_gaia_f24 supports_ble_gaia_f30 supports_ble_gaia_f31 supports_v2_ota_reboot_guard has_stock_pre_gain_flash_wear_bug has_stock_off_timer_readback_bug',
);
const NOTIFICATION_CATEGORY_KEYS = words(
  'deviceEvents otaEvents automationAndPower careGreetings trayHints',
);
const VISUAL_PREF_BOOL_KEYS = words(
  'overdriveUnlocked pureMonitorMode minimizeToTray launchAtLogin autoReconnectOnWake popoverPinned popoverAutoHideOnBlur festiveEasterEggsEnabled',
);
const PLATFORM_CAP_BOOL_KEYS = words(
  'supportsUsbHid supportsBle supportsTray supportsDesktopMascot supportsGlobalShortcuts supportsDaemonCli supportsNativeGlass supportsAmbientParticles supportsDebugWorkbench supportsOfflineFirmwareBuild',
);
const SNAPSHOT_BOOL_KEYS = words(
  'connected canControlOffTimer muted lrReverse monoDownmix btGameMode ldacEnabled multipointEnabled promptToneMuted',
);
const SNAPSHOT_NUM_KEYS = words(
  'revision masterVolume masterVolumeMax volumeDb lrBalanceDb preGainDb',
);
const STORAGE_STATS_NUM_KEYS = words(
  'peqProfiles customTargetCurves roomMeasurements communityFavoritesCache aiConversations aiMessages appKvState assetBlobs dbBytes blobsBytes cacheBytes',
);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function hasFieldTypes(
  obj: Record<string, unknown>,
  keys: readonly string[],
  kind: 'boolean' | 'number' | 'string',
): boolean {
  return keys.every((k) => typeof obj[k] === kind);
}

function isNullable(value: unknown, kind: 'string' | 'number'): boolean {
  return value === null || typeof value === kind;
}

function isOptionalNullable(value: unknown, kind: 'string' | 'number'): boolean {
  return value === undefined || value === null || typeof value === kind;
}

export function isValidHexColor(value: unknown): value is string {
  return typeof value === 'string' && HEX_COLOR_PATTERN.test(value);
}

export function isCustomThemeTokens(value: unknown): value is G.CustomThemeTokens {
  return isRecord(value) && CUSTOM_THEME_TOKEN_KEYS.every((k) => isValidHexColor(value[k]));
}

export function isAppearanceMode(value: unknown): value is G.AppearanceMode {
  return typeof value === 'string' && VALID_APPEARANCE_MODES.has(value);
}

export function isCustomThemeVariants(value: unknown): value is G.CustomThemeVariants {
  return isRecord(value) && isCustomThemeTokens(value.light) && isCustomThemeTokens(value.dark);
}

export function isCustomThemeDefinition(value: unknown): value is G.CustomThemeDefinition {
  if (!isRecord(value)) return false;
  if (
    typeof value.id !== 'string' ||
    !CUSTOM_THEME_ID_PATTERN.test(value.id) ||
    VALID_THEMES.has(value.id) ||
    typeof value.name !== 'string'
  ) {
    return false;
  }
  const trimmedName = value.name.trim();
  return (
    trimmedName.length >= 1 && trimmedName.length <= 32 && isCustomThemeVariants(value.variants)
  );
}

export function isLinuxUsbPermissionStatusDto(
  value: unknown,
): value is G.LinuxUsbPermissionStatusDto {
  return (
    isRecord(value) &&
    hasFieldTypes(
      value,
      ['supported', 'ruleInstalled', 'deviceDetected', 'pkexecAvailable'],
      'boolean',
    ) &&
    typeof value.state === 'string' &&
    VALID_LINUX_USB_STATES.has(value.state) &&
    isNullable(value.rulePath, 'string') &&
    Array.isArray(value.hidrawNodes) &&
    value.hidrawNodes.every((n) => typeof n === 'string') &&
    typeof value.manualCommand === 'string'
  );
}

export function isCommunityRegisterResultDto(
  value: unknown,
): value is G.CommunityRegisterResultDto {
  return (
    isRecord(value) &&
    typeof value.region === 'string' &&
    VALID_COMMUNITY_REGIONS.has(value.region) &&
    typeof value.username === 'string' &&
    value.username.length > 0 &&
    typeof value.emailHint === 'string' &&
    value.emailHint.length > 0
  );
}

export function isCommandError(value: unknown): value is G.CommandError {
  return (
    isRecord(value) &&
    typeof value.code === 'string' &&
    VALID_ERROR_CODES.has(value.code) &&
    typeof value.message === 'string' &&
    value.message.length > 0 &&
    typeof value.recoverable === 'boolean' &&
    (value.details === undefined || value.details === null || isRecord(value.details))
  );
}

export function isDeviceCapabilities(value: unknown): value is G.DeviceCapabilities {
  return (
    isRecord(value) &&
    typeof value.track === 'string' &&
    VALID_FIRMWARE_TRACKS.has(value.track) &&
    typeof value.max_peq_bands === 'number' &&
    Number.isInteger(value.max_peq_bands) &&
    value.max_peq_bands >= 8 &&
    value.max_peq_bands <= 18 &&
    typeof value.master_vol_max === 'number' &&
    Number.isInteger(value.master_vol_max) &&
    value.master_vol_max >= 1 &&
    value.master_vol_max <= 100 &&
    isOptionalNullable(value.firmware_build_rev, 'number') &&
    hasFieldTypes(value, DEVICE_CAPABILITY_BOOL_KEYS, 'boolean')
  );
}

export function isFirmwareUpdateStatusDto(value: unknown): value is G.FirmwareUpdateStatusDto {
  return (
    isRecord(value) &&
    typeof value.state === 'string' &&
    VALID_FIRMWARE_UPDATE_STATES.has(value.state) &&
    typeof value.updateAvailable === 'boolean' &&
    isNullable(value.installedBuildRev, 'number') &&
    typeof value.bundledBuildRev === 'number' &&
    Number.isInteger(value.bundledBuildRev) &&
    typeof value.bundledReleaseTag === 'string' &&
    typeof value.bundledReleasedAt === 'string'
  );
}

export function isNotificationPreferencesDto(
  value: unknown,
): value is G.NotificationPreferencesDto {
  return (
    isRecord(value) &&
    hasFieldTypes(value, ['enabled', 'trayMinimizeHintShown'], 'boolean') &&
    isRecord(value.categories) &&
    hasFieldTypes(value.categories, NOTIFICATION_CATEGORY_KEYS, 'boolean') &&
    isOptionalNullable(value.lastGreetingNoticeKey, 'string')
  );
}

export function isAmbientVisualEffect(value: unknown): value is G.AmbientVisualEffect {
  return typeof value === 'string' && VALID_AMBIENT_EFFECTS.has(value);
}

export function isAmbientEffectIntensity(value: unknown): value is G.AmbientEffectIntensity {
  return typeof value === 'string' && VALID_AMBIENT_INTENSITIES.has(value);
}

export function isAppUpdatePreferencesDto(value: unknown): value is G.AppUpdatePreferencesDto {
  return (
    isRecord(value) &&
    hasFieldTypes(value, ['autoCheckOnStartup', 'includePrereleases'], 'boolean') &&
    isOptionalNullable(value.skippedVersion, 'string')
  );
}

export function isVisualPreferencesDto(value: unknown): value is G.VisualPreferencesDto {
  return (
    isRecord(value) &&
    typeof value.theme === 'string' &&
    VALID_THEMES.has(value.theme) &&
    isAppearanceMode(value.appearanceMode) &&
    isStudioLocale(value.locale) &&
    isOptionalNullable(value.activeThemeId, 'string') &&
    Array.isArray(value.customThemes) &&
    value.customThemes.every(isCustomThemeDefinition) &&
    hasFieldTypes(value, VISUAL_PREF_BOOL_KEYS, 'boolean') &&
    isNotificationPreferencesDto(value.notifications) &&
    isAmbientVisualEffect(value.ambientEffect) &&
    isAmbientEffectIntensity(value.ambientEffectIntensity) &&
    (value.glassMode === 'off' || value.glassMode === 'frosted' || value.glassMode === 'liquid') &&
    (value.glassIntensity === 'subtle' ||
      value.glassIntensity === 'balanced' ||
      value.glassIntensity === 'vivid') &&
    (value.appUpdate === undefined || isAppUpdatePreferencesDto(value.appUpdate))
  );
}

export function isPeqBand(value: unknown): value is G.PeqBand {
  return (
    isRecord(value) &&
    hasFieldTypes(value, ['index', 'freq_hz', 'q', 'gain_db'], 'number') &&
    typeof value.filter_type === 'string' &&
    VALID_FILTER_TYPES.has(value.filter_type)
  );
}

export function isDebugRamSnapshotDto(value: unknown): value is G.DebugRamSnapshotDto {
  if (
    !isRecord(value) ||
    !hasFieldTypes(
      value,
      ['capturedAt', 'nvramPage0Hex', 'v2CfgCrc8Hex', 'v2FlagsHex'],
      'string',
    ) ||
    typeof value.firmwareTrack !== 'string' ||
    !VALID_FIRMWARE_TRACKS.has(value.firmwareTrack) ||
    typeof value.activeSourceCode !== 'number' ||
    !['btStateCode', 'btCodecCode', 'btLatencyMs', 'btLinkCount', 'sampleRateHz'].every((k) =>
      isNullable(value[k], 'number'),
    ) ||
    !Array.isArray(value.registers) ||
    (value.debugAgentArmed !== undefined && typeof value.debugAgentArmed !== 'boolean') ||
    !isOptionalNullable(value.ringLogHead, 'number') ||
    !isOptionalNullable(value.ringLogHex, 'string')
  ) {
    return false;
  }
  if (
    value.ringLogEvents !== undefined &&
    value.ringLogEvents !== null &&
    (!Array.isArray(value.ringLogEvents) ||
      !value.ringLogEvents.every(
        (evt) =>
          isRecord(evt) &&
          hasFieldTypes(evt, ['slot', 'rawByte'], 'number') &&
          hasFieldTypes(evt, ['rawHex', 'category', 'name'], 'string'),
      ))
  ) {
    return false;
  }
  if (
    value.regionsRawHex !== undefined &&
    value.regionsRawHex !== null &&
    (!isRecord(value.regionsRawHex) ||
      !Object.values(value.regionsRawHex).every((v) => typeof v === 'string'))
  ) {
    return false;
  }
  return true;
}

export function isPlatformCapabilities(value: unknown): value is G.PlatformCapabilities {
  return (
    isRecord(value) &&
    typeof value.os === 'string' &&
    (value.formFactor === 'desktop' || value.formFactor === 'mobile') &&
    typeof value.isMobile === 'boolean' &&
    value.isMobile === (value.formFactor === 'mobile') &&
    hasFieldTypes(value, PLATFORM_CAP_BOOL_KEYS, 'boolean')
  );
}

export function isStudioSnapshotDto(value: unknown): value is G.StudioSnapshotDto {
  return (
    isRecord(value) &&
    hasFieldTypes(value, ['transportMode', 'deviceName', 'firmwareVersion'], 'string') &&
    hasFieldTypes(value, SNAPSHOT_BOOL_KEYS, 'boolean') &&
    hasFieldTypes(value, SNAPSHOT_NUM_KEYS, 'number') &&
    typeof value.firmwareTrack === 'string' &&
    VALID_FIRMWARE_TRACKS.has(value.firmwareTrack) &&
    isFirmwareUpdateStatusDto(value.firmwareUpdate) &&
    isDeviceCapabilities(value.capabilities) &&
    isPlatformCapabilities(value.platform) &&
    typeof value.inputSource === 'string' &&
    VALID_INPUT_SOURCES.has(value.inputSource) &&
    typeof value.eqPreset === 'string' &&
    VALID_EQ_PRESETS.has(value.eqPreset) &&
    Array.isArray(value.peqBands) &&
    value.peqBands.every(isPeqBand) &&
    isRecord(value.led) &&
    (value.led.mode === 'stock' ||
      value.led.mode === 'custom_rgb' ||
      value.led.mode === 'vu_rhythm') &&
    typeof value.led.custom_rgb_enabled === 'boolean' &&
    typeof value.led.brightness === 'number' &&
    isRecord(value.sleep) &&
    typeof value.sleep.auto_sleep_enabled === 'boolean' &&
    typeof value.sleep.timeout_sec === 'number' &&
    isRecord(value.bootConfig) &&
    typeof value.bootConfig.v2_flags === 'number' &&
    isRecord(value.stream) &&
    typeof value.stream.sampleRateHz === 'number' &&
    isRecord(value.ota) &&
    typeof value.ota.totalBlocks === 'number' &&
    isRecord(value.diagnostics) &&
    typeof value.diagnostics.ampRightMasterAddr === 'string' &&
    isVisualPreferencesDto(value.preferences)
  );
}

export function isStorageStatsDto(value: unknown): value is G.StorageStatsDto {
  return isRecord(value) && hasFieldTypes(value, STORAGE_STATS_NUM_KEYS, 'number');
}

export function isMaintenanceReportDto(value: unknown): value is G.MaintenanceReportDto {
  return (
    isRecord(value) &&
    hasFieldTypes(
      value,
      [
        'ranAtMs',
        'schemaVersion',
        'orphanedBlobsRemoved',
        'staleCacheFilesRemoved',
        'staleBackupsPruned',
        'bytesFreed',
      ],
      'number',
    ) &&
    hasFieldTypes(value, ['dbIntegrityOk', 'corruptDbRecovered', 'walCheckpointed'], 'boolean') &&
    isNullable(value.previousAppVersion, 'string') &&
    typeof value.currentAppVersion === 'string' &&
    Array.isArray(value.upgradeHooksRan) &&
    value.upgradeHooksRan.every((hook) => typeof hook === 'string') &&
    isStorageStatsDto(value.storageStats)
  );
}

export function isAiStatusDto(value: unknown): value is G.AiStatusDto {
  if (
    !isRecord(value) ||
    typeof value.schemaVersion !== 'number' ||
    !hasFieldTypes(
      value,
      ['enabled', 'enableMascotChat', 'enablePeqAssistant', 'enableDiagnostics'],
      'boolean',
    ) ||
    typeof value.activeProviderKind !== 'string' ||
    !VALID_AI_PROVIDER_KINDS.has(value.activeProviderKind) ||
    typeof value.activeModel !== 'string' ||
    !Array.isArray(value.profiles) ||
    !isRecord(value.featureBindings) ||
    typeof value.secretStorageBackend !== 'string' ||
    !VALID_AI_SECRET_STORAGE_BACKENDS.has(value.secretStorageBackend) ||
    !Array.isArray(value.providerPresets)
  ) {
    return false;
  }
  return value.profiles.every(
    (p) =>
      isRecord(p) &&
      hasFieldTypes(p, ['id', 'name', 'baseUrl', 'model'], 'string') &&
      typeof p.providerKind === 'string' &&
      VALID_AI_PROVIDER_KINDS.has(p.providerKind) &&
      Array.isArray(p.availableModels) &&
      typeof p.timeoutMs === 'number' &&
      typeof p.hasApiKey === 'boolean',
  );
}

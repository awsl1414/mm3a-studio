import { isStudioLocale, type StudioLocale } from './i18n/types';
import type {
  SwitchControlId,
  SwitchPersistenceMode,
  SwitchPersistencePolicy,
  SwitchPolicyEntry,
} from './switch-policy';

export type {
  StudioLocale,
  SwitchControlId,
  SwitchPersistenceMode,
  SwitchPersistencePolicy,
  SwitchPolicyEntry,
};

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
  | 'OTA_IN_PROGRESS_BLOCKED'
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
  max_peq_bands: number;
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

export type PlatformFormFactor = 'desktop' | 'mobile';

/** 全 5 端平台能力向量（与 `apps/studio/src-tauri/src/dto.rs::PlatformCapabilities` 13 字段 1:1 对齐）。 */
export interface PlatformCapabilities {
  os: string;
  formFactor: PlatformFormFactor;
  isMobile: boolean;
  supportsUsbHid: boolean;
  supportsBle: boolean;
  supportsTray: boolean;
  supportsDesktopMascot: boolean;
  supportsGlobalShortcuts: boolean;
  supportsDaemonCli: boolean;
  supportsNativeGlass: boolean;
  supportsAmbientParticles: boolean;
  supportsDebugWorkbench: boolean;
  supportsOfflineFirmwareBuild: boolean;
}

/** 与 `crates/mm3a-protocol/src/types.rs::PeqBand` 字段 1:1 对齐。 */
export interface PeqBand {
  index: number;
  freq_hz: number;
  q: number;
  gain_db: number;
  filter_type: FilterType;
}

/** 与 `crates/mm3a-protocol/src/types.rs::LedMode` 对齐。 */
export type LedMode = 'stock' | 'custom_rgb' | 'vu_rhythm';

/** 与 `crates/mm3a-protocol/src/types.rs::LedConfig` 字段 1:1 对齐。 */
export interface LedConfig {
  mode: LedMode;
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

export interface FrPointDto {
  freqHz: number;
  splDb: number;
}

export interface CommunityTagDto {
  uuid: string;
  title: string;
  tagType?: string | null;
}

export interface ReferenceCurveCatalogItemDto {
  uuid: string;
  name: string;
  file: string;
  tags: string[];
  sourceType: string;
}

export interface OfficialFrCatalogDto {
  mm3aOriginalPoints: FrPointDto[];
  referenceCurves: ReferenceCurveCatalogItemDto[];
}

export interface CommunityListParams {
  query?: string | null;
  tagId?: string | null;
  page?: number | null;
  pageSize?: number | null;
  sort?: CommunitySortMode | null;
  featuredOnly?: boolean | null;
}

export interface CommunityPresetPageDto {
  items: CommunityPresetRemoteDto[];
  total: number;
  page: number;
  pageSize: number;
  hasMore: boolean;
}

export type CommunityScope = 'all' | 'featured' | 'favorites' | 'mine';

export type CommunitySortMode = 'recommended' | 'likes' | 'favorites' | 'downloads' | 'comments';

export type WorkspacePeqBand = PeqBand & {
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
  points: FrPointDto[];
  file?: string;
  tags?: string[];
}

export interface AutoEqSolveRequest {
  measurementText: string;
  targetCurve: AutoEqTargetCurve;
  maxBoostDb: number;
  sampleRateHz?: number;
  customTargetPoints?: FrPointDto[] | null;
  minFreqHz?: number;
  maxFreqHz?: number;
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
  username?: string | null;
  userUuid?: string | null;
  email?: string | null;
  bio?: string | null;
  avatarUrl?: string | null;
  avatarDataUrl?: string | null;
  publishedCount?: number | null;
  favoritesCount?: number | null;
}

export interface CommunityLoginRequest {
  region: CommunityRegion;
  authMode: CommunityAuthMode;
  account: string;
  /** 登录密码或一次性验证码；严禁写入日志或持久化 Store。 */
  secret: string;
}

export interface CommunityRegisterRequest {
  region: CommunityRegion;
  username: string;
  email: string;
  /** 登录密码（6–12 字符）；严禁写入日志或持久化 Store。 */
  password: string;
  /** 邮箱验证码；严禁写入日志或持久化 Store。 */
  code: string;
}

export interface CommunityRegisterResultDto {
  region: CommunityRegion;
  username: string;
  emailHint: string;
}

export interface CommunityPresetRemoteDto {
  id: string;
  title: string;
  summary: string;
  tag: string;
  tags: string[];
  author: string;
  region: CommunityRegion;
  downloads: number;
  likes: number;
  liked: boolean;
  favoritesCount: number;
  favorited: boolean;
  commentsCount: number;
  isFeatured: boolean;
  verified: boolean;
  bands: PeqBand[];
  preGainDb: number;
  authorAvatarUrl?: string | null;
  authorAvatarDataUrl?: string | null;
  createdAt?: string | null;
}

export interface CommunityFavoriteResultDto {
  favorited: boolean;
  favoritesCount: number;
}

export interface CommunityCommentDto {
  id: string;
  peqConfigId: string;
  author: string;
  avatarUrl: string | null;
  content: string;
  createdAtMs: number;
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

export interface DebugRingEventDto {
  slot: number;
  rawByte: number;
  rawHex: string;
  category: string;
  name: string;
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
  debugAgentArmed?: boolean;
  ringLogHead?: number | null;
  ringLogHex?: string | null;
  ringLogEvents?: DebugRingEventDto[] | null;
  regionsRawHex?: Record<string, string> | null;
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

export type AmbientVisualEffect =
  | 'off'
  | 'snowfall'
  | 'sakura-petals'
  | 'starlight-aurora'
  | 'soundwave-fireflies'
  | 'festive-seasonal';

export type AmbientEffectIntensity = 'subtle' | 'balanced' | 'vivid';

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

export type ThemeBaseScheme = 'dark' | 'light';

export type AppearanceMode = 'light' | 'dark' | 'system';

export interface CustomThemeTokens {
  bg: string;
  surface: string;
  panel: string;
  elevated: string;
  border: string;
  ink: string;
  muted: string;
  accentCyan: string;
  accentRose: string;
  accentAmber: string;
}

export interface CustomThemeVariants {
  light: CustomThemeTokens;
  dark: CustomThemeTokens;
}

export interface CustomThemeDefinition {
  id: string;
  name: string;
  variants: CustomThemeVariants;
}

export type LinuxUsbPermissionState =
  'not_applicable' | 'authorized' | 'permission_denied' | 'rule_missing';

export interface LinuxUsbPermissionStatusDto {
  supported: boolean;
  state: LinuxUsbPermissionState;
  ruleInstalled: boolean;
  rulePath: string | null;
  deviceDetected: boolean;
  hidrawNodes: string[];
  pkexecAvailable: boolean;
  manualCommand: string;
}

export interface LinuxUsbAuthResultDto {
  authorized: boolean;
  cancelled: boolean;
  status: LinuxUsbPermissionStatusDto;
  message: string | null;
}

export type GlassSurfaceMode = 'off' | 'frosted' | 'liquid';

export type GlassIntensity = 'subtle' | 'balanced' | 'vivid';

export interface LiquidGlassCapabilitiesDto {
  nativeSupported: boolean;
  active: boolean;
  backend: string;
  platform: string;
}

export interface LiquidGlassApplyRequest {
  enabled: boolean;
  mode: GlassSurfaceMode;
  intensity?: GlassIntensity;
  colorScheme?: ThemeBaseScheme;
  tintHex?: string | null;
  cornerRadius?: number | null;
  followSystem?: boolean;
}

export type NotificationCategory =
  'deviceEvents' | 'otaEvents' | 'automationAndPower' | 'careGreetings' | 'trayHints' | 'test';

export type NotificationPermission = 'granted' | 'denied' | 'prompt' | 'unsupported';

export type NotificationSkipReason =
  | 'disabledByUser'
  | 'categoryDisabled'
  | 'permissionDenied'
  | 'cooldownSuppressed'
  | 'alreadyShownToday'
  | 'unsupported'
  | 'pluginError';

export interface NotificationCategoryPreferencesDto {
  deviceEvents: boolean;
  otaEvents: boolean;
  automationAndPower: boolean;
  careGreetings: boolean;
  trayHints: boolean;
}

export interface NotificationPreferencesDto {
  enabled: boolean;
  categories: NotificationCategoryPreferencesDto;
  trayMinimizeHintShown: boolean;
  lastGreetingNoticeKey: string | null;
}

export interface SendSystemNotificationRequest {
  category: NotificationCategory;
  title: string;
  body: string;
  dedupeKey?: string | null;
  cooldownMs?: number | null;
}

export interface NotificationDispatchResultDto {
  sent: boolean;
  permission: NotificationPermission;
  skipReason: NotificationSkipReason | null;
  errorMessage: string | null;
}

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
  | { kind: 'error'; error: CommandError }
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

export interface AppUpdatePreferencesDto {
  autoCheckOnStartup: boolean;
  includePrereleases: boolean;
  skippedVersion: string | null;
}

export type AppUpdateProgressStage =
  'downloading' | 'verifying' | 'installing' | 'ready_to_restart';

export interface AppUpdateCheckResultDto {
  currentVersion: string;
  latestVersion: string | null;
  tagName: string | null;
  updateAvailable: boolean;
  isPrerelease: boolean;
  canAutoInstall: boolean;
  releaseNotes: string | null;
  publishedAt: string | null;
  releaseUrl: string;
  manifestUrl: string | null;
  androidApkUrl: string | null;
  checkedAtMs: number;
  platform: string;
}

export interface AppUpdateProgressEventDto {
  stage: AppUpdateProgressStage;
  version: string;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
}

export interface AppUpdateInstallResultDto {
  installedVersion: string;
  readyToRestart: boolean;
  restarted: boolean;
}

export interface VisualPreferencesDto {
  theme: StudioThemeId;
  appearanceMode: AppearanceMode;
  locale: StudioLocale;
  activeThemeId: string | null;
  customThemes: CustomThemeDefinition[];
  overdriveUnlocked: boolean;
  pureMonitorMode: boolean;
  minimizeToTray: boolean;
  launchAtLogin: boolean;
  autoReconnectOnWake: boolean;
  popoverPinned: boolean;
  popoverAutoHideOnBlur: boolean;
  notifications: NotificationPreferencesDto;
  ambientEffect: AmbientVisualEffect;
  ambientEffectIntensity: AmbientEffectIntensity;
  festiveEasterEggsEnabled: boolean;
  glassMode: GlassSurfaceMode;
  glassIntensity: GlassIntensity;
  appUpdate?: AppUpdatePreferencesDto;
}

/** 与 `apps/studio/src-tauri/src/state.rs::StudioSnapshotDto` 严格 1:1 对齐。 */
export interface StudioSnapshotDto {
  revision: number;
  connected: boolean;
  transportMode: string;
  canControlOffTimer: boolean;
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

export type MascotDockEdge = 'top_peek' | 'left_peek' | 'right_peek' | 'bottom_peek';

export interface MascotLogicalRectDto {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface MascotSpawnAnchorDto {
  slotX: number;
  slotY: number;
  slotWidth: number;
  slotHeight: number;
  reducedMotion?: boolean;
}

export interface MascotHitRectDto {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface WindowAnchorRectDto {
  visible: boolean;
  logicalX: number;
  logicalY: number;
  logicalWidth: number;
  logicalHeight: number;
  scaleFactor: number;
}

export interface PopoverDockPoseDto {
  edge: MascotDockEdge;
  logicalX: number;
  logicalY: number;
  facing: 'left' | 'right';
}

export type MascotAnchorReason =
  | 'popover_shown'
  | 'popover_moved'
  | 'popover_hidden'
  | 'main_shown'
  | 'main_hidden'
  | 'main_moved'
  | 'drag_settled'
  | 'sync';

export interface MascotAnchorEventDto {
  seq: number;
  reason: MascotAnchorReason;
  popover: WindowAnchorRectDto;
  main: WindowAnchorRectDto;
  workArea: MascotLogicalRectDto;
  recommendedDock: PopoverDockPoseDto | null;
}

export interface MascotCommandEventDto {
  action: 'hop_out' | 'return_home' | 'sync_pose';
  targetLogicalX?: number | null;
  targetLogicalY?: number | null;
  reducedMotion?: boolean;
}

export interface MascotDesktopStateDto {
  supported: boolean;
  active: boolean;
  ready: boolean;
  dockedToPopover: boolean;
  dockEdge: MascotDockEdge | null;
  dockPopoverEnabled: boolean;
  isWayland: boolean;
  logicalX: number | null;
  logicalY: number | null;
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

export type HotkeyActionKey =
  | 'volumeStepDown2'
  | 'volumeStepDown1'
  | 'volumeStepUp1'
  | 'volumeStepUp2'
  | 'toggleMute'
  | 'switchUsb'
  | 'switchBluetooth'
  | 'toggleLedBlackout'
  | 'openTray';

export type ShortcutBackendMode =
  'native_active' | 'wayland_portal_fallback' | 'unsupported_mobile';

export type ForegroundMonitorMode = 'active_polling' | 'wayland_limited' | 'unsupported_mobile';

export interface HotkeyCliMappingDto {
  actionKey: HotkeyActionKey;
  shortcut: string;
  cliCommand: string;
}

export interface AutomationRuntimeStatusDto {
  shortcutBackend: ShortcutBackendMode;
  foregroundMonitorMode: ForegroundMonitorMode;
  isWayland: boolean;
  waylandCompositor: string | null;
  schedulerRunning: boolean;
  registeredHotkeyCount: number;
  activeSceneRuleId: string | null;
  lastForegroundProcess: string | null;
  lastTriggeredRuleId: string | null;
  lastTriggeredAppName: string | null;
  lastTriggeredAt: string | null;
  lastHotkeyAction: HotkeyActionKey | null;
  degradationReason: string | null;
  recommendedCliCommands: HotkeyCliMappingDto[];
}

export interface AutomationStateDto {
  hotkeys: HotkeyBinding[];
  sceneRules: AppSceneRule[];
  status: AutomationRuntimeStatusDto;
}

export type PowerEventKind = 'will_sleep' | 'did_wake';

export type PowerEventSource =
  | 'linux_logind_dbus'
  | 'macos_power_log'
  | 'windows_power_events'
  | 'wall_clock_jump_fallback'
  | 'injected_test';

export interface PowerLifecycleStatusDto {
  backend: string;
  monitoringActive: boolean;
  isSuspended: boolean;
  currentGeneration: number;
  wakeSettleMs: number;
  sleepCount: number;
  wakeCount: number;
  lastEvent: PowerEventKind | null;
  lastEventSource: PowerEventSource | null;
  lastEventAt: string | null;
}

export type SwitchActionPayload =
  | { switchId: 'lr_reverse'; reversed: boolean }
  | { switchId: 'auto_sleep'; sleep: SleepConfig }
  | { switchId: 'led_state'; led: LedConfig }
  | { switchId: 'lr_balance'; balanceDb: number }
  | { switchId: 'prompt_tone_muted'; muted: boolean }
  | { switchId: 'bt_game_mode'; enabled: boolean }
  | { switchId: 'mono_downmix'; enabled: boolean }
  | { switchId: 'off_timer'; enabled: boolean; minutes: number }
  | { switchId: 'boot_default_input'; bootDefaultSource: InputSource | null }
  | {
      switchId: 'multipoint_labs';
      enabled: boolean;
      acknowledgeLabsRisk: boolean;
      disableLdacAutomatically: boolean;
    };

export interface SwitchPersistenceRequest {
  action: SwitchActionPayload;
  persistence?: SwitchPersistenceMode;
}

export type ActionNotice =
  | { kind: 'snapshot_refreshed' }
  | { kind: 'input_switched'; input: InputSource }
  | { kind: 'usb_keep_ble_auto_enabled' }
  | { kind: 'volume_stepped'; delta: number; volume: number }
  | { kind: 'mute_changed'; muted: boolean }
  | { kind: 'lr_reverse_changed'; reversed: boolean }
  | { kind: 'mono_downmix_changed'; enabled: boolean }
  | { kind: 'bt_game_mode_changed'; enabled: boolean }
  | { kind: 'off_timer_changed'; enabled: boolean; minutes: number }
  | { kind: 'eq_preset_applied'; preset: EqPreset }
  | { kind: 'quick_peq_pinned'; title: string }
  | { kind: 'quick_peq_unpinned'; title: string }
  | { kind: 'community_preset_applied'; presetId: CommunityPresetId }
  | { kind: 'community_remote_preset_applied'; title: string }
  | { kind: 'community_preset_failed' }
  | { kind: 'community_signed_in'; region: CommunityRegion }
  | { kind: 'community_signed_out' }
  | { kind: 'community_registered'; username: string }
  | { kind: 'community_web_opened' }
  | { kind: 'community_preset_published'; title: string }
  | { kind: 'autoeq_applied'; targetCurve: AutoEqTargetCurve }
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
  | { kind: 'boot_default_input_changed'; source: InputSource | null }
  | { kind: 'usb_keepalive_changed'; enabled: boolean }
  | { kind: 'automation_saved' }
  | { kind: 'hotkey_triggered'; action: HotkeyActionKey }
  | { kind: 'scene_rule_triggered'; appName: string }
  | { kind: 'firmware_preview_switched'; track: FirmwareTrack }
  | { kind: 'theme_changed'; theme: StudioThemeId }
  | { kind: 'glass_mode_changed'; mode: GlassSurfaceMode }
  | { kind: 'glass_intensity_changed'; intensity: GlassIntensity }
  | { kind: 'locale_changed'; locale: StudioLocale }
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
  level: 'INFO' | 'I2C' | 'USB' | 'BLE' | 'WARN';
  source: string;
  message: string;
}

export interface I2cRegisterSnapshot {
  busAddress: '0x58' | '0x5C';
  channelLabel: string;
  pageHex?: string;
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
  audioOutputHint?: string | null;
  priority?: number;
  cooldownMs?: number;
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
const VALID_AMBIENT_EFFECTS = new Set<string>([
  'off',
  'snowfall',
  'sakura-petals',
  'starlight-aurora',
  'soundwave-fireflies',
  'festive-seasonal',
]);
const VALID_AMBIENT_INTENSITIES = new Set<string>(['subtle', 'balanced', 'vivid']);
const VALID_LINUX_USB_STATES = new Set<string>([
  'not_applicable',
  'authorized',
  'permission_denied',
  'rule_missing',
]);
export const HEX_COLOR_PATTERN = /^#[0-9a-fA-F]{6}$/;
const CUSTOM_THEME_ID_PATTERN = /^[a-z0-9][a-z0-9_-]{0,63}$/;

export function isValidHexColor(value: unknown): value is string {
  return typeof value === 'string' && HEX_COLOR_PATTERN.test(value);
}

export function isCustomThemeTokens(value: unknown): value is CustomThemeTokens {
  if (!isRecord(value)) return false;
  const keys: ReadonlyArray<keyof CustomThemeTokens> = [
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
  return keys.every((k) => isValidHexColor(value[k]));
}

const VALID_APPEARANCE_MODES = new Set<string>(['light', 'dark', 'system']);

export function isAppearanceMode(value: unknown): value is AppearanceMode {
  return typeof value === 'string' && VALID_APPEARANCE_MODES.has(value);
}

export function isCustomThemeVariants(value: unknown): value is CustomThemeVariants {
  if (!isRecord(value)) return false;
  return isCustomThemeTokens(value.light) && isCustomThemeTokens(value.dark);
}

export function isCustomThemeDefinition(value: unknown): value is CustomThemeDefinition {
  if (!isRecord(value)) return false;
  if (
    typeof value.id !== 'string' ||
    !CUSTOM_THEME_ID_PATTERN.test(value.id) ||
    VALID_THEMES.has(value.id)
  ) {
    return false;
  }
  if (typeof value.name !== 'string') return false;
  const trimmedName = value.name.trim();
  if (trimmedName.length < 1 || trimmedName.length > 32) return false;
  return isCustomThemeVariants(value.variants);
}

export function isLinuxUsbPermissionStatusDto(
  value: unknown,
): value is LinuxUsbPermissionStatusDto {
  if (!isRecord(value)) return false;
  return (
    typeof value.supported === 'boolean' &&
    typeof value.state === 'string' &&
    VALID_LINUX_USB_STATES.has(value.state) &&
    typeof value.ruleInstalled === 'boolean' &&
    (value.rulePath === null || typeof value.rulePath === 'string') &&
    typeof value.deviceDetected === 'boolean' &&
    Array.isArray(value.hidrawNodes) &&
    value.hidrawNodes.every((n) => typeof n === 'string') &&
    typeof value.pkexecAvailable === 'boolean' &&
    typeof value.manualCommand === 'string'
  );
}
const VALID_COMMUNITY_REGIONS = new Set<string>(['cn', 'en', 'jp', 'kr']);

export function isCommunityRegisterResultDto(value: unknown): value is CommunityRegisterResultDto {
  if (!isRecord(value)) return false;
  return (
    typeof value.region === 'string' &&
    VALID_COMMUNITY_REGIONS.has(value.region) &&
    typeof value.username === 'string' &&
    value.username.length > 0 &&
    typeof value.emailHint === 'string' &&
    value.emailHint.length > 0
  );
}

const VALID_ERROR_CODES = new Set<string>([
  'INVALID_ARGS',
  'DEVICE_NOT_FOUND',
  'IDENTITY_REJECTED',
  'FLASH_PROTECTION_BLOCKED',
  'UNSUPPORTED_CAPABILITY',
  'PROTOCOL_ERROR',
  'FOT_VALIDATION_FAILED',
  'OTA_PREFLIGHT_FAILED',
  'OTA_IN_PROGRESS_BLOCKED',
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
  if (
    typeof value.max_peq_bands !== 'number' ||
    !Number.isInteger(value.max_peq_bands) ||
    value.max_peq_bands < 8 ||
    value.max_peq_bands > 18
  ) {
    return false;
  }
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

export function isNotificationPreferencesDto(value: unknown): value is NotificationPreferencesDto {
  if (!isRecord(value)) return false;
  if (typeof value.enabled !== 'boolean') return false;
  if (!isRecord(value.categories)) return false;
  const cat = value.categories;
  return (
    typeof cat.deviceEvents === 'boolean' &&
    typeof cat.otaEvents === 'boolean' &&
    typeof cat.automationAndPower === 'boolean' &&
    typeof cat.careGreetings === 'boolean' &&
    typeof cat.trayHints === 'boolean' &&
    typeof value.trayMinimizeHintShown === 'boolean' &&
    (value.lastGreetingNoticeKey === null ||
      value.lastGreetingNoticeKey === undefined ||
      typeof value.lastGreetingNoticeKey === 'string')
  );
}

export function isAmbientVisualEffect(value: unknown): value is AmbientVisualEffect {
  return typeof value === 'string' && VALID_AMBIENT_EFFECTS.has(value);
}

export function isAmbientEffectIntensity(value: unknown): value is AmbientEffectIntensity {
  return typeof value === 'string' && VALID_AMBIENT_INTENSITIES.has(value);
}

export function isAppUpdatePreferencesDto(value: unknown): value is AppUpdatePreferencesDto {
  if (!isRecord(value)) return false;
  return (
    typeof value.autoCheckOnStartup === 'boolean' &&
    typeof value.includePrereleases === 'boolean' &&
    (value.skippedVersion === null ||
      value.skippedVersion === undefined ||
      typeof value.skippedVersion === 'string')
  );
}

export function isVisualPreferencesDto(value: unknown): value is VisualPreferencesDto {
  if (!isRecord(value)) return false;
  return (
    typeof value.theme === 'string' &&
    VALID_THEMES.has(value.theme) &&
    isAppearanceMode(value.appearanceMode) &&
    isStudioLocale(value.locale) &&
    (value.activeThemeId === null ||
      value.activeThemeId === undefined ||
      typeof value.activeThemeId === 'string') &&
    Array.isArray(value.customThemes) &&
    value.customThemes.every(isCustomThemeDefinition) &&
    typeof value.overdriveUnlocked === 'boolean' &&
    typeof value.pureMonitorMode === 'boolean' &&
    typeof value.minimizeToTray === 'boolean' &&
    typeof value.launchAtLogin === 'boolean' &&
    typeof value.autoReconnectOnWake === 'boolean' &&
    typeof value.popoverPinned === 'boolean' &&
    typeof value.popoverAutoHideOnBlur === 'boolean' &&
    isNotificationPreferencesDto(value.notifications) &&
    isAmbientVisualEffect(value.ambientEffect) &&
    isAmbientEffectIntensity(value.ambientEffectIntensity) &&
    typeof value.festiveEasterEggsEnabled === 'boolean' &&
    (value.glassMode === 'off' || value.glassMode === 'frosted' || value.glassMode === 'liquid') &&
    (value.glassIntensity === 'subtle' ||
      value.glassIntensity === 'balanced' ||
      value.glassIntensity === 'vivid') &&
    (value.appUpdate === undefined || isAppUpdatePreferencesDto(value.appUpdate))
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

export function isDebugRamSnapshotDto(value: unknown): value is DebugRamSnapshotDto {
  if (!isRecord(value)) return false;
  if (
    typeof value.capturedAt !== 'string' ||
    typeof value.firmwareTrack !== 'string' ||
    !VALID_FIRMWARE_TRACKS.has(value.firmwareTrack) ||
    typeof value.nvramPage0Hex !== 'string' ||
    typeof value.v2CfgCrc8Hex !== 'string' ||
    typeof value.v2FlagsHex !== 'string' ||
    typeof value.activeSourceCode !== 'number' ||
    (value.btStateCode !== null && typeof value.btStateCode !== 'number') ||
    (value.btCodecCode !== null && typeof value.btCodecCode !== 'number') ||
    (value.btLatencyMs !== null && typeof value.btLatencyMs !== 'number') ||
    (value.btLinkCount !== null && typeof value.btLinkCount !== 'number') ||
    (value.sampleRateHz !== null && typeof value.sampleRateHz !== 'number') ||
    !Array.isArray(value.registers)
  ) {
    return false;
  }
  if (value.debugAgentArmed !== undefined && typeof value.debugAgentArmed !== 'boolean') {
    return false;
  }
  if (
    value.ringLogHead !== undefined &&
    value.ringLogHead !== null &&
    typeof value.ringLogHead !== 'number'
  ) {
    return false;
  }
  if (
    value.ringLogHex !== undefined &&
    value.ringLogHex !== null &&
    typeof value.ringLogHex !== 'string'
  ) {
    return false;
  }
  if (value.ringLogEvents !== undefined && value.ringLogEvents !== null) {
    if (!Array.isArray(value.ringLogEvents)) return false;
    if (
      !value.ringLogEvents.every(
        (evt) =>
          isRecord(evt) &&
          typeof evt.slot === 'number' &&
          typeof evt.rawByte === 'number' &&
          typeof evt.rawHex === 'string' &&
          typeof evt.category === 'string' &&
          typeof evt.name === 'string',
      )
    ) {
      return false;
    }
  }
  if (value.regionsRawHex !== undefined && value.regionsRawHex !== null) {
    if (!isRecord(value.regionsRawHex)) return false;
    if (!Object.values(value.regionsRawHex).every((v) => typeof v === 'string')) return false;
  }
  return true;
}

export function isPlatformCapabilities(value: unknown): value is PlatformCapabilities {
  if (!isRecord(value)) return false;
  if (
    typeof value.os !== 'string' ||
    (value.formFactor !== 'desktop' && value.formFactor !== 'mobile') ||
    typeof value.isMobile !== 'boolean' ||
    value.isMobile !== (value.formFactor === 'mobile')
  ) {
    return false;
  }
  const boolKeys = [
    'supportsUsbHid',
    'supportsBle',
    'supportsTray',
    'supportsDesktopMascot',
    'supportsGlobalShortcuts',
    'supportsDaemonCli',
    'supportsNativeGlass',
    'supportsAmbientParticles',
    'supportsDebugWorkbench',
    'supportsOfflineFirmwareBuild',
  ] as const;
  return boolKeys.every((k) => typeof value[k] === 'boolean');
}

export function isStudioSnapshotDto(value: unknown): value is StudioSnapshotDto {
  if (!isRecord(value)) return false;
  if (
    typeof value.revision !== 'number' ||
    typeof value.connected !== 'boolean' ||
    typeof value.transportMode !== 'string' ||
    typeof value.canControlOffTimer !== 'boolean' ||
    typeof value.deviceName !== 'string' ||
    typeof value.firmwareVersion !== 'string' ||
    typeof value.firmwareTrack !== 'string' ||
    !VALID_FIRMWARE_TRACKS.has(value.firmwareTrack) ||
    !isDeviceCapabilities(value.capabilities) ||
    !isPlatformCapabilities(value.platform) ||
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
    (value.led.mode !== 'stock' &&
      value.led.mode !== 'custom_rgb' &&
      value.led.mode !== 'vu_rhythm') ||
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

// ============================================================================
// AI 多协议多模型中心（mm3a-ai）只读建议与配置契约 DTO（严禁携带明文 API Key 回传）
// ============================================================================

export type AiRemoteProviderKind =
  'openai_responses' | 'openai_chat_completions' | 'anthropic_messages' | 'google_gemini';

export type AiProviderKind = AiRemoteProviderKind | 'offline_rule';

export type AiFeatureKind = 'peq_assistant' | 'mascot_chat' | 'diagnostics';

export type AiReplySource = 'remote_llm' | 'local_rule_fallback';

export type AiMascotMood = 'calm' | 'happy' | 'focused' | 'curious' | 'sleepy' | 'playful';

export type AiMascotPose = 'idle' | 'wave' | 'listen' | 'nod' | 'sleep' | 'sparkle' | 'note';

export type AiMascotInteractionKind = 'greeting' | 'pat' | 'chat' | 'state_change';

export interface AiFeatureBindingsDto {
  peqAssistantProfileId?: string | null;
  mascotChatProfileId?: string | null;
  diagnosticsProfileId?: string | null;
}

export interface AiProviderPresetDto {
  id: string;
  label: string;
  providerKind: AiProviderKind;
  defaultBaseUrl: string;
  defaultModel: string;
  requiresApiKey: boolean;
  isLocal: boolean;
}

export interface AiModelProfileSummaryDto {
  id: string;
  name: string;
  providerKind: AiProviderKind;
  baseUrl: string;
  model: string;
  availableModels: string[];
  timeoutMs: number;
  hasApiKey: boolean;
  apiKeyMask?: string | null;
  lastTestOk?: boolean | null;
  lastLatencyMs?: number | null;
}

export type AiSecretStorageBackend = 'os_keyring' | 'isolated_file';

export interface AiStatusDto {
  schemaVersion: number;
  enabled: boolean;
  activeProfileId?: string | null;
  activeProviderKind: AiProviderKind;
  activeModel: string;
  profiles: AiModelProfileSummaryDto[];
  featureBindings: AiFeatureBindingsDto;
  enableMascotChat: boolean;
  enablePeqAssistant: boolean;
  enableDiagnostics: boolean;
  secretStorageBackend: AiSecretStorageBackend;
  providerPresets: AiProviderPresetDto[];
}

export interface SaveAiConfigRequest {
  enabled: boolean;
  activeProfileId?: string | null;
  featureBindings: AiFeatureBindingsDto;
  enableMascotChat: boolean;
  enablePeqAssistant: boolean;
  enableDiagnostics: boolean;
}

export interface UpsertAiProfileRequest {
  id?: string | null;
  name: string;
  providerKind: AiRemoteProviderKind;
  baseUrl: string;
  model: string;
  availableModels: string[];
  timeoutMs: number;
  apiKey?: string | null;
  clearApiKey?: boolean;
  setActive?: boolean;
}

export interface AiProfileDraftDto {
  providerKind: AiRemoteProviderKind;
  baseUrl: string;
  model: string;
  timeoutMs: number;
  apiKey?: string | null;
  inheritKeyFromProfileId?: string | null;
}

export interface TestAiConnectionRequest {
  profileId?: string | null;
  draft?: AiProfileDraftDto | null;
}

export interface FetchAiModelsRequest {
  profileId?: string | null;
  providerKind?: AiRemoteProviderKind | null;
  baseUrl?: string | null;
  timeoutMs?: number | null;
  apiKey?: string | null;
}

export interface AiDiscoveredModelDto {
  id: string;
  displayName?: string | null;
  ownedBy?: string | null;
}

export interface AiModelDiscoveryResultDto {
  providerKind: AiProviderKind;
  baseUrl: string;
  models: AiDiscoveredModelDto[];
}

export interface AiImportProfilesResultDto {
  importedCount: number;
  skippedCount: number;
  status: AiStatusDto;
}

export interface AiAcousticContextDto {
  connected: boolean;
  inputSource: string;
  masterVolume: number;
  muted: boolean;
  eqPreset: string;
  firmwareTrack: string;
  locale: string;
  localHour: number;
  currentPeqSummary?: string | null;
}

export interface AiMascotRequestDto {
  interaction?: AiMascotInteractionKind;
  userMessage?: string | null;
  recentLines?: string[];
  context: AiAcousticContextDto;
  allowFallback?: boolean;
}

export interface AiMascotReplyDto {
  text: string;
  mood: AiMascotMood;
  suggestedPose: AiMascotPose;
  source: AiReplySource;
  fallbackReason?: string | null;
}

export interface AiPeqBandProposalDto {
  index: number;
  freqHz: number;
  q: number;
  gainDb: number;
  filterType: FilterType;
  purpose?: string | null;
}

export interface AiPeqRequestDto {
  prompt: string;
  context: AiAcousticContextDto;
  allowFallback?: boolean;
}

export interface AiPeqSuggestionDto {
  summary: string;
  rationale: string;
  bands: AiPeqBandProposalDto[];
  recommendedPreGainDb: number;
  source: AiReplySource;
  fallbackReason?: string | null;
}

export interface AiDiagnosticRequestDto {
  symptom: string;
  context: AiAcousticContextDto;
  allowFallback?: boolean;
}

export interface AiDiagnosticAdviceDto {
  summary: string;
  steps: string[];
  source: AiReplySource;
  fallbackReason?: string | null;
}

// ============================================================================
// 四层分级存储引擎 DTO（对齐 crates/mm3a-storage 与 src-tauri/src/dto.rs）
// ============================================================================

export type StoragePeqProfileKind = 'stash' | 'quick_peq' | 'user_preset';
export type StoragePeqSourceKind = 'custom' | 'curated' | 'community' | 'ai' | 'autoeq';

export interface StoredPeqBandDto {
  index: number;
  freqHz: number;
  q: number;
  gainDb: number;
  filterType: FilterType;
  enabled: boolean;
}

export interface StoragePeqProfileDto {
  id: string;
  kind: StoragePeqProfileKind;
  name: string;
  sourceKind: StoragePeqSourceKind;
  sourceId?: string | null;
  bandCount: number;
  preGainDb: number;
  bands: StoredPeqBandDto[];
  tags: string[];
  sortOrder: number;
  isPinnedConsole: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface StorageCustomTargetCurveDto {
  id: string;
  name: string;
  points: FrPointDto[];
  tags: string[];
  sourceNote: string;
  createdAt: number;
  updatedAt: number;
}

export type StorageMeasurementChannelMode = 'stereo' | 'left' | 'right';

export interface StorageRoomMeasurementDto {
  id: string;
  name: string;
  roomLabel: string;
  channelMode: StorageMeasurementChannelMode;
  sampleRateHz: number;
  smoothingOct: number;
  points: FrPointDto[];
  irSummary: Record<string, unknown>;
  micCalName?: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface StorageCommunityFavoriteEntryDto {
  presetId: string;
  region: CommunityRegion;
  title: string;
  author: string;
  summary: string;
  preGainDb: number;
  bands: StoredPeqBandDto[];
  tags: string[];
  remoteMeta: Record<string, unknown>;
  sortOrder: number;
  syncedAt: number;
  createdAt: number;
}

export type StorageAiScene = 'peq_tuning' | 'mascot_chat' | 'diagnostics';
export type StorageAiMessageRole = 'user' | 'assistant' | 'system';
export type StorageAiMessageSource = 'remote_llm' | 'local_rule_fallback' | 'user_input';

export interface StorageAiConversationDto {
  id: string;
  scene: StorageAiScene;
  title: string;
  providerId: string;
  modelId: string;
  pinned: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface StorageAiMessageDto {
  id: string;
  conversationId: string;
  role: StorageAiMessageRole;
  content: string;
  source: StorageAiMessageSource;
  structuredJson?: unknown;
  createdAt: number;
}

export type StorageKvNamespace =
  'console' | 'mascot' | 'community' | 'theme' | 'ai' | 'desktop' | 'migration';

export interface StorageKvEntryDto {
  key: string;
  namespace: StorageKvNamespace;
  value: unknown;
  updatedAt: number;
}

export type StorageBlobPurpose = 'assistant_avatar' | 'custom_theme_bg' | 'measurement_raw';

export interface StorageAssetBlobMetaDto {
  id: string;
  purpose: StorageBlobPurpose;
  mimeType: string;
  byteSize: number;
  sha256: string;
  relPath: string;
  updatedAt: number;
}

export type StorageImportMode = 'merge_keep_newer' | 'replace_all';

export interface StorageImportReportDto {
  peqProfilesApplied: number;
  customTargetCurvesApplied: number;
  roomMeasurementsApplied: number;
  communityFavoritesApplied: number;
  aiConversationsApplied: number;
  aiMessagesApplied: number;
  kvEntriesApplied: number;
  kvEntriesRedactedSkipped: number;
  backupPath?: string | null;
}

export type StorageChangedDomain =
  | 'peq_profiles'
  | 'custom_targets'
  | 'room_measurements'
  | 'community_favorites'
  | 'ai_conversations'
  | 'kv_state'
  | 'asset_blobs'
  | 'all';

export interface StorageChangedEventDto {
  domain: StorageChangedDomain;
  namespace?: StorageKvNamespace | null;
  purpose?: StorageBlobPurpose | null;
  key?: string | null;
}

export interface StorageStatsDto {
  peqProfiles: number;
  customTargetCurves: number;
  roomMeasurements: number;
  communityFavoritesCache: number;
  aiConversations: number;
  aiMessages: number;
  appKvState: number;
  assetBlobs: number;
  dbBytes: number;
  blobsBytes: number;
  cacheBytes: number;
}

export interface MaintenanceReportDto {
  ranAtMs: number;
  previousAppVersion: string | null;
  currentAppVersion: string;
  schemaVersion: number;
  dbIntegrityOk: boolean;
  corruptDbRecovered: boolean;
  upgradeHooksRan: string[];
  orphanedBlobsRemoved: number;
  staleCacheFilesRemoved: number;
  staleBackupsPruned: number;
  bytesFreed: number;
  walCheckpointed: boolean;
  storageStats: StorageStatsDto;
}

export function isStorageStatsDto(value: unknown): value is StorageStatsDto {
  if (!isRecord(value)) return false;
  return (
    typeof value.peqProfiles === 'number' &&
    typeof value.customTargetCurves === 'number' &&
    typeof value.roomMeasurements === 'number' &&
    typeof value.communityFavoritesCache === 'number' &&
    typeof value.aiConversations === 'number' &&
    typeof value.aiMessages === 'number' &&
    typeof value.appKvState === 'number' &&
    typeof value.assetBlobs === 'number' &&
    typeof value.dbBytes === 'number' &&
    typeof value.blobsBytes === 'number' &&
    typeof value.cacheBytes === 'number'
  );
}

export function isMaintenanceReportDto(value: unknown): value is MaintenanceReportDto {
  if (!isRecord(value)) return false;
  return (
    typeof value.ranAtMs === 'number' &&
    (value.previousAppVersion === null || typeof value.previousAppVersion === 'string') &&
    typeof value.currentAppVersion === 'string' &&
    typeof value.schemaVersion === 'number' &&
    typeof value.dbIntegrityOk === 'boolean' &&
    typeof value.corruptDbRecovered === 'boolean' &&
    Array.isArray(value.upgradeHooksRan) &&
    value.upgradeHooksRan.every((hook) => typeof hook === 'string') &&
    typeof value.orphanedBlobsRemoved === 'number' &&
    typeof value.staleCacheFilesRemoved === 'number' &&
    typeof value.staleBackupsPruned === 'number' &&
    typeof value.bytesFreed === 'number' &&
    typeof value.walCheckpointed === 'boolean' &&
    isStorageStatsDto(value.storageStats)
  );
}

export interface AiConnectionTestResultDto {
  ok: boolean;
  latencyMs: number;
  modelEcho?: string | null;
  message: string;
}

const VALID_AI_PROVIDER_KINDS = new Set<string>([
  'openai_responses',
  'openai_chat_completions',
  'anthropic_messages',
  'google_gemini',
  'offline_rule',
]);

const VALID_AI_SECRET_STORAGE_BACKENDS = new Set<string>(['os_keyring', 'isolated_file']);

export function isAiStatusDto(value: unknown): value is AiStatusDto {
  if (!isRecord(value)) return false;
  if (
    typeof value.schemaVersion !== 'number' ||
    typeof value.enabled !== 'boolean' ||
    typeof value.activeProviderKind !== 'string' ||
    !VALID_AI_PROVIDER_KINDS.has(value.activeProviderKind) ||
    typeof value.activeModel !== 'string' ||
    !Array.isArray(value.profiles) ||
    !isRecord(value.featureBindings) ||
    typeof value.enableMascotChat !== 'boolean' ||
    typeof value.enablePeqAssistant !== 'boolean' ||
    typeof value.enableDiagnostics !== 'boolean' ||
    typeof value.secretStorageBackend !== 'string' ||
    !VALID_AI_SECRET_STORAGE_BACKENDS.has(value.secretStorageBackend) ||
    !Array.isArray(value.providerPresets)
  ) {
    return false;
  }
  return value.profiles.every(
    (p) =>
      isRecord(p) &&
      typeof p.id === 'string' &&
      typeof p.name === 'string' &&
      typeof p.providerKind === 'string' &&
      VALID_AI_PROVIDER_KINDS.has(p.providerKind) &&
      typeof p.baseUrl === 'string' &&
      typeof p.model === 'string' &&
      Array.isArray(p.availableModels) &&
      typeof p.timeoutMs === 'number' &&
      typeof p.hasApiKey === 'boolean',
  );
}

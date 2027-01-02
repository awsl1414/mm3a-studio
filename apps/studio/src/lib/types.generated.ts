// AUTO-GENERATED from Rust DTOs via schemars. DO NOT EDIT BY HAND. Run `make sync-dto`.

export interface AiAcousticContextDto {
  connected: boolean;
  currentPeqSummary?: string | null;
  eqPreset: string;
  firmwareTrack: string;
  inputSource: string;
  localHour: number;
  locale: string;
  masterVolume: number;
  masterVolumeMax?: number | null;
  maxPeqBands?: number | null;
  muted: boolean;
}

export interface AiConnectionTestResultDto {
  latencyMs: number;
  message: string;
  modelEcho?: string | null;
  ok: boolean;
}

export interface AiDiagnosticAdviceDto {
  fallbackReason?: string | null;
  source: AiReplySource;
  steps: string[];
  summary: string;
}

export interface AiDiagnosticRequestDto {
  allowFallback?: boolean;
  context: AiAcousticContextDto;
  symptom: string;
}

export interface AiDiscoveredModelDto {
  displayName?: string | null;
  id: string;
  ownedBy?: string | null;
}

export interface AiFeatureBindingsDto {
  diagnosticsProfileId?: string | null;
  mascotChatProfileId?: string | null;
  peqAssistantProfileId?: string | null;
}

export type AiFeatureKind = 'peq_assistant' | 'mascot_chat' | 'diagnostics';

export interface AiImportProfilesResultDto {
  importedCount: number;
  skippedCount: number;
  status: AiStatusDto;
}

export type AiMascotInteractionKind = 'greeting' | 'pat' | 'chat' | 'state_change';

export type AiMascotMood = 'calm' | 'happy' | 'focused' | 'curious' | 'sleepy' | 'playful';

export type AiMascotPose = 'idle' | 'wave' | 'listen' | 'nod' | 'sleep' | 'sparkle' | 'note';

export interface AiMascotReplyDto {
  fallbackReason?: string | null;
  mood: AiMascotMood;
  source: AiReplySource;
  suggestedPose: AiMascotPose;
  text: string;
}

export interface AiMascotRequestDto {
  allowFallback?: boolean;
  context: AiAcousticContextDto;
  interaction?: AiMascotInteractionKind;
  recentLines?: string[];
  userMessage?: string | null;
}

export interface AiModelDiscoveryResultDto {
  baseUrl: string;
  models: AiDiscoveredModelDto[];
  providerKind: AiProviderKind;
}

export interface AiModelProfileSummaryDto {
  apiKeyMask?: string | null;
  availableModels: string[];
  baseUrl: string;
  hasApiKey: boolean;
  id: string;
  lastLatencyMs?: number | null;
  lastTestOk?: boolean | null;
  model: string;
  name: string;
  providerKind: AiProviderKind;
  timeoutMs: number;
}

export interface AiPeqBandProposalDto {
  filterType: FilterType;
  freqHz: number;
  gainDb: number;
  index: number;
  purpose?: string | null;
  q: number;
}

export interface AiPeqRequestDto {
  allowFallback?: boolean;
  context: AiAcousticContextDto;
  prompt: string;
}

export interface AiPeqSuggestionDto {
  bands: AiPeqBandProposalDto[];
  fallbackReason?: string | null;
  rationale: string;
  recommendedPreGainDb: number;
  source: AiReplySource;
  summary: string;
}

export interface AiProfileDraftDto {
  apiKey?: string | null;
  baseUrl: string;
  inheritKeyFromProfileId?: string | null;
  model: string;
  providerKind: AiProviderKind;
  timeoutMs?: number;
}

export type AiProviderKind =
  | 'openai_responses'
  | 'openai_chat_completions'
  | 'anthropic_messages'
  | 'google_gemini'
  | 'offline_rule';

export interface AiProviderPresetDto {
  defaultBaseUrl: string;
  defaultModel: string;
  id: string;
  isLocal: boolean;
  label: string;
  providerKind: AiProviderKind;
  requiresApiKey: boolean;
}

export type AiReplySource = 'remote_llm' | 'local_rule_fallback';

export type AiSecretStorageBackend = 'os_keyring' | 'isolated_file';

export interface AiStatusDto {
  activeModel: string;
  activeProfileId?: string | null;
  activeProviderKind: AiProviderKind;
  enableDiagnostics: boolean;
  enableMascotChat: boolean;
  enablePeqAssistant: boolean;
  enabled: boolean;
  featureBindings: AiFeatureBindingsDto;
  profiles: AiModelProfileSummaryDto[];
  providerPresets: AiProviderPresetDto[];
  schemaVersion: number;
  secretStorageBackend: AiSecretStorageBackend;
}

export type AmbientEffectIntensity = 'subtle' | 'balanced' | 'vivid';

export type AmbientVisualEffect =
  | 'off'
  | 'snowfall'
  | 'sakura-petals'
  | 'starlight-aurora'
  | 'soundwave-fireflies'
  | 'festive-seasonal';

export interface ApoImportResult {
  activeBandCount: number;
  bands: PeqBand[];
  clampedPositivePreamp: boolean;
  rawPreampDb: number | null;
  safePreGainDb: number;
}

export interface AppSceneRule {
  appName: string;
  audioOutputHint?: string | null;
  btGameMode: boolean;
  cooldownMs?: number;
  enabled: boolean;
  eqPreset: EqPreset;
  id: string;
  inputSource: InputSource;
  priority?: number;
  processHint: string;
}

export interface AppUpdateCheckResultDto {
  androidApkUrl: string | null;
  canAutoInstall: boolean;
  checkedAtMs: number;
  currentVersion: string;
  installSource: AppUpdateInstallSource;
  isPrerelease: boolean;
  latestVersion: string | null;
  manifestUrl: string | null;
  packageManagerCommand: string | null;
  platform: string;
  publishedAt: string | null;
  releaseNotes: string | null;
  releaseUrl: string;
  tagName: string | null;
  updateAvailable: boolean;
}

export interface AppUpdateInstallResultDto {
  installedVersion: string;
  readyToRestart: boolean;
  restarted: boolean;
}

export type AppUpdateInstallSource =
  'direct' | 'homebrew_cask' | 'pacman' | 'deb' | 'rpm' | 'mobile';

export interface AppUpdatePreferencesDto {
  autoCheckOnStartup: boolean;
  includePrereleases: boolean;
  skippedVersion: string | null;
}

export interface AppUpdateProgressEventDto {
  downloadedBytes: number;
  percent: number | null;
  stage: AppUpdateProgressStage;
  totalBytes: number | null;
  version: string;
}

export type AppUpdateProgressStage =
  'downloading' | 'verifying' | 'installing' | 'ready_to_restart';

export type AppearanceMode = 'light' | 'dark' | 'system';

export interface AudioStreamInfoDto {
  bitDepth: number;
  codecLabel: string;
  linkLabel: string;
  sampleRateHz: number;
  transport: string;
}

export interface AutoEqSolveRequest {
  bandCount?: number | null;
  customTargetPoints?: FrPointDto[] | null;
  maxBoostDb: number;
  maxFreqHz?: number | null;
  measurementText: string;
  minFreqHz?: number | null;
  sampleRateHz?: number | null;
  targetCurve: AutoEqTargetCurve;
}

export interface AutoEqSolveResult {
  bands: PeqBand[];
  pointCount: number;
  recommendedPreGainDb: number;
  rmsErrorAfterDb: number;
  rmsErrorBeforeDb: number;
  targetCurve: AutoEqTargetCurve;
}

export type AutoEqTargetCurve = 'hifi' | 'monitor' | 'movie' | 'vocal';

export interface AutomationRuntimeStatusDto {
  activeSceneRuleId: string | null;
  degradationReason: string | null;
  foregroundMonitorMode: ForegroundMonitorMode;
  isWayland: boolean;
  lastForegroundProcess: string | null;
  lastHotkeyAction: HotkeyActionKey | null;
  lastTriggeredAppName: string | null;
  lastTriggeredAt: string | null;
  lastTriggeredRuleId: string | null;
  recommendedCliCommands: HotkeyCliMappingDto[];
  registeredHotkeyCount: number;
  schedulerRunning: boolean;
  shortcutBackend: ShortcutBackendMode;
  waylandCompositor: string | null;
}

export interface AutomationStateDto {
  hotkeys: HotkeyBinding[];
  sceneRules: AppSceneRule[];
  status: AutomationRuntimeStatusDto;
}

export interface BootConfig {
  boot_default_source: InputSource | null;
  prompt_tone_muted: boolean;
  v2_flags: number;
}

export interface BuildPatchFotRequest {
  baselineFotPath: string;
  profile: PatchProfileId;
  xresSilentPack: boolean;
}

export interface CommandError {
  code: ErrorCode;
  details?: Record<string, unknown> | null;
  message: string;
  recoverable: boolean;
}

export type CommunityAuthMode = 'password' | 'code';

export interface CommunityCommentDto {
  author: string;
  avatarUrl: string | null;
  content: string;
  createdAtMs: number;
  id: string;
  peqConfigId: string;
}

export interface CommunityFavoriteResultDto {
  favorited: boolean;
  favoritesCount: number;
}

export interface CommunityLikeResultDto {
  liked: boolean;
  likes: number;
}

export interface CommunityLoginRequest {
  account: string;
  authMode: CommunityAuthMode;
  region: CommunityRegion;
  secret: string;
}

export interface CommunityPresetPageDto {
  hasMore: boolean;
  items: CommunityPresetRemoteDto[];
  page: number;
  pageSize: number;
  total: number;
}

export interface CommunityPresetRemoteDto {
  author: string;
  authorAvatarDataUrl: string | null;
  authorAvatarUrl: string | null;
  bands: PeqBand[];
  commentsCount: number;
  createdAt: string | null;
  downloads: number;
  favorited: boolean;
  favoritesCount: number;
  id: string;
  isFeatured: boolean;
  liked: boolean;
  likes: number;
  preGainDb: number;
  region: CommunityRegion;
  summary: string;
  tag: string;
  tags: string[];
  title: string;
  verified: boolean;
}

export type CommunityRegion = 'cn' | 'en' | 'jp' | 'kr';

export interface CommunityRegisterRequest {
  code: string;
  email: string;
  password: string;
  region: CommunityRegion;
  username: string;
}

export interface CommunityRegisterResultDto {
  emailHint: string;
  region: CommunityRegion;
  username: string;
}

export interface CommunitySessionDto {
  accountHint: string | null;
  avatarDataUrl: string | null;
  avatarUrl: string | null;
  bio: string | null;
  email: string | null;
  expiresAtEpochSec: number | null;
  favoritesCount: number | null;
  nickname: string | null;
  publishedCount: number | null;
  region: CommunityRegion;
  signedIn: boolean;
  userUuid: string | null;
  username: string | null;
}

export interface CommunityTagDto {
  tagType: string | null;
  title: string;
  uuid: string;
}

export type ConnectionPhase = 'connecting' | 'scanning' | 'connected' | 'disconnected';

export interface CustomThemeDefinition {
  id: string;
  name: string;
  variants: CustomThemeVariants;
}

export interface CustomThemeTokens {
  accentAmber: string;
  accentCyan: string;
  accentRose: string;
  bg: string;
  border: string;
  elevated: string;
  ink: string;
  muted: string;
  panel: string;
  surface: string;
}

export interface CustomThemeVariants {
  dark: CustomThemeTokens;
  light: CustomThemeTokens;
}

export interface DebugRamSnapshotDto {
  activeSourceCode: number;
  btCodecCode: number | null;
  btLatencyMs: number | null;
  btLinkCount: number | null;
  btStateCode: number | null;
  capturedAt: string;
  debugAgentArmed?: boolean | null;
  firmwareTrack: FirmwareTrack;
  nvramPage0Hex: string;
  regionsRawHex?: Record<string, string> | null;
  registers: I2cRegisterSnapshot[];
  ringLogEvents?: DebugRingEventDto[] | null;
  ringLogHead?: number | null;
  ringLogHex?: string | null;
  sampleRateHz: number | null;
  v2CfgCrc8Hex: string;
  v2FlagsHex: string;
}

export interface DebugRingEventDto {
  category: string;
  name: string;
  rawByte: number;
  rawHex: string;
  slot: number;
}

export type DetectedFotProfile = 'v2-lite' | 'v2-full' | 'v2-debug' | 'stock-1.2.5' | 'unknown';

export interface DeviceCapabilities {
  firmware_build_rev: number | null;
  has_stock_off_timer_readback_bug: boolean;
  has_stock_pre_gain_flash_wear_bug: boolean;
  master_vol_max: number;
  max_peq_bands: number;
  supports_ble_gaia_f14: boolean;
  supports_ble_gaia_f16: boolean;
  supports_ble_gaia_f23: boolean;
  supports_ble_gaia_f24: boolean;
  supports_ble_gaia_f30: boolean;
  supports_ble_gaia_f31: boolean;
  supports_ble_gaia_f5: boolean;
  supports_explicit_flash_save: boolean;
  supports_hid_auto_sleep: boolean;
  supports_hid_boot_config: boolean;
  supports_hid_input_switch: boolean;
  supports_hid_led_rgb: boolean;
  supports_hid_lr_reverse: boolean;
  supports_hid_master_vol: boolean;
  supports_hid_snapshot: boolean;
  supports_uac_master_vol: boolean;
  supports_v2_ota_reboot_guard: boolean;
  supports_volatile_pre_gain: boolean;
  track: FirmwareTrack;
}

export interface DiagnosticSummaryDto {
  ampLeftSlaveAddr: string;
  ampRightMasterAddr: string;
  btChip: string;
  fotExpectedSize: number;
  hidReportId: string;
  hidReportLen: number;
  nvramPage0V2Offset: string;
  romProductId: string;
  usbVidPid: string;
}

export type EqPreset =
  'Monitor' | 'Music' | 'Cinema' | 'Game' | 'HiddenFlat4' | 'HiddenFlat5' | 'CustomPeq';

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

export interface EvaluateForegroundAppRequest {
  audioOutput?: string | null;
  processName: string;
}

export interface FetchAiModelsRequest {
  apiKey?: string | null;
  baseUrl?: string | null;
  profileId?: string | null;
  providerKind?: AiProviderKind | null;
  timeoutMs?: number | null;
}

export type FilterType = 'Off' | 'LowShelf' | 'Peaking' | 'HighShelf' | 'LowPass' | 'HighPass';

export type FirmwareTrack = 'Stock125' | 'V2Lite' | 'V2Full' | 'V2Debug';

export type FirmwareUpdateState =
  | 'up_to_date'
  | 'update_available'
  | 'unverified_in_background'
  | 'stock_optional_upgrade'
  | 'unknown_disconnected';

export interface FirmwareUpdateStatusDto {
  bundledBuildRev: number;
  bundledReleaseTag: string;
  bundledReleasedAt: string;
  installedBuildRev: number | null;
  state: FirmwareUpdateState;
  updateAvailable: boolean;
}

export type ForegroundMonitorMode = 'active_polling' | 'wayland_limited' | 'unsupported_mobile';

export interface FrPointDto {
  freqHz: number;
  splDb: number;
}

export type GlassIntensity = 'subtle' | 'balanced' | 'vivid';

export type GlassSurfaceMode = 'off' | 'frosted' | 'liquid';

export type HotkeyActionKey =
  | 'toggleMute'
  | 'volumeStepDown2'
  | 'volumeStepDown1'
  | 'volumeStepUp1'
  | 'volumeStepUp2'
  | 'switchUsb'
  | 'switchBluetooth'
  | 'toggleLedBlackout'
  | 'openTray';

export interface HotkeyBinding {
  actionKey: HotkeyActionKey;
  enabled: boolean;
  id: string;
  shortcut: string;
}

export interface HotkeyCliMappingDto {
  actionKey: HotkeyActionKey;
  cliCommand: string;
  shortcut: string;
}

export interface I2cRegisterSnapshot {
  busAddress: '0x58' | '0x5C';
  channelLabel: string;
  decoded: string;
  name: string;
  pageHex?: string | null;
  regHex: string;
  valueHex: string;
}

export type InputSource = 'Bluetooth' | 'Usb' | 'Aux' | 'Optical' | 'Coax';

export interface LedConfig {
  b: number;
  brightness: number;
  custom_rgb_enabled: boolean;
  g: number;
  mode: LedMode;
  persist: boolean;
  r: number;
}

export type LedMode = 'stock' | 'custom_rgb' | 'vu_rhythm';

export interface LinuxUsbAuthResultDto {
  authorized: boolean;
  cancelled: boolean;
  message: string | null;
  status: LinuxUsbPermissionStatusDto;
}

export type LinuxUsbPermissionState =
  'not_applicable' | 'authorized' | 'permission_denied' | 'rule_missing';

export interface LinuxUsbPermissionStatusDto {
  deviceDetected: boolean;
  hidrawNodes: string[];
  manualCommand: string;
  pkexecAvailable: boolean;
  ruleInstalled: boolean;
  rulePath: string | null;
  state: LinuxUsbPermissionState;
  supported: boolean;
}

export interface LiquidGlassApplyRequest {
  colorScheme?: ThemeBaseScheme | null;
  cornerRadius?: number | null;
  enabled: boolean;
  followSystem?: boolean;
  intensity?: GlassIntensity | null;
  mode: GlassSurfaceMode;
  tintHex?: string | null;
}

export interface LiquidGlassCapabilitiesDto {
  active: boolean;
  backend: string;
  nativeSupported: boolean;
  platform: string;
}

export interface MaintenanceReportDto {
  bytesFreed: number;
  corruptDbRecovered: boolean;
  currentAppVersion: string;
  dbIntegrityOk: boolean;
  orphanedBlobsRemoved: number;
  previousAppVersion: string | null;
  ranAtMs: number;
  schemaVersion: number;
  staleBackupsPruned: number;
  staleCacheFilesRemoved: number;
  storageStats: StorageStatsDto;
  upgradeHooksRan: string[];
  walCheckpointed: boolean;
}

export interface MascotAnchorEventDto {
  main: WindowAnchorRectDto;
  popover: WindowAnchorRectDto;
  reason: MascotAnchorReason;
  recommendedDock: PopoverDockPoseDto | null;
  seq: number;
  workArea: MascotLogicalRectDto;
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

export interface MascotCommandEventDto {
  action: 'hop_out' | 'return_home' | 'sync_pose';
  reducedMotion: boolean;
  targetLogicalX: number | null;
  targetLogicalY: number | null;
}

export interface MascotDesktopStateDto {
  active: boolean;
  dockEdge: MascotDockEdge | null;
  dockPopoverEnabled: boolean;
  dockedToPopover: boolean;
  isWayland: boolean;
  logicalX: number | null;
  logicalY: number | null;
  ready: boolean;
  supported: boolean;
}

export type MascotDockEdge = 'top_peek' | 'left_peek' | 'right_peek' | 'bottom_peek';

export interface MascotHitRectDto {
  height: number;
  width: number;
  x: number;
  y: number;
}

export interface MascotLogicalRectDto {
  height: number;
  width: number;
  x: number;
  y: number;
}

export interface MascotSpawnAnchorDto {
  reducedMotion?: boolean;
  slotHeight: number;
  slotWidth: number;
  slotX: number;
  slotY: number;
}

export type NotificationCategory =
  'deviceEvents' | 'otaEvents' | 'automationAndPower' | 'careGreetings' | 'trayHints' | 'test';

export interface NotificationCategoryPreferencesDto {
  automationAndPower: boolean;
  careGreetings: boolean;
  deviceEvents: boolean;
  otaEvents: boolean;
  trayHints: boolean;
}

export interface NotificationDispatchResultDto {
  errorMessage: string | null;
  permission: NotificationPermission;
  sent: boolean;
  skipReason: NotificationSkipReason | null;
}

export type NotificationPermission = 'granted' | 'denied' | 'prompt' | 'unsupported';

export interface NotificationPreferencesDto {
  categories: NotificationCategoryPreferencesDto;
  enabled: boolean;
  lastGreetingNoticeKey: string | null;
  trayMinimizeHintShown: boolean;
}

export type NotificationSkipReason =
  | 'disabledByUser'
  | 'categoryDisabled'
  | 'permissionDenied'
  | 'cooldownSuppressed'
  | 'alreadyShownToday'
  | 'unsupported'
  | 'pluginError';

export interface OfficialFirmwareCacheStatusDto {
  baselineVersion: string;
  cachedBaselinePath: string | null;
  cachedBaselineSha256: string | null;
  cachedBaselineSizeBytes: number | null;
  hasCachedBaseline: boolean;
  hasNewerOfficialVersion: boolean;
  latestOfficialDesc: string | null;
  latestOfficialVersion: string | null;
}

export interface OfficialFrCatalogDto {
  mm3aOriginalPoints: FrPointDto[];
  referenceCurves: ReferenceCurveCatalogItemDto[];
}

export interface OtaPreflightCheckItemDto {
  detail: string;
  id: string;
  passed: boolean;
}

export interface OtaPreflightDto {
  batteryOrAcStable: boolean;
  bleConnected: boolean;
  blockingReason: string | null;
  checks: OtaPreflightCheckItemDto[];
  fotPath: string;
  fotVerified: boolean;
  gaiaCoreVerified: boolean;
  ready: boolean;
  usbDisconnected: boolean;
  warnings: string[];
}

export interface OtaStatusDto {
  blocksSent: number;
  holdRemainingMs: number;
  lastError: string | null;
  minPostCommitHoldMs: number;
  phase: string;
  totalBlocks: number;
}

export type OtaTargetProfile = 'v2-lite' | 'v2-full' | 'v2-debug' | 'stock-1.2.5';

export interface PatchFotInspectDto {
  bootTag: string;
  crcValid: boolean;
  detectedProfile: DetectedFotProfile;
  fileName: string;
  magicValid: boolean;
  path: string;
  rejectionReason: string | null;
  romProductId: string;
  sha256: string;
  sizeBytes: number;
  valid: boolean;
  xresSilentPack: boolean;
}

export type PatchProfileId = 'v2-lite' | 'v2-full' | 'v2-debug';

export interface PeqBand {
  filter_type: FilterType;
  freq_hz: number;
  gain_db: number;
  index: number;
  q: number;
}

export interface PlatformCapabilities {
  formFactor: PlatformFormFactor;
  isMobile: boolean;
  os: string;
  supportsAmbientParticles: boolean;
  supportsBle: boolean;
  supportsDaemonCli: boolean;
  supportsDebugWorkbench: boolean;
  supportsDesktopMascot: boolean;
  supportsGlobalShortcuts: boolean;
  supportsNativeGlass: boolean;
  supportsOfflineFirmwareBuild: boolean;
  supportsTray: boolean;
  supportsUsbHid: boolean;
}

export type PlatformFormFactor = 'desktop' | 'mobile';

export interface PopoverDockPoseDto {
  edge: MascotDockEdge;
  facing: 'left' | 'right';
  logicalX: number;
  logicalY: number;
}

export type PowerEventKind = 'will_sleep' | 'did_wake';

export type PowerEventSource =
  | 'linux_logind_dbus'
  | 'mac_os_workspace'
  | 'windows_power_events'
  | 'mobile_app_lifecycle'
  | 'wall_clock_jump_fallback'
  | 'injected_test';

export interface PowerLifecycleStatusDto {
  backend: string;
  currentGeneration: number;
  isSuspended: boolean;
  lastEvent: PowerEventKind | null;
  lastEventAt: string | null;
  lastEventSource: PowerEventSource | null;
  monitoringActive: boolean;
  sleepCount: number;
  wakeCount: number;
  wakeSettleMs: number;
}

export interface PrepareOfficialFirmwareRequest {
  forceRedownload?: boolean;
  preferLatestStock?: boolean;
  targetProfile: OtaTargetProfile;
  xresSilentPack?: boolean;
}

export interface PreparedOfficialFirmwareDto {
  baselinePath: string;
  baselineVersion: string;
  fromCache: boolean;
  hasNewerOfficialVersion: boolean;
  inspect: PatchFotInspectDto;
  latestOfficialDesc: string | null;
  latestOfficialVersion: string | null;
}

export interface PublishPresetRequest {
  bands: PeqBand[];
  preGainDb: number;
  region: CommunityRegion;
  summary: string;
  tag: string;
  title: string;
}

export interface ReferenceCurveCatalogItemDto {
  file: string;
  name: string;
  sourceType: string;
  tags: string[];
  uuid: string;
}

export interface SaveAiConfigRequest {
  activeProfileId?: string | null;
  enableDiagnostics: boolean;
  enableMascotChat: boolean;
  enablePeqAssistant: boolean;
  enabled: boolean;
  featureBindings?: AiFeatureBindingsDto;
}

export interface SendSystemNotificationRequest {
  body: string;
  category: NotificationCategory;
  cooldownMs?: number | null;
  dedupeKey?: string | null;
  title: string;
}

export type ShortcutBackendMode =
  'native_active' | 'wayland_portal_fallback' | 'unsupported_mobile';

export interface SleepConfig {
  auto_sleep_enabled: boolean;
  off_timer_enabled: boolean;
  off_timer_minutes: number;
  timeout_sec: number;
}

export interface StartBleOtaRequest {
  fotPath: string;
  safetyChecklist: boolean[];
  targetProfile: OtaTargetProfile;
}

export interface StereoVuTelemetry {
  average_peak: number;
  bt_codec?: number | null;
  bt_game_mode?: boolean | null;
  bt_latency_ms?: number | null;
  bt_link_count?: number | null;
  bt_state: number | null;
  clipping: boolean;
  ext_cap_bits?: number | null;
  left_peak: number;
  max_peq_bands?: number | null;
  right_peak: number;
  sample_rate_hz: number | null;
}

export interface StorageAiConversationDto {
  createdAt: number;
  id: string;
  modelId: string;
  pinned: boolean;
  providerId: string;
  scene: StorageAiScene;
  title: string;
  updatedAt: number;
}

export interface StorageAiMessageDto {
  content: string;
  conversationId: string;
  createdAt: number;
  id: string;
  role: StorageAiMessageRole;
  source: StorageAiMessageSource;
  structuredJson?: unknown;
}

export type StorageAiMessageRole = 'user' | 'assistant' | 'system';

export type StorageAiMessageSource = 'remote_llm' | 'local_rule_fallback' | 'user_input';

export type StorageAiScene = 'peq_tuning' | 'mascot_chat' | 'diagnostics';

export interface StorageAssetBlobMetaDto {
  byteSize: number;
  id: string;
  mimeType: string;
  purpose: StorageBlobPurpose;
  relPath: string;
  sha256: string;
  updatedAt: number;
}

export type StorageBlobPurpose = 'assistant_avatar' | 'custom_theme_bg' | 'measurement_raw';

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
  key?: string | null;
  namespace?: StorageKvNamespace | null;
  purpose?: StorageBlobPurpose | null;
}

export interface StorageCommunityFavoriteEntryDto {
  author: string;
  bands: StoredPeqBandDto[];
  createdAt: number;
  preGainDb: number;
  presetId: string;
  region: 'cn' | 'en' | 'jp' | 'kr';
  remoteMeta: Record<string, unknown>;
  sortOrder: number;
  summary: string;
  syncedAt: number;
  tags: string[];
  title: string;
}

export interface StorageCustomTargetCurveDto {
  createdAt: number;
  id: string;
  name: string;
  points: { freqHz: number; splDb: number }[];
  sourceNote: string;
  tags: string[];
  updatedAt: number;
}

export type StorageImportMode = 'merge_keep_newer' | 'replace_all';

export interface StorageImportReportDto {
  aiConversationsApplied: number;
  aiMessagesApplied: number;
  backupPath?: string | null;
  communityFavoritesApplied: number;
  customTargetCurvesApplied: number;
  kvEntriesApplied: number;
  kvEntriesRedactedSkipped: number;
  peqProfilesApplied: number;
  roomMeasurementsApplied: number;
}

export interface StorageKvEntryDto {
  key: string;
  namespace: StorageKvNamespace;
  updatedAt: number;
  value: unknown;
}

export type StorageKvNamespace =
  'console' | 'mascot' | 'community' | 'theme' | 'ai' | 'desktop' | 'migration';

export type StorageMeasurementChannelMode = 'stereo' | 'left' | 'right';

export interface StoragePeqProfileDto {
  bandCount: number;
  bands: StoredPeqBandDto[];
  createdAt: number;
  id: string;
  isPinnedConsole: boolean;
  kind: StoragePeqProfileKind;
  name: string;
  preGainDb: number;
  sortOrder: number;
  sourceId?: string | null;
  sourceKind: StoragePeqSourceKind;
  tags: string[];
  updatedAt: number;
}

export type StoragePeqProfileKind = 'stash' | 'quick_peq' | 'user_preset';

export type StoragePeqSourceKind = 'custom' | 'curated' | 'community' | 'ai' | 'autoeq';

export interface StorageRoomMeasurementDto {
  channelMode: StorageMeasurementChannelMode;
  createdAt: number;
  id: string;
  irSummary: Record<string, unknown>;
  micCalName?: string | null;
  name: string;
  points: { freqHz: number; splDb: number }[];
  roomLabel: string;
  sampleRateHz: number;
  smoothingOct: number;
  updatedAt: number;
}

export interface StorageStatsDto {
  aiConversations: number;
  aiMessages: number;
  appKvState: number;
  assetBlobs: number;
  blobsBytes: number;
  cacheBytes: number;
  communityFavoritesCache: number;
  customTargetCurves: number;
  dbBytes: number;
  peqProfiles: number;
  roomMeasurements: number;
}

export interface StoredPeqBandDto {
  enabled: boolean;
  filterType: FilterType;
  freqHz: number;
  gainDb: number;
  index: number;
  q: number;
}

export type StudioLocale = 'zh-CN' | 'en-US';

export interface StudioSnapshotDto {
  bootConfig: BootConfig;
  btGameMode: boolean;
  canControlOffTimer: boolean;
  capabilities: DeviceCapabilities;
  connected: boolean;
  connectionPhase: ConnectionPhase;
  deviceName: string;
  diagnostics: DiagnosticSummaryDto;
  discoveryHint: string | null;
  eqPreset: EqPreset;
  firmwareTrack: FirmwareTrack;
  firmwareUpdate: FirmwareUpdateStatusDto;
  firmwareVersion: string;
  inputSource: InputSource;
  ldacEnabled: boolean;
  led: LedConfig;
  lrBalanceDb: number;
  lrReverse: boolean;
  masterVolume: number;
  masterVolumeMax: number;
  monoDownmix: boolean;
  multipointEnabled: boolean;
  muted: boolean;
  ota: OtaStatusDto;
  peqBands: PeqBand[];
  platform: PlatformCapabilities;
  preGainDb: number;
  preferences: VisualPreferencesDto;
  promptToneMuted: boolean;
  revision: number;
  sleep: SleepConfig;
  stream: AudioStreamInfoDto;
  transportMode: string;
  volumeDb: number;
  vu: StereoVuTelemetry | null;
}

export type StudioThemeId = 'starlight-monitor' | 'sakura-sky' | 'vdsf-overdrive';

export type SwitchActionPayload =
  | { switchId: 'lr_reverse'; reversed: boolean }
  | { switchId: 'auto_sleep'; sleep: SleepConfig }
  | { switchId: 'led_state'; led: LedConfig }
  | { switchId: 'lr_balance'; balanceDb: number }
  | { switchId: 'prompt_tone_muted'; muted: boolean }
  | { switchId: 'bt_game_mode'; enabled: boolean }
  | { switchId: 'mono_downmix'; enabled: boolean }
  | { switchId: 'off_timer'; enabled: boolean; minutes: number }
  | { switchId: 'boot_default_input'; bootDefaultSource?: InputSource | null }
  | {
      switchId: 'multipoint_labs';
      acknowledgeLabsRisk: boolean;
      disableLdacAutomatically: boolean;
      enabled: boolean;
    };

export type SwitchControlId =
  | 'lr_reverse'
  | 'auto_sleep'
  | 'led_state'
  | 'lr_balance'
  | 'prompt_tone_muted'
  | 'peq_profile'
  | 'bt_game_mode'
  | 'mono_downmix'
  | 'off_timer'
  | 'debug_proxy'
  | 'boot_default_input'
  | 'multipoint_labs'
  | 'master_volume';

export type SwitchPersistenceMode = 'temporary' | 'persistent';

export type SwitchPersistencePolicy = 'dual_mode' | 'temporary_only' | 'persistent_only';

export interface SwitchPersistenceRequest {
  action: SwitchActionPayload;
  persistence?: SwitchPersistenceMode | null;
}

export interface SwitchPolicyEntry {
  defaultMode: SwitchPersistenceMode;
  id: SwitchControlId;
  policy: SwitchPersistencePolicy;
}

export interface SyncAutomationConfigRequest {
  hotkeys: HotkeyBinding[];
  sceneRules: AppSceneRule[];
}

export interface TestAiConnectionRequest {
  draft?: AiProfileDraftDto | null;
  profileId?: string | null;
}

export type ThemeBaseScheme = 'dark' | 'light';

export interface UpsertAiProfileRequest {
  apiKey?: string | null;
  availableModels?: string[];
  baseUrl: string;
  clearApiKey?: boolean;
  id?: string | null;
  model: string;
  name: string;
  providerKind: AiProviderKind;
  setActive?: boolean;
  timeoutMs?: number;
}

export interface VisualPreferencesDto {
  activeThemeId: string | null;
  ambientEffect: AmbientVisualEffect;
  ambientEffectIntensity: AmbientEffectIntensity;
  appUpdate: AppUpdatePreferencesDto;
  appearanceMode: AppearanceMode;
  autoReconnectOnWake: boolean;
  customThemes: CustomThemeDefinition[];
  festiveEasterEggsEnabled: boolean;
  glassIntensity: GlassIntensity;
  glassMode: GlassSurfaceMode;
  launchAtLogin: boolean;
  locale: StudioLocale;
  minimizeToTray: boolean;
  notifications: NotificationPreferencesDto;
  overdriveUnlocked: boolean;
  popoverAutoHideOnBlur: boolean;
  popoverPinned: boolean;
  preferencesRevision: number;
  pureMonitorMode: boolean;
  theme: StudioThemeId;
}

export interface WindowAnchorRectDto {
  logicalHeight: number;
  logicalWidth: number;
  logicalX: number;
  logicalY: number;
  scaleFactor: number;
  visible: boolean;
}

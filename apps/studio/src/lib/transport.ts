import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type {
  MascotNearHomeSlotEventDto,
  MascotTransitionPhaseEventDto,
} from './mascot-pet-machine';
import type { SwitchPolicyEntry } from './switch-policy';
import {
  type AiConnectionTestResultDto,
  type AiDiagnosticAdviceDto,
  type AiDiagnosticRequestDto,
  type AiImportProfilesResultDto,
  type AiMascotReplyDto,
  type AiMascotRequestDto,
  type AiModelDiscoveryResultDto,
  type AiPeqRequestDto,
  type AiPeqSuggestionDto,
  type AiStatusDto,
  type ApoImportResult,
  type AppSceneRule,
  type AppUpdateCheckResultDto,
  type AppUpdateInstallResultDto,
  type AppUpdatePreferencesDto,
  type AutoEqSolveRequest,
  type AutoEqSolveResult,
  type AutomationStateDto,
  type BuildPatchFotRequest,
  type CommandError,
  type CommunityCommentDto,
  type CommunityFavoriteResultDto,
  type CommunityListParams,
  type CommunityLoginRequest,
  type CommunityPresetPageDto,
  type CommunityPresetRemoteDto,
  type CommunityRegion,
  type CommunityRegisterRequest,
  type CommunityRegisterResultDto,
  type CommunitySessionDto,
  type CommunityTagDto,
  type DebugRamSnapshotDto,
  type EqPreset,
  type FetchAiModelsRequest,
  type FirmwareTrack,
  type FrPointDto,
  type HotkeyActionKey,
  type HotkeyBinding,
  type I2cRegisterSnapshot,
  type InputSource,
  isCommandError,
  type LedConfig,
  type LinuxUsbAuthResultDto,
  type LinuxUsbPermissionStatusDto,
  type LiquidGlassApplyRequest,
  type LiquidGlassCapabilitiesDto,
  type MaintenanceReportDto,
  type MascotAnchorEventDto,
  type MascotCommandEventDto,
  type MascotDesktopStateDto,
  type MascotHitRectDto,
  type MascotSpawnAnchorDto,
  type NavSection,
  type NotificationDispatchResultDto,
  type NotificationPermission,
  type OfficialFrCatalogDto,
  type OtaExitBlockedEventDto,
  type OtaPreflightDto,
  type OtaStatusDto,
  type PatchFotInspectDto,
  type PeqBand,
  type PowerLifecycleStatusDto,
  type PublishPresetRequest,
  type SaveAiConfigRequest,
  type SendSystemNotificationRequest,
  type SleepConfig,
  type StartBleOtaRequest,
  type StereoVuTelemetry,
  type StorageAiConversationDto,
  type StorageAiMessageDto,
  type StorageAiScene,
  type StorageAssetBlobMetaDto,
  type StorageBlobPurpose,
  type StorageChangedEventDto,
  type StorageCommunityFavoriteEntryDto,
  type StorageCustomTargetCurveDto,
  type StorageImportMode,
  type StorageImportReportDto,
  type StorageKvEntryDto,
  type StorageKvNamespace,
  type StoragePeqProfileDto,
  type StoragePeqProfileKind,
  type StorageRoomMeasurementDto,
  type StudioSnapshotDto,
  type SwitchPersistenceRequest,
  type TestAiConnectionRequest,
  type ThemeBaseScheme,
  type UpsertAiProfileRequest,
  type VisualPreferencesDto,
} from './types';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export const SNAPSHOT_EVENT_NAME = 'studio://snapshot-updated';
export const VU_TELEMETRY_EVENT_NAME = 'studio://vu-telemetry';
export const PREFERENCES_EVENT_NAME = 'studio://preferences-updated';
export const AI_STATUS_EVENT_NAME = 'studio://ai-status-changed';
export const STORAGE_CHANGED_EVENT_NAME = 'studio://storage-changed';
export const NAVIGATE_EVENT_NAME = 'studio://navigate';
export const AUTOMATION_EVENT_NAME = 'studio://automation-event';
export const POWER_EVENT_NAME = 'studio://power-event';
export const OTA_EXIT_BLOCKED_EVENT_NAME = 'studio://ota-exit-blocked';
export const MASCOT_ANCHOR_EVENT_NAME = 'mm3a://mascot-anchor';
export const MASCOT_COMMAND_EVENT_NAME = 'mm3a://mascot-command';
export const MASCOT_STATE_EVENT_NAME = 'mm3a://mascot-state';
export const MASCOT_TRANSITION_PHASE_EVENT_NAME = 'mascot://transition-phase';
export const MASCOT_NEAR_HOME_SLOT_EVENT_NAME = 'mascot://near-home-slot';

const VALID_NAV_SECTIONS = new Set<string>([
  'console',
  'eq_community',
  'light_sleep',
  'firmware',
  'automation',
  'settings',
  'debug',
]);

function isNavSection(value: unknown): value is NavSection {
  return typeof value === 'string' && VALID_NAV_SECTIONS.has(value);
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__ !== 'undefined';
}

export type InitialPlatformOs = 'macos' | 'windows' | 'linux' | 'unknown';

interface NavigatorPlatformSource {
  userAgent?: string;
  userAgentData?: { platform?: string };
}

/**
 * 仅在原生 Tauri 宿主环境下同步推断初始操作系统（普通浏览器与 Headless Chromium 恒返回 `'unknown'`，
 * 避免污染跨视图零跳变几何基线）；仅使用非弃用 `userAgentData.platform` 与 `userAgent`，首份 Rust 快照返回后以宿主真值覆盖。
 */
export function inferInitialPlatformOs(
  nav: NavigatorPlatformSource | undefined = typeof navigator !== 'undefined'
    ? (navigator as NavigatorPlatformSource)
    : undefined,
  tauriRuntime: boolean = isTauriRuntime(),
): InitialPlatformOs {
  if (!tauriRuntime || !nav) {
    return 'unknown';
  }
  const raw = `${nav.userAgentData?.platform ?? ''} ${nav.userAgent ?? ''}`.toLowerCase().trim();
  if (!raw || /\b(?:iphone|ipad|ipod|android)\b/.test(raw)) {
    return 'unknown';
  }
  if (/(?:macos|macintosh|mac os x|darwin|\bmac\b)/.test(raw)) {
    return 'macos';
  }
  if (/(?:windows|win64|win32|\bwin\b)/.test(raw)) {
    return 'windows';
  }
  if (/\blinux\b/.test(raw)) {
    return 'linux';
  }
  return 'unknown';
}

export function normalizeCommandError(err: unknown): CommandError {
  if (isCommandError(err)) {
    return err;
  }
  if (typeof err === 'string' && err.trim().length > 0) {
    try {
      const parsed: unknown = JSON.parse(err);
      if (isCommandError(parsed)) {
        return parsed;
      }
    } catch {
      // 保留原始文本消息。
    }
    return {
      code: 'INTERNAL_ERROR',
      message: err,
      recoverable: true,
    };
  }
  if (err instanceof Error) {
    return {
      code: 'INTERNAL_ERROR',
      message: err.message || 'Unknown IPC error',
      recoverable: true,
    };
  }
  return {
    code: 'INTERNAL_ERROR',
    message: 'Backend IPC command invocation failed',
    recoverable: true,
  };
}

/**
 * MM3A Studio 前端与宿主通信的依赖注入边界：
 * - 生产环境默认使用 `TauriStudioTransport`；
 * - 仅在 `import.meta.env.DEV` 浏览器预览与 Vitest 单元测试中注入 `MockStudioTransport`。
 */
export interface StudioTransport {
  readonly isPreview: boolean;
  subscribeSnapshot(handler: (snapshot: StudioSnapshotDto) => void): Promise<() => void>;
  subscribeVuTelemetry?(handler: (vu: StereoVuTelemetry | null) => void): Promise<() => void>;
  subscribePreferences(handler: (prefs: VisualPreferencesDto) => void): Promise<() => void>;
  subscribeSystemThemeChanged?(handler: (scheme: ThemeBaseScheme) => void): Promise<() => void>;
  subscribeNavigate(handler: (tab: NavSection) => void): Promise<() => void>;
  subscribeAutomation?(handler: (state: AutomationStateDto) => void): Promise<() => void>;
  subscribePowerLifecycle?(handler: (status: PowerLifecycleStatusDto) => void): Promise<() => void>;
  subscribeOtaExitBlocked?(handler: (event: OtaExitBlockedEventDto) => void): Promise<() => void>;
  subscribeMascotAnchor?(handler: (event: MascotAnchorEventDto) => void): Promise<() => void>;
  subscribeMascotCommand?(handler: (event: MascotCommandEventDto) => void): Promise<() => void>;
  subscribeMascotState?(handler: (state: MascotDesktopStateDto) => void): Promise<() => void>;
  subscribeMascotTransitionPhase?(
    handler: (event: MascotTransitionPhaseEventDto) => void,
  ): Promise<() => void>;
  subscribeMascotNearHomeSlot?(
    handler: (event: MascotNearHomeSlotEventDto) => void,
  ): Promise<() => void>;
  subscribeAiStatus?(handler: (status: AiStatusDto) => void): Promise<() => void>;
  subscribeStorageChanged?(handler: (event: StorageChangedEventDto) => void): Promise<() => void>;
  getStudioSnapshot(): Promise<StudioSnapshotDto>;
  setInputSource(inputSource: InputSource): Promise<StudioSnapshotDto>;
  setMasterVolume(volume: number, persist?: boolean): Promise<StudioSnapshotDto>;
  stepMasterVolume(delta: number, unmuteOnUp?: boolean): Promise<StudioSnapshotDto>;
  setMute(muted: boolean): Promise<StudioSnapshotDto>;
  toggleMute(): Promise<StudioSnapshotDto>;
  getSwitchPolicyTable(track?: FirmwareTrack): Promise<SwitchPolicyEntry[]>;
  setSwitchWithPersistence(req: SwitchPersistenceRequest): Promise<StudioSnapshotDto>;
  setLrReverse(reversed: boolean): Promise<StudioSnapshotDto>;
  setAutoSleep(sleep: SleepConfig): Promise<StudioSnapshotDto>;
  setEqPreset(preset: EqPreset): Promise<StudioSnapshotDto>;
  setPeqBand(band: PeqBand): Promise<StudioSnapshotDto>;
  applyPeqBands(bands: PeqBand[], preGainDb: number, persist: boolean): Promise<StudioSnapshotDto>;
  setPreGainDb(preGainDb: number): Promise<StudioSnapshotDto>;
  setLedState(led: LedConfig): Promise<StudioSnapshotDto>;
  setLrBalance(balanceDb: number): Promise<StudioSnapshotDto>;
  setMonoDownmix(enabled: boolean): Promise<StudioSnapshotDto>;
  setBtGameMode(enabled: boolean): Promise<StudioSnapshotDto>;
  setPromptToneMuted(muted: boolean): Promise<StudioSnapshotDto>;
  setBootDefaultInput(bootDefaultSource: InputSource | null): Promise<StudioSnapshotDto>;
  setUsbKeepalive?(enabled: boolean, persist: boolean): Promise<StudioSnapshotDto>;
  setLdacEnabled(enabled: boolean): Promise<StudioSnapshotDto>;
  setMinimizeToTray(enabled: boolean): Promise<VisualPreferencesDto>;
  setVisualPreferences(preferences: VisualPreferencesDto): Promise<VisualPreferencesDto>;
  checkAppUpdate?(includePrereleases?: boolean): Promise<AppUpdateCheckResultDto>;
  installAppUpdate?(autoRestart?: boolean): Promise<AppUpdateInstallResultDto>;
  restartToApplyUpdate?(): Promise<void>;
  getAppUpdatePreferences?(): Promise<AppUpdatePreferencesDto>;
  setAppUpdatePreferences?(preferences: AppUpdatePreferencesDto): Promise<AppUpdatePreferencesDto>;
  openAppUpdateUrl?(url: string): Promise<string>;
  setFirmwareTrackPreview?(track: FirmwareTrack): Promise<StudioSnapshotDto>;
  openMainWindow(): Promise<void>;
  notifyMainWindowReady?(): Promise<void>;
  focusMainWindowTab(tab?: NavSection): Promise<void>;
  hideTrayWindow(): Promise<void>;
  getLinuxUsbPermissionStatus(): Promise<LinuxUsbPermissionStatusDto>;
  installLinuxUdevRules(): Promise<LinuxUsbAuthResultDto>;
  getLiquidGlassCapabilities?(): Promise<LiquidGlassCapabilitiesDto>;
  applyWindowLiquidGlass?(req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto>;
  getSystemColorScheme?(): Promise<ThemeBaseScheme>;

  // AutoEQ 与 Equalizer APO / REW
  solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult>;
  importApoText(text: string): Promise<ApoImportResult>;
  exportApoText(bands: PeqBand[], preGainDb: number): Promise<string>;

  // 水月雨官方社区账号与互动（mm3a-community）
  getCommunitySession(): Promise<CommunitySessionDto>;
  loginCommunity(req: CommunityLoginRequest): Promise<CommunitySessionDto>;
  communitySendEmailCode(region: CommunityRegion, email: string): Promise<void>;
  communityRegister(request: CommunityRegisterRequest): Promise<CommunityRegisterResultDto>;
  openCommunityWeb(region: CommunityRegion): Promise<string>;
  logoutCommunity(): Promise<CommunitySessionDto>;
  listCommunityPresets(
    params?: string | CommunityListParams | null,
  ): Promise<CommunityPresetPageDto>;
  recordCommunityDownload?(presetId: string): Promise<void>;
  toggleCommunityLike(presetId: string): Promise<{ liked: boolean; likes: number }>;
  toggleCommunityFavorite(presetId: string): Promise<CommunityFavoriteResultDto>;
  listCommunityFavorites(): Promise<CommunityPresetRemoteDto[]>;
  listMyCommunityPresets(): Promise<CommunityPresetRemoteDto[]>;
  deleteCommunityPreset(presetId: string): Promise<void>;
  listCommunityTags(): Promise<CommunityTagDto[]>;
  listCommunityComments(presetId: string): Promise<CommunityCommentDto[]>;
  postCommunityComment(presetId: string, content: string): Promise<CommunityCommentDto>;
  fetchCommunityAvatar(avatarPath: string): Promise<string | null>;
  fetchOfficialFrCatalog(): Promise<OfficialFrCatalogDto>;
  fetchReferenceCurvePoints(filePath: string): Promise<FrPointDto[]>;
  publishCommunityPreset(req: PublishPresetRequest): Promise<CommunityPresetRemoteDto>;

  // 安全 BLE FF15 离线构建、刷机与回滚向导
  pickFotFile(title?: string): Promise<string | null>;
  buildOfflinePatchFot(req: BuildPatchFotRequest): Promise<PatchFotInspectDto>;
  inspectFotFile(path: string): Promise<PatchFotInspectDto>;
  runOtaPreflight(fotPath: string): Promise<OtaPreflightDto>;
  startBleFf15Ota(req: StartBleOtaRequest): Promise<OtaStatusDto>;

  // 蓝牙控制、高危 HID 0x05 与免拆机调试台
  btEnterPairing(): Promise<StudioSnapshotDto>;
  btClearPdl(): Promise<StudioSnapshotDto>;
  clearBtPairAndPowerOff(confirmed: boolean): Promise<StudioSnapshotDto>;
  setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<StudioSnapshotDto>;
  readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot>;
  writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot>;
  readDebugRamSnapshot(): Promise<DebugRamSnapshotDto>;
  getDebugAgentArmed?(): Promise<boolean>;
  setDebugAgentArmed?(armed: boolean): Promise<boolean>;

  // 电源生命周期与桌面自动化调度器
  getPowerLifecycleStatus(): Promise<PowerLifecycleStatusDto>;
  getAutomationState(): Promise<AutomationStateDto>;
  syncAutomationConfig(
    hotkeys: HotkeyBinding[],
    sceneRules: AppSceneRule[],
  ): Promise<AutomationStateDto>;
  triggerHotkeyAction(action: HotkeyActionKey): Promise<StudioSnapshotDto>;
  evaluateForegroundApp(
    processName: string,
    audioOutput?: string | null,
  ): Promise<AutomationStateDto>;

  // 原生系统通知单通道（权限查询 / 申请 / 受控派发）
  getNotificationPermission(): Promise<NotificationPermission>;
  requestNotificationPermission(): Promise<NotificationPermission>;
  sendSystemNotification(
    req: SendSystemNotificationRequest,
  ): Promise<NotificationDispatchResultDto>;

  // 独立透明桌面桌宠窗口与托盘悬浮窗停靠联动
  summonDesktopMascot?(anchor?: MascotSpawnAnchorDto | null): Promise<MascotDesktopStateDto>;
  recallDesktopMascot?(): Promise<MascotDesktopStateDto>;
  getDesktopMascotState?(): Promise<MascotDesktopStateDto>;
  setMascotHitRegions?(regions: MascotHitRectDto[]): Promise<void>;
  setMascotDragState?(
    dragging: boolean,
    dropLogicalX?: number | null,
    dropLogicalY?: number | null,
  ): Promise<MascotDesktopStateDto>;
  moveDesktopMascot?(logicalX: number, logicalY: number): Promise<void>;
  setMascotDockPreference?(dockPopover: boolean): Promise<MascotDesktopStateDto>;
  notifyMascotReady?(): Promise<MascotDesktopStateDto>;
  toggleTrayPopoverWindow?(): Promise<boolean>;

  // AI 多模型中心（只读建议与受控配置）
  getAiStatus?(): Promise<AiStatusDto>;
  saveAiConfig?(req: SaveAiConfigRequest): Promise<AiStatusDto>;
  upsertAiProfile?(req: UpsertAiProfileRequest): Promise<AiStatusDto>;
  deleteAiProfile?(profileId: string): Promise<AiStatusDto>;
  duplicateAiProfile?(profileId: string): Promise<AiStatusDto>;
  activateAiProfile?(profileId: string | null, model?: string | null): Promise<AiStatusDto>;
  testAiConnection?(req?: TestAiConnectionRequest | null): Promise<AiConnectionTestResultDto>;
  fetchAiProviderModels?(req: FetchAiModelsRequest): Promise<AiModelDiscoveryResultDto>;
  exportAiProfiles?(): Promise<string>;
  importAiProfiles?(jsonText: string): Promise<AiImportProfilesResultDto>;
  aiMascotInteract?(req: AiMascotRequestDto): Promise<AiMascotReplyDto>;
  aiSuggestPeq?(req: AiPeqRequestDto): Promise<AiPeqSuggestionDto>;
  aiDiagnoseIssue?(req: AiDiagnosticRequestDto): Promise<AiDiagnosticAdviceDto>;

  // 四层分级存储引擎（L2 SQLite WAL + L3 资产目录 + 脱敏整库备份）
  storageListPeqProfiles?(kind?: StoragePeqProfileKind | null): Promise<StoragePeqProfileDto[]>;
  storageUpsertPeqProfile?(profile: StoragePeqProfileDto): Promise<StoragePeqProfileDto>;
  storageDeletePeqProfile?(id: string): Promise<boolean>;
  storageReorderPeqProfiles?(orderedIds: string[]): Promise<void>;
  storageListCustomTargets?(): Promise<StorageCustomTargetCurveDto[]>;
  storageUpsertCustomTarget?(
    curve: StorageCustomTargetCurveDto,
  ): Promise<StorageCustomTargetCurveDto>;
  storageDeleteCustomTarget?(id: string): Promise<boolean>;
  storageListRoomMeasurements?(): Promise<StorageRoomMeasurementDto[]>;
  storageSaveRoomMeasurement?(
    measurement: StorageRoomMeasurementDto,
  ): Promise<StorageRoomMeasurementDto>;
  storageDeleteRoomMeasurement?(id: string): Promise<boolean>;
  storageListCommunityFavorites?(
    region?: CommunityRegion | null,
  ): Promise<StorageCommunityFavoriteEntryDto[]>;
  storageSyncCommunityFavorites?(
    entries: StorageCommunityFavoriteEntryDto[],
    replaceRegion?: CommunityRegion | null,
  ): Promise<StorageCommunityFavoriteEntryDto[]>;
  storageListAiConversations?(scene?: StorageAiScene | null): Promise<StorageAiConversationDto[]>;
  storageGetAiMessages?(conversationId: string): Promise<StorageAiMessageDto[]>;
  storageAppendAiMessage?(
    message: StorageAiMessageDto,
    conversation?: StorageAiConversationDto | null,
  ): Promise<StorageAiMessageDto>;
  storageDeleteAiConversation?(id: string): Promise<boolean>;
  storageGetKvNamespace?(namespace: StorageKvNamespace): Promise<StorageKvEntryDto[]>;
  storageSetKvEntry?(
    key: string,
    namespace: StorageKvNamespace,
    value: unknown | null,
  ): Promise<StorageKvEntryDto | null>;
  storagePutAssetBlob?(
    id: string,
    purpose: StorageBlobPurpose,
    dataUrl: string,
  ): Promise<StorageAssetBlobMetaDto>;
  storageGetAssetBlobDataUrl?(
    purpose: StorageBlobPurpose,
    id?: string | null,
  ): Promise<string | null>;
  storageDeleteAssetBlob?(
    purpose?: StorageBlobPurpose | null,
    id?: string | null,
  ): Promise<boolean>;
  storageExportBundleJson?(): Promise<string>;
  storageImportBundleJson?(
    json: string,
    mode?: StorageImportMode | null,
  ): Promise<StorageImportReportDto>;
  storageGetMaintenanceReport?(): Promise<MaintenanceReportDto>;
  storageRunMaintenanceNow?(aggressiveCacheCleanup?: boolean): Promise<MaintenanceReportDto>;
}

async function invokeChecked<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    throw normalizeCommandError(err);
  }
}

export class TauriStudioTransport implements StudioTransport {
  readonly isPreview = false;

  async subscribeSnapshot(handler: (snapshot: StudioSnapshotDto) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<StudioSnapshotDto>(SNAPSHOT_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribeVuTelemetry(handler: (vu: StereoVuTelemetry | null) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<StereoVuTelemetry | null>(VU_TELEMETRY_EVENT_NAME, (event) => {
      handler(event.payload ?? null);
    });
  }

  async subscribePreferences(handler: (prefs: VisualPreferencesDto) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<VisualPreferencesDto>(PREFERENCES_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribeSystemThemeChanged(
    handler: (scheme: ThemeBaseScheme) => void,
  ): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return getCurrentWindow().onThemeChanged((event) => {
      handler(event.payload === 'light' ? 'light' : 'dark');
    });
  }

  async subscribeNavigate(handler: (tab: NavSection) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<{ tab?: unknown }>(NAVIGATE_EVENT_NAME, (event) => {
      if (isNavSection(event.payload?.tab)) {
        handler(event.payload.tab);
      }
    });
  }

  async subscribeAutomation(handler: (state: AutomationStateDto) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<AutomationStateDto>(AUTOMATION_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribePowerLifecycle(
    handler: (status: PowerLifecycleStatusDto) => void,
  ): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<PowerLifecycleStatusDto>(POWER_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribeOtaExitBlocked(
    handler: (event: OtaExitBlockedEventDto) => void,
  ): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<OtaExitBlockedEventDto>(OTA_EXIT_BLOCKED_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribeMascotAnchor(handler: (event: MascotAnchorEventDto) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<MascotAnchorEventDto>(MASCOT_ANCHOR_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribeMascotCommand(
    handler: (event: MascotCommandEventDto) => void,
  ): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<MascotCommandEventDto>(MASCOT_COMMAND_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribeMascotState(handler: (state: MascotDesktopStateDto) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<MascotDesktopStateDto>(MASCOT_STATE_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribeMascotTransitionPhase(
    handler: (event: MascotTransitionPhaseEventDto) => void,
  ): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<MascotTransitionPhaseEventDto>(MASCOT_TRANSITION_PHASE_EVENT_NAME, (event) => {
      if (event.payload) {
        handler(event.payload);
      }
    });
  }

  async subscribeMascotNearHomeSlot(
    handler: (event: MascotNearHomeSlotEventDto) => void,
  ): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<MascotNearHomeSlotEventDto>(MASCOT_NEAR_HOME_SLOT_EVENT_NAME, (event) => {
      if (event.payload) {
        handler(event.payload);
      }
    });
  }

  async subscribeAiStatus(handler: (status: AiStatusDto) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<AiStatusDto>(AI_STATUS_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribeStorageChanged(
    handler: (event: StorageChangedEventDto) => void,
  ): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<StorageChangedEventDto>(STORAGE_CHANGED_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  getStudioSnapshot(): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('get_studio_snapshot');
  }

  setInputSource(inputSource: InputSource): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_input_source', { inputSource });
  }

  setMasterVolume(volume: number, persist?: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_master_volume', {
      volume,
      ...(persist !== undefined ? { persist } : {}),
    });
  }

  stepMasterVolume(delta: number, unmuteOnUp?: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('step_master_volume', {
      delta,
      ...(unmuteOnUp !== undefined ? { unmuteOnUp } : {}),
    });
  }

  setMute(muted: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_mute', { muted });
  }

  toggleMute(): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('toggle_mute');
  }

  getSwitchPolicyTable(track?: FirmwareTrack): Promise<SwitchPolicyEntry[]> {
    return invokeChecked<SwitchPolicyEntry[]>('get_switch_policy_table', {
      track: track ?? null,
    });
  }

  setSwitchWithPersistence(req: SwitchPersistenceRequest): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_switch_with_persistence', { req });
  }

  setLrReverse(reversed: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_lr_reverse', { reversed });
  }

  setAutoSleep(sleep: SleepConfig): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_auto_sleep', { sleep });
  }

  setEqPreset(preset: EqPreset): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_eq_preset', { preset });
  }

  setPeqBand(band: PeqBand): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_peq_band', { band });
  }

  applyPeqBands(bands: PeqBand[], preGainDb: number, persist: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('apply_peq_bands', { bands, preGainDb, persist });
  }

  setPreGainDb(preGainDb: number): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_pre_gain_db', { preGainDb });
  }

  setLedState(led: LedConfig): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_led_state', { led });
  }

  setLrBalance(balanceDb: number): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_lr_balance', { balanceDb });
  }

  setMonoDownmix(enabled: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_mono_downmix', { enabled });
  }

  setBtGameMode(enabled: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_bt_game_mode', { enabled });
  }

  setPromptToneMuted(muted: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_prompt_tone_muted', { muted });
  }

  setBootDefaultInput(bootDefaultSource: InputSource | null): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_boot_default_input', { bootDefaultSource });
  }

  setUsbKeepalive(enabled: boolean, persist: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_usb_keepalive', { enabled, persist });
  }

  setLdacEnabled(enabled: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_ldac_enabled', { enabled });
  }

  setMinimizeToTray(enabled: boolean): Promise<VisualPreferencesDto> {
    return invokeChecked<VisualPreferencesDto>('set_minimize_to_tray', { enabled });
  }

  setVisualPreferences(preferences: VisualPreferencesDto): Promise<VisualPreferencesDto> {
    return invokeChecked<VisualPreferencesDto>('set_visual_preferences', { preferences });
  }

  checkAppUpdate(includePrereleases?: boolean): Promise<AppUpdateCheckResultDto> {
    return invokeChecked<AppUpdateCheckResultDto>('check_app_update', {
      includePrereleases: includePrereleases ?? null,
    });
  }

  installAppUpdate(autoRestart?: boolean): Promise<AppUpdateInstallResultDto> {
    return invokeChecked<AppUpdateInstallResultDto>('install_app_update', {
      autoRestart: autoRestart ?? false,
    });
  }

  restartToApplyUpdate(): Promise<void> {
    return invokeChecked<void>('restart_to_apply_update');
  }

  getAppUpdatePreferences(): Promise<AppUpdatePreferencesDto> {
    return invokeChecked<AppUpdatePreferencesDto>('get_app_update_preferences');
  }

  setAppUpdatePreferences(preferences: AppUpdatePreferencesDto): Promise<AppUpdatePreferencesDto> {
    return invokeChecked<AppUpdatePreferencesDto>('set_app_update_preferences', { preferences });
  }

  openAppUpdateUrl(url: string): Promise<string> {
    return invokeChecked<string>('open_app_update_url', { url });
  }

  setFirmwareTrackPreview(track: FirmwareTrack): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_firmware_track_preview', { track });
  }

  openMainWindow(): Promise<void> {
    return invokeChecked<void>('open_main_window');
  }

  async notifyMainWindowReady(): Promise<void> {
    await invokeChecked<boolean>('notify_main_window_ready');
  }

  focusMainWindowTab(tab?: NavSection): Promise<void> {
    return invokeChecked<void>('focus_main_window_tab', { tab: tab ?? null });
  }

  hideTrayWindow(): Promise<void> {
    return invokeChecked<void>('hide_tray_window');
  }

  getLinuxUsbPermissionStatus(): Promise<LinuxUsbPermissionStatusDto> {
    return invokeChecked<LinuxUsbPermissionStatusDto>('get_linux_usb_permission_status');
  }

  installLinuxUdevRules(): Promise<LinuxUsbAuthResultDto> {
    return invokeChecked<LinuxUsbAuthResultDto>('install_linux_udev_rules');
  }

  getLiquidGlassCapabilities(): Promise<LiquidGlassCapabilitiesDto> {
    return invokeChecked<LiquidGlassCapabilitiesDto>('get_liquid_glass_capabilities');
  }

  applyWindowLiquidGlass(req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto> {
    return invokeChecked<LiquidGlassCapabilitiesDto>('apply_window_liquid_glass', { req });
  }

  async getSystemColorScheme(): Promise<ThemeBaseScheme> {
    const raw = await invokeChecked<string>('get_system_color_scheme');
    return raw === 'dark' ? 'dark' : 'light';
  }

  solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult> {
    return invokeChecked<AutoEqSolveResult>('solve_autoeq', { req });
  }

  importApoText(text: string): Promise<ApoImportResult> {
    return invokeChecked<ApoImportResult>('import_apo_text', { text });
  }

  exportApoText(bands: PeqBand[], preGainDb: number): Promise<string> {
    return invokeChecked<string>('export_apo_text', { bands, preGainDb });
  }

  getCommunitySession(): Promise<CommunitySessionDto> {
    return invokeChecked<CommunitySessionDto>('get_community_session');
  }

  loginCommunity(req: CommunityLoginRequest): Promise<CommunitySessionDto> {
    return invokeChecked<CommunitySessionDto>('login_community', { req });
  }

  communitySendEmailCode(region: CommunityRegion, email: string): Promise<void> {
    return invokeChecked<void>('community_send_email_code', { region, email });
  }

  communityRegister(request: CommunityRegisterRequest): Promise<CommunityRegisterResultDto> {
    return invokeChecked<CommunityRegisterResultDto>('community_register', { request });
  }

  openCommunityWeb(region: CommunityRegion): Promise<string> {
    return invokeChecked<string>('open_community_web', { region });
  }

  logoutCommunity(): Promise<CommunitySessionDto> {
    return invokeChecked<CommunitySessionDto>('logout_community');
  }

  listCommunityPresets(
    params?: string | CommunityListParams | null,
  ): Promise<CommunityPresetPageDto> {
    const normalized: CommunityListParams =
      typeof params === 'string' ? { query: params } : (params ?? {});
    return invokeChecked<CommunityPresetPageDto>('list_community_presets', {
      query: normalized.query ?? null,
      tagId: normalized.tagId ?? null,
      page: normalized.page ?? null,
      pageSize: normalized.pageSize ?? null,
      sort: normalized.sort ?? null,
      featuredOnly: normalized.featuredOnly ?? null,
    });
  }

  async recordCommunityDownload(presetId: string): Promise<void> {
    await invokeChecked<void>('record_community_download', { presetId });
  }

  toggleCommunityLike(presetId: string): Promise<{ liked: boolean; likes: number }> {
    return invokeChecked<{ liked: boolean; likes: number }>('toggle_community_like', { presetId });
  }

  toggleCommunityFavorite(presetId: string): Promise<CommunityFavoriteResultDto> {
    return invokeChecked<CommunityFavoriteResultDto>('toggle_community_favorite', { presetId });
  }

  listCommunityFavorites(): Promise<CommunityPresetRemoteDto[]> {
    return invokeChecked<CommunityPresetRemoteDto[]>('list_community_favorites');
  }

  listMyCommunityPresets(): Promise<CommunityPresetRemoteDto[]> {
    return invokeChecked<CommunityPresetRemoteDto[]>('list_my_community_presets');
  }

  async deleteCommunityPreset(presetId: string): Promise<void> {
    await invokeChecked<void>('delete_community_preset', { presetId });
  }

  listCommunityTags(): Promise<CommunityTagDto[]> {
    return invokeChecked<CommunityTagDto[]>('list_community_tags');
  }

  listCommunityComments(presetId: string): Promise<CommunityCommentDto[]> {
    return invokeChecked<CommunityCommentDto[]>('list_community_comments', { presetId });
  }

  postCommunityComment(presetId: string, content: string): Promise<CommunityCommentDto> {
    return invokeChecked<CommunityCommentDto>('post_community_comment', { presetId, content });
  }

  fetchCommunityAvatar(avatarPath: string): Promise<string | null> {
    return invokeChecked<string | null>('fetch_community_avatar', { pathOrUrl: avatarPath });
  }

  fetchOfficialFrCatalog(): Promise<OfficialFrCatalogDto> {
    return invokeChecked<OfficialFrCatalogDto>('fetch_official_fr_catalog');
  }

  fetchReferenceCurvePoints(filePath: string): Promise<FrPointDto[]> {
    return invokeChecked<FrPointDto[]>('fetch_reference_curve_points', { filePath });
  }

  publishCommunityPreset(req: PublishPresetRequest): Promise<CommunityPresetRemoteDto> {
    return invokeChecked<CommunityPresetRemoteDto>('publish_community_preset', { req });
  }

  pickFotFile(title?: string): Promise<string | null> {
    return invokeChecked<string | null>('pick_fot_file', { title: title ?? null });
  }

  buildOfflinePatchFot(req: BuildPatchFotRequest): Promise<PatchFotInspectDto> {
    return invokeChecked<PatchFotInspectDto>('build_offline_patch_fot', { req });
  }

  inspectFotFile(path: string): Promise<PatchFotInspectDto> {
    return invokeChecked<PatchFotInspectDto>('inspect_fot_file', { path });
  }

  runOtaPreflight(fotPath: string): Promise<OtaPreflightDto> {
    return invokeChecked<OtaPreflightDto>('run_ota_preflight', { fotPath });
  }

  startBleFf15Ota(req: StartBleOtaRequest): Promise<OtaStatusDto> {
    return invokeChecked<OtaStatusDto>('start_ble_ff15_ota', { req });
  }

  btEnterPairing(): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('bt_enter_pairing');
  }

  btClearPdl(): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('bt_clear_pdl');
  }

  clearBtPairAndPowerOff(confirmed: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('clear_bt_pair_and_power_off', { confirmed });
  }

  setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_multipoint_labs', {
      enabled,
      acknowledgeLabsRisk,
      disableLdacAutomatically,
    });
  }

  readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot> {
    return invokeChecked<I2cRegisterSnapshot>('read_acm_i2c_register', {
      busAddress,
      page,
      reg,
    });
  }

  writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot> {
    return invokeChecked<I2cRegisterSnapshot>('write_acm_i2c_register', {
      busAddress,
      page,
      reg,
      value,
    });
  }

  readDebugRamSnapshot(): Promise<DebugRamSnapshotDto> {
    return invokeChecked<DebugRamSnapshotDto>('read_debug_ram_snapshot');
  }

  getDebugAgentArmed(): Promise<boolean> {
    return invokeChecked<boolean>('get_debug_agent_armed');
  }

  setDebugAgentArmed(armed: boolean): Promise<boolean> {
    return invokeChecked<boolean>('set_debug_agent_armed', { armed });
  }

  getPowerLifecycleStatus(): Promise<PowerLifecycleStatusDto> {
    return invokeChecked<PowerLifecycleStatusDto>('get_power_lifecycle_status');
  }

  getAutomationState(): Promise<AutomationStateDto> {
    return invokeChecked<AutomationStateDto>('get_automation_state');
  }

  syncAutomationConfig(
    hotkeys: HotkeyBinding[],
    sceneRules: AppSceneRule[],
  ): Promise<AutomationStateDto> {
    return invokeChecked<AutomationStateDto>('sync_automation_config', {
      req: { hotkeys, sceneRules },
    });
  }

  triggerHotkeyAction(action: HotkeyActionKey): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('trigger_hotkey_action', { action });
  }

  evaluateForegroundApp(
    processName: string,
    audioOutput?: string | null,
  ): Promise<AutomationStateDto> {
    return invokeChecked<AutomationStateDto>('evaluate_foreground_app', {
      req: { processName, audioOutput: audioOutput ?? null },
    });
  }

  getNotificationPermission(): Promise<NotificationPermission> {
    return invokeChecked<NotificationPermission>('get_notification_permission');
  }

  requestNotificationPermission(): Promise<NotificationPermission> {
    return invokeChecked<NotificationPermission>('request_notification_permission');
  }

  sendSystemNotification(
    req: SendSystemNotificationRequest,
  ): Promise<NotificationDispatchResultDto> {
    return invokeChecked<NotificationDispatchResultDto>('send_system_notification', { req });
  }

  summonDesktopMascot(anchor?: MascotSpawnAnchorDto | null): Promise<MascotDesktopStateDto> {
    return invokeChecked<MascotDesktopStateDto>('summon_desktop_mascot', {
      anchor: anchor ?? null,
    });
  }

  recallDesktopMascot(): Promise<MascotDesktopStateDto> {
    return invokeChecked<MascotDesktopStateDto>('recall_desktop_mascot');
  }

  getDesktopMascotState(): Promise<MascotDesktopStateDto> {
    return invokeChecked<MascotDesktopStateDto>('get_desktop_mascot_state');
  }

  setMascotHitRegions(regions: MascotHitRectDto[]): Promise<void> {
    return invokeChecked<void>('set_mascot_hit_regions', { regions });
  }

  setMascotDragState(
    dragging: boolean,
    dropLogicalX?: number | null,
    dropLogicalY?: number | null,
  ): Promise<MascotDesktopStateDto> {
    return invokeChecked<MascotDesktopStateDto>('set_mascot_drag_state', {
      dragging,
      dropLogicalX: dropLogicalX ?? null,
      dropLogicalY: dropLogicalY ?? null,
    });
  }

  moveDesktopMascot(logicalX: number, logicalY: number): Promise<void> {
    return invokeChecked<void>('move_desktop_mascot', { logicalX, logicalY });
  }

  setMascotDockPreference(dockPopover: boolean): Promise<MascotDesktopStateDto> {
    return invokeChecked<MascotDesktopStateDto>('set_mascot_dock_preference', { dockPopover });
  }

  notifyMascotReady(): Promise<MascotDesktopStateDto> {
    return invokeChecked<MascotDesktopStateDto>('notify_mascot_ready');
  }

  toggleTrayPopoverWindow(): Promise<boolean> {
    return invokeChecked<boolean>('toggle_tray_popover_window');
  }

  getAiStatus(): Promise<AiStatusDto> {
    return invokeChecked<AiStatusDto>('get_ai_status');
  }

  saveAiConfig(req: SaveAiConfigRequest): Promise<AiStatusDto> {
    return invokeChecked<AiStatusDto>('save_ai_config', { req });
  }

  upsertAiProfile(req: UpsertAiProfileRequest): Promise<AiStatusDto> {
    return invokeChecked<AiStatusDto>('upsert_ai_profile', { req });
  }

  deleteAiProfile(profileId: string): Promise<AiStatusDto> {
    return invokeChecked<AiStatusDto>('delete_ai_profile', { profileId });
  }

  duplicateAiProfile(profileId: string): Promise<AiStatusDto> {
    return invokeChecked<AiStatusDto>('duplicate_ai_profile', { profileId });
  }

  activateAiProfile(profileId: string | null, model?: string | null): Promise<AiStatusDto> {
    return invokeChecked<AiStatusDto>('activate_ai_profile', {
      profileId: profileId ?? null,
      model: model ?? null,
    });
  }

  testAiConnection(req?: TestAiConnectionRequest | null): Promise<AiConnectionTestResultDto> {
    return invokeChecked<AiConnectionTestResultDto>('test_ai_connection', {
      req: req ?? null,
    });
  }

  fetchAiProviderModels(req: FetchAiModelsRequest): Promise<AiModelDiscoveryResultDto> {
    return invokeChecked<AiModelDiscoveryResultDto>('fetch_ai_provider_models', { req });
  }

  exportAiProfiles(): Promise<string> {
    return invokeChecked<string>('export_ai_profiles');
  }

  importAiProfiles(jsonText: string): Promise<AiImportProfilesResultDto> {
    return invokeChecked<AiImportProfilesResultDto>('import_ai_profiles', { jsonText });
  }

  aiMascotInteract(req: AiMascotRequestDto): Promise<AiMascotReplyDto> {
    return invokeChecked<AiMascotReplyDto>('ai_mascot_interact', { req });
  }

  aiSuggestPeq(req: AiPeqRequestDto): Promise<AiPeqSuggestionDto> {
    return invokeChecked<AiPeqSuggestionDto>('ai_suggest_peq', { req });
  }

  aiDiagnoseIssue(req: AiDiagnosticRequestDto): Promise<AiDiagnosticAdviceDto> {
    return invokeChecked<AiDiagnosticAdviceDto>('ai_diagnose_issue', { req });
  }

  storageListPeqProfiles(kind?: StoragePeqProfileKind | null): Promise<StoragePeqProfileDto[]> {
    return invokeChecked<StoragePeqProfileDto[]>('storage_list_peq_profiles', {
      kind: kind ?? null,
    });
  }

  storageUpsertPeqProfile(profile: StoragePeqProfileDto): Promise<StoragePeqProfileDto> {
    return invokeChecked<StoragePeqProfileDto>('storage_upsert_peq_profile', { profile });
  }

  storageDeletePeqProfile(id: string): Promise<boolean> {
    return invokeChecked<boolean>('storage_delete_peq_profile', { id });
  }

  storageReorderPeqProfiles(orderedIds: string[]): Promise<void> {
    return invokeChecked<void>('storage_reorder_peq_profiles', { orderedIds });
  }

  storageListCustomTargets(): Promise<StorageCustomTargetCurveDto[]> {
    return invokeChecked<StorageCustomTargetCurveDto[]>('storage_list_custom_targets');
  }

  storageUpsertCustomTarget(
    curve: StorageCustomTargetCurveDto,
  ): Promise<StorageCustomTargetCurveDto> {
    return invokeChecked<StorageCustomTargetCurveDto>('storage_upsert_custom_target', { curve });
  }

  storageDeleteCustomTarget(id: string): Promise<boolean> {
    return invokeChecked<boolean>('storage_delete_custom_target', { id });
  }

  storageListRoomMeasurements(): Promise<StorageRoomMeasurementDto[]> {
    return invokeChecked<StorageRoomMeasurementDto[]>('storage_list_room_measurements');
  }

  storageSaveRoomMeasurement(
    measurement: StorageRoomMeasurementDto,
  ): Promise<StorageRoomMeasurementDto> {
    return invokeChecked<StorageRoomMeasurementDto>('storage_save_room_measurement', {
      measurement,
    });
  }

  storageDeleteRoomMeasurement(id: string): Promise<boolean> {
    return invokeChecked<boolean>('storage_delete_room_measurement', { id });
  }

  storageListCommunityFavorites(
    region?: CommunityRegion | null,
  ): Promise<StorageCommunityFavoriteEntryDto[]> {
    return invokeChecked<StorageCommunityFavoriteEntryDto[]>('storage_list_community_favorites', {
      region: region ?? null,
    });
  }

  storageSyncCommunityFavorites(
    entries: StorageCommunityFavoriteEntryDto[],
    replaceRegion?: CommunityRegion | null,
  ): Promise<StorageCommunityFavoriteEntryDto[]> {
    return invokeChecked<StorageCommunityFavoriteEntryDto[]>('storage_sync_community_favorites', {
      entries,
      replaceRegion: replaceRegion ?? null,
    });
  }

  storageListAiConversations(scene?: StorageAiScene | null): Promise<StorageAiConversationDto[]> {
    return invokeChecked<StorageAiConversationDto[]>('storage_list_ai_conversations', {
      scene: scene ?? null,
    });
  }

  storageGetAiMessages(conversationId: string): Promise<StorageAiMessageDto[]> {
    return invokeChecked<StorageAiMessageDto[]>('storage_get_ai_messages', { conversationId });
  }

  storageAppendAiMessage(
    message: StorageAiMessageDto,
    conversation?: StorageAiConversationDto | null,
  ): Promise<StorageAiMessageDto> {
    return invokeChecked<StorageAiMessageDto>('storage_append_ai_message', {
      message,
      conversation: conversation ?? null,
    });
  }

  storageDeleteAiConversation(id: string): Promise<boolean> {
    return invokeChecked<boolean>('storage_delete_ai_conversation', { id });
  }

  storageGetKvNamespace(namespace: StorageKvNamespace): Promise<StorageKvEntryDto[]> {
    return invokeChecked<StorageKvEntryDto[]>('storage_get_kv_namespace', { namespace });
  }

  storageSetKvEntry(
    key: string,
    namespace: StorageKvNamespace,
    value: unknown | null,
  ): Promise<StorageKvEntryDto | null> {
    return invokeChecked<StorageKvEntryDto | null>('storage_set_kv_entry', {
      key,
      namespace,
      value,
    });
  }

  storagePutAssetBlob(
    id: string,
    purpose: StorageBlobPurpose,
    dataUrl: string,
  ): Promise<StorageAssetBlobMetaDto> {
    return invokeChecked<StorageAssetBlobMetaDto>('storage_put_asset_blob', {
      id,
      purpose,
      dataUrl,
    });
  }

  storageGetAssetBlobDataUrl(
    purpose: StorageBlobPurpose,
    id?: string | null,
  ): Promise<string | null> {
    return invokeChecked<string | null>('storage_get_asset_blob_data_url', {
      purpose,
      id: id ?? null,
    });
  }

  storageDeleteAssetBlob(
    purpose?: StorageBlobPurpose | null,
    id?: string | null,
  ): Promise<boolean> {
    return invokeChecked<boolean>('storage_delete_asset_blob', {
      purpose: purpose ?? null,
      id: id ?? null,
    });
  }

  storageExportBundleJson(): Promise<string> {
    return invokeChecked<string>('storage_export_bundle_json');
  }

  storageImportBundleJson(
    json: string,
    mode?: StorageImportMode | null,
  ): Promise<StorageImportReportDto> {
    return invokeChecked<StorageImportReportDto>('storage_import_bundle_json', {
      json,
      mode: mode ?? null,
    });
  }

  storageGetMaintenanceReport(): Promise<MaintenanceReportDto> {
    return invokeChecked<MaintenanceReportDto>('storage_get_maintenance_report');
  }

  storageRunMaintenanceNow(aggressiveCacheCleanup?: boolean): Promise<MaintenanceReportDto> {
    return invokeChecked<MaintenanceReportDto>('storage_run_maintenance_now', {
      aggressiveCacheCleanup: aggressiveCacheCleanup ?? true,
    });
  }
}

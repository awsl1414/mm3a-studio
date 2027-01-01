import type {
  MascotNearHomeSlotEventDto,
  MascotTransitionPhaseEventDto,
} from '../mascot-pet-machine';
import { type SwitchPolicyEntry, switchPolicyTableForTrack } from '../switch-policy';
import {
  AI_STATUS_EVENT_NAME,
  AUTOMATION_EVENT_NAME,
  NAVIGATE_EVENT_NAME,
  normalizeCommandError,
  OTA_EXIT_BLOCKED_EVENT_NAME,
  POWER_EVENT_NAME,
  PREFERENCES_EVENT_NAME,
  SNAPSHOT_EVENT_NAME,
  STORAGE_CHANGED_EVENT_NAME,
  type StudioTransport,
} from '../transport';
import type {
  AiConnectionTestResultDto,
  AiDiagnosticAdviceDto,
  AiDiagnosticRequestDto,
  AiImportProfilesResultDto,
  AiMascotReplyDto,
  AiMascotRequestDto,
  AiModelDiscoveryResultDto,
  AiPeqRequestDto,
  AiPeqSuggestionDto,
  AiStatusDto,
  ApoImportResult,
  AppSceneRule,
  AppUpdateCheckResultDto,
  AppUpdateInstallResultDto,
  AppUpdatePreferencesDto,
  AutoEqSolveRequest,
  AutoEqSolveResult,
  AutomationStateDto,
  BuildPatchFotRequest,
  CommandError,
  CommunityCommentDto,
  CommunityFavoriteResultDto,
  CommunityListParams,
  CommunityLoginRequest,
  CommunityPresetPageDto,
  CommunityPresetRemoteDto,
  CommunityRegion,
  CommunityRegisterRequest,
  CommunityRegisterResultDto,
  CommunitySessionDto,
  CommunityTagDto,
  DebugRamSnapshotDto,
  EqPreset,
  FetchAiModelsRequest,
  FirmwareTrack,
  FrPointDto,
  HotkeyActionKey,
  HotkeyBinding,
  I2cRegisterSnapshot,
  InputSource,
  LedConfig,
  LinuxUsbAuthResultDto,
  LinuxUsbPermissionStatusDto,
  LiquidGlassApplyRequest,
  LiquidGlassCapabilitiesDto,
  MaintenanceReportDto,
  MascotAnchorEventDto,
  MascotCommandEventDto,
  MascotDesktopStateDto,
  MascotHitRectDto,
  MascotSpawnAnchorDto,
  NavSection,
  NotificationDispatchResultDto,
  NotificationPermission,
  OfficialFirmwareCacheStatusDto,
  OfficialFrCatalogDto,
  OtaExitBlockedEventDto,
  OtaPreflightDto,
  OtaStatusDto,
  PatchFotInspectDto,
  PeqBand,
  PowerLifecycleStatusDto,
  PreparedOfficialFirmwareDto,
  PrepareOfficialFirmwareRequest,
  PublishPresetRequest,
  SaveAiConfigRequest,
  SendSystemNotificationRequest,
  SleepConfig,
  StartBleOtaRequest,
  StorageAiConversationDto,
  StorageAiMessageDto,
  StorageAiScene,
  StorageAssetBlobMetaDto,
  StorageBlobPurpose,
  StorageChangedEventDto,
  StorageCommunityFavoriteEntryDto,
  StorageCustomTargetCurveDto,
  StorageImportMode,
  StorageImportReportDto,
  StorageKvEntryDto,
  StorageKvNamespace,
  StoragePeqProfileDto,
  StoragePeqProfileKind,
  StorageRoomMeasurementDto,
  StudioSnapshotDto,
  SwitchPersistenceRequest,
  TestAiConnectionRequest,
  ThemeBaseScheme,
  UpsertAiProfileRequest,
  VisualPreferencesDto,
} from '../types';
import { DevBridgeClient } from './dev-bridge-client';
import { redactValue } from './redact';
import { parseDevQuery } from './scenarios';

import {
  extractSnapshotRevision,
  nowMs,
  type TraceEntry,
  type TraceQueryOptions,
} from './tracing-helpers';

export type { TraceEntry, TraceQueryOptions };
export const DEFAULT_TRACE_BUFFER_SIZE = 300;

export interface TracingTransportOptions {
  maxEntries?: number;
  latencyMs?: number;
  bridge?: DevBridgeClient;
}

/**
 * 开发态传输追踪与故障注入装饰器，可透明包装 `TauriStudioTransport` 与 `MockStudioTransport`。
 * 每次 IPC 调用与宿主事件接收均经脱敏后写入有界环形缓冲，并按需静默批量上报至 `/__mm3a_dev/ingest`。
 */
export class TracingStudioTransport implements StudioTransport {
  readonly isPreview: boolean;
  private readonly inner: StudioTransport;
  private readonly maxEntries: number;
  private readonly bridge: DevBridgeClient;
  private entries: TraceEntry[] = [];
  private nextSeq = 1;
  private latencyMs = 0;
  private injectedErrors: Array<{ method: string; error: CommandError }> = [];
  private lastKnownRevision: number | undefined;

  constructor(inner: StudioTransport, options?: TracingTransportOptions) {
    this.inner = inner;
    this.isPreview = inner.isPreview;
    this.maxEntries = Math.max(1, options?.maxEntries ?? DEFAULT_TRACE_BUFFER_SIZE);
    this.bridge = options?.bridge ?? new DevBridgeClient();
    if (options?.latencyMs !== undefined) {
      this.setLatency(options.latencyMs);
    }
  }

  getInnerTransport(): StudioTransport {
    return this.inner;
  }

  getBridgeClient(): DevBridgeClient {
    return this.bridge;
  }

  setLatency(ms: number): void {
    this.latencyMs = Number.isFinite(ms) ? Math.max(0, Math.floor(ms)) : 0;
  }

  getLatency(): number {
    return this.latencyMs;
  }

  injectError(method: string, error: CommandError): void {
    this.injectedErrors.push({ method, error: structuredClone(error) });
  }

  clearInjectedErrors(): void {
    this.injectedErrors = [];
  }

  getTrace(options?: TraceQueryOptions): TraceEntry[] {
    let filtered = this.entries;
    if (options?.kind) {
      filtered = filtered.filter((entry) => entry.kind === options.kind);
    }
    if (options?.method) {
      const target = options.method;
      filtered = filtered.filter((entry) => entry.method === target);
    }
    if (options?.onlyErrors) {
      filtered = filtered.filter((entry) => !entry.ok);
    }
    if (options?.limit !== undefined && options.limit >= 0) {
      const limit = Math.floor(options.limit);
      filtered = limit === 0 ? [] : filtered.slice(-limit);
    }
    return filtered.map((entry) => structuredClone(entry));
  }

  clearTrace(): void {
    this.entries = [];
  }

  dispose(): void {
    this.bridge.dispose();
    const maybeDisposable = this.inner as { dispose?: () => void };
    if (typeof maybeDisposable.dispose === 'function') {
      maybeDisposable.dispose();
    }
  }

  private pushEntry(entry: Omit<TraceEntry, 'seq'>): void {
    const fullEntry: TraceEntry = {
      seq: this.nextSeq++,
      ...entry,
    };
    if (this.entries.length >= this.maxEntries) {
      this.entries.shift();
    }
    this.entries.push(fullEntry);
    this.bridge.enqueue({
      kind: fullEntry.kind,
      timestamp: fullEntry.timestamp,
      data: fullEntry,
    });
  }

  private consumeInjectedError(method: string): CommandError | null {
    const exactIdx = this.injectedErrors.findIndex((item) => item.method === method);
    const matchIdx =
      exactIdx >= 0 ? exactIdx : this.injectedErrors.findIndex((item) => item.method === '*');
    if (matchIdx < 0) return null;
    const [matched] = this.injectedErrors.splice(matchIdx, 1);
    return structuredClone(matched.error);
  }

  private async traceCall<T>(
    method: string,
    rawArgs: unknown[],
    executor: () => Promise<T>,
  ): Promise<T> {
    const startedAt = nowMs();
    const timestamp = new Date().toISOString();
    const revisionBefore = this.lastKnownRevision;
    const redactedArgs = redactValue(rawArgs);

    try {
      if (this.latencyMs > 0) {
        await new Promise<void>((resolve) => {
          setTimeout(resolve, this.latencyMs);
        });
      }

      const injected = this.consumeInjectedError(method);
      if (injected) {
        throw injected;
      }

      const result = await executor();
      const returnedRevision = extractSnapshotRevision(result);
      if (returnedRevision !== undefined) {
        this.lastKnownRevision = returnedRevision;
      }

      this.pushEntry({
        kind: 'ipc',
        timestamp,
        method,
        args: redactedArgs,
        durationMs: Math.round((nowMs() - startedAt) * 100) / 100,
        ok: true,
        ...(revisionBefore !== undefined ? { snapshotRevisionBefore: revisionBefore } : {}),
        ...(this.lastKnownRevision !== undefined
          ? { snapshotRevisionAfter: this.lastKnownRevision }
          : {}),
      });

      return result;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      const errorReason =
        typeof normalized.details?.reason === 'string' ? normalized.details.reason : undefined;
      this.pushEntry({
        kind: 'ipc',
        timestamp,
        method,
        args: redactedArgs,
        durationMs: Math.round((nowMs() - startedAt) * 100) / 100,
        ok: false,
        errorCode: normalized.code,
        ...(errorReason ? { errorReason } : {}),
        ...(revisionBefore !== undefined ? { snapshotRevisionBefore: revisionBefore } : {}),
        ...(this.lastKnownRevision !== undefined
          ? { snapshotRevisionAfter: this.lastKnownRevision }
          : {}),
      });
      throw err;
    }
  }

  async subscribeSnapshot(handler: (snapshot: StudioSnapshotDto) => void): Promise<() => void> {
    return this.inner.subscribeSnapshot((snapshot) => {
      const revisionBefore = this.lastKnownRevision;
      this.lastKnownRevision = snapshot.revision;
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: SNAPSHOT_EVENT_NAME,
        args: redactValue({
          revision: snapshot.revision,
          connected: snapshot.connected,
          firmwareTrack: snapshot.firmwareTrack,
          inputSource: snapshot.inputSource,
          otaPhase: snapshot.ota.phase,
        }),
        durationMs: 0,
        ok: true,
        ...(revisionBefore !== undefined ? { snapshotRevisionBefore: revisionBefore } : {}),
        snapshotRevisionAfter: snapshot.revision,
      });
      handler(snapshot);
    });
  }

  async subscribePreferences(handler: (prefs: VisualPreferencesDto) => void): Promise<() => void> {
    return this.inner.subscribePreferences((prefs) => {
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: PREFERENCES_EVENT_NAME,
        args: redactValue(prefs),
        durationMs: 0,
        ok: true,
      });
      handler(prefs);
    });
  }

  async subscribeSystemThemeChanged(
    handler: (scheme: ThemeBaseScheme) => void,
  ): Promise<() => void> {
    if (!this.inner.subscribeSystemThemeChanged) {
      return () => undefined;
    }
    return this.inner.subscribeSystemThemeChanged((scheme) => {
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: 'tauri://theme-changed',
        args: redactValue({ scheme }),
        durationMs: 0,
        ok: true,
      });
      handler(scheme);
    });
  }

  async subscribeNavigate(handler: (tab: NavSection) => void): Promise<() => void> {
    return this.inner.subscribeNavigate((tab) => {
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: NAVIGATE_EVENT_NAME,
        args: redactValue({ tab }),
        durationMs: 0,
        ok: true,
      });
      handler(tab);
    });
  }

  async subscribeAutomation(handler: (state: AutomationStateDto) => void): Promise<() => void> {
    if (!this.inner.subscribeAutomation) {
      return () => undefined;
    }
    return this.inner.subscribeAutomation((state) => {
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: AUTOMATION_EVENT_NAME,
        args: redactValue({
          registeredHotkeyCount: state.status.registeredHotkeyCount,
          activeSceneRuleId: state.status.activeSceneRuleId,
        }),
        durationMs: 0,
        ok: true,
      });
      handler(state);
    });
  }

  async subscribePowerLifecycle(
    handler: (status: PowerLifecycleStatusDto) => void,
  ): Promise<() => void> {
    if (!this.inner.subscribePowerLifecycle) {
      return () => undefined;
    }
    return this.inner.subscribePowerLifecycle((status) => {
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: POWER_EVENT_NAME,
        args: redactValue({
          backend: status.backend,
          isSuspended: status.isSuspended,
          lastEvent: status.lastEvent,
        }),
        durationMs: 0,
        ok: true,
      });
      handler(status);
    });
  }

  async subscribeStorageChanged(
    handler: (event: StorageChangedEventDto) => void,
  ): Promise<() => void> {
    if (!this.inner.subscribeStorageChanged) {
      return () => undefined;
    }
    return this.inner.subscribeStorageChanged((event) => {
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: STORAGE_CHANGED_EVENT_NAME,
        args: redactValue(event),
        durationMs: 0,
        ok: true,
      });
      handler(event);
    });
  }

  async subscribeOtaExitBlocked(
    handler: (event: OtaExitBlockedEventDto) => void,
  ): Promise<() => void> {
    if (!this.inner.subscribeOtaExitBlocked) {
      return () => undefined;
    }
    return this.inner.subscribeOtaExitBlocked((event) => {
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: OTA_EXIT_BLOCKED_EVENT_NAME,
        args: redactValue(event),
        durationMs: 0,
        ok: true,
      });
      handler(event);
    });
  }

  getStudioSnapshot(): Promise<StudioSnapshotDto> {
    return this.traceCall('getStudioSnapshot', [], () => this.inner.getStudioSnapshot());
  }

  setInputSource(inputSource: InputSource): Promise<StudioSnapshotDto> {
    return this.traceCall('setInputSource', [inputSource], () =>
      this.inner.setInputSource(inputSource),
    );
  }

  setMasterVolume(volume: number, persist?: boolean): Promise<StudioSnapshotDto> {
    const args = persist !== undefined ? [volume, persist] : [volume];
    return this.traceCall('setMasterVolume', args, () =>
      this.inner.setMasterVolume(volume, persist),
    );
  }

  stepMasterVolume(delta: number, unmuteOnUp?: boolean): Promise<StudioSnapshotDto> {
    const args = unmuteOnUp !== undefined ? [delta, unmuteOnUp] : [delta];
    return this.traceCall('stepMasterVolume', args, () =>
      this.inner.stepMasterVolume(delta, unmuteOnUp),
    );
  }

  setMute(muted: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('setMute', [muted], () => this.inner.setMute(muted));
  }

  toggleMute(): Promise<StudioSnapshotDto> {
    return this.traceCall('toggleMute', [], () => this.inner.toggleMute());
  }

  getSwitchPolicyTable(track?: FirmwareTrack): Promise<SwitchPolicyEntry[]> {
    return this.traceCall('getSwitchPolicyTable', [track ?? null], async () => {
      if (this.inner.getSwitchPolicyTable) {
        return this.inner.getSwitchPolicyTable(track);
      }
      return switchPolicyTableForTrack(track ?? 'V2Full');
    });
  }

  setSwitchWithPersistence(req: SwitchPersistenceRequest): Promise<StudioSnapshotDto> {
    return this.traceCall('setSwitchWithPersistence', [req], () =>
      this.inner.setSwitchWithPersistence(req),
    );
  }

  setLrReverse(reversed: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('setLrReverse', [reversed], () => this.inner.setLrReverse(reversed));
  }

  setAutoSleep(sleep: SleepConfig): Promise<StudioSnapshotDto> {
    return this.traceCall('setAutoSleep', [sleep], () => this.inner.setAutoSleep(sleep));
  }

  setEqPreset(preset: EqPreset): Promise<StudioSnapshotDto> {
    return this.traceCall('setEqPreset', [preset], () => this.inner.setEqPreset(preset));
  }

  setPeqBand(band: PeqBand): Promise<StudioSnapshotDto> {
    return this.traceCall('setPeqBand', [band], () => this.inner.setPeqBand(band));
  }

  applyPeqBands(bands: PeqBand[], preGainDb: number, persist: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('applyPeqBands', [bands, preGainDb, persist], () =>
      this.inner.applyPeqBands(bands, preGainDb, persist),
    );
  }

  setPreGainDb(preGainDb: number): Promise<StudioSnapshotDto> {
    return this.traceCall('setPreGainDb', [preGainDb], () => this.inner.setPreGainDb(preGainDb));
  }

  setLedState(led: LedConfig): Promise<StudioSnapshotDto> {
    return this.traceCall('setLedState', [led], () => this.inner.setLedState(led));
  }

  setLrBalance(balanceDb: number): Promise<StudioSnapshotDto> {
    return this.traceCall('setLrBalance', [balanceDb], () => this.inner.setLrBalance(balanceDb));
  }

  setMonoDownmix(enabled: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('setMonoDownmix', [enabled], () => this.inner.setMonoDownmix(enabled));
  }

  setBtGameMode(enabled: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('setBtGameMode', [enabled], () => this.inner.setBtGameMode(enabled));
  }

  setPromptToneMuted(muted: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('setPromptToneMuted', [muted], () =>
      this.inner.setPromptToneMuted(muted),
    );
  }

  setBootDefaultInput(bootDefaultSource: InputSource | null): Promise<StudioSnapshotDto> {
    return this.traceCall('setBootDefaultInput', [bootDefaultSource], () =>
      this.inner.setBootDefaultInput(bootDefaultSource),
    );
  }

  setUsbKeepalive(enabled: boolean, persist: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('setUsbKeepalive', [enabled, persist], async () => {
      if (!this.inner.setUsbKeepalive) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'setUsbKeepalive is unavailable on this transport',
          recoverable: true,
        } satisfies CommandError;
      }
      return this.inner.setUsbKeepalive(enabled, persist);
    });
  }

  setLdacEnabled(enabled: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('setLdacEnabled', [enabled], () => this.inner.setLdacEnabled(enabled));
  }

  setMinimizeToTray(enabled: boolean): Promise<VisualPreferencesDto> {
    return this.traceCall('setMinimizeToTray', [enabled], () =>
      this.inner.setMinimizeToTray(enabled),
    );
  }

  setVisualPreferences(preferences: VisualPreferencesDto): Promise<VisualPreferencesDto> {
    return this.traceCall('setVisualPreferences', [preferences], () =>
      this.inner.setVisualPreferences(preferences),
    );
  }

  checkAppUpdate(includePrereleases?: boolean): Promise<AppUpdateCheckResultDto> {
    return this.traceCall('checkAppUpdate', [includePrereleases], async () => {
      if (!this.inner.checkAppUpdate) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'checkAppUpdate is unavailable on this transport',
          recoverable: true,
          details: { reason: 'app_update_unavailable' },
        } satisfies CommandError;
      }
      return this.inner.checkAppUpdate(includePrereleases);
    });
  }

  installAppUpdate(autoRestart?: boolean): Promise<AppUpdateInstallResultDto> {
    return this.traceCall('installAppUpdate', [autoRestart], async () => {
      if (!this.inner.installAppUpdate) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'installAppUpdate is unavailable on this transport',
          recoverable: true,
          details: { reason: 'app_update_unavailable' },
        } satisfies CommandError;
      }
      return this.inner.installAppUpdate(autoRestart);
    });
  }

  restartToApplyUpdate(): Promise<void> {
    return this.traceCall('restartToApplyUpdate', [], async () => {
      if (!this.inner.restartToApplyUpdate) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'restartToApplyUpdate is unavailable on this transport',
          recoverable: true,
          details: { reason: 'app_update_not_ready' },
        } satisfies CommandError;
      }
      return this.inner.restartToApplyUpdate();
    });
  }

  getAppUpdatePreferences(): Promise<AppUpdatePreferencesDto> {
    return this.traceCall('getAppUpdatePreferences', [], async () => {
      if (!this.inner.getAppUpdatePreferences) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'getAppUpdatePreferences is unavailable on this transport',
          recoverable: true,
          details: { reason: 'app_update_unavailable' },
        } satisfies CommandError;
      }
      return this.inner.getAppUpdatePreferences();
    });
  }

  setAppUpdatePreferences(preferences: AppUpdatePreferencesDto): Promise<AppUpdatePreferencesDto> {
    return this.traceCall('setAppUpdatePreferences', [preferences], async () => {
      if (!this.inner.setAppUpdatePreferences) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'setAppUpdatePreferences is unavailable on this transport',
          recoverable: true,
          details: { reason: 'app_update_unavailable' },
        } satisfies CommandError;
      }
      return this.inner.setAppUpdatePreferences(preferences);
    });
  }

  openAppUpdateUrl(url: string): Promise<string> {
    return this.traceCall('openAppUpdateUrl', [url], async () => {
      if (!this.inner.openAppUpdateUrl) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'openAppUpdateUrl is unavailable on this transport',
          recoverable: true,
          details: { reason: 'app_update_unavailable' },
        } satisfies CommandError;
      }
      return this.inner.openAppUpdateUrl(url);
    });
  }

  setFirmwareTrackPreview(track: FirmwareTrack): Promise<StudioSnapshotDto> {
    return this.traceCall('setFirmwareTrackPreview', [track], async () => {
      if (!this.inner.setFirmwareTrackPreview) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'setFirmwareTrackPreview is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'firmware_track_preview' },
        } satisfies CommandError;
      }
      return this.inner.setFirmwareTrackPreview(track);
    });
  }

  openMainWindow(): Promise<void> {
    return this.traceCall('openMainWindow', [], () => this.inner.openMainWindow());
  }

  notifyMainWindowReady(): Promise<void> {
    return this.traceCall('notifyMainWindowReady', [], async () => {
      if (this.inner.notifyMainWindowReady) {
        await this.inner.notifyMainWindowReady();
      }
    });
  }

  focusMainWindowTab(tab?: NavSection): Promise<void> {
    return this.traceCall('focusMainWindowTab', [tab ?? null], () =>
      this.inner.focusMainWindowTab(tab),
    );
  }

  hideTrayWindow(): Promise<void> {
    return this.traceCall('hideTrayWindow', [], () => this.inner.hideTrayWindow());
  }

  getLinuxUsbPermissionStatus(): Promise<LinuxUsbPermissionStatusDto> {
    return this.traceCall('getLinuxUsbPermissionStatus', [], () =>
      this.inner.getLinuxUsbPermissionStatus(),
    );
  }

  installLinuxUdevRules(): Promise<LinuxUsbAuthResultDto> {
    return this.traceCall('installLinuxUdevRules', [], () => this.inner.installLinuxUdevRules());
  }

  getLiquidGlassCapabilities(): Promise<LiquidGlassCapabilitiesDto> {
    return this.traceCall('getLiquidGlassCapabilities', [], async () => {
      if (!this.inner.getLiquidGlassCapabilities) {
        return {
          nativeSupported: false,
          active: false,
          backend: 'web-liquid-glass',
          platform: 'web',
        };
      }
      return this.inner.getLiquidGlassCapabilities();
    });
  }

  applyWindowLiquidGlass(req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto> {
    return this.traceCall('applyWindowLiquidGlass', [req], async () => {
      if (!this.inner.applyWindowLiquidGlass) {
        return {
          nativeSupported: false,
          active: false,
          backend: 'web-liquid-glass',
          platform: 'web',
        };
      }
      return this.inner.applyWindowLiquidGlass(req);
    });
  }

  getSystemColorScheme(): Promise<ThemeBaseScheme> {
    return this.traceCall('getSystemColorScheme', [], async () => {
      if (!this.inner.getSystemColorScheme) {
        return 'dark';
      }
      return this.inner.getSystemColorScheme();
    });
  }

  solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult> {
    return this.traceCall('solveAutoEq', [req], () => this.inner.solveAutoEq(req));
  }

  importApoText(text: string): Promise<ApoImportResult> {
    return this.traceCall('importApoText', [text], () => this.inner.importApoText(text));
  }

  exportApoText(bands: PeqBand[], preGainDb: number): Promise<string> {
    return this.traceCall('exportApoText', [bands, preGainDb], () =>
      this.inner.exportApoText(bands, preGainDb),
    );
  }

  getCommunitySession(): Promise<CommunitySessionDto> {
    return this.traceCall('getCommunitySession', [], () => this.inner.getCommunitySession());
  }

  loginCommunity(req: CommunityLoginRequest): Promise<CommunitySessionDto> {
    return this.traceCall('loginCommunity', [req], () => this.inner.loginCommunity(req));
  }

  communitySendEmailCode(region: CommunityRegion, email: string): Promise<void> {
    return this.traceCall('communitySendEmailCode', [region, email], () =>
      this.inner.communitySendEmailCode(region, email),
    );
  }

  communityRegister(request: CommunityRegisterRequest): Promise<CommunityRegisterResultDto> {
    return this.traceCall('communityRegister', [request], () =>
      this.inner.communityRegister(request),
    );
  }

  openCommunityWeb(region: CommunityRegion): Promise<string> {
    return this.traceCall('openCommunityWeb', [region], () => this.inner.openCommunityWeb(region));
  }

  logoutCommunity(): Promise<CommunitySessionDto> {
    return this.traceCall('logoutCommunity', [], () => this.inner.logoutCommunity());
  }

  listCommunityPresets(
    params?: string | CommunityListParams | null,
  ): Promise<CommunityPresetPageDto> {
    return this.traceCall('listCommunityPresets', [params ?? null], () =>
      this.inner.listCommunityPresets(params),
    );
  }

  recordCommunityDownload(presetId: string): Promise<void> {
    return this.traceCall('recordCommunityDownload', [presetId], () =>
      this.inner.recordCommunityDownload
        ? this.inner.recordCommunityDownload(presetId)
        : Promise.resolve(),
    );
  }

  toggleCommunityLike(presetId: string): Promise<{ liked: boolean; likes: number }> {
    return this.traceCall('toggleCommunityLike', [presetId], () =>
      this.inner.toggleCommunityLike(presetId),
    );
  }

  toggleCommunityFavorite(presetId: string): Promise<CommunityFavoriteResultDto> {
    return this.traceCall('toggleCommunityFavorite', [presetId], () =>
      this.inner.toggleCommunityFavorite(presetId),
    );
  }

  listCommunityFavorites(): Promise<CommunityPresetRemoteDto[]> {
    return this.traceCall('listCommunityFavorites', [], () => this.inner.listCommunityFavorites());
  }

  listMyCommunityPresets(): Promise<CommunityPresetRemoteDto[]> {
    return this.traceCall('listMyCommunityPresets', [], () => this.inner.listMyCommunityPresets());
  }

  deleteCommunityPreset(presetId: string): Promise<void> {
    return this.traceCall('deleteCommunityPreset', [presetId], () =>
      this.inner.deleteCommunityPreset(presetId),
    );
  }

  listCommunityTags(): Promise<CommunityTagDto[]> {
    return this.traceCall('listCommunityTags', [], () => this.inner.listCommunityTags());
  }

  listCommunityComments(presetId: string): Promise<CommunityCommentDto[]> {
    return this.traceCall('listCommunityComments', [presetId], () =>
      this.inner.listCommunityComments(presetId),
    );
  }

  postCommunityComment(presetId: string, content: string): Promise<CommunityCommentDto> {
    return this.traceCall('postCommunityComment', [presetId, content], () =>
      this.inner.postCommunityComment(presetId, content),
    );
  }

  fetchCommunityAvatar(avatarPath: string): Promise<string | null> {
    return this.traceCall('fetchCommunityAvatar', [avatarPath], () =>
      this.inner.fetchCommunityAvatar(avatarPath),
    );
  }

  fetchOfficialFrCatalog(): Promise<OfficialFrCatalogDto> {
    return this.traceCall('fetchOfficialFrCatalog', [], () => this.inner.fetchOfficialFrCatalog());
  }

  fetchReferenceCurvePoints(filePath: string): Promise<FrPointDto[]> {
    return this.traceCall('fetchReferenceCurvePoints', [filePath], () =>
      this.inner.fetchReferenceCurvePoints(filePath),
    );
  }

  publishCommunityPreset(req: PublishPresetRequest): Promise<CommunityPresetRemoteDto> {
    return this.traceCall('publishCommunityPreset', [req], () =>
      this.inner.publishCommunityPreset(req),
    );
  }

  pickFotFile(title?: string): Promise<string | null> {
    return this.traceCall('pickFotFile', [title ?? null], () => this.inner.pickFotFile(title));
  }

  buildOfflinePatchFot(req: BuildPatchFotRequest): Promise<PatchFotInspectDto> {
    return this.traceCall('buildOfflinePatchFot', [req], () =>
      this.inner.buildOfflinePatchFot(req),
    );
  }

  inspectFotFile(path: string): Promise<PatchFotInspectDto> {
    return this.traceCall('inspectFotFile', [path], () => this.inner.inspectFotFile(path));
  }

  importFotBytes(fileName: string, bytes: Uint8Array): Promise<PatchFotInspectDto> {
    return this.traceCall('importFotBytes', [fileName, bytes.byteLength], async () => {
      if (!this.inner.importFotBytes) throw { code: 'UNSUPPORTED_CAPABILITY', message: 'importFotBytes is unavailable on this transport', recoverable: true, details: { reason: 'unsupported_capability' } } satisfies CommandError;
      return this.inner.importFotBytes(fileName, bytes);
    });
  }
  exportTextFile(fileName: string, content: string): Promise<string | null> {
    return this.traceCall('exportTextFile', [fileName, content.length], async () => {
      if (!this.inner.exportTextFile) throw { code: 'UNSUPPORTED_CAPABILITY', message: 'exportTextFile is unavailable on this transport', recoverable: true, details: { reason: 'unsupported_capability' } } satisfies CommandError;
      return this.inner.exportTextFile(fileName, content);
    });
  }

  getOfficialFirmwareCacheStatus(): Promise<OfficialFirmwareCacheStatusDto> {
    return this.traceCall('getOfficialFirmwareCacheStatus', [], () =>
      this.inner.getOfficialFirmwareCacheStatus(),
    );
  }

  prepareOfficialFirmware(
    req: PrepareOfficialFirmwareRequest,
  ): Promise<PreparedOfficialFirmwareDto> {
    return this.traceCall('prepareOfficialFirmware', [req], () =>
      this.inner.prepareOfficialFirmware(req),
    );
  }

  runOtaPreflight(fotPath: string): Promise<OtaPreflightDto> {
    return this.traceCall('runOtaPreflight', [fotPath], () => this.inner.runOtaPreflight(fotPath));
  }

  startBleFf15Ota(req: StartBleOtaRequest): Promise<OtaStatusDto> {
    return this.traceCall('startBleFf15Ota', [req], () => this.inner.startBleFf15Ota(req));
  }

  btEnterPairing(): Promise<StudioSnapshotDto> {
    return this.traceCall('btEnterPairing', [], () => this.inner.btEnterPairing());
  }

  btClearPdl(): Promise<StudioSnapshotDto> {
    return this.traceCall('btClearPdl', [], () => this.inner.btClearPdl());
  }

  clearBtPairAndPowerOff(confirmed: boolean): Promise<StudioSnapshotDto> {
    return this.traceCall('clearBtPairAndPowerOff', [confirmed], () =>
      this.inner.clearBtPairAndPowerOff(confirmed),
    );
  }

  setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<StudioSnapshotDto> {
    return this.traceCall(
      'setMultipointLabs',
      [enabled, acknowledgeLabsRisk, disableLdacAutomatically],
      () => this.inner.setMultipointLabs(enabled, acknowledgeLabsRisk, disableLdacAutomatically),
    );
  }

  readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot> {
    return this.traceCall('readAcmI2cRegister', [busAddress, page, reg], () =>
      this.inner.readAcmI2cRegister(busAddress, page, reg),
    );
  }

  writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot> {
    return this.traceCall('writeAcmI2cRegister', [busAddress, page, reg, value], () =>
      this.inner.writeAcmI2cRegister(busAddress, page, reg, value),
    );
  }

  readDebugRamSnapshot(): Promise<DebugRamSnapshotDto> {
    return this.traceCall('readDebugRamSnapshot', [], () => this.inner.readDebugRamSnapshot());
  }

  getDebugAgentArmed(): Promise<boolean> {
    return this.traceCall('getDebugAgentArmed', [], async () => {
      if (!this.inner.getDebugAgentArmed) {
        return false;
      }
      return this.inner.getDebugAgentArmed();
    });
  }

  setDebugAgentArmed(armed: boolean): Promise<boolean> {
    return this.traceCall('setDebugAgentArmed', [armed], async () => {
      if (!this.inner.setDebugAgentArmed) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'setDebugAgentArmed is unavailable on this transport',
          recoverable: true,
        } satisfies CommandError;
      }
      return this.inner.setDebugAgentArmed(armed);
    });
  }

  getPowerLifecycleStatus(): Promise<PowerLifecycleStatusDto> {
    return this.traceCall('getPowerLifecycleStatus', [], () =>
      this.inner.getPowerLifecycleStatus(),
    );
  }

  getAutomationState(): Promise<AutomationStateDto> {
    return this.traceCall('getAutomationState', [], () => this.inner.getAutomationState());
  }

  syncAutomationConfig(
    hotkeys: HotkeyBinding[],
    sceneRules: AppSceneRule[],
  ): Promise<AutomationStateDto> {
    return this.traceCall('syncAutomationConfig', [hotkeys, sceneRules], () =>
      this.inner.syncAutomationConfig(hotkeys, sceneRules),
    );
  }

  triggerHotkeyAction(action: HotkeyActionKey): Promise<StudioSnapshotDto> {
    return this.traceCall('triggerHotkeyAction', [action], () =>
      this.inner.triggerHotkeyAction(action),
    );
  }

  evaluateForegroundApp(
    processName: string,
    audioOutput?: string | null,
  ): Promise<AutomationStateDto> {
    return this.traceCall('evaluateForegroundApp', [processName, audioOutput ?? null], () =>
      this.inner.evaluateForegroundApp(processName, audioOutput),
    );
  }

  getNotificationPermission(): Promise<NotificationPermission> {
    return this.traceCall('getNotificationPermission', [], () =>
      this.inner.getNotificationPermission(),
    );
  }

  requestNotificationPermission(): Promise<NotificationPermission> {
    return this.traceCall('requestNotificationPermission', [], () =>
      this.inner.requestNotificationPermission(),
    );
  }

  sendSystemNotification(
    req: SendSystemNotificationRequest,
  ): Promise<NotificationDispatchResultDto> {
    return this.traceCall('sendSystemNotification', [req], () =>
      this.inner.sendSystemNotification(req),
    );
  }

  subscribeMascotAnchor(handler: (event: MascotAnchorEventDto) => void): Promise<() => void> {
    return this.inner.subscribeMascotAnchor?.(handler) ?? Promise.resolve(() => undefined);
  }

  subscribeMascotCommand(handler: (event: MascotCommandEventDto) => void): Promise<() => void> {
    return this.inner.subscribeMascotCommand?.(handler) ?? Promise.resolve(() => undefined);
  }

  subscribeMascotState(handler: (state: MascotDesktopStateDto) => void): Promise<() => void> {
    return this.inner.subscribeMascotState?.(handler) ?? Promise.resolve(() => undefined);
  }

  subscribeMascotTransitionPhase(
    handler: (event: MascotTransitionPhaseEventDto) => void,
  ): Promise<() => void> {
    return this.inner.subscribeMascotTransitionPhase?.(handler) ?? Promise.resolve(() => undefined);
  }

  subscribeMascotNearHomeSlot(
    handler: (event: MascotNearHomeSlotEventDto) => void,
  ): Promise<() => void> {
    return this.inner.subscribeMascotNearHomeSlot?.(handler) ?? Promise.resolve(() => undefined);
  }

  summonDesktopMascot(anchor?: MascotSpawnAnchorDto | null): Promise<MascotDesktopStateDto> {
    return this.traceCall('summonDesktopMascot', [anchor ?? null], () =>
      this.inner.summonDesktopMascot
        ? this.inner.summonDesktopMascot(anchor)
        : Promise.reject(new Error('summonDesktopMascot unavailable')),
    );
  }

  recallDesktopMascot(): Promise<MascotDesktopStateDto> {
    return this.traceCall('recallDesktopMascot', [], () =>
      this.inner.recallDesktopMascot
        ? this.inner.recallDesktopMascot()
        : Promise.reject(new Error('recallDesktopMascot unavailable')),
    );
  }

  getDesktopMascotState(): Promise<MascotDesktopStateDto> {
    return this.traceCall('getDesktopMascotState', [], () =>
      this.inner.getDesktopMascotState
        ? this.inner.getDesktopMascotState()
        : Promise.reject(new Error('getDesktopMascotState unavailable')),
    );
  }

  setMascotHitRegions(regions: MascotHitRectDto[]): Promise<void> {
    return this.inner.setMascotHitRegions
      ? this.inner.setMascotHitRegions(regions)
      : Promise.resolve();
  }

  setMascotDragState(
    dragging: boolean,
    dropLogicalX?: number | null,
    dropLogicalY?: number | null,
  ): Promise<MascotDesktopStateDto> {
    return this.traceCall(
      'setMascotDragState',
      [dragging, dropLogicalX ?? null, dropLogicalY ?? null],
      () =>
        this.inner.setMascotDragState
          ? this.inner.setMascotDragState(dragging, dropLogicalX, dropLogicalY)
          : Promise.reject(new Error('setMascotDragState unavailable')),
    );
  }

  moveDesktopMascot(logicalX: number, logicalY: number): Promise<void> {
    return this.inner.moveDesktopMascot
      ? this.inner.moveDesktopMascot(logicalX, logicalY)
      : Promise.resolve();
  }

  setMascotDockPreference(dockPopover: boolean): Promise<MascotDesktopStateDto> {
    return this.traceCall('setMascotDockPreference', [dockPopover], () =>
      this.inner.setMascotDockPreference
        ? this.inner.setMascotDockPreference(dockPopover)
        : Promise.reject(new Error('setMascotDockPreference unavailable')),
    );
  }

  notifyMascotReady(): Promise<MascotDesktopStateDto> {
    return this.traceCall('notifyMascotReady', [], () =>
      this.inner.notifyMascotReady
        ? this.inner.notifyMascotReady()
        : Promise.reject(new Error('notifyMascotReady unavailable')),
    );
  }

  toggleTrayPopoverWindow(): Promise<boolean> {
    return this.traceCall('toggleTrayPopoverWindow', [], () =>
      this.inner.toggleTrayPopoverWindow
        ? this.inner.toggleTrayPopoverWindow()
        : Promise.resolve(false),
    );
  }

  async subscribeAiStatus(handler: (status: AiStatusDto) => void): Promise<() => void> {
    if (!this.inner.subscribeAiStatus) {
      return () => undefined;
    }
    return this.inner.subscribeAiStatus((status) => {
      this.pushEntry({
        kind: 'event',
        timestamp: new Date().toISOString(),
        method: AI_STATUS_EVENT_NAME,
        args: redactValue({
          enabled: status.enabled,
          activeProfileId: status.activeProfileId ?? null,
          activeProviderKind: status.activeProviderKind,
          activeModel: status.activeModel,
          profileCount: status.profiles.length,
        }),
        durationMs: 0,
        ok: true,
      });
      handler(status);
    });
  }

  getAiStatus(): Promise<AiStatusDto> {
    return this.traceCall('getAiStatus', [], async () => {
      if (!this.inner.getAiStatus) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'getAiStatus is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.getAiStatus();
    });
  }

  saveAiConfig(req: SaveAiConfigRequest): Promise<AiStatusDto> {
    return this.traceCall('saveAiConfig', [req], async () => {
      if (!this.inner.saveAiConfig) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'saveAiConfig is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.saveAiConfig(req);
    });
  }

  upsertAiProfile(req: UpsertAiProfileRequest): Promise<AiStatusDto> {
    return this.traceCall('upsertAiProfile', [req], async () => {
      if (!this.inner.upsertAiProfile) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'upsertAiProfile is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.upsertAiProfile(req);
    });
  }

  deleteAiProfile(profileId: string): Promise<AiStatusDto> {
    return this.traceCall('deleteAiProfile', [profileId], async () => {
      if (!this.inner.deleteAiProfile) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'deleteAiProfile is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.deleteAiProfile(profileId);
    });
  }

  duplicateAiProfile(profileId: string): Promise<AiStatusDto> {
    return this.traceCall('duplicateAiProfile', [profileId], async () => {
      if (!this.inner.duplicateAiProfile) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'duplicateAiProfile is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.duplicateAiProfile(profileId);
    });
  }

  activateAiProfile(profileId: string | null, model?: string | null): Promise<AiStatusDto> {
    return this.traceCall('activateAiProfile', [profileId, model ?? null], async () => {
      if (!this.inner.activateAiProfile) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'activateAiProfile is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.activateAiProfile(profileId, model);
    });
  }

  testAiConnection(req?: TestAiConnectionRequest | null): Promise<AiConnectionTestResultDto> {
    return this.traceCall('testAiConnection', [req ?? null], async () => {
      if (!this.inner.testAiConnection) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'testAiConnection is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.testAiConnection(req);
    });
  }

  fetchAiProviderModels(req: FetchAiModelsRequest): Promise<AiModelDiscoveryResultDto> {
    return this.traceCall('fetchAiProviderModels', [req], async () => {
      if (!this.inner.fetchAiProviderModels) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'fetchAiProviderModels is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.fetchAiProviderModels(req);
    });
  }

  exportAiProfiles(): Promise<string> {
    return this.traceCall('exportAiProfiles', [], async () => {
      if (!this.inner.exportAiProfiles) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'exportAiProfiles is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.exportAiProfiles();
    });
  }

  importAiProfiles(jsonText: string): Promise<AiImportProfilesResultDto> {
    return this.traceCall('importAiProfiles', [jsonText], async () => {
      if (!this.inner.importAiProfiles) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'importAiProfiles is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.importAiProfiles(jsonText);
    });
  }

  aiMascotInteract(req: AiMascotRequestDto): Promise<AiMascotReplyDto> {
    return this.traceCall('aiMascotInteract', [req], async () => {
      if (!this.inner.aiMascotInteract) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'aiMascotInteract is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.aiMascotInteract(req);
    });
  }

  aiSuggestPeq(req: AiPeqRequestDto): Promise<AiPeqSuggestionDto> {
    return this.traceCall('aiSuggestPeq', [req], async () => {
      if (!this.inner.aiSuggestPeq) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'aiSuggestPeq is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.aiSuggestPeq(req);
    });
  }

  aiDiagnoseIssue(req: AiDiagnosticRequestDto): Promise<AiDiagnosticAdviceDto> {
    return this.traceCall('aiDiagnoseIssue', [req], async () => {
      if (!this.inner.aiDiagnoseIssue) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'aiDiagnoseIssue is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability', feature: 'ai_foundation' },
        } satisfies CommandError;
      }
      return this.inner.aiDiagnoseIssue(req);
    });
  }

  storageListPeqProfiles(kind?: StoragePeqProfileKind | null): Promise<StoragePeqProfileDto[]> {
    return this.traceCall('storageListPeqProfiles', [kind ?? null], async () =>
      this.inner.storageListPeqProfiles ? this.inner.storageListPeqProfiles(kind) : [],
    );
  }

  storageUpsertPeqProfile(profile: StoragePeqProfileDto): Promise<StoragePeqProfileDto> {
    return this.traceCall('storageUpsertPeqProfile', [profile.id], async () => {
      if (!this.inner.storageUpsertPeqProfile) {
        return profile;
      }
      return this.inner.storageUpsertPeqProfile(profile);
    });
  }

  storageDeletePeqProfile(id: string): Promise<boolean> {
    return this.traceCall('storageDeletePeqProfile', [id], async () =>
      this.inner.storageDeletePeqProfile ? this.inner.storageDeletePeqProfile(id) : false,
    );
  }

  storageReorderPeqProfiles(orderedIds: string[]): Promise<void> {
    return this.traceCall('storageReorderPeqProfiles', [orderedIds], async () => {
      if (this.inner.storageReorderPeqProfiles) {
        await this.inner.storageReorderPeqProfiles(orderedIds);
      }
    });
  }

  storageListCustomTargets(): Promise<StorageCustomTargetCurveDto[]> {
    return this.traceCall('storageListCustomTargets', [], async () =>
      this.inner.storageListCustomTargets ? this.inner.storageListCustomTargets() : [],
    );
  }

  storageUpsertCustomTarget(
    curve: StorageCustomTargetCurveDto,
  ): Promise<StorageCustomTargetCurveDto> {
    return this.traceCall('storageUpsertCustomTarget', [curve.id], async () => {
      if (!this.inner.storageUpsertCustomTarget) {
        return curve;
      }
      return this.inner.storageUpsertCustomTarget(curve);
    });
  }

  storageDeleteCustomTarget(id: string): Promise<boolean> {
    return this.traceCall('storageDeleteCustomTarget', [id], async () =>
      this.inner.storageDeleteCustomTarget ? this.inner.storageDeleteCustomTarget(id) : false,
    );
  }

  storageListRoomMeasurements(): Promise<StorageRoomMeasurementDto[]> {
    return this.traceCall('storageListRoomMeasurements', [], async () =>
      this.inner.storageListRoomMeasurements ? this.inner.storageListRoomMeasurements() : [],
    );
  }

  storageSaveRoomMeasurement(
    measurement: StorageRoomMeasurementDto,
  ): Promise<StorageRoomMeasurementDto> {
    return this.traceCall('storageSaveRoomMeasurement', [measurement.id], async () => {
      if (!this.inner.storageSaveRoomMeasurement) {
        return measurement;
      }
      return this.inner.storageSaveRoomMeasurement(measurement);
    });
  }

  storageDeleteRoomMeasurement(id: string): Promise<boolean> {
    return this.traceCall('storageDeleteRoomMeasurement', [id], async () =>
      this.inner.storageDeleteRoomMeasurement ? this.inner.storageDeleteRoomMeasurement(id) : false,
    );
  }

  storageListCommunityFavorites(
    region?: CommunityRegion | null,
  ): Promise<StorageCommunityFavoriteEntryDto[]> {
    return this.traceCall('storageListCommunityFavorites', [region ?? null], async () =>
      this.inner.storageListCommunityFavorites
        ? this.inner.storageListCommunityFavorites(region)
        : [],
    );
  }

  storageSyncCommunityFavorites(
    entries: StorageCommunityFavoriteEntryDto[],
    replaceRegion?: CommunityRegion | null,
  ): Promise<StorageCommunityFavoriteEntryDto[]> {
    return this.traceCall(
      'storageSyncCommunityFavorites',
      [entries.length, replaceRegion ?? null],
      async () =>
        this.inner.storageSyncCommunityFavorites
          ? this.inner.storageSyncCommunityFavorites(entries, replaceRegion)
          : entries,
    );
  }

  storageListAiConversations(scene?: StorageAiScene | null): Promise<StorageAiConversationDto[]> {
    return this.traceCall('storageListAiConversations', [scene ?? null], async () =>
      this.inner.storageListAiConversations ? this.inner.storageListAiConversations(scene) : [],
    );
  }

  storageGetAiMessages(conversationId: string): Promise<StorageAiMessageDto[]> {
    return this.traceCall('storageGetAiMessages', [conversationId], async () =>
      this.inner.storageGetAiMessages ? this.inner.storageGetAiMessages(conversationId) : [],
    );
  }

  storageAppendAiMessage(
    message: StorageAiMessageDto,
    conversation?: StorageAiConversationDto | null,
  ): Promise<StorageAiMessageDto> {
    return this.traceCall('storageAppendAiMessage', [message.conversationId], async () => {
      if (!this.inner.storageAppendAiMessage) {
        return message;
      }
      return this.inner.storageAppendAiMessage(message, conversation);
    });
  }

  storageDeleteAiConversation(id: string): Promise<boolean> {
    return this.traceCall('storageDeleteAiConversation', [id], async () =>
      this.inner.storageDeleteAiConversation ? this.inner.storageDeleteAiConversation(id) : false,
    );
  }

  storageGetKvNamespace(namespace: StorageKvNamespace): Promise<StorageKvEntryDto[]> {
    return this.traceCall('storageGetKvNamespace', [namespace], async () =>
      this.inner.storageGetKvNamespace ? this.inner.storageGetKvNamespace(namespace) : [],
    );
  }

  storageSetKvEntry(
    key: string,
    namespace: StorageKvNamespace,
    value: unknown | null,
  ): Promise<StorageKvEntryDto | null> {
    return this.traceCall('storageSetKvEntry', [namespace, key], async () =>
      this.inner.storageSetKvEntry ? this.inner.storageSetKvEntry(key, namespace, value) : null,
    );
  }

  storagePutAssetBlob(
    id: string,
    purpose: StorageBlobPurpose,
    dataUrl: string,
  ): Promise<StorageAssetBlobMetaDto> {
    return this.traceCall('storagePutAssetBlob', [id, purpose], async () => {
      if (!this.inner.storagePutAssetBlob) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'storagePutAssetBlob is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability' },
        } satisfies CommandError;
      }
      return this.inner.storagePutAssetBlob(id, purpose, dataUrl);
    });
  }

  storageGetAssetBlobDataUrl(
    purpose: StorageBlobPurpose,
    id?: string | null,
  ): Promise<string | null> {
    return this.traceCall('storageGetAssetBlobDataUrl', [purpose, id ?? null], async () =>
      this.inner.storageGetAssetBlobDataUrl
        ? this.inner.storageGetAssetBlobDataUrl(purpose, id)
        : null,
    );
  }

  storageDeleteAssetBlob(
    purpose?: StorageBlobPurpose | null,
    id?: string | null,
  ): Promise<boolean> {
    return this.traceCall('storageDeleteAssetBlob', [purpose ?? null, id ?? null], async () =>
      this.inner.storageDeleteAssetBlob ? this.inner.storageDeleteAssetBlob(purpose, id) : false,
    );
  }

  storageExportBundleJson(): Promise<string> {
    return this.traceCall('storageExportBundleJson', [], async () => {
      if (!this.inner.storageExportBundleJson) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'storageExportBundleJson is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability' },
        } satisfies CommandError;
      }
      return this.inner.storageExportBundleJson();
    });
  }

  storageImportBundleJson(
    json: string,
    mode?: StorageImportMode | null,
  ): Promise<StorageImportReportDto> {
    return this.traceCall('storageImportBundleJson', [mode ?? 'merge_keep_newer'], async () => {
      if (!this.inner.storageImportBundleJson) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'storageImportBundleJson is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability' },
        } satisfies CommandError;
      }
      return this.inner.storageImportBundleJson(json, mode);
    });
  }

  storageGetMaintenanceReport(): Promise<MaintenanceReportDto> {
    return this.traceCall('storageGetMaintenanceReport', [], async () => {
      if (!this.inner.storageGetMaintenanceReport) {
        throw {
          code: 'UNSUPPORTED_CAPABILITY',
          message: 'storageGetMaintenanceReport is unavailable on this transport',
          recoverable: true,
          details: { reason: 'unsupported_capability' },
        } satisfies CommandError;
      }
      return this.inner.storageGetMaintenanceReport();
    });
  }

  storageRunMaintenanceNow(aggressiveCacheCleanup?: boolean): Promise<MaintenanceReportDto> {
    return this.traceCall(
      'storageRunMaintenanceNow',
      [aggressiveCacheCleanup ?? true],
      async () => {
        if (!this.inner.storageRunMaintenanceNow) {
          throw {
            code: 'UNSUPPORTED_CAPABILITY',
            message: 'storageRunMaintenanceNow is unavailable on this transport',
            recoverable: true,
            details: { reason: 'unsupported_capability' },
          } satisfies CommandError;
        }
        return this.inner.storageRunMaintenanceNow(aggressiveCacheCleanup);
      },
    );
  }
}

/**
 * 供 `transport-factory.ts` 在 `import.meta.env.DEV` 分支调用，自动解析 URL `latency` 与 `bridge` 参数。
 */
export function createDevTracingTransport(inner: StudioTransport): TracingStudioTransport {
  const query = parseDevQuery();
  const bridge = new DevBridgeClient({
    enabled: query.bridgeEnabled ? undefined : false,
  });
  return new TracingStudioTransport(inner, {
    latencyMs: query.latencyMs,
    bridge,
  });
}

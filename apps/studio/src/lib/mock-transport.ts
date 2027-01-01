import type { DevScenarioId, MockOtaPhase } from './dev/scenarios';
import type {
  MascotNearHomeSlotEventDto,
  MascotTransitionPhaseEventDto,
} from './mascot-pet-machine';
import { createAiHandlers } from './mock/ai';
import { createCommunityHandlers } from './mock/community';
import { createDeviceHandlers } from './mock/device';
import { createOtaHandlers } from './mock/ota';
import { createPeqHandlers } from './mock/peq';
import {
  applyDevScenarioState,
  buildOtaStatusForPhase,
  clone,
  MockContext,
  type MockStudioTransportOptions,
  setDisconnectedState,
} from './mock/state';
import { createStorageHandlers } from './mock/storage';
import { createSystemHandlers, emitExternalNavigate } from './mock/system';
import type { StudioTransport } from './transport';
import type {
  CommandError,
  FirmwareTrack,
  LinuxUsbPermissionStatusDto,
  NavSection,
  NotificationPermission,
  OtaExitBlockedEventDto,
  SendSystemNotificationRequest,
  StereoVuTelemetry,
  StudioSnapshotDto,
} from './types';

export type { MockStudioTransportOptions };

type Req<K extends keyof StudioTransport> = NonNullable<StudioTransport[K]>;

/**
 * 面向浏览器开发预览与 Vitest 单元测试的内存传输门面实现，
 * 业务域拆分至 `apps/studio/src/lib/mock/*`，镜像 Rust `StudioState` 能力门控与防削波约束。
 */
export class MockStudioTransport implements StudioTransport {
  readonly isPreview = true;
  private readonly ctx: MockContext;

  declare subscribeSnapshot: Req<'subscribeSnapshot'>;
  declare subscribeVuTelemetry: Req<'subscribeVuTelemetry'>;
  declare subscribePreferences: Req<'subscribePreferences'>;
  declare subscribeNavigate: Req<'subscribeNavigate'>;
  declare subscribeAutomation: Req<'subscribeAutomation'>;
  declare subscribePowerLifecycle: Req<'subscribePowerLifecycle'>;
  declare subscribeOtaExitBlocked: Req<'subscribeOtaExitBlocked'>;
  declare subscribeAiStatus: Req<'subscribeAiStatus'>;
  declare subscribeStorageChanged: Req<'subscribeStorageChanged'>;
  declare subscribeMascotAnchor: Req<'subscribeMascotAnchor'>;
  declare subscribeMascotCommand: Req<'subscribeMascotCommand'>;
  declare subscribeMascotState: Req<'subscribeMascotState'>;
  declare subscribeMascotTransitionPhase: Req<'subscribeMascotTransitionPhase'>;
  declare subscribeMascotNearHomeSlot: Req<'subscribeMascotNearHomeSlot'>;
  declare getStudioSnapshot: Req<'getStudioSnapshot'>;
  declare setInputSource: Req<'setInputSource'>;
  declare setMasterVolume: Req<'setMasterVolume'>;
  declare stepMasterVolume: Req<'stepMasterVolume'>;
  declare setMute: Req<'setMute'>;
  declare toggleMute: Req<'toggleMute'>;
  declare getSwitchPolicyTable: Req<'getSwitchPolicyTable'>;
  declare setSwitchWithPersistence: Req<'setSwitchWithPersistence'>;
  declare setLrReverse: Req<'setLrReverse'>;
  declare setAutoSleep: Req<'setAutoSleep'>;
  declare setEqPreset: Req<'setEqPreset'>;
  declare setPeqBand: Req<'setPeqBand'>;
  declare applyPeqBands: Req<'applyPeqBands'>;
  declare setPreGainDb: Req<'setPreGainDb'>;
  declare setLedState: Req<'setLedState'>;
  declare setLrBalance: Req<'setLrBalance'>;
  declare setMonoDownmix: Req<'setMonoDownmix'>;
  declare setBtGameMode: Req<'setBtGameMode'>;
  declare setPromptToneMuted: Req<'setPromptToneMuted'>;
  declare setBootDefaultInput: Req<'setBootDefaultInput'>;
  declare setUsbKeepalive: Req<'setUsbKeepalive'>;
  declare setLdacEnabled: Req<'setLdacEnabled'>;
  declare setFirmwareTrackPreview: Req<'setFirmwareTrackPreview'>;
  declare btEnterPairing: Req<'btEnterPairing'>;
  declare btClearPdl: Req<'btClearPdl'>;
  declare clearBtPairAndPowerOff: Req<'clearBtPairAndPowerOff'>;
  declare setMultipointLabs: Req<'setMultipointLabs'>;
  declare readAcmI2cRegister: Req<'readAcmI2cRegister'>;
  declare writeAcmI2cRegister: Req<'writeAcmI2cRegister'>;
  declare getDebugAgentArmed: Req<'getDebugAgentArmed'>;
  declare setDebugAgentArmed: Req<'setDebugAgentArmed'>;
  declare readDebugRamSnapshot: Req<'readDebugRamSnapshot'>;
  declare solveAutoEq: Req<'solveAutoEq'>;
  declare importApoText: Req<'importApoText'>;
  declare exportApoText: Req<'exportApoText'>;
  declare getCommunitySession: Req<'getCommunitySession'>;
  declare loginCommunity: Req<'loginCommunity'>;
  declare communitySendEmailCode: Req<'communitySendEmailCode'>;
  declare communityRegister: Req<'communityRegister'>;
  declare openCommunityWeb: Req<'openCommunityWeb'>;
  declare logoutCommunity: Req<'logoutCommunity'>;
  declare listCommunityPresets: Req<'listCommunityPresets'>;
  declare recordCommunityDownload: Req<'recordCommunityDownload'>;
  declare toggleCommunityLike: Req<'toggleCommunityLike'>;
  declare toggleCommunityFavorite: Req<'toggleCommunityFavorite'>;
  declare listCommunityFavorites: Req<'listCommunityFavorites'>;
  declare listMyCommunityPresets: Req<'listMyCommunityPresets'>;
  declare deleteCommunityPreset: Req<'deleteCommunityPreset'>;
  declare listCommunityTags: Req<'listCommunityTags'>;
  declare listCommunityComments: Req<'listCommunityComments'>;
  declare postCommunityComment: Req<'postCommunityComment'>;
  declare fetchCommunityAvatar: Req<'fetchCommunityAvatar'>;
  declare fetchOfficialFrCatalog: Req<'fetchOfficialFrCatalog'>;
  declare fetchReferenceCurvePoints: Req<'fetchReferenceCurvePoints'>;
  declare publishCommunityPreset: Req<'publishCommunityPreset'>;
  declare pickFotFile: Req<'pickFotFile'>;
  declare buildOfflinePatchFot: Req<'buildOfflinePatchFot'>;
  declare inspectFotFile: Req<'inspectFotFile'>;
  declare importFotBytes: Req<'importFotBytes'>;
  declare exportTextFile: Req<'exportTextFile'>;
  declare getOfficialFirmwareCacheStatus: Req<'getOfficialFirmwareCacheStatus'>;
  declare prepareOfficialFirmware: Req<'prepareOfficialFirmware'>;
  declare runOtaPreflight: Req<'runOtaPreflight'>;
  declare startBleFf15Ota: Req<'startBleFf15Ota'>;
  declare setMinimizeToTray: Req<'setMinimizeToTray'>;
  declare setVisualPreferences: Req<'setVisualPreferences'>;
  declare checkAppUpdate: Req<'checkAppUpdate'>;
  declare installAppUpdate: Req<'installAppUpdate'>;
  declare restartToApplyUpdate: Req<'restartToApplyUpdate'>;
  declare getAppUpdatePreferences: Req<'getAppUpdatePreferences'>;
  declare setAppUpdatePreferences: Req<'setAppUpdatePreferences'>;
  declare openAppUpdateUrl: Req<'openAppUpdateUrl'>;
  declare openMainWindow: Req<'openMainWindow'>;
  declare notifyMainWindowReady: Req<'notifyMainWindowReady'>;
  declare focusMainWindowTab: Req<'focusMainWindowTab'>;
  declare hideTrayWindow: Req<'hideTrayWindow'>;
  declare getLinuxUsbPermissionStatus: Req<'getLinuxUsbPermissionStatus'>;
  declare installLinuxUdevRules: Req<'installLinuxUdevRules'>;
  declare getLiquidGlassCapabilities: Req<'getLiquidGlassCapabilities'>;
  declare applyWindowLiquidGlass: Req<'applyWindowLiquidGlass'>;
  declare getSystemColorScheme: Req<'getSystemColorScheme'>;
  declare getPowerLifecycleStatus: Req<'getPowerLifecycleStatus'>;
  declare getAutomationState: Req<'getAutomationState'>;
  declare syncAutomationConfig: Req<'syncAutomationConfig'>;
  declare triggerHotkeyAction: Req<'triggerHotkeyAction'>;
  declare evaluateForegroundApp: Req<'evaluateForegroundApp'>;
  declare getNotificationPermission: Req<'getNotificationPermission'>;
  declare requestNotificationPermission: Req<'requestNotificationPermission'>;
  declare sendSystemNotification: Req<'sendSystemNotification'>;
  declare summonDesktopMascot: Req<'summonDesktopMascot'>;
  declare recallDesktopMascot: Req<'recallDesktopMascot'>;
  declare getDesktopMascotState: Req<'getDesktopMascotState'>;
  declare setMascotHitRegions: Req<'setMascotHitRegions'>;
  declare setMascotDragState: Req<'setMascotDragState'>;
  declare moveDesktopMascot: Req<'moveDesktopMascot'>;
  declare setMascotDockPreference: Req<'setMascotDockPreference'>;
  declare notifyMascotReady: Req<'notifyMascotReady'>;
  declare toggleTrayPopoverWindow: Req<'toggleTrayPopoverWindow'>;
  declare getAiStatus: Req<'getAiStatus'>;
  declare saveAiConfig: Req<'saveAiConfig'>;
  declare upsertAiProfile: Req<'upsertAiProfile'>;
  declare deleteAiProfile: Req<'deleteAiProfile'>;
  declare duplicateAiProfile: Req<'duplicateAiProfile'>;
  declare activateAiProfile: Req<'activateAiProfile'>;
  declare testAiConnection: Req<'testAiConnection'>;
  declare fetchAiProviderModels: Req<'fetchAiProviderModels'>;
  declare exportAiProfiles: Req<'exportAiProfiles'>;
  declare importAiProfiles: Req<'importAiProfiles'>;
  declare aiMascotInteract: Req<'aiMascotInteract'>;
  declare aiSuggestPeq: Req<'aiSuggestPeq'>;
  declare aiDiagnoseIssue: Req<'aiDiagnoseIssue'>;
  declare storageListPeqProfiles: Req<'storageListPeqProfiles'>;
  declare storageUpsertPeqProfile: Req<'storageUpsertPeqProfile'>;
  declare storageDeletePeqProfile: Req<'storageDeletePeqProfile'>;
  declare storageReorderPeqProfiles: Req<'storageReorderPeqProfiles'>;
  declare storageListCustomTargets: Req<'storageListCustomTargets'>;
  declare storageUpsertCustomTarget: Req<'storageUpsertCustomTarget'>;
  declare storageDeleteCustomTarget: Req<'storageDeleteCustomTarget'>;
  declare storageListRoomMeasurements: Req<'storageListRoomMeasurements'>;
  declare storageSaveRoomMeasurement: Req<'storageSaveRoomMeasurement'>;
  declare storageDeleteRoomMeasurement: Req<'storageDeleteRoomMeasurement'>;
  declare storageListCommunityFavorites: Req<'storageListCommunityFavorites'>;
  declare storageSyncCommunityFavorites: Req<'storageSyncCommunityFavorites'>;
  declare storageListAiConversations: Req<'storageListAiConversations'>;
  declare storageGetAiMessages: Req<'storageGetAiMessages'>;
  declare storageAppendAiMessage: Req<'storageAppendAiMessage'>;
  declare storageDeleteAiConversation: Req<'storageDeleteAiConversation'>;
  declare storageGetKvNamespace: Req<'storageGetKvNamespace'>;
  declare storageSetKvEntry: Req<'storageSetKvEntry'>;
  declare storagePutAssetBlob: Req<'storagePutAssetBlob'>;
  declare storageGetAssetBlobDataUrl: Req<'storageGetAssetBlobDataUrl'>;
  declare storageDeleteAssetBlob: Req<'storageDeleteAssetBlob'>;
  declare storageExportBundleJson: Req<'storageExportBundleJson'>;
  declare storageImportBundleJson: Req<'storageImportBundleJson'>;
  declare storageGetMaintenanceReport: Req<'storageGetMaintenanceReport'>;
  declare storageRunMaintenanceNow: Req<'storageRunMaintenanceNow'>;

  constructor(initialTrack: FirmwareTrack = 'V2Full', options?: MockStudioTransportOptions) {
    const ctx = new MockContext(initialTrack, options);
    this.ctx = ctx;
    const dev = createDeviceHandlers(ctx);
    const peq = createPeqHandlers(ctx);
    const handlers: Omit<StudioTransport, 'isPreview'> = {
      ...dev,
      ...peq,
      ...createCommunityHandlers(ctx),
      ...createOtaHandlers(ctx),
      ...createSystemHandlers(ctx, dev, peq),
      ...createAiHandlers(ctx),
      ...createStorageHandlers(ctx),
    };
    Object.assign(this, handlers);
  }

  get state(): StudioSnapshotDto {
    return this.ctx.state;
  }
  set state(next: StudioSnapshotDto) {
    this.ctx.state = next;
  }

  dispose(): void {
    this.ctx.dispose();
  }
  setDisconnected(disconnected: boolean): StudioSnapshotDto {
    return setDisconnectedState(this.ctx, disconnected);
  }
  setSimulatedLatencyMs(ms: number): void {
    this.ctx.setSimulatedLatencyMs(ms);
  }
  injectNextError(method: string, error: CommandError): void {
    this.ctx.injectedErrors.push({ method, error: clone(error) });
  }
  clearInjectedErrors(): void {
    this.ctx.clearInjectedErrors();
  }
  getCurrentScenario(): DevScenarioId | null {
    return this.ctx.currentScenario;
  }
  applyDevScenario(scenarioId: string): StudioSnapshotDto {
    return applyDevScenarioState(this.ctx, scenarioId);
  }
  emitExternalSnapshot(snapshot: StudioSnapshotDto): void {
    this.ctx.snapshotBus.emit(snapshot);
  }
  emitExternalNavigate(tab: NavSection): void {
    emitExternalNavigate(this.ctx, tab);
  }
  setMockLinuxUsbPermission(status: Partial<LinuxUsbPermissionStatusDto>): void {
    this.ctx.linuxUsbPermission = { ...this.ctx.linuxUsbPermission, ...status };
  }
  setMockLinuxUsbAuthMode(mode: 'authorize' | 'cancel' | 'pkexec_unavailable'): void {
    this.ctx.linuxUsbAuthMode = mode;
  }
  getLastFocusedTab(): NavSection | null {
    return this.ctx.lastFocusedTab;
  }
  getPersistedMasterVolume(): number | null {
    return this.ctx.persistedMasterVolume;
  }
  setMockNotificationPermission(permission: NotificationPermission): void {
    this.ctx.notificationPermission = permission;
  }
  setMockNotificationError(message: string | null): void {
    this.ctx.notificationErrorOverride = message;
  }
  getSentNotifications(): ReadonlyArray<SendSystemNotificationRequest & { timestamp: number }> {
    return this.ctx.sentNotifications.map((i) => clone(i));
  }
  clearSentNotifications(): void {
    this.ctx.sentNotifications = [];
    this.ctx.notificationCooldowns.clear();
  }
  emitOtaExitBlocked(event: OtaExitBlockedEventDto): void {
    this.ctx.otaExitBlockedBus.emit(event);
  }
  emitMascotTransitionPhase(event: MascotTransitionPhaseEventDto): void {
    this.ctx.mascotTransitionPhaseBus.emit({ ...event }, false);
  }
  emitMascotNearHomeSlot(event: MascotNearHomeSlotEventDto): void {
    this.ctx.mascotNearHomeSlotBus.emit({ ...event }, false);
  }

  emitStaleSnapshot(): StudioSnapshotDto {
    const stale = clone(this.ctx.state);
    stale.revision = Math.max(0, this.ctx.state.revision - 1);
    this.ctx.snapshotBus.emit(stale);
    return stale;
  }

  setMockOtaPhase(phase: MockOtaPhase): StudioSnapshotDto {
    return this.ctx.commit((snap) => {
      snap.ota = buildOtaStatusForPhase(phase);
    });
  }

  pushVuTelemetry(vu: StereoVuTelemetry | null): void {
    this.ctx.state.vu = vu ? { ...vu } : null;
    this.ctx.vuBus.emit(vu ? { ...vu } : null, false);
  }
}

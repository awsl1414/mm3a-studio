import {
  createDisconnectedSnapshot,
  DEFAULT_THEME_ID,
  decodeBtCodecLabel,
  INPUT_SOURCE_MAP,
  rgbToHex,
  V2_FLAG_USB_KEEPALIVE,
} from '../../constants';
import { deriveAssistantMood, deriveMascotExpression } from '../../easter-eggs';
import type { ExtendedPlatformCapabilities } from '../../platform-registry';
import {
  canUsePersistenceMode,
  createDefaultSwitchPersistenceModes,
  policyEntryForTrack,
  resolveSwitchPersistenceMode,
  type SwitchControlId,
  type SwitchPersistenceMode,
} from '../../switch-policy';
import { isTauriRuntime, normalizeCommandError, type StudioTransport } from '../../transport';
import type {
  ActionNotice,
  AssistantMood,
  CommandError,
  ConnectionPhase,
  DeviceCapabilities,
  InputSource,
  LedConfig,
  MascotExpression,
  NavSection,
  OtaExitBlockedEventDto,
  OtaStatusDto,
  PlatformCapabilities,
  PowerLifecycleStatusDto,
  SleepConfig,
  StereoVuTelemetry,
  StudioSnapshotDto,
  StudioThemeId,
  SwitchActionPayload,
  VisualPreferencesDto,
} from '../../types';
import { LatestRequestGate } from '../../utils/latest-request-gate';
import type { CommunityStore } from '../community.svelte';
import type { DebugStore } from '../debug.svelte';
import type { LinuxUsbStore } from '../linux-usb.svelte';
import type { LogsStore } from '../logs.svelte';
import type { ToastStore } from '../toast.svelte';
import { DeviceActionDelegates } from './action-delegates';
import {
  isAndroidTransportPending as checkAndroidTransportPending,
  decorateSnapshotWithPlatformOverride,
  deriveDeviceFlags,
  readInitialPreviewPlatformOverride,
  resolveDeviceExtendedPlatform,
} from './capabilities';
import type { DeviceCommandRunner } from './command-runner';
import { persistConsoleKvEntry } from './console-prefs';
import type { DeviceControlWrites } from './control-writes';
import {
  type DeviceContextResetReason,
  type DeviceStoreOptions,
  isHardwareLinkError,
  KV_KEY_SWITCH_PERSISTENCE_MODES,
  KV_KEY_VOLUME_CONTROL_MODE,
  KV_KEY_VOLUME_UNMUTE_ON_UP,
  platformEqual,
  type VolumeControlMode,
  type VolumeDeltaNotice,
  vuEqual,
} from './equality';
import type { InputSwitchController } from './input-controller';
import { bootstrapDeviceTransport, refreshDeviceSnapshotAction } from './lifecycle';
import type { DeviceSliderController } from './slider-controls';
import { evaluateIncomingSnapshot } from './snapshot-sync';
import { reloadConsoleStorage } from './subscriptions';
import { createDeviceControllers } from './wiring';
import { LatestWriteQueue } from './write-queue';

export class DeviceStore extends DeviceActionDelegates {
  private _snapshot = $state.raw<StudioSnapshotDto>(createDisconnectedSnapshot());
  vuTelemetry = $state.raw<StereoVuTelemetry | null>(null);
  hydrated = $state<boolean>(false);

  get snapshot(): StudioSnapshotDto {
    return this._snapshot;
  }
  set snapshot(next: StudioSnapshotDto) {
    this._snapshot = next;
    this.applyVuTelemetry(next.vu);
  }

  loading = $derived(!this.hydrated);
  retryingConnection = $state<boolean>(false);
  lastError = $state<CommandError | null>(null);
  lastActionNotice = $state<ActionNotice | null>(null);
  activeSection = $state<NavSection>('console');
  isPreviewMode = $state<boolean>(false);
  pendingVolume = $state<number | null>(null);
  pendingBalanceDb = $state<number | null>(null);
  pendingLedBrightness = $state<number | null>(null);
  pendingInputSource = $state<InputSource | null>(null);
  inputSwitchBusy = $state<boolean>(false);
  volumeControlMode = $state<VolumeControlMode>('absolute');
  volumeUnmuteOnUp = $state<boolean>(true);
  lastVolumeDeltaNotice = $state<VolumeDeltaNotice | null>(null);
  switchPersistenceModes = $state<Record<SwitchControlId, SwitchPersistenceMode>>(
    createDefaultSwitchPersistenceModes(),
  );
  powerLifecycle = $state<PowerLifecycleStatusDto | null>(null);
  lastOtaExitBlockedEvent = $state<OtaExitBlockedEventDto | null>(null);

  readonly community: CommunityStore;
  readonly debug: DebugStore;
  readonly linuxUsb: LinuxUsbStore;
  readonly logs: LogsStore;
  readonly controlWriteQueue = new LatestWriteQueue();

  private transport: StudioTransport | null;
  private readonly injectedTransport: StudioTransport | null;
  private readonly toast?: ToastStore;
  private readonly isExternalOtaLocked?: () => boolean;
  private readonly onPreferencesSynced?: (prefs: VisualPreferencesDto) => void;
  private readonly onOtaStatusSynced?: (ota: OtaStatusDto) => void;
  private readonly onSnapshotSynced?: (snapshot: StudioSnapshotDto) => void;
  private readonly onDeviceContextReset?: (
    reason: DeviceContextResetReason,
    snapshot: StudioSnapshotDto,
  ) => void;
  private readonly deviceContextResetListeners = new Set<
    (reason: DeviceContextResetReason, snapshot: StudioSnapshotDto) => void
  >();
  private unsubs: Array<() => void> = [];
  private initGeneration = 0;
  private errorSeq = 0;
  private lastAppliedRevision = 0;
  private cachedPlatformInput: PlatformCapabilities | null = null;
  private cachedExtendedPlatform: ExtendedPlatformCapabilities | null = null;
  private readonly consoleStorageGate = new LatestRequestGate();
  protected readonly autoEqGate = new LatestRequestGate();
  protected readonly apoImportGate = new LatestRequestGate();
  private readonly inputController: InputSwitchController;
  private readonly commandRunner: DeviceCommandRunner;
  private readonly sliders: DeviceSliderController;
  protected readonly controlWrites: DeviceControlWrites;
  private previewPlatformOverride: ExtendedPlatformCapabilities | null =
    readInitialPreviewPlatformOverride();

  isOnline = $derived(this.snapshot.connected);
  connectionPhase = $derived.by<ConnectionPhase>(() => {
    if (this.snapshot.connected) return 'connected';
    if (this.retryingConnection) {
      return this.snapshot.connectionPhase === 'scanning' ? 'scanning' : 'connecting';
    }
    if (!this.hydrated) return 'connecting';
    return this.snapshot.connectionPhase ?? 'disconnected';
  });
  isConnecting = $derived(
    !this.isOnline &&
      (this.connectionPhase === 'connecting' || this.connectionPhase === 'scanning'),
  );
  discoveryHint = $derived<string | null>(this.snapshot.discoveryHint ?? null);
  hardwareError = $derived.by<CommandError | null>(() =>
    isHardwareLinkError(this.lastError) ? this.lastError : null,
  );
  capabilities = $derived<DeviceCapabilities>(this.snapshot.capabilities);
  platform = $derived<PlatformCapabilities>(this.snapshot.platform);
  extendedPlatform = $derived.by<ExtendedPlatformCapabilities>(() => {
    const rawPlatform = this.snapshot.platform;
    if (
      this.cachedPlatformInput &&
      this.cachedExtendedPlatform &&
      platformEqual(this.cachedPlatformInput, rawPlatform)
    ) {
      return this.cachedExtendedPlatform;
    }
    const resolved = resolveDeviceExtendedPlatform(rawPlatform);
    this.cachedPlatformInput = rawPlatform;
    this.cachedExtendedPlatform = resolved;
    return resolved;
  });
  private readonly flags = $derived.by(() => deriveDeviceFlags(this.snapshot));
  isOtaLocked = $derived(this.flags.isOtaLocked);
  protected get isOtaGuarded(): boolean {
    return this.isOtaLocked || Boolean(this.isExternalOtaLocked?.());
  }
  isAndroidTransportPending = $derived(
    checkAndroidTransportPending(this.extendedPlatform.os, this.isOnline, this.isPreviewMode),
  );
  flashWearOnPreGain = $derived(this.flags.flashWearOnPreGain);
  showStockFlashGuard = $derived(this.flags.showStockFlashGuard);
  stockVolumeNoticeKind = $derived(this.flags.stockVolumeNoticeKind);
  canReadMasterVolume = $derived(this.flags.canReadMasterVolume);
  canSwitchInput = $derived(this.flags.canSwitchInput);
  canControlMasterVolume = $derived(this.flags.canControlMasterVolume);
  isV2LiteUacVolumeOnly = $derived(this.flags.isV2LiteUacVolumeOnly);
  showLegacyV2VolumeHint = $derived(this.flags.showLegacyV2VolumeHint);
  canControlAutoSleep = $derived(this.flags.canControlAutoSleep);
  canControlOffTimer = $derived(this.flags.canControlOffTimer);
  isPureBleConnection = $derived(this.flags.isPureBleConnection);
  activeTransportLogLevel = $derived<'USB' | 'BLE'>(this.flags.activeTransportLogLevel);
  canControlLedRgb = $derived(this.flags.canControlLedRgb);
  canControlLedBlackout = $derived(this.flags.canControlLedBlackout);
  canControlBtGameMode = $derived(this.flags.canControlBtGameMode);
  canControlBootConfig = $derived(this.flags.canControlBootConfig);
  canControlBalanceAndMono = $derived(this.flags.canControlBalanceAndMono);
  canReverseLr = $derived(this.flags.canReverseLr);
  canUseBtAdvanced = $derived(this.flags.canUseBtAdvanced);
  canEditPeq = $derived(this.flags.canEditPeq);
  canWritePeqHardware = $derived(this.flags.canWritePeqHardware);
  canSwitchEqPreset = $derived(this.flags.canSwitchEqPreset);
  canTogglePromptTone = $derived(this.flags.canTogglePromptTone);
  canToggleLdac = $derived(this.flags.canToggleLdac);
  canTriggerDangerPowerOff = $derived(this.flags.canTriggerDangerPowerOff);
  isDebugTrack = $derived(this.flags.isDebugTrack);
  canUseUsbDebug = $derived(this.flags.canUseUsbDebug);
  usbKeepaliveEnabled = $derived(
    ((this.snapshot.bootConfig?.v2_flags ?? 0) & V2_FLAG_USB_KEEPALIVE) !== 0,
  );
  telemetryCodecLabel = $derived(decodeBtCodecLabel(this.vuTelemetry?.bt_codec));
  displayedInputSource = $derived<InputSource>(
    this.pendingInputSource ?? this.snapshot.inputSource,
  );
  activeInputMeta = $derived(INPUT_SOURCE_MAP[this.displayedInputSource]);
  displayedVolume = $derived(this.pendingVolume ?? this.snapshot.masterVolume);
  displayedBalanceDb = $derived(this.pendingBalanceDb ?? this.snapshot.lrBalanceDb);
  displayedLedBrightness = $derived(this.pendingLedBrightness ?? this.snapshot.led.brightness);
  effectiveLedHex = $derived(
    this.displayedLedBrightness === 0
      ? 'var(--color-studio-elevated)'
      : this.snapshot.led.mode === 'custom_rgb' || this.snapshot.led.mode === 'vu_rhythm'
        ? rgbToHex(this.snapshot.led.r, this.snapshot.led.g, this.snapshot.led.b)
        : INPUT_SOURCE_MAP[this.displayedInputSource].ledColorHex,
  );
  assistantMood = $derived<AssistantMood>(this.resolveAssistantMood(DEFAULT_THEME_ID));

  constructor(options: DeviceStoreOptions) {
    super();
    this.injectedTransport = options.transport ?? null;
    this.transport = options.transport ?? null;
    this.isPreviewMode = options.transport
      ? options.transport.isPreview
      : (import.meta.env.DEV || __MM3A_DEV_BUNDLE__) && !isTauriRuntime();
    this.logs = options.logs;
    this.toast = options.toast;
    this.isExternalOtaLocked = options.isExternalOtaLocked;
    this.onPreferencesSynced = options.onPreferencesSynced;
    this.onOtaStatusSynced = options.onOtaStatusSynced;
    this.onSnapshotSynced = options.onSnapshotSynced;
    this.onDeviceContextReset = options.onDeviceContextReset;
    const wired = createDeviceControllers({
      actionHost: this,
      logs: this.logs,
      controlWriteQueue: this.controlWriteQueue,
      existing: {
        community: options.community,
        debug: options.debug,
        linuxUsb: options.linuxUsb,
      },
      getTransport: () => this.transport,
      getSnapshot: () => this.snapshot,
      getIsOnline: () => this.isOnline,
      getIsPureBle: () => this.isPureBleConnection,
      getLastError: () => this.lastError,
      nextErrorSeq: () => ++this.errorSeq,
      getErrorSeq: () => this.errorSeq,
      clearError: () => {
        this.lastError = null;
      },
      recordError: (err) => this.recordError(err),
      applySnapshot: (snap) => this.applySnapshot(snap),
      refreshSnapshotSilent: () => {
        void this.refreshSnapshot({ silent: true });
      },
      refreshSnapshot: () => this.refreshSnapshot(),
      notify: (notice) => this.notify(notice),
      isLinuxOs: () => this.extendedPlatform.os === 'linux',
      getCanControlVolume: () => this.canControlMasterVolume,
      getCanControlBalance: () => this.canControlBalanceAndMono,
      getCanControlLed: () => this.canControlLedRgb,
      getCanControlLedBlackout: () => this.canControlLedBlackout,
      getFlashWearOnPreGain: () => this.flashWearOnPreGain,
      getVolumeUnmuteOnUp: () => this.volumeUnmuteOnUp,
      getDisplayedLedBrightness: () => this.displayedLedBrightness,
      getSwitchPersistenceMode: (id) => this.getSwitchPersistenceMode(id),
      shouldPersistControl: (id) => this.shouldPersistControl(id),
      getPendingVolume: () => this.pendingVolume,
      setPendingVolume: (v) => {
        this.pendingVolume = v;
      },
      getPendingBalance: () => this.pendingBalanceDb,
      setPendingBalance: (v) => {
        this.pendingBalanceDb = v;
      },
      getPendingLed: () => this.pendingLedBrightness,
      setPendingLed: (v) => {
        this.pendingLedBrightness = v;
      },
      setPendingInput: (input) => {
        this.pendingInputSource = input;
      },
      setInputBusy: (busy) => {
        this.inputSwitchBusy = busy;
      },
      setVolumeDeltaNotice: (n) => {
        this.lastVolumeDeltaNotice = n;
      },
      applyRemoteCommunityPeqBands: (bands, preGainDb, persist, title, presetId) =>
        this.applyRemoteCommunityPeqBands(bands, preGainDb, persist, title, presetId),
    });
    this.community = wired.community;
    this.debug = wired.debug;
    this.linuxUsb = wired.linuxUsb;
    this.inputController = wired.inputController;
    this.commandRunner = wired.commandRunner;
    this.sliders = wired.sliders;
    this.controlWrites = wired.controlWrites;
    if (this.transport) {
      this.community.attachTransport(this.transport);
      this.debug.attachTransport(this.transport);
      this.linuxUsb.attachTransport(this.transport);
    }
    if (this.previewPlatformOverride) {
      this.snapshot = decorateSnapshotWithPlatformOverride(
        this.snapshot,
        this.previewPlatformOverride,
      );
    }
  }

  resolveAssistantMood(theme: StudioThemeId = DEFAULT_THEME_ID, now?: Date): AssistantMood {
    if (theme === 'vdsf-overdrive') return 'secret_overdrive';
    if (!this.isOnline) return 'calm';
    return deriveAssistantMood({
      theme,
      activeSection: this.activeSection,
      snapshot: this.snapshot,
      now,
    });
  }

  resolveMascotExpression(
    options: {
      theme?: StudioThemeId;
      otaPhase?: string;
      vuLevel?: number;
      audioReactive?: boolean;
      tapped?: boolean;
      now?: Date;
    } = {},
  ): MascotExpression {
    const theme = options.theme ?? DEFAULT_THEME_ID;
    return deriveMascotExpression({
      baseMood: this.resolveAssistantMood(theme, options.now),
      snapshot: this.snapshot,
      activeSection: this.activeSection,
      theme,
      ...options,
    });
  }

  getTransport(): StudioTransport | null {
    return this.transport;
  }

  async init(options?: { passive?: boolean }): Promise<StudioTransport | null> {
    const gen = ++this.initGeneration;
    this.teardownListeners();
    this.hydrated = false;
    this.lastAppliedRevision = 0;
    this.lastError = null;
    try {
      return await bootstrapDeviceTransport({
        injectedTransport: this.injectedTransport,
        logs: this.logs,
        passive: options?.passive === true,
        isCurrent: () => gen === this.initGeneration,
        onTransportReady: (transport, activeUnsubs) => {
          this.transport = transport;
          this.isPreviewMode = transport.isPreview;
          this.community.attachTransport(transport);
          this.debug.attachTransport(transport);
          this.linuxUsb.attachTransport(transport);
          this.unsubs = activeUnsubs;
        },
        onStorageReload: (scope) => this.reloadFromStorage(scope),
        onSnapshot: (incoming, opts) => {
          this.applySnapshot(incoming, opts);
        },
        onVuTelemetry: (vu) => {
          this.applyVuTelemetry(vu);
        },
        onNavigate: (tab) => {
          if (!this.navigateSection(tab)) {
            this.activeSection = 'firmware';
          }
        },
        onPowerLifecycle: (status) => {
          this.powerLifecycle = status;
        },
        onOtaExitBlocked: (evt) => {
          this.lastOtaExitBlockedEvent = evt;
          this.activeSection = 'firmware';
          this.toast?.pushOtaExitBlocked(evt.holdRemainingMs);
          this.logs.push(
            'WARN',
            'OTA_GUARD',
            `Exit blocked during OTA phase=${evt.phase} (${evt.blocksSent}/${evt.totalBlocks}, holdRemainingMs=${evt.holdRemainingMs})`,
          );
        },
        onAfterInitialSnapshot: () => {
          void this.refreshLinuxUsbPermission();
        },
      });
    } catch (err) {
      if (gen === this.initGeneration) {
        const n = normalizeCommandError(err);
        this.lastError = n;
        this.logs.push('WARN', 'INIT', `${n.code}: ${n.message}`);
      }
      return null;
    } finally {
      if (gen === this.initGeneration) this.hydrated = true;
    }
  }

  destroy(): void {
    this.initGeneration += 1;
    this.consoleStorageGate.invalidate();
    this.autoEqGate.invalidate();
    this.apoImportGate.invalidate();
    this.teardownListeners();
    this.community.destroy();
    this.debug.destroy();
    this.linuxUsb.destroy();
    this.clearTransientControlState();
    this.commandRunner.clearTimers();
  }

  private teardownListeners(): void {
    for (const fn of this.unsubs) fn();
    this.unsubs = [];
  }

  private clearTransientControlState(): void {
    this.sliders.clear();
    this.inputController.clear();
    this.controlWrites.clear();
    this.controlWriteQueue.clearPending();
  }

  subscribeDeviceContextReset(
    listener: (reason: DeviceContextResetReason, snapshot: StudioSnapshotDto) => void,
  ): () => void {
    this.deviceContextResetListeners.add(listener);
    return () => {
      this.deviceContextResetListeners.delete(listener);
    };
  }

  async reloadFromStorage(scope: 'all' | 'console' | 'favorites' = 'all'): Promise<void> {
    const transport = this.transport;
    if (!transport) return;
    const tasks: Promise<void>[] = [];
    if (scope === 'all' || scope === 'console') {
      tasks.push(
        reloadConsoleStorage({
          transport,
          gate: this.consoleStorageGate,
          logs: this.logs,
          setVolumeControlMode: (mode) => {
            this.volumeControlMode = mode;
          },
          setVolumeUnmuteOnUp: (enabled) => {
            this.volumeUnmuteOnUp = enabled;
          },
          setSwitchPersistenceModes: (modes) => {
            this.switchPersistenceModes = modes;
          },
        }),
      );
    }
    if (scope === 'all' || scope === 'favorites')
      tasks.push(this.community.reloadFavoritesFromStorage());
    if (tasks.length > 0) await Promise.all(tasks);
  }

  private persistConsoleKv<T>(key: string, value: T, rollback: () => void, label: string): void {
    persistConsoleKvEntry({
      transport: this.transport,
      logs: this.logs,
      key,
      value,
      label,
      rollback,
      onError: (err) => this.recordError(err),
    });
  }

  setVolumeControlMode(mode: VolumeControlMode): void {
    if (this.volumeControlMode === mode) return;
    const prev = this.volumeControlMode;
    this.volumeControlMode = mode;
    this.persistConsoleKv(
      KV_KEY_VOLUME_CONTROL_MODE,
      mode,
      () => {
        if (this.volumeControlMode === mode) this.volumeControlMode = prev;
      },
      'volumeControlMode',
    );
  }

  setVolumeUnmuteOnUp(enabled: boolean): void {
    if (this.volumeUnmuteOnUp === enabled) return;
    const prev = this.volumeUnmuteOnUp;
    this.volumeUnmuteOnUp = enabled;
    this.persistConsoleKv(
      KV_KEY_VOLUME_UNMUTE_ON_UP,
      enabled,
      () => {
        if (this.volumeUnmuteOnUp === enabled) this.volumeUnmuteOnUp = prev;
      },
      'volumeUnmuteOnUp',
    );
  }

  setPreviewPlatformOverride(override: ExtendedPlatformCapabilities | null): void {
    if (!(import.meta.env.DEV || __MM3A_DEV_BUNDLE__) && isTauriRuntime()) return;
    this.previewPlatformOverride = override ? { ...override } : null;
    if (override) {
      const nextRev = Math.max(this.snapshot.revision, this.lastAppliedRevision) + 1;
      this.snapshot = decorateSnapshotWithPlatformOverride(
        { ...this.snapshot, revision: nextRev },
        this.previewPlatformOverride,
      );
      this.lastAppliedRevision = nextRev;
    }
  }

  applyVuTelemetry(incoming: StereoVuTelemetry | null): boolean {
    if (vuEqual(this.vuTelemetry, incoming)) return false;
    this.vuTelemetry = incoming;
    return true;
  }

  applySnapshot(incoming: StudioSnapshotDto, options?: { forceRehydrate?: boolean }): boolean {
    const result = evaluateIncomingSnapshot({
      prev: this.snapshot,
      incoming,
      wasHydrated: this.hydrated,
      forceRehydrate: options?.forceRehydrate === true,
      lastAppliedRevision: this.lastAppliedRevision,
      previewPlatformOverride: this.previewPlatformOverride,
    });
    if (result.kind === 'stale') return false;
    const { effective } = result;
    this.lastAppliedRevision = Math.max(this.lastAppliedRevision, effective.revision);
    if (effective.connected && isHardwareLinkError(this.lastError)) this.lastError = null;
    if (result.kind === 'vu_only') {
      this.applyVuTelemetry(effective.vu);
      return true;
    }
    this._snapshot = effective;
    this.applyVuTelemetry(effective.vu);
    if (result.resetReason) {
      this.clearTransientControlState();
      this.onDeviceContextReset?.(result.resetReason, effective);
      for (const listener of this.deviceContextResetListeners)
        listener(result.resetReason, effective);
    }
    if (result.notifyPrefs) this.onPreferencesSynced?.(effective.preferences);
    if (result.notifyOta) this.onOtaStatusSynced?.(effective.ota);
    if (result.notifyDevice) this.onSnapshotSynced?.(effective);
    return true;
  }

  clearError(): void {
    this.lastError = null;
  }
  navigateSection(next: NavSection): boolean {
    if (next !== 'firmware' && this.isOtaLocked) {
      this.toast?.pushNotice({ kind: 'ota_navigation_locked' });
      this.logs.push('WARN', 'OTA_GUARD', `Navigation to ${next} blocked while OTA active`);
      return false;
    }
    this.activeSection = next;
    return true;
  }

  reportError(err: CommandError): void {
    this.recordError(err);
  }
  private recordError(err: CommandError): void {
    this.errorSeq += 1;
    this.lastError = err;
    this.toast?.pushError(err);
  }

  notify(notice: ActionNotice): void {
    this.lastActionNotice = notice;
    if (notice.kind === 'glass_mode_changed' || notice.kind === 'glass_intensity_changed') return;
    this.toast?.pushNotice(notice);
  }

  runCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
    options?: { skipDisconnectRefresh?: boolean },
  ): Promise<boolean> {
    return this.commandRunner.runCommand(logSource, action, onSuccess, options);
  }

  runTransportQuery<T>(
    logSource: string,
    action: (transport: StudioTransport) => Promise<T>,
    isCurrent?: () => boolean,
  ): Promise<T | null> {
    return this.commandRunner.runTransportQuery(logSource, action, isCurrent);
  }

  async refreshSnapshot(options?: { silent?: boolean }): Promise<void> {
    if (this.isOtaGuarded) {
      return;
    }
    const wasOnline = this.isOnline;
    const trackRetrySpinner = options?.silent !== true;
    if (trackRetrySpinner) {
      this.retryingConnection = true;
    }
    try {
      await refreshDeviceSnapshotAction({
        runCommand: (s, a, ok, o) => this.runCommand(s, a, ok, o),
        logs: this.logs,
        silent: options?.silent === true,
        onRefreshed: (snap) => {
          if (snap.connected) {
            this.notify({ kind: wasOnline ? 'snapshot_refreshed' : 'connection_restored' });
          } else {
            this.notify({ kind: 'connection_not_found' });
          }
        },
        afterRefresh: () => {
          void this.refreshLinuxUsbPermission();
        },
      });
    } finally {
      if (trackRetrySpinner) {
        this.retryingConnection = false;
      }
    }
  }

  setInputSource(input: InputSource): Promise<void> {
    return this.inputController.request(input);
  }

  beginVolumeDrag(): void {
    if (this.canControlMasterVolume) this.sliders.volumeLane.beginDrag();
  }
  endVolumeDrag(commitValue?: number, options?: { cancelled?: boolean }): Promise<void> {
    return this.sliders.endVolumeDrag(commitValue, options);
  }
  previewMasterVolume(volume: number): void {
    this.sliders.previewVolume(volume);
  }
  setMasterVolume(volume: number, persist = false): Promise<boolean> {
    return this.sliders.setVolume(volume, persist);
  }
  commitMasterVolume(volume: number): Promise<boolean> {
    return this.sliders.setVolume(volume, this.shouldPersistControl('master_volume'));
  }
  stepMasterVolume(delta: number): Promise<boolean> {
    return this.sliders.stepVolume(delta);
  }
  beginBalanceDrag(): void {
    if (this.canControlBalanceAndMono) this.sliders.balanceLane.beginDrag();
  }
  endBalanceDrag(commitValue?: number): Promise<void> {
    return this.sliders.endBalanceDrag(commitValue);
  }
  previewLrBalance(balanceDb: number): void {
    this.sliders.previewBalance(balanceDb);
  }
  setLrBalance(balanceDb: number, persist?: boolean): Promise<boolean> {
    return this.sliders.setBalance(balanceDb, persist);
  }
  beginLedBrightnessDrag(): void {
    if (this.canControlLedRgb) this.sliders.ledLane.beginDrag();
  }
  endLedBrightnessDrag(commitValue?: number): Promise<void> {
    return this.sliders.endLedDrag(commitValue);
  }
  previewLedBrightness(brightness: number): void {
    this.sliders.previewLed(brightness);
  }
  commitLedBrightness(brightness: number, persist?: boolean): Promise<boolean> {
    return this.sliders.commitLed(brightness, persist);
  }

  private shouldPersistControl(id: 'master_volume' | 'lr_balance' | 'led_state'): boolean {
    const entry = policyEntryForTrack(id, this.snapshot.firmwareTrack, {
      pureBle: this.isPureBleConnection,
    });
    return (
      entry.policy === 'persistent_only' ||
      (entry.policy === 'dual_mode' && this.getSwitchPersistenceMode(id) === 'persistent')
    );
  }

  toggleMute(): Promise<boolean> {
    return this.controlWrites.toggleMute();
  }

  getSwitchPersistenceMode(id: SwitchControlId): SwitchPersistenceMode {
    return resolveSwitchPersistenceMode(
      id,
      this.switchPersistenceModes[id],
      this.snapshot.firmwareTrack,
      { pureBle: this.isPureBleConnection },
    );
  }
  setSwitchPersistenceMode(id: SwitchControlId, mode: SwitchPersistenceMode): boolean {
    if (
      !canUsePersistenceMode(id, mode, this.snapshot.firmwareTrack, {
        pureBle: this.isPureBleConnection,
      })
    )
      return false;
    if (this.switchPersistenceModes[id] === mode) return true;
    const prev = this.switchPersistenceModes;
    const next = { ...prev, [id]: mode };
    this.switchPersistenceModes = next;
    this.persistConsoleKv(
      KV_KEY_SWITCH_PERSISTENCE_MODES,
      next,
      () => {
        if (this.switchPersistenceModes === next) this.switchPersistenceModes = prev;
      },
      'switchPersistenceModes',
    );
    return true;
  }
  applySwitchWithPersistence(
    action: SwitchActionPayload,
    explicitMode?: SwitchPersistenceMode,
  ): Promise<boolean> {
    const mode = explicitMode ?? this.getSwitchPersistenceMode(action.switchId);
    return this.runCommand(
      'SWITCH_POLICY',
      (t) => t.setSwitchWithPersistence({ action, persistence: mode }),
      (snap) =>
        this.logs.push(
          'INFO',
          'SWITCH_POLICY',
          `${action.switchId} mode=${mode} rev=${snap.revision}`,
        ),
    );
  }

  toggleLedBlackout(blackout?: boolean): Promise<boolean> {
    return this.controlWrites.toggleLedBlackout(blackout);
  }
  updateLed(partial: Partial<LedConfig>): Promise<boolean> {
    return this.controlWrites.updateLed(partial);
  }
  updateSleep(partial: Partial<SleepConfig>): Promise<boolean> {
    return this.controlWrites.updateSleep(partial);
  }
}

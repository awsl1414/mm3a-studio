import {
  clampPreGainDb,
  createDisconnectedSnapshot,
  DEFAULT_THEME_ID,
  decodeBtCodecLabel,
  INPUT_SOURCE_MAP,
  LED_DEFAULTS,
  LR_BALANCE_LIMITS,
  PEQ_LIMITS,
  rgbToHex,
  UI_THROTTLE_MS,
  V2_FLAG_USB_KEEPALIVE,
} from '../constants';
import { deriveAssistantMood, deriveMascotExpression } from '../easter-eggs';
import { recommendedPreGainDb } from '../peq-math';
import {
  type ExtendedPlatformCapabilities,
  parsePreviewPlatformQuery,
  resolveExtendedPlatformCapabilities,
} from '../platform-registry';
import {
  canUsePersistenceMode,
  createDefaultSwitchPersistenceModes,
  policyEntryForTrack,
  resolveSwitchPersistenceMode,
  type SwitchControlId,
  type SwitchPersistenceMode,
} from '../switch-policy';
import { isTauriRuntime, normalizeCommandError, type StudioTransport } from '../transport';
import { resolveStudioTransport } from '../transport-factory';
import type {
  ActionNotice,
  ApoImportResult,
  AssistantMood,
  AutoEqSolveRequest,
  AutoEqSolveResult,
  CommandError,
  CommunityCommentDto,
  CommunityLoginRequest,
  CommunityPreset,
  CommunityPresetRemoteDto,
  CommunityRegion,
  CommunityRegisterRequest,
  CommunityRegisterResultDto,
  CommunityScope,
  CommunitySessionDto,
  CommunitySortMode,
  CommunityTagDto,
  DebugRamSnapshotDto,
  DeviceCapabilities,
  EqPreset,
  FirmwareTrack,
  I2cRegisterSnapshot,
  InputSource,
  LedConfig,
  LinuxUsbAuthResultDto,
  LinuxUsbPermissionStatusDto,
  MascotExpression,
  NavSection,
  OtaExitBlockedEventDto,
  OtaStatusDto,
  PeqBand,
  PlatformCapabilities,
  PowerLifecycleStatusDto,
  PublishPresetRequest,
  SleepConfig,
  StereoVuTelemetry,
  StudioSnapshotDto,
  StudioThemeId,
  SwitchActionPayload,
  VisualPreferencesDto,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';
import { CommunityStore } from './community.svelte';
import { DebugStore } from './debug.svelte';
import { LinuxUsbStore } from './linux-usb.svelte';
import type { LogsStore } from './logs.svelte';
import type { ToastStore } from './toast.svelte';

const KV_KEY_VOLUME_CONTROL_MODE = 'console.volume_control_mode';
const KV_KEY_VOLUME_UNMUTE_ON_UP = 'console.volume_unmute_on_up';
const VOLUME_DELTA_NOTICE_TTL_MS = 2_800;
const DISCONNECT_REFRESH_DEBOUNCE_MS = 150;
const INPUT_SWITCH_INTENT_DEBOUNCE_MS = 120;
const PURE_BLE_SWITCH_TAIL_WINDOW_MS = 2_000;
const PURE_BLE_RETRY_BACKOFF_MS = 350;

const HARDWARE_LINK_ERROR_CODES = new Set<CommandError['code']>([
  'TRANSPORT_IO',
  'DEVICE_NOT_FOUND',
  'DAEMON_UNAVAILABLE',
  'IDENTITY_REJECTED',
  'PROTOCOL_ERROR',
]);

const NON_HARDWARE_LINK_REASONS = new Set<string>([
  'hid_debug_requires_usb',
  'acm_i2c_debug_guard',
  'acm8625s_debug_guard_blocked',
  'acm8625s_i2c_nack',
  'ble_guard_non_bt_rejected',
  'lr_reverse_temporary_requires_usb',
  'flash_wear_guard',
  'unsupported_capability',
  'dangerous_confirm_required',
  'dangerous_action_unconfirmed',
  'multipoint_ldac_mutex',
  'multipoint_ldac_conflict',
]);

export type VolumeControlMode = 'absolute' | 'relative';

export interface VolumeDeltaNotice {
  delta: number;
  resultVolume: number;
  ts: number;
}

export type DeviceContextResetReason = 'disconnected' | 'track_changed';

export interface DeviceStoreOptions {
  transport?: StudioTransport;
  logs: LogsStore;
  toast?: ToastStore;
  community?: CommunityStore;
  debug?: DebugStore;
  linuxUsb?: LinuxUsbStore;
  onPreferencesSynced?: (prefs: VisualPreferencesDto) => void;
  onOtaStatusSynced?: (ota: OtaStatusDto) => void;
  onSnapshotSynced?: (snapshot: StudioSnapshotDto) => void;
  onDeviceContextReset?: (reason: DeviceContextResetReason, snapshot: StudioSnapshotDto) => void;
}

function vuEqual(a: StereoVuTelemetry | null, b: StereoVuTelemetry | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return shallowRecordEqual(a, b);
}

function otaStatusEqual(a: OtaStatusDto, b: OtaStatusDto): boolean {
  if (a === b) return true;
  return (
    a.phase === b.phase &&
    a.blocksSent === b.blocksSent &&
    a.totalBlocks === b.totalBlocks &&
    a.minPostCommitHoldMs === b.minPostCommitHoldMs &&
    a.holdRemainingMs === b.holdRemainingMs &&
    a.lastError === b.lastError
  );
}

function platformEqual(a: PlatformCapabilities, b: PlatformCapabilities): boolean {
  return shallowRecordEqual(a, b);
}

function shallowRecordEqual<T extends object>(a: T, b: T): boolean {
  if (a === b) return true;
  const keysA = Object.keys(a) as Array<keyof T>;
  const keysB = Object.keys(b) as Array<keyof T>;
  if (keysA.length !== keysB.length) return false;
  for (const key of keysA) {
    if (a[key] !== b[key]) return false;
  }
  return true;
}

function peqBandsEqual(a: readonly PeqBand[], b: readonly PeqBand[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    const ba = a[i];
    const bb = b[i];
    if (
      ba.index !== bb.index ||
      ba.freq_hz !== bb.freq_hz ||
      ba.q !== bb.q ||
      ba.gain_db !== bb.gain_db ||
      ba.filter_type !== bb.filter_type
    ) {
      return false;
    }
  }
  return true;
}

function visualPreferencesEqual(a: VisualPreferencesDto, b: VisualPreferencesDto): boolean {
  if (a === b) return true;
  if (
    a.theme !== b.theme ||
    a.appearanceMode !== b.appearanceMode ||
    a.locale !== b.locale ||
    (a.activeThemeId ?? null) !== (b.activeThemeId ?? null) ||
    a.overdriveUnlocked !== b.overdriveUnlocked ||
    a.pureMonitorMode !== b.pureMonitorMode ||
    a.minimizeToTray !== b.minimizeToTray ||
    a.launchAtLogin !== b.launchAtLogin ||
    a.autoReconnectOnWake !== b.autoReconnectOnWake ||
    a.popoverPinned !== b.popoverPinned ||
    a.popoverAutoHideOnBlur !== b.popoverAutoHideOnBlur ||
    a.ambientEffect !== b.ambientEffect ||
    a.ambientEffectIntensity !== b.ambientEffectIntensity ||
    a.festiveEasterEggsEnabled !== b.festiveEasterEggsEnabled ||
    a.glassMode !== b.glassMode ||
    a.glassIntensity !== b.glassIntensity
  ) {
    return false;
  }
  const na = a.notifications;
  const nb = b.notifications;
  if (
    Boolean(na) !== Boolean(nb) ||
    (na &&
      nb &&
      (na.enabled !== nb.enabled ||
        na.trayMinimizeHintShown !== nb.trayMinimizeHintShown ||
        (na.lastGreetingNoticeKey ?? null) !== (nb.lastGreetingNoticeKey ?? null) ||
        !shallowRecordEqual(na.categories, nb.categories)))
  ) {
    return false;
  }
  const ua = a.appUpdate;
  const ub = b.appUpdate;
  if (
    Boolean(ua) !== Boolean(ub) ||
    (ua &&
      ub &&
      (ua.autoCheckOnStartup !== ub.autoCheckOnStartup ||
        ua.includePrereleases !== ub.includePrereleases ||
        (ua.skippedVersion ?? null) !== (ub.skippedVersion ?? null)))
  ) {
    return false;
  }
  const ca = a.customThemes ?? [];
  const cb = b.customThemes ?? [];
  if (ca.length !== cb.length) return false;
  for (let i = 0; i < ca.length; i += 1) {
    const ta = ca[i];
    const tb = cb[i];
    if (
      ta.id !== tb.id ||
      ta.name !== tb.name ||
      !shallowRecordEqual(ta.variants.light, tb.variants.light) ||
      !shallowRecordEqual(ta.variants.dark, tb.variants.dark)
    ) {
      return false;
    }
  }
  return true;
}

function deviceFieldsEqual(a: StudioSnapshotDto, b: StudioSnapshotDto): boolean {
  if (a === b) return true;
  return (
    a.connected === b.connected &&
    a.transportMode === b.transportMode &&
    a.canControlOffTimer === b.canControlOffTimer &&
    a.deviceName === b.deviceName &&
    a.firmwareVersion === b.firmwareVersion &&
    a.firmwareTrack === b.firmwareTrack &&
    a.inputSource === b.inputSource &&
    a.masterVolume === b.masterVolume &&
    a.masterVolumeMax === b.masterVolumeMax &&
    a.volumeDb === b.volumeDb &&
    a.muted === b.muted &&
    a.lrReverse === b.lrReverse &&
    a.lrBalanceDb === b.lrBalanceDb &&
    a.monoDownmix === b.monoDownmix &&
    a.btGameMode === b.btGameMode &&
    a.eqPreset === b.eqPreset &&
    a.preGainDb === b.preGainDb &&
    a.ldacEnabled === b.ldacEnabled &&
    a.multipointEnabled === b.multipointEnabled &&
    a.promptToneMuted === b.promptToneMuted &&
    shallowRecordEqual(a.capabilities, b.capabilities) &&
    platformEqual(a.platform, b.platform) &&
    peqBandsEqual(a.peqBands, b.peqBands) &&
    shallowRecordEqual(a.led, b.led) &&
    shallowRecordEqual(a.sleep, b.sleep) &&
    shallowRecordEqual(a.bootConfig, b.bootConfig) &&
    shallowRecordEqual(a.stream, b.stream) &&
    shallowRecordEqual(a.diagnostics, b.diagnostics)
  );
}

interface QueuedWriteLane {
  inFlight: boolean;
  pendingTask: (() => Promise<boolean>) | null;
  pendingResolvers: Array<(ok: boolean) => void>;
}

/** 按命令域 key 串行化的单飞 latest-wins 写入队列，防止快速连点乱序或读旧值。 */
class LatestWriteQueue {
  private readonly lanes = new Map<string, QueuedWriteLane>();

  enqueue(key: string, task: () => Promise<boolean>): Promise<boolean> {
    let lane = this.lanes.get(key);
    if (!lane) {
      lane = {
        inFlight: false,
        pendingTask: null,
        pendingResolvers: [],
      };
      this.lanes.set(key, lane);
    }
    if (lane.inFlight) {
      lane.pendingTask = task;
      return new Promise<boolean>((resolve) => {
        lane.pendingResolvers.push(resolve);
      });
    }
    lane.inFlight = true;
    return new Promise<boolean>((resolveFirst) => {
      void (async () => {
        let currentTask: (() => Promise<boolean>) | null = task;
        let currentResolvers: Array<(ok: boolean) => void> = [resolveFirst];
        try {
          while (currentTask !== null) {
            const exec = currentTask;
            const resolvers = currentResolvers;
            currentTask = null;
            currentResolvers = [];
            let ok = false;
            try {
              ok = await exec();
            } catch {
              ok = false;
            }
            for (const resolve of resolvers) {
              resolve(ok);
            }
            if (lane.pendingTask !== null) {
              currentTask = lane.pendingTask;
              currentResolvers = lane.pendingResolvers;
              lane.pendingTask = null;
              lane.pendingResolvers = [];
            }
          }
        } finally {
          lane.inFlight = false;
          if (lane.pendingResolvers.length > 0) {
            const leftover = lane.pendingResolvers;
            lane.pendingResolvers = [];
            lane.pendingTask = null;
            for (const resolve of leftover) {
              resolve(false);
            }
          }
        }
      })();
    });
  }

  hasPending(key: string): boolean {
    return this.lanes.get(key)?.pendingTask != null;
  }

  clearPending(): void {
    for (const lane of this.lanes.values()) {
      lane.pendingTask = null;
      const resolvers = lane.pendingResolvers;
      lane.pendingResolvers = [];
      for (const resolve of resolvers) {
        resolve(false);
      }
    }
  }
}

export class DeviceStore {
  private _snapshot = $state.raw<StudioSnapshotDto>(createDisconnectedSnapshot());
  /** 独立高频 VU 电平切片，避免 20Hz 电平推流替换主快照引发全应用重算。 */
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
  lastError = $state<CommandError | null>(null);
  lastActionNotice = $state<ActionNotice | null>(null);
  activeSection = $state<NavSection>('console');
  isPreviewMode = $state<boolean>(false);

  /** 高频滑块拖动期间的本地即时预览值，避免每次 oninput 阻塞等待 IPC。 */
  pendingVolume = $state<number | null>(null);
  pendingBalanceDb = $state<number | null>(null);
  pendingLedBrightness = $state<number | null>(null);
  /** 快速连续点击输入源时的乐观选中值与在途状态（single-flight latest-wins 合并）。 */
  pendingInputSource = $state<InputSource | null>(null);
  inputSwitchBusy = $state<boolean>(false);

  /** 主控台音量控制模式（绝对目标定位 vs 相对原子步进），经宿主 L2 存储跨窗同步。 */
  volumeControlMode = $state<VolumeControlMode>('absolute');
  /** 相对步进模式下：静音态调大音量时是否自动取消静音，经宿主 L2 存储跨窗同步。 */
  volumeUnmuteOnUp = $state<boolean>(true);
  /** 相对步进完成后的短暂增量回执（如 +2 -> 14/16）。 */
  lastVolumeDeltaNotice = $state<VolumeDeltaNotice | null>(null);

  /** 单一策略表驱动的各开关「临时生效 vs 持久保存」当前选择状态。 */
  switchPersistenceModes = $state<Record<SwitchControlId, SwitchPersistenceMode>>(
    createDefaultSwitchPersistenceModes(),
  );
  powerLifecycle = $state<PowerLifecycleStatusDto | null>(null);
  lastOtaExitBlockedEvent = $state<OtaExitBlockedEventDto | null>(null);

  readonly community: CommunityStore;
  readonly debug: DebugStore;
  readonly linuxUsb: LinuxUsbStore;

  private transport: StudioTransport | null;
  private readonly injectedTransport: StudioTransport | null;
  private readonly logs: LogsStore;
  private readonly toast?: ToastStore;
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
  private unlistenSnapshot: (() => void) | null = null;
  private unlistenVuTelemetry: (() => void) | null = null;
  private unlistenNavigate: (() => void) | null = null;
  private unlistenPower: (() => void) | null = null;
  private unlistenOtaExitBlocked: (() => void) | null = null;
  private unlistenStorageChanged: (() => void) | null = null;
  private volumeDeltaNoticeTimer: ReturnType<typeof setTimeout> | null = null;
  private initGeneration = 0;
  private errorSeq = 0;
  private lastAppliedRevision = 0;
  private cachedPlatformInput: PlatformCapabilities | null = null;
  private cachedExtendedPlatform: ExtendedPlatformCapabilities | null = null;

  private readonly consoleStorageGate = new LatestRequestGate();
  private readonly autoEqGate = new LatestRequestGate();
  private readonly apoImportGate = new LatestRequestGate();
  private readonly controlWriteQueue = new LatestWriteQueue();

  private pendingMute: boolean | null = null;
  private pendingLrReverse: boolean | null = null;
  private pendingMonoDownmix: boolean | null = null;
  private pendingBtGameMode: boolean | null = null;
  private pendingPromptToneMuted: boolean | null = null;
  private pendingLdac: boolean | null = null;
  private pendingLedState: LedConfig | null = null;
  private pendingSleepState: SleepConfig | null = null;

  // 三组高频滑块（主音量 / 左右平衡 / LED 亮度）的 single-flight + seq + 拖动指针锁
  private volumeThrottleTimer: ReturnType<typeof setTimeout> | null = null;
  private volumeSeq = 0;
  private volumeLastDispatchedSeq = 0;
  private volumeDragging = false;
  private volumeInFlight = false;
  private volumeQueued: { value: number; seq: number; persist: boolean } | null = null;
  private volumeFlushPromise: Promise<boolean> | null = null;

  private balanceThrottleTimer: ReturnType<typeof setTimeout> | null = null;
  private balanceSeq = 0;
  private balanceLastDispatchedSeq = 0;
  private balanceDragging = false;
  private balanceInFlight = false;
  private balanceQueued: { value: number; seq: number; persist: boolean } | null = null;
  private balanceFlushPromise: Promise<boolean> | null = null;

  private ledThrottleTimer: ReturnType<typeof setTimeout> | null = null;
  private ledSeq = 0;
  private ledLastDispatchedSeq = 0;
  private ledDragging = false;
  private ledInFlight = false;
  private ledQueued: { value: number; seq: number; persist: boolean } | null = null;
  private ledFlushPromise: Promise<boolean> | null = null;
  private lastNonZeroLedBrightness: number = LED_DEFAULTS.DEFAULT_BRIGHTNESS;

  // 输入源 120 ms 意图合并防抖 + single-flight latest-wins 队列与断连防抖同步定时器
  private inputSwitchInFlight = false;
  private inputSwitchQueued: InputSource | null = null;
  private inputSwitchFlushPromise: Promise<void> | null = null;
  private inputSwitchDebounceTimer: ReturnType<typeof setTimeout> | null = null;
  private inputSwitchDebounceTarget: InputSource | null = null;
  private inputSwitchDebounceWaiters: Array<() => void> = [];
  private lastPureBleInputSwitchAt = 0;
  private disconnectRefreshTimer: ReturnType<typeof setTimeout> | null = null;

  isOnline = $derived(this.snapshot.connected);
  /**
   * 仅反映音箱真实硬件连接/传输异常，严格隔离参数校验（`INVALID_ARGS`）、能力门控、
   * 调试护栏（`hid_debug_requires_usb` / `acm_i2c_debug_guard`）以及社区/AI 错误，
   * 绝不误污染左下角硬件状态灯。
   */
  hardwareError = $derived.by<CommandError | null>(() =>
    this.isHardwareLinkError(this.lastError) ? this.lastError : null,
  );
  capabilities = $derived<DeviceCapabilities>(this.snapshot.capabilities);
  platform = $derived<PlatformCapabilities>(this.snapshot.platform);
  extendedPlatform = $derived.by<ExtendedPlatformCapabilities>(() => {
    const rawPlatform = this.snapshot.platform;
    if (
      this.cachedPlatformInput !== null &&
      this.cachedExtendedPlatform !== null &&
      platformEqual(this.cachedPlatformInput, rawPlatform)
    ) {
      return this.cachedExtendedPlatform;
    }
    const resolved = __MM3A_MOBILE_BUILD__
      ? resolveExtendedPlatformCapabilities({
          ...rawPlatform,
          formFactor: 'mobile',
          isMobile: true,
          supportsTray: false,
          supportsDesktopMascot: false,
          supportsGlobalShortcuts: false,
          supportsDaemonCli: false,
          supportsNativeGlass: false,
          supportsAmbientParticles: false,
          supportsDebugWorkbench: false,
          supportsOfflineFirmwareBuild: false,
        })
      : resolveExtendedPlatformCapabilities(rawPlatform);
    this.cachedPlatformInput = rawPlatform;
    this.cachedExtendedPlatform = resolved;
    return resolved;
  });
  flashWearOnPreGain = $derived(this.snapshot.capabilities.has_stock_pre_gain_flash_wear_bug);
  showStockFlashGuard = $derived(
    this.isOnline && this.snapshot.capabilities.has_stock_pre_gain_flash_wear_bug,
  );
  canSwitchInput = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_input_switch ||
        this.snapshot.capabilities.supports_ble_gaia_f23),
  );
  /** 仅 V2Full+ 具备应用内易失主音量（HID 0x24 / BLE F31）；V2Lite 使用零磨损系统 UAC1 FU2。 */
  canControlMasterVolume = $derived(
    this.isOnline &&
      !this.snapshot.capabilities.has_stock_pre_gain_flash_wear_bug &&
      (this.snapshot.capabilities.supports_hid_master_vol ||
        this.snapshot.capabilities.supports_ble_gaia_f31),
  );
  isV2LiteUacVolumeOnly = $derived(
    this.isOnline &&
      !this.snapshot.capabilities.has_stock_pre_gain_flash_wear_bug &&
      this.snapshot.capabilities.supports_uac_master_vol &&
      !this.snapshot.capabilities.supports_hid_master_vol &&
      !this.snapshot.capabilities.supports_ble_gaia_f31,
  );
  canControlAutoSleep = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_auto_sleep ||
        this.snapshot.capabilities.supports_ble_gaia_f31),
  );
  /** OffTimer（HID 0x2E）仅支持 USB HID 链路，纯 BLE 下确定性禁用，绝不借用 canControlAutoSleep。 */
  canControlOffTimer = $derived(
    this.isOnline &&
      this.snapshot.canControlOffTimer &&
      this.snapshot.transportMode !== 'ble_gaia' &&
      this.snapshot.transportMode !== 'ble_gatt' &&
      this.snapshot.transportMode !== 'preview_ble_gatt',
  );
  /** 在线但无 USB HID 链路（纯 BLE）：用于如实约束纯 BLE 仅支持持久模式的开关（如 lr_reverse）。 */
  isPureBleConnection = $derived(this.isOnline && !this.canControlOffTimer);
  private activeTransportLogLevel = $derived<'USB' | 'BLE'>(
    this.isPureBleConnection ? 'BLE' : 'USB',
  );
  canControlLedRgb = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_led_rgb ||
        this.snapshot.capabilities.supports_ble_gaia_f31),
  );
  canControlLedBlackout = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_led_rgb ||
        this.snapshot.capabilities.supports_ble_gaia_f31),
  );
  canControlBtGameMode = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_led_rgb ||
        this.snapshot.capabilities.supports_ble_gaia_f31),
  );
  canControlBootConfig = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_boot_config ||
        this.snapshot.capabilities.supports_ble_gaia_f31),
  );
  canControlBalanceAndMono = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_master_vol ||
        this.snapshot.capabilities.supports_ble_gaia_f31),
  );
  canReverseLr = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_lr_reverse ||
        this.snapshot.capabilities.supports_ble_gaia_f30),
  );
  canUseBtAdvanced = $derived(
    this.isOnline &&
      (this.snapshot.capabilities.supports_hid_snapshot ||
        this.snapshot.capabilities.supports_ble_gaia_f31),
  );
  /** 在线即可在工作台编辑与预览参数均衡曲线（含纯蓝牙态本地调音与 AutoEQ 试算）。 */
  canEditPeq = $derived(this.isOnline);
  /** 在线且设备具备有效 PEQ 频段写入通道（覆盖 USB HID 与 BLE GAIA F5 链路）即可直接写入硬件。 */
  canWritePeqHardware = $derived(
    this.isOnline &&
      this.snapshot.capabilities.max_peq_bands > 0 &&
      this.snapshot.transportMode !== 'disconnected' &&
      this.snapshot.transportMode !== 'powered_off',
  );
  canSwitchEqPreset = $derived(this.isOnline);
  canTogglePromptTone = $derived(this.isOnline);
  canToggleLdac = $derived(this.isOnline && !this.snapshot.multipointEnabled);
  canTriggerDangerPowerOff = $derived(this.isOnline);
  isDebugTrack = $derived(this.isOnline && this.snapshot.firmwareTrack === 'V2Debug');
  canUseUsbDebug = $derived(this.isDebugTrack && !this.isPureBleConnection);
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
  /** 离线默认轨虽为保守 Stock125，但未连音箱时绝不误报 `'guarding_flash'`，统一回落待机 `'calm'`。 */
  assistantMood = $derived<AssistantMood>(this.resolveAssistantMood(DEFAULT_THEME_ID));

  // ── 领域 Store 零重复状态薄委托（供未迁移视图在分阶段切换期间无缝消费唯一真源） ──

  get communitySession(): CommunitySessionDto {
    return this.community.session;
  }
  set communitySession(value: CommunitySessionDto) {
    this.community.session = value;
  }
  get communityPresets(): CommunityPresetRemoteDto[] {
    return this.community.presets;
  }
  set communityPresets(value: CommunityPresetRemoteDto[]) {
    this.community.presets = value;
  }
  get communityLoading(): boolean {
    return this.community.loading;
  }
  set communityLoading(value: boolean) {
    this.community.loading = value;
  }
  get communityAuthError(): CommandError | null {
    return this.community.authError;
  }
  set communityAuthError(value: CommandError | null) {
    this.community.authError = value;
  }
  get communityError(): CommandError | null {
    return this.community.error;
  }
  set communityError(value: CommandError | null) {
    this.community.error = value;
  }
  get communityCommentsError(): CommandError | null {
    return this.community.commentsError;
  }
  set communityCommentsError(value: CommandError | null) {
    this.community.commentsError = value;
  }
  get communityScope(): CommunityScope {
    return this.community.scope;
  }
  set communityScope(value: CommunityScope) {
    this.community.scope = value;
  }
  get communitySort(): CommunitySortMode {
    return this.community.sort;
  }
  set communitySort(value: CommunitySortMode) {
    this.community.sort = value;
  }
  get communitySelectedTag(): string | null {
    return this.community.selectedTag;
  }
  set communitySelectedTag(value: string | null) {
    this.community.selectedTag = value;
  }
  get communitySearchQuery(): string {
    return this.community.searchQuery;
  }
  set communitySearchQuery(value: string) {
    this.community.searchQuery = value;
  }
  get communityTags(): CommunityTagDto[] {
    return this.community.tags;
  }
  set communityTags(value: CommunityTagDto[]) {
    this.community.tags = value;
  }
  get localFavoriteIds(): string[] {
    return this.community.localFavoriteIds;
  }
  set localFavoriteIds(value: string[]) {
    this.community.localFavoriteIds = value;
  }
  get favoriteCommunityPresets(): CommunityPresetRemoteDto[] {
    return this.community.favoritePresets;
  }
  set favoriteCommunityPresets(value: CommunityPresetRemoteDto[]) {
    this.community.favoritePresets = value;
  }
  get hasLoadedFavoritePresets(): boolean {
    return this.community.hasLoadedFavoritePresets;
  }
  set hasLoadedFavoritePresets(value: boolean) {
    this.community.hasLoadedFavoritePresets = value;
  }
  get hubSignedIn(): boolean {
    return this.community.signedIn;
  }
  get hubAccountName(): string | null {
    return this.community.accountName;
  }
  get allFavoriteCommunityPresets(): CommunityPresetRemoteDto[] {
    return this.community.allFavoritePresets;
  }
  get staleLocalFavoriteCount(): number {
    return this.community.staleLocalFavoriteCount;
  }
  get sortedCommunityPresets(): CommunityPresetRemoteDto[] {
    return this.community.sortedPresets;
  }
  get communityTotalCount(): number {
    return this.community.totalCount;
  }
  get communityHasMore(): boolean {
    return this.community.hasMore;
  }
  get communityLoadingMore(): boolean {
    return this.community.loadingMore;
  }

  get linuxUsbPermission(): LinuxUsbPermissionStatusDto | null {
    return this.linuxUsb.permission;
  }
  set linuxUsbPermission(value: LinuxUsbPermissionStatusDto | null) {
    this.linuxUsb.permission = value;
  }
  get linuxUsbAuthorizing(): boolean {
    return this.linuxUsb.authorizing;
  }
  set linuxUsbAuthorizing(value: boolean) {
    this.linuxUsb.authorizing = value;
  }

  get debugRamSnapshot(): DebugRamSnapshotDto | null {
    return this.debug.ramSnapshot;
  }
  set debugRamSnapshot(value: DebugRamSnapshotDto | null) {
    this.debug.ramSnapshot = value;
  }
  get debugRegisters(): I2cRegisterSnapshot[] {
    return this.debug.registers;
  }
  set debugRegisters(value: I2cRegisterSnapshot[]) {
    this.debug.registers = value;
  }
  get debugAgentArmed(): boolean {
    return this.debug.debugAgentArmed;
  }

  constructor(options: DeviceStoreOptions) {
    this.injectedTransport = options.transport ?? null;
    this.transport = options.transport ?? null;
    // 浏览器开发预览在同步首帧即处于预览模式，消除顶栏轨道切换器异步挂载导致的 CLS 跳变。
    this.isPreviewMode = options.transport
      ? options.transport.isPreview
      : (import.meta.env.DEV || __MM3A_DEV_BUNDLE__) && !isTauriRuntime();
    this.logs = options.logs;
    this.toast = options.toast;
    this.onPreferencesSynced = options.onPreferencesSynced;
    this.onOtaStatusSynced = options.onOtaStatusSynced;
    this.onSnapshotSynced = options.onSnapshotSynced;
    this.onDeviceContextReset = options.onDeviceContextReset;

    this.community =
      options.community ??
      new CommunityStore({
        logs: this.logs,
        onNotice: (notice) => this.notify(notice),
        getDefaultPeqPayload: () => ({
          bands: this.snapshot.peqBands,
          preGainDb: this.snapshot.preGainDb,
        }),
        getSampleRateHz: () => this.snapshot.stream.sampleRateHz,
        getMaxPeqBands: () => this.snapshot.capabilities.max_peq_bands,
        shouldPersistPeqProfile: () =>
          this.getSwitchPersistenceMode('peq_profile') === 'persistent',
        applyPeqBandsToDevice: (bands, preGainDb, persist, title, presetId) =>
          this.applyRemoteCommunityPeqBands(bands, preGainDb, persist, title, presetId),
      });

    this.debug =
      options.debug ??
      new DebugStore({
        logs: this.logs,
        onError: (err) => this.recordError(err),
        onSuccessClearError: () => {
          this.lastError = null;
        },
        onNotice: (notice) => this.notify(notice),
      });

    this.linuxUsb =
      options.linuxUsb ??
      new LinuxUsbStore({
        logs: this.logs,
        isLinuxOs: () => this.extendedPlatform.os === 'linux',
        onError: (err) => this.recordError(err),
        onNotice: (notice) => this.notify(notice),
        onAuthorized: async () => {
          this.lastError = null;
          await this.refreshSnapshot();
        },
      });

    if (this.transport) {
      this.community.attachTransport(this.transport);
      this.debug.attachTransport(this.transport);
      this.linuxUsb.attachTransport(this.transport);
    }

    if (this.previewPlatformOverride) {
      this.snapshot = this.decorateSnapshotWithPreviewPlatform(this.snapshot);
    }
  }

  resolveAssistantMood(theme: StudioThemeId = DEFAULT_THEME_ID, now?: Date): AssistantMood {
    if (theme === 'vdsf-overdrive') {
      return 'secret_overdrive';
    }
    if (!this.isOnline) {
      return 'calm';
    }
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
    const baseMood = this.resolveAssistantMood(theme, options.now);
    return deriveMascotExpression({
      baseMood,
      snapshot: this.snapshot,
      activeSection: this.activeSection,
      theme,
      otaPhase: options.otaPhase,
      vuLevel: options.vuLevel,
      audioReactive: options.audioReactive,
      tapped: options.tapped,
      now: options.now,
    });
  }

  /** 仅供内部 Store 协调层（`lib/stores/**`）读取当前已绑定传输实例，禁止 `.svelte` 视图调用。 */
  getTransport(): StudioTransport | null {
    return this.transport;
  }

  /**
   * 严格按“先订阅 `studio://snapshot-updated`，再拉取 `get_studio_snapshot()`”初始化，
   * 并使用 `initGeneration` 令牌防止快速卸载造成事件监听器永久泄漏。
   */
  async init(): Promise<StudioTransport | null> {
    const gen = ++this.initGeneration;
    this.teardownListenerOnly();
    this.hydrated = false;
    this.lastAppliedRevision = 0;
    this.lastError = null;

    try {
      const transport = this.injectedTransport ?? (await resolveStudioTransport());
      if (gen !== this.initGeneration) {
        return null;
      }
      this.transport = transport;
      this.isPreviewMode = transport.isPreview;
      this.community.attachTransport(transport);
      this.debug.attachTransport(transport);
      this.linuxUsb.attachTransport(transport);

      // 先并发注册全部宿主事件订阅再拉取首帧快照，确保不错过事件且避免多轮串行 IPC 往返。
      const [unsubStorage, unsubSnapshot, unsubVu, unsubNav, unsubPower, unsubOtaBlocked] =
        await Promise.all([
          transport.subscribeStorageChanged
            ? transport.subscribeStorageChanged((event) => {
                if (gen !== this.initGeneration) return;
                if (event.domain === 'all') {
                  void this.reloadFromStorage('all');
                } else if (event.domain === 'kv_state' && event.namespace === 'console') {
                  void this.reloadFromStorage('console');
                } else if (
                  event.domain === 'community_favorites' ||
                  (event.domain === 'kv_state' && event.namespace === 'community')
                ) {
                  void this.reloadFromStorage('favorites');
                }
              })
            : Promise.resolve(null),
          transport.subscribeSnapshot((incoming) => {
            if (gen !== this.initGeneration) return;
            this.applySnapshot(incoming);
          }),
          transport.subscribeVuTelemetry
            ? transport.subscribeVuTelemetry((vu) => {
                if (gen !== this.initGeneration) return;
                this.applyVuTelemetry(vu);
              })
            : Promise.resolve(null),
          transport.subscribeNavigate((tab) => {
            if (gen !== this.initGeneration) return;
            this.activeSection = tab;
          }),
          transport.subscribePowerLifecycle
            ? transport.subscribePowerLifecycle((status) => {
                if (gen !== this.initGeneration) return;
                this.powerLifecycle = status;
              })
            : Promise.resolve(null),
          transport.subscribeOtaExitBlocked
            ? transport.subscribeOtaExitBlocked((evt) => {
                if (gen !== this.initGeneration) return;
                this.lastOtaExitBlockedEvent = evt;
                this.activeSection = 'firmware';
                this.toast?.pushOtaExitBlocked(evt.holdRemainingMs);
                this.logs.push(
                  'WARN',
                  'OTA_GUARD',
                  `Exit blocked during OTA phase=${evt.phase} (${evt.blocksSent}/${evt.totalBlocks}, holdRemainingMs=${evt.holdRemainingMs})`,
                );
              })
            : Promise.resolve(null),
        ]);

      if (gen !== this.initGeneration) {
        unsubStorage?.();
        unsubSnapshot();
        unsubVu?.();
        unsubNav();
        unsubPower?.();
        unsubOtaBlocked?.();
        return null;
      }
      this.unlistenStorageChanged = unsubStorage;
      this.unlistenSnapshot = unsubSnapshot;
      this.unlistenVuTelemetry = unsubVu;
      this.unlistenNavigate = unsubNav;
      this.unlistenPower = unsubPower;
      this.unlistenOtaExitBlocked = unsubOtaBlocked;

      const [initial] = await Promise.all([
        transport.getStudioSnapshot(),
        this.reloadFromStorage('all'),
      ]);
      if (gen !== this.initGeneration) {
        return null;
      }
      this.applySnapshot(initial, { forceRehydrate: true });
      void this.refreshLinuxUsbPermission();
      void transport
        .getPowerLifecycleStatus()
        .then((status) => {
          if (gen === this.initGeneration) {
            this.powerLifecycle = status;
          }
        })
        .catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logs.push('WARN', 'POWER', `${normalized.code}: ${normalized.message}`);
        });
      return transport;
    } catch (err) {
      if (gen === this.initGeneration) {
        const normalized = normalizeCommandError(err);
        this.lastError = normalized;
        this.logs.push('WARN', 'INIT', `${normalized.code}: ${normalized.message}`);
      }
      return null;
    } finally {
      if (gen === this.initGeneration) {
        this.hydrated = true;
      }
    }
  }

  destroy(): void {
    this.initGeneration += 1;
    this.consoleStorageGate.invalidate();
    this.autoEqGate.invalidate();
    this.apoImportGate.invalidate();
    this.teardownListenerOnly();
    this.community.destroy();
    this.debug.destroy();
    this.linuxUsb.destroy();
    this.clearTransientControlState();
    this.inputSwitchBusy = false;
    if (this.disconnectRefreshTimer) {
      clearTimeout(this.disconnectRefreshTimer);
      this.disconnectRefreshTimer = null;
    }
  }

  private clearTransientControlState(): void {
    this.volumeDragging = false;
    this.balanceDragging = false;
    this.ledDragging = false;
    this.volumeQueued = null;
    this.balanceQueued = null;
    this.ledQueued = null;
    this.inputSwitchQueued = null;
    this.inputSwitchDebounceTarget = null;
    if (this.inputSwitchDebounceTimer) {
      clearTimeout(this.inputSwitchDebounceTimer);
      this.inputSwitchDebounceTimer = null;
    }
    this.resolveInputSwitchDebounceWaiters();
    this.inputSwitchBusy = false;
    this.pendingVolume = null;
    this.pendingBalanceDb = null;
    this.pendingLedBrightness = null;
    this.pendingInputSource = null;
    this.lastVolumeDeltaNotice = null;
    this.pendingMute = null;
    this.pendingLrReverse = null;
    this.pendingMonoDownmix = null;
    this.pendingBtGameMode = null;
    this.pendingPromptToneMuted = null;
    this.pendingLdac = null;
    this.pendingLedState = null;
    this.pendingSleepState = null;
    this.controlWriteQueue.clearPending();
    if (this.volumeThrottleTimer) {
      clearTimeout(this.volumeThrottleTimer);
      this.volumeThrottleTimer = null;
    }
    if (this.volumeDeltaNoticeTimer) {
      clearTimeout(this.volumeDeltaNoticeTimer);
      this.volumeDeltaNoticeTimer = null;
    }
    if (this.balanceThrottleTimer) {
      clearTimeout(this.balanceThrottleTimer);
      this.balanceThrottleTimer = null;
    }
    if (this.ledThrottleTimer) {
      clearTimeout(this.ledThrottleTimer);
      this.ledThrottleTimer = null;
    }
  }

  subscribeDeviceContextReset(
    listener: (reason: DeviceContextResetReason, snapshot: StudioSnapshotDto) => void,
  ): () => void {
    this.deviceContextResetListeners.add(listener);
    return () => {
      this.deviceContextResetListeners.delete(listener);
    };
  }

  private teardownListenerOnly(): void {
    if (this.unlistenSnapshot) {
      this.unlistenSnapshot();
      this.unlistenSnapshot = null;
    }
    if (this.unlistenVuTelemetry) {
      this.unlistenVuTelemetry();
      this.unlistenVuTelemetry = null;
    }
    if (this.unlistenNavigate) {
      this.unlistenNavigate();
      this.unlistenNavigate = null;
    }
    if (this.unlistenPower) {
      this.unlistenPower();
      this.unlistenPower = null;
    }
    if (this.unlistenOtaExitBlocked) {
      this.unlistenOtaExitBlocked();
      this.unlistenOtaExitBlocked = null;
    }
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
  }

  async reloadFromStorage(scope: 'all' | 'console' | 'favorites' = 'all'): Promise<void> {
    const transport = this.transport;
    if (!transport) return;
    const tasks: Promise<void>[] = [];

    if ((scope === 'all' || scope === 'console') && transport.storageGetKvNamespace) {
      const ticket = this.consoleStorageGate.next();
      tasks.push(
        transport
          .storageGetKvNamespace('console')
          .then((entries) => {
            if (!this.consoleStorageGate.isLatest(ticket)) return;
            const modeEntry = entries.find((e) => e.key === KV_KEY_VOLUME_CONTROL_MODE);
            if (modeEntry) {
              this.volumeControlMode = modeEntry.value === 'relative' ? 'relative' : 'absolute';
            }
            const unmuteEntry = entries.find((e) => e.key === KV_KEY_VOLUME_UNMUTE_ON_UP);
            if (unmuteEntry && typeof unmuteEntry.value === 'boolean') {
              this.volumeUnmuteOnUp = unmuteEntry.value;
            }
          })
          .catch((err) => {
            const normalized = normalizeCommandError(err);
            this.logs.push('WARN', 'STORAGE', `reload console prefs failed: ${normalized.message}`);
          })
          .finally(() => {
            this.consoleStorageGate.settle(ticket);
          }),
      );
    }

    if (scope === 'all' || scope === 'favorites') {
      tasks.push(this.community.reloadFavoritesFromStorage());
    }

    if (tasks.length > 0) {
      await Promise.all(tasks);
    }
  }

  setVolumeControlMode(mode: VolumeControlMode): void {
    if (this.volumeControlMode === mode) return;
    const prev = this.volumeControlMode;
    this.volumeControlMode = mode;
    if (this.transport?.storageSetKvEntry) {
      void this.transport
        .storageSetKvEntry(KV_KEY_VOLUME_CONTROL_MODE, 'console', mode)
        .catch((err) => {
          if (this.volumeControlMode === mode) {
            this.volumeControlMode = prev;
          }
          const normalized = normalizeCommandError(err);
          this.recordError(normalized);
          this.logs.push(
            'WARN',
            'STORAGE',
            `persist volumeControlMode failed: ${normalized.message}`,
          );
        });
    }
  }

  setVolumeUnmuteOnUp(enabled: boolean): void {
    if (this.volumeUnmuteOnUp === enabled) return;
    const prev = this.volumeUnmuteOnUp;
    this.volumeUnmuteOnUp = enabled;
    if (this.transport?.storageSetKvEntry) {
      void this.transport
        .storageSetKvEntry(KV_KEY_VOLUME_UNMUTE_ON_UP, 'console', enabled)
        .catch((err) => {
          if (this.volumeUnmuteOnUp === enabled) {
            this.volumeUnmuteOnUp = prev;
          }
          const normalized = normalizeCommandError(err);
          this.recordError(normalized);
          this.logs.push(
            'WARN',
            'STORAGE',
            `persist volumeUnmuteOnUp failed: ${normalized.message}`,
          );
        });
    }
  }

  private recordVolumeDeltaNotice(delta: number, resultVolume: number): void {
    this.lastVolumeDeltaNotice = {
      delta,
      resultVolume,
      ts: Date.now(),
    };
    if (this.volumeDeltaNoticeTimer) {
      clearTimeout(this.volumeDeltaNoticeTimer);
    }
    this.volumeDeltaNoticeTimer = setTimeout(() => {
      this.volumeDeltaNoticeTimer = null;
      this.lastVolumeDeltaNotice = null;
    }, VOLUME_DELTA_NOTICE_TTL_MS);
  }

  private shouldPersistAbsoluteVolume(): boolean {
    const entry = policyEntryForTrack('master_volume', this.snapshot.firmwareTrack, {
      pureBle: this.isPureBleConnection,
    });
    return (
      entry.policy === 'dual_mode' &&
      this.getSwitchPersistenceMode('master_volume') === 'persistent'
    );
  }

  private shouldPersistLrBalance(): boolean {
    const entry = policyEntryForTrack('lr_balance', this.snapshot.firmwareTrack, {
      pureBle: this.isPureBleConnection,
    });
    return (
      entry.policy === 'persistent_only' ||
      (entry.policy === 'dual_mode' && this.getSwitchPersistenceMode('lr_balance') === 'persistent')
    );
  }

  private shouldPersistLedState(): boolean {
    const entry = policyEntryForTrack('led_state', this.snapshot.firmwareTrack, {
      pureBle: this.isPureBleConnection,
    });
    return (
      entry.policy === 'persistent_only' ||
      (entry.policy === 'dual_mode' && this.getSwitchPersistenceMode('led_state') === 'persistent')
    );
  }

  /**
   * 纯蓝牙切源期间排队等待切源完成，防止并发下发音量/静音命令在切源长尾窗口触发 `TRANSPORT_IO`。
   */
  private async waitForPureBleInputSwitchSettle(): Promise<void> {
    if (!this.isPureBleConnection) return;
    if (this.inputSwitchDebounceTimer !== null) {
      await new Promise<void>((resolve) => {
        this.inputSwitchDebounceWaiters.push(resolve);
      });
    }
    if (this.inputSwitchFlushPromise) {
      await this.inputSwitchFlushPromise;
    }
  }

  private runPureBleAwareControlCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
  ): Promise<boolean> {
    if (!this.isPureBleConnection) {
      return this.runCommand(logSource, action, onSuccess);
    }
    return this.runPureBleAwareControlCommandAsync(logSource, action, onSuccess);
  }

  private async runPureBleAwareControlCommandAsync(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
  ): Promise<boolean> {
    await this.waitForPureBleInputSwitchSettle();
    if (!this.transport) {
      return this.runCommand(logSource, action, onSuccess);
    }
    const inPureBleTail =
      this.isPureBleConnection &&
      Date.now() - this.lastPureBleInputSwitchAt <= PURE_BLE_SWITCH_TAIL_WINDOW_MS;
    if (!inPureBleTail) {
      return this.runCommand(logSource, action, onSuccess);
    }
    const startErrorSeq = this.errorSeq;
    try {
      const updated = await action(this.transport);
      if (this.errorSeq === startErrorSeq) {
        this.lastError = null;
      }
      this.applySnapshot(updated);
      onSuccess?.(updated);
      return true;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      if (normalized.code === 'TRANSPORT_IO') {
        await new Promise<void>((resolve) => {
          setTimeout(resolve, PURE_BLE_RETRY_BACKOFF_MS);
        });
        await this.waitForPureBleInputSwitchSettle();
        return this.runCommand(logSource, action, onSuccess);
      }
      this.recordError(normalized);
      this.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      if (this.shouldTriggerDisconnectRefresh(normalized)) {
        this.scheduleDisconnectRefresh();
      }
      return false;
    }
  }

  private previewPlatformOverride: ExtendedPlatformCapabilities | null =
    import.meta.env.DEV || __MM3A_DEV_BUNDLE__ || !isTauriRuntime()
      ? parsePreviewPlatformQuery()
      : null;

  private decorateSnapshotWithPreviewPlatform(incoming: StudioSnapshotDto): StudioSnapshotDto {
    if (
      !this.previewPlatformOverride ||
      (!(import.meta.env.DEV || __MM3A_DEV_BUNDLE__) && isTauriRuntime())
    ) {
      return incoming;
    }
    const override = this.previewPlatformOverride;
    return {
      ...incoming,
      platform: { ...override },
      ...(override.supportsUsbHid
        ? {}
        : {
            canControlOffTimer: false,
            transportMode: incoming.connected ? 'preview_ble_gatt' : incoming.transportMode,
          }),
    };
  }

  setPreviewPlatformOverride(override: ExtendedPlatformCapabilities | null): void {
    if (!(import.meta.env.DEV || __MM3A_DEV_BUNDLE__) && isTauriRuntime()) return;
    this.previewPlatformOverride = override ? { ...override } : null;
    if (override) {
      const nextRev = Math.max(this.snapshot.revision, this.lastAppliedRevision) + 1;
      this.snapshot = this.decorateSnapshotWithPreviewPlatform({
        ...this.snapshot,
        revision: nextRev,
      });
      this.lastAppliedRevision = nextRev;
    }
  }

  /** 更新独立 VU 电平切片，数值无变化时零响应式触发。 */
  applyVuTelemetry(incoming: StereoVuTelemetry | null): boolean {
    if (vuEqual(this.vuTelemetry, incoming)) {
      return false;
    }
    this.vuTelemetry = incoming;
    return true;
  }

  /**
   * 严格单调 revision 门控 + 领域切片差分：
   * - 已水合后拒绝 `incoming.revision <= lastAppliedRevision`（防止 IPC 返回值与事件广播双重应用）；
   * - 若快照仅 `revision` 与 `vu` 变化，仅更新 `vuTelemetry` 而不替换主快照也不触发偏好/OTA/EQ 回调；
   * - 主快照变更时按切片差分派发回调，并在断连或固件轨切换时清空全部乐观态与排队写。
   */
  applySnapshot(incoming: StudioSnapshotDto, options?: { forceRehydrate?: boolean }): boolean {
    const forceRehydrate = options?.forceRehydrate === true;
    const highWaterRev = Math.max(this.snapshot.revision, this.lastAppliedRevision);
    if (highWaterRev > 0) {
      if (this.hydrated && !forceRehydrate) {
        if (incoming.revision <= highWaterRev) {
          return false;
        }
      } else if (incoming.revision < highWaterRev) {
        return false;
      }
    }

    const effective = this.decorateSnapshotWithPreviewPlatform(incoming);
    const prevSnapshot = this.snapshot;
    const wasHydrated = this.hydrated;
    const deviceChanged = !deviceFieldsEqual(prevSnapshot, effective);
    const prefsChanged = !visualPreferencesEqual(prevSnapshot.preferences, effective.preferences);
    const otaChanged = !otaStatusEqual(prevSnapshot.ota, effective.ota);

    this.lastAppliedRevision = Math.max(this.lastAppliedRevision, effective.revision);

    // 自动重连或链路恢复收到新版本在线快照时，立即清除陈旧硬件链路异常以恢复绿色状态灯。
    if (effective.connected && this.isHardwareLinkError(this.lastError)) {
      this.lastError = null;
    }

    if (wasHydrated && !forceRehydrate && !deviceChanged && !prefsChanged && !otaChanged) {
      this.applyVuTelemetry(effective.vu);
      return true;
    }

    const disconnectedNow = prevSnapshot.connected && !effective.connected;
    const trackChanged = prevSnapshot.firmwareTrack !== effective.firmwareTrack;

    this._snapshot = effective;
    this.applyVuTelemetry(effective.vu);

    if (wasHydrated && (disconnectedNow || trackChanged)) {
      const reason: DeviceContextResetReason = disconnectedNow ? 'disconnected' : 'track_changed';
      this.clearTransientControlState();
      this.onDeviceContextReset?.(reason, effective);
      for (const listener of this.deviceContextResetListeners) {
        listener(reason, effective);
      }
    }

    if (!wasHydrated || forceRehydrate || prefsChanged) {
      this.onPreferencesSynced?.(effective.preferences);
    }
    if (!wasHydrated || forceRehydrate || otaChanged) {
      this.onOtaStatusSynced?.(effective.ota);
    }
    if (!wasHydrated || forceRehydrate || deviceChanged) {
      this.onSnapshotSynced?.(effective);
    }
    return true;
  }

  clearError(): void {
    this.lastError = null;
  }

  private isHardwareLinkError(err: CommandError | null): boolean {
    if (!err) return false;
    if (!HARDWARE_LINK_ERROR_CODES.has(err.code)) {
      return false;
    }
    const reason = typeof err.details?.reason === 'string' ? err.details.reason : '';
    const scope = typeof err.details?.scope === 'string' ? err.details.scope : '';
    return !(
      scope === 'community' ||
      scope === 'ai' ||
      scope === 'debug' ||
      scope === 'validation' ||
      reason.startsWith('community_') ||
      reason.startsWith('ai_') ||
      NON_HARDWARE_LINK_REASONS.has(reason)
    );
  }

  clearCommunityAuthError(): void {
    this.community.clearAuthError();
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
    // 所见即所得的界面玻璃材质切换直接反映在页面上，不叠发冗余微反馈胶囊。
    if (notice.kind === 'glass_mode_changed' || notice.kind === 'glass_intensity_changed') {
      return;
    }
    this.toast?.pushNotice(notice);
  }

  private resolveInputSwitchDebounceWaiters(): void {
    if (this.inputSwitchDebounceWaiters.length === 0) return;
    const waiters = this.inputSwitchDebounceWaiters.splice(0);
    for (const resolve of waiters) {
      resolve();
    }
  }

  private shouldTriggerDisconnectRefresh(err: CommandError): boolean {
    if (!this.isOnline) return false;
    const reason = typeof err.details?.reason === 'string' ? err.details.reason : '';
    const scope = typeof err.details?.scope === 'string' ? err.details.scope : '';
    if (
      scope === 'community' ||
      reason.startsWith('community_') ||
      reason === 'ble_guard_non_bt_rejected' ||
      reason === 'acm8625s_i2c_nack' ||
      // 单次切源固件忙导致的 ble_timeout 不应触发 150 ms 盲刷新，避免与后端单飞状态机抢锁。
      reason === 'ble_timeout'
    ) {
      return false;
    }
    if (reason === 'hid_not_connected' && this.isPureBleConnection) {
      return false;
    }
    return (
      err.code === 'TRANSPORT_IO' ||
      err.code === 'DEVICE_NOT_FOUND' ||
      err.code === 'DAEMON_UNAVAILABLE'
    );
  }

  private scheduleDisconnectRefresh(): void {
    if (this.disconnectRefreshTimer) {
      clearTimeout(this.disconnectRefreshTimer);
    }
    this.disconnectRefreshTimer = setTimeout(() => {
      this.disconnectRefreshTimer = null;
      if (!this.isOnline || !this.transport) return;
      void this.refreshSnapshot({ silent: true });
    }, DISCONNECT_REFRESH_DEBOUNCE_MS);
  }

  private async runCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
    options?: { skipDisconnectRefresh?: boolean },
  ): Promise<boolean> {
    if (!this.transport) {
      this.recordError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      return false;
    }
    const startErrorSeq = this.errorSeq;
    try {
      const updated = await action(this.transport);
      if (this.errorSeq === startErrorSeq) {
        this.lastError = null;
      }
      this.applySnapshot(updated);
      onSuccess?.(updated);
      return true;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.recordError(normalized);
      this.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      if (!options?.skipDisconnectRefresh && this.shouldTriggerDisconnectRefresh(normalized)) {
        this.scheduleDisconnectRefresh();
      }
      return false;
    }
  }

  async refreshSnapshot(options?: { silent?: boolean }): Promise<void> {
    await this.runCommand(
      'HID 0x4B',
      (t) => t.getStudioSnapshot(),
      (snap) => {
        const transportLevel =
          snap.transportMode === 'ble_gatt' || snap.transportMode === 'preview_ble_gatt'
            ? 'BLE'
            : 'USB';
        this.logs.push(
          transportLevel,
          transportLevel === 'BLE' ? 'BLE' : 'HID 0x4B',
          `Snapshot rev=${snap.revision} fw=${snap.firmwareVersion}`,
        );
        if (!options?.silent) {
          this.notify({ kind: 'snapshot_refreshed' });
        }
      },
      { skipDisconnectRefresh: true },
    );
    void this.refreshLinuxUsbPermission();
  }

  refreshLinuxUsbPermission(): Promise<LinuxUsbPermissionStatusDto | null> {
    return this.linuxUsb.refreshPermission();
  }

  installLinuxUdevRules(): Promise<LinuxUsbAuthResultDto | null> {
    return this.linuxUsb.installUdevRules();
  }

  private dispatchInputSwitchSingleFlight(initialTarget: InputSource): Promise<void> {
    if (this.inputSwitchInFlight) {
      this.inputSwitchQueued = initialTarget;
      return this.inputSwitchFlushPromise ?? Promise.resolve();
    }
    if (initialTarget === this.snapshot.inputSource) {
      this.pendingInputSource = null;
      this.inputSwitchBusy = false;
      return Promise.resolve();
    }
    this.inputSwitchInFlight = true;
    this.inputSwitchBusy = true;
    const promise = (async (): Promise<void> => {
      let next: InputSource | null = initialTarget;
      try {
        while (next !== null) {
          const current: InputSource = next;
          this.inputSwitchQueued = null;
          if (current === this.snapshot.inputSource) {
            next = this.inputSwitchQueued;
            continue;
          }
          const willAutoEnableUsbKeepBle =
            current === 'Usb' &&
            this.isPureBleConnection &&
            this.snapshot.capabilities.supports_ble_gaia_f31 &&
            (this.snapshot.bootConfig.v2_flags & V2_FLAG_USB_KEEPALIVE) === 0;
          const ok = await this.runCommand(
            'CMD_INPUT',
            (t) => t.setInputSource(current),
            () => {
              const meta = INPUT_SOURCE_MAP[current];
              this.logs.push(
                this.activeTransportLogLevel,
                'CMD_INPUT',
                `Input -> ${meta.shortLabel}`,
              );
              if (this.inputSwitchQueued === null) {
                this.notify({ kind: 'input_switched', input: current });
              }
              if (willAutoEnableUsbKeepBle) {
                this.notify({ kind: 'usb_keep_ble_auto_enabled' });
              }
            },
          );
          if (!ok) {
            const reason =
              typeof this.lastError?.details?.reason === 'string'
                ? this.lastError.details.reason
                : '';
            const fatalDisconnect =
              !this.isOnline ||
              this.lastError?.code === 'DEVICE_NOT_FOUND' ||
              this.lastError?.code === 'DAEMON_UNAVAILABLE' ||
              (this.lastError?.code === 'TRANSPORT_IO' && reason !== 'ble_timeout');
            if (fatalDisconnect || this.inputSwitchQueued === null) {
              this.inputSwitchQueued = null;
              break;
            }
          }
          next = this.inputSwitchQueued;
        }
      } finally {
        this.inputSwitchInFlight = false;
        this.inputSwitchFlushPromise = null;
        if (this.isPureBleConnection) {
          this.lastPureBleInputSwitchAt = Date.now();
        }
        if (!this.inputSwitchDebounceTimer) {
          this.inputSwitchBusy = false;
          this.pendingInputSource = null;
        }
      }
    })();
    this.inputSwitchFlushPromise = promise;
    return promise;
  }

  /**
   * 120 ms 意图合并防抖 + 0 延迟乐观高亮 + single-flight latest-wins 切源状态机：
   * - 用户 300 ms 内连点多路输入源时立即高亮最新目标，仅在 120 ms 静止后发单次最终 IPC（免中间跳与 NOR 磨损）；
   * - 最终合并目标等于当前 `snapshot.inputSource` 且无在途请求时直接短路零 IPC；
   * - 请求在途期间改选新目标则覆盖排队的最新目标并在当前跳结束后排空。
   */
  setInputSource(input: InputSource): Promise<void> {
    if (this.inputSwitchInFlight) {
      this.pendingInputSource = input;
      this.inputSwitchQueued = input;
      return this.inputSwitchFlushPromise ?? Promise.resolve();
    }

    // 合并目标回到当前硬件源且无在途请求：取消待发防抖并零 IPC 短路。
    if (input === this.snapshot.inputSource) {
      if (this.inputSwitchDebounceTimer) {
        clearTimeout(this.inputSwitchDebounceTimer);
        this.inputSwitchDebounceTimer = null;
      }
      this.inputSwitchDebounceTarget = null;
      this.pendingInputSource = null;
      this.inputSwitchBusy = false;
      this.resolveInputSwitchDebounceWaiters();
      return Promise.resolve();
    }

    this.pendingInputSource = input;
    this.inputSwitchBusy = true;
    this.inputSwitchDebounceTarget = input;

    if (this.inputSwitchDebounceTimer) {
      clearTimeout(this.inputSwitchDebounceTimer);
    }

    return new Promise<void>((resolve) => {
      this.inputSwitchDebounceWaiters.push(resolve);
      this.inputSwitchDebounceTimer = setTimeout(() => {
        this.inputSwitchDebounceTimer = null;
        const target = this.inputSwitchDebounceTarget;
        this.inputSwitchDebounceTarget = null;
        const finishWaiters = () => this.resolveInputSwitchDebounceWaiters();
        if (target === null || target === this.snapshot.inputSource) {
          this.pendingInputSource = null;
          this.inputSwitchBusy = false;
          finishWaiters();
          return;
        }
        void this.dispatchInputSwitchSingleFlight(target).finally(finishWaiters);
      }, INPUT_SWITCH_INTENT_DEBOUNCE_MS);
    });
  }

  beginVolumeDrag(): void {
    if (!this.canControlMasterVolume) return;
    this.volumeDragging = true;
  }

  async endVolumeDrag(commitValue?: number): Promise<void> {
    this.volumeDragging = false;
    if (commitValue !== undefined) {
      await this.commitMasterVolume(commitValue);
      return;
    }
    if (this.volumeThrottleTimer) {
      clearTimeout(this.volumeThrottleTimer);
      this.volumeThrottleTimer = null;
      if (this.pendingVolume !== null) {
        await this.dispatchVolumeSingleFlight(this.pendingVolume, this.volumeSeq);
      }
      return;
    }
    if (this.volumeInFlight) {
      if (this.pendingVolume !== null && this.volumeSeq > this.volumeLastDispatchedSeq) {
        this.volumeQueued = { value: this.pendingVolume, seq: this.volumeSeq, persist: false };
      }
      await this.volumeFlushPromise;
      return;
    }
    if (this.pendingVolume !== null) {
      if (this.volumeLastDispatchedSeq < this.volumeSeq) {
        await this.dispatchVolumeSingleFlight(this.pendingVolume, this.volumeSeq, false);
      } else {
        this.pendingVolume = null;
      }
    }
  }

  private dispatchVolumeSingleFlight(
    value: number,
    seq: number,
    persist = false,
  ): Promise<boolean> {
    if (this.volumeInFlight) {
      this.volumeQueued = { value, seq, persist };
      return this.volumeFlushPromise ?? Promise.resolve(true);
    }
    this.volumeInFlight = true;
    const promise = (async (): Promise<boolean> => {
      let lastOk = true;
      let next: { value: number; seq: number; persist: boolean } | null = { value, seq, persist };
      try {
        while (next) {
          const current = next;
          this.volumeQueued = null;
          this.volumeLastDispatchedSeq = current.seq;
          lastOk = await this.runPureBleAwareControlCommand(
            'MASTER_VOL',
            (t) =>
              current.persist
                ? t.setMasterVolume(current.value, true)
                : t.setMasterVolume(current.value, false),
            (snap) => {
              this.logs.push(
                'I2C',
                'ACM8625S',
                `MasterVol=${snap.masterVolume}/${snap.masterVolumeMax} (${snap.volumeDb.toFixed(1)} dB, ${current.persist ? 'persistent' : 'temporary'})`,
              );
            },
          );
          if (this.volumeQueued) {
            next = this.volumeQueued;
          } else if (
            this.volumeSeq > current.seq &&
            this.pendingVolume !== null &&
            !this.volumeThrottleTimer
          ) {
            next = { value: this.pendingVolume, seq: this.volumeSeq, persist: false };
          } else {
            next = null;
          }
        }
      } finally {
        this.volumeInFlight = false;
        this.volumeFlushPromise = null;
        if (
          this.volumeLastDispatchedSeq === this.volumeSeq &&
          !this.volumeDragging &&
          !this.volumeThrottleTimer
        ) {
          this.pendingVolume = null;
        }
      }
      return lastOk;
    })();
    this.volumeFlushPromise = promise;
    return promise;
  }

  async setMasterVolume(volume: number, persist = false): Promise<boolean> {
    if (this.volumeThrottleTimer) {
      clearTimeout(this.volumeThrottleTimer);
      this.volumeThrottleTimer = null;
    }
    const clamped = Math.round(Math.max(0, Math.min(PEQ_LIMITS.MASTER_VOL_MAX, volume)));
    if (this.flashWearOnPreGain) {
      this.volumeDragging = false;
      this.pendingVolume = null;
      const err: CommandError = {
        code: 'FLASH_PROTECTION_BLOCKED',
        message: 'Stock 1.2.5 high-frequency HID 0x23 write blocked (ADR-002)',
        recoverable: true,
        details: {
          reason: 'flash_wear_guard',
          action: 'set_master_volume',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      };
      this.recordError(err);
      this.logs.push('WARN', 'ADR-002', err.message);
      return false;
    }
    this.pendingVolume = clamped;
    const seq = ++this.volumeSeq;
    return this.dispatchVolumeSingleFlight(clamped, seq, persist);
  }

  /** 高频拖动滑块时节流下发，并通过 seq + 指针锁 + single-flight 队列防止回跳（拖动期间恒定临时生效）。 */
  previewMasterVolume(volume: number): void {
    if (!this.canControlMasterVolume) return;
    const clamped = Math.round(Math.max(0, Math.min(PEQ_LIMITS.MASTER_VOL_MAX, volume)));
    this.pendingVolume = clamped;
    this.volumeSeq += 1;
    if (this.volumeThrottleTimer) return;
    this.volumeThrottleTimer = setTimeout(() => {
      this.volumeThrottleTimer = null;
      if (this.pendingVolume !== null) {
        void this.dispatchVolumeSingleFlight(this.pendingVolume, this.volumeSeq, false);
      }
    }, UI_THROTTLE_MS.VOLUME);
  }

  async commitMasterVolume(volume: number): Promise<boolean> {
    this.volumeDragging = false;
    const persist = this.shouldPersistAbsoluteVolume();
    return this.setMasterVolume(volume, persist);
  }

  /** 相对主音量步进（支持 -3/-2/-1/+1/+2/+3），透传 `volumeUnmuteOnUp` 并记录实时增量回执。 */
  async stepMasterVolume(delta: number): Promise<boolean> {
    if (this.volumeThrottleTimer) {
      clearTimeout(this.volumeThrottleTimer);
      this.volumeThrottleTimer = null;
    }
    this.volumeDragging = false;
    if (this.flashWearOnPreGain) {
      this.pendingVolume = null;
      const err: CommandError = {
        code: 'FLASH_PROTECTION_BLOCKED',
        message: 'Stock 1.2.5 high-frequency HID 0x23 write blocked (ADR-002)',
        recoverable: true,
        details: {
          reason: 'flash_wear_guard',
          action: 'step_master_volume',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      };
      this.recordError(err);
      this.logs.push('WARN', 'ADR-002', err.message);
      return false;
    }
    this.pendingVolume = null;
    const unmuteOnUp = this.volumeUnmuteOnUp;
    return this.runPureBleAwareControlCommand(
      'MASTER_VOL_STEP',
      (t) => t.stepMasterVolume(delta, unmuteOnUp),
      (snap) => {
        this.recordVolumeDeltaNotice(delta, snap.masterVolume);
        this.logs.push(
          'I2C',
          'ACM8625S',
          `MasterVol step(${delta > 0 ? `+${delta}` : delta}, unmuteOnUp=${unmuteOnUp ? '1' : '0'}) -> ${snap.masterVolume}/${snap.masterVolumeMax} (${snap.volumeDb.toFixed(1)} dB)`,
        );
        this.notify({ kind: 'volume_stepped', delta, volume: snap.masterVolume });
      },
    );
  }

  async toggleMute(): Promise<boolean> {
    if (this.flashWearOnPreGain) {
      const err: CommandError = {
        code: 'FLASH_PROTECTION_BLOCKED',
        message: 'Stock 1.2.5 mute via HID 0x23 write blocked (ADR-002)',
        recoverable: true,
        details: {
          reason: 'flash_wear_guard',
          action: 'set_mute',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      };
      this.recordError(err);
      this.logs.push('WARN', 'ADR-002', err.message);
      return false;
    }
    const targetMuted = !(this.pendingMute ?? this.snapshot.muted);
    this.pendingMute = targetMuted;
    return this.controlWriteQueue.enqueue('mute', async () => {
      const ok = await this.runPureBleAwareControlCommand(
        'SOFT_MUTE',
        (t) => t.setMute(targetMuted),
        (snap) => {
          this.logs.push('I2C', 'ACM8625S', snap.muted ? 'SOFT_MUTE=1 (0x58/0x5C)' : 'SOFT_MUTE=0');
          if (!this.controlWriteQueue.hasPending('mute')) {
            this.notify({ kind: 'mute_changed', muted: snap.muted });
          }
        },
      );
      if (!this.controlWriteQueue.hasPending('mute')) {
        this.pendingMute = null;
      }
      return ok;
    });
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
    ) {
      return false;
    }
    this.switchPersistenceModes = {
      ...this.switchPersistenceModes,
      [id]: mode,
    };
    return true;
  }

  async applySwitchWithPersistence(
    action: SwitchActionPayload,
    explicitMode?: SwitchPersistenceMode,
  ): Promise<boolean> {
    const mode = explicitMode ?? this.getSwitchPersistenceMode(action.switchId);
    return this.runCommand(
      'SWITCH_POLICY',
      (t) => t.setSwitchWithPersistence({ action, persistence: mode }),
      (snap) => {
        this.logs.push(
          'INFO',
          'SWITCH_POLICY',
          `${action.switchId} mode=${mode} rev=${snap.revision}`,
        );
      },
    );
  }

  async updateOffTimer(enabled: boolean, minutes: number): Promise<boolean> {
    const safeMinutes = enabled ? Math.max(1, Math.min(255, Math.round(minutes))) : 0;
    return this.controlWriteQueue.enqueue('off_timer', () =>
      this.runCommand(
        'OFF_TIMER',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'off_timer', enabled, minutes: safeMinutes },
            persistence: 'temporary',
          }),
        (snap) => {
          this.logs.push(
            this.activeTransportLogLevel,
            'OFF_TIMER',
            `OFF_TIMER enabled=${snap.sleep.off_timer_enabled} minutes=${snap.sleep.off_timer_minutes} (temporary)`,
          );
          if (!this.controlWriteQueue.hasPending('off_timer')) {
            this.notify({
              kind: 'off_timer_changed',
              enabled: snap.sleep.off_timer_enabled,
              minutes: snap.sleep.off_timer_minutes,
            });
          }
        },
      ),
    );
  }

  async toggleLrReverse(): Promise<void> {
    const next = !(this.pendingLrReverse ?? this.snapshot.lrReverse);
    this.pendingLrReverse = next;
    await this.controlWriteQueue.enqueue('lr_reverse', async () => {
      const mode = this.getSwitchPersistenceMode('lr_reverse');
      const ok = await this.runCommand(
        'LR_REVERSE',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'lr_reverse', reversed: next },
            persistence: mode,
          }),
        () => {
          this.logs.push('I2C', 'ACM8625S', `LR_SWAP=${next ? '1' : '0'} (${mode})`);
          if (!this.controlWriteQueue.hasPending('lr_reverse')) {
            this.notify({ kind: 'lr_reverse_changed', reversed: next });
          }
        },
      );
      if (!this.controlWriteQueue.hasPending('lr_reverse')) {
        this.pendingLrReverse = null;
      }
      return ok;
    });
  }

  beginBalanceDrag(): void {
    if (!this.canControlBalanceAndMono) return;
    this.balanceDragging = true;
  }

  async endBalanceDrag(commitValue?: number): Promise<void> {
    this.balanceDragging = false;
    if (commitValue !== undefined) {
      await this.setLrBalance(commitValue);
      return;
    }
    const persist = this.shouldPersistLrBalance();
    if (this.balanceThrottleTimer) {
      clearTimeout(this.balanceThrottleTimer);
      this.balanceThrottleTimer = null;
      if (this.pendingBalanceDb !== null) {
        await this.dispatchBalanceSingleFlight(this.pendingBalanceDb, this.balanceSeq, persist);
      }
      return;
    }
    if (this.balanceInFlight) {
      if (
        this.pendingBalanceDb !== null &&
        (this.balanceSeq > this.balanceLastDispatchedSeq || persist)
      ) {
        this.balanceQueued = { value: this.pendingBalanceDb, seq: this.balanceSeq, persist };
      }
      await this.balanceFlushPromise;
      return;
    }
    if (this.pendingBalanceDb !== null) {
      if (this.balanceLastDispatchedSeq < this.balanceSeq || persist) {
        await this.dispatchBalanceSingleFlight(this.pendingBalanceDb, this.balanceSeq, persist);
      } else {
        this.pendingBalanceDb = null;
      }
    }
  }

  private dispatchBalanceSingleFlight(
    value: number,
    seq: number,
    persist = false,
  ): Promise<boolean> {
    if (this.balanceInFlight) {
      this.balanceQueued = { value, seq, persist };
      return this.balanceFlushPromise ?? Promise.resolve(true);
    }
    this.balanceInFlight = true;
    const promise = (async (): Promise<boolean> => {
      let lastOk = true;
      let next: { value: number; seq: number; persist: boolean } | null = { value, seq, persist };
      try {
        while (next) {
          const current = next;
          this.balanceQueued = null;
          this.balanceLastDispatchedSeq = current.seq;
          const persistence: SwitchPersistenceMode = current.persist ? 'persistent' : 'temporary';
          lastOk = await this.runCommand(
            'FINE_TRIM',
            (t) =>
              t.setSwitchWithPersistence({
                action: { switchId: 'lr_balance', balanceDb: current.value },
                persistence,
              }),
            (snap) => {
              this.logs.push(
                'I2C',
                'FINE_TRIM',
                `LR_BALANCE=${snap.lrBalanceDb.toFixed(2)} dB (${persistence})`,
              );
            },
          );
          if (this.balanceQueued) {
            next = this.balanceQueued;
          } else if (
            this.balanceSeq > current.seq &&
            this.pendingBalanceDb !== null &&
            !this.balanceThrottleTimer
          ) {
            next = { value: this.pendingBalanceDb, seq: this.balanceSeq, persist: false };
          } else {
            next = null;
          }
        }
      } finally {
        this.balanceInFlight = false;
        this.balanceFlushPromise = null;
        if (
          this.balanceLastDispatchedSeq === this.balanceSeq &&
          !this.balanceDragging &&
          !this.balanceThrottleTimer
        ) {
          this.pendingBalanceDb = null;
        }
      }
      return lastOk;
    })();
    this.balanceFlushPromise = promise;
    return promise;
  }

  /** 高频拖动左右平衡滑块期间恒定仅写 RAM 临时态（`persist: false`），松手提交时才按策略写盘。 */
  previewLrBalance(balanceDb: number): void {
    if (!this.canControlBalanceAndMono) return;
    const quantized =
      Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB;
    this.pendingBalanceDb = quantized;
    this.balanceSeq += 1;
    if (this.balanceThrottleTimer) return;
    this.balanceThrottleTimer = setTimeout(() => {
      this.balanceThrottleTimer = null;
      if (this.pendingBalanceDb !== null) {
        void this.dispatchBalanceSingleFlight(this.pendingBalanceDb, this.balanceSeq, false);
      }
    }, UI_THROTTLE_MS.BALANCE);
  }

  async setLrBalance(balanceDb: number, persist?: boolean): Promise<boolean> {
    this.balanceDragging = false;
    if (this.balanceThrottleTimer) {
      clearTimeout(this.balanceThrottleTimer);
      this.balanceThrottleTimer = null;
    }
    const quantized =
      Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB;
    this.pendingBalanceDb = quantized;
    const seq = ++this.balanceSeq;
    const resolvedPersist = persist ?? this.shouldPersistLrBalance();
    return this.dispatchBalanceSingleFlight(quantized, seq, resolvedPersist);
  }

  async toggleMonoDownmix(): Promise<void> {
    const next = !(this.pendingMonoDownmix ?? this.snapshot.monoDownmix);
    this.pendingMonoDownmix = next;
    await this.controlWriteQueue.enqueue('mono_downmix', async () => {
      const ok = await this.runCommand(
        'DSP_MIXER',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'mono_downmix', enabled: next },
            persistence: 'temporary',
          }),
        () => {
          this.logs.push('I2C', 'DSP_MIXER', `MONO_DOWNMIX=${next ? 'ON' : 'OFF'} (temporary)`);
          if (!this.controlWriteQueue.hasPending('mono_downmix')) {
            this.notify({ kind: 'mono_downmix_changed', enabled: next });
          }
        },
      );
      if (!this.controlWriteQueue.hasPending('mono_downmix')) {
        this.pendingMonoDownmix = null;
      }
      return ok;
    });
  }

  async toggleBtGameMode(): Promise<void> {
    const next = !(this.pendingBtGameMode ?? this.snapshot.btGameMode);
    this.pendingBtGameMode = next;
    await this.controlWriteQueue.enqueue('bt_game_mode', async () => {
      const mode = this.getSwitchPersistenceMode('bt_game_mode');
      const ok = await this.runCommand(
        'BT_LATENCY',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'bt_game_mode', enabled: next },
            persistence: mode,
          }),
        () => {
          this.logs.push(
            this.activeTransportLogLevel,
            'BT_LATENCY',
            `BT_GAME_60MS=${next ? 'ON' : 'OFF'} (${mode})`,
          );
          if (!this.controlWriteQueue.hasPending('bt_game_mode')) {
            this.notify({ kind: 'bt_game_mode_changed', enabled: next });
          }
        },
      );
      if (!this.controlWriteQueue.hasPending('bt_game_mode')) {
        this.pendingBtGameMode = null;
      }
      return ok;
    });
  }

  async setEqPreset(preset: EqPreset): Promise<void> {
    await this.controlWriteQueue.enqueue('eq_preset', () =>
      this.runCommand(
        'DSP_EQ',
        (t) => t.setEqPreset(preset),
        () => {
          this.logs.push('I2C', 'DSP_EQ', `EQ_PRESET=${preset}`);
          if (!this.controlWriteQueue.hasPending('eq_preset')) {
            this.notify({ kind: 'eq_preset_applied', preset });
          }
        },
      ),
    );
  }

  async updatePeqBand(band: PeqBand): Promise<boolean> {
    return this.runCommand(
      'PEQ_BIQUAD',
      (t) => t.setPeqBand(band),
      () => {
        this.logs.push(
          'I2C',
          'PEQ_BIQUAD',
          `Band#${band.index + 1} ${band.freq_hz}Hz ${band.filter_type} gain=${band.gain_db.toFixed(1)}dB Q=${band.q.toFixed(2)}`,
        );
      },
    );
  }

  async setPreGainDb(preGainDb: number): Promise<boolean> {
    const clamped = clampPreGainDb(preGainDb);
    return this.runCommand(
      'PRE_GAIN',
      (t) => t.setPreGainDb(clamped),
      (snap) => {
        this.logs.push(
          this.activeTransportLogLevel,
          'PRE_GAIN',
          `PRE_GAIN=${snap.preGainDb.toFixed(2)} dB`,
        );
      },
    );
  }

  async applyPeqBands(bands: PeqBand[], preGainDb: number, persist = true): Promise<boolean> {
    const clamped = clampPreGainDb(preGainDb);
    return this.runCommand(
      'PEQ_ATOMIC',
      (t) => t.applyPeqBands(bands, clamped, persist),
      (snap) => {
        this.logs.push(
          'I2C',
          'PEQ_ATOMIC',
          `Atomic ${bands.length}-band PEQ + PRE_GAIN=${snap.preGainDb.toFixed(1)} dB (persist=${persist})`,
        );
      },
    );
  }

  async applyCommunityPreset(preset: CommunityPreset): Promise<void> {
    const nextBands: PeqBand[] = this.snapshot.peqBands.map((band, idx) => ({
      ...band,
      gain_db: preset.gains[idx] ?? band.gain_db,
      filter_type: 'Peaking',
    }));
    const headroom = recommendedPreGainDb(nextBands, this.snapshot.stream.sampleRateHz);
    const persist = this.getSwitchPersistenceMode('peq_profile') === 'persistent';
    await this.runCommand(
      'MOONDROP_HUB',
      (t) => t.applyPeqBands(nextBands, headroom, persist),
      () => {
        this.logs.push(
          'INFO',
          'MOONDROP_HUB',
          `Applied preset "${preset.id}" (headroom=${headroom.toFixed(1)} dB, persist=${persist})`,
        );
        this.notify({ kind: 'community_preset_applied', presetId: preset.id });
      },
    );
  }

  /** 供 `CommunityStore.applyRemotePreset` 回调执行硬件 PEQ 原子下发与统一错误上报。 */
  async applyRemoteCommunityPeqBands(
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
    title: string,
    presetId: string,
  ): Promise<boolean> {
    // 失败时由 runCommand -> recordError 统一推送单条错误 Toast，绝不追加第二条 community_preset_failed。
    return this.runCommand(
      'MOONDROP_HUB',
      (t) => t.applyPeqBands(bands, preGainDb, persist),
      () => {
        this.logs.push(
          'INFO',
          'MOONDROP_HUB',
          `Applied remote preset "${presetId}" (preGain=${preGainDb.toFixed(1)} dB, persist=${persist})`,
        );
        this.notify({ kind: 'community_remote_preset_applied', title });
      },
    );
  }

  beginLedBrightnessDrag(): void {
    if (!this.canControlLedRgb) return;
    this.ledDragging = true;
  }

  async endLedBrightnessDrag(commitValue?: number): Promise<void> {
    this.ledDragging = false;
    if (commitValue !== undefined) {
      await this.commitLedBrightness(commitValue);
      return;
    }
    const persist = this.shouldPersistLedState();
    if (this.ledThrottleTimer) {
      clearTimeout(this.ledThrottleTimer);
      this.ledThrottleTimer = null;
      if (this.pendingLedBrightness !== null) {
        await this.dispatchLedBrightnessSingleFlight(
          this.pendingLedBrightness,
          this.ledSeq,
          persist,
        );
      }
      return;
    }
    if (this.ledInFlight) {
      if (
        this.pendingLedBrightness !== null &&
        (this.ledSeq > this.ledLastDispatchedSeq || persist)
      ) {
        this.ledQueued = { value: this.pendingLedBrightness, seq: this.ledSeq, persist };
      }
      await this.ledFlushPromise;
      return;
    }
    if (this.pendingLedBrightness !== null) {
      if (this.ledLastDispatchedSeq < this.ledSeq || persist) {
        await this.dispatchLedBrightnessSingleFlight(
          this.pendingLedBrightness,
          this.ledSeq,
          persist,
        );
      } else {
        this.pendingLedBrightness = null;
      }
    }
  }

  private dispatchLedBrightnessSingleFlight(
    value: number,
    seq: number,
    persist = false,
  ): Promise<boolean> {
    if (this.ledInFlight) {
      this.ledQueued = { value, seq, persist };
      return this.ledFlushPromise ?? Promise.resolve(true);
    }
    this.ledInFlight = true;
    const promise = (async (): Promise<boolean> => {
      let lastOk = true;
      let next: { value: number; seq: number; persist: boolean } | null = { value, seq, persist };
      try {
        while (next) {
          const current = next;
          this.ledQueued = null;
          this.ledLastDispatchedSeq = current.seq;
          const persistence: SwitchPersistenceMode = current.persist ? 'persistent' : 'temporary';
          const nextLed: LedConfig = {
            ...this.snapshot.led,
            brightness: current.value,
            persist: current.persist,
          };
          lastOk = await this.runCommand(
            'WS2812B',
            (t) =>
              t.setSwitchWithPersistence({
                action: { switchId: 'led_state', led: nextLed },
                persistence,
              }),
            (snap) => {
              this.logs.push(
                'INFO',
                'WS2812B',
                `LED brightness=${snap.led.brightness}/${LED_DEFAULTS.BRIGHTNESS_MAX} customRGB=${snap.led.custom_rgb_enabled} (${rgbToHex(snap.led.r, snap.led.g, snap.led.b)}, ${persistence})`,
              );
            },
          );
          if (this.ledQueued) {
            next = this.ledQueued;
          } else if (
            this.ledSeq > current.seq &&
            this.pendingLedBrightness !== null &&
            !this.ledThrottleTimer
          ) {
            next = { value: this.pendingLedBrightness, seq: this.ledSeq, persist: false };
          } else {
            next = null;
          }
        }
      } finally {
        this.ledInFlight = false;
        this.ledFlushPromise = null;
        if (
          this.ledLastDispatchedSeq === this.ledSeq &&
          !this.ledDragging &&
          !this.ledThrottleTimer
        ) {
          this.pendingLedBrightness = null;
        }
      }
      return lastOk;
    })();
    this.ledFlushPromise = promise;
    return promise;
  }

  /** 高频拖动 LED 亮度滑块期间恒定仅写 RAM 临时态（`persist: false`），松手提交时才按策略写盘。 */
  previewLedBrightness(brightness: number): void {
    if (!this.canControlLedRgb) return;
    const clamped = Math.round(
      Math.max(LED_DEFAULTS.BRIGHTNESS_MIN, Math.min(LED_DEFAULTS.BRIGHTNESS_MAX, brightness)),
    );
    this.pendingLedBrightness = clamped;
    this.ledSeq += 1;
    if (this.ledThrottleTimer) return;
    this.ledThrottleTimer = setTimeout(() => {
      this.ledThrottleTimer = null;
      if (this.pendingLedBrightness !== null) {
        void this.dispatchLedBrightnessSingleFlight(this.pendingLedBrightness, this.ledSeq, false);
      }
    }, UI_THROTTLE_MS.LED_BRIGHTNESS);
  }

  async commitLedBrightness(brightness: number, persist?: boolean): Promise<boolean> {
    this.ledDragging = false;
    if (this.ledThrottleTimer) {
      clearTimeout(this.ledThrottleTimer);
      this.ledThrottleTimer = null;
    }
    const clamped = Math.round(
      Math.max(LED_DEFAULTS.BRIGHTNESS_MIN, Math.min(LED_DEFAULTS.BRIGHTNESS_MAX, brightness)),
    );
    if (clamped > LED_DEFAULTS.BRIGHTNESS_MIN) {
      this.lastNonZeroLedBrightness = clamped;
    }
    this.pendingLedBrightness = clamped;
    const seq = ++this.ledSeq;
    const resolvedPersist = persist ?? this.shouldPersistLedState();
    return this.dispatchLedBrightnessSingleFlight(clamped, seq, resolvedPersist);
  }

  /**
   * 夜间熄屏 / 托盘指示灯开关：仅切换亮度并记忆熄屏前亮度，完整保留当前灯效模式与 RGB 色彩。
   */
  async toggleLedBlackout(blackout?: boolean): Promise<boolean> {
    if (!this.canControlLedBlackout) return false;
    const currentBrightness = this.displayedLedBrightness;
    if (currentBrightness > LED_DEFAULTS.BRIGHTNESS_MIN) {
      this.lastNonZeroLedBrightness = currentBrightness;
    }
    const shouldBlackout = blackout ?? currentBrightness > LED_DEFAULTS.BRIGHTNESS_MIN;
    const nextBrightness = shouldBlackout
      ? LED_DEFAULTS.BRIGHTNESS_MIN
      : Math.max(LED_DEFAULTS.MIN_RESTORE_BRIGHTNESS, this.lastNonZeroLedBrightness);
    return this.updateLed({ brightness: nextBrightness });
  }

  async updateLed(partial: Partial<LedConfig>): Promise<boolean> {
    if (partial.brightness !== undefined) {
      this.ledDragging = false;
      this.ledQueued = null;
      this.ledSeq += 1;
      this.ledLastDispatchedSeq = this.ledSeq;
      if (this.ledThrottleTimer) {
        clearTimeout(this.ledThrottleTimer);
        this.ledThrottleTimer = null;
      }
    }
    const baseLed = this.pendingLedState ?? this.snapshot.led;
    const ledPersistMode = this.getSwitchPersistenceMode('led_state');
    const resolvedLedMode =
      partial.mode ??
      (partial.custom_rgb_enabled !== undefined
        ? partial.custom_rgb_enabled
          ? 'custom_rgb'
          : 'stock'
        : baseLed.mode);
    const next: LedConfig = {
      ...baseLed,
      ...partial,
      mode: resolvedLedMode,
      custom_rgb_enabled: resolvedLedMode === 'custom_rgb',
      persist: partial.persist ?? ledPersistMode === 'persistent',
    };
    this.pendingLedState = next;
    return this.controlWriteQueue.enqueue('led', async () => {
      const ok = await this.runCommand(
        'WS2812B',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'led_state', led: next },
            persistence: ledPersistMode,
          }),
        (snap) => {
          this.logs.push(
            'INFO',
            'WS2812B',
            `LED mode=${snap.led.mode} brightness=${snap.led.brightness}/${LED_DEFAULTS.BRIGHTNESS_MAX} (${rgbToHex(snap.led.r, snap.led.g, snap.led.b)}, ${ledPersistMode})`,
          );
        },
      );
      if (!this.controlWriteQueue.hasPending('led')) {
        this.pendingLedState = null;
      }
      if (partial.brightness !== undefined && !this.ledDragging && !this.ledInFlight) {
        this.pendingLedBrightness = null;
      }
      return ok;
    });
  }

  async updateSleep(partial: Partial<SleepConfig>): Promise<boolean> {
    const baseSleep = this.pendingSleepState ?? this.snapshot.sleep;
    const sleepMode = this.getSwitchPersistenceMode('auto_sleep');
    const next: SleepConfig = {
      ...baseSleep,
      ...partial,
    };
    this.pendingSleepState = next;
    return this.controlWriteQueue.enqueue('sleep', async () => {
      const ok = await this.runCommand(
        'POWER_MGR',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'auto_sleep', sleep: next },
            persistence: sleepMode,
          }),
        (snap) => {
          this.logs.push(
            this.activeTransportLogLevel,
            'POWER_MGR',
            `AUTO_SLEEP enabled=${snap.sleep.auto_sleep_enabled} timeout=${snap.sleep.timeout_sec}s (${sleepMode})`,
          );
        },
      );
      if (!this.controlWriteQueue.hasPending('sleep')) {
        this.pendingSleepState = null;
      }
      return ok;
    });
  }

  async togglePromptToneMuted(): Promise<void> {
    const next = !(this.pendingPromptToneMuted ?? this.snapshot.promptToneMuted);
    this.pendingPromptToneMuted = next;
    await this.controlWriteQueue.enqueue('prompt_tone_muted', async () => {
      const mode = this.getSwitchPersistenceMode('prompt_tone_muted');
      const ok = await this.runCommand(
        'PROMPT_TONE',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'prompt_tone_muted', muted: next },
            persistence: mode,
          }),
        () => {
          this.logs.push(
            this.activeTransportLogLevel,
            'PROMPT_TONE',
            `PROMPT_TONE_MUTED=${next} (${mode})`,
          );
        },
      );
      if (!this.controlWriteQueue.hasPending('prompt_tone_muted')) {
        this.pendingPromptToneMuted = null;
      }
      return ok;
    });
  }

  async setBootDefaultInput(source: InputSource | null): Promise<void> {
    const mode = this.getSwitchPersistenceMode('boot_default_input');
    await this.runCommand(
      'BOOT_CFG',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'boot_default_input', bootDefaultSource: source },
          persistence: mode,
        }),
      () => {
        this.logs.push(
          this.activeTransportLogLevel,
          'NVRAM',
          `BOOT_DEFAULT_INPUT=${source ?? 'FOLLOW_LAST'} (${mode})`,
        );
        this.notify({ kind: 'boot_default_input_changed', source });
      },
    );
  }

  async setUsbKeepalive(enabled: boolean, persist?: boolean): Promise<boolean> {
    const resolvedPersist =
      persist ?? this.getSwitchPersistenceMode('boot_default_input') === 'persistent';
    return this.controlWriteQueue.enqueue('usb_keepalive', () =>
      this.runCommand(
        'BOOT_CFG',
        async (t) => {
          if (!t.setUsbKeepalive) {
            throw {
              code: 'UNSUPPORTED_CAPABILITY',
              message: 'setUsbKeepalive is unavailable on this transport',
              recoverable: true,
              details: { reason: 'unsupported_capability', feature: 'boot_default_input' },
            } satisfies CommandError;
          }
          return t.setUsbKeepalive(enabled, resolvedPersist);
        },
        () => {
          this.logs.push(
            this.activeTransportLogLevel,
            'NVRAM',
            `USB_KEEPALIVE=${enabled ? 'ON' : 'OFF'} (${resolvedPersist ? 'persistent' : 'temporary'})`,
          );
          if (!this.controlWriteQueue.hasPending('usb_keepalive')) {
            this.notify({ kind: 'usb_keepalive_changed', enabled });
          }
        },
      ),
    );
  }

  async toggleLdac(): Promise<void> {
    const next = !(this.pendingLdac ?? this.snapshot.ldacEnabled);
    this.pendingLdac = next;
    await this.controlWriteQueue.enqueue('ldac', async () => {
      const ok = await this.runCommand(
        'BT_CODEC',
        (t) => t.setLdacEnabled(next),
        () => {
          this.logs.push(
            this.activeTransportLogLevel,
            'BT_CODEC',
            `SONY_LDAC=${next ? 'ON' : 'OFF'}`,
          );
        },
      );
      if (!this.controlWriteQueue.hasPending('ldac')) {
        this.pendingLdac = null;
      }
      return ok;
    });
  }

  async switchFirmwareTrackPreview(track: FirmwareTrack): Promise<void> {
    const transport = this.transport;
    if (!transport?.setFirmwareTrackPreview) return;
    const switchFn = transport.setFirmwareTrackPreview.bind(transport);
    await this.runCommand(
      'FW_PREVIEW',
      () => switchFn(track),
      (snap) => {
        this.logs.push('INFO', 'FW_TRACK', `Preview track -> ${snap.firmwareTrack}`);
        this.notify({ kind: 'firmware_preview_switched', track: snap.firmwareTrack });
      },
    );
  }

  private async runTransportQuery<T>(
    logSource: string,
    action: (transport: StudioTransport) => Promise<T>,
    isCurrent?: () => boolean,
  ): Promise<T | null> {
    if (!this.transport) {
      if (!isCurrent || isCurrent()) {
        this.recordError({
          code: 'DEVICE_NOT_FOUND',
          message: 'Transport is not initialized yet',
          recoverable: true,
          details: { reason: 'no_transport' },
        });
      }
      return null;
    }
    const startErrorSeq = this.errorSeq;
    try {
      const result = await action(this.transport);
      if ((!isCurrent || isCurrent()) && this.errorSeq === startErrorSeq) {
        this.lastError = null;
      }
      return result;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      if (!isCurrent || isCurrent()) {
        this.recordError(normalized);
      }
      this.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  async solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult | null> {
    const ticket = this.autoEqGate.next();
    try {
      const result = await this.runTransportQuery(
        'AUTOEQ',
        (t) => t.solveAutoEq(req),
        () => this.autoEqGate.isLatest(ticket),
      );
      if (!this.autoEqGate.isLatest(ticket)) return null;
      if (result) {
        this.logs.push(
          'INFO',
          'AUTOEQ',
          `Solved ${result.targetCurve}: RMS ${result.rmsErrorBeforeDb.toFixed(2)} -> ${result.rmsErrorAfterDb.toFixed(2)} dB, preGain=${result.recommendedPreGainDb.toFixed(1)} dB`,
        );
      }
      return result;
    } finally {
      this.autoEqGate.settle(ticket);
    }
  }

  async applyAutoEqSolution(solution: AutoEqSolveResult): Promise<boolean> {
    const clamped = clampPreGainDb(solution.recommendedPreGainDb);
    const persist = this.getSwitchPersistenceMode('peq_profile') === 'persistent';
    return this.runCommand(
      'AUTOEQ',
      (t) => t.applyPeqBands(solution.bands, clamped, persist),
      (snap) => {
        this.logs.push(
          'I2C',
          'AUTOEQ',
          `Applied ${solution.targetCurve} ${solution.bands.length}-band PEQ + PRE_GAIN=${snap.preGainDb.toFixed(1)} dB (persist=${persist})`,
        );
        this.notify({ kind: 'autoeq_applied', targetCurve: solution.targetCurve });
      },
    );
  }

  async importApoText(text: string): Promise<ApoImportResult | null> {
    const ticket = this.apoImportGate.next();
    try {
      const result = await this.runTransportQuery(
        'APO_IMPORT',
        (t) => t.importApoText(text),
        () => this.apoImportGate.isLatest(ticket),
      );
      if (!this.apoImportGate.isLatest(ticket)) return null;
      if (result) {
        this.logs.push(
          'INFO',
          'APO_IMPORT',
          `Parsed ${result.activeBandCount} active filters (safe PRE_GAIN=${result.safePreGainDb.toFixed(1)} dB)`,
        );
        this.notify({ kind: 'apo_imported', bandCount: result.activeBandCount });
      }
      return result;
    } finally {
      this.apoImportGate.settle(ticket);
    }
  }

  async exportApoText(bands: PeqBand[], preGainDb: number): Promise<string | null> {
    const text = await this.runTransportQuery('APO_EXPORT', (t) =>
      t.exportApoText(bands, clampPreGainDb(preGainDb)),
    );
    if (text !== null) {
      this.logs.push(
        'INFO',
        'APO_EXPORT',
        `Exported ${bands.length}-band Equalizer APO / REW text`,
      );
      this.notify({ kind: 'apo_exported' });
    }
    return text;
  }

  async exportCurrentApoText(): Promise<string | null> {
    return this.exportApoText(this.snapshot.peqBands, this.snapshot.preGainDb);
  }

  // ── 社区领域动作委托（唯一实现位于 CommunityStore） ──

  isPresetFavorited(presetId: string): boolean {
    return this.community.isPresetFavorited(presetId);
  }

  setCommunityScope(scope: CommunityScope): void {
    this.community.setScope(scope);
  }

  setCommunitySort(sort: CommunitySortMode): void {
    this.community.setSort(sort);
  }

  setCommunityTag(tag: string | null): void {
    this.community.setTag(tag);
  }

  refreshFavoriteCommunityPresets(): Promise<CommunityPresetRemoteDto[]> {
    return this.community.refreshFavoritePresets();
  }

  pruneStaleLocalFavorites(): number {
    return this.community.pruneStaleLocalFavorites();
  }

  loadCommunityTags(): Promise<CommunityTagDto[]> {
    return this.community.loadTags();
  }

  loadCommunityState(query?: string): Promise<void> {
    return this.community.loadState(query);
  }

  refreshCommunityAll(options?: { force?: boolean }): Promise<void> {
    return this.community.refreshAll(options);
  }

  searchCommunityPresets(query?: string): Promise<void> {
    return this.community.searchPresets(query);
  }

  loadMoreCommunityPresets(): Promise<void> {
    return this.community.loadMorePresets();
  }

  loginCommunity(req: CommunityLoginRequest): Promise<boolean> {
    return this.community.login(req);
  }

  sendCommunityEmailCode(region: CommunityRegion, email: string): Promise<boolean> {
    return this.community.sendEmailCode(region, email);
  }

  registerCommunity(request: CommunityRegisterRequest): Promise<CommunityRegisterResultDto | null> {
    return this.community.register(request);
  }

  openCommunityWeb(region: CommunityRegion): Promise<string | null> {
    return this.community.openWeb(region);
  }

  logoutCommunity(): Promise<boolean> {
    return this.community.logout();
  }

  toggleCommunityLike(presetId: string): Promise<boolean> {
    return this.community.toggleLike(presetId);
  }

  toggleCommunityFavorite(presetId: string): Promise<boolean> {
    return this.community.toggleFavorite(presetId);
  }

  loadCommunityComments(presetId: string): Promise<CommunityCommentDto[]> {
    return this.community.loadComments(presetId);
  }

  postCommunityComment(presetId: string, content: string): Promise<CommunityCommentDto> {
    return this.community.postComment(presetId, content);
  }

  deleteMyCommunityPreset(presetId: string): Promise<boolean> {
    return this.community.deleteMyPreset(presetId);
  }

  publishCurrentPeqToCommunity(
    req: Omit<PublishPresetRequest, 'bands' | 'preGainDb'>,
    overridePayload?: { bands: PeqBand[]; preGainDb: number },
  ): Promise<CommunityPresetRemoteDto | null> {
    return this.community.publishCurrentPeq(req, overridePayload);
  }

  applyRemoteCommunityPreset(preset: CommunityPresetRemoteDto): Promise<boolean> {
    return this.community.applyRemotePreset(preset);
  }

  // ── 蓝牙控制与高危操作 ──

  async btEnterPairing(): Promise<boolean> {
    return this.runCommand(
      'BT_CTRL',
      (t) => t.btEnterPairing(),
      () => {
        this.logs.push(this.activeTransportLogLevel, 'BT_CTRL', 'Bluetooth pairing mode triggered');
        this.notify({ kind: 'bt_pairing_entered' });
      },
    );
  }

  async btClearPdl(): Promise<boolean> {
    return this.runCommand(
      'BT_CTRL',
      (t) => t.btClearPdl(),
      () => {
        this.logs.push(this.activeTransportLogLevel, 'BT_CTRL', 'Bluetooth PDL cleared');
        this.notify({ kind: 'bt_pdl_cleared' });
      },
    );
  }

  async clearBtPairAndPowerOff(confirmed: boolean): Promise<boolean> {
    return this.runCommand(
      'HID_0x05',
      (t) => t.clearBtPairAndPowerOff(confirmed),
      () => {
        this.logs.push(
          'WARN',
          'HID_0x05',
          'Executed confirmed HID 0x05: BT pairing cleared & powered off (E-11)',
        );
        this.notify({ kind: 'bt_pair_cleared_and_powered_off' });
      },
    );
  }

  async setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<boolean> {
    const mode = this.getSwitchPersistenceMode('multipoint_labs');
    return this.runCommand(
      'BT_MULTIPOINT',
      (t) =>
        t.setSwitchWithPersistence({
          action: {
            switchId: 'multipoint_labs',
            enabled,
            acknowledgeLabsRisk,
            disableLdacAutomatically,
          },
          persistence: mode,
        }),
      (snap) => {
        this.logs.push(
          this.activeTransportLogLevel,
          'BT_MULTIPOINT',
          `BT_MULTIPOINT_LABS=${snap.multipointEnabled ? 'ON' : 'OFF'} (LDAC=${snap.ldacEnabled ? 'ON' : 'OFF'}, ${mode})`,
        );
        this.notify({ kind: 'multipoint_labs_changed', enabled: snap.multipointEnabled });
      },
    );
  }

  // ── 调试领域动作委托（唯一实现位于 DebugStore） ──

  readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot | null> {
    return this.debug.readAcmI2cRegister(busAddress, page, reg);
  }

  writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot | null> {
    return this.debug.writeAcmI2cRegister(busAddress, page, reg, value);
  }

  readDebugRamSnapshot(): Promise<DebugRamSnapshotDto | null> {
    return this.debug.readRamSnapshot();
  }

  refreshDebugAgentArmed(): Promise<boolean | null> {
    return this.debug.refreshDebugAgentArmed();
  }

  setDebugAgentArmed(armed: boolean): Promise<boolean | null> {
    return this.debug.setDebugAgentArmed(armed);
  }

  // ── 窗口宿主生命周期 ──

  async notifyMainWindowReady(): Promise<void> {
    if (!this.transport?.notifyMainWindowReady) return;
    try {
      await this.transport.notifyMainWindowReady();
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'WINDOW', `${normalized.code}: ${normalized.message}`);
    }
  }

  async openMainWindow(): Promise<void> {
    if (!this.transport) return;
    try {
      await this.transport.openMainWindow();
    } catch (err) {
      this.recordError(normalizeCommandError(err));
    }
  }

  async focusMainWindowTab(tab?: NavSection): Promise<void> {
    if (!this.transport) return;
    try {
      await this.transport.focusMainWindowTab(tab);
    } catch (err) {
      this.recordError(normalizeCommandError(err));
    }
  }

  async hideTrayWindow(): Promise<void> {
    if (!this.transport) return;
    try {
      await this.transport.hideTrayWindow();
    } catch (err) {
      this.recordError(normalizeCommandError(err));
    }
  }
}

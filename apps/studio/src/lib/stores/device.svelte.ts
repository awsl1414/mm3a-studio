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
  CommunityListParams,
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
  StorageCommunityFavoriteEntryDto,
  StudioSnapshotDto,
  StudioThemeId,
  SwitchActionPayload,
  VisualPreferencesDto,
} from '../types';
import type { LogsStore } from './logs.svelte';
import type { ToastStore } from './toast.svelte';

const KV_KEY_VOLUME_CONTROL_MODE = 'console.volume_control_mode';
const KV_KEY_VOLUME_UNMUTE_ON_UP = 'console.volume_unmute_on_up';
const KV_KEY_LOCAL_FAVORITE_IDS = 'community.local_favorite_ids';
const VOLUME_DELTA_NOTICE_TTL_MS = 2_800;

export type VolumeControlMode = 'absolute' | 'relative';

export interface VolumeDeltaNotice {
  delta: number;
  resultVolume: number;
  ts: number;
}

function presetToFavoriteCacheEntry(
  preset: CommunityPresetRemoteDto,
  sortOrder: number,
): StorageCommunityFavoriteEntryDto {
  const now = Date.now();
  return {
    presetId: preset.id,
    region: preset.region,
    title: preset.title || preset.id,
    author: preset.author ?? '',
    summary: preset.summary ?? '',
    preGainDb: clampPreGainDb(preset.preGainDb),
    bands: preset.bands.map((b, index) => ({
      index,
      freqHz: b.freq_hz,
      q: b.q,
      gainDb: b.gain_db,
      filterType: b.filter_type,
      enabled: b.filter_type !== 'Off',
    })),
    tags: [...(preset.tags ?? [])],
    remoteMeta: {
      downloads: preset.downloads,
      likes: preset.likes,
      favoritesCount: preset.favoritesCount,
      commentsCount: preset.commentsCount,
      verified: preset.verified,
      isFeatured: preset.isFeatured,
    },
    sortOrder,
    syncedAt: now,
    createdAt: now,
  };
}

export interface DeviceStoreOptions {
  transport?: StudioTransport;
  logs: LogsStore;
  toast?: ToastStore;
  onPreferencesSynced?: (prefs: VisualPreferencesDto) => void;
  onOtaStatusSynced?: (ota: OtaStatusDto) => void;
  onSnapshotSynced?: (snapshot: StudioSnapshotDto) => void;
}

export class DeviceStore {
  snapshot = $state.raw<StudioSnapshotDto>(createDisconnectedSnapshot());
  hydrated = $state<boolean>(false);
  loading = $derived(!this.hydrated);
  lastError = $state<CommandError | null>(null);
  lastActionNotice = $state<ActionNotice | null>(null);
  activeSection = $state<NavSection>('console');
  isPreviewMode = $state<boolean>(false);
  communitySession = $state<CommunitySessionDto>({
    signedIn: false,
    region: 'cn',
    accountHint: null,
    nickname: null,
    expiresAtEpochSec: null,
  });
  communityPresets = $state<CommunityPresetRemoteDto[]>([]);
  communityLoading = $state(false);
  communityAuthError = $state<CommandError | null>(null);
  communityError = $state<CommandError | null>(null);
  communityCommentsError = $state<CommandError | null>(null);
  communityScope = $state<CommunityScope>('all');
  communitySort = $state<CommunitySortMode>('downloads');
  communitySelectedTag = $state<string | null>(null);
  communitySearchQuery = $state('');
  communityTags = $state<CommunityTagDto[]>([]);
  localFavoriteIds = $state<string[]>([]);
  favoriteCommunityPresets = $state<CommunityPresetRemoteDto[]>([]);
  hasLoadedFavoritePresets = $state(false);
  private myCommunityPresets = $state<CommunityPresetRemoteDto[]>([]);
  private hasLoadedMyPresets = false;
  private favoritesFetchPromise: Promise<CommunityPresetRemoteDto[]> | null = null;
  linuxUsbPermission = $state<LinuxUsbPermissionStatusDto | null>(null);
  linuxUsbAuthorizing = $state(false);
  debugRamSnapshot = $state<DebugRamSnapshotDto | null>(null);
  debugRegisters = $state<I2cRegisterSnapshot[]>([]);

  /** 高频滑块拖动期间的本地即时预览值，避免每次 oninput 阻塞等待 IPC。 */
  pendingVolume = $state<number | null>(null);
  pendingBalanceDb = $state<number | null>(null);
  pendingLedBrightness = $state<number | null>(null);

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

  private transport: StudioTransport | null;
  private readonly injectedTransport: StudioTransport | null;
  private readonly logs: LogsStore;
  private readonly toast?: ToastStore;
  private readonly onPreferencesSynced?: (prefs: VisualPreferencesDto) => void;
  private readonly onOtaStatusSynced?: (ota: OtaStatusDto) => void;
  private readonly onSnapshotSynced?: (snapshot: StudioSnapshotDto) => void;
  private unlistenSnapshot: (() => void) | null = null;
  private unlistenNavigate: (() => void) | null = null;
  private unlistenPower: (() => void) | null = null;
  private unlistenOtaExitBlocked: (() => void) | null = null;
  private unlistenStorageChanged: (() => void) | null = null;
  private volumeDeltaNoticeTimer: ReturnType<typeof setTimeout> | null = null;
  private initGeneration = 0;
  private errorSeq = 0;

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
  private balanceQueued: { value: number; seq: number } | null = null;
  private balanceFlushPromise: Promise<boolean> | null = null;

  private ledThrottleTimer: ReturnType<typeof setTimeout> | null = null;
  private ledSeq = 0;
  private ledLastDispatchedSeq = 0;
  private ledDragging = false;
  private ledInFlight = false;
  private ledQueued: { value: number; seq: number } | null = null;
  private ledFlushPromise: Promise<boolean> | null = null;

  isOnline = $derived(this.snapshot.connected);
  /**
   * 仅反映音箱真实硬件连接/传输异常，严禁被社区 HTTP 错误（`community_*` / `scope === 'community'`）
   * 或非硬件操作错误误污染左下角硬件状态灯。
   */
  hardwareError = $derived.by<CommandError | null>(() => {
    const err = this.lastError;
    if (!err) return null;
    const reason = typeof err.details?.reason === 'string' ? err.details.reason : '';
    const scope = typeof err.details?.scope === 'string' ? err.details.scope : '';
    if (scope === 'community' || reason.startsWith('community_')) {
      return null;
    }
    return err;
  });
  capabilities = $derived<DeviceCapabilities>(this.snapshot.capabilities);
  platform = $derived<PlatformCapabilities>(this.snapshot.platform);
  extendedPlatform = $derived<ExtendedPlatformCapabilities>(
    __MM3A_MOBILE_BUILD__
      ? resolveExtendedPlatformCapabilities({
          ...this.snapshot.platform,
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
      : resolveExtendedPlatformCapabilities(this.snapshot.platform),
  );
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
  /** 是否具备直接向硬件写入参数均衡的控制通道（需在线且具备 USB 控制链路，排除离线与纯蓝牙态）。 */
  canWritePeqHardware = $derived(
    this.isOnline &&
      this.snapshot.canControlOffTimer &&
      this.snapshot.transportMode !== 'ble_gaia' &&
      this.snapshot.transportMode !== 'ble_gatt' &&
      this.snapshot.transportMode !== 'preview_ble_gatt' &&
      this.snapshot.transportMode !== 'disconnected' &&
      this.snapshot.transportMode !== 'powered_off',
  );
  canSwitchEqPreset = $derived(this.isOnline);
  canTogglePromptTone = $derived(this.isOnline);
  canToggleLdac = $derived(this.isOnline && !this.snapshot.multipointEnabled);
  canTriggerDangerPowerOff = $derived(this.isOnline);
  isDebugTrack = $derived(this.isOnline && this.snapshot.firmwareTrack === 'V2Debug');
  telemetryCodecLabel = $derived(decodeBtCodecLabel(this.snapshot.vu?.bt_codec));
  hubSignedIn = $derived(this.communitySession.signedIn);
  hubAccountName = $derived(this.communitySession.nickname ?? this.communitySession.accountHint);
  /**
   * 合并远端云收藏（已登录）与本机收藏的完整收藏预设列表，
   * 避免受公共列表第一页截断，同时保留访客态或尚未同步的本机收藏。
   */
  allFavoriteCommunityPresets = $derived.by<CommunityPresetRemoteDto[]>(() => {
    const byId = new Map<string, CommunityPresetRemoteDto>();
    if (this.communitySession.signedIn) {
      if (this.hasLoadedFavoritePresets) {
        for (const item of this.favoriteCommunityPresets) {
          byId.set(item.id, item);
        }
      } else {
        for (const item of this.communityPresets) {
          if (item.favorited) {
            byId.set(item.id, item);
          }
        }
      }
    }
    for (const id of this.localFavoriteIds) {
      if (byId.has(id)) continue;
      const localMatch =
        this.communityPresets.find((item) => item.id === id) ??
        this.myCommunityPresets.find((item) => item.id === id);
      if (localMatch) {
        byId.set(id, localMatch);
      }
    }
    return [...byId.values()];
  });
  staleLocalFavoriteCount = $derived.by<number>(() => {
    if (this.localFavoriteIds.length === 0) return 0;
    const knownIds = new Set<string>();
    for (const item of this.communityPresets) knownIds.add(item.id);
    for (const item of this.myCommunityPresets) knownIds.add(item.id);
    for (const item of this.favoriteCommunityPresets) knownIds.add(item.id);
    if (knownIds.size === 0) return 0;
    let stale = 0;
    for (const id of this.localFavoriteIds) {
      if (!knownIds.has(id)) stale += 1;
    }
    return stale;
  });
  sortedCommunityPresets = $derived.by<CommunityPresetRemoteDto[]>(() => {
    const scope = this.communityScope;
    let source: CommunityPresetRemoteDto[];

    if (scope === 'mine') {
      if (!this.communitySession.signedIn) {
        return [];
      }
      if (this.hasLoadedMyPresets) {
        source = [...this.myCommunityPresets];
      } else {
        const nick = this.communitySession.nickname;
        const uname = this.communitySession.username;
        source = this.communityPresets.filter(
          (item) =>
            (nick !== null && item.author === nick) ||
            (uname !== null && uname !== undefined && item.author === uname),
        );
      }
    } else if (scope === 'featured') {
      source = this.communityPresets.filter((item) => item.isFeatured || item.verified);
    } else if (scope === 'favorites') {
      source = [...this.allFavoriteCommunityPresets];
    } else {
      source = [...this.communityPresets];
    }

    const selectedTag = this.communitySelectedTag?.trim() ?? '';
    if (selectedTag) {
      const matchedTag = this.communityTags.find(
        (tag) => tag.uuid === selectedTag || tag.title.toLowerCase() === selectedTag.toLowerCase(),
      );
      const tagNeedles = new Set<string>([selectedTag.toLowerCase()]);
      if (matchedTag) {
        tagNeedles.add(matchedTag.uuid.toLowerCase());
        tagNeedles.add(matchedTag.title.toLowerCase());
      }
      source = source.filter(
        (item) =>
          tagNeedles.has(item.tag.toLowerCase()) ||
          item.tags.some((t) => tagNeedles.has(t.toLowerCase())),
      );
    }

    const search = this.communitySearchQuery.trim().toLowerCase();
    if (search) {
      source = source.filter(
        (item) =>
          item.title.toLowerCase().includes(search) ||
          item.summary.toLowerCase().includes(search) ||
          item.author.toLowerCase().includes(search) ||
          item.tag.toLowerCase().includes(search) ||
          item.tags.some((t) => t.toLowerCase().includes(search)),
      );
    }

    const sortMode = this.communitySort;
    source.sort((a, b) => {
      switch (sortMode) {
        case 'likes':
          return b.likes - a.likes || b.downloads - a.downloads;
        case 'favorites':
          return b.favoritesCount - a.favoritesCount || b.likes - a.likes;
        case 'downloads':
          return b.downloads - a.downloads || b.likes - a.likes;
        case 'comments':
          return b.commentsCount - a.commentsCount || b.likes - a.likes;
        default: {
          const scoreA =
            (a.isFeatured ? 4000 : 0) +
            (a.verified ? 1500 : 0) +
            a.likes * 2 +
            a.favoritesCount * 3 +
            a.downloads * 0.05;
          const scoreB =
            (b.isFeatured ? 4000 : 0) +
            (b.verified ? 1500 : 0) +
            b.likes * 2 +
            b.favoritesCount * 3 +
            b.downloads * 0.05;
          return scoreB - scoreA;
        }
      }
    });

    return source;
  });
  activeInputMeta = $derived(INPUT_SOURCE_MAP[this.snapshot.inputSource]);
  displayedVolume = $derived(this.pendingVolume ?? this.snapshot.masterVolume);
  displayedBalanceDb = $derived(this.pendingBalanceDb ?? this.snapshot.lrBalanceDb);
  displayedLedBrightness = $derived(this.pendingLedBrightness ?? this.snapshot.led.brightness);
  effectiveLedHex = $derived(
    this.displayedLedBrightness === 0
      ? 'var(--color-studio-elevated)'
      : this.snapshot.led.mode === 'custom_rgb' || this.snapshot.led.mode === 'vu_rhythm'
        ? rgbToHex(this.snapshot.led.r, this.snapshot.led.g, this.snapshot.led.b)
        : INPUT_SOURCE_MAP[this.snapshot.inputSource].ledColorHex,
  );
  /** 离线默认轨虽为保守 Stock125，但未连音箱时绝不误报 `'guarding_flash'`，统一回落待机 `'calm'`。 */
  assistantMood = $derived<AssistantMood>(this.resolveAssistantMood(DEFAULT_THEME_ID));

  constructor(options: DeviceStoreOptions) {
    this.injectedTransport = options.transport ?? null;
    this.transport = options.transport ?? null;
    // 浏览器开发预览在同步首帧即处于预览模式，消除顶栏轨道切换器异步挂载导致的 CLS 跳变。
    this.isPreviewMode = options.transport
      ? options.transport.isPreview
      : import.meta.env.DEV && !isTauriRuntime();
    this.logs = options.logs;
    this.toast = options.toast;
    this.onPreferencesSynced = options.onPreferencesSynced;
    this.onOtaStatusSynced = options.onOtaStatusSynced;
    this.onSnapshotSynced = options.onSnapshotSynced;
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
    this.lastError = null;

    try {
      const transport = this.injectedTransport ?? (await resolveStudioTransport());
      if (gen !== this.initGeneration) {
        return null;
      }
      this.transport = transport;
      this.isPreviewMode = transport.isPreview;

      // 先并发注册全部宿主事件订阅再拉取首帧快照，确保不错过事件且避免多轮串行 IPC 往返。
      const [unsubStorage, unsubSnapshot, unsubNav, unsubPower, unsubOtaBlocked] =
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
        unsubNav();
        unsubPower?.();
        unsubOtaBlocked?.();
        return null;
      }
      this.unlistenStorageChanged = unsubStorage;
      this.unlistenSnapshot = unsubSnapshot;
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
      this.applySnapshot(initial);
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
    this.teardownListenerOnly();
    this.volumeDragging = false;
    this.balanceDragging = false;
    this.ledDragging = false;
    this.volumeQueued = null;
    this.balanceQueued = null;
    this.ledQueued = null;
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

  private teardownListenerOnly(): void {
    if (this.unlistenSnapshot) {
      this.unlistenSnapshot();
      this.unlistenSnapshot = null;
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
      tasks.push(
        transport
          .storageGetKvNamespace('console')
          .then((entries) => {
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
          }),
      );
    }

    if (scope === 'all' || scope === 'favorites') {
      tasks.push(
        (async () => {
          const mergedIds = new Set<string>();
          await Promise.all([
            transport.storageListCommunityFavorites
              ? transport
                  .storageListCommunityFavorites()
                  .then((cached) => {
                    for (const entry of cached) {
                      mergedIds.add(entry.presetId);
                    }
                  })
                  .catch((err) => {
                    const normalized = normalizeCommandError(err);
                    this.logs.push(
                      'WARN',
                      'STORAGE',
                      `reload favorite cache failed: ${normalized.message}`,
                    );
                  })
              : Promise.resolve(),
            transport.storageGetKvNamespace
              ? transport
                  .storageGetKvNamespace('community')
                  .then((entries) => {
                    const idsEntry = entries.find((e) => e.key === KV_KEY_LOCAL_FAVORITE_IDS);
                    if (idsEntry && Array.isArray(idsEntry.value)) {
                      for (const item of idsEntry.value) {
                        if (typeof item === 'string' && item.length > 0) {
                          mergedIds.add(item);
                        }
                      }
                    }
                  })
                  .catch((err) => {
                    const normalized = normalizeCommandError(err);
                    this.logs.push(
                      'WARN',
                      'STORAGE',
                      `reload local favorite ids failed: ${normalized.message}`,
                    );
                  })
              : Promise.resolve(),
          ]);
          this.localFavoriteIds = Array.from(mergedIds);
        })(),
      );
    }

    if (tasks.length > 0) {
      await Promise.all(tasks);
    }
  }

  private persistLocalFavorites(ids: readonly string[]): void {
    const transport = this.transport;
    if (!transport) return;
    if (transport.storageSetKvEntry) {
      void transport
        .storageSetKvEntry(KV_KEY_LOCAL_FAVORITE_IDS, 'community', [...ids])
        .catch(() => undefined);
    }
    if (transport.storageSyncCommunityFavorites) {
      const presetMap = new Map<string, CommunityPresetRemoteDto>();
      for (const p of this.favoriteCommunityPresets) presetMap.set(p.id, p);
      for (const p of this.communityPresets) {
        if (!presetMap.has(p.id)) presetMap.set(p.id, p);
      }
      const cacheEntries: StorageCommunityFavoriteEntryDto[] = [];
      ids.forEach((id, idx) => {
        const preset = presetMap.get(id);
        if (preset && preset.bands.length > 0) {
          cacheEntries.push(presetToFavoriteCacheEntry(preset, idx));
        }
      });
      if (cacheEntries.length > 0) {
        void transport.storageSyncCommunityFavorites(cacheEntries, null).catch(() => undefined);
      }
    }
  }

  setVolumeControlMode(mode: VolumeControlMode): void {
    if (this.volumeControlMode === mode) return;
    this.volumeControlMode = mode;
    if (this.transport?.storageSetKvEntry) {
      void this.transport
        .storageSetKvEntry(KV_KEY_VOLUME_CONTROL_MODE, 'console', mode)
        .catch(() => undefined);
    }
  }

  setVolumeUnmuteOnUp(enabled: boolean): void {
    if (this.volumeUnmuteOnUp === enabled) return;
    this.volumeUnmuteOnUp = enabled;
    if (this.transport?.storageSetKvEntry) {
      void this.transport
        .storageSetKvEntry(KV_KEY_VOLUME_UNMUTE_ON_UP, 'console', enabled)
        .catch(() => undefined);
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

  private previewPlatformOverride: ExtendedPlatformCapabilities | null =
    import.meta.env.DEV || !isTauriRuntime() ? parsePreviewPlatformQuery() : null;

  private decorateSnapshotWithPreviewPlatform(incoming: StudioSnapshotDto): StudioSnapshotDto {
    if (!this.previewPlatformOverride || (!import.meta.env.DEV && isTauriRuntime())) {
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
    if (!import.meta.env.DEV && isTauriRuntime()) return;
    this.previewPlatformOverride = override ? { ...override } : null;
    if (override) {
      this.snapshot = this.decorateSnapshotWithPreviewPlatform({
        ...this.snapshot,
        revision: this.snapshot.revision + 1,
      });
    }
  }

  /** 单调 revision 门控：仅接受 revision >= 当前值的快照，丢弃乱序旧包。 */
  applySnapshot(incoming: StudioSnapshotDto): boolean {
    if (this.snapshot.revision > 0 && incoming.revision < this.snapshot.revision) {
      return false;
    }
    const effective = this.decorateSnapshotWithPreviewPlatform(incoming);
    this.snapshot = effective;
    this.onPreferencesSynced?.(effective.preferences);
    this.onOtaStatusSynced?.(effective.ota);
    this.onSnapshotSynced?.(effective);
    return true;
  }

  clearError(): void {
    this.lastError = null;
  }

  clearCommunityAuthError(): void {
    this.communityAuthError = null;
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

  private async runCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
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
      return false;
    }
  }

  async refreshSnapshot(): Promise<void> {
    await this.runCommand(
      'HID 0x4B',
      (t) => t.getStudioSnapshot(),
      (snap) => {
        this.logs.push(
          'USB',
          'HID 0x4B',
          `Snapshot rev=${snap.revision} fw=${snap.firmwareVersion}`,
        );
        this.notify({ kind: 'snapshot_refreshed' });
      },
    );
    void this.refreshLinuxUsbPermission();
  }

  async refreshLinuxUsbPermission(): Promise<LinuxUsbPermissionStatusDto | null> {
    if (!this.transport || this.extendedPlatform.os !== 'linux') return null;
    try {
      const status = await this.transport.getLinuxUsbPermissionStatus();
      this.linuxUsbPermission = status;
      return status;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'LINUX_UDEV', `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  async installLinuxUdevRules(): Promise<LinuxUsbAuthResultDto | null> {
    if (!this.transport || this.linuxUsbAuthorizing) return null;
    this.linuxUsbAuthorizing = true;
    try {
      const result = await this.transport.installLinuxUdevRules();
      this.linuxUsbPermission = result.status;
      if (result.cancelled) {
        this.notify({ kind: 'linux_usb_auth_cancelled' });
      } else if (result.authorized) {
        this.lastError = null;
        this.notify({ kind: 'linux_usb_authorized' });
        await this.refreshSnapshot();
      } else if (result.message) {
        this.recordError({
          code: 'TRANSPORT_IO',
          message: result.message,
          recoverable: true,
          details: { reason: 'linux_udev_install_failed' },
        });
      }
      return result;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.recordError(normalized);
      this.logs.push('WARN', 'LINUX_UDEV', `${normalized.code}: ${normalized.message}`);
      return null;
    } finally {
      this.linuxUsbAuthorizing = false;
    }
  }

  async setInputSource(input: InputSource): Promise<void> {
    await this.runCommand(
      'CMD_INPUT',
      (t) => t.setInputSource(input),
      () => {
        const meta = INPUT_SOURCE_MAP[input];
        this.logs.push('USB', 'CMD_INPUT', `Input -> ${meta.shortLabel}`);
        this.notify({ kind: 'input_switched', input });
      },
    );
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
          lastOk = await this.runCommand(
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
    return this.runCommand(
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
    return this.runCommand(
      'SOFT_MUTE',
      (t) => t.toggleMute(),
      (snap) => {
        this.logs.push('I2C', 'ACM8625S', snap.muted ? 'SOFT_MUTE=1 (0x58/0x5C)' : 'SOFT_MUTE=0');
        this.notify({ kind: 'mute_changed', muted: snap.muted });
      },
    );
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
    return this.runCommand(
      'OFF_TIMER',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'off_timer', enabled, minutes: safeMinutes },
          persistence: 'temporary',
        }),
      (snap) => {
        this.logs.push(
          'USB',
          'OFF_TIMER',
          `OFF_TIMER enabled=${snap.sleep.off_timer_enabled} minutes=${snap.sleep.off_timer_minutes} (temporary)`,
        );
        this.notify({
          kind: 'off_timer_changed',
          enabled: snap.sleep.off_timer_enabled,
          minutes: snap.sleep.off_timer_minutes,
        });
      },
    );
  }

  async toggleLrReverse(): Promise<void> {
    const next = !this.snapshot.lrReverse;
    const mode = this.getSwitchPersistenceMode('lr_reverse');
    await this.runCommand(
      'LR_REVERSE',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'lr_reverse', reversed: next },
          persistence: mode,
        }),
      () => {
        this.logs.push('I2C', 'ACM8625S', `LR_SWAP=${next ? '1' : '0'} (${mode})`);
        this.notify({ kind: 'lr_reverse_changed', reversed: next });
      },
    );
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
    if (this.balanceThrottleTimer) {
      clearTimeout(this.balanceThrottleTimer);
      this.balanceThrottleTimer = null;
      if (this.pendingBalanceDb !== null) {
        await this.dispatchBalanceSingleFlight(this.pendingBalanceDb, this.balanceSeq);
      }
      return;
    }
    if (this.balanceInFlight) {
      if (this.pendingBalanceDb !== null && this.balanceSeq > this.balanceLastDispatchedSeq) {
        this.balanceQueued = { value: this.pendingBalanceDb, seq: this.balanceSeq };
      }
      await this.balanceFlushPromise;
      return;
    }
    if (this.pendingBalanceDb !== null) {
      if (this.balanceLastDispatchedSeq < this.balanceSeq) {
        await this.dispatchBalanceSingleFlight(this.pendingBalanceDb, this.balanceSeq);
      } else {
        this.pendingBalanceDb = null;
      }
    }
  }

  private dispatchBalanceSingleFlight(value: number, seq: number): Promise<boolean> {
    if (this.balanceInFlight) {
      this.balanceQueued = { value, seq };
      return this.balanceFlushPromise ?? Promise.resolve(true);
    }
    this.balanceInFlight = true;
    const promise = (async (): Promise<boolean> => {
      let lastOk = true;
      let next: { value: number; seq: number } | null = { value, seq };
      try {
        while (next) {
          const current = next;
          this.balanceQueued = null;
          this.balanceLastDispatchedSeq = current.seq;
          const balanceMode = this.getSwitchPersistenceMode('lr_balance');
          lastOk = await this.runCommand(
            'FINE_TRIM',
            (t) =>
              t.setSwitchWithPersistence({
                action: { switchId: 'lr_balance', balanceDb: current.value },
                persistence: balanceMode,
              }),
            (snap) => {
              this.logs.push(
                'I2C',
                'FINE_TRIM',
                `LR_BALANCE=${snap.lrBalanceDb.toFixed(2)} dB (${balanceMode})`,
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
            next = { value: this.pendingBalanceDb, seq: this.balanceSeq };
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
        void this.dispatchBalanceSingleFlight(this.pendingBalanceDb, this.balanceSeq);
      }
    }, UI_THROTTLE_MS.BALANCE);
  }

  async setLrBalance(balanceDb: number): Promise<boolean> {
    this.balanceDragging = false;
    if (this.balanceThrottleTimer) {
      clearTimeout(this.balanceThrottleTimer);
      this.balanceThrottleTimer = null;
    }
    const quantized =
      Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB;
    this.pendingBalanceDb = quantized;
    const seq = ++this.balanceSeq;
    return this.dispatchBalanceSingleFlight(quantized, seq);
  }

  async toggleMonoDownmix(): Promise<void> {
    const next = !this.snapshot.monoDownmix;
    await this.runCommand(
      'DSP_MIXER',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'mono_downmix', enabled: next },
          persistence: 'temporary',
        }),
      () => {
        this.logs.push('I2C', 'DSP_MIXER', `MONO_DOWNMIX=${next ? 'ON' : 'OFF'} (temporary)`);
        this.notify({ kind: 'mono_downmix_changed', enabled: next });
      },
    );
  }

  async toggleBtGameMode(): Promise<void> {
    const next = !this.snapshot.btGameMode;
    const mode = this.getSwitchPersistenceMode('bt_game_mode');
    await this.runCommand(
      'BT_LATENCY',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'bt_game_mode', enabled: next },
          persistence: mode,
        }),
      () => {
        this.logs.push('USB', 'BT_LATENCY', `BT_GAME_60MS=${next ? 'ON' : 'OFF'} (${mode})`);
        this.notify({ kind: 'bt_game_mode_changed', enabled: next });
      },
    );
  }

  async setEqPreset(preset: EqPreset): Promise<void> {
    await this.runCommand(
      'DSP_EQ',
      (t) => t.setEqPreset(preset),
      () => {
        this.logs.push('I2C', 'DSP_EQ', `EQ_PRESET=${preset}`);
        this.notify({ kind: 'eq_preset_applied', preset });
      },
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
        this.logs.push('USB', 'PRE_GAIN', `PRE_GAIN=${snap.preGainDb.toFixed(2)} dB`);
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
          `Atomic 8-band PEQ + PRE_GAIN=${snap.preGainDb.toFixed(1)} dB (persist=${persist})`,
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
    if (this.ledThrottleTimer) {
      clearTimeout(this.ledThrottleTimer);
      this.ledThrottleTimer = null;
      if (this.pendingLedBrightness !== null) {
        await this.dispatchLedBrightnessSingleFlight(this.pendingLedBrightness, this.ledSeq);
      }
      return;
    }
    if (this.ledInFlight) {
      if (this.pendingLedBrightness !== null && this.ledSeq > this.ledLastDispatchedSeq) {
        this.ledQueued = { value: this.pendingLedBrightness, seq: this.ledSeq };
      }
      await this.ledFlushPromise;
      return;
    }
    if (this.pendingLedBrightness !== null) {
      if (this.ledLastDispatchedSeq < this.ledSeq) {
        await this.dispatchLedBrightnessSingleFlight(this.pendingLedBrightness, this.ledSeq);
      } else {
        this.pendingLedBrightness = null;
      }
    }
  }

  private dispatchLedBrightnessSingleFlight(value: number, seq: number): Promise<boolean> {
    if (this.ledInFlight) {
      this.ledQueued = { value, seq };
      return this.ledFlushPromise ?? Promise.resolve(true);
    }
    this.ledInFlight = true;
    const promise = (async (): Promise<boolean> => {
      let lastOk = true;
      let next: { value: number; seq: number } | null = { value, seq };
      try {
        while (next) {
          const current = next;
          this.ledQueued = null;
          this.ledLastDispatchedSeq = current.seq;
          const ledMode = this.getSwitchPersistenceMode('led_state');
          const nextLed: LedConfig = {
            ...this.snapshot.led,
            brightness: current.value,
            persist: ledMode === 'persistent',
          };
          lastOk = await this.runCommand(
            'WS2812B',
            (t) =>
              t.setSwitchWithPersistence({
                action: { switchId: 'led_state', led: nextLed },
                persistence: ledMode,
              }),
            (snap) => {
              this.logs.push(
                'INFO',
                'WS2812B',
                `LED brightness=${snap.led.brightness}/${LED_DEFAULTS.BRIGHTNESS_MAX} customRGB=${snap.led.custom_rgb_enabled} (${rgbToHex(snap.led.r, snap.led.g, snap.led.b)}, ${ledMode})`,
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
            next = { value: this.pendingLedBrightness, seq: this.ledSeq };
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
        void this.dispatchLedBrightnessSingleFlight(this.pendingLedBrightness, this.ledSeq);
      }
    }, UI_THROTTLE_MS.LED_BRIGHTNESS);
  }

  async commitLedBrightness(brightness: number): Promise<boolean> {
    this.ledDragging = false;
    if (this.ledThrottleTimer) {
      clearTimeout(this.ledThrottleTimer);
      this.ledThrottleTimer = null;
    }
    const clamped = Math.round(
      Math.max(LED_DEFAULTS.BRIGHTNESS_MIN, Math.min(LED_DEFAULTS.BRIGHTNESS_MAX, brightness)),
    );
    this.pendingLedBrightness = clamped;
    const seq = ++this.ledSeq;
    return this.dispatchLedBrightnessSingleFlight(clamped, seq);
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
    const ledPersistMode = this.getSwitchPersistenceMode('led_state');
    const resolvedLedMode =
      partial.mode ??
      (partial.custom_rgb_enabled !== undefined
        ? partial.custom_rgb_enabled
          ? 'custom_rgb'
          : 'stock'
        : this.snapshot.led.mode);
    const next: LedConfig = {
      ...this.snapshot.led,
      ...partial,
      mode: resolvedLedMode,
      custom_rgb_enabled: resolvedLedMode === 'custom_rgb',
      persist: partial.persist ?? ledPersistMode === 'persistent',
    };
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
    if (partial.brightness !== undefined && !this.ledDragging && !this.ledInFlight) {
      this.pendingLedBrightness = null;
    }
    return ok;
  }

  async updateSleep(partial: Partial<SleepConfig>): Promise<boolean> {
    const sleepMode = this.getSwitchPersistenceMode('auto_sleep');
    const next: SleepConfig = {
      ...this.snapshot.sleep,
      ...partial,
    };
    return this.runCommand(
      'POWER_MGR',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'auto_sleep', sleep: next },
          persistence: sleepMode,
        }),
      (snap) => {
        this.logs.push(
          'USB',
          'POWER_MGR',
          `AUTO_SLEEP enabled=${snap.sleep.auto_sleep_enabled} timeout=${snap.sleep.timeout_sec}s (${sleepMode})`,
        );
      },
    );
  }

  async togglePromptToneMuted(): Promise<void> {
    const next = !this.snapshot.promptToneMuted;
    const mode = this.getSwitchPersistenceMode('prompt_tone_muted');
    await this.runCommand(
      'PROMPT_TONE',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'prompt_tone_muted', muted: next },
          persistence: mode,
        }),
      () => {
        this.logs.push('USB', 'PROMPT_TONE', `PROMPT_TONE_MUTED=${next} (${mode})`);
      },
    );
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
        this.logs.push('USB', 'NVRAM', `BOOT_DEFAULT_INPUT=${source ?? 'FOLLOW_LAST'} (${mode})`);
        this.notify({ kind: 'boot_default_input_changed', source });
      },
    );
  }

  async toggleLdac(): Promise<void> {
    const next = !this.snapshot.ldacEnabled;
    await this.runCommand(
      'BT_CODEC',
      (t) => t.setLdacEnabled(next),
      () => {
        this.logs.push('USB', 'BT_CODEC', `SONY_LDAC=${next ? 'ON' : 'OFF'}`);
      },
    );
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
  ): Promise<T | null> {
    if (!this.transport) {
      this.recordError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      return null;
    }
    const startErrorSeq = this.errorSeq;
    try {
      const result = await action(this.transport);
      if (this.errorSeq === startErrorSeq) {
        this.lastError = null;
      }
      return result;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.recordError(normalized);
      this.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  async solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult | null> {
    const result = await this.runTransportQuery('AUTOEQ', (t) => t.solveAutoEq(req));
    if (result) {
      this.logs.push(
        'INFO',
        'AUTOEQ',
        `Solved ${result.targetCurve}: RMS ${result.rmsErrorBeforeDb.toFixed(2)} -> ${result.rmsErrorAfterDb.toFixed(2)} dB, preGain=${result.recommendedPreGainDb.toFixed(1)} dB`,
      );
    }
    return result;
  }

  async applyAutoEqSolution(solution: AutoEqSolveResult): Promise<boolean> {
    const clamped = clampPreGainDb(solution.recommendedPreGainDb);
    return this.runCommand(
      'AUTOEQ',
      (t) => t.applyPeqBands(solution.bands, clamped, true),
      (snap) => {
        this.logs.push(
          'I2C',
          'AUTOEQ',
          `Applied ${solution.targetCurve} 8-band PEQ + PRE_GAIN=${snap.preGainDb.toFixed(1)} dB`,
        );
        this.notify({ kind: 'autoeq_applied', targetCurve: solution.targetCurve });
      },
    );
  }

  async importApoText(text: string): Promise<ApoImportResult | null> {
    const result = await this.runTransportQuery('APO_IMPORT', (t) => t.importApoText(text));
    if (result) {
      this.logs.push(
        'INFO',
        'APO_IMPORT',
        `Parsed ${result.activeBandCount} active filters (safe PRE_GAIN=${result.safePreGainDb.toFixed(1)} dB)`,
      );
      this.notify({ kind: 'apo_imported', bandCount: result.activeBandCount });
    }
    return result;
  }

  async exportCurrentApoText(): Promise<string | null> {
    const text = await this.runTransportQuery('APO_EXPORT', (t) =>
      t.exportApoText(this.snapshot.peqBands, this.snapshot.preGainDb),
    );
    if (text !== null) {
      this.logs.push('INFO', 'APO_EXPORT', 'Exported 8-band Equalizer APO / REW text');
      this.notify({ kind: 'apo_exported' });
    }
    return text;
  }

  private tagCommunityError(err: CommandError): CommandError {
    return {
      ...err,
      details: {
        ...err.details,
        scope: 'community',
      },
    };
  }

  private async runCommunityQuery<T>(
    action: (transport: StudioTransport) => Promise<T>,
  ): Promise<T | null> {
    if (!this.transport) {
      const err = this.tagCommunityError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      this.communityError = err;
      return null;
    }
    const startErrorSeq = this.errorSeq;
    try {
      const result = await action(this.transport);
      if (this.errorSeq === startErrorSeq) {
        this.communityError = null;
      }
      return result;
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      this.communityError = normalized;
      this.logs.push('WARN', 'MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  isPresetFavorited(presetId: string): boolean {
    if (this.communitySession.signedIn) {
      if (this.favoriteCommunityPresets.some((item) => item.id === presetId)) {
        return true;
      }
      if (!this.hasLoadedFavoritePresets) {
        const found =
          this.communityPresets.find((item) => item.id === presetId) ??
          this.myCommunityPresets.find((item) => item.id === presetId);
        if (found?.favorited) {
          return true;
        }
      }
    }
    return this.localFavoriteIds.includes(presetId);
  }

  setCommunityScope(scope: CommunityScope): void {
    this.communityScope = scope;
    if (scope === 'mine' && this.communitySession.signedIn && this.transport) {
      void this.loadMyCommunityPresets();
    } else if (scope === 'favorites' && this.communitySession.signedIn && this.transport) {
      void this.refreshFavoriteCommunityPresets();
    }
  }

  setCommunitySort(sort: CommunitySortMode): void {
    this.communitySort = sort;
  }

  private resolveSelectedTagId(): string | null {
    const raw = this.communitySelectedTag?.trim() ?? '';
    if (!raw) return null;
    const matched = this.communityTags.find(
      (item) => item.uuid === raw || item.title.toLowerCase() === raw.toLowerCase(),
    );
    return matched ? matched.uuid : raw;
  }

  setCommunityTag(tag: string | null): void {
    const trimmed = tag?.trim() ?? '';
    if (!trimmed) {
      this.communitySelectedTag = null;
      return;
    }
    const matched = this.communityTags.find(
      (item) => item.uuid === trimmed || item.title.toLowerCase() === trimmed.toLowerCase(),
    );
    this.communitySelectedTag = matched ? matched.uuid : trimmed;
  }

  private async loadMyCommunityPresets(): Promise<void> {
    const mine = await this.runCommunityQuery((t) => t.listMyCommunityPresets());
    if (mine) {
      this.myCommunityPresets = mine;
      this.hasLoadedMyPresets = true;
    }
  }

  async refreshFavoriteCommunityPresets(): Promise<CommunityPresetRemoteDto[]> {
    if (!this.transport || !this.communitySession.signedIn) {
      return this.allFavoriteCommunityPresets;
    }
    if (this.favoritesFetchPromise) {
      return this.favoritesFetchPromise;
    }
    const task = (async (): Promise<CommunityPresetRemoteDto[]> => {
      this.communityLoading = true;
      try {
        const favs = await this.runCommunityQuery((t) => t.listCommunityFavorites());
        if (!favs) {
          return this.favoriteCommunityPresets;
        }
        const normalized = favs.map((item) => ({ ...item, favorited: true }));
        this.favoriteCommunityPresets = normalized;
        this.hasLoadedFavoritePresets = true;
        const favIdSet = new Set(normalized.map((item) => item.id));
        this.communityPresets = this.communityPresets.map((item) =>
          favIdSet.has(item.id) !== item.favorited
            ? { ...item, favorited: favIdSet.has(item.id) }
            : item,
        );
        this.myCommunityPresets = this.myCommunityPresets.map((item) =>
          favIdSet.has(item.id) !== item.favorited
            ? { ...item, favorited: favIdSet.has(item.id) }
            : item,
        );
        this.communitySession = {
          ...this.communitySession,
          favoritesCount: normalized.length,
        };
        return normalized;
      } finally {
        this.communityLoading = false;
        this.favoritesFetchPromise = null;
      }
    })();
    this.favoritesFetchPromise = task;
    return task;
  }

  pruneStaleLocalFavorites(): number {
    if (this.localFavoriteIds.length === 0) return 0;
    const knownIds = new Set<string>();
    for (const item of this.communityPresets) knownIds.add(item.id);
    for (const item of this.myCommunityPresets) knownIds.add(item.id);
    for (const item of this.favoriteCommunityPresets) knownIds.add(item.id);
    if (knownIds.size === 0) return 0;
    const kept = this.localFavoriteIds.filter((id) => knownIds.has(id));
    const removed = this.localFavoriteIds.length - kept.length;
    if (removed > 0) {
      this.localFavoriteIds = kept;
      this.persistLocalFavorites(kept);
    }
    return removed;
  }

  async loadCommunityTags(): Promise<CommunityTagDto[]> {
    const tags = await this.runCommunityQuery((t) => t.listCommunityTags());
    if (tags) {
      this.communityTags = tags;
      return tags;
    }
    return this.communityTags;
  }

  async loadCommunityState(query?: string): Promise<void> {
    if (!this.transport) return;
    if (query !== undefined) {
      this.communitySearchQuery = query;
    }
    this.communityLoading = true;
    const startErrorSeq = this.errorSeq;
    const transport = this.transport;
    try {
      const [sessionRes, presetsRes] = await Promise.allSettled([
        transport.getCommunitySession(),
        transport.listCommunityPresets(query),
      ]);
      let batchError: CommandError | null = null;
      if (sessionRes.status === 'fulfilled') {
        this.communitySession = sessionRes.value;
      } else {
        batchError = this.tagCommunityError(normalizeCommandError(sessionRes.reason));
        this.logs.push('WARN', 'MOONDROP_HUB', `${batchError.code}: ${batchError.message}`);
      }
      if (presetsRes.status === 'fulfilled') {
        this.communityPresets = presetsRes.value;
      } else {
        const err = this.tagCommunityError(normalizeCommandError(presetsRes.reason));
        this.logs.push('WARN', 'MOONDROP_HUB', `${err.code}: ${err.message}`);
        batchError = batchError ?? err;
      }
      if (batchError) {
        this.communityError = batchError;
      } else if (this.errorSeq === startErrorSeq) {
        this.communityError = null;
      }
    } finally {
      this.communityLoading = false;
    }
  }

  async refreshCommunityAll(): Promise<void> {
    if (!this.transport) return;
    this.communityLoading = true;
    const startErrorSeq = this.errorSeq;
    const transport = this.transport;
    const listParams: CommunityListParams = {
      query: this.communitySearchQuery.trim() || null,
      tagId: this.resolveSelectedTagId(),
    };
    try {
      const [sessionRes, presetsRes, tagsRes] = await Promise.allSettled([
        transport.getCommunitySession(),
        transport.listCommunityPresets(listParams),
        transport.listCommunityTags(),
      ]);
      let batchError: CommandError | null = null;
      if (sessionRes.status === 'fulfilled') {
        this.communitySession = sessionRes.value;
      } else {
        batchError = this.tagCommunityError(normalizeCommandError(sessionRes.reason));
        this.logs.push('WARN', 'MOONDROP_HUB', `${batchError.code}: ${batchError.message}`);
      }
      if (presetsRes.status === 'fulfilled') {
        this.communityPresets = presetsRes.value;
      } else {
        const err = this.tagCommunityError(normalizeCommandError(presetsRes.reason));
        this.logs.push('WARN', 'MOONDROP_HUB', `${err.code}: ${err.message}`);
        batchError = batchError ?? err;
      }
      if (tagsRes.status === 'fulfilled') {
        this.communityTags = tagsRes.value;
      } else {
        const err = this.tagCommunityError(normalizeCommandError(tagsRes.reason));
        this.logs.push('WARN', 'MOONDROP_HUB', `${err.code}: ${err.message}`);
        batchError = batchError ?? err;
      }

      if (this.communitySession.signedIn) {
        const [mineRes, favsRes] = await Promise.allSettled([
          transport.listMyCommunityPresets(),
          transport.listCommunityFavorites(),
        ]);
        if (mineRes.status === 'fulfilled') {
          this.myCommunityPresets = mineRes.value;
          this.hasLoadedMyPresets = true;
        }
        if (favsRes.status === 'fulfilled') {
          const normalizedFavs = favsRes.value.map((item) => ({ ...item, favorited: true }));
          this.favoriteCommunityPresets = normalizedFavs;
          this.hasLoadedFavoritePresets = true;
          const favIds = new Set(normalizedFavs.map((item) => item.id));
          this.communityPresets = this.communityPresets.map((item) =>
            favIds.has(item.id) !== item.favorited
              ? { ...item, favorited: favIds.has(item.id) }
              : item,
          );
          this.myCommunityPresets = this.myCommunityPresets.map((item) =>
            favIds.has(item.id) !== item.favorited
              ? { ...item, favorited: favIds.has(item.id) }
              : item,
          );
          this.communitySession = {
            ...this.communitySession,
            favoritesCount: normalizedFavs.length,
          };
        }
      } else {
        this.myCommunityPresets = [];
        this.hasLoadedMyPresets = false;
        this.favoriteCommunityPresets = [];
        this.hasLoadedFavoritePresets = false;
      }

      if (batchError) {
        this.communityError = batchError;
      } else if (this.errorSeq === startErrorSeq) {
        this.communityError = null;
      }
    } finally {
      this.communityLoading = false;
    }
  }

  async searchCommunityPresets(query?: string): Promise<void> {
    if (query !== undefined) {
      this.communitySearchQuery = query;
    }
    const effectiveQuery = this.communitySearchQuery.trim() || null;
    const effectiveTagId = this.resolveSelectedTagId();
    this.communityLoading = true;
    try {
      const presets = await this.runCommunityQuery((t) =>
        t.listCommunityPresets(
          effectiveTagId
            ? { query: effectiveQuery, tagId: effectiveTagId }
            : (effectiveQuery ?? undefined),
        ),
      );
      if (presets) {
        this.communityPresets = presets;
      }
    } finally {
      this.communityLoading = false;
    }
  }

  private async runCommunityAuthAction<T>(
    action: (transport: StudioTransport) => Promise<T>,
  ): Promise<T | null> {
    if (!this.transport) {
      const err = this.tagCommunityError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      this.communityAuthError = err;
      return null;
    }
    this.communityAuthError = null;
    try {
      return await action(this.transport);
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      this.communityAuthError = normalized;
      this.logs.push('WARN', 'MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  async loginCommunity(req: CommunityLoginRequest): Promise<boolean> {
    const session = await this.runCommunityAuthAction((t) => t.loginCommunity(req));
    if (!session) return false;
    this.communitySession = session;
    this.communityAuthError = null;
    // 严禁在日志中输出明文密码、验证码或 Token。
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Session authenticated (region=${session.region}, authMode=${req.authMode})`,
    );
    this.notify({ kind: 'community_signed_in', region: session.region });
    if (this.communityScope === 'favorites') {
      void this.refreshFavoriteCommunityPresets();
    } else if (this.communityScope === 'mine') {
      void this.loadMyCommunityPresets();
    }
    return true;
  }

  async sendCommunityEmailCode(region: CommunityRegion, email: string): Promise<boolean> {
    const res = await this.runCommunityAuthAction(async (t) => {
      await t.communitySendEmailCode(region, email);
      return true;
    });
    if (!res) return false;
    this.logs.push('INFO', 'MOONDROP_HUB', `Email verification code sent (region=${region})`);
    return true;
  }

  async registerCommunity(
    request: CommunityRegisterRequest,
  ): Promise<CommunityRegisterResultDto | null> {
    const result = await this.runCommunityAuthAction((t) => t.communityRegister(request));
    if (!result) return null;
    this.communityAuthError = null;
    // 严禁在日志中输出明文密码、验证码或完整邮箱。
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Account registered (region=${result.region}, username=${result.username})`,
    );
    this.notify({ kind: 'community_registered', username: result.username });
    return result;
  }

  async openCommunityWeb(region: CommunityRegion): Promise<string | null> {
    const url = await this.runCommunityAuthAction((t) => t.openCommunityWeb(region));
    if (!url) return null;
    this.logs.push('INFO', 'MOONDROP_HUB', `Opened official web portal (${url})`);
    this.notify({ kind: 'community_web_opened' });
    return url;
  }

  async logoutCommunity(): Promise<boolean> {
    const session = await this.runCommunityQuery((t) => t.logoutCommunity());
    if (!session) return false;
    this.communitySession = session;
    this.communityAuthError = null;
    this.myCommunityPresets = [];
    this.hasLoadedMyPresets = false;
    this.favoriteCommunityPresets = [];
    this.hasLoadedFavoritePresets = false;
    this.logs.push('INFO', 'MOONDROP_HUB', 'Signed out of MOONDROP Hub');
    this.notify({ kind: 'community_signed_out' });
    return true;
  }

  async toggleCommunityLike(presetId: string): Promise<boolean> {
    const result = await this.runCommunityQuery((t) => t.toggleCommunityLike(presetId));
    if (!result) return false;
    this.communityPresets = this.communityPresets.map((item) =>
      item.id === presetId ? { ...item, liked: result.liked, likes: result.likes } : item,
    );
    this.myCommunityPresets = this.myCommunityPresets.map((item) =>
      item.id === presetId ? { ...item, liked: result.liked, likes: result.likes } : item,
    );
    this.favoriteCommunityPresets = this.favoriteCommunityPresets.map((item) =>
      item.id === presetId ? { ...item, liked: result.liked, likes: result.likes } : item,
    );
    return true;
  }

  async toggleCommunityFavorite(presetId: string): Promise<boolean> {
    if (this.communitySession.signedIn && this.transport) {
      const result = await this.runCommunityQuery((t) => t.toggleCommunityFavorite(presetId));
      if (!result) return false;
      const prevItem =
        this.favoriteCommunityPresets.find((item) => item.id === presetId) ??
        this.communityPresets.find((item) => item.id === presetId) ??
        this.myCommunityPresets.find((item) => item.id === presetId);
      const prevFavorited = prevItem
        ? prevItem.favorited
        : this.localFavoriteIds.includes(presetId);

      // 仅原地合并 favorited 与 favoritesCount，绝不用部分响应整对象覆盖完整预设。
      this.communityPresets = this.communityPresets.map((item) =>
        item.id === presetId
          ? { ...item, favorited: result.favorited, favoritesCount: result.favoritesCount }
          : item,
      );
      this.myCommunityPresets = this.myCommunityPresets.map((item) =>
        item.id === presetId
          ? { ...item, favorited: result.favorited, favoritesCount: result.favoritesCount }
          : item,
      );
      if (result.favorited) {
        const existsInFavs = this.favoriteCommunityPresets.some((item) => item.id === presetId);
        if (existsInFavs) {
          this.favoriteCommunityPresets = this.favoriteCommunityPresets.map((item) =>
            item.id === presetId
              ? { ...item, favorited: true, favoritesCount: result.favoritesCount }
              : item,
          );
        } else if (prevItem) {
          this.favoriteCommunityPresets = [
            { ...prevItem, favorited: true, favoritesCount: result.favoritesCount },
            ...this.favoriteCommunityPresets,
          ];
        }
      } else {
        this.favoriteCommunityPresets = this.favoriteCommunityPresets.filter(
          (item) => item.id !== presetId,
        );
      }
      const nextLocal = result.favorited
        ? Array.from(new Set([...this.localFavoriteIds, presetId]))
        : this.localFavoriteIds.filter((id) => id !== presetId);
      this.localFavoriteIds = nextLocal;
      this.persistLocalFavorites(nextLocal);

      const knownFavCount = this.hasLoadedFavoritePresets
        ? this.favoriteCommunityPresets.length
        : this.communityPresets.filter((item) => item.favorited).length;
      const currentSessionCount = this.communitySession.favoritesCount;
      let nextSessionFavCount: number;
      if (typeof currentSessionCount === 'number') {
        if (result.favorited && !prevFavorited) {
          nextSessionFavCount = currentSessionCount + 1;
        } else if (!result.favorited && prevFavorited) {
          nextSessionFavCount = Math.max(0, currentSessionCount - 1);
        } else {
          nextSessionFavCount = Math.max(currentSessionCount, knownFavCount);
        }
      } else {
        nextSessionFavCount = knownFavCount;
      }
      this.communitySession = { ...this.communitySession, favoritesCount: nextSessionFavCount };
      return true;
    }

    const exists = this.localFavoriteIds.includes(presetId);
    const nextLocal = exists
      ? this.localFavoriteIds.filter((id) => id !== presetId)
      : [...this.localFavoriteIds, presetId];
    this.localFavoriteIds = nextLocal;
    this.persistLocalFavorites(nextLocal);
    this.communityPresets = this.communityPresets.map((item) =>
      item.id === presetId
        ? {
            ...item,
            favorited: !exists,
            favoritesCount: Math.max(0, item.favoritesCount + (exists ? -1 : 1)),
          }
        : item,
    );
    return true;
  }

  async loadCommunityComments(presetId: string): Promise<CommunityCommentDto[]> {
    if (!this.transport) {
      const err = this.tagCommunityError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      this.communityCommentsError = err;
      throw err;
    }
    this.communityCommentsError = null;
    try {
      return await this.transport.listCommunityComments(presetId);
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      this.communityCommentsError = normalized;
      this.logs.push('WARN', 'MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      throw normalized;
    }
  }

  async postCommunityComment(presetId: string, content: string): Promise<CommunityCommentDto> {
    if (!this.transport) {
      const err = this.tagCommunityError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      this.communityCommentsError = err;
      throw err;
    }
    this.communityCommentsError = null;
    try {
      const created = await this.transport.postCommunityComment(presetId, content);
      const incrementCount = (item: CommunityPresetRemoteDto): CommunityPresetRemoteDto =>
        item.id === presetId ? { ...item, commentsCount: item.commentsCount + 1 } : item;
      this.communityPresets = this.communityPresets.map(incrementCount);
      this.favoriteCommunityPresets = this.favoriteCommunityPresets.map(incrementCount);
      this.myCommunityPresets = this.myCommunityPresets.map(incrementCount);
      this.logs.push('INFO', 'MOONDROP_HUB', `Posted comment on preset "${presetId}"`);
      return created;
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      this.communityCommentsError = normalized;
      this.logs.push('WARN', 'MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      throw normalized;
    }
  }

  async deleteMyCommunityPreset(presetId: string): Promise<boolean> {
    const ok = await this.runCommunityQuery(async (t) => {
      await t.deleteCommunityPreset(presetId);
      return true;
    });
    if (!ok) return false;
    this.communityPresets = this.communityPresets.filter((item) => item.id !== presetId);
    this.myCommunityPresets = this.myCommunityPresets.filter((item) => item.id !== presetId);
    this.favoriteCommunityPresets = this.favoriteCommunityPresets.filter(
      (item) => item.id !== presetId,
    );
    if (this.localFavoriteIds.includes(presetId)) {
      this.localFavoriteIds = this.localFavoriteIds.filter((id) => id !== presetId);
      this.persistLocalFavorites(this.localFavoriteIds);
    }
    if (this.communitySession.signedIn) {
      const currentCount = this.communitySession.publishedCount ?? this.myCommunityPresets.length;
      this.communitySession = {
        ...this.communitySession,
        publishedCount: Math.max(0, currentCount - 1),
      };
    }
    this.logs.push('INFO', 'MOONDROP_HUB', `Deleted community preset "${presetId}"`);
    return true;
  }

  async publishCurrentPeqToCommunity(
    req: Omit<PublishPresetRequest, 'bands' | 'preGainDb'>,
    overridePayload?: { bands: PeqBand[]; preGainDb: number },
  ): Promise<CommunityPresetRemoteDto | null> {
    const sourceBands = overridePayload?.bands ?? this.snapshot.peqBands;
    const sourcePreGainDb = overridePayload?.preGainDb ?? this.snapshot.preGainDb;
    const payload: PublishPresetRequest = {
      ...req,
      bands: sourceBands.map((b) => ({ ...b })),
      preGainDb: clampPreGainDb(sourcePreGainDb),
    };
    const published = await this.runCommunityQuery((t) => t.publishCommunityPreset(payload));
    if (!published) return null;
    this.communityPresets = [published, ...this.communityPresets];
    this.myCommunityPresets = [published, ...this.myCommunityPresets];
    if (this.communitySession.signedIn) {
      const currentCount = this.communitySession.publishedCount ?? 0;
      this.communitySession = {
        ...this.communitySession,
        publishedCount: currentCount + 1,
      };
    }
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Published 8-band PEQ preset "${published.title}" (region=${published.region})`,
    );
    this.notify({ kind: 'community_preset_published', title: published.title });
    return published;
  }

  async applyRemoteCommunityPreset(preset: CommunityPresetRemoteDto): Promise<boolean> {
    const safePreGain = clampPreGainDb(
      Math.min(
        preset.preGainDb,
        recommendedPreGainDb(preset.bands, this.snapshot.stream.sampleRateHz),
      ),
    );
    const persist = this.getSwitchPersistenceMode('peq_profile') === 'persistent';
    // 失败时由 runCommand -> recordError 统一推送单条错误 Toast，绝不追加第二条 community_preset_failed。
    return this.runCommand(
      'MOONDROP_HUB',
      (t) => t.applyPeqBands(preset.bands, safePreGain, persist),
      () => {
        this.logs.push(
          'INFO',
          'MOONDROP_HUB',
          `Applied remote preset "${preset.id}" (preGain=${safePreGain.toFixed(1)} dB, persist=${persist})`,
        );
        this.notify({ kind: 'community_remote_preset_applied', title: preset.title });
      },
    );
  }

  async btEnterPairing(): Promise<boolean> {
    return this.runCommand(
      'BT_CTRL',
      (t) => t.btEnterPairing(),
      () => {
        this.logs.push('USB', 'BT_CTRL', 'Bluetooth pairing mode triggered');
        this.notify({ kind: 'bt_pairing_entered' });
      },
    );
  }

  async btClearPdl(): Promise<boolean> {
    return this.runCommand(
      'BT_CTRL',
      (t) => t.btClearPdl(),
      () => {
        this.logs.push('USB', 'BT_CTRL', 'Bluetooth PDL cleared');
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
          'USB',
          'BT_MULTIPOINT',
          `BT_MULTIPOINT_LABS=${snap.multipointEnabled ? 'ON' : 'OFF'} (LDAC=${snap.ldacEnabled ? 'ON' : 'OFF'}, ${mode})`,
        );
        this.notify({ kind: 'multipoint_labs_changed', enabled: snap.multipointEnabled });
      },
    );
  }

  async readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot | null> {
    const result = await this.runTransportQuery('ACM_I2C', (t) =>
      t.readAcmI2cRegister(busAddress, page, reg),
    );
    if (result) {
      this.upsertDebugRegister(result);
      this.logs.push(
        'I2C',
        `ACM8625S@${busAddress}`,
        `READ page=0x${page.toString(16).toUpperCase().padStart(2, '0')} ${result.regHex} -> ${result.valueHex}`,
      );
      this.notify({ kind: 'i2c_register_read', busAddress, regHex: result.regHex });
    }
    return result;
  }

  async writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot | null> {
    const result = await this.runTransportQuery('ACM_I2C', (t) =>
      t.writeAcmI2cRegister(busAddress, page, reg, value),
    );
    if (result) {
      this.upsertDebugRegister(result);
      this.logs.push(
        'I2C',
        `ACM8625S@${busAddress}`,
        `WRITE page=0x${page.toString(16).toUpperCase().padStart(2, '0')} ${result.regHex}=${result.valueHex}`,
      );
      this.notify({ kind: 'i2c_register_written', busAddress, regHex: result.regHex });
    }
    return result;
  }

  async readDebugRamSnapshot(): Promise<DebugRamSnapshotDto | null> {
    const snapshot = await this.runTransportQuery('DEBUG_RAM', (t) => t.readDebugRamSnapshot());
    if (snapshot) {
      this.debugRamSnapshot = snapshot;
      this.debugRegisters = snapshot.registers.map((item) => ({ ...item }));
      this.logs.push(
        'INFO',
        'DEBUG_RAM',
        `Captured RAM snapshot flags=${snapshot.v2FlagsHex} crc8=${snapshot.v2CfgCrc8Hex}`,
      );
      this.notify({ kind: 'debug_ram_snapshot_captured' });
    }
    return snapshot;
  }

  private upsertDebugRegister(entry: I2cRegisterSnapshot): void {
    const idx = this.debugRegisters.findIndex(
      (item) => item.busAddress === entry.busAddress && item.regHex === entry.regHex,
    );
    if (idx >= 0) {
      this.debugRegisters = this.debugRegisters.map((item, i) => (i === idx ? entry : item));
    } else {
      this.debugRegisters = [entry, ...this.debugRegisters];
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

import {
  AUDIO_DEFAULTS,
  AUTOEQ_LIMITS,
  BT_CODEC_CODES,
  COMMUNITY_REGISTER_LIMITS,
  COMMUNITY_WEB_URLS,
  capabilitiesForTrack,
  clampPreGainDb,
  computeSteppedVolume,
  createDefaultNotificationPreferences,
  createFlatPeqBands,
  DEFAULT_PEQ_FREQS_HZ,
  EQ_PRESETS,
  FOT_CONSTANTS,
  I2C_LIMITS,
  LED_DEFAULTS,
  LR_BALANCE_LIMITS,
  PEQ_LIMITS,
  SLEEP_UI_LIMITS,
  volumeStepToDb,
} from './constants';
import {
  createMockCommunityPresets,
  createMockSnapshot,
  DEV_MOCK_AVATAR_PATH_MAP,
  DEV_MOCK_COMMUNITY_TAGS,
  DEV_MOCK_I2C_REGISTERS,
  DEV_MOCK_OFFICIAL_FR_CATALOG,
  DEV_MOCK_REFERENCE_CURVE_POINTS,
  DEV_MOCK_USER_AVATAR_DATA_URL,
} from './defaults';
import {
  COMMUNITY_SCENARIO_ERROR,
  type DevScenarioId,
  HID_COLLISION_SCENARIO_ERROR,
  isDevScenarioId,
  type MockOtaPhase,
} from './dev/scenarios';
import { cascadeMagnitudeDb, interpolateFrCurveDb, recommendedPreGainDb } from './peq-math';
import {
  canUsePersistenceMode,
  policyEntryForTrack,
  type SwitchPolicyEntry,
  switchPolicyTableForTrack,
} from './switch-policy';
import type { StudioTransport } from './transport';
import type {
  AiConnectionTestResultDto,
  AiDiagnosticAdviceDto,
  AiDiagnosticRequestDto,
  AiMascotReplyDto,
  AiMascotRequestDto,
  AiPeqBandProposalDto,
  AiPeqRequestDto,
  AiPeqSuggestionDto,
  AiProviderPresetDto,
  AiStatusDto,
  ApoImportResult,
  AppSceneRule,
  AutoEqSolveRequest,
  AutoEqSolveResult,
  AutoEqTargetCurve,
  AutomationStateDto,
  BuildPatchFotRequest,
  CommandError,
  CommunityFavoriteResultDto,
  CommunityListParams,
  CommunityLoginRequest,
  CommunityPresetRemoteDto,
  CommunityRegion,
  CommunityRegisterRequest,
  CommunityRegisterResultDto,
  CommunitySessionDto,
  CommunityTagDto,
  DebugRamSnapshotDto,
  EqPreset,
  FilterType,
  FirmwareTrack,
  FrPointDto,
  HotkeyActionKey,
  HotkeyBinding,
  HotkeyCliMappingDto,
  I2cRegisterSnapshot,
  InputSource,
  LedConfig,
  LinuxUsbAuthResultDto,
  LinuxUsbPermissionStatusDto,
  LiquidGlassApplyRequest,
  LiquidGlassCapabilitiesDto,
  MascotAnchorEventDto,
  MascotCommandEventDto,
  MascotDesktopStateDto,
  MascotHitRectDto,
  MascotSpawnAnchorDto,
  NavSection,
  NotificationDispatchResultDto,
  NotificationPermission,
  OfficialFrCatalogDto,
  OtaExitBlockedEventDto,
  OtaPreflightDto,
  OtaStatusDto,
  PatchFotInspectDto,
  PeqBand,
  PowerLifecycleStatusDto,
  PublishPresetRequest,
  SaveAiConfigRequest,
  SendSystemNotificationRequest,
  SleepConfig,
  StartBleOtaRequest,
  StudioSnapshotDto,
  SwitchPersistenceRequest,
  VisualPreferencesDto,
} from './types';
import { isMainlandCnPhone, isValidCommunityEmail } from './validation';

function cloneSnapshot(snap: StudioSnapshotDto): StudioSnapshotDto {
  return structuredClone(snap);
}

function makeError(
  code: CommandError['code'],
  message: string,
  details?: Record<string, unknown>,
): CommandError {
  return { code, message, recoverable: true, details };
}

function validatePeqBand(band: PeqBand): void {
  if (band.index < 0 || band.index >= PEQ_LIMITS.BAND_COUNT) {
    throw makeError('INVALID_ARGS', `PEQ band index out of range: ${band.index}`, {
      reason: 'peq_band_index_out_of_range',
      index: band.index,
      bandCount: PEQ_LIMITS.BAND_COUNT,
    });
  }
  if (band.freq_hz < PEQ_LIMITS.FREQ_MIN || band.freq_hz > PEQ_LIMITS.FREQ_MAX) {
    throw makeError('INVALID_ARGS', `PEQ frequency out of range: ${band.freq_hz} Hz`, {
      reason: 'peq_freq_out_of_range',
      freqHz: band.freq_hz,
      minHz: PEQ_LIMITS.FREQ_MIN,
      maxHz: PEQ_LIMITS.FREQ_MAX,
    });
  }
  if (!Number.isFinite(band.q) || band.q < PEQ_LIMITS.Q_MIN || band.q > PEQ_LIMITS.Q_MAX) {
    throw makeError('INVALID_ARGS', `PEQ Q out of range: ${band.q}`, {
      reason: 'peq_q_out_of_range',
      q: band.q,
      minQ: PEQ_LIMITS.Q_MIN,
      maxQ: PEQ_LIMITS.Q_MAX,
    });
  }
  if (
    !Number.isFinite(band.gain_db) ||
    band.gain_db < PEQ_LIMITS.GAIN_MIN ||
    band.gain_db > PEQ_LIMITS.GAIN_MAX
  ) {
    throw makeError('INVALID_ARGS', `PEQ gain out of range: ${band.gain_db} dB`, {
      reason: 'peq_gain_out_of_range',
      gainDb: band.gain_db,
      minDb: PEQ_LIMITS.GAIN_MIN,
      maxDb: PEQ_LIMITS.GAIN_MAX,
    });
  }
}

function validatePreGain(preGainDb: number): number {
  if (
    !Number.isFinite(preGainDb) ||
    preGainDb < PEQ_LIMITS.PRE_GAIN_MIN ||
    preGainDb > PEQ_LIMITS.PRE_GAIN_MAX
  ) {
    throw makeError(
      'INVALID_ARGS',
      `PRE_GAIN out of range [${PEQ_LIMITS.PRE_GAIN_MIN}, ${PEQ_LIMITS.PRE_GAIN_MAX}] dB (E-07)`,
      {
        reason: 'pre_gain_out_of_range',
        preGainDb,
        minDb: PEQ_LIMITS.PRE_GAIN_MIN,
        maxDb: PEQ_LIMITS.PRE_GAIN_MAX,
      },
    );
  }
  return Math.round(preGainDb * 100) / 100;
}

function maskAccountHint(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed.length <= 3) return '***';
  const atIndex = trimmed.indexOf('@');
  if (atIndex > 1) {
    return `${trimmed.slice(0, 2)}***${trimmed.slice(atIndex)}`;
  }
  return `${trimmed.slice(0, 2)}***${trimmed.slice(-2)}`;
}

function parseMeasurementText(text: string): Array<{ freqHz: number; splDb: number }> {
  const points: Array<{ freqHz: number; splDb: number }> = [];
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#') || line.startsWith('*') || line.startsWith('//')) {
      continue;
    }
    const tokens = line.split(/[,\t;\s]+/).filter(Boolean);
    if (tokens.length < 2) continue;
    const freqHz = Number(tokens[0]);
    const splDb = Number(tokens[1]);
    if (
      Number.isFinite(freqHz) &&
      Number.isFinite(splDb) &&
      freqHz >= PEQ_LIMITS.FREQ_MIN &&
      freqHz <= PEQ_LIMITS.FREQ_MAX
    ) {
      points.push({ freqHz, splDb });
    }
  }
  return points.sort((a, b) => a.freqHz - b.freqHz);
}

function targetCurveOffsetDb(target: AutoEqTargetCurve, freqHz: number): number {
  switch (target) {
    case 'monitor':
      return 0;
    case 'hifi':
      if (freqHz < 120) return 1.8;
      if (freqHz > 6_000) return -0.8;
      return 0;
    case 'movie':
      if (freqHz < 100) return 3.2;
      if (freqHz >= 1_000 && freqHz <= 4_000) return 1.2;
      return 0;
    case 'vocal':
      if (freqHz < 120) return -1.5;
      if (freqHz >= 1_500 && freqHz <= 4_000) return 1.8;
      return 0;
  }
}

function interpolateSpl(
  points: ReadonlyArray<{ freqHz: number; splDb: number }>,
  freqHz: number,
): number {
  if (freqHz <= points[0].freqHz) return points[0].splDb;
  const last = points[points.length - 1];
  if (freqHz >= last.freqHz) return last.splDb;
  for (let i = 0; i < points.length - 1; i++) {
    const a = points[i];
    const b = points[i + 1];
    if (freqHz >= a.freqHz && freqHz <= b.freqHz) {
      const span = Math.log(b.freqHz) - Math.log(a.freqHz);
      const t = span > 0 ? (Math.log(freqHz) - Math.log(a.freqHz)) / span : 0;
      return a.splDb + (b.splDb - a.splDb) * t;
    }
  }
  return last.splDb;
}

const APO_TYPE_MAP: Record<string, FilterType> = {
  PK: 'Peaking',
  PEQ: 'Peaking',
  LS: 'LowShelf',
  LSC: 'LowShelf',
  HS: 'HighShelf',
  HSC: 'HighShelf',
  LP: 'LowPass',
  LPQ: 'LowPass',
  HP: 'HighPass',
  HPQ: 'HighPass',
};

const APO_TYPE_REVERSE: Record<FilterType, string> = {
  Peaking: 'PK',
  LowShelf: 'LS',
  HighShelf: 'HS',
  LowPass: 'LP',
  HighPass: 'HP',
  Off: 'PK',
};

function validateByteParam(field: string, value: number): number {
  if (!Number.isInteger(value) || value < I2C_LIMITS.BYTE_MIN || value > I2C_LIMITS.BYTE_MAX) {
    throw makeError('INVALID_ARGS', `${field} must be an integer in 0..=255, got ${value}`, {
      reason: 'invalid_i2c_byte',
      field,
      value,
    });
  }
  return value;
}

const DEV_BUS_CHANNEL_NAME = 'mm3a-studio-dev-bus';

type DevBusMessage =
  | { senderId: string; kind: 'snapshot-updated'; payload: StudioSnapshotDto }
  | { senderId: string; kind: 'preferences-updated'; payload: VisualPreferencesDto }
  | { senderId: string; kind: 'navigate'; payload: NavSection };

export interface MockStudioTransportOptions {
  enableBroadcastChannel?: boolean;
  initialLatencyMs?: number;
  channelName?: string;
}

const COMMUNITY_ERROR_METHODS = new Set<string>([
  'listCommunityPresets',
  'toggleCommunityLike',
  'toggleCommunityFavorite',
  'listCommunityFavorites',
  'listMyCommunityPresets',
  'deleteCommunityPreset',
  'listCommunityTags',
  'fetchCommunityAvatar',
  'fetchOfficialFrCatalog',
  'fetchReferenceCurvePoints',
  'publishCommunityPreset',
  'loginCommunity',
  'communitySendEmailCode',
  'communityRegister',
]);

const HID_COLLISION_METHODS = new Set<string>([
  'setInputSource',
  'setMasterVolume',
  'setMute',
  'setLrReverse',
  'setAutoSleep',
  'setEqPreset',
  'setPeqBand',
  'applyPeqBands',
  'setPreGainDb',
  'setLedState',
  'setLrBalance',
  'setMonoDownmix',
  'setBtGameMode',
  'setPromptToneMuted',
  'setBootDefaultInput',
  'setLdacEnabled',
  'setMultipointEnabled',
  'btEnterPairing',
  'btClearPdl',
  'clearBtPairAndPowerOff',
  'setMultipointLabs',
  'readAcmI2cRegister',
  'writeAcmI2cRegister',
  'readDebugRamSnapshot',
]);

const VERSION_BY_TRACK: Record<FirmwareTrack, string> = {
  Stock125: '1.2.5',
  V2Lite: '1.2.5-v2-lite',
  V2Full: '1.2.5-v2-full',
  V2Debug: '1.2.5-v2-debug',
};

const DEFAULT_LINUX_MANUAL_COMMAND =
  'sudo install -Dm644 packaging/linux/70-mm3a-studio.rules /etc/udev/rules.d/70-mm3a-studio.rules && sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw --subsystem-match=usb --action=change';

function isDevBusMessage(value: unknown): value is DevBusMessage {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return false;
  }
  const obj = value as Record<string, unknown>;
  return (
    typeof obj.senderId === 'string' &&
    (obj.kind === 'snapshot-updated' ||
      obj.kind === 'preferences-updated' ||
      obj.kind === 'navigate')
  );
}

/**
 * 面向浏览器开发预览与 Vitest 单元测试的内存传输实现，
 * 镜像 Rust `StudioState` 的能力门控、ADR-002 Flash 磨损防护、结构化错误 `details.reason` 与单调递增 `revision`。
 */
export class MockStudioTransport implements StudioTransport {
  readonly isPreview = true;
  private readonly instanceId = `mock-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
  private state: StudioSnapshotDto;
  private snapshotListeners = new Set<(snapshot: StudioSnapshotDto) => void>();
  private prefListeners = new Set<(prefs: VisualPreferencesDto) => void>();
  private navigateListeners = new Set<(tab: NavSection) => void>();
  private automationListeners = new Set<(state: AutomationStateDto) => void>();
  private powerListeners = new Set<(status: PowerLifecycleStatusDto) => void>();
  private otaExitBlockedListeners = new Set<(event: OtaExitBlockedEventDto) => void>();
  private notificationPermission: NotificationPermission = 'granted';
  private notificationErrorOverride: string | null = null;
  private sentNotifications: Array<SendSystemNotificationRequest & { timestamp: number }> = [];
  private notificationCooldowns = new Map<string, number>();
  private mascotStateListeners = new Set<(state: MascotDesktopStateDto) => void>();
  private mascotAnchorListeners = new Set<(event: MascotAnchorEventDto) => void>();
  private mascotCommandListeners = new Set<(event: MascotCommandEventDto) => void>();
  private mascotState: MascotDesktopStateDto = {
    supported: true,
    active: false,
    ready: true,
    dockedToPopover: false,
    dockEdge: null,
    dockPopoverEnabled: true,
    isWayland: false,
    logicalX: 920,
    logicalY: 460,
  };
  private mockPopoverVisible = false;
  private broadcastChannel: BroadcastChannel | null = null;
  private simulatedLatencyMs = 0;
  private injectedErrors: Array<{ method: string; error: CommandError }> = [];
  private communityErrorMode = false;
  private hidCollisionArmed = false;
  private currentScenario: DevScenarioId | null = null;
  private linuxUsbPermission: LinuxUsbPermissionStatusDto = {
    supported: true,
    state: 'authorized',
    ruleInstalled: true,
    rulePath: '/etc/udev/rules.d/70-mm3a-studio.rules',
    deviceDetected: true,
    hidrawNodes: ['/dev/hidraw3'],
    pkexecAvailable: true,
    manualCommand: DEFAULT_LINUX_MANUAL_COMMAND,
  };
  private linuxUsbAuthMode: 'authorize' | 'cancel' | 'pkexec_unavailable' = 'authorize';
  private aiApiKeyRaw: string | null = null;
  private aiStatus: AiStatusDto = {
    enabled: false,
    providerKind: 'offline_rule',
    baseUrl: '',
    model: 'mm3a-rule-v1',
    timeoutMs: 15_000,
    enableMascotChat: true,
    enablePeqAssistant: true,
    enableDiagnostics: true,
    hasApiKey: false,
    apiKeyMask: null,
    providerPresets: [
      {
        id: 'offline_rule',
        label: 'Offline Rule Engine',
        providerKind: 'offline_rule',
        defaultBaseUrl: '',
        defaultModel: 'mm3a-rule-v1',
        requiresApiKey: false,
        isLocal: true,
      },
      {
        id: 'ollama',
        label: 'Ollama (Local)',
        providerKind: 'openai_compatible',
        defaultBaseUrl: 'http://127.0.0.1:11434/v1',
        defaultModel: 'qwen2.5:7b',
        requiresApiKey: false,
        isLocal: true,
      },
      {
        id: 'lm_studio',
        label: 'LM Studio (Local)',
        providerKind: 'openai_compatible',
        defaultBaseUrl: 'http://127.0.0.1:1234/v1',
        defaultModel: 'local-model',
        requiresApiKey: false,
        isLocal: true,
      },
      {
        id: 'openai',
        label: 'OpenAI',
        providerKind: 'openai_compatible',
        defaultBaseUrl: 'https://api.openai.com/v1',
        defaultModel: 'gpt-4o-mini',
        requiresApiKey: true,
        isLocal: false,
      },
      {
        id: 'deepseek',
        label: 'DeepSeek',
        providerKind: 'openai_compatible',
        defaultBaseUrl: 'https://api.deepseek.com/v1',
        defaultModel: 'deepseek-chat',
        requiresApiKey: true,
        isLocal: false,
      },
      {
        id: 'anthropic',
        label: 'Anthropic Claude',
        providerKind: 'anthropic',
        defaultBaseUrl: 'https://api.anthropic.com',
        defaultModel: 'claude-3-5-haiku-latest',
        requiresApiKey: true,
        isLocal: false,
      },
      {
        id: 'custom_openai',
        label: 'Custom OpenAI-Compatible',
        providerKind: 'openai_compatible',
        defaultBaseUrl: '',
        defaultModel: '',
        requiresApiKey: false,
        isLocal: false,
      },
    ] satisfies AiProviderPresetDto[],
  };
  private lastFocusedTab: NavSection | null = null;
  private powerStatus: PowerLifecycleStatusDto = {
    backend: 'preview_mock_power',
    monitoringActive: true,
    isSuspended: false,
    currentGeneration: 1,
    wakeSettleMs: 1_000,
    sleepCount: 0,
    wakeCount: 0,
    lastEvent: null,
    lastEventSource: null,
    lastEventAt: null,
  };
  private automationState: AutomationStateDto = {
    hotkeys: [
      {
        id: 'hk-vol-down-2',
        actionKey: 'volumeStepDown2',
        shortcut: 'Ctrl + Alt + Shift + Down',
        enabled: true,
      },
      {
        id: 'hk-vol-down-1',
        actionKey: 'volumeStepDown1',
        shortcut: 'Ctrl + Alt + Down',
        enabled: true,
      },
      {
        id: 'hk-vol-up-1',
        actionKey: 'volumeStepUp1',
        shortcut: 'Ctrl + Alt + Up',
        enabled: true,
      },
      {
        id: 'hk-vol-up-2',
        actionKey: 'volumeStepUp2',
        shortcut: 'Ctrl + Alt + Shift + Up',
        enabled: true,
      },
      { id: 'hk-mute', actionKey: 'toggleMute', shortcut: 'Ctrl + Alt + M', enabled: true },
      { id: 'hk-usb', actionKey: 'switchUsb', shortcut: 'Ctrl + Alt + 1', enabled: true },
      {
        id: 'hk-bt',
        actionKey: 'switchBluetooth',
        shortcut: 'Ctrl + Alt + 2',
        enabled: true,
      },
      {
        id: 'hk-led',
        actionKey: 'toggleLedBlackout',
        shortcut: 'Ctrl + Alt + L',
        enabled: true,
      },
      {
        id: 'hk-tray',
        actionKey: 'openTray',
        shortcut: 'Ctrl + Alt + Space',
        enabled: false,
      },
    ],
    sceneRules: [
      {
        id: 'rule-daw',
        appName: 'Ableton Live / REAPER',
        processHint: 'reaper',
        inputSource: 'Usb',
        eqPreset: 'Monitor',
        btGameMode: false,
        priority: 20,
        cooldownMs: 1_500,
        enabled: true,
      },
      {
        id: 'rule-fps',
        appName: 'CS2 / Valorant',
        processHint: 'cs2',
        inputSource: 'Usb',
        eqPreset: 'Game',
        btGameMode: true,
        priority: 15,
        cooldownMs: 1_500,
        enabled: true,
      },
      {
        id: 'rule-media',
        appName: 'mpv / PotPlayer',
        processHint: 'mpv',
        inputSource: 'Optical',
        eqPreset: 'Cinema',
        btGameMode: false,
        priority: 10,
        cooldownMs: 1_500,
        enabled: false,
      },
    ],
    status: {
      shortcutBackend: 'native_active',
      foregroundMonitorMode: 'active_polling',
      isWayland: false,
      waylandCompositor: null,
      schedulerRunning: true,
      registeredHotkeyCount: 8,
      activeSceneRuleId: null,
      lastForegroundProcess: null,
      lastTriggeredRuleId: null,
      lastTriggeredAppName: null,
      lastTriggeredAt: null,
      lastHotkeyAction: null,
      degradationReason: null,
      recommendedCliCommands: [],
    },
  };
  private communitySession: CommunitySessionDto = {
    signedIn: false,
    region: 'cn',
    accountHint: null,
    nickname: null,
    expiresAtEpochSec: null,
    username: null,
    userUuid: null,
    email: null,
    bio: null,
    avatarUrl: null,
    avatarDataUrl: null,
    publishedCount: null,
    favoritesCount: null,
  };
  private communityPresets: CommunityPresetRemoteDto[] = createMockCommunityPresets();
  private myPresetIds = new Set<string>();
  private registers: Map<string, I2cRegisterSnapshot> = new Map(
    DEV_MOCK_I2C_REGISTERS.map((entry) => [`${entry.busAddress}:${entry.regHex}`, { ...entry }]),
  );

  constructor(initialTrack: FirmwareTrack = 'V2Full', options?: MockStudioTransportOptions) {
    this.state = createMockSnapshot(initialTrack);
    if (options?.initialLatencyMs !== undefined) {
      this.setSimulatedLatencyMs(options.initialLatencyMs);
    }

    const isTestEnv = import.meta.env.MODE === 'test' || Boolean(import.meta.env.VITEST);
    const shouldEnableBus = options?.enableBroadcastChannel ?? !isTestEnv;
    if (shouldEnableBus && typeof BroadcastChannel !== 'undefined') {
      const channelName = options?.channelName ?? DEV_BUS_CHANNEL_NAME;
      const channel = new BroadcastChannel(channelName);
      channel.onmessage = (event: MessageEvent<unknown>) => {
        this.handleDevBusMessage(event.data);
      };
      this.broadcastChannel = channel;
    }
  }

  private handleDevBusMessage(raw: unknown): void {
    if (!isDevBusMessage(raw) || raw.senderId === this.instanceId) {
      return;
    }
    if (raw.kind === 'snapshot-updated') {
      if (raw.payload.revision < this.state.revision) {
        return;
      }
      this.state = cloneSnapshot(raw.payload);
      for (const listener of this.snapshotListeners) {
        listener(cloneSnapshot(this.state));
      }
      return;
    }
    if (raw.kind === 'preferences-updated') {
      this.state = {
        ...this.state,
        preferences: structuredClone(raw.payload),
      };
      for (const listener of this.prefListeners) {
        listener(structuredClone(raw.payload));
      }
      return;
    }
    if (raw.kind === 'navigate') {
      for (const listener of this.navigateListeners) {
        listener(raw.payload);
      }
    }
  }

  private postBusMessage(message: DevBusMessage): void {
    if (!this.broadcastChannel) return;
    try {
      this.broadcastChannel.postMessage(message);
    } catch {
      // BroadcastChannel 已关闭或不可序列化时静默忽略。
    }
  }

  dispose(): void {
    if (this.broadcastChannel) {
      this.broadcastChannel.onmessage = null;
      this.broadcastChannel.close();
      this.broadcastChannel = null;
    }
  }

  private async beforeRpcCall(method: string): Promise<void> {
    if (this.simulatedLatencyMs > 0) {
      await new Promise<void>((resolve) => {
        setTimeout(resolve, this.simulatedLatencyMs);
      });
    }

    const exactIdx = this.injectedErrors.findIndex((item) => item.method === method);
    const matchIdx =
      exactIdx >= 0 ? exactIdx : this.injectedErrors.findIndex((item) => item.method === '*');
    if (matchIdx >= 0) {
      const [matched] = this.injectedErrors.splice(matchIdx, 1);
      throw structuredClone(matched.error);
    }

    if (this.communityErrorMode && COMMUNITY_ERROR_METHODS.has(method)) {
      throw structuredClone(COMMUNITY_SCENARIO_ERROR);
    }

    if (this.hidCollisionArmed && HID_COLLISION_METHODS.has(method)) {
      this.hidCollisionArmed = false;
      throw structuredClone(HID_COLLISION_SCENARIO_ERROR);
    }
  }

  setDisconnected(disconnected: boolean): StudioSnapshotDto {
    return this.commit((snap) => {
      snap.connected = !disconnected;
      if (disconnected) {
        snap.transportMode = 'disconnected';
        snap.stream = {
          transport: 'OFFLINE',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: '',
          linkLabel: '35D8:012E',
        };
        snap.vu = null;
      } else {
        snap.transportMode = 'preview';
        snap.stream = {
          transport: 'USB',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'UAC 1.0 PCM',
          linkLabel: '35D8:012E',
        };
        snap.vu = {
          left_peak: 13_800,
          right_peak: 13_200,
          average_peak: 13_500,
          sample_rate_hz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          clipping: false,
          bt_state: 0x02,
          bt_codec: snap.ldacEnabled ? BT_CODEC_CODES.LDAC : BT_CODEC_CODES.AAC,
          bt_latency_ms: snap.btGameMode ? 60 : 180,
          bt_game_mode: snap.btGameMode,
          bt_link_count: snap.multipointEnabled ? 2 : 1,
        };
      }
    });
  }

  setSimulatedLatencyMs(ms: number): void {
    this.simulatedLatencyMs = Number.isFinite(ms) ? Math.max(0, Math.floor(ms)) : 0;
  }

  injectNextError(method: string, error: CommandError): void {
    this.injectedErrors.push({ method, error: structuredClone(error) });
  }

  clearInjectedErrors(): void {
    this.injectedErrors = [];
    this.communityErrorMode = false;
    this.hidCollisionArmed = false;
  }

  emitStaleSnapshot(): StudioSnapshotDto {
    const stale = cloneSnapshot(this.state);
    stale.revision = Math.max(0, this.state.revision - 1);
    for (const listener of this.snapshotListeners) {
      listener(cloneSnapshot(stale));
    }
    return stale;
  }

  setMockOtaPhase(phase: MockOtaPhase): StudioSnapshotDto {
    const otaByPhase: Record<MockOtaPhase, OtaStatusDto> = {
      idle: {
        phase: 'idle',
        blocksSent: 0,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      },
      preflight: {
        phase: 'preflight',
        blocksSent: 0,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      },
      streaming: {
        phase: 'streaming',
        blocksSent: Math.floor(FOT_CONSTANTS.BLOCKS / 2),
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      },
      post_commit_hold: {
        phase: 'post_commit_hold',
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        lastError: null,
      },
      completed: {
        phase: 'completed',
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      },
      failed: {
        phase: 'failed',
        blocksSent: 412,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: 'BLE FF15 OTA block 412 rejected (status=0x02, reason=ota_block_nack)',
      },
    };
    return this.commit((snap) => {
      snap.ota = { ...otaByPhase[phase] };
    });
  }

  getCurrentScenario(): DevScenarioId | null {
    return this.currentScenario;
  }

  applyDevScenario(scenarioId: string): StudioSnapshotDto {
    if (!isDevScenarioId(scenarioId)) {
      throw makeError('INVALID_ARGS', `Unknown dev scenario: ${scenarioId}`, {
        reason: 'unknown_dev_scenario',
        scenarioId,
      });
    }

    this.clearInjectedErrors();
    this.currentScenario = scenarioId;
    const savedPrefs = structuredClone(this.state.preferences);
    const nextRevision = this.state.revision + 1;

    this.linuxUsbPermission = {
      supported: true,
      state: 'authorized',
      ruleInstalled: true,
      rulePath: '/etc/udev/rules.d/70-mm3a-studio.rules',
      deviceDetected: true,
      hidrawNodes: ['/dev/hidraw3'],
      pkexecAvailable: true,
      manualCommand: DEFAULT_LINUX_MANUAL_COMMAND,
    };

    const setTrackBase = (track: FirmwareTrack): StudioSnapshotDto => {
      const base = createMockSnapshot(track);
      base.preferences = savedPrefs;
      base.revision = nextRevision;
      return base;
    };

    let next: StudioSnapshotDto;
    switch (scenarioId) {
      case 'v2-full':
        next = setTrackBase('V2Full');
        break;
      case 'stock-125':
        next = setTrackBase('Stock125');
        break;
      case 'v2-lite':
        next = setTrackBase('V2Lite');
        break;
      case 'v2-debug':
        next = setTrackBase('V2Debug');
        break;
      case 'offline':
        next = setTrackBase('Stock125');
        next.connected = false;
        next.transportMode = 'disconnected';
        next.canControlOffTimer = false;
        next.firmwareVersion = '';
        next.stream = {
          transport: 'OFFLINE',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: '',
          linkLabel: '35D8:012E',
        };
        next.vu = null;
        break;
      case 'linux-udev-denied':
        next = setTrackBase('Stock125');
        next.connected = false;
        next.transportMode = 'disconnected';
        next.canControlOffTimer = false;
        next.firmwareVersion = '';
        next.platform = { ...next.platform, os: 'linux' };
        next.stream = {
          transport: 'OFFLINE',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: '',
          linkLabel: '35D8:012E',
        };
        next.vu = null;
        this.linuxUsbPermission = {
          supported: true,
          state: 'permission_denied',
          ruleInstalled: false,
          rulePath: null,
          deviceDetected: true,
          hidrawNodes: ['/dev/hidraw3'],
          pkexecAvailable: true,
          manualCommand: DEFAULT_LINUX_MANUAL_COMMAND,
        };
        break;
      case 'community-error':
        next = setTrackBase('V2Full');
        this.communityErrorMode = true;
        break;
      case 'ota-streaming':
        next = setTrackBase('V2Full');
        next.transportMode = 'ble_gaia';
        next.canControlOffTimer = false;
        next.inputSource = 'Bluetooth';
        next.stream = {
          transport: 'BT',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'Sony LDAC 990 kbps',
          linkLabel: 'BLE GATT',
        };
        next.ota = {
          phase: 'streaming',
          blocksSent: Math.floor(FOT_CONSTANTS.BLOCKS / 2),
          totalBlocks: FOT_CONSTANTS.BLOCKS,
          minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
          holdRemainingMs: 0,
          lastError: null,
        };
        break;
      case 'ota-post-commit-hold':
        next = setTrackBase('V2Full');
        next.transportMode = 'ble_gaia';
        next.canControlOffTimer = false;
        next.inputSource = 'Bluetooth';
        next.stream = {
          transport: 'BT',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'Sony LDAC 990 kbps',
          linkLabel: 'BLE GATT',
        };
        next.ota = {
          phase: 'post_commit_hold',
          blocksSent: FOT_CONSTANTS.BLOCKS,
          totalBlocks: FOT_CONSTANTS.BLOCKS,
          minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
          holdRemainingMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
          lastError: null,
        };
        break;
      case 'ota-failed':
        next = setTrackBase('V2Full');
        next.transportMode = 'ble_gaia';
        next.canControlOffTimer = false;
        next.inputSource = 'Bluetooth';
        next.stream = {
          transport: 'BT',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'Sony LDAC 990 kbps',
          linkLabel: 'BLE GATT',
        };
        next.ota = {
          phase: 'failed',
          blocksSent: 412,
          totalBlocks: FOT_CONSTANTS.BLOCKS,
          minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
          holdRemainingMs: 0,
          lastError: 'BLE FF15 OTA block 412 rejected (status=0x02, reason=ota_block_nack)',
        };
        break;
      case 'hid-collision':
        next = setTrackBase('V2Full');
        this.hidCollisionArmed = true;
        break;
    }

    this.state = next;
    const out = cloneSnapshot(this.state);
    for (const listener of this.snapshotListeners) {
      listener(cloneSnapshot(out));
    }
    this.postBusMessage({
      senderId: this.instanceId,
      kind: 'snapshot-updated',
      payload: cloneSnapshot(out),
    });
    return out;
  }

  emitExternalSnapshot(snapshot: StudioSnapshotDto): void {
    for (const listener of this.snapshotListeners) {
      listener(cloneSnapshot(snapshot));
    }
  }

  emitExternalNavigate(tab: NavSection): void {
    for (const listener of this.navigateListeners) {
      listener(tab);
    }
    this.postBusMessage({
      senderId: this.instanceId,
      kind: 'navigate',
      payload: tab,
    });
  }

  setMockLinuxUsbPermission(status: Partial<LinuxUsbPermissionStatusDto>): void {
    this.linuxUsbPermission = { ...this.linuxUsbPermission, ...status };
  }

  setMockLinuxUsbAuthMode(mode: 'authorize' | 'cancel' | 'pkexec_unavailable'): void {
    this.linuxUsbAuthMode = mode;
  }

  getLastFocusedTab(): NavSection | null {
    return this.lastFocusedTab;
  }

  private commit(mutator: (snap: StudioSnapshotDto) => void): StudioSnapshotDto {
    mutator(this.state);
    this.state.revision += 1;
    const out = cloneSnapshot(this.state);
    for (const listener of this.snapshotListeners) {
      listener(cloneSnapshot(out));
    }
    this.postBusMessage({
      senderId: this.instanceId,
      kind: 'snapshot-updated',
      payload: cloneSnapshot(out),
    });
    return out;
  }

  async subscribeSnapshot(handler: (snapshot: StudioSnapshotDto) => void): Promise<() => void> {
    this.snapshotListeners.add(handler);
    return () => {
      this.snapshotListeners.delete(handler);
    };
  }

  async subscribePreferences(handler: (prefs: VisualPreferencesDto) => void): Promise<() => void> {
    this.prefListeners.add(handler);
    return () => {
      this.prefListeners.delete(handler);
    };
  }

  async subscribeNavigate(handler: (tab: NavSection) => void): Promise<() => void> {
    this.navigateListeners.add(handler);
    return () => {
      this.navigateListeners.delete(handler);
    };
  }

  async subscribeAutomation(handler: (state: AutomationStateDto) => void): Promise<() => void> {
    this.automationListeners.add(handler);
    return () => {
      this.automationListeners.delete(handler);
    };
  }

  async subscribePowerLifecycle(
    handler: (status: PowerLifecycleStatusDto) => void,
  ): Promise<() => void> {
    this.powerListeners.add(handler);
    return () => {
      this.powerListeners.delete(handler);
    };
  }

  async subscribeOtaExitBlocked(
    handler: (event: OtaExitBlockedEventDto) => void,
  ): Promise<() => void> {
    this.otaExitBlockedListeners.add(handler);
    return () => {
      this.otaExitBlockedListeners.delete(handler);
    };
  }

  /** 仅面向测试/开发预览：注入模拟系统通知权限状态。 */
  setMockNotificationPermission(permission: NotificationPermission): void {
    this.notificationPermission = permission;
  }

  /** 仅面向测试/开发预览：注入模拟底层插件发送错误（设为 null 清除）。 */
  setMockNotificationError(message: string | null): void {
    this.notificationErrorOverride = message;
  }

  /** 仅面向测试/开发预览：读取本次会话实际放行的系统通知记录。 */
  getSentNotifications(): ReadonlyArray<SendSystemNotificationRequest & { timestamp: number }> {
    return this.sentNotifications.map((item) => structuredClone(item));
  }

  /** 仅面向测试/开发预览：清空模拟通知记录与冷却账本。 */
  clearSentNotifications(): void {
    this.sentNotifications = [];
    this.notificationCooldowns.clear();
  }

  /** 仅面向测试/开发预览：主动广播 `studio://ota-exit-blocked` 事件。 */
  emitOtaExitBlocked(event: OtaExitBlockedEventDto): void {
    for (const listener of this.otaExitBlockedListeners) {
      listener(structuredClone(event));
    }
  }

  async getStudioSnapshot(): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('getStudioSnapshot');
    return cloneSnapshot(this.state);
  }

  async setInputSource(inputSource: InputSource): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setInputSource');
    if (
      !this.state.capabilities.supports_hid_input_switch &&
      !this.state.capabilities.supports_ble_gaia_f23
    ) {
      throw makeError(
        'UNSUPPORTED_CAPABILITY',
        `Track ${this.state.firmwareTrack} does not support input_source_switch`,
        {
          reason: 'unsupported_capability',
          feature: 'input_source_switch',
          requiredTrack: 'V2Lite',
          currentTrack: this.state.firmwareTrack,
        },
      );
    }
    return this.commit((snap) => {
      snap.inputSource = inputSource;
      const streamMap: Record<InputSource, StudioSnapshotDto['stream']> = {
        Usb: {
          transport: 'USB',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'UAC 1.0 PCM',
          linkLabel: '35D8:012E',
        },
        Bluetooth: {
          transport: 'BT',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: snap.ldacEnabled
            ? AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ
            : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: snap.ldacEnabled ? 'Sony LDAC 990 kbps' : 'AAC 256 kbps',
          linkLabel: 'BLE GATT',
        },
        Aux: {
          transport: 'AUX',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: 'ADC Line-In',
          linkLabel: 'Analog TRS',
        },
        Optical: {
          transport: 'OPT',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'S/PDIF TOSLINK',
          linkLabel: 'Optical RX',
        },
        Coax: {
          transport: 'COAX',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'S/PDIF Coaxial',
          linkLabel: 'Coax RX',
        },
      };
      snap.stream = streamMap[inputSource];
    });
  }

  async setMasterVolume(volume: number): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setMasterVolume');
    if (volume < 0 || volume > PEQ_LIMITS.MASTER_VOL_MAX) {
      throw makeError('INVALID_ARGS', `Master volume must be in 0..=${PEQ_LIMITS.MASTER_VOL_MAX}`, {
        reason: 'master_volume_out_of_range',
        volume,
        max: PEQ_LIMITS.MASTER_VOL_MAX,
      });
    }
    if (this.state.capabilities.has_stock_pre_gain_flash_wear_bug) {
      throw makeError(
        'FLASH_PROTECTION_BLOCKED',
        'Stock 1.2.5 high-frequency HID 0x23 write blocked (ADR-002)',
        {
          reason: 'flash_wear_guard',
          action: 'set_master_volume',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      );
    }
    if (
      !this.state.capabilities.supports_hid_master_vol &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'master_volume requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'master_volume',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.masterVolume = Math.round(volume);
      snap.volumeDb = volumeStepToDb(snap.masterVolume);
      if (snap.masterVolume > 0 && snap.muted) {
        snap.muted = false;
      }
    });
  }

  async stepMasterVolume(delta: number): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('stepMasterVolume');
    if (!Number.isInteger(delta) || delta === 0 || Math.abs(delta) > PEQ_LIMITS.MASTER_VOL_MAX) {
      throw makeError(
        'INVALID_ARGS',
        `Volume step delta must be a non-zero integer within ±${PEQ_LIMITS.MASTER_VOL_MAX}`,
        {
          reason: 'volume_step_delta_invalid',
          delta,
          maxDelta: PEQ_LIMITS.MASTER_VOL_MAX,
        },
      );
    }
    if (this.state.capabilities.has_stock_pre_gain_flash_wear_bug) {
      throw makeError(
        'FLASH_PROTECTION_BLOCKED',
        'Stock 1.2.5 high-frequency HID 0x23 write blocked (ADR-002)',
        {
          reason: 'flash_wear_guard',
          action: 'step_master_volume',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      );
    }
    if (
      !this.state.capabilities.supports_hid_master_vol &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'master_volume requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'master_volume',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    const target = computeSteppedVolume(this.state.masterVolume, delta);
    return this.commit((snap) => {
      snap.masterVolume = target;
      snap.volumeDb = volumeStepToDb(target);
      if (delta > 0 && snap.muted) {
        snap.muted = false;
      }
    });
  }

  async setMute(muted: boolean): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setMute');
    if (this.state.capabilities.has_stock_pre_gain_flash_wear_bug) {
      throw makeError(
        'FLASH_PROTECTION_BLOCKED',
        'Stock 1.2.5 mute via HID 0x23 write blocked (ADR-002)',
        {
          reason: 'flash_wear_guard',
          action: 'set_mute',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      );
    }
    if (
      !this.state.capabilities.supports_hid_master_vol &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'master_volume requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'master_volume',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.muted = muted;
    });
  }

  async toggleMute(): Promise<StudioSnapshotDto> {
    return this.setMute(!this.state.muted);
  }

  async getSwitchPolicyTable(track?: FirmwareTrack): Promise<SwitchPolicyEntry[]> {
    await this.beforeRpcCall('getSwitchPolicyTable');
    return switchPolicyTableForTrack(track ?? this.state.firmwareTrack);
  }

  async setSwitchWithPersistence(req: SwitchPersistenceRequest): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setSwitchWithPersistence');
    const switchId = req.action.switchId;
    const pureBle = this.state.transportMode === 'ble_gaia';
    const entry = policyEntryForTrack(switchId, this.state.firmwareTrack, { pureBle });
    const resolvedMode = req.persistence ?? entry.defaultMode;
    if (!canUsePersistenceMode(switchId, resolvedMode, this.state.firmwareTrack, { pureBle })) {
      if (switchId === 'lr_reverse' && pureBle && resolvedMode === 'temporary') {
        throw makeError(
          'UNSUPPORTED_CAPABILITY',
          'Temporary L/R reverse requires a USB connection',
          {
            reason: 'lr_reverse_temporary_requires_usb',
            switchId,
          },
        );
      }
      const reason =
        entry.policy === 'temporary_only'
          ? 'switch_persistence_temporary_only'
          : 'switch_persistence_persistent_only';
      throw makeError('INVALID_ARGS', `Invalid persistence mode ${resolvedMode} for ${switchId}`, {
        reason,
        switchId,
      });
    }
    const persist = resolvedMode === 'persistent';
    switch (req.action.switchId) {
      case 'lr_reverse':
        return this.setLrReverse(req.action.reversed);
      case 'auto_sleep':
        return this.setAutoSleep(req.action.sleep);
      case 'led_state':
        return this.setLedState({ ...req.action.led, persist });
      case 'lr_balance':
        return this.setLrBalance(req.action.balanceDb);
      case 'prompt_tone_muted':
        return this.setPromptToneMuted(req.action.muted);
      case 'bt_game_mode':
        return this.setBtGameMode(req.action.enabled);
      case 'mono_downmix':
        return this.setMonoDownmix(req.action.enabled);
      case 'off_timer': {
        const { enabled, minutes } = req.action;
        if (enabled && minutes === 0) {
          throw makeError('INVALID_ARGS', 'Off timer minutes must be in 1..=255 when enabled', {
            reason: 'off_timer_minutes_invalid',
            minutes,
          });
        }
        if (!this.state.capabilities.supports_hid_auto_sleep) {
          throw makeError('UNSUPPORTED_CAPABILITY', 'off_timer requires V2Full', {
            reason: 'unsupported_capability',
            feature: 'off_timer',
            requiredTrack: 'V2Full',
            currentTrack: this.state.firmwareTrack,
          });
        }
        return this.commit((snap) => {
          snap.sleep = {
            ...snap.sleep,
            off_timer_enabled: enabled,
            off_timer_minutes: enabled ? minutes : 0,
          };
        });
      }
      case 'boot_default_input':
        return this.setBootDefaultInput(req.action.bootDefaultSource);
      case 'multipoint_labs':
        return this.setMultipointLabs(
          req.action.enabled,
          req.action.acknowledgeLabsRisk,
          req.action.disableLdacAutomatically,
        );
    }
  }

  async setLrReverse(reversed: boolean): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setLrReverse');
    if (
      !this.state.capabilities.supports_hid_lr_reverse &&
      !this.state.capabilities.supports_ble_gaia_f30
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'lr_reverse requires V2Lite', {
        reason: 'unsupported_capability',
        feature: 'lr_reverse',
        requiredTrack: 'V2Lite',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.lrReverse = reversed;
    });
  }

  async setAutoSleep(sleep: SleepConfig): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setAutoSleep');
    if (
      sleep.timeout_sec !== 0 &&
      (sleep.timeout_sec < SLEEP_UI_LIMITS.MIN_CUSTOM_SEC ||
        sleep.timeout_sec > SLEEP_UI_LIMITS.MAX_CUSTOM_SEC)
    ) {
      throw makeError('INVALID_ARGS', `Invalid auto-sleep timeout: ${sleep.timeout_sec}s`, {
        reason: 'auto_sleep_timeout_out_of_range',
        timeoutSec: sleep.timeout_sec,
        minSec: SLEEP_UI_LIMITS.MIN_CUSTOM_SEC,
        maxSec: SLEEP_UI_LIMITS.MAX_CUSTOM_SEC,
      });
    }
    if (
      !this.state.capabilities.supports_hid_auto_sleep &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'auto_sleep requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'auto_sleep',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.sleep = {
        ...snap.sleep,
        auto_sleep_enabled: sleep.auto_sleep_enabled,
        timeout_sec: sleep.timeout_sec,
      };
    });
  }

  async setEqPreset(preset: EqPreset): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setEqPreset');
    return this.commit((snap) => {
      snap.eqPreset = preset;
      const found = EQ_PRESETS.find((item) => item.id === preset);
      if (found && preset !== 'CustomPeq') {
        snap.peqBands = snap.peqBands.map((band, idx) => ({
          ...band,
          gain_db: found.gains[idx] ?? 0,
          filter_type: 'Peaking',
        }));
        snap.preGainDb = recommendedPreGainDb(snap.peqBands, snap.stream.sampleRateHz);
      }
    });
  }

  async setPeqBand(band: PeqBand): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setPeqBand');
    validatePeqBand(band);
    return this.commit((snap) => {
      snap.eqPreset = 'CustomPeq';
      snap.peqBands = snap.peqBands.map((b) => (b.index === band.index ? { ...band } : b));
    });
  }

  async applyPeqBands(
    bands: PeqBand[],
    preGainDb: number,
    _persist: boolean,
  ): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('applyPeqBands');
    if (bands.length !== PEQ_LIMITS.BAND_COUNT) {
      throw makeError('INVALID_ARGS', `PEQ batch requires ${PEQ_LIMITS.BAND_COUNT} bands`, {
        reason: 'peq_band_count_invalid',
        actualCount: bands.length,
        expectedCount: PEQ_LIMITS.BAND_COUNT,
      });
    }
    const validPreGain = validatePreGain(preGainDb);
    const seen = new Set<number>();
    for (const band of bands) {
      validatePeqBand(band);
      if (seen.has(band.index)) {
        throw makeError('INVALID_ARGS', `Duplicate PEQ band index: ${band.index}`, {
          reason: 'peq_band_index_duplicate',
          duplicateIndex: band.index,
        });
      }
      seen.add(band.index);
    }
    return this.commit((snap) => {
      snap.eqPreset = 'CustomPeq';
      snap.peqBands = [...bands].sort((a, b) => a.index - b.index).map((b) => ({ ...b }));
      snap.preGainDb = validPreGain;
    });
  }

  async setPreGainDb(preGainDb: number): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setPreGainDb');
    const valid = validatePreGain(preGainDb);
    return this.commit((snap) => {
      snap.preGainDb = valid;
    });
  }

  async setLedState(led: LedConfig): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setLedState');
    if (
      !this.state.capabilities.supports_hid_led_rgb &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'led_rgb_dimming requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'led_rgb_dimming',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    const resolvedMode = led.mode ?? (led.custom_rgb_enabled ? 'custom_rgb' : 'stock');
    return this.commit((snap) => {
      snap.led = {
        ...led,
        mode: resolvedMode,
        custom_rgb_enabled: resolvedMode === 'custom_rgb',
      };
    });
  }

  async setLrBalance(balanceDb: number): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setLrBalance');
    if (
      !Number.isFinite(balanceDb) ||
      balanceDb < LR_BALANCE_LIMITS.MIN_DB ||
      balanceDb > LR_BALANCE_LIMITS.MAX_DB
    ) {
      throw makeError('INVALID_ARGS', `LR balance out of range: ${balanceDb} dB`, {
        reason: 'lr_balance_out_of_range',
        balanceDb,
        minDb: LR_BALANCE_LIMITS.MIN_DB,
        maxDb: LR_BALANCE_LIMITS.MAX_DB,
      });
    }
    if (
      !this.state.capabilities.supports_hid_master_vol &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'lr_balance requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'lr_balance',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.lrBalanceDb =
        Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB;
    });
  }

  async setMonoDownmix(enabled: boolean): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setMonoDownmix');
    if (
      !this.state.capabilities.supports_hid_master_vol &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'mono_downmix requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'mono_downmix',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.monoDownmix = enabled;
    });
  }

  async setBtGameMode(enabled: boolean): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setBtGameMode');
    if (
      !this.state.capabilities.supports_hid_led_rgb &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'bt_game_mode requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'bt_game_mode',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.btGameMode = enabled;
      if (snap.vu) {
        snap.vu = {
          ...snap.vu,
          bt_game_mode: enabled,
          bt_latency_ms: enabled ? 60 : 180,
        };
      }
    });
  }

  async setPromptToneMuted(muted: boolean): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setPromptToneMuted');
    return this.commit((snap) => {
      snap.promptToneMuted = muted;
      snap.bootConfig.prompt_tone_muted = muted;
    });
  }

  async setBootDefaultInput(bootDefaultSource: InputSource | null): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setBootDefaultInput');
    if (
      !this.state.capabilities.supports_hid_boot_config &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'boot_default_input requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'boot_default_input',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.bootConfig = { ...snap.bootConfig, boot_default_source: bootDefaultSource };
    });
  }

  async setLdacEnabled(enabled: boolean): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setLdacEnabled');
    return this.commit((snap) => {
      snap.ldacEnabled = enabled;
      if (enabled && snap.multipointEnabled) {
        snap.multipointEnabled = false;
      }
      if (snap.inputSource === 'Bluetooth') {
        snap.stream = {
          ...snap.stream,
          sampleRateHz: enabled
            ? AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ
            : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: enabled ? 'Sony LDAC 990 kbps' : 'AAC 256 kbps',
        };
      }
      if (snap.vu) {
        snap.vu = {
          ...snap.vu,
          bt_codec: enabled ? BT_CODEC_CODES.LDAC : BT_CODEC_CODES.AAC,
          bt_link_count: enabled ? 1 : (snap.vu.bt_link_count ?? 1),
        };
      }
    });
  }

  async setMultipointEnabled(enabled: boolean): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setMultipointEnabled');
    return this.commit((snap) => {
      snap.multipointEnabled = enabled;
    });
  }

  async setMinimizeToTray(enabled: boolean): Promise<VisualPreferencesDto> {
    await this.beforeRpcCall('setMinimizeToTray');
    const snap = this.commit((s) => {
      s.preferences = { ...s.preferences, minimizeToTray: enabled };
    });
    const out = structuredClone(snap.preferences);
    for (const listener of this.prefListeners) {
      listener(structuredClone(out));
    }
    this.postBusMessage({
      senderId: this.instanceId,
      kind: 'preferences-updated',
      payload: structuredClone(out),
    });
    return out;
  }

  async setVisualPreferences(preferences: VisualPreferencesDto): Promise<VisualPreferencesDto> {
    await this.beforeRpcCall('setVisualPreferences');
    const nextPrefs: VisualPreferencesDto = {
      ...preferences,
      customThemes: preferences.customThemes.map((t) => ({ ...t, tokens: { ...t.tokens } })),
      overdriveUnlocked: preferences.overdriveUnlocked || preferences.theme === 'vdsf-overdrive',
      notifications: preferences.notifications
        ? {
            enabled: preferences.notifications.enabled,
            categories: { ...preferences.notifications.categories },
            trayMinimizeHintShown: preferences.notifications.trayMinimizeHintShown,
            lastGreetingNoticeKey: preferences.notifications.lastGreetingNoticeKey ?? null,
          }
        : createDefaultNotificationPreferences(),
    };
    const snap = this.commit((s) => {
      s.preferences = nextPrefs;
    });
    const out = structuredClone(snap.preferences);
    for (const listener of this.prefListeners) {
      listener(structuredClone(out));
    }
    this.postBusMessage({
      senderId: this.instanceId,
      kind: 'preferences-updated',
      payload: structuredClone(out),
    });
    return out;
  }

  async setFirmwareTrackPreview(track: FirmwareTrack): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setFirmwareTrackPreview');
    return this.commit((snap) => {
      snap.firmwareTrack = track;
      snap.firmwareVersion = VERSION_BY_TRACK[track];
      snap.capabilities = capabilitiesForTrack(track);
    });
  }

  async openMainWindow(): Promise<void> {
    await this.beforeRpcCall('openMainWindow');
    this.lastFocusedTab = null;
    if (typeof window !== 'undefined' && window.location.pathname.endsWith('tray.html')) {
      window.open('/', '_blank', 'noopener');
    }
  }

  async focusMainWindowTab(tab?: NavSection): Promise<void> {
    await this.beforeRpcCall('focusMainWindowTab');
    this.lastFocusedTab = tab ?? null;
    if (tab) {
      this.emitExternalNavigate(tab);
    }
  }

  async hideTrayWindow(): Promise<void> {
    await this.beforeRpcCall('hideTrayWindow');
    // 浏览器预览模式无原生托盘窗口。
  }

  async getLinuxUsbPermissionStatus(): Promise<LinuxUsbPermissionStatusDto> {
    await this.beforeRpcCall('getLinuxUsbPermissionStatus');
    return structuredClone(this.linuxUsbPermission);
  }

  async installLinuxUdevRules(): Promise<LinuxUsbAuthResultDto> {
    await this.beforeRpcCall('installLinuxUdevRules');
    if (
      this.linuxUsbAuthMode === 'pkexec_unavailable' ||
      !this.linuxUsbPermission.pkexecAvailable
    ) {
      throw makeError('INVALID_ARGS', 'pkexec is not available in this Linux environment', {
        reason: 'linux_pkexec_unavailable',
      });
    }
    if (this.linuxUsbAuthMode === 'cancel') {
      return {
        authorized: false,
        cancelled: true,
        status: structuredClone(this.linuxUsbPermission),
        message: null,
      };
    }
    this.linuxUsbPermission = {
      ...this.linuxUsbPermission,
      state: 'authorized',
      ruleInstalled: true,
      rulePath: '/etc/udev/rules.d/70-mm3a-studio.rules',
    };
    return {
      authorized: true,
      cancelled: false,
      status: structuredClone(this.linuxUsbPermission),
      message: null,
    };
  }

  async solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult> {
    await this.beforeRpcCall('solveAutoEq');
    if (
      !Number.isFinite(req.maxBoostDb) ||
      req.maxBoostDb < AUTOEQ_LIMITS.MIN_MAX_BOOST_DB ||
      req.maxBoostDb > AUTOEQ_LIMITS.MAX_MAX_BOOST_DB
    ) {
      throw makeError(
        'INVALID_ARGS',
        `maxBoostDb out of range [${AUTOEQ_LIMITS.MIN_MAX_BOOST_DB}, ${AUTOEQ_LIMITS.MAX_MAX_BOOST_DB}]`,
        { reason: 'autoeq_invalid_max_boost', maxBoostDb: req.maxBoostDb },
      );
    }
    const points = parseMeasurementText(req.measurementText);
    if (points.length < AUTOEQ_LIMITS.MIN_CURVE_POINTS) {
      throw makeError(
        'INVALID_ARGS',
        `AutoEQ requires at least ${AUTOEQ_LIMITS.MIN_CURVE_POINTS} valid (freq, dB) points`,
        { reason: 'autoeq_insufficient_points', pointCount: points.length },
      );
    }

    const sampleRateHz = req.sampleRateHz ?? this.state.stream.sampleRateHz;
    const meanSpl = points.reduce((sum, p) => sum + p.splDb, 0) / points.length;
    const customTarget =
      req.customTargetPoints && req.customTargetPoints.length >= AUTOEQ_LIMITS.MIN_CURVE_POINTS
        ? req.customTargetPoints
        : null;
    const customTargetAt500 = customTarget ? interpolateFrCurveDb(customTarget, 500) : 0;
    const targetSplAt = (freqHz: number): number =>
      customTarget
        ? meanSpl + (interpolateFrCurveDb(customTarget, freqHz) - customTargetAt500)
        : meanSpl + targetCurveOffsetDb(req.targetCurve, freqHz);

    let sumSqBefore = 0;
    for (const pt of points) {
      const target = targetSplAt(pt.freqHz);
      const err = pt.splDb - target;
      sumSqBefore += err * err;
    }
    const rmsErrorBeforeDb = Math.round(Math.sqrt(sumSqBefore / points.length) * 100) / 100;

    const bands: PeqBand[] = DEFAULT_PEQ_FREQS_HZ.map((freq_hz, index) => {
      const measured = interpolateSpl(points, freq_hz);
      const target = targetSplAt(freq_hz);
      const rawCorrection = target - measured;
      const clampedGain = Math.max(
        PEQ_LIMITS.GAIN_MIN,
        Math.min(req.maxBoostDb, Math.round(rawCorrection * 10) / 10),
      );
      return {
        index,
        freq_hz,
        q: 1.4,
        gain_db: clampedGain,
        filter_type: Math.abs(clampedGain) < 0.2 ? 'Off' : 'Peaking',
      };
    });

    let sumSqAfter = 0;
    for (const pt of points) {
      const target = targetSplAt(pt.freqHz);
      const eqDelta = cascadeMagnitudeDb(bands, pt.freqHz, sampleRateHz);
      const err = pt.splDb + eqDelta - target;
      sumSqAfter += err * err;
    }
    const rawRmsAfter = Math.round(Math.sqrt(sumSqAfter / points.length) * 100) / 100;
    const rmsErrorAfterDb = Math.min(rmsErrorBeforeDb, rawRmsAfter);
    const safePreGainDb = clampPreGainDb(recommendedPreGainDb(bands, sampleRateHz));

    return {
      bands,
      recommendedPreGainDb: safePreGainDb,
      rmsErrorBeforeDb,
      rmsErrorAfterDb,
      pointCount: points.length,
      targetCurve: req.targetCurve,
    };
  }

  async importApoText(text: string): Promise<ApoImportResult> {
    await this.beforeRpcCall('importApoText');
    let rawPreampDb: number | null = null;
    const parsedActive: PeqBand[] = [];

    for (const rawLine of text.split(/\r?\n/)) {
      const line = rawLine.trim();
      if (!line || line.startsWith('#')) continue;
      const preampMatch = /^Preamp:\s*([+-]?\d+(?:\.\d+)?)\s*dB$/i.exec(line);
      if (preampMatch) {
        rawPreampDb = Number(preampMatch[1]);
        continue;
      }
      const filterMatch =
        /^Filter\s+\d+:\s*(ON|OFF)\s+([A-Z]+)\s+Fc\s+(\d+(?:\.\d+)?)\s*Hz(?:\s+Gain\s+([+-]?\d+(?:\.\d+)?)\s*dB)?(?:\s+Q\s+(\d+(?:\.\d+)?))?/i.exec(
          line,
        );
      if (!filterMatch) continue;
      const enabled = filterMatch[1].toUpperCase() === 'ON';
      if (!enabled) continue;
      const rawType = filterMatch[2].toUpperCase();
      const filterType = APO_TYPE_MAP[rawType];
      if (!filterType) {
        throw makeError('INVALID_ARGS', `Unsupported APO filter type: ${rawType}`, {
          reason: 'apo_unsupported_filter',
          filterType: rawType,
        });
      }
      const freqHz = Math.round(Number(filterMatch[3]));
      const gainDb = filterMatch[4] !== undefined ? Number(filterMatch[4]) : 0;
      const q = filterMatch[5] !== undefined ? Number(filterMatch[5]) : 1.0;
      const band: PeqBand = {
        index: parsedActive.length,
        freq_hz: Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freqHz)),
        q: Math.max(PEQ_LIMITS.Q_MIN, Math.min(PEQ_LIMITS.Q_MAX, q)),
        gain_db: Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, gainDb)),
        filter_type: filterType,
      };
      parsedActive.push(band);
    }

    if (parsedActive.length > PEQ_LIMITS.BAND_COUNT) {
      throw makeError(
        'INVALID_ARGS',
        `APO document has ${parsedActive.length} active filters, exceeding MM3A 8-band hardware limit`,
        {
          reason: 'peq_band_count_invalid',
          actualCount: parsedActive.length,
          expectedCount: PEQ_LIMITS.BAND_COUNT,
        },
      );
    }
    if (parsedActive.length === 0 && rawPreampDb === null) {
      throw makeError('INVALID_ARGS', 'No valid Equalizer APO / REW filters found in text', {
        reason: 'apo_empty_document',
      });
    }

    const padded: PeqBand[] = createFlatPeqBands().map((fallback, idx) => {
      const found = parsedActive[idx];
      if (found) {
        return { ...found, index: idx };
      }
      return { ...fallback, index: idx, filter_type: 'Off', gain_db: 0 };
    });

    const autoHeadroom = recommendedPreGainDb(padded, this.state.stream.sampleRateHz);
    const clampedPositivePreamp = rawPreampDb !== null && rawPreampDb > PEQ_LIMITS.PRE_GAIN_MAX;
    const clampedRaw = rawPreampDb === null ? 0 : clampPreGainDb(rawPreampDb);
    const safePreGainDb = clampPreGainDb(Math.min(clampedRaw, autoHeadroom));

    return {
      bands: padded,
      rawPreampDb,
      safePreGainDb,
      clampedPositivePreamp,
      activeBandCount: parsedActive.length,
    };
  }

  async exportApoText(bands: PeqBand[], preGainDb: number): Promise<string> {
    await this.beforeRpcCall('exportApoText');
    const safePreGain = validatePreGain(preGainDb);
    const lines = [`Preamp: ${safePreGain.toFixed(1)} dB`];
    for (const band of [...bands].sort((a, b) => a.index - b.index)) {
      const state = band.filter_type === 'Off' ? 'OFF' : 'ON';
      const code = APO_TYPE_REVERSE[band.filter_type] ?? 'PK';
      lines.push(
        `Filter ${band.index + 1}: ${state} ${code} Fc ${Math.round(band.freq_hz)} Hz Gain ${band.gain_db.toFixed(1)} dB Q ${band.q.toFixed(2)}`,
      );
    }
    return lines.join('\n');
  }

  async getCommunitySession(): Promise<CommunitySessionDto> {
    await this.beforeRpcCall('getCommunitySession');
    return { ...this.communitySession };
  }

  async loginCommunity(req: CommunityLoginRequest): Promise<CommunitySessionDto> {
    await this.beforeRpcCall('loginCommunity');
    if (req.authMode === 'code') {
      throw makeError('INVALID_ARGS', 'Verification code sign-in is not supported', {
        reason: 'community_code_login_unsupported',
        authMode: 'code',
      });
    }
    const account = req.account.trim();
    if (!account || !req.secret.trim()) {
      throw makeError('INVALID_ARGS', 'Account and password are required', {
        reason: 'community_credentials_required',
      });
    }
    if (isMainlandCnPhone(account)) {
      throw makeError(
        'INVALID_ARGS',
        'Phone number with password sign-in is not supported by MOONDROP Hub',
        { reason: 'community_phone_password_unsupported' },
      );
    }
    const isEmail = isValidCommunityEmail(account);
    const displayName = isEmail ? `MM3A_${req.region.toUpperCase()}` : account;
    const favCount = this.communityPresets.filter((item) => item.favorited).length;
    this.communitySession = {
      signedIn: true,
      region: req.region,
      accountHint: maskAccountHint(account),
      nickname: displayName,
      expiresAtEpochSec: Math.floor(Date.now() / 1_000) + 3_600,
      username: displayName,
      userUuid: `user-${req.region}-mm3a-01`,
      email: isEmail ? maskAccountHint(account) : `${displayName.toLowerCase()}@hub.local`,
      bio: 'MM3A Studio 近场声学调音师 · VDSF 桌面参考',
      avatarUrl: '/avatars/user-acoustic.svg',
      avatarDataUrl: DEV_MOCK_USER_AVATAR_DATA_URL,
      publishedCount: this.myPresetIds.size,
      favoritesCount: favCount,
    };
    return { ...this.communitySession };
  }

  async communitySendEmailCode(_region: CommunityRegion, email: string): Promise<void> {
    await this.beforeRpcCall('communitySendEmailCode');
    if (!isValidCommunityEmail(email)) {
      throw makeError('INVALID_ARGS', 'Invalid email address', {
        reason: 'community_invalid_args',
        field: 'email',
      });
    }
  }

  async communityRegister(request: CommunityRegisterRequest): Promise<CommunityRegisterResultDto> {
    await this.beforeRpcCall('communityRegister');
    const username = request.username.trim();
    const email = request.email.trim();
    const code = request.code.trim();
    const usernameLen = [...username].length;
    const passwordLen = [...request.password].length;
    if (
      usernameLen < COMMUNITY_REGISTER_LIMITS.USERNAME_MIN ||
      usernameLen > COMMUNITY_REGISTER_LIMITS.USERNAME_MAX ||
      !isValidCommunityEmail(email) ||
      passwordLen < COMMUNITY_REGISTER_LIMITS.PASSWORD_MIN ||
      passwordLen > COMMUNITY_REGISTER_LIMITS.PASSWORD_MAX ||
      code.length === 0
    ) {
      throw makeError('INVALID_ARGS', 'Registration fields failed boundary validation', {
        reason: 'community_invalid_args',
      });
    }
    return {
      region: request.region,
      username,
      emailHint: maskAccountHint(email),
    };
  }

  async openCommunityWeb(region: CommunityRegion): Promise<string> {
    await this.beforeRpcCall('openCommunityWeb');
    return COMMUNITY_WEB_URLS[region];
  }

  async logoutCommunity(): Promise<CommunitySessionDto> {
    await this.beforeRpcCall('logoutCommunity');
    this.communitySession = {
      signedIn: false,
      region: this.communitySession.region,
      accountHint: null,
      nickname: null,
      expiresAtEpochSec: null,
      username: null,
      userUuid: null,
      email: null,
      bio: null,
      avatarUrl: null,
      avatarDataUrl: null,
      publishedCount: null,
      favoritesCount: null,
    };
    return { ...this.communitySession };
  }

  async listCommunityPresets(
    params?: string | CommunityListParams | null,
  ): Promise<CommunityPresetRemoteDto[]> {
    await this.beforeRpcCall('listCommunityPresets');
    const normalizedParams: CommunityListParams =
      typeof params === 'string' ? { query: params } : (params ?? {});
    const normalizedQuery = normalizedParams.query?.trim().toLowerCase() ?? '';
    const rawTag = normalizedParams.tagId?.trim() ?? '';
    const matchedTagMeta = rawTag
      ? DEV_MOCK_COMMUNITY_TAGS.find(
          (tag) => tag.uuid === rawTag || tag.title.toLowerCase() === rawTag.toLowerCase(),
        )
      : undefined;
    const tagMatchValue = (matchedTagMeta?.title ?? rawTag).toLowerCase();

    let filtered = this.communityPresets;
    if (normalizedQuery) {
      filtered = filtered.filter(
        (item) =>
          item.title.toLowerCase().includes(normalizedQuery) ||
          item.summary.toLowerCase().includes(normalizedQuery) ||
          item.author.toLowerCase().includes(normalizedQuery) ||
          item.tag.toLowerCase().includes(normalizedQuery) ||
          item.tags.some((t) => t.toLowerCase().includes(normalizedQuery)),
      );
    }
    if (tagMatchValue) {
      filtered = filtered.filter(
        (item) =>
          item.tag.toLowerCase() === tagMatchValue ||
          item.tags.some((t) => t.toLowerCase() === tagMatchValue),
      );
    }

    if (
      normalizedParams.page !== undefined &&
      normalizedParams.page !== null &&
      normalizedParams.pageSize !== undefined &&
      normalizedParams.pageSize !== null &&
      normalizedParams.page >= 1 &&
      normalizedParams.pageSize >= 1
    ) {
      const start = (normalizedParams.page - 1) * normalizedParams.pageSize;
      filtered = filtered.slice(start, start + normalizedParams.pageSize);
    }
    return filtered.map((item) => structuredClone(item));
  }

  async toggleCommunityLike(presetId: string): Promise<{ liked: boolean; likes: number }> {
    await this.beforeRpcCall('toggleCommunityLike');
    const target = this.communityPresets.find((item) => item.id === presetId);
    if (!target) {
      throw makeError('INVALID_ARGS', `Unknown community preset: ${presetId}`, {
        reason: 'community_preset_not_found',
        presetId,
      });
    }
    target.liked = !target.liked;
    target.likes = Math.max(0, target.likes + (target.liked ? 1 : -1));
    return { liked: target.liked, likes: target.likes };
  }

  async toggleCommunityFavorite(presetId: string): Promise<CommunityFavoriteResultDto> {
    await this.beforeRpcCall('toggleCommunityFavorite');
    const target = this.communityPresets.find((item) => item.id === presetId);
    if (!target) {
      throw makeError('INVALID_ARGS', `Unknown community preset: ${presetId}`, {
        reason: 'community_preset_not_found',
        presetId,
      });
    }
    target.favorited = !target.favorited;
    target.favoritesCount = Math.max(0, target.favoritesCount + (target.favorited ? 1 : -1));
    if (this.communitySession.signedIn) {
      this.communitySession.favoritesCount = this.communityPresets.filter(
        (p) => p.favorited,
      ).length;
    }
    return { favorited: target.favorited, favoritesCount: target.favoritesCount };
  }

  async listCommunityFavorites(): Promise<CommunityPresetRemoteDto[]> {
    await this.beforeRpcCall('listCommunityFavorites');
    return this.communityPresets
      .filter((item) => item.favorited)
      .map((item) => structuredClone(item));
  }

  async listMyCommunityPresets(): Promise<CommunityPresetRemoteDto[]> {
    await this.beforeRpcCall('listMyCommunityPresets');
    if (!this.communitySession.signedIn) {
      return [];
    }
    const nick = this.communitySession.nickname;
    const uname = this.communitySession.username;
    return this.communityPresets
      .filter(
        (item) =>
          this.myPresetIds.has(item.id) ||
          (nick !== null && item.author === nick) ||
          (uname !== null && uname !== undefined && item.author === uname),
      )
      .map((item) => structuredClone(item));
  }

  async deleteCommunityPreset(presetId: string): Promise<void> {
    await this.beforeRpcCall('deleteCommunityPreset');
    if (!this.communitySession.signedIn) {
      throw makeError('INVALID_ARGS', 'Sign in to MOONDROP Hub before deleting presets', {
        reason: 'community_auth_required',
      });
    }
    const beforeLen = this.communityPresets.length;
    this.communityPresets = this.communityPresets.filter((item) => item.id !== presetId);
    const removed = this.communityPresets.length < beforeLen;
    if (removed) {
      this.myPresetIds.delete(presetId);
      this.communitySession.publishedCount = this.myPresetIds.size;
      this.communitySession.favoritesCount = this.communityPresets.filter(
        (p) => p.favorited,
      ).length;
    }
  }

  async listCommunityTags(): Promise<CommunityTagDto[]> {
    await this.beforeRpcCall('listCommunityTags');
    return DEV_MOCK_COMMUNITY_TAGS.map((tag) => ({ ...tag }));
  }

  async fetchCommunityAvatar(avatarPath: string): Promise<string | null> {
    await this.beforeRpcCall('fetchCommunityAvatar');
    const trimmed = avatarPath.trim();
    if (!trimmed) return null;
    if (trimmed.startsWith('data:image/')) {
      return trimmed;
    }
    return DEV_MOCK_AVATAR_PATH_MAP[trimmed] ?? DEV_MOCK_USER_AVATAR_DATA_URL;
  }

  async fetchOfficialFrCatalog(): Promise<OfficialFrCatalogDto> {
    await this.beforeRpcCall('fetchOfficialFrCatalog');
    return structuredClone(DEV_MOCK_OFFICIAL_FR_CATALOG);
  }

  async fetchReferenceCurvePoints(filePath: string): Promise<FrPointDto[]> {
    await this.beforeRpcCall('fetchReferenceCurvePoints');
    const trimmed = filePath.trim();
    const matched = DEV_MOCK_REFERENCE_CURVE_POINTS[trimmed];
    if (!matched) {
      throw makeError('INVALID_ARGS', `Unknown official reference curve file: ${filePath}`, {
        reason: 'reference_curve_not_found',
        filePath,
      });
    }
    return matched.map((pt) => ({ ...pt }));
  }

  async publishCommunityPreset(req: PublishPresetRequest): Promise<CommunityPresetRemoteDto> {
    await this.beforeRpcCall('publishCommunityPreset');
    if (!this.communitySession.signedIn) {
      throw makeError('INVALID_ARGS', 'Sign in to MOONDROP Hub before publishing presets', {
        reason: 'community_auth_required',
      });
    }
    if (!req.title.trim()) {
      throw makeError('INVALID_ARGS', 'Preset title cannot be empty', {
        reason: 'community_title_required',
      });
    }
    if (req.bands.length !== PEQ_LIMITS.BAND_COUNT) {
      throw makeError('INVALID_ARGS', `Preset must contain ${PEQ_LIMITS.BAND_COUNT} PEQ bands`, {
        reason: 'peq_band_count_invalid',
        actualCount: req.bands.length,
        expectedCount: PEQ_LIMITS.BAND_COUNT,
      });
    }
    const validPreGain = validatePreGain(req.preGainDb);
    const primaryTag = req.tag.trim() || 'Community';
    const created: CommunityPresetRemoteDto = {
      id: `hub-user-${Date.now()}`,
      title: req.title.trim(),
      summary: req.summary.trim() || 'MM3A Studio 8-band PEQ tuning',
      tag: primaryTag,
      tags: [primaryTag],
      author: this.communitySession.nickname ?? 'MM3A User',
      region: req.region,
      downloads: 1,
      likes: 1,
      liked: true,
      favoritesCount: 0,
      favorited: false,
      commentsCount: 0,
      isFeatured: false,
      verified: false,
      authorAvatarUrl: this.communitySession.avatarUrl ?? '/avatars/user-acoustic.svg',
      authorAvatarDataUrl: this.communitySession.avatarDataUrl ?? DEV_MOCK_USER_AVATAR_DATA_URL,
      createdAt: new Date().toISOString(),
      bands: req.bands.map((b) => ({ ...b })),
      preGainDb: validPreGain,
    };
    this.communityPresets = [created, ...this.communityPresets];
    this.myPresetIds.add(created.id);
    this.communitySession.publishedCount = this.myPresetIds.size;
    return structuredClone(created);
  }

  async pickFotFile(_title?: string): Promise<string | null> {
    await this.beforeRpcCall('pickFotFile');
    return '/mock/MM3A-1.2.5.fot';
  }

  async buildOfflinePatchFot(req: BuildPatchFotRequest): Promise<PatchFotInspectDto> {
    await this.beforeRpcCall('buildOfflinePatchFot');
    const baseline = req.baselineFotPath.trim();
    if (!baseline) {
      throw makeError('FOT_VALIDATION_FAILED', 'Baseline MM3A-1.2.5.fot path is required', {
        reason: 'invalid_size',
        actualBytes: 0,
        expectedBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      });
    }
    if (
      baseline.toLowerCase().includes('1.2.2') ||
      baseline.toLowerCase().includes('littlewhite')
    ) {
      throw makeError(
        'FOT_VALIDATION_FAILED',
        'Blocked mislabeled Qualcomm 1.2.2 binary (Erratum E-10)',
        {
          reason: 'mislabeled_qualcomm_e10',
          sizeBytes: FOT_CONSTANTS.QUALCOMM_122_SIZE,
        },
      );
    }
    const suffix = req.xresSilentPack ? '-silent' : '';
    const fileName = `MM3A-1.2.5-${req.profile}${suffix}.fot`;
    return {
      path: `/offline-builds/${fileName}`,
      fileName,
      sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      magicValid: true,
      bootTag: FOT_CONSTANTS.BOOT_TAG,
      romProductId: '0xC6A3A868',
      crcValid: true,
      sha256: 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
      detectedProfile: req.profile,
      xresSilentPack: req.xresSilentPack,
      valid: true,
      rejectionReason: null,
    };
  }

  async inspectFotFile(path: string): Promise<PatchFotInspectDto> {
    await this.beforeRpcCall('inspectFotFile');
    const trimmed = path.trim();
    if (!trimmed) {
      throw makeError('FOT_VALIDATION_FAILED', 'Empty .fot file path', {
        reason: 'invalid_size',
        actualBytes: 0,
        expectedBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      });
    }
    const lower = trimmed.toLowerCase();
    if (lower.includes('1.2.2') || lower.includes('littlewhite')) {
      throw makeError(
        'FOT_VALIDATION_FAILED',
        'Blocked mislabeled Qualcomm 1.2.2 binary (Erratum E-10)',
        {
          reason: 'mislabeled_qualcomm_e10',
          sizeBytes: FOT_CONSTANTS.QUALCOMM_122_SIZE,
        },
      );
    }
    const fileName = trimmed.split(/[/\\]/).pop() ?? trimmed;
    const detectedProfile = lower.includes('v2-debug')
      ? 'v2-debug'
      : lower.includes('v2-full')
        ? 'v2-full'
        : lower.includes('v2-lite')
          ? 'v2-lite'
          : 'stock-1.2.5';
    return {
      path: trimmed,
      fileName,
      sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      magicValid: true,
      bootTag: FOT_CONSTANTS.BOOT_TAG,
      romProductId: '0xC6A3A868',
      crcValid: true,
      sha256: '4b9c88c4260e7cf21a97f35742c2a21b9d72b5e63f69f55a7e3a8268f1e12500',
      detectedProfile,
      xresSilentPack: lower.includes('silent'),
      valid: true,
      rejectionReason: null,
    };
  }

  async runOtaPreflight(fotPath: string): Promise<OtaPreflightDto> {
    await this.beforeRpcCall('runOtaPreflight');
    const fotVerified = Boolean(fotPath.trim()) && !fotPath.toLowerCase().includes('1.2.2');
    const ready = fotVerified;
    return {
      ready,
      fotPath,
      bleConnected: true,
      usbDisconnected: true,
      gaiaCoreVerified: true,
      batteryOrAcStable: true,
      fotVerified,
      checks: [
        { id: 'ble_link', passed: true, detail: 'BLE FF15 GATT service reachable' },
        { id: 'usb_unplugged', passed: true, detail: 'USB-C data cable physically disconnected' },
        { id: 'gaia_core', passed: true, detail: 'GAIA F0 CORE identity verified (MM3A)' },
        { id: 'ac_power', passed: true, detail: 'AC mains supply confirmed stable' },
        {
          id: 'fot_gate',
          passed: fotVerified,
          detail: fotVerified
            ? '857,088 B · FOT\\0 · QUEN · 0xC6A3A868'
            : 'Missing or invalid .fot image',
        },
      ],
      blockingReason: ready ? null : 'fot_not_verified',
    };
  }

  async startBleFf15Ota(req: StartBleOtaRequest): Promise<OtaStatusDto> {
    await this.beforeRpcCall('startBleFf15Ota');
    if (req.safetyChecklist.length !== 5 || !req.safetyChecklist.every(Boolean)) {
      throw makeError(
        'OTA_PREFLIGHT_FAILED',
        'All 5 BLE FF15 OTA safety checks must be explicitly confirmed before flashing',
        { reason: 'ota_preflight_failed' },
      );
    }
    if (!req.fotPath.trim() || req.fotPath.toLowerCase().includes('1.2.2')) {
      throw makeError('FOT_VALIDATION_FAILED', 'Invalid .fot image path for BLE FF15 OTA', {
        reason: 'mislabeled_qualcomm_e10',
        sizeBytes: FOT_CONSTANTS.QUALCOMM_122_SIZE,
      });
    }
    const nextTrack: FirmwareTrack =
      req.targetProfile === 'stock-1.2.5'
        ? 'Stock125'
        : req.targetProfile === 'v2-lite'
          ? 'V2Lite'
          : req.targetProfile === 'v2-debug'
            ? 'V2Debug'
            : 'V2Full';
    const status: OtaStatusDto = {
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      lastError: null,
    };
    const versionMap: Record<FirmwareTrack, string> = {
      Stock125: '1.2.5',
      V2Lite: '1.2.5-v2-lite',
      V2Full: '1.2.5-v2-full',
      V2Debug: '1.2.5-v2-debug',
    };
    this.commit((snap) => {
      snap.ota = { ...status };
      snap.firmwareTrack = nextTrack;
      snap.firmwareVersion = versionMap[nextTrack];
      snap.capabilities = capabilitiesForTrack(nextTrack);
    });
    return status;
  }

  async btEnterPairing(): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('btEnterPairing');
    if (
      !this.state.capabilities.supports_hid_snapshot &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'bt_enter_pairing requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'bt_advanced_ctrl',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      if (snap.vu) {
        snap.vu = { ...snap.vu, bt_state: 0x01 };
      }
    });
  }

  async btClearPdl(): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('btClearPdl');
    if (
      !this.state.capabilities.supports_hid_snapshot &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'bt_clear_pdl requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'bt_advanced_ctrl',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      if (snap.vu) {
        snap.vu = { ...snap.vu, bt_state: 0x01, bt_link_count: 0 };
      }
    });
  }

  async clearBtPairAndPowerOff(confirmed: boolean): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('clearBtPairAndPowerOff');
    if (!confirmed) {
      throw makeError(
        'INVALID_ARGS',
        'HID 0x05 clears Bluetooth pairing table and immediately powers off speaker; explicit confirmation is required (E-11)',
        { reason: 'dangerous_confirm_required', cmd: '0x05' },
      );
    }
    return this.commit((snap) => {
      snap.connected = false;
      snap.transportMode = 'powered_off';
      snap.canControlOffTimer = false;
      if (snap.vu) {
        snap.vu = { ...snap.vu, bt_state: 0, bt_link_count: 0 };
      }
    });
  }

  async setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('setMultipointLabs');
    if (
      !this.state.capabilities.supports_hid_snapshot &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'bt_multipoint_labs requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'bt_multipoint_labs',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    if (enabled && (!acknowledgeLabsRisk || !disableLdacAutomatically)) {
      throw makeError(
        'INVALID_ARGS',
        'Enabling Multipoint Labs requires acknowledging Labs risk and automatically disabling Sony LDAC to prevent A2DP buffer overflow',
        { reason: 'multipoint_ldac_mutex' },
      );
    }
    return this.commit((snap) => {
      snap.multipointEnabled = enabled;
      if (enabled) {
        snap.ldacEnabled = false;
        if (snap.inputSource === 'Bluetooth') {
          snap.stream = {
            ...snap.stream,
            sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
            codecLabel: 'AAC 256 kbps',
          };
        }
        if (snap.vu) {
          snap.vu = { ...snap.vu, bt_codec: BT_CODEC_CODES.AAC, bt_link_count: 2 };
        }
      } else if (snap.vu) {
        snap.vu = { ...snap.vu, bt_link_count: 1 };
      }
    });
  }

  async readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot> {
    await this.beforeRpcCall('readAcmI2cRegister');
    if (this.state.firmwareTrack !== 'V2Debug') {
      throw makeError('UNSUPPORTED_CAPABILITY', 'acm_i2c_debug requires V2Debug', {
        reason: 'unsupported_capability',
        feature: 'acm_i2c_debug',
        requiredTrack: 'V2Debug',
        currentTrack: this.state.firmwareTrack,
      });
    }
    const validPage = validateByteParam('page', page);
    const validReg = validateByteParam('reg', reg);
    const regHex = `0x${validReg.toString(16).toUpperCase().padStart(2, '0')}`;
    const existing = this.registers.get(`${busAddress}:${regHex}`);
    if (existing) {
      return { ...existing };
    }
    return {
      busAddress,
      channelLabel: busAddress === '0x58' ? 'Right / Master' : 'Left / Slave',
      regHex,
      name: `PAGE_${validPage.toString(16).toUpperCase().padStart(2, '0')} / REG_${regHex}`,
      valueHex: '0x00',
      decoded: `Readback Page 0x${validPage.toString(16).toUpperCase().padStart(2, '0')} ${regHex}`,
    };
  }

  async writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot> {
    await this.beforeRpcCall('writeAcmI2cRegister');
    if (this.state.firmwareTrack !== 'V2Debug') {
      throw makeError('UNSUPPORTED_CAPABILITY', 'acm_i2c_debug requires V2Debug', {
        reason: 'unsupported_capability',
        feature: 'acm_i2c_debug',
        requiredTrack: 'V2Debug',
        currentTrack: this.state.firmwareTrack,
      });
    }
    const validPage = validateByteParam('page', page);
    const validReg = validateByteParam('reg', reg);
    const validVal = validateByteParam('value', value);
    const regHex = `0x${validReg.toString(16).toUpperCase().padStart(2, '0')}`;
    const valHex = `0x${validVal.toString(16).toUpperCase().padStart(2, '0')}`;
    const entry: I2cRegisterSnapshot = {
      busAddress,
      channelLabel: busAddress === '0x58' ? 'Right / Master' : 'Left / Slave',
      regHex,
      name: `PAGE_${validPage.toString(16).toUpperCase().padStart(2, '0')} / REG_${regHex}`,
      valueHex: valHex,
      decoded: `Written ${valHex} (Page 0x${validPage.toString(16).toUpperCase().padStart(2, '0')})`,
    };
    this.registers.set(`${busAddress}:${regHex}`, entry);
    return { ...entry };
  }

  async readDebugRamSnapshot(): Promise<DebugRamSnapshotDto> {
    await this.beforeRpcCall('readDebugRamSnapshot');
    if (this.state.firmwareTrack !== 'V2Debug') {
      throw makeError('UNSUPPORTED_CAPABILITY', 'debug_ram_snapshot requires V2Debug', {
        reason: 'unsupported_capability',
        feature: 'debug_ram_snapshot',
        requiredTrack: 'V2Debug',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return {
      capturedAt: new Date().toISOString(),
      firmwareTrack: this.state.firmwareTrack,
      nvramPage0Hex: '56 32 01 3A 0C 00 A8 F8 FA FC B0 04 01 00 00 7E',
      v2CfgCrc8Hex: '0x7E',
      v2FlagsHex: `0x${this.state.bootConfig.v2_flags.toString(16).toUpperCase().padStart(2, '0')}`,
      activeSourceCode:
        this.state.inputSource === 'Bluetooth'
          ? 0
          : this.state.inputSource === 'Usb'
            ? 1
            : this.state.inputSource === 'Aux'
              ? 2
              : this.state.inputSource === 'Optical'
                ? 3
                : 4,
      btStateCode: this.state.vu?.bt_state ?? 0,
      btCodecCode: this.state.vu?.bt_codec ?? BT_CODEC_CODES.LDAC,
      btLatencyMs: this.state.vu?.bt_latency_ms ?? 60,
      btLinkCount: this.state.vu?.bt_link_count ?? 1,
      sampleRateHz: this.state.stream.sampleRateHz,
      registers: [...this.registers.values()].map((item) => ({ ...item })),
      ringLogHead: 2,
      ringLogHex: '02 E1 D1 00 00 00',
      ringLogEvents: [
        { slot: 2, rawByte: 0x00, rawHex: '0x00', category: 'empty', name: 'EMPTY' },
        { slot: 3, rawByte: 0x00, rawHex: '0x00', category: 'empty', name: 'EMPTY' },
        { slot: 4, rawByte: 0x00, rawHex: '0x00', category: 'empty', name: 'EMPTY' },
        { slot: 0, rawByte: 0xe1, rawHex: '0xE1', category: 'agent', name: 'ARM' },
        { slot: 1, rawByte: 0xd1, rawHex: '0xD1', category: 'i2c', name: 'I2C_WRITE' },
      ],
      regionsRawHex: {
        ring_log: '02 E1 D1 00 00 00',
        v2_cfg_ram: '56 32 01 3A 0C 00 A8 F8 FA FC B0 04 01 00 00 7E',
      },
    };
  }

  async getLiquidGlassCapabilities(): Promise<LiquidGlassCapabilitiesDto> {
    return {
      nativeSupported: false,
      active: false,
      backend: 'web-liquid-glass',
      platform: this.state.platform.os,
    };
  }

  async applyWindowLiquidGlass(req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto> {
    if (req.mode !== 'off' && req.mode !== 'frosted' && req.mode !== 'liquid') {
      throw makeError('INVALID_ARGS', `Invalid glass surface mode: ${String(req.mode)}`, {
        reason: 'invalid_glass_mode',
        mode: req.mode,
      });
    }
    if (
      req.intensity !== undefined &&
      req.intensity !== 'subtle' &&
      req.intensity !== 'balanced' &&
      req.intensity !== 'vivid'
    ) {
      throw makeError('INVALID_ARGS', `Invalid glass intensity: ${String(req.intensity)}`, {
        reason: 'invalid_glass_intensity',
        intensity: req.intensity,
      });
    }
    if (
      req.colorScheme !== undefined &&
      req.colorScheme !== 'dark' &&
      req.colorScheme !== 'light'
    ) {
      throw makeError('INVALID_ARGS', `Invalid glass color scheme: ${String(req.colorScheme)}`, {
        reason: 'invalid_glass_color_scheme',
        colorScheme: req.colorScheme,
      });
    }
    return this.getLiquidGlassCapabilities();
  }

  private recomputeAutomationCliCommands(): void {
    const cliMap: Record<HotkeyActionKey, string> = {
      volumeStepDown2: 'mm3a-cli device set-volume --delta -2',
      volumeStepDown1: 'mm3a-cli device set-volume --delta -1',
      volumeStepUp1: 'mm3a-cli device set-volume --delta +1',
      volumeStepUp2: 'mm3a-cli device set-volume --delta +2',
      toggleMute: 'mm3a-cli device mute --toggle',
      switchUsb: 'mm3a-cli device set-source usb',
      switchBluetooth: 'mm3a-cli device set-source bluetooth',
      toggleLedBlackout: 'mm3a-cli device set-led --toggle-blackout',
      openTray: 'mm3a-cli daemon ping',
    };
    const enabled = this.automationState.hotkeys.filter((h) => h.enabled);
    this.automationState.status.registeredHotkeyCount = enabled.length;
    this.automationState.status.recommendedCliCommands = enabled.map(
      (h): HotkeyCliMappingDto => ({
        actionKey: h.actionKey,
        shortcut: h.shortcut,
        cliCommand: cliMap[h.actionKey],
      }),
    );
  }

  private emitAutomationState(): AutomationStateDto {
    this.recomputeAutomationCliCommands();
    const out = structuredClone(this.automationState);
    for (const listener of this.automationListeners) {
      listener(structuredClone(out));
    }
    return out;
  }

  async getPowerLifecycleStatus(): Promise<PowerLifecycleStatusDto> {
    await this.beforeRpcCall('getPowerLifecycleStatus');
    return { ...this.powerStatus };
  }

  async getAutomationState(): Promise<AutomationStateDto> {
    await this.beforeRpcCall('getAutomationState');
    this.recomputeAutomationCliCommands();
    return structuredClone(this.automationState);
  }

  async syncAutomationConfig(
    hotkeys: HotkeyBinding[],
    sceneRules: AppSceneRule[],
  ): Promise<AutomationStateDto> {
    await this.beforeRpcCall('syncAutomationConfig');
    const seen = new Set<string>();
    for (const item of hotkeys) {
      if (!item.enabled) continue;
      const norm = item.shortcut
        .split('+')
        .map((t) => t.trim().toLowerCase())
        .filter(Boolean)
        .join('+');
      if (!norm) {
        throw makeError('INVALID_ARGS', `Shortcut ${item.id} cannot be empty`, {
          reason: 'hotkey_shortcut_empty',
          hotkeyId: item.id,
        });
      }
      if (seen.has(norm)) {
        throw makeError('INVALID_ARGS', `Conflicting shortcut: ${item.shortcut}`, {
          reason: 'hotkey_shortcut_conflict',
          shortcut: item.shortcut,
        });
      }
      seen.add(norm);
    }
    for (const rule of sceneRules) {
      if (rule.enabled && !rule.processHint.trim()) {
        throw makeError('INVALID_ARGS', `Scene rule ${rule.appName} requires processHint`, {
          reason: 'scene_rule_process_hint_empty',
          ruleId: rule.id,
        });
      }
    }
    this.automationState.hotkeys = structuredClone(hotkeys);
    this.automationState.sceneRules = structuredClone(sceneRules);
    return this.emitAutomationState();
  }

  async triggerHotkeyAction(action: HotkeyActionKey): Promise<StudioSnapshotDto> {
    await this.beforeRpcCall('triggerHotkeyAction');
    let snap: StudioSnapshotDto;
    switch (action) {
      case 'toggleMute':
        snap = await this.toggleMute();
        break;
      case 'volumeStepDown2':
        snap = await this.stepMasterVolume(-2);
        break;
      case 'volumeStepDown1':
        snap = await this.stepMasterVolume(-1);
        break;
      case 'volumeStepUp1':
        snap = await this.stepMasterVolume(1);
        break;
      case 'volumeStepUp2':
        snap = await this.stepMasterVolume(2);
        break;
      case 'switchUsb':
        snap = await this.setInputSource('Usb');
        break;
      case 'switchBluetooth':
        snap = await this.setInputSource('Bluetooth');
        break;
      case 'toggleLedBlackout': {
        const nextBrightness =
          this.state.led.brightness > 0
            ? LED_DEFAULTS.BRIGHTNESS_MIN
            : LED_DEFAULTS.DEFAULT_BRIGHTNESS;
        const nextMode = nextBrightness === 0 ? 'stock' : this.state.led.mode;
        snap = await this.setLedState({
          ...this.state.led,
          mode: nextMode,
          brightness: nextBrightness,
          custom_rgb_enabled: nextMode === 'custom_rgb',
        });
        break;
      }
      case 'openTray':
        snap = await this.getStudioSnapshot();
        break;
    }
    this.automationState.status.lastHotkeyAction = action;
    this.emitAutomationState();
    return snap;
  }

  async evaluateForegroundApp(
    processName: string,
    _audioOutput?: string | null,
  ): Promise<AutomationStateDto> {
    await this.beforeRpcCall('evaluateForegroundApp');
    const trimmed = processName.trim();
    if (trimmed) {
      this.automationState.status.lastForegroundProcess = trimmed;
      const lower = trimmed.toLowerCase();
      const sorted = [...this.automationState.sceneRules].sort(
        (a, b) => (b.priority ?? 0) - (a.priority ?? 0),
      );
      const matched = sorted.find(
        (r) =>
          r.enabled &&
          r.processHint.trim().length > 0 &&
          lower.includes(r.processHint.trim().toLowerCase()),
      );
      if (matched && this.automationState.status.activeSceneRuleId !== matched.id) {
        if (
          this.state.capabilities.supports_hid_input_switch ||
          this.state.capabilities.supports_ble_gaia_f23
        ) {
          await this.setInputSource(matched.inputSource);
        }
        await this.setEqPreset(matched.eqPreset);
        if (
          this.state.capabilities.supports_hid_led_rgb ||
          this.state.capabilities.supports_ble_gaia_f31
        ) {
          await this.setBtGameMode(matched.btGameMode);
        }
        this.automationState.status.activeSceneRuleId = matched.id;
        this.automationState.status.lastTriggeredRuleId = matched.id;
        this.automationState.status.lastTriggeredAppName = matched.appName;
        this.automationState.status.lastTriggeredAt = new Date().toISOString();
      }
    }
    return this.emitAutomationState();
  }

  async getNotificationPermission(): Promise<NotificationPermission> {
    await this.beforeRpcCall('getNotificationPermission');
    return this.notificationPermission;
  }

  async requestNotificationPermission(): Promise<NotificationPermission> {
    await this.beforeRpcCall('requestNotificationPermission');
    if (this.notificationPermission === 'prompt') {
      this.notificationPermission = 'granted';
    }
    return this.notificationPermission;
  }

  async sendSystemNotification(
    req: SendSystemNotificationRequest,
  ): Promise<NotificationDispatchResultDto> {
    await this.beforeRpcCall('sendSystemNotification');
    const prefs = this.state.preferences.notifications;
    const permission = this.notificationPermission;

    if (req.category !== 'test') {
      if (!prefs.enabled) {
        return {
          sent: false,
          permission,
          skipReason: 'disabledByUser',
          errorMessage: null,
        };
      }
      if (!prefs.categories[req.category]) {
        return {
          sent: false,
          permission,
          skipReason: 'categoryDisabled',
          errorMessage: null,
        };
      }
    }

    const dedupeKey = req.dedupeKey?.trim() || null;
    if (
      req.category === 'careGreetings' &&
      dedupeKey &&
      prefs.lastGreetingNoticeKey === dedupeKey
    ) {
      return {
        sent: false,
        permission,
        skipReason: 'alreadyShownToday',
        errorMessage: null,
      };
    }

    if (
      req.category === 'trayHints' &&
      dedupeKey === 'tray-minimize-hint' &&
      prefs.trayMinimizeHintShown
    ) {
      return {
        sent: false,
        permission,
        skipReason: 'alreadyShownToday',
        errorMessage: null,
      };
    }

    const cooldownMs = req.cooldownMs ?? 0;
    const cooldownKey = dedupeKey ?? req.category;
    const now = Date.now();
    if (cooldownMs > 0) {
      const prev = this.notificationCooldowns.get(cooldownKey);
      if (prev !== undefined && now - prev < cooldownMs) {
        return {
          sent: false,
          permission,
          skipReason: 'cooldownSuppressed',
          errorMessage: null,
        };
      }
    }

    if (permission === 'unsupported') {
      return {
        sent: false,
        permission,
        skipReason: 'unsupported',
        errorMessage: null,
      };
    }
    if (permission !== 'granted') {
      return {
        sent: false,
        permission,
        skipReason: 'permissionDenied',
        errorMessage: null,
      };
    }

    if (this.notificationErrorOverride) {
      return {
        sent: false,
        permission,
        skipReason: 'pluginError',
        errorMessage: this.notificationErrorOverride,
      };
    }

    if (cooldownMs > 0) {
      this.notificationCooldowns.set(cooldownKey, now);
    }
    this.sentNotifications.push({ ...structuredClone(req), timestamp: now });

    if (req.category === 'careGreetings' && dedupeKey) {
      const updated = this.commit((snap) => {
        snap.preferences = {
          ...snap.preferences,
          notifications: {
            ...snap.preferences.notifications,
            categories: { ...snap.preferences.notifications.categories },
            lastGreetingNoticeKey: dedupeKey,
          },
        };
      });
      const outPrefs = structuredClone(updated.preferences);
      for (const listener of this.prefListeners) {
        listener(structuredClone(outPrefs));
      }
    }

    return {
      sent: true,
      permission,
      skipReason: null,
      errorMessage: null,
    };
  }

  async subscribeMascotAnchor(handler: (event: MascotAnchorEventDto) => void): Promise<() => void> {
    this.mascotAnchorListeners.add(handler);
    return () => {
      this.mascotAnchorListeners.delete(handler);
    };
  }

  async subscribeMascotCommand(
    handler: (event: MascotCommandEventDto) => void,
  ): Promise<() => void> {
    this.mascotCommandListeners.add(handler);
    return () => {
      this.mascotCommandListeners.delete(handler);
    };
  }

  async subscribeMascotState(handler: (state: MascotDesktopStateDto) => void): Promise<() => void> {
    this.mascotStateListeners.add(handler);
    return () => {
      this.mascotStateListeners.delete(handler);
    };
  }

  private emitMascotState(): MascotDesktopStateDto {
    const copy = { ...this.mascotState };
    for (const listener of this.mascotStateListeners) {
      listener(copy);
    }
    return copy;
  }

  async summonDesktopMascot(anchor?: MascotSpawnAnchorDto | null): Promise<MascotDesktopStateDto> {
    await this.beforeRpcCall('summonDesktopMascot');
    this.mascotState = {
      ...this.mascotState,
      active: true,
      ready: true,
      logicalX: anchor ? Math.round(anchor.slotX + anchor.slotWidth + 24) : 920,
      logicalY: anchor ? Math.round(anchor.slotY) : 460,
    };
    for (const listener of this.mascotCommandListeners) {
      listener({
        action: 'hop_out',
        targetLogicalX: this.mascotState.logicalX,
        targetLogicalY: this.mascotState.logicalY,
        reducedMotion: Boolean(anchor?.reducedMotion),
      });
    }
    return this.emitMascotState();
  }

  async recallDesktopMascot(): Promise<MascotDesktopStateDto> {
    await this.beforeRpcCall('recallDesktopMascot');
    this.mascotState = {
      ...this.mascotState,
      active: false,
      dockedToPopover: false,
      dockEdge: null,
    };
    for (const listener of this.mascotCommandListeners) {
      listener({ action: 'return_home' });
    }
    return this.emitMascotState();
  }

  async getDesktopMascotState(): Promise<MascotDesktopStateDto> {
    await this.beforeRpcCall('getDesktopMascotState');
    return { ...this.mascotState };
  }

  async setMascotHitRegions(_regions: MascotHitRectDto[]): Promise<void> {
    await this.beforeRpcCall('setMascotHitRegions');
  }

  async setMascotDragState(
    dragging: boolean,
    dropLogicalX?: number | null,
    dropLogicalY?: number | null,
  ): Promise<MascotDesktopStateDto> {
    await this.beforeRpcCall('setMascotDragState');
    if (!dragging && typeof dropLogicalX === 'number' && typeof dropLogicalY === 'number') {
      this.mascotState = {
        ...this.mascotState,
        logicalX: Math.round(dropLogicalX),
        logicalY: Math.round(dropLogicalY),
      };
    }
    return this.emitMascotState();
  }

  async moveDesktopMascot(logicalX: number, logicalY: number): Promise<void> {
    await this.beforeRpcCall('moveDesktopMascot');
    this.mascotState = {
      ...this.mascotState,
      logicalX: Math.round(logicalX),
      logicalY: Math.round(logicalY),
    };
  }

  async setMascotDockPreference(dockPopover: boolean): Promise<MascotDesktopStateDto> {
    await this.beforeRpcCall('setMascotDockPreference');
    this.mascotState = {
      ...this.mascotState,
      dockPopoverEnabled: Boolean(dockPopover),
      dockedToPopover: dockPopover ? this.mascotState.dockedToPopover : false,
      dockEdge: dockPopover ? this.mascotState.dockEdge : null,
    };
    return this.emitMascotState();
  }

  async notifyMascotReady(): Promise<MascotDesktopStateDto> {
    await this.beforeRpcCall('notifyMascotReady');
    this.mascotState = { ...this.mascotState, ready: true };
    return this.emitMascotState();
  }

  async toggleTrayPopoverWindow(): Promise<boolean> {
    await this.beforeRpcCall('toggleTrayPopoverWindow');
    this.mockPopoverVisible = !this.mockPopoverVisible;
    return this.mockPopoverVisible;
  }

  async getAiStatus(): Promise<AiStatusDto> {
    await this.beforeRpcCall('getAiStatus');
    return structuredClone(this.aiStatus);
  }

  async saveAiConfig(req: SaveAiConfigRequest): Promise<AiStatusDto> {
    await this.beforeRpcCall('saveAiConfig');
    if (req.timeoutMs < 2_000 || req.timeoutMs > 120_000) {
      throw makeError('INVALID_ARGS', `Invalid AI timeout: ${req.timeoutMs} ms`, {
        reason: 'ai_invalid_config',
        field: 'timeout_ms',
      });
    }
    const trimmedUrl = req.baseUrl.trim();
    if (trimmedUrl && !trimmedUrl.startsWith('http://') && !trimmedUrl.startsWith('https://')) {
      throw makeError('INVALID_ARGS', 'Base URL must start with http:// or https://', {
        reason: 'ai_invalid_config',
        field: 'base_url',
      });
    }
    if (req.clearApiKey) {
      this.aiApiKeyRaw = null;
    } else if (typeof req.apiKey === 'string' && req.apiKey.trim().length > 0) {
      this.aiApiKeyRaw = req.apiKey.trim();
    }

    const masked =
      this.aiApiKeyRaw === null
        ? null
        : this.aiApiKeyRaw.length <= 4
          ? '****'
          : `****${this.aiApiKeyRaw.slice(-4)}`;

    this.aiStatus = {
      ...this.aiStatus,
      enabled: req.enabled,
      providerKind: req.providerKind,
      baseUrl: trimmedUrl,
      model: req.model.trim(),
      timeoutMs: req.timeoutMs,
      enableMascotChat: req.enableMascotChat,
      enablePeqAssistant: req.enablePeqAssistant,
      enableDiagnostics: req.enableDiagnostics,
      hasApiKey: this.aiApiKeyRaw !== null,
      apiKeyMask: masked,
    };
    return structuredClone(this.aiStatus);
  }

  async testAiConnection(): Promise<AiConnectionTestResultDto> {
    await this.beforeRpcCall('testAiConnection');
    if (!this.aiStatus.enabled || this.aiStatus.providerKind === 'offline_rule') {
      return {
        ok: true,
        latencyMs: 0,
        modelEcho: 'mm3a-rule-v1',
        message: '本地确定性规则引擎就绪，离线模式无需网络连接。',
      };
    }
    if (!this.aiStatus.baseUrl) {
      throw makeError('INVALID_ARGS', 'Base URL is required for remote AI provider', {
        reason: 'ai_invalid_config',
        field: 'base_url',
      });
    }
    if (!this.aiStatus.model) {
      throw makeError('INVALID_ARGS', 'Model name is required for remote AI provider', {
        reason: 'ai_invalid_config',
        field: 'model',
      });
    }
    return {
      ok: true,
      latencyMs: 42,
      modelEcho: this.aiStatus.model,
      message: '预览模式模拟连通性校验通过。',
    };
  }

  async aiMascotInteract(req: AiMascotRequestDto): Promise<AiMascotReplyDto> {
    await this.beforeRpcCall('aiMascotInteract');
    if (!this.aiStatus.enableMascotChat) {
      throw makeError('INVALID_ARGS', 'Mascot chat capability is disabled', {
        reason: 'ai_capability_disabled',
        capability: 'mascot_chat',
      });
    }
    const en = req.context.locale.toLowerCase().startsWith('en');
    const isRemote = this.aiStatus.enabled && this.aiStatus.providerKind !== 'offline_rule';
    const text =
      req.interaction === 'pat'
        ? en
          ? 'Hehe, head pats received. Ready to shape your next curve whenever you are.'
          : '嗯哼，摸头收到啦。今天想听偏暖润还是偏通透一点的声音呢。'
        : en
          ? `Listening calmly on ${req.context.inputSource} with ${req.context.eqPreset} preset.`
          : `当前在 ${req.context.inputSource} 通道使用 ${req.context.eqPreset} 曲线，桌面监听状态稳定。`;
    return {
      text,
      mood: req.interaction === 'pat' ? 'playful' : 'calm',
      suggestedPose: req.interaction === 'pat' ? 'sparkle' : 'listen',
      source: isRemote ? 'remote_llm' : 'local_rule_fallback',
      fallbackReason: null,
    };
  }

  async aiSuggestPeq(req: AiPeqRequestDto): Promise<AiPeqSuggestionDto> {
    await this.beforeRpcCall('aiSuggestPeq');
    if (!this.aiStatus.enablePeqAssistant) {
      throw makeError('INVALID_ARGS', 'PEQ assistant capability is disabled', {
        reason: 'ai_capability_disabled',
        capability: 'peq_assistant',
      });
    }
    const prompt = req.prompt.trim();
    if (!prompt) {
      throw makeError('INVALID_ARGS', 'Prompt cannot be empty', {
        reason: 'ai_invalid_config',
        field: 'prompt',
      });
    }
    const en = req.context.locale.toLowerCase().startsWith('en');
    const lower = prompt.toLowerCase();
    const isRemote = this.aiStatus.enabled && this.aiStatus.providerKind !== 'offline_rule';

    const bands: AiPeqBandProposalDto[] = [
      {
        index: 0,
        freqHz: 65,
        q: 0.72,
        gainDb:
          lower.includes('影院') || lower.includes('cinema')
            ? 3.0
            : lower.includes('收敛') || lower.includes('tight')
              ? -1.5
              : 0.5,
        filterType: 'LowShelf',
        purpose: en ? 'Sub-bass' : '超低频',
      },
      {
        index: 1,
        freqHz: 130,
        q: 1.4,
        gainDb:
          lower.includes('收敛') || lower.includes('tight') || lower.includes('muddy') ? -2.0 : 0.0,
        filterType: 'Peaking',
        purpose: en ? 'Upper bass' : '低频厚度',
      },
      {
        index: 2,
        freqHz: 240,
        q: 1.6,
        gainDb: -1.8,
        filterType: 'Peaking',
        purpose: en ? 'Desk bounce' : '驻波清理',
      },
      {
        index: 3,
        freqHz: 520,
        q: 1.2,
        gainDb: lower.includes('暖') || lower.includes('warm') ? 1.0 : 0.0,
        filterType: 'Peaking',
        purpose: en ? 'Mid body' : '中频形体',
      },
      {
        index: 4,
        freqHz: 1500,
        q: 1.3,
        gainDb: lower.includes('人声') || lower.includes('vocal') ? 1.8 : 0.5,
        filterType: 'Peaking',
        purpose: en ? 'Vocal focus' : '人声结像',
      },
      {
        index: 5,
        freqHz: 3200,
        q: 1.5,
        gainDb: lower.includes('人声') || lower.includes('vocal') ? 2.2 : 0.8,
        filterType: 'Peaking',
        purpose: en ? 'Presence' : '清晰度',
      },
      {
        index: 6,
        freqHz: 6200,
        q: 2.2,
        gainDb:
          lower.includes('柔和') || lower.includes('smooth') || lower.includes('耐听')
            ? -2.2
            : -0.6,
        filterType: 'Peaking',
        purpose: en ? 'Sibilance' : '齿音柔化',
      },
      {
        index: 7,
        freqHz: 11000,
        q: 0.75,
        gainDb:
          lower.includes('空气') || lower.includes('airy') || lower.includes('通透')
            ? 2.2
            : lower.includes('柔和') || lower.includes('smooth')
              ? -1.4
              : 0.8,
        filterType: 'HighShelf',
        purpose: en ? 'Air' : '高频空气感',
      },
    ];

    const protocolBands: PeqBand[] = bands.map((b) => ({
      index: b.index,
      freq_hz: b.freqHz,
      q: b.q,
      gain_db: b.gainDb,
      filter_type: b.filterType,
    }));
    const safePreGain = Math.min(
      0,
      Math.floor(recommendedPreGainDb(protocolBands, AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ) * 10) / 10,
    );

    return {
      summary: en
        ? `Suggested 8-band profile for "${prompt.slice(0, 32)}"`
        : `8 段听感建议：${prompt.slice(0, 28)}`,
      rationale: en
        ? 'Balanced 8-band nearfield curve with automatic negative pre-gain headroom. Load into the workbench to preview before applying.'
        : '已围绕目标听感整理 8 段近场平衡曲线并自动计算负前置余量，建议先载入调音台对比频响后再手动写入设备。',
      bands,
      recommendedPreGainDb: Object.is(safePreGain, -0) ? 0 : safePreGain,
      source: isRemote ? 'remote_llm' : 'local_rule_fallback',
      fallbackReason: null,
    };
  }

  async aiDiagnoseIssue(req: AiDiagnosticRequestDto): Promise<AiDiagnosticAdviceDto> {
    await this.beforeRpcCall('aiDiagnoseIssue');
    if (!this.aiStatus.enableDiagnostics) {
      throw makeError('INVALID_ARGS', 'Diagnostics capability is disabled', {
        reason: 'ai_capability_disabled',
        capability: 'diagnostics',
      });
    }
    const en = req.context.locale.toLowerCase().startsWith('en');
    const isRemote = this.aiStatus.enabled && this.aiStatus.providerKind !== 'offline_rule';
    return {
      summary: en
        ? 'Read-only acoustic status check completed.'
        : '已根据当前只读设备状态整理排查建议。',
      steps: en
        ? [
            `Confirm the active input source (${req.context.inputSource}) matches your audio player.`,
            'Verify pre-gain remains at or below 0 dB when positive EQ boosts are active.',
          ]
        : [
            `确认当前输入通道（${req.context.inputSource}）与播放设备一致。`,
            '若启用了正向均衡增益，请保持前置余量不高于 0 dB 以避免削波。',
          ],
      source: isRemote ? 'remote_llm' : 'local_rule_fallback',
      fallbackReason: null,
    };
  }
}

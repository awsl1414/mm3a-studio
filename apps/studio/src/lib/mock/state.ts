import { AUDIO_DEFAULTS, BT_CODEC_CODES, FOT_CONSTANTS } from '../constants';
import {
  createMockCommunityPresets,
  createMockSnapshot,
  DEV_MOCK_I2C_REGISTERS,
} from '../defaults';
import {
  COMMUNITY_SCENARIO_ERROR,
  type DevScenarioId,
  HID_COLLISION_SCENARIO_ERROR,
  isDevScenarioId,
  type MockOtaPhase,
} from '../dev/scenarios';
import type {
  MascotNearHomeSlotEventDto,
  MascotTransitionPhaseEventDto,
} from '../mascot-pet-machine';
import { PLATFORM_CAPABILITY_MATRIX } from '../platform-registry';
import type {
  AiStatusDto,
  AutomationStateDto,
  CommandError,
  CommunityPresetRemoteDto,
  CommunitySessionDto,
  FirmwareTrack,
  I2cRegisterSnapshot,
  MascotAnchorEventDto,
  MascotCommandEventDto,
  MascotDesktopStateDto,
  NavSection,
  NotificationPermission,
  OtaExitBlockedEventDto,
  OtaStatusDto,
  PowerLifecycleStatusDto,
  SendSystemNotificationRequest,
  StereoVuTelemetry,
  StorageAiConversationDto,
  StorageAiMessageDto,
  StorageAssetBlobMetaDto,
  StorageChangedEventDto,
  StorageCommunityFavoriteEntryDto,
  StorageCustomTargetCurveDto,
  StorageKvEntryDto,
  StoragePeqProfileDto,
  StorageRoomMeasurementDto,
  StudioSnapshotDto,
  VisualPreferencesDto,
} from '../types';
import {
  COMMUNITY_ERROR_METHODS,
  createInitialAiStatus,
  createInitialAutomationState,
  createInitialCommunityComments,
  createInitialLinuxUsbPermission,
  createInitialMascotState,
  createInitialPowerStatus,
  DEV_BUS_CHANNEL_NAME,
  HID_COLLISION_METHODS,
} from './seeds';

export const clone = <T>(value: T): T => structuredClone(value);

export const makeError = (
  code: CommandError['code'],
  message: string,
  details?: Record<string, unknown>,
): CommandError => ({ code, message, recoverable: true, details });

export const emptyCommunitySession = (
  region: CommunitySessionDto['region'] = 'cn',
): CommunitySessionDto => ({
  signedIn: false,
  region,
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
});

/** 泛型事件订阅注册表，收敛 Mock 全部 `subscribe*` / `emit` 样板。 */
export class ListenerRegistry<T> {
  private readonly listeners = new Set<(payload: T) => void>();

  subscribe = async (handler: (payload: T) => void): Promise<() => void> => {
    this.listeners.add(handler);
    return () => {
      this.listeners.delete(handler);
    };
  };

  emit(payload: T, clonePayload = true): void {
    for (const listener of this.listeners) {
      listener(clonePayload ? clone(payload) : payload);
    }
  }
}

type DevBusMessage =
  | { senderId: string; kind: 'snapshot-updated'; payload: StudioSnapshotDto }
  | { senderId: string; kind: 'preferences-updated'; payload: VisualPreferencesDto }
  | { senderId: string; kind: 'navigate'; payload: NavSection };

function isDevBusMessage(value: unknown): value is DevBusMessage {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;
  const obj = value as Record<string, unknown>;
  return (
    typeof obj.senderId === 'string' &&
    (obj.kind === 'snapshot-updated' ||
      obj.kind === 'preferences-updated' ||
      obj.kind === 'navigate')
  );
}

export interface MockStudioTransportOptions {
  enableBroadcastChannel?: boolean;
  initialLatencyMs?: number;
  channelName?: string;
}

export const createOfflineStream = (): StudioSnapshotDto['stream'] => ({
  transport: 'OFFLINE',
  bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
  sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
  codecLabel: '',
  linkLabel: '35D8:012E',
});

export class MockContext {
  readonly instanceId = `mock-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
  state: StudioSnapshotDto;
  readonly snapshotBus = new ListenerRegistry<StudioSnapshotDto>();
  readonly vuBus = new ListenerRegistry<StereoVuTelemetry | null>();
  readonly prefBus = new ListenerRegistry<VisualPreferencesDto>();
  readonly navigateBus = new ListenerRegistry<NavSection>();
  readonly automationBus = new ListenerRegistry<AutomationStateDto>();
  readonly powerBus = new ListenerRegistry<PowerLifecycleStatusDto>();
  readonly otaExitBlockedBus = new ListenerRegistry<OtaExitBlockedEventDto>();
  readonly mascotStateBus = new ListenerRegistry<MascotDesktopStateDto>();
  readonly mascotAnchorBus = new ListenerRegistry<MascotAnchorEventDto>();
  readonly mascotCommandBus = new ListenerRegistry<MascotCommandEventDto>();
  readonly mascotTransitionPhaseBus = new ListenerRegistry<MascotTransitionPhaseEventDto>();
  readonly mascotNearHomeSlotBus = new ListenerRegistry<MascotNearHomeSlotEventDto>();
  readonly aiStatusBus = new ListenerRegistry<AiStatusDto>();
  readonly storageChangedBus = new ListenerRegistry<StorageChangedEventDto>();

  notificationPermission: NotificationPermission = 'granted';
  notificationErrorOverride: string | null = null;
  sentNotifications: Array<SendSystemNotificationRequest & { timestamp: number }> = [];
  notificationCooldowns = new Map<string, number>();

  storagePeqProfiles = new Map<string, StoragePeqProfileDto>();
  storageCustomTargets = new Map<string, StorageCustomTargetCurveDto>();
  storageRoomMeasurements = new Map<string, StorageRoomMeasurementDto>();
  storageCommunityFavorites = new Map<string, StorageCommunityFavoriteEntryDto>();
  storageAiConversations = new Map<string, StorageAiConversationDto>();
  storageAiMessages = new Map<string, StorageAiMessageDto[]>();
  storageKv = new Map<string, StorageKvEntryDto>();
  storageBlobs = new Map<string, { meta: StorageAssetBlobMetaDto; dataUrl: string }>();
  mockCacheBytes = 24_576;
  lastMaintenanceRanAtMs = Date.now();
  lastMaintenanceBytesFreed = 0;
  lastMaintenanceCacheFilesRemoved = 0;

  mascotState = createInitialMascotState();
  mockPopoverVisible = false;
  broadcastChannel: BroadcastChannel | null = null;
  simulatedLatencyMs = 0;
  injectedErrors: Array<{ method: string; error: CommandError }> = [];
  communityErrorMode = false;
  hidCollisionArmed = false;
  currentScenario: DevScenarioId | null = null;
  persistedMasterVolume: number | null = null;
  linuxUsbPermission = createInitialLinuxUsbPermission();
  linuxUsbAuthMode: 'authorize' | 'cancel' | 'pkexec_unavailable' = 'authorize';
  aiProfileSecrets = new Map<string, string>();
  aiStatus = createInitialAiStatus();
  lastFocusedTab: NavSection | null = null;
  powerStatus = createInitialPowerStatus();
  automationState = createInitialAutomationState();
  communitySession = emptyCommunitySession();
  communityPresets: CommunityPresetRemoteDto[] = createMockCommunityPresets();
  communityComments = createInitialCommunityComments();
  myPresetIds = new Set<string>();
  debugAgentArmed = false;
  registers = new Map<string, I2cRegisterSnapshot>(
    DEV_MOCK_I2C_REGISTERS.map((e) => [
      `${e.busAddress}:${e.pageHex ?? '0x00'}:${e.regHex}`,
      { ...e },
    ]),
  );

  constructor(initialTrack: FirmwareTrack = 'V2Full', options?: MockStudioTransportOptions) {
    this.state = createMockSnapshot(initialTrack);
    if (options?.initialLatencyMs !== undefined)
      this.setSimulatedLatencyMs(options.initialLatencyMs);
    const isTest = import.meta.env.MODE === 'test' || Boolean(import.meta.env.VITEST);
    if ((options?.enableBroadcastChannel ?? !isTest) && typeof BroadcastChannel !== 'undefined') {
      const channel = new BroadcastChannel(options?.channelName ?? DEV_BUS_CHANNEL_NAME);
      channel.onmessage = (event: MessageEvent<unknown>) => this.handleBus(event.data);
      this.broadcastChannel = channel;
    }
  }

  private handleBus(raw: unknown): void {
    if (!isDevBusMessage(raw) || raw.senderId === this.instanceId) return;
    if (raw.kind === 'snapshot-updated' && raw.payload.revision >= this.state.revision) {
      this.state = clone(raw.payload);
      this.snapshotBus.emit(this.state);
    } else if (raw.kind === 'preferences-updated') {
      this.state = { ...this.state, preferences: clone(raw.payload) };
      this.prefBus.emit(raw.payload);
    } else if (raw.kind === 'navigate') {
      this.navigateBus.emit(raw.payload, false);
    }
  }

  postBus(message: DevBusMessage): void {
    try {
      this.broadcastChannel?.postMessage(message);
    } catch {
      // BroadcastChannel 已关闭时静默忽略。
    }
  }

  dispose(): void {
    if (!this.broadcastChannel) return;
    this.broadcastChannel.onmessage = null;
    this.broadcastChannel.close();
    this.broadcastChannel = null;
  }

  async beforeRpcCall(method: string): Promise<void> {
    if (this.simulatedLatencyMs > 0)
      await new Promise((r) => setTimeout(r, this.simulatedLatencyMs));
    const idx = this.injectedErrors.findIndex((i) => i.method === method);
    const matchIdx = idx >= 0 ? idx : this.injectedErrors.findIndex((i) => i.method === '*');
    if (matchIdx >= 0) throw clone(this.injectedErrors.splice(matchIdx, 1)[0].error);
    if (this.communityErrorMode && COMMUNITY_ERROR_METHODS.has(method))
      throw clone(COMMUNITY_SCENARIO_ERROR);
    if (this.hidCollisionArmed && HID_COLLISION_METHODS.has(method)) {
      this.hidCollisionArmed = false;
      throw clone(HID_COLLISION_SCENARIO_ERROR);
    }
  }

  setSimulatedLatencyMs(ms: number): void {
    this.simulatedLatencyMs = Number.isFinite(ms) ? Math.max(0, Math.floor(ms)) : 0;
  }

  clearInjectedErrors(): void {
    this.injectedErrors = [];
    this.communityErrorMode = false;
    this.hidCollisionArmed = false;
  }

  commit(mutator: (snap: StudioSnapshotDto) => void): StudioSnapshotDto {
    mutator(this.state);
    this.state.revision += 1;
    const out = clone(this.state);
    this.snapshotBus.emit(out);
    this.postBus({ senderId: this.instanceId, kind: 'snapshot-updated', payload: clone(out) });
    return out;
  }

  emitPreferences(prefs: VisualPreferencesDto, broadcast = true): VisualPreferencesDto {
    const out = clone(prefs);
    this.prefBus.emit(out);
    if (broadcast)
      this.postBus({ senderId: this.instanceId, kind: 'preferences-updated', payload: clone(out) });
    return out;
  }
}

export function setDisconnectedState(ctx: MockContext, disconnected: boolean): StudioSnapshotDto {
  return ctx.commit((snap) => {
    snap.connected = !disconnected;
    if (disconnected) {
      snap.transportMode = 'disconnected';
      snap.stream = createOfflineStream();
      snap.vu = null;
      return;
    }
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
  });
}

export function buildOtaStatusForPhase(phase: MockOtaPhase): OtaStatusDto {
  const total = FOT_CONSTANTS.BLOCKS;
  const hold = FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS;
  const make = (
    blocksSent: number,
    holdRemainingMs = 0,
    lastError: string | null = null,
  ): OtaStatusDto => ({
    phase,
    blocksSent,
    totalBlocks: total,
    minPostCommitHoldMs: hold,
    holdRemainingMs,
    lastError,
  });
  if (phase === 'streaming') return make(Math.floor(total / 2));
  if (phase === 'post_commit_hold') return make(total, hold);
  if (phase === 'completed') return make(total);
  if (phase === 'failed')
    return make(412, 0, 'BLE FF15 OTA block 412 rejected (status=0x02, reason=ota_block_nack)');
  return make(0);
}

export function applyDevScenarioState(ctx: MockContext, scenarioId: string): StudioSnapshotDto {
  if (!isDevScenarioId(scenarioId)) {
    throw makeError('INVALID_ARGS', `Unknown dev scenario: ${scenarioId}`, {
      reason: 'unknown_dev_scenario',
      scenarioId,
    });
  }
  ctx.clearInjectedErrors();
  ctx.currentScenario = scenarioId;
  const savedPrefs = clone(ctx.state.preferences);
  const nextRev = ctx.state.revision + 1;
  ctx.linuxUsbPermission = createInitialLinuxUsbPermission();
  const base = (track: FirmwareTrack) => {
    const snap = createMockSnapshot(track);
    snap.preferences = savedPrefs;
    snap.revision = nextRev;
    return snap;
  };
  const offline = (snap: StudioSnapshotDto) => {
    snap.connected = false;
    snap.transportMode = 'disconnected';
    snap.canControlOffTimer = false;
    snap.firmwareVersion = '';
    snap.stream = createOfflineStream();
    snap.vu = null;
  };
  const bleOta = (snap: StudioSnapshotDto, phase: MockOtaPhase) => {
    snap.transportMode = 'ble_gaia';
    snap.canControlOffTimer = false;
    snap.inputSource = 'Bluetooth';
    snap.stream = {
      transport: 'BT',
      bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
      sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
      codecLabel: 'Sony LDAC 990 kbps',
      linkLabel: 'BLE GATT',
    };
    snap.ota = buildOtaStatusForPhase(phase);
  };
  const next = base(
    scenarioId === 'stock-125' || scenarioId === 'offline' || scenarioId === 'linux-udev-denied'
      ? 'Stock125'
      : scenarioId === 'v2-lite'
        ? 'V2Lite'
        : scenarioId === 'v2-debug'
          ? 'V2Debug'
          : 'V2Full',
  );
  if (scenarioId === 'offline') offline(next);
  else if (scenarioId === 'linux-udev-denied') {
    offline(next);
    next.platform = { ...PLATFORM_CAPABILITY_MATRIX.linux };
    ctx.linuxUsbPermission = {
      ...createInitialLinuxUsbPermission(),
      state: 'permission_denied',
      ruleInstalled: false,
      rulePath: null,
    };
  } else if (scenarioId === 'community-error') ctx.communityErrorMode = true;
  else if (scenarioId === 'ota-streaming') bleOta(next, 'streaming');
  else if (scenarioId === 'ota-post-commit-hold') bleOta(next, 'post_commit_hold');
  else if (scenarioId === 'ota-failed') bleOta(next, 'failed');
  else if (scenarioId === 'hid-collision') ctx.hidCollisionArmed = true;

  ctx.state = next;
  const out = clone(next);
  ctx.snapshotBus.emit(out);
  ctx.postBus({ senderId: ctx.instanceId, kind: 'snapshot-updated', payload: clone(out) });
  return out;
}

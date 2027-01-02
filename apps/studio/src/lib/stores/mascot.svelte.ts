import { MASCOT_LIMITS, MASCOT_PERSONA_IDS, MASCOT_SIZES } from '../constants';
import { isValidAvatarDataUrl } from '../mascot-avatar';
import {
  isMascotDepartureReason,
  isMascotReturnReason,
  type MascotDepartureReason,
  type MascotNearHomeSlotEventDto,
  type MascotReturnReason,
  type MascotTransitionPhase,
  type MascotTransitionPhaseEventDto,
} from '../mascot-pet-machine';
import {
  isTauriRuntime,
  MASCOT_NEAR_HOME_SLOT_EVENT_NAME,
  MASCOT_TRANSITION_PHASE_EVENT_NAME,
  normalizeCommandError,
  type StudioTransport,
} from '../transport';
import type {
  AvatarErrorCode,
  CommandError,
  MascotAnchorEventDto,
  MascotCommandEventDto,
  MascotConfig,
  MascotDesktopStateDto,
  MascotDockEdge,
  MascotHitRectDto,
  MascotPersonaId,
  MascotSize,
  MascotSpawnAnchorDto,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';
import type { LogsStore } from './logs.svelte';
import type { ThemeStore } from './theme.svelte';

type PersistedMascotConfig = Omit<MascotConfig, 'floatingCompanion' | 'floatingPosition'>;

export const MASCOT_CONFIG_KV_KEY = 'mascot.config';
export const MASCOT_STORY_KV_KEY = 'mascot.story';
export const MASCOT_TRANSITION_PHASE_EVENT = MASCOT_TRANSITION_PHASE_EVENT_NAME;
export const MASCOT_NEAR_HOME_SLOT_EVENT = MASCOT_NEAR_HOME_SLOT_EVENT_NAME;

const ASSISTANT_AVATAR_BLOB_ID = 'assistant-avatar';
const LANDED_NOTICE_DURATION_MS = 3_200;
const DOCKED_HOME_SETTLE_MS = 380;

function sliceCodePoints(input: string, maxLen: number): string {
  const chars = Array.from(input);
  return chars.length <= maxLen ? input : chars.slice(0, maxLen).join('');
}

export function isMascotPersonaId(raw: unknown): raw is MascotPersonaId {
  return typeof raw === 'string' && (MASCOT_PERSONA_IDS as readonly string[]).includes(raw);
}

export function isMascotSize(raw: unknown): raw is MascotSize {
  return typeof raw === 'string' && (MASCOT_SIZES as readonly string[]).includes(raw);
}

export function sanitizeMascotName(raw: unknown): string {
  if (typeof raw !== 'string') return '';
  const singleLine = raw.replace(/[\r\n]+/g, ' ').trim();
  return sliceCodePoints(singleLine, MASCOT_LIMITS.NAME_MAX_LEN);
}

export function sanitizeMascotGreeting(raw: unknown): string {
  if (typeof raw !== 'string') return '';
  const singleLine = raw.replace(/[\r\n]+/g, ' ').trim();
  return sliceCodePoints(singleLine, MASCOT_LIMITS.CUSTOM_GREETING_MAX_LEN);
}

export function clampFloatingOpacity(raw: unknown): number {
  if (typeof raw !== 'number' || !Number.isFinite(raw)) {
    return MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY;
  }
  const clamped = Math.max(
    MASCOT_LIMITS.FLOATING_OPACITY_MIN,
    Math.min(MASCOT_LIMITS.FLOATING_OPACITY_MAX, raw),
  );
  return Math.round(clamped * 100) / 100;
}

export function createDefaultMascotConfig(): PersistedMascotConfig {
  return {
    name: '',
    persona: 'mia',
    size: 'balanced',
    audioReactive: true,
    interactiveBubble: true,
    floatingOpacity: MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY,
    customGreeting: '',
    desktopRoaming: true,
    desktopDockPopover: true,
  };
}

export function createDefaultDesktopMascotState(): MascotDesktopStateDto {
  return {
    supported: true,
    active: false,
    ready: false,
    dockedToPopover: false,
    dockEdge: null,
    dockPopoverEnabled: true,
    isWayland: false,
    logicalX: null,
    logicalY: null,
  };
}

export interface MascotStoreOptions {
  themeStore?: ThemeStore;
  logs?: LogsStore;
}

export class MascotStore {
  name = $state<string>('');
  persona = $state<MascotPersonaId>('mia');
  size = $state<MascotSize>('balanced');
  audioReactive = $state<boolean>(true);
  interactiveBubble = $state<boolean>(true);
  floatingOpacity = $state<number>(MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY);
  customGreeting = $state<string>('');
  desktopRoaming = $state<boolean>(true);
  desktopDockPopover = $state<boolean>(true);

  /** 独立透明桌面桌宠窗口实时运行态（跨 main / mascot 窗口经由宿主事件同步）。 */
  desktopState = $state<MascotDesktopStateDto>(createDefaultDesktopMascotState());

  /** 离位/归位二次元剧情理由与三段式过渡阶段（跨主窗与桌宠窗同步）。 */
  departureReason = $state<MascotDepartureReason>('user_summon');
  returnReason = $state<MascotReturnReason>('user_recall');
  transitionPhase = $state<MascotTransitionPhase>('idle');
  nearHomeSlot = $state<boolean>(false);
  landedNoticeReason = $state<MascotReturnReason | null>(null);
  patrolInviteVisible = $state<boolean>(false);

  /** 瞬态互动状态（不落盘）。 */
  tapActive = $state<boolean>(false);
  tapCount = $state<number>(0);
  bubbleQuoteIndex = $state<number>(0);
  customizerOpen = $state<boolean>(false);
  lastError = $state<CommandError | null>(null);

  /** 独立实例化（无 ThemeStore 注入，如单测）时的本地头像与错误码状态。 */
  private standaloneAvatar = $state<string | null>(null);
  private standaloneAvatarError = $state<AvatarErrorCode | null>(null);
  private readonly themeStore: ThemeStore | null;
  private readonly logs: LogsStore | null;
  private transport: StudioTransport | null = null;
  private syncGeneration = 0;
  private transitionSeq = 0;
  private readonly kvReloadGate = new LatestRequestGate();
  private readonly avatarReloadGate = new LatestRequestGate();
  private unlistenState: (() => void) | null = null;
  private unlistenTransitionPhase: (() => void) | null = null;
  private unlistenNearHomeSlot: (() => void) | null = null;
  private unlistenStorageChanged: (() => void) | null = null;
  private tapTimer: ReturnType<typeof setTimeout> | null = null;
  private landedNoticeTimer: ReturnType<typeof setTimeout> | null = null;
  private phaseSettleTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(options: MascotStoreOptions = {}) {
    this.themeStore = options.themeStore ?? null;
    this.logs = options.logs ?? null;
  }

  private recordStorageError(action: string, err: unknown): void {
    const normalized = normalizeCommandError(err);
    this.lastError = normalized;
    this.logs?.push('WARN', 'MASCOT', `${action} failed: ${normalized.message}`);
  }

  get customAvatar(): string | null {
    return this.themeStore ? this.themeStore.customAssistantAvatar : this.standaloneAvatar;
  }

  get avatarErrorCode(): AvatarErrorCode | null {
    return this.themeStore ? this.themeStore.avatarErrorCode : this.standaloneAvatarError;
  }

  get pureMonitorMode(): boolean {
    return this.themeStore ? this.themeStore.pureMonitorMode : false;
  }

  get desktopActive(): boolean {
    return this.desktopState.active && !this.pureMonitorMode;
  }

  get desktopReady(): boolean {
    return this.desktopState.ready;
  }

  get desktopPetOpen(): boolean {
    return this.desktopActive;
  }

  get desktopDockedPopover(): boolean {
    return this.desktopState.dockedToPopover;
  }

  get desktopDockEdge(): MascotDockEdge | null {
    return this.desktopState.dockEdge;
  }

  toConfig(): PersistedMascotConfig {
    return {
      name: this.name,
      persona: this.persona,
      size: this.size,
      audioReactive: this.audioReactive,
      interactiveBubble: this.interactiveBubble,
      floatingOpacity: this.floatingOpacity,
      customGreeting: this.customGreeting,
      desktopRoaming: this.desktopRoaming,
      desktopDockPopover: this.desktopDockPopover,
    };
  }

  private persistConfig(): void {
    if (!this.transport?.storageSetKvEntry) return;
    void this.transport
      .storageSetKvEntry(MASCOT_CONFIG_KV_KEY, 'mascot', this.toConfig())
      .catch((err) => this.recordStorageError('persistConfig', err));
  }

  private persistStory(): void {
    if (!this.transport?.storageSetKvEntry) return;
    void this.transport
      .storageSetKvEntry(MASCOT_STORY_KV_KEY, 'mascot', {
        departureReason: this.departureReason,
        returnReason: this.returnReason,
      })
      .catch((err) => this.recordStorageError('persistStory', err));
  }

  private applyRawConfig(raw: unknown): void {
    const defaults = createDefaultMascotConfig();
    if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
      this.applyConfigObject(defaults);
      return;
    }
    const obj = raw as Record<string, unknown>;
    this.name = sanitizeMascotName(obj.name);
    this.persona = isMascotPersonaId(obj.persona) ? obj.persona : defaults.persona;
    this.size = isMascotSize(obj.size) ? obj.size : defaults.size;
    this.audioReactive =
      typeof obj.audioReactive === 'boolean' ? obj.audioReactive : defaults.audioReactive;
    this.interactiveBubble =
      typeof obj.interactiveBubble === 'boolean'
        ? obj.interactiveBubble
        : defaults.interactiveBubble;
    this.floatingOpacity = clampFloatingOpacity(obj.floatingOpacity);
    this.customGreeting = sanitizeMascotGreeting(obj.customGreeting);
    this.desktopRoaming = typeof obj.desktopRoaming === 'boolean' ? obj.desktopRoaming : true;
    this.desktopDockPopover =
      typeof obj.desktopDockPopover === 'boolean' ? obj.desktopDockPopover : true;
  }

  private applyRawStory(raw: unknown): void {
    if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return;
    const rec = raw as Record<string, unknown>;
    if (isMascotDepartureReason(rec.departureReason)) {
      this.departureReason = rec.departureReason;
    }
    if (isMascotReturnReason(rec.returnReason)) {
      this.returnReason = rec.returnReason;
    }
  }

  /** 从宿主 L2 SQLite (`mascot.*`) 与 L3 资产目录 (`assistant_avatar`) 拉取最新桌宠状态。 */
  async reloadFromStorage(scope: 'all' | 'kv' | 'avatar' = 'all'): Promise<void> {
    const transport = this.transport;
    if (!transport) return;
    const tasks: Promise<void>[] = [];
    if ((scope === 'all' || scope === 'kv') && transport.storageGetKvNamespace) {
      const ticket = this.kvReloadGate.next();
      tasks.push(
        transport
          .storageGetKvNamespace('mascot')
          .then((entries) => {
            if (!this.kvReloadGate.isLatest(ticket)) return;
            const cfgEntry = entries.find((e) => e.key === MASCOT_CONFIG_KV_KEY);
            if (cfgEntry) {
              this.applyRawConfig(cfgEntry.value);
            }
            const storyEntry = entries.find((e) => e.key === MASCOT_STORY_KV_KEY);
            if (storyEntry) {
              this.applyRawStory(storyEntry.value);
            }
          })
          .catch((err) => {
            if (this.kvReloadGate.isLatest(ticket)) {
              this.recordStorageError('reloadFromStorage(kv)', err);
            }
          })
          .finally(() => {
            this.kvReloadGate.settle(ticket);
          }),
      );
    }
    if ((scope === 'all' || scope === 'avatar') && transport.storageGetAssetBlobDataUrl) {
      const ticket = this.avatarReloadGate.next();
      tasks.push(
        transport
          .storageGetAssetBlobDataUrl('assistant_avatar')
          .then((dataUrl) => {
            if (!this.avatarReloadGate.isLatest(ticket)) return;
            const validAvatar = dataUrl && isValidAvatarDataUrl(dataUrl) ? dataUrl : null;
            if (this.themeStore) {
              this.themeStore.customAssistantAvatar = validAvatar;
            } else {
              this.standaloneAvatar = validAvatar;
            }
          })
          .catch((err) => {
            if (this.avatarReloadGate.isLatest(ticket)) {
              this.recordStorageError('reloadFromStorage(avatar)', err);
            }
          })
          .finally(() => {
            this.avatarReloadGate.settle(ticket);
          }),
      );
    }
    if (tasks.length > 0) {
      await Promise.all(tasks);
    }
  }

  private scheduleLandedHomeNotice(reason: MascotReturnReason): void {
    this.returnReason = reason;
    this.landedNoticeReason = reason;
    if (this.landedNoticeTimer) {
      clearTimeout(this.landedNoticeTimer);
    }
    this.landedNoticeTimer = setTimeout(() => {
      this.landedNoticeReason = null;
      this.landedNoticeTimer = null;
    }, LANDED_NOTICE_DURATION_MS);
  }

  private schedulePhaseIdleSettle(): void {
    if (this.phaseSettleTimer) {
      clearTimeout(this.phaseSettleTimer);
    }
    this.phaseSettleTimer = setTimeout(() => {
      if (this.transitionPhase === 'docked_home' || this.transitionPhase === 'landed') {
        this.transitionPhase = 'idle';
      }
      this.phaseSettleTimer = null;
    }, DOCKED_HOME_SETTLE_MS);
  }

  handleTransitionPhaseEvent(payload: MascotTransitionPhaseEventDto): void {
    if (payload.phase === 'flying_out') {
      if (isMascotDepartureReason(payload.reason)) {
        this.departureReason = payload.reason;
      }
      this.nearHomeSlot = false;
      this.landedNoticeReason = null;
      this.transitionPhase = 'flying_out';
      return;
    }

    if (payload.phase === 'landed') {
      this.transitionPhase = 'landed';
      this.schedulePhaseIdleSettle();
      return;
    }

    if (payload.phase === 'returning') {
      if (isMascotReturnReason(payload.reason)) {
        this.returnReason = payload.reason;
      }
      this.nearHomeSlot = false;
      this.transitionPhase = 'returning';
      return;
    }

    if (payload.phase === 'docked_home') {
      const reason = isMascotReturnReason(payload.reason) ? payload.reason : this.returnReason;
      this.nearHomeSlot = false;
      this.transitionPhase = 'docked_home';
      this.scheduleLandedHomeNotice(reason);
      this.schedulePhaseIdleSettle();
    }
  }

  handleNearHomeSlotEvent(payload: MascotNearHomeSlotEventDto): void {
    this.nearHomeSlot = Boolean(payload.near) && this.desktopActive;
  }

  dismissLandedNotice(): void {
    if (this.landedNoticeTimer) {
      clearTimeout(this.landedNoticeTimer);
      this.landedNoticeTimer = null;
    }
    this.landedNoticeReason = null;
  }

  setPatrolInviteVisible(visible: boolean): void {
    this.patrolInviteVisible = Boolean(visible) && !this.desktopActive && !this.pureMonitorMode;
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.syncGeneration;
    if (this.unlistenState) {
      this.unlistenState();
      this.unlistenState = null;
    }
    if (this.unlistenTransitionPhase) {
      this.unlistenTransitionPhase();
      this.unlistenTransitionPhase = null;
    }
    if (this.unlistenNearHomeSlot) {
      this.unlistenNearHomeSlot();
      this.unlistenNearHomeSlot = null;
    }
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
    this.transport = transport;

    const [unsubState, unsubStorage, unsubTransition, unsubNearSlot] = await Promise.all([
      transport.subscribeMascotState
        ? transport.subscribeMascotState((next) => {
            if (gen !== this.syncGeneration) return;
            this.syncDesktopStateFromHost(next);
          })
        : Promise.resolve(null),
      transport.subscribeStorageChanged
        ? transport.subscribeStorageChanged((event) => {
            if (gen !== this.syncGeneration) return;
            if (event.domain === 'all') {
              void this.reloadFromStorage('all');
            } else if (event.domain === 'kv_state' && event.namespace === 'mascot') {
              void this.reloadFromStorage('kv');
            } else if (event.domain === 'asset_blobs' && event.purpose === 'assistant_avatar') {
              void this.reloadFromStorage('avatar');
            }
          })
        : Promise.resolve(null),
      transport.subscribeMascotTransitionPhase
        ? transport.subscribeMascotTransitionPhase((payload) => {
            if (gen !== this.syncGeneration) return;
            this.handleTransitionPhaseEvent(payload);
          })
        : Promise.resolve(null),
      transport.subscribeMascotNearHomeSlot
        ? transport.subscribeMascotNearHomeSlot((payload) => {
            if (gen !== this.syncGeneration) return;
            this.handleNearHomeSlotEvent(payload);
          })
        : Promise.resolve(null),
    ]);

    if (gen !== this.syncGeneration) {
      unsubState?.();
      unsubStorage?.();
      unsubTransition?.();
      unsubNearSlot?.();
      return;
    }
    this.unlistenState = unsubState;
    this.unlistenStorageChanged = unsubStorage;
    this.unlistenTransitionPhase = unsubTransition;
    this.unlistenNearHomeSlot = unsubNearSlot;

    await Promise.all([
      this.reloadFromStorage('all'),
      transport.getDesktopMascotState
        ? transport
            .getDesktopMascotState()
            .then((current) => {
              if (gen !== this.syncGeneration) return;
              this.syncDesktopStateFromHost(current);
            })
            .catch((err) => {
              const normalized = normalizeCommandError(err);
              if (normalized.code !== 'UNSUPPORTED_CAPABILITY')
                this.recordStorageError('getDesktopMascotState', err);
            })
        : Promise.resolve(),
    ]);
  }

  syncDesktopStateFromHost(next: MascotDesktopStateDto): void {
    const wasActive = this.desktopState.active;
    this.desktopState = { ...next };
    if (!next.active) {
      this.nearHomeSlot = false;
      if (
        wasActive &&
        this.transitionPhase !== 'docked_home' &&
        this.transitionPhase !== 'returning'
      ) {
        this.transitionPhase = 'docked_home';
        this.scheduleLandedHomeNotice(this.returnReason);
        this.schedulePhaseIdleSettle();
      }
    } else {
      this.patrolInviteVisible = false;
    }
  }

  setDepartureReason(reason: MascotDepartureReason): void {
    if (!isMascotDepartureReason(reason)) return;
    this.departureReason = reason;
    this.persistStory();
  }

  setReturnReason(reason: MascotReturnReason): void {
    if (!isMascotReturnReason(reason)) return;
    this.returnReason = reason;
    this.persistStory();
  }

  async summonToDesktop(
    anchor?: MascotSpawnAnchorDto | null,
    options?: { reason?: MascotDepartureReason },
  ): Promise<MascotDesktopStateDto> {
    if (this.pureMonitorMode) {
      return this.desktopState;
    }
    const seq = ++this.transitionSeq;
    if (options?.reason && isMascotDepartureReason(options.reason)) {
      this.departureReason = options.reason;
      this.persistStory();
    }
    this.patrolInviteVisible = false;
    this.nearHomeSlot = false;
    this.landedNoticeReason = null;
    this.transitionPhase = 'flying_out';

    if (this.transport?.summonDesktopMascot) {
      try {
        const next = await this.transport.summonDesktopMascot(anchor ?? null);
        if (seq !== this.transitionSeq) {
          return this.desktopState;
        }
        this.syncDesktopStateFromHost(next);
        if (!isTauriRuntime()) {
          this.handleTransitionPhaseEvent({ phase: 'landed', reason: this.departureReason });
        }
        return next;
      } catch (err) {
        if (seq === this.transitionSeq && this.transitionPhase === 'flying_out') {
          this.transitionPhase = 'idle';
        }
        throw err;
      }
    }
    const fallback: MascotDesktopStateDto = {
      ...this.desktopState,
      active: true,
      ready: true,
    };
    this.syncDesktopStateFromHost(fallback);
    this.handleTransitionPhaseEvent({ phase: 'landed', reason: this.departureReason });
    return fallback;
  }

  async recallFromDesktop(options?: {
    reason?: MascotReturnReason;
  }): Promise<MascotDesktopStateDto> {
    const seq = ++this.transitionSeq;
    const reason = options?.reason ?? this.returnReason ?? 'user_recall';
    this.returnReason = reason;
    this.persistStory();
    this.nearHomeSlot = false;
    this.transitionPhase = 'returning';

    if (this.transport?.recallDesktopMascot) {
      try {
        const next = await this.transport.recallDesktopMascot();
        if (seq !== this.transitionSeq) {
          return this.desktopState;
        }
        this.syncDesktopStateFromHost(next);
        if (!isTauriRuntime()) {
          this.handleTransitionPhaseEvent({ phase: 'docked_home', reason });
        }
        return next;
      } catch (err) {
        if (seq === this.transitionSeq && this.transitionPhase === 'returning') {
          this.transitionPhase = 'idle';
        }
        throw err;
      }
    }
    const fallback: MascotDesktopStateDto = {
      ...this.desktopState,
      active: false,
      dockedToPopover: false,
      dockEdge: null,
    };
    this.syncDesktopStateFromHost(fallback);
    this.handleTransitionPhaseEvent({ phase: 'docked_home', reason });
    return fallback;
  }

  releaseToDesktop(
    reason: MascotDepartureReason = 'user_summon',
    anchor?: MascotSpawnAnchorDto | null,
  ): Promise<MascotDesktopStateDto> {
    return this.summonToDesktop(anchor ?? null, { reason });
  }

  recallToSidebar(reason: MascotReturnReason = 'user_recall'): Promise<MascotDesktopStateDto> {
    return this.recallFromDesktop({ reason });
  }

  async setDesktopDockPopover(enabled: boolean): Promise<void> {
    this.desktopDockPopover = Boolean(enabled);
    this.persistConfig();
    if (this.transport?.setMascotDockPreference) {
      try {
        const next = await this.transport.setMascotDockPreference(this.desktopDockPopover);
        this.syncDesktopStateFromHost(next);
      } catch {
        // 保持本地偏好并在下次同步时对齐。
      }
    }
  }

  setDesktopRoaming(enabled: boolean): void {
    this.desktopRoaming = Boolean(enabled);
    this.persistConfig();
  }

  toggleDesktopRoaming(): void {
    this.setDesktopRoaming(!this.desktopRoaming);
  }

  /** 供桌宠独立窗口控制器订阅宿主事件，无需视图层穿透获取底层 transport。 */
  subscribePetHostEvents(handlers: {
    onAnchor?: (event: MascotAnchorEventDto) => void;
    onCommand?: (event: MascotCommandEventDto) => void;
    onTransitionPhase?: (event: MascotTransitionPhaseEventDto) => void;
    onNearHomeSlot?: (event: MascotNearHomeSlotEventDto) => void;
  }): Promise<() => void> {
    const transport = this.transport;
    if (!transport) {
      return Promise.resolve(() => undefined);
    }
    return Promise.all([
      handlers.onAnchor && transport.subscribeMascotAnchor
        ? transport.subscribeMascotAnchor(handlers.onAnchor)
        : Promise.resolve(null),
      handlers.onCommand && transport.subscribeMascotCommand
        ? transport.subscribeMascotCommand(handlers.onCommand)
        : Promise.resolve(null),
      handlers.onTransitionPhase && transport.subscribeMascotTransitionPhase
        ? transport.subscribeMascotTransitionPhase(handlers.onTransitionPhase)
        : Promise.resolve(null),
      handlers.onNearHomeSlot && transport.subscribeMascotNearHomeSlot
        ? transport.subscribeMascotNearHomeSlot(handlers.onNearHomeSlot)
        : Promise.resolve(null),
    ]).then((unsubs) => () => {
      for (const unsub of unsubs) {
        unsub?.();
      }
    });
  }

  setHitRegions(regions: MascotHitRectDto[]): Promise<void> {
    return this.transport?.setMascotHitRegions
      ? this.transport.setMascotHitRegions(regions)
      : Promise.resolve();
  }

  moveDesktop(logicalX: number, logicalY: number): Promise<void> {
    return this.transport?.moveDesktopMascot
      ? this.transport.moveDesktopMascot(logicalX, logicalY)
      : Promise.resolve();
  }

  async setDragState(
    dragging: boolean,
    dropLogicalX?: number | null,
    dropLogicalY?: number | null,
  ): Promise<MascotDesktopStateDto | null> {
    if (!this.transport?.setMascotDragState) return null;
    const settled = await this.transport.setMascotDragState(dragging, dropLogicalX, dropLogicalY);
    this.syncDesktopStateFromHost(settled);
    return settled;
  }

  async notifyPetWindowReady(): Promise<MascotDesktopStateDto | null> {
    if (!this.transport?.notifyMascotReady) return null;
    const hostState = await this.transport.notifyMascotReady();
    this.syncDesktopStateFromHost(hostState);
    return hostState;
  }

  toggleTrayPopoverWindow(): Promise<boolean> {
    return this.transport?.toggleTrayPopoverWindow
      ? this.transport.toggleTrayPopoverWindow()
      : Promise.resolve(false);
  }

  openMainWindow(): Promise<void> {
    return this.transport ? this.transport.openMainWindow() : Promise.resolve();
  }

  private applyConfigObject(cfg: PersistedMascotConfig): void {
    this.name = cfg.name;
    this.persona = cfg.persona;
    this.size = cfg.size;
    this.audioReactive = cfg.audioReactive;
    this.interactiveBubble = cfg.interactiveBubble;
    this.floatingOpacity = cfg.floatingOpacity;
    this.customGreeting = cfg.customGreeting;
    this.desktopRoaming = cfg.desktopRoaming ?? true;
    this.desktopDockPopover = cfg.desktopDockPopover ?? true;
  }

  setName(raw: string): void {
    this.name = sanitizeMascotName(raw);
    this.persistConfig();
  }

  setPersona(persona: MascotPersonaId): void {
    if (!isMascotPersonaId(persona)) return;
    this.persona = persona;
    this.persistConfig();
  }

  setSize(size: MascotSize): void {
    if (!isMascotSize(size)) return;
    this.size = size;
    this.persistConfig();
  }

  setAudioReactive(enabled: boolean): void {
    this.audioReactive = Boolean(enabled);
    this.persistConfig();
  }

  setInteractiveBubble(enabled: boolean): void {
    this.interactiveBubble = Boolean(enabled);
    this.persistConfig();
  }

  setFloatingOpacity(opacity: number): void {
    this.floatingOpacity = clampFloatingOpacity(opacity);
    this.persistConfig();
  }

  setCustomGreeting(raw: string): void {
    this.customGreeting = sanitizeMascotGreeting(raw);
    this.persistConfig();
  }

  setPureMonitorMode(enabled: boolean): void {
    this.themeStore?.setPureMonitorMode(enabled);
    if (enabled) {
      this.patrolInviteVisible = false;
      this.nearHomeSlot = false;
      if (this.desktopState.active) {
        this.returnReason = 'pure_monitor';
        this.persistStory();
        this.desktopState = {
          ...this.desktopState,
          active: false,
          dockedToPopover: false,
          dockEdge: null,
        };
        void this.recallFromDesktop({ reason: 'pure_monitor' }).catch((err) =>
          this.recordStorageError('recallPureMonitor', err),
        );
      }
    }
  }

  togglePureMonitorMode(): void {
    this.setPureMonitorMode(!this.pureMonitorMode);
  }

  setCustomAvatar(dataUrl: string | null): boolean {
    if (this.themeStore) {
      return this.themeStore.setCustomAssistantAvatar(dataUrl);
    }
    this.standaloneAvatarError = null;
    if (dataUrl !== null && !isValidAvatarDataUrl(dataUrl)) {
      this.standaloneAvatarError = 'invalid_data_url';
      return false;
    }
    this.standaloneAvatar = dataUrl;
    if (dataUrl === null) {
      if (this.transport?.storageDeleteAssetBlob) {
        void this.transport
          .storageDeleteAssetBlob('assistant_avatar', null)
          .catch((err) => this.recordStorageError('deleteAssistantAvatar', err));
      }
    } else if (this.transport?.storagePutAssetBlob) {
      void this.transport
        .storagePutAssetBlob(ASSISTANT_AVATAR_BLOB_ID, 'assistant_avatar', dataUrl)
        .catch((err) => {
          this.standaloneAvatarError = 'storage_write_failed';
          this.recordStorageError('putAssistantAvatar', err);
        });
    }
    return true;
  }

  setAvatarErrorCode(code: AvatarErrorCode | null): void {
    if (this.themeStore) {
      this.themeStore.setAvatarErrorCode(code);
    } else {
      this.standaloneAvatarError = code;
    }
  }

  resetDefaults(options?: { includeAvatar?: boolean }): void {
    this.applyConfigObject(createDefaultMascotConfig());
    this.persistConfig();
    if (options?.includeAvatar) {
      this.setCustomAvatar(null);
    }
  }

  triggerTapReaction(): void {
    this.tapCount += 1;
    this.tapActive = true;
    if (this.tapTimer) {
      clearTimeout(this.tapTimer);
    }
    this.tapTimer = setTimeout(() => {
      this.tapActive = false;
      this.tapTimer = null;
    }, MASCOT_LIMITS.TAP_REACTION_MS);
  }

  cycleBubbleQuote(totalQuotes: number): void {
    const safeTotal = Math.max(1, totalQuotes);
    this.bubbleQuoteIndex = (this.bubbleQuoteIndex + 1) % safeTotal;
  }

  openCustomizer(): void {
    this.customizerOpen = true;
  }

  closeCustomizer(): void {
    this.customizerOpen = false;
  }

  setCustomizerOpen(open: boolean): void {
    this.customizerOpen = open;
  }

  destroy(): void {
    this.syncGeneration += 1;
    this.transitionSeq += 1;
    this.kvReloadGate.invalidate();
    this.avatarReloadGate.invalidate();
    if (this.tapTimer) clearTimeout(this.tapTimer);
    if (this.landedNoticeTimer) clearTimeout(this.landedNoticeTimer);
    if (this.phaseSettleTimer) clearTimeout(this.phaseSettleTimer);
    this.tapTimer = null;
    this.landedNoticeTimer = null;
    this.phaseSettleTimer = null;
    this.unlistenState?.();
    this.unlistenTransitionPhase?.();
    this.unlistenNearHomeSlot?.();
    this.unlistenStorageChanged?.();
    this.unlistenState = null;
    this.unlistenTransitionPhase = null;
    this.unlistenNearHomeSlot = null;
    this.unlistenStorageChanged = null;
    this.transport = null;
    this.tapActive = false;
    this.nearHomeSlot = false;
    this.landedNoticeReason = null;
    this.patrolInviteVisible = false;
  }
}

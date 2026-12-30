import { VU_METER_CONFIG } from '../constants';
import {
  type MascotDepartureReason,
  PET_MACHINE_CONSTANTS,
  resolveDepartureReason,
  resolveReturnReason,
} from '../mascot-pet-machine';
import type { AiStore } from '../stores/ai.svelte';
import { buildAcousticContextFromSnapshot } from '../stores/ai.svelte';
import type { AmbientStore } from '../stores/ambient.svelte';
import type { DeviceStore } from '../stores/device.svelte';
import type { MascotStore } from '../stores/mascot.svelte';
import { motionStore } from '../stores/motion.svelte';
import type { OtaStore } from '../stores/ota.svelte';
import type { ThemeStore } from '../stores/theme.svelte';
import type { MascotExpression, StudioLocale } from '../types';

export const ASSISTANT_EQ_BAR_WEIGHTS = [0.48, 0.78, 1.0, 0.86, 0.68, 0.92, 0.54] as const;
const STEP_OUT_ANIMATION_MS = 250;
const LAND_BOUNCE_MS = 340;
const SLOT_TICK_MS = 160;

export interface AssistantSlotControllerDeps {
  readonly deviceStore: DeviceStore;
  readonly mascotStore: MascotStore;
  readonly themeStore: ThemeStore;
  readonly ambientStore: AmbientStore;
  readonly otaStore: OtaStore;
  readonly aiStore: AiStore;
  readonly getLocale: () => StudioLocale;
}

/**
 * 侧栏米娅声学助手槽控制器（Svelte 5 Runes）：
 * 封装 AI 互动气泡请求去重、离位/归位物理动画状态机、驻留巡逻邀约计时器、
 * 实时 VU 声波律动与指针凝视坐标计算（缓存立绘矩形避免 pointermove 强制回流）。
 */
export class AssistantSlotController {
  bubbleOpen = $state(false);
  aiBubbleOverride = $state<string | null>(null);
  portraitHovered = $state(false);
  steppingOut = $state(false);
  landingBounce = $state(false);
  slotIdleMs = $state(0);
  liveVuLevel = $state(0);
  wavePhase = $state(0);
  reducedMotion = $derived(motionStore.effectiveSpec.indicatorStrategy === 'instant');
  gazeX = $state(0);
  gazeY = $state(0);

  private readonly deps: AssistantSlotControllerDeps;
  private slotRoot: HTMLElement | null = null;
  private portraitRectCache: { left: number; top: number; width: number; height: number } | null =
    null;
  private aiBubbleGen = 0;
  private recentAiBubbleLines: string[] = [];
  private stepOutTimer: ReturnType<typeof setTimeout> | null = null;
  private landBounceTimer: ReturnType<typeof setTimeout> | null = null;
  private prevOutOnDesktop = false;

  constructor(deps: AssistantSlotControllerDeps) {
    this.deps = deps;
  }

  canUseDesktopPet = $derived.by(
    () => !this.deps.deviceStore.platform.isMobile && this.deps.mascotStore.desktopState.supported,
  );

  isOutOnDesktop = $derived.by(() => this.canUseDesktopPet && this.deps.mascotStore.desktopActive);
  nearHomeSlot = $derived.by(() => this.isOutOnDesktop && this.deps.mascotStore.nearHomeSlot);

  expression = $derived.by<MascotExpression>(() =>
    this.deps.deviceStore.resolveMascotExpression({
      theme: this.deps.themeStore.theme,
      otaPhase: this.deps.otaStore.otaProgress.phase,
      vuLevel: this.liveVuLevel,
      audioReactive: this.deps.mascotStore.audioReactive,
      tapped: this.deps.mascotStore.tapActive,
    }),
  );

  eqBarHeights = $derived.by(() =>
    ASSISTANT_EQ_BAR_WEIGHTS.map((weight, idx) => {
      if (
        !this.deps.mascotStore.audioReactive ||
        !this.deps.deviceStore.isOnline ||
        this.deps.deviceStore.snapshot.muted
      ) {
        return 18;
      }
      if (this.liveVuLevel <= 0.02) {
        return 20;
      }
      const ripple = this.reducedMotion ? 1 : 0.72 + Math.sin(this.wavePhase + idx * 0.95) * 0.28;
      return Math.round(Math.max(20, Math.min(100, this.liveVuLevel * weight * ripple * 100)));
    }),
  );

  attachSlotRoot(el: HTMLElement | null): void {
    this.slotRoot = el;
  }

  syncVuFromSnapshot(): void {
    const snap = this.deps.deviceStore.snapshot;
    if (
      !snap.connected ||
      snap.muted ||
      snap.masterVolume === 0 ||
      !this.deps.mascotStore.audioReactive ||
      this.deps.themeStore.pureMonitorMode
    ) {
      this.liveVuLevel = 0;
      return;
    }
    if (snap.vu) {
      const raw = Math.max(snap.vu.left_peak, snap.vu.right_peak, snap.vu.average_peak);
      this.liveVuLevel = Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
    } else if (!this.deps.deviceStore.isPreviewMode) {
      this.liveVuLevel = 0;
    }
  }

  syncBubbleAvailability(): void {
    if (
      this.deps.themeStore.pureMonitorMode ||
      !this.deps.mascotStore.interactiveBubble ||
      this.isOutOnDesktop
    ) {
      this.bubbleOpen = false;
      this.aiBubbleOverride = null;
    }
  }

  syncLandingTransition(): void {
    const outNow = this.isOutOnDesktop;
    const phase = this.deps.mascotStore.transitionPhase;
    if ((this.prevOutOnDesktop && !outNow) || (!outNow && phase === 'docked_home')) {
      if (!this.reducedMotion && !this.deps.themeStore.pureMonitorMode) {
        this.landingBounce = true;
        if (this.landBounceTimer) clearTimeout(this.landBounceTimer);
        this.landBounceTimer = setTimeout(() => {
          this.landingBounce = false;
          this.landBounceTimer = null;
        }, LAND_BOUNCE_MS);
      }
      this.slotIdleMs = 0;
    }
    this.prevOutOnDesktop = outNow;
  }

  mount(): () => void {
    const handleDocumentPointerDown = (event: PointerEvent) => {
      if (!this.bubbleOpen || !this.slotRoot) return;
      const target = event.target as Node | null;
      if (target && !this.slotRoot.contains(target)) {
        this.bubbleOpen = false;
      }
    };

    const handleKeydown = (event: KeyboardEvent) => {
      if (this.bubbleOpen && event.key === 'Escape') {
        this.bubbleOpen = false;
      }
    };

    if (typeof document !== 'undefined') {
      document.addEventListener('pointerdown', handleDocumentPointerDown);
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('keydown', handleKeydown);
    }

    const timer = setInterval(() => {
      this.tickSlotTimers();
    }, SLOT_TICK_MS);

    return () => {
      if (typeof document !== 'undefined') {
        document.removeEventListener('pointerdown', handleDocumentPointerDown);
      }
      if (typeof window !== 'undefined') {
        window.removeEventListener('keydown', handleKeydown);
      }
      clearInterval(timer);
      this.clearTimers();
    };
  }

  private clearTimers(): void {
    if (this.stepOutTimer) {
      clearTimeout(this.stepOutTimer);
      this.stepOutTimer = null;
    }
    if (this.landBounceTimer) {
      clearTimeout(this.landBounceTimer);
      this.landBounceTimer = null;
    }
  }

  private tickSlotTimers(): void {
    const { themeStore, mascotStore, deviceStore } = this.deps;
    if (!themeStore.pureMonitorMode && !this.isOutOnDesktop && this.canUseDesktopPet) {
      this.slotIdleMs += SLOT_TICK_MS;
      if (
        this.slotIdleMs >= PET_MACHINE_CONSTANTS.CURIOUS_PATROL_IDLE_MS &&
        !mascotStore.patrolInviteVisible &&
        deviceStore.isOnline
      ) {
        mascotStore.setPatrolInviteVisible(true);
      }
    } else {
      this.slotIdleMs = 0;
    }

    if (themeStore.pureMonitorMode || !mascotStore.audioReactive || this.reducedMotion) {
      return;
    }
    const snap = deviceStore.snapshot;
    if (!snap.connected || snap.muted || snap.masterVolume === 0) {
      return;
    }
    this.wavePhase += 0.55;
    if (deviceStore.isPreviewMode && !snap.vu) {
      const volScale = 0.24 + (snap.masterVolume / Math.max(1, snap.masterVolumeMax)) * 0.66;
      this.liveVuLevel = Math.max(
        0,
        Math.min(1, (0.46 + Math.sin(this.wavePhase * 0.65) * 0.26) * volScale),
      );
    }
  }

  private buildSpawnAnchor() {
    if (!this.slotRoot) return null;
    const rect = this.slotRoot.getBoundingClientRect();
    return {
      slotX: rect.left,
      slotY: rect.top,
      slotWidth: rect.width,
      slotHeight: rect.height,
      reducedMotion: this.reducedMotion,
    };
  }

  private resolveCurrentDepartureReason(
    explicit?: MascotDepartureReason | null,
  ): MascotDepartureReason {
    const { ambientStore, themeStore, deviceStore, mascotStore, otaStore } = this.deps;
    const ambientActive =
      ambientStore.effect !== 'off' ||
      themeStore.theme === 'sakura-sky' ||
      themeStore.theme === 'vdsf-overdrive';
    return resolveDepartureReason(
      {
        connected: deviceStore.snapshot.connected,
        muted: deviceStore.snapshot.muted,
        vuLevel: this.liveVuLevel,
        audioReactive: mascotStore.audioReactive,
        activeSection: deviceStore.activeSection,
        otaPhase: otaStore.otaProgress.phase,
        popoverVisible: mascotStore.desktopDockedPopover,
        pureMonitorMode: themeStore.pureMonitorMode,
        ambientActive,
        idleElapsedMs: this.slotIdleMs,
        now: new Date(),
      },
      explicit,
    );
  }

  stepOutToDesktop(explicitReason?: MascotDepartureReason): void {
    const { mascotStore, themeStore } = this.deps;
    if (!this.canUseDesktopPet || this.steppingOut || themeStore.pureMonitorMode) return;
    this.bubbleOpen = false;
    this.portraitHovered = false;
    mascotStore.dismissLandedNotice();
    const anchor = this.buildSpawnAnchor();
    const reason = this.resolveCurrentDepartureReason(explicitReason);
    mascotStore.setDepartureReason(reason);
    this.slotIdleMs = 0;

    if (this.reducedMotion) {
      void mascotStore.summonToDesktop(anchor, { reason });
      return;
    }

    this.steppingOut = true;
    if (this.stepOutTimer) clearTimeout(this.stepOutTimer);
    this.stepOutTimer = setTimeout(() => {
      this.steppingOut = false;
      this.stepOutTimer = null;
      void mascotStore.summonToDesktop(anchor, { reason });
    }, STEP_OUT_ANIMATION_MS);
  }

  recallFromDesktop(): void {
    const { deviceStore, mascotStore, otaStore, themeStore } = this.deps;
    const reason = resolveReturnReason({
      connected: deviceStore.snapshot.connected,
      muted: deviceStore.snapshot.muted,
      vuLevel: this.liveVuLevel,
      audioReactive: mascotStore.audioReactive,
      activeSection: deviceStore.activeSection,
      otaPhase: otaStore.otaProgress.phase,
      pureMonitorMode: themeStore.pureMonitorMode,
      now: new Date(),
    });
    void mascotStore.recallFromDesktop({ reason });
  }

  async fetchAiBubbleLine(): Promise<void> {
    const { aiStore, deviceStore } = this.deps;
    if (!aiStore.status.enableMascotChat || !aiStore.hasTransport) return;
    const gen = ++this.aiBubbleGen;
    try {
      const reply = await aiStore.interactMascot({
        interaction: 'pat',
        userMessage: null,
        recentLines: this.recentAiBubbleLines.slice(-5),
        context: buildAcousticContextFromSnapshot(deviceStore.snapshot, this.deps.getLocale()),
        allowFallback: true,
      });
      if (gen !== this.aiBubbleGen || !this.bubbleOpen || !reply || !reply.text.trim()) return;
      const text = reply.text.trim();
      this.recentAiBubbleLines = [...this.recentAiBubbleLines.slice(-4), text];
      this.aiBubbleOverride = text;
    } catch {
      // 禁用、离线或超时时保持本地确定性台词，不阻塞互动气泡
    }
  }

  handlePortraitClick(bubblePoolLength: number): void {
    const { mascotStore } = this.deps;
    if (this.canUseDesktopPet && !this.isOutOnDesktop) {
      const explicit = mascotStore.patrolInviteVisible ? 'curious_patrol' : undefined;
      this.stepOutToDesktop(explicit);
      return;
    }
    mascotStore.triggerTapReaction();
    if (mascotStore.interactiveBubble) {
      this.aiBubbleOverride = null;
      mascotStore.cycleBubbleQuote(bubblePoolLength);
      this.bubbleOpen = true;
      void this.fetchAiBubbleLine();
    }
  }

  handleNextNote(bubblePoolLength: number): void {
    this.deps.mascotStore.triggerTapReaction();
    this.aiBubbleOverride = null;
    this.deps.mascotStore.cycleBubbleQuote(bubblePoolLength);
    void this.fetchAiBubbleLine();
  }

  handlePortraitPointerEnter(target: HTMLElement | null): void {
    this.portraitHovered = true;
    if (target) {
      const rect = target.getBoundingClientRect();
      this.portraitRectCache =
        rect.width > 0 && rect.height > 0
          ? { left: rect.left, top: rect.top, width: rect.width, height: rect.height }
          : null;
    }
  }

  handlePortraitPointerMove(event: PointerEvent): void {
    if (this.reducedMotion) return;
    let rect = this.portraitRectCache;
    if (!rect) {
      const target = event.currentTarget as HTMLElement | null;
      if (!target) return;
      const domRect = target.getBoundingClientRect();
      if (domRect.width <= 0 || domRect.height <= 0) return;
      rect = {
        left: domRect.left,
        top: domRect.top,
        width: domRect.width,
        height: domRect.height,
      };
      this.portraitRectCache = rect;
    }
    const nx = ((event.clientX - rect.left) / rect.width - 0.5) * 2;
    const ny = ((event.clientY - rect.top) / rect.height - 0.5) * 2;
    this.gazeX = nx * 1.9;
    this.gazeY = ny * 1.3;
  }

  handlePortraitPointerLeave(): void {
    this.portraitHovered = false;
    this.portraitRectCache = null;
    this.gazeX = 0;
    this.gazeY = 0;
  }

  togglePureMonitorMode(): void {
    if (!this.deps.themeStore.pureMonitorMode && this.isOutOnDesktop) {
      this.deps.mascotStore.setReturnReason('pure_monitor');
    }
    this.deps.themeStore.togglePureMonitorMode();
  }

  switchQuickSection(): void {
    this.deps.deviceStore.activeSection =
      this.deps.deviceStore.activeSection === 'eq_community' ? 'console' : 'eq_community';
    this.bubbleOpen = false;
  }
}

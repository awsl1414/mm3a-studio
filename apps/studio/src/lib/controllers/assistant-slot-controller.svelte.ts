import { VU_METER_CONFIG } from '../constants';
import type { Messages } from '../i18n';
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
export const MAIN_EQ_WIDTH_PX = 46;
export const MAIN_EQ_HEIGHT_PX = 10;
export const OUT_EQ_WIDTH_PX = 30;
export const OUT_EQ_HEIGHT_PX = 8;

export interface MiniEqPalette {
  cyan: string;
  rose: string;
  muted: string;
  border: string;
}

const DEFAULT_MINI_EQ_PALETTE: MiniEqPalette = {
  cyan: '#38bdf8',
  rose: '#f472a3',
  muted: '#94a3b8',
  border: '#334155',
};

export function readMiniEqPalette(): MiniEqPalette {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') {
    return { ...DEFAULT_MINI_EQ_PALETTE };
  }
  const styles = getComputedStyle(document.documentElement);
  const pick = (name: string, fallback: string): string =>
    styles.getPropertyValue(name).trim() || fallback;
  return {
    cyan: pick('--color-accent-cyan', DEFAULT_MINI_EQ_PALETTE.cyan),
    rose: pick('--color-accent-rose', DEFAULT_MINI_EQ_PALETTE.rose),
    muted: pick('--color-studio-muted', DEFAULT_MINI_EQ_PALETTE.muted),
    border: pick('--color-studio-border', DEFAULT_MINI_EQ_PALETTE.border),
  };
}

export function paintMiniEqCanvas(options: {
  canvas: HTMLCanvasElement;
  cssW: number;
  cssH: number;
  barW: number;
  gap: number;
  heights: readonly number[];
  outMode: boolean;
  muted: boolean;
  reactiveLive: boolean;
  palette: MiniEqPalette;
}): void {
  const { canvas, cssW, cssH, barW, gap, heights, outMode, muted, reactiveLive, palette } = options;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const rawDpr =
    typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
      ? window.devicePixelRatio
      : 1;
  const dpr = Math.max(1, Math.min(2, rawDpr));
  const backingW = Math.max(1, Math.round(cssW * dpr));
  const backingH = Math.max(1, Math.round(cssH * dpr));
  if (canvas.width !== backingW) canvas.width = backingW;
  if (canvas.height !== backingH) canvas.height = backingH;

  ctx.save();
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);

  for (let idx = 0; idx < heights.length; idx += 1) {
    const pct = heights[idx] ?? 18;
    const h = Math.max(1.8, (cssH * Math.max(0, Math.min(100, pct))) / 100);
    const x = idx * (barW + gap);
    const y = cssH - h;
    if (outMode) {
      ctx.globalAlpha = muted ? 0.45 : 0.8;
      ctx.fillStyle = muted ? palette.muted : palette.cyan;
    } else if (muted) {
      ctx.globalAlpha = 0.35;
      ctx.fillStyle = palette.rose;
    } else if (reactiveLive) {
      ctx.globalAlpha = 0.8;
      ctx.fillStyle = idx % 2 === 0 ? palette.cyan : palette.rose;
    } else {
      ctx.globalAlpha = 1;
      ctx.fillStyle = palette.border;
    }
    const r = Math.max(0, Math.min(barW * 0.5, h * 0.5));
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + barW, y, x + barW, y + h, r);
    ctx.arcTo(x + barW, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + barW, y, r);
    ctx.closePath();
    ctx.fill();
  }
  ctx.restore();
}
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
  readonly getViewActive?: () => boolean;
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
  /** 仅用于驻留巡逻邀约阈值累计，无需响应式以免 160ms 空转触发视图重算。 */
  slotIdleMs = 0;
  liveVuLevel = $state(0);
  wavePhase = $state(0);
  reducedMotion = $derived(motionStore.effectiveSpec.indicatorStrategy === 'instant');
  gazeX = $state(0);
  gazeY = $state(0);

  private readonly deps: AssistantSlotControllerDeps;
  private slotRoot: HTMLElement | null = null;
  private mainEqCanvas: HTMLCanvasElement | null = null;
  private outEqCanvas: HTMLCanvasElement | null = null;
  private eqPalette: MiniEqPalette = { ...DEFAULT_MINI_EQ_PALETTE };
  private eqPaletteDirty = true;
  private eqRafId: number | null = null;
  private portraitRectCache: { left: number; top: number; width: number; height: number } | null =
    null;
  private aiBubbleGen = 0;
  private recentAiBubbleLines: string[] = [];
  private slotTimer: ReturnType<typeof setInterval> | null = null;
  private mounted = false;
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

  attachEqCanvases(main: HTMLCanvasElement | null, out: HTMLCanvasElement | null): void {
    this.mainEqCanvas = main;
    this.outEqCanvas = out;
  }

  refreshEqPalette(): void {
    // 严禁在 onclick/微任务 $effect 内同步调用 getComputedStyle 触发 forcedStyleAndLayout；
    // 仅标脏色板并在下一帧 rAF 绘制前统一读取计算样式。
    this.eqPaletteDirty = true;
    this.scheduleMiniEqPaint();
  }

  cancelMiniEqPaint(): void {
    if (this.eqRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(this.eqRafId);
      this.eqRafId = null;
    }
  }

  paintMiniEqNow(): void {
    this.eqRafId = null;
    const hidden = typeof document !== 'undefined' && document.hidden === true;
    if (!this.isViewActiveNow() || hidden || this.deps.themeStore.pureMonitorMode) return;
    if (this.eqPaletteDirty) {
      this.eqPalette = readMiniEqPalette();
      this.eqPaletteDirty = false;
    }
    const heights = this.eqBarHeights;
    const muted = this.deps.deviceStore.snapshot.muted;
    const reactiveLive = this.liveVuLevel > 0.05 && this.deps.mascotStore.audioReactive;
    if (this.outEqCanvas) {
      paintMiniEqCanvas({
        canvas: this.outEqCanvas,
        cssW: OUT_EQ_WIDTH_PX,
        cssH: OUT_EQ_HEIGHT_PX,
        barW: 4,
        gap: 2.5,
        heights: heights.slice(0, 5),
        outMode: true,
        muted,
        reactiveLive,
        palette: this.eqPalette,
      });
    }
    if (this.mainEqCanvas) {
      paintMiniEqCanvas({
        canvas: this.mainEqCanvas,
        cssW: MAIN_EQ_WIDTH_PX,
        cssH: MAIN_EQ_HEIGHT_PX,
        barW: 4,
        gap: 3,
        heights,
        outMode: false,
        muted,
        reactiveLive,
        palette: this.eqPalette,
      });
    }
  }

  scheduleMiniEqPaint(): void {
    const hidden = typeof document !== 'undefined' && document.hidden === true;
    if (!this.isViewActiveNow() || hidden || this.deps.themeStore.pureMonitorMode) {
      this.cancelMiniEqPaint();
      return;
    }
    if (!this.mainEqCanvas && !this.outEqCanvas) return;
    if (typeof requestAnimationFrame !== 'function') {
      this.paintMiniEqNow();
      return;
    }
    if (this.eqRafId !== null) return;
    this.eqRafId = requestAnimationFrame(() => this.paintMiniEqNow());
  }

  private isViewActiveNow(): boolean {
    return this.deps.getViewActive ? this.deps.getViewActive() : true;
  }

  syncVuFromSnapshot(): void {
    if (!this.isViewActiveNow()) return;
    const snap = this.deps.deviceStore.snapshot;
    const vu = this.deps.deviceStore.vuTelemetry;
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
    if (vu) {
      const raw = Math.max(vu.left_peak, vu.right_peak, vu.average_peak);
      this.liveVuLevel = Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
    } else if (!this.deps.deviceStore.isPreviewMode) {
      this.liveVuLevel = 0;
    }
  }

  syncTimerState(): void {
    if (!this.mounted) return;
    const hidden = typeof document !== 'undefined' && document.hidden === true;
    const shouldRun = !hidden && this.isViewActiveNow() && !this.deps.themeStore.pureMonitorMode;
    if (!shouldRun) {
      if (this.slotTimer !== null) {
        clearInterval(this.slotTimer);
        this.slotTimer = null;
      }
      return;
    }
    if (this.slotTimer === null) {
      this.slotTimer = setInterval(() => {
        this.tickSlotTimers();
      }, SLOT_TICK_MS);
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
    this.syncTimerState();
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
    this.mounted = true;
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

    const handleVisibilityChange = () => {
      this.syncTimerState();
      this.scheduleMiniEqPaint();
    };

    if (typeof document !== 'undefined') {
      document.addEventListener('pointerdown', handleDocumentPointerDown);
      document.addEventListener('visibilitychange', handleVisibilityChange);
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('keydown', handleKeydown);
    }

    this.syncTimerState();
    this.refreshEqPalette();

    return () => {
      this.mounted = false;
      this.cancelMiniEqPaint();
      if (typeof document !== 'undefined') {
        document.removeEventListener('pointerdown', handleDocumentPointerDown);
        document.removeEventListener('visibilitychange', handleVisibilityChange);
      }
      if (typeof window !== 'undefined') {
        window.removeEventListener('keydown', handleKeydown);
      }
      if (this.slotTimer !== null) {
        clearInterval(this.slotTimer);
        this.slotTimer = null;
      }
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

    if (
      !this.isViewActiveNow() ||
      themeStore.pureMonitorMode ||
      (typeof document !== 'undefined' && document.hidden)
    ) {
      this.syncTimerState();
      return;
    }
    if (!mascotStore.audioReactive || this.reducedMotion) {
      return;
    }
    const snap = deviceStore.snapshot;
    if (!snap.connected || snap.muted || snap.masterVolume === 0) {
      return;
    }
    const syntheticPreviewWave = deviceStore.isPreviewMode && !deviceStore.vuTelemetry;
    if (!syntheticPreviewWave && this.liveVuLevel <= 0.02) {
      return;
    }
    this.wavePhase += 0.55;
    if (syntheticPreviewWave) {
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
    const target =
      this.deps.deviceStore.activeSection === 'eq_community' ? 'console' : 'eq_community';
    if (!this.deps.deviceStore.navigateSection(target)) return;
    this.bubbleOpen = false;
  }
}

export function resolveSlotDisplayLine(options: {
  avatarErrorMessage: string | null;
  steppingOut: boolean;
  activeSection: string;
  expression: MascotExpression;
  isOnline: boolean;
  customGreeting: string | null;
  pureMonitorMode: boolean;
  ambientEffect: string;
  activeFestival: string | null;
  expressionLine: string;
  m: Messages;
}): string {
  const {
    avatarErrorMessage,
    steppingOut,
    activeSection,
    expression,
    isOnline,
    customGreeting,
    pureMonitorMode,
    ambientEffect,
    activeFestival,
    expressionLine,
    m,
  } = options;
  if (avatarErrorMessage) return avatarErrorMessage;
  if (steppingOut) return m.mascot.slot.departingHint;
  if (
    activeSection === 'firmware' &&
    expression !== 'ota_escort' &&
    expression !== 'muted' &&
    expression !== 'happy_tap' &&
    expression !== 'secret_overdrive'
  ) {
    return m.easterEggs.mascot.slot.firmwareIdleLine;
  }
  if (!isOnline && expression === 'calm') {
    return m.easterEggs.assistantSlot.offlineStandbyLine;
  }
  if (customGreeting && (expression === 'calm' || expression === 'happy_tap')) {
    return customGreeting;
  }
  if (
    !pureMonitorMode &&
    (expression === 'calm' || expression === 'happy_tap' || expression === 'listening')
  ) {
    if (ambientEffect === 'festive-seasonal' && activeFestival) {
      const fest = activeFestival as keyof typeof m.easterEggs.festivals;
      return m.easterEggs.festivals[fest].miaLine;
    }
    if (ambientEffect !== 'off' && ambientEffect !== 'festive-seasonal') {
      const eff = ambientEffect as keyof typeof m.easterEggs.ambientMiaLines;
      return m.easterEggs.ambientMiaLines[eff];
    }
    if (activeFestival && expression === 'calm') {
      const fest = activeFestival as keyof typeof m.easterEggs.festivals;
      return m.easterEggs.festivals[fest].miaLine;
    }
  }
  return expressionLine;
}

import { tick, untrack } from 'svelte';
import {
  getCachedPersonaPetSprites,
  loadPersonaPetSprites,
  MIA_ENTRANCE_SPRITES,
} from '../../components/mascot/persona-sprites';
import { INPUT_SOURCE_MAP } from '../constants';
import {
  type MascotEntranceStage,
  preloadCriticalMascotSprites,
  scheduleDoubleRaf,
  scheduleIdleMascotPredecode,
  shouldMascotHibernate,
} from '../mascot-entrance';
import {
  createInitialPetMachineState,
  isMascotReturnReason,
  isOtaPhaseActive,
  type MascotFunInteractionKind,
  resolveReturnReason,
  shouldRunParticleLoop,
  stepPetMachine,
  trimDockedCharacterHitRect,
} from '../mascot-pet-machine';
import {
  diffSnapshotToReaction,
  formatDepartureSpeech,
  formatReactionMessage,
  formatReturnSpeech,
} from '../mascot-reactions';
import {
  aiStore,
  deviceStore,
  i18nStore,
  mascotStore,
  motionStore,
  mountStudioStores,
  otaStore,
  themeStore,
  unmountStudioStores,
} from '../stores';
import { buildAcousticContextFromSnapshot } from '../stores/ai.svelte';
import { isTauriRuntime } from '../transport';
import type { MascotHitRectDto, MascotPersonaId, StudioSnapshotDto } from '../types';
import { rawPeakToNormalized } from '../vu-meter-math';
import {
  BUBBLE_AUTO_HIDE_MS,
  DRAG_THRESHOLD_PX,
  ENTRANCE_REDUCED_SETTLE_MS,
  ENTRANCE_SETTLE_MS,
  LANDING_PORTAL_MS,
  MACHINE_TICK_MS,
  MASCOT_STAGE_HEIGHT,
  MASCOT_STAGE_WIDTH,
  mapAiPoseToPetPose,
  type Particle,
  type ParticleBurstKind,
  type PointerDragSession,
  RETURN_HOME_SETTLE_FALLBACK_MS,
} from './mascot-pet-helpers';

export { MASCOT_STAGE_HEIGHT, MASCOT_STAGE_WIDTH };

/**
 * 独立透明桌面桌宠窗口控制器：
 * - 收口全部宿主事件订阅、Ready-to-Animate 握手、双 rAF 跃出入场、隐藏 0% CPU 休眠、
 *   透明穿透命中区合帧上报、粒子引擎、AI 互动与拖拽停靠逻辑；
 * - 视图层 `MascotPetApp.svelte` 不直接访问宿主事件 API，也不穿透获取底层传输实例。
 */
export class MascotPetController {
  private readonly tauriRuntime = isTauriRuntime();

  stageEl = $state<HTMLDivElement | null>(null);
  charHitEl = $state<HTMLButtonElement | null>(null);
  bubbleHitEl = $state<HTMLDivElement | null>(null);
  menuHitEl = $state<HTMLDivElement | null>(null);
  canvasEl = $state<HTMLCanvasElement | null>(null);

  machine = $state(createInitialPetMachineState());
  entranceStage = $state<MascotEntranceStage>(this.tauriRuntime ? 'hidden' : 'visible');
  bubbleText = $state<string | null>(null);
  menuOpen = $state(false);
  reducedMotion = $derived(motionStore.effectiveSpec.indicatorStrategy === 'instant');
  liveVuLevel = $state(0);
  gazeX = $state(0);
  gazeY = $state(0);
  landingPortalActive = $state(false);
  nearHomeSlotDrag = $state(false);

  private bubbleTimer: ReturnType<typeof setTimeout> | null = null;
  private clickTimer: ReturnType<typeof setTimeout> | null = null;
  private landingPortalTimer: ReturnType<typeof setTimeout> | null = null;
  private entranceSettleTimer: ReturnType<typeof setTimeout> | null = null;
  private returnSettleTimer: ReturnType<typeof setTimeout> | null = null;
  private readyFallbackRevealTimer: ReturnType<typeof setTimeout> | null = null;
  private cancelEntranceRaf: (() => void) | null = null;
  private cancelIdlePredecode: (() => void) | null = null;
  private predecodedPersona: MascotPersonaId | null = null;
  private personaPredecodeGen = 0;
  private hitReportRaf: number | null = null;
  private lastReportedHitSignature = '';
  private lastLandingBurstTs = 0;
  private doubleTapQuoteIdx = 0;
  private cocoaQuoteIdx = 0;
  private earListenQuoteIdx = 0;
  private aiInteractGen = 0;
  private recentAiLines: string[] = [];
  private prevSnapshot: StudioSnapshotDto | null = null;
  private windowPosLogical = { x: 920, y: 460 };
  private pointerDrag: PointerDragSession | null = null;
  private charHitRect: DOMRect | null = null;
  private particles: Particle[] = [];
  private rafId: number | null = null;
  private lastNoteSpawnTs = 0;

  mascotCopy = $derived(i18nStore.m.easterEggs.mascot);
  storyCopy = $derived(i18nStore.m.mascot);
  petCopy = $derived(this.mascotCopy.desktopPet);
  personaCopy = $derived(this.mascotCopy.personas[mascotStore.persona]);
  displayName = $derived(mascotStore.name || this.personaCopy.name);
  activeLedHex = $derived(INPUT_SOURCE_MAP[deviceStore.snapshot.inputSource].ledColorHex);
  otaActive = $derived(isOtaPhaseActive(otaStore.otaProgress.phase));
  isReturningHome = $derived(this.machine.state === 'returning_home');
  stageVisible = $derived(
    !shouldMascotHibernate({
      isTauri: this.tauriRuntime,
      desktopActive: mascotStore.desktopState.active,
      machineState: this.machine.state,
    }),
  );

  expression = $derived(
    deviceStore.resolveMascotExpression({
      theme: themeStore.theme,
      otaPhase: otaStore.otaProgress.phase,
      vuLevel: this.liveVuLevel,
      audioReactive: mascotStore.audioReactive,
      tapped: mascotStore.tapActive,
    }),
  );

  private buildPetContext() {
    return {
      connected: deviceStore.snapshot.connected,
      muted: deviceStore.snapshot.muted,
      vuLevel: this.liveVuLevel,
      audioReactive: mascotStore.audioReactive,
      otaPhase: otaStore.otaProgress.phase,
      roamingEnabled: mascotStore.desktopRoaming,
      dockPopoverEnabled: mascotStore.desktopDockPopover,
      reducedMotion: this.reducedMotion,
      now: new Date(),
    };
  }

  showBubble(text: string | null, durationMs = BUBBLE_AUTO_HIDE_MS): void {
    if (!text || !this.stageVisible) return;
    this.bubbleText = text;
    if (this.bubbleTimer) clearTimeout(this.bubbleTimer);
    this.bubbleTimer = setTimeout(() => {
      this.bubbleText = null;
      this.bubbleTimer = null;
      this.scheduleHitRegionsReport();
    }, durationMs);
    void tick().then(() => this.scheduleHitRegionsReport());
  }

  private triggerLandingPortal(): void {
    if (this.reducedMotion || !this.stageVisible) return;
    this.landingPortalActive = true;
    if (this.landingPortalTimer) clearTimeout(this.landingPortalTimer);
    this.landingPortalTimer = setTimeout(() => {
      this.landingPortalActive = false;
      this.landingPortalTimer = null;
    }, LANDING_PORTAL_MS);
  }

  private scheduleDeferredSpritePredecode(persona: MascotPersonaId = mascotStore.persona): void {
    if (mascotStore.customAvatar) return;
    if (this.cancelIdlePredecode && this.predecodedPersona === persona) return;
    if (this.cancelIdlePredecode) {
      this.cancelIdlePredecode();
      this.cancelIdlePredecode = null;
    }
    const cached = getCachedPersonaPetSprites(persona);
    if (cached) {
      this.predecodedPersona = persona;
      this.cancelIdlePredecode = scheduleIdleMascotPredecode(cached.deferred);
      return;
    }
    const gen = ++this.personaPredecodeGen;
    void loadPersonaPetSprites(persona).then((pack) => {
      if (gen !== this.personaPredecodeGen || !this.stageVisible || mascotStore.customAvatar) {
        return;
      }
      if (mascotStore.persona !== persona) return;
      this.predecodedPersona = persona;
      this.cancelIdlePredecode = scheduleIdleMascotPredecode(pack.deferred);
    });
  }

  /** 切换内置角色时按需加载对应精灵包，先并发预解码入场 2 帧再空闲切片预解码其余 7 帧。 */
  syncPersonaPredecode(
    persona: MascotPersonaId,
    customAvatar: string | null,
    visible: boolean,
  ): void {
    if (!visible || customAvatar) return;
    untrack(() => {
      if (this.predecodedPersona === persona && getCachedPersonaPetSprites(persona)) return;
      if (this.cancelIdlePredecode) {
        this.cancelIdlePredecode();
        this.cancelIdlePredecode = null;
      }
      const gen = ++this.personaPredecodeGen;
      void loadPersonaPetSprites(persona).then(async (pack) => {
        if (gen !== this.personaPredecodeGen || !this.stageVisible || mascotStore.customAvatar) {
          return;
        }
        if (mascotStore.persona !== persona) return;
        await preloadCriticalMascotSprites(pack.entrance);
        if (gen !== this.personaPredecodeGen || !this.stageVisible || mascotStore.customAvatar) {
          return;
        }
        if (mascotStore.persona !== persona) return;
        this.predecodedPersona = persona;
        this.cancelIdlePredecode = scheduleIdleMascotPredecode(pack.deferred);
      });
    });
  }

  private cancelEntranceAnimation(): void {
    if (this.cancelEntranceRaf) {
      this.cancelEntranceRaf();
      this.cancelEntranceRaf = null;
    }
    if (this.entranceSettleTimer) {
      clearTimeout(this.entranceSettleTimer);
      this.entranceSettleTimer = null;
    }
  }

  private triggerEntranceReveal(useReducedMotion: boolean): void {
    this.cancelEntranceAnimation();
    if (!this.tauriRuntime) {
      this.entranceStage = 'visible';
      return;
    }
    // 先无过渡复位到初始位姿（translateY(18px) scale(0.86) opacity: 0），再经双 rAF 启动弹性跃出，确保首帧绝不闪现。
    this.entranceStage = 'armed';
    void tick().then(() => {
      this.cancelEntranceRaf = scheduleDoubleRaf(() => {
        this.cancelEntranceRaf = null;
        if (!this.stageVisible) {
          this.entranceStage = 'hidden';
          return;
        }
        this.entranceStage = 'entering';
        this.entranceSettleTimer = setTimeout(
          () => {
            this.entranceSettleTimer = null;
            if (this.stageVisible) {
              this.entranceStage = 'visible';
              this.scheduleDeferredSpritePredecode();
            }
          },
          useReducedMotion ? ENTRANCE_REDUCED_SETTLE_MS : ENTRANCE_SETTLE_MS,
        );
      });
    });
  }

  private spawnParticles(kind: ParticleBurstKind, count = 5): void {
    if (this.reducedMotion || !this.stageVisible) return;

    if (kind === 'twirl_notes') {
      const glyphs = ['♪', '♫', '✦', '✧'];
      const colors = [this.activeLedHex, '#38bdf8', '#fbbf24', '#f472b6'];
      for (let i = 0; i < count; i++) {
        const angle = (Math.PI * 2 * i) / Math.max(1, count);
        const speed = 1.05 + (i % 3) * 0.25;
        this.particles.push({
          x: 130 + Math.cos(angle) * 26,
          y: 162 + Math.sin(angle) * 14,
          vx: Math.cos(angle) * speed,
          vy: Math.sin(angle) * 0.55 - 0.95,
          life: 0,
          maxLife: 48 + (i % 4) * 6,
          size: 12 + (i % 3) * 2,
          glyph: glyphs[i % glyphs.length] ?? '♪',
          color: colors[i % colors.length] ?? this.activeLedHex,
        });
      }
      this.ensureParticleLoop();
      return;
    }

    const glyphs =
      kind === 'notes' ? ['♪', '♫', '♩'] : kind === 'hearts' ? ['♡', '✦', '♡'] : ['✦', '✧', '♪'];
    const colors =
      kind === 'notes'
        ? [this.activeLedHex, '#38bdf8', '#f472b6']
        : kind === 'hearts'
          ? ['#fb7185', '#fbbf24', '#f472b6']
          : ['#f472b6', '#fbbf24', this.activeLedHex];

    for (let i = 0; i < count; i++) {
      this.particles.push({
        x: 112 + (Math.random() - 0.5) * 68,
        y: 136 + (Math.random() - 0.5) * 28,
        vx: (Math.random() - 0.5) * 0.8,
        vy: -(0.65 + Math.random() * 0.85),
        life: 0,
        maxLife: 48 + Math.round(Math.random() * 24),
        size: 11 + Math.round(Math.random() * 4),
        glyph: glyphs[i % glyphs.length] ?? '♪',
        color: colors[i % colors.length] ?? this.activeLedHex,
      });
    }
    this.ensureParticleLoop();
  }

  private ensureParticleLoop(): void {
    if (!this.stageVisible || this.rafId !== null || typeof requestAnimationFrame !== 'function') {
      return;
    }
    const active = shouldRunParticleLoop({
      state: this.machine.state,
      vuLevel: this.liveVuLevel,
      audioReactive: mascotStore.audioReactive,
      muted: deviceStore.snapshot.muted,
      activeParticleCount: this.particles.length,
      reducedMotion: this.reducedMotion,
    });
    if (!active) return;

    const stepFrame = (ts: number) => {
      if (!this.stageVisible) {
        this.rafId = null;
        return;
      }
      const canvas = this.canvasEl;
      const ctx = canvas?.getContext('2d');
      if (ctx && canvas) {
        ctx.clearRect(0, 0, canvas.width, canvas.height);

        if (
          this.machine.state === 'music_groove' &&
          !deviceStore.snapshot.muted &&
          this.liveVuLevel >= 0.08 &&
          ts - this.lastNoteSpawnTs >= 620
        ) {
          this.lastNoteSpawnTs = ts;
          this.particles.push({
            x: 130 + (Math.random() - 0.5) * 58,
            y: 138,
            vx: (Math.random() - 0.5) * 0.55,
            vy: -(0.55 + Math.random() * 0.55),
            life: 0,
            maxLife: 56,
            size: 12,
            glyph: Math.random() > 0.5 ? '♪' : '♫',
            color: this.activeLedHex,
          });
        }

        const alive: Particle[] = [];
        for (const p of this.particles) {
          p.life += 1;
          p.x += p.vx;
          p.y += p.vy;
          if (p.life < p.maxLife) {
            const alpha = Math.sin((p.life / p.maxLife) * Math.PI) * 0.92;
            ctx.save();
            ctx.globalAlpha = Math.max(0, Math.min(1, alpha));
            ctx.fillStyle = p.color;
            ctx.font = `600 ${p.size}px system-ui, sans-serif`;
            ctx.fillText(p.glyph, p.x, p.y);
            ctx.restore();
            alive.push(p);
          }
        }
        this.particles = alive;
      }

      const keepRunning =
        this.stageVisible &&
        shouldRunParticleLoop({
          state: this.machine.state,
          vuLevel: this.liveVuLevel,
          audioReactive: mascotStore.audioReactive,
          muted: deviceStore.snapshot.muted,
          activeParticleCount: this.particles.length,
          reducedMotion: this.reducedMotion,
        });
      if (keepRunning) {
        this.rafId = requestAnimationFrame(stepFrame);
      } else {
        this.rafId = null;
      }
    };

    this.rafId = requestAnimationFrame(stepFrame);
  }

  get currentWindowPosLogical(): { x: number; y: number } {
    return { ...this.windowPosLogical };
  }

  /** 同步宿主窗口最新逻辑坐标（拖拽进行中忽略，避免与实时拖拽位移互相覆盖）。 */
  syncHostWindowPosition(
    logicalX: number | null | undefined,
    logicalY: number | null | undefined,
  ): void {
    if (this.pointerDrag?.dragging) return;
    if (
      typeof logicalX === 'number' &&
      Number.isFinite(logicalX) &&
      typeof logicalY === 'number' &&
      Number.isFinite(logicalY)
    ) {
      this.windowPosLogical = { x: logicalX, y: logicalY };
    }
  }

  private async reportHitRegions(): Promise<void> {
    if (!this.stageVisible || !this.stageEl) return;
    const stageRect = this.stageEl.getBoundingClientRect();
    const rects: MascotHitRectDto[] = [];

    for (const el of [this.charHitEl, this.bubbleHitEl, this.menuHitEl]) {
      if (!el) continue;
      const r = el.getBoundingClientRect();
      if (r.width > 1 && r.height > 1) {
        const rawRect: MascotHitRectDto = {
          x: Math.max(0, Math.floor(r.left - stageRect.left - 4)),
          y: Math.max(0, Math.floor(r.top - stageRect.top - 4)),
          width: Math.ceil(r.width + 8),
          height: Math.ceil(r.height + 8),
        };
        const effectiveRect =
          el === this.charHitEl
            ? trimDockedCharacterHitRect(rawRect, this.machine.state, this.machine.dockEdge)
            : rawRect;
        if (effectiveRect.width > 1 && effectiveRect.height > 1) {
          rects.push(effectiveRect);
        }
      }
    }

    const signature = rects.map((r) => `${r.x},${r.y},${r.width},${r.height}`).join('|');
    if (signature === this.lastReportedHitSignature) {
      return;
    }
    this.lastReportedHitSignature = signature;

    try {
      await mascotStore.setHitRegions(rects);
    } catch {
      this.lastReportedHitSignature = '';
    }
  }

  /** 将同一帧内多次命中区变更合并为单次布局测量与 IPC 上报，避免冷启动首帧回流抖动。 */
  scheduleHitRegionsReport(): void {
    if (!this.stageVisible) return;
    if (this.hitReportRaf !== null) return;
    if (typeof requestAnimationFrame !== 'function') {
      void this.reportHitRegions();
      return;
    }
    this.hitReportRaf = requestAnimationFrame(() => {
      this.hitReportRaf = null;
      void this.reportHitRegions();
    });
  }

  private playLandingArrival(forceBubble = true): void {
    if (!this.stageVisible) return;
    const now = performance.now();
    const recentlyBurst = now - this.lastLandingBurstTs < 480;
    this.lastLandingBurstTs = now;
    this.triggerLandingPortal();
    if (!recentlyBurst) {
      this.spawnParticles('twirl_notes', 8);
    }
    if (forceBubble && !recentlyBurst) {
      void mascotStore.reloadFromStorage('kv');
      const speech = formatDepartureSpeech(mascotStore.departureReason, i18nStore.m);
      const res = stepPetMachine(
        this.machine,
        { type: 'hop_out', greetingText: speech, reason: mascotStore.departureReason },
        this.buildPetContext(),
      );
      this.machine = res.next;
      this.showBubble(res.emitBubble ?? speech, 3_800);
    }
    this.scheduleHitRegionsReport();
    this.scheduleDeferredSpritePredecode();
  }

  syncVuTelemetry(
    snap: StudioSnapshotDto,
    vu: StudioSnapshotDto['vu'],
    visible: boolean,
    audioReactive: boolean,
  ): void {
    if (!visible || !snap.connected || snap.muted || snap.masterVolume === 0 || !audioReactive) {
      this.liveVuLevel = 0;
      return;
    }
    if (vu) {
      const raw = Math.max(vu.left_peak, vu.right_peak, vu.average_peak);
      this.liveVuLevel = rawPeakToNormalized(raw);
    } else {
      this.liveVuLevel = 0;
    }
  }

  /**
   * 仅订阅 `snapshot` 与 `stageVisible` 变化；内部读写 `machine` 与上下文全部包裹于 `untrack()`，
   * 杜绝 100 ms 节拍推进 `machine` 时触发本副作用重入。
   */
  syncSnapshotReaction(snap: StudioSnapshotDto, visible: boolean, audioReactive: boolean): void {
    this.syncVuTelemetry(snap, deviceStore.vuTelemetry ?? snap.vu, visible, audioReactive);

    // 忽略冷启动首帧占位快照（revision=0）向首次权威快照的初始化过渡，避免启动时误弹硬件变更气泡。
    const prev = this.prevSnapshot;
    this.prevSnapshot = snap;
    if (!visible || prev === null || (prev.revision === 0 && !isOtaPhaseActive(snap.ota.phase))) {
      return;
    }

    untrack(() => {
      const reaction = diffSnapshotToReaction(prev, snap);
      if (!reaction) return;
      const msg = formatReactionMessage(reaction, i18nStore.m);
      const stepped = stepPetMachine(
        this.machine,
        {
          type: 'hardware_reaction',
          pose: reaction.pose,
          durationMs: reaction.durationMs,
          bubbleText: msg,
        },
        this.buildPetContext(),
      );
      this.machine = stepped.next;
      if (stepped.emitBubble) {
        this.showBubble(stepped.emitBubble);
      }
      if (reaction.particleKind === 'notes' || reaction.particleKind === 'sparkles') {
        this.spawnParticles(reaction.particleKind, 4);
      }
    });
  }

  /**
   * 可见态节拍器与隐藏态 0% CPU 休眠切换（由组件 `$effect` 驱动并返回清理函数）。
   */
  syncVisibilityLoop(visible: boolean): (() => void) | undefined {
    if (!visible) {
      untrack(() => {
        this.cancelEntranceAnimation();
        if (this.cancelIdlePredecode) {
          this.cancelIdlePredecode();
          this.cancelIdlePredecode = null;
        }
        this.predecodedPersona = null;
        this.personaPredecodeGen += 1;
        if (this.hitReportRaf !== null && typeof cancelAnimationFrame === 'function') {
          cancelAnimationFrame(this.hitReportRaf);
          this.hitReportRaf = null;
        }
        if (this.rafId !== null && typeof cancelAnimationFrame === 'function') {
          cancelAnimationFrame(this.rafId);
          this.rafId = null;
        }
        if (this.bubbleTimer) {
          clearTimeout(this.bubbleTimer);
          this.bubbleTimer = null;
        }
        if (this.landingPortalTimer) {
          clearTimeout(this.landingPortalTimer);
          this.landingPortalTimer = null;
        }
        if (this.readyFallbackRevealTimer) {
          clearTimeout(this.readyFallbackRevealTimer);
          this.readyFallbackRevealTimer = null;
        }
        this.particles = [];
        const ctx = this.canvasEl?.getContext('2d');
        if (ctx && this.canvasEl) {
          ctx.clearRect(0, 0, this.canvasEl.width, this.canvasEl.height);
        }
        this.bubbleText = null;
        this.menuOpen = false;
        this.landingPortalActive = false;
        this.nearHomeSlotDrag = false;
        this.gazeX = 0;
        this.gazeY = 0;
        this.lastReportedHitSignature = '';
        if (this.tauriRuntime) {
          this.entranceStage = 'hidden';
        }
      });
      return undefined;
    }

    untrack(() => {
      this.scheduleHitRegionsReport();
    });

    const tickTimer = setInterval(() => {
      const res = stepPetMachine(
        this.machine,
        { type: 'tick', dtMs: MACHINE_TICK_MS },
        this.buildPetContext(),
      );
      this.machine = res.next;
      if (Math.abs(res.roamDeltaX) > 0.25 && !mascotStore.desktopState.isWayland) {
        this.windowPosLogical = {
          x: this.windowPosLogical.x + res.roamDeltaX,
          y: this.windowPosLogical.y,
        };
        void mascotStore.moveDesktop(this.windowPosLogical.x, this.windowPosLogical.y);
      }
      this.ensureParticleLoop();
    }, MACHINE_TICK_MS);

    return () => {
      clearInterval(tickTimer);
    };
  }

  /** 启动桌宠独立窗口冷启握手、宿主事件监听与全局交互监听。 */
  mount(): () => void {
    let unlistenHostEvents: (() => void) | null = null;
    let disposed = false;
    let hopOutReceived = false;

    // 在冷启动水合 Store 的同时并发异步解码默认角色米娅的入场关键 2 帧，压缩握手等待时间且不阻塞主线程。
    const miaCriticalDecodePromise = preloadCriticalMascotSprites(MIA_ENTRANCE_SPRITES);

    void (async () => {
      try {
        await mountStudioStores('mascot');
        if (disposed) return;

        if (mascotStore.customAvatar) {
          await preloadCriticalMascotSprites([mascotStore.customAvatar]);
        } else if (mascotStore.persona === 'mia') {
          await miaCriticalDecodePromise;
        } else {
          const pack = await loadPersonaPetSprites(mascotStore.persona);
          if (disposed) return;
          await preloadCriticalMascotSprites(pack.entrance);
        }
        if (disposed) return;

        const cleanupEvents = await mascotStore.subscribePetHostEvents({
          onAnchor: (anchor) => {
            if (!this.stageVisible) return;
            if (anchor.recommendedDock) {
              this.syncHostWindowPosition(
                anchor.recommendedDock.logicalX,
                anchor.recommendedDock.logicalY,
              );
            }
            const dockedMsg =
              anchor.recommendedDock?.edge === 'top_peek'
                ? this.petCopy.popoverDockedTop
                : this.petCopy.popoverDockedSide;
            const res = stepPetMachine(
              this.machine,
              {
                type: 'anchor_update',
                anchor,
                dockedText: dockedMsg,
                goodbyeText: this.petCopy.popoverGoodbye,
              },
              this.buildPetContext(),
            );
            this.machine = res.next;
            if (res.emitBubble) {
              this.showBubble(res.emitBubble, 2_800);
            }
            this.scheduleHitRegionsReport();
          },
          onCommand: (cmd) => {
            if (cmd.action === 'hop_out') {
              hopOutReceived = true;
              if (this.readyFallbackRevealTimer) {
                clearTimeout(this.readyFallbackRevealTimer);
                this.readyFallbackRevealTimer = null;
              }
              if (this.returnSettleTimer) {
                clearTimeout(this.returnSettleTimer);
                this.returnSettleTimer = null;
              }
              if (!mascotStore.desktopState.active) {
                mascotStore.syncDesktopStateFromHost({
                  ...mascotStore.desktopState,
                  active: true,
                  ready: true,
                });
              }
              if (
                typeof cmd.targetLogicalX === 'number' &&
                typeof cmd.targetLogicalY === 'number'
              ) {
                this.windowPosLogical = { x: cmd.targetLogicalX, y: cmd.targetLogicalY };
              }
              const useReduced = Boolean(cmd.reducedMotion) || this.reducedMotion;
              const stepped = stepPetMachine(
                this.machine,
                {
                  type: 'transition_phase',
                  phase: 'flying_out',
                  reason: mascotStore.departureReason,
                },
                this.buildPetContext(),
              );
              this.machine = stepped.next;
              this.triggerEntranceReveal(useReduced);
            } else if (cmd.action === 'return_home') {
              void mascotStore.reloadFromStorage('kv');
              const speech = formatReturnSpeech(mascotStore.returnReason, i18nStore.m);
              const res = stepPetMachine(
                this.machine,
                { type: 'return_home', reason: mascotStore.returnReason, goodbyeText: speech },
                this.buildPetContext(),
              );
              this.machine = res.next;
              this.showBubble(res.emitBubble ?? speech, 1_800);
              if (this.returnSettleTimer) clearTimeout(this.returnSettleTimer);
              this.returnSettleTimer = setTimeout(() => {
                this.returnSettleTimer = null;
                if (!mascotStore.desktopState.active && this.machine.state === 'returning_home') {
                  this.machine = stepPetMachine(
                    this.machine,
                    { type: 'transition_phase', phase: 'docked_home' },
                    this.buildPetContext(),
                  ).next;
                }
              }, RETURN_HOME_SETTLE_FALLBACK_MS);
            }
          },
          onTransitionPhase: (payload) => {
            const stepped = stepPetMachine(
              this.machine,
              { type: 'transition_phase', phase: payload.phase, reason: payload.reason },
              this.buildPetContext(),
            );
            this.machine = stepped.next;

            if (payload.phase === 'landed') {
              if (this.entranceStage === 'hidden') {
                this.triggerEntranceReveal(Boolean(payload.reducedMotion) || this.reducedMotion);
              }
              this.playLandingArrival(true);
            } else if (payload.phase === 'returning') {
              const reason = isMascotReturnReason(payload.reason)
                ? payload.reason
                : mascotStore.returnReason;
              const speech = formatReturnSpeech(reason, i18nStore.m);
              this.showBubble(speech, 1_800);
              this.spawnParticles('sparkles', 5);
            } else if (payload.phase === 'docked_home' && this.returnSettleTimer) {
              clearTimeout(this.returnSettleTimer);
              this.returnSettleTimer = null;
            }
          },
          onNearHomeSlot: (payload) => {
            if (!this.stageVisible) return;
            const near = Boolean(payload.near);
            const entered = !this.nearHomeSlotDrag && near;
            this.nearHomeSlotDrag = near;
            if (entered) {
              this.showBubble(this.storyCopy.interactions.dragNearHomeBubble, 2_400);
              this.spawnParticles('sparkles', 4);
            }
          },
        });

        if (disposed) {
          cleanupEvents();
          return;
        }
        unlistenHostEvents = cleanupEvents;

        await tick();
        if (disposed) return;

        const hostState = await mascotStore.notifyPetWindowReady();
        if (disposed) return;
        if (hostState) {
          if (typeof hostState.logicalX === 'number' && typeof hostState.logicalY === 'number') {
            this.windowPosLogical = { x: hostState.logicalX, y: hostState.logicalY };
          }
          if (hostState.active && !hopOutReceived && this.entranceStage === 'hidden') {
            // 正常握手时 hop_out 事件在下一微任务到达并取消本定时器；仅当超时兜底已先显窗时接管入场。
            if (this.readyFallbackRevealTimer) clearTimeout(this.readyFallbackRevealTimer);
            this.readyFallbackRevealTimer = setTimeout(() => {
              this.readyFallbackRevealTimer = null;
              if (
                !disposed &&
                !hopOutReceived &&
                this.entranceStage === 'hidden' &&
                mascotStore.desktopState.active
              ) {
                this.triggerEntranceReveal(this.reducedMotion);
                this.playLandingArrival(true);
              }
            }, 120);
          }
        } else if (!this.tauriRuntime) {
          this.scheduleHitRegionsReport();
          this.scheduleDeferredSpritePredecode();
        }
      } catch (err) {
        if (!disposed) {
          const msg = err instanceof Error ? err.message : String(err);
          console.warn('[MascotPetController] mount failed:', msg);
        }
      }
    })();

    const handleGlobalPointerDown = (event: PointerEvent) => {
      if (!this.menuOpen || !this.menuHitEl) return;
      const target = event.target as Node | null;
      if (target && !this.menuHitEl.contains(target)) {
        this.menuOpen = false;
      }
    };

    const handleKeydown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && this.menuOpen) {
        this.menuOpen = false;
      }
    };

    const handleWindowResize = () => {
      this.charHitRect = null;
    };

    document.addEventListener('pointerdown', handleGlobalPointerDown);
    window.addEventListener('keydown', handleKeydown);
    window.addEventListener('resize', handleWindowResize);

    return () => {
      disposed = true;
      this.charHitRect = null;
      document.removeEventListener('pointerdown', handleGlobalPointerDown);
      window.removeEventListener('keydown', handleKeydown);
      window.removeEventListener('resize', handleWindowResize);
      this.cancelEntranceAnimation();
      if (this.cancelIdlePredecode) {
        this.cancelIdlePredecode();
        this.cancelIdlePredecode = null;
      }
      if (this.hitReportRaf !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(this.hitReportRaf);
        this.hitReportRaf = null;
      }
      if (this.bubbleTimer) clearTimeout(this.bubbleTimer);
      if (this.clickTimer) clearTimeout(this.clickTimer);
      if (this.landingPortalTimer) clearTimeout(this.landingPortalTimer);
      if (this.returnSettleTimer) clearTimeout(this.returnSettleTimer);
      if (this.readyFallbackRevealTimer) clearTimeout(this.readyFallbackRevealTimer);
      if (this.rafId !== null) cancelAnimationFrame(this.rafId);
      unlistenHostEvents?.();
      unmountStudioStores();
    };
  }

  private async requestAiMascotReply(): Promise<void> {
    if (!aiStore.status.enableMascotChat || !aiStore.hasTransport) return;
    const gen = ++this.aiInteractGen;
    try {
      const reply = await aiStore.interactMascot({
        interaction: 'pat',
        userMessage: null,
        recentLines: this.recentAiLines.slice(-5),
        context: buildAcousticContextFromSnapshot(deviceStore.snapshot, i18nStore.locale),
        allowFallback: true,
      });
      if (gen !== this.aiInteractGen || !reply || !reply.text.trim()) return;
      const text = reply.text.trim();
      this.recentAiLines = [...this.recentAiLines.slice(-4), text];
      const mappedPose = mapAiPoseToPetPose(reply.suggestedPose);
      if (mappedPose) {
        const stepped = stepPetMachine(
          this.machine,
          {
            type: 'hardware_reaction',
            pose: mappedPose,
            durationMs: 2_600,
            bubbleText: text,
          },
          this.buildPetContext(),
        );
        this.machine = stepped.next;
      }
      this.showBubble(text, 4_200);
    } catch {
      // AI 不可用/超时时保持已展示的本地确定性台词，绝不打断桌宠互动。
    }
  }

  triggerPatHead = (): void => {
    this.menuOpen = false;
    mascotStore.triggerTapReaction();
    const pool = [
      ...(mascotStore.customGreeting ? [mascotStore.customGreeting] : []),
      ...this.mascotCopy.tapLines,
    ];
    const line =
      pool[mascotStore.bubbleQuoteIndex % Math.max(1, pool.length)] ?? this.petCopy.hopOutGreeting;
    mascotStore.cycleBubbleQuote(pool.length);
    const res = stepPetMachine(
      this.machine,
      { type: 'pat_head', bubbleText: line },
      this.buildPetContext(),
    );
    this.machine = res.next;
    this.showBubble(line);
    this.spawnParticles('sparkles', 6);
    void this.requestAiMascotReply();
  };

  private triggerDoubleTapStarlightHop(): void {
    this.menuOpen = false;
    mascotStore.triggerTapReaction();
    const lines = this.storyCopy.interactions.doubleTapLines;
    const line = lines[this.doubleTapQuoteIdx % lines.length] ?? this.petCopy.hopOutGreeting;
    this.doubleTapQuoteIdx = (this.doubleTapQuoteIdx + 1) % lines.length;
    const res = stepPetMachine(
      this.machine,
      { type: 'double_tap_hop', bubbleText: line },
      this.buildPetContext(),
    );
    this.machine = res.next;
    this.showBubble(line, 3_600);
    this.spawnParticles('twirl_notes', 9);
  }

  triggerFunInteraction = (kind: MascotFunInteractionKind): void => {
    this.menuOpen = false;
    mascotStore.triggerTapReaction();
    const lines =
      kind === 'hot_cocoa'
        ? this.storyCopy.interactions.cocoaLines
        : this.storyCopy.interactions.earListenLines;
    const idx = kind === 'hot_cocoa' ? this.cocoaQuoteIdx : this.earListenQuoteIdx;
    const line = lines[idx % lines.length] ?? this.petCopy.hopOutGreeting;
    if (kind === 'hot_cocoa') {
      this.cocoaQuoteIdx = (this.cocoaQuoteIdx + 1) % lines.length;
    } else {
      this.earListenQuoteIdx = (this.earListenQuoteIdx + 1) % lines.length;
    }

    const res = stepPetMachine(
      this.machine,
      { type: 'fun_interaction', kind, bubbleText: line },
      this.buildPetContext(),
    );
    this.machine = res.next;
    this.showBubble(line, 4_000);
    this.spawnParticles(kind === 'hot_cocoa' ? 'hearts' : 'notes', 7);
  };

  handleRecallHomeFromMenu = (): void => {
    this.menuOpen = false;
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
    const speech = formatReturnSpeech(reason, i18nStore.m);
    this.showBubble(speech, 1_800);
    void mascotStore.recallFromDesktop({ reason });
  };

  handleToggleMuteFromMenu = (): void => {
    this.menuOpen = false;
    void deviceStore.toggleMute();
  };

  handleTogglePopoverFromMenu = (): void => {
    this.menuOpen = false;
    void mascotStore.toggleTrayPopoverWindow();
  };

  handleToggleRoamingFromMenu = (): void => {
    mascotStore.toggleDesktopRoaming();
    this.menuOpen = false;
  };

  handleOpenConsoleFromMenu = (): void => {
    this.menuOpen = false;
    void mascotStore.openMainWindow();
  };

  handleCharacterPointerDown = (event: PointerEvent): void => {
    if (event.button !== 0) return;
    this.menuOpen = false;
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    const hostX = mascotStore.desktopState.logicalX ?? this.windowPosLogical.x;
    const hostY = mascotStore.desktopState.logicalY ?? this.windowPosLogical.y;
    this.windowPosLogical = { x: hostX, y: hostY };
    this.pointerDrag = {
      startClientX: event.clientX,
      startClientY: event.clientY,
      startScreenX: event.screenX,
      startScreenY: event.screenY,
      startWinX: hostX,
      startWinY: hostY,
      lastScreenX: event.screenX,
      lastMoveTs: performance.now(),
      dragging: false,
    };
  };

  handleCharacterPointerMove = (event: PointerEvent): void => {
    // 轻追视线（未拖拽时复用缓存 DOMRect，避免悬浮 pointermove 连续回流）
    if (!this.pointerDrag && !this.reducedMotion && this.charHitEl) {
      if (!this.charHitRect) {
        this.charHitRect = this.charHitEl.getBoundingClientRect();
      }
      const r = this.charHitRect;
      if (r.width > 0 && r.height > 0) {
        this.gazeX = ((event.clientX - r.left) / r.width - 0.5) * 3.6;
        this.gazeY = ((event.clientY - r.top) / r.height - 0.5) * 2.4;
      }
      return;
    }

    if (!this.pointerDrag) return;
    const dx = event.screenX - this.pointerDrag.startScreenX;
    const dy = event.screenY - this.pointerDrag.startScreenY;
    const now = performance.now();

    if (!this.pointerDrag.dragging && Math.hypot(dx, dy) >= DRAG_THRESHOLD_PX) {
      this.pointerDrag.dragging = true;
      const res = stepPetMachine(this.machine, { type: 'drag_start' }, this.buildPetContext());
      this.machine = res.next;
      void mascotStore.setDragState(true, null, null);
    }

    if (this.pointerDrag.dragging) {
      const dtSec = Math.max(0.008, (now - this.pointerDrag.lastMoveTs) / 1_000);
      const vx = (event.screenX - this.pointerDrag.lastScreenX) / dtSec;
      this.pointerDrag.lastScreenX = event.screenX;
      this.pointerDrag.lastMoveTs = now;

      const res = stepPetMachine(
        this.machine,
        { type: 'drag_move', vxPxPerSec: vx },
        this.buildPetContext(),
      );
      this.machine = res.next;

      const nextX = this.pointerDrag.startWinX + dx;
      const nextY = this.pointerDrag.startWinY + dy;
      this.windowPosLogical = { x: nextX, y: nextY };
      void mascotStore.moveDesktop(nextX, nextY);
    }
  };

  handleCharacterPointerUp = async (event: PointerEvent): Promise<void> => {
    if (!this.pointerDrag) return;
    const target = event.currentTarget as HTMLElement;
    if (target.hasPointerCapture(event.pointerId)) {
      target.releasePointerCapture(event.pointerId);
    }
    const wasDragging = this.pointerDrag.dragging;
    this.pointerDrag = null;

    if (wasDragging) {
      this.nearHomeSlotDrag = false;
      let dockedToPopover = false;
      let dockEdge = null;
      try {
        const settled = await mascotStore.setDragState(
          false,
          this.windowPosLogical.x,
          this.windowPosLogical.y,
        );
        if (settled) {
          dockedToPopover = settled.dockedToPopover;
          dockEdge = settled.dockEdge;
          if (typeof settled.logicalX === 'number' && typeof settled.logicalY === 'number') {
            this.windowPosLogical = { x: settled.logicalX, y: settled.logicalY };
          }
          if (!settled.active) {
            return;
          }
        }
      } catch {
        // 保持当前位置
      }
      const screenH = typeof window !== 'undefined' ? window.screen?.availHeight || 900 : 900;
      const nearBottom = this.windowPosLogical.y + MASCOT_STAGE_HEIGHT >= screenH - 110;
      const res = stepPetMachine(
        this.machine,
        { type: 'drag_end', dockedToPopover, dockEdge, nearBottomEdge: nearBottom },
        this.buildPetContext(),
      );
      this.machine = res.next;
      return;
    }

    // 单击摸头 vs 双击星光小跳跃与旋转音符撒花
    if (this.clickTimer) {
      clearTimeout(this.clickTimer);
      this.clickTimer = null;
      this.triggerDoubleTapStarlightHop();
      return;
    }

    this.clickTimer = setTimeout(() => {
      this.clickTimer = null;
      this.triggerPatHead();
    }, 210);
  };

  handleCharacterPointerCancel = (event: PointerEvent): void => {
    if (!this.pointerDrag) return;
    const target = event.currentTarget as HTMLElement;
    if (target.hasPointerCapture(event.pointerId)) {
      target.releasePointerCapture(event.pointerId);
    }
    this.pointerDrag = null;
    this.nearHomeSlotDrag = false;
    void mascotStore.setDragState(false, this.windowPosLogical.x, this.windowPosLogical.y);
    const res = stepPetMachine(
      this.machine,
      { type: 'drag_end', dockedToPopover: false, dockEdge: null, nearBottomEdge: false },
      this.buildPetContext(),
    );
    this.machine = res.next;
  };

  handleCharacterPointerLeave = (): void => {
    this.charHitRect = null;
    this.gazeX = 0;
    this.gazeY = 0;
  };

  handleContextMenu = (event: MouseEvent): void => {
    event.preventDefault();
    this.menuOpen = !this.menuOpen;
  };
}

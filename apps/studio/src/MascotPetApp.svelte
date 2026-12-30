<script lang="ts">
import {
  ArrowDownLeft,
  Coffee,
  Footprints,
  Headphones,
  LayoutDashboard,
  PanelTop,
  Sparkles,
  Volume2,
  VolumeX,
} from '@lucide/svelte';
import { listen } from '@tauri-apps/api/event';
import { onMount, tick } from 'svelte';
import MascotCharacter from './components/mascot/MascotCharacter.svelte';
import type { MascotPose } from './components/mascot/mascot-art-palettes';
import { INPUT_SOURCE_MAP, VU_METER_CONFIG } from './lib/constants';
import {
  createInitialPetMachineState,
  isMascotReturnReason,
  isOtaPhaseActive,
  type MascotFunInteractionKind,
  type MascotNearHomeSlotEventDto,
  type MascotTransitionPhaseEventDto,
  resolveReturnReason,
  shouldRunParticleLoop,
  stepPetMachine,
} from './lib/mascot-pet-machine';
import {
  diffSnapshotToReaction,
  formatDepartureSpeech,
  formatReactionMessage,
  formatReturnSpeech,
} from './lib/mascot-reactions';
import {
  aiStore,
  deviceStore,
  i18nStore,
  mascotStore,
  mountStudioStores,
  otaStore,
  themeStore,
  unmountStudioStores,
} from './lib/stores';
import { buildAcousticContextFromSnapshot } from './lib/stores/ai.svelte';
import {
  MASCOT_NEAR_HOME_SLOT_EVENT,
  MASCOT_TRANSITION_PHASE_EVENT,
} from './lib/stores/mascot.svelte';
import { isTauriRuntime } from './lib/transport';
import type { MascotHitRectDto, StudioSnapshotDto } from './lib/types';

const STAGE_WIDTH = 260;
const STAGE_HEIGHT = 280;
const DRAG_THRESHOLD_PX = 5;
const BUBBLE_AUTO_HIDE_MS = 3_600;
const MACHINE_TICK_MS = 100;
const LANDING_PORTAL_MS = 560;

type ParticleBurstKind = 'notes' | 'sparkles' | 'hearts' | 'twirl_notes';

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  maxLife: number;
  size: number;
  glyph: string;
  color: string;
}

let stageEl: HTMLDivElement | null = null;
let charHitEl: HTMLButtonElement | null = null;
let bubbleHitEl = $state<HTMLDivElement | null>(null);
let menuHitEl = $state<HTMLDivElement | null>(null);
let canvasEl: HTMLCanvasElement | null = null;

let machine = $state(createInitialPetMachineState());
let bubbleText = $state<string | null>(null);
let menuOpen = $state(false);
let reducedMotion = $state(false);
let liveVuLevel = $state(0);
let gazeX = $state(0);
let gazeY = $state(0);
let landingPortalActive = $state(false);
let nearHomeSlotDrag = $state(false);

let bubbleTimer: ReturnType<typeof setTimeout> | null = null;
let clickTimer: ReturnType<typeof setTimeout> | null = null;
let landingPortalTimer: ReturnType<typeof setTimeout> | null = null;
let lastLandingBurstTs = 0;
let doubleTapQuoteIdx = 0;
let cocoaQuoteIdx = 0;
let earListenQuoteIdx = 0;
let aiInteractGen = 0;
let recentAiLines: string[] = [];
let prevSnapshot: StudioSnapshotDto | null = null;
let windowPosLogical = { x: 920, y: 460 };
let pointerDrag: {
  startClientX: number;
  startClientY: number;
  startScreenX: number;
  startScreenY: number;
  startWinX: number;
  startWinY: number;
  lastScreenX: number;
  lastMoveTs: number;
  dragging: boolean;
} | null = null;

let particles: Particle[] = [];
let rafId: number | null = null;
let lastNoteSpawnTs = 0;

let m = $derived(i18nStore.m);
let mascotCopy = $derived(m.easterEggs.mascot);
let storyCopy = $derived(m.mascot);
let petCopy = $derived(mascotCopy.desktopPet);
let personaCopy = $derived(mascotCopy.personas[mascotStore.persona]);
let displayName = $derived(mascotStore.name || personaCopy.name);
let activeLedHex = $derived(INPUT_SOURCE_MAP[deviceStore.snapshot.inputSource].ledColorHex);
let otaActive = $derived(isOtaPhaseActive(otaStore.otaProgress.phase));
let isReturningHome = $derived(machine.state === 'returning_home');

let expression = $derived(
  deviceStore.resolveMascotExpression({
    theme: themeStore.theme,
    otaPhase: otaStore.otaProgress.phase,
    vuLevel: liveVuLevel,
    audioReactive: mascotStore.audioReactive,
    tapped: mascotStore.tapActive,
  }),
);

function buildPetContext() {
  return {
    connected: deviceStore.snapshot.connected,
    muted: deviceStore.snapshot.muted,
    vuLevel: liveVuLevel,
    audioReactive: mascotStore.audioReactive,
    otaPhase: otaStore.otaProgress.phase,
    roamingEnabled: mascotStore.desktopRoaming,
    dockPopoverEnabled: mascotStore.desktopDockPopover,
    reducedMotion,
    now: new Date(),
  };
}

function showBubble(text: string | null, durationMs = BUBBLE_AUTO_HIDE_MS): void {
  if (!text) return;
  bubbleText = text;
  if (bubbleTimer) clearTimeout(bubbleTimer);
  bubbleTimer = setTimeout(() => {
    bubbleText = null;
    bubbleTimer = null;
    void reportHitRegions();
  }, durationMs);
  void tick().then(() => reportHitRegions());
}

function triggerLandingPortal(): void {
  if (reducedMotion) return;
  landingPortalActive = true;
  if (landingPortalTimer) clearTimeout(landingPortalTimer);
  landingPortalTimer = setTimeout(() => {
    landingPortalActive = false;
    landingPortalTimer = null;
  }, LANDING_PORTAL_MS);
}

function spawnParticles(kind: ParticleBurstKind, count = 5): void {
  if (reducedMotion) return;

  if (kind === 'twirl_notes') {
    const glyphs = ['♪', '♫', '✦', '✧'];
    const colors = [activeLedHex, '#38bdf8', '#fbbf24', '#f472b6'];
    for (let i = 0; i < count; i++) {
      const angle = (Math.PI * 2 * i) / Math.max(1, count);
      const speed = 1.05 + (i % 3) * 0.25;
      particles.push({
        x: 130 + Math.cos(angle) * 26,
        y: 162 + Math.sin(angle) * 14,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * 0.55 - 0.95,
        life: 0,
        maxLife: 48 + (i % 4) * 6,
        size: 12 + (i % 3) * 2,
        glyph: glyphs[i % glyphs.length] ?? '♪',
        color: colors[i % colors.length] ?? activeLedHex,
      });
    }
    ensureParticleLoop();
    return;
  }

  const glyphs =
    kind === 'notes' ? ['♪', '♫', '♩'] : kind === 'hearts' ? ['♡', '✦', '♡'] : ['✦', '✧', '♪'];
  const colors =
    kind === 'notes'
      ? [activeLedHex, '#38bdf8', '#f472b6']
      : kind === 'hearts'
        ? ['#fb7185', '#fbbf24', '#f472b6']
        : ['#f472b6', '#fbbf24', activeLedHex];

  for (let i = 0; i < count; i++) {
    particles.push({
      x: 112 + (Math.random() - 0.5) * 68,
      y: 136 + (Math.random() - 0.5) * 28,
      vx: (Math.random() - 0.5) * 0.8,
      vy: -(0.65 + Math.random() * 0.85),
      life: 0,
      maxLife: 48 + Math.round(Math.random() * 24),
      size: 11 + Math.round(Math.random() * 4),
      glyph: glyphs[i % glyphs.length] ?? '♪',
      color: colors[i % colors.length] ?? activeLedHex,
    });
  }
  ensureParticleLoop();
}

function ensureParticleLoop(): void {
  if (rafId !== null || typeof requestAnimationFrame !== 'function') return;
  const active = shouldRunParticleLoop({
    state: machine.state,
    vuLevel: liveVuLevel,
    audioReactive: mascotStore.audioReactive,
    muted: deviceStore.snapshot.muted,
    activeParticleCount: particles.length,
    reducedMotion,
  });
  if (!active) return;

  const stepFrame = (ts: number) => {
    const canvas = canvasEl;
    const ctx = canvas?.getContext('2d');
    if (ctx && canvas) {
      ctx.clearRect(0, 0, canvas.width, canvas.height);

      if (
        machine.state === 'music_groove' &&
        !deviceStore.snapshot.muted &&
        liveVuLevel >= 0.08 &&
        ts - lastNoteSpawnTs >= 620
      ) {
        lastNoteSpawnTs = ts;
        particles.push({
          x: 130 + (Math.random() - 0.5) * 58,
          y: 138,
          vx: (Math.random() - 0.5) * 0.55,
          vy: -(0.55 + Math.random() * 0.55),
          life: 0,
          maxLife: 56,
          size: 12,
          glyph: Math.random() > 0.5 ? '♪' : '♫',
          color: activeLedHex,
        });
      }

      const alive: Particle[] = [];
      for (const p of particles) {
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
      particles = alive;
    }

    const keepRunning = shouldRunParticleLoop({
      state: machine.state,
      vuLevel: liveVuLevel,
      audioReactive: mascotStore.audioReactive,
      muted: deviceStore.snapshot.muted,
      activeParticleCount: particles.length,
      reducedMotion,
    });
    if (keepRunning) {
      rafId = requestAnimationFrame(stepFrame);
    } else {
      rafId = null;
    }
  };

  rafId = requestAnimationFrame(stepFrame);
}

async function reportHitRegions(): Promise<void> {
  const transport = deviceStore.getTransport();
  if (!transport?.setMascotHitRegions || !stageEl) return;
  const stageRect = stageEl.getBoundingClientRect();
  const rects: MascotHitRectDto[] = [];

  for (const el of [charHitEl, bubbleHitEl, menuHitEl]) {
    if (!el) continue;
    const r = el.getBoundingClientRect();
    if (r.width > 1 && r.height > 1) {
      rects.push({
        x: Math.max(0, Math.floor(r.left - stageRect.left - 4)),
        y: Math.max(0, Math.floor(r.top - stageRect.top - 4)),
        width: Math.ceil(r.width + 8),
        height: Math.ceil(r.height + 8),
      });
    }
  }

  try {
    await transport.setMascotHitRegions(rects);
  } catch {
    // 非桌面或预览环境安全忽略
  }
}

function playLandingArrival(forceBubble = true): void {
  const now = performance.now();
  const recentlyBurst = now - lastLandingBurstTs < 480;
  lastLandingBurstTs = now;
  triggerLandingPortal();
  if (!recentlyBurst) {
    spawnParticles('twirl_notes', 8);
  }
  if (forceBubble && !recentlyBurst) {
    void mascotStore.reloadFromStorage('kv');
    const speech = formatDepartureSpeech(mascotStore.departureReason, m);
    const res = stepPetMachine(
      machine,
      { type: 'hop_out', greetingText: speech, reason: mascotStore.departureReason },
      buildPetContext(),
    );
    machine = res.next;
    showBubble(res.emitBubble ?? speech, 3_800);
  }
}

$effect(() => {
  const snap = deviceStore.snapshot;
  if (!snap.connected || snap.muted || snap.masterVolume === 0 || !mascotStore.audioReactive) {
    liveVuLevel = 0;
  } else if (snap.vu) {
    const raw = Math.max(snap.vu.left_peak, snap.vu.right_peak, snap.vu.average_peak);
    liveVuLevel = Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
  }

  // 忽略冷启动首帧占位快照（revision=0）向首次权威快照的初始化过渡，避免启动时误弹硬件变更气泡。
  const prev = prevSnapshot;
  prevSnapshot = snap;
  if (prev === null || (prev.revision === 0 && !isOtaPhaseActive(snap.ota.phase))) {
    return;
  }

  const reaction = diffSnapshotToReaction(prev, snap);
  if (reaction) {
    const msg = formatReactionMessage(reaction, m);
    const stepped = stepPetMachine(
      machine,
      {
        type: 'hardware_reaction',
        pose: reaction.pose,
        durationMs: reaction.durationMs,
        bubbleText: msg,
      },
      buildPetContext(),
    );
    machine = stepped.next;
    if (stepped.emitBubble) {
      showBubble(stepped.emitBubble);
    }
    if (reaction.particleKind === 'notes' || reaction.particleKind === 'sparkles') {
      spawnParticles(reaction.particleKind, 4);
    }
  }
});

$effect(() => {
  // 监听气泡与菜单显隐，自动刷新透明穿透命中区
  void bubbleText;
  void menuOpen;
  void tick().then(() => reportHitRegions());
});

onMount(() => {
  reducedMotion =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  let unlistenAnchor: (() => void) | null = null;
  let unlistenCommand: (() => void) | null = null;
  let unlistenTransition: (() => void) | null = null;
  let unlistenNearSlot: (() => void) | null = null;
  let disposed = false;

  void (async () => {
    await mountStudioStores('mascot');
    if (disposed) return;

    const transport = deviceStore.getTransport();
    if (transport?.subscribeMascotAnchor) {
      unlistenAnchor = await transport.subscribeMascotAnchor((anchor) => {
        const dockedMsg =
          anchor.recommendedDock?.edge === 'top_peek'
            ? petCopy.popoverDockedTop
            : petCopy.popoverDockedSide;
        const res = stepPetMachine(
          machine,
          {
            type: 'anchor_update',
            anchor,
            dockedText: dockedMsg,
            goodbyeText: petCopy.popoverGoodbye,
          },
          buildPetContext(),
        );
        machine = res.next;
        if (res.emitBubble) {
          showBubble(res.emitBubble, 2_800);
        }
      });
    }

    if (transport?.subscribeMascotCommand) {
      unlistenCommand = await transport.subscribeMascotCommand((cmd) => {
        if (cmd.action === 'hop_out') {
          if (typeof cmd.targetLogicalX === 'number' && typeof cmd.targetLogicalY === 'number') {
            windowPosLogical = { x: cmd.targetLogicalX, y: cmd.targetLogicalY };
          }
          playLandingArrival(true);
        } else if (cmd.action === 'return_home') {
          void mascotStore.reloadFromStorage('kv');
          const speech = formatReturnSpeech(mascotStore.returnReason, m);
          const res = stepPetMachine(
            machine,
            { type: 'return_home', reason: mascotStore.returnReason, goodbyeText: speech },
            buildPetContext(),
          );
          machine = res.next;
          showBubble(res.emitBubble ?? speech, 1_800);
        }
      });
    }

    if (isTauriRuntime()) {
      unlistenTransition = await listen<MascotTransitionPhaseEventDto>(
        MASCOT_TRANSITION_PHASE_EVENT,
        (event) => {
          const payload = event.payload;
          if (!payload) return;
          const stepped = stepPetMachine(
            machine,
            { type: 'transition_phase', phase: payload.phase, reason: payload.reason },
            buildPetContext(),
          );
          machine = stepped.next;

          if (payload.phase === 'landed') {
            playLandingArrival(true);
          } else if (payload.phase === 'returning') {
            void mascotStore.reloadFromStorage('kv');
            const reason = isMascotReturnReason(payload.reason)
              ? payload.reason
              : mascotStore.returnReason;
            const speech = formatReturnSpeech(reason, m);
            showBubble(speech, 1_800);
            spawnParticles('sparkles', 5);
          }
        },
      );

      unlistenNearSlot = await listen<MascotNearHomeSlotEventDto>(
        MASCOT_NEAR_HOME_SLOT_EVENT,
        (event) => {
          const near = Boolean(event.payload?.near);
          const entered = !nearHomeSlotDrag && near;
          nearHomeSlotDrag = near;
          if (entered) {
            showBubble(storyCopy.interactions.dragNearHomeBubble, 2_400);
            spawnParticles('sparkles', 4);
          }
        },
      );
    }

    if (transport?.notifyMascotReady) {
      const hostState = await transport.notifyMascotReady();
      if (typeof hostState.logicalX === 'number' && typeof hostState.logicalY === 'number') {
        windowPosLogical = { x: hostState.logicalX, y: hostState.logicalY };
      }
      mascotStore.syncDesktopStateFromHost(hostState);
    }
    await reportHitRegions();
  })();

  const handleGlobalPointerDown = (event: PointerEvent) => {
    if (!menuOpen || !menuHitEl) return;
    const target = event.target as Node | null;
    if (target && !menuHitEl.contains(target)) {
      menuOpen = false;
    }
  };

  const handleKeydown = (event: KeyboardEvent) => {
    if (event.key === 'Escape' && menuOpen) {
      menuOpen = false;
    }
  };

  document.addEventListener('pointerdown', handleGlobalPointerDown);
  window.addEventListener('keydown', handleKeydown);

  const tickTimer = setInterval(() => {
    const res = stepPetMachine(machine, { type: 'tick', dtMs: MACHINE_TICK_MS }, buildPetContext());
    machine = res.next;
    if (Math.abs(res.roamDeltaX) > 0.25 && !mascotStore.desktopState.isWayland) {
      windowPosLogical = {
        x: windowPosLogical.x + res.roamDeltaX,
        y: windowPosLogical.y,
      };
      const transport = deviceStore.getTransport();
      void transport?.moveDesktopMascot?.(windowPosLogical.x, windowPosLogical.y);
    }
    ensureParticleLoop();
  }, MACHINE_TICK_MS);

  return () => {
    disposed = true;
    document.removeEventListener('pointerdown', handleGlobalPointerDown);
    window.removeEventListener('keydown', handleKeydown);
    clearInterval(tickTimer);
    if (bubbleTimer) clearTimeout(bubbleTimer);
    if (clickTimer) clearTimeout(clickTimer);
    if (landingPortalTimer) clearTimeout(landingPortalTimer);
    if (rafId !== null) cancelAnimationFrame(rafId);
    unlistenAnchor?.();
    unlistenCommand?.();
    unlistenTransition?.();
    unlistenNearSlot?.();
    unmountStudioStores();
  };
});

function mapAiPoseToPetPose(suggestedPose: string | null | undefined): MascotPose | null {
  switch (suggestedPose) {
    case 'sparkle':
    case 'happy':
      return 'happy_tap';
    case 'listen':
    case 'groove':
      return 'listen_groove';
    case 'sleepy':
      return 'sit_sleep';
    case 'guard':
      return 'guard_focus';
    default:
      return null;
  }
}

async function requestAiMascotReply(): Promise<void> {
  if (!aiStore.status.enableMascotChat || !aiStore.hasTransport) return;
  const gen = ++aiInteractGen;
  try {
    const reply = await aiStore.interactMascot({
      interaction: 'pat',
      userMessage: null,
      recentLines: recentAiLines.slice(-5),
      context: buildAcousticContextFromSnapshot(deviceStore.snapshot, i18nStore.locale),
      allowFallback: true,
    });
    if (gen !== aiInteractGen || !reply || !reply.text.trim()) return;
    const text = reply.text.trim();
    recentAiLines = [...recentAiLines.slice(-4), text];
    const mappedPose = mapAiPoseToPetPose(reply.suggestedPose);
    if (mappedPose) {
      const stepped = stepPetMachine(
        machine,
        {
          type: 'hardware_reaction',
          pose: mappedPose,
          durationMs: 2_600,
          bubbleText: text,
        },
        buildPetContext(),
      );
      machine = stepped.next;
    }
    showBubble(text, 4_200);
  } catch {
    // AI 不可用/超时时保持已展示的本地确定性台词，绝不打断桌宠互动。
  }
}

function triggerPatHead(): void {
  menuOpen = false;
  mascotStore.triggerTapReaction();
  const pool = [
    ...(mascotStore.customGreeting ? [mascotStore.customGreeting] : []),
    ...mascotCopy.tapLines,
  ];
  const line =
    pool[mascotStore.bubbleQuoteIndex % Math.max(1, pool.length)] ?? petCopy.hopOutGreeting;
  mascotStore.cycleBubbleQuote(pool.length);
  const res = stepPetMachine(machine, { type: 'pat_head', bubbleText: line }, buildPetContext());
  machine = res.next;
  showBubble(line);
  spawnParticles('sparkles', 6);
  void requestAiMascotReply();
}

function triggerDoubleTapStarlightHop(): void {
  menuOpen = false;
  mascotStore.triggerTapReaction();
  const lines = storyCopy.interactions.doubleTapLines;
  const line = lines[doubleTapQuoteIdx % lines.length] ?? petCopy.hopOutGreeting;
  doubleTapQuoteIdx = (doubleTapQuoteIdx + 1) % lines.length;
  const res = stepPetMachine(
    machine,
    { type: 'double_tap_hop', bubbleText: line },
    buildPetContext(),
  );
  machine = res.next;
  showBubble(line, 3_600);
  spawnParticles('twirl_notes', 9);
}

function triggerFunInteraction(kind: MascotFunInteractionKind): void {
  menuOpen = false;
  mascotStore.triggerTapReaction();
  const lines =
    kind === 'hot_cocoa'
      ? storyCopy.interactions.cocoaLines
      : storyCopy.interactions.earListenLines;
  const idx = kind === 'hot_cocoa' ? cocoaQuoteIdx : earListenQuoteIdx;
  const line = lines[idx % lines.length] ?? petCopy.hopOutGreeting;
  if (kind === 'hot_cocoa') {
    cocoaQuoteIdx = (cocoaQuoteIdx + 1) % lines.length;
  } else {
    earListenQuoteIdx = (earListenQuoteIdx + 1) % lines.length;
  }

  const res = stepPetMachine(
    machine,
    { type: 'fun_interaction', kind, bubbleText: line },
    buildPetContext(),
  );
  machine = res.next;
  showBubble(line, 4_000);
  spawnParticles(kind === 'hot_cocoa' ? 'hearts' : 'notes', 7);
}

function handleRecallHomeFromMenu(): void {
  menuOpen = false;
  const reason = resolveReturnReason({
    connected: deviceStore.snapshot.connected,
    muted: deviceStore.snapshot.muted,
    vuLevel: liveVuLevel,
    audioReactive: mascotStore.audioReactive,
    activeSection: deviceStore.activeSection,
    otaPhase: otaStore.otaProgress.phase,
    pureMonitorMode: themeStore.pureMonitorMode,
    now: new Date(),
  });
  const speech = formatReturnSpeech(reason, m);
  showBubble(speech, 1_800);
  void mascotStore.recallFromDesktop({ reason });
}

function handleCharacterPointerDown(event: PointerEvent): void {
  if (event.button !== 0) return;
  menuOpen = false;
  const target = event.currentTarget as HTMLElement;
  target.setPointerCapture(event.pointerId);
  const hostX = mascotStore.desktopState.logicalX ?? windowPosLogical.x;
  const hostY = mascotStore.desktopState.logicalY ?? windowPosLogical.y;
  windowPosLogical = { x: hostX, y: hostY };
  pointerDrag = {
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
}

function handleCharacterPointerMove(event: PointerEvent): void {
  // 轻追视线（未拖拽时）
  if (!pointerDrag && !reducedMotion && charHitEl) {
    const r = charHitEl.getBoundingClientRect();
    if (r.width > 0 && r.height > 0) {
      gazeX = ((event.clientX - r.left) / r.width - 0.5) * 3.6;
      gazeY = ((event.clientY - r.top) / r.height - 0.5) * 2.4;
    }
    return;
  }

  if (!pointerDrag) return;
  const dx = event.screenX - pointerDrag.startScreenX;
  const dy = event.screenY - pointerDrag.startScreenY;
  const now = performance.now();

  if (!pointerDrag.dragging && Math.hypot(dx, dy) >= DRAG_THRESHOLD_PX) {
    pointerDrag.dragging = true;
    const res = stepPetMachine(machine, { type: 'drag_start' }, buildPetContext());
    machine = res.next;
    const transport = deviceStore.getTransport();
    void transport?.setMascotDragState?.(true, null, null);
  }

  if (pointerDrag.dragging) {
    const dtSec = Math.max(0.008, (now - pointerDrag.lastMoveTs) / 1_000);
    const vx = (event.screenX - pointerDrag.lastScreenX) / dtSec;
    pointerDrag.lastScreenX = event.screenX;
    pointerDrag.lastMoveTs = now;

    const res = stepPetMachine(machine, { type: 'drag_move', vxPxPerSec: vx }, buildPetContext());
    machine = res.next;

    const nextX = pointerDrag.startWinX + dx;
    const nextY = pointerDrag.startWinY + dy;
    windowPosLogical = { x: nextX, y: nextY };
    const transport = deviceStore.getTransport();
    void transport?.moveDesktopMascot?.(nextX, nextY);
  }
}

async function handleCharacterPointerUp(event: PointerEvent): Promise<void> {
  if (!pointerDrag) return;
  const target = event.currentTarget as HTMLElement;
  if (target.hasPointerCapture(event.pointerId)) {
    target.releasePointerCapture(event.pointerId);
  }
  const wasDragging = pointerDrag.dragging;
  pointerDrag = null;

  if (wasDragging) {
    nearHomeSlotDrag = false;
    const transport = deviceStore.getTransport();
    let dockedToPopover = false;
    let dockEdge = null;
    if (transport?.setMascotDragState) {
      try {
        const settled = await transport.setMascotDragState(
          false,
          windowPosLogical.x,
          windowPosLogical.y,
        );
        mascotStore.syncDesktopStateFromHost(settled);
        dockedToPopover = settled.dockedToPopover;
        dockEdge = settled.dockEdge;
        if (typeof settled.logicalX === 'number' && typeof settled.logicalY === 'number') {
          windowPosLogical = { x: settled.logicalX, y: settled.logicalY };
        }
        if (!settled.active) {
          return;
        }
      } catch {
        // 保持当前位置
      }
    }
    const screenH = typeof window !== 'undefined' ? window.screen?.availHeight || 900 : 900;
    const nearBottom = windowPosLogical.y + STAGE_HEIGHT >= screenH - 110;
    const res = stepPetMachine(
      machine,
      { type: 'drag_end', dockedToPopover, dockEdge, nearBottomEdge: nearBottom },
      buildPetContext(),
    );
    machine = res.next;
    return;
  }

  // 单击摸头 vs 双击星光小跳跃与旋转音符撒花
  if (clickTimer) {
    clearTimeout(clickTimer);
    clickTimer = null;
    triggerDoubleTapStarlightHop();
    return;
  }

  clickTimer = setTimeout(() => {
    clickTimer = null;
    triggerPatHead();
  }, 210);
}

function handleCharacterPointerCancel(event: PointerEvent): void {
  if (!pointerDrag) return;
  const target = event.currentTarget as HTMLElement;
  if (target.hasPointerCapture(event.pointerId)) {
    target.releasePointerCapture(event.pointerId);
  }
  pointerDrag = null;
  nearHomeSlotDrag = false;
  const transport = deviceStore.getTransport();
  void transport?.setMascotDragState?.(false, windowPosLogical.x, windowPosLogical.y);
  const res = stepPetMachine(
    machine,
    { type: 'drag_end', dockedToPopover: false, dockEdge: null, nearBottomEdge: false },
    buildPetContext(),
  );
  machine = res.next;
}

function handleContextMenu(event: MouseEvent): void {
  event.preventDefault();
  menuOpen = !menuOpen;
}
</script>

<!-- 260×280 纯透明独立桌面桌宠舞台：上方预留 88px 玻璃对话气泡，底部居中 184×184 角色舞台 -->
<div
  bind:this={stageEl}
  data-testid="desktop-mascot-stage"
  class="relative h-[280px] w-[260px] overflow-hidden bg-transparent select-none"
  style={`opacity:${mascotStore.floatingOpacity};`}
>
  <!-- 音频律动音符、星光与热可可爱心粒子 Canvas（空闲自动停止 RAF，0% CPU） -->
  <canvas
    bind:this={canvasEl}
    width={STAGE_WIDTH}
    height={STAGE_HEIGHT}
    class="pointer-events-none absolute inset-0 z-20 h-full w-full"
    aria-hidden="true"
  ></canvas>

  <!-- 顶部克制玻璃对话气泡 -->
  {#if bubbleText && !menuOpen}
    <div
      bind:this={bubbleHitEl}
      data-mascot-hit="bubble"
      role="status"
      class="pet-glass-bubble absolute top-2 right-3 left-3 z-30 rounded-2xl px-3 py-2 text-[11px] leading-snug text-studio-ink"
    >
      <div class="flex items-center justify-between gap-1.5">
        <span class="inline-flex min-w-0 items-center gap-1 text-[10px] font-semibold text-accent-cyan">
          <Sparkles class="h-3 w-3 shrink-0" />
          <span class="truncate">{displayName}</span>
        </span>
        {#if deviceStore.isOnline}
          <span class="shrink-0 font-mono text-[9px] text-studio-subtle tabular-nums">
            {deviceStore.snapshot.muted
              ? mascotCopy.expressions.muted.chip
              : `${deviceStore.snapshot.masterVolume}/${deviceStore.snapshot.masterVolumeMax}`}
          </span>
        {/if}
      </div>
      <p class="mt-1 line-clamp-2 text-[11px] text-studio-muted">{bubbleText}</p>
    </div>
  {/if}

  <!-- 右键精致毛玻璃快捷菜单（高可读高密度，完全落于 260×280 舞台内零溢出） -->
  {#if menuOpen}
    <div
      bind:this={menuHitEl}
      data-mascot-hit="menu"
      role="menu"
      aria-label={petCopy.menuAriaLabel}
      class="pet-context-menu absolute top-2 right-3 left-3 z-40 rounded-2xl p-1.5 text-[11px] font-medium text-studio-ink"
    >
      <!-- 趣味二次元双列互动胶囊（递热可可 / 贴耳试听） -->
      <div class="mb-1 grid grid-cols-2 gap-1">
        <button
          type="button"
          role="menuitem"
          disabled={otaActive}
          aria-label={storyCopy.interactions.menuOfferCocoaAria}
          onclick={() => triggerFunInteraction('hot_cocoa')}
          class="pet-menu-item pet-menu-item-fun flex items-center justify-center gap-1 rounded-xl px-2 py-1 text-[10.5px] font-semibold text-accent-amber disabled:cursor-not-allowed disabled:text-studio-disabled"
        >
          <Coffee class="h-3 w-3 shrink-0" />
          <span class="truncate">{storyCopy.interactions.menuOfferCocoa}</span>
        </button>

        <button
          type="button"
          role="menuitem"
          disabled={otaActive}
          aria-label={storyCopy.interactions.menuEarListenAria}
          onclick={() => triggerFunInteraction('ear_listen')}
          class="pet-menu-item pet-menu-item-fun flex items-center justify-center gap-1 rounded-xl px-2 py-1 text-[10.5px] font-semibold text-accent-cyan disabled:cursor-not-allowed disabled:text-studio-disabled"
        >
          <Headphones class="h-3 w-3 shrink-0" />
          <span class="truncate">{storyCopy.interactions.menuEarListen}</span>
        </button>
      </div>

      <button
        type="button"
        role="menuitem"
        onclick={triggerPatHead}
        class="pet-menu-item flex w-full items-center gap-2 rounded-xl px-2.5 py-1 text-left"
      >
        <Sparkles class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
        <span>{petCopy.menuPatHead}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        disabled={!deviceStore.canControlMasterVolume || otaActive}
        title={deviceStore.canControlMasterVolume
          ? undefined
          : mascotCopy.bubble.muteUnavailableTooltip}
        onclick={() => {
          menuOpen = false;
          void deviceStore.toggleMute();
        }}
        class="pet-menu-item flex w-full items-center gap-2 rounded-xl px-2.5 py-1 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
      >
        {#if deviceStore.snapshot.muted}
          <Volume2 class="h-3.5 w-3.5 shrink-0 text-accent-emerald" />
          <span>{petCopy.menuUnmute}</span>
        {:else}
          <VolumeX class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
          <span>{petCopy.menuMute}</span>
        {/if}
      </button>

      <button
        type="button"
        role="menuitem"
        disabled={otaActive}
        onclick={() => {
          menuOpen = false;
          void deviceStore.getTransport()?.toggleTrayPopoverWindow?.();
        }}
        class="pet-menu-item flex w-full items-center gap-2 rounded-xl px-2.5 py-1 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
      >
        <PanelTop class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
        <span>{petCopy.menuTogglePopover}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        disabled={otaActive}
        onclick={() => {
          mascotStore.toggleDesktopRoaming();
          menuOpen = false;
        }}
        class="pet-menu-item flex w-full items-center gap-2 rounded-xl px-2.5 py-1 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
      >
        <Footprints class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
        <span>{mascotStore.desktopRoaming ? petCopy.menuRoamingOn : petCopy.menuRoamingOff}</span>
      </button>

      <div class="my-1 border-t border-studio-border/80"></div>

      <button
        type="button"
        role="menuitem"
        disabled={otaActive}
        onclick={() => {
          menuOpen = false;
          void deviceStore.getTransport()?.openMainWindow();
        }}
        class="pet-menu-item flex w-full items-center gap-2 rounded-xl px-2.5 py-1 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
      >
        <LayoutDashboard class="h-3.5 w-3.5 shrink-0 text-studio-muted" />
        <span>{petCopy.menuOpenConsole}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        onclick={handleRecallHomeFromMenu}
        class="pet-menu-item pet-menu-item-accent flex w-full items-center gap-2 rounded-xl px-2.5 py-1 text-left font-semibold text-accent-cyan"
      >
        <ArrowDownLeft class="h-3.5 w-3.5 shrink-0" />
        <span>{petCopy.menuRecallHome}</span>
      </button>
    </div>
  {/if}

  <!-- 底部居中 1:1 二次元角色交互区（定位层与动画层分离，严守零双重变换与零裁切溢出） -->
  <button
    bind:this={charHitEl}
    data-mascot-hit="character"
    type="button"
    aria-label={petCopy.stageAriaLabel}
    onpointerdown={handleCharacterPointerDown}
    onpointermove={handleCharacterPointerMove}
    onpointerup={(e) => void handleCharacterPointerUp(e)}
    onpointercancel={handleCharacterPointerCancel}
    onpointerleave={() => {
      gazeX = 0;
      gazeY = 0;
    }}
    oncontextmenu={handleContextMenu}
    class={`absolute bottom-1 left-1/2 z-10 flex h-[184px] w-[184px] -translate-x-1/2 items-center justify-center bg-transparent p-0 focus-visible:outline-none ${
      machine.state === 'dragging' ? 'cursor-grabbing' : 'cursor-grab'
    }`}
  >
    <!-- 着陆 / 回巢瞬间的脚底星月传送光环与 4 颗矢量星芒音符 -->
    {#if (landingPortalActive || isReturningHome) && !reducedMotion}
      <svg
        viewBox="0 0 184 184"
        class={[
          'pointer-events-none absolute inset-0 z-20 h-full w-full overflow-visible',
          isReturningHome ? 'pet-portal-gather' : 'pet-portal-land',
        ]}
        aria-hidden="true"
      >
        <ellipse
          cx="92"
          cy="166"
          rx="66"
          ry="15"
          fill="none"
          stroke={activeLedHex}
          stroke-width="2.2"
          stroke-dasharray="9 5"
        />
        <ellipse
          cx="92"
          cy="166"
          rx="42"
          ry="9"
          fill="none"
          stroke="var(--color-accent-amber)"
          stroke-width="1.5"
          opacity="0.92"
        />
        <polygon
          points="32,126 35,132 41,135 35,138 32,144 29,138 23,135 29,132"
          fill="var(--color-accent-cyan)"
        />
        <polygon
          points="152,118 154.5,123.5 160,126 154.5,128.5 152,134 149.5,128.5 144,126 149.5,123.5"
          fill="var(--color-accent-amber)"
        />
        <text x="44" y="106" fill={activeLedHex} font-size="14" font-weight="700">♪</text>
        <text x="132" y="102" fill="var(--color-accent-rose)" font-size="13" font-weight="700">♫</text>
      </svg>
    {/if}

    <!-- 角色物理演出层（着陆 Q 弹 / 回巢轻蹲起跳 / 双击星光小跳跃） -->
    <div
      class={[
        'pet-stage-fx relative h-full w-full',
        !reducedMotion && landingPortalActive && 'pet-landing-jelly',
        !reducedMotion && isReturningHome && 'pet-return-leap',
        !reducedMotion && machine.sparkleHopActive && 'pet-sparkle-hop',
      ]}
    >
      <MascotCharacter
        variant="pet"
        persona={mascotStore.persona}
        {expression}
        pose={machine.pose}
        facing={machine.facing}
        theme={themeStore.theme}
        ledColorHex={activeLedHex}
        customAvatar={mascotStore.customAvatar}
        vuLevel={liveVuLevel}
        audioReactive={mascotStore.audioReactive}
        tapped={mascotStore.tapActive}
        {gazeX}
        {gazeY}
        dragTiltDeg={machine.dragTiltDeg}
        {reducedMotion}
        isNightSleep={machine.isNightSleep}
        ariaLabel={displayName}
        class="h-full w-full"
      />
    </div>
  </button>
</div>

<style>
  .pet-stage-fx {
    transform-origin: 50% 92%;
  }

  .pet-landing-jelly {
    animation: pet-stage-land-jelly 440ms cubic-bezier(0.22, 1.45, 0.36, 1);
  }

  .pet-return-leap {
    animation: pet-stage-return-leap 340ms cubic-bezier(0.4, 0, 0.2, 1) forwards;
  }

  .pet-sparkle-hop {
    animation: pet-stage-sparkle-hop 540ms cubic-bezier(0.22, 1.35, 0.36, 1) 2;
  }

  .pet-portal-land {
    transform-origin: 50% 90%;
    animation: pet-portal-ring-fade 560ms ease-out forwards;
  }

  .pet-portal-gather {
    transform-origin: 50% 90%;
    animation: pet-portal-ring-gather 340ms ease-in forwards;
  }

  .pet-glass-bubble {
    border: 1px solid color-mix(in oklab, var(--color-accent-cyan) 44%, var(--color-studio-border));
    background-color: color-mix(in oklab, var(--color-studio-surface) 93%, var(--color-studio-bg));
    -webkit-backdrop-filter: blur(20px) saturate(155%);
    backdrop-filter: blur(20px) saturate(155%);
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 22%, transparent),
      0 12px 26px -10px color-mix(in oklab, #02040a 62%, transparent);
  }

  .pet-context-menu {
    border: 1px solid color-mix(in oklab, var(--color-studio-border) 86%, #ffffff 14%);
    background-color: color-mix(in oklab, var(--color-studio-surface) 94%, var(--color-studio-bg));
    -webkit-backdrop-filter: blur(22px) saturate(165%);
    backdrop-filter: blur(22px) saturate(165%);
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 24%, transparent),
      inset 0 -1px 0 0 color-mix(in oklab, var(--color-studio-border-soft) 70%, transparent),
      0 18px 36px -10px color-mix(in oklab, #02040a 72%, transparent),
      0 4px 12px -4px color-mix(in oklab, #02040a 42%, transparent);
  }

  .pet-menu-item {
    transition:
      background-color 140ms ease,
      transform 140ms cubic-bezier(0.22, 1, 0.36, 1),
      color 140ms ease;
  }

  .pet-menu-item:hover:not(:disabled) {
    background-color: color-mix(in oklab, var(--color-studio-elevated) 84%, transparent);
  }

  @media (hover: hover) and (pointer: fine) {
    .pet-menu-item:hover:not(:disabled) {
      transform: translateX(1.5px);
    }
  }

  .pet-menu-item:active:not(:disabled) {
    transform: scale(0.985);
  }

  .pet-menu-item-fun {
    background-color: color-mix(in oklab, var(--color-studio-panel) 80%, transparent);
    border: 1px solid color-mix(in oklab, var(--color-studio-border) 75%, transparent);
  }

  .pet-menu-item-fun:hover:not(:disabled) {
    background-color: color-mix(in oklab, var(--color-studio-elevated) 92%, transparent);
  }

  .pet-menu-item-accent {
    background-color: color-mix(in oklab, var(--color-accent-cyan) 12%, transparent);
  }

  .pet-menu-item-accent:hover:not(:disabled) {
    background-color: color-mix(in oklab, var(--color-accent-cyan) 22%, transparent);
  }

  @keyframes pet-stage-land-jelly {
    0% {
      transform: translateY(-10px) scaleX(0.93) scaleY(1.08);
    }
    38% {
      transform: translateY(2px) scaleX(1.09) scaleY(0.89);
    }
    70% {
      transform: translateY(-3px) scaleX(0.97) scaleY(1.03);
    }
    100% {
      transform: translateY(0) scaleX(1) scaleY(1);
    }
  }

  @keyframes pet-stage-return-leap {
    0% {
      transform: translateY(0) scaleX(1) scaleY(1);
      opacity: 1;
    }
    32% {
      transform: translateY(4px) scaleX(1.08) scaleY(0.9);
      opacity: 1;
    }
    100% {
      transform: translateY(-16px) scaleX(0.9) scaleY(1.06);
      opacity: 0.85;
    }
  }

  @keyframes pet-stage-sparkle-hop {
    0%,
    100% {
      transform: translateY(0) scaleX(1) scaleY(1) rotate(0deg);
    }
    24% {
      transform: translateY(3px) scaleX(1.06) scaleY(0.92) rotate(-2deg);
    }
    54% {
      transform: translateY(-14px) scaleX(0.96) scaleY(1.05) rotate(3deg);
    }
    82% {
      transform: translateY(1px) scaleX(1.04) scaleY(0.96) rotate(-1deg);
    }
  }

  @keyframes pet-portal-ring-fade {
    0% {
      transform: scale(0.75);
      opacity: 0.95;
    }
    50% {
      transform: scale(1.08);
      opacity: 0.82;
    }
    100% {
      transform: scale(1.24);
      opacity: 0;
    }
  }

  @keyframes pet-portal-ring-gather {
    0% {
      transform: scale(1.18);
      opacity: 0.2;
    }
    55% {
      transform: scale(0.95);
      opacity: 0.95;
    }
    100% {
      transform: scale(0.55);
      opacity: 0.1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pet-landing-jelly,
    .pet-return-leap,
    .pet-sparkle-hop,
    .pet-portal-land,
    .pet-portal-gather {
      animation: none;
    }
  }
</style>

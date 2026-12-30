<script lang="ts">
import {
  ArrowDownLeft,
  Footprints,
  LayoutDashboard,
  PanelTop,
  Sparkles,
  Volume2,
  VolumeX,
} from '@lucide/svelte';
import { onMount, tick } from 'svelte';
import MascotCharacter from './components/mascot/MascotCharacter.svelte';
import type { MascotPose } from './components/mascot/mascot-art-palettes';
import { INPUT_SOURCE_MAP, VU_METER_CONFIG } from './lib/constants';
import {
  createInitialPetMachineState,
  isOtaPhaseActive,
  shouldRunParticleLoop,
  stepPetMachine,
} from './lib/mascot-pet-machine';
import { diffSnapshotToReaction, formatReactionMessage } from './lib/mascot-reactions';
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
import type { MascotHitRectDto, StudioSnapshotDto } from './lib/types';

const STAGE_WIDTH = 260;
const STAGE_HEIGHT = 280;
const DRAG_THRESHOLD_PX = 5;
const BUBBLE_AUTO_HIDE_MS = 3_500;
const MACHINE_TICK_MS = 100;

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

let bubbleTimer: ReturnType<typeof setTimeout> | null = null;
let clickTimer: ReturnType<typeof setTimeout> | null = null;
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
let petCopy = $derived(mascotCopy.desktopPet);
let personaCopy = $derived(mascotCopy.personas[mascotStore.persona]);
let displayName = $derived(mascotStore.name || personaCopy.name);
let activeLedHex = $derived(INPUT_SOURCE_MAP[deviceStore.snapshot.inputSource].ledColorHex);
let otaActive = $derived(isOtaPhaseActive(otaStore.otaProgress.phase));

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

function spawnParticles(kind: 'notes' | 'sparkles', count = 5): void {
  if (reducedMotion) return;
  const glyphs = kind === 'notes' ? ['♪', '♫', '♩'] : ['✦', '✧', '♡'];
  const colors =
    kind === 'notes' ? [activeLedHex, '#38bdf8', '#f472b6'] : ['#f472b6', '#fbbf24', activeLedHex];
  for (let i = 0; i < count; i++) {
    particles.push({
      x: 112 + (Math.random() - 0.5) * 68,
      y: 132 + (Math.random() - 0.5) * 28,
      vx: (Math.random() - 0.5) * 0.75,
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
          const alpha = Math.sin((p.life / p.maxLife) * Math.PI) * 0.9;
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

$effect(() => {
  const snap = deviceStore.snapshot;
  if (!snap.connected || snap.muted || snap.masterVolume === 0 || !mascotStore.audioReactive) {
    liveVuLevel = 0;
  } else if (snap.vu) {
    const raw = Math.max(snap.vu.left_peak, snap.vu.right_peak, snap.vu.average_peak);
    liveVuLevel = Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
  }

  const reaction = diffSnapshotToReaction(prevSnapshot, snap);
  prevSnapshot = snap;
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
          const res = stepPetMachine(
            machine,
            { type: 'hop_out', greetingText: petCopy.hopOutGreeting },
            buildPetContext(),
          );
          machine = res.next;
          showBubble(res.emitBubble, 3_600);
          spawnParticles('sparkles', 6);
        } else if (cmd.action === 'return_home') {
          const res = stepPetMachine(machine, { type: 'return_home' }, buildPetContext());
          machine = res.next;
        }
      });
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
    if (rafId !== null) cancelAnimationFrame(rafId);
    unlistenAnchor?.();
    unlistenCommand?.();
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

  // 单击摸头 vs 双击唤出/收起托盘悬浮窗
  if (clickTimer) {
    clearTimeout(clickTimer);
    clickTimer = null;
    const transport = deviceStore.getTransport();
    void transport?.toggleTrayPopoverWindow?.();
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

<!-- 260×280 纯透明独立桌面桌宠舞台：上方预留 88px 玻璃对话气泡，底部居中 168×176 3头身精绘角色 -->
<div
  bind:this={stageEl}
  data-testid="desktop-mascot-stage"
  class="relative h-[280px] w-[260px] overflow-hidden bg-transparent select-none"
  style={`opacity:${mascotStore.floatingOpacity};`}
>
  <!-- 音频律动音符与星光粒子 Canvas（空闲自动停止 RAF，0% CPU） -->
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
      class="studio-surface-glass absolute top-2 right-3 left-3 z-30 rounded-2xl border border-accent-cyan/40 bg-studio-surface/92 px-3 py-2 text-[11px] leading-snug text-studio-ink shadow-lg backdrop-blur-md"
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

  <!-- 右键精致毛玻璃快捷菜单（严格受 capabilities 能力门控，绝不暴露高危指令） -->
  {#if menuOpen}
    <div
      bind:this={menuHitEl}
      data-mascot-hit="menu"
      role="menu"
      aria-label={petCopy.menuAriaLabel}
      class="studio-surface-glass absolute top-3 right-5 left-5 z-40 rounded-2xl border border-studio-border bg-studio-surface/96 p-1.5 text-[11px] text-studio-ink shadow-2xl backdrop-blur-md"
    >
      <button
        type="button"
        role="menuitem"
        onclick={triggerPatHead}
        class="flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-left transition-colors hover:bg-studio-panel"
      >
        <Sparkles class="h-3.5 w-3.5 text-accent-rose" />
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
        class="flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-left transition-colors hover:bg-studio-panel disabled:cursor-not-allowed disabled:opacity-45"
      >
        {#if deviceStore.snapshot.muted}
          <Volume2 class="h-3.5 w-3.5 text-accent-emerald" />
          <span>{petCopy.menuUnmute}</span>
        {:else}
          <VolumeX class="h-3.5 w-3.5 text-accent-rose" />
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
        class="flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-left transition-colors hover:bg-studio-panel disabled:cursor-not-allowed disabled:opacity-45"
      >
        <PanelTop class="h-3.5 w-3.5 text-accent-cyan" />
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
        class="flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-left transition-colors hover:bg-studio-panel disabled:cursor-not-allowed disabled:opacity-45"
      >
        <Footprints class="h-3.5 w-3.5 text-accent-amber" />
        <span>{mascotStore.desktopRoaming ? petCopy.menuRoamingOn : petCopy.menuRoamingOff}</span>
      </button>

      <div class="my-1 border-t border-studio-border-soft"></div>

      <button
        type="button"
        role="menuitem"
        disabled={otaActive}
        onclick={() => {
          menuOpen = false;
          void deviceStore.getTransport()?.openMainWindow();
        }}
        class="flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-left transition-colors hover:bg-studio-panel disabled:cursor-not-allowed disabled:opacity-45"
      >
        <LayoutDashboard class="h-3.5 w-3.5 text-studio-muted" />
        <span>{petCopy.menuOpenConsole}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        onclick={() => {
          menuOpen = false;
          void mascotStore.recallFromDesktop();
        }}
        class="flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-left text-accent-cyan transition-colors hover:bg-studio-panel"
      >
        <ArrowDownLeft class="h-3.5 w-3.5" />
        <span>{petCopy.menuRecallHome}</span>
      </button>
    </div>
  {/if}

  <!-- 底部居中 3 头身精致二次元 SD 角色交互区 -->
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
    class={`absolute bottom-1 left-1/2 z-10 flex h-[176px] w-[164px] -translate-x-1/2 items-center justify-center bg-transparent p-0 focus-visible:outline-none ${
      machine.state === 'dragging' ? 'cursor-grabbing' : 'cursor-grab'
    }`}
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
  </button>
</div>

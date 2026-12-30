<script lang="ts">
import { Sliders, Sparkles, Volume2, VolumeX, X } from '@lucide/svelte';
import { onMount } from 'svelte';
import { INPUT_SOURCE_MAP, MASCOT_LIMITS, VU_METER_CONFIG } from '../../lib/constants';
import { deviceStore, i18nStore, mascotStore, otaStore, themeStore } from '../../lib/stores';
import MascotCharacter from './MascotCharacter.svelte';

const EDGE_MARGIN = 16;
const TOP_SAFE_MARGIN = 68;
const BOTTOM_SAFE_MARGIN = 84;
const DRAG_THRESHOLD_PX = 6;
const WIDGET_SIZE = MASCOT_LIMITS.FLOATING_SIZE_PX;

let viewportWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 1220);
let viewportHeight = $state(typeof window !== 'undefined' ? window.innerHeight : 780);
let dragging = $state(false);
let dragPos = $state<{ x: number; y: number } | null>(null);
let bubbleOpen = $state(false);
let liveVuLevel = $state(0);
let reducedMotion = $state(false);

let pointerStart: { px: number; py: number; ox: number; oy: number; moved: boolean } | null = null;
let clickTimer: ReturnType<typeof setTimeout> | null = null;

function clampCoords(x: number, y: number): { x: number; y: number } {
  const maxX = Math.max(EDGE_MARGIN, viewportWidth - WIDGET_SIZE - EDGE_MARGIN);
  const maxY = Math.max(TOP_SAFE_MARGIN, viewportHeight - WIDGET_SIZE - BOTTOM_SAFE_MARGIN);
  return {
    x: Math.round(Math.max(EDGE_MARGIN, Math.min(maxX, x))),
    y: Math.round(Math.max(TOP_SAFE_MARGIN, Math.min(maxY, y))),
  };
}

let defaultPos = $derived(
  clampCoords(
    viewportWidth - WIDGET_SIZE - EDGE_MARGIN,
    viewportHeight - WIDGET_SIZE - BOTTOM_SAFE_MARGIN,
  ),
);

let activePos = $derived(
  dragPos
    ? clampCoords(dragPos.x, dragPos.y)
    : mascotStore.floatingPosition
      ? clampCoords(mascotStore.floatingPosition.x, mascotStore.floatingPosition.y)
      : defaultPos,
);

let dockedLeft = $derived(activePos.x + WIDGET_SIZE / 2 < viewportWidth / 2);

let visible = $derived(
  mascotStore.floatingCompanion &&
    !mascotStore.desktopActive &&
    !themeStore.pureMonitorMode &&
    !deviceStore.platform.isMobile,
);
let activeLedHex = $derived(INPUT_SOURCE_MAP[deviceStore.snapshot.inputSource].ledColorHex);

let m = $derived(i18nStore.m);
let personaCopy = $derived(m.easterEggs.mascot.personas[mascotStore.persona]);
let displayName = $derived(mascotStore.name || personaCopy.name);

let expression = $derived(
  deviceStore.resolveMascotExpression({
    theme: themeStore.theme,
    otaPhase: otaStore.otaProgress.phase,
    vuLevel: liveVuLevel,
    audioReactive: mascotStore.audioReactive,
    tapped: mascotStore.tapActive,
  }),
);

let expressionCopy = $derived(m.easterEggs.mascot.expressions[expression]);
let bubbleMessage = $derived.by(() => {
  if (mascotStore.customGreeting) {
    return mascotStore.customGreeting;
  }
  const tapLines = m.easterEggs.mascot.tapLines;
  const quotes = m.easterEggs.secretQuotes;
  const pool = [...tapLines, ...quotes];
  return pool[mascotStore.bubbleQuoteIndex % pool.length] ?? expressionCopy.line;
});

$effect(() => {
  const snap = deviceStore.snapshot;
  if (!snap.connected || snap.muted || snap.masterVolume === 0 || !mascotStore.audioReactive) {
    liveVuLevel = 0;
    return;
  }
  if (snap.vu) {
    const raw = Math.max(snap.vu.left_peak, snap.vu.right_peak, snap.vu.average_peak);
    liveVuLevel = Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
  } else if (!deviceStore.isPreviewMode) {
    liveVuLevel = 0;
  }
});

onMount(() => {
  reducedMotion =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  const handleResize = () => {
    viewportWidth = window.innerWidth;
    viewportHeight = window.innerHeight;
  };
  window.addEventListener('resize', handleResize);

  let phase = 0;
  const timer = setInterval(() => {
    if (!visible || !mascotStore.audioReactive || !deviceStore.isPreviewMode || reducedMotion) {
      return;
    }
    const snap = deviceStore.snapshot;
    if (!snap.connected || snap.muted || snap.masterVolume === 0 || snap.vu) {
      return;
    }
    phase += 0.42;
    const volScale = 0.25 + (snap.masterVolume / Math.max(1, snap.masterVolumeMax)) * 0.65;
    liveVuLevel = Math.max(0, Math.min(1, (0.45 + Math.sin(phase) * 0.28) * volScale));
  }, 180);

  return () => {
    window.removeEventListener('resize', handleResize);
    clearInterval(timer);
    if (clickTimer) {
      clearTimeout(clickTimer);
      clickTimer = null;
    }
  };
});

function handlePointerDown(event: PointerEvent): void {
  if (event.button !== 0) return;
  const target = event.currentTarget as HTMLElement;
  target.setPointerCapture(event.pointerId);
  pointerStart = {
    px: event.clientX,
    py: event.clientY,
    ox: activePos.x,
    oy: activePos.y,
    moved: false,
  };
}

function handlePointerMove(event: PointerEvent): void {
  if (!pointerStart) return;
  const dx = event.clientX - pointerStart.px;
  const dy = event.clientY - pointerStart.py;
  if (!pointerStart.moved && Math.hypot(dx, dy) >= DRAG_THRESHOLD_PX) {
    pointerStart.moved = true;
    dragging = true;
    bubbleOpen = false;
  }
  if (pointerStart.moved) {
    dragPos = clampCoords(pointerStart.ox + dx, pointerStart.oy + dy);
  }
}

function handlePointerUp(event: PointerEvent): void {
  if (!pointerStart) return;
  const target = event.currentTarget as HTMLElement;
  if (target.hasPointerCapture(event.pointerId)) {
    target.releasePointerCapture(event.pointerId);
  }
  const wasDrag = pointerStart.moved;
  const finalRaw = dragPos ?? activePos;
  pointerStart = null;
  dragging = false;
  dragPos = null;

  if (wasDrag) {
    // 贴边吸附至左右更近一侧
    const maxX = Math.max(EDGE_MARGIN, viewportWidth - WIDGET_SIZE - EDGE_MARGIN);
    const snapX = finalRaw.x + WIDGET_SIZE / 2 < viewportWidth / 2 ? EDGE_MARGIN : maxX;
    mascotStore.setFloatingPosition(clampCoords(snapX, finalRaw.y));
    return;
  }

  // 单击与双击区分：双击打开自定义工坊，单击抚摸互动 + 气泡
  if (clickTimer) {
    clearTimeout(clickTimer);
    clickTimer = null;
    bubbleOpen = false;
    mascotStore.openCustomizer();
    return;
  }

  clickTimer = setTimeout(() => {
    clickTimer = null;
    mascotStore.triggerTapReaction();
    if (mascotStore.interactiveBubble) {
      bubbleOpen = !bubbleOpen;
    }
  }, 210);
}

function handlePointerCancel(event: PointerEvent): void {
  if (!pointerStart) return;
  const target = event.currentTarget as HTMLElement;
  if (target.hasPointerCapture(event.pointerId)) {
    target.releasePointerCapture(event.pointerId);
  }
  pointerStart = null;
  dragging = false;
  dragPos = null;
}
</script>

{#if visible}
  <div
    data-testid="floating-mascot"
    class={`fixed z-40 select-none ${dragging ? '' : 'transition-[left,top] duration-200 ease-out'}`}
    style={`left:${activePos.x}px; top:${activePos.y}px; width:${WIDGET_SIZE}px; height:${WIDGET_SIZE}px; opacity:${mascotStore.floatingOpacity};`}
  >
    {#if bubbleOpen && mascotStore.interactiveBubble}
      <div
        class={`studio-surface-glass absolute bottom-full mb-2 w-60 rounded-2xl border border-accent-rose/45 bg-studio-surface/95 p-3 text-studio-ink shadow-xl backdrop-blur-md ${
          dockedLeft ? 'left-0' : 'right-0'
        }`}
      >
        <div class="flex items-center justify-between gap-2">
          <span class="truncate text-[11px] font-semibold text-studio-ink">{displayName}</span>
          <button
            type="button"
            onclick={() => (bubbleOpen = false)}
            aria-label={m.easterEggs.mascot.bubble.closeAriaLabel}
            class="rounded p-0.5 text-studio-subtle hover:bg-studio-panel hover:text-studio-ink"
          >
            <X class="h-3 w-3" />
          </button>
        </div>

        <p class="mt-1.5 text-[11px] leading-relaxed text-studio-muted">
          {bubbleMessage}
        </p>

        <div class="mt-2.5 flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={!deviceStore.canControlMasterVolume}
            title={deviceStore.canControlMasterVolume
              ? undefined
              : m.easterEggs.mascot.bubble.muteUnavailableTooltip}
            onclick={() => void deviceStore.toggleMute()}
            class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 text-[10px] font-medium text-studio-ink transition-colors hover:bg-studio-panel disabled:cursor-not-allowed disabled:opacity-45"
          >
            {#if deviceStore.snapshot.muted}
              <Volume2 class="h-3 w-3 text-accent-emerald" />
              <span>{m.easterEggs.mascot.bubble.unmuteAction}</span>
            {:else}
              <VolumeX class="h-3 w-3 text-accent-rose" />
              <span>{m.easterEggs.mascot.bubble.muteAction}</span>
            {/if}
          </button>

          <button
            type="button"
            onclick={() => {
              deviceStore.activeSection =
                deviceStore.activeSection === 'eq_community' ? 'console' : 'eq_community';
              bubbleOpen = false;
            }}
            class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 text-[10px] font-medium text-studio-ink transition-colors hover:bg-studio-panel"
          >
            <Sliders class="h-3 w-3 text-accent-cyan" />
            <span>
              {deviceStore.activeSection === 'eq_community'
                ? m.easterEggs.mascot.bubble.goToConsoleAction
                : m.easterEggs.mascot.bubble.goToEqAction}
            </span>
          </button>

          <button
            type="button"
            onclick={() => {
              bubbleOpen = false;
              mascotStore.openCustomizer();
            }}
            class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 text-[10px] font-medium text-studio-ink transition-colors hover:bg-studio-panel"
          >
            <Sparkles class="h-3 w-3 text-accent-amber" />
            <span>{m.easterEggs.mascot.bubble.openCustomizerAction}</span>
          </button>
        </div>
      </div>
    {/if}

    <button
      type="button"
      onpointerdown={handlePointerDown}
      onpointermove={handlePointerMove}
      onpointerup={handlePointerUp}
      onpointercancel={handlePointerCancel}
      title={m.easterEggs.mascot.floating.dragHintTooltip}
      aria-label={m.easterEggs.mascot.floating.ariaLabel}
      class="group relative flex h-full w-full cursor-grab items-center justify-center rounded-full border border-studio-border/80 bg-studio-surface/90 p-1 shadow-xl transition-transform hover:scale-105 active:cursor-grabbing focus-visible:outline-2 focus-visible:outline-accent-cyan"
    >
      <MascotCharacter
        variant="pet"
        persona={mascotStore.persona}
        {expression}
        theme={themeStore.theme}
        ledColorHex={activeLedHex}
        customAvatar={mascotStore.customAvatar}
        vuLevel={liveVuLevel}
        audioReactive={mascotStore.audioReactive}
        tapped={mascotStore.tapActive}
        {reducedMotion}
        ariaLabel={displayName}
        class="h-full w-full"
      />
      <span
        class="pointer-events-none absolute -bottom-1 left-1/2 -translate-x-1/2 whitespace-nowrap rounded-full border border-studio-border bg-studio-surface/95 px-1.5 py-0.5 font-mono text-[9px] font-semibold text-studio-ink shadow"
      >
        {expressionCopy.chip}
      </span>
    </button>
  </div>
{/if}

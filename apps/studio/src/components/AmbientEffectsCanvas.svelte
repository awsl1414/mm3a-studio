<script lang="ts">
import { Sparkles, X } from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import {
  type AmbientEngineConfig,
  type AmbientEngineState,
  type AmbientSpriteAtlas,
  buildAmbientAtlasSignature,
  createAmbientEngineState,
  createAmbientSpriteAtlas,
  getActiveTheaterSnapshot,
  hasActiveRenderWork,
  isTheaterActive,
  launchTheaterShow,
  MAX_FRAME_DT_SEC,
  type PointerWindState,
  reconfigureAmbientEngine,
  renderAmbientFrame,
  resizeAmbientEngine,
  spawnBurst,
  stepAmbientEngine,
  stopTheaterShow,
  syncCanvasRetinaSize,
  triggerTheaterPropBurst,
} from '../lib/ambient-effects-engine';
import { advanceExtendedOnlySecretKeywordBuffer, isEditableEventTarget } from '../lib/easter-eggs';
import { getPropArtwork, resolveArtworkPaint } from '../lib/easter-eggs/index';
import {
  buildActiveShowBannerView,
  buildCommemorativeCardView,
} from '../lib/easter-eggs/view-models';
import { ambientStore, i18nStore, themeStore } from '../lib/stores';
import type { FallingDropItem, FallingDropKind } from '../lib/stores/ambient.svelte';
import type { FestivalId } from '../lib/types';

interface Props {
  vuLevel?: number;
  onDropOpened?: (festivalId: FestivalId, kind: FallingDropKind) => void;
}

let { vuLevel = 0, onDropOpened }: Props = $props();

const POINTER_IDLE_MS = 220;
const WOBBLE_SNAP_MS = 120;

let containerEl = $state<HTMLDivElement | null>(null);
let canvasEl = $state<HTMLCanvasElement | null>(null);
let pageHidden = $state(false);
let burstActive = $state(false);
let theaterActive = $state(false);
let wobblingDropIds = $state<Record<string, boolean>>({});
let viewportW = $state(typeof window !== 'undefined' ? window.innerWidth : 1220);
let viewportH = $state(typeof window !== 'undefined' ? window.innerHeight : 780);

let engineState: AmbientEngineState | null = null;
let spriteAtlas: AmbientSpriteAtlas | null = null;
let canvasCtx: CanvasRenderingContext2D | null = null;
let rafId: number | null = null;
let lastFrameTs = 0;
let currentDpr = 1;
let lastPointerTs = 0;
let extendedKeywordBuffer = '';
let lastObservedQuoteIndex: number | null = themeStore.secretQuoteIndex;
let pointerWind: PointerWindState = { x: 0, y: 0, vx: 0, vy: 0, active: false };
const wobbleTimers = new Map<string, ReturnType<typeof setTimeout>>();

let m = $derived(i18nStore.m);

let suppressed = $derived(ambientStore.isEffectivelySuppressed(themeStore.pureMonitorMode));

let baseScheme = $derived.by(() => {
  void themeStore.activeThemeId;
  void themeStore.customThemes;
  void themeStore.resolvedScheme;
  return themeStore.getActivePalette().scheme;
});

let showCanvas = $derived(
  !suppressed &&
    (ambientStore.effect !== 'off' ||
      ambientStore.pendingBurst !== null ||
      ambientStore.activeShow !== null ||
      ambientStore.pendingTheaterCommands.length > 0 ||
      burstActive ||
      theaterActive),
);

let visibleDrops = $derived(
  suppressed
    ? []
    : ambientStore.fallingDrops.map((drop) => ({
        drop,
        artwork: getPropArtwork(drop.artworkId),
        festivalCopy: m.easterEggs.festivals[drop.festivalId],
        swayOffset: ((drop.driftSeed % 26) - 13).toFixed(1),
        gid: `amb-${drop.id}`,
        wobbling: Boolean(wobblingDropIds[drop.id]),
      })),
);

let showBanner = $derived(buildActiveShowBannerView(ambientStore.activeShow, suppressed, m));

let cardView = $derived(buildCommemorativeCardView(ambientStore.commemorativeCard, suppressed, m));

function buildEngineConfig(): AmbientEngineConfig {
  return {
    effect: ambientStore.effect,
    intensity: ambientStore.intensity,
    scheme: baseScheme,
    themeId: themeStore.theme,
    festival: ambientStore.activeFestival,
    width: viewportW,
    height: viewportH,
  };
}

function ensureEngineState(): AmbientEngineState {
  if (!engineState) {
    engineState = createAmbientEngineState(buildEngineConfig());
  }
  return engineState;
}

function stopLoop(): void {
  if (rafId !== null && typeof cancelAnimationFrame === 'function') {
    cancelAnimationFrame(rafId);
  }
  rafId = null;
  lastFrameTs = 0;
}

function clearCanvasSurface(): void {
  if (!canvasEl) return;
  const ctx = canvasCtx ?? canvasEl.getContext('2d');
  if (!ctx) return;
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, canvasEl.width, canvasEl.height);
  ctx.restore();
}

function ensureSpriteAtlas(): AmbientSpriteAtlas | null {
  if (!engineState) return null;
  const nextSig = buildAmbientAtlasSignature(
    engineState.config,
    currentDpr,
    engineState.theater.showId,
  );
  if (!spriteAtlas || spriteAtlas.signature !== nextSig) {
    spriteAtlas = createAmbientSpriteAtlas(engineState, currentDpr);
  }
  return spriteAtlas;
}

function syncCanvasDimensions(): void {
  if (!canvasEl) return;
  const w = Math.max(1, viewportW);
  const h = Math.max(1, viewportH);
  const prevDpr = currentDpr;
  currentDpr = syncCanvasRetinaSize(canvasEl, w, h, 2);
  canvasCtx = canvasEl.getContext('2d');
  if (engineState) {
    resizeAmbientEngine(engineState, w, h);
    if (prevDpr !== currentDpr || !spriteAtlas) {
      ensureSpriteAtlas();
    }
  }
}

function tickFrame(now: number): void {
  rafId = null;
  if (suppressed || pageHidden || !canvasEl || !engineState) {
    return;
  }
  const dtSec =
    lastFrameTs > 0 ? Math.min(Math.max((now - lastFrameTs) / 1000, 0), MAX_FRAME_DT_SEC) : 1 / 60;
  lastFrameTs = now;

  if (pointerWind.active && now - lastPointerTs > POINTER_IDLE_MS) {
    pointerWind.active = false;
    pointerWind.vx = 0;
    pointerWind.vy = 0;
  }

  stepAmbientEngine(engineState, {
    dtSec,
    vuLevel,
    pointer: pointerWind.active ? pointerWind : null,
  });

  const ctx = canvasCtx ?? canvasEl.getContext('2d');
  if (ctx) {
    canvasCtx = ctx;
    renderAmbientFrame(ctx, engineState, currentDpr, ensureSpriteAtlas());
  }

  const hasBursts = engineState.burstParticles.length > 0;
  if (burstActive !== hasBursts) burstActive = hasBursts;

  const hasTheater = isTheaterActive(engineState);
  if (theaterActive !== hasTheater) {
    theaterActive = hasTheater;
    const snap = getActiveTheaterSnapshot(engineState);
    ambientStore.syncShowActFromEngine(snap?.act ?? null);
  } else if (hasTheater) {
    const snap = getActiveTheaterSnapshot(engineState);
    ambientStore.syncShowActFromEngine(snap?.act ?? null);
  }

  if (hasActiveRenderWork(engineState)) {
    rafId = requestAnimationFrame(tickFrame);
  } else {
    clearCanvasSurface();
    lastFrameTs = 0;
  }
}

function startLoop(): void {
  if (suppressed || pageHidden || typeof requestAnimationFrame !== 'function') return;
  if (!canvasEl || !engineState || !hasActiveRenderWork(engineState)) return;
  if (rafId === null) {
    lastFrameTs = 0;
    rafId = requestAnimationFrame(tickFrame);
  }
}

function handleVisibilityChange(): void {
  pageHidden = typeof document !== 'undefined' && document.hidden;
  if (pageHidden) {
    stopLoop();
  } else if (showCanvas && engineState && hasActiveRenderWork(engineState)) {
    startLoop();
  }
}

function handleWindowKeydown(event: KeyboardEvent): void {
  if (suppressed || isEditableEventTarget(event.target)) return;
  const { nextBuffer, matched } = advanceExtendedOnlySecretKeywordBuffer(
    extendedKeywordBuffer,
    event.key,
  );
  extendedKeywordBuffer = nextBuffer;
  if (matched) {
    ambientStore.handleSecretKeyword(matched);
  }
}

function finishPropOpen(drop: FallingDropItem, cx: number, cy: number): void {
  const res = ambientStore.openFallingDrop(drop.id, cx, cy);
  if (res) {
    onDropOpened?.(res.festivalId, res.kind);
  }
}

function handleDropClick(drop: FallingDropItem, event: MouseEvent): void {
  const target = event.currentTarget as HTMLElement | null;
  const rect = target?.getBoundingClientRect();
  const cx =
    event.clientX > 0 ? event.clientX : rect ? rect.left + rect.width * 0.5 : viewportW * 0.5;
  const cy =
    event.clientY > 0 ? event.clientY : rect ? rect.top + rect.height * 0.5 : viewportH * 0.36;

  if (drop.wobbleSnap && !wobblingDropIds[drop.id]) {
    wobblingDropIds = { ...wobblingDropIds, [drop.id]: true };
    const timer = setTimeout(() => {
      wobbleTimers.delete(drop.id);
      const next = { ...wobblingDropIds };
      delete next[drop.id];
      wobblingDropIds = next;
      finishPropOpen(drop, cx, cy);
    }, WOBBLE_SNAP_MS);
    wobbleTimers.set(drop.id, timer);
    return;
  }
  finishPropOpen(drop, cx, cy);
}

function propWrapperStyle(drop: FallingDropItem, swayOffset: string): string {
  const base = `--drop-duration:${drop.durationMs}ms; --drop-sway:${swayOffset}px;`;
  if (drop.trajectory === 'glide-arc') {
    return `${base} top:${drop.startYPct}%; left:0;`;
  }
  if (drop.trajectory === 'orbit-spin') {
    return `${base} top:${drop.startYPct}%; left:${drop.xPct}%;`;
  }
  return `${base} left:${drop.xPct}%;`;
}

// 同步 Layer A 配置与停机回收（完整保留运行中的 Layer B 剧场与礼花）。
$effect(() => {
  const isSuppressed = suppressed;
  const effect = ambientStore.effect;
  const intensity = ambientStore.intensity;
  const scheme = baseScheme;
  const themeId = themeStore.theme;
  const festival = ambientStore.activeFestival;

  if (isSuppressed) {
    stopLoop();
    engineState = null;
    spriteAtlas = null;
    canvasCtx = null;
    burstActive = false;
    theaterActive = false;
    return;
  }

  if (
    effect === 'off' &&
    !burstActive &&
    !theaterActive &&
    ambientStore.pendingBurst === null &&
    ambientStore.activeShow === null &&
    ambientStore.pendingTheaterCommands.length === 0
  ) {
    stopLoop();
    engineState = null;
    spriteAtlas = null;
    canvasCtx = null;
    return;
  }

  const nextConfig: AmbientEngineConfig = {
    effect,
    intensity,
    scheme,
    themeId,
    festival,
    width: untrack(() => viewportW),
    height: untrack(() => viewportH),
  };

  if (!engineState) {
    engineState = createAmbientEngineState(nextConfig);
  } else {
    reconfigureAmbientEngine(engineState, nextConfig);
  }
  spriteAtlas = null;

  if (canvasEl) {
    syncCanvasDimensions();
    ensureSpriteAtlas();
    if (!pageHidden && hasActiveRenderWork(engineState)) {
      startLoop();
    }
  }
});

// 消费 Layer B 一次性彩蛋剧场指令（启动 3 幕剧场、道具专属爆破、手动停止）。
$effect(() => {
  const pendingCount = ambientStore.pendingTheaterCommands.length;
  if (pendingCount === 0) return;
  const batch = untrack(() => ambientStore.consumePendingTheaterCommands());
  if (suppressed) return;

  const state = ensureEngineState();
  for (const cmd of batch) {
    if (cmd.kind === 'stop') {
      stopTheaterShow(state);
      theaterActive = false;
    } else if (cmd.kind === 'start' && cmd.showId) {
      if (launchTheaterShow(state, cmd.showId)) {
        theaterActive = true;
        spriteAtlas = null;
      }
    } else if (cmd.kind === 'prop-burst' && cmd.showId) {
      const bx = cmd.x ?? viewportW * 0.5;
      const by = cmd.y ?? viewportH * 0.4;
      if (triggerTheaterPropBurst(state, cmd.showId, bx, by)) {
        theaterActive = true;
      }
    }
  }

  if (canvasEl && hasActiveRenderWork(state) && !pageHidden) {
    syncCanvasDimensions();
    ensureSpriteAtlas();
    startLoop();
  }
});

// 消费一次性星尘礼花爆破。
$effect(() => {
  const pending = ambientStore.pendingBurst;
  if (!pending) return;
  if (suppressed) {
    ambientStore.consumePendingBurst(pending.seq);
    return;
  }
  const consumed = ambientStore.consumePendingBurst(pending.seq);
  if (!consumed) return;

  const state = ensureEngineState();
  const bx = consumed.x ?? viewportW * 0.5;
  const by = consumed.y ?? viewportH * 0.34;
  spawnBurst(state, bx, by, baseScheme, consumed.variant, {
    festival: consumed.festival ?? null,
  });
  burstActive = true;

  if (canvasEl && !pageHidden) {
    syncCanvasDimensions();
    startLoop();
  }
});

// 监听品牌徽章五连点，联动触发 3.5s 精密声学涟漪剧场与便签纪念卡。
$effect(() => {
  const idx = themeStore.secretQuoteIndex;
  if (idx !== null && idx !== lastObservedQuoteIndex) {
    lastObservedQuoteIndex = idx;
    if (!suppressed) {
      untrack(() => ambientStore.launchInteractiveShow('badge-ripple', { quoteIndex: idx }));
    }
  }
});

// 画布挂载后绑定 ResizeObserver 与仅活跃态生效的 passive pointermove 风场监听。
$effect(() => {
  const canvas = canvasEl;
  const container = containerEl;
  if (!showCanvas || !canvas || !container) {
    stopLoop();
    return;
  }

  const updateViewport = (w: number, h: number): void => {
    viewportW = w > 0 ? w : window.innerWidth;
    viewportH = h > 0 ? h : window.innerHeight;
    syncCanvasDimensions();
  };

  untrack(() => updateViewport(container.clientWidth, container.clientHeight));
  if (engineState && hasActiveRenderWork(engineState) && !pageHidden) {
    startLoop();
  }

  let ro: ResizeObserver | null = null;
  if (typeof ResizeObserver !== 'undefined') {
    ro = new ResizeObserver((entries) => {
      const rect = entries[0]?.contentRect;
      updateViewport(rect?.width ?? window.innerWidth, rect?.height ?? window.innerHeight);
    });
    ro.observe(container);
  }

  const onPointerMove = (event: PointerEvent): void => {
    const now = performance.now();
    const dt = lastPointerTs > 0 ? Math.max((now - lastPointerTs) / 1000, 0.008) : 0.016;
    const nextX = event.clientX;
    const nextY = event.clientY;
    if (pointerWind.active) {
      pointerWind.vx = (nextX - pointerWind.x) / dt;
      pointerWind.vy = (nextY - pointerWind.y) / dt;
    } else {
      pointerWind.vx = 0;
      pointerWind.vy = 0;
    }
    pointerWind.x = nextX;
    pointerWind.y = nextY;
    pointerWind.active = true;
    lastPointerTs = now;
  };

  const onPointerLeave = (): void => {
    pointerWind.active = false;
    pointerWind.vx = 0;
    pointerWind.vy = 0;
  };

  window.addEventListener('pointermove', onPointerMove, { passive: true });
  window.addEventListener('pointerleave', onPointerLeave, { passive: true });

  return () => {
    ro?.disconnect();
    window.removeEventListener('pointermove', onPointerMove);
    window.removeEventListener('pointerleave', onPointerLeave);
    stopLoop();
  };
});

onMount(() => {
  pageHidden = typeof document !== 'undefined' && document.hidden;

  if (!ambientStore.isEffectivelySuppressed(themeStore.pureMonitorMode)) {
    ambientStore.maybePrepareTodayFestivalInvite();
  }

  return () => {
    stopLoop();
    for (const timer of wobbleTimers.values()) clearTimeout(timer);
    wobbleTimers.clear();
    spriteAtlas = null;
    canvasCtx = null;
  };
});
</script>

<svelte:document onvisibilitychange={handleVisibilityChange} />
<svelte:window onkeydown={handleWindowKeydown} />

{#if showCanvas || visibleDrops.length > 0 || cardView !== null || showBanner !== null}
  <div
    bind:this={containerEl}
    data-testid="ambient-effects-overlay"
    class="pointer-events-none fixed inset-0 z-30 overflow-hidden"
  >
    {#if showCanvas}
      <canvas
        bind:this={canvasEl}
        data-testid="ambient-effects-canvas"
        class="block h-full w-full"
        aria-hidden="true"
      ></canvas>
    {/if}

    {#if showBanner}
      <div class="pointer-events-none fixed inset-x-0 top-[64px] z-40 flex justify-center px-3">
        <div
          role="status"
          data-testid="easter-egg-show-banner"
          class="studio-surface-glass studio-glass-floating ambient-card-enter pointer-events-auto flex max-w-[min(560px,calc(100vw-2rem))] items-center gap-2 rounded-full border border-[var(--studio-card-border)] bg-studio-surface/92 py-1 pr-1.5 pl-3 text-xs shadow-lg backdrop-blur-xl"
          style={`border-color:${showBanner.accentHex}55;`}
        >
          <Sparkles class="h-3.5 w-3.5 shrink-0" style={`color:${showBanner.accentHex};`} />
          <span class="shrink-0 font-semibold" style={`color:${showBanner.accentHex};`}>
            {showBanner.badge}
          </span>
          <span class="shrink-0 text-studio-subtle" aria-hidden="true">·</span>
          <span class="min-w-0 truncate text-studio-muted">{showBanner.body}</span>
          <button
            type="button"
            data-testid="easter-egg-show-stop-btn"
            aria-label={m.easterEggs.theater.showStopAria}
            onclick={() => ambientStore.stopActiveShow()}
            class="studio-focus-ring ml-1 inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-elevated/90 px-2.5 py-0.5 text-[11px] font-medium text-studio-ink transition-colors hover:border-accent-cyan/50 hover:text-accent-cyan"
          >
            <span>{m.easterEggs.theater.showStopButton}</span>
          </button>
        </div>
      </div>
    {/if}

    {#each visibleDrops as { drop, artwork, festivalCopy, swayOffset, gid, wobbling } (drop.id)}
      <div
        class={`ambient-prop-track ambient-traj-${drop.trajectory} pointer-events-none absolute`}
        style={propWrapperStyle(drop, swayOffset)}
      >
        <button
          type="button"
          data-testid="ambient-falling-drop"
          data-drop-kind={drop.kind}
          data-drop-artwork={drop.artworkId}
          data-drop-trajectory={drop.trajectory}
          data-drop-festival={drop.festivalId}
          aria-label={`${festivalCopy.dropName} · ${m.easterEggs.giftDrop.ariaLabel}`}
          title={festivalCopy.dropName}
          onclick={(event) => handleDropClick(drop, event)}
          class={`ambient-prop-motion ambient-motion-${drop.trajectory} studio-focus-ring pointer-events-auto flex cursor-pointer items-center justify-center rounded-full border-0 bg-transparent p-0 select-none ${
            wobbling ? 'ambient-prop-wobble-snap' : ''
          }`}
          style={`width:${drop.sizePx}px; height:${drop.sizePx}px;`}
        >
          <span class="ambient-prop-art block h-full w-full">
            <svg viewBox={artwork.viewBox} class="h-full w-full" aria-hidden="true">
              {#if artwork.linearGradients || artwork.radialGradients}
                <defs>
                  {#if artwork.linearGradients}
                    {#each artwork.linearGradients as grad (grad.idSuffix)}
                      <linearGradient
                        id={`${gid}-${grad.idSuffix}`}
                        x1={grad.x1}
                        y1={grad.y1}
                        x2={grad.x2}
                        y2={grad.y2}
                      >
                        {#each grad.stops as stop, sIdx (sIdx)}
                          <stop
                            offset={stop.offset}
                            stop-color={stop.color}
                            stop-opacity={stop.opacity ?? 1}
                          />
                        {/each}
                      </linearGradient>
                    {/each}
                  {/if}
                  {#if artwork.radialGradients}
                    {#each artwork.radialGradients as grad (grad.idSuffix)}
                      <radialGradient
                        id={`${gid}-${grad.idSuffix}`}
                        cx={grad.cx}
                        cy={grad.cy}
                        r={grad.r}
                      >
                        {#each grad.stops as stop, sIdx (sIdx)}
                          <stop
                            offset={stop.offset}
                            stop-color={stop.color}
                            stop-opacity={stop.opacity ?? 1}
                          />
                        {/each}
                      </radialGradient>
                    {/each}
                  {/if}
                </defs>
              {/if}

              {#each artwork.shapes as shape, idx (idx)}
                {#if shape.tag === 'rect'}
                  <rect
                    x={shape.x}
                    y={shape.y}
                    width={shape.width}
                    height={shape.height}
                    rx={shape.rx}
                    fill={resolveArtworkPaint(shape.fill, gid)}
                    stroke={resolveArtworkPaint(shape.stroke, gid)}
                    stroke-width={shape.strokeWidth}
                    opacity={shape.opacity}
                    transform={shape.transform}
                  />
                {:else if shape.tag === 'circle'}
                  <circle
                    cx={shape.cx}
                    cy={shape.cy}
                    r={shape.r}
                    fill={resolveArtworkPaint(shape.fill, gid)}
                    stroke={resolveArtworkPaint(shape.stroke, gid)}
                    stroke-width={shape.strokeWidth}
                    stroke-dasharray={shape.strokeDasharray}
                    opacity={shape.opacity}
                  />
                {:else if shape.tag === 'ellipse'}
                  <ellipse
                    cx={shape.cx}
                    cy={shape.cy}
                    rx={shape.rx}
                    ry={shape.ry}
                    fill={resolveArtworkPaint(shape.fill, gid)}
                    stroke={resolveArtworkPaint(shape.stroke, gid)}
                    stroke-width={shape.strokeWidth}
                    opacity={shape.opacity}
                    transform={shape.transform}
                  />
                {:else if shape.tag === 'path'}
                  <path
                    d={shape.d}
                    fill={resolveArtworkPaint(shape.fill, gid)}
                    stroke={resolveArtworkPaint(shape.stroke, gid)}
                    stroke-width={shape.strokeWidth}
                    stroke-linecap={shape.strokeLinecap}
                    stroke-linejoin={shape.strokeLinejoin}
                    stroke-dasharray={shape.strokeDasharray}
                    opacity={shape.opacity}
                    transform={shape.transform}
                  />
                {:else if shape.tag === 'polygon'}
                  <polygon
                    points={shape.points}
                    fill={resolveArtworkPaint(shape.fill, gid)}
                    stroke={resolveArtworkPaint(shape.stroke, gid)}
                    stroke-width={shape.strokeWidth}
                    opacity={shape.opacity}
                  />
                {:else if shape.tag === 'line'}
                  <line
                    x1={shape.x1}
                    y1={shape.y1}
                    x2={shape.x2}
                    y2={shape.y2}
                    stroke={resolveArtworkPaint(shape.stroke, gid)}
                    stroke-width={shape.strokeWidth}
                    stroke-linecap={shape.strokeLinecap}
                    opacity={shape.opacity}
                  />
                {/if}
              {/each}
            </svg>
          </span>
        </button>
      </div>
    {/each}

    {#if cardView}
      <aside
        data-testid="easter-egg-commemorative-card"
        class="ambient-card-enter pointer-events-auto fixed right-5 bottom-5 max-w-xs rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-surface/92 p-3.5 shadow-lg backdrop-blur-md"
        style={`border-color:${cardView.accentHex}55;`}
      >
        <div class="flex items-start justify-between gap-2.5">
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-1.5 text-[11px] font-semibold">
              <Sparkles class="h-3.5 w-3.5 shrink-0" style={`color:${cardView.accentHex};`} />
              <span style={`color:${cardView.accentHex};`}>{cardView.badge}</span>
              <span class="text-studio-subtle">·</span>
              <span class="truncate text-studio-ink">{cardView.title}</span>
            </div>
            <p class="mt-1.5 text-xs leading-relaxed text-studio-muted">{cardView.body}</p>
            {#if cardView.meta}
              <div class="mt-1.5 text-[10px] font-medium text-studio-subtle">{cardView.meta}</div>
            {/if}
          </div>
          <button
            type="button"
            aria-label={m.easterEggs.theater.cardDismissAria}
            onclick={() => ambientStore.dismissCommemorativeCard()}
            class="studio-focus-ring flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full border border-transparent text-studio-muted hover:bg-studio-elevated hover:text-studio-ink"
          >
            <X class="h-3.5 w-3.5" />
          </button>
        </div>
      </aside>
    {/if}
  </div>
{/if}

<style>
  .ambient-prop-track {
    will-change: transform, opacity;
  }

  .ambient-traj-fall-drift,
  .ambient-traj-float-sway,
  .ambient-traj-zigzag-dart {
    top: 0;
    animation: ambient-traj-descent var(--drop-duration, 7800ms) linear forwards;
  }

  .ambient-traj-rise-up {
    bottom: 0;
    animation: ambient-traj-ascent var(--drop-duration, 8200ms) linear forwards;
  }

  .ambient-traj-glide-arc {
    animation: ambient-traj-glide var(--drop-duration, 7400ms) cubic-bezier(0.32, 0.08, 0.68, 0.92)
      forwards;
  }

  .ambient-traj-orbit-spin {
    animation: ambient-traj-orbit var(--drop-duration, 8200ms) ease-in-out forwards;
  }

  .ambient-motion-fall-drift,
  .ambient-motion-float-sway,
  .ambient-motion-rise-up {
    animation: ambient-gentle-sway 2.8s ease-in-out infinite alternate;
    will-change: transform;
  }

  .ambient-motion-zigzag-dart {
    animation: ambient-zigzag-motion 2.1s ease-in-out infinite alternate;
    will-change: transform;
  }

  .ambient-motion-orbit-spin {
    animation: ambient-vinyl-spin 5.4s linear infinite;
    will-change: transform;
  }

  .ambient-motion-glide-arc {
    animation: ambient-wing-bob 1.5s ease-in-out infinite alternate;
    will-change: transform;
  }

  .ambient-prop-wobble-snap {
    animation: ambient-wobble-snap 120ms ease-out forwards;
  }

  .ambient-prop-art {
    transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  @media (hover: hover) and (pointer: fine) {
    .ambient-prop-motion:hover .ambient-prop-art {
      transform: scale(1.16);
    }
  }

  .ambient-card-enter {
    animation: ambient-card-pop 240ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes ambient-traj-descent {
    0% {
      transform: translate3d(-50%, -68px, 0);
      opacity: 0;
    }
    7% {
      opacity: 1;
    }
    88% {
      opacity: 1;
    }
    100% {
      transform: translate3d(-50%, calc(100vh + 68px), 0);
      opacity: 0;
    }
  }

  @keyframes ambient-traj-ascent {
    0% {
      transform: translate3d(-50%, 68px, 0);
      opacity: 0;
    }
    8% {
      opacity: 1;
    }
    88% {
      opacity: 1;
    }
    100% {
      transform: translate3d(-50%, calc(-100vh - 68px), 0);
      opacity: 0;
    }
  }

  @keyframes ambient-traj-glide {
    0% {
      transform: translate3d(-72px, 16px, 0) rotate(-4deg);
      opacity: 0;
    }
    10% {
      opacity: 1;
    }
    50% {
      transform: translate3d(50vw, -28px, 0) rotate(2deg);
      opacity: 1;
    }
    90% {
      opacity: 1;
    }
    100% {
      transform: translate3d(calc(100vw + 72px), 18px, 0) rotate(5deg);
      opacity: 0;
    }
  }

  @keyframes ambient-traj-orbit {
    0% {
      transform: translate3d(-50%, -32px, 0) scale(0.84);
      opacity: 0;
    }
    12% {
      opacity: 1;
    }
    50% {
      transform: translate3d(calc(-50% + var(--drop-sway, 16px) * 2), 28vh, 0) scale(1);
      opacity: 1;
    }
    88% {
      opacity: 1;
    }
    100% {
      transform: translate3d(-50%, 58vh, 0) scale(0.9);
      opacity: 0;
    }
  }

  @keyframes ambient-gentle-sway {
    0% {
      transform: translate3d(calc(var(--drop-sway, 10px) * -1), 0, 0) rotate(-6deg);
    }
    100% {
      transform: translate3d(var(--drop-sway, 10px), 0, 0) rotate(6deg);
    }
  }

  @keyframes ambient-zigzag-motion {
    0% {
      transform: translate3d(calc(var(--drop-sway, 14px) * -1.4), -4px, 0) rotate(-10deg);
    }
    50% {
      transform: translate3d(calc(var(--drop-sway, 14px) * 1.4), 6px, 0) rotate(8deg);
    }
    100% {
      transform: translate3d(calc(var(--drop-sway, 14px) * -1), 0, 0) rotate(-5deg);
    }
  }

  @keyframes ambient-vinyl-spin {
    from {
      transform: rotate(0deg);
    }
    to {
      transform: rotate(360deg);
    }
  }

  @keyframes ambient-wing-bob {
    0% {
      transform: translate3d(0, -6px, 0) rotate(-4deg);
    }
    100% {
      transform: translate3d(0, 6px, 0) rotate(4deg);
    }
  }

  @keyframes ambient-wobble-snap {
    0% {
      transform: rotate(-14deg) scale(1.08);
    }
    45% {
      transform: rotate(10deg) scale(1.12);
    }
    100% {
      transform: rotate(0deg) scale(1);
    }
  }

  @keyframes ambient-card-pop {
    from {
      opacity: 0;
      transform: translate3d(0, 12px, 0) scale(0.96);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }
</style>

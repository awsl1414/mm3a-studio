<script lang="ts">
import { onMount } from 'svelte';
import {
  type AmbientEngineConfig,
  type AmbientEngineState,
  createAmbientEngineState,
  hasActiveRenderWork,
  MAX_FRAME_DT_SEC,
  type PointerWindState,
  reconfigureAmbientEngine,
  renderAmbientFrame,
  resizeAmbientEngine,
  spawnBurst,
  stepAmbientEngine,
  syncCanvasRetinaSize,
} from '../lib/ambient-effects-engine';
import { ambientStore, i18nStore, themeStore } from '../lib/stores';
import type { FallingDropItem, FallingDropKind } from '../lib/stores/ambient.svelte';
import type { FestivalId } from '../lib/types';

interface Props {
  vuLevel?: number;
  onDropOpened?: (festivalId: FestivalId, kind: FallingDropKind) => void;
}

let { vuLevel = 0, onDropOpened }: Props = $props();

const POINTER_IDLE_MS = 220;

let containerEl = $state<HTMLDivElement | null>(null);
let canvasEl = $state<HTMLCanvasElement | null>(null);
let reducedMotion = $state(false);
let pageHidden = $state(false);
let burstActive = $state(false);
let viewportW = $state(typeof window !== 'undefined' ? window.innerWidth : 1220);
let viewportH = $state(typeof window !== 'undefined' ? window.innerHeight : 780);

let engineState: AmbientEngineState | null = null;
let rafId: number | null = null;
let lastFrameTs = 0;
let currentDpr = 1;
let lastPointerTs = 0;
let pointerWind: PointerWindState = { x: 0, y: 0, vx: 0, vy: 0, active: false };

let m = $derived(i18nStore.m);

let suppressed = $derived(
  ambientStore.isEffectivelySuppressed(themeStore.pureMonitorMode, reducedMotion),
);

let baseScheme = $derived.by(() => {
  // 依赖主题标识、自定义主题表与系统明暗，确保换肤时粒子色板实时同步。
  void themeStore.activeThemeId;
  void themeStore.customThemes;
  void themeStore.systemScheme;
  return themeStore.getActivePalette().baseScheme;
});

let showCanvas = $derived(
  !suppressed &&
    (ambientStore.effect !== 'off' || ambientStore.pendingBurst !== null || burstActive),
);

let visibleDrops = $derived(
  suppressed
    ? []
    : ambientStore.fallingDrops.map((drop) => ({
        drop,
        festivalCopy: m.easterEggs.festivals[drop.festivalId],
        swayOffset: ((drop.driftSeed % 28) - 14).toFixed(1),
        gid: `amb-${drop.id}`,
      })),
);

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
  const ctx = canvasEl.getContext('2d');
  if (!ctx) return;
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, canvasEl.width, canvasEl.height);
  ctx.restore();
}

function syncCanvasDimensions(): void {
  if (!canvasEl) return;
  const w = Math.max(1, viewportW);
  const h = Math.max(1, viewportH);
  currentDpr = syncCanvasRetinaSize(canvasEl, w, h, 2);
  if (engineState) {
    resizeAmbientEngine(engineState, w, h);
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

  const ctx = canvasEl.getContext('2d');
  if (ctx) {
    renderAmbientFrame(ctx, engineState, currentDpr);
  }

  const hasBursts = engineState.burstParticles.length > 0;
  if (burstActive !== hasBursts) {
    burstActive = hasBursts;
  }

  if (hasActiveRenderWork(engineState)) {
    rafId = requestAnimationFrame(tickFrame);
  } else {
    clearCanvasSurface();
    lastFrameTs = 0;
  }
}

function startLoop(): void {
  if (suppressed || pageHidden || typeof requestAnimationFrame !== 'function') {
    return;
  }
  if (!canvasEl || !engineState || !hasActiveRenderWork(engineState)) {
    return;
  }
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

function handleDropClick(drop: FallingDropItem, event: MouseEvent): void {
  const target = event.currentTarget as HTMLElement | null;
  const rect = target?.getBoundingClientRect();
  const cx =
    event.clientX > 0 ? event.clientX : rect ? rect.left + rect.width * 0.5 : viewportW * 0.5;
  const cy =
    event.clientY > 0 ? event.clientY : rect ? rect.top + rect.height * 0.5 : viewportH * 0.36;
  const res = ambientStore.openFallingDrop(drop.id, cx, cy);
  if (res) {
    onDropOpened?.(res.festivalId, res.kind);
  }
}

// 同步配置（模式、密度、主题明暗、活跃节日）与停机回收。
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
    burstActive = false;
    return;
  }

  if (effect === 'off' && !burstActive && ambientStore.pendingBurst === null) {
    stopLoop();
    engineState = null;
    return;
  }

  const nextConfig: AmbientEngineConfig = {
    effect,
    intensity,
    scheme,
    themeId,
    festival,
    width: viewportW,
    height: viewportH,
  };

  if (!engineState) {
    engineState = createAmbientEngineState(nextConfig);
  } else {
    reconfigureAmbientEngine(engineState, nextConfig);
  }

  if (canvasEl) {
    syncCanvasDimensions();
    if (!pageHidden && hasActiveRenderWork(engineState)) {
      startLoop();
    }
  }
});

// 消费待播星尘烟花爆破（礼盒拆开、Konami 超频解锁、手动礼花预览）。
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

  if (canvasEl) {
    syncCanvasDimensions();
    if (!pageHidden) {
      startLoop();
    }
  }
});

// 画布挂载后绑定 ResizeObserver 与仅在活跃态生效的 passive pointermove 风场监听。
$effect(() => {
  const canvas = canvasEl;
  const container = containerEl;
  if (!showCanvas || !canvas || !container) {
    stopLoop();
    return;
  }

  const measure = (): void => {
    const rect = container.getBoundingClientRect();
    const w = rect.width > 0 ? rect.width : window.innerWidth;
    const h = rect.height > 0 ? rect.height : window.innerHeight;
    viewportW = w;
    viewportH = h;
    syncCanvasDimensions();
  };

  measure();
  if (engineState && hasActiveRenderWork(engineState) && !pageHidden) {
    startLoop();
  }

  let ro: ResizeObserver | null = null;
  if (typeof ResizeObserver !== 'undefined') {
    ro = new ResizeObserver(measure);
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
  const mq =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)')
      : null;
  reducedMotion = mq?.matches ?? false;
  const onMotionChange = (event: MediaQueryListEvent): void => {
    reducedMotion = event.matches;
  };
  mq?.addEventListener('change', onMotionChange);

  return () => {
    stopLoop();
    mq?.removeEventListener('change', onMotionChange);
  };
});
</script>

<svelte:document onvisibilitychange={handleVisibilityChange} />

{#if showCanvas || visibleDrops.length > 0}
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

    {#each visibleDrops as { drop, festivalCopy, swayOffset, gid } (drop.id)}
      <div
        class="ambient-drop-fall pointer-events-none absolute top-0"
        style={`left:${drop.xPct}%; --drop-duration:${drop.durationMs}ms; --drop-sway:${swayOffset}px;`}
      >
        <button
          type="button"
          data-testid="ambient-falling-drop"
          data-drop-kind={drop.kind}
          data-drop-festival={drop.festivalId}
          aria-label={`${festivalCopy.dropName} · ${m.easterEggs.giftDrop.ariaLabel}`}
          title={festivalCopy.dropName}
          onclick={(event) => handleDropClick(drop, event)}
          class="ambient-drop-sway studio-focus-ring pointer-events-auto flex h-12 w-12 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent p-0 select-none"
        >
          <span class="ambient-drop-art block h-11 w-11">
            {#if drop.kind === 'gift'}
              <!-- 圣诞丝带礼盒 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <linearGradient id={`${gid}-box`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#fb7185" />
                    <stop offset="100%" stop-color="#be123c" />
                  </linearGradient>
                  <linearGradient id={`${gid}-rib`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#fef08a" />
                    <stop offset="100%" stop-color="#f59e0b" />
                  </linearGradient>
                </defs>
                <rect x="8" y="18" width="28" height="20" rx="4" fill={`url(#${gid}-box)`} />
                <rect x="6" y="13" width="32" height="7" rx="2.5" fill="#f43f5e" />
                <rect x="19.5" y="13" width="5" height="25" rx="1" fill={`url(#${gid}-rib)`} />
                <rect x="8" y="25.5" width="28" height="4" fill={`url(#${gid}-rib)`} opacity="0.92" />
                <path
                  d="M22 13 C17 6, 10 8, 13.5 13 C15.5 14.2, 19.5 13.8, 22 13 Z"
                  fill={`url(#${gid}-rib)`}
                />
                <path
                  d="M22 13 C27 6, 34 8, 30.5 13 C28.5 14.2, 24.5 13.8, 22 13 Z"
                  fill={`url(#${gid}-rib)`}
                />
                <circle cx="22" cy="13.2" r="2.4" fill="#fef9c3" />
                <rect x="9" y="14.2" width="11" height="1.6" rx="0.8" fill="#ffffff" opacity="0.45" />
              </svg>
            {:else if drop.kind === 'red-packet'}
              <!-- 红金新春福袋 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <linearGradient id={`${gid}-rp`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#ef4444" />
                    <stop offset="100%" stop-color="#991b1b" />
                  </linearGradient>
                  <linearGradient id={`${gid}-gold`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#fef08a" />
                    <stop offset="100%" stop-color="#d97706" />
                  </linearGradient>
                </defs>
                <rect x="10" y="7" width="24" height="30" rx="4.5" fill={`url(#${gid}-rp)`} />
                <path d="M10 14 Q22 22 34 14 L34 11.5 Q22 19 10 11.5 Z" fill={`url(#${gid}-gold)`} />
                <circle cx="22" cy="21" r="5.5" fill={`url(#${gid}-gold)`} />
                <rect
                  x="19.3"
                  y="18.3"
                  width="5.4"
                  height="5.4"
                  rx="0.9"
                  transform="rotate(45 22 21)"
                  fill="#b91c1c"
                />
                <circle cx="22" cy="21" r="1.4" fill="#fef9c3" />
                <line x1="22" y1="37" x2="22" y2="41" stroke="#f59e0b" stroke-width="2" stroke-linecap="round" />
                <rect x="12.5" y="9" width="7" height="1.5" rx="0.75" fill="#ffffff" opacity="0.35" />
              </svg>
            {:else if drop.kind === 'lantern'}
              <!-- 暖橙花灯 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <radialGradient id={`${gid}-lan`} cx="45%" cy="42%" r="60%">
                    <stop offset="0%" stop-color="#fef08a" />
                    <stop offset="55%" stop-color="#fb923c" />
                    <stop offset="100%" stop-color="#dc2626" />
                  </radialGradient>
                </defs>
                <line x1="22" y1="4" x2="22" y2="9.5" stroke="#fbbf24" stroke-width="2" stroke-linecap="round" />
                <rect x="16" y="8.5" width="12" height="3.2" rx="1.4" fill="#f59e0b" />
                <ellipse cx="22" cy="21.5" rx="12.5" ry="10.8" fill={`url(#${gid}-lan)`} />
                <ellipse cx="22" cy="21.5" rx="6.2" ry="10.4" fill="none" stroke="#b91c1c" stroke-width="1" opacity="0.45" />
                <rect x="16.5" y="31.5" width="11" height="3" rx="1.3" fill="#f59e0b" />
                <path d="M20 34.5 L19 40.5 M22 34.5 L22 41.5 M24 34.5 L25 40.5" stroke="#fbbf24" stroke-width="1.5" stroke-linecap="round" />
                <ellipse cx="17.5" cy="17.5" rx="2.4" ry="4" fill="#ffffff" opacity="0.35" />
              </svg>
            {:else if drop.kind === 'zongzi'}
              <!-- 青翠迷你粽 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <linearGradient id={`${gid}-zg`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#6ee7b7" />
                    <stop offset="55%" stop-color="#10b981" />
                    <stop offset="100%" stop-color="#047857" />
                  </linearGradient>
                </defs>
                <path
                  d="M22 7 C25 7, 36 27, 35 32 C34 36, 10 36, 9 32 C8 27, 19 7, 22 7 Z"
                  fill={`url(#${gid}-zg)`}
                />
                <path d="M13 28 Q22 23 32 27" fill="none" stroke="#fef3c7" stroke-width="2" stroke-linecap="round" />
                <path d="M17 17 Q22 24 27 33" fill="none" stroke="#fef3c7" stroke-width="1.7" stroke-linecap="round" />
                <circle cx="21.5" cy="24.5" r="2.1" fill="#fde68a" />
                <path d="M20 12 L15 22" stroke="#d1fae5" stroke-width="1.4" stroke-linecap="round" opacity="0.55" />
              </svg>
            {:else if drop.kind === 'mooncake'}
              <!-- 暖金月饼盒 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <radialGradient id={`${gid}-mc`} cx="40%" cy="35%" r="68%">
                    <stop offset="0%" stop-color="#fde68a" />
                    <stop offset="55%" stop-color="#f59e0b" />
                    <stop offset="100%" stop-color="#b45309" />
                  </radialGradient>
                </defs>
                <circle cx="22" cy="22" r="14.5" fill={`url(#${gid}-mc)`} />
                <circle cx="22" cy="22" r="14.5" fill="none" stroke="#fef3c7" stroke-width="2.2" stroke-dasharray="4 3" />
                <circle cx="22" cy="22" r="10" fill="none" stroke="#78350f" stroke-width="1.1" opacity="0.45" />
                <path
                  d="M24.5 15.5 A7 7 0 1 0 24.5 28.5 A5.2 5.2 0 1 1 24.5 15.5 Z"
                  fill="#fef9c3"
                />
                <circle cx="26.5" cy="20" r="1.3" fill="#fef9c3" />
              </svg>
            {:else if drop.kind === 'candy'}
              <!-- 糖果纸飞机 / 缤纷星糖 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <linearGradient id={`${gid}-cd`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#f472b6" />
                    <stop offset="50%" stop-color="#a855f7" />
                    <stop offset="100%" stop-color="#38bdf8" />
                  </linearGradient>
                </defs>
                <path d="M8 14 L15 20 L11 26 Z" fill="#f9a8d4" />
                <path d="M36 30 L29 24 L33 18 Z" fill="#7dd3fc" />
                <ellipse
                  cx="22"
                  cy="22"
                  rx="10.5"
                  ry="8"
                  transform="rotate(-24 22 22)"
                  fill={`url(#${gid}-cd)`}
                />
                <path
                  d="M15 23 Q21 17 28 20"
                  fill="none"
                  stroke="#ffffff"
                  stroke-width="2"
                  stroke-linecap="round"
                  opacity="0.72"
                />
                <circle cx="19" cy="18.5" r="1.6" fill="#fef9c3" opacity="0.85" />
              </svg>
            {:else if drop.kind === 'pumpkin'}
              <!-- 幽紫琥珀南瓜糖 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <linearGradient id={`${gid}-pk`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#fb923c" />
                    <stop offset="65%" stop-color="#ea580c" />
                    <stop offset="100%" stop-color="#7c3aed" />
                  </linearGradient>
                </defs>
                <path d="M22 12 C22 8, 25 6.5, 27.5 8" fill="none" stroke="#34d399" stroke-width="2.6" stroke-linecap="round" />
                <ellipse cx="15" cy="24.5" rx="7.5" ry="10.2" fill={`url(#${gid}-pk)`} />
                <ellipse cx="29" cy="24.5" rx="7.5" ry="10.2" fill={`url(#${gid}-pk)`} />
                <ellipse cx="22" cy="24.5" rx="7.6" ry="11.2" fill="#f97316" />
                <polygon points="16.5,21 19.5,23 16.5,24.2" fill="#fef08a" />
                <polygon points="27.5,21 24.5,23 27.5,24.2" fill="#fef08a" />
                <path d="M17.5 28 Q22 31.5 26.5 28" fill="none" stroke="#fef08a" stroke-width="1.8" stroke-linecap="round" />
              </svg>
            {:else if drop.kind === 'heart'}
              <!-- 柔光星尘心笺 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <linearGradient id={`${gid}-ht`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#fbcfe8" />
                    <stop offset="48%" stop-color="#f472b6" />
                    <stop offset="100%" stop-color="#db2777" />
                  </linearGradient>
                </defs>
                <path
                  d="M22 36 C10 27.5, 7 19.5, 11.2 13.5 C14.5 9, 20 10.5, 22 14.8 C24 10.5, 29.5 9, 32.8 13.5 C37 19.5, 34 27.5, 22 36 Z"
                  fill={`url(#${gid}-ht)`}
                />
                <path
                  d="M14.5 16.5 C15.2 14.2, 17.5 13.4, 19.2 14.4"
                  fill="none"
                  stroke="#ffffff"
                  stroke-width="2"
                  stroke-linecap="round"
                  opacity="0.65"
                />
                <polygon points="33,9 34,11.5 36.5,12.5 34,13.5 33,16 32,13.5 29.5,12.5 32,11.5" fill="#fef08a" />
              </svg>
            {:else if drop.kind === 'bubble'}
              <!-- 彩色音符泡泡 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <radialGradient id={`${gid}-bb`} cx="35%" cy="30%" r="70%">
                    <stop offset="0%" stop-color="#e0f2fe" stop-opacity="0.92" />
                    <stop offset="55%" stop-color="#38bdf8" stop-opacity="0.58" />
                    <stop offset="100%" stop-color="#8b5cf6" stop-opacity="0.82" />
                  </radialGradient>
                </defs>
                <circle cx="22" cy="22" r="14.5" fill={`url(#${gid}-bb)`} stroke="#bae6fd" stroke-width="1.4" />
                <path d="M13.5 16.5 A9.5 9.5 0 0 1 19 11.5" fill="none" stroke="#ffffff" stroke-width="2.1" stroke-linecap="round" opacity="0.82" />
                <ellipse cx="19.8" cy="27.2" rx="3.2" ry="2.3" transform="rotate(-18 19.8 27.2)" fill="#ffffff" />
                <path d="M22.4 26.5 V15.5 Q27.5 17 26.5 21" fill="none" stroke="#ffffff" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            {:else}
              <!-- 庆典星徽 -->
              <svg viewBox="0 0 44 44" class="h-full w-full drop-shadow-md" aria-hidden="true">
                <defs>
                  <linearGradient id={`${gid}-fw`} x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#fef08a" />
                    <stop offset="52%" stop-color="#f59e0b" />
                    <stop offset="100%" stop-color="#ef4444" />
                  </linearGradient>
                </defs>
                <polygon
                  points="22,6 25.8,15.8 36.2,16.4 28,23 30.8,33.2 22,27.4 13.2,33.2 16,23 7.8,16.4 18.2,15.8"
                  fill={`url(#${gid}-fw)`}
                />
                <circle cx="22" cy="21" r="4.2" fill="#fef9c3" />
                <circle cx="35" cy="9.5" r="1.8" fill="#7dd3fc" />
                <circle cx="9.5" cy="32.5" r="1.5" fill="#f9a8d4" />
              </svg>
            {/if}
          </span>
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .ambient-drop-fall {
    animation: ambient-drop-descent var(--drop-duration, 7800ms) linear forwards;
    will-change: transform, opacity;
  }

  .ambient-drop-sway {
    animation: ambient-drop-gentle-sway 2.8s ease-in-out infinite alternate;
    will-change: transform;
  }

  .ambient-drop-art {
    transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  @media (hover: hover) and (pointer: fine) {
    .ambient-drop-sway:hover .ambient-drop-art {
      transform: scale(1.14);
    }
  }

  @keyframes ambient-drop-descent {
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

  @keyframes ambient-drop-gentle-sway {
    0% {
      transform: translate3d(calc(var(--drop-sway, 10px) * -1), 0, 0) rotate(-6deg);
    }
    100% {
      transform: translate3d(var(--drop-sway, 10px), 0, 0) rotate(6deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .ambient-drop-fall,
    .ambient-drop-sway {
      animation: none;
    }
  }
</style>

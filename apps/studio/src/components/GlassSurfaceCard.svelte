<script lang="ts">
import { Sparkles } from '@lucide/svelte';
import { onMount } from 'svelte';
import { attachGlassPointerSpecular } from '../lib/glass-pointer';
import { resolveOpticalFilterParams } from '../lib/liquid-optics';
import {
  applyRubberBand,
  createDualClockScheduler,
  isAppleWebKitUserAgent,
  isSpringSettled,
  LIQUID_DRAG_SPRING,
  LIQUID_POSITION_SPRING,
  MAX_NON_DRAG_ANIMATION_MS,
  stepSpring1D,
} from '../lib/spring-physics';
import { glassStore, i18nStore } from '../lib/stores';
import { GLASS_INTENSITIES, GLASS_MODES } from '../lib/stores/glass.svelte';
import type { GlassIntensity, GlassSurfaceMode } from '../lib/types';
import LiquidGlassSegment from './ui/LiquidGlassSegment.svelte';

interface Props {
  embedded?: boolean;
}

let { embedded = false }: Props = $props();

let m = $derived(i18nStore.m);
let copy = $derived(m.common.glassSurface);

const modeItems = GLASS_MODES.map((id) => ({ id }));
const intensityItems = GLASS_INTENSITIES.map((id) => ({ id }));

let engineLabel = $derived.by(() => {
  if (glassStore.mode === 'off') {
    return copy.engines.off;
  }
  const caps = glassStore.capabilities;
  if (caps.nativeSupported && caps.backend === 'macos-ns-glass-effect') {
    return copy.engines.macosNative;
  }
  if (caps.nativeSupported && caps.backend === 'macos-visual-effect-fallback') {
    return copy.engines.macosFallback;
  }
  return copy.engines.webOptical;
});

// 交互式光学实验室：可自由按住拖曳的真实折射液态玻璃透镜胶囊
const LOUPE_W = 148;
const LOUPE_H = 66;
const LOUPE_MARGIN = 10;

let stageEl = $state<HTMLDivElement | null>(null);
let stageW = $state(280);
let stageH = $state(148);
let loupeX = $state(74);
let loupeY = $state(40);
let loupeDragging = $state(false);
let reducedMotion = $state(false);

let springX = { value: 74, velocity: 0 };
let springY = { value: 40, velocity: 0 };
let targetX = 74;
let targetY = 40;
let dragPointerId: number | null = null;
let grabOffsetX = LOUPE_W * 0.5;
let grabOffsetY = LOUPE_H * 0.5;

const isAppleWebKit =
  typeof navigator !== 'undefined' && isAppleWebKitUserAgent(navigator.userAgent);

let loupeOptics = $derived(
  resolveOpticalFilterParams({
    mode: glassStore.mode,
    intensity: glassStore.intensity,
    motion: loupeDragging ? 1 : 0.45,
    variant: 'loupe',
    reducedMotion,
  }),
);
let useSvgLoupeMirror = $derived(loupeOptics.enabled && !isAppleWebKit);

const loupeScheduler = createDualClockScheduler({
  onStep(dt, _source, elapsedMs) {
    if (!loupeDragging && elapsedMs >= MAX_NON_DRAG_ANIMATION_MS) {
      springX = { value: targetX, velocity: 0 };
      springY = { value: targetY, velocity: 0 };
      loupeX = targetX;
      loupeY = targetY;
      return false;
    }
    const cfg = loupeDragging ? LIQUID_DRAG_SPRING : LIQUID_POSITION_SPRING;
    springX = stepSpring1D(springX, targetX, dt, cfg);
    springY = stepSpring1D(springY, targetY, dt, cfg);
    loupeX = springX.value;
    loupeY = springY.value;

    const settled =
      !loupeDragging &&
      isSpringSettled(springX.value, targetX, springX.velocity) &&
      isSpringSettled(springY.value, targetY, springY.velocity);
    if (settled) {
      loupeX = targetX;
      loupeY = targetY;
      return false;
    }
    return true;
  },
});

function getStageBounds(): { minX: number; maxX: number; minY: number; maxY: number } {
  return {
    minX: LOUPE_MARGIN,
    maxX: Math.max(LOUPE_MARGIN, stageW - LOUPE_W - LOUPE_MARGIN),
    minY: LOUPE_MARGIN,
    maxY: Math.max(LOUPE_MARGIN, stageH - LOUPE_H - LOUPE_MARGIN),
  };
}

function centerLoupe(instant = false): void {
  const b = getStageBounds();
  targetX = b.minX + (b.maxX - b.minX) * 0.58;
  targetY = b.minY + (b.maxY - b.minY) * 0.5;
  if (instant || reducedMotion) {
    stopLoupeRaf();
    springX = { value: targetX, velocity: 0 };
    springY = { value: targetY, velocity: 0 };
    loupeX = targetX;
    loupeY = targetY;
    return;
  }
  ensureLoupeRaf();
}

function stopLoupeRaf(): void {
  loupeScheduler.stop();
}

function ensureLoupeRaf(): void {
  if (typeof window === 'undefined') return;
  if (loupeScheduler.isRunning()) {
    loupeScheduler.resetClockOrigin();
  } else {
    loupeScheduler.start();
  }
}

function handleVisibilityChange(): void {
  if (loupeScheduler.isRunning()) {
    loupeScheduler.nudge();
  }
}

function handleLoupePointerDown(event: PointerEvent): void {
  if (event.button !== 0 || !stageEl) return;
  const box = stageEl.getBoundingClientRect();
  const relX = event.clientX - box.left;
  const relY = event.clientY - box.top;
  grabOffsetX = relX - springX.value;
  grabOffsetY = relY - springY.value;
  dragPointerId = event.pointerId;
  loupeDragging = true;
  try {
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  } catch {
    // 静默兼容无 pointer capture 环境
  }
  ensureLoupeRaf();
}

function handleLoupePointerMove(event: PointerEvent): void {
  if (!loupeDragging || event.pointerId !== dragPointerId || !stageEl) return;
  const box = stageEl.getBoundingClientRect();
  const desiredX = event.clientX - box.left - grabOffsetX;
  const desiredY = event.clientY - box.top - grabOffsetY;
  const b = getStageBounds();

  if (desiredX < b.minX) {
    targetX = b.minX + applyRubberBand(desiredX - b.minX);
  } else if (desiredX > b.maxX) {
    targetX = b.maxX + applyRubberBand(desiredX - b.maxX);
  } else {
    targetX = desiredX;
  }

  if (desiredY < b.minY) {
    targetY = b.minY + applyRubberBand(desiredY - b.minY);
  } else if (desiredY > b.maxY) {
    targetY = b.maxY + applyRubberBand(desiredY - b.maxY);
  } else {
    targetY = desiredY;
  }

  if (reducedMotion) {
    loupeX = Math.max(b.minX, Math.min(b.maxX, desiredX));
    loupeY = Math.max(b.minY, Math.min(b.maxY, desiredY));
    springX = { value: loupeX, velocity: 0 };
    springY = { value: loupeY, velocity: 0 };
    return;
  }
  ensureLoupeRaf();
}

function handleLoupePointerUp(event: PointerEvent): void {
  if (!loupeDragging || event.pointerId !== dragPointerId) return;
  loupeDragging = false;
  dragPointerId = null;
  try {
    const el = event.currentTarget as HTMLElement;
    if (el.hasPointerCapture(event.pointerId)) {
      el.releasePointerCapture(event.pointerId);
    }
  } catch {
    // 忽略已释放指针异常
  }
  const b = getStageBounds();
  targetX = Math.max(b.minX, Math.min(b.maxX, targetX));
  targetY = Math.max(b.minY, Math.min(b.maxY, targetY));
  if (reducedMotion) {
    loupeX = targetX;
    loupeY = targetY;
    springX = { value: targetX, velocity: 0 };
    springY = { value: targetY, velocity: 0 };
  } else {
    ensureLoupeRaf();
  }
}

function handleModeChange(next: GlassSurfaceMode): void {
  glassStore.setMode(next);
}

function handleIntensityChange(next: GlassIntensity): void {
  glassStore.setIntensity(next);
}

onMount(() => {
  const mq =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)')
      : null;
  reducedMotion = mq?.matches ?? false;
  const onMotionChange = (e: MediaQueryListEvent): void => {
    reducedMotion = e.matches;
  };
  mq?.addEventListener('change', onMotionChange);

  const measureStage = (): void => {
    if (!stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    if (rect.width > 0 && rect.height > 0) {
      stageW = rect.width;
      stageH = rect.height;
      const b = getStageBounds();
      if (!loupeDragging) {
        const clampedX = Math.max(b.minX, Math.min(b.maxX, springX.value));
        const clampedY = Math.max(b.minY, Math.min(b.maxY, springY.value));
        springX.value = clampedX;
        springY.value = clampedY;
        targetX = clampedX;
        targetY = clampedY;
        loupeX = clampedX;
        loupeY = clampedY;
      }
    }
  };

  measureStage();
  centerLoupe(true);

  let ro: ResizeObserver | null = null;
  if (typeof ResizeObserver !== 'undefined' && stageEl) {
    ro = new ResizeObserver(measureStage);
    ro.observe(stageEl);
  }

  return () => {
    stopLoupeRaf();
    ro?.disconnect();
    mq?.removeEventListener('change', onMotionChange);
  };
});
</script>

<svelte:document onvisibilitychange={handleVisibilityChange} />

{#snippet opticalScene()}
  <div class="relative h-full w-full select-none">
    <!-- 声学对数坐标网格与 VDSF 频响曲线（高对比彩色高频纹理，直观放大 Snell 折射折弯） -->
    <svg
      class="h-full w-full"
      viewBox="0 0 320 156"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="mm3a-opt-curve-cyan" x1="0%" y1="0%" x2="100%" y2="0%">
          <stop offset="0%" stop-color="var(--color-accent-cyan)" />
          <stop offset="52%" stop-color="var(--color-accent-amber)" />
          <stop offset="100%" stop-color="var(--color-accent-rose)" />
        </linearGradient>
        <linearGradient id="mm3a-opt-fill" x1="0%" y1="0%" x2="0%" y2="100%">
          <stop offset="0%" stop-color="var(--color-accent-cyan)" stop-opacity="0.28" />
          <stop offset="100%" stop-color="var(--color-accent-rose)" stop-opacity="0.03" />
        </linearGradient>
      </defs>

      <!-- 精密网格线 -->
      <g stroke="var(--color-studio-border)" stroke-opacity="0.55" stroke-width="0.75">
        <line x1="0" y1="26" x2="320" y2="26" />
        <line x1="0" y1="52" x2="320" y2="52" />
        <line x1="0" y1="78" x2="320" y2="78" />
        <line x1="0" y1="104" x2="320" y2="104" />
        <line x1="0" y1="130" x2="320" y2="130" />
        <line x1="36" y1="0" x2="36" y2="156" />
        <line x1="84" y1="0" x2="84" y2="156" />
        <line x1="138" y1="0" x2="138" y2="156" />
        <line x1="196" y1="0" x2="196" y2="156" />
        <line x1="254" y1="0" x2="254" y2="156" />
        <line x1="296" y1="0" x2="296" y2="156" />
      </g>

      <!-- 彩色高频参考波纹 + VDSF 目标频响曲线 -->
      <path
        d="M0 108 C 44 96, 76 62, 118 68 C 162 74, 198 42, 240 50 C 274 56, 298 86, 320 96 L 320 156 L 0 156 Z"
        fill="url(#mm3a-opt-fill)"
      />
      <path
        d="M0 108 C 44 96, 76 62, 118 68 C 162 74, 198 42, 240 50 C 274 56, 298 86, 320 96"
        fill="none"
        stroke="url(#mm3a-opt-curve-cyan)"
        stroke-width="2.6"
        stroke-linecap="round"
      />
      <path
        d="M0 86 C 52 78, 96 106, 152 94 C 204 82, 248 64, 320 74"
        fill="none"
        stroke="var(--color-accent-rose)"
        stroke-opacity="0.72"
        stroke-width="1.5"
        stroke-dasharray="4 3"
      />
      <path
        d="M0 124 C 58 118, 108 54, 174 60 C 232 66, 276 34, 320 44"
        fill="none"
        stroke="var(--color-accent-amber)"
        stroke-opacity="0.68"
        stroke-width="1.4"
      />
    </svg>

    <!-- 清晰声学标尺文字层（穿透透镜边缘时可直观观察 Snell 弯曲与中心锐度） -->
    <div
      class="pointer-events-none absolute inset-x-3 top-2.5 flex items-center justify-between font-mono text-[10px] font-semibold tracking-wider text-studio-ink/90"
    >
      <span>VDSF · 20Hz–20kHz</span>
      <span class="text-accent-cyan">0.0 dB</span>
    </div>
    <div
      class="pointer-events-none absolute inset-x-3 bottom-2 flex items-center justify-between font-mono text-[9px] text-studio-muted"
    >
      <span>20Hz</span>
      <span>100Hz</span>
      <span>1kHz</span>
      <span>6kHz</span>
      <span>20kHz</span>
    </div>
  </div>
{/snippet}

<section
  class={embedded
    ? 'space-y-4 border-t border-studio-border-soft pt-4'
    : 'space-y-4 rounded-2xl border border-studio-border bg-studio-panel p-4'}
  aria-label={copy.title}
>
  <div class="flex flex-wrap items-start justify-between gap-2">
    <div class="flex items-start gap-2">
      <Sparkles class="mt-0.5 h-4 w-4 shrink-0 text-accent-cyan" />
      <div>
        <h3 class="text-sm font-semibold text-studio-ink">{copy.title}</h3>
        <p class="mt-0.5 text-xs text-studio-muted">{copy.subtitle}</p>
      </div>
    </div>

    <span
      class="studio-glass-pill inline-flex items-center gap-1.5 rounded-full border border-studio-border px-2.5 py-1 text-[11px] font-medium text-accent-cyan"
    >
      <span
        class={`h-1.5 w-1.5 rounded-full ${
          glassStore.mode === 'off' ? 'bg-studio-subtle' : 'bg-accent-cyan'
        }`}
      ></span>
      <span>{engineLabel}</span>
    </span>
  </div>

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <div class="space-y-3 lg:col-span-7">
      <div class="space-y-1.5">
        <div class="text-xs font-medium text-studio-muted">{copy.modeLabel}</div>
        <LiquidGlassSegment
          items={modeItems}
          value={glassStore.mode}
          role="radiogroup"
          ariaLabel={copy.modeLabel}
          slotName="glass-surface-mode"
          accent="cyan"
          trackClass="gap-1.5 p-1"
          itemClass="flex flex-col items-start px-3 py-2"
          onChange={handleModeChange}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={`text-xs font-semibold ${active ? 'text-studio-ink' : 'text-studio-muted'}`}
            >
              {copy.modes[entry.id].label}
            </span>
            <span class="mt-0.5 line-clamp-2 text-[10px] leading-snug text-studio-subtle">
              {copy.modes[entry.id].desc}
            </span>
          {/snippet}
        </LiquidGlassSegment>
      </div>

      <div class="space-y-1.5">
        <div class="text-xs font-medium text-studio-muted">{copy.intensityLabel}</div>
        <LiquidGlassSegment
          items={intensityItems}
          value={glassStore.intensity}
          role="radiogroup"
          ariaLabel={copy.intensityLabel}
          slotName="glass-surface-intensity"
          accent="cyan"
          disabled={glassStore.mode === 'off'}
          trackClass="gap-1 p-1"
          itemClass="flex items-center justify-center px-3 py-1.5 text-center"
          onChange={handleIntensityChange}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={`text-xs font-medium ${
                glassStore.mode === 'off'
                  ? 'text-studio-disabled'
                  : active
                    ? 'text-studio-ink'
                    : 'text-studio-muted'
              }`}
            >
              {copy.intensities[entry.id].label}
            </span>
          {/snippet}
        </LiquidGlassSegment>
      </div>
    </div>

    <!-- 交互式光学实验室：高频 VDSF 频谱画布 + 可自由按住拖曳的真实折射液态玻璃透镜胶囊 -->
    <div class="flex flex-col justify-between gap-1.5 lg:col-span-5">
      <div class="flex items-center justify-between gap-2 text-xs font-medium text-studio-muted">
        <span>{copy.previewLabel}</span>
        <span class="font-mono text-[10px] text-accent-amber">
          {copy.modes[glassStore.mode].label} · {copy.intensities[glassStore.intensity].label}
        </span>
      </div>

      <div
        bind:this={stageEl}
        data-testid="glass-optical-lab"
        class="relative min-h-36 flex-1 overflow-hidden rounded-xl border border-studio-border-soft bg-studio-bg"
      >
        {@render opticalScene()}

        <!-- 可鼠标/触控直接按住自由拖曳的真实折射液态玻璃透镜胶囊（双击居中） -->
        <div
          {@attach attachGlassPointerSpecular}
          role="slider"
          tabindex="0"
          aria-label={copy.previewSampleTitle}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round((loupeX / Math.max(stageW - LOUPE_W, 1)) * 100)}
          data-testid="glass-optical-loupe"
          class={`lg-lab-loupe absolute top-0 left-0 select-none overflow-hidden rounded-[22px] ${
            loupeDragging ? 'cursor-grabbing' : 'cursor-grab'
          } ${
            glassStore.mode === 'liquid'
              ? isAppleWebKit
                ? 'lg-lab-loupe-liquid lg-lab-loupe-webkit'
                : 'lg-lab-loupe-liquid'
              : glassStore.mode === 'frosted'
                ? 'lg-lab-loupe-frosted'
                : 'lg-lab-loupe-off'
          }`}
          style:width={`${LOUPE_W}px`}
          style:height={`${LOUPE_H}px`}
          style:transform={`translate3d(${loupeX.toFixed(2)}px, ${loupeY.toFixed(2)}px, 0) scale(${loupeDragging && glassStore.mode === 'liquid' ? 1.04 : 1})`}
          onpointerdown={handleLoupePointerDown}
          onpointermove={handleLoupePointerMove}
          onpointerup={handleLoupePointerUp}
          onpointercancel={handleLoupePointerUp}
          ondblclick={() => centerLoupe(false)}
          onkeydown={(e) => {
            const b = getStageBounds();
            const step = 14;
            if (e.key === 'ArrowLeft') {
              e.preventDefault();
              targetX = Math.max(b.minX, targetX - step);
              ensureLoupeRaf();
            } else if (e.key === 'ArrowRight') {
              e.preventDefault();
              targetX = Math.min(b.maxX, targetX + step);
              ensureLoupeRaf();
            } else if (e.key === 'ArrowUp') {
              e.preventDefault();
              targetY = Math.max(b.minY, targetY - step);
              ensureLoupeRaf();
            } else if (e.key === 'ArrowDown') {
              e.preventDefault();
              targetY = Math.min(b.maxY, targetY + step);
              ensureLoupeRaf();
            } else if (e.key === 'Home') {
              e.preventDefault();
              centerLoupe(false);
            }
          }}
        >
          {#if useSvgLoupeMirror}
            <!-- Chromium Portal-Mirror 真实折射层：外层透镜视口 1:1 挂 #mm3a-lens-loupe，内层反向锁定场景坐标 -->
            <div
              aria-hidden="true"
              class="pointer-events-none absolute inset-0 overflow-hidden rounded-[inherit]"
              style:filter="url(#mm3a-lens-loupe)"
            >
              <div
                class="pointer-events-none absolute top-0 left-0"
                style:width={`${stageW}px`}
                style:height={`${stageH}px`}
                style:transform-origin={`${(loupeX + LOUPE_W * 0.5).toFixed(2)}px ${(loupeY + LOUPE_H * 0.5).toFixed(2)}px`}
                style:transform={`translate3d(${(-loupeX).toFixed(2)}px, ${(-loupeY).toFixed(2)}px, 0) scale(${loupeOptics.magnification})`}
              >
                {@render opticalScene()}
              </div>
            </div>
          {/if}

          <!-- 通透无遮挡光学玻璃透镜：保持中央折射视窗 100% 清晰，仅在边缘落极简高对比微标签 -->
          <div
            class="pointer-events-none relative z-10 flex h-full w-full flex-col justify-between p-2"
          >
            <div class="flex items-center justify-end">
              <span
                class="h-1.5 w-1.5 shrink-0 rounded-full bg-accent-cyan shadow-[0_0_8px_var(--color-accent-cyan)]"
              ></span>
            </div>
            <div class="flex items-center justify-between gap-1.5">
              <span
                class="inline-flex items-center rounded-full border border-studio-border/75 bg-studio-surface/78 px-2 py-0.5 text-[10px] font-semibold tracking-wide text-studio-ink backdrop-blur-sm"
              >
                {copy.modes[glassStore.mode].label}
              </span>
            </div>
          </div>
        </div>
      </div>

      <p class="text-[10px] leading-snug text-studio-subtle">
        {copy.previewSampleMeta}
      </p>
    </div>
  </div>
</section>

<style>
  .lg-lab-loupe {
    touch-action: none;
    will-change: transform;
  }

  .lg-lab-loupe-liquid {
    background-color: color-mix(in oklab, var(--color-studio-panel) 18%, transparent);
    background-image:
      radial-gradient(
        180px circle at var(--lg-pointer-x, 28%) var(--lg-pointer-y, 12%),
        color-mix(in oklab, #ffffff var(--lg-pointer-alpha, 20%), transparent),
        transparent 68%
      ),
      var(--lg-specular);
    box-shadow:
      0 14px 32px -10px color-mix(in oklab, #02040a 62%, transparent),
      inset 0 1.5px 0 0 var(--lg-border-top),
      inset 1px 0 0 0 var(--lg-border-edge),
      inset 0 2px 5px -2px var(--lg-recess-groove),
      inset 0 -1px 0 0 var(--lg-border-bottom),
      0 0 0 1px color-mix(in oklab, #ffffff 28%, var(--color-studio-border));
  }

  .lg-lab-loupe-webkit {
    background-color: color-mix(in oklab, var(--color-studio-panel) 10%, transparent);
    -webkit-backdrop-filter: blur(1.5px) saturate(210%) contrast(1.06) brightness(1.04);
    backdrop-filter: blur(1.5px) saturate(210%) contrast(1.06) brightness(1.04);
  }

  :global(:root[data-os='linux']) .lg-lab-loupe-webkit {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  .lg-lab-loupe-frosted {
    background-color: color-mix(in oklab, var(--color-studio-panel) 84%, transparent);
    -webkit-backdrop-filter: blur(12px) saturate(130%);
    backdrop-filter: blur(12px) saturate(130%);
    box-shadow:
      0 10px 24px -10px color-mix(in oklab, #02040a 48%, transparent),
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 16%, transparent),
      0 0 0 1px var(--color-studio-border);
  }

  .lg-lab-loupe-off {
    background-color: var(--color-studio-panel);
    box-shadow:
      0 8px 20px -10px color-mix(in oklab, #02040a 45%, transparent),
      0 0 0 1px var(--color-studio-border);
  }
</style>

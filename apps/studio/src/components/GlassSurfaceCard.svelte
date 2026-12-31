<script lang="ts">
import { Sparkles, Waves } from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { attachGlassPointerSpecular } from '../lib/glass-pointer';
import { LiquidGlassGlEngine, LiquidGlassGlPool } from '../lib/liquid-glass-gl';
import {
  BUILTIN_MOTION_STYLE_IDS,
  type BuiltinMotionStyleId,
  glassStore,
  motionStore,
  themeStore,
} from '../lib/stores';
import { GLASS_INTENSITIES, GLASS_MODES } from '../lib/stores/glass.svelte';
import type { GlassIntensity, GlassSurfaceMode } from '../lib/types';
import {
  GlassLabController,
  LOUPE_H,
  LOUPE_W,
} from '../lib/ui-engines/glass-lab-controller.svelte';
import { useViewActive, useViewI18n } from '../lib/view-active-context';
import { isBuiltinMotionStyleId } from '../lib/visual/motion-registry';
import InfoTip from './ui/InfoTip.svelte';
import LiquidGlassSegment from './ui/LiquidGlassSegment.svelte';

interface Props {
  embedded?: boolean;
  /** 视图保活可见信号：隐藏时仅停调度器与标记 GL 槽空闲，绝不销毁上下文。 */
  active?: boolean;
}

let { embedded = false, active = true }: Props = $props();

const isViewActive = useViewActive();
const viewI18n = useViewI18n();
let effectiveActive = $derived(active && isViewActive());

let m = $derived(viewI18n.m);
let copy = $derived(m.common.glassSurface);
let motionCopy = $derived(m.common.motionKinetics);

const modeItems = GLASS_MODES.map((id) => ({ id }));
const intensityItems = GLASS_INTENSITIES.map((id) => ({ id }));
const motionItems = BUILTIN_MOTION_STYLE_IDS.map((id) => ({ id }));
const opticalLabGlPool = new LiquidGlassGlPool(1);

let stageEl = $state<HTMLDivElement | null>(null);
let glCanvasEl = $state<HTMLCanvasElement | null>(null);

const lab = new GlassLabController({
  getActive: () => effectiveActive,
  getStageEl: () => stageEl,
  getGlCanvasEl: () => glCanvasEl,
  createGlEngine: (canvas, opts) =>
    new LiquidGlassGlEngine(canvas, { ...opts, pool: opticalLabGlPool, pinned: true }),
});

let cachedOpticalEngine = lab.effectiveOpticalEngine;
let cachedGlReady = lab.glReady;
let cachedGlErrors = lab.glErrors;
let cachedLoupeActive = lab.isWebGlLoupeActive;
let cachedMaterialSpec = lab.materialSpec;

let displayOpticalEngine = $derived.by(() => {
  if (!effectiveActive) return cachedOpticalEngine;
  cachedOpticalEngine = lab.effectiveOpticalEngine;
  return cachedOpticalEngine;
});
let displayGlReady = $derived.by(() => {
  if (!effectiveActive) return cachedGlReady;
  cachedGlReady = lab.glReady;
  return cachedGlReady;
});
let displayGlErrors = $derived.by(() => {
  if (!effectiveActive) return cachedGlErrors;
  cachedGlErrors = lab.glErrors;
  return cachedGlErrors;
});
let displayLoupeActive = $derived.by(() => {
  if (!effectiveActive) return cachedLoupeActive;
  cachedLoupeActive = lab.isWebGlLoupeActive;
  return cachedLoupeActive;
});
let displayMaterialSpec = $derived.by(() => {
  if (!effectiveActive) return cachedMaterialSpec;
  cachedMaterialSpec = lab.materialSpec;
  return cachedMaterialSpec;
});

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

function motionStyleCopy(id: BuiltinMotionStyleId) {
  if (id === 'elastic-wrap') return motionCopy.styles.elasticWrap;
  if (id === 'smooth') return motionCopy.styles.smooth;
  return motionCopy.styles.minimal;
}

let effectiveMotionBadge = $derived.by(() => {
  const id = motionStore.effectiveStyleId;
  if (isBuiltinMotionStyleId(id)) {
    return motionStyleCopy(id).label;
  }
  return motionCopy.styles.elasticWrap.label;
});

function handleModeChange(next: GlassSurfaceMode): void {
  glassStore.setMode(next);
}

function handleIntensityChange(next: GlassIntensity): void {
  glassStore.setIntensity(next);
}

function handleMotionStyleChange(next: BuiltinMotionStyleId): void {
  motionStore.setStyle(next);
}

$effect(() => {
  const isActive = effectiveActive;
  const allow = lab.allowWebGlLoupe;
  untrack(() => {
    lab.syncActiveEffect(isActive, allow);
  });
});

$effect(() => {
  if (!effectiveActive) return;
  const _themeId = themeStore.activeThemeId;
  const _theme = themeStore.theme;
  const _scheme = themeStore.resolvedScheme;
  const _locale = viewI18n.locale;
  const _mode = glassStore.mode;
  const allow = lab.allowWebGlLoupe;
  void _themeId;
  void _theme;
  void _scheme;
  void _locale;
  void _mode;
  untrack(() => {
    lab.syncSceneDirtyEffect(allow);
  });
});

$effect(() => {
  if (!effectiveActive) return;
  const _intensity = glassStore.intensity;
  const allow = lab.allowWebGlLoupe;
  void _intensity;
  untrack(() => {
    lab.syncIntensityUniformEffect(allow);
  });
});

onMount(() => lab.mount());
</script>

<svelte:document onvisibilitychange={() => lab.handleVisibilityChange()} />

{#snippet opticalScene()}
  <div data-optical-scene-root="1" class="relative h-full w-full select-none">
    <!-- 声学对数坐标网格与 VDSF 频响曲线（高对比彩色高频纹理，直观放大 Snell 折射与 5 通道色散） -->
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
    : 'studio-section-card space-y-4 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel p-4'}
  aria-label={copy.title}
>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-center gap-2">
      <Sparkles class="h-4 w-4 shrink-0 text-accent-cyan" />
      <h3 class="text-sm font-semibold text-studio-ink">{copy.title}</h3>
      <InfoTip text={copy.accessibilityTip} title={copy.title} />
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
          class="[--lg-seg-track-radius:var(--studio-radius-inner)]"
          trackClass="gap-1.5 p-1"
          itemClass="flex flex-col items-start px-2.5 py-2"
          onChange={handleModeChange}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={`text-xs font-semibold ${active ? 'text-studio-ink' : 'text-studio-muted'}`}
            >
              {copy.modes[entry.id].label}
            </span>
            <span class="mt-0.5 line-clamp-2 text-[10.5px] leading-[1.35] text-studio-subtle">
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
          class="[--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
          trackClass="gap-1 rounded-full p-1"
          itemClass="flex items-center justify-center rounded-full px-3 py-1.5 text-center"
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

    <!-- 交互式光学实验室：高频 VDSF 频谱画布 + 全端同源 WebGL2 5 通道色散可拖曳透镜 -->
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
        class="relative min-h-36 flex-1 overflow-hidden rounded-[var(--studio-radius-inner)] border-0 bg-studio-bg"
      >
        {@render opticalScene()}

        {#key lab.canvasKey}
          <canvas
            bind:this={glCanvasEl}
            aria-hidden="true"
            data-testid="glass-optical-loupe-gl"
            data-optical-engine={displayOpticalEngine}
            data-gl-ready={displayGlReady ? '1' : '0'}
            data-gl-errors={String(displayGlErrors)}
            style:display={displayLoupeActive ? 'block' : 'none'}
            class="lg-lab-gl-canvas pointer-events-none absolute inset-0 h-full w-full"
          ></canvas>
        {/key}

        <div
          {@attach attachGlassPointerSpecular}
          role="slider"
          tabindex="0"
          aria-label={copy.previewSampleTitle}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round((lab.loupeX / Math.max(lab.stageW - LOUPE_W, 1)) * 100)}
          data-testid="glass-optical-loupe"
          data-optical-engine={displayOpticalEngine}
          class={`lg-lab-loupe absolute top-0 left-0 select-none overflow-hidden rounded-full ${
            lab.loupeDragging ? 'cursor-grabbing' : 'cursor-grab'
          } ${
            displayMaterialSpec.supportsRefraction
              ? displayLoupeActive
                ? 'lg-lab-loupe-gl-host'
                : 'lg-lab-loupe-liquid lg-lab-loupe-fallback'
              : displayMaterialSpec.loupeClass
          }`}
          style:width={`${LOUPE_W}px`}
          style:height={`${LOUPE_H}px`}
          style:transform={`translate3d(${lab.loupeX.toFixed(2)}px, ${lab.loupeY.toFixed(2)}px, 0) scaleX(${lab.loupeScaleX.toFixed(4)}) scaleY(${lab.loupeScaleY.toFixed(4)})`}
          onpointerdown={(e) => lab.handleLoupePointerDown(e)}
          onpointermove={(e) => lab.handleLoupePointerMove(e)}
          onpointerup={(e) => lab.handleLoupePointerUp(e)}
          onpointercancel={(e) => lab.handleLoupePointerUp(e)}
          ondblclick={() => lab.centerLoupe(false)}
          onkeydown={(e) => lab.handleLoupeKeydown(e)}
        >
          <div
            class="pointer-events-none relative z-10 flex h-full w-full flex-col justify-between px-4 py-2"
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

  <!-- 正交独立模块：交互动效风格（关闭玻璃材质后仍完整保留弹性包裹与物理反馈） -->
  <div class="space-y-2.5 border-t border-studio-border-soft pt-3.5">
    <div class="flex flex-wrap items-start justify-between gap-2">
      <div class="flex items-start gap-2">
        <Waves class="mt-0.5 h-4 w-4 shrink-0 text-accent-cyan" />
        <div>
          <h4 class="text-xs font-semibold text-studio-ink">{motionCopy.title}</h4>
          <p class="mt-0.5 text-[11px] text-studio-muted">{motionCopy.subtitle}</p>
        </div>
      </div>

      <span
        data-testid="motion-kinetics-badge"
        class="inline-flex items-center gap-1.5 rounded-full border border-studio-border bg-studio-surface px-2.5 py-0.5 text-[10.5px] font-medium text-studio-muted"
      >
        <span class="h-1.5 w-1.5 rounded-full bg-accent-cyan"></span>
        <span>{motionStore.reducedMotion ? motionCopy.reducedMotionActive : effectiveMotionBadge}</span>
      </span>
    </div>

    <LiquidGlassSegment
      items={motionItems}
      value={motionStore.styleId as BuiltinMotionStyleId}
      role="radiogroup"
      ariaLabel={motionCopy.title}
      slotName="motion-kinetics-style"
      accent="cyan"
      class="[--lg-seg-track-radius:var(--studio-radius-inner)]"
      trackClass="gap-1.5 p-1"
      itemClass="flex flex-col items-center justify-center px-2 py-2 text-center sm:items-start sm:px-2.5 sm:text-left"
      onChange={handleMotionStyleChange}
    >
      {#snippet item({ item: entry, active })}
        <span
          class={`whitespace-nowrap text-xs font-semibold ${active ? 'text-studio-ink' : 'text-studio-muted'}`}
        >
          {motionStyleCopy(entry.id).label}
        </span>
        <span class="mt-0.5 hidden line-clamp-2 text-[10.5px] leading-[1.35] text-studio-subtle sm:block">
          {motionStyleCopy(entry.id).desc}
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </div>
</section>

<style>
  .lg-lab-gl-canvas {
    z-index: 15;
    contain: strict;
  }

  .lg-lab-loupe {
    z-index: 20;
    touch-action: none;
    will-change: transform;
  }

  .lg-lab-loupe-gl-host {
    background-color: transparent;
    background-image: radial-gradient(
      160px circle at var(--lg-pointer-x, 28%) var(--lg-pointer-y, 12%),
      color-mix(in oklab, #ffffff var(--lg-pointer-alpha, 12%), transparent),
      transparent 66%
    );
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

  .lg-lab-loupe-fallback {
    background-color: color-mix(in oklab, var(--color-studio-panel) 10%, transparent);
    -webkit-backdrop-filter: blur(1.5px) saturate(210%) contrast(1.06) brightness(1.04);
    backdrop-filter: blur(1.5px) saturate(210%) contrast(1.06) brightness(1.04);
  }

  :global(:root[data-os='linux']) .lg-lab-loupe-fallback {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  .lg-lab-loupe-frosted {
    background-color: color-mix(in oklab, var(--color-studio-panel) 84%, transparent);
    -webkit-backdrop-filter: blur(12px) saturate(130%);
    backdrop-filter: blur(12px) saturate(130%);
    box-shadow:
      0 10px 24px -10px color-mix(in oklab, #02040a 48%, transparent),
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 18%, transparent),
      0 0 0 1px var(--color-studio-border);
  }

  .lg-lab-loupe-off {
    background-color: var(--color-studio-panel);
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 24%, transparent),
      0 6px 18px -8px color-mix(in oklab, #02040a 36%, transparent),
      0 1px 3px color-mix(in oklab, #02040a 14%, transparent),
      0 0 0 1px var(--color-studio-border);
  }
</style>

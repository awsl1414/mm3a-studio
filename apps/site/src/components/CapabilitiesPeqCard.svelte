<script lang="ts">
import { SlidersHorizontal } from '@lucide/svelte';
import {
  computeCurvePaths,
  PEQ_PREVIEW_PRESETS,
  type PeqBandSpec,
  sampleCurvePoint,
} from '../lib/acoustic-curve';
import {
  prefersReducedMotion,
  SPRING_CURVE,
  type SpringState1D,
  scrollReveal,
  spotlightCard,
  stepSpring1D,
} from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';

let activePresetId = $state<string>('vdsf');
let isZh = $derived(siteState.locale === 'zh-CN');

let activePreset = $derived(
  PEQ_PREVIEW_PRESETS.find((item) => item.id === activePresetId) ?? PEQ_PREVIEW_PRESETS[1],
);

let presetOptions = $derived<readonly SpringSegmentOption<string>[]>(
  PEQ_PREVIEW_PRESETS.map((preset) => ({
    value: preset.id,
    label: isZh ? preset.labelZh : preset.labelEn,
  })),
);

const SVG_H = 148;
const PAD_X = 12;
const PAD_Y = 16;
const FREQ_TICKS = ['20 Hz', '100', '1 kHz', '5k', '20k'] as const;

const initialBands = PEQ_PREVIEW_PRESETS[1].bands;
let renderedBands = $state.raw<readonly PeqBandSpec[]>(initialBands);
let renderedPreGain = $state<number>(PEQ_PREVIEW_PRESETS[1].preGainDb);
let formattedPreGain = $derived(
  Math.abs(renderedPreGain) < 0.05 ? '0.0' : renderedPreGain.toFixed(1),
);
let stageWidth = $state<number>(440);
let peqStageEl = $state<HTMLElement | null>(null);
let resonanceBeadEl = $state<HTMLElement | null>(null);

let svgW = $derived(Math.max(240, Math.round(stageWidth)));
let curve = $derived(computeCurvePaths(renderedBands, svgW, SVG_H, PAD_X, PAD_Y, 92));

interface BandSprings {
  logFreq: SpringState1D;
  gainDb: SpringState1D;
  q: SpringState1D;
}

const bandSprings: BandSprings[] = initialBands.map((b) => ({
  logFreq: { value: Math.log10(b.freqHz), velocity: 0 },
  gainDb: { value: b.gainDb, velocity: 0 },
  q: { value: b.q, velocity: 0 },
}));
const preGainSpring: SpringState1D = { value: PEQ_PREVIEW_PRESETS[1].preGainDb, velocity: 0 };

let morphRafId = 0;
let morphLastTime = 0;
let currentBandsRef: readonly PeqBandSpec[] = initialBands;
let reducedMotion = $state<boolean>(prefersReducedMotion());
let repositionBead: (() => void) | null = null;

$effect(() => {
  if (typeof window === 'undefined' || !window.matchMedia) {
    return;
  }
  const mql = window.matchMedia('(prefers-reduced-motion: reduce)');
  reducedMotion = mql.matches;
  const onChange = (event: MediaQueryListEvent) => {
    reducedMotion = event.matches;
  };
  mql.addEventListener('change', onChange);
  return () => {
    mql.removeEventListener('change', onChange);
  };
});

$effect(() => {
  const targetPreset = activePreset;
  const targetBands = targetPreset.bands;

  if (reducedMotion) {
    for (let i = 0; i < bandSprings.length; i++) {
      const tb = targetBands[i] ?? targetBands[targetBands.length - 1];
      bandSprings[i].logFreq = { value: Math.log10(tb.freqHz), velocity: 0 };
      bandSprings[i].gainDb = { value: tb.gainDb, velocity: 0 };
      bandSprings[i].q = { value: tb.q, velocity: 0 };
    }
    preGainSpring.value = targetPreset.preGainDb;
    preGainSpring.velocity = 0;
    renderedBands = targetBands;
    currentBandsRef = targetBands;
    renderedPreGain = targetPreset.preGainDb;
    repositionBead?.();
    return;
  }

  const tickMorph = (now: number) => {
    const dt = morphLastTime === 0 ? 1 / 60 : (now - morphLastTime) / 1000;
    morphLastTime = now;

    stepSpring1D(preGainSpring, targetPreset.preGainDb, dt, SPRING_CURVE);
    let allSettled =
      Math.abs(preGainSpring.value - targetPreset.preGainDb) < 0.02 &&
      Math.abs(preGainSpring.velocity) < 0.1;
    const nextBands: PeqBandSpec[] = [];

    for (let i = 0; i < bandSprings.length; i++) {
      const tb = targetBands[i] ?? targetBands[targetBands.length - 1];
      const sp = bandSprings[i];
      const targetLogFreq = Math.log10(tb.freqHz);
      stepSpring1D(sp.logFreq, targetLogFreq, dt, SPRING_CURVE);
      const sGain = stepSpring1D(sp.gainDb, tb.gainDb, dt, SPRING_CURVE);
      stepSpring1D(sp.q, tb.q, dt, SPRING_CURVE);
      const sFreq =
        Math.abs(sp.logFreq.value - targetLogFreq) < 0.002 && Math.abs(sp.logFreq.velocity) < 0.02;
      const sQ = Math.abs(sp.q.value - tb.q) < 0.005 && Math.abs(sp.q.velocity) < 0.05;
      if (!sFreq || !sGain || !sQ) {
        allSettled = false;
      }
      nextBands.push({
        id: tb.id,
        freqHz: Math.max(20, Math.min(20000, 10 ** sp.logFreq.value)),
        gainDb: sp.gainDb.value,
        q: Math.max(0.25, sp.q.value),
        type: tb.type,
      });
    }

    if (allSettled) {
      renderedBands = targetBands;
      currentBandsRef = targetBands;
      renderedPreGain = targetPreset.preGainDb;
      repositionBead?.();
      morphRafId = 0;
      morphLastTime = 0;
      return;
    }

    renderedBands = nextBands;
    currentBandsRef = nextBands;
    renderedPreGain = preGainSpring.value;
    morphRafId = window.requestAnimationFrame(tickMorph);
  };

  if (morphRafId !== 0) {
    window.cancelAnimationFrame(morphRafId);
    morphRafId = 0;
  }
  morphLastTime = 0;
  morphRafId = window.requestAnimationFrame(tickMorph);

  return () => {
    if (morphRafId !== 0) {
      window.cancelAnimationFrame(morphRafId);
      morphRafId = 0;
    }
  };
});

$effect(() => {
  const stage = peqStageEl;
  const bead = resonanceBeadEl;
  const isReduced = reducedMotion;
  if (!stage || !bead) {
    return;
  }

  let rafId = 0;
  let lastTime = 0;
  let phase = 0.22;
  let isVisible = false;
  let isTabVisible = !document.hidden;
  let stageW = Math.max(240, stage.clientWidth || 440);
  const stageH = SVG_H;

  const updateBead = () => {
    const t = 0.04 + (0.5 - 0.5 * Math.cos(phase)) * 0.92;
    const pt = sampleCurvePoint(currentBandsRef, t, stageW, stageH, PAD_X, PAD_Y);
    bead.style.transform = `translate3d(${pt.x.toFixed(2)}px, ${pt.y.toFixed(2)}px, 0)`;
  };

  repositionBead = updateBead;

  const stop = () => {
    if (rafId !== 0) {
      window.cancelAnimationFrame(rafId);
      rafId = 0;
    }
    lastTime = 0;
  };

  const frame = (now: number) => {
    if (!isVisible || !isTabVisible || isReduced) {
      stop();
      return;
    }
    const dt = lastTime === 0 ? 1 / 60 : Math.min((now - lastTime) / 1000, 0.05);
    lastTime = now;
    phase += dt * 0.78;
    updateBead();
    rafId = window.requestAnimationFrame(frame);
  };

  const start = () => {
    if (isReduced) {
      stop();
      updateBead();
      return;
    }
    if (rafId === 0 && isVisible && isTabVisible) {
      lastTime = 0;
      rafId = window.requestAnimationFrame(frame);
    }
  };

  if (Math.abs(stageW - stageWidth) >= 2) {
    stageWidth = stageW;
  }
  updateBead();

  const ro =
    typeof ResizeObserver !== 'undefined'
      ? new ResizeObserver((entries) => {
          const entry = entries[0];
          const nextW = Math.max(240, Math.round(entry?.contentRect.width || stageW));
          if (nextW !== stageW) {
            stageW = nextW;
            stageWidth = nextW;
            updateBead();
          }
        })
      : null;
  ro?.observe(stage);

  const io =
    'IntersectionObserver' in window
      ? new IntersectionObserver(
          (entries) => {
            isVisible = entries.some((e) => e.isIntersecting);
            if (isVisible && isTabVisible) {
              start();
            } else {
              stop();
            }
          },
          { threshold: 0.05 },
        )
      : null;
  io?.observe(stage);

  const onVis = () => {
    isTabVisible = !document.hidden;
    if (isTabVisible && isVisible) {
      start();
    } else {
      stop();
    }
  };
  document.addEventListener('visibilitychange', onVis);

  return () => {
    if (repositionBead === updateBead) {
      repositionBead = null;
    }
    stop();
    ro?.disconnect();
    io?.disconnect();
    document.removeEventListener('visibilitychange', onVis);
  };
});
</script>

<article
  {@attach spotlightCard}
  {@attach scrollReveal({ delayMs: 90 })}
  class="site-card site-card-spotlight flex flex-col justify-between gap-6 p-7 sm:p-8"
>
  <div>
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-2.5">
        <span class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--warm-soft)] text-[var(--warm)]">
          <SlidersHorizontal size={18} aria-hidden="true" />
        </span>
        <h3 class="text-lg font-semibold text-[var(--ink)]">
          {isZh ? '18 段 PEQ 实时曲线' : '18-Band Live PEQ Curve'}
        </h3>
      </div>
      <span class="font-metrology shrink-0 text-xs font-medium text-[var(--ink-muted)]">
        {isZh ? `防削波 ${formattedPreGain} dB` : `Headroom ${formattedPreGain} dB`}
      </span>
    </div>

    <p class="mt-3 text-sm text-[var(--ink-secondary)]">
      {isZh
        ? '内存即时试听与实时直通对比，支持 AutoEQ 与房间校准。'
        : 'Zero-wear RAM preview & live Bypass A/B, with AutoEQ and room calibration.'}
    </p>
  </div>

  <div class="space-y-3">
    <div bind:this={peqStageEl} class="relative h-[148px] w-full">
      <svg
        viewBox={`0 0 ${svgW} ${SVG_H}`}
        role="img"
        aria-label={isZh ? '交互式参数均衡频响曲线预览' : 'Interactive parametric EQ frequency response preview'}
        class="block h-full w-full overflow-visible"
      >
        <defs>
          <linearGradient id="peq-fill-grad" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.26" />
            <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.01" />
          </linearGradient>
        </defs>
        {#each [20, 47, 74, 101, 128] as gy (gy)}
          <line
            x1={PAD_X}
            y1={gy}
            x2={svgW - PAD_X}
            y2={gy}
            stroke={gy === 74 ? 'var(--border-strong)' : 'var(--border-subtle)'}
            stroke-dasharray={gy === 74 ? '3 3' : undefined}
            stroke-width="1"
          />
        {/each}
        <path d={curve.areaPath} fill="url(#peq-fill-grad)" />
        <path
          data-peq-curve-path
          d={curve.linePath}
          fill="none"
          stroke="var(--accent)"
          stroke-width="2.35"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
        {#each curve.nodes as node (node.id)}
          <circle
            cx={node.x}
            cy={node.y}
            r="4.2"
            fill="var(--surface)"
            stroke="var(--accent)"
            stroke-width="2"
          />
        {/each}
      </svg>
      <span
        bind:this={resonanceBeadEl}
        class="peq-resonance-bead pointer-events-none absolute top-0 left-0"
        aria-hidden="true"
      ></span>
    </div>

    <div
      class="font-metrology flex items-center justify-between px-2 text-[10px] leading-none text-[var(--ink-muted)]"
      aria-hidden="true"
    >
      {#each FREQ_TICKS as tick (tick)}
        <span>{tick}</span>
      {/each}
    </div>

    <SiteSpringSegment
      options={presetOptions}
      value={activePresetId}
      onchange={(id) => (activePresetId = id)}
      role="group"
      variant="accent"
      layout="grid"
      radius="10px"
      ariaLabel={isZh ? '参数均衡预设切换' : 'Parametric EQ preset switcher'}
      containerClass="grid-cols-2 gap-1 rounded-[14px] bg-[var(--bg-subtle)] p-1 sm:grid-cols-4"
      itemClass="rounded-[10px] px-2 py-1.5 text-center text-xs font-medium whitespace-nowrap"
    >
      {#snippet item(opt, active)}
        <span class={['relative z-10', active ? 'font-semibold text-[var(--on-accent)]' : 'text-[var(--ink-secondary)]']}>
          {opt.label}
        </span>
      {/snippet}
    </SiteSpringSegment>

    <p class="m-0 text-xs text-[var(--ink-muted)]">
      {isZh ? activePreset.summaryZh : activePreset.summaryEn}
    </p>
  </div>
</article>

<style>
  .peq-resonance-bead {
    width: 10px;
    height: 10px;
    margin-left: -5px;
    margin-top: -5px;
    border-radius: 9999px;
    background-color: var(--surface);
    border: 2px solid var(--warm);
    box-shadow:
      0 0 0 4px color-mix(in srgb, var(--accent) 24%, transparent),
      0 0 12px var(--accent-ring);
    will-change: transform;
    contain: layout style;
  }
</style>

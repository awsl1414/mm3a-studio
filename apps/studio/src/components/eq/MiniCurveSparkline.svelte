<script module lang="ts">
const SPARKLINE_ROOT_MARGIN = '160px';

let sharedSparklineObserver: IntersectionObserver | null = null;
const sparklineVisibilityCallbacks = new WeakMap<Element, () => void>();

function getSharedSparklineObserver(): IntersectionObserver | null {
  if (typeof IntersectionObserver === 'undefined') return null;
  if (!sharedSparklineObserver) {
    sharedSparklineObserver = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          const callback = sparklineVisibilityCallbacks.get(entry.target);
          sparklineVisibilityCallbacks.delete(entry.target);
          sharedSparklineObserver?.unobserve(entry.target);
          callback?.();
        }
      },
      { rootMargin: SPARKLINE_ROOT_MARGIN },
    );
  }
  return sharedSparklineObserver;
}

function observeSparklineEntry(element: Element, onVisible: () => void): () => void {
  const observer = getSharedSparklineObserver();
  if (!observer) {
    onVisible();
    return () => {};
  }
  sparklineVisibilityCallbacks.set(element, onVisible);
  observer.observe(element);
  return () => {
    sparklineVisibilityCallbacks.delete(element);
    observer.unobserve(element);
  };
}
</script>

<script lang="ts">
import { untrack } from 'svelte';
import { AUDIO_DEFAULTS } from '../../lib/constants';
import { sampleMiniSparkline } from '../../lib/peq-math';
import type { PeqBand } from '../../lib/types';
import { useViewActive, useViewI18n } from '../../lib/view-active-context';

interface Props {
  bands: readonly PeqBand[];
  preGainDb?: number;
  sampleRateHz?: number;
  height?: number;
  accent?: 'cyan' | 'amber' | 'rose';
  showBadges?: boolean;
  class?: string;
}

let {
  bands,
  preGainDb = 0,
  sampleRateHz = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
  height = 68,
  accent = 'cyan',
  showBadges = true,
  class: className = '',
}: Props = $props();

const uid = $props.id();
const WIDTH = 260;
const VIEW_HEIGHT = 72;
const PAD_X = 8;
const PAD_TOP = 20;
const PAD_BOTTOM = 16;

const isViewActive = useViewActive();
let containerEl = $state<HTMLDivElement | null>(null);
let isRendered = $state(typeof IntersectionObserver === 'undefined');

$effect(() => {
  const el = containerEl;
  const active = isViewActive();
  const alreadyRendered = isRendered;
  if (alreadyRendered || !active || !el) return;
  return untrack(() =>
    observeSparklineEntry(el, () => {
      if (isViewActive()) {
        isRendered = true;
      }
    }),
  );
});

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

const ACCENT_STROKE: Record<'cyan' | 'amber' | 'rose', string> = {
  cyan: 'var(--color-accent-cyan)',
  amber: 'var(--color-accent-amber)',
  rose: 'var(--color-accent-rose)',
};

let strokeColor = $derived(ACCENT_STROKE[accent]);

let activeBandCount = $derived(bands.filter((b) => b.filter_type !== 'Off').length);

// 视口 160 px 缓冲外严格跳过三角采样与路径构建，进入视口时再命中 LRU 缓存即时绘制
let sparkline = $derived(isRendered ? sampleMiniSparkline(bands, sampleRateHz, 56) : null);

let svgGeometry = $derived.by(() => {
  if (!sparkline) return null;
  const pts = sparkline.points;
  const maxAbs = Math.max(6, Math.abs(sparkline.minDb), Math.abs(sparkline.maxDb));
  const halfSpan = Math.min(18, Math.ceil(maxAbs / 2) * 2);
  const innerW = WIDTH - PAD_X * 2;
  const innerH = VIEW_HEIGHT - PAD_TOP - PAD_BOTTOM;
  const zeroY = PAD_TOP + innerH * 0.5;

  if (pts.length === 0) {
    return {
      zeroY,
      linePoints: `${PAD_X},${zeroY} ${WIDTH - PAD_X},${zeroY}`,
      fillPath: `M ${PAD_X},${zeroY} L ${WIDTH - PAD_X},${zeroY} Z`,
      halfSpan,
    };
  }

  const mapped = pts.map((pt) => {
    const x = PAD_X + Math.max(0, Math.min(1, pt.x)) * innerW;
    const clampedDb = Math.max(-halfSpan, Math.min(halfSpan, pt.y));
    const y = zeroY - (clampedDb / halfSpan) * (innerH * 0.5);
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });

  const firstX = PAD_X.toFixed(1);
  const lastX = (WIDTH - PAD_X).toFixed(1);
  const linePoints = mapped.join(' ');
  const fillPath = `M ${firstX},${zeroY.toFixed(1)} L ${linePoints} L ${lastX},${zeroY.toFixed(1)} Z`;

  return { zeroY, linePoints, fillPath, halfSpan };
});

// 100 Hz, 1 kHz, 10 kHz 对数刻度参考位置
const OCTAVE_X_TICKS = [0.233, 0.566, 0.9].map((ratio) => ({
  ratio,
  x: PAD_X + ratio * (WIDTH - PAD_X * 2),
}));
</script>

<div
  bind:this={containerEl}
  data-sparkline-rendered={isRendered ? '1' : '0'}
  class={`mini-curve-sparkline relative overflow-hidden rounded-[var(--studio-radius-inner)] border border-studio-border-soft bg-studio-bg/85 ${className}`.trim()}
  style={`height:${height}px;`}
>
  {#if svgGeometry}
    <svg
      viewBox={`0 0 ${WIDTH} ${VIEW_HEIGHT}`}
      preserveAspectRatio="none"
      class="h-full w-full select-none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={`${uid}-spark-fill`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color={strokeColor} stop-opacity="0.28" />
          <stop offset="50%" stop-color={strokeColor} stop-opacity="0.06" />
          <stop offset="100%" stop-color={strokeColor} stop-opacity="0.22" />
        </linearGradient>
      </defs>

      <!-- 纵向对数倍频程参考细线 -->
      {#each OCTAVE_X_TICKS as tick (tick.ratio)}
        <line
          x1={tick.x}
          y1={PAD_TOP - 2}
          x2={tick.x}
          y2={VIEW_HEIGHT - PAD_BOTTOM + 2}
          stroke="var(--color-studio-border-soft)"
          stroke-width="0.9"
        />
      {/each}

      <!-- 0 dB 基准线 -->
      <line
        x1={PAD_X}
        y1={svgGeometry.zeroY}
        x2={WIDTH - PAD_X}
        y2={svgGeometry.zeroY}
        stroke="var(--color-studio-border)"
        stroke-width="1"
        stroke-dasharray="3 3"
      />

      <!-- RBJ 频响曲线填充与主线条 -->
      <path d={svgGeometry.fillPath} fill={`url(#${uid}-spark-fill)`} />
      <polyline
        points={svgGeometry.linePoints}
        fill="none"
        stroke={strokeColor}
        stroke-width="2"
        stroke-linejoin="round"
        stroke-linecap="round"
      />
    </svg>
  {/if}

  {#if showBadges}
    <div class="pointer-events-none absolute top-1.5 right-1.5 flex items-center gap-1">
      <span
        class="rounded-full border border-studio-border-soft bg-studio-bg/85 px-1.5 py-0.5 font-mono text-[9.5px] font-medium text-studio-muted tabular-nums backdrop-blur-xs"
      >
        {m.eq.community.bandCountTag(activeBandCount)}
      </span>
      <span
        class="rounded-full border border-studio-border-soft bg-studio-bg/85 px-1.5 py-0.5 font-mono text-[9.5px] font-medium text-accent-amber tabular-nums backdrop-blur-xs"
      >
        {m.eq.community.preGainTag(preGainDb.toFixed(1))}
      </span>
    </div>
    {#if svgGeometry}
      <span
        class="pointer-events-none absolute bottom-1 left-1.5 rounded-full border border-studio-border-soft/80 bg-studio-bg/85 px-1.5 py-0.5 font-mono text-[9px] leading-none text-studio-subtle tabular-nums backdrop-blur-xs"
      >
        ±{svgGeometry.halfSpan} dB
      </span>
    {/if}
  {/if}
</div>

<style>
  .mini-curve-sparkline {
    contain: layout style paint;
  }
</style>

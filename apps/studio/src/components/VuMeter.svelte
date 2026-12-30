<script lang="ts">
import { Radio } from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { VU_METER_CONFIG } from '../lib/constants';
import { deviceStore, i18nStore, motionStore, themeStore } from '../lib/stores';
import { useViewActive } from '../lib/view-active-context';

let { embedded = false }: { embedded?: boolean } = $props();

const PREVIEW_BALANCE_DIVISOR = 24;
const PREVIEW_PHASE_STEP = 0.32;
const SEGMENT_HEIGHT_PX = 10;
const SEGMENT_GAP_PX = 4;
const ROW_GAP_PX = 10;
const SEGMENT_RADIUS_PX = 2;

interface VuCanvasPalette {
  inactive: string;
  emerald: string;
  amber: string;
  rose: string;
}

const DEFAULT_VU_PALETTE: VuCanvasPalette = {
  inactive: '#2e3240',
  emerald: '#34d399',
  amber: '#f4aa3b',
  rose: '#f472a3',
};

const isViewActive = useViewActive();
let leftLevel = $state(0);
let rightLevel = $state(0);
let leftPeak = $state(0);
let rightPeak = $state(0);
let reducedMotion = $derived(motionStore.effectiveSpec.indicatorStrategy === 'instant');
let documentHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
let viewActive = $derived(isViewActive());

let canvasWrapEl = $state<HTMLDivElement | null>(null);
let canvasEl = $state<HTMLCanvasElement | null>(null);

let previewPhase = 0;
let canvasCssWidth = 0;
let canvasCssHeight = 0;
let canvasDpr = 1;
let cachedCtx: CanvasRenderingContext2D | null = null;
let palette: VuCanvasPalette = { ...DEFAULT_VU_PALETTE };
let drawRafId: number | null = null;
let lastPaintedKey = '';

function normalizePeak(raw: number): number {
  return Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
}

function readThemePalette(): VuCanvasPalette {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') {
    return { ...DEFAULT_VU_PALETTE };
  }
  const styles = getComputedStyle(document.documentElement);
  const pick = (varName: string, fallback: string): string =>
    styles.getPropertyValue(varName).trim() || fallback;
  return {
    inactive: pick('--color-studio-elevated', DEFAULT_VU_PALETTE.inactive),
    emerald: pick('--color-accent-emerald', DEFAULT_VU_PALETTE.emerald),
    amber: pick('--color-accent-amber', DEFAULT_VU_PALETTE.amber),
    rose: pick('--color-accent-rose', DEFAULT_VU_PALETTE.rose),
  };
}

function fillRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
): void {
  const radius = Math.max(0, Math.min(r, w * 0.5, h * 0.5));
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
  ctx.fill();
}

function drawChannelRow(
  ctx: CanvasRenderingContext2D,
  y: number,
  width: number,
  level: number,
  peak: number,
): void {
  const segments = VU_METER_CONFIG.SEGMENTS;
  const totalGap = SEGMENT_GAP_PX * (segments - 1);
  const segW = Math.max(1, (width - totalGap) / segments);
  const stepX = segW + SEGMENT_GAP_PX;
  const invSegments = 1 / segments;

  for (let i = 0; i < segments; i++) {
    const threshold = (i + 1) * invSegments;
    const isPeak =
      Math.abs(threshold - peak) < invSegments && peak > VU_METER_CONFIG.PEAK_MIN_VISIBLE;
    const active = level >= threshold;

    if (!active && !isPeak) {
      ctx.globalAlpha = 0.8;
      ctx.fillStyle = palette.inactive;
    } else if (i >= VU_METER_CONFIG.ROSE_THRESHOLD_INDEX) {
      ctx.globalAlpha = 1;
      ctx.fillStyle = palette.rose;
    } else if (i >= VU_METER_CONFIG.AMBER_THRESHOLD_INDEX) {
      ctx.globalAlpha = 1;
      ctx.fillStyle = palette.amber;
    } else {
      ctx.globalAlpha = 0.9;
      ctx.fillStyle = palette.emerald;
    }

    fillRoundedRect(ctx, i * stepX, y, segW, SEGMENT_HEIGHT_PX, SEGMENT_RADIUS_PX);
  }
}

function paintVuCanvas(force = false): void {
  drawRafId = null;
  if (!canvasEl || canvasCssWidth <= 0 || canvasCssHeight <= 0) return;
  const ctx = cachedCtx ?? canvasEl.getContext('2d');
  if (!ctx) return;
  cachedCtx = ctx;

  const paintKey = `${canvasCssWidth}|${canvasCssHeight}|${canvasDpr}|${leftLevel.toFixed(4)}|${rightLevel.toFixed(4)}|${leftPeak.toFixed(4)}|${rightPeak.toFixed(4)}|${palette.inactive}|${palette.emerald}|${palette.amber}|${palette.rose}`;
  if (!force && paintKey === lastPaintedKey) {
    return;
  }
  lastPaintedKey = paintKey;

  ctx.save();
  ctx.setTransform(canvasDpr, 0, 0, canvasDpr, 0, 0);
  ctx.clearRect(0, 0, canvasCssWidth, canvasCssHeight);

  const rowH = Math.max(SEGMENT_HEIGHT_PX, (canvasCssHeight - ROW_GAP_PX) * 0.5);
  const topY = Math.max(0, (rowH - SEGMENT_HEIGHT_PX) * 0.5);
  const bottomY = Math.max(
    topY + SEGMENT_HEIGHT_PX + 2,
    canvasCssHeight - rowH + (rowH - SEGMENT_HEIGHT_PX) * 0.5,
  );

  drawChannelRow(ctx, topY, canvasCssWidth, leftLevel, leftPeak);
  drawChannelRow(ctx, bottomY, canvasCssWidth, rightLevel, rightPeak);
  ctx.restore();
}

function scheduleCanvasPaint(force = false): void {
  if (!canvasEl || (!viewActive && !force) || documentHidden) return;
  if (force) {
    lastPaintedKey = '';
  }
  if (typeof requestAnimationFrame !== 'function') {
    paintVuCanvas(force);
    return;
  }
  if (drawRafId !== null) return;
  drawRafId = requestAnimationFrame(() => paintVuCanvas(false));
}

function cancelScheduledPaint(): void {
  if (drawRafId !== null && typeof cancelAnimationFrame === 'function') {
    cancelAnimationFrame(drawRafId);
  }
  drawRafId = null;
}

function syncCanvasBackingSize(width: number, height: number): void {
  if (!canvasEl || width <= 0 || height <= 0) return;
  const rawDpr =
    typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
      ? window.devicePixelRatio
      : 1;
  const nextDpr = Math.max(1, Math.min(2, rawDpr));
  const nextW = Math.max(1, Math.round(width));
  const nextH = Math.max(1, Math.round(height));
  const backingW = Math.round(nextW * nextDpr);
  const backingH = Math.round(nextH * nextDpr);

  canvasCssWidth = nextW;
  canvasCssHeight = nextH;
  canvasDpr = nextDpr;
  if (canvasEl.width !== backingW) canvasEl.width = backingW;
  if (canvasEl.height !== backingH) canvasEl.height = backingH;
  scheduleCanvasPaint(true);
}

function updateLiveFromSnapshot(): void {
  const snap = deviceStore.snapshot;
  if (!snap.connected || snap.muted || snap.masterVolume === 0) {
    leftLevel = 0;
    rightLevel = 0;
    leftPeak = 0;
    rightPeak = 0;
    return;
  }

  if (snap.vu) {
    const nextL = normalizePeak(snap.vu.left_peak);
    const nextR = normalizePeak(snap.vu.right_peak);
    leftLevel = nextL;
    rightLevel = nextR;
    leftPeak = reducedMotion
      ? nextL
      : nextL >= leftPeak
        ? nextL
        : Math.max(nextL, leftPeak - VU_METER_CONFIG.PEAK_DECAY_LIVE);
    rightPeak = reducedMotion
      ? nextR
      : nextR >= rightPeak
        ? nextR
        : Math.max(nextR, rightPeak - VU_METER_CONFIG.PEAK_DECAY_LIVE);
    return;
  }

  // 生产模式下 snap.vu === null 绝不播放假波形，保持静默占位。
  if (!deviceStore.isPreviewMode) {
    leftLevel = 0;
    rightLevel = 0;
    leftPeak = 0;
    rightPeak = 0;
    return;
  }

  if (reducedMotion) {
    const staticLevel = (snap.masterVolume / Math.max(1, snap.masterVolumeMax)) * 0.65;
    leftLevel = staticLevel;
    rightLevel = staticLevel;
    leftPeak = staticLevel;
    rightPeak = staticLevel;
  }
}

function samplePreviewTick(): void {
  const snap = deviceStore.snapshot;
  if (!deviceStore.isPreviewMode || reducedMotion) {
    updateLiveFromSnapshot();
    return;
  }
  if (!snap.connected || snap.muted || snap.masterVolume === 0) {
    leftLevel = 0;
    rightLevel = 0;
    leftPeak = Math.max(0, leftPeak - VU_METER_CONFIG.PEAK_DECAY_SILENT);
    rightPeak = Math.max(0, rightPeak - VU_METER_CONFIG.PEAK_DECAY_SILENT);
    return;
  }

  previewPhase += PREVIEW_PHASE_STEP;
  const volScale = 0.22 + (snap.masterVolume / Math.max(1, snap.masterVolumeMax)) * 0.72;
  const balanceBias = snap.lrBalanceDb / PREVIEW_BALANCE_DIVISOR;
  const rawL =
    (0.52 + Math.sin(previewPhase) * 0.2 + Math.cos(previewPhase * 2.3) * 0.12) * volScale;
  const rawR =
    (0.5 + Math.cos(previewPhase * 1.1) * 0.2 + Math.sin(previewPhase * 1.9) * 0.12) * volScale;

  const mixedL = snap.monoDownmix ? (rawL + rawR) / 2 : rawL * (1 - Math.max(0, balanceBias));
  const mixedR = snap.monoDownmix ? (rawL + rawR) / 2 : rawR * (1 + Math.min(0, balanceBias));

  const nextL = Math.min(0.98, Math.max(0.04, snap.lrReverse ? mixedR : mixedL));
  const nextR = Math.min(0.98, Math.max(0.04, snap.lrReverse ? mixedL : mixedR));

  leftLevel = nextL;
  rightLevel = nextR;
  leftPeak =
    nextL >= leftPeak ? nextL : Math.max(nextL, leftPeak - VU_METER_CONFIG.PEAK_DECAY_PREVIEW);
  rightPeak =
    nextR >= rightPeak ? nextR : Math.max(nextR, rightPeak - VU_METER_CONFIG.PEAK_DECAY_PREVIEW);
}

// 响应快照与 reduced-motion 变化，无定时器时仍实时刷新，且保活隐藏态零空转。
$effect(() => {
  void deviceStore.snapshot;
  if (!viewActive) return;
  if (!deviceStore.isPreviewMode || reducedMotion) {
    untrack(() => updateLiveFromSnapshot());
  }
});

// 预览波形定时器严格受视图激活态与页面可见态双门控：切离主控台或隐藏窗口即刻停表，切回立即恢复。
$effect(() => {
  const active = viewActive;
  const hidden = documentHidden;
  const reduced = reducedMotion;
  const preview = deviceStore.isPreviewMode;
  if (!active || hidden || reduced || !preview) {
    return;
  }
  untrack(() => samplePreviewTick());
  const timer = window.setInterval(samplePreviewTick, VU_METER_CONFIG.POLL_INTERVAL_MS);
  return () => {
    window.clearInterval(timer);
  };
});

// 主题变更时刷新缓存色板（仅写入非响应式变量并排入单次 rAF 重绘）
$effect(() => {
  void themeStore.activeThemeId;
  void themeStore.customThemes;
  void themeStore.systemScheme;
  untrack(() => {
    palette = readThemePalette();
    scheduleCanvasPaint(true);
  });
});

// 电平、峰值或视图恢复活跃时合帧调度单 Canvas 重绘（零 48 节点 DOM class 变更）
$effect(() => {
  void leftLevel;
  void rightLevel;
  void leftPeak;
  void rightPeak;
  const active = viewActive;
  const hidden = documentHidden;
  if (!active || hidden) {
    cancelScheduledPaint();
    return;
  }
  untrack(() => scheduleCanvasPaint(false));
});

onMount(() => {
  documentHidden = typeof document !== 'undefined' ? document.hidden : false;
  palette = readThemePalette();

  const handleVisibility = () => {
    documentHidden = document.hidden;
  };
  document.addEventListener('visibilitychange', handleVisibility);

  let ro: ResizeObserver | null = null;
  if (canvasWrapEl) {
    const initialRect = canvasWrapEl.getBoundingClientRect();
    syncCanvasBackingSize(initialRect.width || 320, initialRect.height || 42);
    if (typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver((entries) => {
        const entry = entries[0];
        if (!entry) return;
        syncCanvasBackingSize(entry.contentRect.width, entry.contentRect.height);
      });
      ro.observe(canvasWrapEl);
    }
  }

  return () => {
    cancelScheduledPaint();
    ro?.disconnect();
    cachedCtx = null;
    document.removeEventListener('visibilitychange', handleVisibility);
  };
});

let m = $derived(i18nStore.m);
let isConnected = $derived(deviceStore.snapshot.connected);
let isOnlineWithoutTelemetry = $derived(
  isConnected && !deviceStore.isPreviewMode && deviceStore.snapshot.vu === null,
);
let sampleRateKhz = $derived(
  (deviceStore.snapshot.stream.sampleRateHz / 1_000).toFixed(1).replace(/\.0$/, ''),
);
let displayedCodecLabel = $derived(
  isConnected && deviceStore.snapshot.stream.codecLabel
    ? deviceStore.snapshot.stream.codecLabel
    : null,
);
let leftDb = $derived(
  leftLevel <= VU_METER_CONFIG.SILENCE_LEVEL_EPSILON
    ? '-∞'
    : `${(VU_METER_CONFIG.FLOOR_DB + leftLevel * Math.abs(VU_METER_CONFIG.FLOOR_DB)).toFixed(1)}`,
);
let rightDb = $derived(
  rightLevel <= VU_METER_CONFIG.SILENCE_LEVEL_EPSILON
    ? '-∞'
    : `${(VU_METER_CONFIG.FLOOR_DB + rightLevel * Math.abs(VU_METER_CONFIG.FLOOR_DB)).toFixed(1)}`,
);
</script>

<section
  class={embedded
    ? 'rounded-[var(--studio-radius-inner)] bg-studio-surface p-3.5 sm:p-4'
    : 'studio-section-card rounded-[var(--studio-radius-card)] border bg-studio-panel p-4 sm:p-5'}
>
  <div class={`${embedded ? 'mb-2.5' : 'mb-3'} flex flex-wrap items-center justify-between gap-2`}>
    <div class="flex items-center gap-2">
      <Radio class="h-3.5 w-3.5 text-accent-cyan" />
      <h3 class="text-xs font-semibold tracking-wide text-studio-muted">
        {m.console.vuMeter.title}
      </h3>
      {#if isOnlineWithoutTelemetry}
        <span
          class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2 py-0.5 text-[10px] font-medium text-accent-amber"
        >
          {m.common.requiresTrack.v2Full}
        </span>
      {/if}
    </div>

    {#if isConnected}
      <div class="flex flex-wrap items-center gap-2">
        <span
          data-testid="vu-meter-stream-badge"
          class="inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/30 bg-accent-cyan/10 px-2.5 py-0.5 font-mono text-[11px] font-medium text-accent-cyan tabular-nums"
        >
          <span class="h-1.5 w-1.5 rounded-full bg-accent-cyan"></span>
          {deviceStore.snapshot.stream.transport} · {deviceStore.snapshot.stream.bitDepth}-bit / {sampleRateKhz} kHz
        </span>
        {#if displayedCodecLabel}
          <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted">
            {displayedCodecLabel}
          </span>
        {/if}
        {#if deviceStore.telemetryCodecLabel}
          <span class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2 py-0.5 font-mono text-[11px] text-accent-amber">
            {m.console.vuMeter.telemetryCodec(deviceStore.telemetryCodecLabel)}
          </span>
        {/if}
        {#if deviceStore.snapshot.vu?.bt_latency_ms !== null && deviceStore.snapshot.vu?.bt_latency_ms !== undefined}
          <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted tabular-nums">
            {m.console.vuMeter.telemetryLatency(deviceStore.snapshot.vu.bt_latency_ms)}
          </span>
        {/if}
        {#if deviceStore.snapshot.vu?.bt_game_mode}
          <span class="rounded-full border border-accent-emerald/40 bg-accent-emerald/12 px-2 py-0.5 font-mono text-[11px] text-accent-emerald">
            {m.console.vuMeter.telemetryGameModeOn}
          </span>
        {/if}
        {#if deviceStore.snapshot.vu?.bt_link_count !== null && deviceStore.snapshot.vu?.bt_link_count !== undefined}
          <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted tabular-nums">
            {m.console.vuMeter.telemetryLinks(deviceStore.snapshot.vu.bt_link_count)}
          </span>
        {/if}
      </div>
    {/if}
  </div>

  <div class="grid grid-cols-[2.25rem_minmax(0,1fr)_4rem] items-center gap-x-3 gap-y-2.5">
    <span class="font-mono text-xs font-semibold text-studio-muted">
      {deviceStore.snapshot.lrReverse ? 'R→L' : 'L'}
    </span>

    <div bind:this={canvasWrapEl} class="row-span-2 h-full w-full self-stretch">
      <canvas
        bind:this={canvasEl}
        data-testid="vu-meter-canvas"
        class="block h-full w-full"
        aria-hidden="true"
      ></canvas>
    </div>

    <span
      data-testid="vu-meter-left-db"
      class="whitespace-nowrap text-right font-mono text-[11px] text-studio-muted tabular-nums"
    >
      {leftDb} dB
    </span>

    <span class="font-mono text-xs font-semibold text-studio-muted">
      {deviceStore.snapshot.lrReverse ? 'L→R' : 'R'}
    </span>

    <span
      data-testid="vu-meter-right-db"
      class="whitespace-nowrap text-right font-mono text-[11px] text-studio-muted tabular-nums"
    >
      {rightDb} dB
    </span>
  </div>

  <div class="mt-2 flex items-center justify-between pl-12 pr-19 font-mono text-[10px] text-studio-subtle tabular-nums">
    <span>-48</span>
    <span>-30</span>
    <span>-18</span>
    <span>-9</span>
    <span>-3</span>
    <span class="text-accent-rose">0 dBFS</span>
  </div>
</section>

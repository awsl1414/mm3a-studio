<script lang="ts">
import { Radio } from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { VU_METER_CONFIG } from '../lib/constants';
import { deviceStore, motionStore, themeStore } from '../lib/stores';
import { createActiveGate, useViewActive, useViewI18n } from '../lib/view-active-context';

let { embedded = false }: { embedded?: boolean } = $props();

const PREVIEW_BALANCE_DIVISOR = 24;
const PREVIEW_PHASE_STEP = 0.32;
const SEGMENT_HEIGHT_PX = 10;
const SEGMENT_GAP_PX = 4;
const ROW_GAP_PX = 10;
const SEGMENT_RADIUS_PX = 2;
const DB_READOUT_WIDTH_PX = 64;
const DB_READOUT_GAP_PX = 12;

interface VuCanvasPalette {
  inactive: string;
  emerald: string;
  amber: string;
  rose: string;
  muted: string;
  fontMono: string;
}

const DEFAULT_VU_PALETTE: VuCanvasPalette = {
  inactive: '#2e3240',
  emerald: '#34d399',
  amber: '#f4aa3b',
  rose: '#f472a3',
  muted: '#94a3b8',
  fontMono: 'ui-monospace, SFMono-Regular, Menlo, monospace',
};

const isViewActive = useViewActive();
const gate = createActiveGate(isViewActive);
const viewI18n = useViewI18n();
let reducedMotion = $derived(motionStore.effectiveSpec.indicatorStrategy === 'instant');
let documentHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
let viewActive = $derived(isViewActive());

let canvasWrapEl = $state<HTMLDivElement | null>(null);
let canvasEl = $state<HTMLCanvasElement | null>(null);

let leftLevel = 0;
let rightLevel = 0;
let leftPeak = 0;
let rightPeak = 0;
let previewPhase = 0;
let canvasCssWidth = 0;
let canvasCssHeight = 0;
let canvasDpr = 1;
let cachedCtx: CanvasRenderingContext2D | null = null;
let palette: VuCanvasPalette = { ...DEFAULT_VU_PALETTE };
let paletteDirty = true;
let drawRafId: number | null = null;
let lastPaintedKey = '';

const normalizePeak = (raw: number): number =>
  Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));

function formatDbReadout(level: number): string {
  if (level <= VU_METER_CONFIG.SILENCE_LEVEL_EPSILON) return '-∞ dB';
  return `${(VU_METER_CONFIG.FLOOR_DB + level * Math.abs(VU_METER_CONFIG.FLOOR_DB)).toFixed(1)} dB`;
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
    muted: pick('--color-studio-muted', DEFAULT_VU_PALETTE.muted),
    fontMono: pick('--font-mono', DEFAULT_VU_PALETTE.fontMono),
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

  if (paletteDirty) {
    palette = readThemePalette();
    paletteDirty = false;
  }

  const leftDbText = formatDbReadout(leftLevel);
  const rightDbText = formatDbReadout(rightLevel);
  const paintKey = `${canvasCssWidth}|${canvasCssHeight}|${canvasDpr}|${leftLevel.toFixed(4)}|${rightLevel.toFixed(4)}|${leftPeak.toFixed(4)}|${rightPeak.toFixed(4)}|${leftDbText}|${rightDbText}|${palette.inactive}|${palette.emerald}|${palette.amber}|${palette.rose}|${palette.muted}`;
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

  const barWidth = Math.max(40, canvasCssWidth - DB_READOUT_WIDTH_PX - DB_READOUT_GAP_PX);
  drawChannelRow(ctx, topY, barWidth, leftLevel, leftPeak);
  drawChannelRow(ctx, bottomY, barWidth, rightLevel, rightPeak);

  // 直接在同帧 Canvas 右侧 64px 区域绘制等宽 dB 读数，实现 20Hz VU 严格 0 次 DOM 文本重排。
  ctx.globalAlpha = 1;
  ctx.fillStyle = palette.muted;
  ctx.font = `500 11px ${palette.fontMono}`;
  ctx.textAlign = 'right';
  ctx.textBaseline = 'middle';
  ctx.fillText(leftDbText, canvasCssWidth, topY + SEGMENT_HEIGHT_PX * 0.5);
  ctx.fillText(rightDbText, canvasCssWidth, bottomY + SEGMENT_HEIGHT_PX * 0.5);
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
  const vu = deviceStore.vuTelemetry;
  if (!snap.connected || snap.muted || snap.masterVolume === 0) {
    leftLevel = rightLevel = leftPeak = rightPeak = 0;
    scheduleCanvasPaint(false);
    return;
  }
  if (vu) {
    const nextL = normalizePeak(vu.left_peak);
    const nextR = normalizePeak(vu.right_peak);
    leftLevel = nextL;
    rightLevel = nextR;
    leftPeak = reducedMotion ? nextL : Math.max(nextL, leftPeak - VU_METER_CONFIG.PEAK_DECAY_LIVE);
    rightPeak = reducedMotion
      ? nextR
      : Math.max(nextR, rightPeak - VU_METER_CONFIG.PEAK_DECAY_LIVE);
    scheduleCanvasPaint(false);
    return;
  }
  // 生产模式下 vu === null 绝不播放假波形，保持静默占位。
  if (!deviceStore.isPreviewMode) {
    leftLevel = rightLevel = leftPeak = rightPeak = 0;
  } else if (reducedMotion) {
    const staticLevel = (snap.masterVolume / Math.max(1, snap.masterVolumeMax)) * 0.65;
    leftLevel = rightLevel = leftPeak = rightPeak = staticLevel;
  }
  scheduleCanvasPaint(false);
}

function samplePreviewTick(): void {
  const snap = deviceStore.snapshot;
  if (!deviceStore.isPreviewMode || reducedMotion) {
    updateLiveFromSnapshot();
    return;
  }
  if (!snap.connected || snap.muted || snap.masterVolume === 0) {
    leftLevel = rightLevel = 0;
    leftPeak = Math.max(0, leftPeak - VU_METER_CONFIG.PEAK_DECAY_SILENT);
    rightPeak = Math.max(0, rightPeak - VU_METER_CONFIG.PEAK_DECAY_SILENT);
    scheduleCanvasPaint(false);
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
  leftPeak = Math.max(nextL, leftPeak - VU_METER_CONFIG.PEAK_DECAY_PREVIEW);
  rightPeak = Math.max(nextR, rightPeak - VU_METER_CONFIG.PEAK_DECAY_PREVIEW);
  scheduleCanvasPaint(false);
}

// 响应独立 VU 通道、快照与视图激活态变化，切离保活隐藏态即刻取消待绘 rAF。
$effect(() => {
  void deviceStore.vuTelemetry;
  void deviceStore.snapshot;
  const active = viewActive;
  const hidden = documentHidden;
  if (!active || hidden) {
    untrack(cancelScheduledPaint);
    return;
  }
  untrack(() => {
    if (!deviceStore.isPreviewMode || reducedMotion || deviceStore.vuTelemetry !== null) {
      updateLiveFromSnapshot();
    } else {
      scheduleCanvasPaint(paletteDirty);
    }
  });
});

// 预览波形定时器严格受视图激活态与页面可见态双门控：切离主控台或隐藏窗口即刻停表，切回立即恢复。
$effect(() => {
  if (!viewActive || documentHidden || reducedMotion || !deviceStore.isPreviewMode) return;
  untrack(() => samplePreviewTick());
  const timer = window.setInterval(samplePreviewTick, VU_METER_CONFIG.POLL_INTERVAL_MS);
  return () => window.clearInterval(timer);
});

// 主题变更时仅标脏色板，严禁在 onclick/$effect 内同步 getComputedStyle 触发 forcedStyleAndLayout。
$effect(() => {
  void [
    themeStore.activeThemeId,
    themeStore.customThemes,
    themeStore.systemScheme,
    themeStore.resolvedScheme,
  ];
  untrack(() => {
    paletteDirty = true;
    if (viewActive) scheduleCanvasPaint(true);
  });
});

onMount(() => {
  documentHidden = typeof document !== 'undefined' ? document.hidden : false;
  paletteDirty = true;

  const handleVisibility = () => {
    documentHidden = document.hidden;
  };
  document.addEventListener('visibilitychange', handleVisibility);

  let ro: ResizeObserver | null = null;
  if (canvasWrapEl) {
    const initialRect = canvasWrapEl.getBoundingClientRect();
    syncCanvasBackingSize(initialRect.width || 320, initialRect.height || 44);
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

let m = $derived(viewI18n.m);
let headerMeta = $derived.by(
  gate(() => {
    const snap = deviceStore.snapshot;
    const vu = deviceStore.vuTelemetry;
    const liveCodec = deviceStore.telemetryCodecLabel;
    const isBt = snap.inputSource === 'Bluetooth';
    return {
      isConnected: snap.connected,
      isOnlineWithoutTelemetry: snap.connected && !deviceStore.isPreviewMode && vu === null,
      transport: snap.stream.transport,
      bitDepth: snap.stream.bitDepth,
      sampleRateKhz: (snap.stream.sampleRateHz / 1_000).toFixed(1).replace(/\.0$/, ''),
      liveTelemetryCodec: liveCodec,
      isBluetoothInput: isBt,
      displayedCodecLabel:
        snap.connected && !(isBt && liveCodec) ? snap.stream.codecLabel || null : null,
      lrReverse: snap.lrReverse,
      btLatencyMs: vu?.bt_latency_ms ?? null,
      btGameMode: Boolean(vu?.bt_game_mode),
      btLinkCount: vu?.bt_link_count ?? null,
    };
  }),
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
      {#if headerMeta.isOnlineWithoutTelemetry}
        <span
          class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2 py-0.5 text-[10px] font-medium text-accent-amber"
        >
          {m.common.requiresTrack.v2Full}
        </span>
      {/if}
    </div>

    {#if headerMeta.isConnected}
      <div class="flex flex-wrap items-center gap-2">
        <span
          data-testid="vu-meter-stream-badge"
          class="inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/30 bg-accent-cyan/10 px-2.5 py-0.5 font-mono text-[11px] font-medium text-accent-cyan tabular-nums"
        >
          <span class="h-1.5 w-1.5 rounded-full bg-accent-cyan"></span>
          {headerMeta.transport} · {headerMeta.bitDepth}-bit / {headerMeta.sampleRateKhz} kHz
        </span>
        {#if headerMeta.displayedCodecLabel}
          <span
            data-testid="vu-meter-codec-badge"
            class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted"
          >
            {headerMeta.displayedCodecLabel}
          </span>
        {/if}
        {#if headerMeta.isBluetoothInput && headerMeta.liveTelemetryCodec}
          <span
            data-testid="vu-meter-telemetry-codec-badge"
            class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2 py-0.5 font-mono text-[11px] text-accent-amber"
          >
            {m.console.vuMeter.telemetryCodec(headerMeta.liveTelemetryCodec)}
          </span>
        {/if}
        {#if headerMeta.isBluetoothInput && headerMeta.btLatencyMs !== null}
          <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted tabular-nums">
            {m.console.vuMeter.telemetryLatency(headerMeta.btLatencyMs)}
          </span>
        {/if}
        {#if headerMeta.isBluetoothInput && headerMeta.btGameMode}
          <span class="rounded-full border border-accent-emerald/40 bg-accent-emerald/12 px-2 py-0.5 font-mono text-[11px] text-accent-emerald">
            {m.console.vuMeter.telemetryGameModeOn}
          </span>
        {/if}
        {#if headerMeta.isBluetoothInput && headerMeta.btLinkCount !== null}
          <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted tabular-nums">
            {m.console.vuMeter.telemetryLinks(headerMeta.btLinkCount)}
          </span>
        {/if}
      </div>
    {/if}
  </div>

  <div class="grid grid-cols-[2.25rem_minmax(0,1fr)] items-center gap-x-3 gap-y-2.5">
    <span class="font-mono text-xs font-semibold text-studio-muted">
      {headerMeta.lrReverse ? 'R→L' : 'L'}
    </span>

    <div bind:this={canvasWrapEl} class="relative row-span-2 h-[44px] w-full self-center">
      <canvas
        bind:this={canvasEl}
        data-testid="vu-meter-canvas"
        class="block h-[44px] w-full"
        aria-hidden="true"
      ></canvas>
      <!-- 静态单行语义占位供几何/单测探针复用，20Hz 实时 dB 读数由上方 Canvas 同步绘制，消除 DOM 文本重排 -->
      <span
        data-testid="vu-meter-left-db"
        aria-hidden="true"
        class="pointer-events-none absolute top-0 right-0 block h-4 w-16 overflow-hidden whitespace-nowrap text-right font-mono text-[11px] leading-4 opacity-0 select-none"
      >
        L dB
      </span>
      <span
        data-testid="vu-meter-right-db"
        aria-hidden="true"
        class="pointer-events-none absolute right-0 bottom-0 block h-4 w-16 overflow-hidden whitespace-nowrap text-right font-mono text-[11px] leading-4 opacity-0 select-none"
      >
        R dB
      </span>
    </div>

    <span class="font-mono text-xs font-semibold text-studio-muted">
      {headerMeta.lrReverse ? 'L→R' : 'R'}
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

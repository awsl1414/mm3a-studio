<script module lang="ts">
// 统一复用 constants.ts 的 18 色高对比度节点色板（与推子通道条共享唯一源）
export { BAND_NODE_COLORS } from '../../lib/constants';
</script>

<script lang="ts">
import { AlertTriangle, ShieldCheck } from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { BAND_NODE_COLORS, FILTER_TYPE_OPTIONS, PEQ_LIMITS } from '../../lib/constants';
import { PeqChartGestureController } from '../../lib/controllers/peq-chart-gesture.svelte';
import * as chartGeo from '../../lib/peq-chart-geometry';
import { evaluateWorkbenchCurves, PeqBandDeltaCache } from '../../lib/peq-math';
import { deviceStore, eqWorkbenchStore, i18nStore, themeStore } from '../../lib/stores';
import type { FilterType } from '../../lib/types';
import { useViewActive } from '../../lib/view-active-context';
import { LiquidGlassSegment } from '../ui';

let {
  touchMode,
  chartHeightPx,
  hideLegend = false,
}: { touchMode?: boolean; chartHeightPx?: number; hideLegend?: boolean } = $props();

const FILTER_SHORT_MAP: Readonly<Record<FilterType, string>> = Object.fromEntries(
  FILTER_TYPE_OPTIONS.map((opt) => [opt.id, opt.short]),
) as Record<FilterType, string>;

let plotStageEl = $state<HTMLDivElement | null>(null);
let canvasEl = $state<HTMLCanvasElement | null>(null);
let svgEl = $state<SVGSVGElement | null>(null);
let yRangeSpan = $state<chartGeo.YRangeOption>('18');
let activeZoneKey = $state<chartGeo.ZoneKey | null>(null);

const isViewActive = useViewActive();
const peqDeltaCache = new PeqBandDeltaCache();
let canvasCssWidth = 0;
let canvasCssHeight = 0;
let canvasDpr = 1;
let cachedCanvasCtx: CanvasRenderingContext2D | null = null;
let cachedTheme: chartGeo.EqChartCanvasTheme = { ...chartGeo.DEFAULT_CHART_THEME };
let drawRafId: number | null = null;
let hasPaintedCanvas = false;
let canvasDirtyWhileInactive = false;

let effectiveTouchMode = $derived(
  touchMode ?? deviceStore.extendedPlatform.formFactor === 'mobile',
);
let m = $derived(i18nStore.m);
let sampleRateHz = $derived(deviceStore.snapshot.stream.sampleRateHz);
let headroom = $derived(eqWorkbenchStore.headroomAnalysis);
let isGlobalBypass = $derived(eqWorkbenchStore.globalBypass);
let isDeviceCompare = $derived(eqWorkbenchStore.deviceCompareMode);
let isViewingStash = $derived(eqWorkbenchStore.abActiveStashId !== null);
let isEffectiveClipping = $derived(!isGlobalBypass && !isDeviceCompare && headroom.isClipping);
let isDenseBandLayout = $derived(
  eqWorkbenchStore.effectivePreviewBands.length > PEQ_LIMITS.BAND_COUNT,
);
let yDomain = $derived(
  chartGeo.computeYDomain(yRangeSpan, eqWorkbenchStore.normalizeMode, eqWorkbenchStore.normalizeDb),
);
let compareStash = $derived.by(() => {
  const id = eqWorkbenchStore.abActiveStashId ?? eqWorkbenchStore.compareStashId;
  return id ? (eqWorkbenchStore.stashes.find((s) => s.id === id) ?? null) : null;
});
let overlayCompareBands = $derived(
  compareStash?.bands ?? (isDeviceCompare ? eqWorkbenchStore.bands : null),
);

// 接入 PeqBandDeltaCache，18 段拖拽单段时仅重算 1 段响应（节省 94% 数学运算）
let evaluated = $derived(
  evaluateWorkbenchCurves({
    bands: eqWorkbenchStore.effectivePreviewBands,
    originalFrPoints: eqWorkbenchStore.originalFrPoints,
    targetPoints: eqWorkbenchStore.activeTargetPoints,
    stashBands: overlayCompareBands,
    selectedBandIndex: isGlobalBypass ? null : eqWorkbenchStore.selectedBandIndex,
    sampleRateHz,
    sampleCount: chartGeo.CHART_CURVE_SAMPLE_COUNT,
    normalizeMode: eqWorkbenchStore.normalizeMode,
    normalizeDb: eqWorkbenchStore.normalizeDb,
    normalizeHz: eqWorkbenchStore.normalizeHz,
    deltaCache: peqDeltaCache,
  }),
);
let clippingLine = $derived.by(() => {
  const ceilingDb = yDomain.ref - eqWorkbenchStore.effectivePreviewPreGainDb;
  return ceilingDb < yDomain.min || ceilingDb > yDomain.max
    ? null
    : { y: chartGeo.dbToY(ceilingDb, yDomain), db: ceilingDb };
});
let clippingPeakMarker = $derived(
  chartGeo.computeClippingPeakMarker(
    isEffectiveClipping,
    headroom,
    evaluated,
    yDomain,
    eqWorkbenchStore.curveVisibility.equalized,
  ),
);
const gesture = new PeqChartGestureController({
  workbench: eqWorkbenchStore,
  getEvaluated: () => evaluated,
  getYDomain: () => yDomain,
  getBandHandles: () => bandHandles,
});
let bandHandles = $derived(
  chartGeo.buildBandHandles({
    bands: eqWorkbenchStore.effectivePreviewBands,
    evaluated,
    yDomain,
    showEqualized: eqWorkbenchStore.curveVisibility.equalized,
    selectedBandIndex: eqWorkbenchStore.selectedBandIndex,
    hoveredBandIndex: gesture.hoveredBandIndex,
    draggingIndex: gesture.draggingIndex,
    isGlobalBypass,
    hardwareBandLimit: eqWorkbenchStore.hardwareBandLimit,
  }),
);
let activeInspectIndex = $derived(
  gesture.pinchingBandIndex ??
    gesture.draggingIndex ??
    gesture.wheelReadoutBandIndex ??
    gesture.hoveredBandIndex,
);
let activeInspectBand = $derived(
  activeInspectIndex !== null ? (eqWorkbenchStore.bands[activeInspectIndex] ?? null) : null,
);
let touchHudState = $derived(
  chartGeo.buildTouchHudState({
    pinchingBandIndex: gesture.pinchingBandIndex,
    draggingIndex: gesture.draggingIndex,
    isTouchDrag: gesture.isTouchDrag,
    bandHandles,
    bands: eqWorkbenchStore.bands,
  }),
);

function cancelPendingDraw(): void {
  if (drawRafId !== null && typeof cancelAnimationFrame === 'function') {
    cancelAnimationFrame(drawRafId);
    drawRafId = null;
  }
}

function paintChartCanvas(): void {
  drawRafId = null;
  if (!isViewActive()) {
    canvasDirtyWhileInactive = true;
    return;
  }
  if (!canvasEl || canvasCssWidth <= 0 || canvasCssHeight <= 0) return;
  const ctx = cachedCanvasCtx ?? canvasEl.getContext('2d');
  if (!ctx) return;
  cachedCanvasCtx = ctx;
  chartGeo.renderEqChartCanvas(
    ctx,
    canvasCssWidth,
    canvasCssHeight,
    canvasDpr,
    {
      evaluated,
      yDomain,
      normalizeMode: eqWorkbenchStore.normalizeMode,
      activeZoneKey,
      selectedBandColor:
        BAND_NODE_COLORS[eqWorkbenchStore.selectedBandIndex % BAND_NODE_COLORS.length],
      curveVisibility: eqWorkbenchStore.curveVisibility,
      isGlobalBypass,
      isDeviceCompare,
      isViewingStash,
      isEffectiveClipping,
      clippingLine,
      clippingPeakMarker,
      hoverPoint: gesture.hoverPoint,
    },
    cachedTheme,
  );
  hasPaintedCanvas = true;
  canvasDirtyWhileInactive = false;
}

function scheduleCanvasDraw(): void {
  if (!canvasEl) return;
  if (!isViewActive()) {
    canvasDirtyWhileInactive = true;
    return;
  }
  if (typeof requestAnimationFrame !== 'function') {
    paintChartCanvas();
    return;
  }
  if (drawRafId === null) drawRafId = requestAnimationFrame(paintChartCanvas);
}

function syncCanvasSize(width: number, height: number): void {
  if (!canvasEl || !isViewActive() || width <= 0 || height <= 0) return;
  const rawDpr =
    typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
      ? window.devicePixelRatio
      : 1;
  const nextDpr = Math.max(1, Math.min(3, rawDpr));
  const nextCssW = Math.max(1, Math.round(width));
  const nextCssH = Math.max(1, Math.round(height));
  const backingW = Math.round(nextCssW * nextDpr);
  const backingH = Math.round(nextCssH * nextDpr);
  if (
    nextCssW === canvasCssWidth &&
    nextCssH === canvasCssHeight &&
    nextDpr === canvasDpr &&
    canvasEl.width === backingW &&
    canvasEl.height === backingH
  ) {
    if (!hasPaintedCanvas || canvasDirtyWhileInactive) scheduleCanvasDraw();
    return;
  }
  canvasDpr = nextDpr;
  canvasCssWidth = nextCssW;
  canvasCssHeight = nextCssH;
  if (canvasEl.width !== backingW) canvasEl.width = backingW;
  if (canvasEl.height !== backingH) canvasEl.height = backingH;
  gesture.invalidateRectCache();
  scheduleCanvasDraw();
}

$effect(() => {
  gesture.attachSurface(svgEl);
});
$effect(() => {
  const active = isViewActive();
  untrack(() => {
    if (!active) return cancelPendingDraw();
    if (!canvasDirtyWhileInactive && hasPaintedCanvas) return;
    if (canvasCssWidth > 0 && canvasCssHeight > 0) return scheduleCanvasDraw();
    const r = plotStageEl?.getBoundingClientRect();
    if (r && r.width > 0 && r.height > 0) syncCanvasSize(r.width, r.height);
  });
});
$effect(() => {
  void [themeStore.activeThemeId, themeStore.customThemes, themeStore.resolvedScheme];
  untrack(() => {
    cachedTheme = chartGeo.resolveEqChartCanvasTheme(plotStageEl);
    scheduleCanvasDraw();
  });
});
$effect(() => {
  const { selectedBandIndex, curveVisibility } = eqWorkbenchStore;
  void [evaluated, yDomain, activeZoneKey, selectedBandIndex, curveVisibility, isGlobalBypass];
  void [isDeviceCompare, isViewingStash, isEffectiveClipping, clippingLine, clippingPeakMarker, gesture.hoverPoint];
  untrack(scheduleCanvasDraw);
});

onMount(() => {
  cachedTheme = chartGeo.resolveEqChartCanvasTheme(plotStageEl);
  let ro: ResizeObserver | null = null;
  if (plotStageEl) {
    const rect = plotStageEl.getBoundingClientRect();
    syncCanvasSize(rect.width || chartGeo.CHART_W, rect.height || chartGeo.CHART_H);
    if (typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver((entries) => {
        const entry = entries[0];
        if (isViewActive() && entry) syncCanvasSize(entry.contentRect.width, entry.contentRect.height);
      });
      ro.observe(plotStageEl);
    }
  }
  return () => {
    cancelPendingDraw();
    ro?.disconnect();
    cachedCanvasCtx = null;
    gesture.destroy();
  };
});
</script>

<div
  data-touch-mode={effectiveTouchMode ? '1' : '0'}
  class={`relative flex flex-1 flex-col overflow-hidden bg-studio-bg/92 ${
    effectiveTouchMode ? 'h-full' : 'rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)]'
  }`}
>
  <!-- 画布顶部精炼工具条：防削波警示条 / 状态微标 + 纵轴量程缩放 -->
  <div
    class={`flex flex-wrap items-center justify-between gap-2 border-b border-studio-border-soft/80 bg-studio-surface/75 ${
      effectiveTouchMode ? 'px-2 py-1' : 'px-2.5 py-1.5'
    }`}
  >
    <div class="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
      {#if isEffectiveClipping}
        <div
          role="status"
          data-testid="eq-clipping-banner"
          class="flex flex-wrap items-center gap-2 rounded-full border border-accent-rose/50 bg-accent-rose/12 px-2.5 py-0.5 text-[10.5px] text-studio-ink"
        >
          <span class="inline-flex items-center gap-1 font-medium text-accent-rose">
            <AlertTriangle class="h-3 w-3 shrink-0" />
            <span class="tabular-nums">
              {m.eq.proToolbar.clippingWarning(`+${headroom.netPeakDb.toFixed(1)} dB`)}
            </span>
          </span>
          <button
            type="button"
            onclick={() => eqWorkbenchStore.applySuggestedPreGain()}
            class="studio-focus-ring inline-flex items-center gap-1 rounded-full border border-accent-rose/55 bg-accent-rose/18 px-2 py-0.5 text-[10px] font-semibold text-accent-rose transition-colors hover:bg-accent-rose/28"
          >
            <ShieldCheck class="h-3 w-3" />
            <span>{m.eq.proToolbar.alignPreGain}</span>
          </button>
        </div>
      {:else if isGlobalBypass}
        <span
          class="inline-flex items-center gap-1 rounded-full border border-accent-amber/50 bg-accent-amber/12 px-2.5 py-0.5 text-[10.5px] font-semibold text-accent-amber"
        >
          {m.eq.proToolbar.bypassActive}
        </span>
      {:else if isDeviceCompare}
        <span
          class="inline-flex items-center gap-1 rounded-full border border-accent-emerald/50 bg-accent-emerald/12 px-2.5 py-0.5 text-[10.5px] font-semibold text-accent-emerald"
        >
          {m.eq.proToolbar.compareDevice}
        </span>
      {/if}
    </div>

    <div class="flex shrink-0 items-center gap-1.5">
      {#if !effectiveTouchMode}
        <span class="text-[10px] font-medium text-studio-subtle">
          {m.eq.proToolbar.yRangeLabel}
        </span>
      {/if}
      <LiquidGlassSegment
        items={chartGeo.Y_RANGE_ITEMS}
        value={yRangeSpan}
        layout="fit"
        role="radiogroup"
        ariaLabel={m.eq.proToolbar.yRangeLabel}
        slotName="eq-chart-y-range"
        accent="cyan"
        trackClass="rounded-full p-0.5 text-[10px] [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        itemClass="flex items-center justify-center rounded-full px-2 py-0.5 font-mono font-medium tabular-nums"
        onChange={(next) => (yRangeSpan = next)}
      >
        {#snippet item({ item: entry, active })}
          <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
            ±{entry.id} dB
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>
  </div>

  <div class="relative flex min-h-0 flex-1 flex-col">
    <!-- 双层渲染容器：底层高 DPI GPU Canvas2D 曲线与网格 + 顶层极轻无障碍命中与手柄层 -->
    <div
      bind:this={plotStageEl}
      style={chartHeightPx ? `height: ${chartHeightPx}px;` : undefined}
      class={effectiveTouchMode
        ? 'relative min-h-[168px] w-full flex-1'
        : 'relative aspect-[840/310] max-h-[420px] min-h-[256px] w-full flex-1'}
    >
      <canvas
        bind:this={canvasEl}
        data-testid="eq-chart-canvas"
        class="pointer-events-none absolute inset-0 block h-full w-full"
        aria-hidden="true"
      ></canvas>

      <svg
        bind:this={svgEl}
        data-testid="eq-chart-svg"
        viewBox={`0 0 ${chartGeo.CHART_W} ${chartGeo.CHART_H}`}
        class="eq-chart-svg relative block h-full w-full select-none touch-none"
        role="img"
        aria-label={m.eq.curve.svgAriaLabel}
        onpointerenter={gesture.handleSurfacePointerEnter}
        onpointerdown={gesture.handleSurfacePointerDown}
        onpointermove={gesture.handleSurfacePointerMove}
        onpointerleave={gesture.handleSurfacePointerLeave}
        onpointerup={gesture.handleSurfacePointerUp}
        onpointercancel={gesture.handleSurfacePointerUp}
        ondblclick={gesture.handleSurfaceDoubleClick}
      >
        <!-- 顶部可点击语义频段分区标尺 -->
        {#each chartGeo.ZONE_LAYOUT as zone (zone.key)}
          <g
            role="button"
            tabindex="0"
            onclick={() => (activeZoneKey = activeZoneKey === zone.key ? null : zone.key)}
            ondblclick={(e) => e.stopPropagation()}
            onkeydown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                activeZoneKey = activeZoneKey === zone.key ? null : zone.key;
              }
            }}
            class="cursor-pointer outline-none"
          >
            <rect
              x={zone.x1 + 1}
              y={2}
              width={Math.max(0, zone.width - 2)}
              height={22}
              rx={5}
              fill={activeZoneKey === zone.key ? 'var(--color-accent-cyan)' : 'var(--color-studio-panel)'}
              fill-opacity={activeZoneKey === zone.key ? 0.18 : 0.72}
              stroke={activeZoneKey === zone.key ? 'var(--color-accent-cyan)' : 'var(--color-studio-border-soft)'}
              stroke-opacity={activeZoneKey === zone.key ? 0.65 : 0.9}
              stroke-width="0.85"
            />
            <text
              x={zone.centerX}
              y={16.8}
              text-anchor="middle"
              fill={activeZoneKey === zone.key ? 'var(--color-accent-cyan)' : 'var(--color-studio-muted)'}
              font-size="11"
              font-weight={activeZoneKey === zone.key ? '600' : '500'}
            >
              {m.eq.workbench.zones[zone.key]}
            </text>
          </g>
        {/each}

        <!-- 可拖拽频段控制节点（GPU translate3d 合成定位，零 SVG 曲线节点重排） -->
        {#each bandHandles as pt (pt.band.id)}
          <g
            role="button"
            tabindex="0"
            aria-label={m.eq.curve.selectBandAriaLabel(pt.index + 1, pt.band.freq_hz)}
            style={`transform: translate3d(${pt.cx.toFixed(2)}px, ${pt.cy.toFixed(2)}px, 0);`}
            onpointerdown={(e) => gesture.handleNodePointerDown(pt.index, e)}
            onpointerenter={() => gesture.handleNodePointerEnter(pt.index)}
            onpointerleave={() => gesture.handleNodePointerLeave(pt.index)}
            ondblclick={(e) => {
              e.stopPropagation();
              eqWorkbenchStore.toggleBandEnabled(pt.index);
            }}
            onwheel={(e) => gesture.handleNodeWheel(pt.index, e)}
            onkeydown={(e) => gesture.handleNodeKeyDown(pt.index, e)}
            class="eq-chart-node cursor-grab outline-none active:cursor-grabbing"
          >
            <!-- 透明 44px 触控命中圆（r=22），保证手机指腹精准拾取频段节点 -->
            <circle
              data-touch-hit-target={pt.index}
              cx="0"
              cy="0"
              r="22"
              fill="transparent"
              stroke="none"
            />

            {#if pt.selected || gesture.draggingIndex === pt.index}
              <circle
                cx="0"
                cy="0"
                r={gesture.draggingIndex === pt.index ? 15 : 12.5}
                fill={pt.color}
                fill-opacity={gesture.draggingIndex === pt.index ? 0.24 : 0.16}
                stroke={pt.color}
                stroke-opacity="0.55"
                stroke-width="1"
              />
            {/if}

            <circle
              cx="0"
              cy="0"
              r={pt.selected ? 7.6 : isDenseBandLayout ? 5.8 : 6.2}
              fill={pt.active ? pt.color : 'var(--color-studio-panel)'}
              stroke={pt.active ? 'var(--color-studio-bg)' : 'var(--color-studio-disabled)'}
              stroke-width={pt.active ? (isDenseBandLayout && !pt.selected ? 1.6 : 2) : 1.5}
              stroke-dasharray={pt.extended ? '2 1.5' : undefined}
            />

            <text
              x="0"
              y={pt.twoDigit ? 2.8 : 3.1}
              text-anchor="middle"
              fill={pt.active ? 'var(--color-studio-on-accent)' : 'var(--color-studio-disabled)'}
              font-size={pt.twoDigit ? '7.5' : '8.5'}
              font-weight="700"
              font-family="var(--font-mono)"
              class="pointer-events-none"
            >
              {pt.index + 1}
            </text>
          </g>
        {/each}
      </svg>
    </div>

    <!-- 触控拖拽/双指捏合调 Q 悬浮玻璃 HUD（位于节点正上方 +44px，躲开指腹遮挡） -->
    {#if touchHudState}
      <div
        data-testid="eq-touch-drag-hud"
        data-pinching={touchHudState.pinching ? '1' : '0'}
        style={`left: ${touchHudState.leftPercent}%; top: ${touchHudState.topPercent}%; transform: translate(-50%, ${
          touchHudState.flipBelow ? '24px' : 'calc(-100% - 44px)'
        });`}
        class="studio-surface-glass studio-glass-floating pointer-events-none absolute z-30 flex items-center gap-1.5 rounded-full border border-accent-cyan/55 bg-studio-panel/95 px-2.5 py-1 font-mono text-[10.5px] whitespace-nowrap text-studio-ink shadow-lg backdrop-blur-xl tabular-nums"
      >
        <span
          class="h-2 w-2 shrink-0 rounded-full"
          style={`background:${touchHudState.color};`}
        ></span>
        <span class="font-semibold">#{touchHudState.index + 1}</span>
        <span class="text-studio-muted">{chartGeo.formatReadoutFreq(touchHudState.band.freq_hz)}</span>
        <span class="text-accent-amber">
          {touchHudState.band.gain_db >= 0 ? '+' : ''}{touchHudState.band.gain_db.toFixed(1)} dB
        </span>
        <span class={touchHudState.pinching ? 'font-bold text-accent-cyan' : 'text-accent-cyan'}>
          Q {touchHudState.band.q.toFixed(2)}
        </span>
      </div>
    {:else if activeInspectBand && activeInspectIndex !== null}
      <div
        data-testid="eq-band-readout"
        class="pointer-events-none absolute top-9 right-3 flex items-center gap-2 rounded-[var(--studio-radius-control)] border border-accent-cyan/45 bg-studio-surface/95 px-2.5 py-1 font-mono text-[10.5px] text-studio-ink shadow-sm tabular-nums"
      >
        <span
          class="h-2 w-2 shrink-0 rounded-full"
          style={`background:${BAND_NODE_COLORS[activeInspectIndex % BAND_NODE_COLORS.length]};`}
        ></span>
        <span class="font-semibold">#{activeInspectIndex + 1}</span>
        <span class="text-studio-muted">{chartGeo.formatReadoutFreq(activeInspectBand.freq_hz)}</span>
        <span class="text-accent-amber">
          {activeInspectBand.gain_db >= 0 ? '+' : ''}{activeInspectBand.gain_db.toFixed(1)} dB
        </span>
        <span class="text-accent-cyan">Q {activeInspectBand.q.toFixed(2)}</span>
        <span class="rounded bg-studio-bg px-1 py-0.5 text-[9.5px] text-studio-subtle">
          {FILTER_SHORT_MAP[activeInspectBand.filter_type] ?? activeInspectBand.filter_type}
        </span>
      </div>
    {:else if gesture.hoverPoint}
      <div
        class="pointer-events-none absolute top-9 right-3 flex items-center gap-2 rounded-[var(--studio-radius-control)] border border-studio-border bg-studio-surface/92 px-2.5 py-1 font-mono text-[10.5px] text-studio-ink shadow-sm tabular-nums"
      >
        <span class="text-studio-muted">{chartGeo.formatReadoutFreq(gesture.hoverPoint.freqHz)}</span>
        <span class="text-accent-cyan">
          {gesture.hoverPoint.eqDb.toFixed(1)} dB
        </span>
        <span class="text-studio-subtle">
          ({gesture.hoverPoint.peqDb >= 0 ? '+' : ''}{gesture.hoverPoint.peqDb.toFixed(1)})
        </span>
      </div>
    {/if}

    <!-- 左下角精致图例控制浮卡（目标库展开时隐藏以避免重复开关） -->
    {#if !hideLegend}
      <div
        data-testid="eq-chart-legend"
        class="absolute bottom-6 left-13 hidden flex-wrap items-center gap-1 rounded-[var(--studio-radius-control)] border border-studio-border-soft bg-studio-surface/92 px-2 py-1 text-[10.5px] shadow-sm sm:flex"
      >
      <button
        type="button"
        aria-pressed={eqWorkbenchStore.curveVisibility.original}
        onclick={() => eqWorkbenchStore.toggleCurveVisibility('original')}
        class={`studio-focus-ring inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors ${
          eqWorkbenchStore.curveVisibility.original
            ? 'text-studio-ink'
            : 'text-studio-disabled line-through'
        }`}
      >
        <span
          class="h-2.5 w-1.5 rounded-full border"
          style={eqWorkbenchStore.curveVisibility.original
            ? 'background: var(--eq-curve-original); border-color: var(--eq-curve-original);'
            : 'background: transparent; border-color: var(--color-studio-disabled);'}
        ></span>
        <span>{m.eq.targetLibrary.curveOriginal}</span>
      </button>

      <button
        type="button"
        aria-pressed={eqWorkbenchStore.curveVisibility.equalized}
        onclick={() => eqWorkbenchStore.toggleCurveVisibility('equalized')}
        class={`studio-focus-ring inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors ${
          eqWorkbenchStore.curveVisibility.equalized
            ? 'text-studio-ink'
            : 'text-studio-disabled line-through'
        }`}
      >
        <span
          class="h-2.5 w-1.5 rounded-full border"
          style={eqWorkbenchStore.curveVisibility.equalized
            ? 'background: var(--eq-curve-equalized); border-color: var(--eq-curve-equalized);'
            : 'background: transparent; border-color: var(--color-studio-disabled);'}
        ></span>
        <span>{m.eq.targetLibrary.curveEqualized}</span>
      </button>

      {#if eqWorkbenchStore.activeTargetPoints}
        <button
          type="button"
          aria-pressed={eqWorkbenchStore.curveVisibility.target}
          onclick={() => eqWorkbenchStore.toggleCurveVisibility('target')}
          class={`studio-focus-ring inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors ${
            eqWorkbenchStore.curveVisibility.target
              ? 'text-studio-ink'
              : 'text-studio-disabled line-through'
          }`}
        >
          <span
            class="h-2.5 w-1.5 rounded-full border"
            style={eqWorkbenchStore.curveVisibility.target
              ? 'background: var(--eq-curve-target); border-color: var(--eq-curve-target);'
              : 'background: transparent; border-color: var(--color-studio-disabled);'}
          ></span>
          <span>{m.eq.targetLibrary.curveTarget}</span>
        </button>
      {/if}

      {#if compareStash}
        <button
          type="button"
          aria-pressed={eqWorkbenchStore.curveVisibility.stash}
          onclick={() => eqWorkbenchStore.toggleCurveVisibility('stash')}
          class={`studio-focus-ring inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors ${
            eqWorkbenchStore.curveVisibility.stash
              ? 'text-studio-ink'
              : 'text-studio-disabled line-through'
          }`}
        >
          <span
            class="h-2.5 w-1.5 rounded-full border"
            style={eqWorkbenchStore.curveVisibility.stash
              ? 'background: var(--eq-curve-stash); border-color: var(--eq-curve-stash);'
              : 'background: transparent; border-color: var(--color-studio-disabled);'}
          ></span>
          <span>{m.eq.targetLibrary.curveStash}</span>
        </button>
      {/if}
    </div>
    {/if}
  </div>
</div>

<style>
  .eq-chart-svg,
  .eq-chart-node {
    touch-action: none;
  }
</style>

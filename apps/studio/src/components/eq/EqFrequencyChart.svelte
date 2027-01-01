<script module lang="ts">
// 统一复用 constants.ts 的 18 色高对比度节点色板（与推子通道条共享唯一源）
export { BAND_NODE_COLORS } from '../../lib/constants';
</script>

<script lang="ts">
import { AlertTriangle, ShieldCheck } from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { BAND_NODE_COLORS, FILTER_TYPE_OPTIONS, PEQ_LIMITS } from '../../lib/constants';
import { EqChartCanvasLifecycle } from '../../lib/controllers/eq-chart-canvas-lifecycle';
import { PeqChartGestureController } from '../../lib/controllers/peq-chart-gesture.svelte';
import * as chartGeo from '../../lib/peq-chart-geometry';
import { evaluateWorkbenchCurves, PeqBandDeltaCache } from '../../lib/peq-math';
import { deviceStore, eqWorkbenchStore, themeStore } from '../../lib/stores';
import type { FilterType } from '../../lib/types';
import { createActiveGate, useViewActive, useViewI18n } from '../../lib/view-active-context';
import { InfoTip, LiquidGlassSegment } from '../ui';

let { touchMode, chartHeightPx, hideLegend = false }: { touchMode?: boolean; chartHeightPx?: number; hideLegend?: boolean } = $props();
const FILTER_SHORT_MAP = Object.fromEntries(FILTER_TYPE_OPTIONS.map((o) => [o.id, o.short])) as Readonly<Record<FilterType, string>>;
let plotStageEl = $state<HTMLDivElement | null>(null);
let canvasEl = $state<HTMLCanvasElement | null>(null);
let svgEl = $state<SVGSVGElement | null>(null);
let yRangeSpan = $state<chartGeo.YRangeOption>('18');
let activeZoneKey = $state<chartGeo.ZoneKey | null>(null);
const isViewActive = useViewActive();
const gate = createActiveGate(isViewActive);
const viewI18n = useViewI18n();
const peqDeltaCache = new PeqBandDeltaCache();

let effectiveTouchMode = $derived(touchMode ?? deviceStore.extendedPlatform.formFactor === 'mobile');
let m = $derived(viewI18n.m);
let chartMeta = $derived.by(
  gate(() => {
    const id = eqWorkbenchStore.abActiveStashId ?? eqWorkbenchStore.compareStashId;
    const compareStash = id ? (eqWorkbenchStore.stashes.find((s) => s.id === id) ?? null) : null;
    const isDeviceCompare = eqWorkbenchStore.deviceCompareMode;
    const isGlobalBypass = eqWorkbenchStore.globalBypass;
    const headroom = eqWorkbenchStore.headroomAnalysis;
    const yDomain = chartGeo.computeYDomain(yRangeSpan, eqWorkbenchStore.normalizeMode, eqWorkbenchStore.normalizeDb);
    const ceilingDb = yDomain.ref - eqWorkbenchStore.effectivePreviewPreGainDb;
    const clippingLine =
      ceilingDb < yDomain.min || ceilingDb > yDomain.max
        ? null
        : { y: chartGeo.dbToY(ceilingDb, yDomain), db: ceilingDb };
    return {
      sampleRateHz: deviceStore.snapshot.stream.sampleRateHz,
      headroom,
      isGlobalBypass,
      isDeviceCompare,
      isViewingStash: eqWorkbenchStore.abActiveStashId !== null,
      isEffectiveClipping: !isGlobalBypass && !isDeviceCompare && headroom.isClipping,
      isDenseBandLayout: eqWorkbenchStore.effectivePreviewBands.length > PEQ_LIMITS.BAND_COUNT,
      yDomain,
      clippingLine,
      compareStash,
      overlayCompareBands: compareStash?.bands ?? (isDeviceCompare ? eqWorkbenchStore.bands : null),
      curveVisibility: eqWorkbenchStore.curveVisibility,
      hasActiveTargetPoints: Boolean(eqWorkbenchStore.activeTargetPoints),
    };
  }),
);
let evaluated = $derived.by(
  gate(() =>
    evaluateWorkbenchCurves({
      bands: eqWorkbenchStore.effectivePreviewBands,
      originalFrPoints: eqWorkbenchStore.originalFrPoints,
      targetPoints: eqWorkbenchStore.activeTargetPoints,
      stashBands: chartMeta.overlayCompareBands,
      selectedBandIndex: chartMeta.isGlobalBypass ? null : eqWorkbenchStore.selectedBandIndex,
      sampleRateHz: chartMeta.sampleRateHz,
      sampleCount: chartGeo.CHART_CURVE_SAMPLE_COUNT,
      normalizeMode: eqWorkbenchStore.normalizeMode,
      normalizeDb: eqWorkbenchStore.normalizeDb,
      normalizeHz: eqWorkbenchStore.normalizeHz,
      deltaCache: peqDeltaCache,
    }),
  ),
);
let clippingPeakMarker = $derived.by(
  gate(() =>
    chartGeo.computeClippingPeakMarker(
      chartMeta.isEffectiveClipping,
      chartMeta.headroom,
      evaluated,
      chartMeta.yDomain,
      chartMeta.curveVisibility.equalized,
    ),
  ),
);
const gesture = new PeqChartGestureController({
  workbench: eqWorkbenchStore,
  getEvaluated: () => evaluated,
  getYDomain: () => chartMeta.yDomain,
  getBandHandles: () => bandHandles,
});
let bandHandles = $derived.by(
  gate(() =>
    chartGeo.buildBandHandles({
      bands: eqWorkbenchStore.effectivePreviewBands,
      evaluated,
      yDomain: chartMeta.yDomain,
      showEqualized: chartMeta.curveVisibility.equalized,
      selectedBandIndex: eqWorkbenchStore.selectedBandIndex,
      hoveredBandIndex: gesture.hoveredBandIndex,
      draggingIndex: gesture.draggingIndex,
      isGlobalBypass: chartMeta.isGlobalBypass,
      hardwareBandLimit: eqWorkbenchStore.hardwareBandLimit,
    }),
  ),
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

const canvasLifecycle = new EqChartCanvasLifecycle({
  getCanvasEl: () => canvasEl,
  getStageEl: () => plotStageEl,
  isViewActive,
  onResized: () => gesture.invalidateRectCache(),
  getFrameState: () => ({
    evaluated,
    yDomain: chartMeta.yDomain,
    normalizeMode: eqWorkbenchStore.normalizeMode,
    activeZoneKey,
    selectedBandColor:
      BAND_NODE_COLORS[eqWorkbenchStore.selectedBandIndex % BAND_NODE_COLORS.length],
    curveVisibility: chartMeta.curveVisibility,
    isGlobalBypass: chartMeta.isGlobalBypass,
    isDeviceCompare: chartMeta.isDeviceCompare,
    isViewingStash: chartMeta.isViewingStash,
    isEffectiveClipping: chartMeta.isEffectiveClipping,
    clippingLine: chartMeta.clippingLine,
    clippingPeakMarker,
    hoverPoint: gesture.hoverPoint,
  }),
});

$effect(() => gesture.attachSurface(svgEl));
$effect(() => {
  const active = isViewActive();
  untrack(() => canvasLifecycle.handleActiveChange(active));
});
$effect(() => {
  void [themeStore.activeThemeId, themeStore.customThemes, themeStore.resolvedScheme];
  untrack(() => canvasLifecycle.markThemeDirty());
});
$effect(() => {
  void [
    evaluated,
    chartMeta,
    bandHandles,
    eqWorkbenchStore.effectivePreviewBands.length,
    activeZoneKey,
    eqWorkbenchStore.selectedBandIndex,
    clippingPeakMarker,
    gesture.hoverPoint,
  ];
  untrack(() => canvasLifecycle.markDataDirty());
});

onMount(() => {
  const teardownCanvas = canvasLifecycle.mount();
  return () => {
    teardownCanvas();
    gesture.destroy();
  };
});
</script>

<div
  data-touch-mode={effectiveTouchMode ? '1' : '0'}
  class={`relative flex flex-col overflow-hidden bg-studio-bg/92 ${
    effectiveTouchMode
      ? 'w-full'
      : 'flex-1 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)]'
  }`}
>
  <!-- 画布顶部精炼工具条：防削波警示条 / 状态微标 + 纵轴量程缩放 -->
  <div
    class={`flex shrink-0 flex-wrap items-center justify-between gap-1.5 border-b border-studio-border-soft/80 bg-studio-surface/75 ${
      effectiveTouchMode ? 'px-2 py-1' : 'gap-2 px-2.5 py-1.5'
    }`}
  >
    <div
      class={effectiveTouchMode && chartMeta.isEffectiveClipping
        ? 'basis-full w-full'
        : 'flex min-w-0 flex-1 flex-wrap items-center gap-1.5'}
    >
      {#if chartMeta.isEffectiveClipping}
        <div
          role="status"
          data-testid="eq-clipping-banner"
          class={`flex items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-accent-rose/50 bg-accent-rose/12 text-[10.5px] text-studio-ink ${
            effectiveTouchMode
              ? 'w-full flex-nowrap justify-between px-2 py-1'
              : 'flex-wrap px-2.5 py-0.5'
          }`}
        >
          <span class="inline-flex min-w-0 items-center gap-1 font-medium text-accent-rose">
            <AlertTriangle class="h-3 w-3 shrink-0" />
            <span class={effectiveTouchMode ? 'whitespace-nowrap tabular-nums' : 'truncate tabular-nums'}>
              {m.eq.proToolbar.clippingWarning(`+${chartMeta.headroom.netPeakDb.toFixed(1)} dB`)}
            </span>
            <InfoTip
              text={m.eq.proToolbar.clippingInfoTip}
              title={m.eq.proToolbar.alignPreGain}
              testId="eq-clipping-tip"
            />
          </span>
          <button
            type="button"
            onclick={() => eqWorkbenchStore.applySuggestedPreGain()}
            class="studio-focus-ring inline-flex shrink-0 items-center gap-1 rounded-[var(--studio-radius-control)] border border-accent-rose/55 bg-accent-rose/18 px-2 py-0.5 text-[10px] font-semibold whitespace-nowrap text-accent-rose transition-colors hover:bg-accent-rose/28"
          >
            <ShieldCheck class="h-3 w-3" />
            <span>{m.eq.proToolbar.alignPreGain}</span>
          </button>
        </div>
      {:else if chartMeta.isGlobalBypass}
        <span
          class="inline-flex items-center gap-1 rounded-full border border-accent-amber/50 bg-accent-amber/12 px-2.5 py-0.5 text-[10.5px] font-semibold text-accent-amber"
        >
          {m.eq.proToolbar.bypassActive}
        </span>
      {:else if chartMeta.isDeviceCompare}
        <span
          class="inline-flex items-center gap-1 rounded-full border border-accent-emerald/50 bg-accent-emerald/12 px-2.5 py-0.5 text-[10.5px] font-semibold text-accent-emerald"
        >
          {m.eq.proToolbar.compareDevice}
        </span>
      {/if}
    </div>

    <div
      class={effectiveTouchMode
        ? 'ml-auto flex shrink-0 items-center gap-1.5'
        : 'flex shrink-0 items-center gap-1.5'}
    >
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

  <div class={effectiveTouchMode ? 'relative flex shrink-0 flex-col' : 'relative flex min-h-0 flex-1 flex-col'}>
    <!-- 双层渲染容器：底层高 DPI GPU Canvas2D 曲线与网格 + 顶层极轻无障碍命中与手柄层 -->
    <div
      bind:this={plotStageEl}
      style={chartHeightPx
        ? `height: ${chartHeightPx}px;`
        : effectiveTouchMode
          ? 'height: var(--mobile-eq-plot-height, 178px);'
          : undefined}
      class={effectiveTouchMode
        ? 'relative w-full shrink-0'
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
        class="eq-chart-svg absolute inset-0 block h-full w-full select-none touch-none"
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
              r={pt.selected ? 7.6 : chartMeta.isDenseBandLayout ? 5.8 : 6.2}
              fill={pt.active ? pt.color : 'var(--color-studio-panel)'}
              stroke={pt.active ? 'var(--color-studio-bg)' : 'var(--color-studio-disabled)'}
              stroke-width={pt.active ? (chartMeta.isDenseBandLayout && !pt.selected ? 1.6 : 2) : 1.5}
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
        class="absolute bottom-8 left-15 hidden flex-wrap items-center gap-1 rounded-[var(--studio-radius-control)] border border-studio-border-soft bg-studio-surface/92 px-2 py-1 text-[10.5px] shadow-sm sm:flex"
      >
      <button
        type="button"
        aria-pressed={chartMeta.curveVisibility.original}
        onclick={() => eqWorkbenchStore.toggleCurveVisibility('original')}
        class={`studio-focus-ring inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors ${
          chartMeta.curveVisibility.original
            ? 'text-studio-ink'
            : 'text-studio-disabled line-through'
        }`}
      >
        <span
          class="h-2.5 w-1.5 rounded-full border"
          style={chartMeta.curveVisibility.original
            ? 'background: var(--eq-curve-original); border-color: var(--eq-curve-original);'
            : 'background: transparent; border-color: var(--color-studio-disabled);'}
        ></span>
        <span>{m.eq.targetLibrary.curveOriginal}</span>
      </button>

      <button
        type="button"
        aria-pressed={chartMeta.curveVisibility.equalized}
        onclick={() => eqWorkbenchStore.toggleCurveVisibility('equalized')}
        class={`studio-focus-ring inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors ${
          chartMeta.curveVisibility.equalized
            ? 'text-studio-ink'
            : 'text-studio-disabled line-through'
        }`}
      >
        <span
          class="h-2.5 w-1.5 rounded-full border"
          style={chartMeta.curveVisibility.equalized
            ? 'background: var(--eq-curve-equalized); border-color: var(--eq-curve-equalized);'
            : 'background: transparent; border-color: var(--color-studio-disabled);'}
        ></span>
        <span>{m.eq.targetLibrary.curveEqualized}</span>
      </button>

      {#if chartMeta.hasActiveTargetPoints}
        <button
          type="button"
          aria-pressed={chartMeta.curveVisibility.target}
          onclick={() => eqWorkbenchStore.toggleCurveVisibility('target')}
          class={`studio-focus-ring inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors ${
            chartMeta.curveVisibility.target
              ? 'text-studio-ink'
              : 'text-studio-disabled line-through'
          }`}
        >
          <span
            class="h-2.5 w-1.5 rounded-full border"
            style={chartMeta.curveVisibility.target
              ? 'background: var(--eq-curve-target); border-color: var(--eq-curve-target);'
              : 'background: transparent; border-color: var(--color-studio-disabled);'}
          ></span>
          <span>{m.eq.targetLibrary.curveTarget}</span>
        </button>
      {/if}

      {#if chartMeta.compareStash}
        <button
          type="button"
          aria-pressed={chartMeta.curveVisibility.stash}
          onclick={() => eqWorkbenchStore.toggleCurveVisibility('stash')}
          class={`studio-focus-ring inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 transition-colors ${
            chartMeta.curveVisibility.stash
              ? 'text-studio-ink'
              : 'text-studio-disabled line-through'
          }`}
        >
          <span
            class="h-2.5 w-1.5 rounded-full border"
            style={chartMeta.curveVisibility.stash
              ? 'background: var(--eq-curve-stash); border-color: var(--eq-curve-stash);'
              : 'background: transparent; border-color: var(--color-studio-disabled);'}
          ></span>
          <span>{m.eq.targetLibrary.curveStash}</span>
        </button>
      {/if}
    </div>
    {/if}
  </div>

  <!-- 移动端紧凑彩色点图例条（原始 / 均衡后 / 目标 / 0 dBFS） -->
  {#if !hideLegend && effectiveTouchMode}
    <div
      data-testid="eq-chart-mobile-legend"
      class="flex shrink-0 flex-wrap items-center justify-center gap-x-3 gap-y-1 border-t border-studio-border-soft/70 bg-studio-surface/70 px-2.5 py-1 text-[10px] text-studio-muted sm:hidden"
    >
      <span class="inline-flex items-center gap-1">
        <span class="h-2 w-2 rounded-full" style="background: var(--eq-curve-original);"></span>
        <span>{m.eq.targetLibrary.curveOriginal}</span>
      </span>
      <span class="inline-flex items-center gap-1">
        <span class="h-2 w-2 rounded-full" style="background: var(--eq-curve-equalized);"></span>
        <span>{m.eq.targetLibrary.curveEqualized}</span>
      </span>
      {#if chartMeta.hasActiveTargetPoints}
        <span class="inline-flex items-center gap-1">
          <span class="h-2 w-2 rounded-full" style="background: var(--eq-curve-target);"></span>
          <span>{m.eq.targetLibrary.curveTarget}</span>
        </span>
      {/if}
      <span class="inline-flex items-center gap-1">
        <span class="h-2 w-2 rounded-full bg-accent-rose"></span>
        <span class="font-mono">0 dBFS</span>
      </span>
    </div>
  {/if}
</div>

<style>
  .eq-chart-svg,
  .eq-chart-node {
    touch-action: none;
  }
</style>

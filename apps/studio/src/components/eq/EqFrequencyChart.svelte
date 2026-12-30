<script module lang="ts">
// 与推子通道条共享的频段节点语义调色板（8+ 段循环）
export const BAND_NODE_COLORS = [
  'var(--color-accent-cyan)',
  'var(--color-accent-amber)',
  'var(--color-accent-emerald)',
  'var(--color-accent-rose)',
  '#818cf8',
  '#2dd4bf',
  '#fb923c',
  '#c084fc',
] as const;
</script>

<script lang="ts">
import { PEQ_LIMITS } from '../../lib/constants';
import { evaluateWorkbenchCurves } from '../../lib/peq-math';
import { deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';

const uid = $props.id();
const SVG_W = 840;
const SVG_H = 310;
const PAD_L = 46;
const PAD_R = 12;
const PAD_T = 28;
const PAD_B = 22;
const PLOT_W = SVG_W - PAD_L - PAD_R;
const PLOT_H = SVG_H - PAD_T - PAD_B;

const LOG_MIN = Math.log10(PEQ_LIMITS.FREQ_MIN);
const LOG_MAX = Math.log10(PEQ_LIMITS.FREQ_MAX);
const LOG_SPAN = LOG_MAX - LOG_MIN;

const FREQ_TICKS = [20, 50, 100, 200, 500, 1_000, 2_000, 5_000, 10_000, 20_000] as const;

type ZoneKey = 'subBass' | 'bass' | 'lowMid' | 'mid' | 'upperMid' | 'treble' | 'air';

const ACOUSTIC_ZONES: ReadonlyArray<{ key: ZoneKey; minHz: number; maxHz: number }> = [
  { key: 'subBass', minHz: 20, maxHz: 60 },
  { key: 'bass', minHz: 60, maxHz: 250 },
  { key: 'lowMid', minHz: 250, maxHz: 500 },
  { key: 'mid', minHz: 500, maxHz: 2_000 },
  { key: 'upperMid', minHz: 2_000, maxHz: 4_000 },
  { key: 'treble', minHz: 4_000, maxHz: 8_000 },
  { key: 'air', minHz: 8_000, maxHz: 20_000 },
];

let svgEl: SVGSVGElement | null = $state(null);
let draggingIndex = $state<number | null>(null);
let activeZoneKey = $state<ZoneKey | null>(null);
let hoverPoint = $state<{
  x: number;
  y: number;
  freqHz: number;
  eqDb: number;
  peqDb: number;
} | null>(null);

let m = $derived(i18nStore.m);
let sampleRateHz = $derived(deviceStore.snapshot.stream.sampleRateHz);

function freqToX(freq: number): number {
  const safe = Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freq));
  return PAD_L + ((Math.log10(safe) - LOG_MIN) / LOG_SPAN) * PLOT_W;
}

function xToFreq(x: number): number {
  const ratio = Math.max(0, Math.min(1, (x - PAD_L) / PLOT_W));
  const raw = 10 ** (LOG_MIN + ratio * LOG_SPAN);
  return Math.round(Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, raw)));
}

let yDomain = $derived.by(() => {
  if (eqWorkbenchStore.normalizeMode === 'absolute') {
    const center = eqWorkbenchStore.normalizeDb;
    return {
      min: center - 18,
      max: center + 18,
      ref: center,
      ticks: [
        center - 18,
        center - 12,
        center - 6,
        center,
        center + 6,
        center + 12,
        center + 18,
      ],
    };
  }
  return {
    min: -18,
    max: 18,
    ref: 0,
    ticks: [-18, -12, -6, 0, 6, 12, 18],
  };
});

function dbToY(db: number): number {
  const clamped = Math.max(yDomain.min, Math.min(yDomain.max, db));
  const ratio = (yDomain.max - clamped) / (yDomain.max - yDomain.min);
  return PAD_T + ratio * PLOT_H;
}

function yToBandGain(y: number, baselineDb: number): number {
  const ratio = Math.max(0, Math.min(1, (y - PAD_T) / PLOT_H));
  const plotDb = yDomain.max - ratio * (yDomain.max - yDomain.min);
  const rawGain = plotDb - baselineDb;
  const clamped = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, rawGain));
  return Math.round(clamped * 10) / 10;
}

function formatFreqTick(freq: number): string {
  return freq >= 1_000 ? `${freq / 1_000}k` : `${freq}`;
}

function formatReadoutFreq(freq: number): string {
  return freq >= 1_000
    ? `${(freq / 1_000).toFixed(2).replace(/\.?0+$/, '')} kHz`
    : `${Math.round(freq)} Hz`;
}

let compareStash = $derived.by(() => {
  const targetId = eqWorkbenchStore.abActiveStashId ?? eqWorkbenchStore.compareStashId;
  if (!targetId) return null;
  return eqWorkbenchStore.stashes.find((s) => s.id === targetId) ?? null;
});

let evaluated = $derived(
  evaluateWorkbenchCurves({
    bands: eqWorkbenchStore.bands,
    originalFrPoints: eqWorkbenchStore.originalFrPoints,
    targetPoints: eqWorkbenchStore.activeTargetPoints,
    stashBands: compareStash?.bands ?? null,
    selectedBandIndex: eqWorkbenchStore.selectedBandIndex,
    sampleRateHz,
    sampleCount: 196,
    normalizeMode: eqWorkbenchStore.normalizeMode,
    normalizeDb: eqWorkbenchStore.normalizeDb,
    normalizeHz: eqWorkbenchStore.normalizeHz,
  }),
);

function buildPolyline(freqs: readonly number[], values: readonly number[]): string {
  const pts: string[] = [];
  for (let i = 0; i < freqs.length; i++) {
    pts.push(`${freqToX(freqs[i]).toFixed(1)},${dbToY(values[i]).toFixed(1)}`);
  }
  return pts.join(' ');
}

function buildAreaPath(
  freqs: readonly number[],
  values: readonly number[],
  baseValues?: readonly number[],
): string {
  if (freqs.length === 0) return '';
  const top: string[] = [];
  for (let i = 0; i < freqs.length; i++) {
    top.push(`${freqToX(freqs[i]).toFixed(1)},${dbToY(values[i]).toFixed(1)}`);
  }
  if (baseValues && baseValues.length === freqs.length) {
    const bottom: string[] = [];
    for (let i = freqs.length - 1; i >= 0; i--) {
      bottom.push(`${freqToX(freqs[i]).toFixed(1)},${dbToY(baseValues[i]).toFixed(1)}`);
    }
    return `M ${top.join(' L ')} L ${bottom.join(' L ')} Z`;
  }
  const refY = dbToY(yDomain.ref).toFixed(1);
  const firstX = freqToX(freqs[0]).toFixed(1);
  const lastX = freqToX(freqs[freqs.length - 1]).toFixed(1);
  return `M ${firstX},${refY} L ${top.join(' L ')} L ${lastX},${refY} Z`;
}

let equalizedPoints = $derived(buildPolyline(evaluated.freqsHz, evaluated.equalizedDb));
let equalizedArea = $derived(buildAreaPath(evaluated.freqsHz, evaluated.equalizedDb));
let originalPoints = $derived(buildPolyline(evaluated.freqsHz, evaluated.originalDb));
let peqOnlyPoints = $derived(
  buildPolyline(
    evaluated.freqsHz,
    evaluated.peqDb.map((v) => v + yDomain.ref),
  ),
);
let targetPoints = $derived(
  evaluated.targetDb ? buildPolyline(evaluated.freqsHz, evaluated.targetDb) : '',
);
let stashPoints = $derived(
  evaluated.stashEqualizedDb
    ? buildPolyline(evaluated.freqsHz, evaluated.stashEqualizedDb)
    : '',
);

let selectedBandCurve = $derived.by(() => {
  if (!evaluated.selectedBandDb) return null;
  const shifted = evaluated.selectedBandDb.map((v) => v + yDomain.ref);
  return {
    line: buildPolyline(evaluated.freqsHz, shifted),
    area: buildAreaPath(evaluated.freqsHz, shifted),
  };
});

/** 依据频率在采样点数组中线性插值，返回对应原始频响与均衡后频响 dB。 */
function interpolateAtFreq(freqHz: number): {
  origDb: number;
  eqDb: number;
  peqDb: number;
} {
  const freqs = evaluated.freqsHz;
  if (freqs.length === 0) {
    return { origDb: yDomain.ref, eqDb: yDomain.ref, peqDb: 0 };
  }
  const logF = Math.log10(Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freqHz)));
  const ratio = Math.max(0, Math.min(1, (logF - LOG_MIN) / LOG_SPAN));
  const fIdx = ratio * (freqs.length - 1);
  const lo = Math.floor(fIdx);
  const hi = Math.min(freqs.length - 1, lo + 1);
  const t = fIdx - lo;
  const lerp = (arr: readonly number[]) => (arr[lo] ?? 0) * (1 - t) + (arr[hi] ?? 0) * t;
  return {
    origDb: lerp(evaluated.originalDb),
    eqDb: lerp(evaluated.equalizedDb),
    peqDb: lerp(evaluated.peqDb),
  };
}

let bandHandles = $derived(
  eqWorkbenchStore.bands.map((band, index) => {
    const sampled = interpolateAtFreq(band.freq_hz);
    const showEq = eqWorkbenchStore.curveVisibility.equalized;
    const nodeYDb = showEq
      ? sampled.origDb + (band.enabled && band.filter_type !== 'Off' ? band.gain_db : 0)
      : yDomain.ref + (band.enabled && band.filter_type !== 'Off' ? band.gain_db : 0);
    return {
      band,
      index,
      cx: freqToX(band.freq_hz),
      cy: dbToY(nodeYDb),
      baselineDb: showEq ? sampled.origDb : yDomain.ref,
      color: BAND_NODE_COLORS[index % BAND_NODE_COLORS.length],
      selected: index === eqWorkbenchStore.selectedBandIndex,
      active: band.enabled && band.filter_type !== 'Off',
      extended: index >= eqWorkbenchStore.hardwareBandLimit,
    };
  }),
);

function clientToSvgCoords(clientX: number, clientY: number): { x: number; y: number } | null {
  if (!svgEl) return null;
  const rect = svgEl.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return null;
  return {
    x: ((clientX - rect.left) / rect.width) * SVG_W,
    y: ((clientY - rect.top) / rect.height) * SVG_H,
  };
}

function handleSvgPointerMove(event: PointerEvent): void {
  const coords = clientToSvgCoords(event.clientX, event.clientY);
  if (!coords) return;

  if (draggingIndex !== null) {
    const handle = bandHandles[draggingIndex];
    if (handle) {
      const nextFreq = xToFreq(coords.x);
      const nextGain = yToBandGain(coords.y, handle.baselineDb);
      eqWorkbenchStore.updateBand(
        draggingIndex,
        { freq_hz: nextFreq, gain_db: nextGain },
        false,
      );
    }
  }

  if (
    coords.x >= PAD_L &&
    coords.x <= SVG_W - PAD_R &&
    coords.y >= PAD_T &&
    coords.y <= SVG_H - PAD_B
  ) {
    const freqHz = xToFreq(coords.x);
    const sampled = interpolateAtFreq(freqHz);
    hoverPoint = {
      x: coords.x,
      y: dbToY(sampled.eqDb),
      freqHz,
      eqDb: sampled.eqDb,
      peqDb: sampled.peqDb,
    };
  } else if (draggingIndex === null) {
    hoverPoint = null;
  }
}

function handleSvgPointerLeave(): void {
  if (draggingIndex === null) {
    hoverPoint = null;
  }
}

function handleNodePointerDown(index: number, event: PointerEvent): void {
  event.stopPropagation();
  eqWorkbenchStore.selectBand(index);
  eqWorkbenchStore.beginDragHistory();
  draggingIndex = index;
  (event.currentTarget as Element | null)?.setPointerCapture?.(event.pointerId);
}

function handleSvgPointerUp(event: PointerEvent): void {
  if (draggingIndex !== null) {
    draggingIndex = null;
    try {
      (event.currentTarget as Element | null)?.releasePointerCapture?.(event.pointerId);
    } catch {
      // ignore if capture was already released
    }
  }
}

function handleNodeWheel(index: number, event: WheelEvent): void {
  event.preventDefault();
  event.stopPropagation();
  eqWorkbenchStore.selectBand(index);
  const band = eqWorkbenchStore.bands[index];
  if (!band) return;
  const factor = event.deltaY < 0 ? 1.12 : 1 / 1.12;
  const nextQ = Math.max(
    PEQ_LIMITS.Q_MIN,
    Math.min(PEQ_LIMITS.Q_MAX, Math.round(band.q * factor * 100) / 100),
  );
  eqWorkbenchStore.updateBand(index, { q: nextQ }, true);
}

function handleNodeKeyDown(index: number, event: KeyboardEvent): void {
  const band = eqWorkbenchStore.bands[index];
  if (!band) return;
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault();
    eqWorkbenchStore.selectBand(index);
    return;
  }
  const stepGain = event.shiftKey ? 1.0 : 0.2;
  const freqRatio = event.shiftKey ? 1.12 : 1.03;
  if (event.key === 'ArrowUp') {
    event.preventDefault();
    const next = Math.min(PEQ_LIMITS.GAIN_MAX, Math.round((band.gain_db + stepGain) * 10) / 10);
    eqWorkbenchStore.updateBand(index, { gain_db: next }, true);
  } else if (event.key === 'ArrowDown') {
    event.preventDefault();
    const next = Math.max(PEQ_LIMITS.GAIN_MIN, Math.round((band.gain_db - stepGain) * 10) / 10);
    eqWorkbenchStore.updateBand(index, { gain_db: next }, true);
  } else if (event.key === 'ArrowRight') {
    event.preventDefault();
    const next = Math.min(PEQ_LIMITS.FREQ_MAX, Math.max(band.freq_hz + 1, Math.round(band.freq_hz * freqRatio)));
    eqWorkbenchStore.updateBand(index, { freq_hz: next }, true);
  } else if (event.key === 'ArrowLeft') {
    event.preventDefault();
    const next = Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(band.freq_hz - 1, Math.round(band.freq_hz / freqRatio)));
    eqWorkbenchStore.updateBand(index, { freq_hz: next }, true);
  }
}

const ZONE_LAYOUT = ACOUSTIC_ZONES.map((z) => {
  const x1 = freqToX(z.minHz);
  const x2 = freqToX(z.maxHz);
  return { ...z, x1, width: x2 - x1, centerX: (x1 + x2) / 2 };
});

const FREQ_TICK_LAYOUT = FREQ_TICKS.map((freq) => ({
  freq,
  x: freqToX(freq),
  label: formatFreqTick(freq),
}));

let yTickLayout = $derived(
  yDomain.ticks.map((db) => ({
    db,
    y: dbToY(db),
    isRef: db === yDomain.ref,
    label: eqWorkbenchStore.normalizeMode === 'relative' && db > 0 ? `+${db}` : `${db}`,
  })),
);

let isViewingStash = $derived(eqWorkbenchStore.abActiveStashId !== null);
</script>

<div class="relative flex flex-1 flex-col overflow-hidden rounded-xl border border-studio-border/80 bg-studio-bg/92">
  <svg
    bind:this={svgEl}
    data-testid="eq-chart-svg"
    viewBox={`0 0 ${SVG_W} ${SVG_H}`}
    class="block aspect-[840/310] max-h-[420px] min-h-[256px] w-full flex-1 select-none touch-none"
    role="img"
    aria-label={m.eq.curve.svgAriaLabel}
    onpointermove={handleSvgPointerMove}
    onpointerleave={handleSvgPointerLeave}
    onpointerup={handleSvgPointerUp}
    onpointercancel={handleSvgPointerUp}
  >
    <defs>
      <linearGradient id={`${uid}-eq-fill`} x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="var(--eq-curve-equalized)" stop-opacity="0.24" />
        <stop offset="55%" stop-color="var(--eq-curve-equalized)" stop-opacity="0.06" />
        <stop offset="100%" stop-color="var(--eq-curve-equalized)" stop-opacity="0.01" />
      </linearGradient>

      <linearGradient id={`${uid}-band-fill`} x1="0" y1="0" x2="0" y2="1">
        <stop
          offset="0%"
          stop-color={BAND_NODE_COLORS[eqWorkbenchStore.selectedBandIndex % BAND_NODE_COLORS.length]}
          stop-opacity="0.24"
        />
        <stop
          offset="100%"
          stop-color={BAND_NODE_COLORS[eqWorkbenchStore.selectedBandIndex % BAND_NODE_COLORS.length]}
          stop-opacity="0.02"
        />
      </linearGradient>

      <filter id={`${uid}-eq-glow`} x="-6%" y="-18%" width="112%" height="136%">
        <feGaussianBlur stdDeviation="2.4" result="blur" />
        <feMerge>
          <feMergeNode in="blur" />
          <feMergeNode in="SourceGraphic" />
        </feMerge>
      </filter>

      <clipPath id={`${uid}-plot-clip`}>
        <rect x={PAD_L} y={PAD_T} width={PLOT_W} height={PLOT_H} />
      </clipPath>
    </defs>

    <!-- 顶部可点击语义频段分区标尺 -->
    {#each ZONE_LAYOUT as zone (zone.key)}
      <g
        role="button"
        tabindex="0"
        onclick={() => (activeZoneKey = activeZoneKey === zone.key ? null : zone.key)}
        onkeydown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            activeZoneKey = activeZoneKey === zone.key ? null : zone.key;
          }
        }}
        class="cursor-pointer outline-none"
      >
        {#if activeZoneKey === zone.key}
          <rect
            x={zone.x1}
            y={PAD_T}
            width={zone.width}
            height={PLOT_H}
            fill="var(--color-accent-cyan)"
            fill-opacity="0.07"
          />
        {/if}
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

    <!-- 绘图区背景边框 -->
    <rect
      x={PAD_L}
      y={PAD_T}
      width={PLOT_W}
      height={PLOT_H}
      fill="none"
      stroke="var(--color-studio-border-soft)"
      stroke-width="1"
    />

    <!-- 水平 dB 网格 -->
    {#each yTickLayout as tick (tick.db)}
      <line
        x1={PAD_L}
        y1={tick.y}
        x2={SVG_W - PAD_R}
        y2={tick.y}
        stroke={tick.isRef ? 'var(--color-studio-border)' : 'var(--color-studio-border-soft)'}
        stroke-width={tick.isRef ? 1.25 : 0.9}
        stroke-dasharray={tick.isRef ? undefined : '3 4'}
      />
      <text
        x={PAD_L - 7}
        y={tick.y + 3.8}
        text-anchor="end"
        fill={tick.isRef ? 'var(--color-studio-ink)' : 'var(--color-studio-muted)'}
        font-size="11"
        font-weight={tick.isRef ? '600' : '500'}
        font-family="var(--font-mono)"
      >
        {tick.label}
      </text>
    {/each}

    <!-- 纵向对数频率网格 -->
    {#each FREQ_TICK_LAYOUT as tick (tick.freq)}
      <line
        x1={tick.x}
        y1={PAD_T}
        x2={tick.x}
        y2={SVG_H - PAD_B}
        stroke="var(--color-studio-border-soft)"
        stroke-width="0.9"
      />
      <text
        x={tick.x}
        y={SVG_H - 5}
        text-anchor="middle"
        fill="var(--color-studio-muted)"
        font-size="11"
        font-weight="500"
        font-family="var(--font-mono)"
      >
        {tick.label}
      </text>
    {/each}

    <!-- 曲线裁剪组 -->
    <g clip-path={`url(#${uid}-plot-clip)`}>
      <!-- 1. 选中频段单段响应包络 -->
      {#if eqWorkbenchStore.curveVisibility.selectedBand && selectedBandCurve}
        <path d={selectedBandCurve.area} fill={`url(#${uid}-band-fill)`} />
        <polyline
          points={selectedBandCurve.line}
          fill="none"
          stroke={BAND_NODE_COLORS[eqWorkbenchStore.selectedBandIndex % BAND_NODE_COLORS.length]}
          stroke-opacity="0.55"
          stroke-width="1.25"
          stroke-dasharray="4 3"
        />
      {/if}

      <!-- 2. 目标参考曲线 -->
      {#if eqWorkbenchStore.curveVisibility.target && targetPoints}
        <polyline
          points={targetPoints}
          fill="none"
          stroke="var(--eq-curve-target)"
          stroke-opacity="0.82"
          stroke-width="1.6"
          stroke-dasharray="6 4"
        />
      {/if}

      <!-- 3. 原始频响曲线（高对比琥珀橙，与图例及左侧面板 100% 同源） -->
      {#if eqWorkbenchStore.curveVisibility.original && originalPoints}
        <polyline
          points={originalPoints}
          fill="none"
          stroke="var(--eq-curve-original)"
          stroke-opacity="0.88"
          stroke-width="1.8"
          stroke-linejoin="round"
        />
      {/if}

      <!-- 4. 仅均衡增量曲线 -->
      {#if eqWorkbenchStore.curveVisibility.peqOnly && peqOnlyPoints}
        <polyline
          points={peqOnlyPoints}
          fill="none"
          stroke="var(--eq-curve-peq)"
          stroke-opacity="0.82"
          stroke-width="1.4"
          stroke-dasharray="2 3"
        />
      {/if}

      <!-- 5. 暂存 A/B 对比曲线 -->
      {#if eqWorkbenchStore.curveVisibility.stash && stashPoints}
        <polyline
          points={stashPoints}
          fill="none"
          stroke="var(--eq-curve-stash)"
          stroke-opacity={isViewingStash ? 0.96 : 0.76}
          stroke-width={isViewingStash ? 2.4 : 1.75}
          stroke-dasharray={isViewingStash ? undefined : '5 4'}
          stroke-linejoin="round"
        />
      {/if}

      <!-- 6. 均衡化主曲线 + 柔和发光 + 轻盈渐变填充 -->
      {#if eqWorkbenchStore.curveVisibility.equalized && equalizedPoints}
        <path d={equalizedArea} fill={`url(#${uid}-eq-fill)`} opacity={isViewingStash ? 0.35 : 1} />
        <polyline
          points={equalizedPoints}
          fill="none"
          stroke="var(--eq-curve-equalized)"
          stroke-opacity={isViewingStash ? 0.42 : 1}
          stroke-width={isViewingStash ? 1.6 : 2.45}
          stroke-linejoin="round"
          stroke-linecap="round"
          filter={isViewingStash ? undefined : `url(#${uid}-eq-glow)`}
        />
      {/if}
    </g>

    <!-- 悬浮十字准星 -->
    {#if hoverPoint}
      <g class="pointer-events-none">
        <line
          x1={hoverPoint.x}
          y1={PAD_T}
          x2={hoverPoint.x}
          y2={SVG_H - PAD_B}
          stroke="var(--color-studio-muted)"
          stroke-opacity="0.38"
          stroke-width="1"
          stroke-dasharray="2 3"
        />
        <line
          x1={PAD_L}
          y1={hoverPoint.y}
          x2={SVG_W - PAD_R}
          y2={hoverPoint.y}
          stroke="var(--color-studio-muted)"
          stroke-opacity="0.32"
          stroke-width="1"
          stroke-dasharray="2 3"
        />
        <circle
          cx={hoverPoint.x}
          cy={hoverPoint.y}
          r="3.5"
          fill="var(--color-accent-cyan)"
          stroke="var(--color-studio-bg)"
          stroke-width="1.5"
        />
      </g>
    {/if}

    <!-- 可拖拽频段控制节点 -->
    {#each bandHandles as pt (pt.band.id)}
      <g
        role="button"
        tabindex="0"
        aria-label={m.eq.curve.selectBandAriaLabel(pt.index + 1, pt.band.freq_hz)}
        onpointerdown={(e) => handleNodePointerDown(pt.index, e)}
        ondblclick={(e) => {
          e.stopPropagation();
          eqWorkbenchStore.toggleBandEnabled(pt.index);
        }}
        onwheel={(e) => handleNodeWheel(pt.index, e)}
        onkeydown={(e) => handleNodeKeyDown(pt.index, e)}
        class="eq-chart-node cursor-grab outline-none active:cursor-grabbing"
      >
        {#if pt.selected || draggingIndex === pt.index}
          <circle
            cx={pt.cx}
            cy={pt.cy}
            r={draggingIndex === pt.index ? 15 : 12.5}
            fill={pt.color}
            fill-opacity={draggingIndex === pt.index ? 0.24 : 0.16}
            stroke={pt.color}
            stroke-opacity="0.55"
            stroke-width="1"
          />
        {/if}

        <circle
          cx={pt.cx}
          cy={pt.cy}
          r={pt.selected ? 7.5 : 6.2}
          fill={pt.active ? pt.color : 'var(--color-studio-panel)'}
          stroke={pt.active ? 'var(--color-studio-bg)' : 'var(--color-studio-disabled)'}
          stroke-width={pt.active ? 2 : 1.5}
          stroke-dasharray={pt.extended ? '2 1.5' : undefined}
        />

        <text
          x={pt.cx}
          y={pt.cy + 3.1}
          text-anchor="middle"
          fill={pt.active ? 'var(--color-studio-on-accent)' : 'var(--color-studio-disabled)'}
          font-size="8.5"
          font-weight="700"
          font-family="var(--font-mono)"
          class="pointer-events-none"
        >
          {pt.index + 1}
        </text>
      </g>
    {/each}
  </svg>

  <!-- 右上角悬浮十字准星读数胶囊 -->
  {#if hoverPoint}
    <div
      class="pointer-events-none absolute top-9 right-3 flex items-center gap-2 rounded-lg border border-studio-border bg-studio-surface/92 px-2.5 py-1 font-mono text-[10.5px] text-studio-ink shadow-sm tabular-nums"
    >
      <span class="text-studio-muted">{formatReadoutFreq(hoverPoint.freqHz)}</span>
      <span class="text-accent-cyan">
        {hoverPoint.eqDb.toFixed(1)} dB
      </span>
      <span class="text-studio-subtle">
        ({hoverPoint.peqDb >= 0 ? '+' : ''}{hoverPoint.peqDb.toFixed(1)})
      </span>
    </div>
  {/if}

  <!-- 左下角精致图例控制浮卡（与 SVG 曲线共享同一 --eq-curve-* 语义变量） -->
  <div
    class="absolute bottom-6 left-13 hidden flex-wrap items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-surface/92 px-2 py-1 text-[10.5px] shadow-sm sm:flex"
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
</div>

/**
 * PEQ 频响图表几何投影、对数坐标换算与 GPU 硬件加速 Canvas2D 曲线渲染器。
 *
 * 与顶层轻量 `<svg viewBox="0 0 840 310">` 交互命中层共享同一套 `xMidYMid meet` 视口变换，
 * 在单次 rAF 合帧内绘制网格、0 dBFS 余量参考线、多条对比曲线与双描边柔和光晕（零 `feGaussianBlur`）。
 */

import { BAND_NODE_COLORS, PEQ_LIMITS } from './constants';
import { parseCssColorToRgb01 } from './liquid-glass-gl';
import type { EvaluatedWorkbenchCurves, HeadroomAnalysis } from './peq-math';
import type { FilterType, WorkspacePeqBand } from './types';

export const FILTER_ICON_PATHS: Readonly<Record<FilterType, string>> = {
  Peaking: 'M 1 10 C 4 10 5 3 8 3 C 11 3 12 10 15 10',
  LowShelf: 'M 1 4 L 5 4 C 7 4 9 10 11 10 L 15 10',
  HighShelf: 'M 1 10 L 5 10 C 7 10 9 4 11 4 L 15 4',
  LowPass: 'M 1 4 L 7 4 C 10 4 12 7 15 12',
  HighPass: 'M 1 12 C 4 7 6 4 9 4 L 15 4',
  Off: 'M 1 7.5 L 15 7.5',
};

export type YRangeOption = '6' | '12' | '18' | '24';

export type ZoneKey = 'subBass' | 'bass' | 'lowMid' | 'mid' | 'upperMid' | 'treble' | 'air';

export const Y_RANGE_ITEMS: ReadonlyArray<{ id: YRangeOption }> = [
  { id: '6' },
  { id: '12' },
  { id: '18' },
  { id: '24' },
];

export const Y_RANGE_TICKS: Readonly<Record<YRangeOption, readonly number[]>> = {
  '6': [-6, -4, -2, 0, 2, 4, 6],
  '12': [-12, -8, -4, 0, 4, 8, 12],
  '18': [-18, -12, -6, 0, 6, 12, 18],
  '24': [-24, -16, -8, 0, 8, 16, 24],
};

export const CHART_W = 840;
export const CHART_H = 310;
export const PAD_L = 54;
export const PAD_R = 20;
export const PAD_T = 28;
export const PAD_B = 28;
export const PLOT_W = CHART_W - PAD_L - PAD_R;
export const PLOT_H = CHART_H - PAD_T - PAD_B;
export const CHART_CURVE_SAMPLE_COUNT = 196;

const LOG_MIN = Math.log10(PEQ_LIMITS.FREQ_MIN);
const LOG_MAX = Math.log10(PEQ_LIMITS.FREQ_MAX);
const LOG_SPAN = LOG_MAX - LOG_MIN;

export const FREQ_TICKS = [20, 50, 100, 200, 500, 1_000, 2_000, 5_000, 10_000, 20_000] as const;

export const ACOUSTIC_ZONES: ReadonlyArray<{ key: ZoneKey; minHz: number; maxHz: number }> = [
  { key: 'subBass', minHz: 20, maxHz: 60 },
  { key: 'bass', minHz: 60, maxHz: 250 },
  { key: 'lowMid', minHz: 250, maxHz: 500 },
  { key: 'mid', minHz: 500, maxHz: 2_000 },
  { key: 'upperMid', minHz: 2_000, maxHz: 4_000 },
  { key: 'treble', minHz: 4_000, maxHz: 8_000 },
  { key: 'air', minHz: 8_000, maxHz: 20_000 },
];

export interface ChartYDomain {
  min: number;
  max: number;
  ref: number;
  ticks: number[];
}

export interface ChartViewportTransform {
  scale: number;
  offsetX: number;
  offsetY: number;
}

export interface ChartRectLike {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface HoverChartPoint {
  x: number;
  y: number;
  freqHz: number;
  eqDb: number;
  peqDb: number;
}

export interface BandHandlePoint {
  band: WorkspacePeqBand;
  index: number;
  cx: number;
  cy: number;
  color: string;
  selected: boolean;
  active: boolean;
  extended: boolean;
  twoDigit: boolean;
  paintOrder: number;
}

export interface ClippingPeakMarker {
  cx: number;
  cy: number;
  labelX: number;
  labelY: number;
  labelAnchor: 'start' | 'end';
  peakText: string;
}

export interface EqChartCanvasTheme {
  bg: string;
  border: string;
  borderSoft: string;
  ink: string;
  muted: string;
  accentCyan: string;
  accentRose: string;
  curveOriginal: string;
  curveEqualized: string;
  curvePeq: string;
  curveTarget: string;
  curveStash: string;
  fontMono: string;
}

export interface EqChartRenderState {
  evaluated: EvaluatedWorkbenchCurves;
  yDomain: ChartYDomain;
  normalizeMode: 'absolute' | 'relative';
  activeZoneKey: ZoneKey | null;
  selectedBandColor: string;
  curveVisibility: {
    original: boolean;
    equalized: boolean;
    peqOnly: boolean;
    target: boolean;
    stash: boolean;
    selectedBand: boolean;
  };
  isGlobalBypass: boolean;
  isDeviceCompare: boolean;
  isViewingStash: boolean;
  isEffectiveClipping: boolean;
  clippingLine: { y: number; db: number } | null;
  clippingPeakMarker: ClippingPeakMarker | null;
  hoverPoint: HoverChartPoint | null;
}

export const DEFAULT_CHART_THEME: EqChartCanvasTheme = {
  bg: '#14161c',
  border: '#343947',
  borderSoft: '#252936',
  ink: '#f3f5fa',
  muted: '#9ca3af',
  accentCyan: '#38b6ff',
  accentRose: '#f472a3',
  curveOriginal: '#f4aa3b',
  curveEqualized: '#38b6ff',
  curvePeq: '#9ca3af',
  curveTarget: '#34d399',
  curveStash: '#c084fc',
  fontMono: 'ui-monospace, SFMono-Regular, Menlo, monospace',
};

export function freqToX(freq: number): number {
  const safe = Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freq));
  return PAD_L + ((Math.log10(safe) - LOG_MIN) / LOG_SPAN) * PLOT_W;
}

export function xToFreq(x: number): number {
  const ratio = Math.max(0, Math.min(1, (x - PAD_L) / PLOT_W));
  const raw = 10 ** (LOG_MIN + ratio * LOG_SPAN);
  return Math.round(Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, raw)));
}

export function computeYDomain(
  yRangeSpan: YRangeOption,
  normalizeMode: 'absolute' | 'relative',
  normalizeDb: number,
): ChartYDomain {
  const span = Number(yRangeSpan);
  const offsets = Y_RANGE_TICKS[yRangeSpan];
  if (normalizeMode === 'absolute') {
    return {
      min: normalizeDb - span,
      max: normalizeDb + span,
      ref: normalizeDb,
      ticks: offsets.map((offset) => normalizeDb + offset),
    };
  }
  return {
    min: -span,
    max: span,
    ref: 0,
    ticks: [...offsets],
  };
}

export function dbToY(db: number, yDomain: ChartYDomain): number {
  const clamped = Math.max(yDomain.min, Math.min(yDomain.max, db));
  const ratio = (yDomain.max - clamped) / (yDomain.max - yDomain.min);
  return PAD_T + ratio * PLOT_H;
}

export function yToPlotDb(y: number, yDomain: ChartYDomain): number {
  const ratio = Math.max(0, Math.min(1, (y - PAD_T) / PLOT_H));
  return yDomain.max - ratio * (yDomain.max - yDomain.min);
}

export function formatFreqTick(freq: number): string {
  return freq >= 1_000 ? `${freq / 1_000}k` : `${freq}`;
}

export function formatReadoutFreq(freq: number): string {
  return freq >= 1_000
    ? `${(freq / 1_000).toFixed(2).replace(/\.?0+$/, '')} kHz`
    : `${Math.round(freq)} Hz`;
}

export const ZONE_LAYOUT = ACOUSTIC_ZONES.map((z) => {
  const x1 = freqToX(z.minHz);
  const x2 = freqToX(z.maxHz);
  return { ...z, x1, width: x2 - x1, centerX: (x1 + x2) / 2 };
});

export const FREQ_TICK_LAYOUT = FREQ_TICKS.map((freq) => ({
  freq,
  x: freqToX(freq),
  label: formatFreqTick(freq),
}));

/** 计算与 `<svg viewBox="0 0 840 310" preserveAspectRatio="xMidYMid meet">` 像素级对齐的视口变换。 */
export function computeViewportTransform(cssW: number, cssH: number): ChartViewportTransform {
  if (cssW <= 0 || cssH <= 0) {
    return { scale: 1, offsetX: 0, offsetY: 0 };
  }
  const scale = Math.min(cssW / CHART_W, cssH / CHART_H);
  return {
    scale,
    offsetX: (cssW - CHART_W * scale) * 0.5,
    offsetY: (cssH - CHART_H * scale) * 0.5,
  };
}

/** 结合缓存 `DOMRect` 将浏览器客户端坐标无 DOM 读取地映射至 `840×310` 图表坐标系。 */
export function clientToChartCoords(
  clientX: number,
  clientY: number,
  rect: ChartRectLike | null,
): { x: number; y: number } | null {
  if (!rect || rect.width <= 0 || rect.height <= 0) return null;
  const vp = computeViewportTransform(rect.width, rect.height);
  if (vp.scale <= 0) return null;
  return {
    x: (clientX - rect.left - vp.offsetX) / vp.scale,
    y: (clientY - rect.top - vp.offsetY) / vp.scale,
  };
}

/** 将图表坐标系中的节点坐标投影至屏幕客户端像素坐标（供触控最近邻择优使用）。 */
export function chartToClientCoords(
  chartX: number,
  chartY: number,
  rect: ChartRectLike,
): { x: number; y: number } {
  const vp = computeViewportTransform(rect.width, rect.height);
  return {
    x: rect.left + vp.offsetX + chartX * vp.scale,
    y: rect.top + vp.offsetY + chartY * vp.scale,
  };
}

/** 依据频率在已求值采样点数组中对数线性插值，返回原始频响、均衡后频响与纯 PEQ 增量 dB。 */
export function interpolateSampledCurves(
  evaluated: EvaluatedWorkbenchCurves,
  freqHz: number,
  yDomain: ChartYDomain,
): { origDb: number; eqDb: number; peqDb: number } {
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

function colorWithAlpha(cssColor: string, alpha: number): string {
  const rgb = parseCssColorToRgb01(cssColor);
  const r = Math.round(rgb[0] * 255);
  const g = Math.round(rgb[1] * 255);
  const b = Math.round(rgb[2] * 255);
  return `rgba(${r}, ${g}, ${b}, ${Math.max(0, Math.min(1, alpha))})`;
}

export interface TouchHudState {
  index: number;
  band: WorkspacePeqBand;
  color: string;
  leftPercent: number;
  topPercent: number;
  flipBelow: boolean;
  pinching: boolean;
}

/** 计算当前削波峰值警示标点的图表坐标与文本锚点。 */
export function computeClippingPeakMarker(
  isEffectiveClipping: boolean,
  headroom: HeadroomAnalysis,
  evaluated: EvaluatedWorkbenchCurves,
  yDomain: ChartYDomain,
  showEqualized: boolean,
): ClippingPeakMarker | null {
  if (!isEffectiveClipping) return null;
  const sampled = interpolateSampledCurves(evaluated, headroom.peakFreqHz, yDomain);
  const markerDb = showEqualized ? sampled.eqDb : yDomain.ref + headroom.peakBoostDb;
  const cx = freqToX(headroom.peakFreqHz);
  const cy = dbToY(markerDb, yDomain);
  const labelAnchor = cx > CHART_W - 110 ? 'end' : 'start';
  return {
    cx,
    cy,
    labelX: labelAnchor === 'end' ? cx - 10 : cx + 10,
    labelY: Math.max(PAD_T + 14, cy - 8),
    labelAnchor,
    peakText: `+${headroom.netPeakDb.toFixed(1)} dB`,
  };
}

/** 计算全部频段控制节点在图表上的坐标、配色与绘制层级排序。 */
export function buildBandHandles(params: {
  bands: readonly WorkspacePeqBand[];
  evaluated: EvaluatedWorkbenchCurves;
  yDomain: ChartYDomain;
  showEqualized: boolean;
  selectedBandIndex: number;
  hoveredBandIndex: number | null;
  draggingIndex: number | null;
  isGlobalBypass: boolean;
  hardwareBandLimit: number;
}): BandHandlePoint[] {
  const raw = params.bands.map((band, index) => {
    const sampled = interpolateSampledCurves(params.evaluated, band.freq_hz, params.yDomain);
    const nodeYDb = params.showEqualized ? sampled.eqDb : params.yDomain.ref + sampled.peqDb;
    const selected = index === params.selectedBandIndex;
    const hovered = index === params.hoveredBandIndex;
    const dragging = index === params.draggingIndex;
    const active = !params.isGlobalBypass && band.enabled && band.filter_type !== 'Off';
    const paintOrder = dragging ? 4 : selected ? 3 : hovered ? 2 : active ? 1 : 0;
    return {
      band,
      index,
      cx: freqToX(band.freq_hz),
      cy: dbToY(nodeYDb, params.yDomain),
      color: BAND_NODE_COLORS[index % BAND_NODE_COLORS.length],
      selected,
      active,
      extended: index >= params.hardwareBandLimit,
      twoDigit: index + 1 >= 10,
      paintOrder,
    };
  });
  return raw.sort((a, b) => a.paintOrder - b.paintOrder || a.index - b.index);
}

/** 计算触控拖拽或双指捏合调 Q 时的防遮挡悬浮 HUD 百分比定位。 */
export function buildTouchHudState(params: {
  pinchingBandIndex: number | null;
  draggingIndex: number | null;
  isTouchDrag: boolean;
  bandHandles: readonly BandHandlePoint[];
  bands: readonly WorkspacePeqBand[];
}): TouchHudState | null {
  const idx = params.pinchingBandIndex ?? (params.isTouchDrag ? params.draggingIndex : null);
  if (idx === null) return null;
  const handle = params.bandHandles.find((h) => h.index === idx);
  const band = params.bands[idx];
  if (!handle || !band) return null;
  const leftPercent = Math.max(12, Math.min(88, (handle.cx / CHART_W) * 100));
  const topPercent = Math.max(6, Math.min(92, (handle.cy / CHART_H) * 100));
  return {
    index: idx,
    band,
    color: handle.color,
    leftPercent,
    topPercent,
    flipBelow: topPercent < 28,
    pinching: params.pinchingBandIndex !== null,
  };
}

/** 一次性读取当前主题语义变量供 Canvas2D 缓存复用（仅挂载与换肤时调用，渲染期 0 DOM 读取）。 */
export function resolveEqChartCanvasTheme(element: Element | null): EqChartCanvasTheme {
  if (typeof document === 'undefined' || typeof getComputedStyle !== 'function') {
    return { ...DEFAULT_CHART_THEME };
  }
  const rootStyle = getComputedStyle(element ?? document.documentElement);
  const docStyle = getComputedStyle(document.documentElement);
  const readVar = (name: string, fallback: string): string =>
    rootStyle.getPropertyValue(name).trim() || docStyle.getPropertyValue(name).trim() || fallback;

  const accentCyan = readVar('--color-accent-cyan', DEFAULT_CHART_THEME.accentCyan);
  const accentEmerald = readVar('--color-accent-emerald', DEFAULT_CHART_THEME.curveTarget);
  const accentRose = readVar('--color-accent-rose', DEFAULT_CHART_THEME.accentRose);
  const muted = readVar('--color-studio-muted', DEFAULT_CHART_THEME.muted);

  const resolveNested = (raw: string, fallback: string): string => {
    const varMatch = raw.match(/^var\(\s*(--[a-zA-Z0-9_-]+)\s*\)$/);
    if (varMatch) {
      return readVar(varMatch[1], fallback);
    }
    return raw || fallback;
  };

  return {
    bg: readVar('--color-studio-bg', DEFAULT_CHART_THEME.bg),
    border: readVar('--color-studio-border', DEFAULT_CHART_THEME.border),
    borderSoft: readVar('--color-studio-border-soft', DEFAULT_CHART_THEME.borderSoft),
    ink: readVar('--color-studio-ink', DEFAULT_CHART_THEME.ink),
    muted,
    accentCyan,
    accentRose,
    curveOriginal: resolveNested(
      readVar('--eq-curve-original', DEFAULT_CHART_THEME.curveOriginal),
      DEFAULT_CHART_THEME.curveOriginal,
    ),
    curveEqualized: resolveNested(readVar('--eq-curve-equalized', accentCyan), accentCyan),
    curvePeq: resolveNested(readVar('--eq-curve-peq', muted), muted),
    curveTarget: resolveNested(readVar('--eq-curve-target', accentEmerald), accentEmerald),
    curveStash: resolveNested(
      readVar('--eq-curve-stash', DEFAULT_CHART_THEME.curveStash),
      DEFAULT_CHART_THEME.curveStash,
    ),
    fontMono: readVar('--font-mono', DEFAULT_CHART_THEME.fontMono),
  };
}

function strokeCurve(
  ctx: CanvasRenderingContext2D,
  freqs: readonly number[],
  values: readonly number[],
  yDomain: ChartYDomain,
  yOffset = 0,
): void {
  if (freqs.length === 0) return;
  ctx.beginPath();
  for (let i = 0; i < freqs.length; i++) {
    const x = freqToX(freqs[i]);
    const y = dbToY(values[i] + yOffset, yDomain);
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.stroke();
}

function fillCurveAreaToRef(
  ctx: CanvasRenderingContext2D,
  freqs: readonly number[],
  values: readonly number[],
  yDomain: ChartYDomain,
  fillStyle: CanvasGradient | string,
  alpha: number,
  yOffset = 0,
): void {
  if (freqs.length === 0) return;
  const refY = dbToY(yDomain.ref, yDomain);
  const firstX = freqToX(freqs[0]);
  const lastX = freqToX(freqs[freqs.length - 1]);

  ctx.save();
  ctx.globalAlpha = alpha;
  ctx.fillStyle = fillStyle;
  ctx.beginPath();
  ctx.moveTo(firstX, refY);
  for (let i = 0; i < freqs.length; i++) {
    ctx.lineTo(freqToX(freqs[i]), dbToY(values[i] + yOffset, yDomain));
  }
  ctx.lineTo(lastX, refY);
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}

/**
 * 单次合帧 GPU Canvas2D 频响渲染管线（零 SVG polyline diff、零 feGaussianBlur CPU 卷积）。
 */
export function renderEqChartCanvas(
  ctx: CanvasRenderingContext2D,
  cssW: number,
  cssH: number,
  dpr: number,
  state: EqChartRenderState,
  theme: EqChartCanvasTheme,
): void {
  if (cssW <= 0 || cssH <= 0) return;
  const safeDpr = Math.max(1, Math.min(3, dpr || 1));
  const vp = computeViewportTransform(cssW, cssH);

  ctx.save();
  ctx.setTransform(safeDpr, 0, 0, safeDpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);
  ctx.setTransform(
    safeDpr * vp.scale,
    0,
    0,
    safeDpr * vp.scale,
    safeDpr * vp.offsetX,
    safeDpr * vp.offsetY,
  );

  // 1. 激活频段分区垂直高光背景
  if (state.activeZoneKey) {
    const activeZone = ZONE_LAYOUT.find((z) => z.key === state.activeZoneKey);
    if (activeZone) {
      ctx.save();
      ctx.fillStyle = theme.accentCyan;
      ctx.globalAlpha = 0.07;
      ctx.fillRect(activeZone.x1, PAD_T, activeZone.width, PLOT_H);
      ctx.restore();
    }
  }

  // 2. 绘图区外框
  ctx.strokeStyle = theme.borderSoft;
  ctx.lineWidth = 1;
  ctx.setLineDash([]);
  ctx.strokeRect(PAD_L, PAD_T, PLOT_W, PLOT_H);

  // 3. 水平 dB 网格与刻度文字
  ctx.textBaseline = 'middle';
  for (const db of state.yDomain.ticks) {
    const y = dbToY(db, state.yDomain);
    const isRef = db === state.yDomain.ref;
    ctx.save();
    ctx.strokeStyle = isRef ? theme.border : theme.borderSoft;
    ctx.lineWidth = isRef ? 1.25 : 0.9;
    ctx.setLineDash(isRef ? [] : [3, 4]);
    ctx.beginPath();
    ctx.moveTo(PAD_L, y);
    ctx.lineTo(CHART_W - PAD_R, y);
    ctx.stroke();

    ctx.fillStyle = isRef ? theme.ink : theme.muted;
    ctx.font = `${isRef ? '600' : '500'} 11px ${theme.fontMono}`;
    ctx.textAlign = 'end';
    const label = state.normalizeMode === 'relative' && db > 0 ? `+${db}` : `${db}`;
    ctx.fillText(label, PAD_L - 12, y);
    ctx.restore();
  }

  // 4. 纵向对数频率网格与刻度文字
  for (const tick of FREQ_TICK_LAYOUT) {
    ctx.save();
    ctx.strokeStyle = theme.borderSoft;
    ctx.lineWidth = 0.9;
    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.moveTo(tick.x, PAD_T);
    ctx.lineTo(tick.x, CHART_H - PAD_B);
    ctx.stroke();

    ctx.fillStyle = theme.muted;
    ctx.font = `500 11px ${theme.fontMono}`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'alphabetic';
    ctx.fillText(tick.label, tick.x, CHART_H - 6);
    ctx.restore();
  }

  // 5. 曲线裁剪区绘制
  ctx.save();
  ctx.beginPath();
  ctx.rect(PAD_L, PAD_T, PLOT_W, PLOT_H);
  ctx.clip();

  const { evaluated, yDomain, curveVisibility } = state;
  const freqs = evaluated.freqsHz;

  // 5a. 0 dBFS 数字削波参考线
  if (state.clippingLine) {
    ctx.save();
    ctx.strokeStyle = theme.accentRose;
    ctx.globalAlpha = state.isEffectiveClipping ? 0.88 : 0.42;
    ctx.lineWidth = state.isEffectiveClipping ? 1.5 : 1.05;
    ctx.setLineDash([5, 3]);
    ctx.beginPath();
    ctx.moveTo(PAD_L, state.clippingLine.y);
    ctx.lineTo(CHART_W - PAD_R, state.clippingLine.y);
    ctx.stroke();

    ctx.fillStyle = theme.accentRose;
    ctx.globalAlpha = state.isEffectiveClipping ? 0.95 : 0.68;
    ctx.font = `600 9.5px ${theme.fontMono}`;
    ctx.textAlign = 'end';
    ctx.textBaseline = 'alphabetic';
    ctx.fillText('0 dBFS', CHART_W - PAD_R - 4, Math.max(PAD_T + 11, state.clippingLine.y - 4));
    ctx.restore();
  }

  // 5b. 选中频段单段响应包络
  if (curveVisibility.selectedBand && evaluated.selectedBandDb) {
    const bandGrad = ctx.createLinearGradient(0, PAD_T, 0, PAD_T + PLOT_H);
    bandGrad.addColorStop(0, colorWithAlpha(state.selectedBandColor, 0.24));
    bandGrad.addColorStop(1, colorWithAlpha(state.selectedBandColor, 0.02));
    fillCurveAreaToRef(ctx, freqs, evaluated.selectedBandDb, yDomain, bandGrad, 1, yDomain.ref);

    ctx.save();
    ctx.strokeStyle = state.selectedBandColor;
    ctx.globalAlpha = 0.55;
    ctx.lineWidth = 1.25;
    ctx.setLineDash([4, 3]);
    strokeCurve(ctx, freqs, evaluated.selectedBandDb, yDomain, yDomain.ref);
    ctx.restore();
  }

  // 5c. 目标参考曲线
  if (curveVisibility.target && evaluated.targetDb) {
    ctx.save();
    ctx.strokeStyle = theme.curveTarget;
    ctx.globalAlpha = 0.82;
    ctx.lineWidth = 1.6;
    ctx.setLineDash([6, 4]);
    strokeCurve(ctx, freqs, evaluated.targetDb, yDomain);
    ctx.restore();
  }

  // 5d. 原始频响曲线
  if (curveVisibility.original && evaluated.originalDb.length > 0) {
    ctx.save();
    ctx.strokeStyle = theme.curveOriginal;
    ctx.globalAlpha = 0.88;
    ctx.lineWidth = 1.8;
    ctx.lineJoin = 'round';
    ctx.setLineDash([]);
    strokeCurve(ctx, freqs, evaluated.originalDb, yDomain);
    ctx.restore();
  }

  // 5e. 仅均衡增量曲线
  if (curveVisibility.peqOnly && evaluated.peqDb.length > 0) {
    ctx.save();
    ctx.strokeStyle = theme.curvePeq;
    ctx.globalAlpha = 0.82;
    ctx.lineWidth = 1.4;
    ctx.setLineDash([2, 3]);
    strokeCurve(ctx, freqs, evaluated.peqDb, yDomain, yDomain.ref);
    ctx.restore();
  }

  // 5f. 暂存或草稿 A/B 对比曲线
  if ((curveVisibility.stash || state.isDeviceCompare) && evaluated.stashEqualizedDb) {
    ctx.save();
    ctx.strokeStyle = theme.curveStash;
    ctx.globalAlpha = state.isViewingStash ? 0.96 : 0.72;
    ctx.lineWidth = state.isViewingStash ? 2.4 : 1.7;
    ctx.lineJoin = 'round';
    ctx.setLineDash(state.isViewingStash ? [] : [5, 4]);
    strokeCurve(ctx, freqs, evaluated.stashEqualizedDb, yDomain);
    ctx.restore();
  }

  // 5g. 均衡化主曲线 + 轻盈渐变填充 + 双描边半透明柔和光晕（零 feGaussianBlur）
  if (curveVisibility.equalized && evaluated.equalizedDb.length > 0) {
    const mainColor = state.isEffectiveClipping ? theme.accentRose : theme.curveEqualized;
    const eqGrad = ctx.createLinearGradient(0, PAD_T, 0, PAD_T + PLOT_H);
    eqGrad.addColorStop(0, colorWithAlpha(theme.curveEqualized, 0.24));
    eqGrad.addColorStop(0.55, colorWithAlpha(theme.curveEqualized, 0.06));
    eqGrad.addColorStop(1, colorWithAlpha(theme.curveEqualized, 0.01));
    const areaAlpha = state.isGlobalBypass ? 0.14 : state.isViewingStash ? 0.35 : 1;
    fillCurveAreaToRef(ctx, freqs, evaluated.equalizedDb, yDomain, eqGrad, areaAlpha);

    if (!state.isViewingStash && !state.isGlobalBypass) {
      ctx.save();
      ctx.strokeStyle = mainColor;
      ctx.globalAlpha = 0.14;
      ctx.lineWidth = 7.0;
      ctx.lineJoin = 'round';
      ctx.lineCap = 'round';
      ctx.setLineDash([]);
      strokeCurve(ctx, freqs, evaluated.equalizedDb, yDomain);

      ctx.globalAlpha = 0.22;
      ctx.lineWidth = 4.2;
      strokeCurve(ctx, freqs, evaluated.equalizedDb, yDomain);
      ctx.restore();
    }

    ctx.save();
    ctx.strokeStyle = mainColor;
    ctx.globalAlpha = state.isGlobalBypass ? 0.55 : state.isViewingStash ? 0.42 : 1;
    ctx.lineWidth = state.isViewingStash ? 1.6 : 2.45;
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    ctx.setLineDash(state.isGlobalBypass ? [6, 4] : []);
    strokeCurve(ctx, freqs, evaluated.equalizedDb, yDomain);
    ctx.restore();
  }

  // 5h. 峰值超标红点警示标点
  if (state.clippingPeakMarker) {
    const marker = state.clippingPeakMarker;
    ctx.save();
    ctx.beginPath();
    ctx.arc(marker.cx, marker.cy, 9, 0, Math.PI * 2);
    ctx.fillStyle = colorWithAlpha(theme.accentRose, 0.22);
    ctx.fill();
    ctx.strokeStyle = theme.accentRose;
    ctx.lineWidth = 1.2;
    ctx.stroke();

    ctx.beginPath();
    ctx.arc(marker.cx, marker.cy, 3.8, 0, Math.PI * 2);
    ctx.fillStyle = theme.accentRose;
    ctx.fill();
    ctx.strokeStyle = theme.bg;
    ctx.lineWidth = 1.5;
    ctx.stroke();

    ctx.fillStyle = theme.accentRose;
    ctx.font = `700 10px ${theme.fontMono}`;
    ctx.textAlign = marker.labelAnchor;
    ctx.textBaseline = 'alphabetic';
    ctx.fillText(marker.peakText, marker.labelX, marker.labelY);
    ctx.restore();
  }

  ctx.restore(); // 结束裁剪区

  // 6. 悬浮十字准星
  if (state.hoverPoint) {
    const hp = state.hoverPoint;
    ctx.save();
    ctx.strokeStyle = theme.muted;
    ctx.lineWidth = 1;
    ctx.setLineDash([2, 3]);

    ctx.globalAlpha = 0.38;
    ctx.beginPath();
    ctx.moveTo(hp.x, PAD_T);
    ctx.lineTo(hp.x, CHART_H - PAD_B);
    ctx.stroke();

    ctx.globalAlpha = 0.32;
    ctx.beginPath();
    ctx.moveTo(PAD_L, hp.y);
    ctx.lineTo(CHART_W - PAD_R, hp.y);
    ctx.stroke();

    ctx.setLineDash([]);
    ctx.globalAlpha = 1;
    ctx.beginPath();
    ctx.arc(hp.x, hp.y, 3.5, 0, Math.PI * 2);
    ctx.fillStyle = theme.accentCyan;
    ctx.fill();
    ctx.strokeStyle = theme.bg;
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.restore();
  }

  ctx.restore();
}

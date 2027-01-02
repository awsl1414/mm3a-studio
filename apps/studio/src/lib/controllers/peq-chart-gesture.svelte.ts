/**
 * PEQ 频响图交互手势控制器（Svelte 5 Runes）：
 * 封装节点拖拽、双指捏合调 Q、滚轮微调 Q、键盘步进与悬浮十字准星，
 * 在 `pointerdown` 缓存容器 `DOMRect` 并经 `ResizeObserver` 失效，确保 `pointermove` 期间严格 0 次 `getBoundingClientRect()` 强制回流。
 */

import { PEQ_LIMITS } from '../constants';
import {
  type BandHandlePoint,
  CHART_H,
  CHART_W,
  type ChartRectLike,
  type ChartYDomain,
  chartToClientCoords,
  clientToChartCoords,
  dbToY,
  type HoverChartPoint,
  interpolateSampledCurves,
  PAD_B,
  PAD_L,
  PAD_R,
  PAD_T,
  xToFreq,
  yToPlotDb,
} from '../peq-chart-geometry';
import type { EvaluatedWorkbenchCurves } from '../peq-math';
import type { EqWorkbenchStore } from '../stores/eq-workbench.svelte';

export interface PeqChartGestureContext {
  readonly workbench: EqWorkbenchStore;
  readonly getEvaluated: () => EvaluatedWorkbenchCurves;
  readonly getYDomain: () => ChartYDomain;
  readonly getBandHandles: () => readonly BandHandlePoint[];
}

export class PeqChartGestureController {
  draggingIndex = $state<number | null>(null);
  isTouchDrag = $state(false);
  pinchingBandIndex = $state<number | null>(null);
  hoveredBandIndex = $state<number | null>(null);
  wheelReadoutBandIndex = $state<number | null>(null);
  hoverPoint = $state<HoverChartPoint | null>(null);

  private readonly ctx: PeqChartGestureContext;
  private surfaceEl: Element | null = null;
  private cachedRect: ChartRectLike | null = null;
  private resizeObserver: ResizeObserver | null = null;

  private dragStartBandGain = 0;
  private dragStartPlotDb = 0;
  private gestureHistoryStarted = false;
  private pinchStartDist = 0;
  private pinchStartQ = 1.0;
  private readonly activePointers = new Map<number, { x: number; y: number }>();
  private draggingPointerId: number | null = null;
  private globalListenersBound = false;
  private wheelReadoutTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(ctx: PeqChartGestureContext) {
    this.ctx = ctx;
  }

  private bindGlobalPointerGuards(): void {
    if (this.globalListenersBound || typeof window === 'undefined') return;
    window.addEventListener('pointerup', this.handleWindowPointerEnd, true);
    window.addEventListener('pointercancel', this.handleWindowPointerEnd, true);
    window.addEventListener('lostpointercapture', this.handleWindowPointerEnd, true);
    window.addEventListener('blur', this.handleWindowBlur);
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', this.handleVisibilityChange);
    }
    this.globalListenersBound = true;
  }

  private unbindGlobalPointerGuards(): void {
    if (!this.globalListenersBound || typeof window === 'undefined') return;
    window.removeEventListener('pointerup', this.handleWindowPointerEnd, true);
    window.removeEventListener('pointercancel', this.handleWindowPointerEnd, true);
    window.removeEventListener('lostpointercapture', this.handleWindowPointerEnd, true);
    window.removeEventListener('blur', this.handleWindowBlur);
    if (typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', this.handleVisibilityChange);
    }
    this.globalListenersBound = false;
  }

  private resetPointerGestureState(): void {
    this.activePointers.clear();
    this.draggingPointerId = null;
    this.draggingIndex = null;
    this.pinchingBandIndex = null;
    this.isTouchDrag = false;
    this.gestureHistoryStarted = false;
    this.unbindGlobalPointerGuards();
  }

  private releaseTrackedPointer(pointerId: number): void {
    this.activePointers.delete(pointerId);
    if (this.draggingPointerId === pointerId) {
      this.draggingPointerId = null;
      this.draggingIndex = null;
    }
    if (this.activePointers.size < 2) {
      this.pinchingBandIndex = null;
    }
    if (this.activePointers.size === 0 && this.draggingIndex === null) {
      this.isTouchDrag = false;
      this.gestureHistoryStarted = false;
      this.unbindGlobalPointerGuards();
    }
  }

  private handleWindowPointerEnd = (event: PointerEvent): void => {
    if (!this.activePointers.has(event.pointerId) && this.draggingPointerId !== event.pointerId) {
      return;
    }
    this.releaseTrackedPointer(event.pointerId);
  };

  private handleWindowBlur = (): void => {
    this.resetPointerGestureState();
  };

  private handleVisibilityChange = (): void => {
    if (typeof document !== 'undefined' && document.hidden) {
      this.resetPointerGestureState();
    }
  };

  attachSurface(el: Element | null): void {
    if (this.surfaceEl === el) return;
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    this.surfaceEl = el;
    this.cachedRect = null;

    if (el && typeof ResizeObserver !== 'undefined') {
      this.resizeObserver = new ResizeObserver(() => {
        this.cachedRect = null;
      });
      this.resizeObserver.observe(el);
    }
  }

  invalidateRectCache(): void {
    this.cachedRect = null;
  }

  private refreshCachedRect(): ChartRectLike | null {
    if (!this.surfaceEl) return null;
    const rect = this.surfaceEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      this.cachedRect = null;
      return null;
    }
    this.cachedRect = {
      left: rect.left,
      top: rect.top,
      width: rect.width,
      height: rect.height,
    };
    return this.cachedRect;
  }

  private getOrRefreshRect(): ChartRectLike | null {
    return this.cachedRect ?? this.refreshCachedRect();
  }

  private pickNearestTouchBandIndex(
    clientX: number,
    clientY: number,
    fallbackIndex: number,
    rect: ChartRectLike | null,
  ): number {
    if (!rect || rect.width <= 0 || rect.height <= 0) return fallbackIndex;

    let bestIndex = fallbackIndex;
    let bestScore = Number.POSITIVE_INFINITY;
    for (const pt of this.ctx.getBandHandles()) {
      const screen = chartToClientCoords(pt.cx, pt.cy, rect);
      const dist = Math.hypot(clientX - screen.x, clientY - screen.y);
      const score = pt.selected ? dist - 4 : dist;
      if (dist <= 32 && score < bestScore) {
        bestScore = score;
        bestIndex = pt.index;
      }
    }
    return bestIndex;
  }

  private getTwoPointerDistance(): number {
    const iter = this.activePointers.values();
    const first = iter.next().value;
    const second = iter.next().value;
    if (!first || !second) return 0;
    return Math.hypot(second.x - first.x, second.y - first.y);
  }

  private beginPinchGesture(): void {
    const wb = this.ctx.workbench;
    const targetIdx = this.draggingIndex ?? wb.selectedBandIndex;
    const band = wb.bands[targetIdx];
    if (!band) return;
    const dist = this.getTwoPointerDistance();
    if (dist < 4) return;
    this.draggingIndex = null;
    this.isTouchDrag = true;
    this.pinchingBandIndex = targetIdx;
    this.pinchStartDist = dist;
    this.pinchStartQ = band.q;
    if (!this.gestureHistoryStarted) {
      wb.beginDragHistory();
      this.gestureHistoryStarted = true;
    }
  }

  handleSurfacePointerEnter = (): void => {
    this.refreshCachedRect();
  };

  handleSurfacePointerDown = (event: PointerEvent): void => {
    this.refreshCachedRect();
    // 仅触摸指针参与双指捏合追踪，杜绝鼠标背景拖出 SVG 后残留 pointerId 劫持后续拖拽
    if (event.pointerType !== 'touch') return;
    this.activePointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    this.bindGlobalPointerGuards();
    if (this.activePointers.size === 2) {
      this.beginPinchGesture();
    }
  };

  handleSurfacePointerMove = (event: PointerEvent): void => {
    if (this.activePointers.has(event.pointerId)) {
      this.activePointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    }

    const wb = this.ctx.workbench;
    if (this.pinchingBandIndex !== null && this.activePointers.size >= 2) {
      const curDist = Math.max(8, this.getTwoPointerDistance());
      const ratio = this.pinchStartDist / curDist;
      const nextQ = Math.max(
        PEQ_LIMITS.Q_MIN,
        Math.min(PEQ_LIMITS.Q_MAX, Math.round(this.pinchStartQ * ratio * 100) / 100),
      );
      wb.updateBand(this.pinchingBandIndex, { q: nextQ }, false);
      return;
    }

    // 严格复用已缓存 DOMRect，pointermove 热路径零 getBoundingClientRect() 同步回流
    const coords = clientToChartCoords(event.clientX, event.clientY, this.getOrRefreshRect());
    if (!coords) return;

    const yDomain = this.ctx.getYDomain();
    if (this.draggingIndex !== null) {
      const nextFreq = xToFreq(coords.x);
      const deltaDb = yToPlotDb(coords.y, yDomain) - this.dragStartPlotDb;
      const clampedGain = Math.max(
        PEQ_LIMITS.GAIN_MIN,
        Math.min(PEQ_LIMITS.GAIN_MAX, Math.round((this.dragStartBandGain + deltaDb) * 10) / 10),
      );
      wb.updateBand(this.draggingIndex, { freq_hz: nextFreq, gain_db: clampedGain }, false);
    }

    if (
      event.pointerType !== 'touch' &&
      coords.x >= PAD_L &&
      coords.x <= CHART_W - PAD_R &&
      coords.y >= PAD_T &&
      coords.y <= CHART_H - PAD_B
    ) {
      const freqHz = xToFreq(coords.x);
      const sampled = interpolateSampledCurves(this.ctx.getEvaluated(), freqHz, yDomain);
      this.hoverPoint = {
        x: coords.x,
        y: dbToY(sampled.eqDb, yDomain),
        freqHz,
        eqDb: sampled.eqDb,
        peqDb: sampled.peqDb,
      };
    } else if (this.draggingIndex === null) {
      this.hoverPoint = null;
    }
  };

  handleSurfacePointerLeave = (): void => {
    if (this.draggingIndex === null) {
      this.hoverPoint = null;
      this.hoveredBandIndex = null;
    }
  };

  handleSurfacePointerUp = (event: PointerEvent): void => {
    this.releaseTrackedPointer(event.pointerId);
    try {
      (event.currentTarget as Element | null)?.releasePointerCapture?.(event.pointerId);
    } catch {
      // capture 已释放时忽略
    }
  };

  handleSurfaceDoubleClick = (event: MouseEvent): void => {
    const rect = this.refreshCachedRect();
    const coords = clientToChartCoords(event.clientX, event.clientY, rect);
    if (!coords) return;
    if (
      coords.x < PAD_L ||
      coords.x > CHART_W - PAD_R ||
      coords.y < PAD_T ||
      coords.y > CHART_H - PAD_B
    ) {
      return;
    }
    const wb = this.ctx.workbench;
    const yDomain = this.ctx.getYDomain();
    const freqHz = xToFreq(coords.x);
    const plotDb = yToPlotDb(coords.y, yDomain);
    const sampled = interpolateSampledCurves(this.ctx.getEvaluated(), freqHz, yDomain);
    const baselineDb =
      wb.normalizeMode === 'absolute' && wb.curveVisibility.equalized
        ? sampled.origDb
        : yDomain.ref;
    const rawGain = plotDb - baselineDb;
    const gainDb = Math.max(
      PEQ_LIMITS.GAIN_MIN,
      Math.min(PEQ_LIMITS.GAIN_MAX, Math.round(rawGain * 10) / 10),
    );
    wb.addBandAt(freqHz, gainDb);
  };

  handleNodePointerDown = (index: number, event: PointerEvent): void => {
    event.stopPropagation();
    const rect = this.refreshCachedRect();
    const isTouch = event.pointerType === 'touch';
    if (isTouch) {
      this.activePointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
      this.bindGlobalPointerGuards();
      if (this.activePointers.size === 2) {
        this.draggingPointerId = null;
        this.beginPinchGesture();
        return;
      }
    }

    const wb = this.ctx.workbench;
    const yDomain = this.ctx.getYDomain();
    const resolvedIndex = isTouch
      ? this.pickNearestTouchBandIndex(event.clientX, event.clientY, index, rect)
      : index;
    const coords = clientToChartCoords(event.clientX, event.clientY, rect);
    const band = wb.bands[resolvedIndex];
    wb.selectBand(resolvedIndex);
    wb.beginDragHistory();
    this.gestureHistoryStarted = true;
    this.dragStartBandGain = band?.gain_db ?? 0;
    this.dragStartPlotDb = coords ? yToPlotDb(coords.y, yDomain) : yDomain.ref;
    this.draggingIndex = resolvedIndex;
    this.draggingPointerId = event.pointerId;
    this.isTouchDrag = isTouch;
    this.bindGlobalPointerGuards();
    try {
      (event.currentTarget as Element | null)?.setPointerCapture?.(event.pointerId);
    } catch {
      // 测试环境不支持 pointer capture 时静默降级
    }
  };

  handleNodePointerEnter = (index: number): void => {
    this.hoveredBandIndex = index;
  };

  handleNodePointerLeave = (index: number): void => {
    if (this.hoveredBandIndex === index) {
      this.hoveredBandIndex = null;
    }
  };

  handleNodeWheel = (index: number, event: WheelEvent): void => {
    event.preventDefault();
    event.stopPropagation();
    const wb = this.ctx.workbench;
    wb.selectBand(index);
    const band = wb.bands[index];
    if (!band) return;
    const factor = event.deltaY < 0 ? 1.12 : 1 / 1.12;
    const nextQ = Math.max(
      PEQ_LIMITS.Q_MIN,
      Math.min(PEQ_LIMITS.Q_MAX, Math.round(band.q * factor * 100) / 100),
    );
    wb.updateBand(index, { q: nextQ }, true);
    this.wheelReadoutBandIndex = index;
    if (this.wheelReadoutTimer) clearTimeout(this.wheelReadoutTimer);
    this.wheelReadoutTimer = setTimeout(() => {
      this.wheelReadoutBandIndex = null;
      this.wheelReadoutTimer = null;
    }, 1_400);
  };

  handleNodeKeyDown = (index: number, event: KeyboardEvent): void => {
    const wb = this.ctx.workbench;
    const band = wb.bands[index];
    if (!band) return;
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      wb.selectBand(index);
      return;
    }
    const stepGain = event.shiftKey ? 1.0 : 0.2;
    const freqRatio = event.shiftKey ? 1.12 : 1.03;
    if (event.key === 'ArrowUp') {
      event.preventDefault();
      const next = Math.min(PEQ_LIMITS.GAIN_MAX, Math.round((band.gain_db + stepGain) * 10) / 10);
      wb.updateBand(index, { gain_db: next }, true);
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      const next = Math.max(PEQ_LIMITS.GAIN_MIN, Math.round((band.gain_db - stepGain) * 10) / 10);
      wb.updateBand(index, { gain_db: next }, true);
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      const next = Math.min(
        PEQ_LIMITS.FREQ_MAX,
        Math.max(band.freq_hz + 1, Math.round(band.freq_hz * freqRatio)),
      );
      wb.updateBand(index, { freq_hz: next }, true);
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      const next = Math.max(
        PEQ_LIMITS.FREQ_MIN,
        Math.min(band.freq_hz - 1, Math.round(band.freq_hz / freqRatio)),
      );
      wb.updateBand(index, { freq_hz: next }, true);
    }
  };

  destroy(): void {
    this.resetPointerGestureState();
    this.hoveredBandIndex = null;
    this.wheelReadoutBandIndex = null;
    this.hoverPoint = null;
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    this.surfaceEl = null;
    this.cachedRect = null;
    if (this.wheelReadoutTimer) {
      clearTimeout(this.wheelReadoutTimer);
      this.wheelReadoutTimer = null;
    }
  }
}

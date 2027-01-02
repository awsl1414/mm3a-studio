import * as chartGeo from '../peq-chart-geometry';

export const EQ_CHART_INACTIVE_EVICT_MS = 2_500;
/** 频响图 Canvas2D 背缓冲 DPR 上限（与 VuMeter 对齐，避免 2.75x/3x 高分移动屏像素填充率暴涨）。 */
export const EQ_CHART_MAX_DPR = 2;

export function resolveEqChartDpr(rawDpr?: number): number {
  const candidate =
    typeof rawDpr === 'number' && Number.isFinite(rawDpr)
      ? rawDpr
      : typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
        ? window.devicePixelRatio
        : 1;
  return Math.max(1, Math.min(EQ_CHART_MAX_DPR, candidate));
}

export interface EqChartCanvasLifecycleOptions {
  getCanvasEl: () => HTMLCanvasElement | null;
  getStageEl: () => HTMLDivElement | null;
  isViewActive: () => boolean;
  getFrameState: () => Parameters<typeof chartGeo.renderEqChartCanvas>[4];
  onResized?: () => void;
  evictDelayMs?: number;
}

/**
 * 频响图 Canvas2D 生命周期控制器：
 * 统一管理高 DPI 背缓冲同步、rAF 绘制合批、主题缓存，以及保活面板隐藏超过 2.5s 后的 1×1 背缓冲收缩与首帧无闪烁恢复。
 */
export class EqChartCanvasLifecycle {
  private readonly opts: EqChartCanvasLifecycleOptions;
  private readonly evictDelayMs: number;
  private canvasCssWidth = 0;
  private canvasCssHeight = 0;
  private canvasDpr = 1;
  private sizeDirty = true;
  private cachedCanvasEl: HTMLCanvasElement | null = null;
  private cachedCanvasCtx: CanvasRenderingContext2D | null = null;
  private cachedTheme: chartGeo.EqChartCanvasTheme = { ...chartGeo.DEFAULT_CHART_THEME };
  private themeDirty = true;
  private drawRafId: number | null = null;
  private hasPaintedCanvas = false;
  private canvasDirtyWhileInactive = false;
  private inactiveEvictTimer: ReturnType<typeof setTimeout> | null = null;
  private canvasBackingEvicted = false;

  constructor(opts: EqChartCanvasLifecycleOptions) {
    this.opts = opts;
    this.evictDelayMs = opts.evictDelayMs ?? EQ_CHART_INACTIVE_EVICT_MS;
  }

  cancelPendingDraw(): void {
    if (this.drawRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(this.drawRafId);
    }
    this.drawRafId = null;
  }

  cancelInactiveEviction(): void {
    if (this.inactiveEvictTimer !== null) {
      clearTimeout(this.inactiveEvictTimer);
      this.inactiveEvictTimer = null;
    }
  }

  private evictCanvasBackingStore(): void {
    this.inactiveEvictTimer = null;
    const canvasEl = this.opts.getCanvasEl();
    if (this.opts.isViewActive() || !canvasEl) return;
    this.cancelPendingDraw();
    if (canvasEl.width !== 1) canvasEl.width = 1;
    if (canvasEl.height !== 1) canvasEl.height = 1;
    this.canvasBackingEvicted = true;
    this.canvasDirtyWhileInactive = true;
  }

  private scheduleInactiveEviction(): void {
    this.cancelInactiveEviction();
    if (!this.opts.getCanvasEl() || this.canvasBackingEvicted) return;
    this.inactiveEvictTimer = setTimeout(() => this.evictCanvasBackingStore(), this.evictDelayMs);
  }

  paintNow(): void {
    this.drawRafId = null;
    if (!this.opts.isViewActive()) {
      this.canvasDirtyWhileInactive = true;
      return;
    }
    const canvasEl = this.opts.getCanvasEl();
    if (!canvasEl) return;
    const stageEl = this.opts.getStageEl();
    if (stageEl && (this.sizeDirty || this.canvasCssWidth <= 0 || this.canvasCssHeight <= 0)) {
      const rect = stageEl.getBoundingClientRect();
      const measuredW = rect.width > 0 ? rect.width : stageEl.clientWidth;
      const measuredH = rect.height > 0 ? rect.height : stageEl.clientHeight;
      if (measuredW > 0 && measuredH > 0) {
        this.sizeDirty = false;
        const nextDpr = resolveEqChartDpr();
        const nextCssW = Math.max(1, Math.round(measuredW));
        const nextCssH = Math.max(1, Math.round(measuredH));
        if (
          nextCssW !== this.canvasCssWidth ||
          nextCssH !== this.canvasCssHeight ||
          nextDpr !== this.canvasDpr
        ) {
          this.canvasDpr = nextDpr;
          this.canvasCssWidth = nextCssW;
          this.canvasCssHeight = nextCssH;
          this.opts.onResized?.();
        }
      }
    } else {
      const nextDpr = resolveEqChartDpr();
      if (nextDpr !== this.canvasDpr) {
        this.canvasDpr = nextDpr;
        this.opts.onResized?.();
      }
    }
    if (this.canvasCssWidth <= 0 || this.canvasCssHeight <= 0) return;
    const expectedBackingW = Math.max(1, Math.round(this.canvasCssWidth * this.canvasDpr));
    const expectedBackingH = Math.max(1, Math.round(this.canvasCssHeight * this.canvasDpr));
    if (canvasEl.width !== expectedBackingW) canvasEl.width = expectedBackingW;
    if (canvasEl.height !== expectedBackingH) canvasEl.height = expectedBackingH;
    this.canvasBackingEvicted = false;
    if (this.cachedCanvasEl !== canvasEl) {
      this.cachedCanvasEl = canvasEl;
      this.cachedCanvasCtx = null;
    }
    const ctx = this.cachedCanvasCtx ?? canvasEl.getContext('2d');
    if (!ctx) return;
    this.cachedCanvasCtx = ctx;
    if (this.themeDirty) {
      this.cachedTheme = chartGeo.resolveEqChartCanvasTheme(stageEl);
      this.themeDirty = false;
    }
    chartGeo.renderEqChartCanvas(
      ctx,
      this.canvasCssWidth,
      this.canvasCssHeight,
      this.canvasDpr,
      this.opts.getFrameState(),
      this.cachedTheme,
    );
    this.hasPaintedCanvas = true;
    this.canvasDirtyWhileInactive = false;
  }

  scheduleDraw(): void {
    if (!this.opts.getCanvasEl()) return;
    if (!this.opts.isViewActive()) {
      this.canvasDirtyWhileInactive = true;
      return;
    }
    if (typeof requestAnimationFrame !== 'function') {
      this.paintNow();
      return;
    }
    if (this.drawRafId === null) {
      this.drawRafId = requestAnimationFrame(() => this.paintNow());
    }
  }

  syncSize(width: number, height: number): void {
    const canvasEl = this.opts.getCanvasEl();
    if (!canvasEl || !this.opts.isViewActive() || width <= 0 || height <= 0) return;
    this.sizeDirty = false;
    const nextDpr = resolveEqChartDpr();
    const nextCssW = Math.max(1, Math.round(width));
    const nextCssH = Math.max(1, Math.round(height));
    const backingW = Math.round(nextCssW * nextDpr);
    const backingH = Math.round(nextCssH * nextDpr);
    const unchanged =
      nextCssW === this.canvasCssWidth &&
      nextCssH === this.canvasCssHeight &&
      nextDpr === this.canvasDpr &&
      canvasEl.width === backingW &&
      canvasEl.height === backingH;
    if (unchanged) {
      if (!this.hasPaintedCanvas || this.canvasDirtyWhileInactive) this.scheduleDraw();
      return;
    }
    this.canvasDpr = nextDpr;
    this.canvasCssWidth = nextCssW;
    this.canvasCssHeight = nextCssH;
    if (canvasEl.width !== backingW) canvasEl.width = backingW;
    if (canvasEl.height !== backingH) canvasEl.height = backingH;
    this.opts.onResized?.();
    this.scheduleDraw();
  }

  handleActiveChange(active: boolean): void {
    if (!active) {
      this.cancelPendingDraw();
      this.scheduleInactiveEviction();
      return;
    }
    this.cancelInactiveEviction();
    this.themeDirty = true;
    this.sizeDirty = true;
    this.canvasDirtyWhileInactive = true;
    const r = this.opts.getStageEl()?.getBoundingClientRect();
    if (r && r.width > 0 && r.height > 0) {
      this.syncSize(r.width, r.height);
    }
    if (this.canvasBackingEvicted && this.canvasCssWidth > 0 && this.canvasCssHeight > 0) {
      // 首帧激活同步恢复背缓冲并立即重绘，避免隐藏驱逐后出现空白闪烁。
      this.paintNow();
    }
    // 再合批一次 rAF 测量与重绘，兜底保活容器从 display:none 恢复布局晚一拍的场景。
    this.scheduleDraw();
  }

  markThemeDirty(): void {
    this.themeDirty = true;
    if (this.opts.isViewActive()) this.scheduleDraw();
    else this.canvasDirtyWhileInactive = true;
  }

  markDataDirty(): void {
    if (!this.opts.isViewActive()) {
      this.canvasDirtyWhileInactive = true;
      return;
    }
    this.scheduleDraw();
  }

  mount(): () => void {
    this.themeDirty = true;
    this.sizeDirty = true;
    const stageEl = this.opts.getStageEl();
    let ro: ResizeObserver | null = null;
    if (stageEl) {
      const rect = stageEl.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        this.syncSize(rect.width, rect.height);
        // 遮挡或弱帧环境下 rAF 可能被宿主挂起，挂载测得有效尺寸后同步直绘首帧避免白板。
        this.paintNow();
      } else if (this.opts.isViewActive()) {
        this.syncSize(chartGeo.CHART_W, chartGeo.CHART_H);
        this.paintNow();
      }
      if (typeof ResizeObserver !== 'undefined') {
        ro = new ResizeObserver((entries) => {
          const entry = entries[0];
          if (!entry) return;
          const w = entry.contentRect.width;
          const h = entry.contentRect.height;
          if (this.opts.isViewActive() && w > 0 && h > 0) {
            this.canvasDirtyWhileInactive = true;
            this.syncSize(w, h);
            this.scheduleDraw();
          }
        });
        ro.observe(stageEl);
      }
    }
    return () => {
      this.cancelPendingDraw();
      this.cancelInactiveEviction();
      ro?.disconnect();
      this.cachedCanvasEl = null;
      this.cachedCanvasCtx = null;
    };
  }
}

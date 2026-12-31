import * as chartGeo from '../peq-chart-geometry';

export const EQ_CHART_INACTIVE_EVICT_MS = 2_500;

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
    if (!canvasEl || this.canvasCssWidth <= 0 || this.canvasCssHeight <= 0) return;
    const expectedBackingW = Math.max(1, Math.round(this.canvasCssWidth * this.canvasDpr));
    const expectedBackingH = Math.max(1, Math.round(this.canvasCssHeight * this.canvasDpr));
    if (canvasEl.width !== expectedBackingW) canvasEl.width = expectedBackingW;
    if (canvasEl.height !== expectedBackingH) canvasEl.height = expectedBackingH;
    this.canvasBackingEvicted = false;
    const ctx = this.cachedCanvasCtx ?? canvasEl.getContext('2d');
    if (!ctx) return;
    this.cachedCanvasCtx = ctx;
    if (this.themeDirty) {
      this.cachedTheme = chartGeo.resolveEqChartCanvasTheme(this.opts.getStageEl());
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
    const rawDpr =
      typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
        ? window.devicePixelRatio
        : 1;
    const nextDpr = Math.max(1, Math.min(3, rawDpr));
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
    if (this.canvasBackingEvicted) {
      if (this.canvasCssWidth > 0 && this.canvasCssHeight > 0) {
        // 首帧激活同步恢复背缓冲并立即重绘，避免隐藏驱逐后出现空白闪烁。
        this.paintNow();
        return;
      }
      const r = this.opts.getStageEl()?.getBoundingClientRect();
      if (r && r.width > 0 && r.height > 0) {
        this.syncSize(r.width, r.height);
        this.paintNow();
      }
      return;
    }
    if (!this.canvasDirtyWhileInactive && this.hasPaintedCanvas) return;
    if (this.canvasCssWidth > 0 && this.canvasCssHeight > 0) {
      this.scheduleDraw();
      return;
    }
    const r = this.opts.getStageEl()?.getBoundingClientRect();
    if (r && r.width > 0 && r.height > 0) this.syncSize(r.width, r.height);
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
    const stageEl = this.opts.getStageEl();
    let ro: ResizeObserver | null = null;
    if (stageEl) {
      const rect = stageEl.getBoundingClientRect();
      this.syncSize(rect.width || chartGeo.CHART_W, rect.height || chartGeo.CHART_H);
      if (typeof ResizeObserver !== 'undefined') {
        ro = new ResizeObserver((entries) => {
          if (this.opts.isViewActive() && entries[0]) {
            this.syncSize(entries[0].contentRect.width, entries[0].contentRect.height);
          }
        });
        ro.observe(stageEl);
      }
    }
    return () => {
      this.cancelPendingDraw();
      this.cancelInactiveEviction();
      ro?.disconnect();
      this.cachedCanvasCtx = null;
    };
  }
}

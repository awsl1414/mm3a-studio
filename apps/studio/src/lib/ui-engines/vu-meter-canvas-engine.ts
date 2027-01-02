import { VU_METER_CONFIG } from '../constants';
import {
  createSilentBallistics,
  dbToActiveSegmentCount,
  formatDbfsReadout,
  normalizedToDb,
  rawPeakToDbfs,
  resolveFloatingPeakIndex,
  segmentColorZone,
  stepChannelBallistics,
  type VuChannelBallistics,
} from '../vu-meter-math';

const PREVIEW_BALANCE_DIVISOR = 24;
const PREVIEW_PHASE_STEP = 0.32;
const SEGMENT_HEIGHT_PX = 10;
const SEGMENT_GAP_PX = 4;
const ROW_GAP_PX = 10;
const SEGMENT_RADIUS_PX = 2;
const DB_READOUT_WIDTH_PX = 64;
const DB_READOUT_GAP_PX = 12;

export interface VuCanvasPalette {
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

export interface VuTelemetryInput {
  connected: boolean;
  muted: boolean;
  masterVolume: number;
  masterVolumeMax: number;
  inputSource: string;
  firmwareTrack: string;
  lrBalanceDb: number;
  monoDownmix: boolean;
  lrReverse: boolean;
  isPreviewMode: boolean;
  reducedMotion: boolean;
  vu: {
    left_peak: number;
    right_peak: number;
    clipping: boolean;
  } | null;
}

function nowTimestamp(): number {
  return typeof performance !== 'undefined' && typeof performance.now === 'function'
    ? performance.now()
    : Date.now();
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
  ballistics: VuChannelBallistics,
  palette: VuCanvasPalette,
): void {
  const segments = VU_METER_CONFIG.SEGMENTS;
  const totalGap = SEGMENT_GAP_PX * (segments - 1);
  const segW = Math.max(1, (width - totalGap) / segments);
  const stepX = segW + SEGMENT_GAP_PX;
  const activeCount = dbToActiveSegmentCount(ballistics.barDb, segments);
  const floatingPeakIdx = resolveFloatingPeakIndex(ballistics.barDb, ballistics.peakDb, segments);

  for (let i = 0; i < segments; i++) {
    const active = i < activeCount;
    const isPeak = i === floatingPeakIdx;

    if (!active && !isPeak) {
      ctx.globalAlpha = 0.78;
      ctx.fillStyle = palette.inactive;
    } else {
      const zone = segmentColorZone(i, segments);
      if (zone === 'rose') {
        ctx.globalAlpha = 1;
        ctx.fillStyle = palette.rose;
      } else if (zone === 'amber') {
        ctx.globalAlpha = 1;
        ctx.fillStyle = palette.amber;
      } else {
        ctx.globalAlpha = isPeak ? 1 : 0.92;
        ctx.fillStyle = palette.emerald;
      }
    }

    fillRoundedRect(ctx, i * stepX, y, segW, SEGMENT_HEIGHT_PX, SEGMENT_RADIUS_PX);
  }
}

/**
 * 实时立体声 VU 表 Canvas2D 时间弹道渲染引擎：
 * - 单一 Canvas2D 零 DOM 文本重排绘制 24 段色区条、唯一浮空峰值段与右侧等宽 dBFS 读数；
 * - 由 `requestAnimationFrame` 时间差推进条形释放与峰值保持/回落，收敛或隐藏即刻停表（0% 空闲 CPU/GPU）。
 */
export class VuMeterCanvasEngine {
  private canvasEl: HTMLCanvasElement | null = null;
  private cachedCtx: CanvasRenderingContext2D | null = null;
  private canvasCssWidth = 0;
  private canvasCssHeight = 0;
  private canvasDpr = 1;
  private palette: VuCanvasPalette = { ...DEFAULT_VU_PALETTE };
  private paletteDirty = true;
  private targetLeftDb: number = VU_METER_CONFIG.FLOOR_DB;
  private targetRightDb: number = VU_METER_CONFIG.FLOOR_DB;
  private leftBallistics: VuChannelBallistics = createSilentBallistics();
  private rightBallistics: VuChannelBallistics = createSilentBallistics();
  private clippingHoldRemainingMs = 0;
  private clippingVisible = false;
  private lastContextKey = '';
  private previewPhase = 0;
  private drawRafId: number | null = null;
  private lastFrameMs: number | null = null;
  private lastPaintedKey = '';
  private viewActive = true;
  private documentHidden = false;
  private reducedMotion = false;
  private readonly onClippingChange: (visible: boolean) => void;

  constructor(onClippingChange: (visible: boolean) => void) {
    this.onClippingChange = onClippingChange;
  }

  attachCanvas(canvas: HTMLCanvasElement | null): void {
    this.canvasEl = canvas;
    this.cachedCtx = null;
  }

  setVisibility(viewActive: boolean, documentHidden: boolean, reducedMotion: boolean): void {
    this.viewActive = viewActive;
    this.documentHidden = documentHidden;
    this.reducedMotion = reducedMotion;
    if (!viewActive || documentHidden) {
      this.cancelScheduledPaint();
    }
  }

  markPaletteDirty(): void {
    this.paletteDirty = true;
    if (this.viewActive && !this.documentHidden) {
      this.scheduleCanvasFrame(true);
    }
  }

  syncBackingSize(width: number, height: number): void {
    if (!this.canvasEl || width <= 0 || height <= 0) return;
    const rawDpr =
      typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
        ? window.devicePixelRatio
        : 1;
    const nextDpr = Math.max(1, Math.min(2, rawDpr));
    const nextW = Math.max(1, Math.round(width));
    const nextH = Math.max(1, Math.round(height));
    const backingW = Math.round(nextW * nextDpr);
    const backingH = Math.round(nextH * nextDpr);

    this.canvasCssWidth = nextW;
    this.canvasCssHeight = nextH;
    this.canvasDpr = nextDpr;
    if (this.canvasEl.width !== backingW) this.canvasEl.width = backingW;
    if (this.canvasEl.height !== backingH) this.canvasEl.height = backingH;
    this.scheduleCanvasFrame(true);
  }

  updateFromTelemetry(input: VuTelemetryInput): void {
    this.reducedMotion = input.reducedMotion;
    const contextKey = `${input.connected ? 1 : 0}|${input.inputSource}|${input.firmwareTrack}`;
    const contextChanged = this.lastContextKey !== '' && contextKey !== this.lastContextKey;
    this.lastContextKey = contextKey;

    if (!input.connected || input.muted || input.masterVolume === 0) {
      this.resetImmediate();
      this.scheduleCanvasFrame(false);
      return;
    }

    if (contextChanged) {
      this.resetImmediate();
    }

    if (input.vu) {
      this.targetLeftDb = rawPeakToDbfs(input.vu.left_peak);
      this.targetRightDb = rawPeakToDbfs(input.vu.right_peak);
      const isClipping =
        input.vu.clipping ||
        input.vu.left_peak >= VU_METER_CONFIG.CLIPPING_RAW_THRESHOLD ||
        input.vu.right_peak >= VU_METER_CONFIG.CLIPPING_RAW_THRESHOLD;
      if (isClipping) {
        this.setClippingVisible(true);
        this.clippingHoldRemainingMs = input.reducedMotion ? 0 : VU_METER_CONFIG.CLIP_HOLD_MS;
      } else if (input.reducedMotion && this.clippingVisible) {
        this.setClippingVisible(false);
        this.clippingHoldRemainingMs = 0;
      }
      const resL = stepChannelBallistics(this.leftBallistics, this.targetLeftDb, 0, {
        instant: input.reducedMotion,
      });
      const resR = stepChannelBallistics(this.rightBallistics, this.targetRightDb, 0, {
        instant: input.reducedMotion,
      });
      this.leftBallistics = resL.state;
      this.rightBallistics = resR.state;
      this.scheduleCanvasFrame(false);
      return;
    }

    if (!input.isPreviewMode) {
      this.resetImmediate();
    } else if (input.reducedMotion) {
      const staticNorm = (input.masterVolume / Math.max(1, input.masterVolumeMax)) * 0.65;
      const staticDb = normalizedToDb(staticNorm);
      this.targetLeftDb = staticDb;
      this.targetRightDb = staticDb;
      this.leftBallistics = { barDb: staticDb, peakDb: staticDb, peakHoldRemainingMs: 0 };
      this.rightBallistics = { barDb: staticDb, peakDb: staticDb, peakHoldRemainingMs: 0 };
    }
    this.scheduleCanvasFrame(false);
  }

  samplePreviewTick(input: VuTelemetryInput): void {
    if (!input.isPreviewMode || input.reducedMotion || input.vu !== null) {
      this.updateFromTelemetry(input);
      return;
    }
    if (!input.connected || input.muted || input.masterVolume === 0) {
      this.resetImmediate();
      this.scheduleCanvasFrame(false);
      return;
    }

    this.previewPhase += PREVIEW_PHASE_STEP;
    const volScale = 0.22 + (input.masterVolume / Math.max(1, input.masterVolumeMax)) * 0.72;
    const balanceBias = input.lrBalanceDb / PREVIEW_BALANCE_DIVISOR;
    const rawL =
      (0.52 + Math.sin(this.previewPhase) * 0.2 + Math.cos(this.previewPhase * 2.3) * 0.12) *
      volScale;
    const rawR =
      (0.5 + Math.cos(this.previewPhase * 1.1) * 0.2 + Math.sin(this.previewPhase * 1.9) * 0.12) *
      volScale;
    const mixedL = input.monoDownmix ? (rawL + rawR) / 2 : rawL * (1 - Math.max(0, balanceBias));
    const mixedR = input.monoDownmix ? (rawL + rawR) / 2 : rawR * (1 + Math.min(0, balanceBias));
    const nextNormL = Math.min(0.96, Math.max(0.04, input.lrReverse ? mixedR : mixedL));
    const nextNormR = Math.min(0.96, Math.max(0.04, input.lrReverse ? mixedL : mixedR));

    this.targetLeftDb = normalizedToDb(nextNormL);
    this.targetRightDb = normalizedToDb(nextNormR);
    this.leftBallistics = stepChannelBallistics(this.leftBallistics, this.targetLeftDb, 0, {
      instant: false,
    }).state;
    this.rightBallistics = stepChannelBallistics(this.rightBallistics, this.targetRightDb, 0, {
      instant: false,
    }).state;
    this.scheduleCanvasFrame(false);
  }

  scheduleCanvasFrame(force = false): void {
    if (!this.canvasEl || (!this.viewActive && !force) || this.documentHidden) return;
    if (force) {
      this.lastPaintedKey = '';
    }
    if (typeof requestAnimationFrame !== 'function') {
      this.advanceBallisticsAndPaint(0, force);
      return;
    }
    if (this.drawRafId !== null) return;
    if (this.lastFrameMs === null) {
      this.lastFrameMs = nowTimestamp();
    }
    this.drawRafId = requestAnimationFrame((ts) => {
      const dtMs = this.lastFrameMs === null ? 0 : Math.max(0, ts - this.lastFrameMs);
      this.lastFrameMs = ts;
      this.drawRafId = null;
      if (!this.canvasEl || (!this.viewActive && !force) || this.documentHidden) {
        this.lastFrameMs = null;
        return;
      }
      const needsNextFrame = this.advanceBallisticsAndPaint(dtMs, force);
      if (needsNextFrame && this.viewActive && !this.documentHidden) {
        this.drawRafId = requestAnimationFrame(this.onAnimationFrame);
      } else {
        this.lastFrameMs = null;
      }
    });
  }

  cancelScheduledPaint(): void {
    if (this.drawRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(this.drawRafId);
    }
    this.drawRafId = null;
    this.lastFrameMs = null;
  }

  destroy(): void {
    this.cancelScheduledPaint();
    this.canvasEl = null;
    this.cachedCtx = null;
  }

  private readonly onAnimationFrame = (nowMs: number): void => {
    this.drawRafId = null;
    if (!this.canvasEl || !this.viewActive || this.documentHidden) {
      this.lastFrameMs = null;
      return;
    }
    const dtMs = this.lastFrameMs === null ? 0 : Math.max(0, nowMs - this.lastFrameMs);
    this.lastFrameMs = nowMs;
    const needsNextFrame = this.advanceBallisticsAndPaint(dtMs, false);
    if (needsNextFrame && typeof requestAnimationFrame === 'function') {
      this.drawRafId = requestAnimationFrame(this.onAnimationFrame);
    } else {
      this.lastFrameMs = null;
    }
  };

  private setClippingVisible(visible: boolean): void {
    if (this.clippingVisible !== visible) {
      this.clippingVisible = visible;
      this.onClippingChange(visible);
    }
  }

  private resetImmediate(): void {
    this.targetLeftDb = VU_METER_CONFIG.FLOOR_DB;
    this.targetRightDb = VU_METER_CONFIG.FLOOR_DB;
    this.leftBallistics = createSilentBallistics();
    this.rightBallistics = createSilentBallistics();
    this.clippingHoldRemainingMs = 0;
    this.setClippingVisible(false);
    this.lastFrameMs = null;
  }

  private advanceBallisticsAndPaint(dtMs: number, forcePaint: boolean): boolean {
    const instant = this.reducedMotion;
    const resL = stepChannelBallistics(this.leftBallistics, this.targetLeftDb, dtMs, { instant });
    const resR = stepChannelBallistics(this.rightBallistics, this.targetRightDb, dtMs, { instant });
    this.leftBallistics = resL.state;
    this.rightBallistics = resR.state;

    if (this.clippingHoldRemainingMs > 0) {
      this.clippingHoldRemainingMs = instant
        ? 0
        : Math.max(0, this.clippingHoldRemainingMs - Math.max(0, dtMs));
      if (this.clippingHoldRemainingMs === 0) {
        this.setClippingVisible(false);
      }
    }

    this.paint(forcePaint);
    return !instant && (!resL.settled || !resR.settled || this.clippingHoldRemainingMs > 0);
  }

  private paint(force: boolean): void {
    if (!this.canvasEl || this.canvasCssWidth <= 0 || this.canvasCssHeight <= 0) return;
    const ctx = this.cachedCtx ?? this.canvasEl.getContext('2d');
    if (!ctx) return;
    this.cachedCtx = ctx;

    if (this.paletteDirty) {
      this.palette = readThemePalette();
      this.paletteDirty = false;
    }

    const segments = VU_METER_CONFIG.SEGMENTS;
    const leftActive = dbToActiveSegmentCount(this.leftBallistics.barDb, segments);
    const rightActive = dbToActiveSegmentCount(this.rightBallistics.barDb, segments);
    const leftPeakIdx = resolveFloatingPeakIndex(
      this.leftBallistics.barDb,
      this.leftBallistics.peakDb,
      segments,
    );
    const rightPeakIdx = resolveFloatingPeakIndex(
      this.rightBallistics.barDb,
      this.rightBallistics.peakDb,
      segments,
    );
    const leftDbText = formatDbfsReadout(this.leftBallistics.barDb);
    const rightDbText = formatDbfsReadout(this.rightBallistics.barDb);
    const paintKey = `${this.canvasCssWidth}|${this.canvasCssHeight}|${this.canvasDpr}|${leftActive}|${rightActive}|${leftPeakIdx}|${rightPeakIdx}|${leftDbText}|${rightDbText}|${this.palette.inactive}|${this.palette.emerald}|${this.palette.amber}|${this.palette.rose}|${this.palette.muted}`;
    if (!force && paintKey === this.lastPaintedKey) return;
    this.lastPaintedKey = paintKey;

    ctx.save();
    ctx.setTransform(this.canvasDpr, 0, 0, this.canvasDpr, 0, 0);
    ctx.clearRect(0, 0, this.canvasCssWidth, this.canvasCssHeight);

    const rowH = Math.max(SEGMENT_HEIGHT_PX, (this.canvasCssHeight - ROW_GAP_PX) * 0.5);
    const topY = Math.max(0, (rowH - SEGMENT_HEIGHT_PX) * 0.5);
    const bottomY = Math.max(
      topY + SEGMENT_HEIGHT_PX + 2,
      this.canvasCssHeight - rowH + (rowH - SEGMENT_HEIGHT_PX) * 0.5,
    );

    const barWidth = Math.max(40, this.canvasCssWidth - DB_READOUT_WIDTH_PX - DB_READOUT_GAP_PX);
    drawChannelRow(ctx, topY, barWidth, this.leftBallistics, this.palette);
    drawChannelRow(ctx, bottomY, barWidth, this.rightBallistics, this.palette);

    ctx.globalAlpha = 1;
    ctx.fillStyle = this.palette.muted;
    ctx.font = `500 11px ${this.palette.fontMono}`;
    ctx.textAlign = 'right';
    ctx.textBaseline = 'middle';
    ctx.fillText(leftDbText, this.canvasCssWidth, topY + SEGMENT_HEIGHT_PX * 0.5);
    ctx.fillText(rightDbText, this.canvasCssWidth, bottomY + SEGMENT_HEIGHT_PX * 0.5);
    ctx.restore();
  }
}

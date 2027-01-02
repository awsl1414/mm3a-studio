import type { DropletMotionProfile } from '../spring-physics';
import type {
  CanvasBleedMetrics,
  GlThemeContext,
  OpticalEngineKind,
  RectLike,
  Rgb,
  Rgba,
  TrackOverlayGeometry,
} from './types';

/** 向上查找最近的横向/纵向滚动或裁剪祖先容器，供安全溢血边界钳位使用。 */
export function findNearestScrollContainer(el: Element | null): HTMLElement | null {
  if (typeof window === 'undefined' || typeof getComputedStyle !== 'function') return null;
  let current = el?.parentElement ?? null;
  while (current && current !== document.documentElement && current !== document.body) {
    const cs = getComputedStyle(current);
    const ox = cs.overflowX;
    const oy = cs.overflowY;
    if (
      oy === 'auto' ||
      oy === 'scroll' ||
      ox === 'auto' ||
      ox === 'scroll' ||
      ox === 'hidden' ||
      ox === 'clip'
    ) {
      return current;
    }
    current = current.parentElement;
  }
  return null;
}

function resolveContainerBounds(container: Element | RectLike): RectLike {
  if (typeof (container as Element).getBoundingClientRect === 'function') {
    const el = container as HTMLElement;
    const rect = el.getBoundingClientRect();
    const clientLeft = typeof el.clientLeft === 'number' ? el.clientLeft : 0;
    const clientTop = typeof el.clientTop === 'number' ? el.clientTop : 0;
    const innerLeft = rect.left + clientLeft;
    const innerTop = rect.top + clientTop;
    const innerW =
      typeof el.clientWidth === 'number' && el.clientWidth > 0 ? el.clientWidth : rect.width;
    const innerH =
      typeof el.clientHeight === 'number' && el.clientHeight > 0 ? el.clientHeight : rect.height;
    return {
      left: innerLeft,
      right: innerLeft + innerW,
      top: innerTop,
      bottom: innerTop + innerH,
      width: innerW,
      height: innerH,
    };
  }
  return container as RectLike;
}

/**
 * 计算透镜画布安全溢血空间：水平严格钳位在视口与滚动祖先可用余量内，垂直预留轻柔阴影与微膨空间。
 */
export function computeSafeBleed(
  trackRect: RectLike,
  viewportW: number,
  variant: DropletMotionProfile,
  orientation: 'horizontal' | 'vertical',
  scrollContainer?: Element | RectLike | null,
): CanvasBleedMetrics {
  const desiredY = variant === 'dock' ? 28 : orientation === 'vertical' ? 20 : 22;
  const desiredX = variant === 'dock' ? 24 : 16;
  const safeViewportW = Number.isFinite(viewportW) && viewportW > 0 ? viewportW : 0;
  const left = Number.isFinite(trackRect.left) ? trackRect.left : 0;
  const right = Number.isFinite(trackRect.right) ? trackRect.right : left + (trackRect.width || 0);
  const top = Number.isFinite(trackRect.top) ? trackRect.top : 0;
  const bottom = Number.isFinite(trackRect.bottom)
    ? trackRect.bottom
    : top + (trackRect.height || 0);

  let availLeft = Math.max(0, Math.floor(left));
  let availRight = Math.max(0, Math.floor(safeViewportW - right));
  let bleedTop = desiredY;
  let bleedBottom = desiredY;

  if (scrollContainer) {
    const bounds = resolveContainerBounds(scrollContainer);
    const cLeft = Number.isFinite(bounds.left) ? bounds.left : 0;
    const cRight = Number.isFinite(bounds.right) ? bounds.right : cLeft + (bounds.width || 0);
    const cTop = Number.isFinite(bounds.top) ? bounds.top : 0;
    const cBottom = Number.isFinite(bounds.bottom) ? bounds.bottom : cTop + (bounds.height || 0);

    availLeft = Math.min(availLeft, Math.max(0, Math.floor(left - cLeft)));
    availRight = Math.min(availRight, Math.max(0, Math.floor(cRight - right)));

    if (orientation === 'vertical') {
      bleedTop = Math.min(desiredY, Math.max(0, Math.floor(top - cTop)));
      bleedBottom = Math.min(desiredY, Math.max(0, Math.floor(cBottom - bottom)));
    }
  }

  return {
    bleedLeft: Math.min(desiredX, availLeft),
    bleedRight: Math.min(desiredX, availRight),
    bleedTop,
    bleedBottom,
  };
}

export function smoothstep01(edge0: number, edge1: number, x: number): number {
  if (edge0 === edge1) return x < edge0 ? 0 : 1;
  const t = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

let colorProbeCtx: CanvasRenderingContext2D | null | undefined;
const COLOR_PROBE_CACHE_MAX_ENTRIES = 256;
const colorProbeCache = new Map<string, Rgba>();

function getColorProbeContext(): CanvasRenderingContext2D | null {
  if (colorProbeCtx !== undefined) return colorProbeCtx;
  if (typeof document === 'undefined') {
    colorProbeCtx = null;
    return null;
  }
  try {
    const canvas = document.createElement('canvas');
    canvas.width = 1;
    canvas.height = 1;
    colorProbeCtx = canvas.getContext('2d', { willReadFrequently: true });
  } catch {
    colorProbeCtx = null;
  }
  return colorProbeCtx;
}

export function resetColorProbeCache(): void {
  colorProbeCache.clear();
}

function cacheColorProbeResult(color: string, rgba: Rgba): Rgba {
  if (colorProbeCache.size >= COLOR_PROBE_CACHE_MAX_ENTRIES) {
    const oldest = colorProbeCache.keys().next().value;
    if (oldest !== undefined) colorProbeCache.delete(oldest);
  }
  colorProbeCache.set(color, rgba);
  return rgba;
}

function parseAlphaToken(raw: string | undefined): number {
  if (!raw) return 1;
  const trimmed = raw.trim();
  if (trimmed.endsWith('%')) {
    const pct = Number.parseFloat(trimmed);
    return Number.isFinite(pct) ? Math.max(0, Math.min(1, pct / 100)) : 1;
  }
  const num = Number.parseFloat(trimmed);
  return Number.isFinite(num) ? Math.max(0, Math.min(1, num)) : 1;
}

/** 将任意 CSS 颜色（hex / rgb / rgba / color(srgb ...) / oklch / color-mix）解析为 [0, 1] RGBA。 */
export function parseCssColorToRgba01(
  rawColor: string | null | undefined,
  fallback: Rgba = [0, 0.45, 0.86, 1],
): Rgba {
  if (!rawColor) return fallback;
  const color = rawColor.trim();
  if (!color || color === 'none') return fallback;
  if (color === 'transparent') return [0, 0, 0, 0];

  const cached = colorProbeCache.get(color);
  if (cached) {
    colorProbeCache.delete(color);
    colorProbeCache.set(color, cached);
    return cached;
  }

  const hex3 = color.match(/^#([0-9a-f])([0-9a-f])([0-9a-f])$/i);
  if (hex3) {
    return cacheColorProbeResult(color, [
      Number.parseInt(hex3[1] + hex3[1], 16) / 255,
      Number.parseInt(hex3[2] + hex3[2], 16) / 255,
      Number.parseInt(hex3[3] + hex3[3], 16) / 255,
      1,
    ]);
  }
  const hex6 = color.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})?$/i);
  if (hex6) {
    return cacheColorProbeResult(color, [
      Number.parseInt(hex6[1], 16) / 255,
      Number.parseInt(hex6[2], 16) / 255,
      Number.parseInt(hex6[3], 16) / 255,
      hex6[4] ? Number.parseInt(hex6[4], 16) / 255 : 1,
    ]);
  }
  const rgbMatch = color.match(
    /^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)(?:\s*[,/]\s*([\d.%]+))?\s*\)$/i,
  );
  if (rgbMatch) {
    return cacheColorProbeResult(color, [
      Math.max(0, Math.min(1, Number(rgbMatch[1]) / 255)),
      Math.max(0, Math.min(1, Number(rgbMatch[2]) / 255)),
      Math.max(0, Math.min(1, Number(rgbMatch[3]) / 255)),
      parseAlphaToken(rgbMatch[4]),
    ]);
  }
  const srgbMatch = color.match(
    /^color\(\s*srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)(?:\s*\/\s*([\d.%]+))?\s*\)$/i,
  );
  if (srgbMatch) {
    return cacheColorProbeResult(color, [
      Math.max(0, Math.min(1, Number(srgbMatch[1]))),
      Math.max(0, Math.min(1, Number(srgbMatch[2]))),
      Math.max(0, Math.min(1, Number(srgbMatch[3]))),
      parseAlphaToken(srgbMatch[4]),
    ]);
  }

  const probe = getColorProbeContext();
  if (probe) {
    try {
      // 双哨兵校验：HTML Canvas2D 规范对非法/不支持颜色静默忽略赋值；
      // 同一有效色不可能同时等于两个互斥哨兵，从而杜绝前一次探测残留 fillStyle 污染缓存。
      probe.fillStyle = '#010203';
      probe.fillStyle = color;
      const afterFirst = probe.fillStyle;
      probe.fillStyle = '#fefdfc';
      probe.fillStyle = color;
      const afterSecond = probe.fillStyle;
      if (afterFirst === '#010203' && afterSecond === '#fefdfc') {
        return fallback;
      }
      probe.clearRect(0, 0, 1, 1);
      probe.fillRect(0, 0, 1, 1);
      const px = probe.getImageData(0, 0, 1, 1).data;
      return cacheColorProbeResult(color, [px[0] / 255, px[1] / 255, px[2] / 255, px[3] / 255]);
    } catch {
      // 测试环境可能未实现 Canvas2D getImageData
    }
  }
  return fallback;
}

const rgbProjectionCache = new WeakMap<Rgba, Rgb>();

/** 将 CSS 颜色字符串解析为 [0, 1] RGB 三元组，结果按 RGBA 缓存引用复用。 */
export function parseCssColorToRgb01(
  rawColor: string | null | undefined,
  fallback: Rgb = [0.0, 0.45, 0.86],
): Rgb {
  if (!rawColor) return fallback;
  const trimmed = rawColor.trim();
  if (!trimmed || trimmed === 'transparent' || trimmed === 'none') return fallback;
  const rgba = parseCssColorToRgba01(trimmed, [fallback[0], fallback[1], fallback[2], 1]);
  if (rgba[3] <= 0.001) return fallback;
  const cached = rgbProjectionCache.get(rgba);
  if (cached) return cached;
  const rgb: Rgb = [rgba[0], rgba[1], rgba[2]];
  rgbProjectionCache.set(rgba, rgb);
  return rgb;
}

/** 将前景色 RGBA 按标准源覆盖公式混合至不透明底色 RGB。 */
export function compositeRgbaOverRgb(fg: Rgba, bg: Rgb): Rgb {
  const a = Math.max(0, Math.min(1, fg[3]));
  return [bg[0] * (1 - a) + fg[0] * a, bg[1] * (1 - a) + fg[1] * a, bg[2] * (1 - a) + fg[2] * a];
}

export function resolveCssColorValue(
  expr: string | null | undefined,
  element: Element | null,
  fallback: string,
): string {
  if (!expr) return fallback;
  const trimmed = expr.trim();
  if (!trimmed) return fallback;
  if (typeof window === 'undefined' || typeof getComputedStyle !== 'function') {
    return trimmed;
  }
  const varMatch = trimmed.match(/^var\(\s*(--[a-zA-Z0-9_-]+)(?:\s*,\s*([^)]+))?\s*\)$/);
  if (varMatch) {
    const target = element ?? document.documentElement;
    const resolved =
      getComputedStyle(target).getPropertyValue(varMatch[1]).trim() ||
      getComputedStyle(document.documentElement).getPropertyValue(varMatch[1]).trim();
    if (resolved) {
      return resolved.startsWith('var(')
        ? resolveCssColorValue(resolved, target, varMatch[2]?.trim() || fallback)
        : resolved;
    }
    return varMatch[2]?.trim() || fallback;
  }
  return trimmed;
}

export function resolveGlThemeContext(
  element: Element | null,
  accentExpr?: string,
): GlThemeContext {
  if (typeof document === 'undefined') {
    return { isDark: false, isVdsf: false, accentRgb: [0.0, 0.45, 0.86] };
  }
  const root = document.documentElement;
  const isVdsf = (root.dataset.theme ?? '') === 'vdsf-overdrive';
  const schemeAttr = root.dataset.scheme ?? '';
  const isDark =
    schemeAttr === 'dark'
      ? true
      : schemeAttr === 'light'
        ? false
        : root.classList.contains('dark') ||
          root.style.colorScheme === 'dark' ||
          (typeof window !== 'undefined' &&
            typeof window.matchMedia === 'function' &&
            window.matchMedia('(prefers-color-scheme: dark)').matches);

  const fallbackAccent = isVdsf ? (isDark ? '#22d3ee' : '#0891b2') : isDark ? '#54bbf0' : '#0062d1';
  const resolvedAccent = resolveCssColorValue(
    accentExpr ?? 'var(--color-accent-cyan)',
    element,
    fallbackAccent,
  );
  return {
    isDark,
    isVdsf,
    accentRgb: parseCssColorToRgb01(resolvedAccent, parseCssColorToRgb01(fallbackAccent)),
  };
}

/** 将主题/玻璃档位切换触发的纹理重捕推迟 2 帧，错开全页 CSS 重绘与 GPU 上传。 */
export function scheduleDoubleRafTask(cb: () => void): () => void {
  if (typeof requestAnimationFrame !== 'function') {
    let cancelled = false;
    queueMicrotask(() => {
      if (!cancelled) cb();
    });
    return () => {
      cancelled = true;
    };
  }
  let cancelled = false;
  let raf1Id: number | null = null;
  let raf2Id: number | null = null;
  raf1Id = requestAnimationFrame(() => {
    raf1Id = null;
    if (cancelled) return;
    raf2Id = requestAnimationFrame(() => {
      raf2Id = null;
      if (!cancelled) cb();
    });
  });
  return () => {
    cancelled = true;
    if (raf1Id !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(raf1Id);
      raf1Id = null;
    }
    if (raf2Id !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(raf2Id);
      raf2Id = null;
    }
  };
}

export function measureTrackOverlayGeometry(
  track: HTMLElement,
  variant: DropletMotionProfile,
  orientation: 'horizontal' | 'vertical',
): TrackOverlayGeometry | null {
  const trackRect = track.getBoundingClientRect();
  if (trackRect.width <= 0 || trackRect.height <= 0) return null;
  const viewportW =
    typeof window !== 'undefined' ? window.innerWidth || document.documentElement.clientWidth : 0;
  const scrollContainer = findNearestScrollContainer(track);
  const bleed = computeSafeBleed(trackRect, viewportW, variant, orientation, scrollContainer);
  let clipRect: { left: number; top: number; right: number; bottom: number } | null = null;
  if (scrollContainer) {
    const r = scrollContainer.getBoundingClientRect();
    const cLeft = scrollContainer.clientLeft || 0;
    const cTop = scrollContainer.clientTop || 0;
    const innerW = scrollContainer.clientWidth > 0 ? scrollContainer.clientWidth : r.width;
    const innerH = scrollContainer.clientHeight > 0 ? scrollContainer.clientHeight : r.height;
    clipRect = {
      left: r.left + cLeft,
      top: r.top + cTop,
      right: r.left + cLeft + innerW,
      bottom: r.top + cTop + innerH,
    };
  }
  return {
    bleed,
    canvasCssW: Math.max(1, Math.round(trackRect.width + bleed.bleedLeft + bleed.bleedRight)),
    canvasCssH: Math.max(1, Math.round(trackRect.height + bleed.bleedTop + bleed.bleedBottom)),
    overlayLeftCss: trackRect.left - bleed.bleedLeft,
    overlayTopCss: trackRect.top - bleed.bleedTop,
    clipRect,
  };
}

/** 监听最近滚动祖先的被动滚动事件，确保透镜飞行期间发生滚动时立即重同步视口坐标。 */
export function bindOverlayScrollSync(track: HTMLElement, onScroll: () => void): () => void {
  const scroller = findNearestScrollContainer(track);
  if (!scroller) return () => {};
  const handler = (): void => {
    onScroll();
  };
  scroller.addEventListener('scroll', handler, { passive: true });
  return () => {
    scroller.removeEventListener('scroll', handler);
  };
}

export function resolveTrackCornerRadiusPx(
  track: HTMLElement,
  variant: DropletMotionProfile,
): number {
  if (variant === 'dock' || track.dataset.shape === 'pill') return 9999;
  if (typeof window === 'undefined' || typeof getComputedStyle !== 'function') return 14;
  const target =
    track.querySelector('.lg-seg-thumb') ?? track.querySelector('.lg-seg-btn') ?? track;
  const parsed = Number.parseFloat(getComputedStyle(target).borderTopLeftRadius || '14');
  if (Number.isFinite(parsed) && parsed >= 999) return 9999;
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 14;
}

export function scheduleIdleTask(
  cb: () => void,
  timeoutMs: number,
  fallbackDelayMs: number,
): () => void {
  if (typeof window === 'undefined') return () => {};
  const win = window as Window & {
    requestIdleCallback?: (fn: () => void, opts?: { timeout?: number }) => number;
    cancelIdleCallback?: (id: number) => void;
  };
  if (typeof win.requestIdleCallback === 'function') {
    const id = win.requestIdleCallback(cb, { timeout: timeoutMs });
    return () => {
      win.cancelIdleCallback?.(id);
    };
  }
  const timer = setTimeout(cb, fallbackDelayMs);
  return () => {
    clearTimeout(timer);
  };
}

export function scheduleDeferredGlRecapture(options: {
  canRun: () => boolean;
  isBusy: () => boolean;
  onCapture: () => void;
  onDone: () => void;
}): () => void {
  let idleCancel: (() => void) | null = null;
  const cancelDoubleRaf = scheduleDoubleRafTask(() => {
    if (!options.canRun()) {
      options.onDone();
      return;
    }
    if (options.isBusy()) {
      idleCancel = scheduleIdleTask(
        () => {
          idleCancel = null;
          options.onDone();
          if (options.canRun() && !options.isBusy()) options.onCapture();
        },
        950,
        240,
      );
      return;
    }
    options.onDone();
    options.onCapture();
  });
  return () => {
    cancelDoubleRaf();
    idleCancel?.();
    idleCancel = null;
  };
}

/** 透镜遥测边沿门控器：仅在状态切换与关键峰值推进时透传遥测，缓存 dataset 写入。 */
export class DropletTelemetryGate {
  private lastGlActive = false;
  private activeFlightFrames = 0;
  private reportedHighAlpha = false;
  private peakReportedScaleX = 1;
  private peakReportedScaleY = 1;
  private peakReportedDispersion = 0;
  private lastCanvasEngine: OpticalEngineKind | '' = '';
  private lastCanvasReady = '';
  private lastCanvasErrors = '';

  get isGlActive(): boolean {
    return this.lastGlActive;
  }

  resetCanvasCache(): void {
    this.lastCanvasEngine = '';
    this.lastCanvasReady = '';
    this.lastCanvasErrors = '';
  }

  syncCanvasEngineMeta(
    canvasEl: HTMLCanvasElement | null,
    engineKind: OpticalEngineKind,
    glReady: boolean,
    glErrors: number,
  ): void {
    if (!canvasEl) return;
    const readyStr = glReady ? '1' : '0';
    const errStr = String(glErrors);
    if (this.lastCanvasEngine !== engineKind) {
      this.lastCanvasEngine = engineKind;
      canvasEl.dataset.opticalEngine = engineKind;
    }
    if (this.lastCanvasReady !== readyStr) {
      this.lastCanvasReady = readyStr;
      canvasEl.dataset.glReady = readyStr;
    }
    if (this.lastCanvasErrors !== errStr) {
      this.lastCanvasErrors = errStr;
      canvasEl.dataset.glErrors = errStr;
    }
  }

  step(
    canvasEl: HTMLCanvasElement | null,
    params: {
      engineKind: OpticalEngineKind;
      glReady: boolean;
      glErrors: number;
      glActive: boolean;
      alpha: number;
      scaleX: number;
      scaleY: number;
      dispersionGain: number;
      forceEmit?: boolean;
    },
  ): boolean {
    const activeChanged = params.glActive !== this.lastGlActive;
    let shouldEmit = Boolean(params.forceEmit) || activeChanged;

    if (params.glActive) {
      this.activeFlightFrames += 1;
      if (
        activeChanged ||
        (!this.reportedHighAlpha && params.alpha > 0.5) ||
        params.scaleX > this.peakReportedScaleX + 0.02 ||
        params.scaleY > this.peakReportedScaleY + 0.02 ||
        params.dispersionGain > this.peakReportedDispersion + 0.04 ||
        this.activeFlightFrames === 3
      ) {
        shouldEmit = true;
        if (params.alpha > 0.5) this.reportedHighAlpha = true;
        if (params.scaleX > this.peakReportedScaleX) this.peakReportedScaleX = params.scaleX;
        if (params.scaleY > this.peakReportedScaleY) this.peakReportedScaleY = params.scaleY;
        if (params.dispersionGain > this.peakReportedDispersion) {
          this.peakReportedDispersion = params.dispersionGain;
        }
      }
    } else {
      this.activeFlightFrames = 0;
      this.reportedHighAlpha = false;
      this.peakReportedScaleX = 1;
      this.peakReportedScaleY = 1;
      this.peakReportedDispersion = 0;
    }

    this.lastGlActive = params.glActive;
    if (canvasEl && activeChanged) {
      canvasEl.dataset.glActive = params.glActive ? '1' : '0';
    }
    this.syncCanvasEngineMeta(canvasEl, params.engineKind, params.glReady, params.glErrors);
    return shouldEmit;
  }
}

/**
 * 高 DPI 精确选项绘制管线（`paintOptions`）。
 *
 * 移植自 `bilalgursen/liquid-glass` 的 `glass-lens.tsx`（MIT License，
 * commit `64e81488d06060c6e5d3a4625a25d8fcf31afc0b`，见 `LICENSE-UPSTREAM-MIT.txt`）：
 * - 按原生 `devicePixelRatio`（支持 Retina 2x 与移动端 2.625x–3x）光栅化轨道与选项内容；
 * - 真实保留每个元素与文字节点的 DOM 计算色、字号、字重、`letterSpacing`、`textTransform`
 *   与精确 `fontBoundingBoxAscent`/`Descent` 基线，杜绝强制覆盖强调色造成的落位闪色；
 * - 同步绘制内联 SVG 矢量路径，首帧即清晰呈现无异步空白；
 * - 同时采样真实静息胶囊（`.lg-seg-thumb`）合色与细边，保证归位 `uFrost -> 1` 零跳变衔接。
 */

import type { DropletMotionProfile } from '../spring-physics';
import {
  compositeRgbaOverRgb,
  parseCssColorToRgb01,
  parseCssColorToRgba01,
  resolveCssColorValue,
  resolveGlThemeContext,
} from './geometry';
import {
  type CanvasBleedMetrics,
  type CapturedSegmentTextures,
  type LensMode,
  MAX_DEVICE_PIXEL_RATIO,
  type Rgb,
  type Rgba,
} from './types';

function isVisibleColor(color: string | null | undefined): boolean {
  if (!color) return false;
  const trimmed = color.trim().toLowerCase();
  if (!trimmed || trimmed === 'transparent' || trimmed === 'none') return false;
  if (/rgba\([^)]*,\s*0(?:\.0+)?\s*\)$/.test(trimmed)) return false;
  if (/\/\s*0(?:\.0+)?%?\s*\)$/.test(trimmed)) return false;
  return true;
}

function rgb01ToCss(rgb: Rgb): string {
  const r = Math.max(0, Math.min(255, Math.round(rgb[0] * 255)));
  const g = Math.max(0, Math.min(255, Math.round(rgb[1] * 255)));
  const b = Math.max(0, Math.min(255, Math.round(rgb[2] * 255)));
  return `rgb(${r}, ${g}, ${b})`;
}

/**
 * 自底向上合成轨道祖先链上的半透明表面（如桌面侧栏 `.studio-glass-chrome` 或原生玻璃侧栏），
 * 避免半透明 `<aside>` 被跳过后误落回底层窗口背景导致裸轨（`bare=true`）落位色差。
 */
function resolveBackingSurfaceRgb(
  startEl: Element | null,
  fallbackCss: string,
  fallbackRgb: Rgb,
): { css: string; rgb: Rgb } {
  if (typeof window === 'undefined' || typeof getComputedStyle !== 'function') {
    const rgb = parseCssColorToRgb01(fallbackCss, fallbackRgb);
    return { css: rgb01ToCss(rgb), rgb };
  }
  const translucentLayers: Rgba[] = [];
  let baseRgb: Rgb | null = null;
  let el: Element | null = startEl;
  for (let depth = 0; el && depth < 10; depth += 1) {
    const bg = getComputedStyle(el).backgroundColor;
    if (isVisibleColor(bg)) {
      const rgba = resolveAnyCssColorToRgba01(bg, [0, 0, 0, 0]);
      if (rgba[3] > 0.92) {
        baseRgb = [rgba[0], rgba[1], rgba[2]];
        break;
      }
      if (rgba[3] > 0.02) {
        translucentLayers.push(rgba);
      }
    }
    el = el.parentElement;
  }
  let composited = baseRgb ?? parseCssColorToRgb01(fallbackCss, fallbackRgb);
  for (let i = translucentLayers.length - 1; i >= 0; i -= 1) {
    composited = compositeRgbaOverRgb(translucentLayers[i], composited);
  }
  return { css: rgb01ToCss(composited), rgb: composited };
}

/**
 * 在 `.lg-seg-thumb` 尚未挂载（如 `value === null` 跨组切换首帧）时，
 * 精确复现 `.lg-seg-thumb-liquid` 的强调色混合公式，消除静息丸落位色差。
 */
function resolveFallbackRestingThumbRgb(
  trackEl: HTMLElement,
  accentExpr: string,
  accentRgb: Rgb,
  isDark: boolean,
  trackRgb: Rgb,
): Rgb {
  const resolvedAccent = resolveCssColorValue(accentExpr, trackEl, isDark ? '#67d5f7' : '#0062d1');
  if (isDark) {
    const alpha = 0.06 + 0.94 * 0.12;
    const analytical: Rgba = [
      (0.06 * accentRgb[0] + 0.94 * 0.12) / alpha,
      (0.06 * accentRgb[1] + 0.94 * 0.12) / alpha,
      (0.06 * accentRgb[2] + 0.94 * 0.12) / alpha,
      alpha,
    ];
    const mixed = resolveAnyCssColorToRgba01(
      `color-mix(in oklab, ${resolvedAccent} 6%, rgba(255, 255, 255, 0.12))`,
      analytical,
    );
    return compositeRgbaOverRgb(mixed[3] > 0.01 ? mixed : analytical, trackRgb);
  }
  const alpha = 0.045 + 0.955 * 0.9;
  const analytical: Rgba = [
    (0.045 * accentRgb[0] + 0.955 * 0.9) / alpha,
    (0.045 * accentRgb[1] + 0.955 * 0.9) / alpha,
    (0.045 * accentRgb[2] + 0.955 * 0.9) / alpha,
    alpha,
  ];
  const mixed = resolveAnyCssColorToRgba01(
    `color-mix(in oklab, ${resolvedAccent} 4.5%, rgba(255, 255, 255, 0.9))`,
    analytical,
  );
  return compositeRgbaOverRgb(mixed[3] > 0.01 ? mixed : analytical, trackRgb);
}

function drawRoundedBox(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  radius: number,
): void {
  const r = Math.max(0, Math.min(radius, w * 0.5, h * 0.5));
  ctx.beginPath();
  if (typeof ctx.roundRect === 'function') {
    ctx.roundRect(x, y, w, h, r);
  } else {
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
  }
  ctx.closePath();
}

function parsePoints(raw: string | null): Array<[number, number]> {
  if (!raw) return [];
  const nums = raw
    .trim()
    .split(/[\s,]+/)
    .map((v) => Number.parseFloat(v))
    .filter((n) => Number.isFinite(n));
  const out: Array<[number, number]> = [];
  for (let i = 0; i + 1 < nums.length; i += 2) {
    out.push([nums[i], nums[i + 1]]);
  }
  return out;
}

/** 同步将内联 SVG 矢量图元光栅化到高 DPI Canvas2D（零异步 Image.onload 首帧缺失）。 */
function paintSvgSync(
  ctx: CanvasRenderingContext2D,
  svg: SVGSVGElement,
  x: number,
  y: number,
  w: number,
  h: number,
  color: string,
): void {
  let vbX = 0;
  let vbY = 0;
  let vbW = w;
  let vbH = h;
  const vbAttr = svg.getAttribute('viewBox');
  if (vbAttr) {
    const parts = vbAttr
      .trim()
      .split(/[\s,]+/)
      .map((p) => Number.parseFloat(p));
    if (
      parts.length === 4 &&
      parts.every((n) => Number.isFinite(n)) &&
      parts[2] > 0 &&
      parts[3] > 0
    ) {
      [vbX, vbY, vbW, vbH] = parts;
    }
  }

  ctx.save();
  ctx.translate(x, y);
  ctx.scale(w / vbW, h / vbH);
  ctx.translate(-vbX, -vbY);

  for (const el of svg.querySelectorAll('path, circle, ellipse, rect, line, polyline, polygon')) {
    const tag = el.tagName.toLowerCase();
    const cs = typeof getComputedStyle === 'function' ? getComputedStyle(el) : null;
    const rawStroke = el.getAttribute('stroke') ?? svg.getAttribute('stroke') ?? '';
    const rawFill = el.getAttribute('fill') ?? svg.getAttribute('fill') ?? '';
    const strokeVal =
      rawStroke === 'currentColor'
        ? color
        : cs?.stroke && cs.stroke !== 'none'
          ? cs.stroke
          : rawStroke;
    const fillVal =
      rawFill === 'currentColor' ? color : cs?.fill && cs.fill !== 'none' ? cs.fill : rawFill;
    const hasStroke = Boolean(strokeVal && strokeVal !== 'none');
    const hasFill = Boolean(fillVal && fillVal !== 'none');
    if (!hasStroke && !hasFill) continue;

    const sw = Number.parseFloat(
      cs?.strokeWidth || el.getAttribute('stroke-width') || svg.getAttribute('stroke-width') || '2',
    );
    const opacity = Number.parseFloat(cs?.opacity ?? el.getAttribute('opacity') ?? '1');
    const strokeOpacity = Number.parseFloat(
      el.getAttribute('stroke-opacity') ?? cs?.strokeOpacity ?? '1',
    );
    const fillOpacity = Number.parseFloat(
      el.getAttribute('fill-opacity') ?? cs?.fillOpacity ?? '1',
    );

    ctx.lineWidth = Number.isFinite(sw) && sw > 0 ? sw : 2;
    ctx.lineCap = (cs?.strokeLinecap ||
      el.getAttribute('stroke-linecap') ||
      'round') as CanvasLineCap;
    ctx.lineJoin = (cs?.strokeLinejoin ||
      el.getAttribute('stroke-linejoin') ||
      'round') as CanvasLineJoin;

    const commit = (pathObj?: Path2D): void => {
      if (hasFill) {
        ctx.globalAlpha = Math.max(0, Math.min(1, opacity * fillOpacity));
        ctx.fillStyle = fillVal;
        if (pathObj) ctx.fill(pathObj);
        else ctx.fill();
      }
      if (hasStroke) {
        ctx.globalAlpha = Math.max(0, Math.min(1, opacity * strokeOpacity));
        ctx.strokeStyle = strokeVal;
        if (pathObj) ctx.stroke(pathObj);
        else ctx.stroke();
      }
    };

    if (tag === 'path') {
      const d = el.getAttribute('d');
      if (d && typeof Path2D !== 'undefined') commit(new Path2D(d));
    } else if (tag === 'circle') {
      ctx.beginPath();
      ctx.arc(
        Number.parseFloat(el.getAttribute('cx') || '0') || 0,
        Number.parseFloat(el.getAttribute('cy') || '0') || 0,
        Math.max(0, Number.parseFloat(el.getAttribute('r') || '0') || 0),
        0,
        Math.PI * 2,
      );
      commit();
    } else if (tag === 'ellipse') {
      ctx.beginPath();
      ctx.ellipse(
        Number.parseFloat(el.getAttribute('cx') || '0') || 0,
        Number.parseFloat(el.getAttribute('cy') || '0') || 0,
        Math.max(0, Number.parseFloat(el.getAttribute('rx') || '0') || 0),
        Math.max(0, Number.parseFloat(el.getAttribute('ry') || '0') || 0),
        0,
        0,
        Math.PI * 2,
      );
      commit();
    } else if (tag === 'rect') {
      drawRoundedBox(
        ctx,
        Number.parseFloat(el.getAttribute('x') || '0') || 0,
        Number.parseFloat(el.getAttribute('y') || '0') || 0,
        Number.parseFloat(el.getAttribute('width') || '0') || 0,
        Number.parseFloat(el.getAttribute('height') || '0') || 0,
        Number.parseFloat(el.getAttribute('rx') || el.getAttribute('ry') || '0') || 0,
      );
      commit();
    } else if (tag === 'line') {
      ctx.beginPath();
      ctx.moveTo(
        Number.parseFloat(el.getAttribute('x1') || '0') || 0,
        Number.parseFloat(el.getAttribute('y1') || '0') || 0,
      );
      ctx.lineTo(
        Number.parseFloat(el.getAttribute('x2') || '0') || 0,
        Number.parseFloat(el.getAttribute('y2') || '0') || 0,
      );
      commit();
    } else if (tag === 'polyline' || tag === 'polygon') {
      const pts = parsePoints(el.getAttribute('points'));
      if (pts.length > 0) {
        ctx.beginPath();
        ctx.moveTo(pts[0][0], pts[0][1]);
        for (let i = 1; i < pts.length; i += 1) ctx.lineTo(pts[i][0], pts[i][1]);
        if (tag === 'polygon') ctx.closePath();
        commit();
      }
    }
  }

  ctx.restore();
}

function applyTextTransform(raw: string, transform: string): string {
  if (transform !== 'uppercase' && transform !== 'lowercase') return raw;
  let lang: string | undefined;
  try {
    const docLang = document.documentElement.lang;
    if (docLang) lang = Intl.getCanonicalLocales(docLang)[0];
  } catch {
    // 非法语言标记时退回默认规则
  }
  return transform === 'uppercase' ? raw.toLocaleUpperCase(lang) : raw.toLocaleLowerCase(lang);
}

function shouldSkipPaintElement(el: Element): boolean {
  if (el instanceof HTMLCanvasElement) return true;
  if (el.hasAttribute('data-glass-highlight')) return true;
  if (el.classList.contains('lg-seg-thumb') || el.classList.contains('lg-seg-hover-pill')) {
    return true;
  }
  return false;
}

let colorProbeCtx: CanvasRenderingContext2D | null = null;
const resolvedColorRgbaCache = new Map<string, Rgba>();

/**
 * 将含 CSS Color 4（如 `color-mix(in oklab, ...)`、`oklab(...)`）的真实计算色解析为精确 sRGB [0..1] RGBA。
 * 仅在场景纹理捕获（冷路径）调用且命中内存缓存，绝不进入逐帧渲染热路径。
 */
function resolveAnyCssColorToRgba01(cssColor: string | undefined | null, fallback: Rgba): Rgba {
  if (!cssColor) return fallback;
  const trimmed = cssColor.trim();
  if (!trimmed) return fallback;
  const cached = resolvedColorRgbaCache.get(trimmed);
  if (cached) return cached;
  if (/^(rgba?\(|#)/i.test(trimmed)) {
    const fast = parseCssColorToRgba01(trimmed, fallback);
    if (resolvedColorRgbaCache.size >= 128) resolvedColorRgbaCache.clear();
    resolvedColorRgbaCache.set(trimmed, fast);
    return fast;
  }
  if (typeof document !== 'undefined') {
    try {
      if (!colorProbeCtx) {
        const probe = document.createElement('canvas');
        probe.width = 1;
        probe.height = 1;
        colorProbeCtx = probe.getContext('2d', { willReadFrequently: true });
      }
      if (colorProbeCtx) {
        colorProbeCtx.clearRect(0, 0, 1, 1);
        colorProbeCtx.fillStyle = trimmed;
        colorProbeCtx.fillRect(0, 0, 1, 1);
        const data = colorProbeCtx.getImageData(0, 0, 1, 1).data;
        const resolved: Rgba = [data[0] / 255, data[1] / 255, data[2] / 255, data[3] / 255];
        if (resolvedColorRgbaCache.size >= 128) resolvedColorRgbaCache.clear();
        resolvedColorRgbaCache.set(trimmed, resolved);
        return resolved;
      }
    } catch {
      // 无 2D Canvas 像素探针环境（如 happy-dom）回退到字符串解析
    }
  }
  return parseCssColorToRgba01(trimmed, fallback);
}

/**
 * 移植自上游 `glass-lens.tsx` 的 `paintOptions`：
 * 一次 DOM 遍历将轨道/按钮壳体背景绘入 `back`、将文字/矢量图标/内部指示条单次绘入 `front`，
 * 彻底避免双层抗锯齿叠加发粗，保持原生 2×/3× Retina 字体锐利度与边缘折射相位一致。
 */
export function paintOptions(
  back: CanvasRenderingContext2D | null,
  front: CanvasRenderingContext2D | null,
  root: HTMLElement,
  originLeft: number,
  originTop: number,
  frontColorOverride?: string,
): void {
  const range = typeof document.createRange === 'function' ? document.createRange() : null;

  const paintBox = (
    ctx: CanvasRenderingContext2D,
    st: CSSStyleDeclaration,
    x: number,
    y: number,
    w: number,
    h: number,
  ): void => {
    const fill = st.backgroundColor;
    const bw = st.borderTopStyle === 'none' ? 0 : Number.parseFloat(st.borderTopWidth) || 0;
    const line = bw > 0 ? st.borderTopColor : '';
    const hasFill = isVisibleColor(fill);
    const hasLine = isVisibleColor(line);
    if (!hasFill && !hasLine) return;
    const rawR = st.borderTopLeftRadius || '0';
    const radius = rawR.endsWith('%')
      ? (Math.min(w, h) * (Number.parseFloat(rawR) || 0)) / 100
      : Math.min(Number.parseFloat(rawR) || 0, w * 0.5, h * 0.5);
    if (hasFill) {
      drawRoundedBox(ctx, x, y, w, h, radius);
      ctx.fillStyle = fill;
      ctx.fill();
    }
    if (hasLine) {
      drawRoundedBox(
        ctx,
        x + bw * 0.5,
        y + bw * 0.5,
        Math.max(0, w - bw),
        Math.max(0, h - bw),
        Math.max(0, radius - bw * 0.5),
      );
      ctx.lineWidth = bw;
      ctx.strokeStyle = line;
      ctx.stroke();
    }
  };

  const walk = (el: Element, insideButton: boolean, insideDisabledButton: boolean): void => {
    if (shouldSkipPaintElement(el)) return;
    const st = getComputedStyle(el);
    if (st.display === 'none' || st.visibility === 'hidden' || Number(st.opacity) <= 0.01) return;
    const r = el.getBoundingClientRect();
    const x = r.left - originLeft;
    const y = r.top - originTop;
    const isButton =
      el.tagName === 'BUTTON' ||
      el.getAttribute('role') === 'radio' ||
      el.getAttribute('role') === 'tab';
    const inBtn = insideButton || isButton;
    const isDisabledBtn =
      insideDisabledButton ||
      (isButton &&
        ((el as HTMLButtonElement).disabled || el.getAttribute('aria-disabled') === 'true'));
    const effectiveFrontColor =
      frontColorOverride && inBtn && !isDisabledBtn ? frontColorOverride : st.color;

    if (el instanceof SVGSVGElement) {
      if (r.width < 1 || r.height < 1) return;
      if (front) paintSvgSync(front, el, x, y, r.width, r.height, effectiveFrontColor);
      else if (back) paintSvgSync(back, el, x, y, r.width, r.height, st.color);
      return;
    }

    if (st.display !== 'contents' && r.width > 1 && r.height > 1) {
      if (back && (!insideButton || isButton)) {
        paintBox(back, st, x, y, r.width, r.height);
      }
      // 按钮内部的小型装饰丸/强度指示条仅单次绘入 front，避免双层叠绘与发粗
      if (front && insideButton && !isButton) {
        paintBox(front, st, x, y, r.width, r.height);
      } else if (back && !front && insideButton && !isButton) {
        paintBox(back, st, x, y, r.width, r.height);
      }
    }

    for (const n of el.childNodes) {
      if (n instanceof Element) {
        walk(n, inBtn, isDisabledBtn);
      } else if (n.nodeType === Node.TEXT_NODE) {
        const rawText = (n.textContent ?? '').replace(/\s+/g, ' ').trim();
        if (!rawText) continue;
        let box = r;
        if (range) {
          try {
            range.selectNodeContents(n);
            const mr = range.getBoundingClientRect();
            if (mr.width >= 1 && mr.height >= 1) box = mr;
          } catch {
            // 退回父元素盒坐标
          }
        }
        if (box.width < 1) continue;
        const text = applyTextTransform(rawText, st.textTransform);
        const font = `${st.fontStyle || 'normal'} ${st.fontWeight || '500'} ${st.fontSize || '12px'} ${st.fontFamily || 'system-ui, -apple-system, sans-serif'}`;
        const letterSpacing = st.letterSpacing === 'normal' ? '0px' : st.letterSpacing;

        const targetCtx = front ?? back;
        if (targetCtx) {
          targetCtx.save();
          targetCtx.font = font;
          if ('letterSpacing' in targetCtx) {
            (targetCtx as CanvasRenderingContext2D & { letterSpacing: string }).letterSpacing =
              letterSpacing;
          }
          targetCtx.textAlign = 'left';
          targetCtx.fillStyle = (front ? effectiveFrontColor : st.color) || '#111318';
          const mt = targetCtx.measureText(text);
          const hasFontMetrics =
            typeof mt.fontBoundingBoxAscent === 'number' &&
            typeof mt.fontBoundingBoxDescent === 'number' &&
            mt.fontBoundingBoxAscent + mt.fontBoundingBoxDescent > 0;
          if (hasFontMetrics) {
            targetCtx.textBaseline = 'alphabetic';
            const baselineY =
              box.top -
              originTop +
              (box.height - mt.fontBoundingBoxAscent - mt.fontBoundingBoxDescent) * 0.5 +
              mt.fontBoundingBoxAscent;
            targetCtx.fillText(text, box.left - originLeft, baselineY);
          } else {
            targetCtx.textBaseline = 'middle';
            targetCtx.fillText(text, box.left - originLeft, box.top - originTop + box.height * 0.5);
          }
          targetCtx.restore();
        }
      }
    }
  };

  walk(root, false, false);
}

/** 同步捕获高 DPI 双层场景纹理（`backCanvas` + `frontCanvas`）与真实静息胶囊颜色。 */
export function captureSegmentSceneTextures(options: {
  trackEl: HTMLElement;
  buttonEls: ReadonlyArray<HTMLButtonElement | null>;
  bleed: CanvasBleedMetrics;
  variant: DropletMotionProfile;
  bare: boolean;
  accentExpr: string;
  lensMode?: LensMode;
  dpr?: number;
}): CapturedSegmentTextures | null {
  if (typeof document === 'undefined' || typeof window === 'undefined') return null;
  const { trackEl, bleed, variant, bare, accentExpr, lensMode } = options;
  const trackRect = trackEl.getBoundingClientRect();
  if (trackRect.width <= 0 || trackRect.height <= 0) return null;

  const dpr = Math.max(
    1,
    Math.min(MAX_DEVICE_PIXEL_RATIO, options.dpr ?? (window.devicePixelRatio || 1)),
  );
  const cssWidth = Math.max(1, Math.round(trackRect.width + bleed.bleedLeft + bleed.bleedRight));
  const cssHeight = Math.max(1, Math.round(trackRect.height + bleed.bleedTop + bleed.bleedBottom));
  const originLeft = trackRect.left - bleed.bleedLeft;
  const originTop = trackRect.top - bleed.bleedTop;

  const themeCtx = resolveGlThemeContext(trackEl, accentExpr);
  const studioBg = resolveCssColorValue(
    'var(--color-studio-bg)',
    trackEl,
    themeCtx.isDark ? '#14161c' : '#f2f2f7',
  );
  const studioSurface = resolveCssColorValue(
    'var(--color-studio-surface)',
    trackEl,
    themeCtx.isDark ? '#231f30' : '#f5f6fa',
  );
  const studioPanel = resolveCssColorValue(
    'var(--color-studio-panel)',
    trackEl,
    themeCtx.isDark ? '#22242c' : '#ffffff',
  );
  const defaultSurfaceRgb: Rgb = themeCtx.isDark ? [0.1, 0.11, 0.14] : [0.95, 0.95, 0.97];
  const backingSurface =
    variant === 'dock'
      ? {
          css: studioBg,
          rgb: parseCssColorToRgb01(studioBg, defaultSurfaceRgb),
        }
      : resolveBackingSurfaceRgb(
          trackEl.parentElement,
          bare ? studioSurface : studioPanel,
          defaultSurfaceRgb,
        );
  const outerBgCss = backingSurface.css;
  const surfaceRgb = backingSurface.rgb;

  const capsuleEl: Element =
    bare && variant === 'dock'
      ? (trackEl.closest('.mobile-bottom-dock-capsule') ?? trackEl.parentElement ?? trackEl)
      : trackEl;
  const capStyle = typeof getComputedStyle === 'function' ? getComputedStyle(capsuleEl) : null;
  const trackBgRgba = resolveAnyCssColorToRgba01(
    capStyle?.backgroundColor,
    themeCtx.isDark ? [0.13, 0.14, 0.18, 0.8] : [0.92, 0.93, 0.96, 0.65],
  );
  const panelRgb = parseCssColorToRgb01(
    studioPanel,
    themeCtx.isDark ? [0.15, 0.16, 0.2] : [1, 1, 1],
  );
  const dockBackingRgb: Rgb =
    variant === 'dock'
      ? [
          surfaceRgb[0] * 0.45 + panelRgb[0] * 0.55,
          surfaceRgb[1] * 0.45 + panelRgb[1] * 0.55,
          surfaceRgb[2] * 0.45 + panelRgb[2] * 0.55,
        ]
      : surfaceRgb;
  const baseTrackRgb = compositeRgbaOverRgb(trackBgRgba, dockBackingRgb);
  // 还原 .mobile-bottom-dock-capsule 顶向微光渐变对静息胶囊合色的轻微提亮，消除深/浅色落位色差。
  const trackRgb =
    variant === 'dock'
      ? compositeRgbaOverRgb([1, 1, 1, themeCtx.isDark ? 0.05 : 0.14], baseTrackRgb)
      : baseTrackRgb;

  const thumbEl = trackEl.querySelector<HTMLElement>('.lg-seg-thumb');
  const thumbStyle =
    thumbEl && typeof getComputedStyle === 'function' ? getComputedStyle(thumbEl) : null;
  let restingThumbRgb: Rgb;
  if (thumbStyle && isVisibleColor(thumbStyle.backgroundColor)) {
    const thumbRgba = resolveAnyCssColorToRgba01(
      thumbStyle.backgroundColor,
      themeCtx.isDark ? [1, 1, 1, 0.16] : [1, 1, 1, 0.92],
    );
    restingThumbRgb = compositeRgbaOverRgb(thumbRgba, trackRgb);
  } else if (variant === 'dock') {
    restingThumbRgb = compositeRgbaOverRgb(
      themeCtx.isDark ? [1, 1, 1, 0.14] : [0.067, 0.075, 0.094, 0.065],
      trackRgb,
    );
  } else {
    restingThumbRgb = resolveFallbackRestingThumbRgb(
      trackEl,
      accentExpr,
      themeCtx.accentRgb,
      themeCtx.isDark,
      trackRgb,
    );
  }

  const restingBorderRgba: Rgba =
    variant === 'dock'
      ? [0, 0, 0, 0]
      : themeCtx.isDark
        ? [1, 1, 1, 0.1]
        : [0.067, 0.075, 0.094, 0.06];

  const pixelW = Math.max(1, Math.round(cssWidth * dpr));
  const pixelH = Math.max(1, Math.round(cssHeight * dpr));

  const backCanvas = document.createElement('canvas');
  backCanvas.width = pixelW;
  backCanvas.height = pixelH;
  const backCtx = backCanvas.getContext('2d');

  const frontCanvas = document.createElement('canvas');
  frontCanvas.width = pixelW;
  frontCanvas.height = pixelH;
  const frontCtx = frontCanvas.getContext('2d');

  if (backCtx) {
    backCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
    backCtx.fillStyle = outerBgCss;
    backCtx.fillRect(0, 0, cssWidth, cssHeight);

    // 移动端 bare dock：先绘出外层悬浮药丸底板，确保边缘折光可见完整胶囊质感
    if (bare && variant === 'dock' && capsuleEl !== trackEl && capStyle) {
      const capRect = capsuleEl.getBoundingClientRect();
      const capR = Math.min(
        Number.parseFloat(capStyle.borderTopLeftRadius || '999') || 999,
        capRect.width * 0.5,
        capRect.height * 0.5,
      );
      if (isVisibleColor(capStyle.backgroundColor)) {
        drawRoundedBox(
          backCtx,
          capRect.left - originLeft,
          capRect.top - originTop,
          capRect.width,
          capRect.height,
          capR,
        );
        backCtx.fillStyle = capStyle.backgroundColor;
        backCtx.fill();
        const sheenGrad = backCtx.createLinearGradient(
          0,
          capRect.top - originTop,
          0,
          capRect.top - originTop + capRect.height,
        );
        sheenGrad.addColorStop(
          0,
          themeCtx.isDark ? 'rgba(255, 255, 255, 0.14)' : 'rgba(255, 255, 255, 0.44)',
        );
        sheenGrad.addColorStop(
          0.48,
          themeCtx.isDark ? 'rgba(255, 255, 255, 0.02)' : 'rgba(255, 255, 255, 0.08)',
        );
        sheenGrad.addColorStop(1, 'rgba(255, 255, 255, 0)');
        backCtx.fillStyle = sheenGrad;
        backCtx.fill();
      }
      const capBw =
        capStyle.borderTopStyle === 'none' ? 0 : Number.parseFloat(capStyle.borderTopWidth) || 0;
      if (capBw > 0 && isVisibleColor(capStyle.borderTopColor)) {
        drawRoundedBox(
          backCtx,
          capRect.left - originLeft + capBw * 0.5,
          capRect.top - originTop + capBw * 0.5,
          Math.max(0, capRect.width - capBw),
          Math.max(0, capRect.height - capBw),
          Math.max(0, capR - capBw * 0.5),
        );
        backCtx.lineWidth = capBw;
        backCtx.strokeStyle = capStyle.borderTopColor;
        backCtx.stroke();
      }
    }
  }
  if (frontCtx) {
    frontCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  // 上游 GlassTabBar 策略：`tabLens` 模式下前景文字/图标统一以激活强调色绘入 uFront，
  // 使透镜滑过任意未选中 Tab 时能实时以强调色点亮镜内图标与文字，落位 1:1 零闪色。
  const tabAccentColor =
    lensMode === 'tab'
      ? resolveCssColorValue(accentExpr, trackEl, themeCtx.isDark ? '#67d5f7' : '#0062d1')
      : undefined;
  paintOptions(backCtx, frontCtx, trackEl, originLeft, originTop, tabAccentColor);

  return {
    backCanvas,
    frontCanvas,
    cssWidth,
    cssHeight,
    dpr,
    restingThumbRgb,
    surfaceRgb,
    trackRgb,
    restingBorderRgba,
  };
}

import { resolveCssColorValue } from './geometry';

export interface DrawCircleOp {
  kind: 'circle';
  x: number;
  y: number;
  r: number;
  color: string;
}

export interface SvgGradientStop {
  offset: number;
  color: string;
  opacity: number;
}

export interface SvgLinearGradientDef {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  stops: SvgGradientStop[];
}

export interface DrawSvgShapeOp {
  kind: 'svg-shape';
  shapeTag: string;
  svgX: number;
  svgY: number;
  scaleX: number;
  scaleY: number;
  vbX: number;
  vbY: number;
  vbW: number;
  vbH: number;
  d?: string;
  attrs: Record<string, number>;
  points?: Array<[number, number]>;
  stroke: string;
  fill: string;
  strokeWidth: number;
  strokeLinecap: CanvasLineCap;
  strokeLinejoin: CanvasLineJoin;
  strokeDasharray: number[];
  strokeOpacity: number;
  fillOpacity: number;
  opacity: number;
  usesCurrentColor: boolean;
  disabled: boolean;
  gradients: Map<string, SvgLinearGradientDef>;
}

export interface DrawTextOp {
  kind: 'text';
  text: string;
  x: number;
  y: number;
  h: number;
  clipX: number;
  clipY: number;
  clipW: number;
  clipH: number;
  font: string;
  color: string;
  role: 'primary' | 'secondary' | 'disabled';
}

export type SceneDrawOp = DrawCircleOp | DrawSvgShapeOp | DrawTextOp;

export interface CapsuleLayer0 {
  outerBg: string;
  capsuleX: number;
  capsuleY: number;
  capsuleW: number;
  capsuleH: number;
  capsuleRadius: number;
  capsuleFill: string;
  capsuleBorder: string;
  capsuleBorderWidth: number;
  isDark: boolean;
}

export function isColorTransparent(color: string | null | undefined): boolean {
  if (!color) return true;
  const trimmed = color.trim().toLowerCase();
  if (!trimmed || trimmed === 'transparent' || trimmed === 'none') return true;
  const rgba = trimmed.match(/^rgba\(\s*[\d.]+\s*,\s*[\d.]+\s*,\s*[\d.]+\s*,\s*([\d.]+)\s*\)$/);
  return Boolean(rgba && Number(rgba[1]) <= 0.01);
}

export function findOpaqueBackgroundColor(startEl: Element | null, fallback: string): string {
  if (typeof window === 'undefined' || typeof getComputedStyle !== 'function') return fallback;
  let el: Element | null = startEl;
  for (let depth = 0; el && depth < 10; depth += 1) {
    const bg = getComputedStyle(el).backgroundColor;
    if (!isColorTransparent(bg)) return bg;
    el = el.parentElement;
  }
  return fallback;
}

export function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  radius: number,
): void {
  const r = Math.max(0, Math.min(radius, w * 0.5, h * 0.5));
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function parseSvgPercentOrNum(raw: string | null, fallback: number): number {
  if (!raw) return fallback;
  const trimmed = raw.trim();
  const n = Number.parseFloat(trimmed);
  if (!Number.isFinite(n)) return fallback;
  return trimmed.endsWith('%') ? n / 100 : n;
}

function parseSvgPoints(raw: string | null): Array<[number, number]> {
  if (!raw) return [];
  const nums = raw
    .trim()
    .split(/[\s,]+/)
    .map((v) => Number.parseFloat(v))
    .filter((n) => Number.isFinite(n));
  const pts: Array<[number, number]> = [];
  for (let i = 0; i + 1 < nums.length; i += 2) {
    pts.push([nums[i], nums[i + 1]]);
  }
  return pts;
}

function parseDashArray(raw: string | null): number[] {
  if (!raw || raw === 'none') return [];
  return raw
    .split(/[\s,]+/)
    .map((s) => Number.parseFloat(s))
    .filter((n) => Number.isFinite(n) && n > 0);
}

function extractSvgGradients(svg: SVGSVGElement): Map<string, SvgLinearGradientDef> {
  const map = new Map<string, SvgLinearGradientDef>();
  for (const grad of svg.querySelectorAll('linearGradient[id]')) {
    const id = grad.getAttribute('id');
    if (!id) continue;
    const stops: SvgGradientStop[] = [];
    for (const stop of grad.querySelectorAll('stop')) {
      const offset = parseSvgPercentOrNum(stop.getAttribute('offset'), 0);
      const rawColor =
        stop.getAttribute('stop-color') ||
        (typeof getComputedStyle === 'function' ? getComputedStyle(stop).stopColor : '') ||
        '#0062d1';
      const opacityRaw = stop.getAttribute('stop-opacity');
      const opacity = opacityRaw !== null ? Number.parseFloat(opacityRaw) : 1;
      stops.push({
        offset: Math.max(0, Math.min(1, offset)),
        color: resolveCssColorValue(rawColor, stop, '#0062d1'),
        opacity: Number.isFinite(opacity) ? opacity : 1,
      });
    }
    if (stops.length > 0) {
      map.set(id, {
        x1: parseSvgPercentOrNum(grad.getAttribute('x1'), 0),
        y1: parseSvgPercentOrNum(grad.getAttribute('y1'), 0),
        x2: parseSvgPercentOrNum(grad.getAttribute('x2'), 1),
        y2: parseSvgPercentOrNum(grad.getAttribute('y2'), 0),
        stops,
      });
    }
  }
  return map;
}

const SVG_NUM_ATTRS = [
  'cx',
  'cy',
  'r',
  'rx',
  'ry',
  'x',
  'y',
  'width',
  'height',
  'x1',
  'y1',
  'x2',
  'y2',
] as const;

export function extractSvgShapeOps(
  svg: SVGSVGElement,
  originLeft: number,
  originTop: number,
  disabled: boolean,
): DrawSvgShapeOp[] {
  const rect = svg.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return [];

  let vbX = 0;
  let vbY = 0;
  let vbW = rect.width;
  let vbH = rect.height;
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

  const scaleX = rect.width / vbW;
  const scaleY = rect.height / vbH;
  const gradients = extractSvgGradients(svg);
  const ops: DrawSvgShapeOp[] = [];

  for (const el of svg.querySelectorAll('path, circle, ellipse, rect, line, polyline, polygon')) {
    const tag = el.tagName.toLowerCase();
    const cs = typeof getComputedStyle === 'function' ? getComputedStyle(el) : null;
    const rawStrokeAttr = el.getAttribute('stroke') ?? svg.getAttribute('stroke') ?? '';
    const rawFillAttr = el.getAttribute('fill') ?? svg.getAttribute('fill') ?? '';
    const strokeRaw =
      rawStrokeAttr.startsWith('url(#') || rawStrokeAttr.startsWith('var(')
        ? rawStrokeAttr
        : cs?.stroke && cs.stroke !== 'none'
          ? cs.stroke
          : rawStrokeAttr;
    const fillRaw =
      rawFillAttr.startsWith('url(#') || rawFillAttr.startsWith('var(')
        ? rawFillAttr
        : cs?.fill && cs.fill !== 'none'
          ? cs.fill
          : rawFillAttr;

    const stroke = strokeRaw.startsWith('url(#')
      ? strokeRaw
      : strokeRaw === 'none' || strokeRaw === ''
        ? 'none'
        : resolveCssColorValue(strokeRaw, el, cs?.color || '#111318');
    const fill = fillRaw.startsWith('url(#')
      ? fillRaw
      : fillRaw === 'none' || fillRaw === ''
        ? 'none'
        : resolveCssColorValue(fillRaw, el, 'none');

    if (stroke === 'none' && fill === 'none') continue;

    const swParsed = Number.parseFloat(
      cs?.strokeWidth || el.getAttribute('stroke-width') || svg.getAttribute('stroke-width') || '2',
    );
    const strokeOpacity = Number.parseFloat(
      el.getAttribute('stroke-opacity') ?? cs?.strokeOpacity ?? '1',
    );
    const fillOpacity = Number.parseFloat(
      el.getAttribute('fill-opacity') ?? cs?.fillOpacity ?? '1',
    );
    const opacity = Number.parseFloat(cs?.opacity ?? el.getAttribute('opacity') ?? '1');
    const usesCurrentColor =
      !stroke.startsWith('url(#') &&
      !fill.startsWith('url(#') &&
      (rawStrokeAttr === 'currentColor' ||
        rawFillAttr === 'currentColor' ||
        rawStrokeAttr === '' ||
        svg.getAttribute('stroke') === 'currentColor');

    const attrs: Record<string, number> = {};
    for (const k of SVG_NUM_ATTRS) {
      const v = el.getAttribute(k);
      if (v !== null) {
        const parsed = Number.parseFloat(v);
        if (Number.isFinite(parsed)) attrs[k] = parsed;
      }
    }

    ops.push({
      kind: 'svg-shape',
      shapeTag: tag,
      svgX: rect.left - originLeft,
      svgY: rect.top - originTop,
      scaleX,
      scaleY,
      vbX,
      vbY,
      vbW,
      vbH,
      d: tag === 'path' ? (el.getAttribute('d') ?? undefined) : undefined,
      attrs,
      points:
        tag === 'polyline' || tag === 'polygon'
          ? parseSvgPoints(el.getAttribute('points'))
          : undefined,
      stroke,
      fill,
      strokeWidth: Number.isFinite(swParsed) && swParsed > 0 ? swParsed : 2,
      strokeLinecap: (cs?.strokeLinecap ||
        el.getAttribute('stroke-linecap') ||
        'round') as CanvasLineCap,
      strokeLinejoin: (cs?.strokeLinejoin ||
        el.getAttribute('stroke-linejoin') ||
        'round') as CanvasLineJoin,
      strokeDasharray: parseDashArray(
        el.getAttribute('stroke-dasharray') ?? cs?.strokeDasharray ?? null,
      ),
      strokeOpacity: Number.isFinite(strokeOpacity) ? strokeOpacity : 1,
      fillOpacity: Number.isFinite(fillOpacity) ? fillOpacity : 1,
      opacity: Number.isFinite(opacity) ? opacity : 1,
      usesCurrentColor,
      disabled,
      gradients,
    });
  }

  return ops;
}

export function extractTextOps(
  container: Element,
  originLeft: number,
  originTop: number,
  disabled: boolean,
): DrawTextOp[] {
  if (typeof document === 'undefined' || typeof document.createTreeWalker !== 'function') {
    return [];
  }
  const rawOps: Array<DrawTextOp & { parentFontSize: number; isMutedHint: boolean }> = [];
  const walker = document.createTreeWalker(container, NodeFilter.SHOW_TEXT);
  let node: Node | null = walker.nextNode();
  let maxFontSize = 0;

  while (node) {
    const trimmed = (node.textContent ?? '').replace(/\s+/g, ' ').trim();
    if (trimmed.length > 0 && node.parentElement) {
      const parentEl = node.parentElement;
      const cs = typeof getComputedStyle === 'function' ? getComputedStyle(parentEl) : null;
      if (
        cs &&
        (cs.display === 'none' || cs.visibility === 'hidden' || Number(cs.opacity) <= 0.02)
      ) {
        node = walker.nextNode();
        continue;
      }
      const parentRect = parentEl.getBoundingClientRect();
      if (parentRect.width <= 0 || parentRect.height <= 0) {
        node = walker.nextNode();
        continue;
      }

      let rect = parentRect;
      try {
        const range = document.createRange();
        range.selectNodeContents(node);
        const rangeRect = range.getBoundingClientRect();
        if (rangeRect.width > 0 && rangeRect.height > 0) rect = rangeRect;
      } catch {
        // Range 不可用时退回父元素盒坐标
      }

      const fontSizeStr = cs?.fontSize || '12px';
      const fontSize = Number.parseFloat(fontSizeStr) || 12;
      const className = typeof parentEl.className === 'string' ? parentEl.className : '';
      if (fontSize > maxFontSize) maxFontSize = fontSize;

      rawOps.push({
        kind: 'text',
        text: trimmed,
        x: rect.left - originLeft,
        y: rect.top - originTop,
        h: rect.height,
        clipX: parentRect.left - originLeft,
        clipY: parentRect.top - originTop,
        clipW: parentRect.width,
        clipH: parentRect.height,
        font: `${cs?.fontStyle || 'normal'} ${cs?.fontWeight || '500'} ${fontSizeStr} ${cs?.fontFamily || 'system-ui, -apple-system, sans-serif'}`,
        color: cs?.color || '#111318',
        role: disabled ? 'disabled' : 'primary',
        parentFontSize: fontSize,
        isMutedHint:
          className.includes('text-studio-subtle') || className.includes('text-studio-muted'),
      });
    }
    node = walker.nextNode();
  }

  const hasHierarchy =
    rawOps.length > 1 && rawOps.some((op) => op.parentFontSize < maxFontSize - 0.8);
  return rawOps.map((op) => ({
    kind: 'text',
    text: op.text,
    x: op.x,
    y: op.y,
    h: op.h,
    clipX: op.clipX,
    clipY: op.clipY,
    clipW: op.clipW,
    clipH: op.clipH,
    font: op.font,
    color: op.color,
    role:
      op.role === 'disabled'
        ? 'disabled'
        : hasHierarchy && (op.parentFontSize < maxFontSize - 0.8 || op.isMutedHint)
          ? 'secondary'
          : 'primary',
  }));
}

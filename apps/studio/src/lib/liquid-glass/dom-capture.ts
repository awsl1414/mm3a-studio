import type { DropletMotionProfile } from '../spring-physics';
import {
  type CapsuleLayer0,
  type DrawSvgShapeOp,
  drawRoundedRectPath,
  extractSvgShapeOps,
  extractTextOps,
  findOpaqueBackgroundColor,
  isColorTransparent,
  type SceneDrawOp,
} from './dom-extractors';
import { parseCssColorToRgb01, resolveCssColorValue, resolveGlThemeContext } from './geometry';
import {
  type CanvasBleedMetrics,
  type CapturedSegmentTextures,
  MAX_DEVICE_PIXEL_RATIO,
} from './types';

function resolveCanvasPaint(
  ctx: CanvasRenderingContext2D,
  paint: string,
  op: DrawSvgShapeOp,
  overrideColor: string | null,
): string | CanvasGradient | null {
  if (!paint || paint === 'none') return null;
  if (overrideColor) return overrideColor;
  const urlMatch = paint.match(/^url\(#([^)]+)\)$/);
  if (!urlMatch) return paint;
  const def = op.gradients.get(urlMatch[1]);
  if (!def) return null;
  const grad = ctx.createLinearGradient(
    op.vbX + def.x1 * op.vbW,
    op.vbY + def.y1 * op.vbH,
    op.vbX + def.x2 * op.vbW,
    op.vbY + def.y2 * op.vbH,
  );
  for (const s of def.stops) {
    const rgb = parseCssColorToRgb01(s.color);
    grad.addColorStop(
      s.offset,
      `rgba(${Math.round(rgb[0] * 255)}, ${Math.round(rgb[1] * 255)}, ${Math.round(rgb[2] * 255)}, ${s.opacity})`,
    );
  }
  return grad;
}

function renderSvgShapeOp(
  ctx: CanvasRenderingContext2D,
  op: DrawSvgShapeOp,
  mode: 'inactive' | 'active',
  colors: { inactiveFg: string; activeAccent: string; disabledFg: string },
): void {
  ctx.save();
  ctx.translate(op.svgX, op.svgY);
  ctx.scale(op.scaleX, op.scaleY);
  ctx.translate(-op.vbX, -op.vbY);

  const override = !op.usesCurrentColor
    ? null
    : op.disabled
      ? colors.disabledFg
      : mode === 'active'
        ? colors.activeAccent
        : colors.inactiveFg;
  const fillPaint = resolveCanvasPaint(ctx, op.fill, op, op.fill !== 'none' ? override : null);
  const strokePaint = resolveCanvasPaint(
    ctx,
    op.stroke,
    op,
    op.stroke !== 'none' ? override : null,
  );
  ctx.lineWidth =
    op.strokeWidth * (mode === 'active' && op.usesCurrentColor && !op.disabled ? 1.12 : 1.0);
  ctx.lineCap = op.strokeLinecap;
  ctx.lineJoin = op.strokeLinejoin;
  if (op.strokeDasharray.length > 0) ctx.setLineDash(op.strokeDasharray);

  const paintPath = (pathObj?: Path2D): void => {
    if (fillPaint) {
      ctx.globalAlpha = Math.max(0, Math.min(1, op.opacity * op.fillOpacity));
      ctx.fillStyle = fillPaint;
      if (pathObj) ctx.fill(pathObj);
      else ctx.fill();
    }
    if (strokePaint) {
      ctx.globalAlpha = Math.max(0, Math.min(1, op.opacity * op.strokeOpacity));
      ctx.strokeStyle = strokePaint;
      if (pathObj) ctx.stroke(pathObj);
      else ctx.stroke();
    }
  };

  if (op.shapeTag === 'path' && op.d && typeof Path2D !== 'undefined') {
    paintPath(new Path2D(op.d));
  } else if (op.shapeTag === 'circle') {
    ctx.beginPath();
    ctx.arc(op.attrs.cx ?? 0, op.attrs.cy ?? 0, Math.max(0, op.attrs.r ?? 0), 0, Math.PI * 2);
    paintPath();
  } else if (op.shapeTag === 'ellipse') {
    ctx.beginPath();
    ctx.ellipse(
      op.attrs.cx ?? 0,
      op.attrs.cy ?? 0,
      Math.max(0, op.attrs.rx ?? 0),
      Math.max(0, op.attrs.ry ?? 0),
      0,
      0,
      Math.PI * 2,
    );
    paintPath();
  } else if (op.shapeTag === 'rect') {
    drawRoundedRectPath(
      ctx,
      op.attrs.x ?? 0,
      op.attrs.y ?? 0,
      op.attrs.width ?? 0,
      op.attrs.height ?? 0,
      op.attrs.rx ?? op.attrs.ry ?? 0,
    );
    paintPath();
  } else if (op.shapeTag === 'line') {
    ctx.beginPath();
    ctx.moveTo(op.attrs.x1 ?? 0, op.attrs.y1 ?? 0);
    ctx.lineTo(op.attrs.x2 ?? 0, op.attrs.y2 ?? 0);
    paintPath();
  } else if (
    (op.shapeTag === 'polyline' || op.shapeTag === 'polygon') &&
    op.points &&
    op.points.length > 0
  ) {
    ctx.beginPath();
    ctx.moveTo(op.points[0][0], op.points[0][1]);
    for (let i = 1; i < op.points.length; i += 1) {
      ctx.lineTo(op.points[i][0], op.points[i][1]);
    }
    if (op.shapeTag === 'polygon') ctx.closePath();
    paintPath();
  }
  ctx.restore();
}

function renderSceneLayerToCanvas(
  cssWidth: number,
  cssHeight: number,
  dpr: number,
  layer0: CapsuleLayer0,
  ops: readonly SceneDrawOp[],
  mode: 'inactive' | 'active',
  colors: { inactiveFg: string; secondaryFg: string; activeAccent: string; disabledFg: string },
): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(cssWidth * dpr));
  canvas.height = Math.max(1, Math.round(cssHeight * dpr));
  const ctx = canvas.getContext('2d');
  if (!ctx) return canvas;

  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.fillStyle = layer0.outerBg;
  ctx.fillRect(0, 0, cssWidth, cssHeight);

  if (layer0.capsuleW > 0 && layer0.capsuleH > 0) {
    drawRoundedRectPath(
      ctx,
      layer0.capsuleX,
      layer0.capsuleY,
      layer0.capsuleW,
      layer0.capsuleH,
      layer0.capsuleRadius,
    );
    ctx.fillStyle = layer0.capsuleFill;
    ctx.fill();
    ctx.lineWidth = Math.max(1, layer0.capsuleBorderWidth);
    ctx.strokeStyle = layer0.capsuleBorder;
    ctx.stroke();

    ctx.save();
    ctx.clip();
    ctx.strokeStyle = layer0.isDark ? 'rgba(255, 255, 255, 0.16)' : 'rgba(255, 255, 255, 0.85)';
    ctx.lineWidth = 1;
    drawRoundedRectPath(
      ctx,
      layer0.capsuleX + 0.5,
      layer0.capsuleY + 0.5,
      Math.max(0, layer0.capsuleW - 1),
      Math.max(0, layer0.capsuleH - 1),
      Math.max(0, layer0.capsuleRadius - 0.5),
    );
    ctx.stroke();
    ctx.restore();
  }

  for (const op of ops) {
    if (op.kind === 'circle') {
      ctx.save();
      ctx.beginPath();
      ctx.arc(op.x, op.y, op.r, 0, Math.PI * 2);
      ctx.fillStyle = op.color;
      ctx.fill();
      ctx.restore();
    } else if (op.kind === 'svg-shape') {
      renderSvgShapeOp(ctx, op, mode, colors);
    } else {
      ctx.save();
      drawRoundedRectPath(ctx, op.clipX - 1, op.clipY - 1, op.clipW + 2, op.clipH + 2, 0);
      ctx.clip();
      ctx.font = op.font;
      ctx.textBaseline = 'middle';
      ctx.textAlign = 'left';
      ctx.fillStyle =
        op.role === 'disabled'
          ? colors.disabledFg
          : op.role === 'secondary'
            ? colors.secondaryFg
            : mode === 'active'
              ? colors.activeAccent
              : colors.inactiveFg;
      ctx.fillText(op.text, op.x, op.y + op.h * 0.5);
      ctx.restore();
    }
  }
  ctx.restore();
  return canvas;
}

/** 同步捕获分段控件双离屏场景纹理（`uSceneInactive` + `uSceneActive`），飞行期间零调用。 */
export function captureSegmentSceneTextures(options: {
  trackEl: HTMLElement;
  buttonEls: ReadonlyArray<HTMLButtonElement | null>;
  bleed: CanvasBleedMetrics;
  variant: DropletMotionProfile;
  bare: boolean;
  accentExpr: string;
  dpr?: number;
}): CapturedSegmentTextures | null {
  if (typeof document === 'undefined' || typeof window === 'undefined') return null;
  const { trackEl, buttonEls, bleed, variant, bare, accentExpr } = options;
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
  const studioPanel = resolveCssColorValue(
    'var(--color-studio-panel)',
    trackEl,
    themeCtx.isDark ? '#22242c' : '#ffffff',
  );
  const outerBg =
    variant === 'dock' ? studioBg : findOpaqueBackgroundColor(trackEl.parentElement, studioPanel);

  const capsuleEl: Element =
    bare && variant === 'dock'
      ? (trackEl.closest('.mobile-bottom-dock-capsule') ?? trackEl.parentElement ?? trackEl)
      : trackEl;
  const capRect = capsuleEl.getBoundingClientRect();
  const capStyle = typeof getComputedStyle === 'function' ? getComputedStyle(capsuleEl) : null;
  const capRadiusRaw = Number.parseFloat(capStyle?.borderTopLeftRadius || '14');
  const layer0: CapsuleLayer0 = {
    outerBg,
    capsuleX: capRect.left - originLeft,
    capsuleY: capRect.top - originTop,
    capsuleW: capRect.width,
    capsuleH: capRect.height,
    capsuleRadius: Number.isFinite(capRadiusRaw)
      ? Math.min(capRadiusRaw, Math.min(capRect.width, capRect.height) * 0.5)
      : Math.min(capRect.width, capRect.height) * 0.5,
    capsuleFill:
      !isColorTransparent(capStyle?.backgroundColor) && capStyle?.backgroundColor
        ? capStyle.backgroundColor
        : themeCtx.isDark
          ? 'rgba(34, 36, 44, 0.88)'
          : 'rgba(255, 255, 255, 0.92)',
    capsuleBorder:
      !isColorTransparent(capStyle?.borderTopColor) && capStyle?.borderTopColor
        ? capStyle.borderTopColor
        : themeCtx.isDark
          ? 'rgba(255, 255, 255, 0.16)'
          : 'rgba(17, 19, 24, 0.12)',
    capsuleBorderWidth: Number.parseFloat(capStyle?.borderTopWidth || '1') || 1,
    isDark: themeCtx.isDark,
  };

  const ops: SceneDrawOp[] = [];
  for (const btn of buttonEls) {
    if (!btn) continue;
    for (const span of btn.querySelectorAll('span')) {
      const r = span.getBoundingClientRect();
      if (r.width > 0 && r.height > 0 && r.width <= 16 && r.height <= 16) {
        const cs = typeof getComputedStyle === 'function' ? getComputedStyle(span) : null;
        if (cs && !isColorTransparent(cs.backgroundColor)) {
          const br = Number.parseFloat(cs.borderTopLeftRadius || '0');
          if (br >= Math.min(r.width, r.height) * 0.4) {
            ops.push({
              kind: 'circle',
              x: r.left - originLeft + r.width * 0.5,
              y: r.top - originTop + r.height * 0.5,
              r: Math.min(r.width, r.height) * 0.5,
              color: cs.backgroundColor,
            });
          }
        }
      }
    }
    for (const svg of btn.querySelectorAll('svg')) {
      ops.push(...extractSvgShapeOps(svg, originLeft, originTop, btn.disabled));
    }
    ops.push(...extractTextOps(btn, originLeft, originTop, btn.disabled));
  }

  const palette = {
    inactiveFg: resolveCssColorValue(
      variant === 'dock' ? 'var(--color-studio-ink)' : 'var(--color-studio-muted)',
      trackEl,
      themeCtx.isDark ? '#f3f5fa' : '#111318',
    ),
    secondaryFg: resolveCssColorValue(
      'var(--color-studio-subtle)',
      trackEl,
      themeCtx.isDark ? '#9ca3af' : '#6b7280',
    ),
    disabledFg: resolveCssColorValue(
      'var(--color-studio-disabled)',
      trackEl,
      themeCtx.isDark ? '#5a6072' : '#9ca3af',
    ),
    activeAccent: resolveCssColorValue(
      accentExpr,
      trackEl,
      themeCtx.isDark ? '#38b6ff' : '#0062d1',
    ),
  };

  return {
    inactiveCanvas: renderSceneLayerToCanvas(
      cssWidth,
      cssHeight,
      dpr,
      layer0,
      ops,
      'inactive',
      palette,
    ),
    activeCanvas: renderSceneLayerToCanvas(
      cssWidth,
      cssHeight,
      dpr,
      layer0,
      ops,
      'active',
      palette,
    ),
    cssWidth,
    cssHeight,
    dpr,
  };
}

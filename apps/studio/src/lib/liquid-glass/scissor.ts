import { resolveIntensityScale } from './geometry';
import type { GlUniformLocations, LiquidGlassFrameParams } from './types';

export interface SharedTextureSlot {
  owner: object;
  texInactive: WebGLTexture;
  texActive: WebGLTexture;
  texInactiveWidth: number;
  texInactiveHeight: number;
  texActiveWidth: number;
  texActiveHeight: number;
  hasTextures: boolean;
  active: boolean;
  pinned: boolean;
  lastUsedSeq: number;
}

/**
 * 依据当前液滴几何与片元阴影衰减半径计算紧凑 `gl.scissor` 像素矩形（WebGL 左下原点），
 * 仅对液滴包络区执行 5 通道色散片元着色，并与可选滚动容器裁剪区求交。
 */
export function computeDropletScissorBox(
  params: LiquidGlassFrameParams,
  safeDpr: number,
  viewportOriginX: number,
  viewportOriginY: number,
  backingWidth: number,
  backingHeight: number,
): { x: number; y: number; w: number; h: number } {
  const padX = 30;
  const padTop = 26;
  const padBottom = 38;

  let leftCss = Math.max(0, params.dropletCenterX - params.dropletHalfW - padX);
  let rightCss = Math.min(
    params.canvasWidthCss,
    params.dropletCenterX + params.dropletHalfW + padX,
  );
  let topCss = Math.max(0, params.dropletCenterY - params.dropletHalfH - padTop);
  let bottomCss = Math.min(
    params.canvasHeightCss,
    params.dropletCenterY + params.dropletHalfH + padBottom,
  );

  if (
    params.clipRect &&
    typeof params.overlayLeftCss === 'number' &&
    typeof params.overlayTopCss === 'number'
  ) {
    leftCss = Math.max(leftCss, params.clipRect.left - params.overlayLeftCss);
    rightCss = Math.min(rightCss, params.clipRect.right - params.overlayLeftCss);
    topCss = Math.max(topCss, params.clipRect.top - params.overlayTopCss);
    bottomCss = Math.min(bottomCss, params.clipRect.bottom - params.overlayTopCss);
  }

  if (rightCss <= leftCss || bottomCss <= topCss) {
    return { x: 0, y: 0, w: 0, h: 0 };
  }

  const pixelH = Math.max(1, Math.round(params.canvasHeightCss * safeDpr));
  const x1 = Math.max(0, Math.min(backingWidth, viewportOriginX + Math.floor(leftCss * safeDpr)));
  const x2 = Math.max(x1, Math.min(backingWidth, viewportOriginX + Math.ceil(rightCss * safeDpr)));
  const y1 = Math.max(
    0,
    Math.min(backingHeight, viewportOriginY + Math.floor(pixelH - bottomCss * safeDpr)),
  );
  const y2 = Math.max(
    y1,
    Math.min(backingHeight, viewportOriginY + Math.ceil(pixelH - topCss * safeDpr)),
  );

  return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
}

export function bindDropletUniforms(
  gl: WebGL2RenderingContext,
  uniforms: GlUniformLocations,
  slot: SharedTextureSlot,
  params: LiquidGlassFrameParams,
): void {
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, slot.texInactive);
  gl.uniform1i(uniforms.uSceneInactive, 0);

  gl.activeTexture(gl.TEXTURE1);
  gl.bindTexture(gl.TEXTURE_2D, slot.texActive);
  gl.uniform1i(uniforms.uSceneActive, 1);

  gl.uniform2f(uniforms.uCanvasSize, params.canvasWidthCss, params.canvasHeightCss);
  gl.uniform2f(uniforms.uDropletCenter, params.dropletCenterX, params.dropletCenterY);
  gl.uniform2f(uniforms.uDropletHalfSize, params.dropletHalfW, params.dropletHalfH);
  gl.uniform1f(uniforms.uCornerRadius, params.cornerRadius);

  const hl = params.highlightRect;
  if (hl) {
    gl.uniform4f(uniforms.uHighlightRect, hl[0], hl[1], hl[2], hl[3]);
    gl.uniform1f(uniforms.uHighlightMix, params.highlightMix ?? 1);
  } else {
    gl.uniform4f(uniforms.uHighlightRect, 0, 0, 0, 0);
    gl.uniform1f(uniforms.uHighlightMix, 0);
  }

  gl.uniform1f(uniforms.uAlpha, params.alpha);
  gl.uniform1f(uniforms.uLift, params.lift);
  gl.uniform1f(uniforms.uMotionEnergy, params.motionEnergy);
  gl.uniform2f(uniforms.uVelocityNorm, params.velocityNormX, params.velocityNormY);
  gl.uniform1f(uniforms.uIntensityScale, resolveIntensityScale(params.intensity));
  gl.uniform1f(uniforms.uIsDark, params.isDark ? 1 : 0);
  gl.uniform1f(uniforms.uIsVdsf, params.isVdsf ? 1 : 0);
  gl.uniform3f(uniforms.uAccentRgb, params.accentRgb[0], params.accentRgb[1], params.accentRgb[2]);
  gl.uniform1f(uniforms.uBevelRatio, params.bevelRatio);
  gl.uniform1f(uniforms.uGlassThickness, params.glassThickness);
  gl.uniform1f(uniforms.uDomeMagnify, params.domeMagnify);
  gl.uniform1f(uniforms.uDispersionGain, params.dispersionGain);
}

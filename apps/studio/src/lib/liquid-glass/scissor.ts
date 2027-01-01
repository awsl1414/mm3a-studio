import type { GlUniformLocations, LiquidGlassFrameParams } from './types';

export interface SharedTextureSlot {
  owner: object;
  texBack: WebGLTexture;
  texFront: WebGLTexture;
  texBackWidth: number;
  texBackHeight: number;
  texFrontWidth: number;
  texFrontHeight: number;
  hasTextures: boolean;
  active: boolean;
  pinned: boolean;
  lastUsedSeq: number;
}

/**
 * 依据当前透镜几何与外围阴影衰减半径计算紧凑 `gl.scissor` 像素矩形（WebGL 左下原点），
 * 仅对透镜包络区执行片元着色，并与可选滚动容器裁剪区求交。
 */
export function computeDropletScissorBox(
  params: LiquidGlassFrameParams,
  safeDpr: number,
  viewportOriginX: number,
  viewportOriginY: number,
  backingWidth: number,
  backingHeight: number,
): { x: number; y: number; w: number; h: number } {
  const padX = 28;
  const padTop = 24;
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
  effectiveDpr: number,
): void {
  const unit = Math.max(0.05, params.unit);
  const halfWUnits = Math.max(params.dropletHalfW / unit, 0.5);
  const halfHUnits = Math.max(params.dropletHalfH / unit, 0.5);
  const radiusUnits = Math.max(
    0,
    Math.min(params.cornerRadius, params.dropletHalfW - 0.5, params.dropletHalfH - 0.5) / unit,
  );
  const bandUnits = Math.max(0, params.band ?? 0);
  const fieldRadiusUnits = Math.min(
    Math.max(radiusUnits, bandUnits),
    Math.max(0, (Math.min(params.dropletHalfW, params.dropletHalfH) - 0.5) / unit),
  );

  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, slot.texBack);
  gl.uniform1i(uniforms.uBack, 0);

  gl.activeTexture(gl.TEXTURE1);
  gl.bindTexture(gl.TEXTURE_2D, slot.texFront);
  gl.uniform1i(uniforms.uFront, 1);

  gl.uniform2f(uniforms.uCanvasSize, params.canvasWidthCss, params.canvasHeightCss);
  gl.uniform2f(uniforms.uCenter, params.dropletCenterX / unit, params.dropletCenterY / unit);
  gl.uniform2f(uniforms.uHalf, halfWUnits, halfHUnits);
  gl.uniform1f(uniforms.uUnit, unit);
  gl.uniform1f(uniforms.uDevicePx, 1 / (unit * Math.max(1, effectiveDpr)));
  gl.uniform1f(uniforms.uCssPx, 1 / unit);
  gl.uniform1f(uniforms.uRadius, radiusUnits);
  gl.uniform1f(uniforms.uBevel, Math.max(params.bevel, 2));
  gl.uniform1f(uniforms.uBand, bandUnits);
  gl.uniform1f(uniforms.uFieldRadius, fieldRadiusUnits);

  gl.uniform1f(uniforms.uEdgeBand, params.edgeBand);
  gl.uniform1f(uniforms.uBendCurve, params.bendCurve);
  gl.uniform1f(uniforms.uRefract, params.refract);
  gl.uniform1f(uniforms.uMag, params.magnify);
  gl.uniform1f(uniforms.uDisp, params.dispersion);
  gl.uniform1f(uniforms.uFrost, params.frost);
  gl.uniform1f(uniforms.uStrength, params.strength);

  gl.uniform1f(uniforms.uRim, params.rim);
  gl.uniform1f(uniforms.uRimWidth, params.rimWidth);
  gl.uniform1f(uniforms.uFresnel, params.fresnel);
  gl.uniform1f(uniforms.uInner, params.inner);
  gl.uniform1f(uniforms.uTopRefl, params.topRefl);
  gl.uniform1f(uniforms.uTopBase, params.topBase);
  gl.uniform1f(uniforms.uCaustic, params.caustic);

  gl.uniform1f(uniforms.uShadow, params.shadow);
  gl.uniform1f(uniforms.uShadowSoft, params.shadowSoftness);
  gl.uniform1f(uniforms.uShadowOffset, params.shadowOffset);

  gl.uniform2f(uniforms.uLightDir, params.lightDirX ?? 0.65, params.lightDirY ?? -0.76);
  gl.uniform1f(uniforms.uLightMix, params.lightMix ?? 0.35);

  gl.uniform3f(uniforms.uSurface, params.surfaceRgb[0], params.surfaceRgb[1], params.surfaceRgb[2]);
  gl.uniform3f(
    uniforms.uColor,
    params.restingThumbRgb[0],
    params.restingThumbRgb[1],
    params.restingThumbRgb[2],
  );
  const rb = params.restingBorderRgba ?? [0, 0, 0, 0];
  gl.uniform4f(uniforms.uRestBorder, rb[0], rb[1], rb[2], rb[3]);
  gl.uniform4f(
    uniforms.uGlow,
    (params.glowX ?? 0) / unit,
    (params.glowY ?? 0) / unit,
    Math.max(1, (params.glowRadius ?? 40) / unit),
    Math.max(0, params.glowAmount ?? 0),
  );

  if (params.tabMode && params.tabMode.lift > 0) {
    gl.uniform4f(
      uniforms.uTab,
      params.tabMode.lift,
      params.tabMode.size,
      params.tabMode.zoom,
      params.isDark ? 1 : 0,
    );
    gl.uniform1f(uniforms.uTabPx, Math.max(0.1, params.tabMode.pxScale ?? 1));
  } else {
    gl.uniform4f(uniforms.uTab, 0, 0, 1, params.isDark ? 1 : 0);
    gl.uniform1f(uniforms.uTabPx, 1);
  }

  gl.uniform1f(uniforms.uIsDark, params.isDark ? 1 : 0);
  gl.uniform1f(uniforms.uIsVdsf, params.isVdsf ? 1 : 0);
  gl.uniform3f(uniforms.uAccentRgb, params.accentRgb[0], params.accentRgb[1], params.accentRgb[2]);
  gl.uniform1f(uniforms.uAlpha, params.alpha);
}

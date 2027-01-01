export { captureSegmentSceneTextures } from './dom-capture';
export { LiquidGlassGlEngine } from './engine';
export {
  bindOverlayScrollSync,
  computeSafeBleed,
  DropletTelemetryGate,
  findNearestScrollContainer,
  measureTrackOverlayGeometry,
  parseCssColorToRgb01,
  resetColorProbeCache,
  resolveCssColorValue,
  resolveGlOpticalProfile,
  resolveGlThemeContext,
  resolveIntensityScale,
  resolveTrackCornerRadiusPx,
  scheduleDeferredGlRecapture,
  scheduleDoubleRafTask,
  scheduleIdleTask,
  smoothstep01,
} from './geometry';
export {
  computeDropletScissorBox,
  SharedLiquidGlassGlRenderer,
  sharedLiquidGlassRenderer,
} from './renderer';
export { LIQUID_GLASS_FRAGMENT_SHADER, LIQUID_GLASS_VERTEX_SHADER } from './shaders';
export {
  type CanvasBleedMetrics,
  type CapturedSegmentTextures,
  type CapturedSingleTexture,
  type GlOpticalProfile,
  type GlOpticalSurfaceKind,
  type GlThemeContext,
  isPinnedLiquidSlot,
  type LiquidGlassFrameParams,
  MAX_ACTIVE_GL_CONTEXTS,
  MAX_ACTIVE_GL_CONTEXTS_DESKTOP,
  MAX_ACTIVE_GL_CONTEXTS_MOBILE,
  MAX_DEVICE_PIXEL_RATIO,
  MAX_SHARED_OVERLAY_DPR,
  MAX_SHARED_TEXTURE_SLOTS,
  type OpticalEngineKind,
  type RectLike,
  resolveMaxActiveGlContexts,
  resolveSharedOverlayDpr,
  shouldPreferCssDropletEngine,
  type TrackOverlayGeometry,
} from './types';

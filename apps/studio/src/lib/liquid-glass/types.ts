import type { DropletMotionProfile } from '../spring-physics';
import type { GlassIntensity } from '../types';

/** 移动 WebView（iOS/Android）单页并发 WebGL2 上下文硬上限，桌面端放宽至 8。 */
export const MAX_ACTIVE_GL_CONTEXTS_MOBILE = 3;
export const MAX_ACTIVE_GL_CONTEXTS_DESKTOP = 8;

export function resolveMaxActiveGlContexts(env?: {
  os?: string;
  formFactor?: string;
  userAgent?: string;
  maxTouchPoints?: number;
}): number {
  const os =
    env?.os ??
    (typeof document !== 'undefined' ? document.documentElement?.dataset?.os : undefined) ??
    '';
  const formFactor =
    env?.formFactor ??
    (typeof document !== 'undefined' ? document.documentElement?.dataset?.formFactor : undefined) ??
    '';
  if (os === 'ios' || os === 'android' || formFactor === 'mobile') {
    return MAX_ACTIVE_GL_CONTEXTS_MOBILE;
  }
  const ua =
    env?.userAgent ?? (typeof navigator !== 'undefined' ? navigator.userAgent : undefined) ?? '';
  const maxTouchPoints =
    env?.maxTouchPoints ?? (typeof navigator !== 'undefined' ? navigator.maxTouchPoints : 0) ?? 0;
  if (/iPhone|iPad|iPod|Android/i.test(ua) || (/Macintosh/i.test(ua) && maxTouchPoints > 1)) {
    return MAX_ACTIVE_GL_CONTEXTS_MOBILE;
  }
  return MAX_ACTIVE_GL_CONTEXTS_DESKTOP;
}

export const MAX_ACTIVE_GL_CONTEXTS = resolveMaxActiveGlContexts();
export const MAX_DEVICE_PIXEL_RATIO = 3;
/** 全屏直出液态覆层 DPR 上限：1.5x 在折射形变下保持光学顺滑，同时削减 @2x/@3x 帧缓冲显存。 */
export const MAX_SHARED_OVERLAY_DPR = 1.5;
export const MAX_SHARED_TEXTURE_SLOTS = 16;

export function resolveSharedOverlayDpr(rawDpr?: number): number {
  const dpr =
    typeof rawDpr === 'number' && Number.isFinite(rawDpr)
      ? rawDpr
      : typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
        ? window.devicePixelRatio
        : 1;
  return Math.max(1, Math.min(MAX_SHARED_OVERLAY_DPR, dpr || 1));
}

/**
 * Android WebView 下跳过 WebGL2 场景纹理上传以避免 4-buffer BLAST 交换链阻塞，
 * 保留 CSS 弹簧液滴物理与高光；桌面端与 iOS 保持直出 WebGL2 折射管线。
 */
export function shouldPreferCssDropletEngine(env?: { os?: string }): boolean {
  const os =
    env?.os ??
    (typeof document !== 'undefined' ? document.documentElement?.dataset?.os : undefined) ??
    '';
  return os === 'android';
}

export type OpticalEngineKind = 'webgl2' | 'css-fallback';
export type GlOpticalSurfaceKind = DropletMotionProfile | 'loupe';

/**
 * 判定分段轨道是否属于需要常驻保活并空闲预热的槽位：
 * 移动端悬浮底栏 (`dock`) 与桌面多选项侧栏主导航默认常驻，单项调试导航不占常驻配额。
 */
export function isPinnedLiquidSlot(options: {
  pinned?: boolean;
  variant?: DropletMotionProfile;
  slotName?: string;
}): boolean {
  if (options.pinned !== undefined) return options.pinned;
  if (options.variant === 'dock') return true;
  const slot = options.slotName;
  if (!slot) return false;
  return slot.startsWith('main-nav-') && slot !== 'main-nav-debug';
}

export interface CanvasBleedMetrics {
  bleedLeft: number;
  bleedRight: number;
  bleedTop: number;
  bleedBottom: number;
}

export interface RectLike {
  left: number;
  right: number;
  top: number;
  bottom: number;
  width: number;
  height: number;
}

export interface GlThemeContext {
  isDark: boolean;
  isVdsf: boolean;
  accentRgb: readonly [number, number, number];
}

export interface GlOpticalProfile {
  bevelRatio: number;
  glassThickness: number;
  domeMagnify: number;
  dispersionGain: number;
}

export interface LiquidGlassFrameParams {
  canvasWidthCss: number;
  canvasHeightCss: number;
  dpr: number;
  dropletCenterX: number;
  dropletCenterY: number;
  dropletHalfW: number;
  dropletHalfH: number;
  cornerRadius: number;
  highlightRect?: readonly [number, number, number, number];
  highlightMix?: number;
  alpha: number;
  lift: number;
  motionEnergy: number;
  velocityNormX: number;
  velocityNormY: number;
  intensity: GlassIntensity;
  isDark: boolean;
  isVdsf: boolean;
  accentRgb: readonly [number, number, number];
  bevelRatio: number;
  glassThickness: number;
  domeMagnify: number;
  dispersionGain: number;
  overlayLeftCss?: number;
  overlayTopCss?: number;
  clipRect?: {
    readonly left: number;
    readonly top: number;
    readonly right: number;
    readonly bottom: number;
  } | null;
}

export interface CapturedSegmentTextures {
  inactiveCanvas: HTMLCanvasElement;
  activeCanvas: HTMLCanvasElement;
  cssWidth: number;
  cssHeight: number;
  dpr: number;
}

export interface CapturedSingleTexture {
  canvas: HTMLCanvasElement;
  cssWidth: number;
  cssHeight: number;
  dpr: number;
}

export interface TrackOverlayGeometry {
  bleed: CanvasBleedMetrics;
  canvasCssW: number;
  canvasCssH: number;
  overlayLeftCss: number;
  overlayTopCss: number;
  clipRect: { left: number; top: number; right: number; bottom: number } | null;
}

export interface GlUniformLocations {
  uSceneInactive: WebGLUniformLocation | null;
  uSceneActive: WebGLUniformLocation | null;
  uCanvasSize: WebGLUniformLocation | null;
  uDropletCenter: WebGLUniformLocation | null;
  uDropletHalfSize: WebGLUniformLocation | null;
  uCornerRadius: WebGLUniformLocation | null;
  uHighlightRect: WebGLUniformLocation | null;
  uHighlightMix: WebGLUniformLocation | null;
  uAlpha: WebGLUniformLocation | null;
  uLift: WebGLUniformLocation | null;
  uMotionEnergy: WebGLUniformLocation | null;
  uVelocityNorm: WebGLUniformLocation | null;
  uIntensityScale: WebGLUniformLocation | null;
  uIsDark: WebGLUniformLocation | null;
  uIsVdsf: WebGLUniformLocation | null;
  uAccentRgb: WebGLUniformLocation | null;
  uBevelRatio: WebGLUniformLocation | null;
  uGlassThickness: WebGLUniformLocation | null;
  uDomeMagnify: WebGLUniformLocation | null;
  uDispersionGain: WebGLUniformLocation | null;
}

export interface WebGlLoseContextExt {
  loseContext?: () => void;
  restoreContext?: () => void;
}

import type { DropletMotionProfile } from '../spring-physics';
import type { GlassIntensity } from '../types';

export type Rgb = readonly [number, number, number];
export type Rgba = readonly [number, number, number, number];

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
/** 原生高 DPI 纹理上限（支持 macOS Retina 2x 与 Android/iOS 2.625x–3x 清晰字形）。 */
export const MAX_DEVICE_PIXEL_RATIO = 3;
export const MAX_SHARED_OVERLAY_DPR = MAX_DEVICE_PIXEL_RATIO;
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
 * Android WebView 下普通页面分段控件跳过 WebGL2 场景纹理上传以避免滚动期 4-buffer BLAST 交换链阻塞，
 * 但移动端唯一常驻悬浮底栏（`dock` / `tab` 模式，静息 0% GPU、仅交互期单次捕获）启用原生高 DPI WebGL2 `tabLens`。
 */
export function shouldPreferCssDropletEngine(env?: {
  os?: string;
  variant?: DropletMotionProfile;
  lensMode?: LensMode;
}): boolean {
  const os =
    env?.os ??
    (typeof document !== 'undefined' ? document.documentElement?.dataset?.os : undefined) ??
    '';
  if (os !== 'android') return false;
  return env?.lensMode !== 'tab' && env?.variant !== 'dock';
}

export type OpticalEngineKind = 'webgl2' | 'css-fallback';
export type GlOpticalSurfaceKind = DropletMotionProfile | 'loupe';
export type LensMode = 'lens' | 'tab';

/** 供阶段 2 `MobileBottomDock` / 自定义消费方微调透镜膨起边界、轨道钳位与外部橡胶拉伸。 */
export interface LensMotionCaps {
  readonly maxLiftScaleX?: number;
  readonly maxLiftScaleY?: number;
  readonly clampToTrackBounds?: boolean;
  readonly restSync?: boolean;
  readonly lensMode?: LensMode;
}

export interface ExternalLensStretch {
  readonly sx: number;
  readonly sy: number;
  readonly tx?: number;
  readonly ty?: number;
  /** 可选整栏橡胶过拉时覆层画布的视口跟随偏移（CSS px，零 DOM 回读）。 */
  readonly overlayShiftX?: number;
  readonly overlayShiftY?: number;
}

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
  accentRgb: Rgb;
}

/** 与上游 `bilalgursen/liquid-glass` 着色器一一对应的帧光学参数包。 */
export interface GlOpticalProfile {
  bevel: number;
  edgeBand: number;
  bendCurve: number;
  refract: number;
  magnify: number;
  dispersion: number;
  rim: number;
  rimWidth: number;
  fresnel: number;
  inner: number;
  topRefl: number;
  topBase: number;
  caustic: number;
  shadow: number;
  shadowSoftness: number;
  shadowOffset: number;
  frost: number;
  strength: number;
  mode: LensMode;
}

export interface LiquidGlassFrameParams {
  canvasWidthCss: number;
  canvasHeightCss: number;
  dpr: number;
  /** CSS px per design unit（默认 `optionHeight / 80`）。 */
  unit: number;
  dropletCenterX: number;
  dropletCenterY: number;
  dropletHalfW: number;
  dropletHalfH: number;
  cornerRadius: number;
  /** 圆角矩形专用折光带宽度（设计单位），胶囊形状为 0。 */
  band?: number;
  alpha: number;
  pressClear: number;
  frost: number;
  strength: number;
  intensity: GlassIntensity;
  isDark: boolean;
  isVdsf: boolean;
  accentRgb: Rgb;
  /** 静息胶囊合色（`uColor`）：`frost = 1` 时透镜完全收敛为此颜色，实现 0 跳变衔接。 */
  restingThumbRgb: Rgb;
  /** 轨道外围基底色（`uSurface`）。 */
  surfaceRgb: Rgb;
  /** 静息胶囊细边（RGB + Alpha），与 `.lg-seg-thumb-liquid` 对齐。 */
  restingBorderRgba?: Rgba;
  /** 光学核心参数（移植自上游 `engine.ts`）。 */
  bevel: number;
  edgeBand: number;
  bendCurve: number;
  refract: number;
  magnify: number;
  dispersion: number;
  rim: number;
  rimWidth: number;
  fresnel: number;
  inner: number;
  topRefl: number;
  topBase: number;
  caustic: number;
  shadow: number;
  shadowSoftness: number;
  shadowOffset: number;
  /** 指针光方向（归一化 2D 向量）与偏移权重 [0, 1]。 */
  lightDirX?: number;
  lightDirY?: number;
  lightMix?: number;
  /** 可选按压/落位微光（相对透镜中心 CSS px、半径 CSS px、强度）。 */
  glowX?: number;
  glowY?: number;
  glowRadius?: number;
  glowAmount?: number;
  /** 可选上游 `tabLens` 参数（阶段 2 `MobileBottomDock` 消费）。 */
  tabMode?: {
    lift: number;
    size: number;
    zoom: number;
    pxScale?: number;
  } | null;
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
  backCanvas: HTMLCanvasElement;
  frontCanvas: HTMLCanvasElement;
  cssWidth: number;
  cssHeight: number;
  dpr: number;
  restingThumbRgb: Rgb;
  surfaceRgb: Rgb;
  trackRgb: Rgb;
  restingBorderRgba: Rgba;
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
  uBack: WebGLUniformLocation | null;
  uFront: WebGLUniformLocation | null;
  uCanvasSize: WebGLUniformLocation | null;
  uCenter: WebGLUniformLocation | null;
  uHalf: WebGLUniformLocation | null;
  uUnit: WebGLUniformLocation | null;
  uDevicePx: WebGLUniformLocation | null;
  uCssPx: WebGLUniformLocation | null;
  uRadius: WebGLUniformLocation | null;
  uBevel: WebGLUniformLocation | null;
  uBand: WebGLUniformLocation | null;
  uFieldRadius: WebGLUniformLocation | null;
  uEdgeBand: WebGLUniformLocation | null;
  uBendCurve: WebGLUniformLocation | null;
  uRefract: WebGLUniformLocation | null;
  uMag: WebGLUniformLocation | null;
  uDisp: WebGLUniformLocation | null;
  uFrost: WebGLUniformLocation | null;
  uStrength: WebGLUniformLocation | null;
  uRim: WebGLUniformLocation | null;
  uRimWidth: WebGLUniformLocation | null;
  uFresnel: WebGLUniformLocation | null;
  uInner: WebGLUniformLocation | null;
  uTopRefl: WebGLUniformLocation | null;
  uTopBase: WebGLUniformLocation | null;
  uCaustic: WebGLUniformLocation | null;
  uShadow: WebGLUniformLocation | null;
  uShadowSoft: WebGLUniformLocation | null;
  uShadowOffset: WebGLUniformLocation | null;
  uLightDir: WebGLUniformLocation | null;
  uLightMix: WebGLUniformLocation | null;
  uSurface: WebGLUniformLocation | null;
  uColor: WebGLUniformLocation | null;
  uRestBorder: WebGLUniformLocation | null;
  uGlow: WebGLUniformLocation | null;
  uTab: WebGLUniformLocation | null;
  uTabPx: WebGLUniformLocation | null;
  uIsDark: WebGLUniformLocation | null;
  uIsVdsf: WebGLUniformLocation | null;
  uAccentRgb: WebGLUniformLocation | null;
  uAlpha: WebGLUniformLocation | null;
}

export interface WebGlLoseContextExt {
  loseContext?: () => void;
  restoreContext?: () => void;
}

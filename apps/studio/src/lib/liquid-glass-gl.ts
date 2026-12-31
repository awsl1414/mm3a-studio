import type { DropletMotionProfile } from './spring-physics';
import type { GlassIntensity } from './types';

/** 移动 WebView（iOS/Android）单页并发 WebGL2 上下文硬上限，桌面端放宽至 8 消除常驻侧栏与页内控件乒乓驱逐。 */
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
/** 全屏直出液态覆层 DPR 上限：1.5x 在折射形变下保持光学顺滑，同时大幅削减 @2x macOS（-44%）与 @3x iOS（-75%）帧缓冲及纹理显存。 */
export const MAX_SHARED_OVERLAY_DPR = 1.5;
/** 交互式光学实验室透镜 DPR 上限：兼顾高频 VDSF 频谱清晰度与 @3x 移动设备 IOSurface 显存开销。 */
export const MAX_OPTICAL_LAB_DPR = 2.0;

export function resolveSharedOverlayDpr(rawDpr?: number): number {
  const dpr =
    typeof rawDpr === 'number' && Number.isFinite(rawDpr)
      ? rawDpr
      : typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
        ? window.devicePixelRatio
        : 1;
  return Math.max(1, Math.min(MAX_SHARED_OVERLAY_DPR, dpr || 1));
}

export function resolveOpticalLabDpr(rawDpr?: number): number {
  const dpr =
    typeof rawDpr === 'number' && Number.isFinite(rawDpr)
      ? rawDpr
      : typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
        ? window.devicePixelRatio
        : 1;
  return Math.max(1, Math.min(MAX_OPTICAL_LAB_DPR, dpr || 1));
}

/**
 * 判断分段控件（LiquidGlassSegment / MobileBottomDock）是否应优先路由至轻量级 CSS 弹簧液滴引擎：
 * - Android WebView 下跳过 WebGL2 场景纹理上传以避免 4-buffer BLAST 交换链 DequeueBuffer 阻塞，
 *   同时 100% 保留 240Hz 弹簧物理、拉伸包裹、拖拽滑移与液态玻璃高光；
 * - 桌面端（macOS / Windows / Linux）与 iOS 继续使用直出 WebGL2 折射管线。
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
 * 判定分段轨道是否属于需要常驻保活并空闲预热的 WebGL2 槽位：
 * - 显式传入 `pinned` 时以调用方声明为准；
 * - 移动端悬浮底栏 (`dock`) 与桌面多选项侧栏主导航 (`main-nav-listen` / `main-nav-system` / `main-nav-rail`) 默认常驻；
 * - 单项调试导航 (`main-nav-debug`) 不占常驻配额，为页内控件保留可用池槽位。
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
  /** 直出固定覆层在视口坐标系中的左上角偏移（CSS px）。 */
  overlayLeftCss?: number;
  overlayTopCss?: number;
  /** 最近滚动/裁剪容器的视口裁剪边界（CSS px），用于硬件 scissor 裁切防溢出。 */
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

/**
 * 全屏大三角形顶点着色器（GLSL ES 3.00）：
 * 零顶点缓冲分配，映射屏幕左上角 (0,0) -> 右下角 (1,1)，与 Canvas2D 纹理坐标 1:1 对齐。
 */
export const LIQUID_GLASS_VERTEX_SHADER = `#version 300 es
precision highp float;

out vec2 vUv;

void main() {
  vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
  vUv = vec2((pos.x + 1.0) * 0.5, 1.0 - (pos.y + 1.0) * 0.5);
  gl_Position = vec4(pos, 0.0, 1.0);
}
`;

/**
 * 3D 四次半月板高度场 + 严格 Snell 折射 + 5 通道 Cauchy 连续色散 + 速度流变剪切
 * + Schlick 菲涅耳双弧高光 + 解析悬浮投影片元着色器（GLSL ES 3.00）。
 */
export const LIQUID_GLASS_FRAGMENT_SHADER = `#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uSceneInactive;
uniform sampler2D uSceneActive;

uniform vec2 uCanvasSize;
uniform vec2 uDropletCenter;
uniform vec2 uDropletHalfSize;
uniform float uCornerRadius;
uniform vec4 uHighlightRect;
uniform float uHighlightMix;

uniform float uAlpha;
uniform float uLift;
uniform float uMotionEnergy;
uniform vec2 uVelocityNorm;
uniform float uIntensityScale;

uniform float uIsDark;
uniform float uIsVdsf;
uniform vec3 uAccentRgb;
uniform float uBevelRatio;
uniform float uGlassThickness;
uniform float uDomeMagnify;
uniform float uDispersionGain;

float sdRoundedBox(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

vec2 calcSdfNormal(vec2 p, vec2 b, float r) {
  const float eps = 0.75;
  float dx = sdRoundedBox(p + vec2(eps, 0.0), b, r) - sdRoundedBox(p - vec2(eps, 0.0), b, r);
  float dy = sdRoundedBox(p + vec2(0.0, eps), b, r) - sdRoundedBox(p - vec2(0.0, eps), b, r);
  vec2 g = vec2(dx, dy);
  float len = length(g);
  return len > 1e-4 ? g / len : vec2(0.0, -1.0);
}

vec3 sampleDualScene(vec2 samplePx) {
  vec2 uv = clamp(samplePx / uCanvasSize, vec2(0.001), vec2(0.999));
  vec3 colInact = texture(uSceneInactive, uv).rgb;
  if (uHighlightRect.z <= 0.5 || uHighlightRect.w <= 0.5 || uHighlightMix <= 0.001) {
    return colInact;
  }
  vec2 hCenter = uHighlightRect.xy + uHighlightRect.zw * 0.5;
  vec2 hHalf = uHighlightRect.zw * 0.5;
  vec2 q = abs(samplePx - hCenter) - hHalf;
  float boxDist = max(q.x, q.y);
  float inHighlight = 1.0 - smoothstep(-1.0, 1.5, boxDist);
  vec3 colAct = texture(uSceneActive, uv).rgb;
  return mix(colInact, colAct, inHighlight * uHighlightMix);
}

vec2 snellOffsetPx(vec3 N, float ior, float thicknessPx) {
  vec3 I = vec3(0.0, 0.0, -1.0);
  vec3 T = refract(I, N, 1.0 / ior);
  float denom = max(-T.z, 0.28);
  return (T.xy / denom) * thicknessPx;
}

vec3 adjustVibrance(vec3 col, float satBoost) {
  float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
  return clamp(mix(vec3(luma), col, satBoost), 0.0, 1.0);
}

void main() {
  if (uAlpha <= 0.001) {
    discard;
  }

  vec2 fragPx = vUv * uCanvasSize;
  vec2 p = fragPx - uDropletCenter;
  vec2 halfSize = max(uDropletHalfSize, vec2(4.0));
  float radius = clamp(uCornerRadius, 1.0, min(halfSize.x, halfSize.y));

  float d = sdRoundedBox(p, halfSize, radius);

  // 落位平滑光学包络：浮起或运动期维持 1.0 完整光学折射，回落静止阶段连续退火至 0.0 消除落位光学断崖
  float settleEnv = smoothstep(0.0, 0.42, clamp(uLift + uMotionEnergy * 0.25, 0.0, 1.0));

  float shadowOffsetY = (3.2 + 3.8 * uLift) * settleEnv;
  float dShadow = sdRoundedBox(p - vec2(0.0, shadowOffsetY), halfSize * 0.985, radius * 0.985);
  float shadowDecay = mix(0.155, 0.125, clamp(uLift, 0.0, 1.0));
  float shadowBaseAlpha = mix(0.14, 0.42, uIsDark) * (0.45 + 0.55 * clamp(uLift, 0.0, 1.0)) * settleEnv;
  float outerShadowAlpha =
    exp(-max(dShadow, 0.0) * shadowDecay) * shadowBaseAlpha * smoothstep(-1.0, 1.25, d);
  float contactAo =
    exp(-max(d, 0.0) * 0.65) * mix(0.075, 0.20, uIsDark) * smoothstep(-0.75, 0.75, d) * settleEnv;
  float totalShadowA = clamp(outerShadowAlpha + contactAo, 0.0, 0.65);
  vec3 shadowRgb = mix(vec3(0.067, 0.075, 0.098), vec3(0.01, 0.012, 0.02), uIsDark);

  if (d > 26.0 && totalShadowA < 0.002) {
    discard;
  }

  float bodyMask = 1.0 - smoothstep(-0.75, 0.75, d);

  if (bodyMask <= 0.001) {
    float outA = totalShadowA * uAlpha;
    fragColor = vec4(shadowRgb * outA, outA);
    return;
  }

  float minHalf = min(halfSize.x, halfSize.y);
  float bevelW = clamp(minHalf * uBevelRatio, 9.5, 22.0);
  float inward = max(-d, 0.0);
  float t = clamp(inward / bevelW, 0.0, 1.0);
  float oneMinusT = 1.0 - t;
  float quartic = max(1.0 - pow(oneMinusT, 4.0), 0.025);
  float hBevel = sqrt(quartic);

  vec2 n2d = calcSdfNormal(p, halfSize, radius);
  float rimMask = smoothstep(1.0, 0.0, t);
  float slope = (t < 1.0) ? min((2.0 * pow(oneMinusT, 3.0)) / sqrt(quartic), 3.6) : 0.0;
  float bevelSteepness = (0.72 + 0.18 * uMotionEnergy) * uIntensityScale * settleEnv;

  vec2 rNorm = p / halfSize;
  float radial = length(rNorm);
  float domeMag = uDomeMagnify * (0.65 + 0.35 * clamp(uLift, 0.0, 1.0)) * uIntensityScale * settleEnv;
  vec2 domeTilt = rNorm * domeMag * (1.0 - 0.35 * smoothstep(0.65, 1.0, radial));

  vec3 N = normalize(vec3(n2d * (slope * bevelSteepness * rimMask) + domeTilt, 1.0));

  float speed = min(length(uVelocityNorm), 1.0);
  float effThickness =
    uGlassThickness * (0.38 + 0.62 * hBevel) * (0.78 + 0.22 * clamp(uLift, 0.0, 1.0)) * uIntensityScale * settleEnv;

  float dispSpan = (0.085 + 0.095 * speed + 0.055 * uIsVdsf) * uDispersionGain * uIntensityScale * settleEnv;
  float iorR = max(1.18, 1.52 - dispSpan * 1.00);
  float iorY = max(1.22, 1.52 - dispSpan * 0.48);
  float iorG = 1.52;
  float iorC = 1.52 + dispSpan * 0.56;
  float iorB = 1.52 + dispSpan * 1.18;

  vec2 velShear = uVelocityNorm * (speed * (3.6 + 4.4 * rimMask) * uDispersionGain * settleEnv);

  vec2 offR = snellOffsetPx(N, iorR, effThickness) + velShear * 0.85;
  vec2 offY = snellOffsetPx(N, iorY, effThickness) + velShear * 0.40;
  vec2 offG = snellOffsetPx(N, iorG, effThickness);
  vec2 offC = snellOffsetPx(N, iorC, effThickness) - velShear * 0.45;
  vec2 offB = snellOffsetPx(N, iorB, effThickness) - velShear * 0.95;

  vec2 magPull = -p * (domeMag * 0.82 * (1.0 - rimMask * 0.45));

  vec3 sR = sampleDualScene(fragPx + magPull + offR);
  vec3 sY = sampleDualScene(fragPx + magPull + offY);
  vec3 sG = sampleDualScene(fragPx + magPull + offG);
  vec3 sC = sampleDualScene(fragPx + magPull + offC);
  vec3 sB = sampleDualScene(fragPx + magPull + offB);

  vec3 refracted;
  refracted.r = sR.r * 0.62 + sY.r * 0.38;
  refracted.g = sY.g * 0.22 + sG.g * 0.56 + sC.g * 0.22;
  refracted.b = sC.b * 0.36 + sB.b * 0.64;

  refracted = adjustVibrance(refracted, mix(1.0, mix(1.12, 1.18, uIsDark), settleEnv));
  refracted = mix(refracted, refracted * 1.035 + vec3(0.015), (1.0 - uIsDark) * settleEnv);
  refracted = mix(refracted, refracted * 1.06 + vec3(0.018), uIsDark * settleEnv);

  vec3 V = vec3(0.0, 0.0, 1.0);
  float cosTheta = clamp(dot(N, V), 0.0, 1.0);
  float fresnel = 0.04 + 0.96 * pow(1.0 - cosTheta, 3.8);

  float lightShift = clamp(uVelocityNorm.x * 0.35, -0.35, 0.35);
  vec3 L1 = normalize(vec3(-0.28 + lightShift, -0.82, 0.50));
  vec3 L2 = normalize(vec3(0.26 - lightShift, 0.78, 0.56));
  vec3 H1 = normalize(L1 + V);
  vec3 H2 = normalize(L2 + V);

  float specSharp1 = pow(max(dot(N, H1), 0.0), 46.0);
  float specBroad1 = pow(max(dot(N, H1), 0.0), 10.0);
  float specSharp2 = pow(max(dot(N, H2), 0.0), 36.0);
  float specBroad2 = pow(max(dot(N, H2), 0.0), 12.0);

  float specStrength = mix(0.68, 0.52, uIsDark) * uIntensityScale * settleEnv;
  vec3 specular = vec3(1.0) * (
    (specSharp1 * 0.82 + specBroad1 * 0.24) +
    (specSharp2 * 0.44 + specBroad2 * 0.14)
  ) * specStrength * (0.30 + 0.70 * rimMask);

  float rimRing = smoothstep(-3.4, -1.1, d) * (1.0 - smoothstep(-0.9, 0.1, d));
  vec3 rimHighlightCol = mix(vec3(1.0), mix(vec3(1.0), uAccentRgb, 0.22), uIsVdsf);
  vec3 fresnelRim = rimHighlightCol * fresnel * mix(0.46, 0.56, uIsDark) * uIntensityScale * settleEnv;

  float thinOuterContour = exp(-pow((d + 0.85) / 0.85, 2.0)) * settleEnv;
  vec3 glassCol =
    refracted + specular + fresnelRim + rimHighlightCol * (rimRing * mix(0.28, 0.34, uIsDark) * settleEnv);
  glassCol = mix(glassCol, glassCol * 0.84, thinOuterContour * mix(0.55, 0.18, uIsDark));

  if (uIsVdsf > 0.5) {
    float sideSign = smoothstep(-0.6, 0.6, n2d.x);
    vec3 neonTint = mix(vec3(0.13, 0.83, 0.93), vec3(0.91, 0.47, 0.98), sideSign);
    glassCol += neonTint * (rimRing * 0.26 + fresnel * 0.14) * settleEnv;
  }

  glassCol = clamp(glassCol, 0.0, 1.0);

  float finalA = clamp(max(bodyMask, totalShadowA), 0.0, 1.0) * uAlpha;
  vec3 finalRgb = mix(shadowRgb, glassCol, bodyMask);
  fragColor = vec4(finalRgb * finalA, finalA);
}
`;

/**
 * 向上查找最近的横向/纵向滚动或裁剪祖先容器，供安全溢血边界钳位使用。
 */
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
 * 计算液滴画布安全溢血空间：
 * - 水平方向严格钳位在视口与最近滚动祖先容器的左右可用余量之内，杜绝横向滚动条溢出；
 * - 垂直方向预留充裕空间（dock ±28px、control ±20–22px），存在纵向滚动祖先时按容器上下余量保守钳位。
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
      const cAvailTop = Math.max(0, Math.floor(top - cTop));
      const cAvailBottom = Math.max(0, Math.floor(cBottom - bottom));
      bleedTop = Math.min(desiredY, cAvailTop);
      bleedBottom = Math.min(desiredY, cAvailBottom);
    }
  }

  return {
    bleedLeft: Math.min(desiredX, availLeft),
    bleedRight: Math.min(desiredX, availRight),
    bleedTop,
    bleedBottom,
  };
}

export function resolveIntensityScale(intensity: GlassIntensity): number {
  if (intensity === 'subtle') return 0.68;
  if (intensity === 'vivid') return 1.28;
  return 1.0;
}

export function resolveGlOpticalProfile(
  surface: GlOpticalSurfaceKind,
  isDark: boolean,
  isVdsf: boolean,
  speedNorm: number,
): GlOpticalProfile {
  const speed = Math.max(0, Math.min(1, Number.isFinite(speedNorm) ? speedNorm : 0));
  if (surface === 'loupe') {
    return {
      bevelRatio: 0.38,
      glassThickness: isVdsf ? 25.0 : 24.0,
      domeMagnify: 0.12,
      dispersionGain: isVdsf ? 1.02 + 0.48 * speed : 0.88 + 0.48 * speed,
    };
  }
  if (surface === 'dock') {
    const baseDisp = isVdsf ? 0.95 : isDark ? 0.85 : 0.78;
    const speedDisp = isVdsf ? 0.55 : isDark ? 0.57 : 0.6;
    return {
      bevelRatio: 0.42,
      glassThickness: isVdsf ? 26.0 : isDark ? 25.0 : 26.0,
      domeMagnify: isVdsf ? 0.14 : isDark ? 0.13 : 0.14,
      dispersionGain: Math.round((baseDisp + speedDisp * speed) * 1000) / 1000,
    };
  }
  const baseDisp = isVdsf ? 0.95 : isDark ? 0.85 : 0.62;
  const speedDisp = isVdsf ? 0.55 : isDark ? 0.57 : 0.5;
  return {
    bevelRatio: 0.36,
    glassThickness: isVdsf ? 20.0 : 19.0,
    domeMagnify: 0.1,
    dispersionGain: Math.round((baseDisp + speedDisp * speed) * 1000) / 1000,
  };
}

export function smoothstep01(edge0: number, edge1: number, x: number): number {
  if (edge0 === edge1) return x < edge0 ? 0 : 1;
  const t = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

let colorProbeCtx: CanvasRenderingContext2D | null | undefined;
const COLOR_PROBE_CACHE_MAX_ENTRIES = 256;
const colorProbeCache = new Map<string, readonly [number, number, number]>();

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

/** 供单测清理 CSS 颜色探针缓存。 */
export function resetColorProbeCache(): void {
  colorProbeCache.clear();
}

function cacheColorProbeResult(
  color: string,
  rgb: readonly [number, number, number],
): readonly [number, number, number] {
  if (colorProbeCache.size >= COLOR_PROBE_CACHE_MAX_ENTRIES) {
    const oldest = colorProbeCache.keys().next().value;
    if (oldest !== undefined) {
      colorProbeCache.delete(oldest);
    }
  }
  colorProbeCache.set(color, rgb);
  return rgb;
}

/**
 * 将 CSS 颜色字符串解析为线性 [0, 1] RGB 三元组，供着色器 Uniform 消费。
 * 复杂色域字符串（如 `oklch`/`hsl`/命名色）的 Canvas2D 探针结果按色值字符串缓存，避免重复同步 `getImageData` 读回。
 */
export function parseCssColorToRgb01(
  rawColor: string | null | undefined,
  fallback: readonly [number, number, number] = [0.0, 0.45, 0.86],
): readonly [number, number, number] {
  if (!rawColor) return fallback;
  const color = rawColor.trim();
  if (!color || color === 'transparent' || color === 'none') return fallback;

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
    ]);
  }
  const hex6 = color.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})(?:[0-9a-f]{2})?$/i);
  if (hex6) {
    return cacheColorProbeResult(color, [
      Number.parseInt(hex6[1], 16) / 255,
      Number.parseInt(hex6[2], 16) / 255,
      Number.parseInt(hex6[3], 16) / 255,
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
    ]);
  }
  const srgbMatch = color.match(/^color\(\s*srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)/i);
  if (srgbMatch) {
    return cacheColorProbeResult(color, [
      Math.max(0, Math.min(1, Number(srgbMatch[1]))),
      Math.max(0, Math.min(1, Number(srgbMatch[2]))),
      Math.max(0, Math.min(1, Number(srgbMatch[3]))),
    ]);
  }

  const probe = getColorProbeContext();
  if (probe) {
    try {
      probe.clearRect(0, 0, 1, 1);
      probe.fillStyle = color;
      probe.fillRect(0, 0, 1, 1);
      const px = probe.getImageData(0, 0, 1, 1).data;
      if (px[3] > 0) {
        return cacheColorProbeResult(color, [px[0] / 255, px[1] / 255, px[2] / 255]);
      }
    } catch {
      // 忽略不支持 Canvas2D getImageData 的模拟测试环境
    }
  }
  return fallback;
}

/**
 * 解析 CSS 变量表达式（如 `var(--color-accent-cyan)`）或直接颜色字符串。
 */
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
  const themeAttr = root.dataset.theme ?? '';
  const schemeAttr = root.dataset.scheme ?? '';
  const isVdsf = themeAttr === 'vdsf-overdrive';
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

interface GlUniformLocations {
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

interface WebGlLoseContextExt {
  loseContext?: () => void;
  restoreContext?: () => void;
}

export interface GlPoolSlot {
  canvas: HTMLCanvasElement;
  gl: WebGL2RenderingContext;
  program: WebGLProgram;
  vao: WebGLVertexArrayObject | null;
  texInactive: WebGLTexture;
  texActive: WebGLTexture;
  texInactiveWidth: number;
  texInactiveHeight: number;
  texActiveWidth: number;
  texActiveHeight: number;
  uniforms: GlUniformLocations;
  active: boolean;
  pinned: boolean;
  lastUsedSeq: number;
  onEvicted?: (loseExt: WebGlLoseContextExt | null) => void;
}

function compileShader(
  gl: WebGL2RenderingContext,
  type: number,
  source: string,
): WebGLShader | null {
  const shader = gl.createShader(type);
  if (!shader) return null;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    gl.deleteShader(shader);
    return null;
  }
  return shader;
}

function createLinearClampTexture(gl: WebGL2RenderingContext): WebGLTexture | null {
  const tex = gl.createTexture();
  if (!tex) return null;
  if (typeof gl.activeTexture === 'function' && typeof gl.TEXTURE0 === 'number') {
    gl.activeTexture(gl.TEXTURE0);
  }
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const pixel = new Uint8Array([0, 0, 0, 0]);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
  return tex;
}

function setUnpackPremultiplyAlphaFalse(gl: WebGL2RenderingContext): void {
  if (
    typeof gl.pixelStorei === 'function' &&
    typeof gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL === 'number'
  ) {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
  }
}

function shrinkTextureTo1x1(
  gl: WebGL2RenderingContext,
  textureUnit: number,
  texture: WebGLTexture,
): void {
  if (typeof gl.isContextLost === 'function' && gl.isContextLost()) return;
  gl.activeTexture(textureUnit);
  gl.bindTexture(gl.TEXTURE_2D, texture);
  const pixel = new Uint8Array([0, 0, 0, 0]);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
}

function getLoseContextExt(gl: WebGL2RenderingContext): WebGlLoseContextExt | null {
  try {
    return gl.getExtension('WEBGL_lose_context') as WebGlLoseContextExt | null;
  } catch {
    return null;
  }
}

function disposeGlSlot(slot: GlPoolSlot, preResolvedLoseExt?: WebGlLoseContextExt | null): void {
  const { gl } = slot;
  try {
    const contextLost = typeof gl.isContextLost === 'function' && gl.isContextLost();
    if (!contextLost) {
      gl.deleteTexture(slot.texInactive);
      gl.deleteTexture(slot.texActive);
      if (slot.vao) {
        gl.deleteVertexArray(slot.vao);
      }
      gl.deleteProgram(slot.program);
    }
    const loseExt = preResolvedLoseExt !== undefined ? preResolvedLoseExt : getLoseContextExt(gl);
    loseExt?.loseContext?.();
  } catch {
    // 上下文已失效时忽略二次释放异常
  }
}

/**
 * 全局 WebGL2 上下文 LRU 池：
 * 桌面端默认上限 `MAX_ACTIVE_GL_CONTEXTS_DESKTOP = 8`，移动端严格限制 `MAX_ACTIVE_GL_CONTEXTS_MOBILE = 3`；
 * 驱逐按「非 pinned 空闲 -> 非 pinned 活跃 -> pinned 空闲 -> pinned 活跃」优先级执行，
 * 保障常驻主导航轨道（`pinned: true`）永不被页面内临时控件挤出。
 */
export class LiquidGlassGlPool {
  private readonly maxContexts: number;
  private readonly slots = new Map<HTMLCanvasElement, GlPoolSlot>();
  private seq = 0;

  constructor(maxContexts = MAX_ACTIVE_GL_CONTEXTS) {
    this.maxContexts = Math.max(1, maxContexts);
  }

  getActiveCount(): number {
    return this.slots.size;
  }

  has(canvas: HTMLCanvasElement): boolean {
    return this.slots.has(canvas);
  }

  hasAnyActiveSlot(excludeCanvas?: HTMLCanvasElement): boolean {
    for (const slot of this.slots.values()) {
      if (slot.active && slot.canvas !== excludeCanvas) {
        return true;
      }
    }
    return false;
  }

  markActive(canvas: HTMLCanvasElement, active: boolean): void {
    const existing = this.slots.get(canvas);
    if (!existing) return;
    existing.active = active;
    existing.lastUsedSeq = ++this.seq;
  }

  setPinned(canvas: HTMLCanvasElement, pinned: boolean): void {
    const existing = this.slots.get(canvas);
    if (!existing) return;
    existing.pinned = pinned;
  }

  acquire(
    canvas: HTMLCanvasElement,
    options?: {
      onEvicted?: (loseExt: WebGlLoseContextExt | null) => void;
      active?: boolean;
      pinned?: boolean;
    },
  ): GlPoolSlot | null {
    const existing = this.slots.get(canvas);
    if (existing) {
      if (typeof existing.gl.isContextLost === 'function' && existing.gl.isContextLost()) {
        this.slots.delete(canvas);
      } else {
        existing.lastUsedSeq = ++this.seq;
        if (options?.onEvicted !== undefined) {
          existing.onEvicted = options.onEvicted;
        }
        if (options?.active !== undefined) {
          existing.active = options.active;
        }
        if (options?.pinned !== undefined) {
          existing.pinned = options.pinned;
        }
        return existing;
      }
    }

    if (this.slots.size >= this.maxContexts) {
      this.evictLeastRecentlyUsed();
    }

    let gl: WebGL2RenderingContext | null = null;
    try {
      gl = canvas.getContext('webgl2', {
        alpha: true,
        antialias: false,
        depth: false,
        stencil: false,
        premultipliedAlpha: true,
        preserveDrawingBuffer: false,
        powerPreference: 'high-performance',
      });
    } catch {
      gl = null;
    }

    if (!gl || (typeof gl.isContextLost === 'function' && gl.isContextLost())) {
      return null;
    }

    const vs = compileShader(gl, gl.VERTEX_SHADER, LIQUID_GLASS_VERTEX_SHADER);
    if (!vs) return null;
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, LIQUID_GLASS_FRAGMENT_SHADER);
    if (!fs) {
      gl.deleteShader(vs);
      return null;
    }

    const program = gl.createProgram();
    if (!program) {
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      return null;
    }

    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);

    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      gl.deleteProgram(program);
      return null;
    }

    const vao = typeof gl.createVertexArray === 'function' ? gl.createVertexArray() : null;
    const texInactive = createLinearClampTexture(gl);
    const texActive = createLinearClampTexture(gl);
    if (!texInactive || !texActive) {
      if (texInactive) gl.deleteTexture(texInactive);
      if (texActive) gl.deleteTexture(texActive);
      if (vao) gl.deleteVertexArray(vao);
      gl.deleteProgram(program);
      return null;
    }

    const uniforms: GlUniformLocations = {
      uSceneInactive: gl.getUniformLocation(program, 'uSceneInactive'),
      uSceneActive: gl.getUniformLocation(program, 'uSceneActive'),
      uCanvasSize: gl.getUniformLocation(program, 'uCanvasSize'),
      uDropletCenter: gl.getUniformLocation(program, 'uDropletCenter'),
      uDropletHalfSize: gl.getUniformLocation(program, 'uDropletHalfSize'),
      uCornerRadius: gl.getUniformLocation(program, 'uCornerRadius'),
      uHighlightRect: gl.getUniformLocation(program, 'uHighlightRect'),
      uHighlightMix: gl.getUniformLocation(program, 'uHighlightMix'),
      uAlpha: gl.getUniformLocation(program, 'uAlpha'),
      uLift: gl.getUniformLocation(program, 'uLift'),
      uMotionEnergy: gl.getUniformLocation(program, 'uMotionEnergy'),
      uVelocityNorm: gl.getUniformLocation(program, 'uVelocityNorm'),
      uIntensityScale: gl.getUniformLocation(program, 'uIntensityScale'),
      uIsDark: gl.getUniformLocation(program, 'uIsDark'),
      uIsVdsf: gl.getUniformLocation(program, 'uIsVdsf'),
      uAccentRgb: gl.getUniformLocation(program, 'uAccentRgb'),
      uBevelRatio: gl.getUniformLocation(program, 'uBevelRatio'),
      uGlassThickness: gl.getUniformLocation(program, 'uGlassThickness'),
      uDomeMagnify: gl.getUniformLocation(program, 'uDomeMagnify'),
      uDispersionGain: gl.getUniformLocation(program, 'uDispersionGain'),
    };

    const slot: GlPoolSlot = {
      canvas,
      gl,
      program,
      vao,
      texInactive,
      texActive,
      texInactiveWidth: 1,
      texInactiveHeight: 1,
      texActiveWidth: 1,
      texActiveHeight: 1,
      uniforms,
      active: options?.active ?? false,
      pinned: options?.pinned ?? false,
      lastUsedSeq: ++this.seq,
      onEvicted: options?.onEvicted,
    };
    this.slots.set(canvas, slot);
    return slot;
  }

  release(canvas: HTMLCanvasElement): void {
    const slot = this.slots.get(canvas);
    if (!slot) return;
    this.slots.delete(canvas);
    disposeGlSlot(slot);
  }

  clear(): void {
    for (const slot of this.slots.values()) {
      disposeGlSlot(slot);
    }
    this.slots.clear();
  }

  private evictLeastRecentlyUsed(): void {
    let victim: GlPoolSlot | null = null;
    // 1. 优先驱逐非 pinned 且空闲的最久未用槽位
    for (const slot of this.slots.values()) {
      if (!slot.pinned && !slot.active && (!victim || slot.lastUsedSeq < victim.lastUsedSeq)) {
        victim = slot;
      }
    }
    // 2. 其次驱逐非 pinned 且活跃的最久未用槽位
    if (!victim) {
      for (const slot of this.slots.values()) {
        if (!slot.pinned && (!victim || slot.lastUsedSeq < victim.lastUsedSeq)) {
          victim = slot;
        }
      }
    }
    // 3. 仅当全池均为 pinned 时，按空闲优先再驱逐最久未用的 pinned 槽位
    if (!victim) {
      for (const slot of this.slots.values()) {
        if (!slot.active && (!victim || slot.lastUsedSeq < victim.lastUsedSeq)) {
          victim = slot;
        }
      }
    }
    if (!victim) {
      for (const slot of this.slots.values()) {
        if (!victim || slot.lastUsedSeq < victim.lastUsedSeq) {
          victim = slot;
        }
      }
    }
    if (!victim) return;
    this.slots.delete(victim.canvas);
    // 先取扩展句柄并通知宿主标记「池主动驱逐」，再触发 loseContext，确保无论同步或异步派发 webglcontextlost 均不会误判为永久硬件丢失
    const loseExt = getLoseContextExt(victim.gl);
    victim.onEvicted?.(loseExt);
    disposeGlSlot(victim, loseExt);
  }
}

function resolveTexImageSourceSize(source: TexImageSource): { width: number; height: number } {
  if ('videoWidth' in source && 'videoHeight' in source) {
    return {
      width: source.videoWidth || source.width || 0,
      height: source.videoHeight || source.height || 0,
    };
  }
  if ('naturalWidth' in source && 'naturalHeight' in source) {
    return {
      width: source.naturalWidth || source.width || 0,
      height: source.naturalHeight || source.height || 0,
    };
  }
  if ('width' in source && 'height' in source) {
    return {
      width: Number(source.width) || 0,
      height: Number(source.height) || 0,
    };
  }
  return { width: 0, height: 0 };
}

function uploadTextureInPlaceOrAllocate(
  gl: WebGL2RenderingContext,
  textureUnit: number,
  texture: WebGLTexture,
  source: TexImageSource,
  lastWidth: number,
  lastHeight: number,
): { width: number; height: number } {
  const { width, height } = resolveTexImageSourceSize(source);
  if (width <= 0 || height <= 0) {
    return { width: lastWidth, height: lastHeight };
  }
  gl.activeTexture(textureUnit);
  gl.bindTexture(gl.TEXTURE_2D, texture);
  // 同尺寸刷新改走 texSubImage2D，避免 Metal / ANGLE 重分配纹理显存引发帧抖动
  if (width === lastWidth && height === lastHeight && typeof gl.texSubImage2D === 'function') {
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, source);
    return { width, height };
  }
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
  return { width, height };
}

export const liquidGlassGlPool = new LiquidGlassGlPool(MAX_ACTIVE_GL_CONTEXTS);

export const MAX_SHARED_TEXTURE_SLOTS = 16;
const SHARED_GL_MIN_WIDTH = 512;
const SHARED_GL_MIN_HEIGHT = 256;
const SHARED_GL_BUCKET_PX = 128;
const SHARED_GL_MAX_DIM = 4096;

/**
 * 依据当前液滴/透镜几何与片元阴影衰减半径计算紧凑 `gl.scissor` 像素矩形（WebGL 左下原点），
 * 仅对液滴包络区执行 5 通道色散片元着色，削减 65%–95% 透明像素着色开销，并可选交集滚动容器裁剪区。
 */
export function computeDropletScissorBox(
  params: LiquidGlassFrameParams,
  safeDpr: number,
  viewportOriginX: number,
  viewportOriginY: number,
  backingWidth: number,
  backingHeight: number,
): { x: number; y: number; w: number; h: number } {
  // 片元着色器外阴影在 d > 26px 且 alpha < 0.002 时丢弃，最大下偏移 <= 7.6px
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
  const rawX1 = viewportOriginX + Math.floor(leftCss * safeDpr);
  const rawX2 = viewportOriginX + Math.ceil(rightCss * safeDpr);
  const rawY1 = viewportOriginY + Math.floor(pixelH - bottomCss * safeDpr);
  const rawY2 = viewportOriginY + Math.ceil(pixelH - topCss * safeDpr);

  const x1 = Math.max(0, Math.min(backingWidth, rawX1));
  const x2 = Math.max(x1, Math.min(backingWidth, rawX2));
  const y1 = Math.max(0, Math.min(backingHeight, rawY1));
  const y2 = Math.max(y1, Math.min(backingHeight, rawY2));

  return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
}

interface SharedTextureSlot {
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

interface SharedRendererListener {
  onContextLost: () => void;
  onContextRestored: () => void;
}

/**
 * 全局单例直出合成 WebGL2 液态光学覆层渲染器：
 * - 整页仅创建 1 个永久挂于 `document.body` 的 `position: fixed` WebGL2 `<canvas>`，GLSL 着色器全生命周期仅编译 1 次；
 * - 彻底摒弃 `ctx2d.drawImage(offscreenWebGLCanvas)` 离屏回读（根治 Chromium OOP-R `DoEndRasterCHROMIUM` 与 `WaitForToken` 阻塞）；
 * - 活跃飞行期通过纯 GPU `transform: translate3d(...)` 停靠到目标段控件上方，并叠加紧凑液滴 `gl.scissor` 硬件裁切。
 */
export class SharedLiquidGlassGlRenderer {
  private readonly maxTextureSlots: number;
  private readonly createOverlayCanvas: () => HTMLCanvasElement | null;
  private overlayCanvas: HTMLCanvasElement | null = null;
  private gl: WebGL2RenderingContext | null = null;
  private program: WebGLProgram | null = null;
  private vao: WebGLVertexArrayObject | null = null;
  private uniforms: GlUniformLocations | null = null;
  private contextLost = false;
  private initialized = false;
  private pipelinePrewarmed = false;
  private seq = 0;
  private activeOverlayOwner: object | null = null;
  private overlayVisible = false;
  private lastOverlayDpr = 0;
  private lastOverlayTransform = '';
  private readonly textureSlots = new Map<object, SharedTextureSlot>();
  private readonly listeners = new Map<object, SharedRendererListener>();

  private readonly handleContextLost = (event: Event): void => {
    event.preventDefault();
    this.contextLost = true;
    this.initialized = false;
    this.pipelinePrewarmed = false;
    this.activeOverlayOwner = null;
    this.hideOverlayElement();
    this.gl = null;
    this.program = null;
    this.vao = null;
    this.uniforms = null;
    this.textureSlots.clear();
    for (const listener of this.listeners.values()) {
      listener.onContextLost();
    }
  };

  private readonly handleContextRestored = (): void => {
    this.contextLost = false;
    this.ensureReady();
    for (const listener of this.listeners.values()) {
      listener.onContextRestored();
    }
  };

  constructor(options?: {
    maxTextureSlots?: number;
    createOverlayCanvas?: () => HTMLCanvasElement | null;
  }) {
    this.maxTextureSlots = Math.max(2, options?.maxTextureSlots ?? MAX_SHARED_TEXTURE_SLOTS);
    this.createOverlayCanvas =
      options?.createOverlayCanvas ??
      (() => (typeof document !== 'undefined' ? document.createElement('canvas') : null));
  }

  getActiveContextCount(): number {
    return this.initialized && this.gl && !this.contextLost ? 1 : 0;
  }

  getTextureSlotCount(): number {
    return this.textureSlots.size;
  }

  getOverlayCanvas(): HTMLCanvasElement | null {
    return this.overlayCanvas;
  }

  isReady(): boolean {
    if (!this.initialized || !this.gl || !this.program || !this.uniforms || this.contextLost) {
      return false;
    }
    if (typeof this.gl.isContextLost === 'function' && this.gl.isContextLost()) {
      return false;
    }
    return true;
  }

  isPipelineWarm(): boolean {
    return this.isReady() && this.pipelinePrewarmed;
  }

  registerListener(owner: object, listener: SharedRendererListener): void {
    this.listeners.set(owner, listener);
  }

  private hideOverlayElement(): void {
    if (!this.overlayVisible && this.overlayCanvas) {
      this.overlayCanvas.style.visibility = 'hidden';
      this.overlayCanvas.style.opacity = '0';
      return;
    }
    this.overlayVisible = false;
    if (this.overlayCanvas) {
      this.overlayCanvas.style.visibility = 'hidden';
      this.overlayCanvas.style.opacity = '0';
    }
  }

  hideOverlayForOwner(owner: object): void {
    if (this.activeOverlayOwner !== owner) return;
    this.activeOverlayOwner = null;
    this.hideOverlayElement();
  }

  unregisterOwner(owner: object): void {
    this.hideOverlayForOwner(owner);
    this.listeners.delete(owner);
    this.releaseOwnerTextures(owner);
  }

  /**
   * 释放指定控件占用的 WebGL2 场景纹理而不销毁单例上下文（0 上下文丢失、0 着色器重编译），
   * 适用于保活面板切入后台隐藏态时主动归还 GPU IOSurface 显存。
   */
  releaseOwnerTextures(owner: object): boolean {
    this.hideOverlayForOwner(owner);
    const slot = this.textureSlots.get(owner);
    if (!slot) return false;
    this.textureSlots.delete(owner);
    if (this.gl && !this.contextLost) {
      const lost = typeof this.gl.isContextLost === 'function' && this.gl.isContextLost();
      if (!lost) {
        try {
          this.gl.deleteTexture(slot.texInactive);
          this.gl.deleteTexture(slot.texActive);
        } catch {
          // 忽略上下文已失效时的纹理释放异常
        }
      }
    }
    return true;
  }

  /**
   * 批量释放处于非活跃、非常驻（或满足筛选条件）面板内的场景纹理，避免隐藏页长期钉住 IOSurface 池。
   */
  releaseInactivePanelTextures(predicate?: (owner: object) => boolean): number {
    const victims: object[] = [];
    for (const slot of this.textureSlots.values()) {
      if (slot.active) continue;
      if (predicate ? predicate(slot.owner) : !slot.pinned) {
        victims.push(slot.owner);
      }
    }
    let released = 0;
    for (const owner of victims) {
      if (this.releaseOwnerTextures(owner)) {
        released += 1;
      }
    }
    return released;
  }

  hasAnyActiveOwner(excludeOwner?: object): boolean {
    for (const slot of this.textureSlots.values()) {
      if (slot.active && slot.owner !== excludeOwner) {
        return true;
      }
    }
    return false;
  }

  markActive(owner: object, active: boolean): void {
    const slot = this.textureSlots.get(owner);
    if (slot) {
      slot.active = active;
      slot.lastUsedSeq = ++this.seq;
    }
    if (!active) {
      this.hideOverlayForOwner(owner);
    }
  }

  setPinned(owner: object, pinned: boolean): void {
    const slot = this.textureSlots.get(owner);
    if (!slot) return;
    slot.pinned = pinned;
  }

  hasUploadedTextures(owner: object): boolean {
    return Boolean(this.textureSlots.get(owner)?.hasTextures);
  }

  private configureOverlayCanvas(canvas: HTMLCanvasElement): void {
    canvas.setAttribute('aria-hidden', 'true');
    canvas.dataset.liquidDropletOverlay = '1';
    canvas.dataset.liquidDropletCanvas = '1';
    canvas.dataset.opticalEngine = 'webgl2';
    canvas.dataset.glReady = '0';
    canvas.dataset.glActive = '0';
    canvas.dataset.glErrors = '0';
    canvas.style.position = 'fixed';
    canvas.style.left = '0px';
    canvas.style.top = '0px';
    canvas.style.pointerEvents = 'none';
    canvas.style.zIndex = '9999';
    canvas.style.contain = 'strict';
    canvas.style.willChange = 'transform, opacity';
    canvas.style.visibility = 'hidden';
    canvas.style.opacity = '0';
    canvas.style.transform = 'translate3d(0px, 0px, 0)';
    this.lastOverlayTransform = 'translate3d(0px, 0px, 0)';
    this.overlayVisible = false;
    if (typeof document !== 'undefined' && document.body && !canvas.parentElement) {
      document.body.appendChild(canvas);
    }
  }

  ensureReady(): boolean {
    if (this.isReady()) return true;
    if (this.contextLost) return false;

    if (!this.overlayCanvas) {
      const created = this.createOverlayCanvas();
      if (!created) return false;
      created.width = SHARED_GL_MIN_WIDTH;
      created.height = SHARED_GL_MIN_HEIGHT;
      const initDpr = resolveSharedOverlayDpr();
      created.style.width = `${(SHARED_GL_MIN_WIDTH / initDpr).toFixed(2)}px`;
      created.style.height = `${(SHARED_GL_MIN_HEIGHT / initDpr).toFixed(2)}px`;
      this.lastOverlayDpr = initDpr;
      this.configureOverlayCanvas(created);
      created.addEventListener('webglcontextlost', this.handleContextLost, false);
      created.addEventListener('webglcontextrestored', this.handleContextRestored, false);
      this.overlayCanvas = created;
    }

    let gl: WebGL2RenderingContext | null = null;
    try {
      gl = this.overlayCanvas.getContext('webgl2', {
        alpha: true,
        antialias: false,
        depth: false,
        stencil: false,
        premultipliedAlpha: true,
        preserveDrawingBuffer: false,
        powerPreference: 'high-performance',
      });
    } catch {
      gl = null;
    }

    if (!gl || (typeof gl.isContextLost === 'function' && gl.isContextLost())) {
      return false;
    }

    const vs = compileShader(gl, gl.VERTEX_SHADER, LIQUID_GLASS_VERTEX_SHADER);
    if (!vs) return false;
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, LIQUID_GLASS_FRAGMENT_SHADER);
    if (!fs) {
      gl.deleteShader(vs);
      return false;
    }

    const program = gl.createProgram();
    if (!program) {
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      return false;
    }

    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);

    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      gl.deleteProgram(program);
      return false;
    }

    const vao = typeof gl.createVertexArray === 'function' ? gl.createVertexArray() : null;
    const uniforms: GlUniformLocations = {
      uSceneInactive: gl.getUniformLocation(program, 'uSceneInactive'),
      uSceneActive: gl.getUniformLocation(program, 'uSceneActive'),
      uCanvasSize: gl.getUniformLocation(program, 'uCanvasSize'),
      uDropletCenter: gl.getUniformLocation(program, 'uDropletCenter'),
      uDropletHalfSize: gl.getUniformLocation(program, 'uDropletHalfSize'),
      uCornerRadius: gl.getUniformLocation(program, 'uCornerRadius'),
      uHighlightRect: gl.getUniformLocation(program, 'uHighlightRect'),
      uHighlightMix: gl.getUniformLocation(program, 'uHighlightMix'),
      uAlpha: gl.getUniformLocation(program, 'uAlpha'),
      uLift: gl.getUniformLocation(program, 'uLift'),
      uMotionEnergy: gl.getUniformLocation(program, 'uMotionEnergy'),
      uVelocityNorm: gl.getUniformLocation(program, 'uVelocityNorm'),
      uIntensityScale: gl.getUniformLocation(program, 'uIntensityScale'),
      uIsDark: gl.getUniformLocation(program, 'uIsDark'),
      uIsVdsf: gl.getUniformLocation(program, 'uIsVdsf'),
      uAccentRgb: gl.getUniformLocation(program, 'uAccentRgb'),
      uBevelRatio: gl.getUniformLocation(program, 'uBevelRatio'),
      uGlassThickness: gl.getUniformLocation(program, 'uGlassThickness'),
      uDomeMagnify: gl.getUniformLocation(program, 'uDomeMagnify'),
      uDispersionGain: gl.getUniformLocation(program, 'uDispersionGain'),
    };

    this.gl = gl;
    this.program = program;
    this.vao = vao;
    this.uniforms = uniforms;
    this.initialized = true;
    this.pipelinePrewarmed = false;
    return true;
  }

  private evictOldestTextureSlot(): void {
    let victim: SharedTextureSlot | null = null;
    for (const slot of this.textureSlots.values()) {
      if (!slot.pinned && !slot.active && (!victim || slot.lastUsedSeq < victim.lastUsedSeq)) {
        victim = slot;
      }
    }
    if (!victim) {
      for (const slot of this.textureSlots.values()) {
        if (!slot.active && (!victim || slot.lastUsedSeq < victim.lastUsedSeq)) {
          victim = slot;
        }
      }
    }
    if (!victim) {
      for (const slot of this.textureSlots.values()) {
        if (!victim || slot.lastUsedSeq < victim.lastUsedSeq) {
          victim = slot;
        }
      }
    }
    if (!victim) return;
    this.textureSlots.delete(victim.owner);
    if (this.gl && !this.contextLost) {
      try {
        this.gl.deleteTexture(victim.texInactive);
        this.gl.deleteTexture(victim.texActive);
      } catch {
        // 忽略上下文失效异常
      }
    }
  }

  private ensureTextureSlot(
    owner: object,
    options?: { active?: boolean; pinned?: boolean },
  ): SharedTextureSlot | null {
    if (!this.ensureReady() || !this.gl) return null;
    const existing = this.textureSlots.get(owner);
    if (existing) {
      existing.lastUsedSeq = ++this.seq;
      if (options?.active !== undefined) existing.active = options.active;
      if (options?.pinned !== undefined) existing.pinned = options.pinned;
      return existing;
    }

    if (this.textureSlots.size >= this.maxTextureSlots) {
      this.evictOldestTextureSlot();
    }

    const texInactive = createLinearClampTexture(this.gl);
    const texActive = createLinearClampTexture(this.gl);
    if (!texInactive || !texActive) {
      if (texInactive) this.gl.deleteTexture(texInactive);
      if (texActive) this.gl.deleteTexture(texActive);
      return null;
    }

    const slot: SharedTextureSlot = {
      owner,
      texInactive,
      texActive,
      texInactiveWidth: 1,
      texInactiveHeight: 1,
      texActiveWidth: 1,
      texActiveHeight: 1,
      hasTextures: false,
      active: options?.active ?? false,
      pinned: options?.pinned ?? false,
      lastUsedSeq: ++this.seq,
    };
    this.textureSlots.set(owner, slot);
    return slot;
  }

  prewarmPipeline(owner: object, targetWidthPx?: number, targetHeightPx?: number): boolean {
    if (this.isPipelineWarm()) {
      this.ensureTextureSlot(owner, { active: false });
      return true;
    }
    const slot = this.ensureTextureSlot(owner, { active: false });
    if (!slot || !this.gl || !this.program || !this.uniforms || !this.overlayCanvas) {
      return false;
    }

    const gl = this.gl;
    const uniforms = this.uniforms;
    try {
      const desiredW = Math.min(
        SHARED_GL_MAX_DIM,
        Math.max(
          SHARED_GL_MIN_WIDTH,
          typeof targetWidthPx === 'number' && Number.isFinite(targetWidthPx)
            ? Math.ceil(targetWidthPx / SHARED_GL_BUCKET_PX) * SHARED_GL_BUCKET_PX
            : SHARED_GL_MIN_WIDTH,
        ),
      );
      const desiredH = Math.min(
        SHARED_GL_MAX_DIM,
        Math.max(
          SHARED_GL_MIN_HEIGHT,
          typeof targetHeightPx === 'number' && Number.isFinite(targetHeightPx)
            ? Math.ceil(targetHeightPx / SHARED_GL_BUCKET_PX) * SHARED_GL_BUCKET_PX
            : SHARED_GL_MIN_HEIGHT,
        ),
      );
      if (this.overlayCanvas.width < desiredW || this.overlayCanvas.height < desiredH) {
        const nextW = Math.max(this.overlayCanvas.width, desiredW);
        const nextH = Math.max(this.overlayCanvas.height, desiredH);
        this.overlayCanvas.width = nextW;
        this.overlayCanvas.height = nextH;
        const safeDpr = Math.max(1, this.lastOverlayDpr || 1);
        this.overlayCanvas.style.width = `${(nextW / safeDpr).toFixed(2)}px`;
        this.overlayCanvas.style.height = `${(nextH / safeDpr).toFixed(2)}px`;
      }

      if (typeof gl.disable === 'function' && typeof gl.SCISSOR_TEST === 'number') {
        gl.disable(gl.SCISSOR_TEST);
      }
      gl.viewport(0, 0, 1, 1);
      gl.disable(gl.BLEND);
      gl.useProgram(this.program);
      if (this.vao) {
        gl.bindVertexArray(this.vao);
      }

      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, slot.texInactive);
      gl.uniform1i(uniforms.uSceneInactive, 0);

      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, slot.texActive);
      gl.uniform1i(uniforms.uSceneActive, 1);

      gl.uniform2f(uniforms.uCanvasSize, 1, 1);
      gl.uniform2f(uniforms.uDropletCenter, 0.5, 0.5);
      gl.uniform2f(uniforms.uDropletHalfSize, 4, 4);
      gl.uniform1f(uniforms.uCornerRadius, 1);
      gl.uniform4f(uniforms.uHighlightRect, 0, 0, 0, 0);
      gl.uniform1f(uniforms.uHighlightMix, 0);
      gl.uniform1f(uniforms.uAlpha, 0.01);
      gl.uniform1f(uniforms.uLift, 0.5);
      gl.uniform1f(uniforms.uMotionEnergy, 0.5);
      gl.uniform2f(uniforms.uVelocityNorm, 0, 0);
      gl.uniform1f(uniforms.uIntensityScale, 1);
      gl.uniform1f(uniforms.uIsDark, 0);
      gl.uniform1f(uniforms.uIsVdsf, 0);
      gl.uniform3f(uniforms.uAccentRgb, 0, 0.45, 0.86);
      gl.uniform1f(uniforms.uBevelRatio, 0.36);
      gl.uniform1f(uniforms.uGlassThickness, 19);
      gl.uniform1f(uniforms.uDomeMagnify, 0.1);
      gl.uniform1f(uniforms.uDispersionGain, 0.7);

      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      this.pipelinePrewarmed = true;
      slot.active = false;
      return true;
    } catch {
      return false;
    }
  }

  uploadDualTextures(
    owner: object,
    inactiveSource: TexImageSource,
    activeSource: TexImageSource,
    pinned: boolean,
  ): boolean {
    const slot = this.ensureTextureSlot(owner, { active: true, pinned });
    if (!slot || !this.gl) return false;
    const gl = this.gl;
    try {
      setUnpackPremultiplyAlphaFalse(gl);
      const nextInactive = uploadTextureInPlaceOrAllocate(
        gl,
        gl.TEXTURE0,
        slot.texInactive,
        inactiveSource,
        slot.texInactiveWidth,
        slot.texInactiveHeight,
      );
      slot.texInactiveWidth = nextInactive.width;
      slot.texInactiveHeight = nextInactive.height;

      const nextActive = uploadTextureInPlaceOrAllocate(
        gl,
        gl.TEXTURE1,
        slot.texActive,
        activeSource,
        slot.texActiveWidth,
        slot.texActiveHeight,
      );
      slot.texActiveWidth = nextActive.width;
      slot.texActiveHeight = nextActive.height;

      slot.hasTextures = true;
      return true;
    } catch {
      return false;
    }
  }

  uploadSingleTexture(owner: object, source: TexImageSource, pinned: boolean): boolean {
    const slot = this.ensureTextureSlot(owner, { active: true, pinned });
    if (!slot || !this.gl) return false;
    const gl = this.gl;
    try {
      setUnpackPremultiplyAlphaFalse(gl);
      const nextInactive = uploadTextureInPlaceOrAllocate(
        gl,
        gl.TEXTURE0,
        slot.texInactive,
        source,
        slot.texInactiveWidth,
        slot.texInactiveHeight,
      );
      slot.texInactiveWidth = nextInactive.width;
      slot.texInactiveHeight = nextInactive.height;

      slot.hasTextures = true;
      return true;
    } catch {
      return false;
    }
  }

  renderDirectOverlay(owner: object, params: LiquidGlassFrameParams, pinned: boolean): boolean {
    if (params.alpha <= 0.001) {
      this.hideOverlayForOwner(owner);
      return true;
    }

    const slot = this.ensureTextureSlot(owner, { active: true, pinned });
    if (!slot || !this.gl || !this.program || !this.uniforms || !this.overlayCanvas) {
      return false;
    }

    const gl = this.gl;
    const uniforms = this.uniforms;
    const overlayCanvas = this.overlayCanvas;
    const rawDpr = resolveSharedOverlayDpr(params.dpr);
    const maxCssDim = Math.max(1, params.canvasWidthCss, params.canvasHeightCss);
    const safeDpr = Math.min(rawDpr, SHARED_GL_MAX_DIM / maxCssDim);
    const pixelW = Math.max(
      1,
      Math.min(SHARED_GL_MAX_DIM, Math.round(params.canvasWidthCss * safeDpr)),
    );
    const pixelH = Math.max(
      1,
      Math.min(SHARED_GL_MAX_DIM, Math.round(params.canvasHeightCss * safeDpr)),
    );

    const neededW = Math.min(
      SHARED_GL_MAX_DIM,
      Math.max(
        overlayCanvas.width || SHARED_GL_MIN_WIDTH,
        Math.ceil(pixelW / SHARED_GL_BUCKET_PX) * SHARED_GL_BUCKET_PX,
      ),
    );
    const neededH = Math.min(
      SHARED_GL_MAX_DIM,
      Math.max(
        overlayCanvas.height || SHARED_GL_MIN_HEIGHT,
        Math.ceil(pixelH / SHARED_GL_BUCKET_PX) * SHARED_GL_BUCKET_PX,
      ),
    );

    if (
      overlayCanvas.width !== neededW ||
      overlayCanvas.height !== neededH ||
      Math.abs(this.lastOverlayDpr - safeDpr) > 0.0001
    ) {
      if (overlayCanvas.width !== neededW) overlayCanvas.width = neededW;
      if (overlayCanvas.height !== neededH) overlayCanvas.height = neededH;
      overlayCanvas.style.width = `${(neededW / safeDpr).toFixed(2)}px`;
      overlayCanvas.style.height = `${(neededH / safeDpr).toFixed(2)}px`;
      this.lastOverlayDpr = safeDpr;
    }

    const nextTransform = `translate3d(${(params.overlayLeftCss ?? 0).toFixed(2)}px, ${(params.overlayTopCss ?? 0).toFixed(2)}px, 0)`;
    if (nextTransform !== this.lastOverlayTransform) {
      this.lastOverlayTransform = nextTransform;
      overlayCanvas.style.transform = nextTransform;
    }

    this.activeOverlayOwner = owner;
    if (!this.overlayVisible) {
      this.overlayVisible = true;
      overlayCanvas.style.visibility = 'visible';
      overlayCanvas.style.opacity = '1';
    }

    const canScissor =
      typeof gl.scissor === 'function' &&
      typeof gl.enable === 'function' &&
      typeof gl.disable === 'function' &&
      typeof gl.SCISSOR_TEST === 'number';

    // WebGL y 轴向上：将目标段画布对齐至覆层左上角 (0, 0, pixelW, pixelH)，无需缩容或重排 CSS 盒。
    const glBottomY = Math.max(0, overlayCanvas.height - pixelH);
    if (canScissor) {
      gl.disable(gl.SCISSOR_TEST);
    }
    gl.disable(gl.BLEND);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    const scissor = computeDropletScissorBox(
      params,
      safeDpr,
      0,
      glBottomY,
      overlayCanvas.width,
      overlayCanvas.height,
    );
    if (scissor.w <= 0 || scissor.h <= 0) {
      return true;
    }

    gl.viewport(0, glBottomY, pixelW, pixelH);
    if (canScissor) {
      gl.enable(gl.SCISSOR_TEST);
      gl.scissor(scissor.x, scissor.y, scissor.w, scissor.h);
    }

    gl.useProgram(this.program);
    if (this.vao) {
      gl.bindVertexArray(this.vao);
    }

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
    gl.uniform3f(
      uniforms.uAccentRgb,
      params.accentRgb[0],
      params.accentRgb[1],
      params.accentRgb[2],
    );
    gl.uniform1f(uniforms.uBevelRatio, params.bevelRatio);
    gl.uniform1f(uniforms.uGlassThickness, params.glassThickness);
    gl.uniform1f(uniforms.uDomeMagnify, params.domeMagnify);
    gl.uniform1f(uniforms.uDispersionGain, params.dispersionGain);

    gl.drawArrays(gl.TRIANGLES, 0, 3);
    this.pipelinePrewarmed = true;
    return true;
  }

  dispose(): void {
    this.activeOverlayOwner = null;
    this.hideOverlayElement();
    if (this.gl && !this.contextLost) {
      for (const slot of this.textureSlots.values()) {
        try {
          this.gl.deleteTexture(slot.texInactive);
          this.gl.deleteTexture(slot.texActive);
        } catch {
          // 忽略上下文失效异常
        }
      }
      try {
        if (this.vao) this.gl.deleteVertexArray(this.vao);
        if (this.program) this.gl.deleteProgram(this.program);
        getLoseContextExt(this.gl)?.loseContext?.();
      } catch {
        // 忽略二次释放异常
      }
    }
    this.textureSlots.clear();
    this.listeners.clear();
    if (this.overlayCanvas) {
      this.overlayCanvas.removeEventListener('webglcontextlost', this.handleContextLost, false);
      this.overlayCanvas.removeEventListener(
        'webglcontextrestored',
        this.handleContextRestored,
        false,
      );
      this.overlayCanvas.remove();
      this.overlayCanvas = null;
    }
    this.gl = null;
    this.program = null;
    this.vao = null;
    this.uniforms = null;
    this.initialized = false;
    this.pipelinePrewarmed = false;
    this.contextLost = false;
    this.lastOverlayDpr = 0;
    this.lastOverlayTransform = '';
  }
}

export const sharedLiquidGlassRenderer = new SharedLiquidGlassGlRenderer();

/**
 * 单控件 WebGL2 光学渲染内核：
 * - 默认委托全局单例直出覆层 `sharedLiquidGlassRenderer`（整页 1 个直出 WebGL2 `<canvas>` + 0 次 `drawImage` 回读 + 紧凑 `gl.scissor`）；
 * - 显式传入 `pool` 时直接绑定目标 `<canvas>` 渲染（供光学实验室专属直出上下文与池级单测使用）。
 */
export class LiquidGlassGlEngine {
  private readonly canvas: HTMLCanvasElement | null;
  private readonly pool: LiquidGlassGlPool | null;
  private readonly sharedRenderer: SharedLiquidGlassGlRenderer | null;
  private readonly ownerToken = {};
  private readonly onContextRestored?: () => void;
  private readonly onEngineStateChange?: (engine: OpticalEngineKind, ready: boolean) => void;
  private readonly onCanvasResetNeeded?: () => void;
  private pinned: boolean;
  private slot: GlPoolSlot | null = null;
  private destroyed = false;
  private contextLost = false;
  private evictedByPool = false;
  private restoreAttempted = false;
  private evictedLoseExt: WebGlLoseContextExt | null = null;
  private texturesUploaded = false;
  private _engine: OpticalEngineKind = 'css-fallback';
  private _ready = false;
  private _glErrors = 0;

  private readonly handleContextLost = (event: Event): void => {
    event.preventDefault();
    this.texturesUploaded = false;
    this.slot = null;
    this._engine = 'css-fallback';
    this._ready = false;
    // 池主动驱逐触发的 loseContext 不得写死永久 contextLost，保障再次交互时可自愈重建
    if (!this.evictedByPool) {
      this.contextLost = true;
    }
    this.onEngineStateChange?.(this._engine, this._ready);
  };

  private readonly handleContextRestored = (): void => {
    if (this.destroyed) return;
    this.contextLost = false;
    this.evictedByPool = false;
    this.restoreAttempted = false;
    this.evictedLoseExt = null;
    this.texturesUploaded = false;
    this.ensureAcquired();
    this.onContextRestored?.();
  };

  constructor(
    canvas: HTMLCanvasElement | null,
    options?: {
      pool?: LiquidGlassGlPool;
      sharedRenderer?: SharedLiquidGlassGlRenderer;
      pinned?: boolean;
      onContextRestored?: () => void;
      onEngineStateChange?: (engine: OpticalEngineKind, ready: boolean) => void;
      onCanvasResetNeeded?: () => void;
    },
  ) {
    this.canvas = canvas;
    this.pool = options?.pool ?? null;
    this.sharedRenderer = this.pool ? null : (options?.sharedRenderer ?? sharedLiquidGlassRenderer);
    this.pinned = options?.pinned ?? false;
    this.onContextRestored = options?.onContextRestored;
    this.onEngineStateChange = options?.onEngineStateChange;
    this.onCanvasResetNeeded = options?.onCanvasResetNeeded;

    if (this.sharedRenderer) {
      this.sharedRenderer.registerListener(this.ownerToken, {
        onContextLost: () => {
          if (this.destroyed) return;
          this.texturesUploaded = false;
          this.contextLost = true;
          this._engine = 'css-fallback';
          this._ready = false;
          this.onEngineStateChange?.('css-fallback', false);
        },
        onContextRestored: () => {
          if (this.destroyed) return;
          this.contextLost = false;
          this.texturesUploaded = false;
          this.ensureAcquired(false);
          this.onContextRestored?.();
        },
      });
      if (this.sharedRenderer.isReady()) {
        this._engine = 'webgl2';
        this._ready = true;
      }
    } else if (this.canvas) {
      this.canvas.addEventListener('webglcontextlost', this.handleContextLost, false);
      this.canvas.addEventListener('webglcontextrestored', this.handleContextRestored, false);
    }
  }

  get engine(): OpticalEngineKind {
    return this._engine;
  }

  get ready(): boolean {
    return this._ready;
  }

  get glErrors(): number {
    return this._glErrors;
  }

  get hasTextures(): boolean {
    if (this.sharedRenderer) {
      return this.texturesUploaded && this.sharedRenderer.hasUploadedTextures(this.ownerToken);
    }
    return this.texturesUploaded;
  }

  isSharedPipelineWarm(): boolean {
    return Boolean(this.sharedRenderer?.isPipelineWarm());
  }

  isReadyAndAcquired(): boolean {
    if (this.destroyed || this.contextLost) return false;
    if (this.sharedRenderer) {
      if (!this.sharedRenderer.isReady()) return false;
      if (!this._ready || this._engine !== 'webgl2') {
        this._engine = 'webgl2';
        this._ready = true;
      }
      return true;
    }
    if (!this._ready || !this.slot || !this.pool || !this.canvas) return false;
    if (!this.pool.has(this.canvas)) return false;
    if (typeof this.slot.gl.isContextLost === 'function' && this.slot.gl.isContextLost()) {
      return false;
    }
    return true;
  }

  hasOtherActiveSlots(): boolean {
    if (this.sharedRenderer) {
      return this.sharedRenderer.hasAnyActiveOwner(this.ownerToken);
    }
    return this.pool && this.canvas ? this.pool.hasAnyActiveSlot(this.canvas) : false;
  }

  setPinned(pinned: boolean): void {
    this.pinned = pinned;
    if (this.sharedRenderer) {
      this.sharedRenderer.setPinned(this.ownerToken, pinned);
    } else if (this.slot && this.pool && this.canvas) {
      this.pool.setPinned(this.canvas, pinned);
    }
  }

  ensureAcquired(active = false): boolean {
    if (this.destroyed || this.contextLost) return false;
    if (this.sharedRenderer) {
      const ok = this.sharedRenderer.ensureReady();
      if (ok) {
        this.sharedRenderer.markActive(this.ownerToken, active);
        this.sharedRenderer.setPinned(this.ownerToken, this.pinned);
        const changed = this._engine !== 'webgl2' || !this._ready;
        this._engine = 'webgl2';
        this._ready = true;
        if (changed) {
          this.onEngineStateChange?.('webgl2', true);
        }
        return true;
      }
      const changed = this._engine !== 'css-fallback' || this._ready;
      this._engine = 'css-fallback';
      this._ready = false;
      if (changed) {
        this.onEngineStateChange?.('css-fallback', false);
      }
      return false;
    }

    if (!this.pool || !this.canvas) return false;
    if (this.slot && this.pool.has(this.canvas)) {
      this.pool.markActive(this.canvas, active);
      return true;
    }

    let attemptedRestoreNow = false;
    const wasEvicted = this.evictedByPool;
    if (wasEvicted && !this.restoreAttempted && this.evictedLoseExt?.restoreContext) {
      this.restoreAttempted = true;
      attemptedRestoreNow = true;
      try {
        this.evictedLoseExt.restoreContext();
      } catch {
        // 浏览器拒绝 restoreContext 时交由下方 acquire 失败路径触发宿主重置 canvas
      }
      this.evictedLoseExt = null;
    }

    const acquired = this.pool.acquire(this.canvas, {
      active,
      pinned: this.pinned,
      onEvicted: (loseExt) => {
        this.evictedByPool = true;
        this.restoreAttempted = false;
        this.evictedLoseExt = loseExt;
        this.slot = null;
        this.texturesUploaded = false;
        this._ready = false;
        this._engine = 'css-fallback';
        this.onEngineStateChange?.('css-fallback', false);
      },
    });
    this.slot = acquired;
    this.texturesUploaded = false;

    if (acquired) {
      this.evictedByPool = false;
      this.restoreAttempted = false;
      this.evictedLoseExt = null;
      this._engine = 'webgl2';
      this._ready = true;
      this.onEngineStateChange?.('webgl2', true);
      return true;
    }

    // 池驱逐后若无 restoreContext 或异步恢复未生效，通知宿主重建 <canvas> 脱离已失效上下文
    if (wasEvicted && !attemptedRestoreNow) {
      this.onCanvasResetNeeded?.();
    }

    this._engine = 'css-fallback';
    this._ready = false;
    this.onEngineStateChange?.('css-fallback', false);
    return false;
  }

  setActive(active: boolean): void {
    if (this.sharedRenderer) {
      this.sharedRenderer.markActive(this.ownerToken, active);
    } else if (this.slot && this.pool && this.canvas) {
      this.pool.markActive(this.canvas, active);
    }
  }

  /**
   * 释放当前控件持有的场景纹理显存并保持 WebGL2 上下文存活（0 上下文丢失）。
   */
  releaseTextures(): boolean {
    if (this.destroyed) return false;
    this.texturesUploaded = false;
    if (this.sharedRenderer) {
      return this.sharedRenderer.releaseOwnerTextures(this.ownerToken);
    }
    if (!this.slot) return false;
    const { gl, texInactive, texActive } = this.slot;
    try {
      shrinkTextureTo1x1(gl, gl.TEXTURE0, texInactive);
      shrinkTextureTo1x1(gl, gl.TEXTURE1, texActive);
      this.slot.texInactiveWidth = 1;
      this.slot.texInactiveHeight = 1;
      this.slot.texActiveWidth = 1;
      this.slot.texActiveHeight = 1;
      return true;
    } catch {
      return false;
    }
  }

  /**
   * 视图进入后台隐藏态时主动收缩独立 WebGL2 帧缓冲与场景纹理至 1×1，
   * 归还 @2x/@3x IOSurface 显存而不触发 `loseContext`（保持 0 丢失与零着色器重编译）。
   */
  releaseBackingStore(): boolean {
    if (this.destroyed) return false;
    this.setActive(false);
    const releasedTex = this.releaseTextures();
    if (!this.sharedRenderer && this.slot && this.canvas) {
      const { gl } = this.slot;
      const lost = typeof gl.isContextLost === 'function' && gl.isContextLost();
      if (this.canvas.width !== 1) this.canvas.width = 1;
      if (this.canvas.height !== 1) this.canvas.height = 1;
      if (!lost) {
        try {
          if (typeof gl.disable === 'function' && typeof gl.SCISSOR_TEST === 'number') {
            gl.disable(gl.SCISSOR_TEST);
          }
          gl.viewport(0, 0, 1, 1);
          gl.clearColor(0, 0, 0, 0);
          gl.clear(gl.COLOR_BUFFER_BIT);
        } catch {
          // 忽略上下文失效异常
        }
      }
      return true;
    }
    return releasedTex;
  }

  /**
   * 在不可见空闲态触发一次 1×1 轻量管线提交（零 `gl.getError()` 同步屏障），
   * 让 ANGLE Metal / WKWebView 提前将着色器编译进入后台管线缓存；
   * 单例共享模式下整页仅执行一次预热，后续所有控件立即可用。
   */
  prewarmPipeline(targetWidthPx?: number, targetHeightPx?: number): boolean {
    if (this.destroyed || this.contextLost) return false;
    if (this.sharedRenderer) {
      const ok = this.sharedRenderer.prewarmPipeline(
        this.ownerToken,
        targetWidthPx,
        targetHeightPx,
      );
      if (ok) {
        const changed = this._engine !== 'webgl2' || !this._ready;
        this._engine = 'webgl2';
        this._ready = true;
        if (changed) this.onEngineStateChange?.('webgl2', true);
      }
      return ok;
    }
    if (!this.ensureAcquired(false) || !this.slot || !this.pool || !this.canvas) return false;

    const { gl, program, vao, texInactive, texActive, uniforms } = this.slot;
    try {
      const desiredW =
        typeof targetWidthPx === 'number' && Number.isFinite(targetWidthPx) && targetWidthPx >= 1
          ? Math.round(targetWidthPx)
          : this.canvas.width || 1;
      const desiredH =
        typeof targetHeightPx === 'number' && Number.isFinite(targetHeightPx) && targetHeightPx >= 1
          ? Math.round(targetHeightPx)
          : this.canvas.height || 1;
      if (this.canvas.width !== desiredW || this.canvas.height !== desiredH) {
        this.canvas.width = desiredW;
        this.canvas.height = desiredH;
      }
      gl.viewport(0, 0, 1, 1);
      gl.disable(gl.BLEND);
      gl.useProgram(program);
      if (vao) {
        gl.bindVertexArray(vao);
      }

      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, texInactive);
      gl.uniform1i(uniforms.uSceneInactive, 0);

      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, texActive);
      gl.uniform1i(uniforms.uSceneActive, 1);

      gl.uniform2f(uniforms.uCanvasSize, 1, 1);
      gl.uniform2f(uniforms.uDropletCenter, 0.5, 0.5);
      gl.uniform2f(uniforms.uDropletHalfSize, 4, 4);
      gl.uniform1f(uniforms.uCornerRadius, 1);
      gl.uniform4f(uniforms.uHighlightRect, 0, 0, 0, 0);
      gl.uniform1f(uniforms.uHighlightMix, 0);
      gl.uniform1f(uniforms.uAlpha, 0.01);
      gl.uniform1f(uniforms.uLift, 0.5);
      gl.uniform1f(uniforms.uMotionEnergy, 0.5);
      gl.uniform2f(uniforms.uVelocityNorm, 0, 0);
      gl.uniform1f(uniforms.uIntensityScale, 1);
      gl.uniform1f(uniforms.uIsDark, 0);
      gl.uniform1f(uniforms.uIsVdsf, 0);
      gl.uniform3f(uniforms.uAccentRgb, 0, 0.45, 0.86);
      gl.uniform1f(uniforms.uBevelRatio, 0.36);
      gl.uniform1f(uniforms.uGlassThickness, 19);
      gl.uniform1f(uniforms.uDomeMagnify, 0.1);
      gl.uniform1f(uniforms.uDispersionGain, 0.7);

      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      this.pool.markActive(this.canvas, false);
      return true;
    } catch {
      this._glErrors += 1;
      return false;
    }
  }

  uploadDualTextures(inactiveSource: TexImageSource, activeSource: TexImageSource): boolean {
    if (this.sharedRenderer) {
      if (!this.ensureAcquired(true)) return false;
      const ok = this.sharedRenderer.uploadDualTextures(
        this.ownerToken,
        inactiveSource,
        activeSource,
        this.pinned,
      );
      if (ok) {
        this.texturesUploaded = true;
      } else {
        this._glErrors += 1;
      }
      return ok;
    }
    if (!this.ensureAcquired(true) || !this.slot) return false;
    const slot = this.slot;
    const { gl, texInactive, texActive } = slot;
    try {
      setUnpackPremultiplyAlphaFalse(gl);
      const nextInactive = uploadTextureInPlaceOrAllocate(
        gl,
        gl.TEXTURE0,
        texInactive,
        inactiveSource,
        slot.texInactiveWidth,
        slot.texInactiveHeight,
      );
      slot.texInactiveWidth = nextInactive.width;
      slot.texInactiveHeight = nextInactive.height;

      const nextActive = uploadTextureInPlaceOrAllocate(
        gl,
        gl.TEXTURE1,
        texActive,
        activeSource,
        slot.texActiveWidth,
        slot.texActiveHeight,
      );
      slot.texActiveWidth = nextActive.width;
      slot.texActiveHeight = nextActive.height;

      this.texturesUploaded = true;
      return true;
    } catch {
      this._glErrors += 1;
      return false;
    }
  }

  /**
   * 单场景纹理上传（光学实验室透镜无 highlightRect，片元着色器仅采样 `TEXTURE0`），
   * 尺寸未变时复用既有显存走 `texSubImage2D` 零重分配。
   */
  uploadSingleTexture(source: TexImageSource): boolean {
    if (this.sharedRenderer) {
      if (!this.ensureAcquired(true)) return false;
      const ok = this.sharedRenderer.uploadSingleTexture(this.ownerToken, source, this.pinned);
      if (ok) {
        this.texturesUploaded = true;
      } else {
        this._glErrors += 1;
      }
      return ok;
    }
    if (!this.ensureAcquired(true) || !this.slot) return false;
    const slot = this.slot;
    const { gl, texInactive } = slot;
    try {
      setUnpackPremultiplyAlphaFalse(gl);
      const nextInactive = uploadTextureInPlaceOrAllocate(
        gl,
        gl.TEXTURE0,
        texInactive,
        source,
        slot.texInactiveWidth,
        slot.texInactiveHeight,
      );
      slot.texInactiveWidth = nextInactive.width;
      slot.texInactiveHeight = nextInactive.height;

      this.texturesUploaded = true;
      return true;
    } catch {
      this._glErrors += 1;
      return false;
    }
  }

  renderFrame(params: LiquidGlassFrameParams): boolean {
    if (this.destroyed || this.contextLost) return false;
    if (this.sharedRenderer) {
      if (!this.ensureAcquired(params.alpha > 0.001)) return false;
      const ok = this.sharedRenderer.renderDirectOverlay(this.ownerToken, params, this.pinned);
      if (!ok) {
        this._glErrors += 1;
      }
      return ok;
    }
    if (!this.ensureAcquired(params.alpha > 0.001) || !this.slot || !this.canvas) return false;

    const { gl, program, vao, texInactive, texActive, uniforms } = this.slot;
    const safeDpr = Math.max(1, Math.min(MAX_DEVICE_PIXEL_RATIO, params.dpr || 1));
    const pixelW = Math.max(1, Math.round(params.canvasWidthCss * safeDpr));
    const pixelH = Math.max(1, Math.round(params.canvasHeightCss * safeDpr));

    if (this.canvas.width !== pixelW || this.canvas.height !== pixelH) {
      this.canvas.width = pixelW;
      this.canvas.height = pixelH;
    }

    const canScissor =
      typeof gl.scissor === 'function' &&
      typeof gl.enable === 'function' &&
      typeof gl.disable === 'function' &&
      typeof gl.SCISSOR_TEST === 'number';

    if (canScissor) {
      gl.disable(gl.SCISSOR_TEST);
    }
    gl.viewport(0, 0, pixelW, pixelH);
    gl.disable(gl.BLEND);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    if (params.alpha <= 0.001) {
      return true;
    }

    const scissor = computeDropletScissorBox(params, safeDpr, 0, 0, pixelW, pixelH);
    if (scissor.w <= 0 || scissor.h <= 0) {
      return true;
    }
    if (canScissor) {
      gl.enable(gl.SCISSOR_TEST);
      gl.scissor(scissor.x, scissor.y, scissor.w, scissor.h);
    }

    gl.useProgram(program);
    if (vao) {
      gl.bindVertexArray(vao);
    }

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, texInactive);
    gl.uniform1i(uniforms.uSceneInactive, 0);

    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, texActive);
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
    gl.uniform3f(
      uniforms.uAccentRgb,
      params.accentRgb[0],
      params.accentRgb[1],
      params.accentRgb[2],
    );
    gl.uniform1f(uniforms.uBevelRatio, params.bevelRatio);
    gl.uniform1f(uniforms.uGlassThickness, params.glassThickness);
    gl.uniform1f(uniforms.uDomeMagnify, params.domeMagnify);
    gl.uniform1f(uniforms.uDispersionGain, params.dispersionGain);

    // 严禁在热路径调用 gl.getError()，避免在 ANGLE Metal / WKWebView 触发同步 CPU-GPU 管线屏障
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    return true;
  }

  destroy(): void {
    if (this.destroyed) return;
    this.destroyed = true;
    if (this.sharedRenderer) {
      this.sharedRenderer.unregisterOwner(this.ownerToken);
    } else if (this.canvas) {
      this.canvas.removeEventListener('webglcontextlost', this.handleContextLost, false);
      this.canvas.removeEventListener('webglcontextrestored', this.handleContextRestored, false);
      this.pool?.release(this.canvas);
    }
    this.slot = null;
    this.evictedLoseExt = null;
    this.texturesUploaded = false;
    this._ready = false;
  }
}

/**
 * 可取消的双帧 `requestAnimationFrame` 延后调度器：
 * 将 `data-scheme` / `data-theme` / `data-glass` 切换引发的 WebGL2 `sceneDirty` 纹理重捕推迟 2 帧，
 * 让全页 CSS 令牌重绘与 GPU `texSubImage2D` 纹理上传错开 VSync 截止时间。
 */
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

export interface TrackOverlayGeometry {
  bleed: CanvasBleedMetrics;
  canvasCssW: number;
  canvasCssH: number;
  overlayLeftCss: number;
  overlayTopCss: number;
  clipRect: { left: number; top: number; right: number; bottom: number } | null;
}

/**
 * 测量目标分段轨道及其最近滚动祖先裁剪边界，产出直出 WebGL2 覆层定位与安全溢血几何。
 */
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

/**
 * 读取分段控件滑块圆角半径（dock 变体恒为全圆胶囊 9999px）。
 */
export function resolveTrackCornerRadiusPx(
  track: HTMLElement,
  variant: DropletMotionProfile,
): number {
  if (variant === 'dock') return 9999;
  if (typeof window === 'undefined' || typeof getComputedStyle !== 'function') return 12;
  const target = track.querySelector('.lg-seg-thumb') ?? track;
  const parsed = Number.parseFloat(getComputedStyle(target).borderTopLeftRadius || '12');
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 12;
}

/**
 * 先延迟 2 个 VSync 帧再按需让位给活跃飞行槽位执行场景纹理重捕，返回统一的幂等取消句柄。
 */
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
          if (options.canRun() && !options.isBusy()) {
            options.onCapture();
          }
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

/**
 * 安排空闲回调（优先 `requestIdleCallback`，降级 `setTimeout`），返回幂等取消句柄。
 */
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

/**
 * 液滴画布遥测边沿门控器：
 * 仅在活跃状态切换边沿、起飞中段检查点或显著峰值推进时向外透传遥测，
 * 并缓存 `<canvas>` 属性值消除每帧重复 DOM dataset 写入。
 */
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
      const crossedHighAlpha = !this.reportedHighAlpha && params.alpha > 0.5;
      const scaleXAdvanced = params.scaleX > this.peakReportedScaleX + 0.03;
      const scaleYAdvanced = params.scaleY > this.peakReportedScaleY + 0.03;
      const dispersionAdvanced = params.dispersionGain > this.peakReportedDispersion + 0.12;
      const midflightCheckpoint = this.activeFlightFrames === 3;
      if (
        activeChanged ||
        crossedHighAlpha ||
        scaleXAdvanced ||
        scaleYAdvanced ||
        dispersionAdvanced ||
        midflightCheckpoint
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

/* -------------------------------------------------------------------------- */
/* 同步 2x/3x Retina Canvas2D 矢量场景捕获器（零 foreignObject、零异步、零拖动期 DOM 读取） */
/* -------------------------------------------------------------------------- */

interface DrawCircleOp {
  kind: 'circle';
  x: number;
  y: number;
  r: number;
  color: string;
  preserveColor: boolean;
}

interface SvgGradientStop {
  offset: number;
  color: string;
  opacity: number;
}

interface SvgLinearGradientDef {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  stops: SvgGradientStop[];
}

interface DrawSvgShapeOp {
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

interface DrawTextOp {
  kind: 'text';
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
  clipX: number;
  clipY: number;
  clipW: number;
  clipH: number;
  font: string;
  fontSize: number;
  color: string;
  role: 'primary' | 'secondary' | 'disabled';
}

type SceneDrawOp = DrawCircleOp | DrawSvgShapeOp | DrawTextOp;

interface CapsuleLayer0 {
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

function isColorTransparent(color: string | null | undefined): boolean {
  if (!color) return true;
  const trimmed = color.trim().toLowerCase();
  if (!trimmed || trimmed === 'transparent' || trimmed === 'none') return true;
  const rgba = trimmed.match(/^rgba\(\s*[\d.]+\s*,\s*[\d.]+\s*,\s*[\d.]+\s*,\s*([\d.]+)\s*\)$/);
  if (rgba && Number(rgba[1]) <= 0.01) return true;
  return false;
}

function findOpaqueBackgroundColor(startEl: Element | null, fallback: string): string {
  if (typeof window === 'undefined' || typeof getComputedStyle !== 'function') return fallback;
  let el: Element | null = startEl;
  let depth = 0;
  while (el && depth < 10) {
    const bg = getComputedStyle(el).backgroundColor;
    if (!isColorTransparent(bg)) {
      return bg;
    }
    el = el.parentElement;
    depth += 1;
  }
  return fallback;
}

function drawRoundedRectPath(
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
  if (trimmed.endsWith('%')) {
    const n = Number.parseFloat(trimmed);
    return Number.isFinite(n) ? n / 100 : fallback;
  }
  const n = Number.parseFloat(trimmed);
  return Number.isFinite(n) ? n : fallback;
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
  const grads = svg.querySelectorAll('linearGradient[id]');
  for (const grad of grads) {
    const id = grad.getAttribute('id');
    if (!id) continue;
    const stops: SvgGradientStop[] = [];
    for (const stop of grad.querySelectorAll('stop')) {
      const offset = parseSvgPercentOrNum(stop.getAttribute('offset'), 0);
      const rawColor =
        stop.getAttribute('stop-color') ||
        (typeof getComputedStyle === 'function' ? getComputedStyle(stop).stopColor : '') ||
        '#0062d1';
      const color = resolveCssColorValue(rawColor, stop, '#0062d1');
      const opacityRaw = stop.getAttribute('stop-opacity');
      const opacity = opacityRaw !== null ? Number.parseFloat(opacityRaw) : 1;
      stops.push({
        offset: Math.max(0, Math.min(1, offset)),
        color,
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

function extractSvgShapeOps(
  svg: SVGSVGElement,
  originLeft: number,
  originTop: number,
  disabled: boolean,
  forcePreserveOriginalColors = false,
): DrawSvgShapeOp[] {
  const rect = svg.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return [];

  const vbAttr = svg.getAttribute('viewBox');
  let vbX = 0;
  let vbY = 0;
  let vbW = rect.width;
  let vbH = rect.height;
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
  const shapes = svg.querySelectorAll('path, circle, ellipse, rect, line, polyline, polygon');

  for (const el of shapes) {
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

    const swAttr = el.getAttribute('stroke-width') ?? svg.getAttribute('stroke-width');
    const swParsed = Number.parseFloat(cs?.strokeWidth || swAttr || '2');
    const strokeWidth = Number.isFinite(swParsed) && swParsed > 0 ? swParsed : 2;
    const linecap = (cs?.strokeLinecap ||
      el.getAttribute('stroke-linecap') ||
      'round') as CanvasLineCap;
    const linejoin = (cs?.strokeLinejoin ||
      el.getAttribute('stroke-linejoin') ||
      'round') as CanvasLineJoin;
    const dashRaw = el.getAttribute('stroke-dasharray') ?? cs?.strokeDasharray ?? null;
    const strokeOpacity = Number.parseFloat(
      el.getAttribute('stroke-opacity') ?? cs?.strokeOpacity ?? '1',
    );
    const fillOpacity = Number.parseFloat(
      el.getAttribute('fill-opacity') ?? cs?.fillOpacity ?? '1',
    );
    const opacity = Number.parseFloat(cs?.opacity ?? el.getAttribute('opacity') ?? '1');

    const usesCurrentColor =
      !forcePreserveOriginalColors &&
      !stroke.startsWith('url(#') &&
      !fill.startsWith('url(#') &&
      (rawStrokeAttr === 'currentColor' ||
        rawFillAttr === 'currentColor' ||
        rawStrokeAttr === '' ||
        svg.getAttribute('stroke') === 'currentColor');

    const attrs: Record<string, number> = {};
    for (const k of [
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
    ]) {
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
      strokeWidth,
      strokeLinecap: linecap,
      strokeLinejoin: linejoin,
      strokeDasharray: parseDashArray(dashRaw),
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

function extractTextOps(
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
    const rawText = node.textContent ?? '';
    const trimmed = rawText.replace(/\s+/g, ' ').trim();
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
        if (rangeRect.width > 0 && rangeRect.height > 0) {
          rect = rangeRect;
        }
      } catch {
        // Range 不可用时退回父元素盒坐标
      }

      const fontStyle = cs?.fontStyle || 'normal';
      const fontWeight = cs?.fontWeight || '500';
      const fontSizeStr = cs?.fontSize || '12px';
      const fontSize = Number.parseFloat(fontSizeStr) || 12;
      const fontFamily = cs?.fontFamily || 'system-ui, -apple-system, sans-serif';
      const color = cs?.color || '#111318';
      const className = typeof parentEl.className === 'string' ? parentEl.className : '';
      const isMutedHint =
        className.includes('text-studio-subtle') || className.includes('text-studio-muted');

      if (fontSize > maxFontSize) maxFontSize = fontSize;

      rawOps.push({
        kind: 'text',
        text: trimmed,
        x: rect.left - originLeft,
        y: rect.top - originTop,
        w: rect.width,
        h: rect.height,
        clipX: parentRect.left - originLeft,
        clipY: parentRect.top - originTop,
        clipW: parentRect.width,
        clipH: parentRect.height,
        font: `${fontStyle} ${fontWeight} ${fontSizeStr} ${fontFamily}`,
        fontSize,
        color,
        role: disabled ? 'disabled' : 'primary',
        parentFontSize: fontSize,
        isMutedHint,
      });
    }
    node = walker.nextNode();
  }

  // 若同一按钮内有大小字号层级（如桌面侧栏主标题 + 副标题），仅将主标题切为激活蓝
  const hasHierarchy =
    rawOps.length > 1 && rawOps.some((op) => op.parentFontSize < maxFontSize - 0.8);
  return rawOps.map((op) => ({
    kind: 'text',
    text: op.text,
    x: op.x,
    y: op.y,
    w: op.w,
    h: op.h,
    clipX: op.clipX,
    clipY: op.clipY,
    clipW: op.clipW,
    clipH: op.clipH,
    font: op.font,
    fontSize: op.fontSize,
    color: op.color,
    role:
      op.role === 'disabled'
        ? 'disabled'
        : hasHierarchy && (op.parentFontSize < maxFontSize - 0.8 || op.isMutedHint)
          ? 'secondary'
          : 'primary',
  }));
}

function resolveCanvasPaint(
  ctx: CanvasRenderingContext2D,
  paint: string,
  op: DrawSvgShapeOp,
  overrideColor: string | null,
): string | CanvasGradient | null {
  if (!paint || paint === 'none') return null;
  if (overrideColor) return overrideColor;
  const urlMatch = paint.match(/^url\(#([^)]+)\)$/);
  if (urlMatch) {
    const def = op.gradients.get(urlMatch[1]);
    if (def) {
      const grad = ctx.createLinearGradient(
        op.vbX + def.x1 * op.vbW,
        op.vbY + def.y1 * op.vbH,
        op.vbX + def.x2 * op.vbW,
        op.vbY + def.y2 * op.vbH,
      );
      for (const s of def.stops) {
        const rgb = parseCssColorToRgb01(s.color);
        const r = Math.round(rgb[0] * 255);
        const g = Math.round(rgb[1] * 255);
        const b = Math.round(rgb[2] * 255);
        grad.addColorStop(s.offset, `rgba(${r}, ${g}, ${b}, ${s.opacity})`);
      }
      return grad;
    }
    return null;
  }
  return paint;
}

function renderSvgShapeOp(
  ctx: CanvasRenderingContext2D,
  op: DrawSvgShapeOp,
  mode: 'inactive' | 'active' | 'preserve',
  colors: { inactiveFg: string; activeAccent: string; disabledFg: string },
): void {
  ctx.save();
  ctx.translate(op.svgX, op.svgY);
  ctx.scale(op.scaleX, op.scaleY);
  ctx.translate(-op.vbX, -op.vbY);

  const override =
    mode === 'preserve' || !op.usesCurrentColor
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
  const strokeScale = mode === 'active' && op.usesCurrentColor && !op.disabled ? 1.12 : 1.0;

  ctx.lineWidth = op.strokeWidth * strokeScale;
  ctx.lineCap = op.strokeLinecap;
  ctx.lineJoin = op.strokeLinejoin;
  if (op.strokeDasharray.length > 0) {
    ctx.setLineDash(op.strokeDasharray);
  }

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
    const rx = op.attrs.rx ?? op.attrs.ry ?? 0;
    drawRoundedRectPath(
      ctx,
      op.attrs.x ?? 0,
      op.attrs.y ?? 0,
      op.attrs.width ?? 0,
      op.attrs.height ?? 0,
      rx,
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

  // Layer 0：外围真实页面底色 + 轨道胶囊主体与清晰 1px 边界线（供厚玻璃半月板折弯）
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

    // 清晰轨道边界线（使液滴突破轨道上下边时呈现出 Apple 标志性边线折弯）
    ctx.lineWidth = Math.max(1, layer0.capsuleBorderWidth);
    ctx.strokeStyle = layer0.capsuleBorder;
    ctx.stroke();

    // 顶部极细高光沿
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

  // Layer 1：色点 / 内联 SVG 图标 / Range 精确排布文本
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
    } else if (op.kind === 'text') {
      ctx.save();
      drawRoundedRectPath(ctx, op.clipX - 1, op.clipY - 1, op.clipW + 2, op.clipH + 2, 0);
      ctx.clip();
      ctx.font = op.font;
      ctx.textBaseline = 'middle';
      ctx.textAlign = 'left';
      if (op.role === 'disabled') {
        ctx.fillStyle = colors.disabledFg;
      } else if (op.role === 'secondary') {
        ctx.fillStyle = colors.secondaryFg;
      } else if (mode === 'active') {
        ctx.fillStyle = colors.activeAccent;
      } else {
        ctx.fillStyle = colors.inactiveFg;
      }
      ctx.fillText(op.text, op.x, op.y + op.h * 0.5);
      ctx.restore();
    }
  }

  ctx.restore();
  return canvas;
}

/**
 * 同步捕获分段控件的 2x/3x Retina 双离屏场景纹理（`uSceneInactive` + `uSceneActive`）。
 * 拖拽与 120fps 弹簧飞行期间 0 次调用，零 DOM 读写、零纹理上传。
 */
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

  // 解析真实轨道胶囊边界（dock 裸轨测量外层 .mobile-bottom-dock-capsule）
  const capsuleEl: Element =
    bare && variant === 'dock'
      ? (trackEl.closest('.mobile-bottom-dock-capsule') ?? trackEl.parentElement ?? trackEl)
      : trackEl;
  const capRect = capsuleEl.getBoundingClientRect();
  const capStyle = typeof getComputedStyle === 'function' ? getComputedStyle(capsuleEl) : null;
  const capRadiusRaw = Number.parseFloat(capStyle?.borderTopLeftRadius || '14');
  const capRadius = Number.isFinite(capRadiusRaw)
    ? Math.min(capRadiusRaw, Math.min(capRect.width, capRect.height) * 0.5)
    : Math.min(capRect.width, capRect.height) * 0.5;
  const rawCapBg = capStyle?.backgroundColor;
  const capFill =
    !isColorTransparent(rawCapBg) && rawCapBg
      ? rawCapBg
      : themeCtx.isDark
        ? 'rgba(34, 36, 44, 0.88)'
        : 'rgba(255, 255, 255, 0.92)';
  const rawCapBorder = capStyle?.borderTopColor;
  const capBorder =
    !isColorTransparent(rawCapBorder) && rawCapBorder
      ? rawCapBorder
      : themeCtx.isDark
        ? 'rgba(255, 255, 255, 0.16)'
        : 'rgba(17, 19, 24, 0.12)';
  const capBorderW = Number.parseFloat(capStyle?.borderTopWidth || '1') || 1;

  const layer0: CapsuleLayer0 = {
    outerBg,
    capsuleX: capRect.left - originLeft,
    capsuleY: capRect.top - originTop,
    capsuleW: capRect.width,
    capsuleH: capRect.height,
    capsuleRadius: capRadius,
    capsuleFill: capFill,
    capsuleBorder: capBorder,
    capsuleBorderWidth: capBorderW,
    isDark: themeCtx.isDark,
  };

  const ops: SceneDrawOp[] = [];
  for (const btn of buttonEls) {
    if (!btn) continue;
    const isDisabled = btn.disabled;

    // 1. 色点 / LED 圆形指示灯（保留原生状态色，如蓝/绿/橙指示灯）
    const spans = btn.querySelectorAll('span');
    for (const span of spans) {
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
              preserveColor: true,
            });
          }
        }
      }
    }

    // 2. 内联 <svg> 图标
    const svgs = btn.querySelectorAll('svg');
    for (const svg of svgs) {
      ops.push(...extractSvgShapeOps(svg, originLeft, originTop, isDisabled, false));
    }

    // 3. 精确 Range 排布文本节点
    ops.push(...extractTextOps(btn, originLeft, originTop, isDisabled));
  }

  const inactiveFg = resolveCssColorValue(
    variant === 'dock' ? 'var(--color-studio-ink)' : 'var(--color-studio-muted)',
    trackEl,
    themeCtx.isDark ? '#f3f5fa' : '#111318',
  );
  const secondaryFg = resolveCssColorValue(
    'var(--color-studio-subtle)',
    trackEl,
    themeCtx.isDark ? '#9ca3af' : '#6b7280',
  );
  const disabledFg = resolveCssColorValue(
    'var(--color-studio-disabled)',
    trackEl,
    themeCtx.isDark ? '#5a6072' : '#9ca3af',
  );
  const activeAccent = resolveCssColorValue(
    accentExpr,
    trackEl,
    themeCtx.isDark ? '#38b6ff' : '#0062d1',
  );
  const palette = { inactiveFg, secondaryFg, activeAccent, disabledFg };

  const inactiveCanvas = renderSceneLayerToCanvas(
    cssWidth,
    cssHeight,
    dpr,
    layer0,
    ops,
    'inactive',
    palette,
  );
  const activeCanvas = renderSceneLayerToCanvas(
    cssWidth,
    cssHeight,
    dpr,
    layer0,
    ops,
    'active',
    palette,
  );

  return { inactiveCanvas, activeCanvas, cssWidth, cssHeight, dpr };
}

/**
 * 同步捕获设置页光学实验室（VDSF 频响网格与标尺）的高分 Retina 场景纹理，
 * 使可拖曳透镜在 iOS / macOS / Chromium 全平台跑同一套 WebGL2 5 通道色散着色器。
 */
export function captureOpticalLabScene(
  stageEl: HTMLElement,
  dprOverride?: number,
): CapturedSingleTexture | null {
  if (typeof document === 'undefined' || typeof window === 'undefined') return null;
  const stageRect = stageEl.getBoundingClientRect();
  if (stageRect.width <= 0 || stageRect.height <= 0) return null;

  const dpr = Math.max(
    1,
    Math.min(MAX_DEVICE_PIXEL_RATIO, dprOverride ?? (window.devicePixelRatio || 1)),
  );
  const cssWidth = Math.max(1, Math.round(stageRect.width));
  const cssHeight = Math.max(1, Math.round(stageRect.height));

  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(cssWidth * dpr));
  canvas.height = Math.max(1, Math.round(cssHeight * dpr));
  const ctx = canvas.getContext('2d');
  if (!ctx) return { canvas, cssWidth, cssHeight, dpr };

  const themeCtx = resolveGlThemeContext(stageEl);
  const stageBg = findOpaqueBackgroundColor(
    stageEl,
    resolveCssColorValue(
      'var(--color-studio-bg)',
      stageEl,
      themeCtx.isDark ? '#14161c' : '#f2f2f7',
    ),
  );

  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.fillStyle = stageBg;
  ctx.fillRect(0, 0, cssWidth, cssHeight);

  const sceneRoot = stageEl.querySelector('[data-optical-scene-root]') ?? stageEl;
  const svgs = sceneRoot.querySelectorAll('svg');
  const dummyColors = {
    inactiveFg: themeCtx.isDark ? '#f3f5fa' : '#111318',
    activeAccent: themeCtx.isDark ? '#38b6ff' : '#0062d1',
    disabledFg: '#888888',
  };
  for (const svg of svgs) {
    const svgOps = extractSvgShapeOps(svg, stageRect.left, stageRect.top, false, true);
    for (const op of svgOps) {
      renderSvgShapeOp(ctx, op, 'preserve', dummyColors);
    }
  }

  const textOps = extractTextOps(sceneRoot, stageRect.left, stageRect.top, false);
  for (const op of textOps) {
    ctx.save();
    ctx.font = op.font;
    ctx.textBaseline = 'middle';
    ctx.textAlign = 'left';
    ctx.fillStyle = op.color;
    ctx.fillText(op.text, op.x, op.y + op.h * 0.5);
    ctx.restore();
  }

  ctx.restore();
  return { canvas, cssWidth, cssHeight, dpr };
}

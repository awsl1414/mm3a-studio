/**
 * MM3A Studio 液态玻璃光学与运动常量单一真相源（SSOT）。
 *
 * 光学模型与弹簧常量移植自 `bilalgursen/liquid-glass`（MIT License，
 * commit `64e81488d06060c6e5d3a4625a25d8fcf31afc0b`，见同目录 `LICENSE-UPSTREAM-MIT.txt`），
 * 并按 `mm3a-studio` 正交材质档位（subtle / balanced / vivid）与双生命周期约束完成适配。
 */

import type { DropletMotionProfile } from '../spring-physics';
import type { GlassIntensity } from '../types';
import type { GlOpticalProfile, GlOpticalSurfaceKind, LensMode, LensMotionCaps } from './types';

/** 上游设计坐标系：单个选项以 80 设计单位为基准，折射/阴影按 120 单位滑块缩放。 */
export const OPTION_UNITS = 80;
export const OPTICS_SCALE = (OPTION_UNITS * 1.35) / 120;

/** 上游 `GlassLens` 光学物理基准参数（中心 1:1 澄澈无色散、边缘薄倒角克制折射，适配双行/图标紧凑控件）。 */
export const LENS_OPTICS = {
  bevelRest: OPTION_UNITS * 0.36,
  bevelOpen: 44 * OPTICS_SCALE,
  edgeBand: 0.28,
  bendCurve: 2.05,
  refractRest: 2.2,
  refractOpen: 11.5,
  magnifyOpen: 0.024,
  dispersionOpen: 0.14,
  rim: 0.72,
  rimWidth: 1.0,
  fresnel: 0.04,
  inner: 0.028,
  topRefl: 0.075,
  topBase: 0.008,
  caustic: 0.05,
  shadowAlpha: 0.11,
  shadowSoftness: 30 * OPTICS_SCALE,
  shadowOffset: 16 * OPTICS_SCALE,
  /** 中心微放大随浮起进度平滑介入，确保静止/起落尾段 1:1 对齐。 */
  settleThresholdRatio: 0.06,
} as const;

/** 上游 `GLOW` 按压/落位微光参数（保留供阶段 2 扩展与按钮微光消费）。 */
export const UPSTREAM_GLOW = {
  amount: 3.55,
  select: 0.45,
  reach: 1.65,
  spread: 3.0,
  hold: 0.2,
  briefHold: 0.05,
  riseSpeed: 60,
  fadeSpeed: 5.5,
  briefFadeSpeed: 11,
} as const;

/** 上游 `LIGHT` 指针按压内散射白光参数。 */
export const UPSTREAM_LIGHT = {
  strengthLight: 0.3,
  strengthDark: 0.16,
  sizeRatio: 0.9,
  sizeMinPx: 36,
  sizeMaxPx: 180,
} as const;

/** 上游 `COHESION` 相邻玻璃熔融桥接参数。 */
export const UPSTREAM_COHESION = {
  on: true,
  reach: 1.2,
  reachMin: 2,
  reachMax: 6,
} as const;

/** 上游 `cohesionSoftness`：按较矮玻璃高度返回桥接柔度（CSS px）。 */
export function cohesionSoftness(height: number): number {
  if (!UPSTREAM_COHESION.on || !Number.isFinite(height) || height <= 0) return 0;
  return Math.min(
    Math.max(UPSTREAM_COHESION.reach * height, UPSTREAM_COHESION.reachMin),
    Math.max(UPSTREAM_COHESION.reachMin, UPSTREAM_COHESION.reachMax),
  );
}

/** 上游 `SPRINGS` 角频率与阻尼比参数（rad/s, ζ），供 `stepAnalyticalSpring` 与阶段 2 消费。 */
export const UPSTREAM_SPRINGS = {
  press: { omega: 16, zeta: 0.6 },
  slide: { omega: 14, zeta: 0.75 },
  drag: { omega: 40, zeta: 0.999 },
  hoverX: { omega: 17, zeta: 0.42 },
  hoverY: { omega: 12, zeta: 0.34 },
} as const;

/** `glassStore.intensity` 三档对边缘折射、边缘色散与边缘高光的克制缩放倍率。 */
export const GLASS_INTENSITY_SCALES: Readonly<Record<GlassIntensity, number>> = {
  subtle: 0.68,
  balanced: 1.0,
  vivid: 1.24,
};

/**
 * 桌面普通分段控件（`control`）与移动端悬浮底栏（`dock`）的克制浮起膨起配置：
 * - `control` 水平：微膨至 ~1.06x W / ~1.16x H（约 4px 轻盈呼吸晕，绝不溢出成巨型白砖）；
 * - `control` 纵向侧栏：~1.06x W / ~1.09x H；
 * - `dock` 悬浮底栏：对齐 iOS 26 悬浮底栏透镜抬升幅度（~1.14x W / ~1.34x H），同时兼容阶段 2 `MobileBottomDock`。
 */
export const LENS_SWELL_PROFILES: Readonly<
  Record<
    DropletMotionProfile,
    {
      horizontal: { liftX: number; liftY: number; maxX: number; maxY: number; jellyGain: number };
      vertical: { liftX: number; liftY: number; maxX: number; maxY: number; jellyGain: number };
    }
  >
> = {
  control: {
    horizontal: { liftX: 0.06, liftY: 0.16, maxX: 1.12, maxY: 1.22, jellyGain: 0.34 },
    vertical: { liftX: 0.06, liftY: 0.09, maxX: 1.1, maxY: 1.16, jellyGain: 0.28 },
  },
  dock: {
    horizontal: { liftX: 0.14, liftY: 0.34, maxX: 1.32, maxY: 1.42, jellyGain: 0.62 },
    vertical: { liftX: 0.08, liftY: 0.2, maxX: 1.14, maxY: 1.3, jellyGain: 0.5 },
  },
};

export function resolveIntensityScale(intensity: GlassIntensity): number {
  return GLASS_INTENSITY_SCALES[intensity] ?? 1.0;
}

export function resolveLensOpticalProfile(
  surface: GlOpticalSurfaceKind,
  isDark: boolean,
  isVdsf: boolean,
  pressClear: number,
  intensity: GlassIntensity = 'balanced',
  mode: LensMode = 'lens',
): GlOpticalProfile {
  const pc = Math.max(0, Math.min(1, Number.isFinite(pressClear) ? pressClear : 0));
  const scale = resolveIntensityScale(intensity);
  const isTabMode = mode === 'tab';
  // 落位尾段（pc < 0.20）前平滑消融浮起边框、色散、微放大与投影，使普通分段与 tabLens 跨画布交接均零亮边/投影突跳。
  const chromePhase = smoothstep(0.2, 0.68, pc);
  const refractPhase = isTabMode ? pc : smoothstep(0.18, 0.68, pc);
  const refractBase =
    (LENS_OPTICS.refractRest + (LENS_OPTICS.refractOpen - LENS_OPTICS.refractRest) * pc) *
    OPTICS_SCALE *
    (isTabMode ? 0.06 + 0.94 * pc : refractPhase);
  const surfaceBoost = surface === 'dock' ? 1.06 : surface === 'loupe' ? 1.1 : 1.0;
  const vdsfDispBoost = isVdsf ? 1.2 : 1.0;
  const darkRimBoost = isDark ? 1.12 : 1.0;

  return {
    bevel: LENS_OPTICS.bevelRest + (LENS_OPTICS.bevelOpen - LENS_OPTICS.bevelRest) * pc,
    edgeBand: LENS_OPTICS.edgeBand,
    bendCurve: LENS_OPTICS.bendCurve,
    refract: refractBase * scale * surfaceBoost,
    magnify: LENS_OPTICS.magnifyOpen * chromePhase * (0.85 + 0.15 * scale),
    dispersion:
      Math.round(LENS_OPTICS.dispersionOpen * chromePhase * scale * vdsfDispBoost * 1000) / 1000,
    rim: LENS_OPTICS.rim * chromePhase * scale * darkRimBoost * (isTabMode ? 0.82 : 1.0),
    rimWidth: LENS_OPTICS.rimWidth,
    fresnel: LENS_OPTICS.fresnel * scale * chromePhase,
    inner:
      LENS_OPTICS.inner * chromePhase * (isDark ? 0.72 : 1.0) * scale * (isTabMode ? 0.45 : 1.0),
    topRefl: LENS_OPTICS.topRefl * chromePhase * (isDark ? 0.55 : 0.78) * scale,
    topBase: LENS_OPTICS.topBase * chromePhase * (isDark ? 0.5 : 0.8),
    caustic:
      LENS_OPTICS.caustic * chromePhase * (isDark ? 0.65 : 0.95) * scale * (isTabMode ? 0.35 : 1.0),
    shadow:
      LENS_OPTICS.shadowAlpha *
      (0.55 + 0.45 * chromePhase) *
      chromePhase *
      (isDark ? 1.35 : 1.0) *
      (isTabMode ? 0.55 : 1.0),
    shadowSoftness: LENS_OPTICS.shadowSoftness * (0.6 + 0.4 * pc) * (isTabMode ? 0.7 : 1.0),
    shadowOffset: LENS_OPTICS.shadowOffset * (0.5 + 0.5 * pc) * (isTabMode ? 0.5 : 1.0),
    frost: 1 - pc,
    strength: pc,
    mode,
  };
}

export interface HandoffEnvelope {
  /** 光学清透进度 [0, 1]：0 = 静息胶囊外观，1 = 全清透液态玻璃透镜。 */
  pressClear: number;
  /** 静息雾面混入系数 [0, 1]（严格等于 `1 - pressClear`），归位时连续还原静息丸底色与文字。 */
  frost: number;
  /** WebGL2 覆层画布最终不透明度 [0, 1]（仅在 `pressClear` 尾段 < 0.14 时与底层静息丸无缝叠加淡出）。 */
  gpuAlpha: number;
  /** 底层 CSS `.lg-seg-thumb` 不透明度 [0, 1]：主飞行期隐藏防重影，起落尾段提前显现实现 `A over A = A` 零闪跳衔接。 */
  thumbOpacity: number;
}

/** 尾段无缝交叉衔接窗口（对齐上游 COVERS = 0.25）：留足 ~150–180ms 柔顺淡出，消除底栏跨引擎切换断崖。 */
export const HANDOFF_CROSSFADE_END = 0.26;
export const HANDOFF_SETTLE_EPSILON = 0.008;

function clamp01(v: number): number {
  return Math.max(0, Math.min(1, v));
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = clamp01((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

/**
 * 计算按压起飞 -> 飞行 -> 落位衔接的连续光学包络：
 * - `pressClear >= 0.14`: GPU 覆层完全主导（`gpuAlpha = 1`, `thumbOpacity = 0`），绝无双胶囊重影；
 * - `0.008 < pressClear < 0.14`: GPU 已还原至静息底色与选中文字（`frost > 0.86`），底层静息丸就位后平滑淡出 GPU；
 * - `pressClear <= 0.008`: GPU 彻底归零退场（0% 静息开销），底层静息丸 100% 接管。
 */
export function computeHandoffEnvelope(
  liftRatio: number,
  jellyEnergy: number,
  restSync = true,
): HandoffEnvelope {
  const rawDrive = Math.max(
    0,
    Math.min(1, Math.max(Number.isFinite(liftRatio) ? liftRatio : 0, jellyEnergy * 0.45)),
  );
  if (rawDrive <= HANDOFF_SETTLE_EPSILON) {
    return { pressClear: 0, frost: 1, gpuAlpha: 0, thumbOpacity: 1 };
  }
  const pressClear = rawDrive;
  const frost = restSync ? 1 - pressClear : 0;
  if (pressClear >= HANDOFF_CROSSFADE_END) {
    return { pressClear, frost, gpuAlpha: 1, thumbOpacity: 0 };
  }
  const gpuAlpha = smoothstep(HANDOFF_SETTLE_EPSILON, HANDOFF_CROSSFADE_END, pressClear);
  return { pressClear, frost, gpuAlpha, thumbOpacity: 1 };
}

export function resolveLensCaps(
  profile: DropletMotionProfile,
  orientation: 'horizontal' | 'vertical',
  caps?: LensMotionCaps,
): { liftX: number; liftY: number; maxX: number; maxY: number; jellyGain: number } {
  const base = LENS_SWELL_PROFILES[profile][orientation];
  const maxX = caps?.maxLiftScaleX ?? base.maxX;
  const maxY = caps?.maxLiftScaleY ?? base.maxY;
  return {
    liftX: Math.min(base.liftX, Math.max(0, maxX - 1)),
    liftY: Math.min(base.liftY, Math.max(0, maxY - 1)),
    maxX,
    maxY,
    jellyGain: base.jellyGain,
  };
}

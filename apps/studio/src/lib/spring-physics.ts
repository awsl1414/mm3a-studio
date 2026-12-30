import type { GlassSurfaceMode } from './types';

export interface SpringConfig {
  stiffness: number;
  damping: number;
}

export interface Spring1DState {
  value: number;
  velocity: number;
}

export interface StretchSquashResult {
  scaleX: number;
  scaleY: number;
  /** 归一化运动能量 [0, 1]，用于驱动光学折射尺度与高光增亮。 */
  energy: number;
}

/** Apple 标志性液态弹性弹簧（ζ ≈ 0.69，带 3%–5% 轻柔过冲回弹）。 */
export const LIQUID_POSITION_SPRING: Readonly<SpringConfig> = {
  stiffness: 380,
  damping: 27,
};

/** 不等宽/不等高选项平滑自适应尺寸弹簧（ζ ≈ 0.81）。 */
export const LIQUID_SIZE_SPRING: Readonly<SpringConfig> = {
  stiffness: 440,
  damping: 34,
};

/** 指针按住拖动时的高刚度跟手弹簧（消除手抖锯齿同时保留阻尼质感）。 */
export const LIQUID_DRAG_SPRING: Readonly<SpringConfig> = {
  stiffness: 900,
  damping: 52,
};

/** 经典磨砂模式的临界阻尼平滑弹簧（零过冲、零拉伸）。 */
export const FROSTED_POSITION_SPRING: Readonly<SpringConfig> = {
  stiffness: 340,
  damping: 37,
};

/** 固定微步长上限（240Hz 子步积分，保证 60Hz/120Hz 轨迹完全一致）。 */
export const MAX_SPRING_SUBSTEP_SEC = 1 / 240;
/** 单帧最大积分时长（防止切后台恢复后发生大步发散）。 */
export const MAX_FRAME_DT_SEC = 0.05;
/** 拖拽松手惯性落点预测时间窗（80ms）。 */
export const DRAG_INERTIA_PROJECTION_SEC = 0.08;

export const SPRING_POSITION_EPSILON = 0.05;
export const SPRING_VELOCITY_EPSILON = 0.5;

/**
 * 帧率无关的固定微步长一维物理弹簧积分器。
 */
export function stepSpring1D(
  state: Spring1DState,
  target: number,
  dtSec: number,
  config: SpringConfig,
): Spring1DState {
  if (!Number.isFinite(dtSec) || dtSec <= 0) {
    return { value: state.value, velocity: state.velocity };
  }

  let remaining = Math.min(dtSec, MAX_FRAME_DT_SEC);
  let value = state.value;
  let velocity = state.velocity;

  while (remaining > 1e-6) {
    const h = Math.min(remaining, MAX_SPRING_SUBSTEP_SEC);
    const displacement = value - target;
    const accel = -config.stiffness * displacement - config.damping * velocity;
    // 半隐式 Euler（Symplectic Euler）在微步长下无条件稳定且能量守恒优异。
    velocity += accel * h;
    value += velocity * h;
    remaining -= h;
  }

  if (isSpringSettled(value, target, velocity)) {
    return { value: target, velocity: 0 };
  }

  return { value, velocity };
}

/**
 * 判断一维弹簧是否已完全收敛至静止阈值，供调用方及时停止 RAF 达到 0% 静息 CPU。
 */
export function isSpringSettled(value: number, target: number, velocity: number): boolean {
  return (
    Math.abs(target - value) < SPRING_POSITION_EPSILON &&
    Math.abs(velocity) < SPRING_VELOCITY_EPSILON
  );
}

/**
 * 体积守恒动态拉伸挤压（Stretch & Squash）：
 * 仅在 `liquid` 模式下随瞬时速度沿运动轴拉伸、垂直轴挤压；`frosted`/`off` 保持 1:1 刚体。
 */
export function computeStretchSquash(
  velocityPxPerSec: number,
  orientation: 'horizontal' | 'vertical',
  mode: GlassSurfaceMode,
  maxStretch = 0.14,
): StretchSquashResult {
  if (mode !== 'liquid' || !Number.isFinite(velocityPxPerSec)) {
    return { scaleX: 1, scaleY: 1, energy: 0 };
  }

  const speed = Math.abs(velocityPxPerSec);
  if (speed < 12) {
    return { scaleX: 1, scaleY: 1, energy: 0 };
  }

  const energy = Math.min(1, speed / 1600);
  const sParallel = 1 + maxStretch * energy;
  const sPerp = 1 / Math.sqrt(sParallel);

  return orientation === 'horizontal'
    ? { scaleX: sParallel, scaleY: sPerp, energy }
    : { scaleX: sPerp, scaleY: sParallel, energy };
}

/**
 * Apple 标志性越界 Rubber-band 阻尼曲线。
 */
export function applyRubberBand(overshootPx: number, stiffness = 0.22, range = 60): number {
  if (!Number.isFinite(overshootPx) || overshootPx === 0) return 0;
  return (overshootPx * stiffness) / (1 + Math.abs(overshootPx) / Math.max(range, 1));
}

/**
 * 按松手瞬时速度计算 80ms 惯性落点投影坐标。
 */
export function projectInertiaPosition(
  positionPx: number,
  velocityPxPerSec: number,
  projectionSec = DRAG_INERTIA_PROJECTION_SEC,
): number {
  if (!Number.isFinite(velocityPxPerSec)) return positionPx;
  return positionPx + velocityPxPerSec * Math.max(0, projectionSec);
}

/**
 * 从候选选项中心点列表中匹配距惯性投影坐标最近的可用项索引。
 */
export function resolveNearestEnabledIndex(
  projectedCenterPx: number,
  items: ReadonlyArray<{ center: number; disabled?: boolean }>,
  fallbackIndex: number,
): number {
  let bestIdx = -1;
  let bestDist = Number.POSITIVE_INFINITY;
  for (let i = 0; i < items.length; i += 1) {
    const entry = items[i];
    if (!entry || entry.disabled) continue;
    const dist = Math.abs(entry.center - projectedCenterPx);
    if (dist < bestDist) {
      bestDist = dist;
      bestIdx = i;
    }
  }
  return bestIdx >= 0 ? bestIdx : fallbackIndex;
}

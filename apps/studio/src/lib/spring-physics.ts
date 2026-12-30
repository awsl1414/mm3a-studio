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

/** Apple 标志性液态水滴弹簧（ζ ≈ 0.66，滑移 ~340–420ms，带约 4%–6% 柔润回弹）。 */
export const LIQUID_POSITION_SPRING: Readonly<SpringConfig> = {
  stiffness: 250,
  damping: 21,
};

/** 不等宽/不等高选项平滑自适应尺寸弹簧（ζ ≈ 0.78）。 */
export const LIQUID_SIZE_SPRING: Readonly<SpringConfig> = {
  stiffness: 320,
  damping: 28,
};

/** 指针按住拖动时的高刚度跟手弹簧（消除手抖锯齿同时保留阻尼质感）。 */
export const LIQUID_DRAG_SPRING: Readonly<SpringConfig> = {
  stiffness: 900,
  damping: 52,
};

/** 液态水滴「突破外框膨起 / 弹性回落」独立 Z 轴浮升弹簧（ζ ≈ 0.62，柔润弹性回落贴合槽位）。 */
export const LIQUID_LIFT_SPRING: Readonly<SpringConfig> = {
  stiffness: 320,
  damping: 22,
};

/** 外层轨道/底栏联动橡胶过拉回弹弹簧（ζ ≈ 0.59，柔韧回弹归位）。 */
export const LIQUID_TRACK_RUBBER_SPRING: Readonly<SpringConfig> = {
  stiffness: 280,
  damping: 20,
};

/**
 * 液滴果冻流变形变振子（低阻尼 ζ ≈ 0.441，固有频率 ω₀ ≈ 20.98 rad/s）：
 * - 半周期反弹峰值约 ~165ms，过冲比约 ~21%；
 * - 产生 1–1.5 个自然纵横果冻回弹周期，并在 ~480–650ms 内平顺收敛。
 */
export const LIQUID_JELLY_SPRING: Readonly<SpringConfig> = {
  stiffness: 440,
  damping: 18.5,
};

/** 经典磨砂模式的临界阻尼平滑弹簧（零过冲、零拉伸）。 */
export const FROSTED_POSITION_SPRING: Readonly<SpringConfig> = {
  stiffness: 300,
  damping: 35,
};

/** 弹性包裹模式前缘突进弹簧（ζ ≈ 0.70，先一步伸向目标按钮建立包裹桥接）。 */
export const ELASTIC_WRAP_LEADING_SPRING: Readonly<SpringConfig> = {
  stiffness: 460,
  damping: 30,
};

/** 弹性包裹模式后缘跟进弹簧（ζ ≈ 0.85，携带惯性延迟柔顺收束贴合目标边缘）。 */
export const ELASTIC_WRAP_TRAILING_SPRING: Readonly<SpringConfig> = {
  stiffness: 250,
  damping: 27,
};

/** 柔和流畅模式临界阻尼滑移弹簧（无拉伸过冲，均匀直达目标）。 */
export const SMOOTH_MOTION_SPRING: Readonly<SpringConfig> = {
  stiffness: 320,
  damping: 35,
};

/** 固定微步长上限（240Hz 子步积分，保证 60Hz/120Hz 轨迹完全一致）。 */
export const MAX_SPRING_SUBSTEP_SEC = 1 / 240;
/** 单帧最小积分时长（防止 Safari/WKWebView rAF 与 performance.now() 时钟微差产生 dt <= 0）。 */
export const MIN_FRAME_DT_SEC = 1 / 240;
/** 单帧最大积分时长（防止切后台恢复后发生大步发散）。 */
export const MAX_FRAME_DT_SEC = 0.05;
/** WebKit 后台/遮挡/App Nap 暂停 rAF 时的轻量兜底心跳间隔（ms）。 */
export const RAF_FALLBACK_TIMEOUT_MS = 32;
/** 非拖拽态物理弹簧最长墙钟收敛保护（防止极端节流下永久卡在 animating）。 */
export const MAX_NON_DRAG_ANIMATION_MS = 2000;
/** 拖拽松手惯性落点预测时间窗（80ms）。 */
export const DRAG_INERTIA_PROJECTION_SEC = 0.08;

export const SPRING_POSITION_EPSILON = 0.05;
export const SPRING_VELOCITY_EPSILON = 0.5;
/** 无量纲果冻应变收敛阈值（位置与速度）。 */
export const JELLY_STRAIN_EPSILON = 0.002;
export const JELLY_VELOCITY_EPSILON = 0.02;
/** 无量纲果冻应变与速率安全钳位，防止极端高频甩动失真发散。 */
export const JELLY_STRAIN_MIN = -0.18;
export const JELLY_STRAIN_MAX = 0.3;
export const JELLY_VELOCITY_LIMIT = 9.5;
/** 触发果冻撞击反弹脉冲的最低反向减速度（px/s²）。 */
export const JELLY_IMPACT_DECEL_THRESHOLD = 1800;

export interface ProximityLensBoost {
  scale: number;
  brightness: number;
  weight: number;
}

export interface DropletBreakoutScale {
  scaleX: number;
  scaleY: number;
}

export type DropletMotionProfile = 'control' | 'dock';

/** 液滴耦合形变：融合「按压/飞行 Z 轴膨起」与「水平/垂直速度表面张力拉伸压缩」。 */
export interface CoupledDropletScale {
  scaleX: number;
  scaleY: number;
  /** 动态光晕与透镜强度归一化能量 [0, 1]。 */
  opticalEnergy: number;
}

/** 3 自由度果冻流变液滴总缩放：融合 Z 轴浮升膨起、速度黏滞拉伸与低阻尼撞击回弹振子。 */
export interface JellyDropletScale {
  scaleX: number;
  scaleY: number;
  /** 归一化光学能量 [0, 1]（驱动色散增益与高光亮度）。 */
  opticalEnergy: number;
  /** 归一化果冻震荡能量 [0, 1]（驱动高光微呼吸与遥测断言）。 */
  jellyEnergy: number;
}

/** 外层轨道/底栏在越界过拉时的联动位移动效与弹性拉伸。 */
export interface TrackRubberTransform {
  translateX: number;
  translateY: number;
  scaleX: number;
  scaleY: number;
  /** 锚定对侧端点（例如向左拉时锚定右端 `100% 50%`）。 */
  origin: string;
}

export const IDENTITY_TRACK_RUBBER_TRANSFORM: Readonly<TrackRubberTransform> = {
  translateX: 0,
  translateY: 0,
  scaleX: 1,
  scaleY: 1,
  origin: '50% 50%',
};

/**
 * 计算 Apple iOS/macOS 26 液态水滴「突破轨道外框包裹」的各向异性立体膨起比例：
 * - 水平滑块：垂直膨起更突出（scaleY 1.22–1.30）、水平微扩（scaleX 1.06–1.12），自然越出轨道上下边；
 * - 纵向侧栏滑块：scaleX 1.05–1.08、scaleY 1.12–1.18，浮于侧栏槽位之上；
 * - `frosted` / `off` 保持严格 1:1 刚体。
 */
export function computeDropletBreakoutScale(
  liftRatio: number,
  orientation: 'horizontal' | 'vertical',
  mode: GlassSurfaceMode,
  velocityPxPerSec = 0,
): DropletBreakoutScale {
  if (mode !== 'liquid' || !Number.isFinite(liftRatio)) {
    return { scaleX: 1, scaleY: 1 };
  }
  // 允许极小负值以保留弹簧回落贴槽时的柔润呼吸感，同时严格钳位防止过度变形
  const clampedLift = Math.max(-0.08, Math.min(1.12, liftRatio));
  if (Math.abs(clampedLift) < 0.0005 && Math.abs(velocityPxPerSec) < 12) {
    return { scaleX: 1, scaleY: 1 };
  }
  const speedRatio = Number.isFinite(velocityPxPerSec)
    ? Math.min(1, Math.abs(velocityPxPerSec) / 1600)
    : 0;

  if (orientation === 'horizontal') {
    const scaleX = Math.max(0.98, Math.min(1.12, 1 + clampedLift * 0.082 + speedRatio * 0.032));
    const scaleY = Math.max(0.97, Math.min(1.3, 1 + clampedLift * 0.255));
    return {
      scaleX: Math.round(scaleX * 10000) / 10000,
      scaleY: Math.round(scaleY * 10000) / 10000,
    };
  }

  const scaleX = Math.max(0.98, Math.min(1.08, 1 + clampedLift * 0.068));
  const scaleY = Math.max(0.97, Math.min(1.18, 1 + clampedLift * 0.145 + speedRatio * 0.028));
  return {
    scaleX: Math.round(scaleX * 10000) / 10000,
    scaleY: Math.round(scaleY * 10000) / 10000,
  };
}

/**
 * 融合「按压/飞行 Z 轴膨起」与「速度表面张力拉伸压缩」的液滴耦合形变计算器：
 * - 静止按住时呈圆润丰满水滴，允许自然越出轨道上下边；
 * - 快速横扫/纵滑时沿运动轴拉长并按平方根守恒轻收垂直轴，还原液体表面张力；
 * - `frosted` / `off` / `reducedMotion` 严格退化为 1:1 刚体与零光学能量。
 */
export function computeCoupledDropletScale(
  liftRatio: number,
  velocityPxPerSec: number,
  orientation: 'horizontal' | 'vertical',
  mode: GlassSurfaceMode,
  profile: DropletMotionProfile = 'control',
  reducedMotion = false,
): CoupledDropletScale {
  if (reducedMotion || mode !== 'liquid' || !Number.isFinite(liftRatio)) {
    return { scaleX: 1, scaleY: 1, opticalEnergy: 0 };
  }
  const clampedLift = Math.max(-0.08, Math.min(1.12, liftRatio));
  const speed = Number.isFinite(velocityPxPerSec) ? Math.abs(velocityPxPerSec) : 0;
  if (Math.abs(clampedLift) < 0.0005 && speed < 12) {
    return { scaleX: 1, scaleY: 1, opticalEnergy: 0 };
  }

  const speedEnergy = speed < 12 ? 0 : Math.min(1, speed / 1650);
  const liftEnergy = Math.max(0, Math.min(1, clampedLift));
  const opticalEnergy =
    Math.round(Math.min(1, Math.max(liftEnergy, speedEnergy * 0.92)) * 1000) / 1000;

  if (orientation === 'horizontal') {
    const sxLift = 1 + (profile === 'dock' ? 0.135 : 0.082) * clampedLift;
    const syLift = 1 + (profile === 'dock' ? 0.195 : 0.24) * clampedLift;
    const stretchFactor = 1 + 0.115 * speedEnergy;
    const scaleX = Math.max(0.97, Math.min(1.26, sxLift * stretchFactor));
    const scaleY = Math.max(0.96, Math.min(1.28, syLift / Math.sqrt(stretchFactor)));
    return {
      scaleX: Math.round(scaleX * 10000) / 10000,
      scaleY: Math.round(scaleY * 10000) / 10000,
      opticalEnergy,
    };
  }

  const sxLift = 1 + (profile === 'dock' ? 0.08 : 0.068) * clampedLift;
  const syLift = 1 + (profile === 'dock' ? 0.145 : 0.135) * clampedLift;
  const stretchFactor = 1 + 0.095 * speedEnergy;
  const scaleY = Math.max(0.97, Math.min(1.2, syLift * stretchFactor));
  const scaleX = Math.max(0.96, Math.min(1.12, sxLift / Math.sqrt(stretchFactor)));
  return {
    scaleX: Math.round(scaleX * 10000) / 10000,
    scaleY: Math.round(scaleY * 10000) / 10000,
    opticalEnergy,
  };
}

/**
 * 计算拖拽越界时外层整条轨道/悬浮底栏胶囊的联动橡胶阻尼位移、微拉长与对侧锚点。
 * 向左/上拉锚定右/下端，向右/下拉锚定左/上端；`frosted` / `off` / `reducedMotion` 保持恒等变换。
 */
export function computeDockRubberBandTransform(
  overshootPx: number,
  orientation: 'horizontal' | 'vertical',
  mode: GlassSurfaceMode,
  reducedMotion = false,
): TrackRubberTransform {
  if (
    reducedMotion ||
    mode !== 'liquid' ||
    !Number.isFinite(overshootPx) ||
    Math.abs(overshootPx) < 0.05
  ) {
    return { ...IDENTITY_TRACK_RUBBER_TRANSFORM };
  }

  const displacement = applyRubberBand(overshootPx, 0.12, 56);
  const stretch = 1 + Math.min(0.028, Math.abs(displacement) / 240);
  const compress = 1 / Math.sqrt(stretch);
  const roundedDisp = Math.round(displacement * 100) / 100;
  const roundedStretch = Math.round(stretch * 10000) / 10000;
  const roundedCompress = Math.round(compress * 10000) / 10000;

  if (orientation === 'horizontal') {
    return {
      translateX: roundedDisp,
      translateY: 0,
      scaleX: roundedStretch,
      scaleY: roundedCompress,
      origin: overshootPx < 0 ? '100% 50%' : '0% 50%',
    };
  }

  return {
    translateX: 0,
    translateY: roundedDisp,
    scaleX: roundedCompress,
    scaleY: roundedStretch,
    origin: overshootPx < 0 ? '50% 100%' : '50% 0%',
  };
}

export interface DualClockSchedulerOptions {
  /** 单步回调：返回 true 继续调度下一帧，返回 false 停止并保持 0% 静息开销。 */
  onStep: (dtSec: number, source: 'raf' | 'fallback', elapsedMs: number) => boolean;
  /** rAF 未按时触发时的兜底超时（默认 32ms）。 */
  fallbackDelayMs?: number;
  now?: () => number;
  requestFrame?: (cb: FrameRequestCallback) => number;
  cancelFrame?: (id: number) => void;
  setTimer?: (cb: () => void, ms: number) => ReturnType<typeof setTimeout>;
  clearTimer?: (id: ReturnType<typeof setTimeout>) => void;
}

export interface DualClockScheduler {
  start: () => void;
  stop: () => void;
  nudge: () => void;
  resetClockOrigin: () => void;
  isRunning: () => boolean;
}

/**
 * 以单调 `performance.now()` 计算安全的帧间隔（秒），彻底规避 WebKit rAF 时间戳倒挂导致的 dt <= 0。
 */
export function computeFrameDtSec(prevTsMs: number, nowTsMs: number): number {
  if (!Number.isFinite(prevTsMs) || prevTsMs <= 0 || !Number.isFinite(nowTsMs)) {
    return 1 / 60;
  }
  const rawDt = (nowTsMs - prevTsMs) / 1000;
  return Math.max(MIN_FRAME_DT_SEC, Math.min(rawDt, MAX_FRAME_DT_SEC));
}

/**
 * 识别真实 Apple WebKit / WKWebView / WebKitGTK 渲染引擎（排除 Chromium / Edge / Firefox）。
 */
export function isAppleWebKitUserAgent(ua: string): boolean {
  if (!ua) return false;
  return /AppleWebKit/i.test(ua) && !/Chrome|Chromium|Edg|OPR|Firefox/i.test(ua);
}

/**
 * 计算 WebKit 清透液态透镜掠过按钮槽位时的光学微放大与高光提亮权重。
 */
export function computeProximityLensBoost(
  itemCenterPx: number,
  thumbCenterPx: number,
  thumbSpanPx: number,
  activeEnergy: number,
  maxScaleDelta = 0.085,
  maxBrightnessDelta = 0.12,
): ProximityLensBoost {
  if (
    !Number.isFinite(itemCenterPx) ||
    !Number.isFinite(thumbCenterPx) ||
    !Number.isFinite(thumbSpanPx) ||
    !Number.isFinite(activeEnergy) ||
    thumbSpanPx <= 0 ||
    activeEnergy <= 0.01
  ) {
    return { scale: 1, brightness: 1, weight: 0 };
  }
  const energy = Math.max(0, Math.min(1, activeEnergy));
  const radius = Math.max(16, thumbSpanPx * 0.62);
  const normDist = Math.abs(itemCenterPx - thumbCenterPx) / radius;
  if (normDist >= 1) {
    return { scale: 1, brightness: 1, weight: 0 };
  }
  const falloff = 1 - normDist * normDist;
  const weight = falloff * falloff * energy;
  return {
    scale: Math.round((1 + maxScaleDelta * weight) * 10000) / 10000,
    brightness: Math.round((1 + maxBrightnessDelta * weight) * 1000) / 1000,
    weight: Math.round(weight * 1000) / 1000,
  };
}

/**
 * 双时钟弹簧心跳调度器：
 * - 前台优先以 `requestAnimationFrame` 跑满 60/120Hz，并立即取消同帧兜底定时器（零额外开销）；
 * - 若 macOS WKWebView 因窗口遮挡/后台/App Nap 暂停 `rAF`，轻量 `setTimeout(32ms)` 自动接管步进直至丝滑收敛停稳。
 */
export function createDualClockScheduler(options: DualClockSchedulerOptions): DualClockScheduler {
  const fallbackDelayMs = Math.max(16, options.fallbackDelayMs ?? RAF_FALLBACK_TIMEOUT_MS);
  const nowFn =
    options.now ?? (() => (typeof performance !== 'undefined' ? performance.now() : Date.now()));
  const reqFrame =
    options.requestFrame ??
    (typeof window !== 'undefined' && typeof window.requestAnimationFrame === 'function'
      ? (cb: FrameRequestCallback) => window.requestAnimationFrame(cb)
      : null);
  const cancelFrameFn =
    options.cancelFrame ??
    (typeof window !== 'undefined' && typeof window.cancelAnimationFrame === 'function'
      ? (id: number) => window.cancelAnimationFrame(id)
      : null);
  const setTimerFn = options.setTimer ?? ((cb: () => void, ms: number) => setTimeout(cb, ms));
  const clearTimerFn =
    options.clearTimer ?? ((id: ReturnType<typeof setTimeout>) => clearTimeout(id));

  let running = false;
  let rafId: number | null = null;
  let fallbackTimerId: ReturnType<typeof setTimeout> | null = null;
  let lastTickMs = 0;
  let startedAtMs = 0;

  const clearScheduled = (): void => {
    if (rafId !== null) {
      cancelFrameFn?.(rafId);
      rafId = null;
    }
    if (fallbackTimerId !== null) {
      clearTimerFn(fallbackTimerId);
      fallbackTimerId = null;
    }
  };

  const scheduleNext = (): void => {
    if (!running) return;
    clearScheduled();
    if (reqFrame) {
      rafId = reqFrame(() => runStep('raf'));
    }
    fallbackTimerId = setTimerFn(() => runStep('fallback'), fallbackDelayMs);
  };

  const runStep = (source: 'raf' | 'fallback'): void => {
    if (!running) return;
    clearScheduled();

    const currentMs = nowFn();
    const dtSec = computeFrameDtSec(lastTickMs, currentMs);
    lastTickMs = currentMs;
    const elapsedMs = startedAtMs > 0 ? Math.max(0, currentMs - startedAtMs) : 0;

    const shouldContinue = options.onStep(dtSec, source, elapsedMs);
    if (!running) return;

    if (shouldContinue) {
      scheduleNext();
    } else {
      running = false;
      lastTickMs = 0;
      startedAtMs = 0;
      clearScheduled();
    }
  };

  return {
    start(): void {
      if (running) return;
      running = true;
      const t = nowFn();
      lastTickMs = t;
      startedAtMs = t;
      scheduleNext();
    },
    stop(): void {
      running = false;
      lastTickMs = 0;
      startedAtMs = 0;
      clearScheduled();
    },
    nudge(): void {
      if (!running) return;
      runStep('fallback');
    },
    resetClockOrigin(): void {
      if (!running) return;
      startedAtMs = nowFn();
    },
    isRunning(): boolean {
      return running;
    },
  };
}

export interface ElasticWrapAxisState {
  start: Spring1DState;
  end: Spring1DState;
}

export interface ElasticWrapAxisConfig {
  leading: SpringConfig;
  trailing: SpringConfig;
  /** 保护最小跨度（CSS px），防止极端反向甩动或半途改道时出现负宽高。 */
  minSpan?: number;
}

export function createElasticWrapAxisState(start: number, end: number): ElasticWrapAxisState {
  const safeEnd = Math.max(start + 1, end);
  return {
    start: { value: start, velocity: 0 },
    end: { value: safeEnd, velocity: 0 },
  };
}

/**
 * 双边缘非对称弹性包裹求解器（Leading-Edge Shoot + Trailing-Edge Follow）：
 * - 前进方向一侧边缘采用高刚度前缘弹簧先探入目标按钮，后侧边缘以惯性阻尼滞后跟随，
 *   形成「先延展包裹目标，再弹性收束落位」的连贯运动质感；
 * - 任意时刻切回新目标均保持原边缘位置与速度连续（100% 半途可打断）；
 * - 严格维护 `end - start >= minSpan` 不变量，杜绝零宽或负宽翻转。
 */
export function stepElasticWrapAxis(
  state: ElasticWrapAxisState,
  targetStart: number,
  targetEnd: number,
  dtSec: number,
  config: ElasticWrapAxisConfig,
): ElasticWrapAxisState {
  const safeTargetEnd = Math.max(targetStart + 1, targetEnd);
  const currentCenter = (state.start.value + state.end.value) * 0.5;
  const targetCenter = (targetStart + safeTargetEnd) * 0.5;
  const deltaCenter = targetCenter - currentCenter;

  // 正向移动时 end 为前缘、start 为后缘；反向移动时互换；纯原地尺寸变化两端对称用前缘弹簧。
  let startCfg: SpringConfig;
  let endCfg: SpringConfig;
  if (deltaCenter > 0.5) {
    startCfg = config.trailing;
    endCfg = config.leading;
  } else if (deltaCenter < -0.5) {
    startCfg = config.leading;
    endCfg = config.trailing;
  } else {
    startCfg = config.leading;
    endCfg = config.leading;
  }

  let nextStart = stepSpring1D(state.start, targetStart, dtSec, startCfg);
  let nextEnd = stepSpring1D(state.end, safeTargetEnd, dtSec, endCfg);

  const minSpan = Math.max(1, config.minSpan ?? Math.min(4, safeTargetEnd - targetStart));
  if (nextEnd.value - nextStart.value < minSpan) {
    const mid = (nextStart.value + nextEnd.value) * 0.5;
    const half = minSpan * 0.5;
    nextStart = { value: mid - half, velocity: nextStart.velocity };
    nextEnd = { value: mid + half, velocity: nextEnd.velocity };
  }

  return {
    start: nextStart,
    end: nextEnd,
  };
}

export function isElasticWrapAxisSettled(
  state: ElasticWrapAxisState,
  targetStart: number,
  targetEnd: number,
): boolean {
  const safeTargetEnd = Math.max(targetStart + 1, targetEnd);
  return (
    isSpringSettled(state.start.value, targetStart, state.start.velocity) &&
    isSpringSettled(state.end.value, safeTargetEnd, state.end.velocity)
  );
}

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
 * 判断无量纲果冻应变振子是否已彻底收敛。
 */
export function isJellySpringSettled(value: number, target: number, velocity: number): boolean {
  return (
    Math.abs(target - value) < JELLY_STRAIN_EPSILON && Math.abs(velocity) < JELLY_VELOCITY_EPSILON
  );
}

/**
 * 帧率无关的 240Hz 子步无量纲果冻振子积分器，并执行安全应变/速率钳位防止发散。
 */
export function stepJellySpring1D(
  state: Spring1DState,
  target: number,
  dtSec: number,
  config: SpringConfig = LIQUID_JELLY_SPRING,
): Spring1DState {
  if (!Number.isFinite(dtSec) || dtSec <= 0) {
    return {
      value: Math.max(JELLY_STRAIN_MIN, Math.min(JELLY_STRAIN_MAX, state.value)),
      velocity: Math.max(-JELLY_VELOCITY_LIMIT, Math.min(JELLY_VELOCITY_LIMIT, state.velocity)),
    };
  }

  let remaining = Math.min(dtSec, MAX_FRAME_DT_SEC);
  let value = Math.max(JELLY_STRAIN_MIN, Math.min(JELLY_STRAIN_MAX, state.value));
  let velocity = Math.max(-JELLY_VELOCITY_LIMIT, Math.min(JELLY_VELOCITY_LIMIT, state.velocity));

  while (remaining > 1e-6) {
    const h = Math.min(remaining, MAX_SPRING_SUBSTEP_SEC);
    const displacement = value - target;
    const accel = -config.stiffness * displacement - config.damping * velocity;
    velocity = Math.max(
      -JELLY_VELOCITY_LIMIT,
      Math.min(JELLY_VELOCITY_LIMIT, velocity + accel * h),
    );
    value = Math.max(JELLY_STRAIN_MIN, Math.min(JELLY_STRAIN_MAX, value + velocity * h));
    remaining -= h;
  }

  if (isJellySpringSettled(value, target, velocity)) {
    return { value: target, velocity: 0 };
  }

  return { value, velocity };
}

/**
 * 计算当前瞬时速度对应的果冻目标应变（速度黏滞拉伸）。
 */
export function computeJellyTargetStrain(
  velocityMainPxPerSec: number,
  orientation: 'horizontal' | 'vertical',
  mode: GlassSurfaceMode,
  profile: DropletMotionProfile = 'control',
  reducedMotion = false,
): number {
  if (reducedMotion || mode !== 'liquid' || !Number.isFinite(velocityMainPxPerSec)) {
    return 0;
  }
  const speed = Math.abs(velocityMainPxPerSec);
  if (speed < 18) return 0;
  const maxStrain = orientation === 'vertical' ? 0.14 : profile === 'dock' ? 0.22 : 0.16;
  return Math.max(0, Math.min(maxStrain, (speed / 1450) * maxStrain));
}

/**
 * 根据急停反向减速度或边界撞击速度，计算注入果冻振子的负向应变速率脉冲（Δj' <= 0）。
 * 负脉冲使高速拉长的液滴在急停/撞击瞬间沿运动轴压缩并沿垂直轴弹性冲高。
 */
export function computeJellyImpactImpulse(
  prevVelocityPxPerSec: number,
  currVelocityPxPerSec: number,
  dtSec: number,
  mode: GlassSurfaceMode,
  reducedMotion = false,
  boundaryImpact = false,
): number {
  if (
    reducedMotion ||
    mode !== 'liquid' ||
    !Number.isFinite(prevVelocityPxPerSec) ||
    !Number.isFinite(currVelocityPxPerSec) ||
    !Number.isFinite(dtSec) ||
    dtSec <= 0
  ) {
    return 0;
  }

  const prevSpeed = Math.abs(prevVelocityPxPerSec);
  const safeDt = Math.max(MIN_FRAME_DT_SEC, Math.min(dtSec, MAX_FRAME_DT_SEC));
  const accel = (currVelocityPxPerSec - prevVelocityPxPerSec) / safeDt;
  const signedDecel = prevSpeed > 1e-3 ? Math.sign(prevVelocityPxPerSec) * accel : 0;

  let decelMag = 0;
  if (signedDecel < -JELLY_IMPACT_DECEL_THRESHOLD) {
    decelMag = -signedDecel - JELLY_IMPACT_DECEL_THRESHOLD;
  }
  if (boundaryImpact && prevSpeed > 120) {
    decelMag = Math.max(decelMag, prevSpeed * 4.2);
  }
  if (decelMag <= 0) {
    return 0;
  }

  const impulse = -Math.max(0, Math.min(1, decelMag / 3600)) * 4.8;
  return Math.round(impulse * 10000) / 10000;
}

/**
 * 3 自由度果冻流变液滴形变计算器：
 * - 持握态（dock）：scaleY ≈ 1.44、scaleX ≈ 1.16，饱满越出轨道上下边；
 * - 高速甩动（dock）：顺速度轴拉长至 scaleX ≈ 1.36、垂直挤压至 scaleY ≈ 1.10–1.13；
 * - 急停撞击回弹（dock）：纵向果冻冲高至 scaleY ≈ 1.48–1.49、横向收束至 scaleX ≈ 1.07–1.09；
 * - frosted / off / reducedMotion 严格退化为 1:1 刚体与零能量。
 */
export function computeRheologyDropletScale(
  liftRatio: number,
  velocityMainPxPerSec: number,
  jellyStrain: number,
  orientation: 'horizontal' | 'vertical',
  mode: GlassSurfaceMode,
  profile: DropletMotionProfile = 'control',
  reducedMotion = false,
): JellyDropletScale {
  if (reducedMotion || mode !== 'liquid' || !Number.isFinite(liftRatio)) {
    return { scaleX: 1, scaleY: 1, opticalEnergy: 0, jellyEnergy: 0 };
  }

  const clampedLift = Math.max(-0.08, Math.min(1.15, liftRatio));
  const speed = Number.isFinite(velocityMainPxPerSec) ? Math.abs(velocityMainPxPerSec) : 0;
  const clampedJelly = Number.isFinite(jellyStrain)
    ? Math.max(JELLY_STRAIN_MIN, Math.min(JELLY_STRAIN_MAX, jellyStrain))
    : 0;

  if (Math.abs(clampedLift) < 0.0005 && speed < 12 && Math.abs(clampedJelly) < 0.0005) {
    return { scaleX: 1, scaleY: 1, opticalEnergy: 0, jellyEnergy: 0 };
  }

  const speedNorm = speed < 12 ? 0 : Math.min(1, speed / 1450);
  const liftEnergy = Math.max(0, Math.min(1, clampedLift));
  const jellyEnergy = Math.round(Math.min(1, Math.abs(clampedJelly) / 0.16) * 1000) / 1000;
  const opticalEnergy =
    Math.round(Math.min(1, Math.max(liftEnergy, speedNorm * 0.96, jellyEnergy * 0.85)) * 1000) /
    1000;

  if (orientation === 'horizontal') {
    const sxGain = profile === 'dock' ? 0.16 : 0.11;
    const syGain = profile === 'dock' ? 0.44 : 0.3;
    const speedDomeFlatten = profile === 'dock' ? 0.56 : 0.44;
    const jellyExpGain = profile === 'dock' ? 0.72 : 0.74;
    const maxScaleX = profile === 'dock' ? 1.38 : 1.28;
    const maxScaleY = profile === 'dock' ? 1.5 : 1.38;

    const baseScaleX = 1 + sxGain * clampedLift;
    const baseScaleY = 1 + syGain * clampedLift * (1 - speedDomeFlatten * speedNorm);
    const sJelly = Math.exp(clampedJelly * jellyExpGain);
    const scaleX = Math.max(0.94, Math.min(maxScaleX, baseScaleX * sJelly));
    const scaleY = Math.max(0.96, Math.min(maxScaleY, baseScaleY / Math.sqrt(sJelly)));
    return {
      scaleX: Math.round(scaleX * 10000) / 10000,
      scaleY: Math.round(scaleY * 10000) / 10000,
      opticalEnergy,
      jellyEnergy,
    };
  }

  const sxGain = profile === 'dock' ? 0.09 : 0.08;
  const syGain = profile === 'dock' ? 0.24 : 0.22;
  const baseScaleX = 1 + sxGain * clampedLift * (1 - 0.42 * speedNorm);
  const baseScaleY = 1 + syGain * clampedLift;
  const sJelly = Math.exp(clampedJelly * 0.72);
  const scaleY = Math.max(0.94, Math.min(1.36, baseScaleY * sJelly));
  const scaleX = Math.max(0.96, Math.min(1.16, baseScaleX / Math.sqrt(sJelly)));
  return {
    scaleX: Math.round(scaleX * 10000) / 10000,
    scaleY: Math.round(scaleY * 10000) / 10000,
    opticalEnergy,
    jellyEnergy,
  };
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

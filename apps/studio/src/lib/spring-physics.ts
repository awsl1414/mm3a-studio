import { resolveLensCaps } from './liquid-glass/optical-constants';
import type { LensMotionCaps } from './liquid-glass/types';
import type { GlassSurfaceMode } from './types';

export interface SpringConfig {
  stiffness: number;
  damping: number;
}

export interface Spring1DState {
  value: number;
  velocity: number;
}

/** 上游 `bilalgursen/liquid-glass` 解析阻尼弹簧状态（MIT License）。 */
export interface AnalyticalSpring {
  x: number;
  v: number;
}

/** 上游解析阻尼弹簧配置：`omega` = 角频率 (rad/s)，`zeta` = 阻尼比（< 1 欠阻尼微弹）。 */
export interface AnalyticalSpringConfig {
  readonly omega: number;
  readonly zeta: number;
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

/** 液态透镜浮升与落位融合弹簧（ζ ≈ 0.76，起落柔和收敛无猛冲断崖）。 */
export const LIQUID_LIFT_SPRING: Readonly<SpringConfig> = {
  stiffness: 320,
  damping: 27,
};

/** 外层轨道/底栏联动橡胶过拉回弹弹簧（ζ ≈ 0.59，柔韧回弹归位）。 */
export const LIQUID_TRACK_RUBBER_SPRING: Readonly<SpringConfig> = {
  stiffness: 280,
  damping: 20,
};

/**
 * 液滴流变形变振子（欠阻尼 ζ ≈ 0.441，固有频率 ω₀ ≈ 20.98 rad/s）：
 * 产生 1–1.5 个自然纵横回弹周期并在 ~480–650ms 内收敛。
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
export const JELLY_STRAIN_EPSILON = 0.002;
export const JELLY_VELOCITY_EPSILON = 0.02;
export const JELLY_STRAIN_MIN = -0.18;
export const JELLY_STRAIN_MAX = 0.3;
export const JELLY_VELOCITY_LIMIT = 9.5;
export const JELLY_IMPACT_DECEL_THRESHOLD = 1800;

export interface ProximityLensBoost {
  scale: number;
  brightness: number;
  weight: number;
}

export type DropletMotionProfile = 'control' | 'dock';

/** 3 自由度流变液滴总缩放：融合 Z 轴克制浮起、速度黏滞拉伸与轻盈回弹振子。 */
export interface JellyDropletScale {
  scaleX: number;
  scaleY: number;
  /** 归一化光学能量 [0, 1]。 */
  opticalEnergy: number;
  /** 归一化震荡能量 [0, 1]。 */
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
 * 上游 `bilalgursen/liquid-glass` 解析阻尼弹簧单步推进（MIT License），
 * 供阶段 2 `glass-tab-bar-motion.ts` 与上游弹簧参数直接消费。
 */
export function stepAnalyticalSpring(
  s: AnalyticalSpring,
  target: number,
  { omega, zeta }: AnalyticalSpringConfig,
  dt: number,
): boolean {
  const safeDt = Math.max(0, Math.min(dt, MAX_FRAME_DT_SEC));
  const d = s.x - target;
  if (zeta > 0.9995) {
    const b = s.v + omega * d;
    const e = Math.exp(-omega * safeDt);
    s.x = target + (d + b * safeDt) * e;
    s.v = (s.v - omega * b * safeDt) * e;
  } else {
    const wd = omega * Math.sqrt(1 - zeta * zeta);
    const b = (s.v + zeta * omega * d) / wd;
    const e = Math.exp(-zeta * omega * safeDt);
    const cos = Math.cos(wd * safeDt);
    const sin = Math.sin(wd * safeDt);
    const x = (d * cos + b * sin) * e;
    s.x = target + x;
    s.v = e * wd * (b * cos - d * sin) - zeta * omega * x;
  }
  const scale = Math.max(1, Math.abs(target));
  const settled = Math.abs(s.x - target) < 5e-4 * scale && Math.abs(s.v) < 0.005 * scale;
  if (settled) {
    s.x = target;
    s.v = 0;
  }
  return !settled;
}

/**
 * 计算拖拽越界时外层整条轨道/悬浮底栏胶囊的联动橡胶阻尼位移、微拉长与对侧锚点。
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
 * 计算无 WebGL2 降级态下透镜掠过按钮槽位时的微放大与提亮权重。
 */
export function computeProximityLensBoost(
  itemCenterPx: number,
  thumbCenterPx: number,
  thumbSpanPx: number,
  activeEnergy: number,
  maxScaleDelta = 0.06,
  maxBrightnessDelta = 0.1,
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
 * 双时钟弹簧心跳调度器：前台 60/120Hz rAF，后台/App Nap 由 32ms 定时器兜底直至归零停稳。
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
 * 任意时刻切回新目标均保持原边缘位置与速度连续（100% 半途可打断），维护 `end - start >= minSpan`。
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

  return { start: nextStart, end: nextEnd };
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

/** 帧率无关的 240Hz 子步一维物理弹簧积分器。 */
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
    velocity += accel * h;
    value += velocity * h;
    remaining -= h;
  }

  if (isSpringSettled(value, target, velocity)) {
    return { value: target, velocity: 0 };
  }
  return { value, velocity };
}

export function isSpringSettled(value: number, target: number, velocity: number): boolean {
  return (
    Math.abs(target - value) < SPRING_POSITION_EPSILON &&
    Math.abs(velocity) < SPRING_VELOCITY_EPSILON
  );
}

export function isJellySpringSettled(value: number, target: number, velocity: number): boolean {
  return (
    Math.abs(target - value) < JELLY_STRAIN_EPSILON && Math.abs(velocity) < JELLY_VELOCITY_EPSILON
  );
}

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
  const maxStrain = orientation === 'vertical' ? 0.09 : profile === 'dock' ? 0.2 : 0.11;
  return Math.max(0, Math.min(maxStrain, (speed / 1450) * maxStrain));
}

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
  if (decelMag <= 0) return 0;

  const impulse = -Math.max(0, Math.min(1, decelMag / 3600)) * 4.2;
  return Math.round(impulse * 10000) / 10000;
}

/**
 * 液态透镜克制浮起与速度表面张力形变计算器（参数统一收口自 `optical-constants.ts` SSOT）：
 * - 桌面 `control`：轻盈贴轨浮起（水平 ~1.06x W / ~1.16x H，纵向 ~1.06x W / ~1.09x H）；
 * - 移动 `dock`：iOS 26 悬浮底栏透镜抬升（~1.14x W / ~1.34x H）；
 * - `smooth` 动效风格减半浮起且零过冲；`frosted` / `off` / `reducedMotion` 严格退化为 1:1 刚体。
 */
export function computeRheologyDropletScale(
  liftRatio: number,
  velocityMainPxPerSec: number,
  jellyStrain: number,
  orientation: 'horizontal' | 'vertical',
  mode: GlassSurfaceMode,
  profile: DropletMotionProfile = 'control',
  reducedMotion = false,
  caps?: LensMotionCaps,
  restrainedMotion = false,
): JellyDropletScale {
  if (reducedMotion || mode !== 'liquid' || !Number.isFinite(liftRatio)) {
    return { scaleX: 1, scaleY: 1, opticalEnergy: 0, jellyEnergy: 0 };
  }

  const clampedLift = Math.max(-0.04, Math.min(1.08, liftRatio));
  const speed = Number.isFinite(velocityMainPxPerSec) ? Math.abs(velocityMainPxPerSec) : 0;
  const clampedJelly = restrainedMotion
    ? 0
    : Number.isFinite(jellyStrain)
      ? Math.max(JELLY_STRAIN_MIN, Math.min(JELLY_STRAIN_MAX, jellyStrain))
      : 0;

  if (Math.abs(clampedLift) < 0.0005 && speed < 12 && Math.abs(clampedJelly) < 0.0005) {
    return { scaleX: 1, scaleY: 1, opticalEnergy: 0, jellyEnergy: 0 };
  }

  const swellCaps = resolveLensCaps(profile, orientation, caps);
  const styleFactor = restrainedMotion ? 0.55 : 1.0;
  const speedNorm = speed < 12 ? 0 : Math.min(1, speed / 1450);
  const liftEnergy = Math.max(0, Math.min(1, clampedLift));
  const jellyEnergy = Math.round(Math.min(1, Math.abs(clampedJelly) / 0.16) * 1000) / 1000;
  const opticalEnergy =
    Math.round(Math.min(1, Math.max(liftEnergy, speedNorm * 0.9, jellyEnergy * 0.75)) * 1000) /
    1000;

  if (orientation === 'horizontal') {
    const speedFlatten = profile === 'dock' ? 0.22 : 0.24;
    const baseScaleX = 1 + swellCaps.liftX * styleFactor * clampedLift;
    const baseScaleY =
      1 + swellCaps.liftY * styleFactor * clampedLift * (1 - speedFlatten * speedNorm);
    const sJelly = Math.exp(clampedJelly * swellCaps.jellyGain);
    const scaleX = Math.max(0.96, Math.min(swellCaps.maxX, baseScaleX * sJelly));
    const scaleY = Math.max(0.96, Math.min(swellCaps.maxY, baseScaleY / Math.sqrt(sJelly)));
    return {
      scaleX: Math.round(scaleX * 10000) / 10000,
      scaleY: Math.round(scaleY * 10000) / 10000,
      opticalEnergy,
      jellyEnergy,
    };
  }

  const baseScaleX = 1 + swellCaps.liftX * styleFactor * clampedLift * (1 - 0.3 * speedNorm);
  const baseScaleY = 1 + swellCaps.liftY * styleFactor * clampedLift;
  const sJelly = Math.exp(clampedJelly * swellCaps.jellyGain);
  const scaleY = Math.max(0.96, Math.min(swellCaps.maxY, baseScaleY * sJelly));
  const scaleX = Math.max(0.96, Math.min(swellCaps.maxX, baseScaleX / Math.sqrt(sJelly)));
  return {
    scaleX: Math.round(scaleX * 10000) / 10000,
    scaleY: Math.round(scaleY * 10000) / 10000,
    opticalEnergy,
    jellyEnergy,
  };
}

/** Apple 标志性越界 Rubber-band 阻尼曲线。 */
export function applyRubberBand(overshootPx: number, stiffness = 0.22, range = 60): number {
  if (!Number.isFinite(overshootPx) || overshootPx === 0) return 0;
  return (overshootPx * stiffness) / (1 + Math.abs(overshootPx) / Math.max(range, 1));
}

/** 按松手瞬时速度计算 80ms 惯性落点投影坐标。 */
export function projectInertiaPosition(
  positionPx: number,
  velocityPxPerSec: number,
  projectionSec = DRAG_INERTIA_PROJECTION_SEC,
): number {
  if (!Number.isFinite(velocityPxPerSec)) return positionPx;
  return positionPx + velocityPxPerSec * Math.max(0, projectionSec);
}

/** 从候选选项中心点列表中匹配距惯性投影坐标最近的可用项索引。 */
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

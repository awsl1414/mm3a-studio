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

/** 经典磨砂模式的临界阻尼平滑弹簧（零过冲、零拉伸）。 */
export const FROSTED_POSITION_SPRING: Readonly<SpringConfig> = {
  stiffness: 300,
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

export interface ProximityLensBoost {
  scale: number;
  brightness: number;
  weight: number;
}

export interface DropletBreakoutScale {
  scaleX: number;
  scaleY: number;
}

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
 * 用于为 WebKit 启用零空绘原生光学透镜策略，规避 SVG feDisplacementMap 作用到 HTML 克隆子树时的空白光栅化。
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

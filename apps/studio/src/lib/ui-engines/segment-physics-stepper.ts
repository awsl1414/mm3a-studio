import {
  computeHandoffEnvelope,
  type DropletCanvasFrame,
  type ExternalLensStretch,
  type HandoffEnvelope,
  LENS_OPTICS,
  type LensMotionCaps,
  type OpticalEngineKind,
} from '../liquid-glass';
import {
  type computeJellyImpactImpulse,
  computeJellyTargetStrain,
  createElasticWrapAxisState,
  type DropletMotionProfile,
  type ElasticWrapAxisState,
  isElasticWrapAxisSettled,
  isJellySpringSettled,
  isSpringSettled,
  LIQUID_DRAG_SPRING,
  LIQUID_JELLY_SPRING,
  LIQUID_LIFT_SPRING,
  LIQUID_TRACK_RUBBER_SPRING,
  type Spring1DState,
  type SpringConfig,
  stepElasticWrapAxis,
  stepJellySpring1D,
  stepSpring1D,
} from '../spring-physics';
import type { GlassSurfaceMode } from '../types';
import type { KineticMotionSpec } from '../visual/motion-registry';

export interface SegmentPhysicsState {
  axisX: ElasticWrapAxisState;
  axisY: ElasticWrapAxisState;
  springLift: Spring1DState;
  springJelly: Spring1DState;
  springOvershoot: Spring1DState;
  targetX: number;
  targetY: number;
  targetW: number;
  targetH: number;
  targetLift: number;
  targetOvershoot: number;
  prevMainVel: number;
  wasOvershooting: boolean;
  tapFlightActive: boolean;
}

export interface SegmentStepContext {
  dt: number;
  elapsedMs: number;
  isDragging: boolean;
  isPressed: boolean;
  isLiquidMode: boolean;
  reducedTransparency: boolean;
  glassMode: GlassSurfaceMode;
  motionSpec: KineticMotionSpec;
  orientation: 'horizontal' | 'vertical';
  variant: DropletMotionProfile;
  computeImpact: typeof computeJellyImpactImpulse;
}

export interface SegmentStepOutput {
  curX: number;
  curY: number;
  curW: number;
  curH: number;
  velX: number;
  velY: number;
  mainVel: number;
  remainingDist: number;
  liftRatio: number;
  jellyStrain: number;
  overshootPx: number;
  shouldContinue: boolean;
  settled: boolean;
  pausedAtPress: boolean;
}

const TAP_FLIGHT_BOOST_MS_DOCK = 155;
const TAP_FLIGHT_BOOST_MS_CONTROL = 135;
/** 移动端底栏透镜落位融合弹簧（临界阻尼 ζ ≈ 1.0，对齐上游 TAB_BAR.fade 0.4s，零欠阻尼过冲断崖）。 */
const DOCK_LIFT_SETTLE_SPRING: Readonly<SpringConfig> = {
  stiffness: 250,
  damping: 31.7,
};
/** 普通分段透镜落位融合弹簧（临界阻尼 ζ ≈ 1.0，单调平滑退火至静息丸，零反跳重闪）。 */
const CONTROL_LIFT_SETTLE_SPRING: Readonly<SpringConfig> = {
  stiffness: 290,
  damping: 34.1,
};

export function createInitialSegmentPhysicsState(): SegmentPhysicsState {
  return {
    axisX: createElasticWrapAxisState(0, 1),
    axisY: createElasticWrapAxisState(0, 1),
    springLift: { value: 0, velocity: 0 },
    springJelly: { value: 0, velocity: 0 },
    springOvershoot: { value: 0, velocity: 0 },
    targetX: 0,
    targetY: 0,
    targetW: 1,
    targetH: 1,
    targetLift: 0,
    targetOvershoot: 0,
    prevMainVel: 0,
    wasOvershooting: false,
    tapFlightActive: false,
  };
}

export function resetTransientPhysics(state: SegmentPhysicsState): void {
  state.springLift = { value: 0, velocity: 0 };
  state.springJelly = { value: 0, velocity: 0 };
  state.springOvershoot = { value: 0, velocity: 0 };
  state.targetLift = 0;
  state.targetOvershoot = 0;
  state.prevMainVel = 0;
  state.wasOvershooting = false;
  state.tapFlightActive = false;
}

/** 推进单帧分段控件弹簧物理、浮起清透进度与流变回弹，返回可直接驱动视觉层的几何与收敛判定。 */
export function stepSegmentPhysicsFrame(
  state: SegmentPhysicsState,
  ctx: SegmentStepContext,
): SegmentStepOutput {
  const { dt, elapsedMs, isDragging, isPressed, isLiquidMode, reducedTransparency, motionSpec } =
    ctx;
  const targetEndX = state.targetX + Math.max(1, state.targetW);
  const targetEndY = state.targetY + Math.max(1, state.targetH);
  const isInstant = motionSpec.indicatorStrategy === 'instant';
  const isSmooth = motionSpec.indicatorStrategy === 'smooth-spring';

  if (isDragging) {
    state.axisX = {
      start: stepSpring1D(state.axisX.start, state.targetX, dt, LIQUID_DRAG_SPRING),
      end: stepSpring1D(state.axisX.end, targetEndX, dt, LIQUID_DRAG_SPRING),
    };
    state.axisY = {
      start: stepSpring1D(state.axisY.start, state.targetY, dt, LIQUID_DRAG_SPRING),
      end: stepSpring1D(state.axisY.end, targetEndY, dt, LIQUID_DRAG_SPRING),
    };
  } else if (isInstant) {
    state.axisX = createElasticWrapAxisState(state.targetX, targetEndX);
    state.axisY = createElasticWrapAxisState(state.targetY, targetEndY);
  } else {
    const wrapCfg = {
      leading: motionSpec.leadingEdgeSpring,
      trailing: motionSpec.trailingEdgeSpring,
    };
    state.axisX = stepElasticWrapAxis(state.axisX, state.targetX, targetEndX, dt, wrapCfg);
    state.axisY = stepElasticWrapAxis(state.axisY, state.targetY, targetEndY, dt, wrapCfg);
  }

  const curX = state.axisX.start.value;
  const curY = state.axisY.start.value;
  const curW = Math.max(1, state.axisX.end.value - state.axisX.start.value);
  const curH = Math.max(1, state.axisY.end.value - state.axisY.start.value);
  const velX = (state.axisX.start.velocity + state.axisX.end.velocity) * 0.5;
  const velY = (state.axisY.start.velocity + state.axisY.end.velocity) * 0.5;

  const desiredOvershoot = isDragging && isLiquidMode && !isInstant ? state.targetOvershoot : 0;
  state.springOvershoot = stepSpring1D(
    state.springOvershoot,
    desiredOvershoot,
    dt,
    LIQUID_TRACK_RUBBER_SPRING,
  );

  const mainVel = ctx.orientation === 'horizontal' ? velX : velY;
  const isOvershootingNow = Math.abs(state.targetOvershoot) > 0.5;
  const boundaryImpact = isOvershootingNow && !state.wasOvershooting;
  state.wasOvershooting = isOvershootingNow;

  const disableOptics = !isLiquidMode || isInstant || reducedTransparency;
  if (disableOptics || isSmooth) {
    state.springJelly = { value: 0, velocity: 0 };
  } else {
    const impactImpulse = ctx.computeImpact(
      state.prevMainVel,
      mainVel,
      dt,
      ctx.glassMode,
      isInstant,
      boundaryImpact,
    );
    if (impactImpulse !== 0) {
      state.springJelly = {
        value: state.springJelly.value,
        velocity: Math.max(-9.5, Math.min(9.5, state.springJelly.velocity + impactImpulse)),
      };
    }
    const targetJelly = computeJellyTargetStrain(
      mainVel,
      ctx.orientation,
      ctx.glassMode,
      ctx.variant,
      isInstant,
    );
    state.springJelly = stepJellySpring1D(state.springJelly, targetJelly, dt, LIQUID_JELLY_SPRING);
  }
  state.prevMainVel = mainVel;

  const remX = Math.max(
    Math.abs(state.targetX - state.axisX.start.value),
    Math.abs(targetEndX - state.axisX.end.value),
  );
  const remY = Math.max(
    Math.abs(state.targetY - state.axisY.start.value),
    Math.abs(targetEndY - state.axisY.end.value),
  );
  const remainingDist = Math.hypot(remX, remY);
  const optionSpan = Math.max(24, ctx.orientation === 'horizontal' ? state.targetW : state.targetH);
  // 遵循上游 GlassLens 6% 落位窗口：接近目标 6% 跨度后立即启动平滑落位退火，消除尾段突兀感
  const settleThresholdPx = Math.max(2.5, optionSpan * LENS_OPTICS.settleThresholdRatio);
  const tapBoostWindowMs =
    ctx.variant === 'dock' ? TAP_FLIGHT_BOOST_MS_DOCK : TAP_FLIGHT_BOOST_MS_CONTROL;
  const inTapBoostWindow = state.tapFlightActive && elapsedMs < tapBoostWindowMs;

  if (
    state.tapFlightActive &&
    !inTapBoostWindow &&
    remainingDist <= settleThresholdPx &&
    Math.abs(mainVel) <= 95
  ) {
    state.tapFlightActive = false;
    if (!disableOptics && !isSmooth) {
      const landingImpulse = ctx.variant === 'dock' ? -1.6 : -0.8;
      state.springJelly = {
        value: state.springJelly.value,
        velocity: Math.max(-9.5, Math.min(9.5, state.springJelly.velocity + landingImpulse)),
      };
    }
  }

  const desiredLift = disableOptics
    ? 0
    : isDragging || isPressed
      ? 100
      : inTapBoostWindow || remainingDist > settleThresholdPx || Math.abs(mainVel) > 85
        ? 100
        : 0;
  state.targetLift = desiredLift;
  const liftSpring =
    desiredLift === 0
      ? ctx.variant === 'dock'
        ? DOCK_LIFT_SETTLE_SPRING
        : CONTROL_LIFT_SETTLE_SPRING
      : LIQUID_LIFT_SPRING;
  state.springLift = stepSpring1D(state.springLift, state.targetLift, dt, liftSpring);

  const geometrySettled =
    isElasticWrapAxisSettled(state.axisX, state.targetX, targetEndX) &&
    isElasticWrapAxisSettled(state.axisY, state.targetY, targetEndY) &&
    isSpringSettled(state.springOvershoot.value, desiredOvershoot, state.springOvershoot.velocity);
  const jellySettled = isJellySpringSettled(state.springJelly.value, 0, state.springJelly.velocity);
  const liftAtTarget = isSpringSettled(
    state.springLift.value,
    state.targetLift,
    state.springLift.velocity,
  );

  const pausedAtPress = isPressed && !isDragging && geometrySettled && jellySettled && liftAtTarget;
  const settled =
    !isDragging &&
    !isPressed &&
    geometrySettled &&
    jellySettled &&
    isSpringSettled(state.springLift.value, 0, state.springLift.velocity);

  return {
    curX,
    curY,
    curW,
    curH,
    velX,
    velY,
    mainVel,
    remainingDist,
    liftRatio: state.springLift.value / 100,
    jellyStrain: state.springJelly.value,
    overshootPx: state.springOvershoot.value,
    shouldContinue: !pausedAtPress && !settled,
    settled,
    pausedAtPress,
  };
}

export interface ComputedLensBox {
  centerX: number;
  centerY: number;
  halfW: number;
  halfH: number;
  scaleX: number;
  scaleY: number;
  envelope: HandoffEnvelope;
}

function smoothstepHandoff(edge0: number, edge1: number, x: number): number {
  const t = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

/** 计算最终渲染透镜矩形：支持外部橡胶拉伸（阶段 2 `MobileBottomDock`）与可选轨道内界钳位。 */
export function resolveRenderedLensBox(params: {
  x: number;
  y: number;
  w: number;
  h: number;
  scaleX: number;
  scaleY: number;
  liftRatio: number;
  jellyEnergy: number;
  trackW: number;
  trackH: number;
  caps?: LensMotionCaps;
  externalStretch?: ExternalLensStretch;
}): ComputedLensBox {
  // 落位尾段进入交叉融合前平滑收敛至 1:1 静息尺寸，消除 WebGL2 与底层 CSS 胶囊双边重影。
  const scalePhase = smoothstepHandoff(0.2, 0.72, params.liftRatio);
  const extSx = 1 + ((params.externalStretch?.sx ?? 1) - 1) * scalePhase;
  const extSy = 1 + ((params.externalStretch?.sy ?? 1) - 1) * scalePhase;
  const baseScaleX = 1 + (params.scaleX - 1) * scalePhase;
  const baseScaleY = 1 + (params.scaleY - 1) * scalePhase;
  const effScaleX = baseScaleX * extSx;
  const effScaleY = baseScaleY * extSy;

  let halfW = params.w * 0.5 * effScaleX;
  let halfH = params.h * 0.5 * effScaleY;
  let centerX = params.x + params.w * 0.5 + (params.externalStretch?.tx ?? 0) * scalePhase;
  let centerY = params.y + params.h * 0.5 + (params.externalStretch?.ty ?? 0) * scalePhase;

  if (params.caps?.clampToTrackBounds && params.trackW > 0 && params.trackH > 0) {
    halfW = Math.min(halfW, params.trackW * 0.5);
    halfH = Math.min(halfH, params.trackH * 0.5);
    centerX = Math.max(halfW, Math.min(params.trackW - halfW, centerX));
    centerY = Math.max(halfH, Math.min(params.trackH - halfH, centerY));
  }

  const finalScaleX =
    params.w > 0 ? Math.round(((halfW * 2) / params.w) * 10000) / 10000 : effScaleX;
  const finalScaleY =
    params.h > 0 ? Math.round(((halfH * 2) / params.h) * 10000) / 10000 : effScaleY;
  const envelope = computeHandoffEnvelope(
    params.liftRatio,
    params.jellyEnergy,
    params.caps?.restSync !== false,
  );
  return {
    centerX,
    centerY,
    halfW,
    halfH,
    scaleX: finalScaleX,
    scaleY: finalScaleY,
    envelope,
  };
}

/** 轻点跨项切换时从当前浮起值平滑注入速度（禁止硬跳初值，保证起飞零突兀）。 */
export function applyTapFlightKick(
  state: SegmentPhysicsState,
  options: {
    variant: DropletMotionProfile;
    isSmooth: boolean;
    wasRunning: boolean;
  },
): void {
  const isDock = options.variant === 'dock';
  const alreadyLifted = state.springLift.value >= 70;
  const wasFlying = state.tapFlightActive || options.wasRunning;
  state.tapFlightActive = true;
  state.springLift = {
    value: Math.max(state.springLift.value, 0),
    velocity: alreadyLifted
      ? Math.max(state.springLift.velocity, 0)
      : Math.max(state.springLift.velocity, isDock ? 780 : options.isSmooth ? 360 : 500),
  };
  if (!options.isSmooth) {
    const jellyKick = wasFlying ? (isDock ? 0.9 : 0.6) : isDock ? 2.4 : 1.4;
    state.springJelly = {
      value: state.springJelly.value,
      velocity: Math.max(-9.5, Math.min(9.5, state.springJelly.velocity + jellyKick)),
    };
  }
}

export function renderLensOverlayOrSettle(params: {
  hasLiquidOptics: boolean;
  hasActiveSelection: boolean;
  droplet: {
    renderFrame: (frame: DropletCanvasFrame) => OpticalEngineKind;
    hideAndSettle: () => void;
  } | null;
  x: number;
  y: number;
  w: number;
  h: number;
  restH: number;
  scaleX: number;
  scaleY: number;
  liftRatio: number;
  motionEnergy: number;
  jellyEnergy: number;
  velX: number;
  velY: number;
  trackW: number;
  trackH: number;
  caps?: LensMotionCaps;
  externalStretch?: ExternalLensStretch;
  skipSettleHide: boolean;
}): { glDropletAlpha: number; thumbDomOpacity: number; box: ComputedLensBox | null } {
  if (
    !params.hasLiquidOptics ||
    !params.hasActiveSelection ||
    !params.droplet ||
    params.w <= 0 ||
    params.h <= 0
  ) {
    if (!params.skipSettleHide) params.droplet?.hideAndSettle();
    return { glDropletAlpha: 0, thumbDomOpacity: 1, box: null };
  }
  const box = resolveRenderedLensBox({
    x: params.x,
    y: params.y,
    w: params.w,
    h: params.h,
    scaleX: params.scaleX,
    scaleY: params.scaleY,
    liftRatio: params.liftRatio,
    jellyEnergy: params.jellyEnergy,
    trackW: params.trackW,
    trackH: params.trackH,
    caps: params.caps,
    externalStretch: params.externalStretch,
  });
  if (box.envelope.gpuAlpha <= 0.005) {
    if (!params.skipSettleHide) params.droplet.hideAndSettle();
    return { glDropletAlpha: 0, thumbDomOpacity: 1, box: null };
  }
  const renderedEngine = params.droplet.renderFrame({
    centerX: box.centerX,
    centerY: box.centerY,
    halfW: box.halfW,
    halfH: box.halfH,
    restH: params.restH > 0 ? params.restH : params.h,
    scaleX: box.scaleX,
    scaleY: box.scaleY,
    alpha: box.envelope.gpuAlpha,
    pressClear: box.envelope.pressClear,
    frost: box.envelope.frost,
    lift: Math.max(0, Math.min(1.15, params.liftRatio)),
    motionEnergy: params.motionEnergy,
    jellyEnergy: params.jellyEnergy,
    velocityNormX: Math.max(-1, Math.min(1, params.velX / 1450)),
    velocityNormY: Math.max(-1, Math.min(1, params.velY / 1450)),
    overlayShiftX: params.externalStretch?.overlayShiftX ?? 0,
    overlayShiftY: params.externalStretch?.overlayShiftY ?? 0,
  });
  const isGl = renderedEngine === 'webgl2';
  return {
    glDropletAlpha: isGl ? box.envelope.gpuAlpha : 0,
    thumbDomOpacity: isGl ? box.envelope.thumbOpacity : 1,
    box: isGl ? box : null,
  };
}

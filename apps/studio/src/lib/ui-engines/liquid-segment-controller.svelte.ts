import type { DropletTelemetrySnapshot } from '../../components/ui/LiquidGlassDropletCanvas.svelte';
import { scheduleBatchMeasure, scheduleRafBatchMeasure } from '../batch-measure';
import {
  type OpticalEngineKind,
  shouldPreferCssDropletEngine,
  smoothstep01,
} from '../liquid-glass-gl';
import {
  applyRubberBand,
  type computeDockRubberBandTransform,
  type computeJellyImpactImpulse,
  computeJellyTargetStrain,
  computeProximityLensBoost,
  type computeRheologyDropletScale,
  type createDualClockScheduler,
  createElasticWrapAxisState,
  type DropletMotionProfile,
  type ElasticWrapAxisState,
  IDENTITY_TRACK_RUBBER_TRANSFORM,
  isElasticWrapAxisSettled,
  isJellySpringSettled,
  isSpringSettled,
  LIQUID_DRAG_SPRING,
  LIQUID_JELLY_SPRING,
  LIQUID_LIFT_SPRING,
  LIQUID_TRACK_RUBBER_SPRING,
  MAX_NON_DRAG_ANIMATION_MS,
  projectInertiaPosition,
  resolveNearestEnabledIndex,
  stepElasticWrapAxis,
  stepJellySpring1D,
  stepSpring1D,
  type TrackRubberTransform,
} from '../spring-physics';
import { glassStore } from '../stores';
import { motionStore } from '../stores/motion.svelte';
import { surfaceMaterialRegistry } from '../visual/material-registry';

export interface SegmentItemLike<V extends string = string> {
  id: V;
  disabled?: boolean;
  title?: string;
}

export interface SegmentItemRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface DropletCanvasHandle {
  prepareForInteraction: () => OpticalEngineKind;
  renderFrame: (frame: {
    centerX: number;
    centerY: number;
    halfW: number;
    halfH: number;
    scaleX: number;
    scaleY: number;
    highlightRect: readonly [number, number, number, number] | null;
    highlightMix: number;
    alpha: number;
    lift: number;
    motionEnergy: number;
    jellyEnergy: number;
    velocityNormX: number;
    velocityNormY: number;
  }) => OpticalEngineKind;
  hideAndSettle: () => void;
  invalidateScene: () => void;
}

export interface SegmentPhysicsHooks {
  createDualClockScheduler: typeof createDualClockScheduler;
  computeRheologyDropletScale: typeof computeRheologyDropletScale;
  computeJellyImpactImpulse: typeof computeJellyImpactImpulse;
  computeDockRubberBandTransform: typeof computeDockRubberBandTransform;
}

export interface LiquidSegmentControllerConfig<T extends string> {
  getItems: () => ReadonlyArray<SegmentItemLike<T>>;
  getValue: () => T | null;
  getOrientation: () => 'horizontal' | 'vertical';
  getLayout: () => 'equal' | 'fit' | 'wrap';
  getVariant: () => DropletMotionProfile;
  getDraggable: () => boolean;
  getRefractContent: () => boolean;
  getDisabled: () => boolean;
  getTrackEl: () => HTMLDivElement | null;
  getThumbEl?: () => HTMLDivElement | null;
  getButtonEls: () => ReadonlyArray<HTMLButtonElement | null>;
  getDropletCanvas: () => DropletCanvasHandle | null;
  getViewActive?: () => boolean;
  onChange: (next: T) => void;
  onTrackDeform?: (transform: TrackRubberTransform) => void;
  physics: SegmentPhysicsHooks;
}

const DRAG_THRESHOLD_PX = 4;
const DRAG_AXIS_LOCK_RATIO = 1.35;
const CROSS_SCROLL_CANCEL_PX = 8;
const CROSS_SCROLL_CANCEL_RATIO = 1.2;
const TAP_FLIGHT_BOOST_MS_DOCK = 165;
const TAP_FLIGHT_BOOST_MS_CONTROL = 145;
const SUPPORTS_WEBGL2 =
  typeof window !== 'undefined' && typeof window.WebGL2RenderingContext !== 'undefined';

/**
 * 分段控件弹性包裹与液态光学状态机：
 * - 表面材质（`surfaceMaterialRegistry`）与交互动效（`motionStore`）完全正交解耦；
 * - 在 `off`、`frosted`、`liquid` 三种材质下统一运行双边缘弹性包裹、磁吸悬停与按压回弹；
 * - 仅在支持折射的 `liquid` 模式下叠加 3-DOF 果冻形变与 WebGL2 5 通道色散。
 */
export class LiquidSegmentController<T extends string> {
  hoveredId = $state<T | null>(null);
  hoverRect = $state<SegmentItemRect | null>(null);
  hoverBaseW = $state(0);
  hoverBaseH = $state(0);
  hoverVisible = $state(false);
  previewId = $state<T | null>(null);
  isDragging = $state(false);
  isAnimating = $state(false);
  isPressed = $state(false);
  keyboardFocusVisible = $state(false);
  reducedTransparency = $state(false);
  opticalEngine = $state<OpticalEngineKind>(
    SUPPORTS_WEBGL2 && !shouldPreferCssDropletEngine() ? 'webgl2' : 'css-fallback',
  );

  measuredReady = $state(false);
  trackW = $state(0);
  trackH = $state(0);
  /** 胶囊稳定布局尺寸（仅目标项切换时更新一次，动画帧零 width/height 重排）。 */
  thumbBaseW = $state(0);
  thumbBaseH = $state(0);
  thumbX = 0;
  thumbY = 0;
  thumbW = 0;
  thumbH = 0;
  thumbScaleX = 1;
  thumbScaleY = 1;
  motionEnergy = 0;
  flightEnergy = 0;
  glDropletAlpha = 0;
  lightShiftPct = 50;
  private isGlDropletVisible = $state(false);
  private fallbackFlightLive = $state(false);
  private fallbackVisualTick = $state(0);
  trackRubber = $state<TrackRubberTransform>({ ...IDENTITY_TRACK_RUBBER_TRANSFORM });

  private cachedMaterialSpec = surfaceMaterialRegistry.resolve(glassStore.mode);
  private cachedMotionSpec = motionStore.effectiveSpec;
  private cachedEffectiveOpticalEngine: OpticalEngineKind =
    SUPPORTS_WEBGL2 && !shouldPreferCssDropletEngine() ? 'webgl2' : 'css-fallback';

  materialSpec = $derived.by(() => {
    if (!this.isViewActiveNow()) return this.cachedMaterialSpec;
    const next = surfaceMaterialRegistry.resolve(glassStore.mode);
    this.cachedMaterialSpec = next;
    return next;
  });
  motionSpec = $derived.by(() => {
    if (!this.isViewActiveNow()) return this.cachedMotionSpec;
    const next = motionStore.effectiveSpec;
    this.cachedMotionSpec = next;
    return next;
  });
  isInstantMotion = $derived(this.motionSpec.indicatorStrategy === 'instant');
  isLiquidMode = $derived(this.materialSpec.supportsRefraction);
  activeIdx = $derived.by(() => {
    const val = this.cfg.getValue();
    if (val === null) return -1;
    return this.cfg.getItems().findIndex((entry) => entry.id === val);
  });
  hasActiveSelection = $derived(this.activeIdx >= 0);
  effectiveDraggable = $derived.by(
    () => this.cfg.getDraggable() && this.cfg.getLayout() !== 'wrap',
  );
  hasLiquidOptics = $derived.by(
    () =>
      this.isLiquidMode &&
      this.cfg.getRefractContent() &&
      !this.isInstantMotion &&
      !this.reducedTransparency &&
      this.measuredReady &&
      this.trackW > 0 &&
      this.trackH > 0,
  );
  isHoverSuppressed = $derived(
    this.isAnimating || this.isDragging || this.isPressed || this.isGlDropletVisible,
  );
  showHoverPill = $derived(this.hoverVisible && !this.isHoverSuppressed);
  effectiveOpticalEngine = $derived.by<OpticalEngineKind>(() => {
    if (!this.isViewActiveNow()) return this.cachedEffectiveOpticalEngine;
    const next: OpticalEngineKind =
      this.hasLiquidOptics && this.opticalEngine === 'webgl2' && !shouldPreferCssDropletEngine()
        ? 'webgl2'
        : 'css-fallback';
    this.cachedEffectiveOpticalEngine = next;
    return next;
  });
  hasTrackDeform = $derived(
    this.trackRubber.translateX !== 0 ||
      this.trackRubber.translateY !== 0 ||
      this.trackRubber.scaleX !== 1 ||
      this.trackRubber.scaleY !== 1,
  );
  isFallbackLensLive = $derived(
    this.hasLiquidOptics &&
      this.effectiveOpticalEngine === 'css-fallback' &&
      (this.isPressed || this.isDragging || (this.isAnimating && this.fallbackFlightLive)),
  );
  renderedItems = $derived.by(() => {
    const items = this.cfg.getItems();
    const value = this.cfg.getValue();
    const disabled = this.cfg.getDisabled();
    // WebGL2 / 磨砂 / 哑光与静息态提前短路，绝不读取逐帧几何状态，确保飞行期 0 次数组重分配与 {#each} diff
    if (!this.isFallbackLensLive) {
      return items.map((entry, idx) => ({
        entry,
        idx,
        isActive: value !== null && entry.id === value,
        isPreview: this.previewId === entry.id,
        isItemDisabled: disabled || Boolean(entry.disabled),
        itemLensScale: 1,
        itemLensBrightness: 1,
      }));
    }

    void this.fallbackVisualTick;
    const orientation = this.cfg.getOrientation();
    const variant = this.cfg.getVariant();
    const thumbCenter =
      orientation === 'horizontal'
        ? this.thumbX + this.thumbW * 0.5
        : this.thumbY + this.thumbH * 0.5;
    const thumbSpan = orientation === 'horizontal' ? this.thumbW : this.thumbH;
    const maxScaleDelta = variant === 'dock' ? 0.135 : 0.085;
    const activeEnergy = this.isDragging
      ? 1
      : this.isAnimating
        ? Math.max(0.28, this.flightEnergy)
        : this.isPressed
          ? 0.72
          : 0;

    return items.map((entry, idx) => {
      let itemLensScale = 1;
      let itemLensBrightness = 1;
      const rect = this.itemRects[idx];
      if (rect && rect.w > 0 && rect.h > 0) {
        const itemCenter =
          orientation === 'horizontal' ? rect.x + rect.w * 0.5 : rect.y + rect.h * 0.5;
        const boost = computeProximityLensBoost(
          itemCenter,
          thumbCenter,
          thumbSpan,
          activeEnergy,
          maxScaleDelta,
          0.12,
        );
        itemLensScale = boost.scale;
        itemLensBrightness = boost.brightness;
      }
      return {
        entry,
        idx,
        isActive: value !== null && entry.id === value,
        isPreview: this.previewId === entry.id,
        isItemDisabled: disabled || Boolean(entry.disabled),
        itemLensScale,
        itemLensBrightness,
      };
    });
  });

  private readonly cfg: LiquidSegmentControllerConfig<T>;
  private readonly scheduler: ReturnType<typeof createDualClockScheduler>;
  private itemRects: SegmentItemRect[] = [];
  private axisX: ElasticWrapAxisState = createElasticWrapAxisState(0, 1);
  private axisY: ElasticWrapAxisState = createElasticWrapAxisState(0, 1);
  private springLift = { value: 0, velocity: 0 };
  private springJelly = { value: 0, velocity: 0 };
  private springOvershoot = { value: 0, velocity: 0 };
  private targetX = 0;
  private targetY = 0;
  private targetW = 1;
  private targetH = 1;
  private targetLift = 0;
  private targetOvershoot = 0;
  private prevMainVel = 0;
  private wasOvershooting = false;
  private lastRubberKey = '0,0,1,1,50% 50%';
  private initializedSnap = false;
  private geometryDirty = true;
  private needsSyncOnVisible = false;
  private lastGeometrySig = '';
  private cancelPendingMeasure: (() => void) | null = null;
  private destroyed = false;
  private dragCommitToken = 0;
  private dragStartValue: T | null = null;
  private externalValueChangedDuringDrag = false;
  private cachedDragTrackBox: DOMRect | null = null;
  private lastSyncedThumbEl: HTMLDivElement | null = null;
  private lastThumbTransform = '';
  private lastThumbOpacity = '';
  private lastFallbackLightX = '';
  private lastFallbackMotion = '';
  private lastTrackDataset = {
    opticalEngine: '',
    glActive: '',
    dropletAlpha: '',
    dropletScaleX: '',
    dropletScaleY: '',
    dispersionGain: '',
    jellyEnergy: '',
  };

  private pointerArmed = false;
  private activePointerId: number | null = null;
  private pointerStartX = 0;
  private pointerStartY = 0;
  private dragGrabOffset = 0;
  private lastPointerCoord = 0;
  private lastPointerTs = 0;
  private pointerVelocity = 0;
  private suppressNextClick = false;
  private suppressClickUntilMs = 0;
  private tapFlightActive = false;

  constructor(cfg: LiquidSegmentControllerConfig<T>) {
    this.cfg = cfg;
    this.scheduler = cfg.physics.createDualClockScheduler({
      onStep: (dt, _source, elapsedMs) => this.stepFrame(dt, elapsedMs),
    });
  }

  private currentGeometrySignature(): string {
    return `${this.cfg.getItems().length}|${this.cfg.getOrientation()}|${this.cfg.getLayout()}`;
  }

  private activeItemIndex(): number {
    return Math.max(this.activeIdx, 0);
  }

  private resolveHighlightRect(): readonly [number, number, number, number] | null {
    const targetId = this.previewId ?? this.cfg.getValue();
    if (targetId === null) return null;
    const idx = this.cfg.getItems().findIndex((entry) => entry.id === targetId);
    const rect = idx >= 0 ? this.itemRects[idx] : undefined;
    if (!rect || rect.w <= 0 || rect.h <= 0) return null;
    return [rect.x, rect.y, rect.w, rect.h];
  }

  private syncTrackDeform(overshootPx: number): void {
    const next = this.cfg.physics.computeDockRubberBandTransform(
      overshootPx,
      this.cfg.getOrientation(),
      glassStore.mode,
      this.isInstantMotion,
    );
    const key = `${next.translateX},${next.translateY},${next.scaleX},${next.scaleY},${next.origin}`;
    if (key === this.lastRubberKey) return;
    this.lastRubberKey = key;
    this.trackRubber = next;
    this.cfg.onTrackDeform?.(next);
  }

  private stepFrame(dt: number, elapsedMs: number): boolean {
    if (!this.isDragging && !this.isPressed && elapsedMs >= MAX_NON_DRAG_ANIMATION_MS) {
      this.settleImmediately();
      return false;
    }

    const spec = this.motionSpec;
    const targetEndX = this.targetX + Math.max(1, this.targetW);
    const targetEndY = this.targetY + Math.max(1, this.targetH);

    if (this.isDragging) {
      this.axisX = {
        start: stepSpring1D(this.axisX.start, this.targetX, dt, LIQUID_DRAG_SPRING),
        end: stepSpring1D(this.axisX.end, targetEndX, dt, LIQUID_DRAG_SPRING),
      };
      this.axisY = {
        start: stepSpring1D(this.axisY.start, this.targetY, dt, LIQUID_DRAG_SPRING),
        end: stepSpring1D(this.axisY.end, targetEndY, dt, LIQUID_DRAG_SPRING),
      };
    } else if (spec.indicatorStrategy === 'instant') {
      this.axisX = createElasticWrapAxisState(this.targetX, targetEndX);
      this.axisY = createElasticWrapAxisState(this.targetY, targetEndY);
    } else {
      const wrapCfg = {
        leading: spec.leadingEdgeSpring,
        trailing: spec.trailingEdgeSpring,
      };
      this.axisX = stepElasticWrapAxis(this.axisX, this.targetX, targetEndX, dt, wrapCfg);
      this.axisY = stepElasticWrapAxis(this.axisY, this.targetY, targetEndY, dt, wrapCfg);
    }

    const curX = this.axisX.start.value;
    const curY = this.axisY.start.value;
    const curW = Math.max(1, this.axisX.end.value - this.axisX.start.value);
    const curH = Math.max(1, this.axisY.end.value - this.axisY.start.value);
    const velX = (this.axisX.start.velocity + this.axisX.end.velocity) * 0.5;
    const velY = (this.axisY.start.velocity + this.axisY.end.velocity) * 0.5;

    const desiredOvershoot =
      this.isDragging && this.isLiquidMode && !this.isInstantMotion ? this.targetOvershoot : 0;
    this.springOvershoot = stepSpring1D(
      this.springOvershoot,
      desiredOvershoot,
      dt,
      LIQUID_TRACK_RUBBER_SPRING,
    );
    this.syncTrackDeform(this.springOvershoot.value);

    const orientation = this.cfg.getOrientation();
    const mainVel = orientation === 'horizontal' ? velX : velY;
    const isOvershootingNow = Math.abs(this.targetOvershoot) > 0.5;
    const boundaryImpact = isOvershootingNow && !this.wasOvershooting;
    this.wasOvershooting = isOvershootingNow;

    const disableOptics = !this.isLiquidMode || this.isInstantMotion || this.reducedTransparency;
    if (disableOptics) {
      this.springJelly = { value: 0, velocity: 0 };
    } else {
      const impactImpulse = this.cfg.physics.computeJellyImpactImpulse(
        this.prevMainVel,
        mainVel,
        dt,
        glassStore.mode,
        this.isInstantMotion,
        boundaryImpact,
      );
      if (impactImpulse !== 0) {
        this.springJelly = {
          value: this.springJelly.value,
          velocity: Math.max(-9.5, Math.min(9.5, this.springJelly.velocity + impactImpulse)),
        };
      }
      const targetJelly = computeJellyTargetStrain(
        mainVel,
        orientation,
        glassStore.mode,
        this.cfg.getVariant(),
        this.isInstantMotion,
      );
      this.springJelly = stepJellySpring1D(this.springJelly, targetJelly, dt, LIQUID_JELLY_SPRING);
    }
    this.prevMainVel = mainVel;

    const remX = Math.max(
      Math.abs(this.targetX - this.axisX.start.value),
      Math.abs(targetEndX - this.axisX.end.value),
    );
    const remY = Math.max(
      Math.abs(this.targetY - this.axisY.start.value),
      Math.abs(targetEndY - this.axisY.end.value),
    );
    const remainingDist = Math.hypot(remX, remY);
    const tapBoostWindowMs =
      this.cfg.getVariant() === 'dock' ? TAP_FLIGHT_BOOST_MS_DOCK : TAP_FLIGHT_BOOST_MS_CONTROL;
    const inTapBoostWindow = this.tapFlightActive && elapsedMs < tapBoostWindowMs;

    if (
      this.tapFlightActive &&
      !inTapBoostWindow &&
      remainingDist <= 4 &&
      Math.abs(mainVel) <= 90
    ) {
      this.tapFlightActive = false;
      if (!disableOptics) {
        const landingImpulse = this.cfg.getVariant() === 'dock' ? -2.2 : -1.5;
        this.springJelly = {
          value: this.springJelly.value,
          velocity: Math.max(-9.5, Math.min(9.5, this.springJelly.velocity + landingImpulse)),
        };
      }
    }

    const desiredLift = disableOptics
      ? 0
      : this.isDragging || this.isPressed
        ? 100
        : inTapBoostWindow || remainingDist > 2.5 || Math.abs(mainVel) > 65
          ? 100
          : 0;
    this.targetLift = desiredLift;
    this.springLift = stepSpring1D(this.springLift, this.targetLift, dt, LIQUID_LIFT_SPRING);

    this.applyThumbVisual(
      curX,
      curY,
      curW,
      curH,
      mainVel,
      remainingDist,
      this.springLift.value / 100,
      this.springJelly.value,
      velX,
      velY,
    );

    const geometrySettled =
      isElasticWrapAxisSettled(this.axisX, this.targetX, targetEndX) &&
      isElasticWrapAxisSettled(this.axisY, this.targetY, targetEndY) &&
      isSpringSettled(this.springOvershoot.value, desiredOvershoot, this.springOvershoot.velocity);
    const jellySettled = isJellySpringSettled(this.springJelly.value, 0, this.springJelly.velocity);

    if (
      this.isPressed &&
      !this.isDragging &&
      geometrySettled &&
      jellySettled &&
      isSpringSettled(this.springLift.value, this.targetLift, this.springLift.velocity)
    ) {
      this.isAnimating = false;
      return false;
    }

    const settled =
      !this.isDragging &&
      !this.isPressed &&
      geometrySettled &&
      jellySettled &&
      isSpringSettled(this.springLift.value, 0, this.springLift.velocity);

    if (settled) {
      this.settleImmediately();
      return false;
    }
    return true;
  }

  private isViewActiveNow(): boolean {
    return this.cfg.getViewActive ? this.cfg.getViewActive() : true;
  }

  private setStableBaseSize(w: number, h: number): void {
    const safeW = Math.max(1, w);
    const safeH = Math.max(1, h);
    if (this.thumbBaseW !== safeW) this.thumbBaseW = safeW;
    if (this.thumbBaseH !== safeH) this.thumbBaseH = safeH;
  }

  /**
   * 将当前弹簧位置、弹性包裹跨度与果冻形变纯通过 GPU `transform` 写入 `.lg-seg-thumb`，
   * 全动画周期零 `width`/`height` 布局属性写入。
   */
  syncThumbDom(): void {
    const thumbEl = this.cfg.getThumbEl?.();
    if (!thumbEl) return;
    if (thumbEl !== this.lastSyncedThumbEl) {
      this.lastSyncedThumbEl = thumbEl;
      this.lastThumbTransform = '';
      this.lastThumbOpacity = '';
      this.lastFallbackLightX = '';
      this.lastFallbackMotion = '';
    }
    const baseW = this.thumbBaseW > 0 ? this.thumbBaseW : Math.max(1, this.thumbW);
    const baseH = this.thumbBaseH > 0 ? this.thumbBaseH : Math.max(1, this.thumbH);
    const visW = this.thumbW * this.thumbScaleX;
    const visH = this.thumbH * this.thumbScaleY;
    const visX = this.thumbX + (this.thumbW - visW) * 0.5;
    const visY = this.thumbY + (this.thumbH - visH) * 0.5;
    const effScaleX = baseW > 0 ? visW / baseW : 1;
    const effScaleY = baseH > 0 ? visH / baseH : 1;

    const nextTransform =
      Math.abs(effScaleX - 1) < 0.0005 && Math.abs(effScaleY - 1) < 0.0005
        ? `translate3d(${visX.toFixed(2)}px, ${visY.toFixed(2)}px, 0)`
        : `translate3d(${visX.toFixed(2)}px, ${visY.toFixed(2)}px, 0) scale(${effScaleX.toFixed(4)}, ${effScaleY.toFixed(4)})`;
    if (nextTransform !== this.lastThumbTransform) {
      this.lastThumbTransform = nextTransform;
      thumbEl.style.transform = nextTransform;
    }

    const nextOpacity =
      this.glDropletAlpha > 0.001 ? Math.max(0, 1 - this.glDropletAlpha).toFixed(3) : '';
    if (nextOpacity !== this.lastThumbOpacity) {
      this.lastThumbOpacity = nextOpacity;
      thumbEl.style.opacity = nextOpacity;
    }

    if (this.isFallbackLensLive) {
      const nextLight = `${this.lightShiftPct.toFixed(1)}%`;
      if (nextLight !== this.lastFallbackLightX) {
        this.lastFallbackLightX = nextLight;
        thumbEl.style.setProperty('--lg-seg-light-x', nextLight);
      }
      const nextMotion = this.motionEnergy.toFixed(3);
      if (nextMotion !== this.lastFallbackMotion) {
        this.lastFallbackMotion = nextMotion;
        thumbEl.style.setProperty('--lg-seg-motion', nextMotion);
      }
    }
  }

  private settleImmediately(): void {
    this.axisX = createElasticWrapAxisState(this.targetX, this.targetX + Math.max(1, this.targetW));
    this.axisY = createElasticWrapAxisState(this.targetY, this.targetY + Math.max(1, this.targetH));
    this.setStableBaseSize(this.targetW, this.targetH);
    this.springLift = { value: 0, velocity: 0 };
    this.springJelly = { value: 0, velocity: 0 };
    this.springOvershoot = { value: 0, velocity: 0 };
    this.targetLift = 0;
    this.targetOvershoot = 0;
    this.prevMainVel = 0;
    this.wasOvershooting = false;
    this.tapFlightActive = false;
    this.isAnimating = false;
    this.flightEnergy = 0;
    this.fallbackFlightLive = false;
    this.glDropletAlpha = 0;
    this.isGlDropletVisible = false;
    this.syncTrackDeform(0);
    this.applyThumbVisual(
      this.targetX,
      this.targetY,
      this.targetW,
      this.targetH,
      0,
      0,
      0,
      0,
      0,
      0,
      true,
    );
    this.cfg.getDropletCanvas()?.hideAndSettle();
  }

  private applyThumbVisual(
    x: number,
    y: number,
    w: number,
    h: number,
    velocityMain: number,
    remainingDist = 0,
    liftRatio = 0,
    jellyStrain = 0,
    velX = 0,
    velY = 0,
    skipSettleHide = false,
  ): void {
    this.thumbX = x;
    this.thumbY = y;
    this.thumbW = w;
    this.thumbH = h;

    const rheology = this.cfg.physics.computeRheologyDropletScale(
      liftRatio,
      velocityMain,
      jellyStrain,
      this.cfg.getOrientation(),
      glassStore.mode,
      this.cfg.getVariant(),
      this.isInstantMotion || this.reducedTransparency,
    );

    if (
      !this.isLiquidMode &&
      this.isPressed &&
      !this.isDragging &&
      !this.isAnimating &&
      this.motionSpec.enablePressCompress
    ) {
      this.thumbScaleX = 0.985;
      this.thumbScaleY = 0.985;
    } else {
      this.thumbScaleX = rheology.scaleX;
      this.thumbScaleY = rheology.scaleY;
    }

    const distEnergy = remainingDist > 0.5 ? Math.min(1, remainingDist / 40) : 0;
    this.motionEnergy = this.isDragging
      ? Math.max(rheology.opticalEnergy, 0.85)
      : Math.max(rheology.opticalEnergy, distEnergy);
    this.flightEnergy = this.isDragging
      ? 1
      : this.isAnimating
        ? Math.max(rheology.opticalEnergy, distEnergy)
        : this.isPressed
          ? Math.max(0.75, rheology.opticalEnergy)
          : 0;
    const nextFallbackLive =
      this.effectiveOpticalEngine === 'css-fallback' && this.flightEnergy > 0.12;
    if (this.fallbackFlightLive !== nextFallbackLive) {
      this.fallbackFlightLive = nextFallbackLive;
    }
    const dirShift = Math.max(-28, Math.min(28, (velocityMain / 1050) * 28));
    this.lightShiftPct = 50 + dirShift;

    const droplet = this.cfg.getDropletCanvas();
    if (this.hasLiquidOptics && this.hasActiveSelection && droplet && w > 0 && h > 0) {
      const activeDrive = Math.max(Math.max(0, liftRatio), rheology.jellyEnergy * 0.6);
      // 拓宽落位淡出曲线至 [0.0, 0.30]，与片元着色器 settleEnv 退火包络连续咬合，彻底消除落位跳变；
      // 透明度低于 1%（< 2.5/255，视觉已完全透明）时提前归零收尾，省去尾帧无效 WebGL2 绘制与 blit。
      const alpha = smoothstep01(0.0, 0.3, activeDrive);
      if (alpha > 0.01) {
        const renderedEngine = droplet.renderFrame({
          centerX: x + w * 0.5,
          centerY: y + h * 0.5,
          halfW: w * 0.5 * rheology.scaleX,
          halfH: h * 0.5 * rheology.scaleY,
          scaleX: rheology.scaleX,
          scaleY: rheology.scaleY,
          highlightRect: this.resolveHighlightRect(),
          highlightMix: 1,
          alpha,
          lift: Math.max(0, Math.min(1.15, liftRatio)),
          motionEnergy: this.motionEnergy,
          jellyEnergy: rheology.jellyEnergy,
          velocityNormX: Math.max(-1, Math.min(1, velX / 1450)),
          velocityNormY: Math.max(-1, Math.min(1, velY / 1450)),
        });
        this.glDropletAlpha = renderedEngine === 'webgl2' ? alpha : 0;
      } else {
        this.glDropletAlpha = 0;
        if (!skipSettleHide) {
          droplet.hideAndSettle();
        }
      }
    } else {
      this.glDropletAlpha = 0;
      if (!skipSettleHide) {
        droplet?.hideAndSettle();
      }
    }

    const nextGlVisible = this.glDropletAlpha > 0.001;
    if (this.isGlDropletVisible !== nextGlVisible) {
      this.isGlDropletVisible = nextGlVisible;
    }

    this.syncThumbDom();

    if (this.isFallbackLensLive) {
      this.fallbackVisualTick += 1;
    }
  }

  stopAnimation(): void {
    this.scheduler.stop();
    this.springLift = { value: 0, velocity: 0 };
    this.springJelly = { value: 0, velocity: 0 };
    this.springOvershoot = { value: 0, velocity: 0 };
    this.targetLift = 0;
    this.targetOvershoot = 0;
    this.prevMainVel = 0;
    this.wasOvershooting = false;
    this.tapFlightActive = false;
    this.isAnimating = false;
    this.flightEnergy = 0;
    this.fallbackFlightLive = false;
    this.glDropletAlpha = 0;
    this.isGlDropletVisible = false;
    this.cachedDragTrackBox = null;
    this.syncTrackDeform(0);
    this.cfg.getDropletCanvas()?.hideAndSettle();
  }

  private snapToRect(rect: SegmentItemRect): void {
    this.stopAnimation();
    this.axisX = createElasticWrapAxisState(rect.x, rect.x + rect.w);
    this.axisY = createElasticWrapAxisState(rect.y, rect.y + rect.h);
    this.targetX = rect.x;
    this.targetY = rect.y;
    this.targetW = rect.w;
    this.targetH = rect.h;
    this.setStableBaseSize(rect.w, rect.h);
    this.applyThumbVisual(rect.x, rect.y, rect.w, rect.h, 0, 0, 0, 0, 0, 0, true);
  }

  private readRectsSnapshot(): {
    trackW: number;
    trackH: number;
    rects: SegmentItemRect[];
    sig: string;
  } | null {
    const trackEl = this.cfg.getTrackEl();
    if (!trackEl) return null;
    const trackBox = trackEl.getBoundingClientRect();
    if (trackBox.width <= 0 || trackBox.height <= 0) return null;

    const items = this.cfg.getItems();
    const buttonEls = this.cfg.getButtonEls();
    const nextRects: SegmentItemRect[] = [];
    for (let i = 0; i < items.length; i += 1) {
      const btn = buttonEls[i];
      if (!btn) {
        nextRects.push({ x: 0, y: 0, w: 0, h: 0 });
        continue;
      }
      const box = btn.getBoundingClientRect();
      const rawScale = Number(btn.dataset.lensScale || '1');
      const appliedScale = Number.isFinite(rawScale) && rawScale > 0.5 ? rawScale : 1;
      const unscaledW = box.width / appliedScale;
      const unscaledH = box.height / appliedScale;
      nextRects.push({
        x: box.left - trackBox.left + (box.width - unscaledW) * 0.5,
        y: box.top - trackBox.top + (box.height - unscaledH) * 0.5,
        w: unscaledW,
        h: unscaledH,
      });
    }
    return {
      trackW: trackBox.width,
      trackH: trackBox.height,
      rects: nextRects,
      sig: this.currentGeometrySignature(),
    };
  }

  private applyRectsSnapshot(
    snap: { trackW: number; trackH: number; rects: SegmentItemRect[]; sig: string },
    snapToActiveIfIdle = false,
  ): boolean {
    this.trackW = snap.trackW;
    this.trackH = snap.trackH;
    this.itemRects = snap.rects;
    this.geometryDirty = false;
    this.lastGeometrySig = snap.sig;

    const activeRect = this.itemRects[this.activeItemIndex()];
    if (!activeRect || activeRect.w <= 0 || activeRect.h <= 0) return false;

    this.measuredReady = true;
    if (!this.initializedSnap || this.motionSpec.indicatorStrategy === 'instant') {
      this.initializedSnap = true;
      this.snapToRect(activeRect);
    } else if (snapToActiveIfIdle && !this.isDragging) {
      this.targetX = activeRect.x;
      this.targetY = activeRect.y;
      this.targetW = activeRect.w;
      this.targetH = activeRect.h;
      if (!this.scheduler.isRunning()) {
        this.snapToRect(activeRect);
      }
    }
    return true;
  }

  private measureRectsNow(snapToActiveIfIdle = false): boolean {
    const snap = this.readRectsSnapshot();
    if (!snap) return false;
    return this.applyRectsSnapshot(snap, snapToActiveIfIdle);
  }

  scheduleBatchedMeasure(
    snapToActiveIfIdle: boolean,
    afterMeasure?: () => void,
    deferToRaf = false,
  ): void {
    this.cancelPendingMeasure?.();
    const schedulerFn = deferToRaf ? scheduleRafBatchMeasure : scheduleBatchMeasure;
    this.cancelPendingMeasure = schedulerFn(
      () => this.readRectsSnapshot(),
      (snap) => {
        this.cancelPendingMeasure = null;
        if (snap) {
          this.applyRectsSnapshot(snap, snapToActiveIfIdle);
        }
        afterMeasure?.();
      },
    );
  }

  private startSpringAnimation(): void {
    if (typeof window === 'undefined') return;
    if (this.motionSpec.indicatorStrategy === 'instant') {
      this.snapToRect({
        x: this.targetX,
        y: this.targetY,
        w: this.targetW,
        h: this.targetH,
      });
      return;
    }
    if (this.hasLiquidOptics) {
      this.cfg.getDropletCanvas()?.prepareForInteraction();
    }
    const travelDist = Math.hypot(
      this.targetX - this.axisX.start.value,
      this.targetY - this.axisY.start.value,
    );
    this.isAnimating = true;
    if (travelDist > 1) {
      this.flightEnergy = Math.max(this.flightEnergy, Math.min(1, travelDist / 32));
      this.motionEnergy = Math.max(this.motionEnergy, this.flightEnergy);
    }
    if (this.scheduler.isRunning()) {
      this.scheduler.resetClockOrigin();
    } else {
      this.scheduler.start();
    }
  }

  animateToIndex(index: number): void {
    const rect = this.itemRects[index];
    if (!rect || rect.w <= 0 || rect.h <= 0) return;
    this.targetX = rect.x;
    this.targetY = rect.y;
    this.targetW = rect.w;
    this.targetH = rect.h;
    this.setStableBaseSize(rect.w, rect.h);
    this.previewId = null;
    this.hoverVisible = false;
    if (!this.initializedSnap || this.motionSpec.indicatorStrategy === 'instant') {
      this.initializedSnap = true;
      this.snapToRect(rect);
      return;
    }
    const targetEndX = rect.x + rect.w;
    const targetEndY = rect.y + rect.h;
    const dist =
      Math.abs(rect.x - this.axisX.start.value) +
      Math.abs(targetEndX - this.axisX.end.value) +
      Math.abs(rect.y - this.axisY.start.value) +
      Math.abs(targetEndY - this.axisY.end.value);
    const hasResidualMotion =
      Math.abs(this.springLift.value) > 0.05 ||
      Math.abs(this.springOvershoot.value) > 0.05 ||
      !isJellySpringSettled(this.springJelly.value, 0, this.springJelly.velocity) ||
      !isElasticWrapAxisSettled(this.axisX, rect.x, targetEndX) ||
      !isElasticWrapAxisSettled(this.axisY, rect.y, targetEndY);
    if (dist < 0.25 && !hasResidualMotion && !this.scheduler.isRunning()) {
      this.snapToRect(rect);
      return;
    }
    // 轻点跨项切换：在液态玻璃模式下注入起飞光学膨起与柔和果冻初速；
    // 若快速连续点击期间液滴已处于浮升飞行态，原地平滑改道并克制叠加初速，杜绝倍率暴涨或双弹簧互搏。
    if (!this.isDragging && dist > 4 && this.isLiquidMode && !this.reducedTransparency) {
      const isDock = this.cfg.getVariant() === 'dock';
      const alreadyLifted = this.springLift.value >= 70;
      const wasFlying = this.tapFlightActive || this.scheduler.isRunning();
      this.tapFlightActive = true;
      this.springLift = {
        value: Math.max(this.springLift.value, isDock ? 34 : 24),
        velocity: alreadyLifted
          ? Math.max(this.springLift.velocity, 0)
          : Math.max(this.springLift.velocity, isDock ? 680 : 540),
      };
      const jellyKick = wasFlying ? (isDock ? 1.2 : 0.9) : isDock ? 3.2 : 2.4;
      this.springJelly = {
        value: this.springJelly.value,
        velocity: Math.max(-9.5, Math.min(9.5, this.springJelly.velocity + jellyKick)),
      };
    }
    this.startSpringAnimation();
  }

  private lastSyncedValue: T | null | undefined = undefined;

  syncSelectionEffect(): void {
    const nextValue = this.cfg.getValue();
    if (nextValue !== this.lastSyncedValue) {
      this.lastSyncedValue = nextValue;
      this.hoveredId = null;
      this.hoverVisible = false;
    }
    if (!this.cfg.getTrackEl()) return;
    if (!this.isViewActiveNow()) {
      this.needsSyncOnVisible = true;
      return;
    }
    if (this.needsSyncOnVisible) {
      this.needsSyncOnVisible = false;
      this.geometryDirty = true;
      if (!this.hasActiveSelection) {
        this.hoveredId = null;
        this.hoverVisible = false;
        this.initializedSnap = false;
        this.previewId = null;
        this.isPressed = false;
        this.isDragging = false;
        this.pointerArmed = false;
        this.activePointerId = null;
        this.stopAnimation();
        return;
      }
      this.scheduleBatchedMeasure(true);
      return;
    }
    if (this.hoveredId !== null && this.hoveredId === nextValue) {
      this.hoveredId = null;
      this.hoverVisible = false;
    }
    if (!this.hasActiveSelection) {
      this.hoveredId = null;
      this.hoverVisible = false;
      this.initializedSnap = false;
      this.previewId = null;
      this.isPressed = false;
      this.isDragging = false;
      this.pointerArmed = false;
      this.activePointerId = null;
      this.stopAnimation();
      return;
    }
    if (!this.initializedSnap) {
      const needsRemeasure =
        !this.measuredReady ||
        this.geometryDirty ||
        this.itemRects.length !== this.cfg.getItems().length ||
        this.lastGeometrySig !== this.currentGeometrySignature();
      if (!needsRemeasure) {
        const activeRect = this.itemRects[this.activeItemIndex()];
        if (activeRect && activeRect.w > 0 && activeRect.h > 0) {
          this.initializedSnap = true;
          this.snapToRect(activeRect);
          return;
        }
      }
      this.scheduleBatchedMeasure(true);
      return;
    }
    if (this.isDragging) {
      if (this.cfg.getValue() !== this.dragStartValue) {
        this.externalValueChangedDuringDrag = true;
      }
      return;
    }
    const needsRemeasure =
      this.geometryDirty ||
      this.itemRects.length !== this.cfg.getItems().length ||
      this.lastGeometrySig !== this.currentGeometrySignature();
    if (needsRemeasure) {
      this.scheduleBatchedMeasure(false, () => {
        this.animateToIndex(this.activeItemIndex());
      });
      return;
    }
    this.animateToIndex(this.activeItemIndex());
  }

  handleDropletTelemetry(telemetry: DropletTelemetrySnapshot): void {
    const trackEl = this.cfg.getTrackEl();
    if (!trackEl) return;
    const nextEngine = this.hasLiquidOptics ? telemetry.engine : 'css-fallback';
    const nextGlActive = telemetry.glActive ? '1' : '0';
    const nextAlpha = telemetry.alpha.toFixed(3);
    const nextScaleX = telemetry.scaleX.toFixed(4);
    const nextScaleY = telemetry.scaleY.toFixed(4);
    const nextDispersion = telemetry.dispersionGain.toFixed(3);
    const nextJelly = telemetry.jellyEnergy.toFixed(3);

    if (this.lastTrackDataset.opticalEngine !== nextEngine) {
      this.lastTrackDataset.opticalEngine = nextEngine;
      trackEl.dataset.opticalEngine = nextEngine;
    }
    if (this.lastTrackDataset.glActive !== nextGlActive) {
      this.lastTrackDataset.glActive = nextGlActive;
      trackEl.dataset.glActive = nextGlActive;
    }
    if (this.lastTrackDataset.dropletAlpha !== nextAlpha) {
      this.lastTrackDataset.dropletAlpha = nextAlpha;
      trackEl.dataset.dropletAlpha = nextAlpha;
    }
    if (this.lastTrackDataset.dropletScaleX !== nextScaleX) {
      this.lastTrackDataset.dropletScaleX = nextScaleX;
      trackEl.dataset.dropletScaleX = nextScaleX;
    }
    if (this.lastTrackDataset.dropletScaleY !== nextScaleY) {
      this.lastTrackDataset.dropletScaleY = nextScaleY;
      trackEl.dataset.dropletScaleY = nextScaleY;
    }
    if (this.lastTrackDataset.dispersionGain !== nextDispersion) {
      this.lastTrackDataset.dispersionGain = nextDispersion;
      trackEl.dataset.dispersionGain = nextDispersion;
    }
    if (this.lastTrackDataset.jellyEnergy !== nextJelly) {
      this.lastTrackDataset.jellyEnergy = nextJelly;
      trackEl.dataset.jellyEnergy = nextJelly;
    }
  }

  handleEngineChange(next: OpticalEngineKind): void {
    this.opticalEngine = next;
  }

  handleWindowBlur(): void {
    this.hoveredId = null;
    this.hoverVisible = false;
    this.cachedDragTrackBox = null;
    if (this.isDragging || this.pointerArmed || this.isPressed) {
      this.finishDrag(true);
    }
  }

  handleVisibilityChange(): void {
    if (typeof document !== 'undefined' && document.hidden) {
      this.handleWindowBlur();
      return;
    }
    if (this.scheduler.isRunning()) {
      this.scheduler.nudge();
    }
  }

  selectItem(id: T): void {
    if (this.cfg.getDisabled()) return;
    const entry = this.cfg.getItems().find((item) => item.id === id);
    if (!entry || entry.disabled) return;
    this.hoveredId = null;
    this.hoverVisible = false;
    this.dragCommitToken += 1;
    if (id !== this.cfg.getValue()) {
      this.cfg.onChange(id);
    }
  }

  private computeDragBounds(): { min: number; max: number } {
    const first = this.itemRects[0];
    const last = this.itemRects[this.itemRects.length - 1];
    if (!first || !last) return { min: 0, max: 0 };
    return this.cfg.getOrientation() === 'horizontal'
      ? { min: first.x, max: last.x }
      : { min: first.y, max: last.y };
  }

  private resolvePreviewAtThumbCenter(centerPx: number): number {
    const orientation = this.cfg.getOrientation();
    const centers = this.cfg.getItems().map((entry, idx) => {
      const r = this.itemRects[idx];
      const center = r ? (orientation === 'horizontal' ? r.x + r.w * 0.5 : r.y + r.h * 0.5) : 0;
      return { center, disabled: entry.disabled };
    });
    return resolveNearestEnabledIndex(centerPx, centers, this.activeItemIndex());
  }

  handleTrackPointerDown(event: PointerEvent): void {
    const trackEl = this.cfg.getTrackEl();
    if (this.cfg.getDisabled() || event.button !== 0 || !trackEl) {
      return;
    }
    this.keyboardFocusVisible = false;
    this.suppressNextClick = false;
    this.suppressClickUntilMs = 0;
    this.hoveredId = null;
    this.hoverVisible = false;
    this.dragCommitToken += 1;

    if (!this.hasActiveSelection) {
      return;
    }

    if (
      !this.measuredReady ||
      this.geometryDirty ||
      this.itemRects.length !== this.cfg.getItems().length ||
      this.lastGeometrySig !== this.currentGeometrySignature()
    ) {
      this.measureRectsNow(false);
    }

    const targetBtn =
      event.target instanceof Element
        ? event.target.closest<HTMLButtonElement>('[data-segment-id]')
        : null;
    const pressedInactiveItem =
      targetBtn !== null && targetBtn.dataset.segmentId !== this.cfg.getValue();

    const trackBox = trackEl.getBoundingClientRect();
    const orientation = this.cfg.getOrientation();
    const relCoord =
      orientation === 'horizontal' ? event.clientX - trackBox.left : event.clientY - trackBox.top;

    const currentOrigin =
      orientation === 'horizontal' ? this.axisX.start.value : this.axisY.start.value;
    const currentSpan =
      orientation === 'horizontal'
        ? this.axisX.end.value - this.axisX.start.value
        : this.axisY.end.value - this.axisY.start.value;
    const inThumb =
      !pressedInactiveItem &&
      currentSpan > 0 &&
      relCoord >= currentOrigin &&
      relCoord <= currentOrigin + currentSpan;

    // 仅按住当前激活胶囊时才抬起液滴并武装拖拽；点击非激活项绝不提前抬起旧胶囊、不武装拖拽，
    // 杜绝 pointerup 回落弹簧与 click 飞跃弹簧互搏，以及微小手抖误触拖拽吞掉点击。
    if (!inThumb) {
      this.isPressed = false;
      this.pointerArmed = false;
      this.activePointerId = null;
      this.cachedDragTrackBox = null;
      this.targetOvershoot = 0;
      if (this.hasLiquidOptics) {
        this.cfg.getDropletCanvas()?.prepareForInteraction();
      }
      return;
    }

    this.isPressed = true;
    this.targetOvershoot = 0;

    if (this.isLiquidMode && !this.isInstantMotion && !this.reducedTransparency) {
      this.cfg.getDropletCanvas()?.prepareForInteraction();
      this.startSpringAnimation();
    } else if (this.motionSpec.enablePressCompress) {
      this.applyThumbVisual(this.thumbX, this.thumbY, this.thumbW, this.thumbH, 0, 0, 0, 0, 0, 0);
    }

    if (!this.effectiveDraggable || this.cfg.getItems().length < 2) {
      return;
    }

    this.pointerArmed = true;
    this.activePointerId = event.pointerId;
    this.cachedDragTrackBox = trackBox;
    this.dragStartValue = this.cfg.getValue();
    this.externalValueChangedDuringDrag = false;
    this.pointerStartX = event.clientX;
    this.pointerStartY = event.clientY;
    this.lastPointerCoord = relCoord;
    this.lastPointerTs = performance.now();
    this.pointerVelocity = 0;
    this.dragGrabOffset = relCoord - currentOrigin;
  }

  handleTrackPointerMove(event: PointerEvent): void {
    const trackEl = this.cfg.getTrackEl();
    if (!this.pointerArmed || event.pointerId !== this.activePointerId || !trackEl) return;
    const orientation = this.cfg.getOrientation();
    const dx = event.clientX - this.pointerStartX;
    const dy = event.clientY - this.pointerStartY;
    const primaryDelta = orientation === 'horizontal' ? Math.abs(dx) : Math.abs(dy);
    const crossDelta = orientation === 'horizontal' ? Math.abs(dy) : Math.abs(dx);

    if (!this.isDragging) {
      // 触屏正交滚动保护：纵向页面滚动占主导时立即解除拖拽武装，杜绝滚页误拖水平分段控件。
      if (
        crossDelta >= CROSS_SCROLL_CANCEL_PX &&
        crossDelta > primaryDelta * CROSS_SCROLL_CANCEL_RATIO
      ) {
        this.pointerArmed = false;
        this.activePointerId = null;
        this.cachedDragTrackBox = null;
        this.dragStartValue = null;
        this.externalValueChangedDuringDrag = false;
        this.isPressed = false;
        this.targetOvershoot = 0;
        this.suppressNextClick = true;
        this.suppressClickUntilMs =
          (typeof performance !== 'undefined' ? performance.now() : Date.now()) + 400;
        this.releasePressVisual();
        return;
      }
      if (primaryDelta < DRAG_THRESHOLD_PX || primaryDelta <= crossDelta * DRAG_AXIS_LOCK_RATIO) {
        return;
      }
      this.isDragging = true;
      this.tapFlightActive = false;
      this.hoverVisible = false;
      this.suppressNextClick = true;
      this.suppressClickUntilMs =
        (typeof performance !== 'undefined' ? performance.now() : Date.now()) + 400;
      try {
        trackEl.setPointerCapture(event.pointerId);
      } catch {
        // 部分测试环境不支持 pointer capture，静默降级即可。
      }
    }

    // 复用 pointerdown 缓存的 trackBox，消除拖拽期间逐事件 forced synchronous layout
    const trackBox = this.cachedDragTrackBox ?? trackEl.getBoundingClientRect();
    const relCoord =
      orientation === 'horizontal' ? event.clientX - trackBox.left : event.clientY - trackBox.top;
    const now = performance.now();
    const dtSec = Math.max((now - this.lastPointerTs) / 1000, 1 / 240);
    const instantVel = (relCoord - this.lastPointerCoord) / dtSec;
    this.pointerVelocity = this.pointerVelocity * 0.55 + instantVel * 0.45;
    this.lastPointerCoord = relCoord;
    this.lastPointerTs = now;

    const desiredOrigin = relCoord - this.dragGrabOffset;
    const bounds = this.computeDragBounds();
    let rawOvershoot = 0;
    let clampedOrigin = desiredOrigin;
    if (desiredOrigin < bounds.min) {
      rawOvershoot = desiredOrigin - bounds.min;
      clampedOrigin = bounds.min + applyRubberBand(rawOvershoot, 0.24, 68);
    } else if (desiredOrigin > bounds.max) {
      rawOvershoot = desiredOrigin - bounds.max;
      clampedOrigin = bounds.max + applyRubberBand(rawOvershoot, 0.24, 68);
    }
    this.targetOvershoot = rawOvershoot;

    const currentSpan =
      orientation === 'horizontal'
        ? this.axisX.end.value - this.axisX.start.value
        : this.axisY.end.value - this.axisY.start.value;
    const thumbCenter = clampedOrigin + currentSpan * 0.5;
    const nearestIdx = this.resolvePreviewAtThumbCenter(thumbCenter);
    const items = this.cfg.getItems();
    const nearestItem = items[nearestIdx];
    const nearestRect = this.itemRects[nearestIdx];
    this.previewId = nearestItem ? nearestItem.id : null;

    if (orientation === 'horizontal') {
      this.targetX = clampedOrigin;
      if (nearestRect) {
        this.targetY = nearestRect.y;
        this.targetW = nearestRect.w;
        this.targetH = nearestRect.h;
      }
    } else {
      this.targetY = clampedOrigin;
      if (nearestRect) {
        this.targetX = nearestRect.x;
        this.targetW = nearestRect.w;
        this.targetH = nearestRect.h;
      }
    }

    this.startSpringAnimation();
  }

  finishDrag(cancelled: boolean): void {
    const wasPressed = this.isPressed;
    this.isPressed = false;
    this.targetOvershoot = 0;
    this.cachedDragTrackBox = null;
    if (!this.pointerArmed) {
      if (wasPressed) {
        this.releasePressVisual();
      }
      return;
    }

    const wasDragging = this.isDragging;
    const pointerId = this.activePointerId;
    const startValue = this.dragStartValue;
    const liveValue = this.cfg.getValue();
    const externalChanged = this.externalValueChangedDuringDrag || liveValue !== startValue;
    this.pointerArmed = false;
    this.activePointerId = null;
    this.dragStartValue = null;
    this.externalValueChangedDuringDrag = false;

    const trackEl = this.cfg.getTrackEl();
    if (trackEl && pointerId !== null) {
      try {
        if (trackEl.hasPointerCapture(pointerId)) {
          trackEl.releasePointerCapture(pointerId);
        }
      } catch {
        // 忽略已释放指针异常
      }
    }

    if (!wasDragging) {
      if (wasPressed) {
        this.releasePressVisual();
      }
      return;
    }

    this.isDragging = false;
    this.previewId = null;

    if (cancelled) {
      if (this.hasActiveSelection) {
        this.animateToIndex(this.activeItemIndex());
      } else {
        this.initializedSnap = false;
        this.stopAnimation();
      }
      return;
    }

    const orientation = this.cfg.getOrientation();
    const currentCenter =
      orientation === 'horizontal'
        ? (this.axisX.start.value + this.axisX.end.value) * 0.5
        : (this.axisY.start.value + this.axisY.end.value) * 0.5;
    const projectedCenter = projectInertiaPosition(currentCenter, this.pointerVelocity);
    const targetIdx = this.resolvePreviewAtThumbCenter(projectedCenter);
    const targetEntry = this.cfg.getItems()[targetIdx];

    const injectedVel = this.pointerVelocity * 0.45;
    if (orientation === 'horizontal') {
      this.axisX = {
        start: { value: this.axisX.start.value, velocity: injectedVel },
        end: { value: this.axisX.end.value, velocity: injectedVel },
      };
    } else {
      this.axisY = {
        start: { value: this.axisY.start.value, velocity: injectedVel },
        end: { value: this.axisY.end.value, velocity: injectedVel },
      };
    }

    if (
      this.isLiquidMode &&
      !this.isInstantMotion &&
      !this.reducedTransparency &&
      Math.abs(this.pointerVelocity) > 220
    ) {
      const releaseImpulse = this.cfg.physics.computeJellyImpactImpulse(
        this.pointerVelocity,
        0,
        1 / 60,
        glassStore.mode,
        this.isInstantMotion,
        true,
      );
      this.springJelly = {
        value: this.springJelly.value,
        velocity: Math.max(-9.5, Math.min(9.5, this.springJelly.velocity + releaseImpulse * 0.72)),
      };
    }

    // 拖拽期间若外部真值已改变且用户松手在原起始项，则向最新外部真值对齐而非用旧起始项反向覆盖。
    if (
      !targetEntry ||
      targetEntry.disabled ||
      (externalChanged && targetEntry.id === startValue)
    ) {
      if (this.hasActiveSelection) {
        this.animateToIndex(this.activeItemIndex());
      } else {
        this.initializedSnap = false;
        this.stopAnimation();
      }
      return;
    }

    this.animateToIndex(targetIdx);
    if (targetEntry.id !== liveValue) {
      const expectedId = targetEntry.id;
      const commitToken = ++this.dragCommitToken;
      this.cfg.onChange(expectedId);
      // 下一微任务校验父级是否采纳此次拖拽提交；若被守卫拒绝则平滑回弹至当前权威选中项，杜绝胶囊错位卡死。
      queueMicrotask(() => {
        if (commitToken !== this.dragCommitToken || this.isDragging || this.destroyed) {
          return;
        }
        if (this.cfg.getValue() !== expectedId) {
          if (this.hasActiveSelection) {
            this.animateToIndex(this.activeItemIndex());
          } else {
            this.initializedSnap = false;
            this.stopAnimation();
          }
        }
      });
    }
  }

  private releasePressVisual(): void {
    if (
      Math.abs(this.springLift.value) > 0.05 ||
      Math.abs(this.springOvershoot.value) > 0.05 ||
      !isJellySpringSettled(this.springJelly.value, 0, this.springJelly.velocity)
    ) {
      this.startSpringAnimation();
      return;
    }
    if (!this.isLiquidMode && !this.scheduler.isRunning()) {
      this.applyThumbVisual(this.thumbX, this.thumbY, this.thumbW, this.thumbH, 0, 0, 0, 0, 0, 0);
    }
  }

  handleTrackPointerLeave(): void {
    this.hoveredId = null;
    this.hoverVisible = false;
    if (!this.isDragging && this.isPressed) {
      this.isPressed = false;
      this.targetOvershoot = 0;
      this.releasePressVisual();
    }
  }

  handleItemPointerEnter(id: T, idx: number): void {
    this.hoveredId = id;
    if (
      !this.motionSpec.enableMagneticHover ||
      this.cfg.getDisabled() ||
      this.isDragging ||
      this.isAnimating ||
      this.isPressed ||
      this.glDropletAlpha > 0.001 ||
      id === this.cfg.getValue()
    ) {
      this.hoverVisible = false;
      return;
    }
    const entry = this.cfg.getItems()[idx];
    if (!entry || entry.disabled) {
      this.hoverVisible = false;
      return;
    }
    if (
      this.geometryDirty ||
      this.itemRects.length !== this.cfg.getItems().length ||
      this.lastGeometrySig !== this.currentGeometrySignature()
    ) {
      this.scheduleBatchedMeasure(
        false,
        () => {
          if (this.hoveredId !== id || this.isHoverSuppressed) return;
          const measured = this.itemRects[idx];
          if (measured && measured.w > 0 && measured.h > 0) {
            if (this.hoverBaseW <= 0 || this.hoverBaseH <= 0) {
              this.hoverBaseW = measured.w;
              this.hoverBaseH = measured.h;
            }
            this.hoverRect = measured;
            this.hoverVisible = true;
          }
        },
        true,
      );
      return;
    }
    const rect = this.itemRects[idx];
    if (rect && rect.w > 0 && rect.h > 0) {
      if (this.hoverBaseW <= 0 || this.hoverBaseH <= 0) {
        this.hoverBaseW = rect.w;
        this.hoverBaseH = rect.h;
      }
      this.hoverRect = rect;
      this.hoverVisible = true;
    }
  }

  handleItemPointerLeave(id: T): void {
    if (this.hoveredId === id) {
      this.hoveredId = null;
      this.hoverVisible = false;
    }
  }

  handleButtonClick(id: T): void {
    if (this.suppressNextClick) {
      this.suppressNextClick = false;
      const nowMs = typeof performance !== 'undefined' ? performance.now() : Date.now();
      const withinWindow = this.suppressClickUntilMs === 0 || nowMs <= this.suppressClickUntilMs;
      this.suppressClickUntilMs = 0;
      if (withinWindow) return;
    }
    this.selectItem(id);
  }

  handleKeydown(event: KeyboardEvent): void {
    const items = this.cfg.getItems();
    if (this.cfg.getDisabled() || items.length === 0) return;
    this.suppressNextClick = false;
    this.suppressClickUntilMs = 0;
    if (
      event.key === 'Tab' ||
      event.key === 'ArrowLeft' ||
      event.key === 'ArrowRight' ||
      event.key === 'ArrowUp' ||
      event.key === 'ArrowDown' ||
      event.key === 'Home' ||
      event.key === 'End' ||
      event.key === 'Enter' ||
      event.key === ' '
    ) {
      this.keyboardFocusVisible = true;
    }
    const isHoriz = this.cfg.getOrientation() === 'horizontal';
    const prevKey = isHoriz ? 'ArrowLeft' : 'ArrowUp';
    const nextKey = isHoriz ? 'ArrowRight' : 'ArrowDown';

    const enabledIndices: number[] = [];
    for (let i = 0; i < items.length; i += 1) {
      if (!items[i]?.disabled) enabledIndices.push(i);
    }
    if (enabledIndices.length === 0) return;

    const currentIdx = this.activeItemIndex();
    const posInEnabled = Math.max(0, enabledIndices.indexOf(currentIdx));
    let targetEnabledPos: number | null = null;

    if (event.key === nextKey) {
      targetEnabledPos = (posInEnabled + 1) % enabledIndices.length;
    } else if (event.key === prevKey) {
      targetEnabledPos = (posInEnabled - 1 + enabledIndices.length) % enabledIndices.length;
    } else if (event.key === 'Home') {
      targetEnabledPos = 0;
    } else if (event.key === 'End') {
      targetEnabledPos = enabledIndices.length - 1;
    } else {
      return;
    }

    event.preventDefault();
    const nextIdx = enabledIndices[targetEnabledPos];
    if (nextIdx === undefined) return;
    const nextEntry = items[nextIdx];
    if (!nextEntry) return;
    this.selectItem(nextEntry.id);
    this.cfg.getButtonEls()[nextIdx]?.focus();
  }

  handleTrackFocusOut(event: FocusEvent): void {
    const trackEl = this.cfg.getTrackEl();
    const next = event.relatedTarget;
    if (!trackEl || !(next instanceof Node) || !trackEl.contains(next)) {
      this.keyboardFocusVisible = false;
    }
  }

  mount(): () => void {
    this.destroyed = false;
    const mqTransparency =
      typeof window !== 'undefined' && typeof window.matchMedia === 'function'
        ? window.matchMedia('(prefers-reduced-transparency: reduce)')
        : null;
    this.reducedTransparency = mqTransparency?.matches ?? false;
    const onTransparencyChange = (e: MediaQueryListEvent): void => {
      this.reducedTransparency = e.matches;
      if (this.reducedTransparency) {
        this.cfg.getDropletCanvas()?.hideAndSettle();
        this.glDropletAlpha = 0;
        this.isGlDropletVisible = false;
        this.syncThumbDom();
      }
    };
    mqTransparency?.addEventListener('change', onTransparencyChange);

    const onWindowBlur = (): void => {
      this.handleWindowBlur();
    };
    const onWindowOutsideInteract = (event: Event): void => {
      const el = this.cfg.getTrackEl();
      if (!el || !(event.target instanceof Node) || !el.contains(event.target)) {
        this.hoveredId = null;
        this.hoverVisible = false;
      }
    };
    const onVisibilityChange = (): void => {
      this.handleVisibilityChange();
    };
    if (typeof window !== 'undefined') {
      window.addEventListener('blur', onWindowBlur);
      window.addEventListener('pointerdown', onWindowOutsideInteract, {
        capture: true,
        passive: true,
      });
      window.addEventListener('click', onWindowOutsideInteract, { capture: true, passive: true });
    }
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVisibilityChange);
    }

    if (this.isViewActiveNow()) {
      this.scheduleBatchedMeasure(true);
    } else {
      this.needsSyncOnVisible = true;
    }

    let ro: ResizeObserver | null = null;
    let lastObservedW = 0;
    let lastObservedH = 0;
    const trackEl = this.cfg.getTrackEl();
    if (typeof ResizeObserver !== 'undefined' && trackEl) {
      ro = new ResizeObserver((entries) => {
        const entry = entries[0];
        if (entry) {
          const w = Math.round(entry.contentRect.width);
          const h = Math.round(entry.contentRect.height);
          // 面板隐藏（0×0）或显隐切换后尺寸未变时直接跳过，杜绝切页触发全量重测与纹理标脏。
          if (w <= 0 || h <= 0) return;
          if (w === lastObservedW && h === lastObservedH) return;
          lastObservedW = w;
          lastObservedH = h;
        }
        this.geometryDirty = true;
        if (!this.isViewActiveNow()) {
          this.needsSyncOnVisible = true;
          this.cfg.getDropletCanvas()?.invalidateScene();
          return;
        }
        this.scheduleBatchedMeasure(true, undefined, this.initializedSnap);
        this.cfg.getDropletCanvas()?.invalidateScene();
      });
      ro.observe(trackEl);
    }

    return () => {
      this.destroyed = true;
      this.dragCommitToken += 1;
      this.cancelPendingMeasure?.();
      this.cancelPendingMeasure = null;
      this.stopAnimation();
      ro?.disconnect();
      mqTransparency?.removeEventListener('change', onTransparencyChange);
      if (typeof window !== 'undefined') {
        window.removeEventListener('blur', onWindowBlur);
        window.removeEventListener('pointerdown', onWindowOutsideInteract, true);
        window.removeEventListener('click', onWindowOutsideInteract, true);
      }
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', onVisibilityChange);
      }
    };
  }
}

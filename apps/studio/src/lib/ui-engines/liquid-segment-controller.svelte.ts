import { scheduleBatchMeasure, scheduleRafBatchMeasure } from '../batch-measure';
import {
  type DropletCanvasFrame,
  type DropletTelemetrySnapshot,
  type ExternalLensStretch,
  type LensMotionCaps,
  type OpticalEngineKind,
  shouldPreferCssDropletEngine,
} from '../liquid-glass';
import {
  type computeDockRubberBandTransform,
  type computeJellyImpactImpulse,
  type computeRheologyDropletScale,
  type createDualClockScheduler,
  createElasticWrapAxisState,
  type DropletMotionProfile,
  IDENTITY_TRACK_RUBBER_TRANSFORM,
  isJellySpringSettled,
  MAX_NON_DRAG_ANIMATION_MS,
  type TrackRubberTransform,
} from '../spring-physics';
import { glassStore } from '../stores';
import { motionStore } from '../stores/motion.svelte';
import { surfaceMaterialRegistry } from '../visual/material-registry';
import { mountSegmentDomListeners } from './segment-dom-mount';
import {
  createInitialSegmentPhysicsState,
  renderLensOverlayOrSettle,
  resetTransientPhysics,
  stepSegmentPhysicsFrame,
} from './segment-physics-stepper';
import {
  createSegmentPointerState,
  detachPointerSessionWindowListeners,
  runFinishDrag,
  runItemPointerEnter,
  runPointerCancel,
  runPointerDown,
  runPointerMove,
  runPointerUp,
  runSegmentKeydown,
  type SegmentItemLike,
  type SegmentItemRect,
  type SegmentPointerHost,
} from './segment-pointer-session';
import {
  applyMeasuredRectsSnapshot,
  runAnimateToIndex,
  runSyncSelectionEffect,
  type SegmentSyncController,
  snapPhysicsToRect,
} from './segment-selection-sync';
import {
  createThumbDomSyncCache,
  createTrackDatasetCache,
  measureSegmentTrackRects,
  projectSegmentRenderedItems,
  syncSegmentThumbDom,
  syncTrackCoveringDataset,
  syncTrackTelemetryDataset,
} from './thumb-dom-sync';

export type { SegmentItemLike, SegmentItemRect };

export interface DropletCanvasHandle {
  prepareForInteraction: () => OpticalEngineKind;
  renderFrame: (frame: DropletCanvasFrame) => OpticalEngineKind;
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
  getLensCaps?: () => LensMotionCaps | undefined;
  getExternalStretch?: () => ExternalLensStretch | undefined;
  onChange: (next: T) => void;
  onTrackDeform?: (transform: TrackRubberTransform) => void;
  physics: SegmentPhysicsHooks;
}

const SUPPORTS_WEBGL2 =
  typeof window !== 'undefined' && typeof window.WebGL2RenderingContext !== 'undefined';

/** 分段控件弹性包裹与液态光学透镜状态机（正交材质 × 动效注册表）。 */
export class LiquidSegmentController<T extends string> {
  hoveredId = $state<T | null>(null);
  hoverRect = $state<SegmentItemRect | null>(null);
  hoverVisible = $state(false);
  previewId = $state<T | null>(null);
  isDragging = $state(false);
  isAnimating = $state(false);
  isPressed = $state(false);
  keyboardFocusVisible = $state(false);
  reducedTransparency = $state(false);
  opticalEngine = $state<OpticalEngineKind>('css-fallback');
  measuredReady = $state(false);
  trackW = $state(0);
  trackH = $state(0);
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
  thumbDomOpacity = 1;
  lightShiftPct = 50;
  private isGlDropletVisible = $state(false);
  private fallbackFlightLive = $state(false);
  private fallbackVisualTick = $state(0);
  trackRubber = $state<TrackRubberTransform>({ ...IDENTITY_TRACK_RUBBER_TRANSFORM });

  private cachedMaterialSpec = surfaceMaterialRegistry.resolve(glassStore.mode);
  private cachedMotionSpec = motionStore.effectiveSpec;
  private cachedEffectiveOpticalEngine: OpticalEngineKind = 'css-fallback';

  materialSpec = $derived.by(() => {
    if (!this.isViewActiveNow()) return this.cachedMaterialSpec;
    this.cachedMaterialSpec = surfaceMaterialRegistry.resolve(glassStore.mode);
    return this.cachedMaterialSpec;
  });
  motionSpec = $derived.by(() => {
    if (!this.isViewActiveNow()) return this.cachedMotionSpec;
    this.cachedMotionSpec = motionStore.effectiveSpec;
    return this.cachedMotionSpec;
  });
  isInstantMotion = $derived(this.motionSpec.indicatorStrategy === 'instant');
  isLiquidMode = $derived(this.materialSpec.supportsRefraction);
  activeIdx = $derived.by(() => {
    const val = this.cfg.getValue();
    return val === null ? -1 : this.cfg.getItems().findIndex((entry) => entry.id === val);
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
  private shouldPreferCssEngine(): boolean {
    return shouldPreferCssDropletEngine({
      variant: this.cfg.getVariant(),
      lensMode: this.cfg.getLensCaps?.()?.lensMode,
    });
  }

  effectiveOpticalEngine = $derived.by<OpticalEngineKind>(() => {
    if (!this.isViewActiveNow()) return this.cachedEffectiveOpticalEngine;
    this.cachedEffectiveOpticalEngine =
      this.hasLiquidOptics && this.opticalEngine === 'webgl2' && !this.shouldPreferCssEngine()
        ? 'webgl2'
        : 'css-fallback';
    return this.cachedEffectiveOpticalEngine;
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
    if (this.isFallbackLensLive) void this.fallbackVisualTick;
    return projectSegmentRenderedItems({
      items: this.cfg.getItems(),
      value: this.cfg.getValue(),
      previewId: this.previewId,
      disabled: this.cfg.getDisabled(),
      isFallbackLensLive: this.isFallbackLensLive,
      orientation: this.cfg.getOrientation(),
      variant: this.cfg.getVariant(),
      thumbX: this.thumbX,
      thumbY: this.thumbY,
      thumbW: this.thumbW,
      thumbH: this.thumbH,
      isDragging: this.isDragging,
      isAnimating: this.isAnimating,
      isPressed: this.isPressed,
      flightEnergy: this.flightEnergy,
      itemRects: this.itemRects,
    });
  });

  readonly cfg: LiquidSegmentControllerConfig<T>;
  readonly phys = createInitialSegmentPhysicsState();
  readonly ptr = createSegmentPointerState<T>();
  readonly scheduler: ReturnType<typeof createDualClockScheduler>;
  private readonly thumbSyncCache = createThumbDomSyncCache();
  private readonly trackDatasetCache = createTrackDatasetCache();
  itemRects: SegmentItemRect[] = [];
  initializedSnap = false;
  geometryDirty = true;
  needsSyncOnVisible = false;
  lastSyncedValue: T | null | undefined = undefined;
  destroyed = false;
  private lastRubberKey = '0,0,1,1,50% 50%';
  lastGeometrySig = '';
  private cancelPendingMeasure: (() => void) | null = null;

  constructor(cfg: LiquidSegmentControllerConfig<T>) {
    this.cfg = cfg;
    const initEngine: OpticalEngineKind =
      SUPPORTS_WEBGL2 && !this.shouldPreferCssEngine() ? 'webgl2' : 'css-fallback';
    this.opticalEngine = initEngine;
    this.cachedEffectiveOpticalEngine = initEngine;
    this.scheduler = cfg.physics.createDualClockScheduler({
      onStep: (dt, _source, elapsedMs) => this.stepFrame(dt, elapsedMs),
    });
  }

  get activeIndex(): number {
    return Math.max(this.activeIdx, 0);
  }
  get glassMode() {
    return glassStore.mode;
  }
  get indicatorStrategy() {
    return this.motionSpec.indicatorStrategy;
  }
  get variant() {
    return this.cfg.getVariant();
  }
  get needsRemeasure(): boolean {
    return this.needsGeometryRemeasure();
  }
  get dragStartValue(): T | null {
    return this.ptr.dragStartValue;
  }
  get externalValueChangedDuringDrag(): boolean {
    return this.ptr.externalValueChangedDuringDrag;
  }
  set externalValueChangedDuringDrag(v: boolean) {
    this.ptr.externalValueChangedDuringDrag = v;
  }

  private isViewActiveNow(): boolean {
    return this.cfg.getViewActive ? this.cfg.getViewActive() : true;
  }
  isViewActive = (): boolean => this.isViewActiveNow();
  isSchedulerRunning = (): boolean => this.scheduler.isRunning();
  hasTrackEl = (): boolean => Boolean(this.cfg.getTrackEl());
  getValue = (): T | null => this.cfg.getValue();
  getItems = (): ReadonlyArray<SegmentItemLike<T>> => this.cfg.getItems();
  invalidateScene = (): void => this.cfg.getDropletCanvas()?.invalidateScene();
  clearHover = (): void => {
    this.hoveredId = null;
    this.hoverVisible = false;
  };
  applyPressCompress = (): void =>
    this.applyThumbVisual(this.thumbX, this.thumbY, this.thumbW, this.thumbH, 0);

  private currentGeometrySignature(): string {
    return `${this.cfg.getItems().length}|${this.cfg.getOrientation()}|${this.cfg.getLayout()}`;
  }

  needsGeometryRemeasure = (): boolean =>
    this.geometryDirty ||
    this.itemRects.length !== this.cfg.getItems().length ||
    this.lastGeometrySig !== this.currentGeometrySignature();

  setStableBaseSize(w: number, h: number): void {
    const safeW = Math.max(1, w);
    const safeH = Math.max(1, h);
    if (this.thumbBaseW !== safeW) this.thumbBaseW = safeW;
    if (this.thumbBaseH !== safeH) this.thumbBaseH = safeH;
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
    const out = stepSegmentPhysicsFrame(this.phys, {
      dt,
      elapsedMs,
      isDragging: this.isDragging,
      isPressed: this.isPressed,
      isLiquidMode: this.isLiquidMode,
      reducedTransparency: this.reducedTransparency,
      glassMode: glassStore.mode,
      motionSpec: this.motionSpec,
      orientation: this.cfg.getOrientation(),
      variant: this.cfg.getVariant(),
      computeImpact: this.cfg.physics.computeJellyImpactImpulse,
    });
    this.syncTrackDeform(out.overshootPx);
    this.applyThumbVisual(
      out.curX,
      out.curY,
      out.curW,
      out.curH,
      out.mainVel,
      out.remainingDist,
      out.liftRatio,
      out.jellyStrain,
      out.velX,
      out.velY,
    );
    if (out.pausedAtPress) {
      this.isAnimating = false;
      return false;
    }
    if (out.settled) {
      this.settleImmediately();
      return false;
    }
    return out.shouldContinue;
  }

  syncThumbDom(): void {
    syncSegmentThumbDom(this.thumbSyncCache, this.cfg.getThumbEl?.(), {
      baseW: this.thumbBaseW,
      baseH: this.thumbBaseH,
      curX: this.thumbX,
      curY: this.thumbY,
      curW: this.thumbW,
      curH: this.thumbH,
      scaleX: this.thumbScaleX,
      scaleY: this.thumbScaleY,
      thumbOpacity: this.thumbDomOpacity,
      isFallbackLensLive: this.isFallbackLensLive,
      lightShiftPct: this.lightShiftPct,
      motionEnergy: this.motionEnergy,
    });
  }

  private settleImmediately(): void {
    this.phys.axisX = createElasticWrapAxisState(
      this.phys.targetX,
      this.phys.targetX + Math.max(1, this.phys.targetW),
    );
    this.phys.axisY = createElasticWrapAxisState(
      this.phys.targetY,
      this.phys.targetY + Math.max(1, this.phys.targetH),
    );
    this.setStableBaseSize(this.phys.targetW, this.phys.targetH);
    resetTransientPhysics(this.phys);
    this.isAnimating = false;
    this.flightEnergy = 0;
    this.fallbackFlightLive = false;
    this.glDropletAlpha = 0;
    this.thumbDomOpacity = 1;
    this.isGlDropletVisible = false;
    this.syncTrackDeform(0);
    this.applyThumbVisual(
      this.phys.targetX,
      this.phys.targetY,
      this.phys.targetW,
      this.phys.targetH,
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
    const caps = this.cfg.getLensCaps?.();
    const rheology = this.cfg.physics.computeRheologyDropletScale(
      liftRatio,
      velocityMain,
      jellyStrain,
      this.cfg.getOrientation(),
      glassStore.mode,
      this.cfg.getVariant(),
      this.isInstantMotion || this.reducedTransparency,
      caps,
      this.motionSpec.indicatorStrategy === 'smooth-spring',
    );
    const pressCompress =
      !this.isLiquidMode &&
      this.isPressed &&
      !this.isDragging &&
      !this.isAnimating &&
      this.motionSpec.enablePressCompress;
    this.thumbScaleX = pressCompress ? 0.985 : rheology.scaleX;
    this.thumbScaleY = pressCompress ? 0.985 : rheology.scaleY;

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
    if (this.fallbackFlightLive !== nextFallbackLive) this.fallbackFlightLive = nextFallbackLive;
    this.lightShiftPct = 50 + Math.max(-28, Math.min(28, (velocityMain / 1050) * 28));

    const dropletState = renderLensOverlayOrSettle({
      hasLiquidOptics: this.hasLiquidOptics,
      hasActiveSelection: this.hasActiveSelection,
      droplet: this.cfg.getDropletCanvas(),
      x,
      y,
      w,
      h,
      restH: this.phys.targetH,
      scaleX: rheology.scaleX,
      scaleY: rheology.scaleY,
      liftRatio,
      motionEnergy: this.motionEnergy,
      jellyEnergy: rheology.jellyEnergy,
      velX,
      velY,
      trackW: this.trackW,
      trackH: this.trackH,
      caps,
      externalStretch: this.cfg.getExternalStretch?.(),
      skipSettleHide,
    });
    this.glDropletAlpha = dropletState.glDropletAlpha;
    this.thumbDomOpacity = dropletState.thumbDomOpacity;
    // WebGL2 透镜与底层静息胶囊共享同一缩放/钳位盒，杜绝尾段交叉融合期双胶囊错位重影。
    if (dropletState.box) {
      if (caps?.clampToTrackBounds) {
        this.thumbX = dropletState.box.centerX - w * 0.5;
        this.thumbY = dropletState.box.centerY - h * 0.5;
      }
      this.thumbScaleX = dropletState.box.scaleX;
      this.thumbScaleY = dropletState.box.scaleY;
    }

    const nextGlVisible = this.glDropletAlpha > 0.001;
    if (this.isGlDropletVisible !== nextGlVisible) this.isGlDropletVisible = nextGlVisible;
    const isGlCovering =
      nextGlVisible &&
      (this.thumbDomOpacity < 0.5 || this.isDragging || this.isPressed || remainingDist > 4);
    syncTrackCoveringDataset(this.trackDatasetCache, this.cfg.getTrackEl(), isGlCovering);
    this.syncThumbDom();
    if (this.isFallbackLensLive) this.fallbackVisualTick += 1;
  }

  stopAnimation(): void {
    this.scheduler.stop();
    resetTransientPhysics(this.phys);
    this.isAnimating = false;
    this.flightEnergy = 0;
    this.fallbackFlightLive = false;
    this.glDropletAlpha = 0;
    this.thumbDomOpacity = 1;
    this.isGlDropletVisible = false;
    this.ptr.cachedDragTrackBox = null;
    syncTrackCoveringDataset(this.trackDatasetCache, this.cfg.getTrackEl(), false);
    this.syncTrackDeform(0);
    this.cfg.getDropletCanvas()?.hideAndSettle();
  }

  snapToRect(rect: SegmentItemRect): void {
    this.stopAnimation();
    snapPhysicsToRect(this.phys, rect);
    this.setStableBaseSize(rect.w, rect.h);
    this.applyThumbVisual(rect.x, rect.y, rect.w, rect.h, 0, 0, 0, 0, 0, 0, true);
  }

  private readRectsSnapshot() {
    const trackEl = this.cfg.getTrackEl();
    if (!trackEl) return null;
    const measured = measureSegmentTrackRects(
      trackEl,
      this.cfg.getItems().length,
      this.cfg.getButtonEls(),
    );
    return measured ? { ...measured, sig: this.currentGeometrySignature() } : null;
  }

  private applyRectsSnapshot(
    snap: { trackW: number; trackH: number; rects: SegmentItemRect[]; sig: string },
    snapToActiveIfIdle = false,
  ): boolean {
    return applyMeasuredRectsSnapshot(this, snap, snapToActiveIfIdle);
  }

  measureRectsNow(snapToActiveIfIdle = false): boolean {
    const snap = this.readRectsSnapshot();
    return snap ? this.applyRectsSnapshot(snap, snapToActiveIfIdle) : false;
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
        if (snap) this.applyRectsSnapshot(snap, snapToActiveIfIdle);
        afterMeasure?.();
      },
    );
  }

  startSpringAnimation(): void {
    if (typeof window === 'undefined') return;
    if (this.motionSpec.indicatorStrategy === 'instant') {
      this.snapToRect({
        x: this.phys.targetX,
        y: this.phys.targetY,
        w: this.phys.targetW,
        h: this.phys.targetH,
      });
      return;
    }
    if (this.hasLiquidOptics) this.cfg.getDropletCanvas()?.prepareForInteraction();
    const travelDist = Math.hypot(
      this.phys.targetX - this.phys.axisX.start.value,
      this.phys.targetY - this.phys.axisY.start.value,
    );
    this.isAnimating = true;
    if (travelDist > 1) {
      this.flightEnergy = Math.max(this.flightEnergy, Math.min(1, travelDist / 32));
      this.motionEnergy = Math.max(this.motionEnergy, this.flightEnergy);
    }
    if (this.scheduler.isRunning()) this.scheduler.resetClockOrigin();
    else this.scheduler.start();
  }

  animateToIndex(index: number): void {
    runAnimateToIndex(this as unknown as SegmentSyncController<T>, index);
  }

  syncSelectionEffect(): void {
    runSyncSelectionEffect(this as unknown as SegmentSyncController<T>);
  }

  clearSelectionTransient(): void {
    this.clearHover();
    this.initializedSnap = false;
    this.previewId = null;
    this.isPressed = false;
    this.isDragging = false;
    this.ptr.pointerArmed = false;
    this.ptr.activePointerId = null;
    this.ptr.pressedItemIndex = null;
    this.ptr.pressedItemId = null;
    detachPointerSessionWindowListeners(this.ptr);
    this.stopAnimation();
  }

  handleDropletTelemetry(telemetry: DropletTelemetrySnapshot): void {
    syncTrackTelemetryDataset(
      this.trackDatasetCache,
      this.cfg.getTrackEl(),
      this.hasLiquidOptics,
      telemetry,
    );
  }

  handleEngineChange(next: OpticalEngineKind): void {
    this.opticalEngine = next;
  }

  handleWindowBlur(): void {
    this.clearHover();
    this.ptr.cachedDragTrackBox = null;
    if (this.isDragging || this.ptr.pointerArmed || this.isPressed) this.finishDrag(true);
  }

  handleVisibilityChange(): void {
    if (typeof document !== 'undefined' && document.hidden) {
      this.handleWindowBlur();
      return;
    }
    if (this.scheduler.isRunning()) this.scheduler.nudge();
  }

  selectItem(id: T): void {
    if (this.cfg.getDisabled()) return;
    const entry = this.cfg.getItems().find((item) => item.id === id);
    if (!entry || entry.disabled) return;
    this.clearHover();
    this.ptr.dragCommitToken += 1;
    if (id !== this.cfg.getValue()) this.cfg.onChange(id);
  }

  private asPointerHost(): SegmentPointerHost<T> {
    return {
      ptr: this.ptr,
      phys: this.phys,
      cfg: { ...this.cfg, computeImpact: this.cfg.physics.computeJellyImpactImpulse },
      state: this,
      isSchedulerRunning: this.isSchedulerRunning,
      clearHover: this.clearHover,
      measureRectsNow: (snap) => this.measureRectsNow(snap),
      applyPressCompress: this.applyPressCompress,
      startSpringAnimation: () => this.startSpringAnimation(),
      stopAnimation: () => this.stopAnimation(),
      animateToIndex: (idx) => this.animateToIndex(idx),
      releasePressVisual: () => this.releasePressVisual(),
    };
  }

  handleTrackPointerDown(event: PointerEvent): void {
    runPointerDown(this.asPointerHost(), event);
  }

  handleTrackPointerMove(event: PointerEvent): void {
    runPointerMove(this.asPointerHost(), event);
  }

  handleTrackPointerUp(event: PointerEvent): void {
    runPointerUp(this.asPointerHost(), event);
  }

  handleTrackPointerCancel(event: PointerEvent): void {
    runPointerCancel(this.asPointerHost(), event);
  }

  finishDrag(cancelled: boolean): void {
    runFinishDrag(this.asPointerHost(), cancelled);
  }

  releasePressVisual(): void {
    if (
      Math.abs(this.phys.springLift.value) > 0.05 ||
      Math.abs(this.phys.springOvershoot.value) > 0.05 ||
      !isJellySpringSettled(this.phys.springJelly.value, 0, this.phys.springJelly.velocity)
    ) {
      this.startSpringAnimation();
      return;
    }
    if (!this.isLiquidMode && !this.scheduler.isRunning()) {
      this.applyThumbVisual(this.thumbX, this.thumbY, this.thumbW, this.thumbH, 0);
    }
  }

  handleTrackPointerLeave(): void {
    this.clearHover();
    if (this.ptr.pointerArmed && this.cfg.getVariant() === 'dock') return;
    if (!this.isDragging && this.isPressed) {
      this.isPressed = false;
      this.phys.targetOvershoot = 0;
      this.releasePressVisual();
    }
  }

  handleItemPointerEnter(id: T, idx: number): void {
    runItemPointerEnter(this, id, idx);
  }

  handleItemPointerLeave(id: T): void {
    if (this.hoveredId === id) this.clearHover();
  }

  handleButtonClick(id: T): void {
    if (this.ptr.suppressNextClick) {
      this.ptr.suppressNextClick = false;
      const nowMs = typeof performance !== 'undefined' ? performance.now() : Date.now();
      const withinWindow =
        this.ptr.suppressClickUntilMs === 0 || nowMs <= this.ptr.suppressClickUntilMs;
      this.ptr.suppressClickUntilMs = 0;
      if (withinWindow) return;
    }
    this.selectItem(id);
  }

  handleKeydown(event: KeyboardEvent): void {
    runSegmentKeydown(this, event);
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
    return mountSegmentDomListeners({
      getTrackEl: this.cfg.getTrackEl,
      isViewActive: this.isViewActive,
      isInitializedSnap: () => this.initializedSnap,
      onReducedTransparencyChange: (matches) => {
        this.reducedTransparency = matches;
        if (matches) {
          this.cfg.getDropletCanvas()?.hideAndSettle();
          this.glDropletAlpha = 0;
          this.thumbDomOpacity = 1;
          this.isGlDropletVisible = false;
          this.syncThumbDom();
        }
      },
      onWindowBlur: () => this.handleWindowBlur(),
      onVisibilityChange: () => this.handleVisibilityChange(),
      onOutsideInteract: this.clearHover,
      onInitialSync: () => {
        if (this.isViewActiveNow()) this.scheduleBatchedMeasure(true);
        else this.needsSyncOnVisible = true;
      },
      onResizeChanged: (active, initialized) => {
        this.geometryDirty = true;
        if (!active) {
          this.needsSyncOnVisible = true;
          this.invalidateScene();
          return;
        }
        this.scheduleBatchedMeasure(true, undefined, initialized);
        this.invalidateScene();
      },
      onCleanup: () => {
        this.destroyed = true;
        this.ptr.dragCommitToken += 1;
        detachPointerSessionWindowListeners(this.ptr);
        this.cancelPendingMeasure?.();
        this.cancelPendingMeasure = null;
        this.stopAnimation();
      },
    });
  }
}

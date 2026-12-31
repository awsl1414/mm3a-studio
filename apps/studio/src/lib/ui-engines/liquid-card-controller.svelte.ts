import { scheduleBatchMeasure, scheduleRafBatchMeasure } from '../batch-measure';
import {
  computeJellyImpactImpulse,
  createDualClockScheduler,
  createElasticWrapAxisState,
  type ElasticWrapAxisState,
  isElasticWrapAxisSettled,
  isJellySpringSettled,
  isSpringSettled,
  LIQUID_LIFT_SPRING,
  MAX_NON_DRAG_ANIMATION_MS,
  type SpringConfig,
  stepElasticWrapAxis,
  stepJellySpring1D,
  stepSpring1D,
} from '../spring-physics';
import { glassStore } from '../stores';
import { motionStore } from '../stores/motion.svelte';
import { surfaceMaterialRegistry } from '../visual/material-registry';

export interface CardRect {
  x: number;
  y: number;
  w: number;
  h: number;
  radius: string;
}

export interface LiquidCardControllerConfig<T extends { id: string }> {
  getItems: () => readonly T[];
  getValue: () => string | null;
  getDisabled: () => boolean;
  getIsItemDisabled?: (item: T) => boolean;
  getGridEl: () => HTMLDivElement | null;
  getThumbEl?: () => HTMLDivElement | null;
  getCardEls: () => ReadonlyArray<HTMLButtonElement | null>;
  getViewActive?: () => boolean;
  jellySpring: Readonly<SpringConfig>;
}

const SUPPORTS_WEBGL2 =
  typeof window !== 'undefined' && typeof window.WebGL2RenderingContext !== 'undefined';

/**
 * 2D 卡片选择器弹性包裹与光学质感控制器：
 * - 在 `off` / `frosted` / `liquid` 三种材质模式下统一驱动双轴弹性包裹；
 * - 液态玻璃材质额外叠加微浮升与果冻回弹，降级彩边严格限定在无 WebGL2 回退态。
 */
export class LiquidCardController<T extends { id: string }> {
  measuredReady = $state(false);
  isFlying = $state(false);
  isPressed = $state(false);
  keyboardFocusVisible = $state(false);
  /** 选中框稳定布局尺寸（仅目标卡切换时更新，动画帧零 width/height 重排）。 */
  thumbBaseW = $state(0);
  thumbBaseH = $state(0);
  thumbX = 0;
  thumbY = 0;
  thumbW = 0;
  thumbH = 0;
  thumbRadius = $state('var(--studio-radius-inner, 16px)');
  isTouchInteraction = $state(
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(pointer: coarse)').matches
      : false,
  );
  flightScaleX = 1;
  flightScaleY = 1;
  flightFloatY = 0;
  lightX = 50;
  lightY = 12;

  private cachedMaterialSpec = surfaceMaterialRegistry.resolve(glassStore.mode);
  private cachedMotionSpec = motionStore.effectiveSpec;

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
    return this.cfg.getItems().findIndex((item) => item.id === val);
  });
  hasSelection = $derived(this.activeIdx >= 0);
  isFallbackFlightLive = $derived(
    this.isLiquidMode &&
      !SUPPORTS_WEBGL2 &&
      !this.isInstantMotion &&
      (this.isFlying || this.isPressed),
  );
  renderedItems = $derived.by(() => {
    const val = this.cfg.getValue();
    const disabled = this.cfg.getDisabled();
    return this.cfg.getItems().map((item, idx) => ({
      item,
      idx,
      selected: val === item.id,
      itemDisabled: disabled || Boolean(this.cfg.getIsItemDisabled?.(item)),
    }));
  });

  private readonly cfg: LiquidCardControllerConfig<T>;
  private readonly scheduler: ReturnType<typeof createDualClockScheduler>;
  private cardRects: CardRect[] = [];
  private axisX: ElasticWrapAxisState = createElasticWrapAxisState(0, 1);
  private axisY: ElasticWrapAxisState = createElasticWrapAxisState(0, 1);
  private springLift = { value: 0, velocity: 0 };
  private springJellyX = { value: 0, velocity: 0 };
  private springJellyY = { value: 0, velocity: 0 };
  private prevVelX = 0;
  private prevVelY = 0;
  private targetX = 0;
  private targetY = 0;
  private targetW = 1;
  private targetH = 1;
  private initializedSnap = false;
  private geometryDirty = true;
  private needsSyncOnVisible = false;
  private cancelPendingMeasure: (() => void) | null = null;
  private hoveredCardEl: HTMLElement | null = null;
  private hoveredCardRect: DOMRect | null = null;
  private lastSyncedThumbEl: HTMLDivElement | null = null;
  private lastThumbTransform = '';
  private lastLightX = '';
  private lastLightY = '';

  constructor(cfg: LiquidCardControllerConfig<T>) {
    this.cfg = cfg;
    this.scheduler = createDualClockScheduler({
      onStep: (dt, _source, elapsedMs) => this.stepFrame(dt, elapsedMs),
    });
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

  syncThumbDom(): void {
    const thumbEl = this.cfg.getThumbEl?.();
    if (!thumbEl) return;
    if (thumbEl !== this.lastSyncedThumbEl) {
      this.lastSyncedThumbEl = thumbEl;
      this.lastThumbTransform = '';
      this.lastLightX = '';
      this.lastLightY = '';
    }
    const baseW = this.thumbBaseW > 0 ? this.thumbBaseW : Math.max(1, this.thumbW);
    const baseH = this.thumbBaseH > 0 ? this.thumbBaseH : Math.max(1, this.thumbH);
    const visW = this.thumbW * this.flightScaleX;
    const visH = this.thumbH * this.flightScaleY;
    const visX = this.thumbX + (this.thumbW - visW) * 0.5;
    const visY = this.thumbY + (this.thumbH - visH) * 0.5 + this.flightFloatY;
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

    if (this.isLiquidMode) {
      const nextLX = `${this.lightX.toFixed(1)}%`;
      const nextLY = `${this.lightY.toFixed(1)}%`;
      if (nextLX !== this.lastLightX) {
        this.lastLightX = nextLX;
        thumbEl.style.setProperty('--lg-card-light-x', nextLX);
      }
      if (nextLY !== this.lastLightY) {
        this.lastLightY = nextLY;
        thumbEl.style.setProperty('--lg-card-light-y', nextLY);
      }
    }
  }

  private resetFlightVisuals(): void {
    this.springLift = { value: 0, velocity: 0 };
    this.springJellyX = { value: 0, velocity: 0 };
    this.springJellyY = { value: 0, velocity: 0 };
    this.prevVelX = 0;
    this.prevVelY = 0;
    this.isFlying = false;
    this.flightScaleX = 1;
    this.flightScaleY = 1;
    this.flightFloatY = 0;
    this.lightX = 50;
    this.lightY = 12;
  }

  private stepFrame(dt: number, elapsedMs: number): boolean {
    const targetEndX = this.targetX + Math.max(1, this.targetW);
    const targetEndY = this.targetY + Math.max(1, this.targetH);

    if (!this.isPressed && elapsedMs >= MAX_NON_DRAG_ANIMATION_MS) {
      this.axisX = createElasticWrapAxisState(this.targetX, targetEndX);
      this.axisY = createElasticWrapAxisState(this.targetY, targetEndY);
      this.resetFlightVisuals();
      this.thumbX = this.targetX;
      this.thumbY = this.targetY;
      this.thumbW = this.targetW;
      this.thumbH = this.targetH;
      this.setStableBaseSize(this.targetW, this.targetH);
      this.syncThumbDom();
      return false;
    }

    const spec = this.motionSpec;
    if (spec.indicatorStrategy === 'instant') {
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

    this.thumbX = this.axisX.start.value;
    this.thumbY = this.axisY.start.value;
    this.thumbW = Math.max(1, this.axisX.end.value - this.axisX.start.value);
    this.thumbH = Math.max(1, this.axisY.end.value - this.axisY.start.value);

    const velX = (this.axisX.start.velocity + this.axisX.end.velocity) * 0.5;
    const velY = (this.axisY.start.velocity + this.axisY.end.velocity) * 0.5;
    const speed = Math.hypot(velX, velY);
    const rem = Math.hypot(
      Math.max(
        Math.abs(this.targetX - this.axisX.start.value),
        Math.abs(targetEndX - this.axisX.end.value),
      ),
      Math.max(
        Math.abs(this.targetY - this.axisY.start.value),
        Math.abs(targetEndY - this.axisY.end.value),
      ),
    );
    const allowLiquidJelly = this.isLiquidMode && !this.isInstantMotion;

    if (allowLiquidJelly) {
      const impX = computeJellyImpactImpulse(this.prevVelX, velX, dt, glassStore.mode, false);
      const impY = computeJellyImpactImpulse(this.prevVelY, velY, dt, glassStore.mode, false);
      if (impX !== 0) {
        this.springJellyX = {
          value: this.springJellyX.value,
          velocity: Math.max(-6, Math.min(6, this.springJellyX.velocity + impX * 0.42)),
        };
      }
      if (impY !== 0) {
        this.springJellyY = {
          value: this.springJellyY.value,
          velocity: Math.max(-6, Math.min(6, this.springJellyY.velocity + impY * 0.42)),
        };
      }
      const targetJX = Math.min(0.068, (Math.abs(velX) / 1400) * 0.068);
      const targetJY = Math.min(0.068, (Math.abs(velY) / 1400) * 0.068);
      this.springJellyX = stepJellySpring1D(this.springJellyX, targetJX, dt, this.cfg.jellySpring);
      this.springJellyY = stepJellySpring1D(this.springJellyY, targetJY, dt, this.cfg.jellySpring);
    } else {
      this.springJellyX = { value: 0, velocity: 0 };
      this.springJellyY = { value: 0, velocity: 0 };
    }
    this.prevVelX = velX;
    this.prevVelY = velY;

    const desiredLift = !allowLiquidJelly
      ? 0
      : rem > 8 || speed > 140
        ? 100
        : this.isPressed
          ? 85
          : 0;
    this.springLift = stepSpring1D(this.springLift, desiredLift, dt, LIQUID_LIFT_SPRING);
    const liftRatio = Math.max(-0.06, Math.min(1.12, this.springLift.value / 100));

    if (allowLiquidJelly) {
      const baseBloomX = 1 + liftRatio * 0.035;
      const baseBloomY = 1 + liftRatio * 0.04;
      const strainNetX = this.springJellyX.value - this.springJellyY.value * 0.45;
      const strainNetY = this.springJellyY.value - this.springJellyX.value * 0.45;
      this.flightScaleX = Math.max(0.96, Math.min(1.08, baseBloomX * Math.exp(strainNetX)));
      this.flightScaleY = Math.max(0.96, Math.min(1.08, baseBloomY * Math.exp(strainNetY)));
      this.flightFloatY = -Math.max(0, liftRatio) * 2;
      this.lightX = 50 + Math.max(-34, Math.min(34, (velX / 900) * 34));
      this.lightY = 12 + Math.max(-10, Math.min(48, (velY / 900) * 36));
    } else {
      this.flightScaleX = this.isPressed && spec.enablePressCompress ? 0.99 : 1;
      this.flightScaleY = this.isPressed && spec.enablePressCompress ? 0.99 : 1;
      this.flightFloatY = 0;
      this.lightX = 50;
      this.lightY = 12;
    }

    const geometrySettled =
      isElasticWrapAxisSettled(this.axisX, this.targetX, targetEndX) &&
      isElasticWrapAxisSettled(this.axisY, this.targetY, targetEndY);
    const jellySettled =
      isJellySpringSettled(this.springJellyX.value, 0, this.springJellyX.velocity) &&
      isJellySpringSettled(this.springJellyY.value, 0, this.springJellyY.velocity);

    if (
      this.isPressed &&
      geometrySettled &&
      jellySettled &&
      isSpringSettled(this.springLift.value, desiredLift, this.springLift.velocity)
    ) {
      this.syncThumbDom();
      return false;
    }

    const settled =
      !this.isPressed &&
      geometrySettled &&
      jellySettled &&
      isSpringSettled(this.springLift.value, 0, this.springLift.velocity);

    if (settled) {
      this.resetFlightVisuals();
      this.thumbX = this.targetX;
      this.thumbY = this.targetY;
      this.thumbW = this.targetW;
      this.thumbH = this.targetH;
      this.setStableBaseSize(this.targetW, this.targetH);
      this.syncThumbDom();
      return false;
    }
    this.syncThumbDom();
    return true;
  }

  stopRaf(): void {
    this.scheduler.stop();
    this.resetFlightVisuals();
    this.syncThumbDom();
  }

  invalidateHoverRectCache(): void {
    this.hoveredCardEl = null;
    this.hoveredCardRect = null;
  }

  handleWindowBlur(): void {
    this.invalidateHoverRectCache();
    if (this.isPressed) {
      this.handleCardPressEnd();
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

  handleCardPressStart(itemDisabled: boolean, event?: PointerEvent): void {
    this.keyboardFocusVisible = false;
    if (event && (event.pointerType === 'touch' || event.pointerType === 'pen')) {
      this.isTouchInteraction = true;
      this.invalidateHoverRectCache();
      const el = event.currentTarget as HTMLElement | null;
      if (el) {
        el.style.removeProperty('--lg-card-sheen-x');
        el.style.removeProperty('--lg-card-sheen-y');
      }
    }
    if (itemDisabled || !this.hasSelection || this.motionSpec.indicatorStrategy === 'instant') {
      return;
    }
    this.isPressed = true;
    if (this.isLiquidMode) {
      if (this.scheduler.isRunning()) {
        this.scheduler.resetClockOrigin();
      } else {
        this.scheduler.start();
      }
    } else if (this.motionSpec.enablePressCompress && !this.scheduler.isRunning()) {
      this.flightScaleX = 0.99;
      this.flightScaleY = 0.99;
      this.syncThumbDom();
    }
  }

  handleCardPressEnd(): void {
    if (!this.isPressed) return;
    this.isPressed = false;
    if (
      Math.abs(this.springLift.value) > 0.05 ||
      !isJellySpringSettled(this.springJellyX.value, 0, this.springJellyX.velocity) ||
      !isJellySpringSettled(this.springJellyY.value, 0, this.springJellyY.velocity)
    ) {
      if (this.scheduler.isRunning()) {
        this.scheduler.resetClockOrigin();
      } else {
        this.scheduler.start();
      }
    } else if (!this.scheduler.isRunning()) {
      this.flightScaleX = 1;
      this.flightScaleY = 1;
      this.syncThumbDom();
    }
  }

  handleCardPointerEnter(event: PointerEvent): void {
    if (event.pointerType === 'touch' || event.pointerType === 'pen') {
      this.isTouchInteraction = true;
      return;
    }
    this.isTouchInteraction = false;
    if (!this.motionSpec.enableMagneticHover) return;
    const el = event.currentTarget as HTMLElement | null;
    if (!el) return;
    this.hoveredCardEl = el;
    this.hoveredCardRect = el.getBoundingClientRect();
  }

  handleCardPointerLeave(event: PointerEvent): void {
    const el = event.currentTarget as HTMLElement | null;
    if (el) {
      el.style.removeProperty('--lg-card-sheen-x');
      el.style.removeProperty('--lg-card-sheen-y');
      if (this.hoveredCardEl === el) {
        this.invalidateHoverRectCache();
      }
    }
    this.handleCardPressEnd();
  }

  handleCardPointerMove(event: PointerEvent): void {
    if (event.pointerType === 'touch' || event.pointerType === 'pen') {
      this.isTouchInteraction = true;
      return;
    }
    this.isTouchInteraction = false;
    if (!this.motionSpec.enableMagneticHover) return;
    const el = event.currentTarget as HTMLElement | null;
    if (!el) return;
    // 复用 pointerenter 缓存的卡片矩形，悬停滑移零同步布局回流
    let rect = this.hoveredCardEl === el ? this.hoveredCardRect : null;
    if (!rect) {
      rect = el.getBoundingClientRect();
      this.hoveredCardEl = el;
      this.hoveredCardRect = rect;
    }
    if (rect.width <= 0 || rect.height <= 0) return;
    const xPct = Math.max(0, Math.min(100, ((event.clientX - rect.left) / rect.width) * 100));
    const yPct = Math.max(0, Math.min(100, ((event.clientY - rect.top) / rect.height) * 100));
    el.style.setProperty('--lg-card-sheen-x', `${xPct.toFixed(1)}%`);
    el.style.setProperty('--lg-card-sheen-y', `${yPct.toFixed(1)}%`);
  }

  handleGridKeydown(event: KeyboardEvent): void {
    if (
      event.key === 'Tab' ||
      event.key === 'ArrowLeft' ||
      event.key === 'ArrowRight' ||
      event.key === 'ArrowUp' ||
      event.key === 'ArrowDown' ||
      event.key === 'Enter' ||
      event.key === ' '
    ) {
      this.keyboardFocusVisible = true;
    }
  }

  handleGridFocusOut(event: FocusEvent): void {
    const gridEl = this.cfg.getGridEl();
    const next = event.relatedTarget;
    if (!gridEl || !(next instanceof Node) || !gridEl.contains(next)) {
      this.keyboardFocusVisible = false;
    }
  }

  private snapTo(rect: CardRect): void {
    this.stopRaf();
    this.axisX = createElasticWrapAxisState(rect.x, rect.x + rect.w);
    this.axisY = createElasticWrapAxisState(rect.y, rect.y + rect.h);
    this.targetX = rect.x;
    this.targetY = rect.y;
    this.targetW = rect.w;
    this.targetH = rect.h;
    this.thumbX = rect.x;
    this.thumbY = rect.y;
    this.thumbW = rect.w;
    this.thumbH = rect.h;
    this.setStableBaseSize(rect.w, rect.h);
    this.thumbRadius = rect.radius;
    this.syncThumbDom();
  }

  private readCardsSnapshot(): CardRect[] | null {
    const gridEl = this.cfg.getGridEl();
    if (!gridEl) return null;
    const gridBox = gridEl.getBoundingClientRect();
    if (gridBox.width <= 0 || gridBox.height <= 0) return null;

    const items = this.cfg.getItems();
    const cardEls = this.cfg.getCardEls();
    let sharedRadius = 'var(--studio-radius-inner, 16px)';
    if (typeof window !== 'undefined' && typeof getComputedStyle === 'function') {
      for (let i = 0; i < items.length; i += 1) {
        const firstBtn = cardEls[i];
        if (firstBtn) {
          sharedRadius = getComputedStyle(firstBtn).borderRadius || sharedRadius;
          break;
        }
      }
    }

    const next: CardRect[] = [];
    for (let i = 0; i < items.length; i += 1) {
      const btn = cardEls[i];
      if (!btn) {
        next.push({ x: 0, y: 0, w: 0, h: 0, radius: sharedRadius });
        continue;
      }
      const r = btn.getBoundingClientRect();
      next.push({
        x: r.left - gridBox.left,
        y: r.top - gridBox.top,
        w: r.width,
        h: r.height,
        radius: sharedRadius,
      });
    }
    return next;
  }

  private applyCardsSnapshot(next: CardRect[], snapIfIdle = false): boolean {
    this.cardRects = next;
    this.geometryDirty = false;

    const activeRect = this.activeIdx >= 0 ? this.cardRects[this.activeIdx] : null;
    if (!activeRect || activeRect.w <= 0 || activeRect.h <= 0) return false;

    this.measuredReady = true;
    if (!this.initializedSnap || this.motionSpec.indicatorStrategy === 'instant') {
      this.initializedSnap = true;
      this.snapTo(activeRect);
    } else if (snapIfIdle) {
      this.targetX = activeRect.x;
      this.targetY = activeRect.y;
      this.targetW = activeRect.w;
      this.targetH = activeRect.h;
      this.thumbRadius = activeRect.radius;
      if (!this.scheduler.isRunning()) {
        this.snapTo(activeRect);
      }
    }
    return true;
  }

  scheduleBatchedMeasure(snapIfIdle: boolean, afterMeasure?: () => void, deferToRaf = false): void {
    this.cancelPendingMeasure?.();
    const schedulerFn = deferToRaf ? scheduleRafBatchMeasure : scheduleBatchMeasure;
    this.cancelPendingMeasure = schedulerFn(
      () => this.readCardsSnapshot(),
      (next) => {
        this.cancelPendingMeasure = null;
        if (next) {
          this.applyCardsSnapshot(next, snapIfIdle);
        }
        afterMeasure?.();
      },
    );
  }

  private flyToIndex(idx: number): void {
    const rect = this.cardRects[idx];
    if (!rect || rect.w <= 0 || rect.h <= 0) return;
    this.targetX = rect.x;
    this.targetY = rect.y;
    this.targetW = rect.w;
    this.targetH = rect.h;
    this.setStableBaseSize(rect.w, rect.h);
    this.thumbRadius = rect.radius;

    if (
      !this.initializedSnap ||
      this.motionSpec.indicatorStrategy === 'instant' ||
      typeof window === 'undefined'
    ) {
      this.initializedSnap = true;
      this.snapTo(rect);
      return;
    }
    const dist = Math.hypot(
      this.targetX - this.axisX.start.value,
      this.targetY - this.axisY.start.value,
    );
    if (dist < 0.25 && !this.scheduler.isRunning()) {
      this.snapTo(rect);
      return;
    }
    this.isFlying = true;
    if (this.scheduler.isRunning()) {
      this.scheduler.resetClockOrigin();
    } else {
      this.scheduler.start();
    }
  }

  syncSelectionEffect(): void {
    if (!this.cfg.getGridEl()) return;
    if (!this.isViewActiveNow()) {
      this.needsSyncOnVisible = true;
      return;
    }
    if (this.needsSyncOnVisible) {
      this.needsSyncOnVisible = false;
      this.geometryDirty = true;
      if (!this.hasSelection) {
        this.stopRaf();
        return;
      }
      this.scheduleBatchedMeasure(true);
      return;
    }
    if (!this.hasSelection) {
      this.stopRaf();
      return;
    }
    if (!this.initializedSnap) {
      this.scheduleBatchedMeasure(true);
      return;
    }
    if (this.geometryDirty || this.cardRects.length !== this.cfg.getItems().length) {
      this.scheduleBatchedMeasure(false, () => {
        this.flyToIndex(this.activeIdx);
      });
      return;
    }
    this.flyToIndex(this.activeIdx);
  }

  mount(): () => void {
    if (this.isViewActiveNow()) {
      this.scheduleBatchedMeasure(true);
    } else {
      this.needsSyncOnVisible = true;
    }

    const onWindowBlur = (): void => {
      this.handleWindowBlur();
    };
    const onVisibilityChange = (): void => {
      this.handleVisibilityChange();
    };
    const onInvalidateHover = (): void => {
      this.invalidateHoverRectCache();
    };
    if (typeof window !== 'undefined') {
      window.addEventListener('blur', onWindowBlur);
      window.addEventListener('resize', onInvalidateHover, { passive: true });
      window.addEventListener('scroll', onInvalidateHover, { capture: true, passive: true });
    }
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVisibilityChange);
    }

    let ro: ResizeObserver | null = null;
    const gridEl = this.cfg.getGridEl();
    if (typeof ResizeObserver !== 'undefined' && gridEl) {
      ro = new ResizeObserver(() => {
        this.invalidateHoverRectCache();
        this.geometryDirty = true;
        if (!this.isViewActiveNow()) {
          this.needsSyncOnVisible = true;
          return;
        }
        this.scheduleBatchedMeasure(true, undefined, this.initializedSnap);
      });
      ro.observe(gridEl);
    }

    return () => {
      this.cancelPendingMeasure?.();
      this.cancelPendingMeasure = null;
      this.invalidateHoverRectCache();
      this.stopRaf();
      ro?.disconnect();
      if (typeof window !== 'undefined') {
        window.removeEventListener('blur', onWindowBlur);
        window.removeEventListener('resize', onInvalidateHover);
        window.removeEventListener('scroll', onInvalidateHover, true);
      }
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', onVisibilityChange);
      }
    };
  }
}

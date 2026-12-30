import { scheduleBatchMeasure } from '../batch-measure';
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
  getCardEls: () => ReadonlyArray<HTMLButtonElement | null>;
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
  thumbX = $state(0);
  thumbY = $state(0);
  thumbW = $state(0);
  thumbH = $state(0);
  thumbRadius = $state('var(--studio-radius-inner, 16px)');
  flightScaleX = $state(1);
  flightScaleY = $state(1);
  flightFloatY = $state(0);
  lightX = $state(50);
  lightY = $state(12);

  materialSpec = $derived(surfaceMaterialRegistry.resolve(glassStore.mode));
  motionSpec = $derived(motionStore.effectiveSpec);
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
  private cancelPendingMeasure: (() => void) | null = null;

  constructor(cfg: LiquidCardControllerConfig<T>) {
    this.cfg = cfg;
    this.scheduler = createDualClockScheduler({
      onStep: (dt, _source, elapsedMs) => this.stepFrame(dt, elapsedMs),
    });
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
      return false;
    }
    return true;
  }

  stopRaf(): void {
    this.scheduler.stop();
    this.resetFlightVisuals();
  }

  handleVisibilityChange(): void {
    if (this.scheduler.isRunning()) {
      this.scheduler.nudge();
    }
  }

  handleCardPressStart(itemDisabled: boolean): void {
    this.keyboardFocusVisible = false;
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
    }
  }

  handleCardPointerMove(event: PointerEvent): void {
    if (!this.motionSpec.enableMagneticHover) return;
    const el = event.currentTarget as HTMLElement | null;
    if (!el) return;
    const rect = el.getBoundingClientRect();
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
    this.thumbRadius = rect.radius;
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

  scheduleBatchedMeasure(snapIfIdle: boolean, afterMeasure?: () => void): void {
    this.cancelPendingMeasure?.();
    this.cancelPendingMeasure = scheduleBatchMeasure(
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
    this.scheduleBatchedMeasure(true);
    let ro: ResizeObserver | null = null;
    const gridEl = this.cfg.getGridEl();
    if (typeof ResizeObserver !== 'undefined' && gridEl) {
      ro = new ResizeObserver(() => {
        this.geometryDirty = true;
        this.scheduleBatchedMeasure(true);
      });
      ro.observe(gridEl);
    }

    return () => {
      this.cancelPendingMeasure?.();
      this.cancelPendingMeasure = null;
      this.stopRaf();
      ro?.disconnect();
    };
  }
}

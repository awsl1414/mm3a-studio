import {
  captureOpticalLabScene,
  type GlThemeContext,
  type LiquidGlassGlEngine,
  type OpticalEngineKind,
  resolveGlOpticalProfile,
  resolveGlThemeContext,
  resolveOpticalLabDpr,
  scheduleDoubleRafTask,
} from '../liquid-glass-gl';
import {
  applyRubberBand,
  computeJellyImpactImpulse,
  createDualClockScheduler,
  isJellySpringSettled,
  isSpringSettled,
  LIQUID_DRAG_SPRING,
  LIQUID_JELLY_SPRING,
  LIQUID_LIFT_SPRING,
  LIQUID_POSITION_SPRING,
  MAX_NON_DRAG_ANIMATION_MS,
  stepJellySpring1D,
  stepSpring1D,
} from '../spring-physics';
import { glassStore } from '../stores';
import { motionStore } from '../stores/motion.svelte';
import { surfaceMaterialRegistry } from '../visual/material-registry';

export const LOUPE_W = 148;
export const LOUPE_H = 66;
export const LOUPE_MARGIN = 10;

const SUPPORTS_WEBGL2 =
  typeof window !== 'undefined' && typeof window.WebGL2RenderingContext !== 'undefined';

export interface GlassLabGlEngineOptions {
  onEngineStateChange?: (engine: OpticalEngineKind, ready: boolean) => void;
  onContextRestored?: () => void;
  onCanvasResetNeeded?: () => void;
}

export interface GlassLabControllerConfig {
  getActive: () => boolean;
  getStageEl: () => HTMLDivElement | null;
  getGlCanvasEl: () => HTMLCanvasElement | null;
  createGlEngine: (
    canvas: HTMLCanvasElement,
    options: GlassLabGlEngineOptions,
  ) => LiquidGlassGlEngine;
}

/**
 * 设置页交互式光学实验室控制器：
 * 管理 WebGL2 双 rAF 延后初始化、保活可见态休眠（零上下文销毁）、可拖曳透镜弹簧物理与材质样式解析。
 */
export class GlassLabController {
  canvasKey = $state(0);
  stageW = $state(280);
  stageH = $state(148);
  loupeX = $state(74);
  loupeY = $state(40);
  loupeScaleX = $state(1);
  loupeScaleY = $state(1);
  loupeDragging = $state(false);
  reducedTransparency = $state(false);
  opticalEngine = $state<OpticalEngineKind>(SUPPORTS_WEBGL2 ? 'webgl2' : 'css-fallback');
  glReady = $state(false);
  glErrors = $state(0);

  materialSpec = $derived(surfaceMaterialRegistry.resolve(glassStore.mode));
  allowWebGlLoupe = $derived(this.materialSpec.supportsRefraction && !this.reducedTransparency);
  effectiveOpticalEngine = $derived<OpticalEngineKind>(
    this.allowWebGlLoupe && this.opticalEngine === 'webgl2' ? 'webgl2' : 'css-fallback',
  );
  isWebGlLoupeActive = $derived(
    this.allowWebGlLoupe && this.opticalEngine === 'webgl2' && this.glReady,
  );

  private readonly cfg: GlassLabControllerConfig;
  private readonly scheduler: ReturnType<typeof createDualClockScheduler>;
  private springX = { value: 74, velocity: 0 };
  private springY = { value: 40, velocity: 0 };
  private springLift = { value: 0, velocity: 0 };
  private springJellyX = { value: 0, velocity: 0 };
  private springJellyY = { value: 0, velocity: 0 };
  private prevVelX = 0;
  private prevVelY = 0;
  private targetX = 74;
  private targetY = 40;
  private dragPointerId: number | null = null;
  private grabOffsetX = LOUPE_W * 0.5;
  private grabOffsetY = LOUPE_H * 0.5;

  private glEngine: LiquidGlassGlEngine | null = null;
  private sceneDirty = true;
  private glInitialized = false;
  private glInitScheduled = false;
  private syncScheduled = false;
  private uniformRedrawScheduled = false;
  private isIntersecting = false;
  private stageMeasuredOnce = false;
  private canvasResetScheduled = false;
  private canvasResetTimer: ReturnType<typeof setTimeout> | null = null;
  private cachedStageBox: DOMRect | null = null;
  private raf1Id: number | null = null;
  private raf2Id: number | null = null;
  private syncRafId: number | null = null;
  private uniformRafId: number | null = null;
  private sceneRecaptureCancel: (() => void) | null = null;
  private cachedDpr = 1;
  private cachedThemeCtx: GlThemeContext = {
    isDark: false,
    isVdsf: false,
    accentRgb: [0.0, 0.45, 0.86],
  };

  constructor(cfg: GlassLabControllerConfig) {
    this.cfg = cfg;
    this.scheduler = createDualClockScheduler({
      onStep: (dt, _source, elapsedMs) => this.stepLoupeFrame(dt, elapsedMs),
    });
  }

  private cancelPendingSceneRecapture(): void {
    this.sceneRecaptureCancel?.();
    this.sceneRecaptureCancel = null;
  }

  private cancelPendingGlInit(): void {
    if (this.raf1Id !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(this.raf1Id);
      this.raf1Id = null;
    }
    if (this.raf2Id !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(this.raf2Id);
      this.raf2Id = null;
    }
    if (this.syncRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(this.syncRafId);
      this.syncRafId = null;
    }
    if (this.uniformRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(this.uniformRafId);
      this.uniformRafId = null;
    }
    this.cancelPendingSceneRecapture();
    this.syncScheduled = false;
    this.uniformRedrawScheduled = false;
    this.glInitScheduled = false;
  }

  private initializeGlEngineNow(): void {
    this.cancelPendingGlInit();
    const glCanvasEl = this.cfg.getGlCanvasEl();
    const stageEl = this.cfg.getStageEl();
    if (
      this.glInitialized ||
      !this.cfg.getActive() ||
      !this.allowWebGlLoupe ||
      !glCanvasEl ||
      !stageEl
    ) {
      return;
    }
    if (!this.glEngine) {
      this.glEngine = this.cfg.createGlEngine(glCanvasEl, {
        onEngineStateChange: (nextEngine, ready) => {
          if (!this.cfg.getActive()) return;
          this.opticalEngine = nextEngine;
          this.glReady = ready;
        },
        onContextRestored: () => {
          this.sceneDirty = true;
          this.scheduleLabSync();
        },
        onCanvasResetNeeded: () => {
          if (this.canvasResetScheduled) return;
          this.canvasResetScheduled = true;
          const runReset = (): void => {
            this.canvasResetTimer = null;
            // 若其它段控件正处于液滴飞行期，延后重建 <canvas>，严禁在飞行帧同步拆建引发乒乓驱逐与 MajorGC
            if (this.glEngine?.hasOtherActiveSlots()) {
              this.canvasResetTimer = setTimeout(runReset, 220);
              return;
            }
            this.canvasResetScheduled = false;
            this.glEngine?.destroy();
            this.glEngine = null;
            this.glInitialized = false;
            this.sceneDirty = true;
            this.canvasKey += 1;
            this.scheduleDeferredGlInit();
          };
          if (this.glEngine?.hasOtherActiveSlots()) {
            this.canvasResetTimer = setTimeout(runReset, 220);
          } else {
            queueMicrotask(runReset);
          }
        },
      });
    }
    this.glInitialized = true;
    this.sceneDirty = true;
    this.scheduleLabSync();
  }

  private scheduleDeferredGlInit(): void {
    if (
      this.glInitialized ||
      this.glInitScheduled ||
      !this.cfg.getActive() ||
      !this.allowWebGlLoupe ||
      !this.isIntersecting ||
      !this.cfg.getGlCanvasEl() ||
      !this.cfg.getStageEl()
    ) {
      return;
    }
    if (typeof window === 'undefined' || typeof requestAnimationFrame !== 'function') {
      this.initializeGlEngineNow();
      return;
    }
    this.glInitScheduled = true;
    this.raf1Id = requestAnimationFrame(() => {
      this.raf1Id = null;
      this.raf2Id = requestAnimationFrame(() => {
        this.raf2Id = null;
        this.glInitScheduled = false;
        if (
          !this.cfg.getActive() ||
          !this.allowWebGlLoupe ||
          !this.isIntersecting ||
          !this.cfg.getGlCanvasEl() ||
          !this.cfg.getStageEl()
        ) {
          return;
        }
        this.initializeGlEngineNow();
      });
    });
  }

  private runLabSyncNow(): void {
    if (
      !this.cfg.getActive() ||
      !this.allowWebGlLoupe ||
      !this.glInitialized ||
      !this.glEngine ||
      !this.cfg.getStageEl() ||
      !this.cfg.getGlCanvasEl() ||
      this.stageW <= 0 ||
      this.stageH <= 0
    ) {
      return;
    }
    if (this.sceneDirty || !this.glEngine.hasTextures) {
      if (!this.captureLabTexture()) return;
    }
    this.renderLoupeGlFrame();
    if (!this.loupeDragging && !this.scheduler.isRunning()) {
      this.glEngine.setActive(false);
    }
  }

  private scheduleLabSync(): void {
    if (
      this.syncScheduled ||
      !this.cfg.getActive() ||
      !this.allowWebGlLoupe ||
      !this.glInitialized ||
      !this.glEngine ||
      !this.cfg.getStageEl() ||
      !this.cfg.getGlCanvasEl() ||
      this.stageW <= 0 ||
      this.stageH <= 0
    ) {
      return;
    }
    this.syncScheduled = true;
    const runSync = (): void => {
      this.syncRafId = null;
      this.syncScheduled = false;
      this.runLabSyncNow();
    };
    // 安排在下一动画帧执行场景捕获与 blit，严禁在 onclick 微任务内同步读取 DOMRect 触发 forced layout。
    if (typeof requestAnimationFrame === 'function') {
      this.syncRafId = requestAnimationFrame(runSync);
    } else {
      queueMicrotask(runSync);
    }
  }

  private captureLabTexture(): boolean {
    const stageEl = this.cfg.getStageEl();
    const glCanvasEl = this.cfg.getGlCanvasEl();
    if (
      !this.cfg.getActive() ||
      !this.allowWebGlLoupe ||
      !stageEl ||
      !glCanvasEl ||
      !this.glEngine
    ) {
      return false;
    }
    if (!this.glEngine.ensureAcquired(this.loupeDragging || this.scheduler.isRunning())) {
      this.opticalEngine = 'css-fallback';
      this.glReady = false;
      return false;
    }
    this.cachedDpr = resolveOpticalLabDpr();
    this.cachedThemeCtx = resolveGlThemeContext(stageEl, 'var(--color-accent-cyan)');
    const captured = captureOpticalLabScene(stageEl, this.cachedDpr);
    if (!captured) return false;
    const ok = this.glEngine.uploadSingleTexture(captured.canvas);
    this.glErrors = this.glEngine.glErrors;
    if (ok) {
      this.sceneDirty = false;
      this.opticalEngine = this.glEngine.engine;
      this.glReady = this.glEngine.ready;
    }
    return ok;
  }

  private renderLoupeGlFrame(): void {
    const glCanvasEl = this.cfg.getGlCanvasEl();
    if (
      !this.cfg.getActive() ||
      !this.allowWebGlLoupe ||
      !this.glEngine ||
      !glCanvasEl ||
      this.stageW <= 0 ||
      this.stageH <= 0
    ) {
      this.glEngine?.setActive(false);
      return;
    }
    if (!this.glEngine.ensureAcquired(this.loupeDragging || this.scheduler.isRunning())) {
      this.opticalEngine = 'css-fallback';
      this.glReady = false;
      return;
    }
    if (this.sceneDirty || !this.glEngine.hasTextures) {
      if (!this.captureLabTexture()) return;
    }

    const velNormX = Math.max(-1, Math.min(1, this.springX.velocity / 1450));
    const velNormY = Math.max(-1, Math.min(1, this.springY.velocity / 1450));
    const speedNorm = Math.min(1, Math.hypot(velNormX, velNormY));
    const liftNorm = Math.max(0.35, Math.min(1.15, 0.45 + (this.springLift.value / 100) * 0.65));
    const motionEnergy = Math.min(1, Math.max(this.loupeDragging ? 0.85 : 0.45, speedNorm));
    const profile = resolveGlOpticalProfile(
      'loupe',
      this.cachedThemeCtx.isDark,
      this.cachedThemeCtx.isVdsf,
      speedNorm,
    );

    const halfW = LOUPE_W * 0.5 * this.loupeScaleX;
    const halfH = LOUPE_H * 0.5 * this.loupeScaleY;

    const ok = this.glEngine.renderFrame({
      canvasWidthCss: this.stageW,
      canvasHeightCss: this.stageH,
      dpr: this.cachedDpr,
      dropletCenterX: this.loupeX + LOUPE_W * 0.5,
      dropletCenterY: this.loupeY + LOUPE_H * 0.5,
      dropletHalfW: halfW,
      dropletHalfH: halfH,
      cornerRadius: Math.min(halfW, halfH),
      alpha: 1,
      lift: liftNorm,
      motionEnergy,
      velocityNormX: velNormX,
      velocityNormY: velNormY,
      intensity: glassStore.intensity,
      isDark: this.cachedThemeCtx.isDark,
      isVdsf: this.cachedThemeCtx.isVdsf,
      accentRgb: this.cachedThemeCtx.accentRgb,
      bevelRatio: profile.bevelRatio,
      glassThickness: profile.glassThickness,
      domeMagnify: profile.domeMagnify,
      dispersionGain: profile.dispersionGain,
    });

    this.glErrors = this.glEngine.glErrors;
    if (!ok) {
      this.opticalEngine = 'css-fallback';
      this.glReady = false;
    }
  }

  private stepLoupeFrame(dt: number, elapsedMs: number): boolean {
    if (!this.loupeDragging && elapsedMs >= MAX_NON_DRAG_ANIMATION_MS) {
      this.springX = { value: this.targetX, velocity: 0 };
      this.springY = { value: this.targetY, velocity: 0 };
      this.springLift = { value: 0, velocity: 0 };
      this.springJellyX = { value: 0, velocity: 0 };
      this.springJellyY = { value: 0, velocity: 0 };
      this.prevVelX = 0;
      this.prevVelY = 0;
      this.loupeX = this.targetX;
      this.loupeY = this.targetY;
      this.loupeScaleX = 1;
      this.loupeScaleY = 1;
      this.renderLoupeGlFrame();
      this.glEngine?.setActive(false);
      return false;
    }

    const posCfg = this.loupeDragging
      ? LIQUID_DRAG_SPRING
      : motionStore.effectiveSpec.indicatorStrategy === 'smooth-spring'
        ? motionStore.effectiveSpec.leadingEdgeSpring
        : LIQUID_POSITION_SPRING;
    this.springX = stepSpring1D(this.springX, this.targetX, dt, posCfg);
    this.springY = stepSpring1D(this.springY, this.targetY, dt, posCfg);
    this.loupeX = this.springX.value;
    this.loupeY = this.springY.value;

    const allowJelly =
      this.materialSpec.supportsRefraction &&
      motionStore.effectiveSpec.indicatorStrategy !== 'instant';
    if (allowJelly) {
      const impX = computeJellyImpactImpulse(
        this.prevVelX,
        this.springX.velocity,
        dt,
        glassStore.mode,
        false,
      );
      const impY = computeJellyImpactImpulse(
        this.prevVelY,
        this.springY.velocity,
        dt,
        glassStore.mode,
        false,
      );
      if (impX !== 0) {
        this.springJellyX = {
          value: this.springJellyX.value,
          velocity: Math.max(-7.5, Math.min(7.5, this.springJellyX.velocity + impX * 0.5)),
        };
      }
      if (impY !== 0) {
        this.springJellyY = {
          value: this.springJellyY.value,
          velocity: Math.max(-7.5, Math.min(7.5, this.springJellyY.velocity + impY * 0.5)),
        };
      }
      const targetJX = Math.min(0.11, (Math.abs(this.springX.velocity) / 1450) * 0.11);
      const targetJY = Math.min(0.11, (Math.abs(this.springY.velocity) / 1450) * 0.11);
      this.springJellyX = stepJellySpring1D(this.springJellyX, targetJX, dt, LIQUID_JELLY_SPRING);
      this.springJellyY = stepJellySpring1D(this.springJellyY, targetJY, dt, LIQUID_JELLY_SPRING);
      this.springLift = stepSpring1D(
        this.springLift,
        this.loupeDragging ? 100 : 0,
        dt,
        LIQUID_LIFT_SPRING,
      );

      const liftRatio = Math.max(-0.05, Math.min(1.1, this.springLift.value / 100));
      const baseScale = 1 + liftRatio * 0.055;
      const netX = this.springJellyX.value - this.springJellyY.value * 0.45;
      const netY = this.springJellyY.value - this.springJellyX.value * 0.45;
      this.loupeScaleX = Math.max(0.94, Math.min(1.16, baseScale * Math.exp(netX)));
      this.loupeScaleY = Math.max(0.94, Math.min(1.16, baseScale * Math.exp(netY)));
    } else {
      this.springLift = { value: 0, velocity: 0 };
      this.springJellyX = { value: 0, velocity: 0 };
      this.springJellyY = { value: 0, velocity: 0 };
      this.loupeScaleX = 1;
      this.loupeScaleY = 1;
    }
    this.prevVelX = this.springX.velocity;
    this.prevVelY = this.springY.velocity;

    this.renderLoupeGlFrame();

    const settled =
      !this.loupeDragging &&
      isSpringSettled(this.springX.value, this.targetX, this.springX.velocity) &&
      isSpringSettled(this.springY.value, this.targetY, this.springY.velocity) &&
      isSpringSettled(this.springLift.value, 0, this.springLift.velocity) &&
      isJellySpringSettled(this.springJellyX.value, 0, this.springJellyX.velocity) &&
      isJellySpringSettled(this.springJellyY.value, 0, this.springJellyY.velocity);
    if (settled) {
      this.loupeX = this.targetX;
      this.loupeY = this.targetY;
      this.loupeScaleX = 1;
      this.loupeScaleY = 1;
      this.prevVelX = 0;
      this.prevVelY = 0;
      this.renderLoupeGlFrame();
      this.glEngine?.setActive(false);
      return false;
    }
    return true;
  }

  getStageBounds(): { minX: number; maxX: number; minY: number; maxY: number } {
    return {
      minX: LOUPE_MARGIN,
      maxX: Math.max(LOUPE_MARGIN, this.stageW - LOUPE_W - LOUPE_MARGIN),
      minY: LOUPE_MARGIN,
      maxY: Math.max(LOUPE_MARGIN, this.stageH - LOUPE_H - LOUPE_MARGIN),
    };
  }

  centerLoupe(instant = false): void {
    const b = this.getStageBounds();
    this.targetX = b.minX + (b.maxX - b.minX) * 0.58;
    this.targetY = b.minY + (b.maxY - b.minY) * 0.5;
    if (instant || motionStore.effectiveSpec.indicatorStrategy === 'instant') {
      this.scheduler.stop();
      this.springX = { value: this.targetX, velocity: 0 };
      this.springY = { value: this.targetY, velocity: 0 };
      this.springLift = { value: 0, velocity: 0 };
      this.springJellyX = { value: 0, velocity: 0 };
      this.springJellyY = { value: 0, velocity: 0 };
      this.loupeX = this.targetX;
      this.loupeY = this.targetY;
      this.loupeScaleX = 1;
      this.loupeScaleY = 1;
      this.renderLoupeGlFrame();
      return;
    }
    this.ensureLoupeRaf();
  }

  private ensureLoupeRaf(): void {
    if (typeof window === 'undefined') return;
    if (this.scheduler.isRunning()) {
      this.scheduler.resetClockOrigin();
    } else {
      this.scheduler.start();
    }
  }

  handleVisibilityChange(): void {
    if (this.scheduler.isRunning()) {
      this.scheduler.nudge();
    }
  }

  handleLoupePointerDown(event: PointerEvent): void {
    const stageEl = this.cfg.getStageEl();
    if (event.button !== 0 || !stageEl) return;
    if (this.allowWebGlLoupe && this.cfg.getActive() && !this.glInitialized) {
      this.initializeGlEngineNow();
    }
    const box = stageEl.getBoundingClientRect();
    this.cachedStageBox = box;
    const relX = event.clientX - box.left;
    const relY = event.clientY - box.top;
    this.grabOffsetX = relX - this.springX.value;
    this.grabOffsetY = relY - this.springY.value;
    this.dragPointerId = event.pointerId;
    this.loupeDragging = true;
    try {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    } catch {
      // 静默兼容无 pointer capture 环境
    }
    this.ensureLoupeRaf();
  }

  handleLoupePointerMove(event: PointerEvent): void {
    const stageEl = this.cfg.getStageEl();
    if (!this.loupeDragging || event.pointerId !== this.dragPointerId || !stageEl) return;
    const box = this.cachedStageBox ?? stageEl.getBoundingClientRect();
    const desiredX = event.clientX - box.left - this.grabOffsetX;
    const desiredY = event.clientY - box.top - this.grabOffsetY;
    const b = this.getStageBounds();

    if (desiredX < b.minX) {
      this.targetX = b.minX + applyRubberBand(desiredX - b.minX);
    } else if (desiredX > b.maxX) {
      this.targetX = b.maxX + applyRubberBand(desiredX - b.maxX);
    } else {
      this.targetX = desiredX;
    }

    if (desiredY < b.minY) {
      this.targetY = b.minY + applyRubberBand(desiredY - b.minY);
    } else if (desiredY > b.maxY) {
      this.targetY = b.maxY + applyRubberBand(desiredY - b.maxY);
    } else {
      this.targetY = desiredY;
    }

    if (motionStore.effectiveSpec.indicatorStrategy === 'instant') {
      this.loupeX = Math.max(b.minX, Math.min(b.maxX, desiredX));
      this.loupeY = Math.max(b.minY, Math.min(b.maxY, desiredY));
      this.springX = { value: this.loupeX, velocity: 0 };
      this.springY = { value: this.loupeY, velocity: 0 };
      this.renderLoupeGlFrame();
      return;
    }
    this.ensureLoupeRaf();
  }

  handleLoupePointerUp(event: PointerEvent): void {
    if (!this.loupeDragging || event.pointerId !== this.dragPointerId) return;
    this.loupeDragging = false;
    this.dragPointerId = null;
    this.cachedStageBox = null;
    try {
      const el = event.currentTarget as HTMLElement;
      if (el.hasPointerCapture(event.pointerId)) {
        el.releasePointerCapture(event.pointerId);
      }
    } catch {
      // 忽略已释放指针异常
    }
    const b = this.getStageBounds();
    this.targetX = Math.max(b.minX, Math.min(b.maxX, this.targetX));
    this.targetY = Math.max(b.minY, Math.min(b.maxY, this.targetY));
    if (motionStore.effectiveSpec.indicatorStrategy === 'instant') {
      this.loupeX = this.targetX;
      this.loupeY = this.targetY;
      this.springX = { value: this.targetX, velocity: 0 };
      this.springY = { value: this.targetY, velocity: 0 };
      this.renderLoupeGlFrame();
    } else {
      this.ensureLoupeRaf();
    }
  }

  handleLoupeKeydown(event: KeyboardEvent): void {
    const b = this.getStageBounds();
    const step = 14;
    if (event.key === 'ArrowLeft') {
      event.preventDefault();
      this.targetX = Math.max(b.minX, this.targetX - step);
      this.ensureLoupeRaf();
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      this.targetX = Math.min(b.maxX, this.targetX + step);
      this.ensureLoupeRaf();
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      this.targetY = Math.max(b.minY, this.targetY - step);
      this.ensureLoupeRaf();
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      this.targetY = Math.min(b.maxY, this.targetY + step);
      this.ensureLoupeRaf();
    } else if (event.key === 'Home') {
      event.preventDefault();
      this.centerLoupe(false);
    }
  }

  syncActiveEffect(isActive: boolean, allow: boolean): void {
    if (!isActive || !allow) {
      this.cancelPendingGlInit();
      this.scheduler.stop();
      // 离开设置页或关闭玻璃折射时收缩独立 WebGL2 帧缓冲与场景纹理至 1×1，
      // 立即释放 IOSurface 显存并维持 0 上下文丢失。
      if (this.glEngine?.releaseBackingStore()) {
        this.sceneDirty = true;
      }
      return;
    }
    if (!this.glInitialized) {
      this.scheduleDeferredGlInit();
    } else if (this.sceneDirty || !this.glEngine?.hasTextures) {
      this.scheduleLabSync();
    }
  }

  syncSceneDirtyEffect(allow: boolean): void {
    this.sceneDirty = true;
    this.cancelPendingSceneRecapture();
    if (this.syncRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(this.syncRafId);
      this.syncRafId = null;
    }
    this.syncScheduled = false;
    if (!allow || !this.cfg.getActive()) {
      this.glEngine?.setActive(false);
      return;
    }
    if (!this.glInitialized) {
      this.scheduleDeferredGlInit();
      return;
    }
    // 将 data-scheme / data-theme / glassMode 切换引发的 WebGL2 纹理重捕合并并推迟 2 个 VSync 帧，
    // 确保全页 CSS 令牌重绘与 texSubImage2D 显存上传错峰落地。
    this.sceneRecaptureCancel = scheduleDoubleRafTask(() => {
      this.sceneRecaptureCancel = null;
      this.runLabSyncNow();
    });
  }

  /**
   * 仅更新光感强度着色器 Uniform（`uIntensityScale`），严禁标脏背景纹理或重建 `<canvas>`，
   * 彻底杜绝在强度段控件飞行期间触发纹理重捕与 WebGL2 槽位互杀驱逐。
   */
  syncIntensityUniformEffect(allow: boolean): void {
    const engine = this.glEngine;
    if (
      !allow ||
      !this.cfg.getActive() ||
      !this.glInitialized ||
      !engine?.isReadyAndAcquired() ||
      !engine.hasTextures ||
      this.uniformRedrawScheduled
    ) {
      return;
    }
    this.uniformRedrawScheduled = true;
    const runRedraw = (): void => {
      this.uniformRafId = null;
      this.uniformRedrawScheduled = false;
      const liveEngine = this.glEngine;
      if (
        !this.cfg.getActive() ||
        !this.allowWebGlLoupe ||
        !liveEngine?.isReadyAndAcquired() ||
        !liveEngine.hasTextures
      ) {
        return;
      }
      this.renderLoupeGlFrame();
      if (!this.loupeDragging && !this.scheduler.isRunning()) {
        liveEngine.setActive(false);
      }
    };
    if (typeof requestAnimationFrame === 'function') {
      this.uniformRafId = requestAnimationFrame(runRedraw);
    } else {
      queueMicrotask(runRedraw);
    }
  }

  mount(): () => void {
    const mqTransparency =
      typeof window !== 'undefined' && typeof window.matchMedia === 'function'
        ? window.matchMedia('(prefers-reduced-transparency: reduce)')
        : null;
    this.reducedTransparency = mqTransparency?.matches ?? false;
    const onTransparencyChange = (e: MediaQueryListEvent): void => {
      this.reducedTransparency = e.matches;
    };
    mqTransparency?.addEventListener('change', onTransparencyChange);

    const applyStageDimensions = (nextW: number, nextH: number): void => {
      if (nextW <= 0 || nextH <= 0) return;
      const sizeChanged =
        !this.stageMeasuredOnce ||
        Math.abs(nextW - this.stageW) > 0.5 ||
        Math.abs(nextH - this.stageH) > 0.5;
      if (!sizeChanged) return;

      this.stageW = nextW;
      this.stageH = nextH;
      const b = this.getStageBounds();
      if (!this.stageMeasuredOnce) {
        this.stageMeasuredOnce = true;
        this.targetX = b.minX + (b.maxX - b.minX) * 0.58;
        this.targetY = b.minY + (b.maxY - b.minY) * 0.5;
        this.springX = { value: this.targetX, velocity: 0 };
        this.springY = { value: this.targetY, velocity: 0 };
        this.loupeX = this.targetX;
        this.loupeY = this.targetY;
      } else if (!this.loupeDragging) {
        const clampedX = Math.max(b.minX, Math.min(b.maxX, this.springX.value));
        const clampedY = Math.max(b.minY, Math.min(b.maxY, this.springY.value));
        this.springX.value = clampedX;
        this.springY.value = clampedY;
        this.targetX = clampedX;
        this.targetY = clampedY;
        this.loupeX = clampedX;
        this.loupeY = clampedY;
      }

      this.sceneDirty = true;
      if (this.glInitialized) {
        this.scheduleLabSync();
      } else {
        this.scheduleDeferredGlInit();
      }
    };

    const stageEl = this.cfg.getStageEl();
    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined' && stageEl) {
      ro = new ResizeObserver((entries) => {
        const entry = entries[entries.length - 1];
        if (!entry) return;
        applyStageDimensions(entry.contentRect.width, entry.contentRect.height);
      });
      ro.observe(stageEl);
    } else if (stageEl) {
      const rect = stageEl.getBoundingClientRect();
      applyStageDimensions(rect.width, rect.height);
    }

    let io: IntersectionObserver | null = null;
    if (typeof IntersectionObserver !== 'undefined' && stageEl) {
      io = new IntersectionObserver(
        (entries) => {
          const entry = entries[entries.length - 1];
          const visible = Boolean(entry?.isIntersecting);
          this.isIntersecting = visible;
          if (!visible) {
            this.cancelPendingGlInit();
            this.glEngine?.setActive(false);
            return;
          }
          if (!this.glInitialized) {
            this.scheduleDeferredGlInit();
          } else if (this.cfg.getActive() && (this.sceneDirty || !this.glEngine?.hasTextures)) {
            this.scheduleLabSync();
          }
        },
        { threshold: 0.01 },
      );
      io.observe(stageEl);
    } else {
      this.isIntersecting = true;
      this.scheduleDeferredGlInit();
    }

    return () => {
      this.cancelPendingGlInit();
      if (this.canvasResetTimer !== null) {
        clearTimeout(this.canvasResetTimer);
        this.canvasResetTimer = null;
      }
      this.cachedStageBox = null;
      this.scheduler.stop();
      ro?.disconnect();
      io?.disconnect();
      mqTransparency?.removeEventListener('change', onTransparencyChange);
      this.glEngine?.destroy();
      this.glEngine = null;
      this.glInitialized = false;
    };
  }
}

import type { DropletMotionProfile } from '../spring-physics';
import type { GlassIntensity } from '../types';
import { captureSegmentSceneTextures } from './dom-capture';
import { LiquidGlassGlEngine } from './engine';
import {
  bindOverlayScrollSync,
  DropletTelemetryGate,
  measureTrackOverlayGeometry,
  resolveGlThemeContext,
  resolveTrackCornerRadiusPx,
  scheduleDeferredGlRecapture,
  scheduleIdleTask,
  smoothstep01,
} from './geometry';
import { OPTION_UNITS, resolveLensOpticalProfile } from './optical-constants';
import { sharedLiquidGlassRenderer } from './renderer';
import {
  type CanvasBleedMetrics,
  type GlThemeContext,
  isPinnedLiquidSlot,
  type LensMode,
  type OpticalEngineKind,
  type Rgb,
  type Rgba,
  resolveSharedOverlayDpr,
  shouldPreferCssDropletEngine,
} from './types';

export interface DropletCanvasFrame {
  /** 透镜中心（相对 trackEl 左上角，CSS px）。 */
  centerX: number;
  centerY: number;
  /** 透镜实时半宽与半高（含克制浮起与形变，CSS px）。 */
  halfW: number;
  halfH: number;
  /** 静息基线高度（CSS px，用于计算上游 `unit = restHeight / 80`）。 */
  restH?: number;
  /** 当前实时缩放倍率（供只读遥测属性同步）。 */
  scaleX: number;
  scaleY: number;
  /** 透镜覆层不透明度 [0, 1]，<= 0.001 时隐藏画布实现静息 0% GPU。 */
  alpha: number;
  /** 光学清透进度 [0, 1]（0 = 静息胶囊外观，1 = 全清透玻璃）。 */
  pressClear: number;
  /** 静息融合系数 [0, 1]（= 1 - pressClear，可选由 `restSync=false` 置 0）。 */
  frost: number;
  /** Z 轴浮升高度 [0, 1.15]。 */
  lift: number;
  motionEnergy: number;
  jellyEnergy: number;
  velocityNormX: number;
  velocityNormY: number;
  /** 可选上游 `tabLens` 参数（阶段 2 `MobileBottomDock` 消费）。 */
  tabMode?: { lift: number; size: number; zoom: number; pxScale?: number } | null;
  /** 可选整栏橡胶过拉时覆层画布的视口跟随偏移（CSS px）。 */
  overlayShiftX?: number;
  overlayShiftY?: number;
}

export interface DropletTelemetrySnapshot {
  engine: OpticalEngineKind;
  glActive: boolean;
  alpha: number;
  scaleX: number;
  scaleY: number;
  dispersionGain: number;
  jellyEnergy: number;
  ready: boolean;
  glErrors: number;
}

export interface DropletLifecycleHost {
  getTrackEl: () => HTMLElement | null;
  getButtonEls: () => ReadonlyArray<HTMLButtonElement | null>;
  getVariant: () => DropletMotionProfile;
  getOrientation: () => 'horizontal' | 'vertical';
  getBare: () => boolean;
  getPinned: () => boolean | undefined;
  getEnabled: () => boolean;
  getAccentColor: () => string;
  getSlotName: () => string | undefined;
  getLensMode: () => LensMode;
  getIntensity: () => GlassIntensity;
  isViewActive: () => boolean;
  onEngineChange?: (engine: OpticalEngineKind) => void;
  onTelemetry?: (telemetry: DropletTelemetrySnapshot) => void;
}

const SUPPORTS_WEBGL2_API =
  typeof window !== 'undefined' && typeof window.WebGL2RenderingContext !== 'undefined';

export function canUseWebGlDroplet(options?: {
  variant?: DropletMotionProfile;
  lensMode?: LensMode;
}): boolean {
  return SUPPORTS_WEBGL2_API && !shouldPreferCssDropletEngine(options);
}

/**
 * 液态透镜生命周期与纹理槽控制器（纯 TypeScript，解耦 Svelte 模板使组件保持轻量）。
 */
export class DropletCanvasLifecycle {
  private readonly host: DropletLifecycleHost;
  private engineKind: OpticalEngineKind = canUseWebGlDroplet() ? 'webgl2' : 'css-fallback';
  private glReady = false;
  private engine: LiquidGlassGlEngine | null = null;
  private sceneDirty = true;
  private isVisible = false;
  private scrollSyncUnbind: (() => void) | null = null;
  private transitionRefreshTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly telemetryGate = new DropletTelemetryGate();

  private bleed: CanvasBleedMetrics = {
    bleedLeft: 0,
    bleedRight: 0,
    bleedTop: 22,
    bleedBottom: 22,
  };
  private canvasCssW = 0;
  private canvasCssH = 0;
  private overlayLeftCss = 0;
  private overlayTopCss = 0;
  private trackClientLeft = 0;
  private trackClientTop = 0;
  private clipRect: { left: number; top: number; right: number; bottom: number } | null = null;
  private cachedCornerRadiusPx = 9999;
  private cachedDpr = 1;
  private cachedThemeCtx: GlThemeContext = {
    isDark: false,
    isVdsf: false,
    accentRgb: [0.0, 0.45, 0.86],
  };
  private cachedRestingThumbRgb: Rgb = [0.985, 0.988, 0.996];
  private cachedSurfaceRgb: Rgb = [0.95, 0.95, 0.97];
  private cachedRestingBorderRgba: Rgba = [0.067, 0.075, 0.094, 0.06];

  private prewarmCancel: (() => void) | null = null;
  private prewarmScheduled = false;
  private prewarmCompleted = false;
  private pendingAsyncPrewarm = false;
  private recaptureCancel: (() => void) | null = null;
  private lastSceneKey = '';
  private lastSceneTrackEl: HTMLElement | null = null;

  constructor(host: DropletLifecycleHost) {
    this.host = host;
    this.engineKind = this.canUseGl() ? 'webgl2' : 'css-fallback';
  }

  private canUseGl(): boolean {
    return canUseWebGlDroplet({
      variant: this.host.getVariant(),
      lensMode: this.host.getLensMode(),
    });
  }

  private isPinnedSlot(): boolean {
    return isPinnedLiquidSlot({
      pinned: this.host.getPinned(),
      variant: this.host.getVariant(),
      slotName: this.host.getSlotName(),
    });
  }

  private syncOverlayGeometryFromTrack(track: HTMLElement): boolean {
    const geo = measureTrackOverlayGeometry(
      track,
      this.host.getVariant(),
      this.host.getOrientation(),
    );
    if (!geo) return false;
    this.bleed = geo.bleed;
    this.canvasCssW = geo.canvasCssW;
    this.canvasCssH = geo.canvasCssH;
    this.overlayLeftCss = geo.overlayLeftCss;
    this.overlayTopCss = geo.overlayTopCss;
    this.trackClientLeft = track.clientLeft || 0;
    this.trackClientTop = track.clientTop || 0;
    this.clipRect = geo.clipRect;
    return true;
  }

  private reportEngine(next: OpticalEngineKind, ready: boolean): void {
    const changed = this.engineKind !== next || this.glReady !== ready;
    if (!this.host.isViewActive()) return;
    this.engineKind = next;
    this.glReady = ready;
    this.telemetryGate.syncCanvasEngineMeta(
      sharedLiquidGlassRenderer.getOverlayCanvas(),
      next,
      ready,
      this.engine?.glErrors ?? 0,
    );
    if (changed) {
      this.host.onEngineChange?.(next);
    }
  }

  private captureAndUploadScene(): boolean {
    const trackEl = this.host.getTrackEl();
    if (!this.host.getEnabled() || !trackEl || !this.engine || !this.canUseGl()) return false;
    if (!this.engine.ensureAcquired(this.isVisible)) {
      this.reportEngine('css-fallback', false);
      return false;
    }
    if (!this.syncOverlayGeometryFromTrack(trackEl)) return false;

    this.cachedDpr = resolveSharedOverlayDpr();
    this.cachedThemeCtx = resolveGlThemeContext(trackEl, this.host.getAccentColor());
    this.cachedCornerRadiusPx = resolveTrackCornerRadiusPx(trackEl, this.host.getVariant());

    const captured = captureSegmentSceneTextures({
      trackEl,
      buttonEls: this.host.getButtonEls(),
      bleed: this.bleed,
      variant: this.host.getVariant(),
      bare: this.host.getBare(),
      accentExpr: this.host.getAccentColor(),
      lensMode: this.host.getLensMode(),
      dpr: this.cachedDpr,
    });
    if (!captured) return false;

    this.cachedRestingThumbRgb = captured.restingThumbRgb;
    this.cachedSurfaceRgb = captured.surfaceRgb;
    this.cachedRestingBorderRgba = captured.restingBorderRgba;

    const ok = this.engine.uploadDualTextures(captured.backCanvas, captured.frontCanvas);
    if (ok) {
      this.sceneDirty = false;
      this.reportEngine(this.engine.engine, this.engine.ready);
    }
    return ok;
  }

  private writeTelemetry(
    glActive: boolean,
    alpha: number,
    scaleX: number,
    scaleY: number,
    dispersionGain: number,
    jellyEnergy: number,
    forceEmit = false,
  ): void {
    const errCount = this.engine?.glErrors ?? 0;
    const shouldEmit = this.telemetryGate.step(sharedLiquidGlassRenderer.getOverlayCanvas(), {
      engineKind: this.engineKind,
      glReady: this.glReady,
      glErrors: errCount,
      glActive,
      alpha,
      scaleX,
      scaleY,
      dispersionGain,
      forceEmit,
    });
    if (!shouldEmit) return;
    this.host.onTelemetry?.({
      engine: this.engineKind,
      glActive,
      alpha,
      scaleX,
      scaleY,
      dispersionGain,
      jellyEnergy,
      ready: this.glReady,
      glErrors: errCount,
    });
  }

  cancelPendingIdleTasks(): void {
    this.prewarmCancel?.();
    this.prewarmCancel = null;
    this.recaptureCancel?.();
    this.recaptureCancel = null;
    if (this.transitionRefreshTimer !== null) {
      clearTimeout(this.transitionRefreshTimer);
      this.transitionRefreshTimer = null;
    }
    this.prewarmScheduled = false;
  }

  private flushPendingAsyncPrewarm(): void {
    if (
      this.pendingAsyncPrewarm &&
      this.host.getEnabled() &&
      this.host.isViewActive() &&
      !this.prewarmCompleted
    ) {
      this.pendingAsyncPrewarm = false;
      this.schedulePrewarm(true);
    }
  }

  schedulePrewarm(allowNonPinned: boolean): void {
    if (
      this.prewarmCompleted ||
      this.prewarmScheduled ||
      !this.host.getEnabled() ||
      !this.canUseGl() ||
      !this.host.isViewActive()
    ) {
      return;
    }
    if (typeof window === 'undefined' || !this.engine || !this.host.getTrackEl()) return;
    if (!this.isPinnedSlot() && this.engine.isSharedPipelineWarm()) {
      this.prewarmCompleted = true;
      this.reportEngine('webgl2', true);
      return;
    }
    if (!allowNonPinned && !this.isPinnedSlot()) return;

    this.prewarmScheduled = true;
    const run = (): void => {
      this.prewarmCancel = null;
      this.prewarmScheduled = false;
      if (
        !this.host.getEnabled() ||
        !this.host.isViewActive() ||
        !this.engine ||
        !this.host.getTrackEl() ||
        this.isVisible
      ) {
        return;
      }
      if (this.engine.hasOtherActiveSlots()) {
        this.pendingAsyncPrewarm = true;
        this.prewarmCancel = scheduleIdleTask(
          () => {
            this.prewarmCancel = null;
            this.flushPendingAsyncPrewarm();
          },
          750,
          620,
        );
        return;
      }
      if (this.engine.ensureAcquired(false)) {
        const captured =
          !this.isPinnedSlot() ||
          (!this.sceneDirty && this.engine.hasTextures) ||
          this.captureAndUploadScene();
        if (captured) {
          this.engine.prewarmPipeline(
            Math.max(1, Math.round(this.canvasCssW * this.cachedDpr)),
            Math.max(1, Math.round(this.canvasCssH * this.cachedDpr)),
          );
          this.prewarmCompleted = true;
        }
        this.engine.setActive(false);
      }
    };
    const cancel = scheduleIdleTask(run, allowNonPinned ? 900 : 500, allowNonPinned ? 640 : 120);
    this.prewarmCancel = () => {
      cancel();
      this.prewarmScheduled = false;
    };
  }

  invalidateScene(): void {
    this.sceneDirty = true;
    // 子按钮若含 Tailwind transition-colors（约 150ms），在飞行末段补一次原位纹理刷新，确保落位颜色与 DOM 1:1 一致
    if (this.transitionRefreshTimer !== null) {
      clearTimeout(this.transitionRefreshTimer);
      this.transitionRefreshTimer = null;
    }
    if (typeof window !== 'undefined') {
      this.transitionRefreshTimer = setTimeout(() => {
        this.transitionRefreshTimer = null;
        if (this.isVisible) {
          this.sceneDirty = true;
        }
      }, 155);
    }
  }

  prepareForInteraction(): OpticalEngineKind {
    const trackEl = this.host.getTrackEl();
    if (
      !this.host.getEnabled() ||
      !this.canUseGl() ||
      !this.engine ||
      !trackEl ||
      !this.host.isViewActive()
    ) {
      this.reportEngine('css-fallback', false);
      return 'css-fallback';
    }
    if (!this.engine.isReadyAndAcquired()) {
      if (this.isPinnedSlot()) {
        if (!this.engine.ensureAcquired(true)) {
          this.reportEngine('css-fallback', false);
          return 'css-fallback';
        }
      } else {
        this.pendingAsyncPrewarm = true;
        this.schedulePrewarm(true);
        return 'css-fallback';
      }
    }
    this.engine.setActive(true);
    if (this.sceneDirty || !this.engine.hasTextures) {
      this.captureAndUploadScene();
    } else {
      this.syncOverlayGeometryFromTrack(trackEl);
    }
    return this.engineKind;
  }

  renderFrame(frame: DropletCanvasFrame): OpticalEngineKind {
    const trackEl = this.host.getTrackEl();
    if (
      !this.host.getEnabled() ||
      !trackEl ||
      !this.engine ||
      !this.canUseGl() ||
      !this.host.isViewActive()
    ) {
      this.hideAndSettle();
      return 'css-fallback';
    }
    if (frame.alpha <= 0.001) {
      this.hideAndSettle();
      return this.engineKind;
    }
    if (!this.engine.isReadyAndAcquired()) {
      this.pendingAsyncPrewarm = true;
      this.hideAndSettle();
      return 'css-fallback';
    }

    this.engine.setActive(true);
    if (
      this.sceneDirty ||
      !this.engine.hasTextures ||
      this.canvasCssW <= 0 ||
      this.canvasCssH <= 0
    ) {
      if (!this.captureAndUploadScene()) {
        this.hideAndSettle();
        return 'css-fallback';
      }
    } else if (!this.isVisible) {
      this.syncOverlayGeometryFromTrack(trackEl);
    }
    if (!this.isVisible) {
      this.isVisible = true;
      this.scrollSyncUnbind?.();
      this.scrollSyncUnbind = bindOverlayScrollSync(trackEl, () => {
        const latestTrack = this.host.getTrackEl();
        if (latestTrack) this.syncOverlayGeometryFromTrack(latestTrack);
        if (
          !this.clipRect ||
          this.overlayTopCss + this.canvasCssH < this.clipRect.top ||
          this.overlayTopCss > this.clipRect.bottom
        ) {
          this.hideAndSettle();
        }
      });
    }

    const lensHeight = Math.max(16, frame.restH ?? frame.halfH * 2);
    const unit = lensHeight / OPTION_UNITS;
    const profile = resolveLensOpticalProfile(
      this.host.getVariant(),
      this.cachedThemeCtx.isDark,
      this.cachedThemeCtx.isVdsf,
      frame.pressClear,
      this.host.getIntensity(),
      this.host.getLensMode(),
    );
    const isPill = this.cachedCornerRadiusPx >= 999;
    const cornerRadius = Math.min(this.cachedCornerRadiusPx, Math.min(frame.halfW, frame.halfH));
    const bevel = isPill ? profile.bevel : Math.min(profile.bevel, (cornerRadius / unit) * 1.2);
    const band = isPill ? 0 : profile.bevel * profile.edgeBand;

    // 随运动方向轻偏高光方向，还原液态水滴滑移时的自然掠光响应
    const lightDirX = Math.max(-0.85, Math.min(0.85, 0.55 + frame.velocityNormX * 0.4));
    const lightDirY = -0.78;
    const lightLen = Math.hypot(lightDirX, lightDirY) || 1;

    const ok = this.engine.renderFrame({
      canvasWidthCss: this.canvasCssW,
      canvasHeightCss: this.canvasCssH,
      dpr: this.cachedDpr,
      unit,
      dropletCenterX: frame.centerX + this.trackClientLeft + this.bleed.bleedLeft,
      dropletCenterY: frame.centerY + this.trackClientTop + this.bleed.bleedTop,
      dropletHalfW: frame.halfW,
      dropletHalfH: frame.halfH,
      cornerRadius,
      band,
      alpha: frame.alpha,
      pressClear: frame.pressClear,
      frost: frame.frost,
      strength: profile.strength,
      intensity: this.host.getIntensity(),
      restingThumbRgb: this.cachedRestingThumbRgb,
      surfaceRgb: this.cachedSurfaceRgb,
      restingBorderRgba: this.cachedRestingBorderRgba,
      bevel,
      edgeBand: profile.edgeBand,
      bendCurve: profile.bendCurve,
      refract: profile.refract,
      magnify: profile.magnify,
      dispersion: profile.dispersion,
      rim: profile.rim,
      rimWidth: profile.rimWidth,
      fresnel: profile.fresnel,
      inner: profile.inner,
      topRefl: profile.topRefl,
      topBase: profile.topBase,
      caustic: profile.caustic,
      shadow: profile.shadow,
      shadowSoftness: profile.shadowSoftness,
      shadowOffset: profile.shadowOffset,
      lightDirX: lightDirX / lightLen,
      lightDirY: lightDirY / lightLen,
      lightMix: 0.35,
      tabMode:
        frame.tabMode ??
        (profile.mode === 'tab'
          ? (() => {
              // 落位尾段进入交叉淡出前将折射与放大平稳收敛至 1:1，确保与底层 DOM 图标文字逐像素重合。
              const refractPhase = smoothstep01(0.16, 0.72, frame.pressClear);
              const zoomPhase = smoothstep01(0.18, 0.78, Math.max(0, Math.min(1, frame.lift)));
              return {
                lift: Math.max(refractPhase, 1e-4),
                size: zoomPhase,
                zoom: 1 + 0.12 * zoomPhase,
                pxScale: (2 * frame.halfH) / 78,
              };
            })()
          : null),
      overlayLeftCss: this.overlayLeftCss + (frame.overlayShiftX ?? 0),
      overlayTopCss: this.overlayTopCss + (frame.overlayShiftY ?? 0),
      clipRect: this.clipRect,
      ...this.cachedThemeCtx,
    });

    if (!ok) {
      this.hideAndSettle();
      this.reportEngine('css-fallback', false);
      return 'css-fallback';
    }
    this.writeTelemetry(
      true,
      frame.alpha,
      frame.scaleX,
      frame.scaleY,
      profile.dispersion,
      frame.jellyEnergy,
    );
    return this.engineKind;
  }

  hideAndSettle(): void {
    this.scrollSyncUnbind?.();
    this.scrollSyncUnbind = null;
    if (this.transitionRefreshTimer !== null) {
      clearTimeout(this.transitionRefreshTimer);
      this.transitionRefreshTimer = null;
    }
    if (!this.isVisible && !this.telemetryGate.isGlActive) {
      this.flushPendingAsyncPrewarm();
      return;
    }
    this.isVisible = false;
    this.engine?.setActive(false);
    this.writeTelemetry(false, 0, 1, 1, 0, 0, true);
    this.flushPendingAsyncPrewarm();
  }

  bindTrack(track: HTMLElement | null): () => void {
    if (!track) return () => {};
    if (!this.canUseGl()) {
      this.cancelPendingIdleTasks();
      this.hideAndSettle();
      this.reportEngine('css-fallback', false);
      return () => {};
    }

    const instance = new LiquidGlassGlEngine(null, {
      pinned: this.isPinnedSlot(),
      onEngineStateChange: (next, ready) => this.reportEngine(next, ready),
      onContextRestored: () => {
        this.sceneDirty = true;
        this.captureAndUploadScene();
        if (!this.isVisible) {
          this.engine?.setActive(false);
        }
      },
    });
    this.engine = instance;
    this.schedulePrewarm(false);

    return () => {
      this.cancelPendingIdleTasks();
      this.telemetryGate.resetCanvasCache();
      instance.destroy();
      if (this.engine === instance) this.engine = null;
    };
  }

  syncPinned(): void {
    const nextPinned = this.isPinnedSlot();
    this.engine?.setPinned(nextPinned);
    if (
      nextPinned &&
      this.host.getEnabled() &&
      this.host.isViewActive() &&
      !this.prewarmCompleted
    ) {
      this.schedulePrewarm(false);
    }
  }

  syncSceneInvalidation(nextSceneKey: string): void {
    const track = this.host.getTrackEl();
    const enabled = this.host.getEnabled();
    const activeView = this.host.isViewActive();

    const keyChanged = nextSceneKey !== this.lastSceneKey || track !== this.lastSceneTrackEl;
    if (keyChanged) {
      this.lastSceneKey = nextSceneKey;
      this.lastSceneTrackEl = track;
      this.sceneDirty = true;
      this.recaptureCancel?.();
      this.recaptureCancel = null;
    }

    if (!this.canUseGl()) {
      this.cancelPendingIdleTasks();
      this.hideAndSettle();
      this.engine?.releaseTextures();
      this.reportEngine('css-fallback', false);
      return;
    }
    if (!activeView) {
      this.cancelPendingIdleTasks();
      this.hideAndSettle();
      if (this.engine?.releaseTextures()) {
        this.sceneDirty = true;
      }
      return;
    }
    if (!enabled) {
      this.cancelPendingIdleTasks();
      this.hideAndSettle();
      return;
    }
    if (!this.prewarmCompleted) this.schedulePrewarm(false);
    if (
      this.sceneDirty &&
      this.isPinnedSlot() &&
      !this.recaptureCancel &&
      this.engine?.isReadyAndAcquired() &&
      !this.isVisible
    ) {
      this.recaptureCancel = scheduleDeferredGlRecapture({
        canRun: () =>
          Boolean(
            this.host.getEnabled() &&
              this.host.isViewActive() &&
              this.sceneDirty &&
              this.engine?.isReadyAndAcquired() &&
              !this.isVisible,
          ),
        isBusy: () => Boolean(this.engine?.hasOtherActiveSlots()),
        onDone: () => {
          this.recaptureCancel = null;
        },
        onCapture: () => {
          this.captureAndUploadScene();
          this.engine?.setActive(false);
        },
      });
    }
  }
}

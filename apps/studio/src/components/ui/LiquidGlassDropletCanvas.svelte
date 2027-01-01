<script module lang="ts">
import type { OpticalEngineKind } from '../../lib/liquid-glass-gl';

export interface DropletCanvasFrame {
  /** 液滴中心（相对 trackEl 左上角，CSS px）。 */
  centerX: number;
  centerY: number;
  /** 液滴实时半宽与半高（已含 1.44x 膨起、速度拉伸与果冻形变，CSS px）。 */
  halfW: number;
  halfH: number;
  /** 当前实时缩放倍率（供只读遥测属性同步）。 */
  scaleX: number;
  scaleY: number;
  /** 当前高亮/预览槽位矩形（相对 trackEl 左上角，CSS px）。 */
  highlightRect: readonly [number, number, number, number] | null;
  highlightMix: number;
  /** 液滴显隐透明度 [0, 1]，<= 0.001 时自动隐藏画布实现静息 0% GPU。 */
  alpha: number;
  /** Z 轴浮升高度 [0, 1.15]。 */
  lift: number;
  motionEnergy: number;
  jellyEnergy: number;
  velocityNormX: number;
  velocityNormY: number;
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
</script>

<script lang="ts">
import { untrack } from 'svelte';
import {
  bindOverlayScrollSync,
  type CanvasBleedMetrics,
  captureSegmentSceneTextures,
  DropletTelemetryGate,
  type GlThemeContext,
  isPinnedLiquidSlot,
  LiquidGlassGlEngine,
  measureTrackOverlayGeometry,
  resolveGlOpticalProfile,
  resolveGlThemeContext,
  resolveSharedOverlayDpr,
  resolveTrackCornerRadiusPx,
  scheduleDeferredGlRecapture,
  scheduleIdleTask,
  sharedLiquidGlassRenderer,
  shouldPreferCssDropletEngine,
} from '../../lib/liquid-glass-gl';
import type { DropletMotionProfile } from '../../lib/spring-physics';
import { glassStore, themeStore } from '../../lib/stores';
import { useViewActive, useViewI18n } from '../../lib/view-active-context';

interface Props {
  trackEl: HTMLElement | null;
  buttonEls: ReadonlyArray<HTMLButtonElement | null>;
  variant: DropletMotionProfile;
  orientation: 'horizontal' | 'vertical';
  bare?: boolean;
  pinned?: boolean;
  enabled: boolean;
  accentColor: string;
  slotName?: string;
  sceneVersion?: string;
  onEngineChange?: (engine: OpticalEngineKind) => void;
  onTelemetry?: (telemetry: DropletTelemetrySnapshot) => void;
}

let {
  trackEl,
  buttonEls,
  variant,
  orientation,
  bare = false,
  pinned,
  enabled,
  accentColor,
  slotName,
  sceneVersion = '',
  onEngineChange,
  onTelemetry,
}: Props = $props();

const supportsWebGl2Api =
  typeof window !== 'undefined' && typeof window.WebGL2RenderingContext !== 'undefined';
const isViewActive = useViewActive();
const viewI18n = useViewI18n();
let viewActive = $derived(isViewActive());

function canUseWebGlDroplet(): boolean {
  return supportsWebGl2Api && !shouldPreferCssDropletEngine();
}

// 静态缓存几何与光学参数（仅在交互前/尺寸与主题变更时更新，120fps 动画期零 DOM 读取）
let engineKind: OpticalEngineKind = canUseWebGlDroplet() ? 'webgl2' : 'css-fallback';
let glReady = false;
let engine: LiquidGlassGlEngine | null = null;
let sceneDirty = true;
let isVisible = false;
let scrollSyncUnbind: (() => void) | null = null;
const telemetryGate = new DropletTelemetryGate();
let bleed: CanvasBleedMetrics = { bleedLeft: 0, bleedRight: 0, bleedTop: 22, bleedBottom: 22 };
let canvasCssW = 0;
let canvasCssH = 0;
let overlayLeftCss = 0;
let overlayTopCss = 0;
let trackClientLeft = 0;
let trackClientTop = 0;
let clipRect: { left: number; top: number; right: number; bottom: number } | null = null;
let cachedCornerRadiusPx = 9999;
let cachedDpr = 1;
let cachedThemeCtx: GlThemeContext = {
  isDark: false,
  isVdsf: false,
  accentRgb: [0.0, 0.45, 0.86],
};
let prewarmCancel: (() => void) | null = null;
let prewarmScheduled = false;
let prewarmCompleted = false;
let pendingAsyncPrewarm = false;
let recaptureCancel: (() => void) | null = null;
let lastSceneKey = '';
let lastSceneTrackEl: HTMLElement | null = null;

function isPinnedSlot(): boolean {
  return isPinnedLiquidSlot({ pinned, variant, slotName });
}

function syncOverlayGeometryFromTrack(track: HTMLElement): boolean {
  const geo = measureTrackOverlayGeometry(track, variant, orientation);
  if (!geo) return false;
  bleed = geo.bleed;
  canvasCssW = geo.canvasCssW;
  canvasCssH = geo.canvasCssH;
  overlayLeftCss = geo.overlayLeftCss;
  overlayTopCss = geo.overlayTopCss;
  trackClientLeft = track.clientLeft || 0;
  trackClientTop = track.clientTop || 0;
  clipRect = geo.clipRect;
  return true;
}

function reportEngine(next: OpticalEngineKind, ready: boolean): void {
  const changed = engineKind !== next || glReady !== ready;
  if (!viewActive) {
    return;
  }
  engineKind = next;
  glReady = ready;
  telemetryGate.syncCanvasEngineMeta(
    sharedLiquidGlassRenderer.getOverlayCanvas(),
    next,
    ready,
    engine?.glErrors ?? 0,
  );
  if (changed) {
    onEngineChange?.(next);
  }
}

function captureAndUploadScene(): boolean {
  if (!enabled || !trackEl || !engine || !canUseWebGlDroplet()) return false;
  if (!engine.ensureAcquired(isVisible)) {
    reportEngine('css-fallback', false);
    return false;
  }

  if (!syncOverlayGeometryFromTrack(trackEl)) return false;

  cachedDpr = resolveSharedOverlayDpr();
  cachedThemeCtx = resolveGlThemeContext(trackEl, accentColor);
  cachedCornerRadiusPx = resolveTrackCornerRadiusPx(trackEl, variant);

  const captured = captureSegmentSceneTextures({
    trackEl,
    buttonEls,
    bleed,
    variant,
    bare,
    accentExpr: accentColor,
    dpr: cachedDpr,
  });
  if (!captured) return false;

  const ok = engine.uploadDualTextures(captured.inactiveCanvas, captured.activeCanvas);
  if (ok) {
    sceneDirty = false;
    reportEngine(engine.engine, engine.ready);
  }
  return ok;
}

function writeTelemetry(
  glActive: boolean,
  alpha: number,
  scaleX: number,
  scaleY: number,
  dispersionGain: number,
  jellyEnergy: number,
  forceEmit = false,
): void {
  const errCount = engine?.glErrors ?? 0;
  const shouldEmit = telemetryGate.step(sharedLiquidGlassRenderer.getOverlayCanvas(), {
    engineKind,
    glReady,
    glErrors: errCount,
    glActive,
    alpha,
    scaleX,
    scaleY,
    dispersionGain,
    forceEmit,
  });
  if (!shouldEmit) return;
  onTelemetry?.({
    engine: engineKind,
    glActive,
    alpha,
    scaleX,
    scaleY,
    dispersionGain,
    jellyEnergy,
    ready: glReady,
    glErrors: errCount,
  });
}

function cancelPendingIdleTasks(): void {
  prewarmCancel?.();
  prewarmCancel = null;
  recaptureCancel?.();
  recaptureCancel = null;
  prewarmScheduled = false;
}

function flushPendingAsyncPrewarm(): void {
  if (pendingAsyncPrewarm && enabled && viewActive && !prewarmCompleted) {
    pendingAsyncPrewarm = false;
    schedulePrewarm(true);
  }
}

function schedulePrewarm(allowNonPinned: boolean): void {
  if (prewarmCompleted || prewarmScheduled || !enabled || !canUseWebGlDroplet() || !viewActive) {
    return;
  }
  if (typeof window === 'undefined' || !engine || !trackEl) return;
  if (!isPinnedSlot() && engine.isSharedPipelineWarm()) {
    prewarmCompleted = true;
    reportEngine('webgl2', true);
    return;
  }
  if (!allowNonPinned && !isPinnedSlot()) return;

  prewarmScheduled = true;
  const run = (): void => {
    prewarmCancel = null;
    prewarmScheduled = false;
    if (!enabled || !viewActive || !engine || !trackEl || isVisible) return;
    if (engine.hasOtherActiveSlots()) {
      pendingAsyncPrewarm = true;
      prewarmCancel = scheduleIdleTask(
        () => {
          prewarmCancel = null;
          flushPendingAsyncPrewarm();
        },
        750,
        620,
      );
      return;
    }
    if (engine.ensureAcquired(false)) {
      const captured = !isPinnedSlot() || (!sceneDirty && engine.hasTextures) || captureAndUploadScene();
      if (captured) {
        engine.prewarmPipeline(
          Math.max(1, Math.round(canvasCssW * cachedDpr)),
          Math.max(1, Math.round(canvasCssH * cachedDpr)),
        );
        prewarmCompleted = true;
      }
      engine.setActive(false);
    }
  };
  const cancel = scheduleIdleTask(run, allowNonPinned ? 900 : 500, allowNonPinned ? 640 : 120);
  prewarmCancel = () => {
    cancel();
    prewarmScheduled = false;
  };
}

export function invalidateScene(): void {
  sceneDirty = true;
}

export function prepareForInteraction(): OpticalEngineKind {
  if (!enabled || !canUseWebGlDroplet() || !engine || !trackEl || !viewActive) {
    reportEngine('css-fallback', false);
    return 'css-fallback';
  }
  // 严禁在 onpointerdown 同步编译 WebGL2 着色器；
  // 尚未预热的冷段控件首帧平滑走零开销 CSS 合成器液滴，并在交互空闲后异步预热 WebGL2 槽位。
  if (!engine.isReadyAndAcquired()) {
    pendingAsyncPrewarm = true;
    schedulePrewarm(true);
    return 'css-fallback';
  }
  engine.setActive(true);
  if (sceneDirty || !engine.hasTextures) {
    captureAndUploadScene();
  } else {
    syncOverlayGeometryFromTrack(trackEl);
  }
  return engineKind;
}

export function renderFrame(frame: DropletCanvasFrame): OpticalEngineKind {
  if (!enabled || !trackEl || !engine || !canUseWebGlDroplet() || !viewActive) {
    hideAndSettle();
    return 'css-fallback';
  }
  if (frame.alpha <= 0.001) {
    hideAndSettle();
    return engineKind;
  }
  if (!engine.isReadyAndAcquired()) {
    pendingAsyncPrewarm = true;
    hideAndSettle();
    return 'css-fallback';
  }

  engine.setActive(true);
  if (sceneDirty || !engine.hasTextures || canvasCssW <= 0 || canvasCssH <= 0) {
    if (!captureAndUploadScene()) {
      hideAndSettle();
      return 'css-fallback';
    }
  } else if (!isVisible) {
    syncOverlayGeometryFromTrack(trackEl);
  }
  if (!isVisible) {
    isVisible = true;
    scrollSyncUnbind?.();
    scrollSyncUnbind = bindOverlayScrollSync(trackEl, () => {
      if (trackEl) syncOverlayGeometryFromTrack(trackEl);
      if (!clipRect || overlayTopCss + canvasCssH < clipRect.top || overlayTopCss > clipRect.bottom) hideAndSettle();
    });
  }

  const speedNorm = Math.min(1, Math.hypot(frame.velocityNormX, frame.velocityNormY));
  const profile = resolveGlOpticalProfile(variant, cachedThemeCtx.isDark, cachedThemeCtx.isVdsf, speedNorm);
  const hl = frame.highlightRect
    ? ([
        frame.highlightRect[0] + trackClientLeft + bleed.bleedLeft,
        frame.highlightRect[1] + trackClientTop + bleed.bleedTop,
        frame.highlightRect[2],
        frame.highlightRect[3],
      ] as const)
    : undefined;
  const ok = engine.renderFrame({
    canvasWidthCss: canvasCssW,
    canvasHeightCss: canvasCssH,
    dpr: cachedDpr,
    dropletCenterX: frame.centerX + trackClientLeft + bleed.bleedLeft,
    dropletCenterY: frame.centerY + trackClientTop + bleed.bleedTop,
    dropletHalfW: frame.halfW,
    dropletHalfH: frame.halfH,
    cornerRadius: Math.min(cachedCornerRadiusPx, Math.min(frame.halfW, frame.halfH)),
    highlightRect: hl,
    highlightMix: frame.highlightMix,
    alpha: frame.alpha,
    lift: frame.lift,
    motionEnergy: frame.motionEnergy,
    velocityNormX: frame.velocityNormX,
    velocityNormY: frame.velocityNormY,
    intensity: glassStore.intensity,
    overlayLeftCss,
    overlayTopCss,
    clipRect,
    ...cachedThemeCtx,
    ...profile,
  });

  if (!ok) {
    hideAndSettle();
    reportEngine('css-fallback', false);
    return 'css-fallback';
  }
  writeTelemetry(true, frame.alpha, frame.scaleX, frame.scaleY, profile.dispersionGain, frame.jellyEnergy);
  return engineKind;
}

export function hideAndSettle(): void {
  scrollSyncUnbind?.();
  scrollSyncUnbind = null;
  if (!isVisible && !telemetryGate.isGlActive) {
    flushPendingAsyncPrewarm();
    return;
  }
  isVisible = false;
  engine?.setActive(false);
  writeTelemetry(false, 0, 1, 1, 0, 0, true);
  flushPendingAsyncPrewarm();
}

// 绑定全局单例直出 WebGL2 覆层的本控件纹理槽生命周期（零 per-segment <canvas> DOM 节点）
$effect(() => {
  const track = trackEl;
  if (!track) return;
  if (!canUseWebGlDroplet()) {
    untrack(() => {
      cancelPendingIdleTasks();
      hideAndSettle();
      reportEngine('css-fallback', false);
    });
    return;
  }
  let instance: LiquidGlassGlEngine | null = null;
  untrack(() => {
    instance = new LiquidGlassGlEngine(null, {
      pinned: isPinnedSlot(),
      onEngineStateChange: reportEngine,
      onContextRestored() {
        sceneDirty = true;
        captureAndUploadScene();
        if (!isVisible) {
          engine?.setActive(false);
        }
      },
    });
    engine = instance;
    schedulePrewarm(false);
  });

  return () => {
    cancelPendingIdleTasks();
    telemetryGate.resetCanvasCache();
    instance?.destroy();
    if (engine === instance) engine = null;
  };
});

$effect(() => {
  const nextPinned = isPinnedLiquidSlot({ pinned, variant, slotName });
  const isActiveView = viewActive;
  untrack(() => {
    engine?.setPinned(nextPinned);
    if (nextPinned && enabled && isActiveView && !prewarmCompleted) schedulePrewarm(false);
  });
});

// 监听主题、明暗、语言、玻璃档位、启用态与视图保活可见性：
// - 隐藏保活视图内主动释放本控件 GPU 纹理槽并标脏 sceneDirty，切回可见后再按需惰性重捕；
// - 主题/明暗/档位切换合并为单次双 rAF 延后重捕，避免与全页 CSS 令牌重绘争抢同一 VSync。
$effect(() => {
  const nextSceneKey = `${themeStore.activeThemeId}|${themeStore.theme}|${themeStore.resolvedScheme}|${viewI18n.locale}|${glassStore.mode}|${accentColor}|${sceneVersion}`;
  const _enabled = enabled;
  const _track = trackEl;
  const isActiveView = viewActive;

  untrack(() => {
    const keyChanged = nextSceneKey !== lastSceneKey || _track !== lastSceneTrackEl;
    if (keyChanged) {
      lastSceneKey = nextSceneKey;
      lastSceneTrackEl = _track;
      sceneDirty = true;
      recaptureCancel?.();
      recaptureCancel = null;
    }
    if (!canUseWebGlDroplet()) {
      cancelPendingIdleTasks();
      hideAndSettle();
      engine?.releaseTextures();
      reportEngine('css-fallback', false);
      return;
    }
    if (!isActiveView) {
      cancelPendingIdleTasks();
      hideAndSettle();
      if (engine?.releaseTextures()) {
        sceneDirty = true;
      }
      return;
    }
    if (!_enabled) {
      cancelPendingIdleTasks();
      hideAndSettle();
      return;
    }
    if (!prewarmCompleted) schedulePrewarm(false);
    if (sceneDirty && isPinnedSlot() && !recaptureCancel && engine?.isReadyAndAcquired() && !isVisible) {
      recaptureCancel = scheduleDeferredGlRecapture({
        canRun: () =>
          Boolean(enabled && viewActive && sceneDirty && engine?.isReadyAndAcquired() && !isVisible),
        isBusy: () => Boolean(engine?.hasOtherActiveSlots()),
        onDone: () => {
          recaptureCancel = null;
        },
        onCapture: () => {
          captureAndUploadScene();
          engine?.setActive(false);
        },
      });
    }
  });
});
</script>

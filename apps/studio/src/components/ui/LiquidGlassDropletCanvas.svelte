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
  type CanvasBleedMetrics,
  captureSegmentSceneTextures,
  computeSafeBleed,
  findNearestScrollContainer,
  type GlThemeContext,
  isPinnedLiquidSlot,
  LiquidGlassGlEngine,
  MAX_DEVICE_PIXEL_RATIO,
  resolveGlOpticalProfile,
  resolveGlThemeContext,
} from '../../lib/liquid-glass-gl';
import type { DropletMotionProfile } from '../../lib/spring-physics';
import { glassStore, i18nStore, themeStore } from '../../lib/stores';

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

let canvasKey = $state(0);
let canvasEl = $state<HTMLCanvasElement | null>(null);
let engineKind = $state<OpticalEngineKind>(supportsWebGl2Api ? 'webgl2' : 'css-fallback');
let glReady = $state(false);
let glErrors = $state(0);

// 静态缓存几何与光学参数（仅在交互前/尺寸与主题变更时更新，120fps 动画期零 DOM 读取）
let engine: LiquidGlassGlEngine | null = null;
let sceneDirty = true;
let isVisible = false;
let bleed: CanvasBleedMetrics = { bleedLeft: 0, bleedRight: 0, bleedTop: 22, bleedBottom: 22 };
let canvasCssW = 0;
let canvasCssH = 0;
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
let recaptureMicrotaskScheduled = false;
let canvasResetScheduled = false;
let lastSceneKey = '';
let lastSceneTrackEl: HTMLElement | null = null;

function isPinnedSlot(): boolean {
  return isPinnedLiquidSlot({ pinned, variant, slotName });
}

function applyRestVisibility(): void {
  if (!canvasEl) return;
  // pinned 常驻画布在完成精准溢血钳位后保持 visibility:hidden 保活 WKWebView CALayer/IOSurface，
  // 零 drawArrays 开销且不超出滚动容器内宽；未完成首测或非 pinned 仍走 display:none。
  if (enabled && isPinnedSlot() && canvasCssW > 0 && canvasCssH > 0) {
    canvasEl.style.display = 'block';
    canvasEl.style.visibility = 'hidden';
    canvasEl.style.opacity = '0';
  } else {
    canvasEl.style.display = 'none';
    canvasEl.style.visibility = 'hidden';
    canvasEl.style.opacity = '0';
  }
}

function applyActiveVisibility(): void {
  if (!canvasEl) return;
  canvasEl.style.display = 'block';
  canvasEl.style.visibility = 'visible';
  canvasEl.style.opacity = '1';
}

function reportEngine(next: OpticalEngineKind, ready: boolean): void {
  const changed = engineKind !== next || glReady !== ready;
  engineKind = next;
  glReady = ready;
  if (canvasEl) {
    canvasEl.dataset.opticalEngine = next;
    canvasEl.dataset.glReady = ready ? '1' : '0';
    canvasEl.dataset.glErrors = String(engine?.glErrors ?? 0);
  }
  if (changed) {
    onEngineChange?.(next);
  }
}

function updateCanvasLayoutBox(trackW: number, trackH: number): void {
  if (!canvasEl) return;
  canvasCssW = Math.max(1, Math.round(trackW + bleed.bleedLeft + bleed.bleedRight));
  canvasCssH = Math.max(1, Math.round(trackH + bleed.bleedTop + bleed.bleedBottom));
  canvasEl.style.left = `${-bleed.bleedLeft}px`;
  canvasEl.style.top = `${-bleed.bleedTop}px`;
  canvasEl.style.width = `${canvasCssW}px`;
  canvasEl.style.height = `${canvasCssH}px`;
}

function resolveCachedCornerRadius(track: HTMLElement): number {
  if (variant === 'dock') return 9999;
  if (typeof window === 'undefined' || typeof getComputedStyle !== 'function') return 12;
  const thumbNode = track.querySelector('.lg-seg-thumb');
  const target = thumbNode ?? track;
  const raw = getComputedStyle(target).borderTopLeftRadius;
  const parsed = Number.parseFloat(raw || '12');
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 12;
}

function captureAndUploadScene(): boolean {
  if (!enabled || !trackEl || !canvasEl || !engine) return false;
  if (!engine.ensureAcquired(isVisible)) {
    reportEngine('css-fallback', false);
    return false;
  }

  const trackRect = trackEl.getBoundingClientRect();
  if (trackRect.width <= 0 || trackRect.height <= 0) return false;

  const viewportW =
    typeof window !== 'undefined' ? window.innerWidth || document.documentElement.clientWidth : 0;
  const scrollContainer = findNearestScrollContainer(trackEl);
  bleed = computeSafeBleed(trackRect, viewportW, variant, orientation, scrollContainer);
  updateCanvasLayoutBox(trackRect.width, trackRect.height);
  if (!isVisible) {
    applyRestVisibility();
  }

  cachedDpr = Math.max(
    1,
    Math.min(MAX_DEVICE_PIXEL_RATIO, typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1),
  );
  cachedThemeCtx = resolveGlThemeContext(trackEl, accentColor);
  cachedCornerRadiusPx = resolveCachedCornerRadius(trackEl);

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
  glErrors = engine.glErrors;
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
): void {
  const errCount = engine?.glErrors ?? 0;
  glErrors = errCount;
  if (canvasEl) {
    canvasEl.dataset.opticalEngine = engineKind;
    canvasEl.dataset.glActive = glActive ? '1' : '0';
    canvasEl.dataset.dropletAlpha = alpha.toFixed(3);
    canvasEl.dataset.dropletScaleX = scaleX.toFixed(4);
    canvasEl.dataset.dropletScaleY = scaleY.toFixed(4);
    canvasEl.dataset.dispersionGain = dispersionGain.toFixed(3);
    canvasEl.dataset.jellyEnergy = jellyEnergy.toFixed(3);
    canvasEl.dataset.glReady = glReady ? '1' : '0';
    canvasEl.dataset.glErrors = String(errCount);
  }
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

function schedulePrewarmIfEligible(): void {
  if (prewarmCompleted || prewarmScheduled) return;
  if (!enabled || !supportsWebGl2Api) return;
  if (!isPinnedSlot()) return;
  if (typeof window === 'undefined' || !engine || !trackEl || !canvasEl) return;

  prewarmScheduled = true;

  const run = (): void => {
    prewarmCancel = null;
    prewarmScheduled = false;
    if (!enabled || !engine || !trackEl || !canvasEl || isVisible) return;
    if (engine.ensureAcquired(false)) {
      const captured = sceneDirty || !engine.hasTextures ? captureAndUploadScene() : true;
      if (captured) {
        const targetW = Math.max(1, Math.round(canvasCssW * cachedDpr));
        const targetH = Math.max(1, Math.round(canvasCssH * cachedDpr));
        engine.prewarmPipeline(targetW, targetH);
        prewarmCompleted = true;
      }
      engine.setActive(false);
      applyRestVisibility();
    }
  };

  const win = window as Window & {
    requestIdleCallback?: (cb: () => void, opts?: { timeout?: number }) => number;
    cancelIdleCallback?: (id: number) => void;
  };
  if (typeof win.requestIdleCallback === 'function') {
    const id = win.requestIdleCallback(run, { timeout: 500 });
    prewarmCancel = () => {
      win.cancelIdleCallback?.(id);
      prewarmScheduled = false;
    };
  } else {
    const timer = setTimeout(run, 120);
    prewarmCancel = () => {
      clearTimeout(timer);
      prewarmScheduled = false;
    };
  }
}

export function invalidateScene(): void {
  sceneDirty = true;
}

export function prepareForInteraction(): OpticalEngineKind {
  if (!enabled || !supportsWebGl2Api || !engine || !canvasEl) {
    reportEngine('css-fallback', false);
    return 'css-fallback';
  }
  if (!engine.ensureAcquired(true)) {
    reportEngine('css-fallback', false);
    return 'css-fallback';
  }
  if (sceneDirty || !engine.hasTextures) {
    captureAndUploadScene();
  }
  return engineKind;
}

export function renderFrame(frame: DropletCanvasFrame): OpticalEngineKind {
  if (!enabled || !canvasEl || !engine || !supportsWebGl2Api) {
    hideAndSettle();
    return 'css-fallback';
  }

  if (frame.alpha <= 0.001) {
    hideAndSettle();
    return engineKind;
  }

  if (!engine.ensureAcquired(true)) {
    hideAndSettle();
    reportEngine('css-fallback', false);
    return 'css-fallback';
  }

  if (sceneDirty || !engine.hasTextures || canvasCssW <= 0 || canvasCssH <= 0) {
    const captured = captureAndUploadScene();
    if (!captured) {
      hideAndSettle();
      return engineKind;
    }
  }

  if (!isVisible) {
    isVisible = true;
    applyActiveVisibility();
  }

  const speedNorm = Math.min(1, Math.hypot(frame.velocityNormX, frame.velocityNormY));
  const profile = resolveGlOpticalProfile(
    variant,
    cachedThemeCtx.isDark,
    cachedThemeCtx.isVdsf,
    speedNorm,
  );
  const hl = frame.highlightRect
    ? ([
        frame.highlightRect[0] + bleed.bleedLeft,
        frame.highlightRect[1] + bleed.bleedTop,
        frame.highlightRect[2],
        frame.highlightRect[3],
      ] as const)
    : undefined;

  const cornerRadius = Math.min(cachedCornerRadiusPx, Math.min(frame.halfW, frame.halfH));
  const ok = engine.renderFrame({
    canvasWidthCss: canvasCssW,
    canvasHeightCss: canvasCssH,
    dpr: cachedDpr,
    dropletCenterX: frame.centerX + bleed.bleedLeft,
    dropletCenterY: frame.centerY + bleed.bleedTop,
    dropletHalfW: frame.halfW,
    dropletHalfH: frame.halfH,
    cornerRadius,
    highlightRect: hl,
    highlightMix: frame.highlightMix,
    alpha: frame.alpha,
    lift: frame.lift,
    motionEnergy: frame.motionEnergy,
    velocityNormX: frame.velocityNormX,
    velocityNormY: frame.velocityNormY,
    intensity: glassStore.intensity,
    isDark: cachedThemeCtx.isDark,
    isVdsf: cachedThemeCtx.isVdsf,
    accentRgb: cachedThemeCtx.accentRgb,
    bevelRatio: profile.bevelRatio,
    glassThickness: profile.glassThickness,
    domeMagnify: profile.domeMagnify,
    dispersionGain: profile.dispersionGain,
  });

  if (!ok) {
    hideAndSettle();
    reportEngine('css-fallback', false);
    return 'css-fallback';
  }

  writeTelemetry(
    true,
    frame.alpha,
    frame.scaleX,
    frame.scaleY,
    profile.dispersionGain,
    frame.jellyEnergy,
  );
  return engineKind;
}

export function hideAndSettle(): void {
  if (isVisible) {
    isVisible = false;
  }
  applyRestVisibility();
  engine?.setActive(false);
  writeTelemetry(false, 0, 1, 1, 0, 0);
}

// 绑定当前 <canvas> 实例的 WebGL2 内核生命周期（支持池驱逐无法 restoreContext 时的 canvasKey 自愈重建）
$effect(() => {
  const el = canvasEl;
  if (!el) return;
  let instance: LiquidGlassGlEngine | null = null;
  untrack(() => {
    instance = new LiquidGlassGlEngine(el, {
      pinned: isPinnedSlot(),
      onEngineStateChange(nextEngine, ready) {
        reportEngine(nextEngine, ready);
      },
      onContextRestored() {
        sceneDirty = true;
        captureAndUploadScene();
        if (!isVisible) {
          engine?.setActive(false);
          applyRestVisibility();
        }
      },
      onCanvasResetNeeded() {
        if (canvasResetScheduled) return;
        canvasResetScheduled = true;
        queueMicrotask(() => {
          canvasResetScheduled = false;
          prewarmCompleted = false;
          sceneDirty = true;
          isVisible = false;
          canvasKey += 1;
        });
      },
    });
    engine = instance;
    applyRestVisibility();
    schedulePrewarmIfEligible();
  });

  return () => {
    if (prewarmCancel) {
      prewarmCancel();
      prewarmCancel = null;
    }
    prewarmScheduled = false;
    instance?.destroy();
    if (engine === instance) {
      engine = null;
    }
  };
});

$effect(() => {
  const nextPinned = isPinnedLiquidSlot({ pinned, variant, slotName });
  untrack(() => {
    engine?.setPinned(nextPinned);
    if (!isVisible) {
      applyRestVisibility();
    }
    if (nextPinned && enabled && !prewarmCompleted) {
      schedulePrewarmIfEligible();
    }
  });
});

// 监听主题、语言、玻璃档位、启用态与选项列表变更：
// - 仅当真实场景键或宿主 trackEl 变更时标脏，避免切组或强度微调在点击帧触发冗余重捕；
// - enabled 首次就绪时触发常驻轨道后台空闲预热；拖拽/飞行期绝不重捕。
$effect(() => {
  const nextSceneKey = `${themeStore.activeThemeId}|${themeStore.theme}|${i18nStore.locale}|${glassStore.mode}|${accentColor}|${sceneVersion}`;
  const _enabled = enabled;
  const _track = trackEl;

  untrack(() => {
    const sceneChanged = nextSceneKey !== lastSceneKey || _track !== lastSceneTrackEl;
    if (sceneChanged) {
      lastSceneKey = nextSceneKey;
      lastSceneTrackEl = _track;
      sceneDirty = true;
    }
    if (!_enabled) {
      if (prewarmCancel) {
        prewarmCancel();
        prewarmCancel = null;
      }
      hideAndSettle();
      return;
    }
    if (!prewarmCompleted) {
      schedulePrewarmIfEligible();
    }
    if (sceneDirty && !recaptureMicrotaskScheduled && engine?.ready && !isVisible) {
      recaptureMicrotaskScheduled = true;
      queueMicrotask(() => {
        recaptureMicrotaskScheduled = false;
        if (enabled && sceneDirty && engine?.ready && !isVisible) {
          captureAndUploadScene();
          engine.setActive(false);
          applyRestVisibility();
        }
      });
    }
  });
});
</script>

{#key canvasKey}
  <canvas
    bind:this={canvasEl}
    aria-hidden="true"
    data-liquid-droplet-canvas="1"
    data-optical-engine={engineKind}
    data-gl-active="0"
    data-droplet-alpha="0.000"
    data-droplet-scale-x="1.0000"
    data-droplet-scale-y="1.0000"
    data-dispersion-gain="0.000"
    data-jelly-energy="0.000"
    data-gl-ready={glReady ? '1' : '0'}
    data-gl-errors={String(glErrors)}
    class="lg-droplet-gl-canvas pointer-events-none absolute"
  ></canvas>
{/key}

<style>
  .lg-droplet-gl-canvas {
    display: none;
    z-index: 25;
    pointer-events: none;
    contain: strict;
  }
</style>

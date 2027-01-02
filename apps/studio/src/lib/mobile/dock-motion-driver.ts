/**
 * 移动端悬浮底栏 DOM 手势与双时钟驱动器：
 * 连接纯物理核心 `tab-bar-motion.ts` 与 `MobileBottomDock.svelte`，
 * 确保 `pointercancel` / `lostpointercapture` / `blur` / `locked` 均能可靠回弹归零。
 */

import type { ExternalLensStretch } from '../liquid-glass';
import {
  createDualClockScheduler,
  type DualClockScheduler,
  IDENTITY_TRACK_RUBBER_TRANSFORM,
  type TrackRubberTransform,
} from '../spring-physics';
import type { GlassSurfaceMode } from '../types';
import {
  createTabBarMotion,
  IDENTITY_EXTERNAL_LENS_STRETCH,
  resolveTabBarDockTransform,
  resolveTabBarExternalStretch,
  type TabBarFrame,
  type TabBarMotion,
  type TabBarSize,
  type TabSlot,
} from './tab-bar-motion';

/** 从底栏 DOM 容器实时测量 `TabBarSize`（优先读取分段轨道以兼容测试环境 mock）。 */
export function measureTabBarSize(container: HTMLElement): {
  size: TabBarSize;
  originLeft: number;
  originTop: number;
} | null {
  const track = container.querySelector<HTMLElement>('[data-liquid-segment-slot]') ?? container;
  const trackRect = track.getBoundingClientRect();
  const fallbackRect = container.getBoundingClientRect();
  const baseRect = trackRect.width > 0 && trackRect.height > 0 ? trackRect : fallbackRect;
  if (baseRect.width <= 0 || baseRect.height <= 0) return null;

  const buttons = Array.from(
    container.querySelectorAll<HTMLButtonElement>('button[data-segment-id]'),
  );
  const slots: TabSlot[] = buttons.map((btn) => {
    const r = btn.getBoundingClientRect();
    return {
      x: r.left - baseRect.left + r.width * 0.5,
      w: r.width,
      off: btn.disabled || btn.getAttribute('aria-disabled') === 'true',
    };
  });
  return {
    size: { w: baseRect.width, h: baseRect.height, slots },
    originLeft: baseRect.left,
    originTop: baseRect.top,
  };
}

export interface DockMotionDriverConfig {
  getNavEl: () => HTMLElement | null;
  getSelectedIndex: () => number;
  getGlassMode: () => GlassSurfaceMode;
  isInstantMotion: () => boolean;
  isRestrainedMotion: () => boolean;
  isLocked: () => boolean;
  onFrame: (deform: TrackRubberTransform, stretch: ExternalLensStretch) => void;
}

export interface DockMotionDriver {
  handlePointerDown: (event: PointerEvent) => void;
  syncSelection: (index: number) => void;
  resetImmediate: () => void;
  destroy: () => void;
}

export function createDockMotionDriver(cfg: DockMotionDriverConfig): DockMotionDriver {
  let motion: TabBarMotion | null = null;
  let activePointerId: number | null = null;
  let originLeft = 0;
  let originTop = 0;
  let barWidthPx = 0;
  let lastFrame: TabBarFrame | null = null;
  let lastDeformKey = '0,0,1,1,50% 50%';
  let lastStretchKey = '1,1,0,0,0,0';

  const emit = (deform: TrackRubberTransform, stretch: ExternalLensStretch) => {
    const dKey = `${deform.translateX},${deform.translateY},${deform.scaleX},${deform.scaleY},${deform.origin}`;
    const sKey = `${stretch.sx},${stretch.sy},${stretch.tx ?? 0},${stretch.ty ?? 0},${stretch.overlayShiftX ?? 0},${stretch.overlayShiftY ?? 0}`;
    if (dKey === lastDeformKey && sKey === lastStretchKey) return;
    lastDeformKey = dKey;
    lastStretchKey = sKey;
    cfg.onFrame(deform, stretch);
  };

  const scheduler: DualClockScheduler = createDualClockScheduler({
    onStep: (dt) => {
      if (!motion || cfg.isLocked() || cfg.isInstantMotion() || cfg.getGlassMode() !== 'liquid') {
        lastFrame = null;
        emit({ ...IDENTITY_TRACK_RUBBER_TRANSFORM }, IDENTITY_EXTERNAL_LENS_STRETCH);
        return false;
      }
      const frame = motion.step(dt);
      lastFrame = frame;
      const deform = resolveTabBarDockTransform(
        frame,
        cfg.getGlassMode(),
        cfg.isInstantMotion(),
        cfg.isLocked(),
      );
      const stretch = resolveTabBarExternalStretch(
        frame,
        cfg.getGlassMode(),
        cfg.isInstantMotion() || cfg.isRestrainedMotion(),
        deform,
        barWidthPx,
      );
      emit(deform, stretch);
      if (!frame.moving) {
        if (activePointerId === null) {
          emit({ ...IDENTITY_TRACK_RUBBER_TRANSFORM }, IDENTITY_EXTERNAL_LENS_STRETCH);
        }
        return false;
      }
      return true;
    },
  });

  const detachWindowListeners = () => {
    if (typeof window === 'undefined') return;
    window.removeEventListener('pointermove', onWindowMove);
    window.removeEventListener('pointerup', onWindowEnd);
    window.removeEventListener('pointercancel', onWindowEnd);
    window.removeEventListener('blur', onWindowBlur);
  };

  const ensureMotion = (): TabBarMotion | null => {
    const navEl = cfg.getNavEl();
    if (!navEl) return null;
    const measured = measureTabBarSize(navEl);
    if (!measured) return null;
    originLeft = measured.originLeft;
    originTop = measured.originTop;
    barWidthPx = measured.size.w;
    if (!motion) {
      motion = createTabBarMotion(measured.size, Math.max(0, cfg.getSelectedIndex()));
    } else {
      motion.layout(measured.size);
    }
    return motion;
  };

  const onWindowMove = (event: PointerEvent) => {
    if (activePointerId === null || event.pointerId !== activePointerId || !motion) return;
    motion.move({ x: event.clientX - originLeft, y: event.clientY - originTop });
    scheduler.start();
  };

  const releasePointer = (choose: boolean) => {
    activePointerId = null;
    detachWindowListeners();
    if (!motion) return;
    motion.release(choose);
    scheduler.start();
  };

  const onWindowEnd = (event: PointerEvent) => {
    if (activePointerId === null || event.pointerId !== activePointerId) return;
    releasePointer(event.type === 'pointerup');
  };

  const onWindowBlur = () => {
    if (activePointerId !== null) releasePointer(false);
  };

  const resetImmediate = () => {
    activePointerId = null;
    detachWindowListeners();
    scheduler.stop();
    lastFrame = null;
    motion?.rest(Math.max(0, cfg.getSelectedIndex()));
    emit({ ...IDENTITY_TRACK_RUBBER_TRANSFORM }, IDENTITY_EXTERNAL_LENS_STRETCH);
  };

  const onVisibilityChange = () => {
    if (typeof document !== 'undefined' && document.hidden) {
      resetImmediate();
    }
  };

  if (typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', onVisibilityChange);
  }

  return {
    handlePointerDown(event: PointerEvent) {
      if (
        cfg.isLocked() ||
        cfg.isInstantMotion() ||
        cfg.getGlassMode() !== 'liquid' ||
        event.button !== 0 ||
        activePointerId !== null
      ) {
        return;
      }
      const m = ensureMotion();
      if (!m) return;
      if (!lastFrame?.moving) {
        m.rest(Math.max(0, cfg.getSelectedIndex()));
      }
      const ok = m.press({ x: event.clientX - originLeft, y: event.clientY - originTop });
      if (!ok) return;
      activePointerId = event.pointerId;
      if (typeof window !== 'undefined') {
        window.addEventListener('pointermove', onWindowMove);
        window.addEventListener('pointerup', onWindowEnd);
        window.addEventListener('pointercancel', onWindowEnd);
        window.addEventListener('blur', onWindowBlur);
      }
      scheduler.start();
    },
    syncSelection(index: number) {
      if (index < 0 || activePointerId !== null) return;
      if (cfg.isLocked() || cfg.isInstantMotion() || cfg.getGlassMode() !== 'liquid') {
        motion?.rest(index);
        return;
      }
      const m = ensureMotion();
      if (!m || m.selected === index) return;
      m.select(index);
      scheduler.start();
    },
    resetImmediate,
    destroy() {
      activePointerId = null;
      detachWindowListeners();
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', onVisibilityChange);
      }
      scheduler.stop();
      motion = null;
      lastFrame = null;
    },
  };
}

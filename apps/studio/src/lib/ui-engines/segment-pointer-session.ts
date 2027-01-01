import {
  applyRubberBand,
  type computeJellyImpactImpulse,
  projectInertiaPosition,
  resolveNearestEnabledIndex,
} from '../spring-physics';
import type { GlassSurfaceMode } from '../types';
import type { KineticMotionSpec } from '../visual/motion-registry';
import type { DropletCanvasHandle } from './liquid-segment-controller.svelte';
import type { SegmentPhysicsState } from './segment-physics-stepper';

export interface SegmentItemRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface SegmentItemLike<V extends string = string> {
  id: V;
  disabled?: boolean;
  title?: string;
}

export const DRAG_THRESHOLD_PX = 4;
export const DRAG_AXIS_LOCK_RATIO = 1.35;
export const CROSS_SCROLL_CANCEL_PX = 8;
export const CROSS_SCROLL_CANCEL_RATIO = 1.2;

export interface SegmentPointerState<T extends string> {
  pointerArmed: boolean;
  activePointerId: number | null;
  pointerStartX: number;
  pointerStartY: number;
  dragGrabOffset: number;
  lastPointerCoord: number;
  lastPointerTs: number;
  pointerVelocity: number;
  suppressNextClick: boolean;
  suppressClickUntilMs: number;
  dragCommitToken: number;
  dragStartValue: T | null;
  externalValueChangedDuringDrag: boolean;
  cachedDragTrackBox: DOMRect | null;
}

export function createSegmentPointerState<T extends string>(): SegmentPointerState<T> {
  return {
    pointerArmed: false,
    activePointerId: null,
    pointerStartX: 0,
    pointerStartY: 0,
    dragGrabOffset: 0,
    lastPointerCoord: 0,
    lastPointerTs: 0,
    pointerVelocity: 0,
    suppressNextClick: false,
    suppressClickUntilMs: 0,
    dragCommitToken: 0,
    dragStartValue: null,
    externalValueChangedDuringDrag: false,
    cachedDragTrackBox: null,
  };
}

export interface SegmentPointerHost<T extends string> {
  readonly ptr: SegmentPointerState<T>;
  readonly phys: SegmentPhysicsState;
  readonly cfg: {
    getTrackEl: () => HTMLDivElement | null;
    getItems: () => ReadonlyArray<SegmentItemLike<T>>;
    getValue: () => T | null;
    getOrientation: () => 'horizontal' | 'vertical';
    getDisabled: () => boolean;
    getDropletCanvas: () => DropletCanvasHandle | null;
    onChange: (next: T) => void;
    computeImpact: typeof computeJellyImpactImpulse;
  };
  readonly state: {
    readonly itemRects: readonly SegmentItemRect[];
    readonly activeIndex: number;
    readonly hasActiveSelection: boolean;
    readonly effectiveDraggable: boolean;
    readonly isLiquidMode: boolean;
    readonly isInstantMotion: boolean;
    readonly reducedTransparency: boolean;
    readonly hasLiquidOptics: boolean;
    readonly glassMode: GlassSurfaceMode;
    readonly motionSpec: KineticMotionSpec;
    readonly destroyed: boolean;
    readonly measuredReady: boolean;
    readonly needsRemeasure: boolean;
    isPressed: boolean;
    isDragging: boolean;
    previewId: T | null;
    keyboardFocusVisible: boolean;
    initializedSnap: boolean;
  };
  clearHover: () => void;
  measureRectsNow: (snap: boolean) => boolean;
  applyPressCompress: () => void;
  startSpringAnimation: () => void;
  stopAnimation: () => void;
  animateToIndex: (idx: number) => void;
  releasePressVisual: () => void;
}

export function computeSegmentDragBounds(
  itemRects: readonly SegmentItemRect[],
  orientation: 'horizontal' | 'vertical',
): { min: number; max: number } {
  const first = itemRects[0];
  const last = itemRects[itemRects.length - 1];
  if (!first || !last) return { min: 0, max: 0 };
  return orientation === 'horizontal'
    ? { min: first.x, max: last.x }
    : { min: first.y, max: last.y };
}

export function resolveSegmentPreviewIndex<T extends string>(
  centerPx: number,
  items: ReadonlyArray<SegmentItemLike<T>>,
  itemRects: readonly SegmentItemRect[],
  orientation: 'horizontal' | 'vertical',
  fallbackIndex: number,
): number {
  const centers = items.map((entry, idx) => {
    const r = itemRects[idx];
    const center = r ? (orientation === 'horizontal' ? r.x + r.w * 0.5 : r.y + r.h * 0.5) : 0;
    return { center, disabled: entry.disabled };
  });
  return resolveNearestEnabledIndex(centerPx, centers, fallbackIndex);
}

export function computeRubberClampedOrigin(
  desiredOrigin: number,
  bounds: { min: number; max: number },
): { clampedOrigin: number; rawOvershoot: number } {
  if (desiredOrigin < bounds.min) {
    const rawOvershoot = desiredOrigin - bounds.min;
    return { clampedOrigin: bounds.min + applyRubberBand(rawOvershoot, 0.24, 68), rawOvershoot };
  }
  if (desiredOrigin > bounds.max) {
    const rawOvershoot = desiredOrigin - bounds.max;
    return { clampedOrigin: bounds.max + applyRubberBand(rawOvershoot, 0.24, 68), rawOvershoot };
  }
  return { clampedOrigin: desiredOrigin, rawOvershoot: 0 };
}

export function runPointerDown<T extends string>(
  host: SegmentPointerHost<T>,
  event: PointerEvent,
): void {
  const trackEl = host.cfg.getTrackEl();
  if (host.cfg.getDisabled() || event.button !== 0 || !trackEl) return;
  host.state.keyboardFocusVisible = false;
  host.ptr.suppressNextClick = false;
  host.ptr.suppressClickUntilMs = 0;
  host.clearHover();
  host.ptr.dragCommitToken += 1;
  if (!host.state.hasActiveSelection) return;

  if (!host.state.measuredReady || host.state.needsRemeasure) {
    host.measureRectsNow(false);
  }

  const targetBtn =
    event.target instanceof Element
      ? event.target.closest<HTMLButtonElement>('[data-segment-id]')
      : null;
  const pressedInactiveItem =
    targetBtn !== null && targetBtn.dataset.segmentId !== host.cfg.getValue();

  const trackBox = trackEl.getBoundingClientRect();
  const orientation = host.cfg.getOrientation();
  const relCoord =
    orientation === 'horizontal'
      ? event.clientX - trackBox.left - (trackEl.clientLeft || 0)
      : event.clientY - trackBox.top - (trackEl.clientTop || 0);
  const currentOrigin =
    orientation === 'horizontal' ? host.phys.axisX.start.value : host.phys.axisY.start.value;
  const currentSpan =
    orientation === 'horizontal'
      ? host.phys.axisX.end.value - host.phys.axisX.start.value
      : host.phys.axisY.end.value - host.phys.axisY.start.value;
  const inThumb =
    !pressedInactiveItem &&
    currentSpan > 0 &&
    relCoord >= currentOrigin &&
    relCoord <= currentOrigin + currentSpan;

  if (!inThumb) {
    host.state.isPressed = false;
    host.ptr.pointerArmed = false;
    host.ptr.activePointerId = null;
    host.ptr.cachedDragTrackBox = null;
    host.phys.targetOvershoot = 0;
    if (host.state.hasLiquidOptics) host.cfg.getDropletCanvas()?.prepareForInteraction();
    return;
  }

  host.state.isPressed = true;
  host.phys.targetOvershoot = 0;
  if (host.state.isLiquidMode && !host.state.isInstantMotion && !host.state.reducedTransparency) {
    host.cfg.getDropletCanvas()?.prepareForInteraction();
    host.startSpringAnimation();
  } else if (host.state.motionSpec.enablePressCompress) {
    host.applyPressCompress();
  }

  if (!host.state.effectiveDraggable || host.cfg.getItems().length < 2) return;
  host.ptr.pointerArmed = true;
  host.ptr.activePointerId = event.pointerId;
  host.ptr.cachedDragTrackBox = trackBox;
  host.ptr.dragStartValue = host.cfg.getValue();
  host.ptr.externalValueChangedDuringDrag = false;
  host.ptr.pointerStartX = event.clientX;
  host.ptr.pointerStartY = event.clientY;
  host.ptr.lastPointerCoord = relCoord;
  host.ptr.lastPointerTs = performance.now();
  host.ptr.pointerVelocity = 0;
  host.ptr.dragGrabOffset = relCoord - currentOrigin;
}

export function runPointerMove<T extends string>(
  host: SegmentPointerHost<T>,
  event: PointerEvent,
): void {
  const trackEl = host.cfg.getTrackEl();
  if (!host.ptr.pointerArmed || event.pointerId !== host.ptr.activePointerId || !trackEl) return;
  const orientation = host.cfg.getOrientation();
  const dx = event.clientX - host.ptr.pointerStartX;
  const dy = event.clientY - host.ptr.pointerStartY;
  const primaryDelta = orientation === 'horizontal' ? Math.abs(dx) : Math.abs(dy);
  const crossDelta = orientation === 'horizontal' ? Math.abs(dy) : Math.abs(dx);

  if (!host.state.isDragging) {
    if (
      crossDelta >= CROSS_SCROLL_CANCEL_PX &&
      crossDelta > primaryDelta * CROSS_SCROLL_CANCEL_RATIO
    ) {
      host.ptr.pointerArmed = false;
      host.ptr.activePointerId = null;
      host.ptr.cachedDragTrackBox = null;
      host.ptr.dragStartValue = null;
      host.ptr.externalValueChangedDuringDrag = false;
      host.state.isPressed = false;
      host.phys.targetOvershoot = 0;
      host.ptr.suppressNextClick = true;
      host.ptr.suppressClickUntilMs =
        (typeof performance !== 'undefined' ? performance.now() : Date.now()) + 400;
      host.releasePressVisual();
      return;
    }
    if (primaryDelta < DRAG_THRESHOLD_PX || primaryDelta <= crossDelta * DRAG_AXIS_LOCK_RATIO) {
      return;
    }
    host.state.isDragging = true;
    host.phys.tapFlightActive = false;
    host.clearHover();
    host.ptr.suppressNextClick = true;
    host.ptr.suppressClickUntilMs =
      (typeof performance !== 'undefined' ? performance.now() : Date.now()) + 400;
    try {
      trackEl.setPointerCapture(event.pointerId);
    } catch {
      // 测试环境可能不支持 pointer capture
    }
  }

  const trackBox = host.ptr.cachedDragTrackBox ?? trackEl.getBoundingClientRect();
  const relCoord =
    orientation === 'horizontal'
      ? event.clientX - trackBox.left - (trackEl.clientLeft || 0)
      : event.clientY - trackBox.top - (trackEl.clientTop || 0);
  const now = performance.now();
  const dtSec = Math.max((now - host.ptr.lastPointerTs) / 1000, 1 / 240);
  const instantVel = (relCoord - host.ptr.lastPointerCoord) / dtSec;
  host.ptr.pointerVelocity = host.ptr.pointerVelocity * 0.55 + instantVel * 0.45;
  host.ptr.lastPointerCoord = relCoord;
  host.ptr.lastPointerTs = now;

  const rects = host.state.itemRects;
  const bounds = computeSegmentDragBounds(rects, orientation);
  const { clampedOrigin, rawOvershoot } = computeRubberClampedOrigin(
    relCoord - host.ptr.dragGrabOffset,
    bounds,
  );
  host.phys.targetOvershoot = rawOvershoot;

  const currentSpan =
    orientation === 'horizontal'
      ? host.phys.axisX.end.value - host.phys.axisX.start.value
      : host.phys.axisY.end.value - host.phys.axisY.start.value;
  const nearestIdx = resolveSegmentPreviewIndex(
    clampedOrigin + currentSpan * 0.5,
    host.cfg.getItems(),
    rects,
    orientation,
    host.state.activeIndex,
  );
  const nearestItem = host.cfg.getItems()[nearestIdx];
  const nearestRect = rects[nearestIdx];
  host.state.previewId = nearestItem ? nearestItem.id : null;

  if (orientation === 'horizontal') {
    host.phys.targetX = clampedOrigin;
    if (nearestRect) {
      host.phys.targetY = nearestRect.y;
      host.phys.targetW = nearestRect.w;
      host.phys.targetH = nearestRect.h;
    }
  } else {
    host.phys.targetY = clampedOrigin;
    if (nearestRect) {
      host.phys.targetX = nearestRect.x;
      host.phys.targetW = nearestRect.w;
      host.phys.targetH = nearestRect.h;
    }
  }
  host.startSpringAnimation();
}

export function runFinishDrag<T extends string>(
  host: SegmentPointerHost<T>,
  cancelled: boolean,
): void {
  const wasPressed = host.state.isPressed;
  host.state.isPressed = false;
  host.phys.targetOvershoot = 0;
  host.ptr.cachedDragTrackBox = null;
  if (!host.ptr.pointerArmed) {
    if (wasPressed) host.releasePressVisual();
    return;
  }

  const wasDragging = host.state.isDragging;
  const pointerId = host.ptr.activePointerId;
  const startValue = host.ptr.dragStartValue;
  const liveValue = host.cfg.getValue();
  const externalChanged = host.ptr.externalValueChangedDuringDrag || liveValue !== startValue;
  host.ptr.pointerArmed = false;
  host.ptr.activePointerId = null;
  host.ptr.dragStartValue = null;
  host.ptr.externalValueChangedDuringDrag = false;

  const trackEl = host.cfg.getTrackEl();
  if (trackEl && pointerId !== null) {
    try {
      if (trackEl.hasPointerCapture(pointerId)) trackEl.releasePointerCapture(pointerId);
    } catch {
      // 忽略已释放指针异常
    }
  }

  if (!wasDragging) {
    if (wasPressed) host.releasePressVisual();
    return;
  }

  host.state.isDragging = false;
  host.state.previewId = null;
  if (cancelled) {
    if (host.state.hasActiveSelection) host.animateToIndex(host.state.activeIndex);
    else {
      host.state.initializedSnap = false;
      host.stopAnimation();
    }
    return;
  }

  const orientation = host.cfg.getOrientation();
  const currentCenter =
    orientation === 'horizontal'
      ? (host.phys.axisX.start.value + host.phys.axisX.end.value) * 0.5
      : (host.phys.axisY.start.value + host.phys.axisY.end.value) * 0.5;
  const projectedCenter = projectInertiaPosition(currentCenter, host.ptr.pointerVelocity);
  const targetIdx = resolveSegmentPreviewIndex(
    projectedCenter,
    host.cfg.getItems(),
    host.state.itemRects,
    orientation,
    host.state.activeIndex,
  );
  const targetEntry = host.cfg.getItems()[targetIdx];

  const injectedVel = host.ptr.pointerVelocity * 0.45;
  if (orientation === 'horizontal') {
    host.phys.axisX = {
      start: { value: host.phys.axisX.start.value, velocity: injectedVel },
      end: { value: host.phys.axisX.end.value, velocity: injectedVel },
    };
  } else {
    host.phys.axisY = {
      start: { value: host.phys.axisY.start.value, velocity: injectedVel },
      end: { value: host.phys.axisY.end.value, velocity: injectedVel },
    };
  }

  if (
    host.state.isLiquidMode &&
    !host.state.isInstantMotion &&
    !host.state.reducedTransparency &&
    host.state.motionSpec.indicatorStrategy !== 'smooth-spring' &&
    Math.abs(host.ptr.pointerVelocity) > 220
  ) {
    const releaseImpulse = host.cfg.computeImpact(
      host.ptr.pointerVelocity,
      0,
      1 / 60,
      host.state.glassMode,
      host.state.isInstantMotion,
      true,
    );
    host.phys.springJelly = {
      value: host.phys.springJelly.value,
      velocity: Math.max(
        -9.5,
        Math.min(9.5, host.phys.springJelly.velocity + releaseImpulse * 0.65),
      ),
    };
  }

  if (!targetEntry || targetEntry.disabled || (externalChanged && targetEntry.id === startValue)) {
    if (host.state.hasActiveSelection) host.animateToIndex(host.state.activeIndex);
    else {
      host.state.initializedSnap = false;
      host.stopAnimation();
    }
    return;
  }

  host.animateToIndex(targetIdx);
  if (targetEntry.id !== liveValue) {
    const expectedId = targetEntry.id;
    const commitToken = ++host.ptr.dragCommitToken;
    host.cfg.onChange(expectedId);
    queueMicrotask(() => {
      if (commitToken !== host.ptr.dragCommitToken || host.state.isDragging || host.state.destroyed)
        return;
      if (host.cfg.getValue() !== expectedId) {
        if (host.state.hasActiveSelection) host.animateToIndex(host.state.activeIndex);
        else {
          host.state.initializedSnap = false;
          host.stopAnimation();
        }
      }
    });
  }
}

export function resolveKeyboardNavigationIndex<T extends string>(
  key: string,
  items: ReadonlyArray<SegmentItemLike<T>>,
  currentIdx: number,
  orientation: 'horizontal' | 'vertical',
): number | null {
  const isHoriz = orientation === 'horizontal';
  const prevKey = isHoriz ? 'ArrowLeft' : 'ArrowUp';
  const nextKey = isHoriz ? 'ArrowRight' : 'ArrowDown';

  const enabledIndices: number[] = [];
  for (let i = 0; i < items.length; i += 1) {
    if (!items[i]?.disabled) enabledIndices.push(i);
  }
  if (enabledIndices.length === 0) return null;

  const posInEnabled = Math.max(0, enabledIndices.indexOf(currentIdx));
  let targetEnabledPos: number | null = null;

  if (key === nextKey) targetEnabledPos = (posInEnabled + 1) % enabledIndices.length;
  else if (key === prevKey)
    targetEnabledPos = (posInEnabled - 1 + enabledIndices.length) % enabledIndices.length;
  else if (key === 'Home') targetEnabledPos = 0;
  else if (key === 'End') targetEnabledPos = enabledIndices.length - 1;
  else return null;

  return enabledIndices[targetEnabledPos] ?? null;
}

export function isKeyboardFocusTriggerKey(key: string): boolean {
  return (
    key === 'Tab' ||
    key === 'ArrowLeft' ||
    key === 'ArrowRight' ||
    key === 'ArrowUp' ||
    key === 'ArrowDown' ||
    key === 'Home' ||
    key === 'End' ||
    key === 'Enter' ||
    key === ' '
  );
}

export function runItemPointerEnter<T extends string>(
  host: {
    hoveredId: T | null;
    hoverRect: SegmentItemRect | null;
    hoverVisible: boolean;
    readonly isHoverSuppressed: boolean;
    readonly motionSpec: KineticMotionSpec;
    readonly cfg: {
      getDisabled: () => boolean;
      getValue: () => T | null;
      getItems: () => ReadonlyArray<SegmentItemLike<T>>;
    };
    readonly itemRects: readonly SegmentItemRect[];
    readonly needsRemeasure: boolean;
    scheduleBatchedMeasure: (snap: boolean, cb: () => void, defer: boolean) => void;
  },
  id: T,
  idx: number,
): void {
  host.hoveredId = id;
  if (
    !host.motionSpec.enableMagneticHover ||
    host.cfg.getDisabled() ||
    host.isHoverSuppressed ||
    id === host.cfg.getValue()
  ) {
    host.hoverVisible = false;
    return;
  }
  const entry = host.cfg.getItems()[idx];
  if (!entry || entry.disabled) {
    host.hoverVisible = false;
    return;
  }
  if (host.needsRemeasure) {
    host.scheduleBatchedMeasure(
      false,
      () => {
        if (host.hoveredId !== id || host.isHoverSuppressed) return;
        const measured = host.itemRects[idx];
        if (measured && measured.w > 0 && measured.h > 0) {
          host.hoverRect = measured;
          host.hoverVisible = true;
        }
      },
      true,
    );
    return;
  }
  const rect = host.itemRects[idx];
  if (rect && rect.w > 0 && rect.h > 0) {
    host.hoverRect = rect;
    host.hoverVisible = true;
  }
}

export function runSegmentKeydown<T extends string>(
  host: {
    readonly ptr: SegmentPointerState<T>;
    readonly cfg: {
      getDisabled: () => boolean;
      getItems: () => ReadonlyArray<SegmentItemLike<T>>;
      getOrientation: () => 'horizontal' | 'vertical';
      getButtonEls: () => ReadonlyArray<HTMLButtonElement | null>;
    };
    readonly activeIndex: number;
    keyboardFocusVisible: boolean;
    selectItem: (id: T) => void;
  },
  event: KeyboardEvent,
): void {
  const items = host.cfg.getItems();
  if (host.cfg.getDisabled() || items.length === 0) return;
  host.ptr.suppressNextClick = false;
  host.ptr.suppressClickUntilMs = 0;
  if (isKeyboardFocusTriggerKey(event.key)) host.keyboardFocusVisible = true;
  const nextIdx = resolveKeyboardNavigationIndex(
    event.key,
    items,
    host.activeIndex,
    host.cfg.getOrientation(),
  );
  if (nextIdx === null) return;
  event.preventDefault();
  const nextEntry = items[nextIdx];
  if (!nextEntry) return;
  host.selectItem(nextEntry.id);
  host.cfg.getButtonEls()[nextIdx]?.focus();
}

import {
  createElasticWrapAxisState,
  isElasticWrapAxisSettled,
  isJellySpringSettled,
} from '../spring-physics';
import type { SegmentPhysicsState } from './segment-physics-stepper';
import { applyTapFlightKick } from './segment-physics-stepper';
import type { SegmentItemLike, SegmentItemRect } from './segment-pointer-session';

export interface SegmentSyncController<T extends string> {
  readonly phys: SegmentPhysicsState;
  readonly isDragging: boolean;
  readonly isLiquidMode: boolean;
  readonly reducedTransparency: boolean;
  readonly hasActiveSelection: boolean;
  readonly measuredReady: boolean;
  readonly activeIndex: number;
  readonly indicatorStrategy: 'elastic-wrap' | 'smooth-spring' | 'instant';
  readonly variant: 'control' | 'dock';
  readonly itemRects: readonly SegmentItemRect[];
  readonly isSchedulerRunning: () => boolean;
  readonly hasTrackEl: () => boolean;
  readonly isViewActive: () => boolean;
  readonly getValue: () => T | null;
  readonly getItems: () => ReadonlyArray<SegmentItemLike<T>>;
  readonly needsGeometryRemeasure: () => boolean;
  hoveredId: T | null;
  hoverVisible: boolean;
  previewId: T | null;
  initializedSnap: boolean;
  geometryDirty: boolean;
  needsSyncOnVisible: boolean;
  lastSyncedValue: T | null | undefined;
  readonly dragStartValue: T | null;
  externalValueChangedDuringDrag: boolean;
  invalidateScene: () => void;
  setStableBaseSize: (w: number, h: number) => void;
  snapToRect: (rect: SegmentItemRect) => void;
  startSpringAnimation: () => void;
  clearSelectionTransient: () => void;
  scheduleBatchedMeasure: (
    snapToActiveIfIdle: boolean,
    afterMeasure?: () => void,
    deferToRaf?: boolean,
  ) => void;
}

export function runAnimateToIndex<T extends string>(
  ctrl: SegmentSyncController<T>,
  index: number,
): void {
  const rect = ctrl.itemRects[index];
  if (!rect || rect.w <= 0 || rect.h <= 0) return;
  ctrl.phys.targetX = rect.x;
  ctrl.phys.targetY = rect.y;
  ctrl.phys.targetW = rect.w;
  ctrl.phys.targetH = rect.h;
  ctrl.setStableBaseSize(rect.w, rect.h);
  ctrl.previewId = null;
  ctrl.hoverVisible = false;

  if (!ctrl.initializedSnap || ctrl.indicatorStrategy === 'instant') {
    ctrl.initializedSnap = true;
    ctrl.snapToRect(rect);
    return;
  }

  const targetEndX = rect.x + rect.w;
  const targetEndY = rect.y + rect.h;
  const dist =
    Math.abs(rect.x - ctrl.phys.axisX.start.value) +
    Math.abs(targetEndX - ctrl.phys.axisX.end.value) +
    Math.abs(rect.y - ctrl.phys.axisY.start.value) +
    Math.abs(targetEndY - ctrl.phys.axisY.end.value);
  const hasResidual =
    Math.abs(ctrl.phys.springLift.value) > 0.05 ||
    Math.abs(ctrl.phys.springOvershoot.value) > 0.05 ||
    !isJellySpringSettled(ctrl.phys.springJelly.value, 0, ctrl.phys.springJelly.velocity) ||
    !isElasticWrapAxisSettled(ctrl.phys.axisX, rect.x, targetEndX) ||
    !isElasticWrapAxisSettled(ctrl.phys.axisY, rect.y, targetEndY);

  if (dist < 0.25 && !hasResidual && !ctrl.isSchedulerRunning()) {
    ctrl.snapToRect(rect);
    return;
  }

  if (!ctrl.isDragging && dist > 4 && ctrl.isLiquidMode && !ctrl.reducedTransparency) {
    applyTapFlightKick(ctrl.phys, {
      variant: ctrl.variant,
      isSmooth: ctrl.indicatorStrategy === 'smooth-spring',
      wasRunning: ctrl.isSchedulerRunning(),
    });
  }
  ctrl.startSpringAnimation();
}

export function runSyncSelectionEffect<T extends string>(ctrl: SegmentSyncController<T>): void {
  const nextValue = ctrl.getValue();
  if (nextValue !== ctrl.lastSyncedValue) {
    ctrl.lastSyncedValue = nextValue;
    ctrl.hoveredId = null;
    ctrl.hoverVisible = false;
    ctrl.invalidateScene();
  }
  if (!ctrl.hasTrackEl()) return;
  if (!ctrl.isViewActive()) {
    ctrl.needsSyncOnVisible = true;
    return;
  }
  if (ctrl.needsSyncOnVisible) {
    ctrl.needsSyncOnVisible = false;
    ctrl.geometryDirty = true;
    if (!ctrl.hasActiveSelection) ctrl.clearSelectionTransient();
    else ctrl.scheduleBatchedMeasure(true);
    return;
  }
  if (ctrl.hoveredId !== null && ctrl.hoveredId === nextValue) {
    ctrl.hoveredId = null;
    ctrl.hoverVisible = false;
  }
  if (!ctrl.hasActiveSelection) {
    ctrl.clearSelectionTransient();
    return;
  }
  if (!ctrl.initializedSnap) {
    if (!ctrl.measuredReady || ctrl.needsGeometryRemeasure()) {
      ctrl.scheduleBatchedMeasure(true);
      return;
    }
    const activeRect = ctrl.itemRects[ctrl.activeIndex];
    if (activeRect && activeRect.w > 0 && activeRect.h > 0) {
      ctrl.initializedSnap = true;
      ctrl.snapToRect(activeRect);
      return;
    }
    ctrl.scheduleBatchedMeasure(true);
    return;
  }
  if (ctrl.isDragging) {
    if (ctrl.getValue() !== ctrl.dragStartValue) {
      ctrl.externalValueChangedDuringDrag = true;
    }
    return;
  }
  if (ctrl.needsGeometryRemeasure()) {
    ctrl.scheduleBatchedMeasure(false, () => runAnimateToIndex(ctrl, ctrl.activeIndex));
    return;
  }
  runAnimateToIndex(ctrl, ctrl.activeIndex);
}

export function snapPhysicsToRect(phys: SegmentPhysicsState, rect: SegmentItemRect): void {
  phys.axisX = createElasticWrapAxisState(rect.x, rect.x + rect.w);
  phys.axisY = createElasticWrapAxisState(rect.y, rect.y + rect.h);
  phys.targetX = rect.x;
  phys.targetY = rect.y;
  phys.targetW = rect.w;
  phys.targetH = rect.h;
}

export function applyMeasuredRectsSnapshot<T extends string>(
  ctrl: {
    trackW: number;
    trackH: number;
    itemRects: SegmentItemRect[];
    geometryDirty: boolean;
    lastGeometrySig: string;
    hoveredId: T | null;
    hoverRect: SegmentItemRect | null;
    hoverVisible: boolean;
    measuredReady: boolean;
    initializedSnap: boolean;
    readonly activeIndex: number;
    readonly isDragging: boolean;
    readonly indicatorStrategy: 'elastic-wrap' | 'smooth-spring' | 'instant';
    readonly phys: SegmentPhysicsState;
    getItems: () => ReadonlyArray<SegmentItemLike<T>>;
    isSchedulerRunning: () => boolean;
    snapToRect: (rect: SegmentItemRect) => void;
  },
  snap: { trackW: number; trackH: number; rects: SegmentItemRect[]; sig: string },
  snapToActiveIfIdle = false,
): boolean {
  ctrl.trackW = snap.trackW;
  ctrl.trackH = snap.trackH;
  ctrl.itemRects = snap.rects;
  ctrl.geometryDirty = false;
  ctrl.lastGeometrySig = snap.sig;
  if (ctrl.hoveredId !== null) {
    const idx = ctrl.getItems().findIndex((entry) => entry.id === ctrl.hoveredId);
    const r = idx >= 0 ? ctrl.itemRects[idx] : null;
    if (r && r.w > 0 && r.h > 0) ctrl.hoverRect = r;
    else ctrl.hoverVisible = false;
  }
  const activeRect = ctrl.itemRects[ctrl.activeIndex];
  if (!activeRect || activeRect.w <= 0 || activeRect.h <= 0) return false;
  ctrl.measuredReady = true;
  if (!ctrl.initializedSnap || ctrl.indicatorStrategy === 'instant') {
    ctrl.initializedSnap = true;
    ctrl.snapToRect(activeRect);
  } else if (snapToActiveIfIdle && !ctrl.isDragging) {
    ctrl.phys.targetX = activeRect.x;
    ctrl.phys.targetY = activeRect.y;
    ctrl.phys.targetW = activeRect.w;
    ctrl.phys.targetH = activeRect.h;
    if (!ctrl.isSchedulerRunning()) ctrl.snapToRect(activeRect);
  }
  return true;
}

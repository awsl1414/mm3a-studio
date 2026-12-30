<script module lang="ts">
export interface LiquidGlassSegmentItem<V extends string = string> {
  id: V;
  disabled?: boolean;
  title?: string;
}
</script>

<script lang="ts" generics="T extends string">
import { onMount, type Snippet } from 'svelte';
import {
  applyRubberBand,
  computeDropletBreakoutScale,
  computeProximityLensBoost,
  computeStretchSquash,
  createDualClockScheduler,
  FROSTED_POSITION_SPRING,
  isAppleWebKitUserAgent,
  isSpringSettled,
  LIQUID_DRAG_SPRING,
  LIQUID_LIFT_SPRING,
  LIQUID_POSITION_SPRING,
  LIQUID_SIZE_SPRING,
  MAX_NON_DRAG_ANIMATION_MS,
  projectInertiaPosition,
  resolveNearestEnabledIndex,
  stepSpring1D,
} from '../../lib/spring-physics';
import { glassStore } from '../../lib/stores';

interface Props {
  items: ReadonlyArray<LiquidGlassSegmentItem<T>>;
  value: T | null;
  orientation?: 'horizontal' | 'vertical';
  layout?: 'equal' | 'fit' | 'wrap';
  bare?: boolean;
  role?: 'radiogroup' | 'tablist' | 'navigation';
  ariaLabel: string;
  accent?: 'amber' | 'cyan' | 'emerald' | 'rose' | 'neutral';
  draggable?: boolean;
  refractContent?: boolean;
  disabled?: boolean;
  slotName?: string;
  emitNavId?: boolean;
  class?: string;
  trackClass?: string;
  itemClass?: string;
  onChange: (next: T) => void;
  item: Snippet<
    [{ item: LiquidGlassSegmentItem<T>; active: boolean; hovered: boolean; preview: boolean }]
  >;
}

interface ItemRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

const DRAG_THRESHOLD_PX = 4;

let {
  items,
  value,
  orientation = 'horizontal',
  layout = 'equal',
  bare = false,
  role = 'radiogroup',
  ariaLabel,
  accent = 'cyan',
  draggable = true,
  refractContent = true,
  disabled = false,
  slotName,
  emitNavId = false,
  class: rootClass = '',
  trackClass = '',
  itemClass = '',
  onChange,
  item: itemSnippet,
}: Props = $props();

let trackEl = $state<HTMLDivElement | null>(null);
let buttonEls = $state<Array<HTMLButtonElement | null>>([]);
let hoveredId = $state<T | null>(null);
let previewId = $state<T | null>(null);
let isDragging = $state(false);
let isAnimating = $state(false);
let isPressed = $state(false);
let keyboardFocusVisible = $state(false);
let reducedMotion = $state(false);

// 胶囊几何与光学实时状态（仅驱动 GPU transform 与滤镜选择，零 Layout Reflow）
let measuredReady = $state(false);
let trackW = $state(0);
let trackH = $state(0);
let thumbX = $state(0);
let thumbY = $state(0);
let thumbW = $state(0);
let thumbH = $state(0);
let thumbScaleX = $state(1);
let thumbScaleY = $state(1);
let motionEnergy = $state(0);
let flightEnergy = $state(0);
let lightShiftPct = $state(50);

// 内部物理引擎状态（非响应式变量，避免每帧触发无关组件树重算）
let itemRects: ItemRect[] = [];
let springX = { value: 0, velocity: 0 };
let springY = { value: 0, velocity: 0 };
let springW = { value: 0, velocity: 0 };
let springH = { value: 0, velocity: 0 };
// 独立液滴浮升弹簧（0..100 标度，复用 isSpringSettled 精度阈值，实现 Apple 突破轨道膨起与弹性回落）
let springLift = { value: 0, velocity: 0 };
let targetX = 0;
let targetY = 0;
let targetW = 0;
let targetH = 0;
let targetLift = 0;
let initializedSnap = false;

// 真实 Apple WebKit / WKWebView 禁用 SVG Portal-Mirror 克隆滤镜，切到原生清透光学透镜避免空绘白块。
const isAppleWebKit =
  typeof navigator !== 'undefined' && isAppleWebKitUserAgent(navigator.userAgent);

// 指针按住连续拖动状态机
let pointerArmed = false;
let activePointerId: number | null = null;
let pointerStartX = 0;
let pointerStartY = 0;
let dragGrabOffset = 0;
let lastPointerCoord = 0;
let lastPointerTs = 0;
let pointerVelocity = 0;
let suppressNextClick = false;

const ACCENT_VARS: Record<NonNullable<Props['accent']>, string> = {
  cyan: 'var(--color-accent-cyan)',
  amber: 'var(--color-accent-amber)',
  emerald: 'var(--color-accent-emerald)',
  rose: 'var(--color-accent-rose)',
  neutral: 'var(--color-studio-ink)',
};

let accentColor = $derived(ACCENT_VARS[accent]);
let glassMode = $derived(glassStore.mode);
let isLiquidMode = $derived(glassMode === 'liquid');
let isFrostedMode = $derived(glassMode === 'frosted');
let layoutClass = $derived.by(() => {
  if (orientation === 'vertical') return 'flex flex-col gap-1';
  if (layout === 'fit') return 'inline-flex items-center gap-1';
  if (layout === 'wrap') return 'flex flex-wrap items-center gap-1';
  return 'grid grid-flow-col auto-cols-fr gap-1';
});
let effectiveDraggable = $derived(draggable && layout !== 'wrap');
let activeIdx = $derived(value === null ? -1 : items.findIndex((entry) => entry.id === value));
let hasActiveSelection = $derived(activeIdx >= 0);
let hasLiquidOptics = $derived(
  isLiquidMode &&
    refractContent &&
    !reducedMotion &&
    measuredReady &&
    hasActiveSelection &&
    trackW > 0 &&
    trackH > 0,
);
let useSvgPortalMirror = $derived(hasLiquidOptics && !isAppleWebKit);
let isLensActive = $derived(isDragging || isAnimating || (isPressed && isLiquidMode));
let isLensLive = $derived(hasLiquidOptics && (isDragging || (isAnimating && flightEnergy > 0.14)));
let activeFilterId = $derived(
  isDragging || isAnimating || motionEnergy > 0.05
    ? 'mm3a-lens-capsule-active'
    : 'mm3a-lens-capsule',
);
let mirrorOpacity = $derived(
  !hasLiquidOptics || !isLensActive
    ? 0
    : isDragging
      ? 1
      : isAnimating && flightEnergy > 0.14
        ? Math.min(1, 0.78 + flightEnergy * 0.22)
        : isPressed
          ? 0.55
          : 0,
);
let lensScale = $derived(
  !useSvgPortalMirror || !isLensActive
    ? 1
    : isDragging
      ? 1.12
      : isAnimating
        ? Math.round((1.035 + flightEnergy * 0.09) * 1000) / 1000
        : 1.045,
);
// 反向抵消胶囊突破外框时的各向异性缩放，使 Chromium Portal-Mirror 内的折射文字保持 100% 等比清晰放大
let mirrorScaleX = $derived(
  Math.round((lensScale / Math.max(thumbScaleX, 0.5)) * 10000) / 10000,
);
let mirrorScaleY = $derived(
  Math.round((lensScale / Math.max(thumbScaleY, 0.5)) * 10000) / 10000,
);
let renderedItems = $derived.by(() => {
  const applyWebKitProximity = isAppleWebKit && hasLiquidOptics && isLensActive;
  const thumbCenter =
    orientation === 'horizontal' ? thumbX + thumbW * 0.5 : thumbY + thumbH * 0.5;
  const thumbSpan = orientation === 'horizontal' ? thumbW : thumbH;
  const activeEnergy = isDragging
    ? 1
    : isAnimating
      ? Math.max(0.25, flightEnergy)
      : isPressed
        ? 0.5
        : 0;

  return items.map((entry, idx) => {
    let itemLensScale = 1;
    let itemLensBrightness = 1;
    if (applyWebKitProximity) {
      const rect = itemRects[idx];
      if (rect && rect.w > 0 && rect.h > 0) {
        const itemCenter =
          orientation === 'horizontal' ? rect.x + rect.w * 0.5 : rect.y + rect.h * 0.5;
        const boost = computeProximityLensBoost(itemCenter, thumbCenter, thumbSpan, activeEnergy);
        itemLensScale = boost.scale;
        itemLensBrightness = boost.brightness;
      }
    }
    return {
      entry,
      idx,
      isActive: value !== null && entry.id === value,
      isPreview: previewId === entry.id,
      isItemDisabled: disabled || Boolean(entry.disabled),
      itemLensScale,
      itemLensBrightness,
    };
  });
});

function activeItemIndex(): number {
  const idx = value === null ? -1 : items.findIndex((entry) => entry.id === value);
  return Math.max(idx, 0);
}

const springScheduler = createDualClockScheduler({
  onStep(dt, _source, elapsedMs) {
    if (!isDragging && !isPressed && elapsedMs >= MAX_NON_DRAG_ANIMATION_MS) {
      springX = { value: targetX, velocity: 0 };
      springY = { value: targetY, velocity: 0 };
      springW = { value: targetW, velocity: 0 };
      springH = { value: targetH, velocity: 0 };
      springLift = { value: 0, velocity: 0 };
      targetLift = 0;
      isAnimating = false;
      flightEnergy = 0;
      applyThumbVisual(targetX, targetY, targetW, targetH, 0, 0, 0);
      return false;
    }

    const posConfig = isDragging
      ? LIQUID_DRAG_SPRING
      : isLiquidMode
        ? LIQUID_POSITION_SPRING
        : FROSTED_POSITION_SPRING;

    springX = stepSpring1D(springX, targetX, dt, posConfig);
    springY = stepSpring1D(springY, targetY, dt, posConfig);
    springW = stepSpring1D(springW, targetW, dt, LIQUID_SIZE_SPRING);
    springH = stepSpring1D(springH, targetH, dt, LIQUID_SIZE_SPRING);

    const mainVel = orientation === 'horizontal' ? springX.velocity : springY.velocity;
    const remainingDist = Math.hypot(targetX - springX.value, targetY - springY.value);
    const desiredLift =
      !isLiquidMode || reducedMotion
        ? 0
        : isDragging
          ? 100
          : remainingDist > 6 || Math.abs(mainVel) > 130
            ? 100
            : isPressed
              ? 64
              : 0;
    targetLift = desiredLift;
    springLift = stepSpring1D(springLift, targetLift, dt, LIQUID_LIFT_SPRING);

    applyThumbVisual(
      springX.value,
      springY.value,
      springW.value,
      springH.value,
      mainVel,
      remainingDist,
      springLift.value / 100,
    );

    const settled =
      !isDragging &&
      !isPressed &&
      isSpringSettled(springX.value, targetX, springX.velocity) &&
      isSpringSettled(springY.value, targetY, springY.velocity) &&
      isSpringSettled(springW.value, targetW, springW.velocity) &&
      isSpringSettled(springH.value, targetH, springH.velocity) &&
      isSpringSettled(springLift.value, 0, springLift.velocity);

    if (settled) {
      springLift = { value: 0, velocity: 0 };
      targetLift = 0;
      isAnimating = false;
      flightEnergy = 0;
      applyThumbVisual(targetX, targetY, targetW, targetH, 0, 0, 0);
      return false;
    }
    return true;
  },
});

function stopAnimation(): void {
  springScheduler.stop();
  springLift = { value: 0, velocity: 0 };
  targetLift = 0;
  isAnimating = false;
  flightEnergy = 0;
}

function handleVisibilityChange(): void {
  if (springScheduler.isRunning()) {
    springScheduler.nudge();
  }
}

function applyThumbVisual(
  x: number,
  y: number,
  w: number,
  h: number,
  velocityMain: number,
  remainingDist = 0,
  liftRatio = 0,
): void {
  thumbX = x;
  thumbY = y;
  thumbW = w;
  thumbH = h;
  const deform = reducedMotion
    ? { scaleX: 1, scaleY: 1, energy: 0 }
    : computeStretchSquash(velocityMain, orientation, glassMode);
  const breakout = reducedMotion
    ? { scaleX: 1, scaleY: 1 }
    : computeDropletBreakoutScale(liftRatio, orientation, glassMode, velocityMain);
  thumbScaleX = breakout.scaleX;
  thumbScaleY = breakout.scaleY;
  const distEnergy = remainingDist > 0.5 ? Math.min(1, remainingDist / 40) : 0;
  const liftEnergy = Math.max(0, Math.min(1, liftRatio));
  motionEnergy = isDragging
    ? Math.max(deform.energy, liftEnergy, 0.78)
    : Math.max(deform.energy, distEnergy, liftEnergy);
  flightEnergy = isDragging
    ? 1
    : isAnimating
      ? Math.max(deform.energy, distEnergy, liftEnergy * 0.85)
      : 0;
  const dirShift = Math.max(-28, Math.min(28, (velocityMain / 1050) * 28));
  lightShiftPct = 50 + dirShift;
}

function snapToRect(rect: ItemRect): void {
  stopAnimation();
  springX = { value: rect.x, velocity: 0 };
  springY = { value: rect.y, velocity: 0 };
  springW = { value: rect.w, velocity: 0 };
  springH = { value: rect.h, velocity: 0 };
  springLift = { value: 0, velocity: 0 };
  targetX = rect.x;
  targetY = rect.y;
  targetW = rect.w;
  targetH = rect.h;
  targetLift = 0;
  applyThumbVisual(rect.x, rect.y, rect.w, rect.h, 0, 0, 0);
}

/**
 * 测量轨道与全部槽位几何。
 * 关键不变量：响应 value 切换时绝不传 snapToActiveIfIdle=true，避免在 animateToIndex 启动前把起点瞬间写死到新目标。
 */
function measureRects(snapToActiveIfIdle = false): boolean {
  if (!trackEl) return false;
  const trackBox = trackEl.getBoundingClientRect();
  if (trackBox.width <= 0 || trackBox.height <= 0) return false;

  trackW = trackBox.width;
  trackH = trackBox.height;

  const nextRects: ItemRect[] = [];
  for (let i = 0; i < items.length; i += 1) {
    const btn = buttonEls[i];
    if (!btn) {
      nextRects.push({ x: 0, y: 0, w: 0, h: 0 });
      continue;
    }
    const box = btn.getBoundingClientRect();
    // 还原 WebKit 光学微放大时的真实未缩放槽位几何，保证快速连续切换零偏移。
    const rawScale = Number(btn.dataset.lensScale || '1');
    const appliedScale = Number.isFinite(rawScale) && rawScale > 0.5 ? rawScale : 1;
    const unscaledW = box.width / appliedScale;
    const unscaledH = box.height / appliedScale;
    nextRects.push({
      x: box.left - trackBox.left + (box.width - unscaledW) * 0.5,
      y: box.top - trackBox.top + (box.height - unscaledH) * 0.5,
      w: unscaledW,
      h: unscaledH,
    });
  }
  itemRects = nextRects;
  const activeRect = itemRects[activeItemIndex()];
  if (!activeRect || activeRect.w <= 0 || activeRect.h <= 0) return false;

  measuredReady = true;
  if (!initializedSnap || reducedMotion) {
    initializedSnap = true;
    snapToRect(activeRect);
  } else if (snapToActiveIfIdle && !isDragging) {
    targetX = activeRect.x;
    targetY = activeRect.y;
    targetW = activeRect.w;
    targetH = activeRect.h;
    if (!springScheduler.isRunning()) {
      snapToRect(activeRect);
    }
  }
  return true;
}

function startSpringAnimation(): void {
  if (typeof window === 'undefined') return;
  if (reducedMotion || glassMode === 'off') {
    snapToRect({ x: targetX, y: targetY, w: targetW, h: targetH });
    return;
  }
  const travelDist = Math.hypot(targetX - springX.value, targetY - springY.value);
  isAnimating = true;
  if (travelDist > 1) {
    flightEnergy = Math.max(flightEnergy, Math.min(1, travelDist / 32));
    motionEnergy = Math.max(motionEnergy, flightEnergy);
  }
  if (springScheduler.isRunning()) {
    springScheduler.resetClockOrigin();
  } else {
    springScheduler.start();
  }
}

function animateToIndex(index: number): void {
  const rect = itemRects[index];
  if (!rect || rect.w <= 0 || rect.h <= 0) return;
  targetX = rect.x;
  targetY = rect.y;
  targetW = rect.w;
  targetH = rect.h;
  if (!initializedSnap || reducedMotion || glassMode === 'off') {
    initializedSnap = true;
    snapToRect(rect);
    return;
  }
  const dist =
    Math.hypot(targetX - springX.value, targetY - springY.value) +
    Math.abs(targetW - springW.value) +
    Math.abs(targetH - springH.value);
  if (dist < 0.25 && !springScheduler.isRunning()) {
    snapToRect(rect);
    return;
  }
  startSpringAnimation();
}

function selectItem(id: T): void {
  if (disabled) return;
  const entry = items.find((item) => item.id === id);
  if (!entry || entry.disabled) return;
  if (id !== value) {
    onChange(id);
  }
}

function computeDragBounds(): { min: number; max: number } {
  const first = itemRects[0];
  const last = itemRects[itemRects.length - 1];
  if (!first || !last) return { min: 0, max: 0 };
  return orientation === 'horizontal'
    ? { min: first.x, max: last.x }
    : { min: first.y, max: last.y };
}

function resolvePreviewAtThumbCenter(centerPx: number): number {
  const centers = items.map((entry, idx) => {
    const r = itemRects[idx];
    const center = r ? (orientation === 'horizontal' ? r.x + r.w * 0.5 : r.y + r.h * 0.5) : 0;
    return { center, disabled: entry.disabled };
  });
  return resolveNearestEnabledIndex(centerPx, centers, activeItemIndex());
}

function handleTrackPointerDown(event: PointerEvent): void {
  if (disabled || !hasActiveSelection || event.button !== 0 || !trackEl) {
    return;
  }
  keyboardFocusVisible = false;
  isPressed = true;
  if (isLiquidMode && !reducedMotion) {
    startSpringAnimation();
  }
  if (!effectiveDraggable || itemRects.length < 2) {
    return;
  }
  measureRects(false);
  const trackBox = trackEl.getBoundingClientRect();
  const relCoord =
    orientation === 'horizontal' ? event.clientX - trackBox.left : event.clientY - trackBox.top;

  pointerArmed = true;
  activePointerId = event.pointerId;
  pointerStartX = event.clientX;
  pointerStartY = event.clientY;
  lastPointerCoord = relCoord;
  lastPointerTs = performance.now();
  pointerVelocity = 0;

  const currentOrigin = orientation === 'horizontal' ? springX.value : springY.value;
  const currentSpan = orientation === 'horizontal' ? springW.value : springH.value;
  const inThumb = relCoord >= currentOrigin && relCoord <= currentOrigin + currentSpan;
  dragGrabOffset = inThumb ? relCoord - currentOrigin : currentSpan * 0.5;
}

function handleTrackPointerMove(event: PointerEvent): void {
  if (!pointerArmed || event.pointerId !== activePointerId || !trackEl) return;
  const dx = event.clientX - pointerStartX;
  const dy = event.clientY - pointerStartY;
  const primaryDelta = orientation === 'horizontal' ? Math.abs(dx) : Math.abs(dy);

  if (!isDragging) {
    if (primaryDelta < DRAG_THRESHOLD_PX) return;
    isDragging = true;
    suppressNextClick = true;
    try {
      trackEl.setPointerCapture(event.pointerId);
    } catch {
      // 部分测试环境不支持 pointer capture，静默降级即可。
    }
  }

  const trackBox = trackEl.getBoundingClientRect();
  const relCoord =
    orientation === 'horizontal' ? event.clientX - trackBox.left : event.clientY - trackBox.top;
  const now = performance.now();
  const dtSec = Math.max((now - lastPointerTs) / 1000, 1 / 240);
  const instantVel = (relCoord - lastPointerCoord) / dtSec;
  pointerVelocity = pointerVelocity * 0.55 + instantVel * 0.45;
  lastPointerCoord = relCoord;
  lastPointerTs = now;

  const desiredOrigin = relCoord - dragGrabOffset;
  const bounds = computeDragBounds();
  let clampedOrigin = desiredOrigin;
  if (desiredOrigin < bounds.min) {
    clampedOrigin = bounds.min + applyRubberBand(desiredOrigin - bounds.min);
  } else if (desiredOrigin > bounds.max) {
    clampedOrigin = bounds.max + applyRubberBand(desiredOrigin - bounds.max);
  }

  const thumbCenter =
    clampedOrigin + (orientation === 'horizontal' ? springW.value : springH.value) * 0.5;
  const nearestIdx = resolvePreviewAtThumbCenter(thumbCenter);
  const nearestItem = items[nearestIdx];
  const nearestRect = itemRects[nearestIdx];
  previewId = nearestItem ? nearestItem.id : null;

  if (orientation === 'horizontal') {
    targetX = clampedOrigin;
    if (nearestRect) {
      targetY = nearestRect.y;
      targetW = nearestRect.w;
      targetH = nearestRect.h;
    }
  } else {
    targetY = clampedOrigin;
    if (nearestRect) {
      targetX = nearestRect.x;
      targetW = nearestRect.w;
      targetH = nearestRect.h;
    }
  }

  startSpringAnimation();
}

function finishDrag(cancelled: boolean): void {
  isPressed = false;
  if (!pointerArmed) return;
  const wasDragging = isDragging;
  const pointerId = activePointerId;
  pointerArmed = false;
  activePointerId = null;

  if (trackEl && pointerId !== null) {
    try {
      if (trackEl.hasPointerCapture(pointerId)) {
        trackEl.releasePointerCapture(pointerId);
      }
    } catch {
      // 忽略已释放指针异常
    }
  }

  if (!wasDragging) {
    return;
  }

  isDragging = false;
  previewId = null;

  if (cancelled) {
    animateToIndex(activeItemIndex());
    return;
  }

  const currentCenter =
    orientation === 'horizontal'
      ? springX.value + springW.value * 0.5
      : springY.value + springH.value * 0.5;
  const projectedCenter = projectInertiaPosition(currentCenter, pointerVelocity);
  const targetIdx = resolvePreviewAtThumbCenter(projectedCenter);
  const targetEntry = items[targetIdx];

  if (orientation === 'horizontal') {
    springX.velocity = pointerVelocity * 0.45;
  } else {
    springY.velocity = pointerVelocity * 0.45;
  }

  animateToIndex(targetIdx);
  if (targetEntry && !targetEntry.disabled && targetEntry.id !== value) {
    onChange(targetEntry.id);
  }
}

function handleButtonClick(id: T): void {
  if (suppressNextClick) {
    suppressNextClick = false;
    return;
  }
  selectItem(id);
}

function handleKeydown(event: KeyboardEvent): void {
  if (disabled || items.length === 0) return;
  if (
    event.key === 'Tab' ||
    event.key === 'ArrowLeft' ||
    event.key === 'ArrowRight' ||
    event.key === 'ArrowUp' ||
    event.key === 'ArrowDown' ||
    event.key === 'Home' ||
    event.key === 'End' ||
    event.key === 'Enter' ||
    event.key === ' '
  ) {
    keyboardFocusVisible = true;
  }
  const isHoriz = orientation === 'horizontal';
  const prevKey = isHoriz ? 'ArrowLeft' : 'ArrowUp';
  const nextKey = isHoriz ? 'ArrowRight' : 'ArrowDown';

  const enabledIndices: number[] = [];
  for (let i = 0; i < items.length; i += 1) {
    if (!items[i]?.disabled) enabledIndices.push(i);
  }
  if (enabledIndices.length === 0) return;

  const currentIdx = activeItemIndex();
  const posInEnabled = Math.max(0, enabledIndices.indexOf(currentIdx));
  let targetEnabledPos: number | null = null;

  if (event.key === nextKey) {
    targetEnabledPos = (posInEnabled + 1) % enabledIndices.length;
  } else if (event.key === prevKey) {
    targetEnabledPos = (posInEnabled - 1 + enabledIndices.length) % enabledIndices.length;
  } else if (event.key === 'Home') {
    targetEnabledPos = 0;
  } else if (event.key === 'End') {
    targetEnabledPos = enabledIndices.length - 1;
  } else {
    return;
  }

  event.preventDefault();
  const nextIdx = enabledIndices[targetEnabledPos];
  if (nextIdx === undefined) return;
  const nextEntry = items[nextIdx];
  if (!nextEntry) return;
  selectItem(nextEntry.id);
  buttonEls[nextIdx]?.focus();
}

function handleTrackFocusOut(event: FocusEvent): void {
  const next = event.relatedTarget;
  if (!trackEl || !(next instanceof Node) || !trackEl.contains(next)) {
    keyboardFocusVisible = false;
  }
}

function buttonRole(): 'radio' | 'tab' | undefined {
  if (role === 'radiogroup') return 'radio';
  if (role === 'tablist') return 'tab';
  return undefined;
}

// 监听外部 value 或选项集合变化，平滑启动弹簧滑向新目标项（绝不调用 snap 覆盖起点）
$effect(() => {
  const _currentValue = value;
  const _count = items.length;
  const _orient = orientation;
  const _layout = layout;
  void _currentValue;
  void _count;
  void _orient;
  void _layout;
  if (!trackEl) return;
  if (!hasActiveSelection) {
    stopAnimation();
    return;
  }
  if (!initializedSnap) {
    measureRects(true);
    return;
  }
  if (!isDragging) {
    measureRects(false);
    animateToIndex(activeItemIndex());
  }
});

onMount(() => {
  const mq =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)')
      : null;
  reducedMotion = mq?.matches ?? false;
  const onMotionChange = (e: MediaQueryListEvent): void => {
    reducedMotion = e.matches;
    if (reducedMotion) {
      measureRects(true);
    }
  };
  mq?.addEventListener('change', onMotionChange);

  measureRects(true);
  let ro: ResizeObserver | null = null;
  if (typeof ResizeObserver !== 'undefined' && trackEl) {
    ro = new ResizeObserver(() => {
      measureRects(true);
    });
    ro.observe(trackEl);
    for (const btn of buttonEls) {
      if (btn) ro.observe(btn);
    }
  }

  return () => {
    stopAnimation();
    ro?.disconnect();
    mq?.removeEventListener('change', onMotionChange);
  };
});
</script>

<svelte:document onvisibilitychange={handleVisibilityChange} />

<div
  bind:this={trackEl}
  class={`lg-seg-track relative isolate select-none ${layoutClass} ${
    bare ? 'lg-seg-bare' : ''
  } ${disabled ? 'lg-seg-disabled' : ''} ${rootClass} ${trackClass}`}
  role={role === 'navigation' ? undefined : role}
  aria-label={ariaLabel}
  aria-disabled={disabled ? 'true' : undefined}
  data-liquid-segment-slot={slotName}
  data-orientation={orientation}
  data-glass-mode={glassMode}
  data-optical-engine={isAppleWebKit ? 'webkit-native' : 'svg-portal'}
  data-kbd-focus={keyboardFocusVisible ? '1' : '0'}
  data-dragging={isDragging ? '1' : '0'}
  style:--lg-seg-accent={accentColor}
  onpointerdown={handleTrackPointerDown}
  onpointermove={handleTrackPointerMove}
  onpointerup={() => finishDrag(false)}
  onpointercancel={() => finishDrag(true)}
  onpointerleave={() => {
    if (!isDragging) isPressed = false;
  }}
  onfocusout={handleTrackFocusOut}
  onkeydown={handleKeydown}
>
  <!-- 悬浮液态玻璃滑块胶囊层（仅 GPU transform 驱动，突破外框包裹膨起、零 Layout Reflow） -->
  {#if measuredReady && hasActiveSelection}
    <div
      aria-hidden="true"
      data-animating={isAnimating ? '1' : '0'}
      data-pressed={isPressed ? '1' : '0'}
      data-filter-id={activeFilterId}
      data-mirror-opacity={mirrorOpacity.toFixed(3)}
      class={[
        'lg-seg-thumb pointer-events-none absolute top-0 left-0 overflow-hidden',
        {
          'lg-seg-thumb-liquid': isLiquidMode,
          'lg-seg-thumb-frosted': isFrostedMode,
          'lg-seg-thumb-off': glassMode === 'off',
          'lg-seg-thumb-dragging': isDragging,
          'lg-seg-thumb-active': isDragging || isAnimating || isPressed,
          'lg-seg-thumb-lens-live': isLensLive,
          'lg-seg-thumb-portal-live': isLensLive && useSvgPortalMirror,
          'lg-seg-thumb-webkit-live': isLensLive && !useSvgPortalMirror,
        },
      ]}
      style:width={`${thumbW}px`}
      style:height={`${thumbH}px`}
      style:transform={`translate3d(${thumbX.toFixed(2)}px, ${thumbY.toFixed(2)}px, 0) scaleX(${thumbScaleX.toFixed(4)}) scaleY(${thumbScaleY.toFixed(4)})`}
      style:--lg-seg-light-x={`${lightShiftPct.toFixed(1)}%`}
      style:--lg-seg-motion={motionEnergy.toFixed(3)}
    >
      {#if useSvgPortalMirror}
        <!--
          Chromium Portal-Mirror 真实光学透镜层：
          外层 .lg-seg-lens-viewport 与胶囊严格 1:1 等尺寸并挂 SVG 折射滤镜，
          确保 Snell 倒角精准对齐液滴外缘；内层 .lg-seg-mirror 反向补偿各向异性膨起并锁定轨道世界坐标。
        -->
        <div
          class="lg-seg-lens-viewport"
          style:filter={`url(#${activeFilterId})`}
          style:--lg-seg-mirror-opacity={mirrorOpacity.toFixed(3)}
        >
          <div
            class={`lg-seg-mirror ${bare ? 'lg-seg-mirror-bare' : ''} ${layoutClass} ${trackClass}`}
            style:width={`${trackW}px`}
            style:height={`${trackH}px`}
            style:transform-origin={`${(thumbX + thumbW * 0.5).toFixed(2)}px ${(thumbY + thumbH * 0.5).toFixed(2)}px`}
            style:transform={`translate3d(${(-thumbX).toFixed(2)}px, ${(-thumbY).toFixed(2)}px, 0) scale(${mirrorScaleX}, ${mirrorScaleY})`}
          >
            {#each items as entry (entry.id)}
              <div class={`lg-seg-mirror-cell ${itemClass}`}>
                {@render itemSnippet({
                  item: entry,
                  active: true,
                  hovered: false,
                  preview: previewId === entry.id,
                })}
              </div>
            {/each}
          </div>
        </div>
      {/if}

      <!-- 顶部冰晶掠光与双层菲涅耳高光环 -->
      <div class="lg-seg-specular-overlay"></div>
    </div>
  {/if}

  <!-- 底层真实交互按钮槽（透明底、恒定几何，确保零跳变与完整键盘/无障碍语义） -->
  {#each renderedItems as { entry, idx, isActive, isPreview, isItemDisabled, itemLensScale, itemLensBrightness } (entry.id)}
    <button
      bind:this={buttonEls[idx]}
      type="button"
      role={buttonRole()}
      aria-checked={role === 'radiogroup' ? isActive : undefined}
      aria-selected={role === 'tablist' ? isActive : undefined}
      aria-current={role === 'navigation' && isActive ? 'page' : undefined}
      tabindex={isActive || (!hasActiveSelection && idx === 0) ? 0 : -1}
      disabled={isItemDisabled}
      title={entry.title}
      data-nav-id={emitNavId ? entry.id : undefined}
      data-segment-id={entry.id}
      data-active={isActive ? '1' : '0'}
      data-preview={isPreview ? '1' : '0'}
      data-lens-scale={itemLensScale > 1.0005 ? itemLensScale.toFixed(4) : undefined}
      style:transform={itemLensScale > 1.0005 ? `scale(${itemLensScale.toFixed(4)})` : undefined}
      style:filter={itemLensBrightness > 1.005
        ? `brightness(${itemLensBrightness.toFixed(3)})`
        : undefined}
      class={`lg-seg-btn relative z-10 min-w-0 cursor-pointer border border-transparent bg-transparent text-left outline-none disabled:cursor-not-allowed ${itemClass}`}
      onpointerenter={() => {
        hoveredId = entry.id;
      }}
      onpointerleave={() => {
        if (hoveredId === entry.id) hoveredId = null;
      }}
      onclick={() => handleButtonClick(entry.id)}
    >
      {@render itemSnippet({
        item: entry,
        active: isActive,
        hovered: hoveredId === entry.id,
        preview: isPreview,
      })}
    </button>
  {/each}
</div>

<style>
  .lg-seg-track {
    overflow: visible;
    touch-action: pan-y;
    border-radius: var(--lg-seg-track-radius, 0.875rem);
    border: 1px solid var(--color-studio-border-soft);
    background-color: color-mix(in oklab, var(--color-studio-surface) 72%, transparent);
    padding: var(--lg-seg-track-padding, 0.25rem);
    box-shadow: inset 0 1px 2px color-mix(in oklab, #02040a 18%, transparent);
  }

  .lg-seg-bare {
    border-color: transparent;
    background-color: transparent;
    padding: 0;
    box-shadow: none;
  }

  .lg-seg-track[data-orientation='vertical'] {
    touch-action: pan-x;
  }

  .lg-seg-disabled {
    border-color: var(--color-studio-border-soft);
    background-color: color-mix(in oklab, var(--color-studio-surface) 64%, var(--color-studio-bg));
  }

  .lg-seg-thumb {
    z-index: 2;
    border-radius: var(--lg-seg-thumb-radius, 0.625rem);
    contain: layout style;
    will-change: transform;
  }

  .lg-seg-thumb-liquid {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 15%, var(--lg-bg-pill));
    background-image:
      radial-gradient(
        120% 80% at var(--lg-seg-light-x, 50%) 0%,
        color-mix(in oklab, #ffffff calc(16% + var(--lg-seg-motion, 0) * 10%), transparent),
        transparent 54%
      ),
      linear-gradient(
        168deg,
        color-mix(in oklab, #ffffff 14%, transparent) 0%,
        color-mix(in oklab, var(--lg-seg-accent) 8%, transparent) 42%,
        transparent 100%
      );
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 66%, var(--lg-seg-accent)),
      inset 1px 0 0 0 color-mix(in oklab, #ffffff 30%, transparent),
      inset 0 2px 4px -2px color-mix(in oklab, #02040a 32%, transparent),
      inset 0 -1px 0 0 color-mix(in oklab, var(--lg-seg-accent) 36%, transparent),
      0 6px 18px -6px color-mix(in oklab, #02040a 48%, transparent),
      0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 44%, var(--lg-border-edge));
  }

  /* 滑移/拖动/按压瞬间：液滴突破轨道外框膨起 + 双层冰晶折射边 + 悬浮阴影（对齐 Apple iOS/macOS 26） */
  .lg-seg-thumb-liquid.lg-seg-thumb-active {
    box-shadow:
      inset 0 1.5px 0 0 color-mix(in oklab, #ffffff 92%, var(--lg-seg-accent)),
      inset 1.5px 0 0 0 color-mix(in oklab, #ffffff 58%, var(--color-accent-cyan)),
      inset -1.5px 0 0 0 color-mix(in oklab, #ffffff 54%, var(--color-accent-amber)),
      inset 0 -1.5px 0 0 color-mix(in oklab, var(--color-accent-cyan) 54%, var(--color-accent-amber)),
      0 16px 34px -8px var(--lg-droplet-shadow, color-mix(in oklab, #02040a 56%, transparent)),
      0 4px 12px -2px var(--lg-droplet-shadow, color-mix(in oklab, #02040a 32%, transparent)),
      0 0 0 1px var(--lg-droplet-rim-outer, color-mix(in oklab, #ffffff 66%, var(--lg-seg-accent)));
  }

  /* Chromium Portal-Mirror 滑移态：清透液态玻璃底色 + 折射放大镜像（绝不使用 92% 乳白不透明块） */
  .lg-seg-thumb-liquid.lg-seg-thumb-portal-live {
    z-index: 20;
    background-color: var(
      --lg-droplet-portal-bg,
      color-mix(in oklab, var(--color-studio-surface) 44%, transparent)
    );
    -webkit-backdrop-filter: blur(8px) saturate(195%) brightness(1.04);
    backdrop-filter: blur(8px) saturate(195%) brightness(1.04);
    background-image:
      radial-gradient(
        115% 58% at var(--lg-seg-light-x, 50%) 0%,
        color-mix(in oklab, #ffffff 22%, transparent),
        transparent 56%
      ),
      linear-gradient(
        180deg,
        color-mix(in oklab, #ffffff 12%, transparent) 0%,
        transparent 34%,
        transparent 72%,
        color-mix(in oklab, var(--lg-seg-accent) 16%, transparent) 100%
      );
  }

  /* macOS WKWebView 原生零空绘清透液滴透镜：内部 100% 透射零白雾，边缘折射光晕 + 悬浮立体水滴 */
  .lg-seg-thumb-liquid.lg-seg-thumb-webkit-live {
    z-index: 18;
    background-color: transparent;
    -webkit-backdrop-filter: blur(1px) saturate(215%) contrast(1.06) brightness(1.05);
    backdrop-filter: blur(1px) saturate(215%) contrast(1.06) brightness(1.05);
    background-image:
      radial-gradient(
        110% 42% at var(--lg-seg-light-x, 50%) 0%,
        color-mix(in oklab, #ffffff 18%, transparent),
        transparent 46%
      ),
      linear-gradient(
        180deg,
        color-mix(in oklab, #ffffff 12%, transparent) 0%,
        transparent 24%,
        transparent 80%,
        color-mix(in oklab, var(--lg-seg-accent) 14%, transparent) 100%
      );
  }

  :global(:root[data-os='linux']) .lg-seg-thumb-liquid.lg-seg-thumb-lens-live {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  .lg-seg-thumb-liquid.lg-seg-thumb-dragging {
    box-shadow:
      inset 0 1.5px 0 0 color-mix(in oklab, #ffffff 92%, var(--lg-seg-accent)),
      inset 1.5px 0 0 0 color-mix(in oklab, #ffffff 52%, var(--color-accent-cyan)),
      inset -1.5px 0 0 0 color-mix(in oklab, #ffffff 48%, var(--color-accent-amber)),
      inset 0 -1.5px 0 0 color-mix(in oklab, var(--color-accent-cyan) 52%, var(--color-accent-amber)),
      0 16px 34px -8px var(--lg-droplet-shadow, color-mix(in oklab, #02040a 62%, transparent)),
      0 0 0 1px var(--lg-droplet-rim-outer, color-mix(in oklab, #ffffff 68%, var(--lg-seg-accent)));
  }

  .lg-seg-thumb-frosted {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 14%, var(--color-studio-elevated));
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 18%, transparent),
      0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 38%, var(--color-studio-border));
  }

  .lg-seg-thumb-off {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 18%, var(--color-studio-panel));
    box-shadow: 0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 65%, var(--color-studio-border));
    transition:
      transform 160ms var(--ease-out-strong),
      width 160ms var(--ease-out-strong),
      height 160ms var(--ease-out-strong);
  }

  .lg-seg-lens-viewport {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    opacity: var(--lg-seg-mirror-opacity, 0);
    transition: opacity 140ms var(--ease-out-strong);
    pointer-events: none;
    will-change: opacity;
  }

  .lg-seg-mirror {
    position: absolute;
    top: 0;
    left: 0;
    padding: var(--lg-seg-track-padding, 0.25rem);
    pointer-events: none;
    will-change: transform;
  }

  .lg-seg-mirror-bare {
    padding: 0;
  }

  .lg-seg-mirror-cell {
    box-sizing: border-box;
    min-width: 0;
    border: 1px solid transparent;
    text-align: left;
  }

  .lg-seg-specular-overlay {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    background:
      linear-gradient(
        180deg,
        color-mix(in oklab, #ffffff calc(12% + var(--lg-seg-motion, 0) * 10%), transparent) 0%,
        transparent 22%,
        transparent 80%,
        color-mix(
            in oklab,
            var(--color-accent-cyan) calc(var(--lg-seg-motion, 0) * 18%),
            transparent
          )
          100%
      ),
      radial-gradient(
        75% 32% at 22% 100%,
        color-mix(
          in oklab,
          var(--color-accent-cyan) calc(var(--lg-seg-motion, 0) * 24%),
          transparent
        ),
        transparent 72%
      ),
      radial-gradient(
        75% 32% at 78% 100%,
        color-mix(
          in oklab,
          var(--color-accent-amber) calc(var(--lg-seg-motion, 0) * 22%),
          transparent
        ),
        transparent 72%
      );
  }

  .lg-seg-thumb-off .lg-seg-specular-overlay,
  .lg-seg-thumb-frosted .lg-seg-specular-overlay {
    display: none;
  }

  .lg-seg-btn {
    border-radius: var(--lg-seg-thumb-radius, 0.625rem);
    transform-origin: center;
    transition: color 140ms ease;
  }

  /* 仅键盘导航显式触发焦点轮廓，防止 WKWebView 鼠标点击滑移中在终点提前画蓝色实边框抢戏 */
  .lg-seg-track[data-kbd-focus='1'] .lg-seg-btn:focus-visible {
    box-shadow: 0 0 0 2px color-mix(in oklab, var(--color-accent-cyan) 72%, transparent);
  }

  .lg-seg-btn:disabled {
    color: var(--color-studio-disabled);
  }

  @media (prefers-reduced-transparency: reduce) {
    .lg-seg-thumb-liquid.lg-seg-thumb-lens-live {
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .lg-seg-thumb-off,
    .lg-seg-btn {
      transition: none;
    }

    .lg-seg-mirror {
      display: none;
    }
  }
</style>

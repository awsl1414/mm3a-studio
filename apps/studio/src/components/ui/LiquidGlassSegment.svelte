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
  computeStretchSquash,
  FROSTED_POSITION_SPRING,
  isSpringSettled,
  LIQUID_DRAG_SPRING,
  LIQUID_POSITION_SPRING,
  LIQUID_SIZE_SPRING,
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
let reducedMotion = $state(false);

// 胶囊几何与光学实时状态（仅驱动 GPU transform 与滤镜选择，零 Layout Reflow）
let measuredReady = $state(false);
let trackW = $state(0);
let trackH = $state(0);
let thumbX = $state(0);
let thumbY = $state(0);
let thumbW = $state(0);
let thumbH = $state(0);
let stretchX = $state(1);
let stretchY = $state(1);
let motionEnergy = $state(0);
let lightShiftPct = $state(50);

// 内部物理引擎状态（非响应式变量，避免每帧触发无关组件树重算）
let itemRects: ItemRect[] = [];
let springX = { value: 0, velocity: 0 };
let springY = { value: 0, velocity: 0 };
let springW = { value: 0, velocity: 0 };
let springH = { value: 0, velocity: 0 };
let targetX = 0;
let targetY = 0;
let targetW = 0;
let targetH = 0;
let rafId: number | null = null;
let lastFrameTs = 0;
let initializedSnap = false;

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
let usePortalRefract = $derived(
  isLiquidMode &&
    refractContent &&
    !reducedMotion &&
    measuredReady &&
    hasActiveSelection &&
    trackW > 0 &&
    trackH > 0,
);
let activeFilterId = $derived(
  isDragging || motionEnergy > 0.08 ? 'mm3a-lens-capsule-active' : 'mm3a-lens-capsule',
);
let lensScale = $derived(
  !usePortalRefract ? 1 : isDragging ? 1.05 : Math.round((1 + motionEnergy * 0.05) * 1000) / 1000,
);
let thumbScaleLift = $derived(isDragging && isLiquidMode && !reducedMotion ? 1.035 : 1);
let renderedItems = $derived(
  items.map((entry, idx) => ({
    entry,
    idx,
    isActive: value !== null && entry.id === value,
    isPreview: previewId === entry.id,
    isItemDisabled: disabled || Boolean(entry.disabled),
  })),
);

function activeItemIndex(): number {
  const idx = value === null ? -1 : items.findIndex((entry) => entry.id === value);
  return Math.max(idx, 0);
}

function stopAnimation(): void {
  if (rafId !== null && typeof window !== 'undefined') {
    window.cancelAnimationFrame(rafId);
  }
  rafId = null;
  lastFrameTs = 0;
}

function applyThumbVisual(x: number, y: number, w: number, h: number, velocityMain: number): void {
  thumbX = x;
  thumbY = y;
  thumbW = w;
  thumbH = h;
  const deform = reducedMotion
    ? { scaleX: 1, scaleY: 1, energy: 0 }
    : computeStretchSquash(velocityMain, orientation, glassMode);
  stretchX = deform.scaleX;
  stretchY = deform.scaleY;
  motionEnergy = isDragging ? Math.max(deform.energy, 0.65) : deform.energy;
  const dirShift = Math.max(-28, Math.min(28, (velocityMain / 1200) * 28));
  lightShiftPct = 50 + dirShift;
}

function snapToRect(rect: ItemRect): void {
  stopAnimation();
  springX = { value: rect.x, velocity: 0 };
  springY = { value: rect.y, velocity: 0 };
  springW = { value: rect.w, velocity: 0 };
  springH = { value: rect.h, velocity: 0 };
  targetX = rect.x;
  targetY = rect.y;
  targetW = rect.w;
  targetH = rect.h;
  applyThumbVisual(rect.x, rect.y, rect.w, rect.h, 0);
}

function measureRects(): boolean {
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
    nextRects.push({
      x: box.left - trackBox.left,
      y: box.top - trackBox.top,
      w: box.width,
      h: box.height,
    });
  }
  itemRects = nextRects;
  const activeRect = itemRects[activeItemIndex()];
  if (!activeRect || activeRect.w <= 0 || activeRect.h <= 0) return false;

  measuredReady = true;
  if (!initializedSnap || reducedMotion || glassMode === 'off') {
    initializedSnap = true;
    snapToRect(activeRect);
  } else if (!isDragging) {
    targetX = activeRect.x;
    targetY = activeRect.y;
    targetW = activeRect.w;
    targetH = activeRect.h;
    if (rafId === null) {
      snapToRect(activeRect);
    }
  }
  return true;
}

function tickSpring(ts: number): void {
  rafId = null;
  const dt = lastFrameTs > 0 ? (ts - lastFrameTs) / 1000 : 1 / 60;
  lastFrameTs = ts;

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
  applyThumbVisual(springX.value, springY.value, springW.value, springH.value, mainVel);

  const settled =
    !isDragging &&
    isSpringSettled(springX.value, targetX, springX.velocity) &&
    isSpringSettled(springY.value, targetY, springY.velocity) &&
    isSpringSettled(springW.value, targetW, springW.velocity) &&
    isSpringSettled(springH.value, targetH, springH.velocity);

  if (!settled && typeof window !== 'undefined') {
    rafId = window.requestAnimationFrame(tickSpring);
  } else if (settled) {
    applyThumbVisual(targetX, targetY, targetW, targetH, 0);
  }
}

function startSpringAnimation(): void {
  if (typeof window === 'undefined') return;
  if (reducedMotion || glassMode === 'off') {
    snapToRect({ x: targetX, y: targetY, w: targetW, h: targetH });
    return;
  }
  if (rafId === null) {
    lastFrameTs = performance.now();
    rafId = window.requestAnimationFrame(tickSpring);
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
  if (
    disabled ||
    !effectiveDraggable ||
    !hasActiveSelection ||
    event.button !== 0 ||
    !trackEl ||
    itemRects.length < 2
  ) {
    return;
  }
  measureRects();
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

function buttonRole(): 'radio' | 'tab' | undefined {
  if (role === 'radiogroup') return 'radio';
  if (role === 'tablist') return 'tab';
  return undefined;
}

// 监听外部 value 或选项集合变化，平滑启动弹簧滑向新目标项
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
    measureRects();
    return;
  }
  if (!isDragging) {
    measureRects();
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
      measureRects();
    }
  };
  mq?.addEventListener('change', onMotionChange);

  measureRects();
  let ro: ResizeObserver | null = null;
  if (typeof ResizeObserver !== 'undefined' && trackEl) {
    ro = new ResizeObserver(() => {
      measureRects();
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
  data-dragging={isDragging ? '1' : '0'}
  style:--lg-seg-accent={accentColor}
  onpointerdown={handleTrackPointerDown}
  onpointermove={handleTrackPointerMove}
  onpointerup={() => finishDrag(false)}
  onpointercancel={() => finishDrag(true)}
  onkeydown={handleKeydown}
>
  <!-- 悬浮液态玻璃滑块胶囊层（仅 GPU transform 驱动，零 Layout Reflow） -->
  {#if measuredReady && hasActiveSelection}
    <div
      aria-hidden="true"
      class={[
        'lg-seg-thumb pointer-events-none absolute top-0 left-0 overflow-hidden',
        {
          'lg-seg-thumb-liquid': isLiquidMode,
          'lg-seg-thumb-frosted': isFrostedMode,
          'lg-seg-thumb-off': glassMode === 'off',
          'lg-seg-thumb-dragging': isDragging,
        },
      ]}
      style:width={`${thumbW}px`}
      style:height={`${thumbH}px`}
      style:transform={`translate3d(${thumbX.toFixed(2)}px, ${thumbY.toFixed(2)}px, 0) scaleX(${(stretchX * thumbScaleLift).toFixed(4)}) scaleY(${(stretchY * thumbScaleLift).toFixed(4)})`}
      style:--lg-seg-light-x={`${lightShiftPct.toFixed(1)}%`}
      style:--lg-seg-motion={motionEnergy.toFixed(3)}
    >
      {#if usePortalRefract}
        <!--
          Portal-Mirror 真实光学透镜层：
          在胶囊裁切视口内以反向 translate3d 锁定轨道世界坐标，挂载 Canvas 法线位移 SVG 滤镜，
          使 macOS 26/27 WKWebView 与 Chromium 双端均呈现清晰的边缘 Snell 折弯与凸透镜微放大。
        -->
        <div
          class={`lg-seg-mirror ${bare ? 'lg-seg-mirror-bare' : ''} ${layoutClass} ${trackClass}`}
          style:width={`${trackW}px`}
          style:height={`${trackH}px`}
          style:transform-origin={`${(thumbX + thumbW * 0.5).toFixed(2)}px ${(thumbY + thumbH * 0.5).toFixed(2)}px`}
          style:transform={`translate3d(${(-thumbX).toFixed(2)}px, ${(-thumbY).toFixed(2)}px, 0) scale(${lensScale})`}
          style:filter={`url(#${activeFilterId})`}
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
      {/if}

      <!-- 顶部冰晶掠光与双层菲涅耳高光环 -->
      <div class="lg-seg-specular-overlay"></div>
    </div>
  {/if}

  <!-- 底层真实交互按钮槽（透明底、恒定几何，确保零跳变与完整键盘/无障碍语义） -->
  {#each renderedItems as { entry, idx, isActive, isPreview, isItemDisabled } (entry.id)}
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
      class={`lg-seg-btn relative z-10 min-w-0 cursor-pointer border border-transparent bg-transparent text-left outline-none focus-visible:ring-2 focus-visible:ring-accent-cyan/70 disabled:cursor-not-allowed ${itemClass}`}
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
    background-color: color-mix(in oklab, var(--lg-seg-accent) 16%, var(--lg-bg-pill));
    background-image:
      radial-gradient(
        130% 110% at var(--lg-seg-light-x, 50%) 0%,
        color-mix(in oklab, #ffffff calc(24% + var(--lg-seg-motion, 0) * 26%), transparent),
        transparent 62%
      ),
      linear-gradient(
        165deg,
        color-mix(in oklab, #ffffff 22%, transparent) 0%,
        color-mix(in oklab, var(--lg-seg-accent) 12%, transparent) 48%,
        transparent 100%
      );
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 62%, var(--lg-seg-accent)),
      inset 1px 0 0 0 color-mix(in oklab, #ffffff 28%, transparent),
      inset 0 2px 4px -2px color-mix(in oklab, #02040a 32%, transparent),
      inset 0 -1px 0 0 color-mix(in oklab, var(--lg-seg-accent) 34%, transparent),
      0 6px 18px -6px color-mix(in oklab, #02040a 48%, transparent),
      0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 44%, var(--lg-border-edge));
  }

  .lg-seg-thumb-liquid.lg-seg-thumb-dragging {
    box-shadow:
      inset 0 1.5px 0 0 color-mix(in oklab, #ffffff 82%, var(--lg-seg-accent)),
      inset 1px 0 0 0 color-mix(in oklab, #ffffff 42%, transparent),
      inset 0 -1px 0 0 color-mix(in oklab, var(--lg-seg-accent) 48%, transparent),
      0 12px 28px -8px color-mix(in oklab, #02040a 56%, transparent),
      0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 62%, #ffffff);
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
      transform 140ms cubic-bezier(0.22, 1, 0.36, 1),
      width 140ms cubic-bezier(0.22, 1, 0.36, 1),
      height 140ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .lg-seg-mirror {
    position: absolute;
    top: 0;
    left: 0;
    padding: var(--lg-seg-track-padding, 0.25rem);
    opacity: calc(0.18 + var(--lg-seg-motion, 0) * 0.72);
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
    background: linear-gradient(
      180deg,
      color-mix(in oklab, #ffffff calc(14% + var(--lg-seg-motion, 0) * 18%), transparent) 0%,
      transparent 44%
    );
  }

  .lg-seg-thumb-off .lg-seg-specular-overlay,
  .lg-seg-thumb-frosted .lg-seg-specular-overlay {
    display: none;
  }

  .lg-seg-btn {
    border-radius: var(--lg-seg-thumb-radius, 0.625rem);
    transition: color 140ms ease;
  }

  .lg-seg-btn:disabled {
    color: var(--color-studio-disabled);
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

<script lang="ts" generics="T extends { id: string }">
import { onMount, type Snippet } from 'svelte';
import {
  createDualClockScheduler,
  FROSTED_POSITION_SPRING,
  isSpringSettled,
  LIQUID_LIFT_SPRING,
  LIQUID_POSITION_SPRING,
  LIQUID_SIZE_SPRING,
  MAX_NON_DRAG_ANIMATION_MS,
  stepSpring1D,
} from '../../lib/spring-physics';
import { glassStore } from '../../lib/stores';

type SelectorAccent = 'amber' | 'cyan' | 'emerald';

interface Props {
  items: readonly T[];
  value: string | null;
  onSelect: (id: string, item: T) => void;
  disabled?: boolean;
  isItemDisabled?: (item: T) => boolean;
  accent?: SelectorAccent;
  columnsClass?: string;
  cardClass?: string;
  ariaLabel?: string;
  dataAttrName?: string;
  slotName?: string;
  renderItem: Snippet<[item: T, selected: boolean, itemDisabled: boolean]>;
}

interface CardRect {
  x: number;
  y: number;
  w: number;
  h: number;
  radius: string;
}

let {
  items,
  value,
  onSelect,
  disabled = false,
  isItemDisabled,
  accent = 'amber',
  columnsClass = 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3',
  cardClass = 'p-3.5 text-left',
  ariaLabel,
  dataAttrName,
  slotName = 'card-selector',
  renderItem,
}: Props = $props();

const ACCENT_VARS: Record<SelectorAccent, string> = {
  amber: 'var(--color-accent-amber)',
  cyan: 'var(--color-accent-cyan)',
  emerald: 'var(--color-accent-emerald)',
};

const SELECTED_CLASSES: Record<SelectorAccent, string> = {
  amber: 'border-accent-amber/55 bg-accent-amber/8 text-studio-ink',
  cyan: 'border-accent-cyan/55 bg-accent-cyan/8 text-studio-ink',
  emerald: 'border-accent-emerald/55 bg-accent-emerald/8 text-studio-ink',
};

let gridEl = $state<HTMLDivElement | null>(null);
let cardEls = $state<Array<HTMLButtonElement | null>>([]);
let reducedMotion = $state(false);
let measuredReady = $state(false);
let isFlying = $state(false);
let keyboardFocusVisible = $state(false);
let thumbX = $state(0);
let thumbY = $state(0);
let thumbW = $state(0);
let thumbH = $state(0);
let thumbRadius = $state('0.75rem');
let flightScaleX = $state(1);
let flightScaleY = $state(1);
let flightFloatY = $state(0);

let cardRects: CardRect[] = [];
let springX = { value: 0, velocity: 0 };
let springY = { value: 0, velocity: 0 };
let springW = { value: 0, velocity: 0 };
let springH = { value: 0, velocity: 0 };
let springLift = { value: 0, velocity: 0 };
let targetX = 0;
let targetY = 0;
let targetW = 0;
let targetH = 0;
let initializedSnap = false;

let accentColor = $derived(ACCENT_VARS[accent]);
let glassMode = $derived(glassStore.mode);
let isLiquidMode = $derived(glassMode === 'liquid');
let activeIdx = $derived(value === null ? -1 : items.findIndex((item) => item.id === value));
let hasSelection = $derived(activeIdx >= 0);

function extraDataAttr(id: string): Record<string, string> {
  if (!dataAttrName) return {};
  return { [dataAttrName]: id };
}

let renderedItems = $derived(
  items.map((item, idx) => ({
    item,
    idx,
    selected: value === item.id,
    itemDisabled: disabled || Boolean(isItemDisabled?.(item)),
  })),
);

const cardScheduler = createDualClockScheduler({
  onStep(dt, _source, elapsedMs) {
    if (elapsedMs >= MAX_NON_DRAG_ANIMATION_MS) {
      springX = { value: targetX, velocity: 0 };
      springY = { value: targetY, velocity: 0 };
      springW = { value: targetW, velocity: 0 };
      springH = { value: targetH, velocity: 0 };
      springLift = { value: 0, velocity: 0 };
      isFlying = false;
      flightScaleX = 1;
      flightScaleY = 1;
      flightFloatY = 0;
      thumbX = targetX;
      thumbY = targetY;
      thumbW = targetW;
      thumbH = targetH;
      return false;
    }

    const posCfg = isLiquidMode ? LIQUID_POSITION_SPRING : FROSTED_POSITION_SPRING;
    springX = stepSpring1D(springX, targetX, dt, posCfg);
    springY = stepSpring1D(springY, targetY, dt, posCfg);
    springW = stepSpring1D(springW, targetW, dt, LIQUID_SIZE_SPRING);
    springH = stepSpring1D(springH, targetH, dt, LIQUID_SIZE_SPRING);

    thumbX = springX.value;
    thumbY = springY.value;
    thumbW = springW.value;
    thumbH = springH.value;

    const speed = Math.hypot(springX.velocity, springY.velocity);
    const rem = Math.hypot(targetX - springX.value, targetY - springY.value);
    const desiredLift = isLiquidMode && !reducedMotion && (rem > 8 || speed > 140) ? 100 : 0;
    springLift = stepSpring1D(springLift, desiredLift, dt, LIQUID_LIFT_SPRING);
    const liftRatio = Math.max(-0.06, Math.min(1.12, springLift.value / 100));
    flightScaleX = isLiquidMode && !reducedMotion ? 1 + liftRatio * 0.045 : 1;
    flightScaleY = isLiquidMode && !reducedMotion ? 1 + liftRatio * 0.065 : 1;
    flightFloatY = isLiquidMode && !reducedMotion ? -Math.max(0, liftRatio) * 2.5 : 0;

    const settled =
      isSpringSettled(springX.value, targetX, springX.velocity) &&
      isSpringSettled(springY.value, targetY, springY.velocity) &&
      isSpringSettled(springW.value, targetW, springW.velocity) &&
      isSpringSettled(springH.value, targetH, springH.velocity) &&
      isSpringSettled(springLift.value, 0, springLift.velocity);

    if (settled) {
      springLift = { value: 0, velocity: 0 };
      isFlying = false;
      flightScaleX = 1;
      flightScaleY = 1;
      flightFloatY = 0;
      thumbX = targetX;
      thumbY = targetY;
      thumbW = targetW;
      thumbH = targetH;
      return false;
    }
    return true;
  },
});

function stopRaf(): void {
  cardScheduler.stop();
  springLift = { value: 0, velocity: 0 };
  isFlying = false;
  flightScaleX = 1;
  flightScaleY = 1;
  flightFloatY = 0;
}

function handleVisibilityChange(): void {
  if (cardScheduler.isRunning()) {
    cardScheduler.nudge();
  }
}

function handleGridKeydown(event: KeyboardEvent): void {
  if (
    event.key === 'Tab' ||
    event.key === 'ArrowLeft' ||
    event.key === 'ArrowRight' ||
    event.key === 'ArrowUp' ||
    event.key === 'ArrowDown' ||
    event.key === 'Enter' ||
    event.key === ' '
  ) {
    keyboardFocusVisible = true;
  }
}

function handleGridFocusOut(event: FocusEvent): void {
  const next = event.relatedTarget;
  if (!gridEl || !(next instanceof Node) || !gridEl.contains(next)) {
    keyboardFocusVisible = false;
  }
}

function snapTo(rect: CardRect): void {
  stopRaf();
  springX = { value: rect.x, velocity: 0 };
  springY = { value: rect.y, velocity: 0 };
  springW = { value: rect.w, velocity: 0 };
  springH = { value: rect.h, velocity: 0 };
  springLift = { value: 0, velocity: 0 };
  targetX = rect.x;
  targetY = rect.y;
  targetW = rect.w;
  targetH = rect.h;
  thumbX = rect.x;
  thumbY = rect.y;
  thumbW = rect.w;
  thumbH = rect.h;
  thumbRadius = rect.radius;
  flightScaleX = 1;
  flightScaleY = 1;
  flightFloatY = 0;
}

function measureCards(snapIfIdle = false): boolean {
  if (!gridEl) return false;
  const gridBox = gridEl.getBoundingClientRect();
  if (gridBox.width <= 0 || gridBox.height <= 0) return false;

  const next: CardRect[] = [];
  for (let i = 0; i < items.length; i += 1) {
    const btn = cardEls[i];
    if (!btn) {
      next.push({ x: 0, y: 0, w: 0, h: 0, radius: '0.75rem' });
      continue;
    }
    const r = btn.getBoundingClientRect();
    const radius =
      typeof window !== 'undefined' ? getComputedStyle(btn).borderRadius || '0.75rem' : '0.75rem';
    next.push({
      x: r.left - gridBox.left,
      y: r.top - gridBox.top,
      w: r.width,
      h: r.height,
      radius,
    });
  }
  cardRects = next;

  const activeRect = activeIdx >= 0 ? cardRects[activeIdx] : null;
  if (!activeRect || activeRect.w <= 0 || activeRect.h <= 0) return false;

  measuredReady = true;
  if (!initializedSnap || reducedMotion) {
    initializedSnap = true;
    snapTo(activeRect);
  } else if (snapIfIdle) {
    targetX = activeRect.x;
    targetY = activeRect.y;
    targetW = activeRect.w;
    targetH = activeRect.h;
    thumbRadius = activeRect.radius;
    if (!cardScheduler.isRunning()) {
      snapTo(activeRect);
    }
  }
  return true;
}

function flyToIndex(idx: number): void {
  const rect = cardRects[idx];
  if (!rect || rect.w <= 0 || rect.h <= 0) return;
  targetX = rect.x;
  targetY = rect.y;
  targetW = rect.w;
  targetH = rect.h;
  thumbRadius = rect.radius;

  if (!initializedSnap || reducedMotion || glassMode === 'off' || typeof window === 'undefined') {
    initializedSnap = true;
    snapTo(rect);
    return;
  }
  const dist = Math.hypot(targetX - springX.value, targetY - springY.value);
  if (dist < 0.25 && !cardScheduler.isRunning()) {
    snapTo(rect);
    return;
  }
  isFlying = true;
  if (cardScheduler.isRunning()) {
    cardScheduler.resetClockOrigin();
  } else {
    cardScheduler.start();
  }
}

$effect(() => {
  const _val = value;
  const _len = items.length;
  void _val;
  void _len;
  if (!gridEl) return;
  if (!hasSelection) {
    stopRaf();
    return;
  }
  if (!initializedSnap) {
    measureCards(true);
    return;
  }
  measureCards(false);
  flyToIndex(activeIdx);
});

onMount(() => {
  const mq =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)')
      : null;
  reducedMotion = mq?.matches ?? false;
  const onMotionChange = (e: MediaQueryListEvent): void => {
    reducedMotion = e.matches;
    if (reducedMotion) measureCards(true);
  };
  mq?.addEventListener('change', onMotionChange);

  measureCards(true);
  let ro: ResizeObserver | null = null;
  if (typeof ResizeObserver !== 'undefined' && gridEl) {
    ro = new ResizeObserver(() => measureCards(true));
    ro.observe(gridEl);
    for (const btn of cardEls) {
      if (btn) ro.observe(btn);
    }
  }

  return () => {
    stopRaf();
    ro?.disconnect();
    mq?.removeEventListener('change', onMotionChange);
  };
});
</script>

<svelte:document onvisibilitychange={handleVisibilityChange} />

<div
  bind:this={gridEl}
  role="radiogroup"
  tabindex="-1"
  aria-label={ariaLabel}
  data-ui-primitive="liquid-card-selector"
  data-liquid-segment-slot={slotName}
  data-kbd-focus={keyboardFocusVisible ? '1' : '0'}
  style:--lg-card-accent={accentColor}
  class={`lg-card-grid relative isolate grid gap-2.5 overflow-visible ${columnsClass}`.trim()}
  onpointerdown={() => {
    keyboardFocusVisible = false;
  }}
  onkeydown={handleGridKeydown}
  onfocusout={handleGridFocusOut}
>
  <!-- 2D 物理弹簧液态玻璃选中框滑移层（仅 GPU transform，突破网格外沿膨起浮升） -->
  {#if measuredReady && hasSelection}
    <div
      aria-hidden="true"
      data-flying={isFlying ? '1' : '0'}
      class={[
        'lg-card-thumb pointer-events-none absolute top-0 left-0',
        {
          'lg-card-thumb-liquid': isLiquidMode,
          'lg-card-thumb-frosted': glassMode === 'frosted',
          'lg-card-thumb-off': glassMode === 'off',
          'lg-card-thumb-flying': isFlying,
        },
      ]}
      style:width={`${thumbW}px`}
      style:height={`${thumbH}px`}
      style:border-radius={thumbRadius}
      style:transform={`translate3d(${thumbX.toFixed(2)}px, ${(thumbY + flightFloatY).toFixed(2)}px, 0) scaleX(${flightScaleX.toFixed(4)}) scaleY(${flightScaleY.toFixed(4)})`}
    ></div>
  {/if}

  {#each renderedItems as entry (entry.item.id)}
    <button
      bind:this={cardEls[entry.idx]}
      type="button"
      role="radio"
      aria-checked={entry.selected}
      disabled={entry.itemDisabled}
      data-selected={entry.selected ? 'true' : 'false'}
      data-accent={accent}
      {...extraDataAttr(entry.item.id)}
      onclick={() => onSelect(entry.item.id, entry.item)}
      class={`lg-card-btn studio-liquid-card group relative z-10 flex min-h-11 flex-col rounded-xl border outline-none ${cardClass} ${
        entry.itemDisabled
          ? 'cursor-not-allowed border-studio-border-soft bg-studio-surface/65 text-studio-disabled'
          : entry.selected && !isFlying
            ? SELECTED_CLASSES[accent]
            : entry.selected
              ? 'border-studio-border/80 bg-studio-surface/90 text-studio-ink'
              : 'border-studio-border/80 bg-studio-surface text-studio-muted hover:border-studio-muted/45 hover:bg-studio-elevated/55 hover:text-studio-ink'
      }`.trim()}
    >
      {@render renderItem(entry.item, entry.selected, entry.itemDisabled)}
    </button>
  {/each}
</div>

<style>
  .lg-card-grid {
    overflow: visible;
  }

  .lg-card-grid[data-kbd-focus='1'] .lg-card-btn:focus-visible {
    outline: 2px solid var(--color-accent-cyan);
    outline-offset: 2px;
  }

  .lg-card-thumb {
    z-index: 2;
    contain: layout style;
    will-change: transform;
  }

  .lg-card-thumb-liquid {
    background-color: color-mix(in oklab, var(--lg-card-accent) 13%, transparent);
    background-image: linear-gradient(
      158deg,
      color-mix(in oklab, #ffffff 22%, transparent) 0%,
      color-mix(in oklab, var(--lg-card-accent) 10%, transparent) 44%,
      transparent 100%
    );
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 56%, var(--lg-card-accent)),
      inset 1px 0 0 0 color-mix(in oklab, #ffffff 24%, transparent),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 68%, var(--lg-border-top)),
      0 10px 24px -12px color-mix(in oklab, var(--lg-card-accent) 52%, transparent);
  }

  .lg-card-thumb-liquid.lg-card-thumb-flying {
    z-index: 15;
    box-shadow:
      inset 0 1.5px 0 0 color-mix(in oklab, #ffffff 88%, var(--lg-card-accent)),
      inset 1.5px 0 0 0 color-mix(in oklab, #ffffff 48%, var(--color-accent-cyan)),
      inset -1.5px 0 0 0 color-mix(in oklab, #ffffff 42%, var(--color-accent-amber)),
      0 0 0 1.5px var(--lg-droplet-rim-outer, color-mix(in oklab, #ffffff 55%, var(--lg-card-accent))),
      0 20px 40px -10px var(--lg-droplet-shadow, color-mix(in oklab, #02040a 54%, transparent)),
      0 6px 14px -4px var(--lg-droplet-shadow, color-mix(in oklab, #02040a 32%, transparent));
  }

  .lg-card-thumb-frosted {
    background-color: color-mix(in oklab, var(--lg-card-accent) 12%, transparent);
    box-shadow: 0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 55%, var(--color-studio-border));
  }

  .lg-card-thumb-off {
    background-color: color-mix(in oklab, var(--lg-card-accent) 12%, transparent);
    box-shadow: 0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 68%, var(--color-studio-border));
    transition:
      transform 160ms var(--ease-out-strong),
      width 160ms var(--ease-out-strong),
      height 160ms var(--ease-out-strong);
  }

  @media (prefers-reduced-motion: reduce) {
    .lg-card-thumb-off {
      transition: none;
    }
  }
</style>

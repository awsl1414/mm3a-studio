<script lang="ts">
import { X } from '@lucide/svelte';
import { Dialog } from 'bits-ui';
import { onMount, type Snippet } from 'svelte';
import {
  applyRubberBand,
  createDualClockScheduler,
  isSpringSettled,
  MAX_NON_DRAG_ANIMATION_MS,
  type SpringConfig,
  stepSpring1D,
} from '../../lib/spring-physics';
import { i18nStore, motionStore } from '../../lib/stores';
import { nativeIosTabBarStore } from '../../lib/stores/native-ios-tabbar.svelte';

type SheetTone = 'default' | 'danger';
type SheetMaxWidth = 'sm' | 'md' | 'lg';

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  subtitle?: string;
  tone?: SheetTone;
  maxWidth?: SheetMaxWidth;
  closeDisabled?: boolean;
  closeAriaLabel?: string;
  dragHandleAriaLabel?: string;
  testId?: string;
  heightClass?: string;
  icon?: Snippet;
  children: Snippet;
  footer?: Snippet;
}

const DISMISS_DISTANCE_PX = 88;
const DISMISS_FAST_DISTANCE_PX = 32;
const DISMISS_VELOCITY_PX_PER_SEC = 520;
const REBOUND_SPRING: Readonly<SpringConfig> = {
  stiffness: 340,
  damping: 28,
};

let {
  open,
  onOpenChange,
  title,
  subtitle,
  tone = 'default',
  maxWidth = 'md',
  closeDisabled = false,
  closeAriaLabel,
  dragHandleAriaLabel,
  testId = 'mobile-bottom-sheet',
  heightClass,
  icon,
  children,
  footer,
}: Props = $props();

const TONE_CLASSES: Record<SheetTone, string> = {
  default: 'border-[var(--studio-card-border)]',
  danger: 'border-accent-rose/55',
};

const TABLET_MAX_WIDTH_CLASSES: Record<SheetMaxWidth, string> = {
  sm: 'sm:max-w-[420px]',
  md: 'sm:max-w-[520px]',
  lg: 'sm:max-w-[600px]',
};

let dragOffsetY = $state(0);
let isDragging = $state(false);
let isRebounding = $state(false);
let isInstantMotion = $derived(motionStore.effectiveSpec.indicatorStrategy === 'instant');

let activePointerId: number | null = null;
let dragStartY = 0;
let dragStartOffsetY = 0;
let lastPointerY = 0;
let lastPointerTs = 0;
let pointerVelocityY = 0;
let hasVelocitySample = false;
let springY = { value: 0, velocity: 0 };

let overlayOpacity = $derived(dragOffsetY > 0 ? Math.max(0.18, 1 - dragOffsetY / 360) : 1);

let resolvedCloseLabel = $derived(
  closeAriaLabel ?? i18nStore.m.common.actions.closeDialogAriaLabel,
);

let resolvedDragLabel = $derived(
  dragHandleAriaLabel ?? i18nStore.m.common.mobile.swipeDownCloseAriaLabel,
);

const reboundScheduler = createDualClockScheduler({
  onStep(dt, _source, elapsedMs) {
    if (elapsedMs >= MAX_NON_DRAG_ANIMATION_MS) {
      springY = { value: 0, velocity: 0 };
      dragOffsetY = 0;
      isRebounding = false;
      return false;
    }

    springY = stepSpring1D(springY, 0, dt, REBOUND_SPRING);
    dragOffsetY = Math.round(springY.value * 100) / 100;

    if (isSpringSettled(springY.value, 0, springY.velocity)) {
      springY = { value: 0, velocity: 0 };
      dragOffsetY = 0;
      isRebounding = false;
      return false;
    }
    return true;
  },
});

function stopRebound(): void {
  reboundScheduler.stop();
  isRebounding = false;
}

function resetDragState(): void {
  stopRebound();
  activePointerId = null;
  isDragging = false;
  dragOffsetY = 0;
  dragStartOffsetY = 0;
  pointerVelocityY = 0;
  hasVelocitySample = false;
  springY = { value: 0, velocity: 0 };
}

$effect(() => {
  if (!open || closeDisabled) {
    resetDragState();
  }
});

// 弹窗/底部 Sheet 展开期间通过引用计数自动收起原生 iOS 底栏，避免液态药丸浮于面板之上
$effect(() => {
  if (!open) return;
  nativeIosTabBarStore.pushModalSuppression();
  return () => {
    nativeIosTabBarStore.popModalSuppression();
  };
});

$effect(() => {
  if (isInstantMotion && isRebounding) {
    resetDragState();
  }
});

onMount(() => {
  return () => {
    stopRebound();
  };
});

function handleOpenChange(nextOpen: boolean): void {
  if (closeDisabled && !nextOpen) return;
  if (!nextOpen) {
    resetDragState();
  }
  onOpenChange(nextOpen);
}

function handleDragPointerDown(event: PointerEvent): void {
  if (closeDisabled || event.button !== 0) return;
  const eventTarget = event.target;
  if (
    eventTarget instanceof Element &&
    eventTarget.closest('button, a, input, select, textarea, [data-no-sheet-drag]')
  ) {
    return;
  }

  // 允许在弹簧回弹中途无缝接管手势，零跳变续拉
  if (isRebounding) {
    stopRebound();
  }

  activePointerId = event.pointerId;
  dragStartY = event.clientY;
  dragStartOffsetY = dragOffsetY;
  lastPointerY = event.clientY;
  lastPointerTs = performance.now();
  pointerVelocityY = 0;
  hasVelocitySample = false;
  isDragging = true;

  const target = event.currentTarget;
  if (target instanceof HTMLElement) {
    try {
      target.setPointerCapture(event.pointerId);
    } catch {
      // 测试环境不支持 pointer capture 时静默降级
    }
  }
}

function handleDragPointerMove(event: PointerEvent): void {
  if (!isDragging || activePointerId !== event.pointerId) return;
  if (closeDisabled) {
    resetDragState();
    return;
  }

  const now = performance.now();
  const dtSec = Math.max((now - lastPointerTs) / 1000, 1 / 240);
  const instantVy = (event.clientY - lastPointerY) / dtSec;
  pointerVelocityY = hasVelocitySample ? pointerVelocityY * 0.55 + instantVy * 0.45 : instantVy;
  hasVelocitySample = true;
  lastPointerY = event.clientY;
  lastPointerTs = now;

  const rawDy = dragStartOffsetY + (event.clientY - dragStartY);
  dragOffsetY =
    rawDy < 0
      ? Math.round(applyRubberBand(rawDy, 0.14, 48) * 100) / 100
      : Math.round(rawDy * 100) / 100;
}

function finishDragGesture(event: PointerEvent, cancelled: boolean): void {
  if (!isDragging || activePointerId !== event.pointerId) return;
  const target = event.currentTarget;
  if (target instanceof HTMLElement) {
    try {
      if (target.hasPointerCapture(event.pointerId)) {
        target.releasePointerCapture(event.pointerId);
      }
    } catch {
      // 忽略已释放的指针捕获
    }
  }

  const finalDistance = dragOffsetY;
  const finalVelocity = pointerVelocityY;
  const shouldDismiss =
    !cancelled &&
    !closeDisabled &&
    (finalDistance >= DISMISS_DISTANCE_PX ||
      (finalDistance >= DISMISS_FAST_DISTANCE_PX && finalVelocity >= DISMISS_VELOCITY_PX_PER_SEC));

  isDragging = false;
  activePointerId = null;
  hasVelocitySample = false;

  if (shouldDismiss) {
    resetDragState();
    onOpenChange(false);
    return;
  }

  if (isInstantMotion || (Math.abs(finalDistance) < 0.05 && Math.abs(finalVelocity) < 0.5)) {
    resetDragState();
    return;
  }

  springY = {
    value: finalDistance,
    velocity: Math.max(-2400, Math.min(2400, finalVelocity)),
  };
  isRebounding = true;
  reboundScheduler.start();
}
</script>

{#if open}
<Dialog.Root {open} onOpenChange={handleOpenChange}>
  <Dialog.Portal>
    <Dialog.Overlay
      data-testid={`${testId}-overlay`}
      style={overlayOpacity < 1 ? `opacity: ${overlayOpacity.toFixed(3)};` : undefined}
      class="mobile-sheet-overlay fixed inset-0 z-50 backdrop-blur-sm"
    />
    <Dialog.Content
      data-ui-primitive="mobile-bottom-sheet"
      data-testid={testId}
      data-dragging={isDragging ? '1' : '0'}
      data-rebounding={isRebounding ? '1' : '0'}
      data-drag-offset={dragOffsetY.toFixed(2)}
      data-close-disabled={closeDisabled ? '1' : '0'}
      escapeKeydownBehavior={closeDisabled ? 'ignore' : 'close'}
      interactOutsideBehavior={closeDisabled ? 'ignore' : 'close'}
      style={dragOffsetY !== 0 ? `transform: translate3d(0, ${dragOffsetY}px, 0);` : undefined}
      class={[
        'mobile-sheet-panel fixed inset-x-0 bottom-0 z-50 flex max-h-[min(90dvh,calc(100dvh-max(1rem,max(env(safe-area-inset-top,0px),var(--android-safe-top,0px)))))] w-full flex-col overflow-hidden rounded-t-[var(--studio-radius-sheet)] border bg-studio-panel text-studio-ink shadow-2xl outline-none',
        heightClass,
        'sm:inset-0 sm:m-auto sm:h-fit sm:max-h-[85dvh] sm:w-[calc(100vw-2rem)] sm:rounded-[var(--studio-radius-sheet)]',
        TABLET_MAX_WIDTH_CLASSES[maxWidth],
        TONE_CLASSES[tone],
      ]}
    >
      <!-- 顶部拖拽指示条 + 整个标题栏联合抓取区（自动放行关闭按钮） -->
      <div
        data-testid={`${testId}-drag-region`}
        role="presentation"
        onpointerdown={handleDragPointerDown}
        onpointermove={handleDragPointerMove}
        onpointerup={(e) => finishDragGesture(e, false)}
        onpointercancel={(e) => finishDragGesture(e, true)}
        class={`mobile-sheet-drag-region shrink-0 ${
          closeDisabled ? 'cursor-default' : 'cursor-grab active:cursor-grabbing'
        }`}
      >
        <div
          data-testid={`${testId}-drag-handle`}
          aria-label={resolvedDragLabel}
          role="presentation"
          class="flex items-center justify-center pt-2.5 pb-1 sm:hidden"
        >
          <span
            aria-hidden="true"
            class="h-[5px] w-9 rounded-full bg-studio-ink/18"
          ></span>
        </div>

        <div class="flex items-start justify-between gap-3 px-4 pt-2 pb-3 sm:px-5 sm:pt-4">
          <div class="flex min-w-0 items-start gap-2.5">
            {#if icon}
              <div class="mt-0.5 shrink-0">
                {@render icon()}
              </div>
            {/if}
            <div class="min-w-0 space-y-1">
              <Dialog.Title class="text-[15px] font-bold tracking-tight text-studio-ink">
                {title}
              </Dialog.Title>
              {#if subtitle}
                <Dialog.Description class="text-xs leading-relaxed text-studio-muted">
                  {subtitle}
                </Dialog.Description>
              {/if}
            </div>
          </div>

          <Dialog.Close
            disabled={closeDisabled}
            aria-label={resolvedCloseLabel}
            data-testid={`${testId}-close`}
            class="studio-focus-ring studio-disabled-surface inline-flex min-h-11 min-w-11 shrink-0 cursor-pointer items-center justify-center rounded-full bg-studio-surface text-studio-subtle transition-colors duration-150 hover:bg-studio-elevated hover:text-studio-ink sm:min-h-8 sm:min-w-8"
          >
            <X class="h-4 w-4" />
          </Dialog.Close>
        </div>
      </div>

      <!-- 可滚动主体内容区（阻断穿透滚动） -->
      <div
        class={`min-h-0 flex-1 space-y-3 overflow-x-hidden overflow-y-auto overscroll-contain px-4 sm:px-5 ${
          footer ? 'pb-3' : 'mobile-sheet-safe-bottom'
        }`}
      >
        {@render children()}
      </div>

      {#if footer}
        <div
          class="mobile-sheet-safe-bottom flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-[var(--studio-card-border-soft)] bg-studio-surface/70 px-4 pt-3 sm:px-5"
        >
          {@render footer()}
        </div>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
{/if}

<style>
  @keyframes mobile-sheet-enter {
    from {
      opacity: 0;
      transform: translate3d(0, 28px, 0) scale(0.985);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  .mobile-sheet-drag-region {
    touch-action: none;
  }

  :global(.mobile-sheet-overlay) {
    background-color: rgba(0, 0, 0, 0.45);
    transition-property: opacity;
    transition-duration: 180ms;
    transition-timing-function: var(--ease-out-strong);
  }

  :global(:root[data-scheme='dark'] .mobile-sheet-overlay) {
    background-color: rgba(0, 0, 0, 0.62);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme]) .mobile-sheet-overlay) {
      background-color: rgba(0, 0, 0, 0.62);
    }
  }

  :global(.mobile-sheet-panel) {
    animation: mobile-sheet-enter 240ms var(--ease-out-strong);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.85),
      0 22px 48px -12px rgba(17, 19, 24, 0.24);
  }

  :global(:root[data-scheme='dark'] .mobile-sheet-panel) {
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.16),
      0 24px 54px -12px rgba(0, 0, 0, 0.72);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme]) .mobile-sheet-panel) {
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.16),
        0 24px 54px -12px rgba(0, 0, 0, 0.72);
    }
  }

  :global(.mobile-sheet-panel[data-dragging='1']),
  :global(.mobile-sheet-panel[data-rebounding='1']) {
    animation: none;
  }

  .mobile-sheet-safe-bottom {
    padding-bottom: max(1rem, max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px)));
  }

  :global(:root[data-motion-style='minimal'] .mobile-sheet-panel) {
    animation: none;
  }

  :global(:root[data-motion-style='minimal'] .mobile-sheet-overlay) {
    transition-duration: 0ms;
  }
</style>

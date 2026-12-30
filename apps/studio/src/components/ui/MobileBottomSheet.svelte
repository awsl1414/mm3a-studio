<script lang="ts">
import { X } from '@lucide/svelte';
import { Dialog } from 'bits-ui';
import type { Snippet } from 'svelte';
import { i18nStore } from '../../lib/stores';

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
  icon?: Snippet;
  children: Snippet;
  footer?: Snippet;
}

const DISMISS_DISTANCE_PX = 88;
const DISMISS_FAST_DISTANCE_PX = 40;
const DISMISS_VELOCITY_PX_PER_MS = 0.45;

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
  icon,
  children,
  footer,
}: Props = $props();

const TONE_CLASSES: Record<SheetTone, string> = {
  default: 'border-studio-border/80 ring-1 ring-accent-cyan/15',
  danger: 'border-accent-rose/60 ring-1 ring-accent-rose/40',
};

const TABLET_MAX_WIDTH_CLASSES: Record<SheetMaxWidth, string> = {
  sm: 'sm:max-w-[420px]',
  md: 'sm:max-w-[520px]',
  lg: 'sm:max-w-[600px]',
};

let dragOffsetY = $state(0);
let isDragging = $state(false);

let activePointerId: number | null = null;
let dragStartY = 0;
let dragStartTs = 0;

let resolvedCloseLabel = $derived(
  closeAriaLabel ?? i18nStore.m.common.actions.closeDialogAriaLabel,
);

let resolvedDragLabel = $derived(
  dragHandleAriaLabel ??
    (i18nStore.locale === 'en-US' ? 'Swipe down to close panel' : '向下轻扫关闭面板'),
);

$effect(() => {
  if (!open) {
    resetDragState();
  }
});

function resetDragState(): void {
  activePointerId = null;
  isDragging = false;
  dragOffsetY = 0;
}

function handleOpenChange(nextOpen: boolean): void {
  if (closeDisabled && !nextOpen) return;
  if (!nextOpen) {
    resetDragState();
  }
  onOpenChange(nextOpen);
}

function handleDragPointerDown(event: PointerEvent): void {
  if (closeDisabled || event.button !== 0) return;
  activePointerId = event.pointerId;
  dragStartY = event.clientY;
  dragStartTs = performance.now();
  isDragging = true;
  dragOffsetY = 0;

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
  const dy = event.clientY - dragStartY;
  dragOffsetY = dy > 0 ? Math.round(dy) : 0;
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
  const elapsedMs = Math.max(1, performance.now() - dragStartTs);
  const velocity = finalDistance / elapsedMs;
  const shouldDismiss =
    !cancelled &&
    !closeDisabled &&
    (finalDistance >= DISMISS_DISTANCE_PX ||
      (finalDistance >= DISMISS_FAST_DISTANCE_PX && velocity >= DISMISS_VELOCITY_PX_PER_MS));

  resetDragState();
  if (shouldDismiss) {
    onOpenChange(false);
  }
}
</script>

<Dialog.Root {open} onOpenChange={handleOpenChange}>
  <Dialog.Portal>
    <Dialog.Overlay
      class="mobile-sheet-overlay fixed inset-0 z-50 bg-black/60 backdrop-blur-sm"
    />
    <Dialog.Content
      data-ui-primitive="mobile-bottom-sheet"
      data-testid={testId}
      data-dragging={isDragging ? '1' : '0'}
      data-close-disabled={closeDisabled ? '1' : '0'}
      escapeKeydownBehavior={closeDisabled ? 'ignore' : 'close'}
      interactOutsideBehavior={closeDisabled ? 'ignore' : 'close'}
      style={dragOffsetY > 0 ? `transform: translate3d(0, ${dragOffsetY}px, 0);` : undefined}
      class={[
        'mobile-sheet-panel studio-surface-glass studio-glass-floating fixed inset-x-0 bottom-0 z-50 flex max-h-[90dvh] w-full flex-col overflow-hidden rounded-t-[24px] border bg-studio-panel text-studio-ink shadow-2xl outline-none',
        'sm:inset-0 sm:m-auto sm:h-fit sm:max-h-[85dvh] sm:w-[calc(100vw-2rem)] sm:rounded-2xl',
        TABLET_MAX_WIDTH_CLASSES[maxWidth],
        TONE_CLASSES[tone],
      ]}
    >
      <!-- 顶部 36x4 拖拽指示条（仅手机态显现，遵守 closeDisabled 安全锁） -->
      <div
        data-testid={`${testId}-drag-handle`}
        aria-label={resolvedDragLabel}
        role="presentation"
        onpointerdown={handleDragPointerDown}
        onpointermove={handleDragPointerMove}
        onpointerup={(e) => finishDragGesture(e, false)}
        onpointercancel={(e) => finishDragGesture(e, true)}
        class={`mobile-sheet-handle flex shrink-0 items-center justify-center pt-2.5 pb-1 sm:hidden ${
          closeDisabled ? 'cursor-default' : 'cursor-grab active:cursor-grabbing'
        }`}
      >
        <span
          aria-hidden="true"
          class="h-1 w-9 rounded-full bg-studio-subtle/60"
        ></span>
      </div>

      <!-- 标题栏 -->
      <div class="flex shrink-0 items-start justify-between gap-3 px-4 pt-2 pb-3 sm:px-5 sm:pt-4">
        <div class="flex min-w-0 items-start gap-2.5">
          {#if icon}
            <div class="mt-0.5 shrink-0">
              {@render icon()}
            </div>
          {/if}
          <div class="min-w-0 space-y-1">
            <Dialog.Title class="text-sm font-bold tracking-tight text-studio-ink">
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
          class="studio-focus-ring studio-disabled-surface inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl text-studio-subtle transition-colors hover:bg-studio-surface hover:text-studio-ink"
        >
          <X class="h-4 w-4" />
        </Dialog.Close>
      </div>

      <!-- 可滚动主体内容区（阻断穿透滚动） -->
      <div
        class={`min-h-0 flex-1 space-y-3 overflow-y-auto overscroll-contain px-4 sm:px-5 ${
          footer ? 'pb-3' : 'mobile-sheet-safe-bottom'
        }`}
      >
        {@render children()}
      </div>

      {#if footer}
        <div
          class="mobile-sheet-safe-bottom flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-studio-border-soft/80 bg-studio-surface/70 px-4 pt-3 sm:px-5"
        >
          {@render footer()}
        </div>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  .mobile-sheet-handle {
    touch-action: none;
  }

  :global(.mobile-sheet-panel) {
    transition-property: transform, opacity;
    transition-duration: 200ms;
    transition-timing-function: var(--ease-out-strong);
  }

  :global(.mobile-sheet-panel[data-dragging='1']) {
    transition-duration: 0ms;
  }

  .mobile-sheet-safe-bottom {
    padding-bottom: max(1rem, env(safe-area-inset-bottom));
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.mobile-sheet-panel) {
      transition-duration: 0ms;
    }
  }
</style>

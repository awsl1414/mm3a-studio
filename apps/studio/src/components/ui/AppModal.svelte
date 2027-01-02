<script lang="ts">
import { X } from '@lucide/svelte';
import { Dialog } from 'bits-ui';
import type { Snippet } from 'svelte';
import { deviceStore, i18nStore } from '../../lib/stores';
import { nativeIosTabBarStore } from '../../lib/stores/native-ios-tabbar.svelte';
import MobileBottomSheet from './MobileBottomSheet.svelte';

type ModalTone = 'default' | 'danger';
type ModalMaxWidth = 'sm' | 'md' | 'lg' | 'xl' | '2xl';

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  subtitle?: string;
  tone?: ModalTone;
  maxWidth?: ModalMaxWidth;
  closeDisabled?: boolean;
  closeAriaLabel?: string;
  testId?: string;
  icon?: Snippet;
  children: Snippet;
  footer?: Snippet;
}

let {
  open,
  onOpenChange,
  title,
  subtitle,
  tone = 'default',
  maxWidth = 'md',
  closeDisabled = false,
  closeAriaLabel,
  testId,
  icon,
  children,
  footer,
}: Props = $props();

const TONE_CLASSES: Record<ModalTone, string> = {
  default: 'border-[var(--studio-card-border)] shadow-[var(--studio-card-shadow)]',
  danger: 'border-accent-rose/55 ring-1 ring-accent-rose/35',
};

const MAX_WIDTH_CLASSES: Record<ModalMaxWidth, string> = {
  sm: 'max-w-sm',
  md: 'max-w-md',
  lg: 'max-w-lg',
  xl: 'max-w-xl',
  '2xl': 'max-w-2xl',
};

let resolvedCloseLabel = $derived(
  closeAriaLabel ?? i18nStore.m.common.actions.closeDialogAriaLabel,
);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let sheetMaxWidth = $derived<'sm' | 'md' | 'lg'>(
  maxWidth === 'xl' || maxWidth === '2xl' ? 'lg' : maxWidth,
);

// 移动端分支已由 MobileBottomSheet 负责避让；此处仅覆盖非移动分支，确保每层弹窗精确对称入栈一次
$effect(() => {
  if (!open || isMobileFormFactor) return;
  nativeIosTabBarStore.pushModalSuppression();
  return () => {
    nativeIosTabBarStore.popModalSuppression();
  };
});

function handleOpenChange(nextOpen: boolean): void {
  if (closeDisabled && !nextOpen) return;
  onOpenChange(nextOpen);
}
</script>

{#if open}
  {#if isMobileFormFactor}
    <MobileBottomSheet
      {open}
      onOpenChange={handleOpenChange}
      {title}
      {subtitle}
      {tone}
      maxWidth={sheetMaxWidth}
      {closeDisabled}
      closeAriaLabel={resolvedCloseLabel}
      {testId}
      {icon}
      {children}
      {footer}
    />
  {:else}
    <!-- 使用函数绑定严格受控 Dialog.Root，避免 closeDisabled 拦截关闭时 bits-ui 内部 $bindable(open) 与父状态失同步 -->
    <Dialog.Root bind:open={() => open, handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay class="studio-modal-overlay fixed inset-0 z-50 bg-black/55 backdrop-blur-sm" />
        <Dialog.Content
          data-ui-primitive="app-modal"
          data-testid={testId}
          tabindex={-1}
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            (e.currentTarget as HTMLElement | null)?.focus({ preventScroll: true });
          }}
          escapeKeydownBehavior={closeDisabled ? 'ignore' : 'close'}
          interactOutsideBehavior={closeDisabled ? 'ignore' : 'close'}
          class={`studio-modal-panel studio-surface-glass studio-glass-floating fixed top-1/2 left-1/2 z-50 flex max-h-[88vh] w-[calc(100vw-2rem)] ${MAX_WIDTH_CLASSES[maxWidth]} -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-[var(--studio-radius-sheet)] border ${TONE_CLASSES[tone]} bg-studio-panel text-studio-ink shadow-2xl outline-none`}
        >
          <div class="flex shrink-0 items-start justify-between gap-3 px-5 pt-5 pb-3">
            <div class="flex min-w-0 items-start gap-3">
              {#if icon}
                <div class="mt-0.5 shrink-0">
                  {@render icon()}
                </div>
              {/if}
              <div class="min-w-0 space-y-1.5">
                <Dialog.Title class="break-words text-sm font-bold text-studio-ink">
                  {title}
                </Dialog.Title>
                {#if subtitle}
                  <Dialog.Description class="break-words text-xs leading-relaxed text-studio-muted">
                    {subtitle}
                  </Dialog.Description>
                {/if}
              </div>
            </div>

            <Dialog.Close
              disabled={closeDisabled}
              aria-label={resolvedCloseLabel}
              class="studio-focus-ring studio-disabled-surface shrink-0 cursor-pointer rounded-full p-1.5 text-studio-subtle transition-colors hover:bg-studio-surface hover:text-studio-ink"
            >
              <X class="h-4 w-4" />
            </Dialog.Close>
          </div>

          <div
            class={`min-h-0 flex-1 space-y-3 overflow-y-auto overscroll-contain px-5 ${
              footer ? 'pb-3' : 'pb-5'
            }`}
          >
            {@render children()}
          </div>

          {#if footer}
            <div class="flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-[var(--studio-card-border-soft)] bg-studio-surface/60 px-5 py-3">
              {@render footer()}
            </div>
          {/if}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  {/if}
{/if}

<script lang="ts">
import { HelpCircle } from '@lucide/svelte';
import { Popover } from 'bits-ui';
import type { Snippet } from 'svelte';
import { deviceStore } from '../../lib/stores';
import { useViewI18n } from '../../lib/view-active-context';
import MobileBottomSheet from './MobileBottomSheet.svelte';

interface Props {
  text?: string;
  title?: string;
  ariaLabel?: string;
  side?: 'top' | 'bottom' | 'left' | 'right';
  align?: 'start' | 'center' | 'end';
  testId?: string;
  class?: string;
  children?: Snippet;
}

let {
  text,
  title,
  ariaLabel,
  side = 'top',
  align = 'center',
  testId,
  class: className = '',
  children,
}: Props = $props();

let open = $state(false);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let resolvedTitle = $derived(title ?? m.common.actions.moreInfoTitle);
let resolvedAriaLabel = $derived(ariaLabel ?? title ?? m.common.actions.moreInfoAriaLabel);
</script>

{#if isMobileFormFactor}
  <button
    type="button"
    data-ui-primitive="info-tip-trigger"
    data-testid={testId}
    aria-label={resolvedAriaLabel}
    onclick={() => (open = true)}
    class={`studio-focus-ring studio-mobile-hit-slop-icon inline-flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-studio-subtle transition-colors duration-150 hover:bg-studio-elevated/80 hover:text-studio-ink ${className}`.trim()}
  >
    <HelpCircle class="h-3.5 w-3.5" aria-hidden="true" />
  </button>

  <MobileBottomSheet
    {open}
    onOpenChange={(next) => (open = next)}
    title={resolvedTitle}
    maxWidth="sm"
    testId={testId ? `${testId}-sheet` : 'info-tip-sheet'}
  >
    <div class="text-xs leading-relaxed text-studio-muted">
      {#if children}
        {@render children()}
      {:else if text}
        <p>{text}</p>
      {/if}
    </div>
  </MobileBottomSheet>
{:else}
  <Popover.Root bind:open>
    <Popover.Trigger
      type="button"
      data-ui-primitive="info-tip-trigger"
      data-testid={testId}
      aria-label={resolvedAriaLabel}
      class={`studio-focus-ring studio-mobile-hit-slop-icon inline-flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-studio-subtle transition-colors duration-150 hover:bg-studio-elevated/80 hover:text-studio-ink ${className}`.trim()}
    >
      <HelpCircle class="h-3.5 w-3.5" aria-hidden="true" />
    </Popover.Trigger>

    <Popover.Portal>
      <Popover.Content
        {side}
        {align}
        sideOffset={6}
        collisionPadding={12}
        data-ui-primitive="info-tip-popover"
        class="studio-surface-glass studio-glass-floating z-50 w-max max-w-[290px] rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-panel/95 p-3 text-xs leading-relaxed text-studio-muted shadow-xl outline-none"
      >
        {#if title}
          <p class="mb-1 text-[11px] font-semibold text-studio-ink">{title}</p>
        {/if}
        {#if children}
          {@render children()}
        {:else if text}
          <p>{text}</p>
        {/if}
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
{/if}

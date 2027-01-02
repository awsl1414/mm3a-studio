<script lang="ts">
import type { Snippet } from 'svelte';

type BannerVariant = 'offline' | 'info' | 'warning' | 'danger';

interface Props {
  variant: BannerVariant;
  role?: 'status' | 'alert' | 'note';
  title?: string;
  compact?: boolean;
  testId?: string;
  class?: string;
  icon?: Snippet;
  action?: Snippet;
  children?: Snippet;
}

let {
  variant,
  role,
  title,
  compact = false,
  testId,
  class: className = '',
  icon,
  action,
  children,
}: Props = $props();

const CONTAINER_CLASSES: Record<BannerVariant, string> = {
  offline:
    'studio-section-card border-[var(--studio-card-border)] bg-studio-panel shadow-[var(--studio-card-shadow)]',
  info: 'border-accent-cyan/40 bg-accent-cyan/10',
  warning: 'border-accent-amber/45 bg-accent-amber/10',
  danger: 'border-accent-rose/50 bg-accent-rose/10',
};

const TITLE_CLASSES: Record<BannerVariant, string> = {
  offline: 'text-studio-ink',
  info: 'text-studio-ink',
  warning: 'text-studio-ink',
  danger: 'text-accent-rose',
};

let resolvedRole = $derived(role ?? (variant === 'danger' ? 'alert' : 'status'));
let paddingClass = $derived(
  compact
    ? 'rounded-[var(--studio-radius-control)] px-3 py-2.5'
    : 'rounded-[var(--studio-radius-card)] p-4',
);
</script>

<section
  data-ui-primitive="status-banner"
  data-testid={testId}
  data-banner-variant={variant}
  role={resolvedRole}
  class={`border text-xs ${CONTAINER_CLASSES[variant]} ${paddingClass} ${className}`.trim()}
>
  <div class={`flex flex-col gap-3 sm:flex-row sm:justify-between ${title ? 'sm:items-start' : 'sm:items-center'}`}>
    <div class={`flex min-w-0 gap-3 ${title ? 'items-start' : 'items-center'}`}>
      {#if icon}
        <div class="shrink-0">
          {@render icon()}
        </div>
      {/if}
      <div class="min-w-0 space-y-1">
        {#if title}
          <p class={`text-balance text-sm font-semibold ${TITLE_CLASSES[variant]}`}>{title}</p>
        {/if}
        {#if children}
          <div class="text-xs leading-relaxed text-studio-muted">
            {@render children()}
          </div>
        {/if}
      </div>
    </div>

    {#if action}
      <div class="flex shrink-0 flex-wrap items-center gap-2 self-start sm:self-center">
        {@render action()}
      </div>
    {/if}
  </div>
</section>

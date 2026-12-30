<script lang="ts">
import { ChevronRight } from '@lucide/svelte';
import type { Snippet } from 'svelte';

type DisclosureSurface = 'card' | 'subtle' | 'plain';

interface Props {
  title: string;
  summary?: string;
  badge?: string | number;
  defaultOpen?: boolean;
  open?: boolean;
  surface?: DisclosureSurface;
  testId?: string;
  class?: string;
  icon?: Snippet;
  headerRight?: Snippet;
  children: Snippet;
}

let {
  title,
  summary,
  badge,
  defaultOpen = false,
  open = $bindable<boolean | undefined>(undefined),
  surface = 'card',
  testId,
  class: className = '',
  icon,
  headerRight,
  children,
}: Props = $props();

let internalOpen = $state(false);
let initialized = false;

$effect.pre(() => {
  if (!initialized) {
    initialized = true;
    if (open === undefined) {
      internalOpen = defaultOpen;
    }
  }
});

let isOpen = $derived(open ?? internalOpen);

const SURFACE_CLASSES: Record<DisclosureSurface, string> = {
  card: 'studio-section-card rounded-[var(--studio-radius-card)] border bg-studio-panel',
  subtle:
    'rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/80',
  plain: 'border-t border-studio-border-soft pt-3',
};

const TRIGGER_PADDING_CLASSES: Record<DisclosureSurface, string> = {
  card: 'px-4 py-3 sm:px-5',
  subtle: 'px-3.5 py-2.5',
  plain: 'py-1',
};

const BODY_PADDING_CLASSES: Record<DisclosureSurface, string> = {
  card: 'border-t border-studio-border-soft px-4 pt-3.5 pb-4 sm:px-5 sm:pb-5',
  subtle: 'border-t border-studio-border-soft px-3.5 pt-3 pb-3.5',
  plain: 'pt-3',
};

function toggle(): void {
  const next = !isOpen;
  if (open !== undefined) {
    open = next;
  } else {
    internalOpen = next;
  }
}
</script>

<section
  data-ui-primitive="disclosure-section"
  data-open={isOpen ? '1' : '0'}
  data-testid={testId}
  class={`${SURFACE_CLASSES[surface]} ${className}`.trim()}
>
  <div
    class={`flex items-center justify-between gap-2.5 ${TRIGGER_PADDING_CLASSES[surface]}`.trim()}
  >
    <button
      type="button"
      data-testid={testId ? `${testId}-trigger` : undefined}
      aria-expanded={isOpen}
      onclick={toggle}
      class="studio-focus-ring group flex min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-[var(--studio-radius-control)] text-left"
    >
      <ChevronRight
        aria-hidden="true"
        class={`h-3.5 w-3.5 shrink-0 text-studio-subtle transition-transform duration-150 group-hover:text-studio-ink ${
          isOpen ? 'rotate-90 text-studio-ink' : ''
        }`}
      />
      {#if icon}
        <span class="shrink-0">
          {@render icon()}
        </span>
      {/if}
      <span class="truncate text-xs font-semibold text-studio-ink sm:text-[13px]">{title}</span>
      {#if badge !== undefined && badge !== ''}
        <span
          class="shrink-0 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2 py-0.5 font-mono text-[10px] font-medium text-studio-muted tabular-nums"
        >
          {badge}
        </span>
      {/if}
      {#if summary && !isOpen}
        <span class="hidden min-w-0 flex-1 truncate text-[11px] text-studio-subtle sm:inline">
          {summary}
        </span>
      {/if}
    </button>

    {#if headerRight}
      <div class="flex shrink-0 items-center gap-2">
        {@render headerRight()}
      </div>
    {/if}
  </div>

  {#if isOpen}
    <div
      data-testid={testId ? `${testId}-content` : undefined}
      class={BODY_PADDING_CLASSES[surface]}
    >
      {@render children()}
    </div>
  {/if}
</section>

<script lang="ts">
import type { Snippet } from 'svelte';
import InfoTip from './InfoTip.svelte';

type RowSurface = 'card' | 'subtle' | 'plain';

interface Props {
  title: string;
  description?: string;
  infoTip?: string;
  infoTipTitle?: string;
  surface?: RowSurface;
  class?: string;
  icon?: Snippet;
  badge?: Snippet;
  control: Snippet;
}

let {
  title,
  description,
  infoTip,
  infoTipTitle,
  surface = 'card',
  class: className = '',
  icon,
  badge,
  control,
}: Props = $props();

const SURFACE_CLASSES: Record<RowSurface, string> = {
  card: 'rounded-[var(--studio-radius-inner)] border border-transparent bg-studio-surface px-3.5 py-2.5',
  subtle:
    'rounded-[var(--studio-radius-inner)] border border-transparent bg-studio-surface/75 px-3.5 py-2.5',
  plain: '',
};
</script>

<div
  data-ui-primitive="setting-row"
  class={`isolate flex flex-wrap items-center justify-between gap-3 ${SURFACE_CLASSES[surface]} ${className}`.trim()}
>
  <div class="flex min-w-0 flex-1 items-center gap-2.5">
    {#if icon}
      <div class="shrink-0">
        {@render icon()}
      </div>
    {/if}
    <div class="min-w-0 flex-1">
      <div class={`flex flex-wrap items-center gap-1.5 ${badge ? 'min-h-[32px]' : ''}`}>
        <p class="text-xs font-medium text-studio-ink">{title}</p>
        {#if infoTip}
          <InfoTip text={infoTip} title={infoTipTitle ?? title} />
        {/if}
        {#if badge}
          {@render badge()}
        {/if}
      </div>
      {#if description}
        <p class="mt-0.5 text-[11px] leading-snug text-studio-muted">{description}</p>
      {/if}
    </div>
  </div>

  <div class="flex shrink-0 items-center gap-2">
    {@render control()}
  </div>
</div>

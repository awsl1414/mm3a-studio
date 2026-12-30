<script lang="ts">
import type { Snippet } from 'svelte';

type ValueTone = 'default' | 'cyan' | 'amber' | 'emerald' | 'rose' | 'muted';

interface Props {
  label: string;
  value?: string;
  mono?: boolean;
  tone?: ValueTone;
  class?: string;
  children?: Snippet;
}

let {
  label,
  value,
  mono = true,
  tone = 'default',
  class: className = '',
  children,
}: Props = $props();

const TONE_CLASSES: Record<ValueTone, string> = {
  default: 'text-studio-ink',
  cyan: 'text-accent-cyan',
  amber: 'text-accent-amber',
  emerald: 'text-accent-emerald',
  rose: 'text-accent-rose',
  muted: 'text-studio-muted',
};
</script>

<div
  data-ui-primitive="key-value-row"
  class={`flex items-center justify-between gap-3 text-[11px] ${className}`.trim()}
>
  <span class="shrink-0 whitespace-nowrap text-studio-subtle">{label}</span>
  <span
    data-ui-kv-value
    class={`whitespace-nowrap text-right tabular-nums ${mono ? 'font-mono' : ''} ${TONE_CLASSES[tone]}`.trim()}
  >
    {#if children}
      {@render children()}
    {:else if value !== undefined}
      {value}
    {/if}
  </span>
</div>

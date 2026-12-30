<script lang="ts" generics="T extends { id: string }">
import type { Snippet } from 'svelte';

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

const SELECTED_CLASSES: Record<SelectorAccent, string> = {
  amber: 'border-accent-amber/70 bg-accent-amber/12 text-studio-ink',
  cyan: 'border-accent-cyan/70 bg-accent-cyan/12 text-studio-ink',
  emerald: 'border-accent-emerald/70 bg-accent-emerald/12 text-studio-ink',
};

function extraDataAttr(id: string): Record<string, string> {
  if (!dataAttrName) return {};
  return { [dataAttrName]: id };
}

let renderedItems = $derived(
  items.map((item) => ({
    item,
    selected: value === item.id,
    itemDisabled: disabled || Boolean(isItemDisabled?.(item)),
  })),
);
</script>

<div
  role="radiogroup"
  aria-label={ariaLabel}
  data-ui-primitive="liquid-card-selector"
  data-liquid-segment-slot={slotName}
  class={`grid gap-2.5 ${columnsClass}`.trim()}
>
  {#each renderedItems as entry (entry.item.id)}
    <button
      type="button"
      role="radio"
      aria-checked={entry.selected}
      disabled={entry.itemDisabled}
      data-selected={entry.selected ? 'true' : 'false'}
      data-accent={accent}
      {...extraDataAttr(entry.item.id)}
      onclick={() => onSelect(entry.item.id, entry.item)}
      class={`studio-liquid-card studio-focus-ring group flex min-h-11 flex-col rounded-xl border ${cardClass} ${
        entry.itemDisabled
          ? 'cursor-not-allowed border-studio-border-soft bg-studio-surface/65 text-studio-disabled'
          : entry.selected
            ? SELECTED_CLASSES[accent]
            : 'border-studio-border/80 bg-studio-surface text-studio-muted hover:border-studio-muted/45 hover:bg-studio-elevated/55 hover:text-studio-ink active:scale-[0.99]'
      }`.trim()}
    >
      {@render renderItem(entry.item, entry.selected, entry.itemDisabled)}
    </button>
  {/each}
</div>

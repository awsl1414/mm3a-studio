<script lang="ts" generics="T extends { id: string }">
import { onMount, type Snippet, untrack } from 'svelte';
import { LIQUID_JELLY_SPRING } from '../../lib/spring-physics';
import { LiquidCardController } from '../../lib/ui-engines/liquid-card-controller.svelte';
import { useViewActive } from '../../lib/view-active-context';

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
  radius?: 'inner' | 'control';
  ariaLabel?: string;
  dataAttrName?: string;
  slotName?: string;
  renderItem: Snippet<[item: T, selected: boolean, itemDisabled: boolean]>;
}

const ACCENT_VARS: Record<SelectorAccent, string> = {
  amber: 'var(--color-accent-amber)',
  cyan: 'var(--color-accent-cyan)',
  emerald: 'var(--color-accent-emerald)',
};

const SELECTED_CLASSES: Record<SelectorAccent, string> = {
  amber: 'lg-card-btn-selected border-transparent text-studio-ink',
  cyan: 'lg-card-btn-selected border-transparent text-studio-ink',
  emerald: 'lg-card-btn-selected border-transparent text-studio-ink',
};

let {
  items,
  value,
  onSelect,
  disabled = false,
  isItemDisabled,
  accent = 'amber',
  columnsClass = 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3',
  cardClass = 'p-3.5 text-left',
  radius = 'inner',
  ariaLabel,
  dataAttrName,
  slotName = 'card-selector',
  renderItem,
}: Props = $props();

const isViewActive = useViewActive();
let gridEl = $state<HTMLDivElement | null>(null);
let thumbEl = $state<HTMLDivElement | null>(null);
let cardEls = $state<Array<HTMLButtonElement | null>>([]);

const ctrl = new LiquidCardController<T>({
  getItems: () => items,
  getValue: () => value,
  getDisabled: () => disabled,
  getIsItemDisabled: (item) => Boolean(isItemDisabled?.(item)),
  getGridEl: () => gridEl,
  getThumbEl: () => thumbEl,
  getCardEls: () => cardEls,
  getViewActive: isViewActive,
  jellySpring: LIQUID_JELLY_SPRING,
});

let accentColor = $derived(ACCENT_VARS[accent]);

function extraDataAttr(id: string): Record<string, string> {
  if (!dataAttrName) return {};
  return { [dataAttrName]: id };
}

$effect(() => {
  const _val = value;
  const _len = items.length;
  const _el = gridEl;
  const _active = isViewActive();
  void _val;
  void _len;
  void _el;
  void _active;
  untrack(() => {
    ctrl.syncSelectionEffect();
  });
});

$effect(() => {
  const el = thumbEl;
  if (!el) return;
  untrack(() => {
    ctrl.syncThumbDom();
  });
});

onMount(() => ctrl.mount());
</script>

<div
  bind:this={gridEl}
  role="radiogroup"
  tabindex="-1"
  aria-label={ariaLabel}
  data-ui-primitive="liquid-card-selector"
  data-liquid-segment-slot={slotName}
  data-has-thumb={ctrl.measuredReady && ctrl.hasSelection ? '1' : '0'}
  data-kbd-focus={ctrl.keyboardFocusVisible ? '1' : '0'}
  style:--lg-card-accent={accentColor}
  class={`lg-card-grid relative isolate grid gap-2.5 overflow-visible ${columnsClass}`.trim()}
  onpointerdown={() => {
    ctrl.keyboardFocusVisible = false;
  }}
  onkeydown={(e) => ctrl.handleGridKeydown(e)}
  onfocusout={(e) => ctrl.handleGridFocusOut(e)}
>
  <!-- 2D 双轴弹性包裹选中框滑移层（稳定目标尺寸 + 纯 GPU transform，零逐帧布局重排） -->
  {#if ctrl.measuredReady && ctrl.hasSelection}
    <div
      bind:this={thumbEl}
      aria-hidden="true"
      data-flying={ctrl.isFlying ? '1' : '0'}
      data-pressed={ctrl.isPressed ? '1' : '0'}
      class={[
        'lg-card-thumb pointer-events-none absolute top-0 left-0',
        ctrl.materialSpec.cardThumbClass,
        {
          'lg-card-thumb-flying': ctrl.isFlying || ctrl.isPressed,
          'lg-card-thumb-fallback-live': ctrl.isFallbackFlightLive,
        },
      ]}
      style:width={`${ctrl.thumbBaseW}px`}
      style:height={`${ctrl.thumbBaseH}px`}
      style:border-radius={ctrl.thumbRadius}
    ></div>
  {/if}

  {#each ctrl.renderedItems as entry (entry.item.id)}
    <button
      bind:this={cardEls[entry.idx]}
      type="button"
      role="radio"
      aria-checked={entry.selected}
      disabled={entry.itemDisabled}
      data-selected={entry.selected ? 'true' : 'false'}
      data-accent={accent}
      data-sheen={ctrl.motionSpec.enableMagneticHover && !ctrl.isTouchInteraction ? '1' : '0'}
      {...extraDataAttr(entry.item.id)}
      onpointerenter={(e) => ctrl.handleCardPointerEnter(e)}
      onpointerdown={(e) => ctrl.handleCardPressStart(entry.itemDisabled, e)}
      onpointermove={(e) => ctrl.handleCardPointerMove(e)}
      onpointerup={() => ctrl.handleCardPressEnd()}
      onpointercancel={() => ctrl.handleCardPressEnd()}
      onpointerleave={(e) => ctrl.handleCardPointerLeave(e)}
      onclick={() => onSelect(entry.item.id, entry.item)}
      class={`lg-card-btn studio-liquid-card group relative z-10 flex min-h-11 flex-col ${
        radius === 'control'
          ? 'rounded-[var(--studio-radius-control)]'
          : 'rounded-[var(--studio-radius-inner)]'
      } border outline-none ${cardClass} ${
        entry.itemDisabled
          ? 'cursor-not-allowed border-transparent bg-studio-surface/70 text-studio-disabled'
          : entry.selected
            ? SELECTED_CLASSES[accent]
            : 'border-transparent bg-studio-surface text-studio-muted hover:border-studio-border/70 hover:bg-studio-elevated/65 hover:text-studio-ink'
      }`.trim()}
    >
      {@render renderItem(entry.item, entry.selected, entry.itemDisabled)}
    </button>
  {/each}
</div>

<style>
  .lg-card-grid {
    contain: layout style;
    overflow: visible;
  }

  .lg-card-grid[data-kbd-focus='1'] .lg-card-btn:focus-visible {
    outline: 2px solid var(--color-accent-cyan);
    outline-offset: 2px;
  }

  .lg-card-btn {
    position: relative;
    overflow: hidden;
  }

  @media (hover: hover) and (pointer: fine) {
    .lg-card-btn[data-sheen='1']:not(:disabled)::after {
      content: '';
      position: absolute;
      inset: 0;
      border-radius: inherit;
      pointer-events: none;
      opacity: 0;
      background: radial-gradient(
        180px circle at var(--lg-card-sheen-x, 50%) var(--lg-card-sheen-y, 20%),
        color-mix(in oklab, var(--lg-card-accent) 11%, rgba(255, 255, 255, 0.16)),
        transparent 70%
      );
      transition: opacity 180ms ease;
    }

    .lg-card-btn[data-sheen='1']:not(:disabled):hover::after {
      opacity: 1;
    }
  }

  .lg-card-btn-selected {
    background-color: color-mix(in oklab, var(--lg-card-accent) 6%, var(--color-studio-panel));
  }

  .lg-card-grid[data-has-thumb='1'] .lg-card-btn-selected {
    background-color: transparent;
  }

  :global(:root[data-scheme='dark']) .lg-card-btn-selected {
    background-color: color-mix(in oklab, var(--lg-card-accent) 10%, var(--color-studio-surface));
    color: var(--color-studio-ink);
  }

  :global(:root[data-scheme='dark']) .lg-card-grid[data-has-thumb='1'] .lg-card-btn-selected {
    background-color: transparent;
  }

  :global(:root[data-glass='off'][data-scheme='dark']) .lg-card-thumb-off {
    background-color: color-mix(in oklab, var(--lg-card-accent) 14%, var(--color-studio-elevated));
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-card-btn-selected {
      background-color: color-mix(in oklab, var(--lg-card-accent) 10%, var(--color-studio-surface));
    }

    :global(:root:not([data-scheme])) .lg-card-grid[data-has-thumb='1'] .lg-card-btn-selected {
      background-color: transparent;
    }
  }

  .lg-card-thumb {
    z-index: 2;
    transform-origin: 0 0;
    contain: layout style;
    will-change: auto;
  }

  .lg-card-thumb.lg-card-thumb-flying {
    will-change: transform;
  }

  .lg-card-thumb-liquid {
    background-color: color-mix(in oklab, var(--lg-card-accent) 8%, transparent);
    background-image:
      radial-gradient(
        130% 68% at var(--lg-card-light-x, 50%) var(--lg-card-light-y, 12%),
        rgba(255, 255, 255, 0.42),
        transparent 58%
      ),
      linear-gradient(180deg, rgba(255, 255, 255, 0.32) 0%, transparent 54%);
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 78%, var(--lg-card-accent)),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 62%, transparent),
      0 10px 26px -14px color-mix(in oklab, var(--lg-card-accent) 42%, transparent);
    transition: box-shadow 180ms var(--ease-out-strong);
  }

  :global(:root[data-scheme='dark']) .lg-card-thumb-liquid {
    background-color: color-mix(in oklab, var(--lg-card-accent) 11%, transparent);
    background-image:
      radial-gradient(
        130% 68% at var(--lg-card-light-x, 50%) var(--lg-card-light-y, 12%),
        rgba(255, 255, 255, 0.08),
        transparent 56%
      ),
      linear-gradient(180deg, rgba(255, 255, 255, 0.05) 0%, transparent 52%);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.18),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 68%, transparent),
      0 10px 26px -14px color-mix(in oklab, var(--lg-card-accent) 48%, transparent);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-card-thumb-liquid {
      background-color: color-mix(in oklab, var(--lg-card-accent) 11%, transparent);
      background-image:
        radial-gradient(
          130% 68% at var(--lg-card-light-x, 50%) var(--lg-card-light-y, 12%),
          rgba(255, 255, 255, 0.08),
          transparent 56%
        ),
        linear-gradient(180deg, rgba(255, 255, 255, 0.05) 0%, transparent 52%);
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.18),
        0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 68%, transparent),
        0 10px 26px -14px color-mix(in oklab, var(--lg-card-accent) 48%, transparent);
    }
  }

  /* 滑移态始终保持在卡片文字之下（z-index: 2）与同极性倒角高光，杜绝深色白边闪跳与落位层级突弹 */
  .lg-card-thumb-liquid.lg-card-thumb-flying {
    z-index: 2;
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 80%, var(--lg-card-accent)),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 68%, transparent),
      0 12px 28px -12px color-mix(in oklab, var(--lg-card-accent) 44%, transparent);
  }

  :global(:root[data-scheme='dark']) .lg-card-thumb-liquid.lg-card-thumb-flying {
    z-index: 2;
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.26),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 74%, transparent),
      0 12px 28px -12px color-mix(in oklab, var(--lg-card-accent) 52%, transparent);
  }

  /* 仅无 WebGL2 退化态（.lg-card-thumb-fallback-live）允许使用 CSS 冰晶高光边与克制投影，同样不覆压文字 */
  .lg-card-thumb-liquid.lg-card-thumb-fallback-live {
    z-index: 2;
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 84%, var(--lg-card-accent)),
      0 0 0 1.5px var(--lg-droplet-rim-outer, color-mix(in oklab, #ffffff 55%, var(--lg-card-accent))),
      0 14px 30px -12px var(--lg-droplet-shadow, color-mix(in oklab, #02040a 36%, transparent));
  }

  :global(:root[data-scheme='dark']) .lg-card-thumb-liquid.lg-card-thumb-fallback-live {
    z-index: 2;
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.3),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 76%, rgba(255, 255, 255, 0.24)),
      0 14px 30px -12px var(--lg-droplet-shadow, rgba(0, 0, 0, 0.52));
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-card-thumb-liquid.lg-card-thumb-flying {
      z-index: 2;
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.26),
        0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 74%, transparent),
        0 12px 28px -12px color-mix(in oklab, var(--lg-card-accent) 52%, transparent);
    }

    :global(:root:not([data-scheme])) .lg-card-thumb-liquid.lg-card-thumb-fallback-live {
      z-index: 2;
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.3),
        0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 76%, rgba(255, 255, 255, 0.24)),
        0 14px 30px -12px var(--lg-droplet-shadow, rgba(0, 0, 0, 0.52));
    }
  }

  :global(:root[data-motion-style='minimal']) .lg-card-thumb-liquid {
    transition: none;
  }

  .lg-card-thumb-frosted {
    background-color: color-mix(in oklab, var(--lg-card-accent) 10%, transparent);
    -webkit-backdrop-filter: blur(8px) saturate(130%);
    backdrop-filter: blur(8px) saturate(130%);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.24),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 55%, var(--color-studio-border));
  }

  :global(:root[data-os='linux']) .lg-card-thumb-frosted {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  .lg-card-thumb-off {
    background-color: color-mix(in oklab, var(--lg-card-accent) 9%, var(--color-studio-panel));
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.72),
      0 2px 8px -4px rgba(17, 19, 24, 0.14),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 62%, var(--color-studio-border));
  }

  :global(:root[data-scheme='dark']) .lg-card-thumb-off {
    background-color: color-mix(in oklab, var(--lg-card-accent) 11%, var(--color-studio-elevated));
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.1),
      0 4px 12px -6px rgba(0, 0, 0, 0.4),
      0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 62%, var(--color-studio-border));
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-card-thumb-off {
      background-color: color-mix(in oklab, var(--lg-card-accent) 11%, var(--color-studio-elevated));
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.1),
        0 4px 12px -6px rgba(0, 0, 0, 0.4),
        0 0 0 1.5px color-mix(in oklab, var(--lg-card-accent) 62%, var(--color-studio-border));
    }
  }

  @media (prefers-reduced-transparency: reduce) {
    .lg-card-thumb-frosted {
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
    }
  }
</style>

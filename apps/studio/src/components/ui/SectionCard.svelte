<script lang="ts">
import type { Snippet } from 'svelte';
import InfoTip from './InfoTip.svelte';

type CardTone = 'default' | 'elevated' | 'subtle' | 'danger' | 'accent';
type CardPadding = 'md' | 'sm';

interface Props {
  title?: string;
  subtitle?: string;
  infoTip?: string;
  infoTipTitle?: string;
  headingLevel?: 'h2' | 'h3';
  tone?: CardTone;
  padding?: CardPadding;
  testId?: string;
  class?: string;
  icon?: Snippet;
  titleBadge?: Snippet;
  headerRight?: Snippet;
  children?: Snippet;
}

let {
  title,
  subtitle,
  infoTip,
  infoTipTitle,
  headingLevel = 'h3',
  tone = 'default',
  padding = 'md',
  testId,
  class: className = '',
  icon,
  titleBadge,
  headerRight,
  children,
}: Props = $props();

const TONE_CLASSES: Record<CardTone, string> = {
  default: 'studio-section-card bg-studio-panel',
  elevated: 'studio-section-card bg-studio-elevated/85',
  subtle: 'studio-section-card-subtle bg-studio-surface/85',
  danger: 'border-accent-rose/45 bg-accent-rose/10',
  accent: 'border-accent-amber/45 bg-accent-amber/10',
};

const PADDING_CLASSES: Record<CardPadding, string> = {
  md: 'p-4 sm:p-5',
  sm: 'p-3.5',
};

let hasHeader = $derived(
  Boolean(title || subtitle || infoTip || icon || titleBadge || headerRight),
);
</script>

<section
  data-ui-primitive="section-card"
  data-card-tone={tone}
  data-testid={testId}
  class={`space-y-3.5 rounded-[var(--studio-radius-card)] border ${TONE_CLASSES[tone]} ${PADDING_CLASSES[padding]} ${className}`.trim()}
>
  {#if hasHeader}
    <div class={`flex flex-wrap justify-between gap-2.5 ${subtitle ? 'items-start' : 'items-center'}`}>
      <div class={`flex min-w-0 gap-2.5 ${subtitle ? 'items-start' : 'items-center'}`}>
        {#if icon}
          <div class="shrink-0">
            {@render icon()}
          </div>
        {/if}
        {#if title || subtitle || infoTip || titleBadge}
          <div class="min-w-0">
            {#if title || infoTip || titleBadge}
              <div class="flex flex-wrap items-center gap-1.5">
                {#if title}
                  {#if headingLevel === 'h2'}
                    <h2 class="text-sm font-semibold tracking-tight text-studio-ink">{title}</h2>
                  {:else}
                    <h3 class="text-sm font-semibold tracking-tight text-studio-ink">{title}</h3>
                  {/if}
                {/if}
                {#if infoTip}
                  <InfoTip text={infoTip} title={infoTipTitle ?? title} />
                {/if}
                {#if titleBadge}
                  {@render titleBadge()}
                {/if}
              </div>
            {/if}
            {#if subtitle}
              <p class="mt-0.5 text-xs leading-relaxed text-studio-muted">{subtitle}</p>
            {/if}
          </div>
        {/if}
      </div>

      {#if headerRight}
        <div class="flex max-w-full min-w-0 shrink-0 flex-wrap items-center gap-2">
          {@render headerRight()}
        </div>
      {/if}
    </div>
  {/if}

  {#if children}
    {@render children()}
  {/if}
</section>

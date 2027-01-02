<script lang="ts">
import { Compass, Info, Sparkles, X } from '@lucide/svelte';
import type { OnboardingGuideTone } from '../../lib/onboarding/types';

export interface CoachCardAction {
  id: string;
  label: string;
  emphasis: 'primary' | 'secondary';
  disabled?: boolean;
  onClick: () => void;
}

interface Props {
  testId?: string;
  guideId: string;
  tone?: OnboardingGuideTone;
  title?: string;
  body: string;
  steps?: readonly string[];
  actions?: readonly CoachCardAction[];
  dismissAriaLabel: string;
  onDismiss: () => void;
  compact?: boolean;
}

let {
  testId,
  guideId,
  tone = 'cyan',
  title,
  body,
  steps = [],
  actions = [],
  dismissAriaLabel,
  onDismiss,
  compact = false,
}: Props = $props();

const TONE_CONTAINER: Record<OnboardingGuideTone, string> = {
  cyan: 'border-[var(--studio-card-border-soft)] bg-studio-panel/85',
  amber: 'border-accent-amber/30 bg-accent-amber/7',
  neutral:
    'border-[var(--studio-card-border)] bg-studio-panel/90 shadow-[var(--studio-card-shadow)]',
};

const TONE_ICON: Record<OnboardingGuideTone, string> = {
  cyan: 'text-accent-cyan',
  amber: 'text-accent-amber',
  neutral: 'text-accent-cyan',
};
</script>

<section
  role="note"
  data-testid={testId ?? `onboarding-guide-${guideId}`}
  data-onboarding-guide={guideId}
  class={`relative rounded-[var(--studio-radius-card)] border text-xs ${TONE_CONTAINER[tone]} ${
    compact ? 'px-3 py-2' : 'px-3.5 py-2.5'
  }`}
>
  <div class="flex items-start justify-between gap-2.5">
    <div class="flex min-w-0 flex-1 items-start gap-2.5">
      <span class={`mt-0.5 shrink-0 ${TONE_ICON[tone]}`} aria-hidden="true">
        {#if tone === 'amber'}
          <Sparkles class="h-4 w-4" />
        {:else if tone === 'neutral'}
          <Compass class="h-4 w-4" />
        {:else}
          <Info class="h-4 w-4" />
        {/if}
      </span>

      <div class="min-w-0 flex-1 space-y-1.5">
        {#if title}
          <p class="text-[12.5px] font-semibold leading-snug text-studio-ink">{title}</p>
        {/if}
        <p class="text-xs leading-relaxed text-studio-muted">{body}</p>

        {#if steps.length > 0}
          <ol class="space-y-1 pt-0.5 text-[11.5px] leading-relaxed text-studio-ink/90">
            {#each steps as stepText, idx (stepText)}
              <li class="flex items-start gap-2">
                <span
                  class="mt-0.5 inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-studio-surface font-mono text-[10px] font-bold text-accent-cyan"
                >
                  {idx + 1}
                </span>
                <span class="min-w-0 flex-1">{stepText}</span>
              </li>
            {/each}
          </ol>
        {/if}

        {#if actions.length > 0}
          <div class="flex flex-wrap items-center gap-1.5 pt-1">
            {#each actions as action (action.id)}
              <button
                type="button"
                data-testid={`guide-action-${action.id}`}
                disabled={action.disabled}
                onclick={action.onClick}
                class={action.emphasis === 'primary'
                  ? 'studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex min-h-8 cursor-pointer items-center rounded-full bg-accent-amber px-3 py-1 text-[11px] font-semibold text-studio-on-accent'
                  : 'studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-8 cursor-pointer items-center rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/45 hover:bg-studio-elevated'}
              >
                {action.label}
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </div>

    <button
      type="button"
      data-testid={`guide-dismiss-${guideId}`}
      aria-label={dismissAriaLabel}
      onclick={onDismiss}
      class="studio-focus-ring -mr-1 -mt-0.5 flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink"
    >
      <X class="h-3.5 w-3.5" aria-hidden="true" />
    </button>
  </div>
</section>

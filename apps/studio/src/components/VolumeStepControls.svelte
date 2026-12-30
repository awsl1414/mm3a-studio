<script lang="ts">
import { Volume2, VolumeX } from '@lucide/svelte';
import { PEQ_LIMITS, VOLUME_STEP_DELTAS, type VolumeStepDelta } from '../lib/constants';
import { deviceStore, i18nStore } from '../lib/stores';

interface Props {
  compact?: boolean;
  showMuteButton?: boolean;
}

let { compact = false, showMuteButton = true }: Props = $props();

let m = $derived(i18nStore.m);

function ariaLabelForDelta(delta: VolumeStepDelta): string {
  switch (delta) {
    case -2:
      return m.common.volumeSteps.stepDown2AriaLabel;
    case -1:
      return m.common.volumeSteps.stepDown1AriaLabel;
    case 1:
      return m.common.volumeSteps.stepUp1AriaLabel;
    case 2:
      return m.common.volumeSteps.stepUp2AriaLabel;
  }
}

function isStepAtBoundary(delta: VolumeStepDelta): boolean {
  if (delta < 0) return deviceStore.displayedVolume <= 0;
  return deviceStore.displayedVolume >= PEQ_LIMITS.MASTER_VOL_MAX;
}

let negativeSteps = $derived(VOLUME_STEP_DELTAS.filter((d) => d < 0));
let positiveSteps = $derived(VOLUME_STEP_DELTAS.filter((d) => d > 0));
</script>

<div
  role="group"
  aria-label={m.common.volumeSteps.groupAriaLabel}
  class={`grid items-center gap-1.5 ${showMuteButton ? 'grid-cols-5' : 'grid-cols-4'}`}
>
  {#each negativeSteps as delta (delta)}
    <button
      type="button"
      disabled={!deviceStore.canControlMasterVolume || isStepAtBoundary(delta)}
      onclick={() => void deviceStore.stepMasterVolume(delta)}
      aria-label={ariaLabelForDelta(delta)}
      class={`studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-lg border border-studio-border bg-studio-surface font-mono font-semibold text-studio-ink tabular-nums transition-colors hover:border-studio-muted/45 hover:bg-studio-elevated active:scale-[0.98] ${
        compact ? 'py-1 text-[11px]' : 'min-h-8 py-1.5 text-xs'
      }`}
    >
      {delta}
    </button>
  {/each}

  {#if showMuteButton}
    <button
      type="button"
      disabled={!deviceStore.canControlMasterVolume}
      onclick={() => void deviceStore.toggleMute()}
      aria-label={m.common.volumeSteps.muteToggleAriaLabel}
      aria-pressed={deviceStore.snapshot.muted}
      class={`studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-lg border transition-colors active:scale-[0.98] ${
        compact ? 'py-1' : 'min-h-8 py-1.5'
      } ${
        deviceStore.snapshot.muted && deviceStore.canControlMasterVolume
          ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
          : 'border-studio-border bg-studio-surface text-studio-muted hover:border-studio-muted/45 hover:bg-studio-elevated hover:text-studio-ink'
      }`}
    >
      {#if deviceStore.snapshot.muted}
        <VolumeX class={compact ? 'h-3.5 w-3.5' : 'h-4 w-4'} />
      {:else}
        <Volume2 class={compact ? 'h-3.5 w-3.5' : 'h-4 w-4'} />
      {/if}
    </button>
  {/if}

  {#each positiveSteps as delta (delta)}
    <button
      type="button"
      disabled={!deviceStore.canControlMasterVolume || isStepAtBoundary(delta)}
      onclick={() => void deviceStore.stepMasterVolume(delta)}
      aria-label={ariaLabelForDelta(delta)}
      class={`studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-lg border border-studio-border bg-studio-surface font-mono font-semibold text-studio-ink tabular-nums transition-colors hover:border-studio-muted/45 hover:bg-studio-elevated active:scale-[0.98] ${
        compact ? 'py-1 text-[11px]' : 'min-h-8 py-1.5 text-xs'
      }`}
    >
      +{delta}
    </button>
  {/each}
</div>

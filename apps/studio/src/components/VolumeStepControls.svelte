<script lang="ts">
import { Volume2, VolumeX } from '@lucide/svelte';
import {
  type ExtendedVolumeStepDelta,
  PEQ_LIMITS,
  VOLUME_STEP_DELTAS,
  VOLUME_STEP_DELTAS_EXTENDED,
} from '../lib/constants';
import { deviceStore } from '../lib/stores';
import { useViewI18n } from '../lib/view-active-context';

interface Props {
  compact?: boolean;
  showMuteButton?: boolean;
  extended?: boolean;
  touchFriendly?: boolean;
}

let {
  compact = false,
  showMuteButton = true,
  extended = false,
  touchFriendly = false,
}: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

function ariaLabelForDelta(delta: ExtendedVolumeStepDelta): string {
  switch (delta) {
    case -3:
      return m.common.volumeSteps.stepDown3AriaLabel;
    case -2:
      return m.common.volumeSteps.stepDown2AriaLabel;
    case -1:
      return m.common.volumeSteps.stepDown1AriaLabel;
    case 1:
      return m.common.volumeSteps.stepUp1AriaLabel;
    case 2:
      return m.common.volumeSteps.stepUp2AriaLabel;
    case 3:
      return m.common.volumeSteps.stepUp3AriaLabel;
  }
}

function isStepAtBoundary(delta: ExtendedVolumeStepDelta): boolean {
  if (delta < 0) return deviceStore.displayedVolume <= 0;
  return deviceStore.displayedVolume >= PEQ_LIMITS.MASTER_VOL_MAX;
}

let activeDeltas = $derived<readonly ExtendedVolumeStepDelta[]>(
  extended ? VOLUME_STEP_DELTAS_EXTENDED : VOLUME_STEP_DELTAS,
);
let negativeSteps = $derived(activeDeltas.filter((d) => d < 0));
let positiveSteps = $derived(activeDeltas.filter((d) => d > 0));
let gridColsClass = $derived(
  extended
    ? showMuteButton
      ? 'grid-cols-7'
      : 'grid-cols-6'
    : showMuteButton
      ? 'grid-cols-5'
      : 'grid-cols-4',
);
</script>

<div
  role="group"
  aria-label={m.common.volumeSteps.groupAriaLabel}
  class={`grid items-center gap-1.5 ${gridColsClass}`}
>
  {#each negativeSteps as delta (delta)}
    <button
      type="button"
      disabled={!deviceStore.canControlMasterVolume || isStepAtBoundary(delta)}
      onclick={() => void deviceStore.stepMasterVolume(delta)}
      aria-label={ariaLabelForDelta(delta)}
      class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-full border border-[var(--studio-card-border)] bg-studio-surface font-mono font-semibold text-studio-ink tabular-nums hover:border-studio-muted/45 hover:bg-studio-elevated ${
        compact ? 'py-1 text-[11px]' : touchFriendly ? 'min-h-12 py-2 text-xs' : 'min-h-8 py-1.5 text-xs'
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
      class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-full border ${
        compact ? 'py-1' : touchFriendly ? 'min-h-12 py-2' : 'min-h-8 py-1.5'
      } ${
        deviceStore.snapshot.muted && deviceStore.canControlMasterVolume
          ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
          : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-muted hover:border-studio-muted/45 hover:bg-studio-elevated hover:text-studio-ink'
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
      class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-full border border-[var(--studio-card-border)] bg-studio-surface font-mono font-semibold text-studio-ink tabular-nums hover:border-studio-muted/45 hover:bg-studio-elevated ${
        compact ? 'py-1 text-[11px]' : touchFriendly ? 'min-h-12 py-2 text-xs' : 'min-h-8 py-1.5 text-xs'
      }`}
    >
      +{delta}
    </button>
  {/each}
</div>

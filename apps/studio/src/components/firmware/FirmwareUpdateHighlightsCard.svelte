<script lang="ts">
import { ArrowUpCircle, ChevronDown, DownloadCloud, Loader2, Sparkles } from '@lucide/svelte';
import { deviceStore, otaStore } from '../../lib/stores';
import {
  firmwareTrackToOtaTarget,
  hasSameTrackFirmwareUpdate,
  type OtaTargetProfile,
} from '../../lib/stores/ota.svelte';
import { useViewI18n } from '../../lib/view-active-context';

interface Props {
  controlsDisabled: boolean;
  isMobileFormFactor: boolean;
  onOneClickPrepareSameTrack: (target: OtaTargetProfile) => void;
}

let { controlsDisabled, isMobileFormFactor, onOneClickPrepareSameTrack }: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let disclosureOpen = $state(false);

let firmwareUpdate = $derived(deviceStore.snapshot.firmwareUpdate);
let bundledTag = $derived(firmwareUpdate.bundledReleaseTag);
let isUpdateAvailable = $derived(
  !deviceStore.isPreviewMode && hasSameTrackFirmwareUpdate(deviceStore.snapshot),
);
let currentV2Target = $derived<OtaTargetProfile | null>(
  deviceStore.snapshot.connected && deviceStore.snapshot.firmwareTrack !== 'Stock125'
    ? firmwareTrackToOtaTarget(deviceStore.snapshot.firmwareTrack)
    : null,
);
let isExpanded = $derived(isUpdateAvailable || disclosureOpen);
</script>

{#if bundledTag}
  <div
    data-testid="firmware-update-highlights-card"
    data-update-available={isUpdateAvailable ? '1' : '0'}
    class={`rounded-[var(--studio-radius-inner)] border text-xs ${
      isUpdateAvailable
        ? 'border-accent-amber/40 bg-accent-amber/8'
        : 'border-[var(--studio-card-border-soft)] bg-studio-surface/75'
    }`}
  >
    {#if isUpdateAvailable}
      <div class="space-y-3 p-3.5">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2 font-semibold text-studio-ink">
            <ArrowUpCircle class="h-4 w-4 shrink-0 text-accent-amber" aria-hidden="true" />
            <span>{m.firmware.bundledStatus.whatsNewTitle(bundledTag)}</span>
          </div>

          {#if currentV2Target}
            <button
              type="button"
              data-testid="firmware-one-click-same-track-btn"
              disabled={controlsDisabled}
              onclick={() => onOneClickPrepareSameTrack(currentV2Target)}
              class={`studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-3.5 text-xs font-semibold text-studio-on-accent ${
                isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
              }`}
            >
              {#if otaStore.isPreparingOfficial}
                <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
              {:else}
                <DownloadCloud class="h-3.5 w-3.5" aria-hidden="true" />
              {/if}
              <span>
                {m.firmware.bundledStatus.oneClickBuildButton(currentV2Target, bundledTag)}
              </span>
            </button>
          {/if}
        </div>

        <ul class="space-y-1.5 pl-4 text-[11px] leading-relaxed text-studio-muted list-disc">
          {#each m.firmware.bundledStatus.highlights as point (point)}
            <li>{point}</li>
          {/each}
        </ul>
      </div>
    {:else}
      <button
        type="button"
        data-testid="firmware-whats-new-toggle"
        aria-expanded={isExpanded}
        onclick={() => (disclosureOpen = !disclosureOpen)}
        class="studio-focus-ring flex w-full cursor-pointer items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] px-3.5 py-2.5 text-left text-[11px] font-medium text-studio-muted transition-colors hover:text-studio-ink"
      >
        <span class="flex min-w-0 items-center gap-2">
          <Sparkles class="h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
          <span class="truncate">{m.firmware.bundledStatus.whatsNewTitle(bundledTag)}</span>
        </span>
        <ChevronDown
          class={`h-3.5 w-3.5 shrink-0 text-studio-subtle transition-transform duration-150 ${
            isExpanded ? 'rotate-180 text-studio-ink' : ''
          }`}
          aria-hidden="true"
        />
      </button>

      {#if isExpanded}
        <div
          data-testid="firmware-whats-new-list"
          class="border-t border-studio-border-soft px-3.5 py-2.5"
        >
          <ul class="space-y-1.5 pl-4 text-[11px] leading-relaxed text-studio-muted list-disc">
            {#each m.firmware.bundledStatus.highlights as point (point)}
              <li>{point}</li>
            {/each}
          </ul>
        </div>
      {/if}
    {/if}
  </div>
{/if}

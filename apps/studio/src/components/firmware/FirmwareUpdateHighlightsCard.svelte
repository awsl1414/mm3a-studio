<script lang="ts">
import { ArrowUpCircle, ChevronDown, DownloadCloud, Loader2, Sparkles } from '@lucide/svelte';
import { deviceStore, otaStore } from '../../lib/stores';
import {
  firmwareTrackToOtaTarget,
  hasSameTrackFirmwareUpdate,
  isV2FirmwareTrack,
  type OtaTargetProfile,
} from '../../lib/stores/ota.svelte';
import { useViewI18n } from '../../lib/view-active-context';

interface Props {
  controlsDisabled: boolean;
  isMobileFormFactor: boolean;
  selectedTarget: OtaTargetProfile;
  effectiveSourceMode: 'auto' | 'import' | 'build';
  legacyVolumeNote?: string | null;
  onOneClickPrepareSameTrack: (target: OtaTargetProfile) => void;
}

let {
  controlsDisabled,
  isMobileFormFactor,
  selectedTarget,
  effectiveSourceMode,
  legacyVolumeNote = null,
  onOneClickPrepareSameTrack,
}: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let disclosureOpen = $state(false);

let snapshot = $derived(deviceStore.snapshot);
let firmwareUpdate = $derived(snapshot.firmwareUpdate);
let bundledTag = $derived(firmwareUpdate.bundledReleaseTag);
let isUpdateAvailable = $derived(
  !deviceStore.isPreviewMode && hasSameTrackFirmwareUpdate(snapshot),
);
let isUnverifiedInBackground = $derived(
  !deviceStore.isPreviewMode &&
    !isUpdateAvailable &&
    deviceStore.isOnline &&
    isV2FirmwareTrack(snapshot.firmwareTrack) &&
    firmwareUpdate.state === 'unverified_in_background',
);
let currentV2Target = $derived<OtaTargetProfile | null>(
  snapshot.connected && isV2FirmwareTrack(snapshot.firmwareTrack)
    ? firmwareTrackToOtaTarget(snapshot.firmwareTrack)
    : null,
);
let showQuickSwitchAction = $derived(
  Boolean(currentV2Target) &&
    (selectedTarget !== currentV2Target || effectiveSourceMode !== 'auto'),
);
let installedRevLabel = $derived.by(() => {
  const rev = firmwareUpdate.installedBuildRev;
  if (rev === null || rev <= 0) {
    return m.firmware.bundledStatus.earlyBuildLabel;
  }
  return m.firmware.bundledStatus.buildRevShort(rev);
});
let isExpanded = $derived(isUpdateAvailable || isUnverifiedInBackground || disclosureOpen);
</script>

{#if bundledTag}
  <div
    data-testid="firmware-update-highlights-card"
    data-update-available={isUpdateAvailable ? '1' : '0'}
    data-update-state={firmwareUpdate.state}
    class={`rounded-[var(--studio-radius-inner)] border text-xs ${
      isUpdateAvailable
        ? 'border-accent-amber/45 bg-accent-amber/8'
        : isUnverifiedInBackground
          ? 'border-accent-cyan/35 bg-accent-cyan/6'
          : 'border-[var(--studio-card-border-soft)] bg-studio-surface/75'
    }`}
  >
    {#if isUpdateAvailable}
      <div class="space-y-2.5 p-3.5">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2 font-semibold text-studio-ink">
            <ArrowUpCircle class="h-4 w-4 shrink-0 text-accent-amber" aria-hidden="true" />
            <span>{m.firmware.bundledStatus.updateAvailableTitle(bundledTag)}</span>
            <span
              data-testid="firmware-update-diff-pill"
              class="rounded-full border border-accent-amber/40 bg-accent-amber/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-accent-amber whitespace-nowrap"
            >
              {m.firmware.bundledStatus.versionDiffPill(installedRevLabel, bundledTag)}
            </span>
          </div>

          {#if showQuickSwitchAction && currentV2Target}
            <button
              type="button"
              data-testid="firmware-one-click-same-track-btn"
              disabled={controlsDisabled}
              onclick={() => onOneClickPrepareSameTrack(currentV2Target)}
              class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-accent-amber/50 bg-studio-panel px-3.5 text-xs font-medium text-accent-amber hover:bg-accent-amber/12 ${
                isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
              }`}
            >
              {#if otaStore.isPreparingOfficial}
                <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
              {:else}
                <DownloadCloud class="h-3.5 w-3.5" aria-hidden="true" />
              {/if}
              <span>
                {m.firmware.bundledStatus.switchAndPrepareButton(currentV2Target, bundledTag)}
              </span>
            </button>
          {/if}
        </div>

        {#if legacyVolumeNote}
          <p
            data-testid="firmware-legacy-v2-upgrade-banner"
            class="text-[11px] leading-relaxed text-studio-ink"
          >
            {legacyVolumeNote}
          </p>
        {/if}

        <ul
          data-testid="firmware-whats-new-list"
          class="space-y-1 pl-4 text-[11px] leading-relaxed text-studio-muted list-disc"
        >
          {#each m.firmware.bundledStatus.highlights as point (point)}
            <li>{point}</li>
          {/each}
        </ul>
      </div>
    {:else if isUnverifiedInBackground}
      <div class="space-y-2.5 p-3.5">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2 font-semibold text-studio-ink">
            <Sparkles class="h-4 w-4 shrink-0 text-accent-cyan" aria-hidden="true" />
            <span>{m.firmware.bundledStatus.unverifiedTitle(bundledTag)}</span>
          </div>

          {#if showQuickSwitchAction && currentV2Target}
            <button
              type="button"
              data-testid="firmware-unverified-build-btn"
              disabled={controlsDisabled}
              onclick={() => onOneClickPrepareSameTrack(currentV2Target)}
              class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/40 bg-studio-panel px-3.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
                isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
              }`}
            >
              {#if otaStore.isPreparingOfficial}
                <Loader2 class="h-3.5 w-3.5 animate-spin text-accent-cyan" aria-hidden="true" />
              {:else}
                <DownloadCloud class="h-3.5 w-3.5 text-accent-cyan" aria-hidden="true" />
              {/if}
              <span>
                {m.firmware.bundledStatus.switchAndPrepareButton(currentV2Target, bundledTag)}
              </span>
            </button>
          {/if}
        </div>

        <p
          data-testid="firmware-unverified-background-hint"
          class="text-[11px] leading-relaxed text-studio-muted"
        >
          {m.firmware.bundledStatus.unverifiedHint}
        </p>

        <ul
          data-testid="firmware-whats-new-list"
          class="space-y-1 pl-4 text-[11px] leading-relaxed text-studio-muted list-disc"
        >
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

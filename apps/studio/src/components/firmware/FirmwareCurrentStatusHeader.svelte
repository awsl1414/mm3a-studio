<script lang="ts">
import { Cpu, ShieldAlert } from '@lucide/svelte';
import { deviceStore } from '../../lib/stores';
import {
  hasSameTrackFirmwareUpdate,
  isLegacyV2VolumeDevice,
  isV2FirmwareTrack,
} from '../../lib/stores/ota.svelte';
import { useViewI18n } from '../../lib/view-active-context';

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let snapshot = $derived(deviceStore.snapshot);
let firmwareUpdate = $derived(snapshot.firmwareUpdate);
let bundledTag = $derived(firmwareUpdate.bundledReleaseTag);
let trackCopy = $derived(m.common.firmwareTracks[snapshot.firmwareTrack]);
let isV2Online = $derived(deviceStore.isOnline && isV2FirmwareTrack(snapshot.firmwareTrack));
let isLegacyV2Volume = $derived(isLegacyV2VolumeDevice(snapshot));
let hasSameTrackUpdate = $derived(
  isLegacyV2Volume || (!deviceStore.isPreviewMode && hasSameTrackFirmwareUpdate(snapshot)),
);
let isUpToDate = $derived(
  isV2Online && !hasSameTrackUpdate && firmwareUpdate.state === 'up_to_date',
);
let isUnverifiedInBackground = $derived(
  isV2Online && !hasSameTrackUpdate && firmwareUpdate.state === 'unverified_in_background',
);

let displayedFirmwareVersion = $derived(
  snapshot.connected && snapshot.firmwareVersion
    ? snapshot.firmwareVersion
    : m.common.connection.disconnected,
);

let installedRevLabel = $derived.by(() => {
  const rev = firmwareUpdate.installedBuildRev;
  if (rev === null || rev <= 0) {
    return m.firmware.bundledStatus.earlyBuildLabel;
  }
  return m.firmware.bundledStatus.buildRevShort(rev);
});
</script>

<div class="flex flex-wrap items-center justify-between gap-3">
  <div class="flex min-w-0 items-center gap-3">
    <div
      class="flex h-10 w-10 shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
    >
      <Cpu class="h-4.5 w-4.5" />
    </div>
    <div class="min-w-0">
      <div class="flex flex-wrap items-center gap-2">
        <span class="text-xs text-studio-muted">{m.firmware.currentVersionLabel}</span>
        {#if deviceStore.isOnline}
          <span class="font-mono text-[11px] text-studio-subtle">
            {m.firmware.versionLine(displayedFirmwareVersion)}
          </span>
        {/if}
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <h2 class="text-sm font-bold text-studio-ink">
          {deviceStore.isOnline ? trackCopy.label : m.common.firmwareBadge.offlineLabel}
        </h2>

        {#if hasSameTrackUpdate}
          <span
            data-testid="firmware-current-update-badge"
            class="rounded-full border border-accent-amber/45 bg-accent-amber/15 px-2 py-0.5 text-[10px] font-semibold text-accent-amber whitespace-nowrap"
          >
            {m.firmware.upgradeHint.updateAvailableBadge}
          </span>
        {:else if isUpToDate}
          <span
            data-testid="firmware-current-uptodate-badge"
            class="rounded-full border border-accent-emerald/45 bg-accent-emerald/15 px-2 py-0.5 text-[10px] font-semibold text-accent-emerald whitespace-nowrap"
          >
            {m.firmware.bundledStatus.upToDateBadge}
          </span>
        {:else if isUnverifiedInBackground}
          <span
            data-testid="firmware-current-unverified-badge"
            class="rounded-full border border-accent-cyan/35 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan whitespace-nowrap"
          >
            {m.firmware.bundledStatus.unverifiedBadge}
          </span>
        {/if}
      </div>

      {#if isV2Online && bundledTag}
        {#if hasSameTrackUpdate}
          <p
            data-testid="firmware-version-comparison"
            class="mt-0.5 text-[11px] font-medium text-accent-amber"
          >
            {m.firmware.bundledStatus.comparisonLine(
              trackCopy.shortLabel,
              installedRevLabel,
              trackCopy.shortLabel,
              bundledTag,
            )}
          </p>
        {:else if isUpToDate}
          <p
            data-testid="firmware-version-uptodate-line"
            class="mt-0.5 text-[11px] text-studio-muted"
          >
            {m.firmware.bundledStatus.upToDateLine(trackCopy.shortLabel, bundledTag)}
          </p>
        {/if}
      {/if}
    </div>
  </div>

  <div class="flex w-full flex-wrap items-center justify-end gap-2 sm:w-auto">
    {#if bundledTag}
      <span
        data-testid="firmware-bundled-version-badge"
        class="inline-flex items-center rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1 font-mono text-[11px] font-medium text-studio-muted whitespace-nowrap"
      >
        {m.firmware.bundledStatus.bundledBadge(bundledTag)}
      </span>
    {/if}

    <div
      data-testid="firmware-ble-only-pill"
      class="inline-flex w-full items-center gap-1.5 rounded-full border border-studio-border-soft bg-studio-surface px-2.5 py-1 text-[11px] text-studio-muted sm:w-auto"
    >
      <ShieldAlert class="h-3.5 w-3.5 shrink-0 text-accent-amber" aria-hidden="true" />
      <span class="min-w-0 leading-snug">{m.firmware.bleOnlyWarningBanner}</span>
    </div>
  </div>
</div>

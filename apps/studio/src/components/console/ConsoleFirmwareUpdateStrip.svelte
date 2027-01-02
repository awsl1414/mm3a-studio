<script lang="ts">
import { ArrowRight, ArrowUpCircle, X } from '@lucide/svelte';
import { deviceStore, otaStore } from '../../lib/stores';
import { hasSameTrackFirmwareUpdate } from '../../lib/stores/ota.svelte';
import { useViewI18n } from '../../lib/view-active-context';

let dismissed = $state(false);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let firmwareUpdate = $derived(deviceStore.snapshot.firmwareUpdate);
let trackLabel = $derived(m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack].shortLabel);
let visible = $derived(
  !dismissed &&
    !deviceStore.isPreviewMode &&
    !otaStore.isOtaLocked &&
    hasSameTrackFirmwareUpdate(deviceStore.snapshot) &&
    Boolean(firmwareUpdate.bundledReleaseTag),
);

function handleOpenFirmware(): void {
  if (otaStore.isOtaLocked) return;
  deviceStore.navigateSection('firmware');
}
</script>

{#if visible}
  <div
    data-testid="console-firmware-update-strip"
    role="status"
    class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-accent-amber/35 bg-accent-amber/8 px-3.5 py-2 text-xs text-studio-ink"
  >
    <div class="flex min-w-0 flex-1 items-center gap-2">
      <ArrowUpCircle class="h-3.5 w-3.5 shrink-0 text-accent-amber" aria-hidden="true" />
      <span class="min-w-0 truncate leading-snug">
        {m.console.firmwareUpdateStrip.summary(trackLabel, firmwareUpdate.bundledReleaseTag)}
      </span>
    </div>

    <div class="flex shrink-0 items-center gap-1.5">
      <button
        type="button"
        data-testid="console-firmware-update-cta"
        onclick={handleOpenFirmware}
        class="studio-btn-glass studio-focus-ring inline-flex cursor-pointer items-center gap-1 rounded-full border border-accent-amber/45 bg-accent-amber/14 px-2.5 py-1 text-[11px] font-semibold text-accent-amber hover:bg-accent-amber/22"
      >
        <span>{m.console.firmwareUpdateStrip.actionButton}</span>
        <ArrowRight class="h-3 w-3" aria-hidden="true" />
      </button>
      <button
        type="button"
        data-testid="console-firmware-update-dismiss"
        aria-label={m.console.firmwareUpdateStrip.dismissAriaLabel}
        onclick={() => (dismissed = true)}
        class="studio-focus-ring inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-studio-muted transition-colors hover:bg-studio-elevated hover:text-studio-ink"
      >
        <X class="h-3.5 w-3.5" aria-hidden="true" />
      </button>
    </div>
  </div>
{/if}

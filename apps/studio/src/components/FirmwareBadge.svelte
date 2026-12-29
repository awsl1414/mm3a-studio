<script lang="ts">
import { Lock, ShieldCheck, Sparkles } from '@lucide/svelte';
import { FIRMWARE_TRACKS } from '../lib/constants';
import { deviceStore, i18nStore } from '../lib/stores';

interface Props {
  compact?: boolean;
}

let { compact = false }: Props = $props();

let m = $derived(i18nStore.m);
let isStock = $derived(deviceStore.flashWearOnPreGain);
let trackCopy = $derived(m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack]);

function cyclePreviewTrack(): void {
  if (!deviceStore.isPreviewMode) return;
  const idx = FIRMWARE_TRACKS.indexOf(deviceStore.snapshot.firmwareTrack);
  const next = FIRMWARE_TRACKS[(idx + 1) % FIRMWARE_TRACKS.length];
  void deviceStore.switchFirmwareTrackPreview(next);
}
</script>

{#if compact}
  {#if deviceStore.isPreviewMode}
    <button
      type="button"
      onclick={cyclePreviewTrack}
      title={m.common.firmwareBadge.compactPreviewTooltip}
      class={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors ${
        !isStock
          ? 'border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan hover:bg-accent-cyan/15'
          : 'border-accent-amber/40 bg-accent-amber/10 text-accent-amber hover:bg-accent-amber/15'
      }`}
    >
      {#if !isStock}
        <Sparkles class="h-3 w-3 shrink-0" />
      {:else}
        <Lock class="h-3 w-3 shrink-0" />
      {/if}
      <span>{trackCopy.shortLabel}</span>
    </button>
  {:else}
    <span
      class={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium ${
        !isStock
          ? 'border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan'
          : 'border-accent-amber/40 bg-accent-amber/10 text-accent-amber'
      }`}
    >
      {#if !isStock}
        <Sparkles class="h-3 w-3 shrink-0" />
      {:else}
        <Lock class="h-3 w-3 shrink-0" />
      {/if}
      <span>{trackCopy.shortLabel}</span>
    </span>
  {/if}
{:else}
  <div
    class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-studio-border bg-studio-panel/90 px-3 py-2"
  >
    <div class="flex items-center gap-2.5 min-w-0">
      <div
        class={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border ${
          !isStock
            ? 'border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan'
            : 'border-accent-amber/40 bg-accent-amber/10 text-accent-amber'
        }`}
      >
        {#if !isStock}
          <ShieldCheck class="h-4 w-4" />
        {:else}
          <Lock class="h-4 w-4" />
        {/if}
      </div>
      <div class="min-w-0">
        <div class="flex items-center gap-1.5 text-xs font-semibold text-studio-ink truncate">
          <span>{trackCopy.label}</span>
        </div>
        <p class="text-[11px] text-studio-muted truncate">
          {m.common.firmwareBadge.hardwareSummary(
            deviceStore.snapshot.diagnostics.btChip,
            deviceStore.snapshot.diagnostics.ampRightMasterAddr,
            deviceStore.snapshot.diagnostics.ampLeftSlaveAddr,
          )}
        </p>
      </div>
    </div>

    {#if deviceStore.isPreviewMode}
      <div
        class="inline-flex rounded-lg border border-studio-border bg-studio-bg p-0.5 text-[11px]"
        role="group"
        aria-label={m.common.firmwareBadge.previewGroupAriaLabel}
      >
        {#each FIRMWARE_TRACKS as track (track)}
          <button
            type="button"
            onclick={() => void deviceStore.switchFirmwareTrackPreview(track)}
            class={`rounded-md px-2 py-1 font-medium transition-colors ${
              deviceStore.snapshot.firmwareTrack === track
                ? track === 'Stock125'
                  ? 'bg-accent-amber/20 text-accent-amber'
                  : 'bg-accent-cyan/20 text-accent-cyan'
                : 'text-studio-muted hover:text-studio-ink'
            }`}
          >
            {m.common.firmwareTracks[track].shortLabel}
          </button>
        {/each}
      </div>
    {/if}
  </div>
{/if}

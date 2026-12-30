<script lang="ts">
import { Lock, ShieldCheck, Sparkles, WifiOff } from '@lucide/svelte';
import { FIRMWARE_TRACKS } from '../lib/constants';
import { deviceStore, i18nStore } from '../lib/stores';
import { LiquidGlassSegment } from './ui';

const previewTrackItems = FIRMWARE_TRACKS.map((track) => ({ id: track }));

interface Props {
  compact?: boolean;
}

let { compact = false }: Props = $props();

let m = $derived(i18nStore.m);
let isOnline = $derived(deviceStore.isOnline);
let isStock = $derived(deviceStore.showStockFlashGuard);
let trackCopy = $derived(m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack]);
let displayedVersion = $derived(deviceStore.snapshot.firmwareVersion || trackCopy.shortLabel);
let transportLabel = $derived.by(() => {
  if (deviceStore.isPreviewMode) return m.common.connection.transports.preview;
  switch (deviceStore.snapshot.transportMode) {
    case 'usb_hid':
      return m.common.connection.transports.usb;
    case 'ble_gatt':
      return m.common.connection.transports.ble;
    case 'usb_and_ble':
      return m.common.connection.transports.usbAndBle;
    default:
      return isOnline
        ? m.common.inputs[deviceStore.snapshot.inputSource].label
        : m.common.connection.transports.offline;
  }
});

function cyclePreviewTrack(): void {
  if (!deviceStore.isPreviewMode) return;
  const idx = FIRMWARE_TRACKS.indexOf(deviceStore.snapshot.firmwareTrack);
  const next = FIRMWARE_TRACKS[(idx + 1) % FIRMWARE_TRACKS.length];
  void deviceStore.switchFirmwareTrackPreview(next);
}
</script>

{#if compact}
  {#if !isOnline && !deviceStore.isPreviewMode}
    <span
      class="studio-glass-pill inline-flex items-center gap-1.5 rounded-full border border-studio-border bg-studio-bg px-2.5 py-1 text-[11px] font-medium text-studio-muted"
    >
      <WifiOff class="h-3 w-3 shrink-0" />
      <span>{m.common.firmwareBadge.offlineShort}</span>
    </span>
  {:else if deviceStore.isPreviewMode}
    <button
      type="button"
      onclick={cyclePreviewTrack}
      title={m.common.firmwareBadge.compactPreviewTooltip}
      class={`studio-glass-pill inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors ${
        !isOnline
          ? 'border-studio-border bg-studio-bg text-studio-muted'
          : !isStock
            ? 'border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan hover:bg-accent-cyan/15'
            : 'border-accent-amber/40 bg-accent-amber/10 text-accent-amber hover:bg-accent-amber/15'
      }`}
    >
      {#if !isOnline}
        <WifiOff class="h-3 w-3 shrink-0" />
      {:else if !isStock}
        <Sparkles class="h-3 w-3 shrink-0" />
      {:else}
        <Lock class="h-3 w-3 shrink-0" />
      {/if}
      <span>{isOnline ? trackCopy.shortLabel : m.common.firmwareBadge.offlineShort}</span>
    </button>
  {:else}
    <span
      class={`studio-glass-pill inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium ${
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
    class="studio-glass-pill flex flex-wrap items-center justify-between gap-2 rounded-xl border border-studio-border bg-studio-panel/90 px-3 py-1.5"
  >
    <div class="flex min-w-0 items-center gap-2">
      <div
        class={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border ${
          !isOnline
            ? 'border-studio-border bg-studio-bg text-studio-muted'
            : !isStock
              ? 'border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan'
              : 'border-accent-amber/40 bg-accent-amber/10 text-accent-amber'
        }`}
      >
        {#if !isOnline}
          <WifiOff class="h-4 w-4" />
        {:else if !isStock}
          <ShieldCheck class="h-4 w-4" />
        {:else}
          <Lock class="h-4 w-4" />
        {/if}
      </div>
      <div class="min-w-0">
        <div class="flex items-center gap-1.5 truncate text-xs font-semibold text-studio-ink">
          <span class="truncate">
            {isOnline ? trackCopy.label : m.common.firmwareBadge.offlineLabel}
          </span>
        </div>
        <p class="truncate text-[11px] text-studio-muted">
          {isOnline
            ? m.common.firmwareBadge.hardwareSummary(
                deviceStore.snapshot.deviceName,
                displayedVersion,
                transportLabel,
              )
            : m.common.firmwareBadge.offlineSummary}
        </p>
      </div>
    </div>

    {#if deviceStore.isPreviewMode}
      <LiquidGlassSegment
        items={previewTrackItems}
        value={deviceStore.snapshot.firmwareTrack}
        layout="fit"
        role="radiogroup"
        ariaLabel={m.common.firmwareBadge.previewGroupAriaLabel}
        slotName="firmware-preview-tracks"
        accent={deviceStore.snapshot.firmwareTrack === 'Stock125' ? 'amber' : 'cyan'}
        trackClass="shrink-0 rounded-lg p-0.5 text-[11px]"
        itemClass="flex items-center justify-center rounded-md px-2 py-1 font-medium"
        onChange={(track) => void deviceStore.switchFirmwareTrackPreview(track)}
      >
        {#snippet item({ item: entry, active })}
          <span
            class={active
              ? entry.id === 'Stock125'
                ? 'text-accent-amber'
                : 'text-accent-cyan'
              : 'text-studio-muted'}
          >
            {m.common.firmwareTracks[entry.id].shortLabel}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    {/if}
  </div>
{/if}

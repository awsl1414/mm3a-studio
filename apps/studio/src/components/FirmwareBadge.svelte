<script lang="ts">
import { ChevronRight, Lock, ShieldCheck, WifiOff } from '@lucide/svelte';
import { FIRMWARE_TRACKS } from '../lib/constants';
import { deviceStore, i18nStore } from '../lib/stores';
import { LiquidGlassSegment } from './ui';

const previewTrackItems = FIRMWARE_TRACKS.map((track) => ({ id: track }));

let m = $derived(i18nStore.m);
let isOnline = $derived(deviceStore.isOnline);
let isStock = $derived(deviceStore.showStockFlashGuard);
let isFirmwareSection = $derived(deviceStore.activeSection === 'firmware');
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

let statusTone = $derived<'offline' | 'stock' | 'custom'>(
  !isOnline ? 'offline' : isStock ? 'stock' : 'custom',
);
let pillLabel = $derived(isOnline ? trackCopy.label : m.common.firmwareBadge.offlineLabel);
let hardwareDetails = $derived(
  isOnline
    ? m.common.firmwareBadge.hardwareSummary(
        deviceStore.snapshot.deviceName,
        displayedVersion,
        transportLabel,
      )
    : m.common.firmwareBadge.offlineSummary,
);
let pillTooltip = $derived(
  isFirmwareSection ? hardwareDetails : m.common.firmwareBadge.openFirmwareTooltip(hardwareDetails),
);

function openFirmwareSection(): void {
  if (deviceStore.activeSection === 'firmware') return;
  deviceStore.activeSection = 'firmware';
}
</script>

<div class="flex max-w-full flex-wrap items-center gap-2 md:flex-nowrap">
  <button
    type="button"
    data-testid="topbar-firmware-pill"
    data-tone={statusTone}
    data-current={isFirmwareSection ? '1' : '0'}
    aria-current={isFirmwareSection ? 'page' : undefined}
    aria-label={pillTooltip}
    title={pillTooltip}
    onclick={openFirmwareSection}
    class={[
      'firmware-status-pill studio-glass-pill studio-focus-ring inline-flex h-8 w-[252px] max-w-full shrink-0 items-center justify-between gap-1.5 rounded-full border px-2.5 text-xs font-medium text-studio-ink',
      isFirmwareSection ? 'cursor-default' : 'cursor-pointer',
    ]}
  >
    <span
      class={`firmware-status-icon inline-flex h-3.5 w-3.5 shrink-0 items-center justify-center ${
        statusTone === 'offline'
          ? 'text-studio-muted'
          : statusTone === 'custom'
            ? 'text-accent-cyan'
            : 'text-accent-amber'
      }`}
      aria-hidden="true"
    >
      {#if statusTone === 'offline'}
        <WifiOff class="h-3.5 w-3.5" />
      {:else if statusTone === 'custom'}
        <ShieldCheck class="h-3.5 w-3.5" />
      {:else}
        <Lock class="h-3.5 w-3.5" />
      {/if}
    </span>

    <span
      data-testid="topbar-firmware-label"
      class="min-w-0 flex-1 truncate text-center leading-none"
    >
      {pillLabel}
    </span>

    <span
      data-testid="topbar-firmware-chevron-slot"
      data-hidden={isFirmwareSection ? '1' : '0'}
      aria-hidden="true"
      class={[
        'firmware-status-chevron-slot inline-flex h-[13px] w-[13px] shrink-0 items-center justify-center',
        isFirmwareSection ? 'opacity-0' : 'opacity-100',
      ]}
    >
      <ChevronRight class="firmware-status-chevron h-[13px] w-[13px] text-studio-subtle" />
    </span>
  </button>

  {#if deviceStore.isPreviewMode}
    <LiquidGlassSegment
      items={previewTrackItems}
      value={deviceStore.snapshot.firmwareTrack}
      layout="equal"
      role="radiogroup"
      ariaLabel={m.common.firmwareBadge.previewGroupAriaLabel}
      slotName="firmware-preview-tracks"
      accent={deviceStore.snapshot.firmwareTrack === 'Stock125' ? 'amber' : 'cyan'}
      class="[--lg-seg-thumb-radius:9999px] [--lg-seg-track-padding:0.125rem] [--lg-seg-track-radius:9999px]"
      trackClass="h-8 w-[288px] shrink-0 rounded-full p-0.5 text-[11px]"
      itemClass="flex h-full items-center justify-center rounded-full px-1.5 py-1 font-medium whitespace-nowrap"
      onChange={(track) => {
        if (!deviceStore.hydrated) return;
        void deviceStore.switchFirmwareTrackPreview(track);
      }}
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

<style>
  .firmware-status-pill {
    --pill-base: var(--lg-bg-pill);
    transition-property: background-color, border-color, color, opacity;
    transition-duration: 160ms;
    transition-timing-function: var(--ease-out-strong);
  }

  :global(:root[data-glass='frosted']) .firmware-status-pill {
    --pill-base: color-mix(in oklab, var(--color-studio-bg) 88%, transparent);
  }

  :global(:root[data-glass='off']) .firmware-status-pill {
    --pill-base: var(--color-studio-bg);
  }

  .firmware-status-pill[data-tone='stock'] .firmware-status-icon {
    filter: drop-shadow(0 0 6px color-mix(in oklab, var(--color-accent-amber) 34%, transparent));
  }

  .firmware-status-pill[data-tone='custom'] .firmware-status-icon {
    filter: drop-shadow(0 0 6px color-mix(in oklab, var(--color-accent-cyan) 36%, transparent));
  }

  .firmware-status-chevron-slot {
    transition-property: opacity;
    transition-duration: 160ms;
    transition-timing-function: var(--ease-out-strong);
  }

  .firmware-status-chevron {
    transition-property: color;
    transition-duration: 160ms;
    transition-timing-function: var(--ease-out-strong);
  }

  .firmware-status-pill[data-current='1'] {
    border-color: color-mix(in oklab, var(--color-accent-cyan) 34%, var(--lg-border-edge));
    background-color: color-mix(in oklab, var(--color-accent-cyan) 10%, var(--pill-base));
  }

  .firmware-status-pill[data-current='1'][data-tone='stock'] {
    border-color: color-mix(in oklab, var(--color-accent-amber) 34%, var(--lg-border-edge));
    background-color: color-mix(in oklab, var(--color-accent-amber) 10%, var(--pill-base));
  }

  .firmware-status-pill[data-current='1'][data-tone='offline'] {
    border-color: color-mix(in oklab, var(--color-studio-muted) 32%, var(--lg-border-edge));
    background-color: color-mix(in oklab, var(--color-studio-elevated) 24%, var(--pill-base));
  }

  .firmware-status-pill[data-current='0']:active {
    border-color: color-mix(in oklab, var(--lg-specular-tint) 30%, var(--lg-border-edge));
    background-color: color-mix(in oklab, var(--lg-specular-tint) 16%, var(--pill-base));
  }

  @media (hover: hover) and (pointer: fine) {
    .firmware-status-pill[data-current='0']:hover {
      background-color: color-mix(in oklab, var(--lg-specular-tint) 10%, var(--pill-base));
    }

    .firmware-status-pill[data-current='0']:hover .firmware-status-chevron {
      color: var(--color-studio-ink);
    }
  }
</style>

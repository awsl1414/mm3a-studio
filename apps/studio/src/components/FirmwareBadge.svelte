<script lang="ts">
import {
  ArrowUpCircle,
  ChevronDown,
  Cpu,
  Loader2,
  Lock,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  WifiOff,
} from '@lucide/svelte';
import { Popover } from 'bits-ui';
import { FIRMWARE_TRACKS } from '../lib/constants';
import { deviceStore, otaStore } from '../lib/stores';
import { useViewI18n } from '../lib/view-active-context';
import { KeyValueRow, LiquidGlassSegment } from './ui';

const previewTrackItems = FIRMWARE_TRACKS.map((track) => ({ id: track }));

let popoverOpen = $state(false);
let retrying = $state(false);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let isOnline = $derived(deviceStore.isOnline);
let isConnecting = $derived(!isOnline && (deviceStore.isConnecting || retrying));
let isScanning = $derived(isConnecting && deviceStore.connectionPhase === 'scanning');
let shouldShowRetry = $derived(!isOnline || Boolean(deviceStore.hardwareError));
let isStock = $derived(deviceStore.showStockFlashGuard);
let isFirmwareSection = $derived(deviceStore.activeSection === 'firmware');
let isOtaNavLocked = $derived(otaStore.isOtaActive || otaStore.isPostCommitHolding);
let hasFirmwareUpdate = $derived(
  isOnline &&
    !deviceStore.isPreviewMode &&
    !isOtaNavLocked &&
    deviceStore.snapshot.firmwareUpdate.updateAvailable &&
    Boolean(deviceStore.snapshot.firmwareUpdate.bundledReleaseTag),
);
let linuxUsbDenied = $derived(
  !isOnline && !isConnecting && deviceStore.linuxUsbPermission?.state === 'permission_denied',
);
let trackCopy = $derived(m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack]);
let displayedVersion = $derived(deviceStore.snapshot.firmwareVersion || trackCopy.shortLabel);
let transportLabel = $derived.by(() => {
  if (deviceStore.isPreviewMode) return m.common.connection.transports.preview;
  switch (deviceStore.snapshot.transportMode) {
    case 'usb_hid':
      return m.common.connection.transports.usb;
    case 'ble_gaia':
    case 'ble_gatt':
      return m.common.connection.transports.ble;
    case 'usb_hid+ble_gaia':
    case 'usb_and_ble':
      return m.common.connection.transports.usbAndBle;
    default:
      return isOnline
        ? m.common.inputs[deviceStore.snapshot.inputSource].label
        : m.common.connection.transports.offline;
  }
});

let statusTone = $derived<'offline' | 'connecting' | 'stock' | 'custom' | 'denied'>(
  linuxUsbDenied
    ? 'denied'
    : isOnline
      ? isStock
        ? 'stock'
        : 'custom'
      : isConnecting
        ? 'connecting'
        : 'offline',
);

let pillLabel = $derived.by(() => {
  if (linuxUsbDenied) return m.common.connectionSheet.linuxUsbDenied;
  if (isOnline) return `${trackCopy.shortLabel} · ${transportLabel}`;
  if (isConnecting) {
    return isScanning
      ? m.common.firmwareBadge.scanningLabel
      : m.common.firmwareBadge.connectingLabel;
  }
  return m.common.firmwareBadge.offlineLabel;
});

let offlineGuidance = $derived(
  deviceStore.extendedPlatform.supportsUsbHid
    ? m.common.firmwareBadge.offlineSummary
    : m.common.firmwareBadge.offlineSummaryBleOnly,
);

let discoveryTipText = $derived.by<string | null>(() => {
  const hint = deviceStore.discoveryHint;
  if (hint === 'bluetooth_unauthorized') {
    return m.common.firmwareBadge.bluetoothUnauthorizedHint;
  }
  if (hint === 'usb_hid_timeout_fallback_ble') {
    return m.common.firmwareBadge.usbFallbackBleHint;
  }
  if (hint === 'usb_keepalive_disabled_hint') {
    return m.common.firmwareBadge.usbKeepaliveTip;
  }
  if (
    !isOnline &&
    !isConnecting &&
    !linuxUsbDenied &&
    deviceStore.extendedPlatform.supportsUsbHid
  ) {
    return m.common.firmwareBadge.usbKeepaliveTip;
  }
  return null;
});

let hardwareDetails = $derived(
  isOnline
    ? m.common.firmwareBadge.hardwareSummary(
        deviceStore.snapshot.deviceName,
        displayedVersion,
        transportLabel,
      )
    : isConnecting
      ? m.common.firmwareBadge.connectingSummary
      : offlineGuidance,
);

let pillTooltip = $derived(m.common.firmwareBadge.openFirmwareTooltip(hardwareDetails));

async function handleRetryConnect(): Promise<void> {
  if (retrying || isOtaNavLocked) return;
  retrying = true;
  try {
    await deviceStore.refreshSnapshot();
  } finally {
    retrying = false;
  }
}

function handleOpenFirmware(): void {
  if (isOtaNavLocked) return;
  popoverOpen = false;
  if (deviceStore.activeSection !== 'firmware') {
    deviceStore.navigateSection('firmware');
  }
}

function handleAuthorizeLinuxUsb(): void {
  if (isOtaNavLocked) return;
  popoverOpen = false;
  if (deviceStore.linuxUsbPermission?.pkexecAvailable) {
    void deviceStore.installLinuxUdevRules();
  } else {
    deviceStore.navigateSection('settings');
  }
}
</script>

<div class="flex max-w-full flex-wrap items-center gap-2 md:flex-nowrap">
  <Popover.Root bind:open={popoverOpen}>
    <Popover.Trigger
      type="button"
      data-testid="topbar-firmware-pill"
      data-tone={statusTone}
      data-current={isFirmwareSection ? '1' : '0'}
      data-open={popoverOpen ? '1' : '0'}
      aria-label={pillTooltip}
      title={pillTooltip}
      class="firmware-status-pill studio-glass-pill studio-focus-ring inline-flex h-8 w-[212px] max-w-full shrink-0 cursor-pointer items-center justify-between gap-1.5 rounded-full border px-2.5 text-xs font-medium text-studio-ink"
    >
      <span
        class={`firmware-status-icon inline-flex h-3.5 w-3.5 shrink-0 items-center justify-center ${
          statusTone === 'denied'
            ? 'text-accent-amber'
            : statusTone === 'connecting'
              ? 'text-accent-cyan'
              : statusTone === 'offline'
                ? 'text-studio-muted'
                : statusTone === 'custom'
                  ? 'text-accent-emerald'
                  : 'text-accent-amber'
        }`}
        aria-hidden="true"
      >
        {#if statusTone === 'denied'}
          <ShieldAlert class="h-3.5 w-3.5" />
        {:else if statusTone === 'connecting'}
          <Loader2 data-testid="topbar-firmware-spinner" class="h-3.5 w-3.5 animate-spin" />
        {:else if statusTone === 'offline'}
          <WifiOff class="h-3.5 w-3.5" />
        {:else if statusTone === 'custom'}
          <ShieldCheck class="h-3.5 w-3.5" />
        {:else}
          <Lock class="h-3.5 w-3.5" />
        {/if}
      </span>

      <span
        data-testid="topbar-firmware-label"
        class="inline-flex min-w-0 flex-1 items-center justify-center gap-1.5 leading-snug"
      >
        <span class="truncate">{pillLabel}</span>
        {#if hasFirmwareUpdate}
          <span
            data-testid="topbar-firmware-update-dot"
            aria-label={m.common.firmwareBadge.navUpdateDotAriaLabel}
            class="h-1.5 w-1.5 shrink-0 rounded-full bg-accent-amber"
          ></span>
        {/if}
      </span>

      <span
        data-testid="topbar-firmware-chevron-slot"
        data-hidden={isFirmwareSection ? '1' : '0'}
        aria-hidden="true"
        class="firmware-status-chevron-slot inline-flex h-[13px] w-[13px] shrink-0 items-center justify-center"
      >
        <ChevronDown
          class={`firmware-status-chevron h-[13px] w-[13px] text-studio-subtle transition-transform duration-150 ${
            popoverOpen ? 'rotate-180 text-studio-ink' : ''
          }`}
        />
      </span>
    </Popover.Trigger>

    <Popover.Portal>
      <Popover.Content
        side="bottom"
        align="end"
        sideOffset={10}
        strategy="fixed"
        collisionPadding={12}
        data-testid="connection-detail-popover"
        class="studio-surface-glass studio-glass-floating z-50 w-[320px] max-w-[calc(100vw-1.5rem)] space-y-3 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel/96 p-3.5 text-xs text-studio-ink shadow-2xl outline-none"
      >
        <div class="space-y-1">
          <div class="flex items-center justify-between gap-2">
            <p class="min-w-0 truncate text-xs font-semibold text-studio-ink">
              {isOnline ? deviceStore.snapshot.deviceName : 'MOONDROP MM3A'}
            </p>
            <span
              class={`inline-flex shrink-0 items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-semibold ${
                statusTone === 'denied'
                  ? 'border-accent-amber/45 bg-accent-amber/12 text-accent-amber'
                  : isOnline
                    ? 'border-accent-emerald/45 bg-accent-emerald/12 text-accent-emerald'
                    : isConnecting
                      ? 'border-accent-cyan/45 bg-accent-cyan/12 text-accent-cyan'
                      : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-muted'
              }`}
            >
              <span
                class={`h-1.5 w-1.5 rounded-full ${
                  statusTone === 'denied'
                    ? 'bg-accent-amber'
                    : isOnline
                      ? 'bg-accent-emerald'
                      : isConnecting
                        ? 'animate-pulse bg-accent-cyan'
                        : 'bg-studio-subtle'
                }`}
              ></span>
              <span>
                {linuxUsbDenied
                  ? m.common.connectionSheet.linuxUsbDenied
                  : isOnline
                    ? m.common.connection.connected
                    : isConnecting
                      ? isScanning
                        ? m.common.connection.scanning
                        : m.common.connection.connecting
                      : m.common.connection.disconnected}
              </span>
            </span>
          </div>
          <p class="text-[11px] leading-snug text-studio-muted">
            {isOnline
              ? trackCopy.summary
              : isConnecting
                ? m.common.firmwareBadge.connectingSummary
                : offlineGuidance}
          </p>
        </div>

        {#if discoveryTipText}
          <p
            data-testid="connection-popover-discovery-tip"
            class="rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/70 px-2.5 py-2 text-[11px] leading-relaxed text-studio-muted"
          >
            {discoveryTipText}
          </p>
        {/if}

        <div class="space-y-1.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/80 px-3 py-2">
          <KeyValueRow
            label={m.common.connectionSheet.transport}
            value={isOnline
              ? transportLabel
              : isConnecting
                ? isScanning
                  ? m.common.connection.scanning
                  : m.common.connection.connecting
                : m.common.connection.disconnected}
            mono={false}
          />
          <KeyValueRow
            label={m.common.connectionSheet.firmware}
            value={isOnline ? `${trackCopy.shortLabel} (${displayedVersion})` : '--'}
          />
          {#if isOnline}
            <KeyValueRow
              label={m.common.connectionSheet.input}
              value={m.common.inputs[deviceStore.snapshot.inputSource].label}
              mono={false}
            />
          {/if}
        </div>

        {#if hasFirmwareUpdate}
          <button
            type="button"
            data-testid="connection-popover-firmware-update-action"
            disabled={isOtaNavLocked}
            onclick={handleOpenFirmware}
            class="studio-focus-ring flex w-full cursor-pointer items-center gap-2 rounded-[var(--studio-radius-inner)] border border-accent-amber/40 bg-accent-amber/10 px-3 py-2 text-left text-[11px] font-medium text-accent-amber transition-colors hover:bg-accent-amber/18"
          >
            <ArrowUpCircle class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            <span class="min-w-0 flex-1 truncate">
              {m.common.firmwareBadge.updateAvailableAction(
                deviceStore.snapshot.firmwareUpdate.bundledReleaseTag,
              )}
            </span>
          </button>
        {/if}

        <div class="flex flex-wrap items-center gap-2">
          {#if linuxUsbDenied}
            <button
              type="button"
              data-testid="connection-popover-linux-auth-btn"
              disabled={isOtaNavLocked}
              onclick={handleAuthorizeLinuxUsb}
              class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex flex-1 items-center justify-center gap-1.5 rounded-full bg-accent-amber px-3 py-1.5 text-xs font-semibold text-studio-on-accent"
            >
              <ShieldCheck class="h-3.5 w-3.5" />
              <span>{m.common.connectionSheet.authorizeUsb}</span>
            </button>
          {/if}

          <button
            type="button"
            data-testid="connection-popover-retry-btn"
            disabled={retrying || isOtaNavLocked}
            onclick={() => void handleRetryConnect()}
            class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex flex-1 items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
          >
            {#if retrying}
              <Loader2 class="h-3.5 w-3.5 animate-spin text-accent-cyan" />
            {:else}
              <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" />
            {/if}
            <span>
              {shouldShowRetry ? m.common.connectionSheet.retry : m.common.connectionSheet.refresh}
            </span>
          </button>

          <button
            type="button"
            data-testid="connection-popover-firmware-btn"
            disabled={isFirmwareSection || isOtaNavLocked}
            onclick={handleOpenFirmware}
            class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex flex-1 items-center justify-center gap-1.5 rounded-full border border-accent-cyan/40 bg-accent-cyan/10 px-3 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
          >
            <Cpu class="h-3.5 w-3.5" />
            <span>{m.common.connectionSheet.goToFirmware}</span>
          </button>
        </div>
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>

  {#if deviceStore.isPreviewMode}
    <LiquidGlassSegment
      items={previewTrackItems}
      value={deviceStore.snapshot.firmwareTrack}
      layout="equal"
      role="radiogroup"
      ariaLabel={m.common.firmwareBadge.previewGroupAriaLabel}
      slotName="firmware-preview-tracks"
      accent={deviceStore.snapshot.firmwareTrack === 'Stock125' ? 'amber' : 'cyan'}
      disabled={isOtaNavLocked}
      class="[--lg-seg-thumb-radius:9999px] [--lg-seg-track-padding:0.125rem] [--lg-seg-track-radius:9999px]"
      trackClass="h-8 w-[288px] shrink-0 rounded-full p-0.5 text-[11px]"
      itemClass="flex h-full items-center justify-center rounded-full px-1.5 py-1 font-medium whitespace-nowrap"
      onChange={(track) => {
        if (isOtaNavLocked || !deviceStore.hydrated) return;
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
  :global(.firmware-status-pill) {
    --pill-base: var(--lg-bg-pill);
    transition-property: background-color, border-color, color, opacity;
    transition-duration: 160ms;
    transition-timing-function: var(--ease-out-strong);
  }

  :global(:root[data-glass='frosted'] .firmware-status-pill) {
    --pill-base: color-mix(in oklab, var(--color-studio-bg) 88%, transparent);
  }

  :global(:root[data-glass='off'] .firmware-status-pill) {
    --pill-base: var(--color-studio-bg);
  }

  :global(.firmware-status-pill .firmware-status-chevron) {
    transition-property: color, transform;
    transition-duration: 160ms;
    transition-timing-function: var(--ease-out-strong);
  }

  :global(.firmware-status-pill[data-open='1']) {
    border-color: color-mix(in oklab, var(--color-accent-cyan) 36%, var(--lg-border-edge));
    background-color: color-mix(in oklab, var(--color-accent-cyan) 10%, var(--pill-base));
  }

  :global(.firmware-status-pill[data-open='1'][data-tone='stock']),
  :global(.firmware-status-pill[data-open='1'][data-tone='denied']) {
    border-color: color-mix(in oklab, var(--color-accent-amber) 36%, var(--lg-border-edge));
    background-color: color-mix(in oklab, var(--color-accent-amber) 10%, var(--pill-base));
  }

  :global(.firmware-status-pill:active) {
    border-color: color-mix(in oklab, var(--lg-specular-tint) 30%, var(--lg-border-edge));
    background-color: color-mix(in oklab, var(--lg-specular-tint) 16%, var(--pill-base));
  }

  @media (hover: hover) and (pointer: fine) {
    :global(.firmware-status-pill:hover) {
      background-color: color-mix(in oklab, var(--lg-specular-tint) 10%, var(--pill-base));
    }

    :global(.firmware-status-pill:hover .firmware-status-chevron) {
      color: var(--color-studio-ink);
    }
  }
</style>

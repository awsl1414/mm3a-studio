<script lang="ts">
import { CheckCircle2, Clock, Loader2, Power, XCircle } from '@lucide/svelte';
import { formatOtaCompletedBanner } from '../../lib/i18n/ota-formatter';
import { deviceStore, otaStore } from '../../lib/stores';
import { isV2FirmwareTrack } from '../../lib/stores/ota.svelte';
import { useViewI18n } from '../../lib/view-active-context';
import { StatusBanner } from '../ui';

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let completedBannerMessage = $derived(formatOtaCompletedBanner(otaStore.sourceTrack, m));
let isReconnected = $derived(otaStore.postOtaReconnectState === 'reconnected');
let isReconnecting = $derived(otaStore.postOtaReconnectState === 'reconnecting');
let isFromStock125 = $derived(otaStore.sourceTrack === 'Stock125');
let isFromV2 = $derived(otaStore.sourceTrack !== null && isV2FirmwareTrack(otaStore.sourceTrack));

let liveTransportLabel = $derived.by(() => {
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
      return deviceStore.snapshot.connected
        ? m.common.inputs[deviceStore.snapshot.inputSource].label
        : m.common.connection.transports.offline;
  }
});

let liveOnlineStatusLabel = $derived.by(() => {
  const trackLabel = m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack].shortLabel;
  return `${trackLabel} · ${liveTransportLabel}`;
});

let waitingIndicatorLabel = $derived(
  isReconnecting
    ? m.firmware.progress.reconnectingIndicator
    : m.firmware.progress.waitingRebootIndicator,
);
</script>

<div
  data-testid="firmware-ota-progress-card"
  class="mt-4 space-y-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface p-3.5"
>
  <div class="flex flex-wrap items-center justify-between gap-2 text-xs">
    <span class="font-semibold text-studio-ink">{m.firmware.progress.title}</span>
    <span class="font-mono text-accent-cyan tabular-nums">
      {m.firmware.progress.blocksLabel(
        otaStore.otaProgress.blocksSent,
        otaStore.otaProgress.totalBlocks,
        otaStore.progressPercent,
      )}
    </span>
  </div>

  <div class="h-2.5 w-full overflow-hidden rounded-full bg-studio-elevated">
    <div
      class={`h-full rounded-full transition-[width,background-color] duration-200 ${
        otaStore.otaProgress.phase === 'failed'
          ? 'bg-accent-rose'
          : otaStore.otaProgress.phase === 'completed'
            ? 'bg-accent-emerald'
            : 'bg-accent-amber'
      }`}
      style={`width: ${otaStore.progressPercent}%;`}
    ></div>
  </div>

  {#if otaStore.otaProgress.phase === 'handshaking'}
    <StatusBanner variant="info" compact>
      {#snippet icon()}
        <Loader2 class="h-4 w-4 animate-spin text-accent-cyan" />
      {/snippet}
      <span class="text-accent-cyan">{m.firmware.progress.handshakingBanner}</span>
    </StatusBanner>
  {:else if otaStore.otaProgress.phase === 'streaming'}
    <StatusBanner variant="warning" compact>
      {#snippet icon()}
        <Loader2 class="h-4 w-4 animate-spin text-accent-amber" />
      {/snippet}
      <span class="text-accent-amber tabular-nums">
        {m.firmware.progress.streamingBanner(
          otaStore.otaProgress.blocksSent,
          otaStore.otaProgress.totalBlocks,
          otaStore.progressPercent,
        )}
      </span>
    </StatusBanner>
  {:else if otaStore.isPostCommitHolding}
    <StatusBanner
      variant="danger"
      compact
      title={m.firmware.progress.holdTitle(otaStore.holdRemainingSec)}
    >
      {#snippet icon()}
        <Clock class="mt-0.5 h-4 w-4 animate-pulse text-accent-rose" />
      {/snippet}
      <p class="text-studio-ink">{m.firmware.progress.holdWarning}</p>
      <p class="mt-1 text-[11px] text-studio-muted">{m.firmware.step2.postFlashRecoveryBody}</p>
    </StatusBanner>
  {:else if otaStore.otaProgress.phase === 'completed'}
    <div
      data-testid="firmware-ota-completed-banner"
      data-reconnect-state={otaStore.postOtaReconnectState}
      role="status"
      class={`rounded-[var(--studio-radius-control)] border px-4 py-3.5 text-xs leading-relaxed ${
        isReconnected
          ? 'border-accent-emerald/55 bg-accent-emerald/14 text-studio-ink ring-1 ring-accent-emerald/25'
          : isFromStock125
            ? 'border-accent-amber/60 bg-accent-amber/12 text-studio-ink ring-1 ring-accent-amber/25'
            : 'border-accent-emerald/50 bg-accent-emerald/12 text-studio-ink'
      }`}
    >
      <div class="flex items-start gap-3">
        <span
          class={`mt-0.5 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full border ${
            isReconnected
              ? 'border-accent-emerald/45 bg-accent-emerald/20 text-accent-emerald'
              : isFromStock125
                ? 'border-accent-amber/45 bg-accent-amber/20 text-accent-amber'
                : 'border-accent-emerald/40 bg-accent-emerald/20 text-accent-emerald'
          }`}
        >
          {#if isReconnected}
            <CheckCircle2 class="h-4 w-4" />
          {:else if isFromStock125}
            <Power class="h-4 w-4" />
          {:else}
            <CheckCircle2 class="h-4 w-4" />
          {/if}
        </span>

        <div class="min-w-0 space-y-1">
          {#if isReconnected}
            <p class="text-sm font-bold leading-snug text-accent-emerald">
              {m.firmware.progress.completedReconnectedTitle}
            </p>
            <p class="text-xs leading-relaxed text-studio-ink">
              {m.firmware.progress.completedReconnectedBanner(liveOnlineStatusLabel)}
            </p>
          {:else}
            <p
              class={`text-sm font-bold leading-snug ${
                isFromStock125 ? 'text-accent-amber' : 'text-accent-emerald'
              }`}
            >
              {isFromStock125
                ? m.firmware.progress.completedFromStock125Title
                : isFromV2
                  ? m.firmware.progress.completedFromV2Title
                  : m.firmware.progress.completedTitle}
            </p>
            <p class="text-xs leading-relaxed text-studio-ink">{completedBannerMessage}</p>
            <div
              data-testid="firmware-ota-reconnect-indicator"
              class={`inline-flex items-center gap-1.5 pt-1 text-[11px] font-medium ${
                isFromStock125 ? 'text-accent-amber' : 'text-accent-emerald'
              }`}
            >
              <Loader2 class="h-3.5 w-3.5 animate-spin shrink-0" />
              <span>{waitingIndicatorLabel}</span>
            </div>
            {#if isFromV2}
              <p class="pt-0.5 text-[11px] text-studio-muted">
                {m.firmware.progress.completedFromV2Fallback}
              </p>
            {/if}
          {/if}
        </div>
      </div>
    </div>
  {:else if otaStore.otaProgress.phase === 'preview_simulated'}
    <StatusBanner variant="info" compact>
      <span class="text-accent-cyan">{m.firmware.progress.previewSimulatedBanner}</span>
    </StatusBanner>
  {:else if otaStore.otaProgress.phase === 'failed'}
    <StatusBanner variant="danger" compact>
      {#snippet icon()}
        <XCircle class="h-4 w-4 text-accent-rose" />
      {/snippet}
      <span class="break-words text-accent-rose">
        {m.firmware.progress.failedBanner(
          otaStore.otaProgress.lastError ?? m.errors.byCode.TRANSPORT_IO,
        )}
      </span>
    </StatusBanner>
  {/if}
</div>

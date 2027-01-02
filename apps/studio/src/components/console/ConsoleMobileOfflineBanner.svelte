<script lang="ts">
import { RefreshCw, SlidersHorizontal, WifiOff } from '@lucide/svelte';
import { useViewI18n } from '../../lib/view-active-context';

interface Props {
  isAndroidTransportPending: boolean;
  supportsUsbHid: boolean;
  isOtaLocked: boolean;
  onOpenEqWorkbench: () => void;
  onRetryConnect: () => void;
}

let {
  isAndroidTransportPending,
  supportsUsbHid,
  isOtaLocked,
  onOpenEqWorkbench,
  onRetryConnect,
}: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
</script>

<div
  data-testid="console-mobile-offline-guide"
  class="flex items-center justify-between gap-2.5 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel px-3.5 py-2.5 text-xs shadow-[var(--studio-card-shadow)]"
>
  <div class="flex min-w-0 items-center gap-2">
    <WifiOff class="h-4 w-4 shrink-0 text-studio-subtle" aria-hidden="true" />
    <div class="min-w-0">
      <p class="font-semibold text-studio-ink">
        {isAndroidTransportPending
          ? m.common.connectionSheet.androidTransportPendingTitle
          : m.console.offlineGuide.mobileOfflineTitle}
      </p>
      <p class="truncate text-[11px] text-studio-muted">
        {isAndroidTransportPending
          ? m.common.firmwareBadge.offlineSummaryAndroidPending
          : supportsUsbHid
            ? m.common.firmwareBadge.offlineSummary
            : m.common.firmwareBadge.offlineSummaryBleOnly}
      </p>
    </div>
  </div>
  {#if isAndroidTransportPending}
    <button
      type="button"
      data-testid="console-mobile-offline-open-eq"
      disabled={isOtaLocked}
      onclick={onOpenEqWorkbench}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] shrink-0 items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 text-xs font-medium text-studio-ink"
    >
      <SlidersHorizontal class="h-3.5 w-3.5 text-accent-cyan" aria-hidden="true" />
      <span>{m.common.connectionSheet.openEqWorkbench}</span>
    </button>
  {:else}
    <button
      type="button"
      data-testid="console-mobile-offline-retry"
      disabled={isOtaLocked}
      onclick={onRetryConnect}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] shrink-0 items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 text-xs font-medium text-studio-ink"
    >
      <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" aria-hidden="true" />
      <span>{m.console.offlineGuide.mobileOfflineRetry}</span>
    </button>
  {/if}
</div>

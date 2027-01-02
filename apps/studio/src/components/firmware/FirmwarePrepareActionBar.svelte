<script lang="ts">
import { ArrowRight, DownloadCloud, Loader2, RefreshCw } from '@lucide/svelte';
import { otaStore } from '../../lib/stores';
import type { OtaTargetProfile } from '../../lib/stores/ota.svelte';
import { useViewI18n } from '../../lib/view-active-context';

interface Props {
  effectiveSourceMode: 'auto' | 'import' | 'build';
  isMobileFormFactor: boolean;
  controlsDisabled: boolean;
  isStockTarget: boolean;
  hasCachedBaseline: boolean;
  autoImageSyncedReady: boolean;
  silentPackOutOfSync: boolean;
  canGoNext: boolean;
  hasBundledSameTrackUpdate: boolean;
  installedTargetProfile: OtaTargetProfile | null;
  bundledTag: string | null;
  onAutoPrepare: (options?: {
    forceRedownload?: boolean;
    preferLatestStock?: boolean;
    advanceOnSuccess?: boolean;
  }) => void;
  onNextStep: () => void;
}

let {
  effectiveSourceMode,
  isMobileFormFactor,
  controlsDisabled,
  isStockTarget,
  hasCachedBaseline,
  autoImageSyncedReady,
  silentPackOutOfSync,
  canGoNext,
  hasBundledSameTrackUpdate,
  installedTargetProfile,
  bundledTag,
  onAutoPrepare,
  onNextStep,
}: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let autoPrimaryLabel = $derived.by(() => {
  if (otaStore.isPreparingOfficial) return m.firmware.autoFetch.actionPreparing;
  const target = otaStore.selectedTarget;
  if (silentPackOutOfSync) {
    return isMobileFormFactor
      ? m.firmware.autoFetch.actionRegenerateMobile(target)
      : m.firmware.autoFetch.actionRegenerateAndNext(target);
  }
  if (hasBundledSameTrackUpdate && installedTargetProfile === target && bundledTag) {
    return isMobileFormFactor
      ? m.firmware.autoFetch.actionUpdateMobile(target, bundledTag)
      : m.firmware.autoFetch.actionUpdateAndNext(target, bundledTag);
  }
  if (isStockTarget) {
    return isMobileFormFactor
      ? m.firmware.autoFetch.actionDownloadStock
      : m.firmware.autoFetch.actionDownloadStockAndNext;
  }
  if (isMobileFormFactor) {
    return hasCachedBaseline
      ? m.firmware.autoFetch.actionBuildCached(target)
      : m.firmware.autoFetch.actionBuildFresh(target);
  }
  return hasCachedBaseline
    ? m.firmware.autoFetch.actionBuildCachedAndNext(target)
    : m.firmware.autoFetch.actionBuildFreshAndNext(target);
});
</script>

<div
  data-testid="firmware-step1-action-bar"
  class="flex flex-wrap items-center justify-between gap-2 border-t border-studio-border-soft pt-3"
>
  <div class="flex flex-wrap items-center gap-2">
    {#if effectiveSourceMode === 'auto' && hasCachedBaseline}
      <button
        type="button"
        data-testid="firmware-auto-redownload-btn"
        disabled={controlsDisabled}
        onclick={() => onAutoPrepare({ forceRedownload: true })}
        class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
          isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
        }`}
      >
        <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" />
        <span>
          {isStockTarget
            ? m.firmware.autoFetch.actionCheckUpdates
            : m.firmware.autoFetch.actionRedownload}
        </span>
      </button>
    {/if}

    {#if effectiveSourceMode === 'auto' && isStockTarget && otaStore.hasNewerOfficialVersion && otaStore.latestOfficialVersion}
      <button
        type="button"
        data-testid="firmware-auto-latest-stock-btn"
        disabled={controlsDisabled}
        onclick={() => onAutoPrepare({ preferLatestStock: true })}
        class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
          isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
        }`}
      >
        <DownloadCloud class="h-3.5 w-3.5 text-accent-cyan" />
        <span>{m.firmware.autoFetch.actionDownloadLatestStock(otaStore.latestOfficialVersion)}</span>
      </button>
    {/if}

    {#if effectiveSourceMode === 'auto' && autoImageSyncedReady}
      <button
        type="button"
        data-testid="firmware-auto-rebuild-btn"
        disabled={controlsDisabled}
        onclick={() => onAutoPrepare()}
        class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
          isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
        }`}
      >
        <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" />
        <span>
          {isStockTarget
            ? m.firmware.autoFetch.actionReloadStock
            : m.firmware.autoFetch.actionRebuild}
        </span>
      </button>
    {/if}
  </div>

  <div class={`flex flex-wrap items-center justify-end gap-2 ${isMobileFormFactor ? 'w-full sm:w-auto' : ''}`}>
    {#if effectiveSourceMode === 'auto'}
      {#if !autoImageSyncedReady}
        <button
          type="button"
          data-testid="firmware-auto-prepare-btn"
          disabled={controlsDisabled}
          onclick={() => onAutoPrepare({ advanceOnSuccess: true })}
          class={`studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center justify-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 text-xs font-semibold text-studio-on-accent ${
            isMobileFormFactor ? 'min-h-[44px] w-full py-2.5 sm:w-auto' : 'py-2'
          }`}
        >
          {#if otaStore.isPreparingOfficial}
            <Loader2 class="h-3.5 w-3.5 animate-spin" />
          {:else if silentPackOutOfSync}
            <RefreshCw class="h-3.5 w-3.5" />
          {:else}
            <DownloadCloud class="h-3.5 w-3.5" />
          {/if}
          <span>{autoPrimaryLabel}</span>
          {#if !otaStore.isPreparingOfficial && !isMobileFormFactor}
            <ArrowRight class="h-3.5 w-3.5" />
          {/if}
        </button>
      {:else if !isMobileFormFactor}
        <button
          type="button"
          data-testid="firmware-next-step2-btn"
          disabled={!canGoNext}
          onclick={onNextStep}
          class="studio-btn-primary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
        >
          <span>{m.firmware.flow.nextToPreflight}</span>
          <ArrowRight class="h-3.5 w-3.5" />
        </button>
      {/if}
    {:else if !isMobileFormFactor}
      <button
        type="button"
        data-testid="firmware-next-step2-btn"
        disabled={!canGoNext}
        onclick={onNextStep}
        class={`studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border px-4 py-1.5 text-xs ${
          canGoNext
            ? 'studio-btn-primary border-transparent bg-accent-amber font-semibold text-studio-on-accent'
            : 'studio-btn-secondary border-[var(--studio-card-border)] bg-studio-panel font-medium text-studio-muted'
        }`}
      >
        <span>{m.firmware.flow.nextToPreflight}</span>
        <ArrowRight class="h-3.5 w-3.5" />
      </button>
    {/if}
  </div>
</div>

<script lang="ts">
import {
  AlertTriangle,
  ArrowRight,
  ChevronDown,
  FileCheck2,
  FolderOpen,
  Hammer,
  Loader2,
  VolumeX,
} from '@lucide/svelte';
import { formatOtaDetectedProfileLabel } from '../../lib/i18n/ota-formatter';
import { otaStore } from '../../lib/stores';
import { useViewI18n } from '../../lib/view-active-context';

interface Props {
  controlsDisabled: boolean;
  isMobileFormFactor: boolean;
  isStockTarget: boolean;
  isSyncedReady: boolean;
  silentPackOutOfSync: boolean;
  cachedBaselinePath: string | null;
  onBuildComplete?: () => void;
}

let {
  controlsDisabled,
  isMobileFormFactor,
  isStockTarget,
  isSyncedReady,
  silentPackOutOfSync,
  cachedBaselinePath,
  onBuildComplete,
}: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let busyDisabled = $derived(controlsDisabled || otaStore.isBuildingPatch);
let advancedOpen = $state(otaStore.xresSilentPack);

async function handleBrowseBaselineFot(): Promise<void> {
  if (busyDisabled) return;
  await otaStore.pickBaselineFot(m.firmware.builder.pickBaselineTitle);
}

function handleFillCachedBaseline(): void {
  if (busyDisabled || !cachedBaselinePath) return;
  otaStore.baselineFotPath = cachedBaselinePath;
}

async function handleInspectPath(): Promise<void> {
  if (busyDisabled || !otaStore.baselineFotPath.trim()) return;
  await otaStore.inspectFotPath(otaStore.baselineFotPath);
}

async function handleBuildOfflinePatch(): Promise<void> {
  if (busyDisabled || otaStore.selectedTarget === 'stock-1.2.5') return;
  const shouldAdvance = !isSyncedReady;
  const built = await otaStore.buildOfflinePatch(
    otaStore.selectedTarget,
    otaStore.baselineFotPath,
    otaStore.xresSilentPack,
  );
  if (built?.valid && shouldAdvance) {
    onBuildComplete?.();
  }
}
</script>

<div
  data-testid="firmware-offline-builder"
  class="space-y-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5"
>
  {#if isStockTarget}
    <p class="text-xs text-studio-muted">{m.firmware.flow.rollbackBuildHint}</p>
  {/if}

  <div>
    <div class="mb-1 flex flex-wrap items-center justify-between gap-2">
      <label for="baseline-fot-path" class="block text-xs text-studio-muted">
        {m.firmware.builder.baselinePathLabel}
      </label>
      {#if cachedBaselinePath && otaStore.baselineFotPath.trim() !== cachedBaselinePath}
        <button
          type="button"
          disabled={busyDisabled}
          onclick={handleFillCachedBaseline}
          class="studio-focus-ring cursor-pointer text-[11px] font-medium text-accent-cyan hover:underline"
        >
          {m.firmware.autoFetch.fillCachedBaselineButton}
        </button>
      {/if}
    </div>
    <div class="flex items-center gap-2">
      <input
        id="baseline-fot-path"
        type="text"
        disabled={busyDisabled}
        bind:value={otaStore.baselineFotPath}
        placeholder={m.firmware.builder.baselinePathPlaceholder}
        class="studio-focus-ring studio-disabled-input min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
      />
      <button
        type="button"
        disabled={busyDisabled}
        onclick={() => void handleBrowseBaselineFot()}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
      >
        <FolderOpen class="h-3.5 w-3.5 text-accent-cyan" />
        <span>{m.firmware.builder.browseButton}</span>
      </button>
    </div>
  </div>

  <div class="flex flex-wrap items-center justify-end gap-2">
    <button
      type="button"
      disabled={busyDisabled || !otaStore.baselineFotPath.trim()}
      onclick={() => void handleInspectPath()}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
    >
      <FileCheck2 class="h-3.5 w-3.5 text-accent-cyan" />
      <span>{m.firmware.builder.inspectPathButton}</span>
    </button>

    {#if !isStockTarget}
      <button
        type="button"
        data-testid="firmware-offline-build-btn"
        disabled={busyDisabled || !otaStore.baselineFotPath.trim()}
        onclick={() => void handleBuildOfflinePatch()}
        class={`studio-focus-ring inline-flex items-center gap-1.5 rounded-full px-4 py-1.5 text-xs ${
          isSyncedReady
            ? 'studio-btn-secondary studio-disabled-surface border border-[var(--studio-card-border)] bg-studio-panel font-medium text-studio-ink hover:bg-studio-elevated'
            : 'studio-btn-primary studio-disabled-accent border border-transparent bg-accent-amber font-semibold text-studio-on-accent'
        }`}
      >
        {#if otaStore.isBuildingPatch}
          <Loader2 class="h-3.5 w-3.5 animate-spin" />
        {:else}
          <Hammer class="h-3.5 w-3.5" />
        {/if}
        <span>
          {otaStore.isBuildingPatch
            ? m.firmware.builder.buildingButton
            : isSyncedReady
              ? m.firmware.builder.rebuildButton
              : isMobileFormFactor
                ? m.firmware.builder.buildButton(otaStore.selectedTarget)
                : m.firmware.builder.buildAndNextButton(otaStore.selectedTarget)}
        </span>
        {#if !otaStore.isBuildingPatch && !isSyncedReady && !isMobileFormFactor}
          <ArrowRight class="h-3.5 w-3.5" />
        {/if}
      </button>
    {/if}
  </div>

  {#if silentPackOutOfSync}
    <p
      data-testid="firmware-silent-pack-stale-hint"
      class="flex items-center gap-1.5 text-[11px] font-medium text-accent-amber"
    >
      <AlertTriangle class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
      <span>{m.firmware.autoFetch.silentPackStaleHint}</span>
    </p>
  {:else if otaStore.inspectedPatch}
    <p class="font-mono text-[11px] text-accent-cyan tabular-nums">
      {m.firmware.builder.verifiedMeta(
        formatOtaDetectedProfileLabel(
          otaStore.inspectedPatch.detectedProfile,
          otaStore.selectedTarget,
          otaStore.preparedBaselineVersion,
          m,
        ),
        viewI18n.formatNumber(otaStore.inspectedPatch.sizeBytes),
        otaStore.inspectedPatch.romProductId,
        otaStore.inspectedPatch.bootTag,
      )}
    </p>
  {/if}

  {#if !isStockTarget}
    <div class="rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-panel/60">
      <button
        type="button"
        data-testid="firmware-builder-advanced-toggle"
        aria-expanded={advancedOpen}
        aria-controls="firmware-builder-advanced-panel"
        onclick={() => (advancedOpen = !advancedOpen)}
        class="studio-focus-ring flex w-full cursor-pointer items-center justify-between gap-2 rounded-[var(--studio-radius-control)] px-3 py-2 text-left text-[11px] font-medium text-studio-muted transition-colors duration-150 hover:text-studio-ink"
      >
        <span class="flex min-w-0 items-center gap-2">
          <span class="truncate">{m.firmware.builder.advancedBuildOptionsTitle}</span>
          {#if otaStore.xresSilentPack}
            <span class="inline-flex shrink-0 items-center gap-1 rounded-full border border-accent-amber/40 bg-accent-amber/15 px-2 py-0.5 text-[10px] font-medium text-accent-amber">
              <VolumeX class="h-3 w-3" />
              <span>{m.firmware.builder.silentPackTitle}</span>
            </span>
          {/if}
        </span>
        <ChevronDown
          class={`h-3.5 w-3.5 shrink-0 text-studio-subtle transition-transform duration-150 ${
            advancedOpen ? 'rotate-180 text-studio-ink' : ''
          }`}
          aria-hidden="true"
        />
      </button>

      {#if advancedOpen}
        <div
          id="firmware-builder-advanced-panel"
          data-testid="firmware-builder-advanced-panel"
          class="space-y-2 border-t border-studio-border-soft px-3 py-2.5"
        >
          <label class="flex cursor-pointer items-start gap-2 text-xs text-studio-ink">
            <input
              type="checkbox"
              disabled={busyDisabled}
              bind:checked={otaStore.xresSilentPack}
              class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--color-accent-amber)]"
            />
            <span class="min-w-0 space-y-0.5">
              <span class="flex items-center gap-1.5 font-medium">
                <VolumeX class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
                <span>{m.firmware.builder.silentPackTitle}</span>
              </span>
              <span class="block text-[11px] leading-relaxed text-studio-muted">
                {m.firmware.builder.silentPackDesc}
              </span>
            </span>
          </label>
          <p class="pl-6 text-[11px] leading-relaxed text-studio-muted">
            {m.firmware.builder.advancedBuildOptionsHint}
          </p>
        </div>
      {/if}
    </div>
  {/if}
</div>

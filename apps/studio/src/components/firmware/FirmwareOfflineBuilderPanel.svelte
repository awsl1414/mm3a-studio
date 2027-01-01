<script lang="ts">
import { FileCheck2, FolderOpen, Hammer, VolumeX } from '@lucide/svelte';
import { otaStore } from '../../lib/stores';
import { useViewI18n } from '../../lib/view-active-context';

interface Props {
  controlsDisabled: boolean;
  isStockTarget: boolean;
  cachedBaselinePath: string | null;
}

let { controlsDisabled, isStockTarget, cachedBaselinePath }: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let busyDisabled = $derived(controlsDisabled || otaStore.isBuildingPatch);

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
  await otaStore.buildOfflinePatch(
    otaStore.selectedTarget,
    otaStore.baselineFotPath,
    otaStore.xresSilentPack,
  );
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

  <div class="flex flex-wrap items-center justify-between gap-3">
    {#if !isStockTarget}
      <label class="flex cursor-pointer items-center gap-2 text-xs text-studio-ink">
        <input
          type="checkbox"
          disabled={busyDisabled}
          bind:checked={otaStore.xresSilentPack}
          class="h-4 w-4 accent-[var(--color-accent-amber)]"
        />
        <VolumeX class="h-3.5 w-3.5 text-accent-amber" />
        <span class="font-medium">{m.firmware.builder.silentPackTitle}</span>
        <span class="text-[11px] text-studio-muted">· {m.firmware.builder.silentPackDesc}</span>
      </label>
    {:else}
      <span></span>
    {/if}

    <div class="flex items-center gap-2">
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
          disabled={busyDisabled || !otaStore.baselineFotPath.trim()}
          onclick={() => void handleBuildOfflinePatch()}
          class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
        >
          <Hammer class="h-3.5 w-3.5" />
          <span>
            {otaStore.isBuildingPatch
              ? m.firmware.builder.buildingButton
              : m.firmware.builder.buildButton(otaStore.selectedTarget)}
          </span>
        </button>
      {/if}
    </div>
  </div>

  {#if otaStore.inspectedPatch}
    <p class="font-mono text-[11px] text-accent-cyan tabular-nums">
      {m.firmware.builder.verifiedMeta(
        otaStore.inspectedPatch.detectedProfile,
        viewI18n.formatNumber(otaStore.inspectedPatch.sizeBytes),
        otaStore.inspectedPatch.romProductId,
        otaStore.inspectedPatch.bootTag,
      )}
    </p>
  {/if}
</div>

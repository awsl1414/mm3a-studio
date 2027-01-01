<script lang="ts">
import {
  AlertCircle,
  ArrowDown,
  ArrowUp,
  Check,
  Pencil,
  Plus,
  SlidersHorizontal,
  Sparkles,
  Star,
  Trash2,
  Waves,
  X,
} from '@lucide/svelte';
import { untrack } from 'svelte';
import { MM3A_CURATED_PRESETS, type Mm3aCuratedPreset } from '../lib/mm3a-peq-presets';
import { deviceStore, eqWorkbenchStore, i18nStore, quickPeqStore } from '../lib/stores';
import {
  countActiveQuickPeqBands,
  QUICK_PEQ_MAX_ITEMS,
  QUICK_PEQ_NAME_MAX_LEN,
  type QuickPeqErrorReason,
  type QuickPeqProfile,
} from '../lib/stores/quick-peq.svelte';
import type { CommunityPresetRemoteDto } from '../lib/types';
import { AppModal, LiquidGlassSegment } from './ui';

type SourceTab = 'workbench' | 'curated' | 'favorites';

interface Props {
  open: boolean;
  initialTab?: SourceTab;
  onOpenChange: (open: boolean) => void;
  onApplyProfile: (profile: QuickPeqProfile) => void;
  onEditInWorkbench: (profile: QuickPeqProfile) => void;
}

let {
  open,
  initialTab = 'workbench',
  onOpenChange,
  onApplyProfile,
  onEditInWorkbench,
}: Props = $props();

let activeTab = $state<SourceTab>('workbench');
let draftName = $state('');
let formError = $state<string | null>(null);
let editingId = $state<string | null>(null);
let editingName = $state('');
let editError = $state<string | null>(null);

let m = $derived(i18nStore.m);
let workbenchPayload = $derived(eqWorkbenchStore.buildHardwarePayload());
let workbenchActiveCount = $derived(
  workbenchPayload.bands.filter((band) => band.filter_type !== 'Off').length,
);
let favoritePresets = $derived(deviceStore.allFavoriteCommunityPresets);
let curatedCopyMap = $derived(
  m.eq.curatedPresets.items as Record<string, { name: string; summary: string }>,
);
let curatedRows = $derived(
  MM3A_CURATED_PRESETS.map((preset) => ({
    preset,
    pinned: quickPeqStore.isCuratedPresetPinned(preset.id),
    displayName: curatedCopyMap[preset.id]?.name ?? preset.id,
  })),
);
let favoriteRows = $derived(
  favoritePresets.map((preset) => ({
    preset,
    pinned: quickPeqStore.isCommunityPresetPinned(preset.id),
    activeBandCount: preset.bands.filter((b) => b.filter_type !== 'Off').length,
  })),
);

const SOURCE_TABS = [
  { id: 'workbench' as const },
  { id: 'curated' as const },
  { id: 'favorites' as const },
];

let prevOpen = false;
$effect(() => {
  const isOpen = open;
  const justOpened = isOpen && !prevOpen;
  prevOpen = isOpen;
  if (!justOpened) return;
  untrack(() => {
    activeTab = initialTab;
    formError = null;
    editError = null;
    editingId = null;
    if (!draftName && eqWorkbenchStore.previewSourceLabel) {
      draftName = eqWorkbenchStore.previewSourceLabel.slice(0, QUICK_PEQ_NAME_MAX_LEN);
    }
    if (deviceStore.communitySession.signedIn && !deviceStore.hasLoadedFavoritePresets) {
      void deviceStore.refreshFavoriteCommunityPresets();
    }
  });
});

function formatErrorReason(reason: QuickPeqErrorReason): string {
  switch (reason) {
    case 'empty_name':
      return m.console.quickPeq.errors.emptyName;
    case 'duplicate_name':
      return m.console.quickPeq.errors.duplicateName;
    case 'limit_reached':
      return m.console.quickPeq.errors.limitReached(QUICK_PEQ_MAX_ITEMS);
    default:
      return m.console.quickPeq.errors.emptyName;
  }
}

function sourceTabLabel(tab: SourceTab): string {
  switch (tab) {
    case 'workbench':
      return m.console.quickPeq.tabWorkbench;
    case 'curated':
      return m.console.quickPeq.tabCurated;
    case 'favorites':
      return m.console.quickPeq.tabFavorites;
  }
}

function curatedDisplayName(preset: Mm3aCuratedPreset): string {
  return curatedCopyMap[preset.id]?.name ?? preset.id;
}

function handleSaveCurrentDraft(): void {
  formError = null;
  const result = quickPeqStore.add({
    name: draftName,
    bands: workbenchPayload.bands,
    preGainDb: workbenchPayload.preGainDb,
    sourceKind: 'custom',
  });
  if (!result.ok) {
    formError = formatErrorReason(result.reason);
    return;
  }
  draftName = '';
}

function handleToggleCurated(preset: Mm3aCuratedPreset): void {
  formError = null;
  if (quickPeqStore.isCuratedPresetPinned(preset.id)) {
    quickPeqStore.unpinBySource('curated', preset.id);
    return;
  }
  const result = quickPeqStore.pinFromCuratedPreset(preset, curatedDisplayName(preset));
  if (!result.ok) {
    formError = formatErrorReason(result.reason);
  }
}

function handleToggleFavorite(preset: CommunityPresetRemoteDto): void {
  formError = null;
  if (quickPeqStore.isCommunityPresetPinned(preset.id)) {
    quickPeqStore.unpinBySource('community', preset.id);
    return;
  }
  const result = quickPeqStore.pinFromCommunityPreset(
    preset,
    deviceStore.snapshot.stream.sampleRateHz,
  );
  if (!result.ok) {
    formError = formatErrorReason(result.reason);
  }
}

function startRename(profile: QuickPeqProfile): void {
  editingId = profile.id;
  editingName = profile.name;
  editError = null;
}

function cancelRename(): void {
  editingId = null;
  editingName = '';
  editError = null;
}

function commitRename(id: string): void {
  editError = null;
  const result = quickPeqStore.rename(id, editingName);
  if (!result.ok) {
    editError = formatErrorReason(result.reason);
    return;
  }
  editingId = null;
  editingName = '';
}

function jumpToCommunityFavorites(): void {
  deviceStore.setCommunityScope('favorites');
  if (!deviceStore.navigateSection('eq_community')) return;
  onOpenChange(false);
}
</script>

<AppModal
  {open}
  {onOpenChange}
  maxWidth="lg"
  title={m.console.quickPeq.modalTitle}
  subtitle={m.console.quickPeq.modalSubtitle}
>
  {#snippet icon()}
    <Waves class="h-5 w-5 text-accent-cyan" />
  {/snippet}

  <div class="max-h-[68vh] space-y-4 overflow-x-hidden overflow-y-auto pr-1">
    <!-- 添加来源切换 -->
    <div class="space-y-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 p-3">
      <LiquidGlassSegment
        items={SOURCE_TABS}
        value={activeTab}
        layout="equal"
        role="tablist"
        ariaLabel={m.console.quickPeq.modalTitle}
        slotName="quick-peq-source-tabs"
        accent="cyan"
        trackClass="w-full rounded-full p-0.5 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        itemClass="flex items-center justify-center rounded-full px-2 py-1.5 text-xs font-medium"
        onChange={(next) => {
          activeTab = next;
          formError = null;
        }}
      >
        {#snippet item({ item: entry, active })}
          <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
            {sourceTabLabel(entry.id)}
          </span>
        {/snippet}
      </LiquidGlassSegment>

      {#if activeTab === 'workbench'}
        <form
          onsubmit={(e) => {
            e.preventDefault();
            handleSaveCurrentDraft();
          }}
          class="space-y-2.5"
        >
          <p class="font-mono text-[11px] text-studio-muted tabular-nums">
            {m.console.quickPeq.workbenchSummary(
              workbenchActiveCount,
              workbenchPayload.preGainDb.toFixed(1),
            )}
          </p>
          <div class="flex flex-wrap items-center gap-2">
            <input
              type="text"
              maxlength={QUICK_PEQ_NAME_MAX_LEN}
              bind:value={draftName}
              placeholder={m.console.quickPeq.namePlaceholder}
              aria-label={m.console.quickPeq.namePlaceholder}
              data-testid="quick-peq-name-input"
              class="studio-focus-ring min-w-[180px] flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
            />
            <button
              type="submit"
              disabled={!quickPeqStore.canAddMore}
              data-testid="quick-peq-save-draft-btn"
              class="studio-btn-primary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent"
            >
              <Plus class="h-3.5 w-3.5" />
              <span>{m.console.quickPeq.saveCurrentButton}</span>
            </button>
          </div>
        </form>
      {:else if activeTab === 'curated'}
        <div class="max-h-48 space-y-1.5 overflow-x-hidden overflow-y-auto pr-1">
          {#each curatedRows as { preset, pinned, displayName } (preset.id)}
            <div
              class="flex items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 px-3 py-2"
            >
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5">
                  <Sparkles class="h-3 w-3 shrink-0 text-accent-amber" />
                  <span class="truncate text-xs font-medium text-studio-ink" title={displayName}>
                    {displayName}
                  </span>
                </div>
                <p class="mt-0.5 font-mono text-[10.5px] text-studio-subtle tabular-nums">
                  {m.console.quickPeq.bandSummary(
                    preset.activeBandCount,
                    preset.preGainDb.toFixed(1),
                  )}
                </p>
              </div>
              <button
                type="button"
                disabled={!pinned && !quickPeqStore.canAddMore}
                onclick={() => handleToggleCurated(preset)}
                class={`studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1 rounded-full border px-3 py-1 text-[11px] font-medium transition-colors ${
                  pinned
                    ? 'border-accent-cyan/50 bg-accent-cyan/14 text-accent-cyan hover:bg-accent-cyan/22'
                    : 'border-[var(--studio-card-border)] bg-studio-bg text-studio-ink hover:border-accent-amber/50 hover:text-accent-amber'
                }`}
              >
                {#if pinned}
                  <Check class="h-3 w-3" />
                  <span>{m.console.quickPeq.addedToQuick}</span>
                {:else}
                  <Plus class="h-3 w-3" />
                  <span>{m.console.quickPeq.addToQuick}</span>
                {/if}
              </button>
            </div>
          {/each}
        </div>
      {:else}
        {#if favoritePresets.length === 0}
          <div class="space-y-2.5 rounded-[var(--studio-radius-inner)] border border-dashed border-[var(--studio-card-border)] px-3 py-4 text-center">
            <p class="text-xs text-studio-muted">{m.console.quickPeq.favoritesEmptyHint}</p>
            <button
              type="button"
              onclick={jumpToCommunityFavorites}
              class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
            >
              <Star class="h-3.5 w-3.5 text-accent-amber" />
              <span>{m.console.quickPeq.goToCommunityFavorites}</span>
            </button>
          </div>
        {:else}
          <div class="max-h-48 space-y-1.5 overflow-x-hidden overflow-y-auto pr-1">
            {#each favoriteRows as { preset, pinned, activeBandCount } (preset.id)}
              <div
                class="flex items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 px-3 py-2"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-start gap-1.5">
                    <Star class="mt-0.5 h-3 w-3 shrink-0 text-accent-amber" fill="currentColor" />
                    <span
                      class="line-clamp-2 break-words text-xs font-medium leading-snug text-studio-ink"
                      title={preset.title}
                    >
                      {preset.title}
                    </span>
                  </div>
                  <p
                    class="mt-0.5 truncate text-[10.5px] text-studio-subtle"
                    title={preset.author}
                  >
                    {preset.author} · {m.console.quickPeq.bandSummary(
                      activeBandCount,
                      preset.preGainDb.toFixed(1),
                    )}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={!pinned && !quickPeqStore.canAddMore}
                  onclick={() => handleToggleFavorite(preset)}
                  class={`studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1 rounded-full border px-3 py-1 text-[11px] font-medium transition-colors ${
                    pinned
                      ? 'border-accent-cyan/50 bg-accent-cyan/14 text-accent-cyan hover:bg-accent-cyan/22'
                      : 'border-[var(--studio-card-border)] bg-studio-bg text-studio-ink hover:border-accent-amber/50 hover:text-accent-amber'
                  }`}
                >
                  {#if pinned}
                    <Check class="h-3 w-3" />
                    <span>{m.console.quickPeq.addedToQuick}</span>
                  {:else}
                    <Plus class="h-3 w-3" />
                    <span>{m.console.quickPeq.addToQuick}</span>
                  {/if}
                </button>
              </div>
            {/each}
          </div>
        {/if}
      {/if}

      {#if formError}
        <div
          role="alert"
          class="flex items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-accent-rose/45 bg-accent-rose/10 px-2.5 py-1.5 text-[11px] text-accent-rose"
        >
          <AlertCircle class="h-3.5 w-3.5 shrink-0" />
          <span>{formError}</span>
        </div>
      {/if}
    </div>

    <!-- 已保存快捷配置列表 -->
    <div class="space-y-2">
      <div class="flex items-center justify-between">
        <h4 class="text-xs font-semibold text-studio-ink">
          {m.console.quickPeq.savedListTitle(quickPeqStore.count, QUICK_PEQ_MAX_ITEMS)}
        </h4>
      </div>

      {#if quickPeqStore.profiles.length === 0}
        <div class="rounded-[var(--studio-radius-inner)] border border-dashed border-[var(--studio-card-border-soft)] bg-studio-bg/50 px-3 py-5 text-center text-xs text-studio-muted">
          {m.console.quickPeq.savedListEmpty}
        </div>
      {:else}
        <div class="space-y-1.5">
          {#each quickPeqStore.profiles as profile, idx (profile.id)}
            <div
              data-testid="quick-peq-saved-row"
              class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface/90 px-3 py-2"
            >
              {#if editingId === profile.id}
                <form
                  onsubmit={(e) => {
                    e.preventDefault();
                    commitRename(profile.id);
                  }}
                  class="flex min-w-0 flex-1 items-center gap-1.5"
                >
                  <input
                    type="text"
                    maxlength={QUICK_PEQ_NAME_MAX_LEN}
                    bind:value={editingName}
                    aria-label={m.console.quickPeq.renameAria}
                    class="studio-focus-ring min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-accent-cyan/60 bg-studio-bg px-2.5 py-1 text-xs text-studio-ink focus:outline-none"
                  />
                  <button
                    type="submit"
                    aria-label={m.console.quickPeq.renameConfirmAria}
                    class="studio-focus-ring rounded-full border border-accent-cyan/50 bg-accent-cyan/15 p-1 text-accent-cyan hover:bg-accent-cyan/25"
                  >
                    <Check class="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    aria-label={m.console.quickPeq.renameCancelAria}
                    onclick={cancelRename}
                    class="studio-focus-ring rounded-full border border-[var(--studio-card-border)] bg-studio-bg p-1 text-studio-muted hover:text-studio-ink"
                  >
                    <X class="h-3.5 w-3.5" />
                  </button>
                </form>
              {:else}
                <div class="min-w-0 flex-1">
                  <div class="flex flex-wrap items-center gap-1.5">
                    <span
                      class="line-clamp-2 break-words text-xs font-semibold leading-snug text-studio-ink"
                      title={profile.name}
                    >
                      {profile.name}
                    </span>
                    <span
                      class="shrink-0 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg px-2 py-0.5 text-[9.5px] font-medium text-studio-subtle"
                    >
                      {m.console.quickPeq.sourceBadges[profile.sourceKind]}
                    </span>
                  </div>
                  <p class="mt-0.5 font-mono text-[10.5px] text-studio-subtle tabular-nums">
                    {m.console.quickPeq.bandSummary(
                      countActiveQuickPeqBands(profile),
                      profile.preGainDb.toFixed(1),
                    )}
                  </p>
                </div>

                <div class="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    onclick={() => {
                      onApplyProfile(profile);
                      onOpenChange(false);
                    }}
                    class="studio-focus-ring rounded-full border border-accent-cyan/45 bg-accent-cyan/14 px-2.5 py-1 text-[11px] font-medium text-accent-cyan transition-colors hover:bg-accent-cyan/24"
                  >
                    {m.console.quickPeq.applyNowButton}
                  </button>

                  <button
                    type="button"
                    disabled={idx === 0}
                    aria-label={m.console.quickPeq.moveUpAria}
                    title={m.console.quickPeq.moveUpAria}
                    onclick={() => quickPeqStore.moveUp(profile.id)}
                    class="studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg p-1 text-studio-muted transition-colors hover:text-studio-ink"
                  >
                    <ArrowUp class="h-3.5 w-3.5" />
                  </button>

                  <button
                    type="button"
                    disabled={idx === quickPeqStore.profiles.length - 1}
                    aria-label={m.console.quickPeq.moveDownAria}
                    title={m.console.quickPeq.moveDownAria}
                    onclick={() => quickPeqStore.moveDown(profile.id)}
                    class="studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg p-1 text-studio-muted transition-colors hover:text-studio-ink"
                  >
                    <ArrowDown class="h-3.5 w-3.5" />
                  </button>

                  <button
                    type="button"
                    aria-label={m.console.quickPeq.renameAria}
                    title={m.console.quickPeq.renameAria}
                    onclick={() => startRename(profile)}
                    class="studio-focus-ring rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg p-1 text-studio-muted transition-colors hover:text-studio-ink"
                  >
                    <Pencil class="h-3.5 w-3.5" />
                  </button>

                  <button
                    type="button"
                    aria-label={m.console.quickPeq.editWorkbenchAria}
                    title={m.console.quickPeq.editWorkbenchAria}
                    onclick={() => {
                      onEditInWorkbench(profile);
                      onOpenChange(false);
                    }}
                    class="studio-focus-ring rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg p-1 text-studio-muted transition-colors hover:border-accent-amber/45 hover:text-accent-amber"
                  >
                    <SlidersHorizontal class="h-3.5 w-3.5" />
                  </button>

                  <button
                    type="button"
                    aria-label={m.console.quickPeq.deleteAria}
                    title={m.console.quickPeq.deleteAria}
                    onclick={() => quickPeqStore.remove(profile.id)}
                    class="studio-focus-ring rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg p-1 text-studio-subtle transition-colors hover:border-accent-rose/45 hover:bg-accent-rose/12 hover:text-accent-rose"
                  >
                    <Trash2 class="h-3.5 w-3.5" />
                  </button>
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}

      {#if editError}
        <div
          role="alert"
          class="flex items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-accent-rose/45 bg-accent-rose/10 px-2.5 py-1.5 text-[11px] text-accent-rose"
        >
          <AlertCircle class="h-3.5 w-3.5 shrink-0" />
          <span>{editError}</span>
        </div>
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <button
      type="button"
      onclick={() => onOpenChange(false)}
      class="studio-btn-secondary studio-focus-ring rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
    >
      {m.console.quickPeq.closeButton}
    </button>
  {/snippet}
</AppModal>

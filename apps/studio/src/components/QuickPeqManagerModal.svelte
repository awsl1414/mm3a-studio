<script lang="ts">
import {
  AlertCircle,
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Check,
  Info,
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
import { deviceStore, eqWorkbenchStore, i18nStore, otaStore, quickPeqStore } from '../lib/stores';
import {
  countActiveQuickPeqBands,
  exceedsQuickPeqBandLimit,
  isQuickPeqProfileActive,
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

const SOURCE_TABS = [
  { id: 'workbench' as const },
  { id: 'curated' as const },
  { id: 'favorites' as const },
];

let activeTab = $state<SourceTab>('workbench');
let draftName = $state('');
let formError = $state<string | null>(null);
let editingId = $state<string | null>(null);
let editingName = $state('');
let editError = $state<string | null>(null);
let confirmDeleteId = $state<string | null>(null);

let m = $derived(i18nStore.m);
let qp = $derived(m.console.quickPeq);
let isMobile = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let isOtaLocked = $derived(deviceStore.isOtaLocked || otaStore.isOtaLocked);
let isConnected = $derived(deviceStore.snapshot.connected);
let canWriteHardware = $derived(isConnected && deviceStore.canWritePeqHardware && !isOtaLocked);
let hardwareBandLimit = $derived(deviceStore.snapshot.capabilities.max_peq_bands);
let isApplyingAny = $derived(quickPeqStore.applyingProfileId !== null);
let iconBtnSize = $derived(isMobile ? 'min-h-10 min-w-10' : 'h-8 w-8');
let pillBtnHeight = $derived(isMobile ? 'min-h-10' : 'h-8');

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
    meta: qp.bandSummary(preset.activeBandCount, preset.preGainDb.toFixed(1)),
  })),
);
let favoriteRows = $derived(
  favoritePresets.map((preset) => {
    const activeBandCount = preset.bands.filter((b) => b.filter_type !== 'Off').length;
    return {
      preset,
      pinned: quickPeqStore.isCommunityPresetPinned(preset.id),
      meta: `${preset.author} · ${qp.bandSummary(activeBandCount, preset.preGainDb.toFixed(1))}`,
    };
  }),
);
let savedRows = $derived(
  quickPeqStore.profiles.map((profile, idx, list) => {
    const activeBands = countActiveQuickPeqBands(profile);
    const exceedsBandLimit = isConnected && exceedsQuickPeqBandLimit(profile, hardwareBandLimit);
    return {
      profile,
      activeBands,
      active: isQuickPeqProfileActive(profile, {
        isOnline: deviceStore.isOnline,
        eqPreset: deviceStore.snapshot.eqPreset,
        activeProfileId: quickPeqStore.activeProfileId,
        hardwareBands: deviceStore.snapshot.peqBands,
        hardwarePreGainDb: deviceStore.snapshot.preGainDb,
      }),
      applying: quickPeqStore.applyingProfileId === profile.id,
      exceedsBandLimit,
      isFirst: idx === 0,
      isLast: idx === list.length - 1,
      applyDisabled: isOtaLocked || !canWriteHardware || exceedsBandLimit || isApplyingAny,
      applyTooltip: isOtaLocked
        ? qp.otaLockedTooltip
        : exceedsBandLimit
          ? qp.bandLimitExceededHint(activeBands, hardwareBandLimit)
          : !canWriteHardware
            ? qp.offlineApplyTooltip
            : qp.applyTooltip(profile.name),
    };
  }),
);

function focusAndSelect(node: HTMLInputElement): void {
  queueMicrotask(() => {
    node.focus();
    node.select();
  });
}

let prevOpen = false;
$effect(() => {
  const justOpened = open && !prevOpen;
  prevOpen = open;
  if (!justOpened) return;
  untrack(() => {
    activeTab = initialTab;
    formError = null;
    editError = null;
    editingId = null;
    confirmDeleteId = null;
    if (!draftName && eqWorkbenchStore.previewSourceLabel) {
      draftName = eqWorkbenchStore.previewSourceLabel.slice(0, QUICK_PEQ_NAME_MAX_LEN);
    }
    if (deviceStore.communitySession.signedIn && !deviceStore.hasLoadedFavoritePresets) {
      void deviceStore.refreshFavoriteCommunityPresets();
    }
  });
});

const formatError = (r: QuickPeqErrorReason): string =>
  r === 'duplicate_name'
    ? qp.errors.duplicateName
    : r === 'limit_reached'
      ? qp.errors.limitReached(QUICK_PEQ_MAX_ITEMS)
      : qp.errors.emptyName;

const tabLabel = (t: SourceTab): string =>
  t === 'workbench' ? qp.tabWorkbench : t === 'curated' ? qp.tabCurated : qp.tabFavorites;

function handleSaveCurrentDraft(): void {
  formError = null;
  const res = quickPeqStore.add({
    name: draftName,
    bands: workbenchPayload.bands,
    preGainDb: workbenchPayload.preGainDb,
    sourceKind: 'custom',
  });
  if (!res.ok) formError = formatError(res.reason);
  else draftName = '';
}

function handleToggleSource(kind: 'curated', preset: Mm3aCuratedPreset, displayName: string): void;
function handleToggleSource(kind: 'community', preset: CommunityPresetRemoteDto): void;
function handleToggleSource(
  kind: 'curated' | 'community',
  preset: Mm3aCuratedPreset | CommunityPresetRemoteDto,
  displayName?: string,
): void {
  formError = null;
  if (quickPeqStore.findBySource(kind, preset.id)) {
    quickPeqStore.unpinBySource(kind, preset.id);
    return;
  }
  const res =
    kind === 'curated'
      ? quickPeqStore.pinFromCuratedPreset(preset as Mm3aCuratedPreset, displayName ?? preset.id)
      : quickPeqStore.pinFromCommunityPreset(
          preset as CommunityPresetRemoteDto,
          deviceStore.snapshot.stream.sampleRateHz,
        );
  if (!res.ok) formError = formatError(res.reason);
}

const cancelRename = (): void => {
  editingId = null;
  editingName = '';
  editError = null;
};

function startRename(profile: QuickPeqProfile): void {
  confirmDeleteId = null;
  editingId = profile.id;
  editingName = profile.name;
  editError = null;
}

function commitRename(id: string): void {
  editError = null;
  const res = quickPeqStore.rename(id, editingName);
  if (!res.ok) editError = formatError(res.reason);
  else cancelRename();
}

function handleModalKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape') return;
  if (editingId !== null || confirmDeleteId !== null) {
    event.preventDefault();
    event.stopPropagation();
    if (editingId !== null) cancelRename();
    else confirmDeleteId = null;
  }
}
</script>

{#snippet sourcePresetCard(
  kind: 'curated' | 'favorite',
  title: string,
  meta: string,
  metaTitle: string,
  pinned: boolean,
  testId: string,
  onToggle: () => void,
)}
  <div class="flex items-center justify-between gap-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 px-3 py-2">
    <div class="min-w-0 flex-1">
      <div class="flex min-w-0 items-center gap-1.5">
        {#if kind === 'curated'}
          <Sparkles class="h-3 w-3 shrink-0 text-accent-amber" />
        {:else}
          <Star class="h-3 w-3 shrink-0 text-accent-amber" fill="currentColor" />
        {/if}
        <span class="block min-w-0 truncate text-xs font-medium leading-snug text-studio-ink" {title}>
          {title}
        </span>
      </div>
      <p class="mt-0.5 truncate font-mono text-[10.5px] leading-snug text-studio-subtle tabular-nums" title={metaTitle}>
        {meta}
      </p>
    </div>
    <button
      type="button"
      data-testid={testId}
      disabled={!pinned && !quickPeqStore.canAddMore}
      title={!pinned && !quickPeqStore.canAddMore ? qp.errors.limitReached(QUICK_PEQ_MAX_ITEMS) : undefined}
      onclick={onToggle}
      class={`studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1 rounded-full border px-3 text-[11px] font-medium transition-colors ${isMobile ? 'min-h-10' : 'h-7'} ${
        pinned
          ? 'border-accent-cyan/50 bg-accent-cyan/14 text-accent-cyan hover:bg-accent-cyan/22'
          : 'border-[var(--studio-card-border)] bg-studio-bg text-studio-ink hover:border-accent-amber/50 hover:text-accent-amber'
      }`}
    >
      {#if pinned}
        <Check class="h-3 w-3" />
        <span>{qp.addedToQuick}</span>
      {:else}
        <Plus class="h-3 w-3" />
        <span>{qp.addToQuick}</span>
      {/if}
    </button>
  </div>
{/snippet}

{#snippet savedSection()}
  <section class="space-y-2.5" aria-label={qp.savedListTitle(quickPeqStore.count, QUICK_PEQ_MAX_ITEMS)}>
    <h4 class="text-xs font-semibold tracking-tight text-studio-ink">
      {qp.savedListTitle(quickPeqStore.count, QUICK_PEQ_MAX_ITEMS)}
    </h4>

    {#if savedRows.length === 0}
      <div class="rounded-[var(--studio-radius-inner)] border border-dashed border-[var(--studio-card-border-soft)] bg-studio-bg/50 px-3.5 py-5 text-center text-xs text-studio-muted">
        {qp.savedListEmpty}
      </div>
    {:else}
      <div class="space-y-2">
        {#each savedRows as { profile, activeBands, active, applying, exceedsBandLimit, isFirst, isLast, applyDisabled, applyTooltip } (profile.id)}
          <div
            data-testid="quick-peq-saved-row"
            data-active={active ? 'true' : 'false'}
            class={`rounded-[var(--studio-radius-inner)] border px-3.5 py-2.5 transition-colors ${
              active
                ? 'border-accent-emerald/55 bg-accent-emerald/[0.08]'
                : 'border-[var(--studio-card-border)] bg-studio-surface/90'
            }`}
          >
            {#if editingId === profile.id}
              <div class="space-y-2">
                <form
                  onsubmit={(e) => {
                    e.preventDefault();
                    commitRename(profile.id);
                  }}
                  class="flex min-w-0 items-center gap-1.5"
                >
                  <input
                    {@attach focusAndSelect}
                    type="text"
                    maxlength={QUICK_PEQ_NAME_MAX_LEN}
                    bind:value={editingName}
                    oninput={() => { editError = null; }}
                    onkeydown={(e) => {
                      if (e.key === 'Escape') {
                        e.preventDefault();
                        e.stopPropagation();
                        cancelRename();
                      }
                    }}
                    aria-label={qp.renameAria}
                    data-testid="quick-peq-rename-input"
                    class="studio-focus-ring min-h-9 min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-accent-cyan/60 bg-studio-bg px-3 py-1.5 text-xs text-studio-ink focus:outline-none"
                  />
                  <button
                    type="submit"
                    data-testid="quick-peq-rename-confirm-btn"
                    aria-label={qp.renameConfirmAria}
                    title={qp.renameConfirmAria}
                    class={`studio-focus-ring inline-flex shrink-0 items-center justify-center rounded-full border border-accent-cyan/50 bg-accent-cyan/15 text-accent-cyan transition-colors hover:bg-accent-cyan/25 ${iconBtnSize}`}
                  >
                    <Check class="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    data-testid="quick-peq-rename-cancel-btn"
                    aria-label={qp.renameCancelAria}
                    title={qp.renameCancelAria}
                    onclick={cancelRename}
                    class={`studio-focus-ring inline-flex shrink-0 items-center justify-center rounded-full border border-[var(--studio-card-border)] bg-studio-bg text-studio-muted transition-colors hover:text-studio-ink ${iconBtnSize}`}
                  >
                    <X class="h-3.5 w-3.5" />
                  </button>
                </form>
                {#if editError}
                  <div
                    role="alert"
                    data-testid="quick-peq-rename-error"
                    class="flex items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-accent-rose/45 bg-accent-rose/10 px-2.5 py-1.5 text-[11px] text-accent-rose"
                  >
                    <AlertCircle class="h-3.5 w-3.5 shrink-0" />
                    <span>{editError}</span>
                  </div>
                {/if}
              </div>
            {:else}
              <div class="flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between sm:gap-3">
                <div class="min-w-0 flex-1 space-y-1">
                  <div class="flex min-w-0 items-center gap-1.5">
                    {#if active}
                      <span aria-hidden="true" class="h-2 w-2 shrink-0 rounded-full bg-accent-emerald"></span>
                    {/if}
                    <span class="block min-w-0 truncate text-[13px] font-semibold leading-snug text-studio-ink" title={profile.name}>
                      {profile.name}
                    </span>
                  </div>
                  <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-studio-subtle">
                    <span
                      data-testid="quick-peq-source-badge"
                      class="inline-flex shrink-0 items-center rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg px-1.5 py-0.5 text-[10px] font-medium leading-tight text-studio-muted"
                    >
                      {qp.sourceBadges[profile.sourceKind]}
                    </span>
                    <span aria-hidden="true">·</span>
                    <span class="font-mono tabular-nums">
                      {qp.bandSummary(activeBands, profile.preGainDb.toFixed(1))}
                    </span>
                    {#if exceedsBandLimit}
                      <span
                        data-testid="quick-peq-band-limit-badge"
                        title={qp.bandLimitExceededHint(activeBands, hardwareBandLimit)}
                        class="inline-flex shrink-0 items-center gap-1 rounded-full border border-accent-amber/50 bg-accent-amber/12 px-1.5 py-0.5 text-[10px] font-medium leading-tight text-accent-amber"
                      >
                        <AlertTriangle class="h-2.5 w-2.5 shrink-0" />
                        <span>{qp.bandLimitBadge(hardwareBandLimit)}</span>
                      </span>
                    {/if}
                  </div>
                </div>

                {#if confirmDeleteId === profile.id}
                  <div class="flex shrink-0 items-center justify-end gap-1.5">
                    <button
                      type="button"
                      data-testid="quick-peq-confirm-delete-btn"
                      aria-label={qp.confirmDeleteAria(profile.name)}
                      onclick={() => {
                        quickPeqStore.remove(profile.id);
                        confirmDeleteId = null;
                      }}
                      class={`studio-focus-ring inline-flex items-center gap-1 rounded-full border border-accent-rose/60 bg-accent-rose/16 px-3 text-[11px] font-semibold text-accent-rose transition-colors hover:bg-accent-rose/24 ${pillBtnHeight}`}
                    >
                      <Trash2 class="h-3.5 w-3.5 shrink-0" />
                      <span>{qp.confirmDeleteButton}</span>
                    </button>
                    <button
                      type="button"
                      data-testid="quick-peq-cancel-delete-btn"
                      onclick={() => (confirmDeleteId = null)}
                      class={`studio-focus-ring inline-flex items-center rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3 text-[11px] font-medium text-studio-muted transition-colors hover:text-studio-ink ${pillBtnHeight}`}
                    >
                      {qp.cancelDeleteButton}
                    </button>
                  </div>
                {:else}
                  <div class="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                    {#if active}
                      <span
                        data-testid="quick-peq-active-badge"
                        class={`inline-flex shrink-0 items-center gap-1 rounded-full border border-accent-emerald/55 bg-accent-emerald/14 px-3 text-[11px] font-semibold text-accent-emerald ${pillBtnHeight}`}
                      >
                        <Check class="h-3.5 w-3.5 shrink-0" />
                        <span>{qp.appliedBadge}</span>
                      </span>
                    {:else}
                      <button
                        type="button"
                        data-testid="quick-peq-apply-btn"
                        disabled={applyDisabled}
                        title={applyTooltip}
                        onclick={() => {
                          if (applyDisabled) return;
                          confirmDeleteId = null;
                          onApplyProfile(profile);
                          onOpenChange(false);
                        }}
                        class={`studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center justify-center rounded-full border px-3 text-[11px] font-semibold transition-colors ${pillBtnHeight} ${
                          applyDisabled
                            ? 'border-[var(--studio-card-border-soft)] bg-studio-bg text-studio-disabled'
                            : 'border-accent-cyan/50 bg-accent-cyan/14 text-accent-cyan hover:bg-accent-cyan/24'
                        }`}
                      >
                        {applying ? qp.applyingButton : qp.applyNowButton}
                      </button>
                    {/if}

                    <div class="flex items-center gap-1">
                      <button
                        type="button"
                        data-testid="quick-peq-move-up-btn"
                        disabled={isFirst}
                        aria-label={qp.moveUpAria}
                        title={qp.moveUpAria}
                        onclick={() => quickPeqStore.moveUp(profile.id)}
                        class={`studio-focus-ring inline-flex items-center justify-center rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg text-studio-muted transition-colors ${iconBtnSize} ${
                          isFirst
                            ? 'pointer-events-none cursor-not-allowed opacity-25'
                            : 'cursor-pointer hover:border-studio-muted/55 hover:bg-studio-elevated hover:text-studio-ink'
                        }`}
                      >
                        <ArrowUp class="h-3.5 w-3.5" />
                      </button>

                      <button
                        type="button"
                        data-testid="quick-peq-move-down-btn"
                        disabled={isLast}
                        aria-label={qp.moveDownAria}
                        title={qp.moveDownAria}
                        onclick={() => quickPeqStore.moveDown(profile.id)}
                        class={`studio-focus-ring inline-flex items-center justify-center rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg text-studio-muted transition-colors ${iconBtnSize} ${
                          isLast
                            ? 'pointer-events-none cursor-not-allowed opacity-25'
                            : 'cursor-pointer hover:border-studio-muted/55 hover:bg-studio-elevated hover:text-studio-ink'
                        }`}
                      >
                        <ArrowDown class="h-3.5 w-3.5" />
                      </button>

                      <button
                        type="button"
                        data-testid="quick-peq-rename-btn"
                        aria-label={qp.renameAria}
                        title={qp.renameAria}
                        onclick={() => startRename(profile)}
                        class={`studio-focus-ring inline-flex cursor-pointer items-center justify-center rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg text-studio-muted transition-colors hover:border-studio-muted/55 hover:bg-studio-elevated hover:text-studio-ink ${iconBtnSize}`}
                      >
                        <Pencil class="h-3.5 w-3.5" />
                      </button>

                      <button
                        type="button"
                        data-testid="quick-peq-workbench-btn"
                        disabled={isOtaLocked}
                        aria-label={qp.editWorkbenchAria}
                        title={isOtaLocked ? qp.otaLockedTooltip : qp.editWorkbenchAria}
                        onclick={() => {
                          if (isOtaLocked) return;
                          confirmDeleteId = null;
                          onEditInWorkbench(profile);
                          onOpenChange(false);
                        }}
                        class={`studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg text-studio-muted transition-colors hover:border-accent-amber/50 hover:text-accent-amber ${iconBtnSize}`}
                      >
                        <SlidersHorizontal class="h-3.5 w-3.5" />
                      </button>

                      <button
                        type="button"
                        data-testid="quick-peq-delete-btn"
                        aria-label={qp.deleteAria}
                        title={qp.deleteAria}
                        onclick={() => {
                          cancelRename();
                          confirmDeleteId = profile.id;
                        }}
                        class={`studio-focus-ring inline-flex cursor-pointer items-center justify-center rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg text-studio-subtle transition-colors hover:border-accent-rose/45 hover:bg-accent-rose/12 hover:text-accent-rose ${iconBtnSize}`}
                      >
                        <Trash2 class="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </section>
{/snippet}

{#snippet addSection()}
  <section
    aria-label={qp.addSectionTitle}
    class="space-y-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/70 p-3.5"
  >
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h4 class="text-xs font-semibold tracking-tight text-studio-ink">{qp.addSectionTitle}</h4>
      {#if !quickPeqStore.canAddMore}
        <span
          data-testid="quick-peq-capacity-full-badge"
          class="inline-flex items-center rounded-full border border-accent-amber/50 bg-accent-amber/12 px-2 py-0.5 text-[10.5px] font-medium text-accent-amber"
        >
          {qp.capacityFullBadge(QUICK_PEQ_MAX_ITEMS)}
        </span>
      {/if}
    </div>

    <LiquidGlassSegment
      items={SOURCE_TABS}
      value={activeTab}
      layout="equal"
      role="tablist"
      ariaLabel={qp.addSectionTitle}
      slotName="quick-peq-source-tabs"
      accent="cyan"
      trackClass="w-full rounded-full p-0.5 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
      itemClass={`flex items-center justify-center rounded-full px-2 text-xs font-medium ${isMobile ? 'min-h-10 py-2' : 'py-1.5'}`}
      onChange={(next) => {
        activeTab = next;
        formError = null;
      }}
    >
      {#snippet item({ item: entry, active })}
        <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>{tabLabel(entry.id)}</span>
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
          {qp.workbenchSummary(workbenchActiveCount, workbenchPayload.preGainDb.toFixed(1))}
        </p>
        <div class="flex flex-wrap items-center gap-2">
          <input
            type="text"
            maxlength={QUICK_PEQ_NAME_MAX_LEN}
            bind:value={draftName}
            oninput={() => { formError = null; }}
            placeholder={qp.namePlaceholder}
            aria-label={qp.namePlaceholder}
            data-testid="quick-peq-name-input"
            class={`studio-focus-ring min-w-[180px] flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-3 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none ${isMobile ? 'min-h-10 py-2.5' : 'py-2'}`}
          />
          <button
            type="submit"
            disabled={!quickPeqStore.canAddMore}
            title={!quickPeqStore.canAddMore ? qp.errors.limitReached(QUICK_PEQ_MAX_ITEMS) : undefined}
            data-testid="quick-peq-save-draft-btn"
            class={`studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 text-xs font-semibold text-studio-on-accent ${isMobile ? 'min-h-10 py-2.5' : 'py-2'}`}
          >
            <Plus class="h-3.5 w-3.5" />
            <span>{qp.saveCurrentButton}</span>
          </button>
        </div>
      </form>
    {:else if activeTab === 'curated'}
      <div data-testid="quick-peq-curated-list" class="grid grid-cols-1 gap-2 sm:grid-cols-2">
        {#each curatedRows as { preset, pinned, displayName, meta } (preset.id)}
          {@render sourcePresetCard(
            'curated',
            displayName,
            meta,
            meta,
            pinned,
            'quick-peq-curated-toggle-btn',
            () => handleToggleSource('curated', preset, displayName),
          )}
        {/each}
      </div>
    {:else if favoritePresets.length === 0}
      <div class="space-y-2.5 rounded-[var(--studio-radius-inner)] border border-dashed border-[var(--studio-card-border)] px-3 py-4 text-center">
        <p class="text-xs text-studio-muted">{qp.favoritesEmptyHint}</p>
        <button
          type="button"
          disabled={isOtaLocked}
          onclick={() => {
            if (isOtaLocked) return;
            deviceStore.setCommunityScope('favorites');
            if (deviceStore.navigateSection('eq_community')) onOpenChange(false);
          }}
          class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          <Star class="h-3.5 w-3.5 text-accent-amber" />
          <span>{qp.goToCommunityFavorites}</span>
        </button>
      </div>
    {:else}
      <div data-testid="quick-peq-favorites-list" class="grid grid-cols-1 gap-2 sm:grid-cols-2">
        {#each favoriteRows as { preset, pinned, meta } (preset.id)}
          {@render sourcePresetCard(
            'favorite',
            preset.title,
            meta,
            preset.author,
            pinned,
            'quick-peq-favorite-toggle-btn',
            () => handleToggleSource('community', preset),
          )}
        {/each}
      </div>
    {/if}

    {#if formError}
      <div
        role="alert"
        data-testid="quick-peq-form-error"
        class="flex items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-accent-rose/45 bg-accent-rose/10 px-2.5 py-1.5 text-[11px] text-accent-rose"
      >
        <AlertCircle class="h-3.5 w-3.5 shrink-0" />
        <span>{formError}</span>
      </div>
    {/if}
  </section>
{/snippet}

<AppModal
  {open}
  {onOpenChange}
  maxWidth="2xl"
  testId="quick-peq-manager-modal"
  title={qp.modalTitle}
  subtitle={qp.modalSubtitle}
>
  {#snippet icon()}
    <Waves class="h-5 w-5 text-accent-cyan" />
  {/snippet}

  <div role="presentation" onkeydown={handleModalKeydown} class="space-y-4">
    {#if isOtaLocked}
      <div
        role="status"
        data-testid="quick-peq-ota-banner"
        class="flex items-center gap-2 rounded-[var(--studio-radius-inner)] border border-accent-amber/50 bg-accent-amber/12 px-3 py-2 text-xs text-accent-amber"
      >
        <AlertTriangle class="h-4 w-4 shrink-0" />
        <span>{qp.otaLockedBanner}</span>
      </div>
    {:else if !canWriteHardware}
      <div
        role="status"
        data-testid="quick-peq-offline-banner"
        class="flex items-center gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 px-3 py-2 text-xs text-studio-muted"
      >
        <Info class="h-4 w-4 shrink-0 text-accent-cyan" />
        <span>{qp.offlineBanner}</span>
      </div>
    {/if}

    {#if savedRows.length > 0}
      {@render savedSection()}
      {@render addSection()}
    {:else}
      {@render addSection()}
      {@render savedSection()}
    {/if}
  </div>

  {#snippet footer()}
    <div class="flex w-full items-center justify-between gap-3">
      <span class="font-mono text-[11px] text-studio-subtle tabular-nums">
        {qp.footerCount(quickPeqStore.count, QUICK_PEQ_MAX_ITEMS)}
      </span>
      <button
        type="button"
        data-testid="quick-peq-close-btn"
        onclick={() => onOpenChange(false)}
        class={`studio-btn-secondary studio-focus-ring rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${isMobile ? 'min-h-10 py-2' : 'py-1.5'}`}
      >
        {qp.closeButton}
      </button>
    </div>
  {/snippet}
</AppModal>

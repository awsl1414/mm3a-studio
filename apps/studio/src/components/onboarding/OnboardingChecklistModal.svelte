<script lang="ts">
import { ArrowRight, BookOpen, Check, Compass, ListChecks } from '@lucide/svelte';
import { resolveChecklistItems } from '../../lib/onboarding/checklist';
import type { ResolvedChecklistItem } from '../../lib/onboarding/types';
import {
  deviceStore,
  eqWorkbenchStore,
  i18nStore,
  onboardingStore,
  otaStore,
  quickPeqStore,
} from '../../lib/stores';
import { glossaryStore } from '../../lib/stores/glossary.svelte';
import { AppModal } from '../ui';

let copy = $derived(i18nStore.m.onboarding.hub);
let isOtaLocked = $derived(otaStore.isOtaLocked || deviceStore.isOtaLocked);

let checklistItems = $derived(
  resolveChecklistItems(
    {
      supportsTray: deviceStore.extendedPlatform.supportsTray,
      isOnline: deviceStore.isOnline,
      firmwareTrack: deviceStore.snapshot.firmwareTrack,
      hasEqActivity:
        eqWorkbenchStore.dirty ||
        eqWorkbenchStore.previewSourceLabel !== null ||
        quickPeqStore.count > 0,
      visitedSections: onboardingStore.visitedSectionSet,
      hasCustomizedAppearance: onboardingStore.hasCustomizedAppearance,
      hasUsedDesktopExtras: onboardingStore.hasUsedDesktopExtras,
    },
    onboardingStore.completedChecklistSet,
  ),
);

let completedCount = $derived(checklistItems.filter((item) => item.completed).length);
let progressPercent = $derived(
  checklistItems.length > 0 ? Math.round((completedCount / checklistItems.length) * 100) : 0,
);

function handleNavigateItem(item: ResolvedChecklistItem): void {
  if (isOtaLocked) return;
  onboardingStore.closeChecklist();
  deviceStore.navigateSection(item.targetSection);
  if (item.id === 'connect_speaker' && !deviceStore.isOnline) {
    void deviceStore.refreshSnapshot();
  }
}

function handleReopenWelcome(): void {
  if (isOtaLocked) return;
  onboardingStore.openWelcome(0);
}

function handleOpenGlossary(): void {
  onboardingStore.closeChecklist();
  glossaryStore.openModal();
}
</script>

<AppModal
  open={onboardingStore.checklistOpen}
  onOpenChange={(next) => onboardingStore.setChecklistOpen(next)}
  title={copy.checklistModalTitle}
  subtitle={copy.checklistModalSubtitle}
  maxWidth="lg"
  testId="onboarding-checklist-modal"
>
  {#snippet icon()}
    <div
      class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
    >
      <ListChecks class="h-4 w-4" aria-hidden="true" />
    </div>
  {/snippet}

  <div class="space-y-3">
    <div class="space-y-1.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/75 px-3.5 py-2.5">
      <div class="flex items-center justify-between gap-2 text-xs">
        <span data-testid="checklist-progress-badge" class="font-semibold text-studio-ink">
          {copy.progressBadge(completedCount, checklistItems.length)}
        </span>
        <span class="font-mono text-[11px] text-studio-muted tabular-nums">
          {progressPercent}%
        </span>
      </div>
      <div class="h-1.5 w-full overflow-hidden rounded-full bg-studio-bg">
        <div
          class="h-full rounded-full bg-accent-cyan transition-[width] duration-200"
          style:width={`${progressPercent}%`}
        ></div>
      </div>
    </div>

    <div data-testid="checklist-items-list" class="space-y-2">
      {#each checklistItems as item (item.id)}
        <div
          data-testid={`checklist-item-${item.id}`}
          data-completed={item.completed ? '1' : '0'}
          class={`flex items-start justify-between gap-2.5 rounded-[var(--studio-radius-inner)] border p-3 transition-colors ${
            item.completed
              ? 'border-accent-emerald/35 bg-accent-emerald/6'
              : 'border-[var(--studio-card-border-soft)] bg-studio-surface/85'
          }`}
        >
          <div class="flex min-w-0 flex-1 items-start gap-2.5">
            <button
              type="button"
              data-testid={`checklist-toggle-${item.id}`}
              aria-pressed={item.completed}
              aria-label={copy.checklistToggleAria(copy.checklistItems[item.id].title)}
              onclick={() => void onboardingStore.toggleChecklistItem(item.id)}
              class={`studio-focus-ring mt-0.5 flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full border transition-colors ${
                item.completed
                  ? 'border-accent-emerald bg-accent-emerald text-studio-on-accent'
                  : 'border-[var(--studio-card-border)] bg-studio-bg text-transparent hover:border-accent-cyan'
              }`}
            >
              <Check class="h-3 w-3" aria-hidden="true" />
            </button>

            <div class="min-w-0 space-y-0.5">
              <div class="flex flex-wrap items-center gap-1.5">
                <p
                  class={`text-xs font-semibold ${
                    item.completed ? 'text-studio-muted line-through' : 'text-studio-ink'
                  }`}
                >
                  {copy.checklistItems[item.id].title}
                </p>
                {#if item.completed}
                  <span class="rounded-full bg-accent-emerald/15 px-1.5 py-0.5 text-[10px] font-semibold text-accent-emerald">
                    {copy.checklistDoneBadge}
                  </span>
                {/if}
              </div>
              <p class="text-[11.5px] leading-relaxed text-studio-muted">
                {copy.checklistItems[item.id].desc}
              </p>
            </div>
          </div>

          <button
            type="button"
            data-testid={`checklist-go-${item.id}`}
            disabled={isOtaLocked}
            onclick={() => handleNavigateItem(item)}
            class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-8 shrink-0 cursor-pointer items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/45 hover:text-accent-cyan"
          >
            <span>{copy.checklistGoButton}</span>
            <ArrowRight class="h-3 w-3" aria-hidden="true" />
          </button>
        </div>
      {/each}
    </div>
  </div>

  {#snippet footer()}
    <div class="flex w-full flex-wrap items-center justify-between gap-2">
      <button
        type="button"
        data-testid="checklist-reopen-welcome-btn"
        disabled={isOtaLocked}
        onclick={handleReopenWelcome}
        class="studio-focus-ring studio-disabled-surface inline-flex cursor-pointer items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium text-accent-cyan transition-colors hover:bg-accent-cyan/10"
      >
        <Compass class="h-3.5 w-3.5" aria-hidden="true" />
        <span>{copy.checklistOpenWelcomeLink}</span>
      </button>

      <button
        type="button"
        data-testid="checklist-open-glossary-btn"
        onclick={handleOpenGlossary}
        class="studio-btn-secondary studio-focus-ring inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
      >
        <BookOpen class="h-3.5 w-3.5 text-accent-cyan" aria-hidden="true" />
        <span>{copy.checklistOpenGlossaryLink}</span>
      </button>
    </div>
  {/snippet}
</AppModal>

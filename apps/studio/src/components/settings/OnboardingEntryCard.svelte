<script lang="ts">
import { Compass, ListChecks, RotateCcw } from '@lucide/svelte';
import { resolveChecklistItems } from '../../lib/onboarding/checklist';
import {
  deviceStore,
  eqWorkbenchStore,
  onboardingStore,
  otaStore,
  quickPeqStore,
  toastStore,
} from '../../lib/stores';
import { useViewI18n } from '../../lib/view-active-context';
import { SectionCard } from '../ui';

const viewI18n = useViewI18n();
let copy = $derived(viewI18n.m.onboarding.hub);
let isOtaLocked = $derived(otaStore.isOtaLocked || deviceStore.isOtaLocked);
let dismissedCount = $derived(onboardingStore.dismissedGuideCount);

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

async function handleRestoreAllGuides(): Promise<void> {
  if (dismissedCount === 0) return;
  const ok = await onboardingStore.restoreAllGuides();
  if (ok) {
    toastStore.push({
      tone: 'info',
      content: { kind: 'raw', text: copy.guidesRestoredNotice },
      dedupeKey: 'onboarding:guides-restored',
    });
  }
}
</script>

<SectionCard
  headingLevel="h2"
  title={copy.settingsCardTitle}
  subtitle={copy.settingsCardSubtitle}
  testId="onboarding-entry-card"
>
  {#snippet icon()}
    <div
      class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
    >
      <Compass class="h-4 w-4" aria-hidden="true" />
    </div>
  {/snippet}

  {#snippet headerRight()}
    <span
      data-testid="settings-onboarding-progress"
      class="shrink-0 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-surface px-2.5 py-0.5 font-mono text-[11px] font-semibold text-studio-muted tabular-nums"
    >
      {copy.progressBadge(completedCount, checklistItems.length)}
    </span>
  {/snippet}

  <div class="grid grid-cols-1 gap-2 sm:grid-cols-3">
    <button
      type="button"
      data-testid="settings-reopen-welcome-btn"
      disabled={isOtaLocked}
      onclick={() => onboardingStore.openWelcome(0)}
      class="studio-btn-glass studio-focus-ring studio-disabled-surface flex min-h-11 w-full cursor-pointer items-center justify-center gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface px-3 py-2 text-xs font-semibold text-studio-ink transition-colors hover:border-accent-cyan/45 hover:bg-studio-elevated/80"
    >
      <Compass class="h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
      <span class="truncate">{copy.reopenWelcomeButton}</span>
    </button>

    <button
      type="button"
      data-testid="settings-open-checklist-btn"
      onclick={() => onboardingStore.openChecklist()}
      class="studio-btn-glass studio-focus-ring flex min-h-11 w-full cursor-pointer items-center justify-center gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface px-3 py-2 text-xs font-semibold text-studio-ink transition-colors hover:border-accent-amber/45 hover:bg-studio-elevated/80"
    >
      <ListChecks class="h-3.5 w-3.5 shrink-0 text-accent-amber" aria-hidden="true" />
      <span class="truncate">{copy.openChecklistButton}</span>
    </button>

    <button
      type="button"
      data-testid="settings-restore-guides-btn"
      disabled={dismissedCount === 0}
      onclick={() => void handleRestoreAllGuides()}
      class="studio-btn-glass studio-focus-ring studio-disabled-surface flex min-h-11 w-full cursor-pointer items-center justify-center gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface px-3 py-2 text-xs font-semibold text-studio-ink transition-colors hover:border-accent-cyan/45 hover:bg-studio-elevated/80"
    >
      <RotateCcw class="h-3.5 w-3.5 shrink-0 text-studio-subtle" aria-hidden="true" />
      <span class="truncate">
        {dismissedCount > 0
          ? copy.restoreGuidesButton(dismissedCount)
          : copy.allGuidesVisibleButton}
      </span>
    </button>
  </div>
</SectionCard>

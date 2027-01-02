<script lang="ts">
import { BookOpen, Compass } from '@lucide/svelte';
import { resolveChecklistItems } from '../../lib/onboarding/checklist';
import {
  deviceStore,
  eqWorkbenchStore,
  i18nStore,
  onboardingStore,
  quickPeqStore,
  themeStore,
} from '../../lib/stores';
import { glossaryStore } from '../../lib/stores/glossary.svelte';

let m = $derived(i18nStore.m);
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
let showProgressDot = $derived(
  !themeStore.pureMonitorMode &&
    onboardingStore.hydrated &&
    checklistItems.some((item) => !item.completed),
);
</script>

<!-- 严格保持 h-8 (32 px) 等高双段槽位，确保全 14 视图侧栏高度零位移 -->
<div
  data-testid="sidebar-help-split-bar"
  class="grid h-8 w-full shrink-0 grid-cols-2 divide-x divide-[var(--studio-card-border-soft)] overflow-hidden rounded-xl border border-[var(--studio-card-border-soft)] bg-studio-bg/55"
>
  <button
    type="button"
    data-testid="sidebar-onboarding-shortcut"
    onclick={() => onboardingStore.openChecklist()}
    title={m.onboarding.hub.sidebarGuideTooltip}
    aria-label={m.onboarding.hub.sidebarGuideTooltip}
    class="group studio-focus-ring flex h-full min-w-0 cursor-pointer items-center justify-center gap-1.5 px-2 text-[11.5px] font-medium text-studio-muted transition-colors duration-150 hover:bg-studio-elevated/55 hover:text-studio-ink"
  >
    <Compass
      class="h-3.5 w-3.5 shrink-0 text-accent-cyan/85 transition-colors group-hover:text-accent-cyan"
      aria-hidden="true"
    />
    <span class="truncate">{m.onboarding.hub.sidebarGuideLabel}</span>
    {#if showProgressDot}
      <span
        data-testid="sidebar-onboarding-dot"
        aria-hidden="true"
        class="h-1.5 w-1.5 shrink-0 rounded-full bg-accent-cyan"
      ></span>
    {/if}
  </button>

  <button
    type="button"
    data-testid="sidebar-glossary-shortcut"
    onclick={() => glossaryStore.openModal()}
    title={m.settings.glossary.shortcutTooltip}
    aria-label={m.settings.glossary.shortcutTooltip}
    class="group studio-focus-ring flex h-full min-w-0 cursor-pointer items-center justify-center gap-1.5 px-2 text-[11.5px] font-medium text-studio-muted transition-colors duration-150 hover:bg-studio-elevated/55 hover:text-studio-ink"
  >
    <BookOpen
      class="h-3.5 w-3.5 shrink-0 text-accent-cyan/85 transition-colors group-hover:text-accent-cyan"
      aria-hidden="true"
    />
    <span class="truncate">{m.settings.glossary.shortcutLabel}</span>
  </button>
</div>

<script lang="ts">
import { AudioLines, BookOpen, Lightbulb, Search, Sparkles, X } from '@lucide/svelte';
import { Dialog } from 'bits-ui';
import {
  countGlossaryMatches,
  filterGlossaryTerms,
  GLOSSARY_CATEGORIES,
  GLOSSARY_CATEGORY_COUNTS,
  type GlossaryCategoryId,
  getGlossaryTermCopy,
} from '../lib/glossary/terms';
import { deviceStore, i18nStore, onboardingStore } from '../lib/stores';
import { glossaryStore } from '../lib/stores/glossary.svelte';
import { nativeIosTabBarStore } from '../lib/stores/native-ios-tabbar.svelte';
import LiquidGlassSegment from './ui/LiquidGlassSegment.svelte';
import MobileBottomSheet from './ui/MobileBottomSheet.svelte';

const CATEGORY_ITEMS: ReadonlyArray<{ id: GlossaryCategoryId }> = GLOSSARY_CATEGORIES.map((id) => ({
  id,
}));

let copy = $derived(i18nStore.m.settings.glossary);
let closeLabel = $derived(i18nStore.m.common.actions.closeDialogAriaLabel);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let activeCategory = $derived(glossaryStore.activeCategory);
let searchQuery = $derived(glossaryStore.searchQuery);
let matchCounts = $derived(countGlossaryMatches(searchQuery));
let localizedEntries = $derived(
  filterGlossaryTerms(activeCategory, searchQuery).map((entry) => ({
    entry,
    text: getGlossaryTermCopy(entry, i18nStore.locale),
  })),
);
let totalInCategory = $derived(GLOSSARY_CATEGORY_COUNTS[activeCategory]);
let otherCategory = $derived<GlossaryCategoryId>(
  activeCategory === 'audio_basics' ? 'app_features' : 'audio_basics',
);
let otherCategoryMatches = $derived(matchCounts[otherCategory]);

// 移动端分支已由 MobileBottomSheet 负责避让；此处仅覆盖非移动分支，确保精确对称入栈一次
$effect(() => {
  if (!glossaryStore.open || isMobileFormFactor) return;
  nativeIosTabBarStore.pushModalSuppression();
  return () => nativeIosTabBarStore.popModalSuppression();
});

function handleWindowKeydown(event: KeyboardEvent): void {
  if (glossaryStore.open && event.key === 'Escape') {
    event.preventDefault();
    glossaryStore.close();
  }
}
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#snippet glossaryControls()}
  <!-- 即时搜索框 -->
  <div class="relative flex items-center">
    <Search
      class="pointer-events-none absolute left-3 h-3.5 w-3.5 text-studio-subtle"
      aria-hidden="true"
    />
    <input
      type="search"
      data-testid="glossary-search-input"
      value={searchQuery}
      oninput={(e) => glossaryStore.setSearchQuery(e.currentTarget.value)}
      placeholder={copy.searchPlaceholder}
      aria-label={copy.searchAriaLabel}
      class="studio-focus-ring min-h-11 w-full rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-bg py-2 pr-10 pl-9 text-xs text-studio-ink placeholder:text-studio-subtle sm:min-h-9"
    />
    {#if searchQuery.length > 0}
      <button
        type="button"
        data-testid="glossary-search-clear"
        aria-label={copy.clearSearchAriaLabel}
        onclick={() => glossaryStore.clearSearch()}
        class="studio-focus-ring absolute right-1 flex min-h-9 min-w-9 cursor-pointer items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-surface hover:text-studio-ink sm:min-h-7 sm:min-w-7"
      >
        <X class="h-3.5 w-3.5" />
      </button>
    {/if}
  </div>

  <!-- 两大分类分段切换（实时显示各自匹配数） -->
  <div data-testid="glossary-category-tabs" class="w-full">
    <LiquidGlassSegment
      items={CATEGORY_ITEMS}
      value={activeCategory}
      layout="equal"
      role="tablist"
      ariaLabel={copy.categoryTabsAriaLabel}
      slotName="glossary-category-tabs"
      accent="cyan"
      class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
      trackClass="gap-1 p-1"
      itemClass="flex min-h-11 items-center justify-center gap-1.5 rounded-full px-2.5 py-1.5 text-xs font-semibold sm:min-h-[38px] sm:px-3"
      onChange={(next) => glossaryStore.selectCategory(next)}
    >
      {#snippet item({ item: entry, active })}
        <span class={`shrink-0 ${active ? 'text-accent-cyan' : 'text-studio-subtle'}`}>
          {#if entry.id === 'audio_basics'}
            <AudioLines class="h-3.5 w-3.5" />
          {:else}
            <Sparkles class="h-3.5 w-3.5" />
          {/if}
        </span>
        <span class={`min-w-0 truncate ${active ? 'text-studio-ink' : 'text-studio-muted'}`}>
          {copy.categories[entry.id]}
        </span>
        <span
          data-testid={`glossary-tab-count-${entry.id}`}
          class={`shrink-0 rounded-full px-1.5 py-0.5 font-mono text-[10px] font-semibold tabular-nums ${
            active
              ? 'bg-accent-cyan/18 text-accent-cyan'
              : 'bg-studio-bg text-studio-subtle'
          }`}
        >
          {matchCounts[entry.id]}
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </div>
{/snippet}

{#snippet glossaryTermList()}
  {#if localizedEntries.length > 0}
    {#each localizedEntries as { entry, text } (entry.id)}
      <article
        data-testid="glossary-term-card"
        data-term-id={entry.id}
        data-term-category={entry.category}
        class="space-y-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 p-3.5"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h3 class="min-w-0 break-words text-[13.5px] font-bold tracking-tight text-studio-ink">
            {text.term}
          </h3>
          {#if text.badge}
            <span class="shrink-0 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2 py-0.5 font-mono text-[10px] font-semibold text-studio-muted">
              {text.badge}
            </span>
          {/if}
        </div>

        <div
          class={`rounded-[var(--studio-radius-control)] border px-3 py-2 text-xs leading-relaxed ${
            entry.category === 'audio_basics'
              ? 'border-accent-cyan/30 bg-accent-cyan/8 text-studio-ink'
              : 'border-accent-amber/30 bg-accent-amber/8 text-studio-ink'
          }`}
        >
          <span
            class={`mr-1.5 font-semibold ${
              entry.category === 'audio_basics' ? 'text-accent-cyan' : 'text-accent-amber'
            }`}
          >
            {copy.oneLinerLabel}
          </span>
          <span class="break-words">{text.oneLiner}</span>
        </div>

        <p class="break-words text-xs leading-relaxed text-studio-muted">
          {text.detail}
        </p>

        {#if text.tip}
          <div class="flex items-start gap-2 rounded-[var(--studio-radius-control)] bg-studio-bg/75 px-3 py-2 text-[11.5px] leading-relaxed text-studio-muted">
            <Lightbulb class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber" aria-hidden="true" />
            <p class="min-w-0 flex-1 break-words">
              <span class="mr-1 font-semibold text-studio-ink">{copy.tipLabel}</span>
              <span>{text.tip}</span>
            </p>
          </div>
        {/if}
      </article>
    {/each}
  {:else}
    <div
      data-testid="glossary-empty-state"
      class="flex flex-col items-center justify-center gap-3 rounded-[var(--studio-radius-inner)] border border-dashed border-studio-border bg-studio-surface/70 px-4 py-10 text-center"
    >
      <div class="space-y-1">
        <p class="text-sm font-semibold text-studio-ink">{copy.emptyTitle}</p>
        <p class="text-xs leading-relaxed text-studio-muted">{copy.emptyDesc}</p>
      </div>
      <div class="flex flex-wrap items-center justify-center gap-2">
        {#if otherCategoryMatches > 0}
          <button
            type="button"
            data-testid="glossary-switch-other-category"
            onclick={() => glossaryStore.selectCategory(otherCategory)}
            class="studio-btn-primary studio-focus-ring min-h-11 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent sm:min-h-8"
          >
            {copy.switchCategoryHint(copy.categories[otherCategory], otherCategoryMatches)}
          </button>
        {/if}
        <button
          type="button"
          data-testid="glossary-empty-clear-btn"
          onclick={() => glossaryStore.clearSearch()}
          class="studio-btn-secondary studio-focus-ring min-h-11 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-4 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated sm:min-h-8"
        >
          {copy.clearSearchButton}
        </button>
      </div>
    </div>
  {/if}
{/snippet}

{#snippet glossaryCountBar()}
  <span class="truncate font-medium text-studio-ink">{copy.categories[activeCategory]}</span>
  <div class="flex shrink-0 items-center gap-2.5">
    {#if searchQuery.length === 0}
      <button
        type="button"
        data-testid="glossary-open-onboarding-link"
        onclick={() => {
          glossaryStore.close();
          onboardingStore.openChecklist();
        }}
        class="studio-focus-ring cursor-pointer rounded-full px-1.5 py-0.5 text-[11px] font-medium text-accent-cyan transition-colors hover:bg-accent-cyan/10"
      >
        {i18nStore.m.onboarding.hub.glossaryFooterOnboardingLink}
      </button>
    {/if}
    <span class="shrink-0 font-mono tabular-nums">
      {copy.termCountBadge(localizedEntries.length, totalInCategory)}
    </span>
  </div>
{/snippet}

{#if glossaryStore.open}
  {#if isMobileFormFactor}
    <MobileBottomSheet
      open={glossaryStore.open}
      onOpenChange={(next) => glossaryStore.setOpen(next)}
      title={copy.modalTitle}
      subtitle={copy.modalSubtitle}
      closeAriaLabel={closeLabel}
      testId="glossary-modal"
      maxWidth="lg"
      heightClass="h-[86dvh]"
    >
      {#snippet icon()}
        <div class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
          <BookOpen class="h-4 w-4" />
        </div>
      {/snippet}

      <div class="sticky top-0 z-10 -mx-4 space-y-3 border-b border-[var(--studio-card-border-soft)] bg-studio-panel px-4 pt-0.5 pb-3 sm:-mx-5 sm:px-5">
        {@render glossaryControls()}
      </div>

      <div data-testid="glossary-term-list" class="space-y-2.5 pt-1">
        {@render glossaryTermList()}
      </div>

      {#snippet footer()}
        <div class="flex w-full items-center justify-between gap-2 text-[11px] text-studio-muted">
          {@render glossaryCountBar()}
        </div>
      {/snippet}
    </MobileBottomSheet>
  {:else}
    <Dialog.Root open={glossaryStore.open} onOpenChange={(next) => glossaryStore.setOpen(next)}>
      <Dialog.Portal>
        <Dialog.Overlay
          data-testid="glossary-modal-overlay"
          class="studio-modal-overlay fixed inset-0 z-50 bg-black/55 backdrop-blur-sm"
        />
        <Dialog.Content
          data-testid="glossary-modal"
          data-ui-primitive="app-modal"
          tabindex={-1}
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            (e.currentTarget as HTMLElement | null)?.focus({ preventScroll: true });
          }}
          escapeKeydownBehavior="close"
          interactOutsideBehavior="close"
          class="studio-modal-panel studio-surface-glass studio-glass-floating fixed top-1/2 left-1/2 z-50 flex max-h-[88dvh] w-[calc(100vw-1rem)] max-w-2xl -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel text-studio-ink shadow-2xl outline-none sm:w-[calc(100vw-2rem)]"
        >
          <!-- 顶部固定标题、检索框与双分类导航 -->
          <div class="shrink-0 space-y-3 border-b border-[var(--studio-card-border-soft)] px-4 pt-4 pb-3.5 sm:px-5 sm:pt-5">
            <div class="flex items-start justify-between gap-3">
              <div class="flex min-w-0 items-start gap-2.5">
                <div class="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
                  <BookOpen class="h-4 w-4" />
                </div>
                <div class="min-w-0 space-y-0.5">
                  <Dialog.Title class="break-words text-sm font-bold tracking-tight text-studio-ink">
                    {copy.modalTitle}
                  </Dialog.Title>
                  <Dialog.Description class="break-words text-xs leading-relaxed text-studio-muted">
                    {copy.modalSubtitle}
                  </Dialog.Description>
                </div>
              </div>

              <Dialog.Close
                data-testid="glossary-modal-close"
                aria-label={closeLabel}
                class="studio-focus-ring flex min-h-11 min-w-11 shrink-0 cursor-pointer items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-surface hover:text-studio-ink sm:min-h-8 sm:min-w-8"
              >
                <X class="h-4 w-4" />
              </Dialog.Close>
            </div>

            {@render glossaryControls()}
          </div>

          <!-- 词条卡片滚动列表 -->
          <div
            data-testid="glossary-term-list"
            class="min-h-0 flex-1 space-y-2.5 overflow-x-hidden overflow-y-auto overscroll-contain px-4 py-3.5 sm:px-5"
          >
            {@render glossaryTermList()}
          </div>

          <!-- 底部安全区与当前条数提示 -->
          <div class="flex shrink-0 items-center justify-between gap-2 border-t border-[var(--studio-card-border-soft)] bg-studio-surface/65 px-4 pt-2.5 pb-[max(0.625rem,env(safe-area-inset-bottom))] text-[11px] text-studio-muted sm:px-5">
            {@render glossaryCountBar()}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  {/if}
{/if}

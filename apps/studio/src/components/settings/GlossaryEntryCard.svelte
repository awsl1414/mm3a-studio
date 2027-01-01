<script lang="ts">
import { AudioLines, BookOpen, ChevronRight, Sparkles } from '@lucide/svelte';
import { GLOSSARY_CATEGORY_COUNTS } from '../../lib/glossary/terms';
import { glossaryStore } from '../../lib/stores/glossary.svelte';
import { useViewI18n } from '../../lib/view-active-context';
import { SectionCard } from '../ui';

const viewI18n = useViewI18n();
let copy = $derived(viewI18n.m.settings.glossary);
</script>

<SectionCard
  headingLevel="h2"
  title={copy.cardTitle}
  subtitle={copy.cardSubtitle}
  testId="glossary-entry-card"
>
  {#snippet icon()}
    <div class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
      <BookOpen class="h-4 w-4" />
    </div>
  {/snippet}

  <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
    <button
      type="button"
      data-testid="glossary-open-audio-basics"
      onclick={() => glossaryStore.openModal('audio_basics')}
      class="studio-btn-glass studio-focus-ring flex min-h-11 w-full cursor-pointer items-center justify-between gap-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface px-3.5 py-2.5 text-left transition-colors hover:border-accent-cyan/45 hover:bg-studio-elevated/80"
    >
      <span class="flex min-w-0 items-center gap-2">
        <AudioLines class="h-4 w-4 shrink-0 text-accent-cyan" aria-hidden="true" />
        <span class="truncate text-xs font-semibold text-studio-ink">
          {copy.openAudioBasicsButton(GLOSSARY_CATEGORY_COUNTS.audio_basics)}
        </span>
      </span>
      <ChevronRight class="h-4 w-4 shrink-0 text-studio-subtle" aria-hidden="true" />
    </button>

    <button
      type="button"
      data-testid="glossary-open-app-features"
      onclick={() => glossaryStore.openModal('app_features')}
      class="studio-btn-glass studio-focus-ring flex min-h-11 w-full cursor-pointer items-center justify-between gap-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface px-3.5 py-2.5 text-left transition-colors hover:border-accent-amber/45 hover:bg-studio-elevated/80"
    >
      <span class="flex min-w-0 items-center gap-2">
        <Sparkles class="h-4 w-4 shrink-0 text-accent-amber" aria-hidden="true" />
        <span class="truncate text-xs font-semibold text-studio-ink">
          {copy.openAppFeaturesButton(GLOSSARY_CATEGORY_COUNTS.app_features)}
        </span>
      </span>
      <ChevronRight class="h-4 w-4 shrink-0 text-studio-subtle" aria-hidden="true" />
    </button>
  </div>
</SectionCard>

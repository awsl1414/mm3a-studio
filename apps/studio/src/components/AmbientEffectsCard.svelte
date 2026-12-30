<script lang="ts">
import {
  Ban,
  Check,
  Flower2,
  Gift,
  Info,
  Music,
  PartyPopper,
  Snowflake,
  Sparkles,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { ALL_FESTIVAL_IDS } from '../lib/easter-eggs';
import { ambientStore, i18nStore, themeStore } from '../lib/stores';
import type { AmbientEffectIntensity, AmbientVisualEffect, FestivalId } from '../lib/types';
import StudioSwitch from './StudioSwitch.svelte';
import {
  LiquidCardSelector,
  LiquidGlassSegment,
  SectionCard,
  SettingRow,
  StatusBanner,
} from './ui';

const EFFECT_IDS: readonly AmbientVisualEffect[] = [
  'off',
  'snowfall',
  'sakura-petals',
  'starlight-aurora',
  'soundwave-fireflies',
  'festive-seasonal',
];

const INTENSITY_ITEMS: ReadonlyArray<{ id: AmbientEffectIntensity }> = [
  { id: 'subtle' },
  { id: 'balanced' },
  { id: 'vivid' },
];

let reducedMotion = $state(false);
let selectedPreviewFestival = $state<FestivalId>(
  ambientStore.previewFestivalOverride ?? ambientStore.detectedFestival ?? 'christmas',
);

let m = $derived(i18nStore.m);
let copy = $derived(m.settings.ambient);

let isSuppressed = $derived(
  ambientStore.isEffectivelySuppressed(themeStore.pureMonitorMode, reducedMotion),
);

let modeCards = $derived(
  EFFECT_IDS.map((id) => ({
    id,
    name: copy.modes[id].name,
    desc: copy.modes[id].desc,
  })),
);

let headerBadgeText = $derived.by(() => {
  if (ambientStore.activeFestival) {
    return copy.activeFestivalBadge(m.easterEggs.festivals[ambientStore.activeFestival].name);
  }
  if (ambientStore.effect === 'off') {
    return copy.defaultOffBadge;
  }
  return copy.modes[ambientStore.effect].name;
});

let headerBadgeActive = $derived(
  ambientStore.effect !== 'off' || ambientStore.activeFestival !== null,
);

$effect(() => {
  if (ambientStore.previewFestivalOverride) {
    selectedPreviewFestival = ambientStore.previewFestivalOverride;
  }
});

function handleFestivalSelectChange(event: Event): void {
  const next = (event.currentTarget as HTMLSelectElement).value as FestivalId;
  selectedPreviewFestival = next;
  ambientStore.setPreviewFestivalOverride(next);
}

function handleTriggerFestivalDrop(): void {
  if (isSuppressed) return;
  ambientStore.setPreviewFestivalOverride(selectedPreviewFestival);
  ambientStore.triggerFestivalDropShower(selectedPreviewFestival);
}

function handleLaunchFireworks(): void {
  if (isSuppressed) return;
  const variant = selectedPreviewFestival === 'christmas' ? 'gift' : 'festival';
  ambientStore.triggerCelebrationBurst(undefined, undefined, variant, selectedPreviewFestival);
}

onMount(() => {
  const mq =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)')
      : null;
  reducedMotion = mq?.matches ?? false;
  const onMotionChange = (event: MediaQueryListEvent): void => {
    reducedMotion = event.matches;
  };
  mq?.addEventListener('change', onMotionChange);
  return () => {
    mq?.removeEventListener('change', onMotionChange);
  };
});
</script>

<SectionCard
  headingLevel="h2"
  title={copy.title}
  subtitle={copy.subtitle}
  class="space-y-4"
>
  {#snippet icon()}
    <div
      class="flex h-9 w-9 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
    >
      <Sparkles class="h-4 w-4" />
    </div>
  {/snippet}

  {#snippet headerRight()}
    <span
      data-testid="ambient-status-badge"
      class={`studio-glass-pill inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium ${
        headerBadgeActive
          ? 'border-accent-cyan/40 text-accent-cyan'
          : 'border-studio-border text-studio-muted'
      }`}
    >
      <span
        class={`h-1.5 w-1.5 rounded-full ${
          headerBadgeActive ? 'bg-accent-cyan' : 'bg-studio-subtle'
        }`}
      ></span>
      <span>{headerBadgeText}</span>
    </span>
  {/snippet}

  {#if themeStore.pureMonitorMode}
    <StatusBanner variant="info" compact>
      {#snippet icon()}
        <Info class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      {copy.suppressedPureMonitor}
    </StatusBanner>
  {:else if reducedMotion}
    <StatusBanner variant="info" compact>
      {#snippet icon()}
        <Info class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      {copy.suppressedReducedMotion}
    </StatusBanner>
  {/if}

  <!-- 6 档全屏氛围模式选择 -->
  <div class="space-y-2">
    <div class="text-xs font-medium text-studio-muted">{copy.modeLabel}</div>
    <LiquidCardSelector
      items={modeCards}
      value={ambientStore.effect}
      accent="cyan"
      columnsClass="grid-cols-2 sm:grid-cols-3"
      cardClass="items-start p-3 text-left"
      ariaLabel={copy.modeLabel}
      dataAttrName="data-ambient-effect-id"
      slotName="settings-ambient-effect"
      onSelect={(id) => ambientStore.setEffect(id as AmbientVisualEffect)}
    >
      {#snippet renderItem(card, selected)}
        <div class="mb-2 flex w-full items-center justify-between gap-2">
          <span
            class={`flex h-7 w-7 items-center justify-center rounded-lg border ${
              selected
                ? 'border-accent-cyan/45 bg-accent-cyan/14 text-accent-cyan'
                : 'border-studio-border-soft bg-studio-bg/80 text-studio-subtle'
            }`}
          >
            {#if card.id === 'off'}
              <Ban class="h-3.5 w-3.5" />
            {:else if card.id === 'snowfall'}
              <Snowflake class="h-3.5 w-3.5" />
            {:else if card.id === 'sakura-petals'}
              <Flower2 class="h-3.5 w-3.5" />
            {:else if card.id === 'starlight-aurora'}
              <Sparkles class="h-3.5 w-3.5" />
            {:else if card.id === 'soundwave-fireflies'}
              <Music class="h-3.5 w-3.5" />
            {:else}
              <Gift class="h-3.5 w-3.5" />
            {/if}
          </span>

          {#if selected}
            <Check class="studio-check-pop h-3.5 w-3.5 shrink-0 text-accent-cyan" />
          {/if}
        </div>

        <div class="text-xs font-semibold text-studio-ink">{card.name}</div>
        <div class="mt-0.5 line-clamp-2 text-[11px] leading-snug text-studio-muted">
          {card.desc}
        </div>
      {/snippet}
    </LiquidCardSelector>
  </div>

  <!-- 3 档特效密度（开启任意模式后展示） -->
  {#if ambientStore.effect !== 'off'}
    <div class="space-y-1.5">
      <div class="text-xs font-medium text-studio-muted">{copy.intensityLabel}</div>
      <LiquidGlassSegment
        items={INTENSITY_ITEMS}
        value={ambientStore.intensity}
        role="radiogroup"
        ariaLabel={copy.intensityLabel}
        slotName="settings-ambient-intensity"
        accent="cyan"
        trackClass="gap-1 p-1"
        itemClass="flex items-center justify-center px-3 py-1.5 text-center"
        onChange={(next) => ambientStore.setIntensity(next)}
      >
        {#snippet item({ item: entry, active })}
          <span class={`text-xs font-medium ${active ? 'text-studio-ink' : 'text-studio-muted'}`}>
            {copy.intensities[entry.id]}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>
  {/if}

  <!-- 节日与互动彩蛋开关 -->
  <SettingRow
    surface="subtle"
    title={copy.festiveToggleTitle}
    description={copy.festiveToggleDesc}
  >
    {#snippet control()}
      <StudioSwitch
        checked={ambientStore.festiveEasterEggsEnabled}
        label={copy.festiveToggleTitle}
        onChange={(checked) => ambientStore.setFestiveEasterEggsEnabled(checked)}
      />
    {/snippet}
  </SettingRow>

  <!-- 15 节日彩蛋互动试玩区 -->
  <div class="space-y-2.5 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3.5">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <span class="text-xs font-semibold text-studio-ink">{copy.previewSectionTitle}</span>
      <span class="text-[11px] text-studio-subtle">{copy.previewHint}</span>
    </div>

    <div class="flex flex-col gap-2.5 sm:flex-row sm:items-end">
      <label class="block min-w-0 flex-1 space-y-1">
        <span class="text-[11px] font-medium text-studio-muted">{copy.previewFestivalLabel}</span>
        <select
          data-testid="ambient-preview-festival-select"
          value={selectedPreviewFestival}
          onchange={handleFestivalSelectChange}
          class="studio-focus-ring w-full rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs text-studio-ink"
        >
          {#each ALL_FESTIVAL_IDS as festivalId (festivalId)}
            <option value={festivalId}>
              {m.easterEggs.festivals[festivalId].name} · {m.easterEggs.festivals[festivalId].dropName}
            </option>
          {/each}
        </select>
      </label>

      <div class="flex shrink-0 flex-wrap items-center gap-2">
        <button
          type="button"
          data-testid="ambient-trigger-drop-btn"
          disabled={isSuppressed}
          onclick={handleTriggerFestivalDrop}
          class="studio-btn-glass studio-disabled-surface studio-focus-ring inline-flex min-h-9 items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          <Gift class="h-3.5 w-3.5 text-accent-rose" />
          <span>{copy.previewFestivalDrop}</span>
        </button>

        <button
          type="button"
          data-testid="ambient-launch-fireworks-btn"
          disabled={isSuppressed}
          onclick={handleLaunchFireworks}
          class="studio-btn-glass studio-disabled-surface studio-focus-ring inline-flex min-h-9 items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          <PartyPopper class="h-3.5 w-3.5 text-accent-amber" />
          <span>{copy.previewFireworks}</span>
        </button>
      </div>
    </div>
  </div>
</SectionCard>

<script lang="ts">
import {
  AlertTriangle,
  Check,
  ChevronDown,
  ChevronUp,
  Sliders,
  Sparkles,
  Volume2,
  X,
} from '@lucide/svelte';
import {
  evaluateVolumeAdaptationAdvice,
  MM3A_CURATED_PRESETS,
  MM3A_PRESET_CATEGORIES,
  type Mm3aCuratedPreset,
  type Mm3aPresetCategory,
  type VolumeAdaptationAdvice,
} from '../../lib/mm3a-peq-presets';
import { deviceStore, eqWorkbenchStore } from '../../lib/stores';
import { useViewI18n } from '../../lib/view-active-context';
import { LiquidGlassSegment } from '../ui';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

type PresetFilterCategory = 'all' | Mm3aPresetCategory;

const CATEGORY_ITEMS: ReadonlyArray<{ id: PresetFilterCategory }> = [
  { id: 'all' },
  ...MM3A_PRESET_CATEGORIES.map((id) => ({ id })),
];

interface Props {
  expanded?: boolean;
}

let { expanded = $bindable(false) }: Props = $props();

const QUICK_COLLAPSED_PRESET_IDS = [
  'mm3a_desktop_minimal_2b',
  'mm3a_near_wall_3b',
  'mm3a_vdsf_reference_8b',
  'mm3a_high_spl_guard_6b',
] as const;

let selectedCategory = $state<PresetFilterCategory>('all');
let dismissedAdvice = $state<VolumeAdaptationAdvice | null>(null);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let sampleRateHz = $derived(deviceStore.snapshot.stream.sampleRateHz);

let filteredPresets = $derived<readonly Mm3aCuratedPreset[]>(
  selectedCategory === 'all'
    ? MM3A_CURATED_PRESETS
    : MM3A_CURATED_PRESETS.filter((preset) => preset.category === selectedCategory),
);

let activePresetCopy = $derived.by(() => {
  const activeId = eqWorkbenchStore.activeCuratedPresetId;
  if (!activeId) return null;
  const items = m.eq.curatedPresets.items as Record<string, { name: string; summary: string }>;
  return items[activeId] ?? null;
});

let volumeAdvice = $derived<VolumeAdaptationAdvice>(
  evaluateVolumeAdaptationAdvice(
    deviceStore.displayedVolume,
    eqWorkbenchStore.effectivePreviewBands,
    eqWorkbenchStore.effectivePreviewPreGainDb,
    sampleRateHz,
    deviceStore.snapshot.masterVolumeMax,
  ),
);

let visibleAdvice = $derived<Exclude<VolumeAdaptationAdvice, 'none'> | null>(
  volumeAdvice !== 'none' && dismissedAdvice !== volumeAdvice ? volumeAdvice : null,
);

let isHighSplAdvice = $derived(visibleAdvice === 'suggest_high_spl');

function getPresetCopy(presetId: string): { name: string; summary: string } {
  const items = m.eq.curatedPresets.items as Record<string, { name: string; summary: string }>;
  return items[presetId] ?? { name: presetId, summary: '' };
}

let presetCards = $derived(
  filteredPresets.map((preset) => ({
    preset,
    copy: getPresetCopy(preset.id),
    isActive: eqWorkbenchStore.activeCuratedPresetId === preset.id,
    volumeTagLabel: m.eq.curatedPresets.volumeTags[preset.volumeBand],
  })),
);

let quickCollapsedPresets = $derived(
  QUICK_COLLAPSED_PRESET_IDS.map((id) => {
    const preset = MM3A_CURATED_PRESETS.find((p) => p.id === id);
    if (!preset) return null;
    return {
      id: preset.id,
      name: getPresetCopy(preset.id).name,
      isActive: eqWorkbenchStore.activeCuratedPresetId === preset.id,
    };
  }).filter((item): item is NonNullable<typeof item> => item !== null),
);

function handleLoadPreset(presetId: string): void {
  eqWorkbenchStore.loadCuratedPreset(presetId);
}

function handleApplyVolumeAdvice(advice: Exclude<VolumeAdaptationAdvice, 'none'>): void {
  const targetPresetId =
    advice === 'suggest_high_spl' ? 'mm3a_high_spl_guard_6b' : 'mm3a_low_vol_precision_6b';
  eqWorkbenchStore.loadCuratedPreset(targetPresetId);
  dismissedAdvice = null;
}
</script>

<section
  data-testid="mm3a-preset-drawer"
  class="min-w-0 space-y-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/72 p-3"
>
  <!-- 顶部单行标题栏 + 折叠态快捷预设胶囊 + 展开切换 -->
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex min-w-0 flex-1 flex-wrap items-center gap-2">
      <div class="flex min-w-0 items-center gap-2">
        <div
          class="flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/12 text-accent-cyan"
        >
          <Sparkles class="h-3.5 w-3.5" />
        </div>
        <h3 class="truncate text-xs font-bold tracking-tight text-studio-ink">
          {m.eq.curatedPresets.title}
        </h3>
        <span
          class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-surface px-2 py-0.5 font-mono text-[10px] font-medium text-studio-muted tabular-nums"
        >
          {MM3A_CURATED_PRESETS.length}
        </span>
        {#if activePresetCopy}
          <span
            title={activePresetCopy.name}
            class="inline-flex max-w-[320px] items-center gap-1 rounded-full border border-accent-cyan/45 bg-accent-cyan/12 px-2 py-0.5 text-[10px] font-semibold text-accent-cyan"
          >
            <Check class="h-2.5 w-2.5 shrink-0" />
            <span class="truncate">{activePresetCopy.name}</span>
          </span>
        {/if}
      </div>

      {#if !expanded}
        <div class="hidden flex-wrap items-center gap-1 sm:flex">
          {#each quickCollapsedPresets as quick (quick.id)}
            <button
              type="button"
              onclick={() => handleLoadPreset(quick.id)}
              aria-pressed={quick.isActive}
              class={`studio-focus-ring rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition-colors ${
                quick.isActive
                  ? 'border-accent-cyan/65 bg-accent-cyan/14 text-accent-cyan'
                  : 'border-[var(--studio-card-border-soft)] bg-studio-surface text-studio-muted hover:border-accent-cyan/45 hover:text-studio-ink'
              }`}
            >
              {quick.name}
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <button
      type="button"
      data-testid="mm3a-preset-drawer-toggle"
      aria-expanded={expanded}
      aria-controls="mm3a-curated-presets-grid"
      onclick={() => (expanded = !expanded)}
      class="studio-btn-secondary studio-focus-ring inline-flex h-7 shrink-0 items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 text-[11px] font-medium text-studio-muted hover:text-studio-ink"
    >
      <Sliders class="h-3 w-3 text-accent-cyan" />
      <span class="font-mono tabular-nums">{filteredPresets.length}</span>
      {#if expanded}
        <ChevronUp class="h-3.5 w-3.5" />
      {:else}
        <ChevronDown class="h-3.5 w-3.5" />
      {/if}
    </button>
  </div>

  <!-- 实时音量适配温和提示条（无感叹号、极克制、可关闭） -->
  {#if visibleAdvice}
    <div
      role="status"
      data-testid="mm3a-volume-advice-banner"
      class={`flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border px-3 py-2 text-[11px] ${
        isHighSplAdvice
          ? 'border-accent-amber/45 bg-accent-amber/10 text-studio-ink'
          : 'border-accent-cyan/45 bg-accent-cyan/10 text-studio-ink'
      }`}
    >
      <div class="flex min-w-0 flex-1 items-center gap-2">
        {#if isHighSplAdvice}
          <AlertTriangle class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
        {:else}
          <Volume2 class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
        {/if}
        <span class="min-w-0 leading-snug">
          {isHighSplAdvice
            ? m.eq.curatedPresets.volumeAdvice.highSplNotice
            : m.eq.curatedPresets.volumeAdvice.lowVolNotice}
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          onclick={() => handleApplyVolumeAdvice(visibleAdvice)}
          class={`studio-focus-ring rounded-full border px-3 py-1 text-[11px] font-semibold transition-colors ${
            isHighSplAdvice
              ? 'border-accent-amber/55 bg-accent-amber/18 text-accent-amber hover:bg-accent-amber/28'
              : 'border-accent-cyan/55 bg-accent-cyan/18 text-accent-cyan hover:bg-accent-cyan/28'
          }`}
        >
          {m.eq.curatedPresets.volumeAdvice.applySuggested}
        </button>
        <button
          type="button"
          aria-label={m.common.actions.closeErrorAriaLabel}
          onclick={() => (dismissedAdvice = visibleAdvice)}
          class="studio-focus-ring inline-flex h-6 w-6 items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink"
        >
          <X class="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  {/if}

  {#if expanded}
    <!-- 分类筛选器（LiquidGlassSegment 自适应换行，保证窄屏零溢出） -->
    <LiquidGlassSegment
      items={CATEGORY_ITEMS}
      value={selectedCategory}
      layout="wrap"
      role="tablist"
      ariaLabel={m.eq.curatedPresets.title}
      slotName="mm3a-curated-preset-categories"
      accent="cyan"
      trackClass="rounded-[var(--studio-radius-control)] p-0.5 text-[11px]"
      itemClass="flex items-center justify-center px-2.5 py-1 font-medium"
      onChange={(next) => (selectedCategory = next)}
    >
      {#snippet item({ item: entry, active })}
        <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
          {m.eq.curatedPresets.categories[entry.id]}
        </span>
      {/snippet}
    </LiquidGlassSegment>

    <!-- 预设网格卡片 -->
    <div
      id="mm3a-curated-presets-grid"
      class="mm3a-preset-grid grid min-w-0 grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4"
    >
      {#each presetCards as card (card.preset.id)}
        <button
          type="button"
          data-testid={`mm3a-preset-card-${card.preset.id}`}
          data-selected={card.isActive ? 'true' : 'false'}
          data-accent="cyan"
          aria-pressed={card.isActive}
          onclick={() => handleLoadPreset(card.preset.id)}
          class={`studio-liquid-card studio-focus-ring flex min-w-0 flex-col gap-2 rounded-[var(--studio-radius-inner)] border p-2.5 text-left ${
            card.isActive
              ? 'border-accent-cyan/70 bg-accent-cyan/10'
              : 'border-[var(--studio-card-border-soft)] bg-studio-surface/92 hover:border-[var(--studio-card-border)]'
          }`}
        >
          <!-- 头部：标题 + 预览态徽章 -->
          <div class="flex min-w-0 items-start justify-between gap-1.5">
            <div class="min-w-0 flex-1">
              <div
                class="line-clamp-2 break-words text-xs font-semibold leading-snug text-studio-ink"
                title={card.copy.name}
              >
                {card.copy.name}
              </div>
              <div class="mt-0.5 flex flex-wrap items-center gap-1 text-[10px]">
                {#if !card.copy.name.includes(m.eq.curatedPresets.bandCount(card.preset.activeBandCount))}
                  <span
                    class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg px-1.5 py-0.5 font-mono font-medium text-studio-muted tabular-nums"
                  >
                    {m.eq.curatedPresets.bandCount(card.preset.activeBandCount)}
                  </span>
                {/if}
                <span
                  class={`rounded-full border px-1.5 py-0.5 font-medium tabular-nums ${
                    card.preset.volumeBand === 'high_spl'
                      ? 'border-accent-amber/40 bg-accent-amber/10 text-accent-amber'
                      : card.preset.volumeBand === 'low_mid'
                        ? 'border-accent-emerald/40 bg-accent-emerald/10 text-accent-emerald'
                        : 'border-[var(--studio-card-border-soft)] bg-studio-bg text-studio-subtle'
                  }`}
                >
                  {card.volumeTagLabel} · {card.preset.recommendedVolumeRange}
                </span>
              </div>
            </div>

            <span
              class={`shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-semibold ${
                card.isActive
                  ? 'border-accent-cyan/60 bg-accent-cyan/18 text-accent-cyan'
                  : 'border-studio-border-soft bg-studio-bg text-studio-muted'
              }`}
            >
              {card.isActive ? m.eq.curatedPresets.activeBadge : m.eq.curatedPresets.loadPreview}
            </span>
          </div>

          <!-- 迷你 RBJ 频响曲线 -->
          <MiniCurveSparkline
            bands={card.preset.bands}
            preGainDb={card.preset.preGainDb}
            {sampleRateHz}
            height={44}
            accent={card.isActive ? 'cyan' : card.preset.volumeBand === 'high_spl' ? 'amber' : 'cyan'}
            showBadges={false}
          />

          <!-- 底部：声学说明 + 预增益余量 -->
          <div class="flex min-w-0 items-end justify-between gap-2">
            <p
              class="line-clamp-2 min-w-0 flex-1 break-words text-[10.5px] leading-snug text-studio-muted"
              title={card.copy.summary}
            >
              {card.copy.summary}
            </p>
            <span
              class="shrink-0 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg px-2 py-0.5 font-mono text-[9.5px] font-medium text-accent-amber tabular-nums"
            >
              {m.eq.community.preGainTag(card.preset.preGainDb.toFixed(1))}
            </span>
          </div>
        </button>
      {/each}
    </div>
  {/if}
</section>

<style>
  .mm3a-preset-grid {
    content-visibility: auto;
    contain-intrinsic-size: auto 160px;
  }
</style>

<script module lang="ts">
import type { WorkspacePeqBand } from '../../lib/types';

export const MOBILE_PEQ_BAND_TEMPLATES = [3, 5, 8, 10, 12, 16, 18] as const;
export type MobilePeqBandTemplateCount = (typeof MOBILE_PEQ_BAND_TEMPLATES)[number];

/** 3/5/8/10/12/16/18 段对数分布中心频点表（25 Hz – 16 kHz）。 */
export const MOBILE_PEQ_TEMPLATE_FREQS_HZ: Readonly<
  Record<MobilePeqBandTemplateCount, readonly number[]>
> = {
  3: [100, 1_000, 8_000],
  5: [62, 250, 1_000, 4_000, 12_000],
  8: [62, 125, 250, 500, 1_000, 2_500, 6_000, 12_000],
  10: [32, 64, 125, 250, 500, 1_000, 2_000, 4_000, 8_000, 16_000],
  12: [32, 55, 95, 160, 280, 480, 820, 1_400, 2_500, 4_500, 8_000, 14_000],
  16: [32, 62, 90, 125, 180, 250, 360, 500, 750, 1_000, 1_600, 2_500, 4_000, 6_000, 10_000, 16_000],
  18: [
    25, 32, 45, 62, 90, 125, 180, 250, 360, 500, 750, 1_000, 1_600, 2_500, 4_000, 6_000, 10_000,
    16_000,
  ],
} as const;

export function buildBandTemplate(count: MobilePeqBandTemplateCount): WorkspacePeqBand[] {
  const freqs = MOBILE_PEQ_TEMPLATE_FREQS_HZ[count];
  return freqs.map((freq_hz, index) => ({
    id: `mobile-tpl-${count}-${index}`,
    index,
    freq_hz,
    q: 1.0,
    gain_db: 0.0,
    filter_type: 'Peaking',
    enabled: true,
  }));
}
</script>

<script lang="ts">
import {
  AlertTriangle,
  ArrowLeftRight,
  Bookmark,
  Check,
  ChevronDown,
  FileUp,
  Loader2,
  MoreHorizontal,
  Plus,
  RotateCcw,
  ShieldCheck,
  Sliders,
  Sparkles,
  Trash2,
  Wand2,
} from '@lucide/svelte';
import type { Snippet } from 'svelte';
import { clampPreGainDb, EQ_PRESETS, PEQ_LIMITS } from '../../lib/constants';
import { MM3A_CURATED_PRESETS } from '../../lib/mm3a-peq-presets';
import { analyzeHeadroom } from '../../lib/peq-math';
import { aiStore, deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';
import { buildAcousticContextFromSnapshot } from '../../lib/stores/ai.svelte';
import type { WorkbenchBandPatch } from '../../lib/stores/eq-workbench.svelte';
import type { CommunityPresetRemoteDto, EqPreset, StudioLocale } from '../../lib/types';
import { LiquidGlassSegment, StudioSlider } from '../ui';
import MobileBottomSheet from '../ui/MobileBottomSheet.svelte';
import AiPeqAssistantPanel, { type AiPeqPreviewPayload } from './AiPeqAssistantPanel.svelte';
import CommunityGallery from './CommunityGallery.svelte';
import EqFrequencyChart, { BAND_NODE_COLORS } from './EqFrequencyChart.svelte';
import EqTargetLibraryPanel from './EqTargetLibraryPanel.svelte';
import MobileBandInspector, { formatMobileFreq } from './MobileBandInspector.svelte';

export type MobilePeqTopMode = 'workbench' | 'community';
export type MobilePeqToolTab = 'presets' | 'ai' | 'stashes' | 'targets';

interface Props {
  bands?: readonly WorkspacePeqBand[];
  preGainDb?: number;
  selectedBandIndex?: number;
  maxBands?: number;
  hardwareBandLimit?: number;
  dirty?: boolean;
  canEditPeq?: boolean;
  abActive?: boolean;
  locale?: StudioLocale;
  initialMode?: MobilePeqTopMode;
  onModeChange?: (mode: MobilePeqTopMode) => void;
  onSelectBand?: (index: number) => void;
  onUpdateBand?: (index: number, patch: WorkbenchBandPatch, recordHistory?: boolean) => void;
  onToggleBandEnabled?: (index: number) => void;
  onResetBand?: (index: number) => void;
  onRemoveBand?: (index: number) => void;
  onAddBand?: () => void;
  onApplyBandCountTemplate?: (
    count: MobilePeqBandTemplateCount,
    nextBands: WorkspacePeqBand[],
  ) => void;
  onPreGainChange?: (db: number, recordHistory?: boolean) => void;
  onToggleAb?: () => void;
  onWriteToDevice?: (persist: boolean) => Promise<boolean> | boolean | void;
  onOpenAutoEq?: () => void;
  onOpenApo?: () => void;
  onOpenPublish?: () => void;
  onOpenSettings?: () => void;
  chart?: Snippet;
  community?: Snippet;
}

const TOP_MODE_ITEMS: ReadonlyArray<{ id: MobilePeqTopMode }> = [
  { id: 'workbench' },
  { id: 'community' },
];

const TOOL_TAB_ITEMS: ReadonlyArray<{ id: MobilePeqToolTab }> = [
  { id: 'presets' },
  { id: 'ai' },
  { id: 'stashes' },
  { id: 'targets' },
];

let {
  bands,
  preGainDb,
  selectedBandIndex,
  maxBands,
  hardwareBandLimit,
  dirty,
  canEditPeq,
  abActive,
  locale,
  initialMode = 'workbench',
  onModeChange,
  onSelectBand,
  onUpdateBand,
  onToggleBandEnabled,
  onResetBand,
  onRemoveBand,
  onAddBand,
  onApplyBandCountTemplate,
  onPreGainChange,
  onToggleAb,
  onWriteToDevice,
  onOpenAutoEq,
  onOpenApo,
  onOpenPublish,
  onOpenSettings,
  chart,
  community,
}: Props = $props();

let activeMode = $state<MobilePeqTopMode>('workbench');
let modeInitialized = false;
let templateSheetOpen = $state(false);
let headroomSheetOpen = $state(false);
let toolsSheetOpen = $state(false);
let activeToolTab = $state<MobilePeqToolTab>('presets');
let writePersist = $state(true);
let writing = $state(false);
let stashNameInput = $state('');
let publishModalOpen = $state(false);
let pillButtonEls = $state<Array<HTMLButtonElement | null>>([]);

$effect(() => {
  if (!modeInitialized) {
    modeInitialized = true;
    activeMode = initialMode;
  }
});

let resolvedLocale = $derived<StudioLocale>(locale ?? i18nStore.locale);
let isEn = $derived(resolvedLocale === 'en-US');
let resolvedBands = $derived<readonly WorkspacePeqBand[]>(bands ?? eqWorkbenchStore.bands);
let resolvedPreGainDb = $derived<number>(clampPreGainDb(preGainDb ?? eqWorkbenchStore.preGainDb));
let resolvedSelectedIndex = $derived.by(() => {
  const raw = selectedBandIndex ?? eqWorkbenchStore.selectedBandIndex;
  if (resolvedBands.length === 0) return 0;
  return Math.max(0, Math.min(resolvedBands.length - 1, raw));
});
let selectedBand = $derived<WorkspacePeqBand | null>(resolvedBands[resolvedSelectedIndex] ?? null);
let resolvedMaxBands = $derived<number>(
  maxBands ?? (bands ? 18 : PEQ_LIMITS.WORKBENCH_MAX_BANDS),
);
let resolvedHardwareLimit = $derived<number>(
  hardwareBandLimit ?? eqWorkbenchStore.hardwareBandLimit,
);
let resolvedDirty = $derived<boolean>(dirty ?? eqWorkbenchStore.dirty);
let resolvedCanEdit = $derived<boolean>(canEditPeq ?? deviceStore.canEditPeq);
let resolvedAbActive = $derived<boolean>(
  abActive ??
    (eqWorkbenchStore.globalBypass ||
      eqWorkbenchStore.deviceCompareMode ||
      eqWorkbenchStore.abActiveStashId !== null),
);
let headroom = $derived(
  analyzeHeadroom(
    resolvedBands,
    resolvedPreGainDb,
    deviceStore.snapshot.stream.sampleRateHz,
  ),
);
let canAddMoreBands = $derived(resolvedBands.length < resolvedMaxBands);
let aiAcousticContext = $derived(
  buildAcousticContextFromSnapshot(deviceStore.snapshot, resolvedLocale),
);

let copy = $derived.by(() =>
  isEn
    ? {
        modeAria: 'Tuning mode switcher',
        tabWorkbench: 'Workbench',
        tabCommunity: 'Community',
        bandCountLabel: (n: number) => `${n}B`,
        bandCountAria: 'Choose band count template',
        addBandAria: 'Add EQ band',
        bandOverviewTitle: 'Band Matrix',
        quickPresetsTitle: 'Quick Presets',
        abShort: 'A/B',
        abAria: 'Toggle A/B comparison',
        headroomPrefix: 'Pre',
        headroomAria: 'Adjust pre-gain headroom',
        toolsLabel: 'Tools',
        toolsAria: 'Open EQ tools drawer',
        writeLabel: 'Write',
        writeAria: 'Write EQ to speaker',
        templateSheetTitle: 'Band Count Templates',
        templateSheetSubtitle: 'Switch between 3 to 18 logarithmically spaced bands',
        templateBandsText: (n: number) => `${n} Bands`,
        templateLimitNote: (limit: number) =>
          `Current speaker profile writes up to ${limit} bands; extra bands stay in local preview`,
        headroomSheetTitle: 'Pre-Gain Headroom',
        headroomSheetSubtitle: 'Attenuate output up to 0.0 dB to prevent digital clipping',
        headroomCurrentLabel: 'Current Pre-Gain',
        headroomPeakBoost: 'Peak Boost',
        headroomNetPeak: 'Net Peak',
        headroomApplySuggested: (db: string) => `Apply Recommended ${db} dB`,
        headroomSafeStatus: 'Headroom safe',
        headroomClipStatus: 'Peak above 0 dB',
        writeModeLabel: 'Save Mode',
        writeModeTemp: 'Temporary',
        writeModePersist: 'Persistent',
        toolsSheetTitle: 'EQ Tools',
        toolPresets: 'Presets',
        toolAi: 'AI Assistant',
        toolStashes: 'Stashes',
        toolTargets: 'Targets & AutoEQ',
        hardwarePresetsHeading: 'Built-in Speaker Presets',
        curatedPresetsHeading: 'MM3A Curated Presets',
        stashPlaceholder: (n: number) => `Stash #${n}`,
        stashSave: 'Save Snapshot',
        stashEmpty: 'No stashed curves yet',
        stashLoad: 'Load',
        stashCompare: 'Compare',
        stashDelete: 'Delete',
        openAutoEqBtn: 'Open AutoEQ Solver',
        openApoBtn: 'Import / Export APO',
        openPublishBtn: 'Share to Community',
        resetFlatBtn: 'Reset Flat',
      }
    : {
        modeAria: '调音台与官方社区切换',
        tabWorkbench: '调音台',
        tabCommunity: '官方社区',
        bandCountLabel: (n: number) => `${n}段`,
        bandCountAria: '选择频段数量模板',
        addBandAria: '新增均衡频段',
        bandOverviewTitle: '全频段概览',
        quickPresetsTitle: '精选预设',
        abShort: 'A/B',
        abAria: '切换 A/B 对比',
        headroomPrefix: '余量',
        headroomAria: '调节前置衰减余量与防削波',
        toolsLabel: '工具',
        toolsAria: '打开调音工具抽屉',
        writeLabel: '写入音箱',
        writeAria: '将当前均衡写入音箱',
        templateSheetTitle: '频段数量模板',
        templateSheetSubtitle: '支持 3 至 18 段对数分布频点快速切换',
        templateBandsText: (n: number) => `${n} 段`,
        templateLimitNote: (limit: number) =>
          `当前音箱硬件上限为 ${limit} 段，超出部分仅保留于本地预览与导出`,
        headroomSheetTitle: '前置余量防削波',
        headroomSheetSubtitle: '仅支持 0.0 dB 及以下衰减，防止多段提升引发削波失真',
        headroomCurrentLabel: '当前前置余量',
        headroomPeakBoost: '最大提升峰值',
        headroomNetPeak: '合成输出峰值',
        headroomApplySuggested: (db: string) => `一键对齐防削波 ${db} dB`,
        headroomSafeStatus: '余量安全',
        headroomClipStatus: '峰值高于 0 dB',
        writeModeLabel: '写入策略',
        writeModeTemp: '临时生效',
        writeModePersist: '持久保存',
        toolsSheetTitle: '调音工具箱',
        toolPresets: '预设库',
        toolAi: 'AI 调音',
        toolStashes: '暂存对比',
        toolTargets: '目标与 AutoEQ',
        hardwarePresetsHeading: '音箱内置预设',
        curatedPresetsHeading: 'MM3A 专属精选预设',
        stashPlaceholder: (n: number) => `暂存曲线 #${n}`,
        stashSave: '暂存当前',
        stashEmpty: '暂无暂存曲线，点击上方按钮保存当前调音用于对比',
        stashLoad: '载入',
        stashCompare: '对比',
        stashDelete: '删除',
        openAutoEqBtn: '打开 AutoEQ 求解',
        openApoBtn: 'APO 导入与导出',
        openPublishBtn: '发布至社区',
        resetFlatBtn: '全部归零',
      },
);

$effect(() => {
  const idx = resolvedSelectedIndex;
  const pill = pillButtonEls[idx];
  if (pill && typeof pill.scrollIntoView === 'function') {
    const prefersReduced =
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    try {
      pill.scrollIntoView({
        inline: 'center',
        block: 'nearest',
        behavior: prefersReduced ? 'auto' : 'smooth',
      });
    } catch {
      // 忽略部分虚拟 DOM 环境的 scrollIntoView 参数差异
    }
  }
});

function switchMode(next: MobilePeqTopMode): void {
  activeMode = next;
  onModeChange?.(next);
}

function selectBand(index: number): void {
  if (onSelectBand) {
    onSelectBand(index);
  } else {
    eqWorkbenchStore.selectBand(index);
  }
}

function updateBand(index: number, patch: WorkbenchBandPatch, recordHistory = true): void {
  if (onUpdateBand) {
    onUpdateBand(index, patch, recordHistory);
  } else {
    eqWorkbenchStore.updateBand(index, patch, recordHistory);
  }
}

function toggleBandEnabled(index: number): void {
  if (onToggleBandEnabled) {
    onToggleBandEnabled(index);
  } else {
    eqWorkbenchStore.toggleBandEnabled(index);
  }
}

function resetBand(index: number): void {
  if (onResetBand) {
    onResetBand(index);
  } else {
    eqWorkbenchStore.resetBand(index);
  }
}

function removeBand(index: number): void {
  if (onRemoveBand) {
    onRemoveBand(index);
  } else {
    eqWorkbenchStore.removeBand(index);
  }
}

function addBand(): void {
  if (!canAddMoreBands) return;
  if (onAddBand) {
    onAddBand();
  } else {
    eqWorkbenchStore.addBand();
  }
}

function applyBandTemplate(count: MobilePeqBandTemplateCount): void {
  const nextBands = buildBandTemplate(count);
  if (onApplyBandCountTemplate) {
    onApplyBandCountTemplate(count, nextBands);
  } else {
    eqWorkbenchStore.loadExternalPreset(nextBands, 0, copy.templateBandsText(count));
  }
  templateSheetOpen = false;
}

function handlePreGainUpdate(nextDb: number, recordHistory: boolean): void {
  const safe = Math.round(clampPreGainDb(nextDb) * 10) / 10;
  if (onPreGainChange) {
    onPreGainChange(safe, recordHistory);
  } else {
    eqWorkbenchStore.setPreGain(safe, recordHistory);
  }
}

function handleToggleAb(): void {
  if (onToggleAb) {
    onToggleAb();
    return;
  }
  if (eqWorkbenchStore.stashes.length > 0) {
    eqWorkbenchStore.toggleAbCompare();
  } else {
    eqWorkbenchStore.toggleDeviceVsDraftCompare();
  }
}

async function handleWrite(): Promise<void> {
  if (writing || !resolvedCanEdit) return;
  writing = true;
  try {
    if (onWriteToDevice) {
      await onWriteToDevice(writePersist);
    } else {
      await eqWorkbenchStore.writeToDevice(writePersist);
    }
  } finally {
    writing = false;
  }
}

function handleLoadCuratedPreset(presetId: string): void {
  eqWorkbenchStore.loadCuratedPreset(presetId);
  toolsSheetOpen = false;
}

async function handleSelectHardwarePreset(presetId: EqPreset): Promise<void> {
  if (!deviceStore.canSwitchEqPreset) return;
  await deviceStore.setEqPreset(presetId);
  eqWorkbenchStore.syncFromDevice(
    deviceStore.snapshot.peqBands,
    deviceStore.snapshot.preGainDb,
    true,
  );
  toolsSheetOpen = false;
}

function handleSaveStash(): void {
  const name = stashNameInput.trim() || copy.stashPlaceholder(eqWorkbenchStore.stashes.length + 1);
  eqWorkbenchStore.saveCurrentToStash(name);
  stashNameInput = '';
}

function handlePreviewCommunityPreset(preset: CommunityPresetRemoteDto): void {
  eqWorkbenchStore.loadExternalPreset(preset.bands, preset.preGainDb, preset.title);
  switchMode('workbench');
}

async function handleWriteCommunityPreset(preset: CommunityPresetRemoteDto): Promise<void> {
  const ok = await deviceStore.applyRemoteCommunityPreset(preset);
  if (ok) {
    eqWorkbenchStore.syncFromDevice(
      deviceStore.snapshot.peqBands,
      deviceStore.snapshot.preGainDb,
      true,
    );
  }
}

function handleLoadAiPreview(payload: AiPeqPreviewPayload): void {
  eqWorkbenchStore.loadExternalPreset(payload.bands, payload.preGainDb, payload.summary);
  toolsSheetOpen = false;
}

function formatCompactPillGain(gainDb: number): string {
  const safe = Math.abs(gainDb) < 0.05 ? 0 : gainDb;
  const sign = safe > 0 ? '+' : '';
  return `${sign}${safe.toFixed(1)}`;
}

function getCuratedPresetName(presetId: string): string {
  const items = i18nStore.m.eq.curatedPresets.items as Record<
    string,
    { name: string; summary: string }
  >;
  return items[presetId]?.name ?? presetId;
}
</script>

<div
  data-testid="mobile-peq-workbench"
  data-active-mode={activeMode}
  class="mobile-peq-root min-w-0 space-y-3"
>
  <!-- 顶部 调音台 | 官方社区 分段切换（避免多屏竖向堆叠） -->
  <div data-testid="mobile-peq-mode-segment" class="w-full">
    <LiquidGlassSegment
      items={TOP_MODE_ITEMS}
      value={activeMode}
      layout="equal"
      role="tablist"
      ariaLabel={copy.modeAria}
      slotName="mobile-peq-top-mode"
      accent="cyan"
      class="w-full [--lg-seg-thumb-radius:12px]"
      trackClass="p-1"
      itemClass="flex min-h-[44px] items-center justify-center rounded-xl px-3 text-xs font-semibold"
      onChange={switchMode}
    >
      {#snippet item({ item: entry, active })}
        <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
          {entry.id === 'workbench' ? copy.tabWorkbench : copy.tabCommunity}
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </div>

  {#if activeMode === 'community'}
    <div data-testid="mobile-peq-community-panel" class="min-w-0">
      {#if community}
        {@render community()}
      {:else}
        <CommunityGallery
          {publishModalOpen}
          onPublishModalChange={(next) => (publishModalOpen = next)}
          onPreviewPreset={handlePreviewCommunityPreset}
          onWritePreset={(preset) => void handleWriteCommunityPreset(preset)}
        />
      {/if}
    </div>
  {:else}
    <!-- 吸顶频响画布槽（旗舰屏 220–240px，360px 底线 210px） -->
    <div
      data-testid="mobile-peq-chart-sticky"
      class="mobile-peq-chart-sticky sticky top-0 z-20 overflow-hidden rounded-2xl border border-studio-border/80 bg-studio-panel/95 shadow-sm backdrop-blur-md"
    >
      <div class="mobile-peq-chart-frame flex w-full flex-col">
        {#if chart}
          {@render chart()}
        {:else}
          <EqFrequencyChart touchMode={true} />
        {/if}
      </div>
    </div>

    <!-- 横向 scroll-snap 频段胶囊轨（左：段数模板；中：彩色频段胶囊；右：+ 加段） -->
    <div
      data-testid="mobile-peq-band-pills"
      class="flex h-12 min-w-0 items-center gap-1.5 rounded-2xl border border-studio-border-soft bg-studio-surface/90 px-1.5"
    >
      <button
        type="button"
        data-testid="mobile-peq-template-trigger"
        aria-label={copy.bandCountAria}
        onclick={() => (templateSheetOpen = true)}
        class="studio-btn-secondary studio-focus-ring inline-flex min-h-[40px] shrink-0 items-center gap-1 rounded-xl border border-studio-border bg-studio-panel px-2.5 font-mono text-xs font-semibold text-studio-ink tabular-nums"
      >
        <span>{copy.bandCountLabel(resolvedBands.length)}</span>
        <ChevronDown class="h-3.5 w-3.5 text-studio-subtle" aria-hidden="true" />
      </button>

      <div
        role="listbox"
        aria-label={copy.bandOverviewTitle}
        class="mobile-pill-scroll flex min-w-0 flex-1 snap-x snap-proximity items-center gap-1.5 overflow-x-auto overscroll-x-contain py-1"
      >
        {#each resolvedBands as band, idx (band.id)}
          <button
            bind:this={pillButtonEls[idx]}
            type="button"
            role="option"
            aria-selected={idx === resolvedSelectedIndex}
            data-band-pill={idx}
            onclick={() => selectBand(idx)}
            class={[
              'studio-focus-ring inline-flex min-h-[40px] shrink-0 snap-center items-center gap-1.5 rounded-xl border px-2.5 font-mono text-[11px] whitespace-nowrap tabular-nums transition-colors',
              idx === resolvedSelectedIndex
                ? 'border-accent-cyan/70 bg-accent-cyan/14 font-semibold text-studio-ink'
                : !band.enabled || band.filter_type === 'Off'
                  ? 'border-dashed border-studio-border bg-studio-bg/60 text-studio-muted'
                  : 'border-studio-border bg-studio-panel text-studio-ink hover:border-accent-cyan/40',
            ]}
          >
            <span
              aria-hidden="true"
              class="h-2 w-2 shrink-0 rounded-full"
              style:background-color={BAND_NODE_COLORS[idx % BAND_NODE_COLORS.length]}
            ></span>
            <span>#{idx + 1}</span>
            <span class="text-studio-muted">{formatMobileFreq(band.freq_hz)}</span>
            <span
              class={band.gain_db > 0.05
                ? 'text-accent-amber'
                : band.gain_db < -0.05
                  ? 'text-accent-cyan'
                  : 'text-studio-subtle'}
            >
              {formatCompactPillGain(band.gain_db)}
            </span>
          </button>
        {/each}
      </div>

      <button
        type="button"
        data-testid="mobile-peq-add-band"
        disabled={!canAddMoreBands}
        aria-label={copy.addBandAria}
        onclick={addBand}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] min-w-[40px] shrink-0 items-center justify-center rounded-xl border border-studio-border bg-studio-panel text-studio-ink transition-colors hover:border-accent-cyan/50 hover:text-accent-cyan"
      >
        <Plus class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>

    <!-- 聚焦单段精调卡（手机单列；平板 @container >= 640px 自动双栏并排） -->
    <div class="mobile-peq-editor-grid grid grid-cols-1 gap-3">
      {#if selectedBand}
        <div class="min-w-0">
          <MobileBandInspector
            band={selectedBand}
            bandIndex={resolvedSelectedIndex}
            totalBands={resolvedBands.length}
            locale={resolvedLocale}
            onDragStart={() => eqWorkbenchStore.beginDragHistory()}
            onUpdate={(patch, recordHistory) =>
              updateBand(resolvedSelectedIndex, patch, recordHistory)}
            onToggleEnabled={() => toggleBandEnabled(resolvedSelectedIndex)}
            onReset={() => resetBand(resolvedSelectedIndex)}
            onRemove={() => removeBand(resolvedSelectedIndex)}
          />
        </div>
      {/if}

      <!-- 平板右侧面板（>= 640px 自动展现频段概览矩阵与快捷精选预设） -->
      <aside class="mobile-peq-tablet-panel hidden min-w-0 space-y-3">
        <div class="rounded-2xl border border-studio-border/80 bg-studio-panel p-3.5">
          <div class="mb-2.5 flex items-center justify-between gap-2">
            <h3 class="text-xs font-bold tracking-tight text-studio-ink">
              {copy.bandOverviewTitle}
            </h3>
            <span class="font-mono text-[11px] text-studio-muted tabular-nums">
              {resolvedBands.length} / {resolvedMaxBands}
            </span>
          </div>
          <div class="grid grid-cols-3 gap-1.5">
            {#each resolvedBands as band, idx (band.id)}
              <button
                type="button"
                onclick={() => selectBand(idx)}
                class={[
                  'studio-focus-ring flex min-h-[44px] flex-col items-start justify-center rounded-xl border px-2.5 py-1.5 text-left font-mono text-[11px] tabular-nums transition-colors',
                  idx === resolvedSelectedIndex
                    ? 'border-accent-cyan/70 bg-accent-cyan/14 text-studio-ink'
                    : 'border-studio-border-soft bg-studio-surface text-studio-muted hover:text-studio-ink',
                ]}
              >
                <span class="flex items-center gap-1.5 font-semibold text-studio-ink">
                  <span
                    aria-hidden="true"
                    class="h-2 w-2 rounded-full"
                    style:background-color={BAND_NODE_COLORS[idx % BAND_NODE_COLORS.length]}
                  ></span>
                  #{idx + 1} · {formatMobileFreq(band.freq_hz)}
                </span>
                <span class="text-[10.5px] text-studio-muted">
                  {formatCompactPillGain(band.gain_db)} dB · Q {band.q.toFixed(2)}
                </span>
              </button>
            {/each}
          </div>
        </div>

        <div class="rounded-2xl border border-studio-border/80 bg-studio-panel p-3.5">
          <h3 class="mb-2 text-xs font-bold tracking-tight text-studio-ink">
            {copy.quickPresetsTitle}
          </h3>
          <div class="grid grid-cols-2 gap-1.5">
            {#each MM3A_CURATED_PRESETS.slice(0, 4) as preset (preset.id)}
              <button
                type="button"
                onclick={() => handleLoadCuratedPreset(preset.id)}
                class="studio-focus-ring flex min-h-[44px] flex-col items-start justify-center rounded-xl border border-studio-border-soft bg-studio-surface px-2.5 py-1.5 text-left transition-colors hover:border-accent-cyan/50"
              >
                <span class="w-full truncate text-xs font-semibold text-studio-ink">
                  {getCuratedPresetName(preset.id)}
                </span>
                <span class="font-mono text-[10px] text-studio-muted tabular-nums">
                  {copy.bandCountLabel(preset.activeBandCount)} · {preset.preGainDb.toFixed(1)} dB
                </span>
              </button>
            {/each}
          </div>
        </div>
      </aside>
    </div>

    <!-- 吸底 56px 高频操作条：A/B 对比 · Pre-Gain 防削波胶囊 · 工具抽屉 · 写入音箱 -->
    <div
      data-testid="mobile-peq-action-bar"
      class="studio-surface-glass flex min-h-[56px] items-center justify-between gap-1.5 rounded-2xl border border-studio-border/85 bg-studio-surface/95 px-2 py-1.5 shadow-sm"
    >
      <button
        type="button"
        data-testid="mobile-peq-ab-btn"
        aria-pressed={resolvedAbActive}
        aria-label={copy.abAria}
        onclick={handleToggleAb}
        class={[
          'studio-focus-ring inline-flex min-h-[44px] shrink-0 items-center justify-center gap-1 rounded-xl border px-2.5 text-xs font-semibold transition-colors',
          resolvedAbActive
            ? 'border-accent-amber/65 bg-accent-amber/15 text-accent-amber'
            : 'border-studio-border bg-studio-panel text-studio-ink hover:border-accent-amber/40',
        ]}
      >
        <ArrowLeftRight class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
        <span>{copy.abShort}</span>
      </button>

      <button
        type="button"
        data-testid="mobile-peq-headroom-btn"
        data-clipping={headroom.isClipping ? '1' : '0'}
        aria-label={copy.headroomAria}
        onclick={() => (headroomSheetOpen = true)}
        class={[
          'studio-focus-ring inline-flex min-h-[44px] min-w-0 flex-1 items-center justify-center gap-1 rounded-xl border px-2 font-mono text-xs font-semibold tabular-nums transition-colors',
          headroom.isClipping
            ? 'border-accent-rose/65 bg-accent-rose/14 text-accent-rose'
            : 'border-accent-emerald/45 bg-accent-emerald/10 text-accent-emerald',
        ]}
      >
        {#if headroom.isClipping}
          <AlertTriangle class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
        {:else}
          <ShieldCheck class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
        {/if}
        <span class="truncate">
          {copy.headroomPrefix} {resolvedPreGainDb.toFixed(1)} dB
        </span>
      </button>

      <button
        type="button"
        data-testid="mobile-peq-tools-btn"
        aria-label={copy.toolsAria}
        onclick={() => (toolsSheetOpen = true)}
        class="studio-focus-ring inline-flex min-h-[44px] shrink-0 items-center justify-center gap-1 rounded-xl border border-studio-border bg-studio-panel px-2.5 text-xs font-semibold text-studio-ink transition-colors hover:border-accent-cyan/45"
      >
        <MoreHorizontal class="h-4 w-4 shrink-0" aria-hidden="true" />
        <span>{copy.toolsLabel}</span>
      </button>

      <button
        type="button"
        data-testid="mobile-peq-write-btn"
        disabled={!resolvedCanEdit || writing}
        aria-label={copy.writeAria}
        onclick={() => void handleWrite()}
        class="studio-btn-primary studio-focus-ring studio-disabled-accent relative inline-flex min-h-[44px] shrink-0 items-center justify-center gap-1.5 rounded-xl border border-transparent bg-accent-amber px-3.5 text-xs font-semibold text-studio-on-accent"
      >
        {#if resolvedDirty && !writing}
          <span
            aria-hidden="true"
            class="absolute -top-0.5 -right-0.5 h-2.5 w-2.5 rounded-full border border-studio-surface bg-accent-cyan"
          ></span>
        {/if}
        {#if writing}
          <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
        {:else}
          <Check class="h-3.5 w-3.5" aria-hidden="true" />
        {/if}
        <span>{copy.writeLabel}</span>
      </button>
    </div>
  {/if}
</div>

<!-- 1. 频段数量模板 Bottom Sheet（3/5/8/10/12/16/18 段） -->
<MobileBottomSheet
  open={templateSheetOpen}
  onOpenChange={(next) => (templateSheetOpen = next)}
  title={copy.templateSheetTitle}
  subtitle={copy.templateSheetSubtitle}
  testId="mobile-peq-template-sheet"
>
  {#snippet icon()}
    <Sliders class="h-4 w-4 text-accent-cyan" aria-hidden="true" />
  {/snippet}

  <div class="grid grid-cols-4 gap-2">
    {#each MOBILE_PEQ_BAND_TEMPLATES as count (count)}
      <button
        type="button"
        data-template-count={count}
        onclick={() => applyBandTemplate(count)}
        class={[
          'studio-focus-ring flex min-h-[48px] flex-col items-center justify-center rounded-xl border font-mono text-xs font-semibold tabular-nums transition-colors',
          resolvedBands.length === count
            ? 'border-accent-cyan/70 bg-accent-cyan/15 text-accent-cyan'
            : 'border-studio-border bg-studio-surface text-studio-ink hover:border-accent-cyan/45',
        ]}
      >
        <span>{copy.templateBandsText(count)}</span>
      </button>
    {/each}
  </div>

  <p class="rounded-xl border border-studio-border-soft bg-studio-surface/80 px-3 py-2 text-xs text-studio-muted">
    {copy.templateLimitNote(resolvedHardwareLimit)}
  </p>
</MobileBottomSheet>

<!-- 2. Pre-Gain 防削波与写入策略 Bottom Sheet -->
<MobileBottomSheet
  open={headroomSheetOpen}
  onOpenChange={(next) => (headroomSheetOpen = next)}
  title={copy.headroomSheetTitle}
  subtitle={copy.headroomSheetSubtitle}
  testId="mobile-peq-headroom-sheet"
>
  {#snippet icon()}
    {#if headroom.isClipping}
      <AlertTriangle class="h-4 w-4 text-accent-rose" aria-hidden="true" />
    {:else}
      <ShieldCheck class="h-4 w-4 text-accent-emerald" aria-hidden="true" />
    {/if}
  {/snippet}

  <div class="space-y-3">
    <div class="grid grid-cols-3 gap-2">
      <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-2.5">
        <div class="text-[10.5px] text-studio-muted">{copy.headroomCurrentLabel}</div>
        <div class="mt-0.5 font-mono text-sm font-bold text-studio-ink tabular-nums">
          {resolvedPreGainDb.toFixed(1)} dB
        </div>
      </div>
      <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-2.5">
        <div class="text-[10.5px] text-studio-muted">{copy.headroomPeakBoost}</div>
        <div class="mt-0.5 font-mono text-sm font-bold text-studio-ink tabular-nums">
          +{headroom.peakBoostDb.toFixed(1)} dB
        </div>
      </div>
      <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-2.5">
        <div class="text-[10.5px] text-studio-muted">{copy.headroomNetPeak}</div>
        <div
          class={`mt-0.5 font-mono text-sm font-bold tabular-nums ${
            headroom.isClipping ? 'text-accent-rose' : 'text-accent-emerald'
          }`}
        >
          {headroom.netPeakDb.toFixed(1)} dB
        </div>
      </div>
    </div>

    <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-3">
      <div class="mb-2 flex items-center justify-between text-xs">
        <span class="font-semibold text-studio-ink">{copy.headroomCurrentLabel}</span>
        <span
          class={`rounded-full px-2 py-0.5 text-[10.5px] font-semibold ${
            headroom.isClipping
              ? 'bg-accent-rose/15 text-accent-rose'
              : 'bg-accent-emerald/15 text-accent-emerald'
          }`}
        >
          {headroom.isClipping ? copy.headroomClipStatus : copy.headroomSafeStatus}
        </span>
      </div>
      <StudioSlider
        value={resolvedPreGainDb}
        min={-24}
        max={PEQ_LIMITS.PRE_GAIN_MAX}
        step={0.1}
        ariaLabel={copy.headroomAria}
        accentColor={headroom.isClipping ? 'var(--color-accent-rose)' : 'var(--color-accent-emerald)'}
        oninput={(val) => handlePreGainUpdate(val, false)}
        onchange={(val) => handlePreGainUpdate(val, true)}
      />
    </div>

    <button
      type="button"
      data-testid="mobile-peq-apply-suggested-pregain"
      onclick={() => handlePreGainUpdate(headroom.suggestedPreGainDb, true)}
      class="studio-focus-ring flex min-h-[44px] w-full items-center justify-center gap-1.5 rounded-xl border border-accent-cyan/50 bg-accent-cyan/12 px-3 text-xs font-semibold text-accent-cyan transition-colors hover:bg-accent-cyan/20"
    >
      <ShieldCheck class="h-4 w-4" aria-hidden="true" />
      <span>{copy.headroomApplySuggested(headroom.suggestedPreGainDb.toFixed(1))}</span>
    </button>

    <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3 py-2">
      <span class="text-xs font-semibold text-studio-ink">{copy.writeModeLabel}</span>
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          aria-pressed={!writePersist}
          onclick={() => (writePersist = false)}
          class={[
            'studio-focus-ring min-h-[36px] rounded-lg border px-2.5 text-xs font-semibold transition-colors',
            !writePersist
              ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
              : 'border-studio-border bg-studio-panel text-studio-muted',
          ]}
        >
          {copy.writeModeTemp}
        </button>
        <button
          type="button"
          aria-pressed={writePersist}
          onclick={() => (writePersist = true)}
          class={[
            'studio-focus-ring min-h-[36px] rounded-lg border px-2.5 text-xs font-semibold transition-colors',
            writePersist
              ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
              : 'border-studio-border bg-studio-panel text-studio-muted',
          ]}
        >
          {copy.writeModePersist}
        </button>
      </div>
    </div>
  </div>
</MobileBottomSheet>

<!-- 3. 调音工具箱 Bottom Sheet（预设库 / AI / 暂存 / AutoEQ 与目标曲线） -->
<MobileBottomSheet
  open={toolsSheetOpen}
  onOpenChange={(next) => (toolsSheetOpen = next)}
  title={copy.toolsSheetTitle}
  maxWidth="lg"
  testId="mobile-peq-tools-sheet"
>
  {#snippet icon()}
    <Sparkles class="h-4 w-4 text-accent-cyan" aria-hidden="true" />
  {/snippet}

  <LiquidGlassSegment
    items={TOOL_TAB_ITEMS}
    value={activeToolTab}
    layout="equal"
    role="tablist"
    ariaLabel={copy.toolsSheetTitle}
    slotName="mobile-peq-tool-tabs"
    accent="cyan"
    class="w-full"
    itemClass="flex min-h-[40px] items-center justify-center rounded-lg px-1.5 text-[11px] font-semibold"
    onChange={(next) => (activeToolTab = next)}
  >
    {#snippet item({ item: entry, active })}
      <span class={`truncate ${active ? 'text-accent-cyan' : 'text-studio-muted'}`}>
        {entry.id === 'presets'
          ? copy.toolPresets
          : entry.id === 'ai'
            ? copy.toolAi
            : entry.id === 'stashes'
              ? copy.toolStashes
              : copy.toolTargets}
      </span>
    {/snippet}
  </LiquidGlassSegment>

  {#if activeToolTab === 'presets'}
    <div class="space-y-3" data-testid="mobile-peq-tools-presets">
      <div class="space-y-1.5">
        <div class="flex items-center justify-between">
          <h4 class="text-xs font-semibold text-studio-muted">{copy.hardwarePresetsHeading}</h4>
          <button
            type="button"
            onclick={() => {
              eqWorkbenchStore.resetFlat();
              toolsSheetOpen = false;
            }}
            class="studio-focus-ring inline-flex min-h-[36px] items-center gap-1 rounded-lg border border-studio-border bg-studio-surface px-2.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
          >
            <RotateCcw class="h-3.5 w-3.5" aria-hidden="true" />
            <span>{copy.resetFlatBtn}</span>
          </button>
        </div>
        <div class="grid grid-cols-2 gap-1.5">
          {#each EQ_PRESETS.slice(0, 4) as hwPreset (hwPreset.id)}
            <button
              type="button"
              disabled={!deviceStore.canSwitchEqPreset}
              onclick={() => void handleSelectHardwarePreset(hwPreset.id)}
              class="studio-focus-ring studio-disabled-surface min-h-[44px] rounded-xl border border-studio-border bg-studio-surface px-3 text-left text-xs font-semibold text-studio-ink transition-colors hover:border-accent-cyan/45"
            >
              {i18nStore.m.common.eqPresets[hwPreset.id].label}
            </button>
          {/each}
        </div>
      </div>

      <div class="space-y-1.5">
        <h4 class="text-xs font-semibold text-studio-muted">{copy.curatedPresetsHeading}</h4>
        <div class="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
          {#each MM3A_CURATED_PRESETS as preset (preset.id)}
            <button
              type="button"
              onclick={() => handleLoadCuratedPreset(preset.id)}
              class={[
                'studio-focus-ring flex min-h-[48px] items-center justify-between gap-2 rounded-xl border px-3 py-2 text-left transition-colors',
                eqWorkbenchStore.activeCuratedPresetId === preset.id
                  ? 'border-accent-cyan/65 bg-accent-cyan/12'
                  : 'border-studio-border-soft bg-studio-surface hover:border-accent-cyan/45',
              ]}
            >
              <span class="truncate text-xs font-semibold text-studio-ink">
                {getCuratedPresetName(preset.id)}
              </span>
              <span class="shrink-0 font-mono text-[10.5px] text-studio-muted tabular-nums">
                {copy.bandCountLabel(preset.activeBandCount)} · {preset.preGainDb.toFixed(1)} dB
              </span>
            </button>
          {/each}
        </div>
      </div>
    </div>
  {:else if activeToolTab === 'ai'}
    <div data-testid="mobile-peq-tools-ai">
      <AiPeqAssistantPanel
        store={aiStore}
        context={aiAcousticContext}
        currentBands={resolvedBands}
        defaultExpanded={true}
        onLoadPreview={handleLoadAiPreview}
        onOpenSettings={() => {
          toolsSheetOpen = false;
          onOpenSettings?.();
        }}
      />
    </div>
  {:else if activeToolTab === 'stashes'}
    <div class="space-y-3" data-testid="mobile-peq-tools-stashes">
      <form
        onsubmit={(e) => {
          e.preventDefault();
          handleSaveStash();
        }}
        class="flex items-center gap-2"
      >
        <input
          type="text"
          bind:value={stashNameInput}
          placeholder={copy.stashPlaceholder(eqWorkbenchStore.stashes.length + 1)}
          class="studio-focus-ring min-h-[44px] min-w-0 flex-1 rounded-xl border border-studio-border bg-studio-bg px-3 text-xs text-studio-ink placeholder:text-studio-subtle"
        />
        <button
          type="submit"
          class="studio-focus-ring inline-flex min-h-[44px] shrink-0 items-center gap-1.5 rounded-xl bg-accent-cyan px-3 text-xs font-semibold text-studio-on-accent"
        >
          <Bookmark class="h-3.5 w-3.5" aria-hidden="true" />
          <span>{copy.stashSave}</span>
        </button>
      </form>

      {#if eqWorkbenchStore.stashes.length === 0}
        <p class="rounded-xl border border-studio-border-soft bg-studio-surface/75 p-4 text-center text-xs text-studio-muted">
          {copy.stashEmpty}
        </p>
      {:else}
        <div class="space-y-2">
          {#each eqWorkbenchStore.stashes as slot (slot.id)}
            <div class="flex items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-surface p-2.5">
              <div class="min-w-0">
                <div class="truncate text-xs font-semibold text-studio-ink">{slot.name}</div>
                <div class="font-mono text-[10.5px] text-studio-muted tabular-nums">
                  {copy.bandCountLabel(slot.bands.length)} · {slot.preGainDb.toFixed(1)} dB
                </div>
              </div>
              <div class="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  onclick={() => {
                    eqWorkbenchStore.loadStash(slot.id);
                    toolsSheetOpen = false;
                  }}
                  class="studio-focus-ring min-h-[36px] rounded-lg border border-studio-border bg-studio-panel px-2.5 text-xs font-medium text-studio-ink"
                >
                  {copy.stashLoad}
                </button>
                <button
                  type="button"
                  onclick={() => eqWorkbenchStore.toggleCompareStash(slot.id)}
                  class="studio-focus-ring min-h-[36px] rounded-lg border border-studio-border bg-studio-panel px-2.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
                >
                  {copy.stashCompare}
                </button>
                <button
                  type="button"
                  aria-label={copy.stashDelete}
                  onclick={() => eqWorkbenchStore.deleteStash(slot.id)}
                  class="studio-focus-ring inline-flex min-h-[36px] min-w-[36px] items-center justify-center rounded-lg border border-studio-border bg-studio-panel text-studio-muted hover:text-accent-rose"
                >
                  <Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
                </button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <div class="space-y-3" data-testid="mobile-peq-tools-targets">
      <div class="grid grid-cols-1 gap-2 sm:grid-cols-3">
        {#if onOpenAutoEq}
          <button
            type="button"
            onclick={() => {
              toolsSheetOpen = false;
              onOpenAutoEq();
            }}
            class="studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 text-xs font-semibold text-studio-ink"
          >
            <Wand2 class="h-4 w-4 text-accent-amber" aria-hidden="true" />
            <span>{copy.openAutoEqBtn}</span>
          </button>
        {/if}
        {#if onOpenApo}
          <button
            type="button"
            onclick={() => {
              toolsSheetOpen = false;
              onOpenApo();
            }}
            class="studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 text-xs font-semibold text-studio-ink"
          >
            <FileUp class="h-4 w-4 text-accent-cyan" aria-hidden="true" />
            <span>{copy.openApoBtn}</span>
          </button>
        {/if}
        {#if onOpenPublish}
          <button
            type="button"
            onclick={() => {
              toolsSheetOpen = false;
              onOpenPublish();
            }}
            class="studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 text-xs font-semibold text-studio-ink"
          >
            <Sparkles class="h-4 w-4 text-accent-rose" aria-hidden="true" />
            <span>{copy.openPublishBtn}</span>
          </button>
        {/if}
      </div>

      <EqTargetLibraryPanel open={true} />
    </div>
  {/if}
</MobileBottomSheet>

<style>
  .mobile-peq-root {
    container-type: inline-size;
    container-name: mobile-peq-workbench;
  }

  .mobile-peq-chart-frame {
    min-height: 210px;
    max-height: 210px;
  }

  @container mobile-peq-workbench (min-width: 375px) {
    .mobile-peq-chart-frame {
      min-height: 220px;
      max-height: 228px;
    }
  }

  @container mobile-peq-workbench (min-width: 416px) {
    .mobile-peq-chart-frame {
      min-height: 236px;
      max-height: 244px;
    }
  }

  @container mobile-peq-workbench (min-width: 640px) {
    .mobile-peq-chart-frame {
      min-height: 256px;
      max-height: 268px;
    }

    .mobile-peq-editor-grid {
      grid-template-columns: minmax(0, 44%) minmax(0, 56%);
      align-items: start;
    }

    .mobile-peq-tablet-panel {
      display: block;
    }
  }

  .mobile-pill-scroll {
    scrollbar-width: none;
  }

  .mobile-pill-scroll::-webkit-scrollbar {
    display: none;
  }
</style>

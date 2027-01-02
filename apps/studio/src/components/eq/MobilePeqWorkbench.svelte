<script module lang="ts">
export {
  buildBandTemplate,
  MOBILE_PEQ_BAND_TEMPLATES,
  MOBILE_PEQ_TEMPLATE_FREQS_HZ,
  type MobilePeqBandTemplateCount,
  type MobilePeqToolTab,
  type MobilePeqTopMode,
} from '../../lib/controllers/peq-workbench-actions';
</script>

<script lang="ts">
import {
  AlertTriangle,
  ArrowLeftRight,
  AudioLines,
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
  X,
} from '@lucide/svelte';
import type { Snippet } from 'svelte';
import { clampPreGainDb, EQ_PRESETS, PEQ_LIMITS } from '../../lib/constants';
import {
  createMobilePeqActions,
  formatCompactPillGain,
  formatMobileFreq,
  getMobilePeqWorkbenchCopy,
  MOBILE_PEQ_BAND_TEMPLATES,
  MOBILE_PEQ_TOOL_TAB_ITEMS,
  MOBILE_PEQ_TOP_MODE_ITEMS,
  type MobilePeqBandTemplateCount,
  type MobilePeqToolTab,
  type MobilePeqTopMode,
  resolveCuratedPresetDisplayName,
  scrollBandPillIntoView,
} from '../../lib/controllers/peq-workbench-actions';
import { MM3A_CURATED_PRESETS } from '../../lib/mm3a-peq-presets';
import { analyzeHeadroom } from '../../lib/peq-math';
import { aiStore, communityStore, deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';
import { buildAcousticContextFromSnapshot } from '../../lib/stores/ai.svelte';
import type { WorkbenchBandPatch } from '../../lib/stores/eq-workbench.svelte';
import { policyEntryForTrack } from '../../lib/switch-policy';
import type { StudioLocale, WorkspacePeqBand } from '../../lib/types';
import { LiquidGlassSegment, StudioSlider } from '../ui';
import MobileBottomSheet from '../ui/MobileBottomSheet.svelte';
import AiPeqAssistantPanel from './AiPeqAssistantPanel.svelte';
import CommunityGallery from './CommunityGallery.svelte';
import EqFrequencyChart, { BAND_NODE_COLORS } from './EqFrequencyChart.svelte';
import EqTargetLibraryPanel from './EqTargetLibraryPanel.svelte';
import MobileBandInspector from './MobileBandInspector.svelte';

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

let props: Props = $props();

let activeMode = $state<MobilePeqTopMode>('workbench');
let modeInitialized = false;
let templateSheetOpen = $state(false);
let headroomSheetOpen = $state(false);
let toolsSheetOpen = $state(false);
let activeToolTab = $state<MobilePeqToolTab>('presets');
let peqPolicy = $derived(policyEntryForTrack('peq_profile', deviceStore.snapshot.firmwareTrack, { pureBle: deviceStore.isPureBleConnection }));
let canTempWrite = $derived(peqPolicy.policy === 'dual_mode' || peqPolicy.policy === 'temporary_only');
let writePersist = $derived(deviceStore.getSwitchPersistenceMode('peq_profile') === 'persistent');
let writing = $state(false);
let stashNameInput = $state('');
let publishModalOpen = $state(false);
let pillButtonEls = $state<Array<HTMLButtonElement | null>>([]);

$effect(() => {
  if (!modeInitialized) {
    modeInitialized = true;
    activeMode = props.initialMode ?? 'workbench';
  }
});

let resolvedLocale = $derived<StudioLocale>(props.locale ?? i18nStore.locale);
let copy = $derived(getMobilePeqWorkbenchCopy(resolvedLocale));
let resolvedBands = $derived<readonly WorkspacePeqBand[]>(props.bands ?? eqWorkbenchStore.bands);
let resolvedPreGainDb = $derived<number>(
  clampPreGainDb(props.preGainDb ?? eqWorkbenchStore.preGainDb),
);
let resolvedSelectedIndex = $derived.by(() => {
  const raw = props.selectedBandIndex ?? eqWorkbenchStore.selectedBandIndex;
  return resolvedBands.length === 0 ? 0 : Math.max(0, Math.min(resolvedBands.length - 1, raw));
});
let selectedBand = $derived<WorkspacePeqBand | null>(resolvedBands[resolvedSelectedIndex] ?? null);
let resolvedMaxBands = $derived<number>(
  props.maxBands ?? (props.bands ? 18 : PEQ_LIMITS.WORKBENCH_MAX_BANDS),
);
let resolvedHardwareLimit = $derived<number>(
  props.hardwareBandLimit ?? eqWorkbenchStore.hardwareBandLimit,
);
let resolvedDirty = $derived<boolean>(props.dirty ?? eqWorkbenchStore.dirty);
let resolvedCanEdit = $derived<boolean>(props.canEditPeq ?? deviceStore.canWritePeqHardware);
let resolvedAbActive = $derived<boolean>(
  props.abActive ??
    (eqWorkbenchStore.globalBypass ||
      eqWorkbenchStore.deviceCompareMode ||
      eqWorkbenchStore.abActiveStashId !== null),
);
let headroom = $derived(
  analyzeHeadroom(resolvedBands, resolvedPreGainDb, deviceStore.snapshot.stream.sampleRateHz),
);
let canAddMoreBands = $derived(resolvedBands.length < resolvedMaxBands);
let canLiveHardwareBypass = $derived(
  deviceStore.canWritePeqHardware &&
    deviceStore.snapshot.capabilities.supports_volatile_pre_gain &&
    deviceStore.snapshot.capabilities.supports_explicit_flash_save &&
    !deviceStore.snapshot.capabilities.has_stock_pre_gain_flash_wear_bug &&
    deviceStore.snapshot.eqPreset === 'CustomPeq',
);
let aiAcousticContext = $derived(
  buildAcousticContextFromSnapshot(deviceStore.snapshot, resolvedLocale),
);

$effect(() => {
  scrollBandPillIntoView(pillButtonEls[resolvedSelectedIndex]);
});

function switchMode(next: MobilePeqTopMode): void {
  activeMode = next;
  props.onModeChange?.(next);
}

const actions = createMobilePeqActions(
  {
    selectBand: (i) => eqWorkbenchStore.selectBand(i),
    updateBand: (i, p, h) => eqWorkbenchStore.updateBand(i, p, h),
    toggleBandEnabled: (i) => eqWorkbenchStore.toggleBandEnabled(i),
    resetBand: (i) => eqWorkbenchStore.resetBand(i),
    removeBand: (i) => eqWorkbenchStore.removeBand(i),
    addBand: () => eqWorkbenchStore.addBand(),
    loadExternalPreset: (b, g, s, meta) => eqWorkbenchStore.loadExternalPreset(b, g, s, meta),
    setPreGain: (db, h) => eqWorkbenchStore.setPreGain(db, h),
    getStashCount: () => eqWorkbenchStore.stashes.length,
    toggleAbCompare: () => eqWorkbenchStore.toggleAbCompare(),
    toggleDeviceVsDraftCompare: () => eqWorkbenchStore.toggleDeviceVsDraftCompare(),
    writeToDevice: (p) => eqWorkbenchStore.writeToDevice(p),
    loadCuratedPreset: (id) => eqWorkbenchStore.loadCuratedPreset(id),
    saveCurrentToStash: (n) => eqWorkbenchStore.saveCurrentToStash(n),
    syncFromDevice: (b, g, f) => eqWorkbenchStore.syncFromDevice(b, g, f),
    getCanSwitchEqPreset: () => deviceStore.canSwitchEqPreset,
    setEqPreset: (id) => deviceStore.setEqPreset(id),
    getDevicePeqSnapshot: () => ({
      bands: deviceStore.snapshot.peqBands,
      preGainDb: deviceStore.snapshot.preGainDb,
    }),
    applyRemoteCommunityPreset: (p) => communityStore.applyRemotePreset(p),
  },
  {
    getCanAddMoreBands: () => canAddMoreBands,
    getCanEdit: () => resolvedCanEdit,
    getWritePersist: () => writePersist,
    getTemplateLabel: (c) => copy.templateBandsText(c),
    getDefaultStashName: (n) => copy.stashPlaceholder(n),
    onSelectBand: (i) => (props.onSelectBand ? props.onSelectBand(i) : eqWorkbenchStore.selectBand(i)),
    onUpdateBand: (i, p, h) => (props.onUpdateBand ? props.onUpdateBand(i, p, h) : eqWorkbenchStore.updateBand(i, p, h)),
    onToggleBandEnabled: (i) => (props.onToggleBandEnabled ? props.onToggleBandEnabled(i) : eqWorkbenchStore.toggleBandEnabled(i)),
    onResetBand: (i) => (props.onResetBand ? props.onResetBand(i) : eqWorkbenchStore.resetBand(i)),
    onRemoveBand: (i) => (props.onRemoveBand ? props.onRemoveBand(i) : eqWorkbenchStore.removeBand(i)),
    onAddBand: () => (props.onAddBand ? props.onAddBand() : eqWorkbenchStore.addBand()),
    onApplyBandCountTemplate: (c, next) =>
      props.onApplyBandCountTemplate
        ? props.onApplyBandCountTemplate(c, next)
        : eqWorkbenchStore.loadExternalPreset(next.map((b, i) => (resolvedBands[i] ? { ...resolvedBands[i], index: i } : b)), resolvedPreGainDb, null),
    onPreGainChange: (db, h) => (props.onPreGainChange ? props.onPreGainChange(db, h) : eqWorkbenchStore.setPreGain(db, h)),
    onToggleAb: () =>
      props.onToggleAb ? props.onToggleAb() : eqWorkbenchStore.stashes.length > 0 ? eqWorkbenchStore.toggleAbCompare() : eqWorkbenchStore.toggleDeviceVsDraftCompare(),
    onWriteToDevice: async (p) => {
      if (props.onWriteToDevice) await props.onWriteToDevice(p);
      else await eqWorkbenchStore.writeToDevice(p);
      return true;
    },
    closeTemplateSheet: () => (templateSheetOpen = false),
    closeToolsSheet: () => (toolsSheetOpen = false),
    switchToWorkbenchMode: () => switchMode('workbench'),
    setWriting: (v) => (writing = v),
    getWriting: () => writing,
  },
);

function getCuratedPresetName(presetId: string): string {
  return resolveCuratedPresetDisplayName(
    presetId,
    i18nStore.m.eq.curatedPresets.items as Record<string, { name: string; summary: string }>,
  );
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
      items={MOBILE_PEQ_TOP_MODE_ITEMS}
      value={activeMode}
      layout="equal"
      role="tablist"
      ariaLabel={copy.modeAria}
      slotName="mobile-peq-top-mode"
      accent="cyan"
      class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
      trackClass="p-1"
      itemClass="flex min-h-[44px] items-center justify-center rounded-full px-3 text-xs font-semibold"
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
      {#if props.community}
        {@render props.community()}
      {:else}
        <CommunityGallery
          {publishModalOpen}
          onPublishModalChange={(next) => (publishModalOpen = next)}
          onPreviewPreset={actions.previewCommunityPreset}
          onWritePreset={actions.writeCommunityPreset}
        />
      {/if}
    </div>
  {:else}
    {#if eqWorkbenchStore.previewSourceLabel}
      <div
        data-testid="mobile-peq-preview-banner"
        class="flex items-start justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-accent-cyan/40 bg-accent-cyan/10 px-3 py-2 text-xs"
      >
        <div class="flex min-w-0 flex-1 items-start gap-2">
          <Sparkles class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
          <div class="min-w-0 flex-1">
            <p
              class="line-clamp-2 break-words font-semibold leading-snug text-studio-ink"
              title={eqWorkbenchStore.previewSourceLabel}
            >
              {eqWorkbenchStore.previewSourceLabel}
            </p>
            {#if eqWorkbenchStore.previewSourceMeta?.author}
              <p class="truncate text-[10.5px] text-studio-muted">
                {eqWorkbenchStore.previewSourceMeta.author}
              </p>
            {/if}
            <p class="mt-0.5 text-[10.5px] leading-snug text-studio-muted">
              {writePersist
                ? i18nStore.m.eq.workbench.previewOnlyHintPersistent
                : i18nStore.m.eq.workbench.previewOnlyHintTemporary}
            </p>
          </div>
        </div>
        <div class="flex shrink-0 items-center gap-1">
          {#if resolvedCanEdit}
            <button
              type="button"
              disabled={writing}
              onclick={() => void actions.writeToDevice()}
              class="studio-focus-ring inline-flex min-h-[28px] items-center rounded-full bg-accent-amber px-2.5 text-[10.5px] font-semibold text-studio-on-accent"
            >
              {copy.writeLabel}
            </button>
          {/if}
          <button
            type="button"
            aria-label={i18nStore.m.eq.workbench.clearPreviewSource}
            title={i18nStore.m.eq.workbench.clearPreviewSource}
            onclick={() => eqWorkbenchStore.clearPreviewSource()}
            class="studio-focus-ring inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-accent-cyan hover:bg-accent-cyan/20"
          >
            <X class="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>
      </div>
    {/if}

    <!-- 吸顶频响画布槽（外层不透明底遮罩彻底防止滚屏时下方胶囊从顶部圆角漏出残影） -->
    <div
      data-testid="mobile-peq-chart-sticky"
      class="mobile-peq-chart-sticky sticky top-0 z-20 -mx-1 bg-studio-bg px-1 pt-0.5 pb-1"
    >
      <div class="mobile-peq-chart-frame flex w-full flex-col overflow-hidden rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel shadow-[var(--studio-card-shadow)]">
        {#if props.chart}
          {@render props.chart()}
        {:else}
          <EqFrequencyChart touchMode={true} />
        {/if}
      </div>
    </div>

    <!-- 横向 scroll-snap 频段胶囊轨（左：段数模板；中：彩色频段胶囊；右：+ 加段） -->
    <div
      data-testid="mobile-peq-band-pills"
      class="flex h-12 min-w-0 items-center gap-1.5 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel px-1.5 shadow-[var(--studio-card-shadow)]"
    >
      <button
        type="button"
        data-testid="mobile-peq-template-trigger"
        aria-label={copy.bandCountAria}
        onclick={() => (templateSheetOpen = true)}
        class="studio-btn-secondary studio-focus-ring inline-flex min-h-[40px] shrink-0 items-center gap-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 font-mono text-xs font-semibold text-studio-ink tabular-nums"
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
            onclick={() => actions.selectBand(idx)}
            class={[
              'studio-focus-ring inline-flex min-h-[40px] shrink-0 snap-center items-center gap-1.5 rounded-[var(--studio-radius-control)] border px-2.5 font-mono text-[11px] whitespace-nowrap tabular-nums transition-colors',
              idx === resolvedSelectedIndex
                ? 'border-accent-cyan/70 bg-accent-cyan/14 font-semibold text-studio-ink'
                : !band.enabled || band.filter_type === 'Off'
                  ? 'border-dashed border-studio-border bg-studio-bg/60 text-studio-muted'
                  : 'border-transparent bg-studio-surface text-studio-ink hover:border-accent-cyan/40',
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
        onclick={actions.addBand}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] min-w-[40px] shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-ink transition-colors hover:border-accent-cyan/50 hover:text-accent-cyan"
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
            onDragEnd={() => eqWorkbenchStore.commitChange()}
            onUpdate={(patch, recordHistory) => actions.updateBand(resolvedSelectedIndex, patch, recordHistory)}
            onToggleEnabled={() => actions.toggleBandEnabled(resolvedSelectedIndex)}
            onReset={() => actions.resetBand(resolvedSelectedIndex)}
            onRemove={() => actions.removeBand(resolvedSelectedIndex)}
          />
        </div>
      {/if}

      <!-- 平板右侧面板（>= 640px 自动展现频段概览矩阵与快捷精选预设） -->
      <aside class="mobile-peq-tablet-panel hidden min-w-0 space-y-3">
        <div class="rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel p-3.5 shadow-[var(--studio-card-shadow)]">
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
                onclick={() => actions.selectBand(idx)}
                class={[
                  'studio-focus-ring flex min-h-[44px] flex-col items-start justify-center rounded-[var(--studio-radius-inner)] border px-2.5 py-1.5 text-left font-mono text-[11px] tabular-nums transition-colors',
                  idx === resolvedSelectedIndex
                    ? 'border-accent-cyan/70 bg-accent-cyan/14 text-studio-ink'
                    : 'border-transparent bg-studio-surface text-studio-muted hover:text-studio-ink',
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

        <div class="rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel p-3.5 shadow-[var(--studio-card-shadow)]">
          <h3 class="mb-2 text-xs font-bold tracking-tight text-studio-ink">
            {copy.quickPresetsTitle}
          </h3>
          <div class="grid grid-cols-2 gap-1.5">
            {#each MM3A_CURATED_PRESETS.slice(0, 4) as preset (preset.id)}
              <button
                type="button"
                onclick={() => actions.loadCuratedPreset(preset.id)}
                class="studio-focus-ring flex min-h-[44px] flex-col items-start justify-center rounded-[var(--studio-radius-inner)] border border-transparent bg-studio-surface px-2.5 py-1.5 text-left transition-colors hover:border-accent-cyan/50"
              >
                <span
                  class="line-clamp-2 w-full break-words text-xs font-semibold leading-snug text-studio-ink"
                  title={getCuratedPresetName(preset.id)}
                >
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

    <!-- 吸底 56px 高频操作条：直通 · A/B 对比 · Pre-Gain 防削波胶囊 · 工具抽屉 · 写入音箱 -->
    <div
      data-testid="mobile-peq-action-bar"
      class="mobile-peq-action-bar studio-surface-glass sticky z-30 flex min-h-[56px] min-w-0 items-center justify-between gap-1 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel/95 px-1 py-1.5 shadow-lg min-[390px]:px-1.5 sm:gap-1.5 sm:px-2"
    >
      <button
        type="button"
        data-testid="mobile-peq-bypass-btn"
        aria-pressed={eqWorkbenchStore.globalBypass}
        aria-label={canLiveHardwareBypass ? i18nStore.m.eq.proToolbar.bypassTooltipLive : i18nStore.m.eq.proToolbar.bypassTooltipPreview}
        title={canLiveHardwareBypass ? i18nStore.m.eq.proToolbar.bypassTooltipLive : i18nStore.m.eq.proToolbar.bypassTooltipPreview}
        disabled={eqWorkbenchStore.isApplyingBypass}
        onclick={() => void eqWorkbenchStore.toggleGlobalBypassLive({ canLiveHardwareBypass })}
        class={[
          'studio-focus-ring inline-flex min-h-[44px] min-w-[38px] shrink-0 items-center justify-center gap-1 whitespace-nowrap rounded-full border px-1.5 text-[11px] font-semibold transition-colors disabled:opacity-65 min-[390px]:min-w-[44px] min-[390px]:px-2 min-[390px]:text-xs sm:px-3',
          eqWorkbenchStore.globalBypass
            ? 'border-accent-amber/65 bg-accent-amber/15 text-accent-amber'
            : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-ink hover:border-accent-amber/40',
        ]}
      >
        <AudioLines class="h-4 w-4 shrink-0" aria-hidden="true" />
        <span class="hidden sm:inline">
          {eqWorkbenchStore.globalBypass ? i18nStore.m.eq.proToolbar.bypassActive : i18nStore.m.eq.proToolbar.bypass}
        </span>
      </button>

      <button
        type="button"
        data-testid="mobile-peq-ab-btn"
        aria-pressed={resolvedAbActive}
        aria-label={copy.abAria}
        onclick={actions.toggleAb}
        class={[
          'studio-focus-ring inline-flex min-h-[44px] shrink-0 items-center justify-center gap-1 whitespace-nowrap rounded-full border px-2 text-[11px] font-semibold transition-colors min-[390px]:px-2.5 min-[390px]:text-xs sm:px-3',
          resolvedAbActive
            ? 'border-accent-amber/65 bg-accent-amber/15 text-accent-amber'
            : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-ink hover:border-accent-amber/40',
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
          'studio-focus-ring inline-flex min-h-[44px] min-w-0 shrink items-center justify-center gap-1 whitespace-nowrap rounded-full border px-2 font-mono text-[11px] font-semibold tabular-nums transition-colors min-[390px]:px-2.5 min-[390px]:text-xs sm:flex-1',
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
        <span class="hidden sm:inline">{copy.headroomPrefix}</span>
        <span class="truncate">{resolvedPreGainDb.toFixed(1)} dB</span>
      </button>

      <button
        type="button"
        data-testid="mobile-peq-tools-btn"
        aria-label={copy.toolsAria}
        onclick={() => (toolsSheetOpen = true)}
        class="studio-focus-ring inline-flex min-h-[44px] shrink-0 items-center justify-center gap-1 whitespace-nowrap rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2 text-[11px] font-semibold text-studio-ink transition-colors hover:border-accent-cyan/45 min-[390px]:px-2.5 min-[390px]:text-xs sm:px-3"
      >
        <MoreHorizontal class="h-3.5 w-3.5 shrink-0 min-[390px]:h-4 min-[390px]:w-4" aria-hidden="true" />
        <span>{copy.toolsLabel}</span>
      </button>

      <button
        type="button"
        data-testid="mobile-peq-write-btn"
        disabled={!resolvedCanEdit || writing}
        aria-label={copy.writeAria}
        onclick={() => void actions.writeToDevice()}
        class="studio-btn-primary studio-focus-ring studio-disabled-accent relative inline-flex min-h-[44px] shrink-0 items-center justify-center gap-1 whitespace-nowrap rounded-full border border-transparent bg-accent-amber px-2.5 text-[11px] font-semibold text-studio-on-accent min-[390px]:px-3 min-[390px]:text-xs sm:gap-1.5 sm:px-3.5"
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
      <button type="button" data-template-count={count} disabled={count > resolvedHardwareLimit} onclick={() => count <= resolvedHardwareLimit && actions.applyBandTemplate(count)} class={['studio-focus-ring studio-disabled-surface flex min-h-[48px] flex-col items-center justify-center rounded-[var(--studio-radius-control)] border font-mono text-xs font-semibold tabular-nums transition-colors', resolvedBands.length === count ? 'border-accent-cyan/70 bg-accent-cyan/15 text-accent-cyan' : 'border-transparent bg-studio-surface text-studio-ink hover:border-accent-cyan/45']}>
        <span>{copy.templateBandsText(count)}</span>
      </button>
    {/each}
  </div>

  <p class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface px-3 py-2 text-xs text-studio-muted">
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
      <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-2.5">
        <div class="text-[10.5px] text-studio-muted">{copy.headroomCurrentLabel}</div>
        <div class="mt-0.5 font-mono text-sm font-bold text-studio-ink tabular-nums">
          {resolvedPreGainDb.toFixed(1)} dB
        </div>
      </div>
      <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-2.5">
        <div class="text-[10.5px] text-studio-muted">{copy.headroomPeakBoost}</div>
        <div class="mt-0.5 font-mono text-sm font-bold text-studio-ink tabular-nums">
          +{headroom.peakBoostDb.toFixed(1)} dB
        </div>
      </div>
      <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-2.5">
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

    <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3">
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
        min={Math.min(-24, resolvedPreGainDb)}
        max={PEQ_LIMITS.PRE_GAIN_MAX}
        step={0.1}
        ariaLabel={copy.headroomAria}
        accentColor={headroom.isClipping ? 'var(--color-accent-rose)' : 'var(--color-accent-emerald)'}
        onpointerdown={() => eqWorkbenchStore.beginDragHistory()}
        onpointerup={() => eqWorkbenchStore.commitChange()}
        onpointercancel={() => eqWorkbenchStore.commitChange()}
        oninput={(val) => actions.updatePreGain(val, false)}
        onchange={(val) => actions.updatePreGain(val, true)}
      />
    </div>

    <button
      type="button"
      data-testid="mobile-peq-apply-suggested-pregain"
      onclick={() => actions.updatePreGain(headroom.suggestedPreGainDb, true)}
      class="studio-focus-ring flex min-h-[44px] w-full items-center justify-center gap-1.5 rounded-full border border-accent-cyan/50 bg-accent-cyan/12 px-3 text-xs font-semibold text-accent-cyan transition-colors hover:bg-accent-cyan/20"
    >
      <ShieldCheck class="h-4 w-4" aria-hidden="true" />
      <span>{copy.headroomApplySuggested(headroom.suggestedPreGainDb.toFixed(1))}</span>
    </button>

    <div class="flex items-center justify-between rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface px-3 py-2">
      <span class="text-xs font-semibold text-studio-ink">{copy.writeModeLabel}</span>
      <div class="flex items-center gap-1.5">
        <button type="button" disabled={!canTempWrite} aria-pressed={!writePersist} onclick={() => deviceStore.setSwitchPersistenceMode('peq_profile', 'temporary')} class={['studio-focus-ring studio-disabled-surface min-h-[36px] rounded-full border px-3 text-xs font-semibold transition-colors', !writePersist ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan' : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-muted']}>
          {copy.writeModeTemp}
        </button>
        <button type="button" disabled={peqPolicy.policy === 'temporary_only'} aria-pressed={writePersist} onclick={() => deviceStore.setSwitchPersistenceMode('peq_profile', 'persistent')} class={['studio-focus-ring studio-disabled-surface min-h-[36px] rounded-full border px-3 text-xs font-semibold transition-colors', writePersist ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber' : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-muted']}>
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
  heightClass="h-[78dvh]"
  testId="mobile-peq-tools-sheet"
>
  {#snippet icon()}
    <Sparkles class="h-4 w-4 text-accent-cyan" aria-hidden="true" />
  {/snippet}

  <LiquidGlassSegment
    items={MOBILE_PEQ_TOOL_TAB_ITEMS}
    value={activeToolTab}
    layout="equal"
    role="tablist"
    ariaLabel={copy.toolsSheetTitle}
    slotName="mobile-peq-tool-tabs"
    accent="cyan"
    class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
    itemClass="flex min-h-[40px] items-center justify-center rounded-full px-1.5 text-[11px] font-semibold"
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
            class="studio-focus-ring inline-flex min-h-[36px] items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 text-xs font-medium text-studio-muted hover:text-studio-ink"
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
              onclick={() => void actions.selectHardwarePreset(hwPreset.id)}
              class="studio-focus-ring studio-disabled-surface min-h-[44px] rounded-[var(--studio-radius-inner)] border border-transparent bg-studio-surface px-3 text-left text-xs font-semibold text-studio-ink transition-colors hover:border-accent-cyan/45"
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
              onclick={() => actions.loadCuratedPreset(preset.id)}
              class={[
                'studio-focus-ring flex min-h-[48px] items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border px-3 py-2 text-left transition-colors',
                eqWorkbenchStore.activeCuratedPresetId === preset.id
                  ? 'border-accent-cyan/65 bg-accent-cyan/12'
                  : 'border-transparent bg-studio-surface hover:border-accent-cyan/45',
              ]}
            >
              <span
                class="line-clamp-2 min-w-0 flex-1 break-words text-xs font-semibold leading-snug text-studio-ink"
                title={getCuratedPresetName(preset.id)}
              >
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
        maxBands={resolvedHardwareLimit}
        defaultExpanded={true} hideCollapseToggle={true}
        onLoadPreview={actions.loadAiPreview}
        onOpenSettings={() => {
          toolsSheetOpen = false;
          props.onOpenSettings?.();
        }}
      />
    </div>
  {:else if activeToolTab === 'stashes'}
    <div class="space-y-3" data-testid="mobile-peq-tools-stashes">
      <form
        onsubmit={(e) => {
          e.preventDefault();
          actions.saveStash(stashNameInput);
          stashNameInput = '';
        }}
        class="flex items-center gap-2"
      >
        <input
          type="text"
          bind:value={stashNameInput}
          placeholder={copy.stashPlaceholder(eqWorkbenchStore.stashes.length + 1)}
          class="studio-focus-ring min-h-[44px] min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 text-xs text-studio-ink placeholder:text-studio-subtle"
        />
        <button
          type="submit"
          class="studio-focus-ring inline-flex min-h-[44px] shrink-0 items-center gap-1.5 rounded-full bg-accent-cyan px-3.5 text-xs font-semibold text-studio-on-accent"
        >
          <Bookmark class="h-3.5 w-3.5" aria-hidden="true" />
          <span>{copy.stashSave}</span>
        </button>
      </form>

      {#if eqWorkbenchStore.stashes.length === 0}
        <p class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-4 text-center text-xs text-studio-muted">
          {copy.stashEmpty}
        </p>
      {:else}
        <div class="space-y-2">
          {#each eqWorkbenchStore.stashes as slot (slot.id)}
            <div class="flex items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-2.5">
              <div class="min-w-0">
                <div
                  class="line-clamp-2 break-words text-xs font-semibold leading-snug text-studio-ink"
                  title={slot.name}
                >
                  {slot.name}
                </div>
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
                  class="studio-focus-ring min-h-[36px] rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3 text-xs font-medium text-studio-ink"
                >
                  {copy.stashLoad}
                </button>
                <button
                  type="button"
                  onclick={() => eqWorkbenchStore.toggleCompareStash(slot.id)}
                  class="studio-focus-ring min-h-[36px] rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3 text-xs font-medium text-studio-muted hover:text-studio-ink"
                >
                  {copy.stashCompare}
                </button>
                <button
                  type="button"
                  aria-label={copy.stashDelete}
                  onclick={() => eqWorkbenchStore.deleteStash(slot.id)}
                  class="studio-focus-ring inline-flex min-h-[36px] min-w-[36px] items-center justify-center rounded-full border border-[var(--studio-card-border)] bg-studio-panel text-studio-muted hover:text-accent-rose"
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
        {#if props.onOpenAutoEq}
          <button
            type="button"
            onclick={() => {
              toolsSheetOpen = false;
              props.onOpenAutoEq?.();
            }}
            class="studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 text-xs font-semibold text-studio-ink"
          >
            <Wand2 class="h-4 w-4 text-accent-amber" aria-hidden="true" />
            <span>{copy.openAutoEqBtn}</span>
          </button>
        {/if}
        {#if props.onOpenApo}
          <button
            type="button"
            onclick={() => {
              toolsSheetOpen = false;
              props.onOpenApo?.();
            }}
            class="studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 text-xs font-semibold text-studio-ink"
          >
            <FileUp class="h-4 w-4 text-accent-cyan" aria-hidden="true" />
            <span>{copy.openApoBtn}</span>
          </button>
        {/if}
        {#if props.onOpenPublish}
          <button
            type="button"
            onclick={() => {
              toolsSheetOpen = false;
              props.onOpenPublish?.();
            }}
            class="studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 text-xs font-semibold text-studio-ink"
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
    --mobile-eq-plot-height: 170px;
  }

  @container mobile-peq-workbench (min-width: 375px) {
    .mobile-peq-chart-frame {
      --mobile-eq-plot-height: 178px;
    }
  }

  @container mobile-peq-workbench (min-width: 416px) {
    .mobile-peq-chart-frame {
      --mobile-eq-plot-height: 186px;
    }
  }

  @container mobile-peq-workbench (min-width: 640px) {
    .mobile-peq-chart-frame {
      --mobile-eq-plot-height: 204px;
    }

    .mobile-peq-editor-grid {
      grid-template-columns: minmax(0, 44%) minmax(0, 56%);
      align-items: start;
    }

    .mobile-peq-tablet-panel {
      display: block;
    }
  }

  .mobile-peq-action-bar {
    bottom: calc(5.75rem + max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px)));
  }

  :global(:root[data-os='android']) .mobile-peq-action-bar {
    bottom: calc(6.25rem + max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px)));
  }

  :global([data-native-ios-tabbar='1']) .mobile-peq-action-bar {
    bottom: calc(var(--native-ios-tabbar-clearance, 5.75rem) + max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px)));
  }

  .mobile-pill-scroll { scrollbar-width: none; }
  .mobile-pill-scroll::-webkit-scrollbar { display: none; }
</style>

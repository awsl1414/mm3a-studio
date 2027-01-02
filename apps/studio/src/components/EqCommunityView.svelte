<script lang="ts">
import {
  ArrowLeftRight,
  ArrowUpDown,
  AudioLines,
  Info,
  Minus,
  PanelLeft,
  Plus,
  Redo2,
  RotateCcw,
  Sliders,
  Sparkles,
  Undo2,
  X,
} from '@lucide/svelte';
import { onMount, tick, untrack } from 'svelte';
import { type Mm3aBandCountPresetId, PEQ_LIMITS } from '../lib/constants';
import {
  buildBandCountPresetOptions,
  clampNormalizeDbInput,
  clampNormalizeHzInput,
  clampWorkbenchPreGainStep,
  dispatchWorkbenchKeydown,
  isEditableKeyboardTarget,
  writeCommunityPresetAndSync,
} from '../lib/controllers/peq-workbench-actions';
import { aiStore, communityStore, deviceStore, eqWorkbenchStore } from '../lib/stores';
import { buildAcousticContextFromSnapshot } from '../lib/stores/ai.svelte';
import type { CommunityPresetRemoteDto, PeqBand } from '../lib/types';
import { useViewActive, useViewI18n } from '../lib/view-active-context';
import AiPeqAssistantPanel, { type AiPeqPreviewPayload } from './eq/AiPeqAssistantPanel.svelte';
import AutoEqApoModal from './eq/AutoEqApoModal.svelte';
import CommunityGallery from './eq/CommunityGallery.svelte';
import EqActionRail from './eq/EqActionRail.svelte';
import EqChannelStrip from './eq/EqChannelStrip.svelte';
import EqFrequencyChart from './eq/EqFrequencyChart.svelte';
import EqTargetLibraryPanel from './eq/EqTargetLibraryPanel.svelte';
import Mm3aPresetDrawer from './eq/Mm3aPresetDrawer.svelte';
import MobilePeqWorkbench from './eq/MobilePeqWorkbench.svelte';
import ContextualGuideSlot from './onboarding/ContextualGuideSlot.svelte';
import { InfoTip, LiquidGlassSegment, PageContainer } from './ui';

let workbenchEl: HTMLElement | null = $state(null);
let presetDrawerEl: HTMLElement | null = $state(null);
let viewportWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 1220);
let targetPanelUserOverride = $state<boolean | null>(null);
let presetDrawerExpanded = $state(false);
let autoEqApoOpen = $state(false);
let autoEqApoTab = $state<'autoeq' | 'apo'>('autoeq');
let publishModalOpen = $state(false);
// 冷挂载分两帧：首帧直出主频响图与参数推子台，次屏预设抽屉与社区画廊延后一帧挂载以控单帧阻塞。
let secondarySectionsMounted = $state(typeof requestAnimationFrame !== 'function');

const isViewActive = useViewActive();
const viewI18n = useViewI18n();
const normalizeModeItems = [{ id: 'absolute' as const }, { id: 'relative' as const }];

let m = $derived(viewI18n.m);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let aiAcousticContext = $derived(
  buildAcousticContextFromSnapshot(deviceStore.snapshot, viewI18n.locale),
);
let canLiveHardwareBypass = $derived.by(() => {
  const c = deviceStore.snapshot.capabilities;
  return (
    deviceStore.canWritePeqHardware &&
    c.supports_volatile_pre_gain &&
    c.supports_explicit_flash_save &&
    !c.has_stock_pre_gain_flash_wear_bug &&
    deviceStore.snapshot.eqPreset === 'CustomPeq'
  );
});
let targetPanelOpen = $derived(
  targetPanelUserOverride !== null ? targetPanelUserOverride : viewportWidth >= 1280,
);
let bandPresetOptions = $derived(
  buildBandCountPresetOptions(
    eqWorkbenchStore.bands.length,
    eqWorkbenchStore.hardwareBandLimit,
    m.eq.workbench.bandPresets,
  ),
);

onMount(() => {
  eqWorkbenchStore.syncFromDevice(
    deviceStore.snapshot.peqBands,
    deviceStore.snapshot.preGainDb,
    false,
  );
  const kickOffDeferredLoads = () => {
    secondarySectionsMounted = true;
    void eqWorkbenchStore.loadOfficialFrCatalog({ force: false });
    void communityStore.refreshAll({ force: false });
  };
  if (typeof requestAnimationFrame !== 'function') {
    kickOffDeferredLoads();
    return;
  }
  let disposed = false;
  let kicked = false;
  const runDeferredOnce = () => {
    if (disposed || kicked) return;
    kicked = true;
    kickOffDeferredLoads();
  };
  const rafId = requestAnimationFrame(runDeferredOnce);
  // 窗口遮挡态下 rAF 可能被节流挂起，增加 50 ms 定时器兜底保障预设抽屉与社区画廊稳定挂载。
  const fallbackTimer = setTimeout(runDeferredOnce, 50);
  return () => {
    disposed = true;
    cancelAnimationFrame(rafId);
    clearTimeout(fallbackTimer);
  };
});

$effect(() => {
  // 隐藏保活期间暂停同步设备 PEQ 快照，避免在 Console 切换快捷 EQ 时级联触发隐藏 EQ 工作台 DOM 变更；
  // 切回可见态后立即同步最新设备曲线。
  if (!isViewActive()) return;
  const bands = deviceStore.snapshot.peqBands;
  const preGainDb = deviceStore.snapshot.preGainDb;
  untrack(() => eqWorkbenchStore.syncFromDevice(bands, preGainDb, false));
});

function handleWorkbenchKeydown(event: KeyboardEvent): void {
  if (!isViewActive() || autoEqApoOpen || publishModalOpen) return;
  if (isEditableKeyboardTarget(event.target)) return;
  dispatchWorkbenchKeydown(event, {
    globalBypass: eqWorkbenchStore.globalBypass,
    deviceCompareMode: eqWorkbenchStore.deviceCompareMode,
    toggleGlobalBypass: () =>
      void eqWorkbenchStore.toggleGlobalBypassLive({ canLiveHardwareBypass }),
    toggleDeviceVsDraftCompare: () => eqWorkbenchStore.toggleDeviceVsDraftCompare(),
    undo: () => eqWorkbenchStore.undo(),
    redo: () => eqWorkbenchStore.redo(),
  });
}

function handleBandPresetSelect(event: Event): void {
  const count = Number((event.currentTarget as HTMLSelectElement).value) as Mm3aBandCountPresetId;
  if (Number.isFinite(count)) {
    eqWorkbenchStore.applyBandCountPreset(count);
  }
}

const toggleTargetPanel = () => {
  targetPanelUserOverride = !targetPanelOpen;
};
const stepPreGain = (delta: number) =>
  eqWorkbenchStore.setPreGain(clampWorkbenchPreGainStep(eqWorkbenchStore.preGainDb, delta), true);

function handleNormalizeDbChange(event: Event): void {
  const input = event.currentTarget as HTMLInputElement;
  const clamped = clampNormalizeDbInput(Number(input.value));
  if (clamped !== null) {
    eqWorkbenchStore.setNormalizeDb(clamped);
    input.value = String(clamped);
  } else {
    input.value = String(eqWorkbenchStore.normalizeDb);
  }
}

function handleNormalizeHzChange(event: Event): void {
  const input = event.currentTarget as HTMLInputElement;
  const clamped = clampNormalizeHzInput(Number(input.value));
  if (clamped !== null) {
    eqWorkbenchStore.setNormalizeHz(clamped);
    input.value = String(clamped);
  } else {
    input.value = String(eqWorkbenchStore.normalizeHz);
  }
}

function loadPreviewAndScroll(
  bands: readonly PeqBand[],
  preGainDb: number,
  label: string,
  meta?: { author?: string | null; summary?: string | null; presetId?: string | null },
): void {
  // 仅载入调音台预览供实时对比与 A-B 试听，绝不自动写入硬件 Flash
  eqWorkbenchStore.loadExternalPreset(bands, preGainDb, label, {
    title: label,
    ...meta,
  });
  workbenchEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
}

const handlePreviewCommunityPreset = (preset: CommunityPresetRemoteDto) =>
  loadPreviewAndScroll(preset.bands, preset.preGainDb, preset.title, {
    author: preset.author,
    summary: preset.summary,
    presetId: preset.id,
  });
const handleLoadAiPeqPreview = (payload: AiPeqPreviewPayload) =>
  loadPreviewAndScroll(payload.bands, payload.preGainDb, payload.summary);

async function handleWriteCommunityPreset(preset: CommunityPresetRemoteDto): Promise<boolean> {
  return writeCommunityPresetAndSync(preset, {
    applyRemotePreset: (p) => communityStore.applyRemotePreset(p),
    getDevicePeqSnapshot: () => ({
      bands: deviceStore.snapshot.peqBands,
      preGainDb: deviceStore.snapshot.preGainDb,
    }),
    syncWorkbenchFromDevice: (b, g, force) => eqWorkbenchStore.syncFromDevice(b, g, force),
  });
}

function openAutoEqModal(tab: 'autoeq' | 'apo'): void {
  autoEqApoTab = tab;
  autoEqApoOpen = true;
}

async function handleOpenPresets(): Promise<void> {
  secondarySectionsMounted = true;
  presetDrawerExpanded = true;
  await tick();
  presetDrawerEl?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}
</script>

<svelte:window bind:innerWidth={viewportWidth} onkeydown={handleWorkbenchKeydown} />

<PageContainer>
  <ContextualGuideSlot view="eq_community" />
  {#if isMobileFormFactor}
    <MobilePeqWorkbench
      onOpenAutoEq={() => openAutoEqModal('autoeq')}
      onOpenApo={() => openAutoEqModal('apo')}
      onOpenSettings={() => deviceStore.navigateSection('settings')}
    />
  {:else}
    <!-- 专业声学参数均衡调音台 -->
    <section
      bind:this={workbenchEl}
      data-testid="eq-workbench"
      class="studio-section-card min-w-0 space-y-3 rounded-[var(--studio-radius-card)] border bg-studio-panel p-4 sm:p-5"
    >
      <!-- 第 1 层：标题 + 段数下拉 + 状态胶囊 + 唯一视图与编辑按钮组 -->
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex min-w-0 flex-wrap items-center gap-2">
          <div
            class="flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/12 text-accent-cyan"
          >
            <Sliders class="h-3.5 w-3.5" />
          </div>
          <h2 class="truncate text-sm font-bold tracking-tight text-studio-ink">
            {m.eq.workbench.title}
          </h2>

          <select
            data-testid="eq-band-preset-selector"
            aria-label={m.eq.workbench.bandPresets.ariaLabel}
            value={eqWorkbenchStore.bands.length}
            onchange={handleBandPresetSelect}
            class="studio-focus-ring h-7 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2.5 font-mono text-[11px] font-semibold text-studio-ink tabular-nums focus:border-accent-cyan/60 focus:outline-none"
          >
            {#if !bandPresetOptions.some((opt) => opt.preset.count === eqWorkbenchStore.bands.length)}
              <option
                value={eqWorkbenchStore.bands.length}
                class="bg-studio-panel text-studio-ink"
              >
                {m.eq.workbench.bandPresets.chipLabel(eqWorkbenchStore.bands.length)}
              </option>
            {/if}
            {#each bandPresetOptions as opt (opt.preset.count)}
              <option
                value={opt.preset.count}
                disabled={opt.locked}
                class="bg-studio-panel text-studio-ink"
              >
                {m.eq.workbench.bandPresets.chipLabel(opt.preset.count)}
              </option>
            {/each}
          </select>

          {#if eqWorkbenchStore.dirty}
            <span
              data-testid="eq-workbench-dirty-badge"
              class="inline-flex items-center gap-1.5 rounded-full border border-accent-amber/45 bg-accent-amber/12 px-2 py-0.5 text-[10px] font-semibold text-accent-amber"
            >
              <span
                class={[
                  'eq-dirty-dot h-1.5 w-1.5 rounded-full bg-accent-amber',
                  isViewActive() && 'eq-dirty-dot-live',
                ]}
              ></span>
              {m.eq.workbench.dirtyBadge}
            </span>
          {/if}
        </div>

        <div class="flex shrink-0 flex-wrap items-center gap-1.5">
          <button
            type="button"
            data-testid="eq-pro-bypass-btn"
            aria-pressed={eqWorkbenchStore.globalBypass}
            title={canLiveHardwareBypass
              ? m.eq.proToolbar.bypassTooltipLive
              : m.eq.proToolbar.bypassTooltipPreview}
            disabled={eqWorkbenchStore.isApplyingBypass}
            onclick={() => void eqWorkbenchStore.toggleGlobalBypassLive({ canLiveHardwareBypass })}
            class={`studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-medium disabled:opacity-65 ${
              eqWorkbenchStore.globalBypass
                ? 'border-accent-amber/65 bg-accent-amber/15 text-accent-amber'
                : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-muted hover:text-studio-ink'
            }`}
          >
            <AudioLines class="h-3.5 w-3.5" />
            <span>
              {eqWorkbenchStore.globalBypass
                ? m.eq.proToolbar.bypassActive
                : m.eq.proToolbar.bypass}
            </span>
          </button>

          <button
            type="button"
            data-testid="eq-pro-compare-device-btn"
            aria-pressed={eqWorkbenchStore.deviceCompareMode}
            onclick={() => eqWorkbenchStore.toggleDeviceVsDraftCompare()}
            class={`studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-medium ${
              eqWorkbenchStore.deviceCompareMode
                ? 'border-accent-emerald/65 bg-accent-emerald/15 text-accent-emerald'
                : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-muted hover:text-studio-ink'
            }`}
          >
            <ArrowLeftRight class="h-3.5 w-3.5" />
            <span>
              {eqWorkbenchStore.deviceCompareMode
                ? m.eq.proToolbar.compareDraft
                : m.eq.proToolbar.compareDevice}
            </span>
          </button>

          <button
            type="button"
            onclick={toggleTargetPanel}
            aria-pressed={targetPanelOpen}
            class={`studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs font-medium ${
              targetPanelOpen
                ? 'border-accent-cyan/60 bg-accent-cyan/14 text-accent-cyan'
                : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-muted hover:text-studio-ink'
            }`}
          >
            <PanelLeft class="h-3.5 w-3.5" />
            <span>{m.eq.workbench.toggleTargetPanel}</span>
          </button>

          <button
            type="button"
            data-testid="eq-pro-sort-hz-btn"
            title={m.eq.proToolbar.sortByFreq}
            aria-label={m.eq.proToolbar.sortByFreq}
            onclick={() => eqWorkbenchStore.sortBandsByFreq()}
            class="studio-btn-secondary studio-focus-ring inline-flex h-7 w-7 items-center justify-center rounded-full border border-[var(--studio-card-border)] bg-studio-surface text-studio-muted hover:text-studio-ink"
          >
            <ArrowUpDown class="h-3.5 w-3.5" />
          </button>

          <div class="inline-flex items-center rounded-full border border-[var(--studio-card-border)] bg-studio-surface p-0.5">
            <button
              type="button"
              disabled={!eqWorkbenchStore.canUndo}
              title={m.eq.workbench.undo}
              aria-label={m.eq.workbench.undo}
              onclick={() => eqWorkbenchStore.undo()}
              class="studio-focus-ring inline-flex h-6 w-6 items-center justify-center rounded-full text-studio-muted transition-colors hover:bg-studio-elevated hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
            >
              <Undo2 class="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              disabled={!eqWorkbenchStore.canRedo}
              title={m.eq.workbench.redo}
              aria-label={m.eq.workbench.redo}
              onclick={() => eqWorkbenchStore.redo()}
              class="studio-focus-ring inline-flex h-6 w-6 items-center justify-center rounded-full text-studio-muted transition-colors hover:bg-studio-elevated hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
            >
              <Redo2 class="h-3.5 w-3.5" />
            </button>
          </div>

          <button
            type="button"
            disabled={eqWorkbenchStore.bands.length >= PEQ_LIMITS.WORKBENCH_MAX_BANDS}
            onclick={() => eqWorkbenchStore.addBand()}
            class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1 rounded-full border border-accent-cyan/50 bg-accent-cyan/12 px-2.5 py-1 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/22 disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-bg/60 disabled:text-studio-disabled"
          >
            <Plus class="h-3.5 w-3.5" />
            <span>{m.eq.workbench.addBand}</span>
          </button>

          <InfoTip
            text={m.eq.proToolbar.doubleClickHint}
            title={m.eq.workbench.tipsTitle}
            testId="eq-shortcuts-tip"
          />
        </div>
      </div>

      <!-- 预览来源上下文条（完整展示长预设名称、作者与余量，零截断） -->
      {#if eqWorkbenchStore.previewSourceLabel}
        <div
          data-testid="eq-preview-source-banner"
          class="flex flex-wrap items-start justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-accent-cyan/35 bg-accent-cyan/8 px-3 py-2 text-xs"
        >
          <div class="flex min-w-0 flex-1 items-start gap-2">
            <span class="mt-0.5 inline-flex shrink-0 items-center gap-1 rounded-full border border-accent-cyan/45 bg-accent-cyan/14 px-2 py-0.5 text-[10px] font-semibold text-accent-cyan">
              <Sparkles class="h-3 w-3 shrink-0" />
              <span>{m.eq.workbench.previewSourceTag}</span>
            </span>
            <div class="min-w-0 flex-1 space-y-0.5">
              <p
                class="break-words font-semibold leading-snug text-studio-ink"
                title={eqWorkbenchStore.previewSourceLabel}
              >
                {eqWorkbenchStore.previewSourceLabel}
              </p>
              <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px] text-studio-muted">
                {#if eqWorkbenchStore.previewSourceMeta?.author}
                  <span class="break-words">{eqWorkbenchStore.previewSourceMeta.author}</span>
                  <span aria-hidden="true">·</span>
                {/if}
                <span class="font-mono tabular-nums">
                  {m.eq.community.bandCountTag(eqWorkbenchStore.activeBandsCount)}
                </span>
                <span aria-hidden="true">·</span>
                <span class="font-mono tabular-nums">
                  {m.eq.community.preGainTag(eqWorkbenchStore.preGainDb.toFixed(1))}
                </span>
                <span aria-hidden="true">·</span>
                <span class="text-accent-cyan" data-testid="eq-preview-persistence-hint">
                  {deviceStore.getSwitchPersistenceMode('peq_profile') === 'persistent'
                    ? m.eq.workbench.previewOnlyHintPersistent
                    : m.eq.workbench.previewOnlyHintTemporary}
                </span>
              </div>
            </div>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            {#if deviceStore.canWritePeqHardware}
              <button
                type="button"
                data-testid="eq-preview-quick-write-btn"
                disabled={eqWorkbenchStore.isWritingHardware}
                onclick={() =>
                  void eqWorkbenchStore.writeToDevice(
                    deviceStore.getSwitchPersistenceMode('peq_profile') === 'persistent',
                  )}
                class="studio-focus-ring studio-disabled-accent inline-flex shrink-0 items-center gap-1 rounded-full border border-transparent bg-accent-cyan px-2.5 py-1 text-[11px] font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
              >
                <span>{m.eq.rail.write}</span>
              </button>
            {/if}
            <button
              type="button"
              data-testid="eq-preview-exit-btn"
              title={m.eq.workbench.clearPreviewSource}
              aria-label={m.eq.workbench.clearPreviewSource}
              onclick={() => eqWorkbenchStore.clearPreviewSource()}
              class="studio-focus-ring inline-flex shrink-0 items-center gap-1 rounded-full border border-accent-cyan/35 bg-studio-surface/90 px-2.5 py-1 text-[11px] font-medium text-accent-cyan transition-colors hover:bg-accent-cyan/18"
            >
              <X class="h-3 w-3 shrink-0" />
              <span>{m.eq.workbench.clearPreviewSource}</span>
            </button>
          </div>
        </div>
      {/if}

      <!-- 第 2 层：整合后的单行声学参数微条（预增益 + 防削波 + 视图标准化 + 段数计数） -->
      <div
        class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/78 px-2.5 py-1.5"
      >
        <div class="flex flex-wrap items-center gap-2">
          <div class="flex items-center gap-1.5">
            <span class="text-[11px] font-medium text-studio-subtle">
              {m.eq.workbench.preGainShort}
            </span>
            <InfoTip
              text={m.eq.workbench.preGainTip}
              title={m.eq.workbench.preGainShort}
              testId="eq-pregain-tip"
            />
            <div class="inline-flex items-center rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-0.5 py-0.5">
              <button
                type="button"
                disabled={eqWorkbenchStore.preGainDb <= PEQ_LIMITS.PRE_GAIN_MIN}
                aria-label={`-${m.eq.workbench.preGainShort}`}
                onclick={() => stepPreGain(-0.5)}
                class="studio-focus-ring inline-flex h-5 w-5 items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
              >
                <Minus class="h-3 w-3" />
              </button>
              <span class="min-w-[52px] px-1 text-center font-mono text-[11px] font-semibold text-accent-amber tabular-nums">
                {eqWorkbenchStore.preGainDb.toFixed(1)} dB
              </span>
              <button
                type="button"
                disabled={eqWorkbenchStore.preGainDb >= PEQ_LIMITS.PRE_GAIN_MAX}
                aria-label={`+${m.eq.workbench.preGainShort}`}
                onclick={() => stepPreGain(0.5)}
                class="studio-focus-ring inline-flex h-5 w-5 items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
              >
                <Plus class="h-3 w-3" />
              </button>
            </div>

            <button
              type="button"
              onclick={() => eqWorkbenchStore.applySuggestedPreGain()}
              class="studio-focus-ring rounded-full border border-accent-cyan/40 bg-accent-cyan/10 px-2.5 py-0.5 font-mono text-[10.5px] font-medium text-accent-cyan tabular-nums transition-colors hover:bg-accent-cyan/20"
            >
              {m.eq.workbench.autoHeadroom(eqWorkbenchStore.suggestedPreGainDb.toFixed(1))}
            </button>
          </div>

          <span class="hidden font-mono text-[10.5px] text-studio-subtle tabular-nums md:inline">
            {m.eq.workbench.bandCounter(
              eqWorkbenchStore.activeBandsCount,
              eqWorkbenchStore.bands.length,
              eqWorkbenchStore.hardwareBandLimit,
            )}
          </span>
        </div>

        <div class="flex flex-wrap items-center gap-1.5">
          <span class="text-[11px] font-medium text-studio-subtle">
            {m.eq.workbench.normalizeLabel}
          </span>
          <InfoTip
            text={m.eq.workbench.normalizeTip}
            title={m.eq.workbench.normalizeLabel}
            testId="eq-normalize-tip"
          />

          <LiquidGlassSegment
            items={normalizeModeItems}
            value={eqWorkbenchStore.normalizeMode}
            layout="fit"
            role="radiogroup"
            ariaLabel={m.eq.workbench.normalizeLabel}
            slotName="eq-normalize-mode"
            accent="cyan"
            trackClass="rounded-full p-0.5 text-[10.5px] [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
            itemClass="flex items-center justify-center rounded-full px-2.5 py-0.5 font-medium"
            onChange={(next) => eqWorkbenchStore.setNormalizeMode(next)}
          >
            {#snippet item({ item: entry, active })}
              <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
                {entry.id === 'absolute'
                  ? m.eq.workbench.normalizeModeAbsolute
                  : m.eq.workbench.normalizeModeRelative}
              </span>
            {/snippet}
          </LiquidGlassSegment>

          {#if eqWorkbenchStore.normalizeMode === 'absolute'}
            <div class="flex items-center gap-1 font-mono text-[10.5px] text-studio-muted tabular-nums">
              <input
                type="number"
                min="30"
                max="110"
                step="1"
                value={eqWorkbenchStore.normalizeDb}
                onchange={handleNormalizeDbChange}
                aria-label={m.eq.workbench.normalizeDbAriaLabel}
                class="w-11 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-1.5 py-0.5 text-center text-studio-ink focus:border-accent-cyan/60 focus:outline-none"
              />
              <span>dB @</span>
              <input
                type="number"
                min={PEQ_LIMITS.FREQ_MIN}
                max={PEQ_LIMITS.FREQ_MAX}
                step="50"
                value={eqWorkbenchStore.normalizeHz}
                onchange={handleNormalizeHzChange}
                aria-label={m.eq.workbench.normalizeHzAriaLabel}
                class="w-14 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-1.5 py-0.5 text-center text-studio-ink focus:border-accent-cyan/60 focus:outline-none"
              />
              <span>Hz</span>
              <button
                type="button"
                title={m.eq.workbench.normalizeReset}
                aria-label={m.eq.workbench.normalizeReset}
                onclick={() => eqWorkbenchStore.resetNormalize()}
                class="inline-flex h-5 w-5 items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink"
              >
                <RotateCcw class="h-3 w-3" />
              </button>
            </div>
          {/if}
        </div>
      </div>

      <!-- 轻量受限态单行芯片（仅在原厂或超设备段数时出现） -->
      {#if deviceStore.showStockFlashGuard || eqWorkbenchStore.exceedsHardwareLimit}
        <div class="flex flex-wrap items-center gap-2 text-[11px]">
          {#if deviceStore.showStockFlashGuard}
            <div class="inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg/75 px-2.5 py-1 text-studio-muted">
              <Info class="h-3 w-3 shrink-0 text-accent-amber" />
              <span>{m.eq.workbench.stockNotice}</span>
              <InfoTip text={m.eq.workbench.stockNoticeDetail} title={m.eq.workbench.stockNotice} />
            </div>
          {/if}

          {#if eqWorkbenchStore.exceedsHardwareLimit}
            <div class="inline-flex items-center gap-1.5 rounded-full border border-accent-amber/35 bg-accent-amber/8 px-2.5 py-1 text-accent-amber">
              <Info class="h-3 w-3 shrink-0" />
              <span>
                {m.eq.workbench.overflowHint(
                  eqWorkbenchStore.bands.length,
                  eqWorkbenchStore.hardwareBandLimit,
                )}
              </span>
            </div>
          {/if}
        </div>
      {/if}

      <!-- 主工作台上排：左目标库（可折叠） + 中主频响图 + 右紧凑操作柱 -->
      <div class="flex min-w-0 flex-col gap-3 lg:flex-row lg:items-stretch">
        <EqTargetLibraryPanel open={targetPanelOpen} />

        <div class="flex min-w-0 flex-1 flex-col">
          <EqFrequencyChart hideLegend={targetPanelOpen} />
        </div>

        <EqActionRail
          onOpenAutoEq={() => openAutoEqModal('autoeq')}
          onOpenApo={() => openAutoEqModal('apo')}
          onOpenPresets={() => void handleOpenPresets()}
        />
      </div>

      <!-- 全宽参数推子台：<= 8 段单行完整展开，9–18 段支持 Bank 1–9 / Bank 10–18 / 双行展开零溢出 -->
      <EqChannelStrip />

      {#if secondarySectionsMounted}
        <!-- MM3A 13 套精选预设（默认折叠为 1 行快捷胶囊条） -->
        <div bind:this={presetDrawerEl}>
          <Mm3aPresetDrawer bind:expanded={presetDrawerExpanded} />
        </div>

        <!-- AI 听感调音助手（只读建议，载入调音台预览，绝不自动写硬件 Flash） -->
        <AiPeqAssistantPanel
          store={aiStore}
          context={aiAcousticContext}
          currentBands={eqWorkbenchStore.bands}
          maxBands={eqWorkbenchStore.hardwareBandLimit}
          onLoadPreview={handleLoadAiPeqPreview}
        />
      {/if}
    </section>

    <!-- 水月雨官方调音社区画廊 -->
    {#if secondarySectionsMounted}
      <CommunityGallery
        {publishModalOpen}
        onPublishModalChange={(open) => (publishModalOpen = open)}
        onPreviewPreset={handlePreviewCommunityPreset}
        onWritePreset={handleWriteCommunityPreset}
      />
    {/if}
  {/if}

  <!-- AutoEQ 与 Equalizer APO / REW 双向导入导出弹窗 -->
  <AutoEqApoModal
    open={autoEqApoOpen}
    initialTab={autoEqApoTab}
    onOpenChange={(open) => (autoEqApoOpen = open)}
  />
</PageContainer>

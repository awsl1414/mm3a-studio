<script lang="ts">
import {
  ArrowLeftRight,
  ArrowUpDown,
  Info,
  Lock,
  Minus,
  PanelLeft,
  Plus,
  Power,
  Redo2,
  RotateCcw,
  Sliders,
  Sparkles,
  Undo2,
  X,
} from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { MM3A_BAND_COUNT_PRESETS, type Mm3aBandCountPresetId, PEQ_LIMITS } from '../lib/constants';
import { aiStore, deviceStore, eqWorkbenchStore, i18nStore } from '../lib/stores';
import { buildAcousticContextFromSnapshot } from '../lib/stores/ai.svelte';
import type { CommunityPresetRemoteDto } from '../lib/types';
import AiPeqAssistantPanel, { type AiPeqPreviewPayload } from './eq/AiPeqAssistantPanel.svelte';
import AutoEqApoModal from './eq/AutoEqApoModal.svelte';
import CommunityGallery from './eq/CommunityGallery.svelte';
import EqActionRail from './eq/EqActionRail.svelte';
import EqChannelStrip from './eq/EqChannelStrip.svelte';
import EqFrequencyChart from './eq/EqFrequencyChart.svelte';
import EqTargetLibraryPanel from './eq/EqTargetLibraryPanel.svelte';
import Mm3aPresetDrawer from './eq/Mm3aPresetDrawer.svelte';
import MobilePeqWorkbench from './eq/MobilePeqWorkbench.svelte';
import { LiquidGlassSegment, PageContainer } from './ui';

let workbenchEl: HTMLElement | null = $state(null);
let viewportWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 1220);
let targetPanelUserOverride = $state<boolean | null>(null);
let autoEqApoOpen = $state(false);
let autoEqApoTab = $state<'autoeq' | 'apo'>('autoeq');
let publishModalOpen = $state(false);

const normalizeModeItems = [{ id: 'absolute' as const }, { id: 'relative' as const }];

let m = $derived(i18nStore.m);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');

let bandPresetOptions = $derived(
  MM3A_BAND_COUNT_PRESETS.map((preset) => {
    const locked = preset.count > eqWorkbenchStore.hardwareBandLimit;
    const active = eqWorkbenchStore.bands.length === preset.count;
    const key = String(preset.count) as keyof typeof m.eq.workbench.bandPresets.items;
    return {
      preset,
      locked,
      active,
      tooltip: locked
        ? m.eq.workbench.bandPresets.lockedTooltip(preset.count)
        : m.eq.workbench.bandPresets.items[key],
    };
  }),
);

function handleSelectBandCountPreset(count: Mm3aBandCountPresetId): void {
  eqWorkbenchStore.applyBandCountPreset(count);
}

let aiAcousticContext = $derived(
  buildAcousticContextFromSnapshot(deviceStore.snapshot, i18nStore.locale),
);

// 窄屏自动收起左侧目标库面板以保证主频响图通透宽阔，同时尊重用户手动开关状态
let targetPanelOpen = $derived(
  targetPanelUserOverride !== null ? targetPanelUserOverride : viewportWidth >= 1280,
);

onMount(() => {
  eqWorkbenchStore.syncFromDevice(
    deviceStore.snapshot.peqBands,
    deviceStore.snapshot.preGainDb,
    false,
  );
  void eqWorkbenchStore.loadOfficialFrCatalog();
  void deviceStore.refreshCommunityAll();
});

$effect(() => {
  // 仅追踪设备快照中的 bands 与 preGainDb，untrack 内部写入避免与 dirty/baselineBands 形成循环
  const bands = deviceStore.snapshot.peqBands;
  const preGainDb = deviceStore.snapshot.preGainDb;
  untrack(() => {
    eqWorkbenchStore.syncFromDevice(bands, preGainDb, false);
  });
});

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (target.isContentEditable) return true;
  return Boolean(target.closest('[contenteditable="true"], [role="textbox"]'));
}

function handleWorkbenchKeydown(event: KeyboardEvent): void {
  if (autoEqApoOpen || publishModalOpen || isEditableTarget(event.target)) {
    return;
  }

  if (event.key === 'Escape') {
    if (eqWorkbenchStore.globalBypass) {
      event.preventDefault();
      eqWorkbenchStore.toggleGlobalBypass();
    } else if (eqWorkbenchStore.deviceCompareMode) {
      event.preventDefault();
      eqWorkbenchStore.toggleDeviceVsDraftCompare();
    }
    return;
  }

  if ((event.metaKey || event.ctrlKey) && !event.altKey) {
    const key = event.key.toLowerCase();
    if (key === 'z') {
      event.preventDefault();
      if (event.shiftKey) {
        eqWorkbenchStore.redo();
      } else {
        eqWorkbenchStore.undo();
      }
    } else if (key === 'y' && event.ctrlKey && !event.metaKey) {
      event.preventDefault();
      eqWorkbenchStore.redo();
    }
  }
}

function toggleTargetPanel(): void {
  targetPanelUserOverride = !targetPanelOpen;
}

function stepPreGain(delta: number): void {
  const next = Math.max(
    PEQ_LIMITS.PRE_GAIN_MIN,
    Math.min(PEQ_LIMITS.PRE_GAIN_MAX, Math.round((eqWorkbenchStore.preGainDb + delta) * 10) / 10),
  );
  eqWorkbenchStore.setPreGain(next, true);
}

function handleNormalizeDbChange(event: Event): void {
  const val = Number((event.currentTarget as HTMLInputElement).value);
  if (!Number.isFinite(val)) return;
  eqWorkbenchStore.setNormalizeDb(Math.max(30, Math.min(110, Math.round(val))));
}

function handleNormalizeHzChange(event: Event): void {
  const val = Number((event.currentTarget as HTMLInputElement).value);
  if (!Number.isFinite(val)) return;
  eqWorkbenchStore.setNormalizeHz(
    Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, Math.round(val))),
  );
}

function handlePreviewCommunityPreset(preset: CommunityPresetRemoteDto): void {
  eqWorkbenchStore.loadExternalPreset(preset.bands, preset.preGainDb, preset.title);
  workbenchEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
}

function handleLoadAiPeqPreview(payload: AiPeqPreviewPayload): void {
  // 仅载入调音台预览供实时对比与 A-B 试听，绝不自动写入硬件 Flash
  eqWorkbenchStore.loadExternalPreset(payload.bands, payload.preGainDb, payload.summary);
  workbenchEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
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

function openAutoEqModal(tab: 'autoeq' | 'apo'): void {
  autoEqApoTab = tab;
  autoEqApoOpen = true;
}
</script>

<svelte:window bind:innerWidth={viewportWidth} onkeydown={handleWorkbenchKeydown} />

<PageContainer>
  {#if isMobileFormFactor}
    <MobilePeqWorkbench
      onOpenAutoEq={() => openAutoEqModal('autoeq')}
      onOpenApo={() => openAutoEqModal('apo')}
      onOpenSettings={() => (deviceStore.activeSection = 'settings')}
    />
  {:else}
    <!-- 专业声学参数均衡调音台 -->
  <section
    bind:this={workbenchEl}
    data-testid="eq-workbench"
    class="studio-section-card min-w-0 space-y-3.5 rounded-2xl border bg-studio-panel p-4 sm:p-5"
  >
    <!-- 顶部主标题与专业调音工具栏 -->
    <div class="flex flex-wrap items-center justify-between gap-2.5">
      <div class="flex min-w-0 items-center gap-2.5">
        <div
          class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/12 text-accent-cyan"
        >
          <Sliders class="h-4 w-4" />
        </div>
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <h2 class="truncate text-sm font-bold tracking-tight text-studio-ink">
              {m.eq.workbench.title(eqWorkbenchStore.bands.length)}
            </h2>

            {#if eqWorkbenchStore.dirty}
              <span
                class="inline-flex items-center gap-1.5 rounded-full border border-accent-amber/45 bg-accent-amber/12 px-2 py-0.5 text-[10px] font-semibold text-accent-amber"
              >
                <span class="eq-dirty-dot h-1.5 w-1.5 rounded-full bg-accent-amber"></span>
                {m.eq.workbench.dirtyBadge}
              </span>
            {/if}

            {#if eqWorkbenchStore.previewSourceLabel}
              <span
                class="inline-flex max-w-full items-center gap-1 rounded-full border border-accent-cyan/45 bg-accent-cyan/12 py-0.5 pr-1 pl-2 text-[10.5px] font-medium text-accent-cyan"
              >
                <Sparkles class="h-3 w-3 shrink-0" />
                <span class="truncate">
                  {m.eq.workbench.previewingSource(eqWorkbenchStore.previewSourceLabel)}
                </span>
                <button
                  type="button"
                  title={m.eq.workbench.clearPreviewSource}
                  aria-label={m.eq.workbench.clearPreviewSource}
                  onclick={() => eqWorkbenchStore.clearPreviewSource()}
                  class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full transition-colors hover:bg-accent-cyan/25"
                >
                  <X class="h-2.5 w-2.5" />
                </button>
              </span>
            {/if}
          </div>
          <p class="truncate text-[11px] text-studio-muted">{m.eq.workbench.subtitle}</p>
        </div>
      </div>

      <!-- 右上专业控制按钮组：原声直通 / 对比设备 / 按频排序 / 目标库 / 撤销重做 / 新增频段 -->
      <div class="flex shrink-0 flex-wrap items-center gap-1.5">
        <button
          type="button"
          data-testid="eq-pro-bypass-btn"
          aria-pressed={eqWorkbenchStore.globalBypass}
          onclick={() => eqWorkbenchStore.toggleGlobalBypass()}
          class={`studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border px-2.5 py-1.5 text-xs font-medium ${
            eqWorkbenchStore.globalBypass
              ? 'border-accent-amber/65 bg-accent-amber/15 text-accent-amber'
              : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
          }`}
        >
          <Power class="h-3.5 w-3.5" />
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
          class={`studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border px-2.5 py-1.5 text-xs font-medium ${
            eqWorkbenchStore.deviceCompareMode
              ? 'border-accent-emerald/65 bg-accent-emerald/15 text-accent-emerald'
              : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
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
          data-testid="eq-pro-sort-hz-btn"
          onclick={() => eqWorkbenchStore.sortBandsByFreq()}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-2.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          <ArrowUpDown class="h-3.5 w-3.5" />
          <span>{m.eq.proToolbar.sortByFreq}</span>
        </button>

        <button
          type="button"
          onclick={toggleTargetPanel}
          aria-pressed={targetPanelOpen}
          class={`studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border px-2.5 py-1.5 text-xs font-medium ${
            targetPanelOpen
              ? 'border-accent-cyan/60 bg-accent-cyan/14 text-accent-cyan'
              : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
          }`}
        >
          <PanelLeft class="h-3.5 w-3.5" />
          <span>{m.eq.workbench.toggleTargetPanel}</span>
        </button>

        <div class="inline-flex items-center rounded-xl border border-studio-border/80 bg-studio-surface p-0.5">
          <button
            type="button"
            disabled={!eqWorkbenchStore.canUndo}
            title={m.eq.workbench.undo}
            aria-label={m.eq.workbench.undo}
            onclick={() => eqWorkbenchStore.undo()}
            class="studio-focus-ring inline-flex h-7 w-7 items-center justify-center rounded-lg text-studio-muted transition-colors hover:bg-studio-elevated hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
          >
            <Undo2 class="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={!eqWorkbenchStore.canRedo}
            title={m.eq.workbench.redo}
            aria-label={m.eq.workbench.redo}
            onclick={() => eqWorkbenchStore.redo()}
            class="studio-focus-ring inline-flex h-7 w-7 items-center justify-center rounded-lg text-studio-muted transition-colors hover:bg-studio-elevated hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
          >
            <Redo2 class="h-3.5 w-3.5" />
          </button>
        </div>

        <button
          type="button"
          disabled={eqWorkbenchStore.bands.length >= PEQ_LIMITS.WORKBENCH_MAX_BANDS}
          onclick={() => eqWorkbenchStore.addBand()}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1 rounded-xl border border-accent-cyan/50 bg-accent-cyan/12 px-2.5 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/22 disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-bg/60 disabled:text-studio-disabled"
        >
          <Plus class="h-3.5 w-3.5" />
          <span>{m.eq.workbench.addBand}</span>
        </button>
      </div>
    </div>

    <!-- MM3A 专属段数架构预设选择器（3 / 5 / 8 / 10 / 12 / 16 / 18，独立于下方 13 套调音风格预设） -->
    <div
      data-testid="eq-band-preset-selector"
      role="group"
      aria-label={m.eq.workbench.bandPresets.ariaLabel}
      class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-bg/78 px-2.5 py-1.5"
    >
      <div class="flex flex-wrap items-center gap-1.5">
        <span class="text-[11px] font-medium text-studio-subtle">
          {m.eq.workbench.bandPresets.label}
        </span>

        <div class="inline-flex flex-wrap items-center gap-1">
          {#each bandPresetOptions as opt (opt.preset.count)}
            <button
              type="button"
              data-testid={`eq-band-preset-${opt.preset.count}`}
              disabled={opt.locked}
              aria-pressed={opt.active}
              title={opt.tooltip}
              onclick={() => handleSelectBandCountPreset(opt.preset.count)}
              class={`studio-focus-ring inline-flex h-6 items-center gap-1 rounded-lg border px-2 font-mono text-[10.5px] font-medium tabular-nums transition-colors ${
                opt.locked
                  ? 'cursor-not-allowed border-studio-border-soft bg-studio-bg/60 text-studio-disabled'
                  : opt.active
                    ? 'border-accent-cyan/65 bg-accent-cyan/16 text-accent-cyan'
                    : 'border-studio-border-soft bg-studio-surface text-studio-muted hover:border-accent-cyan/45 hover:text-studio-ink'
              }`}
            >
              {#if opt.locked}
                <Lock class="h-2.5 w-2.5 shrink-0" />
              {/if}
              <span>{m.eq.workbench.bandPresets.chipLabel(opt.preset.count)}</span>
            </button>
          {/each}
        </div>
      </div>

      <span class="font-mono text-[10.5px] text-studio-subtle tabular-nums">
        {m.eq.workbench.bandCounter(
          eqWorkbenchStore.activeBandsCount,
          eqWorkbenchStore.bands.length,
          eqWorkbenchStore.hardwareBandLimit,
        )}
      </span>
    </div>

    <!-- 顶部精密声学参数条：视图标准化 + 预增益步进 + 自动防削波 -->
    <div
      class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-bg/78 px-2.5 py-2"
    >
      <!-- 视图标准化切换 -->
      <div class="flex flex-wrap items-center gap-1.5">
        <span class="text-[11px] font-medium text-studio-subtle">
          {m.eq.workbench.normalizeLabel}
        </span>

        <LiquidGlassSegment
          items={normalizeModeItems}
          value={eqWorkbenchStore.normalizeMode}
          layout="fit"
          role="radiogroup"
          ariaLabel={m.eq.workbench.normalizeLabel}
          slotName="eq-normalize-mode"
          accent="cyan"
          trackClass="rounded-lg p-0.5 text-[10.5px]"
          itemClass="flex items-center justify-center rounded-md px-2 py-0.5 font-medium"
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
              aria-label="Normalize dB"
              class="w-11 rounded-md border border-studio-border bg-studio-surface px-1.5 py-0.5 text-center text-studio-ink focus:border-accent-cyan/60 focus:outline-none"
            />
            <span>dB @</span>
            <input
              type="number"
              min={PEQ_LIMITS.FREQ_MIN}
              max={PEQ_LIMITS.FREQ_MAX}
              step="50"
              value={eqWorkbenchStore.normalizeHz}
              onchange={handleNormalizeHzChange}
              aria-label="Normalize Hz"
              class="w-14 rounded-md border border-studio-border bg-studio-surface px-1.5 py-0.5 text-center text-studio-ink focus:border-accent-cyan/60 focus:outline-none"
            />
            <span>Hz</span>
            <button
              type="button"
              title={m.eq.workbench.normalizeReset}
              aria-label={m.eq.workbench.normalizeReset}
              onclick={() => eqWorkbenchStore.resetNormalize()}
              class="inline-flex h-5 w-5 items-center justify-center rounded text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink"
            >
              <RotateCcw class="h-3 w-3" />
            </button>
          </div>
        {/if}
      </div>

      <!-- 预增益精细步进 + 自动防削波 + 段数计数 -->
      <div class="flex flex-wrap items-center gap-2">
        <div class="flex items-center gap-1.5">
          <span class="text-[11px] font-medium text-studio-subtle">
            {m.eq.workbench.preGainShort}
          </span>
          <div class="inline-flex items-center rounded-lg border border-studio-border bg-studio-surface px-0.5 py-0.5">
            <button
              type="button"
              aria-label={`-${m.eq.workbench.preGainShort}`}
              onclick={() => stepPreGain(-0.5)}
              class="inline-flex h-5 w-5 items-center justify-center rounded text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink"
            >
              <Minus class="h-3 w-3" />
            </button>
            <span class="min-w-[54px] px-1 text-center font-mono text-[11px] font-semibold text-accent-amber tabular-nums">
              {eqWorkbenchStore.preGainDb.toFixed(1)} dB
            </span>
            <button
              type="button"
              disabled={eqWorkbenchStore.preGainDb >= PEQ_LIMITS.PRE_GAIN_MAX}
              aria-label={`+${m.eq.workbench.preGainShort}`}
              onclick={() => stepPreGain(0.5)}
              class="studio-focus-ring inline-flex h-5 w-5 items-center justify-center rounded text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
            >
              <Plus class="h-3 w-3" />
            </button>
          </div>

          <button
            type="button"
            onclick={() => eqWorkbenchStore.applySuggestedPreGain()}
            class="studio-focus-ring rounded-lg border border-accent-cyan/40 bg-accent-cyan/10 px-2 py-1 font-mono text-[10.5px] font-medium text-accent-cyan tabular-nums transition-colors hover:bg-accent-cyan/20"
          >
            {m.eq.workbench.autoHeadroom(eqWorkbenchStore.suggestedPreGainDb.toFixed(1))}
          </button>
        </div>
      </div>
    </div>

    <!-- 客观轻量状态提示（原厂标准模式 / 超过设备有效段数） -->
    {#if deviceStore.showStockFlashGuard || eqWorkbenchStore.exceedsHardwareLimit}
      <div class="space-y-1.5">
        {#if deviceStore.showStockFlashGuard}
          <div class="flex items-start gap-2 rounded-xl border border-studio-border-soft bg-studio-bg/70 px-3 py-2 text-[11px] text-studio-muted">
            <Info class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber" />
            <span>{m.eq.workbench.stockNotice}</span>
          </div>
        {/if}

        {#if eqWorkbenchStore.exceedsHardwareLimit}
          <div class="flex items-start gap-2 rounded-xl border border-accent-amber/35 bg-accent-amber/8 px-3 py-2 text-[11px] text-accent-amber">
            <Info class="mt-0.5 h-3.5 w-3.5 shrink-0" />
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
        <EqFrequencyChart />
      </div>

      <EqActionRail
        onOpenAutoEq={() => openAutoEqModal('autoeq')}
        onOpenApo={() => openAutoEqModal('apo')}
        onOpenPublish={() => (publishModalOpen = true)}
      />
    </div>

    <!-- 全宽参数推子台：<= 8 段单行完整展开，9–18 段支持 Bank 1–9 / Bank 10–18 / 双行展开零溢出 -->
    <EqChannelStrip />

    <!-- MM3A 13 套专属声学预设分类浏览与音量适配提示 -->
    <Mm3aPresetDrawer />

    <!-- AI 听感调音助手（只读建议，载入调音台预览，绝不自动写硬件 Flash） -->
    <AiPeqAssistantPanel
      store={aiStore}
      context={aiAcousticContext}
      currentBands={eqWorkbenchStore.bands}
      maxBands={eqWorkbenchStore.hardwareBandLimit}
      onLoadPreview={handleLoadAiPeqPreview}
    />
  </section>

  <!-- 水月雨官方调音社区画廊 -->
  <CommunityGallery
    {publishModalOpen}
    onPublishModalChange={(open) => (publishModalOpen = open)}
    onPreviewPreset={handlePreviewCommunityPreset}
    onWritePreset={(preset) => void handleWriteCommunityPreset(preset)}
  />
  {/if}

  <!-- AutoEQ 与 Equalizer APO / REW 双向导入导出弹窗 -->
  <AutoEqApoModal
    open={autoEqApoOpen}
    initialTab={autoEqApoTab}
    onOpenChange={(open) => (autoEqApoOpen = open)}
  />
</PageContainer>

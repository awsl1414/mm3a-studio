<script lang="ts">
import {
  AlertCircle,
  Check,
  Copy,
  FileDown,
  FileUp,
  Lock,
  ShieldCheck,
  Wand2,
  X,
} from '@lucide/svelte';
import {
  AUTOEQ_LIMITS,
  AUTOEQ_TARGET_CURVES,
  MM3A_BAND_COUNT_PRESETS,
  type Mm3aBandCountPresetId,
  PEQ_LIMITS,
  SAMPLE_APO_TEXT,
  SAMPLE_ROOM_FR_CSV,
} from '../../lib/constants';
import { formatCommandError } from '../../lib/i18n';
import { parseFrequencyResponseText, serializeBandsToApoText } from '../../lib/peq-math';
import type { RoomSweepAnalysisResult } from '../../lib/room-sweep';
import { deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';
import type {
  ApoImportResult,
  AutoEqSolveRequest,
  AutoEqSolveResult,
  AutoEqTargetCurve,
  CommandError,
} from '../../lib/types';
import {
  acousticDspClient,
  WORKER_FR_PARSE_THRESHOLD_BYTES,
} from '../../lib/workers/acoustic-dsp-client';
import RoomSweepPanel from '../RoomSweepPanel.svelte';
import { AppModal, LiquidGlassSegment, StudioSlider } from '../ui';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

const MODAL_TABS: ReadonlyArray<{ id: 'autoeq' | 'apo' }> = [{ id: 'autoeq' }, { id: 'apo' }];
type TargetCurveOptionId = AutoEqTargetCurve | '__workbench__';
type AutoEqFreqRangeId = 'full' | 'bass_only' | 'mid_bass';

const FREQ_RANGE_ITEMS: ReadonlyArray<{ id: AutoEqFreqRangeId }> = [
  { id: 'full' },
  { id: 'bass_only' },
  { id: 'mid_bass' },
];

const FREQ_RANGE_BOUNDS: Readonly<
  Record<AutoEqFreqRangeId, { minFreqHz?: number; maxFreqHz?: number }>
> = {
  full: {},
  bass_only: { minFreqHz: 20, maxFreqHz: 500 },
  mid_bass: { minFreqHz: 20, maxFreqHz: 2_000 },
};

interface Props {
  open: boolean;
  initialTab?: 'autoeq' | 'apo';
  onOpenChange: (open: boolean) => void;
}

let { open, initialTab = 'autoeq', onOpenChange }: Props = $props();

let activeTab = $state<'autoeq' | 'apo'>('autoeq');

// AutoEQ 状态
let frFileInput: HTMLInputElement | null = $state(null);
let autoEqMeasurementText = $state('');
let autoEqTargetCurve = $state<AutoEqTargetCurve>('monitor');
let autoEqFreqRange = $state<AutoEqFreqRangeId>('full');
let autoEqBandCount = $state<Mm3aBandCountPresetId>(PEQ_LIMITS.BAND_COUNT);
let useWorkbenchTarget = $state(false);
let autoEqMaxBoostDb = $state<number>(AUTOEQ_LIMITS.DEFAULT_MAX_BOOST_DB);
let autoEqSolving = $state(false);
let autoEqSolution = $state<AutoEqSolveResult | null>(null);
let parsedMeasurementCount = $state(0);
let frParseRequestSeq = 0;

const FR_PARSE_DEBOUNCE_MS = 180;

// Equalizer APO / REW 状态
let apoText = $state('');
let apoPreview = $state<ApoImportResult | null>(null);
let apoCopied = $state(false);
let apoCopyTimer: ReturnType<typeof setTimeout> | null = null;
let modalError = $state<CommandError | null>(null);

let hardwareBandLimit = $derived(eqWorkbenchStore.hardwareBandLimit);

$effect(() => {
  if (open) {
    activeTab = initialTab;
    modalError = null;
    const preferred = MM3A_BAND_COUNT_PRESETS.reduce<Mm3aBandCountPresetId>(
      (best, preset) =>
        preset.count <= hardwareBandLimit && preset.count <= eqWorkbenchStore.bands.length
          ? preset.count
          : best,
      PEQ_LIMITS.BAND_COUNT,
    );
    autoEqBandCount = preferred;
  }
});

$effect(() => {
  if (autoEqBandCount > hardwareBandLimit) {
    autoEqBandCount = PEQ_LIMITS.BAND_COUNT;
  }
});

$effect(() => {
  return () => {
    if (apoCopyTimer) {
      clearTimeout(apoCopyTimer);
      apoCopyTimer = null;
    }
  };
});

// 大体积 FR CSV（> 16 KB）采用 180 ms 防抖 + Web Worker + 请求序号防乱序解析，避免输入期主线程阻塞
$effect(() => {
  const text = autoEqMeasurementText;
  const seq = ++frParseRequestSeq;

  if (!text.trim()) {
    parsedMeasurementCount = 0;
    return;
  }

  if (text.length <= WORKER_FR_PARSE_THRESHOLD_BYTES) {
    parsedMeasurementCount = parseFrequencyResponseText(text).length;
    return;
  }

  const controller = new AbortController();
  const timer = setTimeout(() => {
    void acousticDspClient
      .parseFrequencyResponse(text, { signal: controller.signal })
      .then((res) => {
        if (seq === frParseRequestSeq) {
          parsedMeasurementCount = res.count;
        }
      })
      .catch(() => {
        // 过期请求被新输入主动取消时忽略，由最新一次解析结果覆盖
      });
  }, FR_PARSE_DEBOUNCE_MS);

  return () => {
    clearTimeout(timer);
    controller.abort();
  };
});

let m = $derived(i18nStore.m);
let targetCurveItems = $derived<ReadonlyArray<{ id: TargetCurveOptionId }>>([
  ...AUTOEQ_TARGET_CURVES.map((curve) => ({ id: curve as TargetCurveOptionId })),
  ...(eqWorkbenchStore.activeTargetPoints ? [{ id: '__workbench__' as TargetCurveOptionId }] : []),
]);
let activeTargetCurveOption = $derived<TargetCurveOptionId>(
  useWorkbenchTarget && eqWorkbenchStore.activeTargetPoints ? '__workbench__' : autoEqTargetCurve,
);
let formattedModalError = $derived(
  modalError ? formatCommandError(modalError, m, i18nStore.locale) : null,
);

function getFreqRangeLabel(id: AutoEqFreqRangeId): string {
  if (id === 'bass_only') return m.eq.autoeq.rangeBassOnly;
  if (id === 'mid_bass') return m.eq.autoeq.rangeMidBass;
  return m.eq.autoeq.rangeFull;
}

function openFrFilePicker(): void {
  frFileInput?.click();
}

async function handleFrFileSelected(event: Event): Promise<void> {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  modalError = null;
  try {
    autoEqMeasurementText = await file.text();
  } catch (err) {
    modalError = {
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Failed to read measurement file',
      recoverable: true,
    };
  }
  input.value = '';
}

function handleRoomSweepMeasured(result: RoomSweepAnalysisResult): void {
  autoEqMeasurementText = result.csvText;
  void handleSolveAutoEq();
}

async function handleSolveAutoEq(): Promise<void> {
  autoEqSolving = true;
  modalError = null;
  try {
    const customPoints =
      useWorkbenchTarget && eqWorkbenchStore.activeTargetPoints
        ? eqWorkbenchStore.activeTargetPoints
        : null;
    const rangeBounds = FREQ_RANGE_BOUNDS[autoEqFreqRange];
    const solveRequest: AutoEqSolveRequest & { bandCount: number } = {
      measurementText: autoEqMeasurementText,
      targetCurve: autoEqTargetCurve,
      maxBoostDb: autoEqMaxBoostDb,
      sampleRateHz: deviceStore.snapshot.stream.sampleRateHz,
      customTargetPoints: customPoints,
      bandCount: Math.min(autoEqBandCount, hardwareBandLimit),
      ...rangeBounds,
    };
    const result = await deviceStore.solveAutoEq(solveRequest);
    if (result) {
      autoEqSolution = result;
    } else if (deviceStore.lastError) {
      modalError = deviceStore.lastError;
    }
  } finally {
    autoEqSolving = false;
  }
}

function loadAutoEqIntoWorkbench(): void {
  if (!autoEqSolution) return;
  eqWorkbenchStore.loadExternalPreset(
    autoEqSolution.bands,
    autoEqSolution.recommendedPreGainDb,
    m.eq.autoeq.targetCurves[autoEqSolution.targetCurve],
  );
  onOpenChange(false);
}

async function handleApplyAutoEq(): Promise<void> {
  if (!autoEqSolution || !deviceStore.canEditPeq) return;
  modalError = null;
  const ok = await deviceStore.applyAutoEqSolution(autoEqSolution);
  if (!ok) {
    modalError = deviceStore.lastError ?? {
      code: 'INTERNAL_ERROR',
      message: 'Failed to apply AutoEQ solution',
      recoverable: true,
    };
    return;
  }
  eqWorkbenchStore.syncFromDevice(
    deviceStore.snapshot.peqBands,
    deviceStore.snapshot.preGainDb,
    true,
  );
  onOpenChange(false);
}

async function handleImportApo(): Promise<void> {
  modalError = null;
  const result = await deviceStore.importApoText(apoText);
  if (result) {
    apoPreview = result;
  } else if (deviceStore.lastError) {
    modalError = deviceStore.lastError;
  }
}

function loadApoIntoWorkbench(): void {
  if (!apoPreview) return;
  eqWorkbenchStore.loadExternalPreset(apoPreview.bands, apoPreview.safePreGainDb, 'APO');
  onOpenChange(false);
}

async function handleApplyApoPreview(): Promise<void> {
  if (!apoPreview || !deviceStore.canEditPeq) return;
  modalError = null;
  const persist = deviceStore.getSwitchPersistenceMode('peq_profile') === 'persistent';
  const ok = await deviceStore.applyPeqBands(apoPreview.bands, apoPreview.safePreGainDb, persist);
  if (!ok) {
    modalError = deviceStore.lastError ?? {
      code: 'INTERNAL_ERROR',
      message: 'Failed to apply APO preview',
      recoverable: true,
    };
    return;
  }
  eqWorkbenchStore.syncFromDevice(
    deviceStore.snapshot.peqBands,
    deviceStore.snapshot.preGainDb,
    true,
  );
  onOpenChange(false);
}

function handleExportApo(): void {
  apoText = serializeBandsToApoText(eqWorkbenchStore.bands, eqWorkbenchStore.preGainDb);
  apoPreview = null;
  modalError = null;
}

async function handleCopyApoText(): Promise<void> {
  if (!apoText.trim() || typeof navigator === 'undefined' || !navigator.clipboard) return;
  modalError = null;
  try {
    await navigator.clipboard.writeText(apoText);
    apoCopied = true;
    if (apoCopyTimer) clearTimeout(apoCopyTimer);
    apoCopyTimer = setTimeout(() => {
      apoCopied = false;
      apoCopyTimer = null;
    }, 1_500);
  } catch (err) {
    modalError = {
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Clipboard write failed',
      recoverable: true,
    };
  }
}
</script>

<AppModal
  {open}
  {onOpenChange}
  title={activeTab === 'autoeq' ? m.eq.autoeq.title : m.eq.apo.title}
  subtitle={activeTab === 'autoeq' ? m.eq.autoeq.subtitle : m.eq.apo.subtitle}
  maxWidth="lg"
>
  {#snippet icon()}
    {#if activeTab === 'autoeq'}
      <Wand2 class="h-4 w-4 text-accent-amber" />
    {:else}
      <FileUp class="h-4 w-4 text-accent-cyan" />
    {/if}
  {/snippet}

  <!-- 模式切换 Tabs -->
  <LiquidGlassSegment
    items={MODAL_TABS}
    value={activeTab}
    layout="fit"
    role="tablist"
    ariaLabel={activeTab === 'autoeq' ? m.eq.autoeq.title : m.eq.apo.title}
    slotName="autoeq-apo-tabs"
    accent={activeTab === 'autoeq' ? 'amber' : 'cyan'}
    trackClass="rounded-full p-0.5 text-xs [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
    itemClass="flex items-center justify-center gap-1.5 rounded-full px-3.5 py-1.5 font-medium"
    onChange={(next) => {
      activeTab = next;
      modalError = null;
    }}
  >
    {#snippet item({ item: entry, active })}
      {#if entry.id === 'autoeq'}
        <Wand2 class={`h-3.5 w-3.5 ${active ? 'text-accent-amber' : 'text-studio-muted'}`} />
        <span class={active ? 'text-accent-amber' : 'text-studio-muted'}>{m.eq.rail.autoEq}</span>
      {:else}
        <FileUp class={`h-3.5 w-3.5 ${active ? 'text-accent-cyan' : 'text-studio-muted'}`} />
        <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
          {m.eq.rail.importExport}
        </span>
      {/if}
    {/snippet}
  </LiquidGlassSegment>

  {#if modalError && formattedModalError}
    <div
      role="alert"
      class="flex items-start justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-studio-ink"
    >
      <div class="flex min-w-0 items-start gap-2">
        <AlertCircle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-rose" />
        <p class="break-words leading-snug">{formattedModalError}</p>
      </div>
      <button
        type="button"
        onclick={() => (modalError = null)}
        aria-label={m.common.actions.closeErrorAriaLabel}
        class="shrink-0 rounded-full p-0.5 text-studio-subtle transition-colors hover:text-studio-ink"
      >
        <X class="h-3.5 w-3.5" />
      </button>
    </div>
  {/if}

  {#if activeTab === 'autoeq'}
    <div class="space-y-3">
      <RoomSweepPanel onMeasured={handleRoomSweepMeasured} />

      <div class="flex flex-wrap items-center justify-between gap-2">
        <label for="autoeq-modal-fr" class="text-[11px] font-medium text-studio-muted">
          {m.eq.autoeq.measurementLabel}
          {#if parsedMeasurementCount > 0}
            <span class="ml-1.5 font-mono text-accent-cyan tabular-nums">
              ({parsedMeasurementCount})
            </span>
          {/if}
        </label>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={() => (autoEqMeasurementText = SAMPLE_ROOM_FR_CSV)}
            class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-muted transition-colors hover:text-studio-ink"
          >
            {m.eq.autoeq.loadSampleButton}
          </button>
          <button
            type="button"
            onclick={openFrFilePicker}
            class="inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-ink transition-colors hover:bg-studio-elevated"
          >
            <FileUp class="h-3 w-3 text-accent-cyan" />
            <span>{m.eq.autoeq.importFileButton}</span>
          </button>
        </div>
        <input
          bind:this={frFileInput}
          type="file"
          accept=".csv,.txt,.frd"
          onchange={handleFrFileSelected}
          class="hidden"
        />
      </div>

      <textarea
        id="autoeq-modal-fr"
        rows="4"
        bind:value={autoEqMeasurementText}
        placeholder={m.eq.autoeq.measurementPlaceholder}
        class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 font-mono text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
      ></textarea>

      <div class="space-y-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 p-3">
        <div class="grid grid-cols-1 gap-x-2 gap-y-2.5 sm:grid-cols-[5.5rem_minmax(0,1fr)] sm:items-start">
          <span class="pt-1 text-xs whitespace-nowrap text-studio-muted">
            {m.eq.autoeq.targetCurveLabel}{m.eq.autoeq.labelColon}
          </span>
          <LiquidGlassSegment
            items={targetCurveItems}
            value={activeTargetCurveOption}
            layout="wrap"
            role="radiogroup"
            ariaLabel={m.eq.autoeq.targetCurveLabel}
            slotName="autoeq-target-curves"
            accent={useWorkbenchTarget ? 'emerald' : 'amber'}
            trackClass="rounded-[var(--studio-radius-control)] p-0.5"
            itemClass="flex items-center justify-center rounded-[var(--studio-radius-control)] px-2.5 py-1 text-[11px] font-medium"
            onChange={(next) => {
              if (next === '__workbench__') {
                useWorkbenchTarget = true;
              } else {
                autoEqTargetCurve = next;
                useWorkbenchTarget = false;
              }
            }}
          >
            {#snippet item({ item: entry, active })}
              <span
                class={active
                  ? entry.id === '__workbench__'
                    ? 'text-accent-emerald'
                    : 'text-accent-amber'
                  : 'text-studio-muted'}
              >
                {entry.id === '__workbench__'
                  ? m.eq.autoeq.workbenchTargetLabel
                  : m.eq.autoeq.targetCurves[entry.id]}
              </span>
            {/snippet}
          </LiquidGlassSegment>

          <!-- 拟合频段区间选择器（透传 minFreqHz / maxFreqHz 至 solveAutoEq） -->
          <span class="pt-1 text-xs whitespace-nowrap text-studio-muted">
            {m.eq.autoeq.freqRangeLabel}{m.eq.autoeq.labelColon}
          </span>
          <LiquidGlassSegment
            items={FREQ_RANGE_ITEMS}
            value={autoEqFreqRange}
            layout="wrap"
            role="radiogroup"
            ariaLabel={m.eq.autoeq.freqRangeLabel}
            slotName="autoeq-freq-range"
            accent="cyan"
            trackClass="rounded-[var(--studio-radius-control)] p-0.5"
            itemClass="flex items-center justify-center rounded-[var(--studio-radius-control)] px-2.5 py-1 text-[11px] font-medium"
            onChange={(next) => (autoEqFreqRange = next)}
          >
            {#snippet item({ item: entry, active })}
              <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
                {getFreqRangeLabel(entry.id)}
              </span>
            {/snippet}
          </LiquidGlassSegment>

          <!-- 求解目标段数选择器（按当前硬件段数上限 8 / 18 动态开放） -->
          <span class="pt-1 text-xs whitespace-nowrap text-studio-muted">
            {m.eq.autoeq.bandCountLabel}{m.eq.autoeq.labelColon}
          </span>
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div
              data-testid="autoeq-band-count"
              role="group"
              aria-label={m.eq.autoeq.bandCountAriaLabel}
              class="flex flex-wrap items-center gap-1.5"
            >
              {#each MM3A_BAND_COUNT_PRESETS as preset (preset.count)}
                <button
                  type="button"
                  disabled={preset.count > hardwareBandLimit}
                  aria-pressed={autoEqBandCount === preset.count}
                  title={preset.count > hardwareBandLimit
                    ? m.eq.workbench.bandPresets.lockedTooltip(preset.count)
                    : undefined}
                  onclick={() => (autoEqBandCount = preset.count)}
                  class={`studio-focus-ring inline-flex h-6 items-center gap-1 rounded-full border px-2.5 font-mono text-[10.5px] font-medium tabular-nums transition-colors ${
                    preset.count > hardwareBandLimit
                      ? 'cursor-not-allowed border-[var(--studio-card-border-soft)] bg-studio-bg/60 text-studio-disabled'
                      : autoEqBandCount === preset.count
                        ? 'border-accent-amber/65 bg-accent-amber/16 text-accent-amber'
                        : 'border-[var(--studio-card-border-soft)] bg-studio-surface text-studio-muted hover:border-accent-amber/45 hover:text-studio-ink'
                  }`}
                >
                  {#if preset.count > hardwareBandLimit}
                    <Lock class="h-2.5 w-2.5 shrink-0" />
                  {/if}
                  <span>{m.eq.workbench.bandPresets.chipLabel(preset.count)}</span>
                </button>
              {/each}
            </div>
            <span class="font-mono text-[10.5px] text-studio-subtle tabular-nums">
              {m.eq.autoeq.bandCountHint(hardwareBandLimit)}
            </span>
          </div>
        </div>

        <div>
          <div class="mb-1 flex items-center justify-between text-xs">
            <span class="text-studio-muted tabular-nums">
              {m.eq.autoeq.maxBoostLabel(autoEqMaxBoostDb.toFixed(1))}
            </span>
          </div>
          <StudioSlider
            min={AUTOEQ_LIMITS.MIN_MAX_BOOST_DB}
            max={AUTOEQ_LIMITS.MAX_MAX_BOOST_DB}
            step={AUTOEQ_LIMITS.STEP_DB}
            value={autoEqMaxBoostDb}
            ariaLabel={m.eq.autoeq.maxBoostAriaLabel}
            accentColor="var(--color-accent-amber)"
            oninput={(val) => (autoEqMaxBoostDb = val)}
          />
        </div>
      </div>

      {#if autoEqSolution}
        <div class="space-y-2 rounded-[var(--studio-radius-inner)] border border-accent-emerald/45 bg-accent-emerald/10 p-3 text-xs">
          <p class="font-mono text-accent-emerald tabular-nums">
            {m.eq.autoeq.rmsComparison(
              autoEqSolution.rmsErrorBeforeDb.toFixed(2),
              autoEqSolution.rmsErrorAfterDb.toFixed(2),
              autoEqSolution.recommendedPreGainDb.toFixed(1),
              autoEqSolution.pointCount,
            )}
          </p>
          <MiniCurveSparkline
            bands={autoEqSolution.bands}
            preGainDb={autoEqSolution.recommendedPreGainDb}
            sampleRateHz={deviceStore.snapshot.stream.sampleRateHz}
            height={54}
            accent="cyan"
          />
          <div class="flex flex-wrap justify-end gap-2">
            <button
              type="button"
              onclick={loadAutoEqIntoWorkbench}
              class="rounded-full border border-accent-cyan/50 bg-accent-cyan/12 px-3.5 py-1.5 text-xs font-medium text-accent-cyan transition-colors hover:bg-accent-cyan/22"
            >
              {m.eq.community.previewInWorkbench}
            </button>
            <button
              type="button"
              disabled={!deviceStore.canEditPeq}
              onclick={() => void handleApplyAutoEq()}
              class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-emerald px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
            >
              <ShieldCheck class="h-3.5 w-3.5" />
              <span>{m.eq.autoeq.applySolutionButton}</span>
            </button>
          </div>
        </div>
      {/if}

      <div class="flex justify-end">
        <button
          type="button"
          disabled={autoEqSolving || !autoEqMeasurementText.trim()}
          onclick={() => void handleSolveAutoEq()}
          class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
        >
          <Wand2 class="h-3.5 w-3.5" />
          <span>{autoEqSolving ? m.eq.autoeq.solvingButton : m.eq.autoeq.solveButton}</span>
        </button>
      </div>
    </div>
  {:else}
    <div class="space-y-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="font-mono text-[11px] text-studio-subtle tabular-nums">
          {m.eq.apo.bandLimitHint(hardwareBandLimit)}
        </span>
        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onclick={() => (apoText = SAMPLE_APO_TEXT)}
            class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-muted transition-colors hover:text-studio-ink"
          >
            {m.eq.apo.loadSampleButton}
          </button>
          <button
            type="button"
            onclick={handleExportApo}
            class="inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-ink transition-colors hover:bg-studio-elevated"
          >
            <FileDown class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{m.eq.apo.exportButton}</span>
          </button>
          {#if apoText.trim()}
            <button
              type="button"
              onclick={() => void handleCopyApoText()}
              class="inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] text-studio-muted transition-colors hover:text-studio-ink"
            >
              {#if apoCopied}
                <Check class="h-3.5 w-3.5 text-accent-emerald" />
                <span class="text-accent-emerald">{m.eq.apo.copiedBadge}</span>
              {:else}
                <Copy class="h-3.5 w-3.5" />
                <span>{m.eq.apo.copyButton}</span>
              {/if}
            </button>
          {/if}
        </div>
      </div>

      <textarea
        rows="6"
        bind:value={apoText}
        placeholder={m.eq.apo.textareaPlaceholder}
        aria-label={m.eq.apo.textareaAriaLabel}
        class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 font-mono text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
      ></textarea>

      {#if apoPreview}
        <div class="space-y-2 rounded-[var(--studio-radius-inner)] border border-accent-cyan/45 bg-accent-cyan/10 p-3 text-xs">
          <p class="font-mono text-accent-cyan tabular-nums">
            {m.eq.apo.previewSummary(
              apoPreview.activeBandCount,
              apoPreview.safePreGainDb.toFixed(1),
            )}
          </p>
          {#if apoPreview.clampedPositivePreamp && apoPreview.rawPreampDb !== null}
            <p class="text-[11px] text-accent-amber tabular-nums">
              {m.eq.apo.clampedPositiveNotice(
                apoPreview.rawPreampDb.toFixed(1),
                apoPreview.safePreGainDb.toFixed(1),
              )}
            </p>
          {/if}
          <MiniCurveSparkline
            bands={apoPreview.bands}
            preGainDb={apoPreview.safePreGainDb}
            sampleRateHz={deviceStore.snapshot.stream.sampleRateHz}
            height={54}
            accent="cyan"
          />
          <div class="flex flex-wrap justify-end gap-2">
            <button
              type="button"
              onclick={loadApoIntoWorkbench}
              class="rounded-full border border-accent-cyan/50 bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-accent-cyan transition-colors hover:bg-studio-elevated"
            >
              {m.eq.community.previewInWorkbench}
            </button>
            <button
              type="button"
              disabled={!deviceStore.canEditPeq}
              onclick={() => void handleApplyApoPreview()}
              class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-cyan px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
            >
              <ShieldCheck class="h-3.5 w-3.5" />
              <span>{m.eq.apo.applyPreviewButton}</span>
            </button>
          </div>
        </div>
      {/if}

      <div class="flex justify-end">
        <button
          type="button"
          disabled={!apoText.trim()}
          onclick={() => void handleImportApo()}
          class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
        >
          <FileUp class="h-3.5 w-3.5" />
          <span>{m.eq.apo.importButton}</span>
        </button>
      </div>
    </div>
  {/if}
</AppModal>

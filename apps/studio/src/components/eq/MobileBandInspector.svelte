<script module lang="ts">
import { PEQ_LIMITS } from '../../lib/constants';

export const GAIN_ZERO_DETENT_DB = 0.2;
export const LOG_SLIDER_RESOLUTION = 1_000;

/**
 * 增益滑块零点磁吸与物理区间钳位（[-18.0, +12.0] dB，±0.2 dB 内吸附至 0.0 dB）。
 */
export function snapGainWithZeroDetent(
  rawDb: number,
  detentDb: number = GAIN_ZERO_DETENT_DB,
): number {
  if (!Number.isFinite(rawDb)) return 0;
  const clamped = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, rawDb));
  if (Math.abs(clamped) <= detentDb) {
    return 0;
  }
  return Math.round(clamped * 10) / 10;
}

/**
 * 真对数 Log10 频率正向映射：20..20,000 Hz -> [0, 1]。
 * 20–200 Hz 精确占据 1/3 行程，兼顾低频驻波精调与高频定位。
 */
export function freqToLogSliderRatio(
  freqHz: number,
  minHz: number = PEQ_LIMITS.FREQ_MIN,
  maxHz: number = PEQ_LIMITS.FREQ_MAX,
): number {
  if (!Number.isFinite(freqHz) || minHz <= 0 || maxHz <= minHz) return 0;
  const clamped = Math.max(minHz, Math.min(maxHz, freqHz));
  const logMin = Math.log10(minHz);
  const logMax = Math.log10(maxHz);
  return Math.max(0, Math.min(1, (Math.log10(clamped) - logMin) / (logMax - logMin)));
}

/**
 * 真对数 Log10 频率逆向映射：[0, 1] -> 20..20,000 Hz（四舍五入至整 Hz）。
 */
export function logSliderRatioToFreq(
  ratio: number,
  minHz: number = PEQ_LIMITS.FREQ_MIN,
  maxHz: number = PEQ_LIMITS.FREQ_MAX,
): number {
  if (!Number.isFinite(ratio) || minHz <= 0 || maxHz <= minHz) return minHz;
  const clampedRatio = Math.max(0, Math.min(1, ratio));
  const raw = minHz * (maxHz / minHz) ** clampedRatio;
  return Math.round(Math.max(minHz, Math.min(maxHz, raw)));
}

/**
 * 真对数 Log10 Q 值正向映射：0.10..10.00 -> [0, 1]（Q = 1.0 精确位于中点 0.5）。
 */
export function qToLogSliderRatio(
  q: number,
  minQ: number = PEQ_LIMITS.Q_MIN,
  maxQ: number = PEQ_LIMITS.Q_MAX,
): number {
  if (!Number.isFinite(q) || minQ <= 0 || maxQ <= minQ) return 0.5;
  const clamped = Math.max(minQ, Math.min(maxQ, q));
  const logMin = Math.log10(minQ);
  const logMax = Math.log10(maxQ);
  return Math.max(0, Math.min(1, (Math.log10(clamped) - logMin) / (logMax - logMin)));
}

/**
 * 真对数 Log10 Q 值逆向映射：[0, 1] -> 0.10..10.00（保留两位小数）。
 */
export function logSliderRatioToQ(
  ratio: number,
  minQ: number = PEQ_LIMITS.Q_MIN,
  maxQ: number = PEQ_LIMITS.Q_MAX,
): number {
  if (!Number.isFinite(ratio) || minQ <= 0 || maxQ <= minQ) return 1.0;
  const clampedRatio = Math.max(0, Math.min(1, ratio));
  const raw = minQ * (maxQ / minQ) ** clampedRatio;
  const clamped = Math.max(minQ, Math.min(maxQ, raw));
  return Math.round(clamped * 100) / 100;
}

export function stepGainLinear(currentDb: number, delta = 0.1): number {
  const safe = Number.isFinite(currentDb) ? currentDb : 0;
  const next = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, safe + delta));
  return Math.round(next * 10) / 10;
}

export function stepFrequencyLogRelative(currentHz: number, dir: -1 | 1, ratio = 0.02): number {
  const safe = Number.isFinite(currentHz) ? currentHz : PEQ_LIMITS.FREQ_MIN;
  const delta = Math.max(1, Math.round(safe * ratio));
  return Math.max(
    PEQ_LIMITS.FREQ_MIN,
    Math.min(PEQ_LIMITS.FREQ_MAX, Math.round(safe + dir * delta)),
  );
}

export function stepQLinear(currentQ: number, delta = 0.05): number {
  const safe = Number.isFinite(currentQ) ? currentQ : 1.0;
  const next = Math.max(PEQ_LIMITS.Q_MIN, Math.min(PEQ_LIMITS.Q_MAX, safe + delta));
  return Math.round(next * 100) / 100;
}

export function formatMobileFreq(freqHz: number): string {
  if (!Number.isFinite(freqHz)) return '1 kHz';
  if (freqHz >= 1_000) {
    const khz = (freqHz / 1_000).toFixed(freqHz >= 10_000 ? 1 : 2).replace(/\.?0+$/, '');
    return `${khz} kHz`;
  }
  return `${Math.round(freqHz)} Hz`;
}
</script>

<script lang="ts">
import { Minus, Pencil, Plus, RotateCcw, Trash2 } from '@lucide/svelte';
import { onDestroy } from 'svelte';
import { FILTER_TYPE_OPTIONS } from '../../lib/constants';
import { i18nStore } from '../../lib/stores';
import type { WorkbenchBandPatch } from '../../lib/stores/eq-workbench.svelte';
import type { FilterType, StudioLocale, WorkspacePeqBand } from '../../lib/types';
import { parseStrictPeqFrequency } from '../../lib/validation';
import StudioSwitch from '../StudioSwitch.svelte';
import { StudioSlider } from '../ui';
import { BAND_NODE_COLORS } from './EqFrequencyChart.svelte';

interface Props {
  band: WorkspacePeqBand;
  bandIndex: number;
  totalBands: number;
  accentColor?: string;
  disabled?: boolean;
  canDelete?: boolean;
  locale?: StudioLocale;
  onUpdate: (patch: WorkbenchBandPatch, recordHistory?: boolean) => void;
  onDragStart?: () => void;
  onToggleEnabled: () => void;
  onReset: () => void;
  onRemove: () => void;
}

type EditableField = 'gain' | 'freq' | 'q';

const HOLD_DELAY_MS = 380;
const HOLD_INTERVAL_MS = 85;

let {
  band,
  bandIndex,
  totalBands,
  accentColor,
  disabled = false,
  canDelete,
  locale,
  onUpdate,
  onDragStart,
  onToggleEnabled,
  onReset,
  onRemove,
}: Props = $props();

let editingField = $state<EditableField | null>(null);
let editDraft = $state('');

let holdDelayTimer: ReturnType<typeof setTimeout> | null = null;
let holdIntervalTimer: ReturnType<typeof setInterval> | null = null;
let holdTriggeredRepeat = false;

let resolvedLocale = $derived<StudioLocale>(locale ?? i18nStore.locale);
let isEn = $derived(resolvedLocale === 'en-US');
let resolvedAccent = $derived(
  accentColor ?? BAND_NODE_COLORS[bandIndex % BAND_NODE_COLORS.length] ?? 'var(--color-accent-cyan)',
);
let canDeleteResolved = $derived(canDelete ?? totalBands > 1);
let gainControlDisabled = $derived(
  disabled ||
    band.filter_type === 'Off' ||
    band.filter_type === 'LowPass' ||
    band.filter_type === 'HighPass',
);
let freqSliderPos = $derived(
  Math.round(freqToLogSliderRatio(band.freq_hz) * LOG_SLIDER_RESOLUTION),
);
let qSliderPos = $derived(Math.round(qToLogSliderRatio(band.q) * LOG_SLIDER_RESOLUTION));

let copy = $derived.by(() =>
  isEn
    ? {
        bandTitle: (n: number) => `Band #${n}`,
        enabledToggle: (n: number) => `Toggle band ${n}`,
        resetBand: 'Reset band',
        deleteBand: 'Delete band',
        filterGroupAria: 'Filter type',
        gainLabel: 'Gain',
        gainAria: 'Band gain in decibels',
        gainDecAria: 'Decrease gain by 0.1 dB',
        gainIncAria: 'Increase gain by 0.1 dB',
        freqLabel: 'Frequency',
        freqAria: 'Center frequency in hertz',
        freqDecAria: 'Decrease frequency',
        freqIncAria: 'Increase frequency',
        qLabel: 'Q Factor',
        qAria: 'Filter Q factor',
        qDecAria: 'Decrease Q by 0.05',
        qIncAria: 'Increase Q by 0.05',
        editValueHint: 'Tap to enter value',
        bypassedTag: 'Bypassed',
      }
    : {
        bandTitle: (n: number) => `频段 #${n}`,
        enabledToggle: (n: number) => `启用或旁通第 ${n} 段`,
        resetBand: '归零该段',
        deleteBand: '删除该段',
        filterGroupAria: '滤波器类型',
        gainLabel: '增益 Gain',
        gainAria: '频段增益（分贝）',
        gainDecAria: '降低增益 0.1 dB',
        gainIncAria: '提高增益 0.1 dB',
        freqLabel: '频率 Freq',
        freqAria: '中心频率（赫兹）',
        freqDecAria: '降低中心频率',
        freqIncAria: '提高中心频率',
        qLabel: '品质因数 Q',
        qAria: '滤波器品质因数',
        qDecAria: '降低 Q 值 0.05',
        qIncAria: '提高 Q 值 0.05',
        editValueHint: '点击直接输入数值',
        bypassedTag: '已旁通',
      },
);

let lastBandKey = '';

$effect(() => {
  // 仅在真正切换到其他频段时退出正在进行的直输编辑态，避免首帧挂载误清用户交互
  const nextKey = `${band.id}:${bandIndex}`;
  if (lastBandKey !== '' && lastBandKey !== nextKey) {
    editingField = null;
    stopHoldRepeat();
  }
  lastBandKey = nextKey;
});

onDestroy(() => {
  stopHoldRepeat();
});

function stopHoldRepeat(): void {
  if (holdDelayTimer !== null) {
    clearTimeout(holdDelayTimer);
    holdDelayTimer = null;
  }
  if (holdIntervalTimer !== null) {
    clearInterval(holdIntervalTimer);
    holdIntervalTimer = null;
  }
}

function startHoldRepeat(action: () => void, isDisabled: boolean): void {
  stopHoldRepeat();
  holdTriggeredRepeat = false;
  if (isDisabled) return;
  holdDelayTimer = setTimeout(() => {
    holdTriggeredRepeat = true;
    action();
    holdIntervalTimer = setInterval(action, HOLD_INTERVAL_MS);
  }, HOLD_DELAY_MS);
}

function handleStepperClick(action: () => void, isDisabled: boolean): void {
  if (isDisabled) return;
  if (holdTriggeredRepeat) {
    holdTriggeredRepeat = false;
    return;
  }
  action();
}

function stepGain(delta: number): void {
  const next = stepGainLinear(band.gain_db, delta);
  onUpdate({ gain_db: next }, true);
}

function stepFreq(dir: -1 | 1): void {
  const next = stepFrequencyLogRelative(band.freq_hz, dir, 0.02);
  onUpdate({ freq_hz: next }, true);
}

function stepQ(delta: number): void {
  const next = stepQLinear(band.q, delta);
  onUpdate({ q: next }, true);
}

function handleGainSliderInput(nextVal: number): void {
  const snapped = snapGainWithZeroDetent(nextVal);
  onUpdate({ gain_db: snapped }, false);
}

function handleFreqSliderInput(sliderPos: number): void {
  const ratio = sliderPos / LOG_SLIDER_RESOLUTION;
  const nextFreq = logSliderRatioToFreq(ratio);
  onUpdate({ freq_hz: nextFreq }, false);
}

function handleQSliderInput(sliderPos: number): void {
  const ratio = sliderPos / LOG_SLIDER_RESOLUTION;
  const nextQ = logSliderRatioToQ(ratio);
  onUpdate({ q: nextQ }, false);
}

function handleSelectFilterType(filterType: FilterType): void {
  if (disabled) return;
  onUpdate({ filter_type: filterType }, true);
}

function beginDirectEdit(field: EditableField): void {
  if (disabled) return;
  if (field === 'gain' && gainControlDisabled) return;
  editingField = field;
  if (field === 'gain') {
    editDraft = band.gain_db.toFixed(1);
  } else if (field === 'freq') {
    editDraft = String(Math.round(band.freq_hz));
  } else {
    editDraft = band.q.toFixed(2);
  }
}

function commitDirectEdit(field: EditableField): void {
  if (editingField !== field) return;
  const raw = editDraft.trim();
  editingField = null;

  if (field === 'gain') {
    const parsed = Number(raw);
    if (!Number.isFinite(parsed)) return;
    const clamped = Math.max(
      PEQ_LIMITS.GAIN_MIN,
      Math.min(PEQ_LIMITS.GAIN_MAX, Math.round(parsed * 10) / 10),
    );
    onUpdate({ gain_db: clamped }, true);
    return;
  }

  if (field === 'freq') {
    const parsed = parseStrictPeqFrequency(raw);
    if (!parsed.ok) return;
    onUpdate({ freq_hz: parsed.value }, true);
    return;
  }

  const parsedQ = Number(raw);
  if (!Number.isFinite(parsedQ)) return;
  const clampedQ = Math.max(
    PEQ_LIMITS.Q_MIN,
    Math.min(PEQ_LIMITS.Q_MAX, Math.round(parsedQ * 100) / 100),
  );
  onUpdate({ q: clampedQ }, true);
}

function handleDirectKeydown(field: EditableField, event: KeyboardEvent): void {
  if (event.key === 'Enter') {
    event.preventDefault();
    commitDirectEdit(field);
  } else if (event.key === 'Escape') {
    event.preventDefault();
    editingField = null;
  }
}

function formatGainDisplay(gainDb: number): string {
  const safe = Math.abs(gainDb) < 0.05 ? 0 : gainDb;
  const sign = safe > 0 ? '+' : '';
  return `${sign}${safe.toFixed(1)} dB`;
}

function focusOnMount(node: HTMLInputElement): void {
  queueMicrotask(() => {
    node.focus();
    node.select();
  });
}
</script>

<section
  data-testid="mobile-band-inspector"
  data-band-index={bandIndex}
  class="studio-section-card min-w-0 space-y-3.5 rounded-2xl border border-studio-border/80 bg-studio-panel p-3.5"
>
  <!-- 顶栏：频段色标 + #n + 启用开关 + 归零 / 删除（≥44px 热区） -->
  <div class="flex items-center justify-between gap-2">
    <div class="flex min-w-0 items-center gap-2.5">
      <span
        aria-hidden="true"
        class="h-3 w-3 shrink-0 rounded-full ring-2 ring-studio-surface"
        style:background-color={resolvedAccent}
      ></span>
      <span class="truncate text-sm font-bold tracking-tight text-studio-ink tabular-nums">
        {copy.bandTitle(bandIndex + 1)}
      </span>
      <StudioSwitch
        checked={band.enabled}
        {disabled}
        label={copy.enabledToggle(bandIndex + 1)}
        onChange={onToggleEnabled}
      />
      {#if !band.enabled || band.filter_type === 'Off'}
        <span
          class="rounded-full border border-studio-border bg-studio-surface px-2 py-0.5 text-[10px] font-medium text-studio-muted"
        >
          {copy.bypassedTag}
        </span>
      {/if}
    </div>

    <div class="flex shrink-0 items-center gap-1">
      <button
        type="button"
        data-testid="inspector-reset-band"
        {disabled}
        aria-label={copy.resetBand}
        title={copy.resetBand}
        onclick={onReset}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] items-center justify-center rounded-xl border border-studio-border bg-studio-surface text-studio-muted transition-colors hover:text-studio-ink"
      >
        <RotateCcw class="h-4 w-4" aria-hidden="true" />
      </button>
      <button
        type="button"
        data-testid="inspector-delete-band"
        disabled={disabled || !canDeleteResolved}
        aria-label={copy.deleteBand}
        title={copy.deleteBand}
        onclick={onRemove}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] items-center justify-center rounded-xl border border-studio-border bg-studio-surface text-studio-muted transition-colors hover:border-accent-rose/50 hover:text-accent-rose"
      >
        <Trash2 class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  </div>

  <!-- 6 枚滤波器类型胶囊（单行均分不折行） -->
  <div
    role="group"
    aria-label={copy.filterGroupAria}
    data-testid="inspector-filter-types"
    class="grid grid-cols-6 gap-1.5"
  >
    {#each FILTER_TYPE_OPTIONS as opt (opt.id)}
      <button
        type="button"
        {disabled}
        data-filter-type={opt.id}
        aria-pressed={band.filter_type === opt.id}
        onclick={() => handleSelectFilterType(opt.id)}
        class={[
          'studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] items-center justify-center rounded-xl border px-1 text-xs font-semibold whitespace-nowrap transition-colors',
          band.filter_type === opt.id
            ? 'border-accent-cyan/65 bg-accent-cyan/15 text-accent-cyan'
            : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink',
        ]}
      >
        {opt.short}
      </button>
    {/each}
  </div>

  <!-- 1. 增益 Gain（-18..+12 dB，±0.2 dB 零点磁吸） -->
  <div class="space-y-1.5">
    <div class="flex items-center justify-between gap-2">
      <span class="text-xs font-semibold text-studio-muted">{copy.gainLabel}</span>
      {#if editingField === 'gain'}
        <input
          {@attach focusOnMount}
          type="text"
          inputmode="decimal"
          data-testid="inspector-gain-input"
          aria-label={copy.gainAria}
          bind:value={editDraft}
          onblur={() => commitDirectEdit('gain')}
          onkeydown={(e) => handleDirectKeydown('gain', e)}
          class="studio-focus-ring h-8 w-24 rounded-lg border border-accent-cyan bg-studio-bg px-2 text-right font-mono text-xs font-semibold text-studio-ink tabular-nums"
        />
      {:else}
        <button
          type="button"
          data-testid="inspector-gain-value"
          disabled={gainControlDisabled}
          title={copy.editValueHint}
          onclick={() => beginDirectEdit('gain')}
          class="studio-focus-ring studio-disabled-surface inline-flex h-8 items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 font-mono text-xs font-semibold text-studio-ink tabular-nums transition-colors hover:border-accent-cyan/50"
        >
          <span>{formatGainDisplay(band.gain_db)}</span>
          <Pencil class="h-3 w-3 text-studio-subtle" aria-hidden="true" />
        </button>
      {/if}
    </div>

    <div class="flex items-center gap-2">
      <button
        type="button"
        data-testid="inspector-gain-dec"
        disabled={gainControlDisabled || band.gain_db <= PEQ_LIMITS.GAIN_MIN}
        aria-label={copy.gainDecAria}
        onpointerdown={() => startHoldRepeat(() => stepGain(-0.1), gainControlDisabled)}
        onpointerup={stopHoldRepeat}
        onpointercancel={stopHoldRepeat}
        onpointerleave={stopHoldRepeat}
        onclick={() => handleStepperClick(() => stepGain(-0.1), gainControlDisabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-xl border border-studio-border bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
      >
        <Minus class="h-4 w-4" aria-hidden="true" />
      </button>

      <div class="min-w-0 flex-1" data-testid="inspector-gain-slider">
        <StudioSlider
          value={band.gain_db}
          min={PEQ_LIMITS.GAIN_MIN}
          max={PEQ_LIMITS.GAIN_MAX}
          step={0.1}
          bipolarCenter={0}
          disabled={gainControlDisabled}
          accentColor={resolvedAccent}
          ariaLabel={copy.gainAria}
          onpointerdown={() => onDragStart?.()}
          oninput={handleGainSliderInput}
          onchange={handleGainSliderInput}
        />
      </div>

      <button
        type="button"
        data-testid="inspector-gain-inc"
        disabled={gainControlDisabled || band.gain_db >= PEQ_LIMITS.GAIN_MAX}
        aria-label={copy.gainIncAria}
        onpointerdown={() => startHoldRepeat(() => stepGain(0.1), gainControlDisabled)}
        onpointerup={stopHoldRepeat}
        onpointercancel={stopHoldRepeat}
        onpointerleave={stopHoldRepeat}
        onclick={() => handleStepperClick(() => stepGain(0.1), gainControlDisabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-xl border border-studio-border bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
      >
        <Plus class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  </div>

  <!-- 2. 频率 Freq（20..20,000 Hz 真对数 Log10 滑块） -->
  <div class="space-y-1.5">
    <div class="flex items-center justify-between gap-2">
      <span class="text-xs font-semibold text-studio-muted">{copy.freqLabel}</span>
      {#if editingField === 'freq'}
        <input
          {@attach focusOnMount}
          type="text"
          inputmode="numeric"
          data-testid="inspector-freq-input"
          aria-label={copy.freqAria}
          bind:value={editDraft}
          onblur={() => commitDirectEdit('freq')}
          onkeydown={(e) => handleDirectKeydown('freq', e)}
          class="studio-focus-ring h-8 w-24 rounded-lg border border-accent-cyan bg-studio-bg px-2 text-right font-mono text-xs font-semibold text-studio-ink tabular-nums"
        />
      {:else}
        <button
          type="button"
          data-testid="inspector-freq-value"
          {disabled}
          title={copy.editValueHint}
          onclick={() => beginDirectEdit('freq')}
          class="studio-focus-ring studio-disabled-surface inline-flex h-8 items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 font-mono text-xs font-semibold text-studio-ink tabular-nums transition-colors hover:border-accent-cyan/50"
        >
          <span>{formatMobileFreq(band.freq_hz)}</span>
          <Pencil class="h-3 w-3 text-studio-subtle" aria-hidden="true" />
        </button>
      {/if}
    </div>

    <div class="flex items-center gap-2">
      <button
        type="button"
        data-testid="inspector-freq-dec"
        disabled={disabled || band.freq_hz <= PEQ_LIMITS.FREQ_MIN}
        aria-label={copy.freqDecAria}
        onpointerdown={() => startHoldRepeat(() => stepFreq(-1), disabled)}
        onpointerup={stopHoldRepeat}
        onpointercancel={stopHoldRepeat}
        onpointerleave={stopHoldRepeat}
        onclick={() => handleStepperClick(() => stepFreq(-1), disabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-xl border border-studio-border bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
      >
        <Minus class="h-4 w-4" aria-hidden="true" />
      </button>

      <div class="min-w-0 flex-1" data-testid="inspector-freq-slider">
        <StudioSlider
          value={freqSliderPos}
          min={0}
          max={LOG_SLIDER_RESOLUTION}
          step={1}
          {disabled}
          accentColor="var(--color-accent-cyan)"
          ariaLabel={copy.freqAria}
          onpointerdown={() => onDragStart?.()}
          oninput={handleFreqSliderInput}
          onchange={handleFreqSliderInput}
        />
      </div>

      <button
        type="button"
        data-testid="inspector-freq-inc"
        disabled={disabled || band.freq_hz >= PEQ_LIMITS.FREQ_MAX}
        aria-label={copy.freqIncAria}
        onpointerdown={() => startHoldRepeat(() => stepFreq(1), disabled)}
        onpointerup={stopHoldRepeat}
        onpointercancel={stopHoldRepeat}
        onpointerleave={stopHoldRepeat}
        onclick={() => handleStepperClick(() => stepFreq(1), disabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-xl border border-studio-border bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
      >
        <Plus class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  </div>

  <!-- 3. 品质因数 Q（0.10..10.00 真对数 Log10 滑块） -->
  <div class="space-y-1.5">
    <div class="flex items-center justify-between gap-2">
      <span class="text-xs font-semibold text-studio-muted">{copy.qLabel}</span>
      {#if editingField === 'q'}
        <input
          {@attach focusOnMount}
          type="text"
          inputmode="decimal"
          data-testid="inspector-q-input"
          aria-label={copy.qAria}
          bind:value={editDraft}
          onblur={() => commitDirectEdit('q')}
          onkeydown={(e) => handleDirectKeydown('q', e)}
          class="studio-focus-ring h-8 w-24 rounded-lg border border-accent-cyan bg-studio-bg px-2 text-right font-mono text-xs font-semibold text-studio-ink tabular-nums"
        />
      {:else}
        <button
          type="button"
          data-testid="inspector-q-value"
          {disabled}
          title={copy.editValueHint}
          onclick={() => beginDirectEdit('q')}
          class="studio-focus-ring studio-disabled-surface inline-flex h-8 items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 font-mono text-xs font-semibold text-studio-ink tabular-nums transition-colors hover:border-accent-cyan/50"
        >
          <span>{band.q.toFixed(2)}</span>
          <Pencil class="h-3 w-3 text-studio-subtle" aria-hidden="true" />
        </button>
      {/if}
    </div>

    <div class="flex items-center gap-2">
      <button
        type="button"
        data-testid="inspector-q-dec"
        disabled={disabled || band.q <= PEQ_LIMITS.Q_MIN}
        aria-label={copy.qDecAria}
        onpointerdown={() => startHoldRepeat(() => stepQ(-0.05), disabled)}
        onpointerup={stopHoldRepeat}
        onpointercancel={stopHoldRepeat}
        onpointerleave={stopHoldRepeat}
        onclick={() => handleStepperClick(() => stepQ(-0.05), disabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-xl border border-studio-border bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
      >
        <Minus class="h-4 w-4" aria-hidden="true" />
      </button>

      <div class="min-w-0 flex-1" data-testid="inspector-q-slider">
        <StudioSlider
          value={qSliderPos}
          min={0}
          max={LOG_SLIDER_RESOLUTION}
          step={1}
          {disabled}
          accentColor="var(--color-accent-amber)"
          ariaLabel={copy.qAria}
          onpointerdown={() => onDragStart?.()}
          oninput={handleQSliderInput}
          onchange={handleQSliderInput}
        />
      </div>

      <button
        type="button"
        data-testid="inspector-q-inc"
        disabled={disabled || band.q >= PEQ_LIMITS.Q_MAX}
        aria-label={copy.qIncAria}
        onpointerdown={() => startHoldRepeat(() => stepQ(0.05), disabled)}
        onpointerup={stopHoldRepeat}
        onpointercancel={stopHoldRepeat}
        onpointerleave={stopHoldRepeat}
        onclick={() => handleStepperClick(() => stepQ(0.05), disabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-xl border border-studio-border bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
      >
        <Plus class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  </div>
</section>

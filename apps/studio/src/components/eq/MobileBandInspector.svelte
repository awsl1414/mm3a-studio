<script module lang="ts">
export {
  formatMobileFreq,
  freqToLogSliderRatio,
  GAIN_ZERO_DETENT_DB,
  LOG_SLIDER_RESOLUTION,
  logSliderRatioToFreq,
  logSliderRatioToQ,
  qToLogSliderRatio,
  snapGainWithZeroDetent,
  stepFrequencyLogRelative,
  stepGainLinear,
  stepQLinear,
} from '../../lib/controllers/peq-workbench-actions';
</script>

<script lang="ts">
import { Minus, Pencil, Plus, RotateCcw, Trash2 } from '@lucide/svelte';
import { onDestroy } from 'svelte';
import { FILTER_TYPE_OPTIONS, PEQ_LIMITS } from '../../lib/constants';
import {
  createHoldRepeater,
  type EditableBandField,
  formatBandFieldDraft,
  formatGainDisplay,
  formatMobileFreq,
  freqToLogSliderRatio,
  getMobileBandInspectorCopy,
  LOG_SLIDER_RESOLUTION,
  logSliderRatioToFreq,
  logSliderRatioToQ,
  parseDirectBandEdit,
  qToLogSliderRatio,
  snapGainWithZeroDetent,
  stepFrequencyLogRelative,
  stepGainLinear,
  stepQLinear,
} from '../../lib/controllers/peq-workbench-actions';
import { getMessages } from '../../lib/i18n';
import { i18nStore } from '../../lib/stores';
import type { WorkbenchBandPatch } from '../../lib/stores/eq-workbench.svelte';
import type { FilterType, StudioLocale, WorkspacePeqBand } from '../../lib/types';
import StudioSwitch from '../StudioSwitch.svelte';
import { InfoTip, StudioSlider } from '../ui';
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
  onDragEnd?: (cancelled: boolean) => void;
  onToggleEnabled: () => void;
  onReset: () => void;
  onRemove: () => void;
}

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
  onDragEnd,
  onToggleEnabled,
  onReset,
  onRemove,
}: Props = $props();

let editingField = $state<EditableBandField | null>(null);
let editDraft = $state('');
let lastBandKey = '';

const hold = createHoldRepeater();

let resolvedLocale = $derived<StudioLocale>(locale ?? i18nStore.locale);
let channelCopy = $derived(getMessages(resolvedLocale).eq.channel);
let copy = $derived(getMobileBandInspectorCopy(resolvedLocale));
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

$effect(() => {
  // 仅在真正切换到其他频段时退出正在进行的直输编辑态，避免首帧挂载误清用户交互
  const nextKey = `${band.id}:${bandIndex}`;
  if (lastBandKey !== '' && lastBandKey !== nextKey) {
    editingField = null;
    hold.stop();
  }
  lastBandKey = nextKey;
});

onDestroy(() => hold.stop());

const stepGain = (delta: number) => onUpdate({ gain_db: stepGainLinear(band.gain_db, delta) }, true);
const stepFreq = (dir: -1 | 1) =>
  onUpdate({ freq_hz: stepFrequencyLogRelative(band.freq_hz, dir, 0.02) }, true);
const stepQ = (delta: number) => onUpdate({ q: stepQLinear(band.q, delta) }, true);
const handleGainSliderInput = (nextVal: number) =>
  onUpdate({ gain_db: snapGainWithZeroDetent(nextVal) }, false);
const handleFreqSliderInput = (sliderPos: number) =>
  onUpdate({ freq_hz: logSliderRatioToFreq(sliderPos / LOG_SLIDER_RESOLUTION) }, false);
const handleQSliderInput = (sliderPos: number) =>
  onUpdate({ q: logSliderRatioToQ(sliderPos / LOG_SLIDER_RESOLUTION) }, false);

function handleSelectFilterType(filterType: FilterType): void {
  if (disabled) return;
  onUpdate({ filter_type: filterType }, true);
}

function beginDirectEdit(field: EditableBandField): void {
  if (disabled || (field === 'gain' && gainControlDisabled)) return;
  editingField = field;
  editDraft = formatBandFieldDraft(band, field);
}

function commitDirectEdit(field: EditableBandField): void {
  if (editingField !== field) return;
  editingField = null;
  const patch = parseDirectBandEdit(field, editDraft);
  if (patch) onUpdate(patch, true);
}

function handleDirectKeydown(field: EditableBandField, event: KeyboardEvent): void {
  if (event.key === 'Enter') {
    event.preventDefault();
    commitDirectEdit(field);
  } else if (event.key === 'Escape') {
    event.preventDefault();
    editingField = null;
  }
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
  class="studio-section-card min-w-0 space-y-3.5 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel p-3.5"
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
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-muted transition-colors hover:text-studio-ink"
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
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-muted transition-colors hover:border-accent-rose/50 hover:text-accent-rose"
      >
        <Trash2 class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  </div>

  <!-- 6 枚滤波器类型胶囊（单行均分不折行） -->
  <div class="space-y-1.5">
    <div class="flex items-center gap-1">
      <span class="text-xs font-semibold text-studio-muted">{channelCopy.filterLabel}</span>
      <InfoTip text={channelCopy.filterTip} title={channelCopy.filterLabel} />
    </div>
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
            'studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] items-center justify-center rounded-[var(--studio-radius-control)] border px-1 text-xs font-semibold whitespace-nowrap transition-colors',
            band.filter_type === opt.id
              ? 'border-accent-cyan/65 bg-accent-cyan/15 text-accent-cyan'
              : 'border-transparent bg-studio-surface text-studio-muted hover:text-studio-ink',
          ]}
        >
          {opt.short}
        </button>
      {/each}
    </div>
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
          class="studio-focus-ring min-h-[40px] w-24 rounded-[var(--studio-radius-control)] border border-accent-cyan bg-studio-bg px-2 text-right font-mono text-xs font-semibold text-studio-ink tabular-nums"
        />
      {:else}
        <button
          type="button"
          data-testid="inspector-gain-value"
          disabled={gainControlDisabled}
          title={copy.editValueHint}
          onclick={() => beginDirectEdit('gain')}
          class="studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 font-mono text-xs font-semibold text-studio-ink tabular-nums transition-colors hover:border-accent-cyan/50"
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
        onpointerdown={() => hold.start(() => stepGain(-0.1), gainControlDisabled)}
        onpointerup={hold.stop}
        onpointercancel={hold.stop}
        onpointerleave={hold.stop}
        onlostpointercapture={hold.stop}
        onblur={hold.stop}
        onclick={() => hold.handleClick(() => stepGain(-0.1), gainControlDisabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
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
          onpointerup={() => onDragEnd?.(false)}
          onpointercancel={() => onDragEnd?.(true)}
          oninput={handleGainSliderInput}
          onchange={handleGainSliderInput}
        />
      </div>

      <button
        type="button"
        data-testid="inspector-gain-inc"
        disabled={gainControlDisabled || band.gain_db >= PEQ_LIMITS.GAIN_MAX}
        aria-label={copy.gainIncAria}
        onpointerdown={() => hold.start(() => stepGain(0.1), gainControlDisabled)}
        onpointerup={hold.stop}
        onpointercancel={hold.stop}
        onpointerleave={hold.stop}
        onlostpointercapture={hold.stop}
        onblur={hold.stop}
        onclick={() => hold.handleClick(() => stepGain(0.1), gainControlDisabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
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
          class="studio-focus-ring min-h-[40px] w-24 rounded-[var(--studio-radius-control)] border border-accent-cyan bg-studio-bg px-2 text-right font-mono text-xs font-semibold text-studio-ink tabular-nums"
        />
      {:else}
        <button
          type="button"
          data-testid="inspector-freq-value"
          {disabled}
          title={copy.editValueHint}
          onclick={() => beginDirectEdit('freq')}
          class="studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 font-mono text-xs font-semibold text-studio-ink tabular-nums transition-colors hover:border-accent-cyan/50"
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
        onpointerdown={() => hold.start(() => stepFreq(-1), disabled)}
        onpointerup={hold.stop}
        onpointercancel={hold.stop}
        onpointerleave={hold.stop}
        onlostpointercapture={hold.stop}
        onblur={hold.stop}
        onclick={() => hold.handleClick(() => stepFreq(-1), disabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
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
          onpointerup={() => onDragEnd?.(false)}
          onpointercancel={() => onDragEnd?.(true)}
          oninput={handleFreqSliderInput}
          onchange={handleFreqSliderInput}
        />
      </div>

      <button
        type="button"
        data-testid="inspector-freq-inc"
        disabled={disabled || band.freq_hz >= PEQ_LIMITS.FREQ_MAX}
        aria-label={copy.freqIncAria}
        onpointerdown={() => hold.start(() => stepFreq(1), disabled)}
        onpointerup={hold.stop}
        onpointercancel={hold.stop}
        onpointerleave={hold.stop}
        onlostpointercapture={hold.stop}
        onblur={hold.stop}
        onclick={() => hold.handleClick(() => stepFreq(1), disabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
      >
        <Plus class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  </div>

  <!-- 3. 品质因数 Q（0.10..10.00 真对数 Log10 滑块） -->
  <div class="space-y-1.5">
    <div class="flex items-center justify-between gap-2">
      <div class="inline-flex items-center gap-1">
        <span class="text-xs font-semibold text-studio-muted">{copy.qLabel}</span>
        <InfoTip text={channelCopy.qTip} title={channelCopy.qLabel} />
      </div>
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
          class="studio-focus-ring min-h-[40px] w-24 rounded-[var(--studio-radius-control)] border border-accent-cyan bg-studio-bg px-2 text-right font-mono text-xs font-semibold text-studio-ink tabular-nums"
        />
      {:else}
        <button
          type="button"
          data-testid="inspector-q-value"
          {disabled}
          title={copy.editValueHint}
          onclick={() => beginDirectEdit('q')}
          class="studio-focus-ring studio-disabled-surface inline-flex min-h-[40px] items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 font-mono text-xs font-semibold text-studio-ink tabular-nums transition-colors hover:border-accent-cyan/50"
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
        onpointerdown={() => hold.start(() => stepQ(-0.05), disabled)}
        onpointerup={hold.stop}
        onpointercancel={hold.stop}
        onpointerleave={hold.stop}
        onlostpointercapture={hold.stop}
        onblur={hold.stop}
        onclick={() => hold.handleClick(() => stepQ(-0.05), disabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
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
          onpointerup={() => onDragEnd?.(false)}
          onpointercancel={() => onDragEnd?.(true)}
          oninput={handleQSliderInput}
          onchange={handleQSliderInput}
        />
      </div>

      <button
        type="button"
        data-testid="inspector-q-inc"
        disabled={disabled || band.q >= PEQ_LIMITS.Q_MAX}
        aria-label={copy.qIncAria}
        onpointerdown={() => hold.start(() => stepQ(0.05), disabled)}
        onpointerup={hold.stop}
        onpointercancel={hold.stop}
        onpointerleave={hold.stop}
        onlostpointercapture={hold.stop}
        onblur={hold.stop}
        onclick={() => hold.handleClick(() => stepQ(0.05), disabled)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex min-h-[44px] min-w-[44px] shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface text-studio-ink transition-colors hover:bg-studio-elevated"
      >
        <Plus class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  </div>
</section>

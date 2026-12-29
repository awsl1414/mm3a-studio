<script lang="ts">
import {
  BadgeCheck,
  Check,
  Copy,
  Download,
  FileDown,
  FileUp,
  Globe,
  Heart,
  LogOut,
  RotateCcw,
  Search,
  Send,
  ShieldCheck,
  Sliders,
  Sparkles,
  UserCheck,
  Wand2,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import {
  AUTOEQ_LIMITS,
  AUTOEQ_TARGET_CURVES,
  COMMUNITY_REGIONS,
  EQ_PRESETS,
  FILTER_TYPE_OPTIONS,
  PEQ_LIMITS,
  PRE_GAIN_SLIDER_MIN_DB,
  SAMPLE_APO_TEXT,
  SAMPLE_ROOM_FR_CSV,
} from '../lib/constants';
import { recommendedPreGainDb } from '../lib/peq-math';
import { deviceStore, i18nStore } from '../lib/stores';
import type {
  ApoImportResult,
  AutoEqSolveResult,
  AutoEqTargetCurve,
  CommunityAuthMode,
  CommunityRegion,
  FilterType,
} from '../lib/types';
import PeqCurve from './PeqCurve.svelte';

let selectedBandIndex = $state(1);

// AutoEQ 房间校准状态
let frFileInput: HTMLInputElement | null = null;
let autoEqMeasurementText = $state('');
let autoEqTargetCurve = $state<AutoEqTargetCurve>('monitor');
let autoEqMaxBoostDb = $state<number>(AUTOEQ_LIMITS.DEFAULT_MAX_BOOST_DB);
let autoEqSolving = $state(false);
let autoEqSolution = $state<AutoEqSolveResult | null>(null);

// Equalizer APO / REW 双向导入导出状态
let apoText = $state('');
let apoPreview = $state<ApoImportResult | null>(null);
let apoCopied = $state(false);

// 水月雨 Hub 社区账号与互动状态
let showLoginPanel = $state(false);
let loginRegion = $state<CommunityRegion>('cn');
let loginAuthMode = $state<CommunityAuthMode>('password');
let loginAccount = $state('');
let loginSecret = $state('');
let searchQuery = $state('');
let showPublishPanel = $state(false);
let publishTitle = $state('');
let publishSummary = $state('');
let publishTag = $state('');

let m = $derived(i18nStore.m);

let selectedBand = $derived(
  deviceStore.snapshot.peqBands[selectedBandIndex] ?? deviceStore.snapshot.peqBands[0],
);

let suggestedHeadroom = $derived(
  recommendedPreGainDb(deviceStore.snapshot.peqBands, deviceStore.snapshot.stream.sampleRateHz),
);

onMount(() => {
  void deviceStore.loadCommunityState();
});

function updateBandGain(event: Event): void {
  const value = Number((event.currentTarget as HTMLInputElement).value);
  void deviceStore.updatePeqBand({ ...selectedBand, gain_db: value });
}

function updateBandQ(event: Event): void {
  const value = Number((event.currentTarget as HTMLInputElement).value);
  void deviceStore.updatePeqBand({ ...selectedBand, q: value });
}

function updateBandFreq(event: Event): void {
  const raw = Math.round(Number((event.currentTarget as HTMLInputElement).value));
  const clamped = Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, raw));
  void deviceStore.updatePeqBand({ ...selectedBand, freq_hz: clamped });
}

function updateBandFilterType(filterType: FilterType): void {
  void deviceStore.updatePeqBand({ ...selectedBand, filter_type: filterType });
}

function handlePreGainInput(event: Event): void {
  const value = Number((event.currentTarget as HTMLInputElement).value);
  void deviceStore.setPreGainDb(value);
}

function applyAutoHeadroom(): void {
  void deviceStore.setPreGainDb(suggestedHeadroom);
}

function applyAtomicBatch(): void {
  void deviceStore.applyPeqBands(
    deviceStore.snapshot.peqBands,
    deviceStore.snapshot.preGainDb,
    true,
  );
}

function openFrFilePicker(): void {
  frFileInput?.click();
}

async function handleFrFileSelected(event: Event): Promise<void> {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  try {
    autoEqMeasurementText = await file.text();
  } catch (err) {
    deviceStore.lastError = {
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Failed to read measurement file',
      recoverable: true,
    };
  }
  input.value = '';
}

async function handleSolveAutoEq(): Promise<void> {
  autoEqSolving = true;
  try {
    const result = await deviceStore.solveAutoEq({
      measurementText: autoEqMeasurementText,
      targetCurve: autoEqTargetCurve,
      maxBoostDb: autoEqMaxBoostDb,
      sampleRateHz: deviceStore.snapshot.stream.sampleRateHz,
    });
    if (result) {
      autoEqSolution = result;
    }
  } finally {
    autoEqSolving = false;
  }
}

async function handleApplyAutoEq(): Promise<void> {
  if (!autoEqSolution) return;
  await deviceStore.applyAutoEqSolution(autoEqSolution);
}

async function handleImportApo(): Promise<void> {
  const result = await deviceStore.importApoText(apoText);
  if (result) {
    apoPreview = result;
  }
}

async function handleApplyApoPreview(): Promise<void> {
  if (!apoPreview) return;
  await deviceStore.applyPeqBands(apoPreview.bands, apoPreview.safePreGainDb, true);
}

async function handleExportApo(): Promise<void> {
  const exported = await deviceStore.exportCurrentApoText();
  if (exported !== null) {
    apoText = exported;
    apoPreview = null;
  }
}

async function handleCopyApoText(): Promise<void> {
  if (!apoText.trim() || typeof navigator === 'undefined' || !navigator.clipboard) return;
  try {
    await navigator.clipboard.writeText(apoText);
    apoCopied = true;
    setTimeout(() => {
      apoCopied = false;
    }, 1_500);
  } catch (err) {
    deviceStore.lastError = {
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Clipboard write failed',
      recoverable: true,
    };
  }
}

async function handleCommunityLogin(): Promise<void> {
  const secretToSend = loginSecret;
  // 立即清空本地表单中的敏感凭据，杜绝残留于内存响应式状态。
  loginSecret = '';
  const ok = await deviceStore.loginCommunity({
    region: loginRegion,
    authMode: loginAuthMode,
    account: loginAccount,
    secret: secretToSend,
  });
  if (ok) {
    showLoginPanel = false;
    await deviceStore.searchCommunityPresets(searchQuery);
  }
}

async function handleCommunityLogout(): Promise<void> {
  await deviceStore.logoutCommunity();
}

async function handleSearchPresets(): Promise<void> {
  await deviceStore.searchCommunityPresets(searchQuery);
}

async function handlePublishPreset(): Promise<void> {
  const created = await deviceStore.publishCurrentPeqToCommunity({
    title: publishTitle,
    summary: publishSummary,
    tag: publishTag,
    region: deviceStore.communitySession.region,
  });
  if (created) {
    publishTitle = '';
    publishSummary = '';
    publishTag = '';
    showPublishPanel = false;
  }
}
</script>

<div class="space-y-4">
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div>
        <div class="flex items-center gap-2">
          <Sliders class="h-4 w-4 text-accent-cyan" />
          <h2 class="text-sm font-semibold text-studio-ink">{m.eq.title}</h2>
        </div>
        <p class="text-xs text-studio-muted">{m.eq.subtitle}</p>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onclick={applyAtomicBatch}
          class="inline-flex items-center gap-1.5 rounded-lg border border-accent-cyan/50 bg-accent-cyan/12 px-3 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
        >
          <ShieldCheck class="h-3.5 w-3.5" />
          <span>{m.eq.applyAtomicButton}</span>
        </button>
        <button
          type="button"
          onclick={() => void deviceStore.setEqPreset('Monitor')}
          class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          <RotateCcw class="h-3.5 w-3.5" />
          <span>{m.eq.resetFlatButton}</span>
        </button>
      </div>
    </div>

    <PeqCurve
      bands={deviceStore.snapshot.peqBands}
      preGainDb={deviceStore.snapshot.preGainDb}
      sampleRateHz={deviceStore.snapshot.stream.sampleRateHz}
      selectedIndex={selectedBandIndex}
      onSelect={(idx) => (selectedBandIndex = idx)}
    />

    <div class="mt-3 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3.5">
      <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <span class="text-xs font-semibold text-studio-ink">{m.eq.preGain.title}</span>
          <span class="font-mono text-xs text-accent-amber tabular-nums">
            {deviceStore.snapshot.preGainDb.toFixed(1)} dB
          </span>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onclick={applyAutoHeadroom}
            class="rounded-lg border border-accent-cyan/40 bg-accent-cyan/10 px-2 py-1 font-mono text-[11px] text-accent-cyan hover:bg-accent-cyan/20"
          >
            {m.eq.preGain.autoRecommend(suggestedHeadroom.toFixed(1))}
          </button>
          <button
            type="button"
            onclick={() => void deviceStore.setPreGainDb(0)}
            class="rounded-lg border border-studio-border bg-studio-surface px-2 py-1 font-mono text-[11px] text-studio-muted hover:text-studio-ink"
          >
            {m.eq.preGain.zeroDb}
          </button>
          <button
            type="button"
            onclick={() => void deviceStore.setPreGainDb(PEQ_LIMITS.PRE_GAIN_MIN)}
            class="rounded-lg border border-accent-rose/40 bg-accent-rose/10 px-2 py-1 font-mono text-[11px] text-accent-rose hover:bg-accent-rose/20"
          >
            {m.eq.preGain.muteFloor}
          </button>
        </div>
      </div>
      <input
        type="range"
        min={PRE_GAIN_SLIDER_MIN_DB}
        max={PEQ_LIMITS.PRE_GAIN_MAX}
        step="0.5"
        value={Math.max(PRE_GAIN_SLIDER_MIN_DB, deviceStore.snapshot.preGainDb)}
        onchange={handlePreGainInput}
        aria-label={m.eq.preGain.sliderAriaLabel}
        class="studio-fader w-full"
      />
      <p class="mt-1.5 text-[11px] text-studio-subtle">{m.eq.preGain.warning}</p>
    </div>

    <div class="mt-3 grid grid-cols-4 gap-2 sm:grid-cols-8">
      {#each deviceStore.snapshot.peqBands as band (band.index)}
        <button
          type="button"
          onclick={() => (selectedBandIndex = band.index)}
          class={`rounded-xl border px-2 py-2 text-center transition-colors ${
            band.index === selectedBandIndex
              ? 'border-accent-amber bg-accent-amber/12 text-studio-ink'
              : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
          }`}
        >
          <div class="font-mono text-[10px] text-studio-subtle">
            {band.freq_hz >= 1_000 ? `${(band.freq_hz / 1_000).toFixed(1).replace(/\.0$/, '')}kHz` : `${band.freq_hz}Hz`}
          </div>
          <div class="mt-0.5 font-mono text-xs font-semibold tabular-nums">
            {band.filter_type === 'Off'
              ? m.common.states.off
              : band.gain_db > 0
                ? `+${band.gain_db.toFixed(1)}`
                : band.gain_db.toFixed(1)}
          </div>
        </button>
      {/each}
    </div>

    {#if selectedBand}
      <div class="mt-3 space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3.5">
        <div class="grid grid-cols-1 gap-3 md:grid-cols-3">
          <div>
            <div class="mb-1.5 flex items-center justify-between text-xs">
              <span class="text-studio-muted">{m.eq.bandEditor.gainLabel(selectedBand.index + 1)}</span>
              <span class="font-mono text-accent-amber tabular-nums">
                {selectedBand.gain_db > 0 ? '+' : ''}{selectedBand.gain_db.toFixed(1)} dB
              </span>
            </div>
            <input
              type="range"
              min={PEQ_LIMITS.GAIN_MIN}
              max={PEQ_LIMITS.GAIN_MAX}
              step="0.2"
              value={selectedBand.gain_db}
              onchange={updateBandGain}
              aria-label={m.eq.bandEditor.gainAriaLabel}
              class="studio-fader w-full"
            />
          </div>

          <div>
            <div class="mb-1.5 flex items-center justify-between text-xs">
              <span class="text-studio-muted">
                {m.eq.bandEditor.qLabel(PEQ_LIMITS.Q_MIN, PEQ_LIMITS.Q_MAX)}
              </span>
              <span class="font-mono text-accent-cyan tabular-nums">{selectedBand.q.toFixed(2)}</span>
            </div>
            <input
              type="range"
              min={PEQ_LIMITS.Q_MIN}
              max={PEQ_LIMITS.Q_MAX}
              step="0.1"
              value={selectedBand.q}
              onchange={updateBandQ}
              aria-label={m.eq.bandEditor.qAriaLabel}
              class="studio-fader w-full"
            />
          </div>

          <div>
            <div class="mb-1.5 flex items-center justify-between text-xs">
              <span class="text-studio-muted">
                {m.eq.bandEditor.freqLabel(PEQ_LIMITS.FREQ_MIN, PEQ_LIMITS.FREQ_MAX)}
              </span>
              <span class="font-mono text-studio-ink tabular-nums">{selectedBand.freq_hz} Hz</span>
            </div>
            <input
              type="number"
              min={PEQ_LIMITS.FREQ_MIN}
              max={PEQ_LIMITS.FREQ_MAX}
              step="1"
              value={selectedBand.freq_hz}
              onchange={updateBandFreq}
              aria-label={m.eq.bandEditor.freqAriaLabel}
              class="w-full rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 font-mono text-xs text-studio-ink"
            />
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-1.5 border-t border-studio-border-soft pt-2.5">
          <span class="text-xs text-studio-muted">{m.eq.bandEditor.filterTypeLabel}</span>
          {#each FILTER_TYPE_OPTIONS as opt (opt.id)}
            <button
              type="button"
              onclick={() => updateBandFilterType(opt.id)}
              class={`rounded-lg border px-2.5 py-1 text-[11px] font-medium transition-colors ${
                selectedBand.filter_type === opt.id
                  ? 'border-accent-amber/70 bg-accent-amber/15 text-accent-amber'
                  : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
              }`}
            >
              {m.eq.filterTypes[opt.id]}
            </button>
          {/each}
        </div>
      </div>
    {/if}

    <div class="mt-3 flex flex-wrap items-center gap-2">
      <span class="text-xs text-studio-muted">{m.eq.builtInPresetsLabel}</span>
      {#each EQ_PRESETS as preset (preset.id)}
        <button
          type="button"
          onclick={() => void deviceStore.setEqPreset(preset.id)}
          class={`rounded-lg border px-2.5 py-1 text-xs transition-colors ${
            deviceStore.snapshot.eqPreset === preset.id
              ? 'border-accent-cyan/70 bg-accent-cyan/15 text-accent-cyan'
              : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
          }`}
        >
          {m.common.eqPresets[preset.id].label}
        </button>
      {/each}
    </div>
  </section>

  <!-- 房间校准 AutoEQ 与 Equalizer APO / REW 双向导入导出 -->
  <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
    <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div>
          <div class="flex items-center gap-2">
            <Wand2 class="h-4 w-4 text-accent-amber" />
            <h3 class="text-sm font-semibold text-studio-ink">{m.eq.autoeq.title}</h3>
          </div>
          <p class="mt-0.5 text-xs text-studio-muted">{m.eq.autoeq.subtitle}</p>
        </div>

        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={() => (autoEqMeasurementText = SAMPLE_ROOM_FR_CSV)}
            class="rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-muted hover:text-studio-ink"
          >
            {m.eq.autoeq.loadSampleButton}
          </button>
          <button
            type="button"
            onclick={openFrFilePicker}
            class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-ink hover:bg-studio-elevated"
          >
            <FileUp class="h-3 w-3 text-accent-cyan" />
            <span>{m.eq.autoeq.importFileButton}</span>
          </button>
        </div>
      </div>

      <input
        bind:this={frFileInput}
        type="file"
        accept=".csv,.txt,.frd"
        onchange={handleFrFileSelected}
        class="hidden"
      />

      <div>
        <label for="autoeq-fr-input" class="mb-1 block text-[11px] text-studio-muted">
          {m.eq.autoeq.measurementLabel}
        </label>
        <textarea
          id="autoeq-fr-input"
          rows="4"
          bind:value={autoEqMeasurementText}
          placeholder={m.eq.autoeq.measurementPlaceholder}
          class="w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-2 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
        ></textarea>
      </div>

      <div class="space-y-2 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3">
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="text-xs text-studio-muted">{m.eq.autoeq.targetCurveLabel}:</span>
          {#each AUTOEQ_TARGET_CURVES as curve (curve)}
            <button
              type="button"
              onclick={() => (autoEqTargetCurve = curve)}
              class={`rounded-lg border px-2.5 py-1 text-[11px] font-medium transition-colors ${
                autoEqTargetCurve === curve
                  ? 'border-accent-amber/70 bg-accent-amber/15 text-accent-amber'
                  : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
              }`}
            >
              {m.eq.autoeq.targetCurves[curve]}
            </button>
          {/each}
        </div>

        <div>
          <div class="mb-1 flex items-center justify-between text-xs">
            <span class="text-studio-muted">
              {m.eq.autoeq.maxBoostLabel(autoEqMaxBoostDb.toFixed(1))}
            </span>
          </div>
          <input
            type="range"
            min={AUTOEQ_LIMITS.MIN_MAX_BOOST_DB}
            max={AUTOEQ_LIMITS.MAX_MAX_BOOST_DB}
            step={AUTOEQ_LIMITS.STEP_DB}
            bind:value={autoEqMaxBoostDb}
            aria-label={m.eq.autoeq.maxBoostAriaLabel}
            class="studio-fader w-full"
          />
        </div>
      </div>

      {#if autoEqSolution}
        <div class="rounded-xl border border-accent-emerald/40 bg-accent-emerald/10 p-3 text-xs space-y-2">
          <p class="font-mono text-accent-emerald">
            {m.eq.autoeq.rmsComparison(
              autoEqSolution.rmsErrorBeforeDb.toFixed(2),
              autoEqSolution.rmsErrorAfterDb.toFixed(2),
              autoEqSolution.recommendedPreGainDb.toFixed(1),
              autoEqSolution.pointCount,
            )}
          </p>
          <div class="flex justify-end">
            <button
              type="button"
              onclick={() => void handleApplyAutoEq()}
              class="inline-flex items-center gap-1.5 rounded-lg bg-accent-emerald px-3 py-1.5 text-xs font-semibold text-studio-bg hover:opacity-90"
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
          class="inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-3.5 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45"
        >
          <Wand2 class="h-3.5 w-3.5" />
          <span>{autoEqSolving ? m.eq.autoeq.solvingButton : m.eq.autoeq.solveButton}</span>
        </button>
      </div>
    </section>

    <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div>
          <div class="flex items-center gap-2">
            <FileUp class="h-4 w-4 text-accent-cyan" />
            <h3 class="text-sm font-semibold text-studio-ink">{m.eq.apo.title}</h3>
          </div>
          <p class="mt-0.5 text-xs text-studio-muted">{m.eq.apo.subtitle}</p>
        </div>

        <button
          type="button"
          onclick={() => (apoText = SAMPLE_APO_TEXT)}
          class="rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-muted hover:text-studio-ink"
        >
          {m.eq.apo.loadSampleButton}
        </button>
      </div>

      <textarea
        rows="6"
        bind:value={apoText}
        placeholder={m.eq.apo.textareaPlaceholder}
        aria-label={m.eq.apo.textareaAriaLabel}
        class="w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-2 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
      ></textarea>

      {#if apoPreview}
        <div class="space-y-2 rounded-xl border border-accent-cyan/40 bg-accent-cyan/10 p-3 text-xs">
          <p class="font-mono text-accent-cyan">
            {m.eq.apo.previewSummary(apoPreview.activeBandCount, apoPreview.safePreGainDb.toFixed(1))}
          </p>
          {#if apoPreview.clampedPositivePreamp && apoPreview.rawPreampDb !== null}
            <p class="text-[11px] text-accent-amber">
              {m.eq.apo.clampedPositiveNotice(
                apoPreview.rawPreampDb.toFixed(1),
                apoPreview.safePreGainDb.toFixed(1),
              )}
            </p>
          {/if}
          <div class="flex justify-end">
            <button
              type="button"
              onclick={() => void handleApplyApoPreview()}
              class="inline-flex items-center gap-1.5 rounded-lg bg-accent-cyan px-3 py-1.5 text-xs font-semibold text-studio-bg hover:opacity-90"
            >
              <ShieldCheck class="h-3.5 w-3.5" />
              <span>{m.eq.apo.applyPreviewButton}</span>
            </button>
          </div>
        </div>
      {/if}

      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <button
            type="button"
            onclick={() => void handleExportApo()}
            class="inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
          >
            <FileDown class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{m.eq.apo.exportButton}</span>
          </button>

          {#if apoText.trim()}
            <button
              type="button"
              onclick={() => void handleCopyApoText()}
              class="inline-flex items-center gap-1 rounded-xl border border-studio-border bg-studio-surface px-2.5 py-1.5 text-xs text-studio-muted hover:text-studio-ink"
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

        <button
          type="button"
          disabled={!apoText.trim()}
          onclick={() => void handleImportApo()}
          class="inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45"
        >
          <FileUp class="h-3.5 w-3.5" />
          <span>{m.eq.apo.importButton}</span>
        </button>
      </div>
    </section>
  </div>

  <!-- 水月雨官方调音社区 -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <div class="flex items-center gap-2">
          <Globe class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">{m.eq.community.title}</h3>
        </div>
        <p class="font-mono text-[11px] text-studio-muted">{m.eq.community.subtitle}</p>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        {#if deviceStore.communitySession.signedIn}
          <span class="inline-flex items-center gap-1.5 rounded-xl border border-accent-emerald/50 bg-accent-emerald/10 px-3 py-1.5 text-xs font-medium text-accent-emerald">
            <UserCheck class="h-3.5 w-3.5" />
            <span>
              {m.eq.community.syncedAccount(
                deviceStore.hubAccountName ?? 'MM3A',
                m.eq.community.regions[deviceStore.communitySession.region],
              )}
            </span>
          </span>
          <button
            type="button"
            onclick={() => (showPublishPanel = !showPublishPanel)}
            class="inline-flex items-center gap-1.5 rounded-xl border border-accent-cyan/50 bg-accent-cyan/12 px-3 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
          >
            <Send class="h-3.5 w-3.5" />
            <span>{m.eq.community.publishToggleButton}</span>
          </button>
          <button
            type="button"
            onclick={() => void handleCommunityLogout()}
            class="inline-flex items-center gap-1 rounded-xl border border-studio-border bg-studio-surface px-2.5 py-1.5 text-xs text-studio-muted hover:text-studio-ink"
          >
            <LogOut class="h-3.5 w-3.5" />
            <span>{m.eq.community.signOutButton}</span>
          </button>
        {:else}
          <button
            type="button"
            onclick={() => (showLoginPanel = !showLoginPanel)}
            class="inline-flex items-center gap-2 rounded-xl border border-accent-amber/50 bg-accent-amber/10 px-3 py-1.5 text-xs font-medium text-accent-amber hover:bg-accent-amber/20"
          >
            <UserCheck class="h-3.5 w-3.5" />
            <span>{m.eq.community.signInButton}</span>
          </button>
        {/if}
      </div>
    </div>

    {#if showLoginPanel && !deviceStore.communitySession.signedIn}
      <div class="space-y-3 rounded-xl border border-studio-border bg-studio-bg/80 p-3.5">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-xs text-studio-muted">{m.eq.community.regionLabel}:</span>
            {#each COMMUNITY_REGIONS as region (region)}
              <button
                type="button"
                onclick={() => (loginRegion = region)}
                class={`rounded-lg border px-2 py-1 text-[11px] font-medium ${
                  loginRegion === region
                    ? 'border-accent-amber/70 bg-accent-amber/15 text-accent-amber'
                    : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
                }`}
              >
                {m.eq.community.regions[region]}
              </button>
            {/each}
          </div>

          <div class="inline-flex rounded-lg border border-studio-border bg-studio-surface p-0.5 text-[11px]">
            <button
              type="button"
              onclick={() => (loginAuthMode = 'password')}
              class={`rounded-md px-2 py-1 ${
                loginAuthMode === 'password'
                  ? 'bg-accent-cyan/20 text-accent-cyan'
                  : 'text-studio-muted'
              }`}
            >
              {m.eq.community.authModePassword}
            </button>
            <button
              type="button"
              onclick={() => (loginAuthMode = 'code')}
              class={`rounded-md px-2 py-1 ${
                loginAuthMode === 'code'
                  ? 'bg-accent-cyan/20 text-accent-cyan'
                  : 'text-studio-muted'
              }`}
            >
              {m.eq.community.authModeCode}
            </button>
          </div>
        </div>

        <div class="grid grid-cols-1 gap-2 sm:grid-cols-3">
          <input
            type="text"
            bind:value={loginAccount}
            placeholder={m.eq.community.accountPlaceholder}
            class="rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle"
          />
          <input
            type={loginAuthMode === 'password' ? 'password' : 'text'}
            bind:value={loginSecret}
            placeholder={loginAuthMode === 'password'
              ? m.eq.community.passwordPlaceholder
              : m.eq.community.codePlaceholder}
            class="rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle"
          />
          <button
            type="button"
            disabled={!loginAccount.trim() || !loginSecret.trim()}
            onclick={() => void handleCommunityLogin()}
            class="rounded-xl bg-accent-amber px-3 py-1.5 text-xs font-semibold text-studio-on-accent hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45"
          >
            {m.eq.community.submitLoginButton}
          </button>
        </div>
      </div>
    {/if}

    {#if showPublishPanel && deviceStore.communitySession.signedIn}
      <div class="space-y-2.5 rounded-xl border border-accent-cyan/40 bg-studio-bg/80 p-3.5">
        <div class="grid grid-cols-1 gap-2 sm:grid-cols-3">
          <input
            type="text"
            bind:value={publishTitle}
            placeholder={m.eq.community.publishTitlePlaceholder}
            class="rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle sm:col-span-2"
          />
          <input
            type="text"
            bind:value={publishTag}
            placeholder={m.eq.community.publishTagPlaceholder}
            class="rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle"
          />
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <input
            type="text"
            bind:value={publishSummary}
            placeholder={m.eq.community.publishSummaryPlaceholder}
            class="flex-1 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle"
          />
          <button
            type="button"
            disabled={!publishTitle.trim()}
            onclick={() => void handlePublishPreset()}
            class="inline-flex items-center gap-1.5 rounded-xl bg-accent-cyan px-3.5 py-1.5 text-xs font-semibold text-studio-bg hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45"
          >
            <Send class="h-3.5 w-3.5" />
            <span>{m.eq.community.publishSubmitButton}</span>
          </button>
        </div>
      </div>
    {/if}

    <div class="flex flex-wrap items-center gap-2">
      <div class="relative flex-1 min-w-[200px]">
        <Search class="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-studio-subtle" />
        <input
          type="search"
          bind:value={searchQuery}
          onkeydown={(e) => {
            if (e.key === 'Enter') void handleSearchPresets();
          }}
          placeholder={m.eq.community.searchPlaceholder}
          class="w-full rounded-xl border border-studio-border bg-studio-bg py-1.5 pr-3 pl-8 text-xs text-studio-ink placeholder:text-studio-subtle"
        />
      </div>
      <button
        type="button"
        onclick={() => void handleSearchPresets()}
        class="rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
      >
        {m.eq.community.searchButton}
      </button>
      <button
        type="button"
        onclick={() => void deviceStore.loadCommunityState(searchQuery)}
        class="rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
      >
        {m.eq.community.refreshButton}
      </button>
    </div>

    {#if deviceStore.communityPresets.length === 0}
      <p class="rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4 text-center text-xs text-studio-muted">
        {m.eq.community.emptyPresets}
      </p>
    {:else}
      <div class="grid grid-cols-1 gap-3 md:grid-cols-3">
        {#each deviceStore.communityPresets as item (item.id)}
          <article class="flex flex-col justify-between rounded-xl border border-studio-border bg-studio-surface p-3.5">
            <div>
              <div class="mb-2 flex items-center justify-between gap-2">
                <div class="flex items-center gap-1.5">
                  <span class="inline-flex items-center gap-1 rounded-md border border-accent-cyan/30 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan">
                    <Sparkles class="h-3 w-3" />
                    {item.tag}
                  </span>
                  <span class="rounded border border-studio-border bg-studio-bg px-1.5 py-0.5 font-mono text-[9px] uppercase text-studio-subtle">
                    {item.region}
                  </span>
                </div>
                {#if item.verified}
                  <BadgeCheck class="h-4 w-4 text-accent-amber" />
                {/if}
              </div>
              <h4 class="text-sm font-semibold text-studio-ink">{item.title}</h4>
              <p class="mt-1 text-xs leading-relaxed text-studio-muted">{item.summary}</p>
            </div>

            <div class="mt-4 flex items-center justify-between border-t border-studio-border-soft pt-3">
              <div class="flex items-center gap-2.5 font-mono text-[11px] text-studio-subtle tabular-nums">
                <span class="truncate max-w-[100px]">{item.author}</span>
                <button
                  type="button"
                  aria-label={m.eq.community.likeAriaLabel(item.title)}
                  onclick={() => void deviceStore.toggleCommunityLike(item.id)}
                  class={`inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 transition-colors ${
                    item.liked
                      ? 'bg-accent-rose/15 text-accent-rose'
                      : 'hover:bg-studio-elevated hover:text-studio-ink'
                  }`}
                >
                  <Heart class="h-3 w-3" />
                  {i18nStore.formatNumber(item.likes)}
                </button>
              </div>
              <button
                type="button"
                onclick={() => void deviceStore.applyRemoteCommunityPreset(item)}
                class="inline-flex items-center gap-1 rounded-lg bg-accent-amber/15 px-2.5 py-1 text-xs font-medium text-accent-amber hover:bg-accent-amber/25"
              >
                <Download class="h-3 w-3" />
                {m.eq.community.applyButton}
              </button>
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </section>
</div>

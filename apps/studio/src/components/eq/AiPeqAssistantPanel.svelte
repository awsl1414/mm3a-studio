<script lang="ts">
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  SlidersHorizontal,
  Sparkles,
  Wand2,
} from '@lucide/svelte';
import { PEQ_LIMITS, resolveHardwarePeqLimit } from '../../lib/constants';
import { formatCommandError } from '../../lib/i18n';
import { deviceStore } from '../../lib/stores';
import {
  type AiStore,
  aiStore,
  summarizePeqBandsForAi,
  toPreviewPeqBands,
} from '../../lib/stores/ai.svelte';
import type { AiAcousticContextDto, PeqBand } from '../../lib/types';
import { useViewI18n } from '../../lib/view-active-context';
import AiQuickModelSwitcher from '../ai/AiQuickModelSwitcher.svelte';
import StatusBanner from '../ui/StatusBanner.svelte';

export interface AiPeqPreviewPayload {
  bands: PeqBand[];
  preGainDb: number;
  summary: string;
}

interface Props {
  store?: AiStore;
  context?: AiAcousticContextDto;
  currentBands?: readonly PeqBand[];
  maxBands?: number;
  defaultExpanded?: boolean;
  hideCollapseToggle?: boolean;
  onLoadPreview?: (payload: AiPeqPreviewPayload) => void;
  onOpenSettings?: () => void;
}

let {
  store = aiStore,
  context,
  currentBands,
  maxBands,
  defaultExpanded = false,
  hideCollapseToggle = false,
  onLoadPreview,
  onOpenSettings,
}: Props = $props();

let expanded = $state(false);
let expandedInitialized = false;
let promptText = $state('');
let localValidationError = $state<string | null>(null);
let previewLoaded = $state(false);

$effect(() => {
  if (!expandedInitialized) {
    expandedInitialized = true;
    expanded = defaultExpanded;
  }
});

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m.ai.peqAssistant);
let eqWorkbenchCopy = $derived(viewI18n.m.eq.workbench);
let effectiveMaxBands = $derived.by(() => {
  if (typeof maxBands === 'number' && Number.isFinite(maxBands)) {
    return Math.max(
      PEQ_LIMITS.BAND_COUNT,
      Math.min(PEQ_LIMITS.WORKBENCH_MAX_BANDS, Math.round(maxBands)),
    );
  }
  return resolveHardwarePeqLimit(deviceStore.snapshot);
});
let currentPeqSummary = $derived(summarizePeqBandsForAi(currentBands, effectiveMaxBands));
let isEnabled = $derived(store.status.enablePeqAssistant);
let suggestion = $derived(store.lastPeqSuggestion);

let effectiveContext = $derived.by<AiAcousticContextDto>(() => {
  if (context) {
    const extended: AiAcousticContextDto & { maxPeqBands: number } = {
      ...context,
      currentPeqSummary: context.currentPeqSummary ?? currentPeqSummary,
      maxPeqBands: effectiveMaxBands,
    };
    return extended;
  }
  const fallback: AiAcousticContextDto & { maxPeqBands: number } = {
    connected: false,
    inputSource: 'Usb',
    masterVolume: deviceStore.snapshot.masterVolume,
    masterVolumeMax: deviceStore.snapshot.masterVolumeMax,
    muted: false,
    eqPreset: 'CustomPeq',
    firmwareTrack: 'V2Full',
    locale: viewI18n.locale,
    localHour: new Date().getHours(),
    currentPeqSummary,
    maxPeqBands: effectiveMaxBands,
  };
  return fallback;
});

let errorText = $derived(
  localValidationError ??
    (store.lastError ? formatCommandError(store.lastError, viewI18n.m, viewI18n.locale) : null),
);

function handleOpenSettings(): void {
  if (onOpenSettings) {
    onOpenSettings();
  } else {
    deviceStore.navigateSection('settings');
  }
}

function selectQuickTag(tagPrompt: string): void {
  promptText = tagPrompt;
  localValidationError = null;
  previewLoaded = false;
}

async function handleGenerate(): Promise<void> {
  const trimmed = promptText.trim();
  if (!trimmed) {
    localValidationError = m.emptyPromptError;
    return;
  }
  localValidationError = null;
  previewLoaded = false;
  await store.suggestPeq({
    prompt: trimmed,
    context: effectiveContext,
    allowFallback: true,
  });
}

function handleLoadPreview(): void {
  if (!suggestion) return;
  const bands = toPreviewPeqBands(suggestion.bands, effectiveMaxBands);
  const safePreGain = Math.min(0, suggestion.recommendedPreGainDb);
  onLoadPreview?.({
    bands,
    preGainDb: Object.is(safePreGain, -0) ? 0 : safePreGain,
    summary: suggestion.summary,
  });
  previewLoaded = true;
}

function formatGain(gainDb: number): string {
  const sign = gainDb > 0 ? '+' : '';
  return `${sign}${gainDb.toFixed(1)} dB`;
}
</script>

<section
  data-ui-primitive="ai-peq-assistant"
  class="rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel p-3.5 transition-colors"
>
  <div class="flex flex-wrap items-center justify-between gap-2.5">
    <div class="flex min-w-0 items-center gap-2.5">
      <div
        class="flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan"
      >
        <Sparkles class="h-4 w-4" />
      </div>
      <div class="min-w-0">
        <div class="flex flex-wrap items-center gap-2">
          <h3 class="text-sm font-semibold text-studio-ink">{m.title}</h3>
          <span
            data-testid="ai-peq-band-limit-badge"
            class="rounded-full border border-studio-border-soft bg-studio-elevated px-2 py-0.5 font-mono text-[10px] font-medium text-studio-muted tabular-nums"
          >
            {eqWorkbenchCopy.aiBandLimitBadge(effectiveMaxBands)}
          </span>
          {#if suggestion}
            <span
              class={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                suggestion.source === 'remote_llm'
                  ? 'border border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan'
                  : 'border border-accent-amber/40 bg-accent-amber/12 text-accent-amber'
              }`}
            >
              {suggestion.source === 'remote_llm' ? m.sourceRemoteBadge : m.sourceOfflineBadge}
            </span>
          {/if}
        </div>
        <p class="mt-0.5 text-xs text-studio-muted">{m.subtitle}</p>
      </div>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      {#if !hideCollapseToggle}
        <button
          type="button"
          aria-expanded={expanded}
          onclick={() => {
            expanded = !expanded;
          }}
          class="studio-btn-glass studio-focus-ring inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
        >
          <Wand2 class="h-3.5 w-3.5 text-accent-cyan" />
          <span>{expanded ? m.collapseButton : m.expandButton}</span>
          {#if expanded}
            <ChevronUp class="h-3.5 w-3.5 text-studio-muted" />
          {:else}
            <ChevronDown class="h-3.5 w-3.5 text-studio-muted" />
          {/if}
        </button>
      {/if}

      <AiQuickModelSwitcher {store} onOpenSettings={handleOpenSettings} />
    </div>
  </div>

  {#if expanded}
    <div class="mt-3.5 space-y-3 border-t border-studio-border-soft pt-3.5">
      {#if !isEnabled}
        <StatusBanner variant="warning" compact>
          {m.disabledNotice}
        </StatusBanner>
      {:else}
        <div class="space-y-2">
          <label for="ai-peq-prompt-input" class="block text-[11px] font-medium text-studio-muted">
            {m.promptLabel}
          </label>
          <div class="flex flex-col gap-2 sm:flex-row">
            <input
              id="ai-peq-prompt-input"
              type="text"
              bind:value={promptText}
              placeholder={m.promptPlaceholder}
              onkeydown={(e) => {
                if (e.key === 'Enter' && !store.peqBusy) {
                  e.preventDefault();
                  void handleGenerate();
                }
              }}
              class="min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-3 py-2 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
            />
            <button
              type="button"
              disabled={store.peqBusy}
              onclick={() => void handleGenerate()}
              class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex shrink-0 items-center justify-center gap-1.5 rounded-full bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent"
            >
              <Sparkles class="h-3.5 w-3.5" />
              {store.peqBusy
                ? m.generatingButton
                : eqWorkbenchCopy.aiGenerateWithLimit(effectiveMaxBands)}
            </button>
          </div>
          {#if currentPeqSummary}
            <p class="text-[11px] text-studio-muted">{m.refineHint}</p>
          {/if}
        </div>

        <div class="space-y-1.5">
          <p class="text-[11px] font-medium text-studio-muted">{m.quickTagsLabel}</p>
          <div class="flex flex-wrap gap-1.5">
            {#each Object.entries(m.quickTags) as [tagId, tag] (tagId)}
              <button
                type="button"
                onclick={() => selectQuickTag(tag.prompt)}
                class="rounded-full border border-studio-border-soft bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-muted transition-colors hover:border-accent-cyan/60 hover:text-studio-ink"
              >
                {tag.label}
              </button>
            {/each}
          </div>
        </div>

        {#if errorText}
          <StatusBanner variant="danger" compact>
            {#snippet icon()}
              <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
            {/snippet}
            {errorText}
          </StatusBanner>
        {/if}

        {#if suggestion}
          <div class="space-y-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface p-3.5">
            {#if suggestion.fallbackReason}
              <StatusBanner variant="warning" compact title={m.fallbackBannerTitle}>
                {#snippet icon()}
                  <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-amber" />
                {/snippet}
                {m.fallbackBannerPrefix}{suggestion.fallbackReason}
              </StatusBanner>
            {/if}

            <div class="flex flex-wrap items-start justify-between gap-2">
              <div class="min-w-0 space-y-1">
                <p class="text-xs font-semibold text-studio-ink">{suggestion.summary}</p>
                <p class="text-[11px] leading-relaxed text-studio-muted">{suggestion.rationale}</p>
              </div>
              <div class="flex shrink-0 flex-wrap items-center gap-1.5">
                <span
                  class="rounded-full border border-accent-cyan/40 bg-accent-cyan/10 px-2.5 py-0.5 text-[11px] font-medium text-accent-cyan"
                >
                  {m.preGainLabel}: {suggestion.recommendedPreGainDb.toFixed(1)} dB
                </span>
                <span
                  class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-elevated px-2.5 py-0.5 text-[11px] text-studio-muted"
                >
                  {m.bandCountLabel(String(suggestion.bands.length))}
                </span>
              </div>
            </div>

            <!-- 窄屏紧凑双行卡片列表 + 桌面端 6 列表格，避免移动端 6 列挤压折行 -->
            <div class="max-h-72 divide-y divide-studio-border-soft/60 overflow-y-auto rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-bg/60 sm:hidden">
              {#each suggestion.bands as band (band.index)}
                <div class="space-y-1 px-2.5 py-2 text-[11px]">
                  <div class="flex items-center justify-between gap-2">
                    <div class="flex items-center gap-1.5 font-mono">
                      <span class="text-studio-muted">#{band.index + 1}</span>
                      <span class="font-semibold text-studio-ink">{band.freqHz} Hz</span>
                      <span class="rounded bg-studio-elevated px-1 py-0.5 text-[10px] text-studio-muted">
                        {band.filterType}
                      </span>
                    </div>
                    <div class="flex items-center gap-2 font-mono tabular-nums">
                      <span
                        class={`font-semibold ${
                          band.gainDb > 0
                            ? 'text-accent-amber'
                            : band.gainDb < 0
                              ? 'text-accent-cyan'
                              : 'text-studio-muted'
                        }`}
                      >
                        {formatGain(band.gainDb)}
                      </span>
                      <span class="text-studio-muted">Q {band.q.toFixed(2)}</span>
                    </div>
                  </div>
                  {#if band.purpose}
                    <p class="text-[10.5px] leading-snug text-studio-muted">{band.purpose}</p>
                  {/if}
                </div>
              {/each}
            </div>

            <div class="hidden max-h-72 overflow-auto rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-bg/60 sm:block">
              <table class="w-full text-left text-[11px]">
                <thead class="border-b border-studio-border-soft text-studio-muted">
                  <tr>
                    <th class="px-2.5 py-1.5 font-medium">{m.tableHeaders.band}</th>
                    <th class="px-2.5 py-1.5 font-medium">{m.tableHeaders.type}</th>
                    <th class="px-2.5 py-1.5 font-medium">{m.tableHeaders.freq}</th>
                    <th class="px-2.5 py-1.5 font-medium">{m.tableHeaders.gain}</th>
                    <th class="px-2.5 py-1.5 font-medium">{m.tableHeaders.q}</th>
                    <th class="px-2.5 py-1.5 font-medium">{m.tableHeaders.purpose}</th>
                  </tr>
                </thead>
                <tbody class="divide-y divide-studio-border-soft/60 text-studio-ink">
                  {#each suggestion.bands as band (band.index)}
                    <tr>
                      <td class="px-2.5 py-1.5 font-mono text-studio-muted">#{band.index + 1}</td>
                      <td class="px-2.5 py-1.5">{band.filterType}</td>
                      <td class="px-2.5 py-1.5 font-mono">{band.freqHz} Hz</td>
                      <td
                        class={`px-2.5 py-1.5 font-mono font-medium ${
                          band.gainDb > 0
                            ? 'text-accent-amber'
                            : band.gainDb < 0
                              ? 'text-accent-cyan'
                              : 'text-studio-muted'
                        }`}
                      >
                        {formatGain(band.gainDb)}
                      </td>
                      <td class="px-2.5 py-1.5 font-mono text-studio-muted">
                        {band.q.toFixed(2)}
                      </td>
                      <td class="px-2.5 py-1.5 text-studio-muted">{band.purpose ?? '—'}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>

            <div class="flex flex-wrap items-center justify-between gap-2 pt-0.5">
              <div class="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onclick={handleLoadPreview}
                  class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-full bg-accent-cyan px-4 py-2 text-xs font-semibold text-studio-on-accent"
                >
                  <SlidersHorizontal class="h-3.5 w-3.5" />
                  {m.loadPreviewButton}
                </button>
                <button
                  type="button"
                  onclick={() => {
                    store.clearPeqSuggestion();
                    previewLoaded = false;
                  }}
                  class="studio-btn-secondary studio-focus-ring rounded-full border border-[var(--studio-card-border)] bg-studio-elevated px-3.5 py-2 text-xs font-medium text-studio-muted hover:text-studio-ink"
                >
                  {m.clearSuggestionButton}
                </button>
              </div>
            </div>

            {#if previewLoaded}
              <StatusBanner variant="info" compact>
                {#snippet icon()}
                  <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
                {/snippet}
                {m.previewLoadedNotice}
              </StatusBanner>
            {/if}
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</section>

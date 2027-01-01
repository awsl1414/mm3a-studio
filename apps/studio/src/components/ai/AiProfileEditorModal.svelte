<script lang="ts">
import {
  AlertTriangle,
  Bot,
  Check,
  CheckCircle2,
  CloudDownload,
  PlugZap,
  Plus,
  Search,
  Sparkles,
  X,
} from '@lucide/svelte';
import {
  AiProfileFormController,
  type AiProfileValidationErrorCode,
} from '../../lib/controllers/ai-profile-form.svelte';
import { formatCommandError, i18nStore } from '../../lib/i18n';
import { deviceStore } from '../../lib/stores';
import type { AiStore } from '../../lib/stores/ai.svelte';
import type {
  AiModelProfileSummaryDto,
  AiProviderPresetDto,
  AiRemoteProviderKind,
} from '../../lib/types';
import AppModal from '../ui/AppModal.svelte';
import LiquidGlassSegment, { type LiquidGlassSegmentItem } from '../ui/LiquidGlassSegment.svelte';
import StatusBanner from '../ui/StatusBanner.svelte';

interface Props {
  open: boolean;
  store: AiStore;
  editingProfile?: AiModelProfileSummaryDto | null;
  initialPreset?: AiProviderPresetDto | null;
  onOpenChange: (open: boolean) => void;
  onSaved?: () => void;
}

let {
  open,
  store,
  editingProfile = null,
  initialPreset = null,
  onOpenChange,
  onSaved,
}: Props = $props();

const PROTOCOL_ITEMS: ReadonlyArray<LiquidGlassSegmentItem<AiRemoteProviderKind>> = [
  { id: 'openai_responses' },
  { id: 'openai_chat_completions' },
  { id: 'anthropic_messages' },
  { id: 'google_gemini' },
];

let m = $derived(i18nStore.m.ai.editor);
let presetsCopy = $derived(i18nStore.m.ai.settings.presets);
let protocolsCopy = $derived(i18nStore.m.ai.protocols);

function protocolLabel(kind: AiRemoteProviderKind): string {
  return protocolsCopy[kind];
}

function presetLabel(preset: AiProviderPresetDto): string {
  const key = preset.id as keyof typeof presetsCopy;
  return key in presetsCopy ? presetsCopy[key] : preset.label;
}

const form = new AiProfileFormController({
  getStore: () => store,
  resolvePresetLabel: (preset) => presetLabel(preset),
  onSaved: () => onSaved?.(),
  onOpenChange: (next) => onOpenChange(next),
});

$effect(() => {
  form.syncFromProps(open, editingProfile, initialPreset);
});

const VALIDATION_MESSAGE_MAP: Record<AiProfileValidationErrorCode, () => string> = {
  name_required: () => m.validationNameRequired,
  url_required: () => m.validationUrlRequired,
  model_required: () => m.validationModelRequired,
};

let validationError = $derived(
  form.validationErrorCode ? VALIDATION_MESSAGE_MAP[form.validationErrorCode]() : null,
);

let storeErrorText = $derived(
  store.lastError ? formatCommandError(store.lastError, i18nStore.m, i18nStore.locale) : null,
);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let isNonLocalPlainHttp = $derived.by(() => {
  const raw = form.baseUrl.trim();
  if (!raw.toLowerCase().startsWith('http://')) return false;
  try {
    const host = new URL(raw).hostname.toLowerCase();
    return host !== 'localhost' && host !== '127.0.0.1' && host !== '::1' && host !== '[::1]';
  } catch {
    return false;
  }
});
</script>

<AppModal
  {open}
  {onOpenChange}
  title={editingProfile ? m.editTitle : m.createTitle}
  subtitle={m.subtitle}
  maxWidth="lg"
  closeDisabled={store.saving}
>
  {#snippet icon()}
    <div
      class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan"
    >
      <Bot class="h-4 w-4" />
    </div>
  {/snippet}

  <div class="max-h-[66vh] space-y-3.5 overflow-x-hidden overflow-y-auto pr-1">
    <div class="space-y-1.5">
      <p class="text-[11px] font-medium text-studio-muted">{m.templatesLabel}</p>
      <div class="flex flex-wrap gap-1.5">
        {#each store.status.providerPresets as preset (preset.id)}
          <button
            type="button"
            onclick={() => form.applyTemplate(preset)}
            class="studio-focus-ring inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-muted transition-colors hover:border-accent-cyan/60 hover:text-studio-ink"
          >
            <span>{presetLabel(preset)}</span>
            <span
              class={`rounded-full px-1.5 py-0.5 text-[9px] ${
                preset.isLocal
                  ? 'bg-accent-cyan/12 text-accent-cyan'
                  : 'bg-accent-amber/12 text-accent-amber'
              }`}
            >
              {preset.isLocal
                ? isMobileFormFactor
                  ? i18nStore.m.ai.settings.presetSelfHostedBadge
                  : i18nStore.m.ai.settings.presetLocalBadge
                : i18nStore.m.ai.settings.presetCloudBadge}
            </span>
          </button>
        {/each}
      </div>
    </div>

    <div class="space-y-1.5">
      <p class="text-[11px] font-medium text-studio-muted">{m.protocolLabel}</p>
      <LiquidGlassSegment
        items={PROTOCOL_ITEMS}
        value={form.providerKind}
        role="radiogroup"
        ariaLabel={m.protocolLabel}
        slotName="ai-provider-protocol"
        accent="cyan"
        layout="wrap"
        draggable={false}
        trackClass="w-full gap-1 p-1"
        itemClass="flex items-center justify-center whitespace-nowrap px-2.5 py-1.5 text-[11px] font-medium"
        onChange={(next) => form.setProviderKind(next)}
      >
        {#snippet item({ item: entry, active })}
          <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
            {protocolLabel(entry.id)}
          </span>
        {/snippet}
      </LiquidGlassSegment>
      <p class="text-[10.5px] leading-snug text-studio-subtle">{m.protocolHint}</p>
    </div>

    <div class="grid gap-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface p-3 sm:grid-cols-2">
      <label class="space-y-1">
        <span class="block text-[11px] font-medium text-studio-muted">{m.nameLabel}</span>
        <input
          type="text"
          maxlength="64"
          bind:value={form.name}
          placeholder={m.namePlaceholder}
          class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <label class="space-y-1">
        <span class="block text-[11px] font-medium text-studio-muted">{m.timeoutLabel}</span>
        <input
          type="number"
          min="2000"
          max="120000"
          step="1000"
          bind:value={form.timeoutMs}
          class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <label class="space-y-1 sm:col-span-2">
        <span class="block text-[11px] font-medium text-studio-muted">{m.baseUrlLabel}</span>
        <input
          type="url"
          bind:value={form.baseUrl}
          placeholder={m.baseUrlPlaceholder}
          class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
        {#if form.providerKind === 'google_gemini'}
          <span class="block text-[10px] text-accent-cyan">{m.baseUrlGeminiHint}</span>
        {/if}
        {#if isNonLocalPlainHttp}
          <span class="block text-[10px] text-accent-amber">{m.plainHttpNotice}</span>
        {/if}
      </label>

      <div class="space-y-1 sm:col-span-2">
        <div class="flex items-center justify-between gap-2">
          <label for="ai-editor-api-key" class="text-[11px] font-medium text-studio-muted">
            {m.apiKeyLabel}
          </label>
          {#if editingProfile?.hasApiKey}
            <label class="inline-flex cursor-pointer items-center gap-1.5 text-[11px] text-accent-rose">
              <input type="checkbox" bind:checked={form.clearApiKey} class="accent-accent-rose" />
              <span>{m.clearApiKeyLabel}</span>
            </label>
          {/if}
        </div>
        <input
          id="ai-editor-api-key"
          type="password"
          autocomplete="off"
          disabled={form.clearApiKey}
          bind:value={form.apiKeyDraft}
          placeholder={editingProfile?.hasApiKey && editingProfile.apiKeyMask
            ? m.apiKeySavedPlaceholder(editingProfile.apiKeyMask)
            : m.apiKeyPlaceholder}
          class="studio-disabled-surface w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
      </div>
    </div>

    <div class="space-y-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <p class="text-xs font-semibold text-studio-ink">{m.modelsSectionTitle}</p>
        <button
          type="button"
          disabled={store.fetchingModels || store.saving}
          onclick={() => void form.fetchModels()}
          class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/45 bg-accent-cyan/10 px-3 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/18"
        >
          <CloudDownload class="h-3.5 w-3.5" />
          {store.fetchingModels ? m.fetchingModelsButton : m.fetchModelsButton}
        </button>
      </div>

      <label class="block space-y-1">
        <span class="block text-[11px] font-medium text-studio-muted">{m.activeModelLabel}</span>
        <input
          type="text"
          bind:value={form.model}
          placeholder={m.activeModelPlaceholder}
          class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:font-sans placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <div class="flex gap-2">
        <input
          type="text"
          bind:value={form.customModelInput}
          placeholder={m.customModelInputPlaceholder}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              form.addCustomModel();
            }
          }}
          class="min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:font-sans placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
        <button
          type="button"
          onclick={() => form.addCustomModel()}
          class="studio-btn-glass studio-focus-ring inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-elevated px-3 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
        >
          <Plus class="h-3.5 w-3.5 text-accent-cyan" />
          {m.addCustomModelButton}
        </button>
      </div>

      <div class="space-y-1.5">
        <p class="text-[11px] text-studio-muted">
          {m.mountedModelsLabel(String(form.availableModels.length))}
        </p>
        {#if form.availableModels.length === 0}
          <p class="text-[11px] text-studio-subtle">{m.emptyMountedModels}</p>
        {:else}
          <div class="flex flex-wrap gap-1.5">
            {#each form.availableModels as itemModel (itemModel)}
              <div
                class={`inline-flex items-center gap-1 rounded-full border pl-2.5 pr-1 py-0.5 text-[11px] ${
                  form.model === itemModel
                    ? 'border-accent-cyan/70 bg-accent-cyan/15 text-studio-ink'
                    : 'border-studio-border-soft bg-studio-elevated text-studio-muted'
                }`}
              >
                <button
                  type="button"
                  onclick={() => form.selectMountedModel(itemModel)}
                  class="studio-focus-ring rounded-full font-mono text-[11px]"
                >
                  {itemModel}
                </button>
                <button
                  type="button"
                  aria-label={m.removeModelAria(itemModel)}
                  onclick={() => form.removeMountedModel(itemModel)}
                  class="studio-focus-ring rounded-full p-0.5 text-studio-subtle transition-colors hover:bg-studio-surface hover:text-accent-rose"
                >
                  <X class="h-3 w-3" />
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>

      {#if form.discoveryOpen}
        <div class="space-y-2 rounded-[var(--studio-radius-inner)] border border-accent-cyan/35 bg-studio-bg/75 p-2.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="text-[11px] font-semibold text-accent-cyan">
              {m.discoveryPanelTitle(String(form.discoveredModels.length))}
            </span>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                onclick={() => form.selectAllFiltered()}
                class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-surface px-2.5 py-0.5 text-[10px] font-medium text-studio-muted hover:text-studio-ink"
              >
                {m.discoverySelectFiltered}
              </button>
              {#if form.selectedDiscoveredIds.length > 0}
                <button
                  type="button"
                  onclick={() => form.clearDiscoveredSelection()}
                  class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-surface px-2.5 py-0.5 text-[10px] font-medium text-studio-muted hover:text-studio-ink"
                >
                  {m.discoveryClearSelection}
                </button>
              {/if}
            </div>
          </div>

          <div class="relative">
            <Search
              class="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-studio-muted"
            />
            <input
              type="text"
              bind:value={form.discoverySearch}
              placeholder={m.discoverySearchPlaceholder}
              class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated py-1.5 pr-2.5 pl-8 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
            />
          </div>

          <div class="max-h-36 space-y-1 overflow-x-hidden overflow-y-auto pr-1">
            {#if form.filteredDiscovered.length === 0}
              <p class="py-2 text-center text-[11px] text-studio-muted">
                {m.discoveryEmptyFiltered}
              </p>
            {:else}
              {#each form.filteredDiscovered as entry (entry.id)}
                <button
                  type="button"
                  onclick={() => form.toggleDiscoveredSelection(entry.id)}
                  class={`flex w-full items-center justify-between gap-2 rounded-[var(--studio-radius-control)] border px-2.5 py-1.5 text-left text-xs transition-colors ${
                    form.selectedDiscoveredIds.includes(entry.id)
                      ? 'border-accent-cyan/70 bg-accent-cyan/12 text-studio-ink'
                      : 'border-[var(--studio-card-border-soft)] bg-studio-surface text-studio-muted hover:border-[var(--studio-card-border)] hover:text-studio-ink'
                  }`}
                >
                  <span class="flex min-w-0 items-center gap-2">
                    <span
                      class={`flex h-4 w-4 shrink-0 items-center justify-center rounded-full border ${
                        form.selectedDiscoveredIds.includes(entry.id)
                          ? 'border-accent-cyan bg-accent-cyan text-studio-on-accent'
                          : 'border-[var(--studio-card-border)] bg-studio-elevated'
                      }`}
                    >
                      {#if form.selectedDiscoveredIds.includes(entry.id)}
                        <Check class="h-3 w-3" />
                      {/if}
                    </span>
                    <span class="truncate font-mono text-[11px]">{entry.id}</span>
                  </span>
                  <span class="shrink-0 text-[10px] text-studio-subtle">
                    {#if form.availableModels.includes(entry.id)}
                      {m.discoveryAlreadyAdded}
                    {:else if entry.displayName}
                      {entry.displayName}
                    {/if}
                  </span>
                </button>
              {/each}
            {/if}
          </div>

          <div class="flex justify-end">
            <button
              type="button"
              disabled={form.selectedDiscoveredIds.length === 0}
              onclick={() => form.importSelectedDiscovered()}
              class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1 rounded-full bg-accent-cyan px-3.5 py-1.5 text-[11px] font-semibold text-studio-on-accent"
            >
              <Sparkles class="h-3 w-3" />
              {m.discoveryImportButton(String(form.selectedDiscoveredIds.length))}
            </button>
          </div>
        </div>
      {/if}
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/60 px-3 py-2">
      <span class="text-[11px] text-studio-muted">{m.testDraftNote}</span>
      <button
        type="button"
        disabled={store.testing || store.saving}
        onclick={() => void form.testDraft()}
        class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/60"
      >
        <PlugZap class="h-3.5 w-3.5 text-accent-cyan" />
        {store.testing ? m.testingDraftButton : m.testDraftButton}
      </button>
    </div>

    {#if form.draftTestResult}
      {#if form.draftTestResult.ok}
        <StatusBanner variant="info" compact title={i18nStore.m.ai.settings.testSuccessTitle}>
          {#snippet icon()}
            <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
          {/snippet}
          {i18nStore.m.ai.settings.testSuccessDetail(
            i18nStore.formatNumber(form.draftTestResult.latencyMs),
            form.draftTestResult.modelEcho ?? form.model,
          )}
        </StatusBanner>
      {:else}
        <StatusBanner variant="danger" compact title={i18nStore.m.ai.settings.testFailedTitle}>
          {#snippet icon()}
            <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
          {/snippet}
          {form.draftTestResult.message}
        </StatusBanner>
      {/if}
    {/if}

    {#if validationError || storeErrorText}
      <StatusBanner variant="danger" compact>
        {#snippet icon()}
          <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
        {/snippet}
        {validationError ?? storeErrorText}
      </StatusBanner>
    {/if}
  </div>

  {#snippet footer()}
    <button
      type="button"
      disabled={store.saving}
      onclick={() => onOpenChange(false)}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.cancelButton}
    </button>
    <button
      type="button"
      disabled={store.saving}
      onclick={() => void form.submit(false)}
      class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-elevated px-4 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
    >
      {store.saving ? m.savingButton : m.saveButton}
    </button>
    <button
      type="button"
      disabled={store.saving}
      onclick={() => void form.submit(true)}
      class="studio-btn-primary studio-focus-ring studio-disabled-accent rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
    >
      {store.saving ? m.savingButton : m.saveAndActivateButton}
    </button>
  {/snippet}
</AppModal>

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
import { formatCommandError, i18nStore } from '../../lib/i18n';
import type { AiStore } from '../../lib/stores/ai.svelte';
import type {
  AiConnectionTestResultDto,
  AiDiscoveredModelDto,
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

let profileId = $state<string | null>(null);
let name = $state('');
let providerKind = $state<AiRemoteProviderKind>('openai_responses');
let baseUrl = $state('');
let model = $state('');
let availableModels = $state<string[]>([]);
let customModelInput = $state('');
let timeoutMs = $state(15_000);
let apiKeyDraft = $state('');
let clearApiKey = $state(false);
let validationError = $state<string | null>(null);
let draftTestResult = $state<AiConnectionTestResultDto | null>(null);

// 远端模型发现与多选批量导入状态
let discoveredModels = $state<AiDiscoveredModelDto[]>([]);
let discoveryOpen = $state(false);
let discoverySearch = $state('');
let selectedDiscoveredIds = $state<string[]>([]);
let initSignature = '';

let m = $derived(i18nStore.m.ai.editor);
let presetsCopy = $derived(i18nStore.m.ai.settings.presets);
let protocolsCopy = $derived(i18nStore.m.ai.protocols);

const PROTOCOL_ITEMS: ReadonlyArray<LiquidGlassSegmentItem<AiRemoteProviderKind>> = [
  { id: 'openai_responses' },
  { id: 'openai_chat_completions' },
  { id: 'anthropic_messages' },
  { id: 'google_gemini' },
];

function protocolLabel(kind: AiRemoteProviderKind): string {
  return protocolsCopy[kind];
}

function presetLabel(preset: AiProviderPresetDto): string {
  const key = preset.id as keyof typeof presetsCopy;
  return key in presetsCopy ? presetsCopy[key] : preset.label;
}

function resetDraftFromProps(): void {
  validationError = null;
  draftTestResult = null;
  discoveredModels = [];
  discoveryOpen = false;
  discoverySearch = '';
  selectedDiscoveredIds = [];
  customModelInput = '';
  apiKeyDraft = '';
  clearApiKey = false;

  if (editingProfile) {
    profileId = editingProfile.id;
    name = editingProfile.name;
    providerKind =
      editingProfile.providerKind === 'offline_rule'
        ? 'openai_chat_completions'
        : editingProfile.providerKind;
    baseUrl = editingProfile.baseUrl;
    model = editingProfile.model;
    availableModels = [...editingProfile.availableModels];
    timeoutMs = editingProfile.timeoutMs;
    return;
  }

  const preset =
    initialPreset ??
    store.status.providerPresets.find((p) => p.id === 'openai_responses') ??
    store.status.providerPresets[0];
  profileId = null;
  if (preset) {
    applyTemplate(preset);
  } else {
    name = '';
    providerKind = 'openai_responses';
    baseUrl = 'https://api.openai.com/v1';
    model = 'gpt-5-mini';
    availableModels = ['gpt-5-mini'];
    timeoutMs = 15_000;
  }
}

$effect(() => {
  if (!open) {
    initSignature = '';
    return;
  }
  const sig = `${editingProfile?.id ?? 'new'}|${initialPreset?.id ?? ''}`;
  if (sig !== initSignature) {
    initSignature = sig;
    resetDraftFromProps();
  }
});

function applyTemplate(preset: AiProviderPresetDto): void {
  validationError = null;
  draftTestResult = null;
  providerKind =
    preset.providerKind === 'offline_rule' ? 'openai_chat_completions' : preset.providerKind;
  baseUrl = preset.defaultBaseUrl;
  model = preset.defaultModel;
  availableModels = preset.defaultModel ? [preset.defaultModel] : [];
  if (!profileId) {
    name = presetLabel(preset);
  }
}

function addCustomModel(): void {
  const trimmed = customModelInput.trim();
  if (!trimmed) return;
  if (!availableModels.includes(trimmed)) {
    availableModels = [...availableModels, trimmed];
  }
  if (!model.trim()) {
    model = trimmed;
  }
  customModelInput = '';
  validationError = null;
}

function selectMountedModel(target: string): void {
  model = target;
  if (!availableModels.includes(target)) {
    availableModels = [target, ...availableModels];
  }
  validationError = null;
}

function removeMountedModel(target: string): void {
  const next = availableModels.filter((item) => item !== target);
  availableModels = next;
  if (model === target) {
    model = next[0] ?? '';
  }
}

let filteredDiscovered = $derived.by(() => {
  const q = discoverySearch.trim().toLowerCase();
  if (!q) return discoveredModels;
  return discoveredModels.filter(
    (entry) =>
      entry.id.toLowerCase().includes(q) ||
      (entry.displayName?.toLowerCase().includes(q) ?? false) ||
      (entry.ownedBy?.toLowerCase().includes(q) ?? false),
  );
});

function toggleDiscoveredSelection(id: string): void {
  if (selectedDiscoveredIds.includes(id)) {
    selectedDiscoveredIds = selectedDiscoveredIds.filter((item) => item !== id);
  } else {
    selectedDiscoveredIds = [...selectedDiscoveredIds, id];
  }
}

function selectAllFiltered(): void {
  const merged = new Set(selectedDiscoveredIds);
  for (const item of filteredDiscovered) {
    merged.add(item.id);
  }
  selectedDiscoveredIds = [...merged];
}

function importSelectedDiscovered(): void {
  if (selectedDiscoveredIds.length === 0) return;
  const merged = [...availableModels];
  for (const id of selectedDiscoveredIds) {
    if (!merged.includes(id)) {
      merged.push(id);
    }
  }
  availableModels = merged;
  if (!model.trim() && merged.length > 0) {
    model = merged[0];
  }
  selectedDiscoveredIds = [];
  discoveryOpen = false;
  validationError = null;
}

async function handleFetchModels(): Promise<void> {
  validationError = null;
  const trimmedUrl = baseUrl.trim();
  if (!trimmedUrl.startsWith('http://') && !trimmedUrl.startsWith('https://')) {
    validationError = m.validationUrlRequired;
    return;
  }
  const result = await store.fetchProviderModels({
    profileId,
    providerKind,
    baseUrl: trimmedUrl,
    timeoutMs: Number.isFinite(timeoutMs) ? Math.round(timeoutMs) : 15_000,
    apiKey: apiKeyDraft.trim() || null,
  });
  if (result) {
    discoveredModels = result.models;
    discoveryOpen = true;
    discoverySearch = '';
    selectedDiscoveredIds = [];
  }
}

async function handleTestDraft(): Promise<void> {
  validationError = null;
  draftTestResult = null;
  const trimmedUrl = baseUrl.trim();
  const trimmedModel = model.trim() || availableModels[0] || '';
  if (!trimmedUrl.startsWith('http://') && !trimmedUrl.startsWith('https://')) {
    validationError = m.validationUrlRequired;
    return;
  }
  if (!trimmedModel) {
    validationError = m.validationModelRequired;
    return;
  }
  const res = await store.testConnection({
    draft: {
      providerKind,
      baseUrl: trimmedUrl,
      model: trimmedModel,
      timeoutMs: Number.isFinite(timeoutMs) ? Math.round(timeoutMs) : 15_000,
      apiKey: clearApiKey ? null : apiKeyDraft.trim() || null,
      inheritKeyFromProfileId: clearApiKey ? null : profileId,
    },
  });
  if (res) {
    draftTestResult = res;
  } else if (store.lastConnectionTest) {
    draftTestResult = store.lastConnectionTest;
  }
}

async function handleSubmit(setActive: boolean): Promise<void> {
  validationError = null;
  const trimmedName = name.trim();
  const trimmedUrl = baseUrl.trim();
  const activeModel = model.trim() || availableModels[0] || '';
  if (!trimmedName) {
    validationError = m.validationNameRequired;
    return;
  }
  if (!trimmedUrl.startsWith('http://') && !trimmedUrl.startsWith('https://')) {
    validationError = m.validationUrlRequired;
    return;
  }
  if (!activeModel) {
    validationError = m.validationModelRequired;
    return;
  }

  const finalModels = Array.from(new Set([activeModel, ...availableModels].filter(Boolean)));
  const updated = await store.upsertProfile({
    id: profileId,
    name: trimmedName,
    providerKind,
    baseUrl: trimmedUrl,
    model: activeModel,
    availableModels: finalModels,
    timeoutMs: Number.isFinite(timeoutMs) ? Math.round(timeoutMs) : 15_000,
    apiKey: clearApiKey ? null : apiKeyDraft.trim() || null,
    clearApiKey,
    setActive,
  });
  if (updated) {
    onSaved?.();
    onOpenChange(false);
  }
}

let storeErrorText = $derived(
  store.lastError ? formatCommandError(store.lastError, i18nStore.m, i18nStore.locale) : null,
);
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
      class="flex h-8 w-8 items-center justify-center rounded-xl border border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan"
    >
      <Bot class="h-4 w-4" />
    </div>
  {/snippet}

  <div class="max-h-[66vh] space-y-3.5 overflow-y-auto pr-1">
    <div class="space-y-1.5">
      <p class="text-[11px] font-medium text-studio-muted">{m.templatesLabel}</p>
      <div class="flex flex-wrap gap-1.5">
        {#each store.status.providerPresets as preset (preset.id)}
          <button
            type="button"
            onclick={() => applyTemplate(preset)}
            class="studio-focus-ring inline-flex items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-surface px-2 py-1 text-[11px] font-medium text-studio-muted transition-colors hover:border-accent-cyan/60 hover:text-studio-ink"
          >
            <span>{presetLabel(preset)}</span>
            <span
              class={`rounded px-1 py-0.5 text-[9px] ${
                preset.isLocal
                  ? 'bg-accent-cyan/12 text-accent-cyan'
                  : 'bg-accent-amber/12 text-accent-amber'
              }`}
            >
              {preset.isLocal
                ? i18nStore.m.ai.settings.presetLocalBadge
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
        value={providerKind}
        ariaLabel={m.protocolLabel}
        accent="cyan"
        layout="wrap"
        draggable={false}
        onChange={(next) => {
          providerKind = next;
          draftTestResult = null;
        }}
      >
        {#snippet item({ item: entry, active })}
          <span
            class={`px-2 py-1 text-[11px] font-medium ${
              active ? 'text-studio-ink' : 'text-studio-muted'
            }`}
          >
            {protocolLabel(entry.id)}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>

    <div class="grid gap-3 rounded-xl border border-studio-border-soft bg-studio-surface p-3 sm:grid-cols-2">
      <label class="space-y-1">
        <span class="block text-[11px] font-medium text-studio-muted">{m.nameLabel}</span>
        <input
          type="text"
          maxlength="64"
          bind:value={name}
          placeholder={m.namePlaceholder}
          class="w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <label class="space-y-1">
        <span class="block text-[11px] font-medium text-studio-muted">{m.timeoutLabel}</span>
        <input
          type="number"
          min="2000"
          max="120000"
          step="1000"
          bind:value={timeoutMs}
          class="w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <label class="space-y-1 sm:col-span-2">
        <span class="block text-[11px] font-medium text-studio-muted">{m.baseUrlLabel}</span>
        <input
          type="url"
          bind:value={baseUrl}
          placeholder={m.baseUrlPlaceholder}
          class="w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
        {#if providerKind === 'google_gemini'}
          <span class="block text-[10px] text-accent-cyan">{m.baseUrlGeminiHint}</span>
        {/if}
      </label>

      <div class="space-y-1 sm:col-span-2">
        <div class="flex items-center justify-between gap-2">
          <label for="ai-editor-api-key" class="text-[11px] font-medium text-studio-muted">
            {m.apiKeyLabel}
          </label>
          {#if editingProfile?.hasApiKey}
            <label class="inline-flex cursor-pointer items-center gap-1.5 text-[11px] text-accent-rose">
              <input type="checkbox" bind:checked={clearApiKey} class="accent-accent-rose" />
              <span>{m.clearApiKeyLabel}</span>
            </label>
          {/if}
        </div>
        <input
          id="ai-editor-api-key"
          type="password"
          autocomplete="off"
          disabled={clearApiKey}
          bind:value={apiKeyDraft}
          placeholder={editingProfile?.hasApiKey && editingProfile.apiKeyMask
            ? m.apiKeySavedPlaceholder(editingProfile.apiKeyMask)
            : m.apiKeyPlaceholder}
          class="studio-disabled-surface w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
      </div>
    </div>

    <div class="space-y-2.5 rounded-xl border border-studio-border-soft bg-studio-surface p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <p class="text-xs font-semibold text-studio-ink">{m.modelsSectionTitle}</p>
        <button
          type="button"
          disabled={store.fetchingModels || store.saving}
          onclick={() => void handleFetchModels()}
          class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-lg border border-accent-cyan/45 bg-accent-cyan/10 px-2.5 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/18"
        >
          <CloudDownload class="h-3.5 w-3.5" />
          {store.fetchingModels ? m.fetchingModelsButton : m.fetchModelsButton}
        </button>
      </div>

      <label class="block space-y-1">
        <span class="block text-[11px] font-medium text-studio-muted">{m.activeModelLabel}</span>
        <input
          type="text"
          bind:value={model}
          placeholder={m.activeModelPlaceholder}
          class="w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:font-sans placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <div class="flex gap-2">
        <input
          type="text"
          bind:value={customModelInput}
          placeholder={m.customModelInputPlaceholder}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              addCustomModel();
            }
          }}
          class="min-w-0 flex-1 rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:font-sans placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
        <button
          type="button"
          onclick={addCustomModel}
          class="studio-btn-glass studio-focus-ring inline-flex shrink-0 items-center gap-1 rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
        >
          <Plus class="h-3.5 w-3.5 text-accent-cyan" />
          {m.addCustomModelButton}
        </button>
      </div>

      <div class="space-y-1.5">
        <p class="text-[11px] text-studio-muted">
          {m.mountedModelsLabel(String(availableModels.length))}
        </p>
        {#if availableModels.length === 0}
          <p class="text-[11px] text-studio-subtle">{m.emptyMountedModels}</p>
        {:else}
          <div class="flex flex-wrap gap-1.5">
            {#each availableModels as itemModel (itemModel)}
              <div
                class={`inline-flex items-center gap-1 rounded-full border pl-2.5 pr-1 py-0.5 text-[11px] ${
                  model === itemModel
                    ? 'border-accent-cyan/70 bg-accent-cyan/15 text-studio-ink'
                    : 'border-studio-border-soft bg-studio-elevated text-studio-muted'
                }`}
              >
                <button
                  type="button"
                  onclick={() => selectMountedModel(itemModel)}
                  class="studio-focus-ring rounded-full font-mono text-[11px]"
                >
                  {itemModel}
                </button>
                <button
                  type="button"
                  aria-label={m.removeModelAria(itemModel)}
                  onclick={() => removeMountedModel(itemModel)}
                  class="studio-focus-ring rounded-full p-0.5 text-studio-subtle transition-colors hover:bg-studio-surface hover:text-accent-rose"
                >
                  <X class="h-3 w-3" />
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>

      {#if discoveryOpen}
        <div class="space-y-2 rounded-xl border border-accent-cyan/35 bg-studio-bg/75 p-2.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="text-[11px] font-semibold text-accent-cyan">
              {m.discoveryPanelTitle(String(discoveredModels.length))}
            </span>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                onclick={selectAllFiltered}
                class="rounded-md border border-studio-border-soft bg-studio-surface px-2 py-0.5 text-[10px] font-medium text-studio-muted hover:text-studio-ink"
              >
                {m.discoverySelectFiltered}
              </button>
              {#if selectedDiscoveredIds.length > 0}
                <button
                  type="button"
                  onclick={() => {
                    selectedDiscoveredIds = [];
                  }}
                  class="rounded-md border border-studio-border-soft bg-studio-surface px-2 py-0.5 text-[10px] font-medium text-studio-muted hover:text-studio-ink"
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
              bind:value={discoverySearch}
              placeholder={m.discoverySearchPlaceholder}
              class="w-full rounded-lg border border-studio-border bg-studio-elevated py-1.5 pr-2.5 pl-8 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
            />
          </div>

          <div class="max-h-36 space-y-1 overflow-y-auto pr-1">
            {#if filteredDiscovered.length === 0}
              <p class="py-2 text-center text-[11px] text-studio-muted">
                {m.discoveryEmptyFiltered}
              </p>
            {:else}
              {#each filteredDiscovered as entry (entry.id)}
                <button
                  type="button"
                  onclick={() => toggleDiscoveredSelection(entry.id)}
                  class={`flex w-full items-center justify-between gap-2 rounded-lg border px-2.5 py-1.5 text-left text-xs transition-colors ${
                    selectedDiscoveredIds.includes(entry.id)
                      ? 'border-accent-cyan/70 bg-accent-cyan/12 text-studio-ink'
                      : 'border-studio-border-soft bg-studio-surface text-studio-muted hover:border-studio-border hover:text-studio-ink'
                  }`}
                >
                  <span class="flex min-w-0 items-center gap-2">
                    <span
                      class={`flex h-4 w-4 shrink-0 items-center justify-center rounded border ${
                        selectedDiscoveredIds.includes(entry.id)
                          ? 'border-accent-cyan bg-accent-cyan text-studio-on-accent'
                          : 'border-studio-border bg-studio-elevated'
                      }`}
                    >
                      {#if selectedDiscoveredIds.includes(entry.id)}
                        <Check class="h-3 w-3" />
                      {/if}
                    </span>
                    <span class="truncate font-mono text-[11px]">{entry.id}</span>
                  </span>
                  <span class="shrink-0 text-[10px] text-studio-subtle">
                    {#if availableModels.includes(entry.id)}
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
              disabled={selectedDiscoveredIds.length === 0}
              onclick={importSelectedDiscovered}
              class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1 rounded-lg bg-accent-cyan px-3 py-1.5 text-[11px] font-semibold text-studio-on-accent"
            >
              <Sparkles class="h-3 w-3" />
              {m.discoveryImportButton(String(selectedDiscoveredIds.length))}
            </button>
          </div>
        </div>
      {/if}
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-bg/60 px-3 py-2">
      <span class="text-[11px] text-studio-muted">{m.testDraftNote}</span>
      <button
        type="button"
        disabled={store.testing || store.saving}
        onclick={() => void handleTestDraft()}
        class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/60"
      >
        <PlugZap class="h-3.5 w-3.5 text-accent-cyan" />
        {store.testing ? m.testingDraftButton : m.testDraftButton}
      </button>
    </div>

    {#if draftTestResult}
      {#if draftTestResult.ok}
        <StatusBanner variant="info" compact title={i18nStore.m.ai.settings.testSuccessTitle}>
          {#snippet icon()}
            <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
          {/snippet}
          {i18nStore.m.ai.settings.testSuccessDetail(
            i18nStore.formatNumber(draftTestResult.latencyMs),
            draftTestResult.modelEcho ?? model,
          )}
        </StatusBanner>
      {:else}
        <StatusBanner variant="danger" compact title={i18nStore.m.ai.settings.testFailedTitle}>
          {#snippet icon()}
            <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
          {/snippet}
          {draftTestResult.message}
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
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.cancelButton}
    </button>
    <button
      type="button"
      disabled={store.saving}
      onclick={() => void handleSubmit(false)}
      class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-xl border border-studio-border bg-studio-elevated px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
    >
      {store.saving ? m.savingButton : m.saveButton}
    </button>
    <button
      type="button"
      disabled={store.saving}
      onclick={() => void handleSubmit(true)}
      class="studio-btn-primary studio-focus-ring studio-disabled-accent rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent"
    >
      {store.saving ? m.savingButton : m.saveAndActivateButton}
    </button>
  {/snippet}
</AppModal>

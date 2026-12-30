<script lang="ts">
import {
  AlertTriangle,
  Bot,
  CheckCircle2,
  KeyRound,
  PlugZap,
  ShieldCheck,
  Trash2,
} from '@lucide/svelte';
import { formatCommandError, i18nStore } from '../lib/i18n';
import { type AiStore, aiStore } from '../lib/stores/ai.svelte';
import type { AiProviderKind, AiProviderPresetDto, AiStatusDto } from '../lib/types';
import StudioSwitch from './StudioSwitch.svelte';
import SectionCard from './ui/SectionCard.svelte';
import SettingRow from './ui/SettingRow.svelte';
import StatusBanner from './ui/StatusBanner.svelte';

interface Props {
  store?: AiStore;
  onStatusChange?: (status: AiStatusDto) => void;
}

let { store = aiStore, onStatusChange }: Props = $props();

let enabled = $state(false);
let providerKind = $state<AiProviderKind>('offline_rule');
let baseUrl = $state('');
let model = $state('mm3a-rule-v1');
let timeoutMs = $state(15_000);
let enableMascotChat = $state(true);
let enablePeqAssistant = $state(true);
let enableDiagnostics = $state(true);
let apiKeyDraft = $state('');
let savedNotice = $state(false);
let syncedKey = $state('');

let m = $derived(i18nStore.m.ai.settings);
let isRemoteProvider = $derived(providerKind !== 'offline_rule');

$effect(() => {
  const s = store.status;
  const sig = `${s.enabled}|${s.providerKind}|${s.baseUrl}|${s.model}|${s.timeoutMs}|${s.enableMascotChat}|${s.enablePeqAssistant}|${s.enableDiagnostics}|${s.hasApiKey}|${s.apiKeyMask ?? ''}`;
  if (sig !== syncedKey) {
    syncedKey = sig;
    enabled = s.enabled;
    providerKind = s.providerKind;
    baseUrl = s.baseUrl;
    model = s.model;
    timeoutMs = s.timeoutMs;
    enableMascotChat = s.enableMascotChat;
    enablePeqAssistant = s.enablePeqAssistant;
    enableDiagnostics = s.enableDiagnostics;
  }
});

function presetLabel(preset: AiProviderPresetDto): string {
  const key = preset.id as keyof typeof m.presets;
  return key in m.presets ? m.presets[key] : preset.label;
}

function isPresetActive(preset: AiProviderPresetDto): boolean {
  if (preset.providerKind !== providerKind) return false;
  if (preset.id === 'offline_rule') return providerKind === 'offline_rule';
  if (preset.id === 'custom_openai') {
    const knownUrls = store.status.providerPresets
      .filter((p) => p.id !== 'custom_openai' && p.defaultBaseUrl)
      .map((p) => p.defaultBaseUrl);
    return !knownUrls.includes(baseUrl.trim());
  }
  return baseUrl.trim() === preset.defaultBaseUrl;
}

function applyPreset(preset: AiProviderPresetDto): void {
  savedNotice = false;
  providerKind = preset.providerKind;
  if (preset.id === 'offline_rule') {
    enabled = false;
    baseUrl = '';
    model = preset.defaultModel;
  } else {
    enabled = true;
    if (preset.defaultBaseUrl) {
      baseUrl = preset.defaultBaseUrl;
    }
    if (preset.defaultModel) {
      model = preset.defaultModel;
    }
  }
}

async function handleSave(clearApiKey = false): Promise<void> {
  savedNotice = false;
  const ok = await store.saveConfig({
    enabled,
    providerKind,
    baseUrl: baseUrl.trim(),
    model: model.trim(),
    timeoutMs: Number.isFinite(timeoutMs) ? Math.round(timeoutMs) : 15_000,
    enableMascotChat,
    enablePeqAssistant,
    enableDiagnostics,
    apiKey: clearApiKey ? null : apiKeyDraft.trim() || null,
    clearApiKey,
  });
  if (ok) {
    apiKeyDraft = '';
    savedNotice = true;
    onStatusChange?.(store.status);
  }
}

async function handleTestConnection(): Promise<void> {
  savedNotice = false;
  const saved = await store.saveConfig({
    enabled,
    providerKind,
    baseUrl: baseUrl.trim(),
    model: model.trim(),
    timeoutMs: Number.isFinite(timeoutMs) ? Math.round(timeoutMs) : 15_000,
    enableMascotChat,
    enablePeqAssistant,
    enableDiagnostics,
    apiKey: apiKeyDraft.trim() || null,
    clearApiKey: false,
  });
  if (!saved) return;
  apiKeyDraft = '';
  onStatusChange?.(store.status);
  await store.testConnection();
}

let errorMessage = $derived(
  store.lastError ? formatCommandError(store.lastError, i18nStore.m, i18nStore.locale) : null,
);
</script>

<SectionCard title={m.title} subtitle={m.subtitle} headingLevel="h3">
  {#snippet icon()}
    <div
      class="flex h-8 w-8 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/12 text-accent-cyan"
    >
      <Bot class="h-4 w-4" />
    </div>
  {/snippet}

  {#snippet headerRight()}
    <span
      class="inline-flex items-center gap-1.5 rounded-full border border-studio-border-soft bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-muted"
    >
      <KeyRound class="h-3 w-3 text-accent-cyan" />
      {#if store.status.hasApiKey && store.status.apiKeyMask}
        {m.apiKeySavedBadge(store.status.apiKeyMask)}
      {:else}
        {m.apiKeyNotSetBadge}
      {/if}
    </span>
  {/snippet}

  <SettingRow title={m.enabledLabel} description={m.enabledDesc} surface="card">
    {#snippet control()}
      <StudioSwitch
        checked={enabled}
        label={m.enabledLabel}
        onChange={(next) => {
          enabled = next;
          savedNotice = false;
          if (!next) {
            providerKind = 'offline_rule';
          } else if (providerKind === 'offline_rule') {
            const ollama = store.status.providerPresets.find((p) => p.id === 'ollama');
            if (ollama) {
              applyPreset(ollama);
            } else {
              providerKind = 'openai_compatible';
            }
          }
        }}
      />
    {/snippet}
  </SettingRow>

  <div class="space-y-2">
    <p class="text-[11px] font-medium text-studio-muted">{m.presetLabel}</p>
    <div class="flex flex-wrap gap-2">
      {#each store.status.providerPresets as preset (preset.id)}
        <button
          type="button"
          onclick={() => applyPreset(preset)}
          class={`inline-flex items-center gap-1.5 rounded-xl border px-2.5 py-1.5 text-xs font-medium transition-colors ${
            isPresetActive(preset)
              ? 'border-accent-cyan/70 bg-accent-cyan/15 text-studio-ink'
              : 'border-studio-border-soft bg-studio-surface text-studio-muted hover:border-studio-border hover:text-studio-ink'
          }`}
        >
          <span>{presetLabel(preset)}</span>
          <span
            class={`rounded-md px-1.5 py-0.5 text-[10px] ${
              preset.isLocal
                ? 'bg-accent-cyan/12 text-accent-cyan'
                : 'bg-accent-amber/12 text-accent-amber'
            }`}
          >
            {preset.isLocal ? m.presetLocalBadge : m.presetCloudBadge}
          </span>
        </button>
      {/each}
    </div>
  </div>

  {#if isRemoteProvider}
    <div class="grid gap-3 rounded-xl border border-studio-border-soft bg-studio-surface p-3.5 sm:grid-cols-2">
      <label class="space-y-1 sm:col-span-2">
        <span class="block text-[11px] font-medium text-studio-muted">{m.baseUrlLabel}</span>
        <input
          type="url"
          bind:value={baseUrl}
          placeholder={m.baseUrlPlaceholder}
          class="w-full rounded-lg border border-studio-border bg-studio-elevated px-3 py-2 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <label class="space-y-1">
        <span class="block text-[11px] font-medium text-studio-muted">{m.modelLabel}</span>
        <input
          type="text"
          bind:value={model}
          placeholder={m.modelPlaceholder}
          class="w-full rounded-lg border border-studio-border bg-studio-elevated px-3 py-2 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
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
          class="w-full rounded-lg border border-studio-border bg-studio-elevated px-3 py-2 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <div class="space-y-1 sm:col-span-2">
        <div class="flex items-center justify-between gap-2">
          <label for="ai-api-key-input" class="text-[11px] font-medium text-studio-muted">
            {m.apiKeyLabel}
          </label>
          {#if store.status.hasApiKey}
            <button
              type="button"
              disabled={store.saving}
              onclick={() => handleSave(true)}
              class="inline-flex items-center gap-1 rounded-lg border border-accent-rose/40 bg-accent-rose/10 px-2 py-0.5 text-[11px] font-medium text-accent-rose transition-colors hover:bg-accent-rose/20 disabled:opacity-50"
            >
              <Trash2 class="h-3 w-3" />
              {m.clearApiKeyButton}
            </button>
          {/if}
        </div>
        <input
          id="ai-api-key-input"
          type="password"
          autocomplete="off"
          bind:value={apiKeyDraft}
          placeholder={store.status.hasApiKey && store.status.apiKeyMask
            ? m.apiKeySavedPlaceholder(store.status.apiKeyMask)
            : m.apiKeyPlaceholder}
          class="w-full rounded-lg border border-studio-border bg-studio-elevated px-3 py-2 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
        />
      </div>
    </div>
  {/if}

  <div class="space-y-2">
    <p class="text-[11px] font-medium text-studio-muted">{m.capabilitiesHeading}</p>
    <div class="space-y-2">
      <SettingRow title={m.mascotChatTitle} description={m.mascotChatDesc} surface="subtle">
        {#snippet control()}
          <StudioSwitch
            checked={enableMascotChat}
            label={m.mascotChatTitle}
            onChange={(next) => {
              enableMascotChat = next;
              savedNotice = false;
            }}
          />
        {/snippet}
      </SettingRow>

      <SettingRow title={m.peqAssistantTitle} description={m.peqAssistantDesc} surface="subtle">
        {#snippet control()}
          <StudioSwitch
            checked={enablePeqAssistant}
            label={m.peqAssistantTitle}
            onChange={(next) => {
              enablePeqAssistant = next;
              savedNotice = false;
            }}
          />
        {/snippet}
      </SettingRow>

      <SettingRow title={m.diagnosticsTitle} description={m.diagnosticsDesc} surface="subtle">
        {#snippet control()}
          <StudioSwitch
            checked={enableDiagnostics}
            label={m.diagnosticsTitle}
            onChange={(next) => {
              enableDiagnostics = next;
              savedNotice = false;
            }}
          />
        {/snippet}
      </SettingRow>
    </div>
  </div>

  <div class="flex flex-wrap items-center gap-2 pt-1">
    <button
      type="button"
      disabled={store.saving || store.testing}
      onclick={() => handleSave(false)}
      class="inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-3.5 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90 disabled:opacity-50"
    >
      {store.saving ? m.savingButton : m.saveButton}
    </button>

    <button
      type="button"
      disabled={store.saving || store.testing}
      onclick={handleTestConnection}
      class="inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3.5 py-2 text-xs font-medium text-studio-ink transition-colors hover:border-accent-cyan/60 disabled:opacity-50"
    >
      <PlugZap class="h-3.5 w-3.5 text-accent-cyan" />
      {store.testing ? m.testingButton : m.testButton}
    </button>
  </div>

  {#if savedNotice}
    <StatusBanner variant="info" compact>
      {#snippet icon()}
        <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      {m.saveSuccessNotice}
    </StatusBanner>
  {/if}

  {#if store.lastConnectionTest}
    {#if store.lastConnectionTest.ok}
      <StatusBanner variant="info" compact title={m.testSuccessTitle}>
        {#snippet icon()}
          <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
        {/snippet}
        {m.testSuccessDetail(
          i18nStore.formatNumber(store.lastConnectionTest.latencyMs),
          store.lastConnectionTest.modelEcho ?? model,
        )}
      </StatusBanner>
    {:else}
      <StatusBanner variant="danger" compact title={m.testFailedTitle}>
        {#snippet icon()}
          <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
        {/snippet}
        {store.lastConnectionTest.message}
      </StatusBanner>
    {/if}
  {:else if errorMessage}
    <StatusBanner variant="danger" compact>
      {#snippet icon()}
        <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
      {/snippet}
      {errorMessage}
    </StatusBanner>
  {/if}

  <div
    class="flex items-start gap-2 rounded-xl border border-studio-border-soft bg-studio-bg/70 px-3 py-2 text-[11px] leading-relaxed text-studio-muted"
  >
    <ShieldCheck class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" />
    <p>{m.safetyNote}</p>
  </div>
</SectionCard>

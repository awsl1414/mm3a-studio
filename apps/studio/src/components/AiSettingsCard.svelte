<script lang="ts">
import {
  AlertTriangle,
  Bot,
  CheckCircle2,
  CloudDownload,
  Copy,
  Cpu,
  Download,
  KeyRound,
  Pencil,
  PlugZap,
  Plus,
  ShieldCheck,
  Sparkles,
  Trash2,
  Upload,
} from '@lucide/svelte';
import { formatCommandError, i18nStore } from '../lib/i18n';
import { type AiStore, aiStore } from '../lib/stores/ai.svelte';
import type {
  AiFeatureBindingsDto,
  AiModelProfileSummaryDto,
  AiProviderPresetDto,
  AiRemoteProviderKind,
  AiStatusDto,
} from '../lib/types';
import AiImportExportModal from './ai/AiImportExportModal.svelte';
import AiProfileEditorModal from './ai/AiProfileEditorModal.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import SectionCard from './ui/SectionCard.svelte';
import SettingRow from './ui/SettingRow.svelte';
import StatusBanner from './ui/StatusBanner.svelte';

interface Props {
  store?: AiStore;
  onStatusChange?: (status: AiStatusDto) => void;
}

let { store = aiStore, onStatusChange }: Props = $props();

let editorOpen = $state(false);
let editingProfile = $state<AiModelProfileSummaryDto | null>(null);
let editorPreset = $state<AiProviderPresetDto | null>(null);
let importExportOpen = $state(false);
let importExportMode = $state<'import' | 'export'>('export');
let confirmDeleteId = $state<string | null>(null);
let savedNotice = $state(false);

// 空配置态下的内联快捷草稿面板：点击模板即刻就地填写、测试连通并一键保存，不打断主页面流畅度
let quickDraftOpen = $state(false);
let quickDraftName = $state('');
let quickDraftKind = $state<AiRemoteProviderKind>('openai_chat_completions');
let quickDraftBaseUrl = $state('');
let quickDraftModel = $state('');
let quickDraftApiKey = $state('');
let quickDraftPreset = $state<AiProviderPresetDto | null>(null);

let m = $derived(i18nStore.m.ai.settings);
let editorCopy = $derived(i18nStore.m.ai.editor);
let protocols = $derived(i18nStore.m.ai.protocols);
let activeProfile = $derived(store.activeProfile);

function presetLabel(preset: AiProviderPresetDto): string {
  const key = preset.id as keyof typeof m.presets;
  return key in m.presets ? m.presets[key] : preset.label;
}

function openCreateModal(preset: AiProviderPresetDto | null = null): void {
  editingProfile = null;
  editorPreset = preset;
  savedNotice = false;
  editorOpen = true;
}

function openEditModal(profile: AiModelProfileSummaryDto): void {
  editingProfile = profile;
  editorPreset = null;
  savedNotice = false;
  editorOpen = true;
}

function openQuickDraft(preset: AiProviderPresetDto): void {
  savedNotice = false;
  quickDraftPreset = preset;
  quickDraftName = presetLabel(preset);
  quickDraftKind =
    preset.providerKind === 'offline_rule' ? 'openai_chat_completions' : preset.providerKind;
  quickDraftBaseUrl = preset.defaultBaseUrl;
  quickDraftModel = preset.defaultModel;
  quickDraftApiKey = '';
  quickDraftOpen = true;
}

function openImportExport(mode: 'import' | 'export'): void {
  importExportMode = mode;
  importExportOpen = true;
}

async function handleSwitchOffline(): Promise<void> {
  quickDraftOpen = false;
  savedNotice = false;
  const ok = await store.activateProfile(null, null);
  if (ok) {
    onStatusChange?.(store.status);
  }
}

async function handleMasterToggle(nextEnabled: boolean): Promise<void> {
  savedNotice = false;
  if (!nextEnabled) {
    await handleSwitchOffline();
    return;
  }
  const targetId = store.status.activeProfileId ?? store.status.profiles[0]?.id ?? null;
  if (!targetId) {
    openCreateModal(null);
    return;
  }
  const ok = await store.activateProfile(targetId, null);
  if (ok) {
    savedNotice = true;
    onStatusChange?.(store.status);
  }
}

async function handleQuickDraftTest(): Promise<void> {
  savedNotice = false;
  await store.testConnection({
    draft: {
      providerKind: quickDraftKind,
      baseUrl: quickDraftBaseUrl.trim(),
      model: quickDraftModel.trim(),
      timeoutMs: 15_000,
      apiKey: quickDraftApiKey.trim() || null,
    },
  });
}

async function handleQuickDraftSave(): Promise<void> {
  savedNotice = false;
  const activeModel = quickDraftModel.trim();
  const updated = await store.upsertProfile({
    name: quickDraftName.trim() || protocols[quickDraftKind],
    providerKind: quickDraftKind,
    baseUrl: quickDraftBaseUrl.trim(),
    model: activeModel,
    availableModels: activeModel ? [activeModel] : [],
    timeoutMs: 15_000,
    apiKey: quickDraftApiKey.trim() || null,
    clearApiKey: false,
    setActive: true,
  });
  if (updated) {
    quickDraftOpen = false;
    quickDraftApiKey = '';
    savedNotice = true;
    onStatusChange?.(store.status);
  }
}

async function handleCapabilityChange(patch: {
  enableMascotChat?: boolean;
  enablePeqAssistant?: boolean;
  enableDiagnostics?: boolean;
  featureBindings?: AiFeatureBindingsDto;
}): Promise<void> {
  savedNotice = false;
  const s = store.status;
  const ok = await store.saveConfig({
    enabled: s.enabled,
    activeProfileId: s.activeProfileId ?? null,
    featureBindings: patch.featureBindings ?? s.featureBindings,
    enableMascotChat: patch.enableMascotChat ?? s.enableMascotChat,
    enablePeqAssistant: patch.enablePeqAssistant ?? s.enablePeqAssistant,
    enableDiagnostics: patch.enableDiagnostics ?? s.enableDiagnostics,
  });
  if (ok) {
    savedNotice = true;
    onStatusChange?.(store.status);
  }
}

async function handleSceneBindingChange(
  field: keyof AiFeatureBindingsDto,
  rawValue: string,
): Promise<void> {
  const nextBindings: AiFeatureBindingsDto = {
    ...store.status.featureBindings,
    [field]: rawValue.trim() || null,
  };
  await handleCapabilityChange({ featureBindings: nextBindings });
}

async function handleActivate(profileId: string, model: string | null = null): Promise<void> {
  savedNotice = false;
  const ok = await store.activateProfile(profileId, model);
  if (ok) {
    savedNotice = true;
    onStatusChange?.(store.status);
  }
}

async function handleDuplicate(profileId: string): Promise<void> {
  savedNotice = false;
  const ok = await store.duplicateProfile(profileId);
  if (ok) {
    savedNotice = true;
    onStatusChange?.(store.status);
  }
}

async function handleDelete(profileId: string): Promise<void> {
  savedNotice = false;
  const ok = await store.deleteProfile(profileId);
  confirmDeleteId = null;
  if (ok) {
    savedNotice = true;
    onStatusChange?.(store.status);
  }
}

async function handleTestProfile(profileId: string): Promise<void> {
  savedNotice = false;
  await store.testConnection({ profileId });
  onStatusChange?.(store.status);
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
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        onclick={() => openImportExport('import')}
        class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-muted hover:border-studio-border hover:text-studio-ink"
      >
        <Upload class="h-3 w-3 text-accent-cyan" />
        {m.importJsonButton}
      </button>
      <button
        type="button"
        disabled={store.status.profiles.length === 0}
        onclick={() => openImportExport('export')}
        class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-muted hover:border-studio-border hover:text-studio-ink"
      >
        <Download class="h-3 w-3 text-accent-cyan" />
        {m.exportJsonButton}
      </button>
      <button
        type="button"
        onclick={() => openCreateModal(null)}
        class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1 rounded-lg bg-accent-amber px-2.5 py-1 text-[11px] font-semibold text-studio-on-accent"
      >
        <Plus class="h-3.5 w-3.5" />
        {m.addProfileButton}
      </button>
    </div>
  {/snippet}

  <!-- 顶部当前激活模型状态条 -->
  <div
    class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-studio-border bg-studio-surface p-3.5"
  >
    <div class="flex min-w-0 items-center gap-3">
      <div
        class={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border ${
          activeProfile
            ? 'border-accent-cyan/45 bg-accent-cyan/12 text-accent-cyan'
            : 'border-accent-amber/45 bg-accent-amber/12 text-accent-amber'
        }`}
      >
        {#if activeProfile}
          <Sparkles class="h-4 w-4" />
        {:else}
          <Cpu class="h-4 w-4" />
        {/if}
      </div>

      <div class="min-w-0 space-y-0.5">
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="text-[11px] font-medium text-studio-muted">{m.activeBarTitle}</span>
          <span
            class={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
              activeProfile
                ? 'border border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan'
                : 'border border-accent-amber/40 bg-accent-amber/12 text-accent-amber'
            }`}
          >
            {protocols[store.status.activeProviderKind]}
          </span>
          {#if activeProfile?.lastTestOk === true && activeProfile.lastLatencyMs != null}
            <span
              class="rounded-full border border-accent-emerald/40 bg-accent-emerald/12 px-2 py-0.5 font-mono text-[10px] text-accent-emerald"
            >
              {m.profileLatencyBadge(i18nStore.formatNumber(activeProfile.lastLatencyMs))}
            </span>
          {:else if activeProfile?.lastTestOk === false}
            <span
              class="rounded-full border border-accent-rose/40 bg-accent-rose/12 px-2 py-0.5 text-[10px] text-accent-rose"
            >
              {m.profileHealthFailed}
            </span>
          {/if}
        </div>
        {#if activeProfile}
          <p class="truncate text-xs font-semibold text-studio-ink">
            {activeProfile.name}
            <span class="ml-1.5 font-mono text-[11px] font-normal text-studio-muted">
              {activeProfile.model}
            </span>
          </p>
        {:else}
          <p class="text-xs font-semibold text-studio-ink">{m.activeOfflineTitle}</p>
          <p class="text-[11px] text-studio-muted">{m.activeOfflineDesc}</p>
        {/if}
      </div>
    </div>

    <div class="flex shrink-0 items-center gap-2.5">
      {#if store.isRemoteActive || quickDraftOpen}
        <button
          type="button"
          disabled={store.saving}
          onclick={() => void handleSwitchOffline()}
          class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-lg border border-studio-border-soft bg-studio-elevated px-2.5 py-1 text-[11px] font-medium text-studio-muted hover:border-accent-amber/60 hover:text-studio-ink"
        >
          {m.switchOfflineButton}
        </button>
      {/if}
      <span class="text-[11px] font-medium text-studio-muted">{m.enabledLabel}</span>
      <StudioSwitch
        checked={store.isRemoteActive}
        label={m.enabledLabel}
        disabled={store.saving}
        onChange={(next) => void handleMasterToggle(next)}
      />
    </div>
  </div>

  <!-- 多模型配置卡片库 -->
  <div class="space-y-2.5">
    <div class="flex items-center justify-between gap-2">
      <p class="text-xs font-semibold text-studio-ink">{m.profilesHeading}</p>
      <span class="text-[11px] text-studio-muted">
        {m.profileCountBadge(String(store.status.profiles.length))}
      </span>
    </div>

    {#if store.status.profiles.length === 0}
      <div
        class="space-y-3 rounded-xl border border-dashed border-studio-border bg-studio-bg/60 p-4"
      >
        <div class="space-y-1">
          <p class="text-xs font-semibold text-studio-ink">{m.emptyProfilesTitle}</p>
          <p class="text-[11px] leading-relaxed text-studio-muted">{m.emptyProfilesDesc}</p>
        </div>

        <div class="space-y-1.5">
          <p class="text-[11px] font-medium text-studio-muted">{m.quickStartLabel}</p>
          <div class="flex flex-wrap gap-1.5">
            {#each store.status.providerPresets as preset (preset.id)}
              <button
                type="button"
                onclick={() => openQuickDraft(preset)}
                class={`studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border px-2.5 py-1.5 text-xs font-medium ${
                  quickDraftOpen && quickDraftPreset?.id === preset.id
                    ? 'border-accent-cyan/70 bg-accent-cyan/15 text-studio-ink'
                    : 'border-studio-border-soft bg-studio-surface text-studio-ink hover:border-accent-cyan/60'
                }`}
              >
                <Plus class="h-3 w-3 text-accent-cyan" />
                <span>{presetLabel(preset)}</span>
                <span
                  class={`rounded px-1.5 py-0.5 text-[10px] ${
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

        {#if quickDraftOpen}
          <div class="space-y-3 rounded-xl border border-accent-cyan/40 bg-studio-surface p-3.5">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <span class="text-xs font-semibold text-studio-ink">{m.quickSetupTitle}</span>
                <span
                  class="rounded-md border border-accent-cyan/40 bg-accent-cyan/10 px-1.5 py-0.5 text-[10px] font-medium text-accent-cyan"
                >
                  {protocols[quickDraftKind]}
                </span>
              </div>
              <button
                type="button"
                onclick={() => openCreateModal(quickDraftPreset)}
                class="studio-focus-ring inline-flex items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-elevated px-2 py-1 text-[11px] font-medium text-accent-cyan hover:border-accent-cyan/60"
              >
                <CloudDownload class="h-3 w-3" />
                {m.quickSetupOpenAdvancedButton}
              </button>
            </div>

            <div class="grid gap-2.5 sm:grid-cols-2">
              <label class="space-y-1">
                <span class="block text-[11px] font-medium text-studio-muted">
                  {editorCopy.nameLabel}
                </span>
                <input
                  type="text"
                  maxlength="64"
                  bind:value={quickDraftName}
                  placeholder={editorCopy.namePlaceholder}
                  class="w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
                />
              </label>

              <label class="space-y-1">
                <span class="block text-[11px] font-medium text-studio-muted">
                  {editorCopy.activeModelLabel}
                </span>
                <input
                  type="text"
                  bind:value={quickDraftModel}
                  placeholder={editorCopy.activeModelPlaceholder}
                  class="w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:font-sans placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
                />
              </label>

              <label class="space-y-1 sm:col-span-2">
                <span class="block text-[11px] font-medium text-studio-muted">
                  {editorCopy.baseUrlLabel}
                </span>
                <input
                  type="url"
                  bind:value={quickDraftBaseUrl}
                  placeholder={editorCopy.baseUrlPlaceholder}
                  class="w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
                />
              </label>

              <label class="space-y-1 sm:col-span-2">
                <span class="block text-[11px] font-medium text-studio-muted">
                  {editorCopy.apiKeyLabel}
                </span>
                <input
                  type="password"
                  autocomplete="off"
                  bind:value={quickDraftApiKey}
                  placeholder={editorCopy.apiKeyPlaceholder}
                  class="w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
                />
              </label>
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <button
                type="button"
                disabled={store.saving || store.testing}
                onclick={() => void handleQuickDraftSave()}
                class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent"
              >
                {m.quickSetupSaveButton}
              </button>
              <button
                type="button"
                disabled={store.saving || store.testing}
                onclick={() => void handleQuickDraftTest()}
                class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-elevated px-3 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
              >
                <PlugZap class="h-3.5 w-3.5 text-accent-cyan" />
                {store.testing ? m.quickSetupTestingButton : m.quickSetupTestButton}
              </button>
              <button
                type="button"
                onclick={() => {
                  quickDraftOpen = false;
                }}
                class="studio-btn-secondary studio-focus-ring rounded-xl border border-studio-border-soft bg-studio-elevated px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
              >
                {m.quickSetupCancelButton}
              </button>
            </div>
          </div>
        {/if}
      </div>
    {:else}
      <div class="space-y-2.5">
        {#each store.status.profiles as profile (profile.id)}
          <div
            class={`space-y-2.5 rounded-xl border p-3.5 transition-colors ${
              store.isRemoteActive && store.status.activeProfileId === profile.id
                ? 'border-accent-cyan/65 bg-accent-cyan/8'
                : 'border-studio-border-soft bg-studio-surface'
            }`}
          >
            <div class="flex flex-wrap items-start justify-between gap-2">
              <div class="min-w-0 space-y-1">
                <div class="flex flex-wrap items-center gap-1.5">
                  <span class="truncate text-xs font-semibold text-studio-ink">{profile.name}</span>
                  <span
                    class="rounded-md border border-studio-border-soft bg-studio-elevated px-1.5 py-0.5 text-[10px] font-medium text-studio-muted"
                  >
                    {protocols[profile.providerKind]}
                  </span>
                  {#if store.isRemoteActive && store.status.activeProfileId === profile.id}
                    <span
                      class="rounded-full border border-accent-cyan/50 bg-accent-cyan/15 px-2 py-0.5 text-[10px] font-semibold text-accent-cyan"
                    >
                      {m.profileActiveBadge}
                    </span>
                  {/if}
                </div>
                <p class="truncate font-mono text-[11px] text-studio-muted">{profile.baseUrl}</p>
              </div>

              <div class="flex shrink-0 flex-wrap items-center gap-1.5">
                <span
                  class="inline-flex items-center gap-1 rounded-full border border-studio-border-soft bg-studio-elevated px-2 py-0.5 text-[10px] text-studio-muted"
                >
                  <KeyRound class="h-2.5 w-2.5 text-accent-cyan" />
                  {profile.hasApiKey && profile.apiKeyMask
                    ? m.apiKeySavedBadge(profile.apiKeyMask)
                    : m.apiKeyNotSetBadge}
                </span>

                {#if profile.lastTestOk === true}
                  <span
                    class="rounded-full border border-accent-emerald/40 bg-accent-emerald/12 px-2 py-0.5 font-mono text-[10px] text-accent-emerald"
                  >
                    {profile.lastLatencyMs != null
                      ? m.profileLatencyBadge(i18nStore.formatNumber(profile.lastLatencyMs))
                      : m.profileHealthOk}
                  </span>
                {:else if profile.lastTestOk === false}
                  <span
                    class="rounded-full border border-accent-rose/40 bg-accent-rose/12 px-2 py-0.5 text-[10px] text-accent-rose"
                  >
                    {m.profileHealthFailed}
                  </span>
                {:else}
                  <span
                    class="rounded-full border border-studio-border-soft bg-studio-elevated px-2 py-0.5 text-[10px] text-studio-subtle"
                  >
                    {m.profileHealthUntested}
                  </span>
                {/if}
              </div>
            </div>

            <!-- 卡片内联多模型秒切胶囊 -->
            {#if profile.availableModels.length > 0}
              <div class="space-y-1">
                {#if profile.availableModels.length > 1}
                  <p class="text-[10px] font-medium text-studio-muted">{m.profileModelsLabel}</p>
                {/if}
                <div class="flex flex-wrap gap-1.5">
                  {#each profile.availableModels as candidateModel (candidateModel)}
                    <button
                      type="button"
                      disabled={store.saving}
                      onclick={() => void handleActivate(profile.id, candidateModel)}
                      class={`studio-focus-ring studio-disabled-surface rounded-full border px-2.5 py-0.5 font-mono text-[11px] transition-colors ${
                        store.isRemoteActive &&
                        store.status.activeProfileId === profile.id &&
                        profile.model === candidateModel
                          ? 'border-accent-cyan bg-accent-cyan/20 font-semibold text-studio-ink'
                          : profile.model === candidateModel
                            ? 'border-studio-border bg-studio-elevated font-medium text-studio-ink hover:border-accent-cyan/60'
                            : 'border-studio-border-soft bg-studio-bg/60 text-studio-muted hover:border-accent-cyan/50 hover:text-studio-ink'
                      }`}
                    >
                      {candidateModel}
                    </button>
                  {/each}
                </div>
              </div>
            {/if}

            <!-- 操作栏 -->
            <div class="flex flex-wrap items-center justify-between gap-2 border-t border-studio-border-soft/70 pt-2">
              <div class="flex flex-wrap items-center gap-1.5">
                {#if !(store.isRemoteActive && store.status.activeProfileId === profile.id)}
                  <button
                    type="button"
                    disabled={store.saving}
                    onclick={() => void handleActivate(profile.id, profile.model)}
                    class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1 rounded-lg bg-accent-cyan px-2.5 py-1 text-[11px] font-semibold text-studio-on-accent"
                  >
                    <Sparkles class="h-3 w-3" />
                    {m.profileUseButton}
                  </button>
                {/if}
                <button
                  type="button"
                  disabled={store.testing || store.saving}
                  onclick={() => void handleTestProfile(profile.id)}
                  class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/60"
                >
                  <PlugZap class="h-3 w-3 text-accent-cyan" />
                  {store.testing && store.testingProfileId === profile.id
                    ? m.profileTestingButton
                    : m.profileTestButton}
                </button>
                <button
                  type="button"
                  disabled={store.saving}
                  onclick={() => openEditModal(profile)}
                  class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-elevated px-2.5 py-1 text-[11px] font-medium text-studio-muted hover:border-studio-border hover:text-studio-ink"
                >
                  <Pencil class="h-3 w-3" />
                  {m.profileEditButton}
                </button>
                <button
                  type="button"
                  disabled={store.saving}
                  onclick={() => void handleDuplicate(profile.id)}
                  class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-elevated px-2.5 py-1 text-[11px] font-medium text-studio-muted hover:border-studio-border hover:text-studio-ink"
                >
                  <Copy class="h-3 w-3" />
                  {m.profileDuplicateButton}
                </button>
              </div>

              <div class="flex items-center gap-1.5">
                {#if confirmDeleteId === profile.id}
                  <button
                    type="button"
                    disabled={store.saving}
                    onclick={() => void handleDelete(profile.id)}
                    class="studio-focus-ring studio-disabled-surface rounded-lg border border-accent-rose/60 bg-accent-rose/18 px-2.5 py-1 text-[11px] font-semibold text-accent-rose"
                  >
                    {m.profileDeleteConfirmButton}
                  </button>
                  <button
                    type="button"
                    onclick={() => {
                      confirmDeleteId = null;
                    }}
                    class="studio-focus-ring rounded-lg border border-studio-border-soft bg-studio-elevated px-2 py-1 text-[11px] text-studio-muted hover:text-studio-ink"
                  >
                    {m.profileDeleteCancelButton}
                  </button>
                {:else}
                  <button
                    type="button"
                    disabled={store.saving}
                    onclick={() => {
                      confirmDeleteId = profile.id;
                    }}
                    class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-elevated px-2 py-1 text-[11px] font-medium text-studio-muted transition-colors hover:border-accent-rose/50 hover:text-accent-rose"
                  >
                    <Trash2 class="h-3 w-3" />
                    {m.profileDeleteButton}
                  </button>
                {/if}
              </div>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  <!-- 功能开关与可选分场景模型指派 -->
  <div class="space-y-2">
    <p class="text-[11px] font-medium text-studio-muted">{m.capabilitiesHeading}</p>
    <div class="space-y-2">
      <SettingRow title={m.mascotChatTitle} description={m.mascotChatDesc} surface="subtle">
        {#snippet control()}
          <StudioSwitch
            checked={store.status.enableMascotChat}
            label={m.mascotChatTitle}
            disabled={store.saving}
            onChange={(next) => void handleCapabilityChange({ enableMascotChat: next })}
          />
        {/snippet}
      </SettingRow>

      <SettingRow title={m.peqAssistantTitle} description={m.peqAssistantDesc} surface="subtle">
        {#snippet control()}
          <StudioSwitch
            checked={store.status.enablePeqAssistant}
            label={m.peqAssistantTitle}
            disabled={store.saving}
            onChange={(next) => void handleCapabilityChange({ enablePeqAssistant: next })}
          />
        {/snippet}
      </SettingRow>

      <SettingRow title={m.diagnosticsTitle} description={m.diagnosticsDesc} surface="subtle">
        {#snippet control()}
          <StudioSwitch
            checked={store.status.enableDiagnostics}
            label={m.diagnosticsTitle}
            disabled={store.saving}
            onChange={(next) => void handleCapabilityChange({ enableDiagnostics: next })}
          />
        {/snippet}
      </SettingRow>
    </div>

    {#if store.status.profiles.length > 0}
      <div class="space-y-2.5 rounded-xl border border-studio-border-soft bg-studio-bg/60 p-3">
        <div class="space-y-0.5">
          <p class="text-xs font-semibold text-studio-ink">{m.sceneRoutingHeading}</p>
          <p class="text-[11px] text-studio-muted">{m.sceneRoutingDesc}</p>
        </div>

        <div class="grid gap-2.5 sm:grid-cols-3">
          <label class="space-y-1">
            <span class="block text-[11px] font-medium text-studio-muted">{m.scenePeqLabel}</span>
            <select
              value={store.status.featureBindings.peqAssistantProfileId ?? ''}
              disabled={store.saving}
              onchange={(e) =>
                void handleSceneBindingChange('peqAssistantProfileId', e.currentTarget.value)}
              class="studio-disabled-surface w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
            >
              <option value="">{m.sceneFollowActive}</option>
              {#each store.status.profiles as profile (profile.id)}
                <option value={profile.id}>{profile.name} ({profile.model})</option>
              {/each}
            </select>
          </label>

          <label class="space-y-1">
            <span class="block text-[11px] font-medium text-studio-muted">{m.sceneMascotLabel}</span>
            <select
              value={store.status.featureBindings.mascotChatProfileId ?? ''}
              disabled={store.saving}
              onchange={(e) =>
                void handleSceneBindingChange('mascotChatProfileId', e.currentTarget.value)}
              class="studio-disabled-surface w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
            >
              <option value="">{m.sceneFollowActive}</option>
              {#each store.status.profiles as profile (profile.id)}
                <option value={profile.id}>{profile.name} ({profile.model})</option>
              {/each}
            </select>
          </label>

          <label class="space-y-1">
            <span class="block text-[11px] font-medium text-studio-muted">
              {m.sceneDiagnosticsLabel}
            </span>
            <select
              value={store.status.featureBindings.diagnosticsProfileId ?? ''}
              disabled={store.saving}
              onchange={(e) =>
                void handleSceneBindingChange('diagnosticsProfileId', e.currentTarget.value)}
              class="studio-disabled-surface w-full rounded-lg border border-studio-border bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
            >
              <option value="">{m.sceneFollowActive}</option>
              {#each store.status.profiles as profile (profile.id)}
                <option value={profile.id}>{profile.name} ({profile.model})</option>
              {/each}
            </select>
          </label>
        </div>
      </div>
    {/if}
  </div>

  {#if savedNotice}
    <StatusBanner variant="info" compact>
      {#snippet icon()}
        <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      {m.saveSuccessNotice}
    </StatusBanner>
  {/if}

  {#if store.lastConnectionTest && !editorOpen}
    {#if store.lastConnectionTest.ok}
      <StatusBanner variant="info" compact title={m.testSuccessTitle}>
        {#snippet icon()}
          <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
        {/snippet}
        {m.testSuccessDetail(
          i18nStore.formatNumber(store.lastConnectionTest.latencyMs),
          store.lastConnectionTest.modelEcho ?? (quickDraftModel || store.status.activeModel),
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
  {:else if errorMessage && !editorOpen && !importExportOpen}
    <StatusBanner variant="danger" compact>
      {#snippet icon()}
        <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
      {/snippet}
      {errorMessage}
    </StatusBanner>
  {/if}

  <div
    class="flex flex-wrap items-start justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-bg/70 px-3 py-2 text-[11px] leading-relaxed text-studio-muted"
  >
    <div class="flex min-w-0 flex-1 items-start gap-2">
      <ShieldCheck class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" />
      <p>{m.safetyNote}</p>
    </div>
    <span
      data-testid="ai-secret-storage-badge"
      class="inline-flex shrink-0 items-center gap-1 rounded-full border border-studio-border-soft bg-studio-surface px-2.5 py-0.5 text-[10px] font-medium text-studio-ink"
    >
      <KeyRound class="h-3 w-3 text-accent-cyan" />
      {store.status.secretStorageBackend === 'os_keyring'
        ? m.secretStorageOsKeyring
        : m.secretStorageIsolatedFile}
    </span>
  </div>
</SectionCard>

<AiProfileEditorModal
  open={editorOpen}
  {store}
  {editingProfile}
  initialPreset={editorPreset}
  onOpenChange={(next) => {
    editorOpen = next;
  }}
  onSaved={() => {
    quickDraftOpen = false;
    savedNotice = true;
    onStatusChange?.(store.status);
  }}
/>

<AiImportExportModal
  open={importExportOpen}
  mode={importExportMode}
  {store}
  onOpenChange={(next) => {
    importExportOpen = next;
  }}
/>

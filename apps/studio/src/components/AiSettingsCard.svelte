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
  Sparkles,
  Trash2,
  Upload,
} from '@lucide/svelte';
import { AiSettingsController } from '../lib/controllers/ai-settings-controller.svelte';
import { formatCommandError } from '../lib/i18n';
import { deviceStore } from '../lib/stores';
import { type AiStore, aiStore } from '../lib/stores/ai.svelte';
import type { AiProviderPresetDto, AiStatusDto } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import AiImportExportModal from './ai/AiImportExportModal.svelte';
import AiProfileEditorModal from './ai/AiProfileEditorModal.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import DisclosureSection from './ui/DisclosureSection.svelte';
import SectionCard from './ui/SectionCard.svelte';
import SettingRow from './ui/SettingRow.svelte';
import StatusBanner from './ui/StatusBanner.svelte';

interface Props {
  store?: AiStore;
  onStatusChange?: (status: AiStatusDto) => void;
}

let { store = aiStore, onStatusChange }: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m.ai.settings);
let editorCopy = $derived(viewI18n.m.ai.editor);
let protocols = $derived(viewI18n.m.ai.protocols);
let activeProfile = $derived(store.activeProfile);

function presetLabel(preset: AiProviderPresetDto): string {
  const key = preset.id as keyof typeof m.presets;
  return key in m.presets ? m.presets[key] : preset.label;
}

const ctrl = new AiSettingsController({
  getStore: () => store,
  onStatusChange: (status) => onStatusChange?.(status),
  resolvePresetLabel: (preset) => presetLabel(preset),
  resolveProtocolLabel: (kind) => protocols[kind],
});

let errorMessage = $derived(
  store.lastError ? formatCommandError(store.lastError, viewI18n.m, viewI18n.locale) : null,
);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let supportsDesktopMascot = $derived(
  deviceStore.extendedPlatform.supportsDesktopMascot && !__MM3A_MOBILE_BUILD__,
);
let isQuickDraftPlainHttp = $derived.by(() => {
  const raw = ctrl.quickDraftBaseUrl.trim();
  if (!raw.toLowerCase().startsWith('http://')) return false;
  try {
    const host = new URL(raw).hostname.toLowerCase();
    return host !== 'localhost' && host !== '127.0.0.1' && host !== '::1' && host !== '[::1]';
  } catch {
    return false;
  }
});
</script>

<SectionCard title={m.title} subtitle={m.subtitle} infoTip={m.safetyNote} headingLevel="h3">
  {#snippet icon()}
    <div
      class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/12 text-accent-cyan"
    >
      <Bot class="h-4 w-4" />
    </div>
  {/snippet}

  {#snippet titleBadge()}
    <span
      data-testid="ai-secret-storage-badge"
      class="inline-flex shrink-0 items-center gap-1 rounded-full border border-studio-border-soft bg-studio-surface px-2 py-0.5 text-[10px] font-medium text-studio-muted"
    >
      <KeyRound class="h-2.5 w-2.5 text-accent-cyan" />
      {store.status.secretStorageBackend === 'os_keyring'
        ? m.secretStorageOsKeyring
        : m.secretStorageIsolatedFile}
    </span>
  {/snippet}

  {#snippet headerRight()}
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        onclick={() => ctrl.openImportExport('import')}
        class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
      >
        <Upload class="h-3 w-3 text-accent-cyan" />
        {m.importJsonButton}
      </button>
      <button
        type="button"
        disabled={store.status.profiles.length === 0}
        onclick={() => ctrl.openImportExport('export')}
        class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
      >
        <Download class="h-3 w-3 text-accent-cyan" />
        {m.exportJsonButton}
      </button>
      <button
        type="button"
        onclick={() => ctrl.openCreateModal(null)}
        class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1 rounded-full bg-accent-amber px-3 py-1 text-[11px] font-semibold text-studio-on-accent"
      >
        <Plus class="h-3.5 w-3.5" />
        {m.addProfileButton}
      </button>
    </div>
  {/snippet}

  <!-- 顶部当前激活模型状态条 -->
  <div
    class="flex flex-wrap items-center justify-between gap-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface p-3.5"
  >
    <div class="flex min-w-0 items-center gap-3">
      <div
        class={`flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border ${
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
              {m.profileLatencyBadge(viewI18n.formatNumber(activeProfile.lastLatencyMs))}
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
      {#if store.isRemoteActive || ctrl.quickDraftOpen}
        <button
          type="button"
          disabled={store.saving}
          onclick={() => void ctrl.switchOffline()}
          class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-elevated px-3 py-1 text-[11px] font-medium text-studio-muted hover:border-accent-amber/60 hover:text-studio-ink"
        >
          {m.switchOfflineButton}
        </button>
      {/if}
      <span class="text-[11px] font-medium text-studio-muted">{m.enabledLabel}</span>
      <StudioSwitch
        checked={store.isRemoteActive}
        label={m.enabledLabel}
        disabled={store.saving}
        onChange={(next) => void ctrl.toggleMaster(next)}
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
        class="space-y-3 rounded-[var(--studio-radius-inner)] border border-dashed border-[var(--studio-card-border)] bg-studio-bg/60 p-4"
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
                onclick={() => ctrl.openQuickDraft(preset)}
                class={`studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-medium ${
                  ctrl.quickDraftOpen && ctrl.quickDraftPreset?.id === preset.id
                    ? 'border-accent-cyan/70 bg-accent-cyan/15 text-studio-ink'
                    : 'border-[var(--studio-card-border-soft)] bg-studio-surface text-studio-ink hover:border-accent-cyan/60'
                }`}
              >
                <Plus class="h-3 w-3 text-accent-cyan" />
                <span>{presetLabel(preset)}</span>
                <span
                  class={`rounded-full px-1.5 py-0.5 text-[10px] ${
                    preset.isLocal
                      ? 'bg-accent-cyan/12 text-accent-cyan'
                      : 'bg-accent-amber/12 text-accent-amber'
                  }`}
                >
                  {preset.isLocal
                    ? isMobileFormFactor
                      ? m.presetSelfHostedBadge
                      : m.presetLocalBadge
                    : m.presetCloudBadge}
                </span>
              </button>
            {/each}
          </div>
        </div>

        {#if ctrl.quickDraftOpen}
          <div class="space-y-3 rounded-[var(--studio-radius-control)] border border-accent-cyan/40 bg-studio-surface p-3.5">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <span class="text-xs font-semibold text-studio-ink">{m.quickSetupTitle}</span>
                <span
                  class="rounded-full border border-accent-cyan/40 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan"
                >
                  {protocols[ctrl.quickDraftKind]}
                </span>
              </div>
              <button
                type="button"
                onclick={() => ctrl.openCreateModal(ctrl.quickDraftPreset)}
                class="studio-focus-ring inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1 text-[11px] font-medium text-accent-cyan hover:border-accent-cyan/60"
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
                  bind:value={ctrl.quickDraftName}
                  placeholder={editorCopy.namePlaceholder}
                  class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
                />
              </label>

              <label class="space-y-1">
                <span class="block text-[11px] font-medium text-studio-muted">
                  {editorCopy.activeModelLabel}
                </span>
                <input
                  type="text"
                  bind:value={ctrl.quickDraftModel}
                  placeholder={editorCopy.activeModelPlaceholder}
                  class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:font-sans placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
                />
              </label>

              <label class="space-y-1 sm:col-span-2">
                <span class="block text-[11px] font-medium text-studio-muted">
                  {editorCopy.baseUrlLabel}
                </span>
                <input
                  type="url"
                  bind:value={ctrl.quickDraftBaseUrl}
                  placeholder={editorCopy.baseUrlPlaceholder}
                  class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
                />
                {#if isQuickDraftPlainHttp}
                  <span class="block text-[10px] text-accent-amber">
                    {editorCopy.plainHttpNotice}
                  </span>
                {/if}
              </label>

              <label class="space-y-1 sm:col-span-2">
                <span class="block text-[11px] font-medium text-studio-muted">
                  {editorCopy.apiKeyLabel}
                </span>
                <input
                  type="password"
                  autocomplete="off"
                  bind:value={ctrl.quickDraftApiKey}
                  placeholder={editorCopy.apiKeyPlaceholder}
                  class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
                />
              </label>
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <button
                type="button"
                disabled={store.saving || store.testing}
                onclick={() => void ctrl.saveQuickDraft()}
                class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
              >
                {m.quickSetupSaveButton}
              </button>
              <button
                type="button"
                disabled={store.saving || store.testing}
                onclick={() => void ctrl.testQuickDraft()}
                class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-elevated px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
              >
                <PlugZap class="h-3.5 w-3.5 text-accent-cyan" />
                {store.testing ? m.quickSetupTestingButton : m.quickSetupTestButton}
              </button>
              <button
                type="button"
                onclick={() => ctrl.closeQuickDraft()}
                class="studio-btn-secondary studio-focus-ring rounded-full border border-[var(--studio-card-border)] bg-studio-elevated px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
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
            class={`space-y-2.5 rounded-[var(--studio-radius-inner)] border p-3.5 transition-colors ${
              store.isRemoteActive && store.status.activeProfileId === profile.id
                ? 'border-accent-cyan/65 bg-accent-cyan/8'
                : 'border-[var(--studio-card-border-soft)] bg-studio-surface'
            }`}
          >
            <div class="flex flex-wrap items-start justify-between gap-2">
              <div class="min-w-0 space-y-1">
                <div class="flex flex-wrap items-center gap-1.5">
                  <span class="truncate text-xs font-semibold text-studio-ink">{profile.name}</span>
                  <span
                    class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-elevated px-2 py-0.5 text-[10px] font-medium text-studio-muted"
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
                      ? m.profileLatencyBadge(viewI18n.formatNumber(profile.lastLatencyMs))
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
                      onclick={() => void ctrl.activateProfile(profile.id, candidateModel)}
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
                    onclick={() => void ctrl.activateProfile(profile.id, profile.model)}
                    class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1 rounded-full bg-accent-cyan px-3 py-1 text-[11px] font-semibold text-studio-on-accent"
                  >
                    <Sparkles class="h-3 w-3" />
                    {m.profileUseButton}
                  </button>
                {/if}
                <button
                  type="button"
                  disabled={store.testing || store.saving}
                  onclick={() => void ctrl.testProfile(profile.id)}
                  class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-elevated px-3 py-1 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/60"
                >
                  <PlugZap class="h-3 w-3 text-accent-cyan" />
                  {store.testing && store.testingProfileId === profile.id
                    ? m.profileTestingButton
                    : m.profileTestButton}
                </button>
                <button
                  type="button"
                  disabled={store.saving}
                  onclick={() => ctrl.openEditModal(profile)}
                  class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-elevated px-3 py-1 text-[11px] font-medium text-studio-muted hover:border-[var(--studio-card-border)] hover:text-studio-ink"
                >
                  <Pencil class="h-3 w-3" />
                  {m.profileEditButton}
                </button>
                <button
                  type="button"
                  disabled={store.saving}
                  onclick={() => void ctrl.duplicateProfile(profile.id)}
                  class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-elevated px-3 py-1 text-[11px] font-medium text-studio-muted hover:border-[var(--studio-card-border)] hover:text-studio-ink"
                >
                  <Copy class="h-3 w-3" />
                  {m.profileDuplicateButton}
                </button>
              </div>

              <div class="flex items-center gap-1.5">
                {#if ctrl.confirmDeleteId === profile.id}
                  <button
                    type="button"
                    disabled={store.saving}
                    onclick={() => void ctrl.deleteProfile(profile.id)}
                    class="studio-focus-ring studio-disabled-surface rounded-full border border-accent-rose/60 bg-accent-rose/18 px-3 py-1 text-[11px] font-semibold text-accent-rose"
                  >
                    {m.profileDeleteConfirmButton}
                  </button>
                  <button
                    type="button"
                    onclick={() => {
                      ctrl.confirmDeleteId = null;
                    }}
                    class="studio-focus-ring rounded-full border border-[var(--studio-card-border-soft)] bg-studio-elevated px-2.5 py-1 text-[11px] text-studio-muted hover:text-studio-ink"
                  >
                    {m.profileDeleteCancelButton}
                  </button>
                {:else}
                  <button
                    type="button"
                    disabled={store.saving}
                    onclick={() => {
                      ctrl.confirmDeleteId = profile.id;
                    }}
                    class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-elevated px-2.5 py-1 text-[11px] font-medium text-studio-muted transition-colors hover:border-accent-rose/50 hover:text-accent-rose"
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
      {#if supportsDesktopMascot}
        <SettingRow title={m.mascotChatTitle} description={m.mascotChatDesc} surface="subtle">
          {#snippet control()}
            <StudioSwitch
              checked={store.status.enableMascotChat}
              label={m.mascotChatTitle}
              disabled={store.saving}
              onChange={(next) => void ctrl.updateCapabilities({ enableMascotChat: next })}
            />
          {/snippet}
        </SettingRow>
      {/if}

      <SettingRow title={m.peqAssistantTitle} description={m.peqAssistantDesc} surface="subtle">
        {#snippet control()}
          <StudioSwitch
            checked={store.status.enablePeqAssistant}
            label={m.peqAssistantTitle}
            disabled={store.saving}
            onChange={(next) => void ctrl.updateCapabilities({ enablePeqAssistant: next })}
          />
        {/snippet}
      </SettingRow>

      <SettingRow title={m.diagnosticsTitle} description={m.diagnosticsDesc} surface="subtle">
        {#snippet control()}
          <StudioSwitch
            checked={store.status.enableDiagnostics}
            label={m.diagnosticsTitle}
            disabled={store.saving}
            onChange={(next) => void ctrl.updateCapabilities({ enableDiagnostics: next })}
          />
        {/snippet}
      </SettingRow>
    </div>

    {#if store.status.profiles.length > 0}
      <DisclosureSection
        title={m.sceneRoutingHeading}
        summary={m.sceneRoutingDesc}
        surface="subtle"
        testId="ai-scene-routing-disclosure"
      >
        <div class={`grid gap-2.5 ${supportsDesktopMascot ? 'sm:grid-cols-3' : 'sm:grid-cols-2'}`}>
          <label class="space-y-1">
            <span class="block text-[11px] font-medium text-studio-muted">{m.scenePeqLabel}</span>
            <select
              value={store.status.featureBindings.peqAssistantProfileId ?? ''}
              disabled={store.saving}
              onchange={(e) =>
                void ctrl.updateSceneBinding('peqAssistantProfileId', e.currentTarget.value)}
              class="studio-disabled-surface w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
            >
              <option value="">{m.sceneFollowActive}</option>
              {#each store.status.profiles as profile (profile.id)}
                <option value={profile.id}>{profile.name} ({profile.model})</option>
              {/each}
            </select>
          </label>

          {#if supportsDesktopMascot}
            <label class="space-y-1">
              <span class="block text-[11px] font-medium text-studio-muted">{m.sceneMascotLabel}</span>
              <select
                value={store.status.featureBindings.mascotChatProfileId ?? ''}
                disabled={store.saving}
                onchange={(e) =>
                  void ctrl.updateSceneBinding('mascotChatProfileId', e.currentTarget.value)}
                class="studio-disabled-surface w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
              >
                <option value="">{m.sceneFollowActive}</option>
                {#each store.status.profiles as profile (profile.id)}
                  <option value={profile.id}>{profile.name} ({profile.model})</option>
                {/each}
              </select>
            </label>
          {/if}

          <label class="space-y-1">
            <span class="block text-[11px] font-medium text-studio-muted">
              {m.sceneDiagnosticsLabel}
            </span>
            <select
              value={store.status.featureBindings.diagnosticsProfileId ?? ''}
              disabled={store.saving}
              onchange={(e) =>
                void ctrl.updateSceneBinding('diagnosticsProfileId', e.currentTarget.value)}
              class="studio-disabled-surface w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated px-2.5 py-1.5 text-xs text-studio-ink focus:border-accent-cyan focus:outline-none"
            >
              <option value="">{m.sceneFollowActive}</option>
              {#each store.status.profiles as profile (profile.id)}
                <option value={profile.id}>{profile.name} ({profile.model})</option>
              {/each}
            </select>
          </label>
        </div>
      </DisclosureSection>
    {/if}
  </div>

  {#if ctrl.savedNotice}
    <StatusBanner variant="info" compact>
      {#snippet icon()}
        <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      {m.saveSuccessNotice}
    </StatusBanner>
  {/if}

  {#if store.lastConnectionTest && !ctrl.editorOpen}
    {#if store.lastConnectionTest.ok}
      <StatusBanner variant="info" compact title={m.testSuccessTitle}>
        {#snippet icon()}
          <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
        {/snippet}
        {m.testSuccessDetail(
          viewI18n.formatNumber(store.lastConnectionTest.latencyMs),
          store.lastConnectionTest.modelEcho ?? (ctrl.quickDraftModel || store.status.activeModel),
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
  {:else if errorMessage && !ctrl.editorOpen && !ctrl.importExportOpen}
    <StatusBanner variant="danger" compact>
      {#snippet icon()}
        <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
      {/snippet}
      {errorMessage}
    </StatusBanner>
  {/if}
</SectionCard>

<AiProfileEditorModal
  open={ctrl.editorOpen}
  {store}
  editingProfile={ctrl.editingProfile}
  initialPreset={ctrl.editorPreset}
  onOpenChange={(next) => {
    ctrl.editorOpen = next;
  }}
  onSaved={() => ctrl.handleEditorSaved()}
/>

<AiImportExportModal
  open={ctrl.importExportOpen}
  mode={ctrl.importExportMode}
  {store}
  onOpenChange={(next) => {
    ctrl.importExportOpen = next;
  }}
/>

import type { AiStore } from '../stores/ai.svelte';
import type {
  AiFeatureBindingsDto,
  AiModelProfileSummaryDto,
  AiProviderPresetDto,
  AiRemoteProviderKind,
  AiStatusDto,
} from '../types';

export interface AiSettingsControllerOptions {
  readonly getStore: () => AiStore;
  readonly onStatusChange?: (status: AiStatusDto) => void;
  readonly resolvePresetLabel?: (preset: AiProviderPresetDto) => string;
  readonly resolveProtocolLabel?: (kind: AiRemoteProviderKind) => string;
}

/**
 * AI 设置中心卡片控制器（Svelte 5 Runes）：
 * 统一编排空态内联快捷草稿、配置弹窗开关、激活/复制/删除与分场景模型绑定。
 */
export class AiSettingsController {
  editorOpen = $state(false);
  editingProfile = $state<AiModelProfileSummaryDto | null>(null);
  editorPreset = $state<AiProviderPresetDto | null>(null);
  importExportOpen = $state(false);
  importExportMode = $state<'import' | 'export'>('export');
  confirmDeleteId = $state<string | null>(null);
  savedNotice = $state(false);

  quickDraftOpen = $state(false);
  quickDraftName = $state('');
  quickDraftKind = $state<AiRemoteProviderKind>('openai_chat_completions');
  quickDraftBaseUrl = $state('');
  quickDraftModel = $state('');
  quickDraftApiKey = $state('');
  quickDraftPreset = $state<AiProviderPresetDto | null>(null);

  private readonly options: AiSettingsControllerOptions;

  constructor(options: AiSettingsControllerOptions) {
    this.options = options;
  }

  openCreateModal(preset: AiProviderPresetDto | null = null): void {
    this.editingProfile = null;
    this.editorPreset = preset;
    this.savedNotice = false;
    this.editorOpen = true;
  }

  openEditModal(profile: AiModelProfileSummaryDto): void {
    this.editingProfile = profile;
    this.editorPreset = null;
    this.savedNotice = false;
    this.editorOpen = true;
  }

  openQuickDraft(preset: AiProviderPresetDto): void {
    this.savedNotice = false;
    this.quickDraftPreset = preset;
    this.quickDraftName = this.options.resolvePresetLabel?.(preset) ?? preset.label;
    this.quickDraftKind =
      preset.providerKind === 'offline_rule' ? 'openai_chat_completions' : preset.providerKind;
    this.quickDraftBaseUrl = preset.defaultBaseUrl;
    this.quickDraftModel = preset.defaultModel;
    this.quickDraftApiKey = '';
    this.quickDraftOpen = true;
  }

  closeQuickDraft(): void {
    this.quickDraftOpen = false;
  }

  openImportExport(mode: 'import' | 'export'): void {
    this.importExportMode = mode;
    this.importExportOpen = true;
  }

  handleEditorSaved(): void {
    this.quickDraftOpen = false;
    this.savedNotice = true;
    this.options.onStatusChange?.(this.options.getStore().status);
  }

  async switchOffline(): Promise<boolean> {
    this.quickDraftOpen = false;
    this.savedNotice = false;
    const store = this.options.getStore();
    const ok = await store.activateProfile(null, null);
    if (ok) {
      this.options.onStatusChange?.(store.status);
    }
    return ok;
  }

  async toggleMaster(nextEnabled: boolean): Promise<boolean> {
    this.savedNotice = false;
    if (!nextEnabled) {
      return this.switchOffline();
    }
    const store = this.options.getStore();
    const targetId = store.status.activeProfileId ?? store.status.profiles[0]?.id ?? null;
    if (!targetId) {
      this.openCreateModal(null);
      return false;
    }
    const ok = await store.activateProfile(targetId, null);
    if (ok) {
      this.savedNotice = true;
      this.options.onStatusChange?.(store.status);
    }
    return ok;
  }

  async testQuickDraft(): Promise<void> {
    this.savedNotice = false;
    await this.options.getStore().testConnection({
      draft: {
        providerKind: this.quickDraftKind,
        baseUrl: this.quickDraftBaseUrl.trim(),
        model: this.quickDraftModel.trim(),
        timeoutMs: 15_000,
        apiKey: this.quickDraftApiKey.trim() || null,
      },
    });
  }

  async saveQuickDraft(): Promise<boolean> {
    this.savedNotice = false;
    const store = this.options.getStore();
    const activeModel = this.quickDraftModel.trim();
    const fallbackName =
      this.options.resolveProtocolLabel?.(this.quickDraftKind) ?? this.quickDraftKind;
    const updated = await store.upsertProfile({
      name: this.quickDraftName.trim() || fallbackName,
      providerKind: this.quickDraftKind,
      baseUrl: this.quickDraftBaseUrl.trim(),
      model: activeModel,
      availableModels: activeModel ? [activeModel] : [],
      timeoutMs: 15_000,
      apiKey: this.quickDraftApiKey.trim() || null,
      clearApiKey: false,
      setActive: true,
    });
    if (updated) {
      this.quickDraftOpen = false;
      this.quickDraftApiKey = '';
      this.savedNotice = true;
      this.options.onStatusChange?.(store.status);
      return true;
    }
    return false;
  }

  async updateCapabilities(patch: {
    enableMascotChat?: boolean;
    enablePeqAssistant?: boolean;
    enableDiagnostics?: boolean;
    featureBindings?: AiFeatureBindingsDto;
  }): Promise<boolean> {
    this.savedNotice = false;
    const store = this.options.getStore();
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
      this.savedNotice = true;
      this.options.onStatusChange?.(store.status);
    }
    return ok;
  }

  async updateSceneBinding(field: keyof AiFeatureBindingsDto, rawValue: string): Promise<boolean> {
    const store = this.options.getStore();
    const nextBindings: AiFeatureBindingsDto = {
      ...store.status.featureBindings,
      [field]: rawValue.trim() || null,
    };
    return this.updateCapabilities({ featureBindings: nextBindings });
  }

  async activateProfile(profileId: string, model: string | null = null): Promise<boolean> {
    this.savedNotice = false;
    const store = this.options.getStore();
    const ok = await store.activateProfile(profileId, model);
    if (ok) {
      this.savedNotice = true;
      this.options.onStatusChange?.(store.status);
    }
    return ok;
  }

  async duplicateProfile(profileId: string): Promise<boolean> {
    this.savedNotice = false;
    const store = this.options.getStore();
    const ok = await store.duplicateProfile(profileId);
    if (ok) {
      this.savedNotice = true;
      this.options.onStatusChange?.(store.status);
    }
    return ok;
  }

  async deleteProfile(profileId: string): Promise<boolean> {
    this.savedNotice = false;
    const store = this.options.getStore();
    const ok = await store.deleteProfile(profileId);
    this.confirmDeleteId = null;
    if (ok) {
      this.savedNotice = true;
      this.options.onStatusChange?.(store.status);
    }
    return ok;
  }

  async testProfile(profileId: string): Promise<void> {
    this.savedNotice = false;
    const store = this.options.getStore();
    await store.testConnection({ profileId });
    this.options.onStatusChange?.(store.status);
  }
}

import type { AiStore } from '../stores/ai.svelte';
import type {
  AiConnectionTestResultDto,
  AiDiscoveredModelDto,
  AiModelProfileSummaryDto,
  AiProviderPresetDto,
  AiRemoteProviderKind,
} from '../types';

export type AiProfileValidationErrorCode = 'name_required' | 'url_required' | 'model_required';

export interface AiProfileFormOptions {
  readonly getStore: () => AiStore;
  readonly resolvePresetLabel?: (preset: AiProviderPresetDto) => string;
  readonly onSaved?: () => void;
  readonly onOpenChange?: (open: boolean) => void;
}

/**
 * AI 模型配置编辑弹窗表单控制器（Svelte 5 Runes）：
 * 封装配置草稿状态、远端模型批量发现导入、连通性草稿测试与校验提交流程，
 * 校验错误仅保留稳定错误码，由视图层按当前 locale 动态渲染文案。
 */
export class AiProfileFormController {
  profileId = $state<string | null>(null);
  name = $state('');
  providerKind = $state<AiRemoteProviderKind>('openai_responses');
  baseUrl = $state('');
  model = $state('');
  availableModels = $state<string[]>([]);
  customModelInput = $state('');
  timeoutMs = $state(15_000);
  apiKeyDraft = $state('');
  clearApiKey = $state(false);
  validationErrorCode = $state<AiProfileValidationErrorCode | null>(null);
  draftTestResult = $state<AiConnectionTestResultDto | null>(null);

  discoveredModels = $state<AiDiscoveredModelDto[]>([]);
  discoveryOpen = $state(false);
  discoverySearch = $state('');
  selectedDiscoveredIds = $state<string[]>([]);

  private initSignature = '';
  private readonly options: AiProfileFormOptions;

  constructor(options: AiProfileFormOptions) {
    this.options = options;
  }

  filteredDiscovered = $derived.by(() => {
    const q = this.discoverySearch.trim().toLowerCase();
    if (!q) return this.discoveredModels;
    return this.discoveredModels.filter(
      (entry) =>
        entry.id.toLowerCase().includes(q) ||
        (entry.displayName?.toLowerCase().includes(q) ?? false) ||
        (entry.ownedBy?.toLowerCase().includes(q) ?? false),
    );
  });

  syncFromProps(
    open: boolean,
    editingProfile: AiModelProfileSummaryDto | null,
    initialPreset: AiProviderPresetDto | null,
  ): void {
    if (!open) {
      this.initSignature = '';
      return;
    }
    const sig = `${editingProfile?.id ?? 'new'}|${initialPreset?.id ?? ''}`;
    if (sig !== this.initSignature) {
      this.initSignature = sig;
      this.resetDraft(editingProfile, initialPreset);
    }
  }

  resetDraft(
    editingProfile: AiModelProfileSummaryDto | null,
    initialPreset: AiProviderPresetDto | null,
  ): void {
    this.options.getStore().clearError();
    this.validationErrorCode = null;
    this.draftTestResult = null;
    this.discoveredModels = [];
    this.discoveryOpen = false;
    this.discoverySearch = '';
    this.selectedDiscoveredIds = [];
    this.customModelInput = '';
    this.apiKeyDraft = '';
    this.clearApiKey = false;

    if (editingProfile) {
      this.profileId = editingProfile.id;
      this.name = editingProfile.name;
      this.providerKind =
        editingProfile.providerKind === 'offline_rule'
          ? 'openai_chat_completions'
          : editingProfile.providerKind;
      this.baseUrl = editingProfile.baseUrl;
      this.model = editingProfile.model;
      this.availableModels = [...editingProfile.availableModels];
      this.timeoutMs = editingProfile.timeoutMs;
      return;
    }

    const store = this.options.getStore();
    const preset =
      initialPreset ??
      store.status.providerPresets.find((p) => p.id === 'openai_responses') ??
      store.status.providerPresets[0];
    this.profileId = null;
    if (preset) {
      this.applyTemplate(preset);
    } else {
      this.name = '';
      this.providerKind = 'openai_responses';
      this.baseUrl = 'https://api.openai.com/v1';
      this.model = 'gpt-5-mini';
      this.availableModels = ['gpt-5-mini'];
      this.timeoutMs = 15_000;
    }
  }

  applyTemplate(preset: AiProviderPresetDto): void {
    this.validationErrorCode = null;
    this.draftTestResult = null;
    this.providerKind =
      preset.providerKind === 'offline_rule' ? 'openai_chat_completions' : preset.providerKind;
    this.baseUrl = preset.defaultBaseUrl;
    this.model = preset.defaultModel;
    this.availableModels = preset.defaultModel ? [preset.defaultModel] : [];
    if (!this.profileId) {
      this.name = this.options.resolvePresetLabel?.(preset) ?? preset.label;
    }
  }

  setProviderKind(next: AiRemoteProviderKind): void {
    this.providerKind = next;
    this.draftTestResult = null;
  }

  addCustomModel(): void {
    const trimmed = this.customModelInput.trim();
    if (!trimmed) return;
    if (!this.availableModels.includes(trimmed)) {
      this.availableModels = [...this.availableModels, trimmed];
    }
    if (!this.model.trim()) {
      this.model = trimmed;
    }
    this.customModelInput = '';
    this.validationErrorCode = null;
  }

  selectMountedModel(target: string): void {
    this.model = target;
    if (!this.availableModels.includes(target)) {
      this.availableModels = [target, ...this.availableModels];
    }
    this.validationErrorCode = null;
  }

  removeMountedModel(target: string): void {
    const next = this.availableModels.filter((item) => item !== target);
    this.availableModels = next;
    if (this.model === target) {
      this.model = next[0] ?? '';
    }
  }

  toggleDiscoveredSelection(id: string): void {
    if (this.selectedDiscoveredIds.includes(id)) {
      this.selectedDiscoveredIds = this.selectedDiscoveredIds.filter((item) => item !== id);
    } else {
      this.selectedDiscoveredIds = [...this.selectedDiscoveredIds, id];
    }
  }

  selectAllFiltered(): void {
    const merged = new Set(this.selectedDiscoveredIds);
    for (const item of this.filteredDiscovered) {
      merged.add(item.id);
    }
    this.selectedDiscoveredIds = [...merged];
  }

  clearDiscoveredSelection(): void {
    this.selectedDiscoveredIds = [];
  }

  importSelectedDiscovered(): void {
    if (this.selectedDiscoveredIds.length === 0) return;
    const merged = [...this.availableModels];
    for (const id of this.selectedDiscoveredIds) {
      if (!merged.includes(id)) {
        merged.push(id);
      }
    }
    this.availableModels = merged;
    if (!this.model.trim() && merged.length > 0) {
      this.model = merged[0];
    }
    this.selectedDiscoveredIds = [];
    this.discoveryOpen = false;
    this.validationErrorCode = null;
  }

  async fetchModels(): Promise<boolean> {
    const store = this.options.getStore();
    if (store.fetchingModels || store.saving) return false;
    this.validationErrorCode = null;
    const trimmedUrl = this.baseUrl.trim();
    if (!trimmedUrl.startsWith('http://') && !trimmedUrl.startsWith('https://')) {
      this.validationErrorCode = 'url_required';
      return false;
    }
    const result = await store.fetchProviderModels({
      profileId: this.profileId,
      providerKind: this.providerKind,
      baseUrl: trimmedUrl,
      timeoutMs: Number.isFinite(this.timeoutMs) ? Math.round(this.timeoutMs) : 15_000,
      apiKey: this.apiKeyDraft.trim() || null,
    });
    if (result) {
      this.discoveredModels = result.models;
      this.discoveryOpen = true;
      this.discoverySearch = '';
      this.selectedDiscoveredIds = [];
      return true;
    }
    return false;
  }

  async testDraft(): Promise<AiConnectionTestResultDto | null> {
    const store = this.options.getStore();
    if (store.testing || store.saving) return null;
    this.validationErrorCode = null;
    this.draftTestResult = null;
    const trimmedUrl = this.baseUrl.trim();
    const trimmedModel = this.model.trim() || this.availableModels[0] || '';
    if (!trimmedUrl.startsWith('http://') && !trimmedUrl.startsWith('https://')) {
      this.validationErrorCode = 'url_required';
      return null;
    }
    if (!trimmedModel) {
      this.validationErrorCode = 'model_required';
      return null;
    }
    const res = await store.testConnection({
      draft: {
        providerKind: this.providerKind,
        baseUrl: trimmedUrl,
        model: trimmedModel,
        timeoutMs: Number.isFinite(this.timeoutMs) ? Math.round(this.timeoutMs) : 15_000,
        apiKey: this.clearApiKey ? null : this.apiKeyDraft.trim() || null,
        inheritKeyFromProfileId: this.clearApiKey ? null : this.profileId,
      },
    });
    if (res) {
      this.draftTestResult = res;
    } else if (store.lastConnectionTest) {
      this.draftTestResult = store.lastConnectionTest;
    }
    return this.draftTestResult;
  }

  async submit(setActive: boolean): Promise<boolean> {
    const store = this.options.getStore();
    if (store.saving) return false;
    this.validationErrorCode = null;
    const trimmedName = this.name.trim();
    const trimmedUrl = this.baseUrl.trim();
    const activeModel = this.model.trim() || this.availableModels[0] || '';
    if (!trimmedName) {
      this.validationErrorCode = 'name_required';
      return false;
    }
    if (!trimmedUrl.startsWith('http://') && !trimmedUrl.startsWith('https://')) {
      this.validationErrorCode = 'url_required';
      return false;
    }
    if (!activeModel) {
      this.validationErrorCode = 'model_required';
      return false;
    }

    const finalModels = Array.from(new Set([activeModel, ...this.availableModels].filter(Boolean)));
    const updated = await store.upsertProfile({
      id: this.profileId,
      name: trimmedName,
      providerKind: this.providerKind,
      baseUrl: trimmedUrl,
      model: activeModel,
      availableModels: finalModels,
      timeoutMs: Number.isFinite(this.timeoutMs) ? Math.round(this.timeoutMs) : 15_000,
      apiKey: this.clearApiKey ? null : this.apiKeyDraft.trim() || null,
      clearApiKey: this.clearApiKey,
      setActive,
    });
    if (updated) {
      this.options.onSaved?.();
      this.options.onOpenChange?.(false);
      return true;
    }
    return false;
  }
}

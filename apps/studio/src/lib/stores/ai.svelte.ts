import { PEQ_LIMITS, resolveHardwarePeqLimit } from '../constants';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  AiAcousticContextDto,
  AiConnectionTestResultDto,
  AiDiagnosticAdviceDto,
  AiDiagnosticRequestDto,
  AiFeatureKind,
  AiImportProfilesResultDto,
  AiMascotReplyDto,
  AiMascotRequestDto,
  AiModelDiscoveryResultDto,
  AiModelProfileSummaryDto,
  AiPeqBandProposalDto,
  AiPeqRequestDto,
  AiPeqSuggestionDto,
  AiProviderPresetDto,
  AiStatusDto,
  CommandError,
  FetchAiModelsRequest,
  PeqBand,
  SaveAiConfigRequest,
  StudioSnapshotDto,
  TestAiConnectionRequest,
  UpsertAiProfileRequest,
} from '../types';
import type { LogsStore } from './logs.svelte';

export const OFFLINE_RULE_MODEL_ID = 'mm3a-rule-v1';

export const DEFAULT_AI_PROVIDER_PRESETS: readonly AiProviderPresetDto[] = [
  {
    id: 'openai_responses',
    label: 'OpenAI (Responses API)',
    providerKind: 'openai_responses',
    defaultBaseUrl: 'https://api.openai.com/v1',
    defaultModel: 'gpt-5-mini',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'openai_chat',
    label: 'OpenAI (Chat Completions)',
    providerKind: 'openai_chat_completions',
    defaultBaseUrl: 'https://api.openai.com/v1',
    defaultModel: 'gpt-4.1-mini',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'anthropic',
    label: 'Anthropic Claude',
    providerKind: 'anthropic_messages',
    defaultBaseUrl: 'https://api.anthropic.com/v1',
    defaultModel: 'claude-sonnet-4-5',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'google_gemini',
    label: 'Google Gemini',
    providerKind: 'google_gemini',
    defaultBaseUrl: 'https://generativelanguage.googleapis.com/v1beta',
    defaultModel: 'gemini-2.5-flash',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'deepseek',
    label: 'DeepSeek',
    providerKind: 'openai_chat_completions',
    defaultBaseUrl: 'https://api.deepseek.com/v1',
    defaultModel: 'deepseek-chat',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'openrouter',
    label: 'OpenRouter',
    providerKind: 'openai_chat_completions',
    defaultBaseUrl: 'https://openrouter.ai/api/v1',
    defaultModel: 'openai/gpt-4.1-mini',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'ollama',
    label: 'Ollama (Local)',
    providerKind: 'openai_chat_completions',
    defaultBaseUrl: 'http://127.0.0.1:11434/v1',
    defaultModel: 'qwen2.5:7b',
    requiresApiKey: false,
    isLocal: true,
  },
  {
    id: 'lm_studio',
    label: 'LM Studio (Local)',
    providerKind: 'openai_chat_completions',
    defaultBaseUrl: 'http://127.0.0.1:1234/v1',
    defaultModel: 'local-model',
    requiresApiKey: false,
    isLocal: true,
  },
  {
    id: 'custom',
    label: 'Custom Endpoint',
    providerKind: 'openai_chat_completions',
    defaultBaseUrl: '',
    defaultModel: '',
    requiresApiKey: false,
    isLocal: false,
  },
];

export function createDefaultAiStatus(): AiStatusDto {
  return {
    schemaVersion: 2,
    enabled: false,
    activeProfileId: null,
    activeProviderKind: 'offline_rule',
    activeModel: OFFLINE_RULE_MODEL_ID,
    profiles: [],
    featureBindings: {
      peqAssistantProfileId: null,
      mascotChatProfileId: null,
      diagnosticsProfileId: null,
    },
    enableMascotChat: true,
    enablePeqAssistant: true,
    enableDiagnostics: true,
    secretStorageBackend: 'isolated_file',
    providerPresets: DEFAULT_AI_PROVIDER_PRESETS.map((preset) => ({ ...preset })),
  };
}

/** 将当前调音台 1..18 段 PEQ 整理为紧凑只读摘要，供 AI 多轮精调参考。 */
export function summarizePeqBandsForAi(
  bands: readonly PeqBand[] | undefined,
  maxBands: number = PEQ_LIMITS.WORKBENCH_MAX_BANDS,
): string | null {
  if (!bands || bands.length === 0) return null;
  const limit = Math.max(1, Math.min(PEQ_LIMITS.WORKBENCH_MAX_BANDS, Math.round(maxBands)));
  const active = bands
    .slice(0, limit)
    .filter((b) => b.filter_type !== 'Off' && Math.abs(b.gain_db) >= 0.05)
    .map(
      (b) =>
        `${Math.round(b.freq_hz)}Hz ${b.gain_db >= 0 ? '+' : ''}${b.gain_db.toFixed(1)}dB Q${b.q.toFixed(2)} (${b.filter_type})`,
    );
  return active.length > 0 ? active.join(', ') : 'Flat 0dB';
}

/** 从只读设备快照构造脱敏声学上下文（零硬件写能力、零凭据字段）。 */
export function buildAcousticContextFromSnapshot(
  snapshot: Pick<
    StudioSnapshotDto,
    | 'connected'
    | 'inputSource'
    | 'masterVolume'
    | 'muted'
    | 'eqPreset'
    | 'firmwareTrack'
    | 'peqBands'
    | 'capabilities'
  > & { masterVolumeMax?: number },
  locale: string,
  currentPeqSummary?: string | null,
): AiAcousticContextDto {
  const maxPeqBands = resolveHardwarePeqLimit(snapshot);
  const ctx: AiAcousticContextDto & { maxPeqBands: number } = {
    connected: snapshot.connected,
    inputSource: snapshot.inputSource,
    masterVolume: snapshot.masterVolume,
    masterVolumeMax: snapshot.masterVolumeMax ?? snapshot.capabilities.master_vol_max,
    muted: snapshot.muted,
    eqPreset: snapshot.eqPreset,
    firmwareTrack: snapshot.firmwareTrack,
    locale,
    localHour: new Date().getHours(),
    currentPeqSummary: currentPeqSummary ?? summarizePeqBandsForAi(snapshot.peqBands, maxPeqBands),
    maxPeqBands,
  };
  return ctx;
}

/** 将 AI 建议频段安全转换为调音台只读预览载荷（支持最多 18 段，不触发硬件写入）。 */
export function toPreviewPeqBands(
  bands: readonly AiPeqBandProposalDto[],
  maxBands: number = PEQ_LIMITS.WORKBENCH_MAX_BANDS,
): PeqBand[] {
  const limit = Math.max(1, Math.min(PEQ_LIMITS.WORKBENCH_MAX_BANDS, Math.round(maxBands)));
  return bands.slice(0, limit).map((band, index) => ({
    index,
    freq_hz: Math.round(Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, band.freqHz))),
    q: Math.round(Math.max(0.3, Math.min(PEQ_LIMITS.Q_MAX, band.q)) * 100) / 100,
    gain_db: Math.round(Math.max(-12, Math.min(12, band.gainDb)) * 10) / 10,
    filter_type: band.filterType,
  }));
}

export interface AiStoreOptions {
  logs?: LogsStore;
  onError?: (err: CommandError) => void;
}

/**
 * MM3A Studio 前端 AI 多模型中心状态管理（Svelte 5 Runes）。
 *
 * 严格约束：
 * - 先订阅 `studio://ai-status-changed` 再拉取初始状态，确保桌面三窗实时同步；
 * - 绝不缓存或暴露明文 API Key（仅保留 `hasApiKey` 与末尾 4 位掩码）；
 * - 所有异步错误均透明保存至 `lastError` 并通知上层，绝不静默吞错。
 */
export class AiStore {
  status = $state.raw<AiStatusDto>(createDefaultAiStatus());
  loading = $state(false);
  saving = $state(false);
  testing = $state(false);
  testingProfileId = $state<string | null>(null);
  fetchingModels = $state(false);
  mascotBusy = $state(false);
  peqBusy = $state(false);
  diagnosticBusy = $state(false);

  lastError = $state.raw<CommandError | null>(null);
  lastConnectionTest = $state.raw<AiConnectionTestResultDto | null>(null);
  lastDiscoveredModels = $state.raw<AiModelDiscoveryResultDto | null>(null);
  lastMascotReply = $state.raw<AiMascotReplyDto | null>(null);
  lastPeqSuggestion = $state.raw<AiPeqSuggestionDto | null>(null);
  lastDiagnosticAdvice = $state.raw<AiDiagnosticAdviceDto | null>(null);

  private transport: StudioTransport | null = null;
  private unsubscribeStatus: (() => void) | null = null;
  private generation = 0;
  private readonly logs?: LogsStore;
  private readonly onError?: (err: CommandError) => void;

  constructor(options: AiStoreOptions = {}) {
    this.logs = options.logs;
    this.onError = options.onError;
  }

  get hasTransport(): boolean {
    return this.transport !== null;
  }

  get activeProfile(): AiModelProfileSummaryDto | null {
    if (!this.status.enabled || !this.status.activeProfileId) return null;
    return this.status.profiles.find((p) => p.id === this.status.activeProfileId) ?? null;
  }

  get isRemoteActive(): boolean {
    return this.status.enabled && this.status.activeProviderKind !== 'offline_rule';
  }

  effectiveProfileFor(feature: AiFeatureKind): AiModelProfileSummaryDto | null {
    if (!this.status.enabled) return null;
    const bindings = this.status.featureBindings;
    const boundId =
      feature === 'peq_assistant'
        ? bindings.peqAssistantProfileId
        : feature === 'mascot_chat'
          ? bindings.mascotChatProfileId
          : bindings.diagnosticsProfileId;
    if (boundId) {
      const bound = this.status.profiles.find((p) => p.id === boundId);
      if (bound) return bound;
    }
    return this.activeProfile;
  }

  async attachTransport(transport: StudioTransport): Promise<AiStatusDto | null> {
    this.detachSubscription();
    this.transport = transport;
    const gen = ++this.generation;
    // 先订阅跨窗广播事件，再拉取初始快照，杜绝竞态丢更新。
    if (transport.subscribeAiStatus) {
      const unsub = await transport.subscribeAiStatus((next) => {
        if (gen !== this.generation) return;
        this.status = next;
      });
      if (gen !== this.generation) {
        unsub();
        return null;
      }
      this.unsubscribeStatus = unsub;
    }
    return this.refreshStatus();
  }

  async refreshStatus(): Promise<AiStatusDto | null> {
    const transport = this.transport;
    if (!transport?.getAiStatus) return null;
    const gen = this.generation;
    this.loading = true;
    try {
      const next = await transport.getAiStatus();
      if (gen !== this.generation) return null;
      this.status = next;
      this.lastError = null;
      return next;
    } catch (err) {
      if (gen !== this.generation) return null;
      this.recordError('getAiStatus', err);
      return null;
    } finally {
      if (gen === this.generation) {
        this.loading = false;
      }
    }
  }

  async saveConfig(req: SaveAiConfigRequest): Promise<boolean> {
    const transport = this.transport;
    if (!transport?.saveAiConfig) {
      this.recordError('saveAiConfig', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return false;
    }
    this.saving = true;
    this.lastError = null;
    try {
      const updated = await transport.saveAiConfig(req);
      this.status = updated;
      this.logs?.push(
        'INFO',
        'AI',
        `Saved AI hub config: enabled=${updated.enabled}, active=${updated.activeProfileId ?? 'offline_rule'}`,
      );
      return true;
    } catch (err) {
      this.recordError('saveAiConfig', err);
      return false;
    } finally {
      this.saving = false;
    }
  }

  async upsertProfile(req: UpsertAiProfileRequest): Promise<AiStatusDto | null> {
    const transport = this.transport;
    if (!transport?.upsertAiProfile) {
      this.recordError('upsertAiProfile', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return null;
    }
    this.saving = true;
    this.lastError = null;
    try {
      const updated = await transport.upsertAiProfile(req);
      this.status = updated;
      this.logs?.push(
        'INFO',
        'AI',
        `Upserted AI profile: name=${req.name}, protocol=${req.providerKind}, model=${req.model}`,
      );
      return updated;
    } catch (err) {
      this.recordError('upsertAiProfile', err);
      return null;
    } finally {
      this.saving = false;
    }
  }

  async deleteProfile(profileId: string): Promise<boolean> {
    const transport = this.transport;
    if (!transport?.deleteAiProfile) {
      this.recordError('deleteAiProfile', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return false;
    }
    this.saving = true;
    this.lastError = null;
    try {
      const updated = await transport.deleteAiProfile(profileId);
      this.status = updated;
      this.logs?.push('INFO', 'AI', `Deleted AI profile: ${profileId}`);
      return true;
    } catch (err) {
      this.recordError('deleteAiProfile', err);
      return false;
    } finally {
      this.saving = false;
    }
  }

  async duplicateProfile(profileId: string): Promise<boolean> {
    const transport = this.transport;
    if (!transport?.duplicateAiProfile) {
      this.recordError('duplicateAiProfile', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return false;
    }
    this.saving = true;
    this.lastError = null;
    try {
      const updated = await transport.duplicateAiProfile(profileId);
      this.status = updated;
      this.logs?.push('INFO', 'AI', `Duplicated AI profile: ${profileId}`);
      return true;
    } catch (err) {
      this.recordError('duplicateAiProfile', err);
      return false;
    } finally {
      this.saving = false;
    }
  }

  async activateProfile(profileId: string | null, model?: string | null): Promise<boolean> {
    const transport = this.transport;
    if (!transport?.activateAiProfile) {
      this.recordError('activateAiProfile', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return false;
    }
    this.saving = true;
    this.lastError = null;
    try {
      const updated = await transport.activateAiProfile(profileId, model ?? null);
      this.status = updated;
      this.logs?.push(
        'INFO',
        'AI',
        `Switched AI engine: profile=${updated.activeProfileId ?? 'offline_rule'}, model=${updated.activeModel}`,
      );
      return true;
    } catch (err) {
      this.recordError('activateAiProfile', err);
      return false;
    } finally {
      this.saving = false;
    }
  }

  async testConnection(
    req?: TestAiConnectionRequest | null,
  ): Promise<AiConnectionTestResultDto | null> {
    const transport = this.transport;
    if (!transport?.testAiConnection) {
      this.recordError('testAiConnection', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return null;
    }
    this.testing = true;
    this.testingProfileId = req?.profileId ?? null;
    this.lastError = null;
    this.lastConnectionTest = null;
    try {
      const result = await transport.testAiConnection(req ?? null);
      this.lastConnectionTest = result;
      this.logs?.push(
        'INFO',
        'AI',
        `Connection test ok=${result.ok}, latency=${result.latencyMs}ms, model=${result.modelEcho ?? 'unknown'}`,
      );
      return result;
    } catch (err) {
      const normalized = this.recordError('testAiConnection', err);
      this.lastConnectionTest = {
        ok: false,
        latencyMs: 0,
        modelEcho: null,
        message: normalized.message,
      };
      return null;
    } finally {
      this.testing = false;
      this.testingProfileId = null;
    }
  }

  async fetchProviderModels(req: FetchAiModelsRequest): Promise<AiModelDiscoveryResultDto | null> {
    const transport = this.transport;
    if (!transport?.fetchAiProviderModels) {
      this.recordError('fetchAiProviderModels', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return null;
    }
    this.fetchingModels = true;
    this.lastError = null;
    try {
      const result = await transport.fetchAiProviderModels(req);
      this.lastDiscoveredModels = result;
      this.logs?.push(
        'INFO',
        'AI',
        `Fetched ${result.models.length} remote models from ${result.providerKind}`,
      );
      return result;
    } catch (err) {
      this.recordError('fetchAiProviderModels', err);
      return null;
    } finally {
      this.fetchingModels = false;
    }
  }

  async exportProfilesJson(): Promise<string | null> {
    const transport = this.transport;
    if (!transport?.exportAiProfiles) {
      this.recordError('exportAiProfiles', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return null;
    }
    this.lastError = null;
    try {
      return await transport.exportAiProfiles();
    } catch (err) {
      this.recordError('exportAiProfiles', err);
      return null;
    }
  }

  async importProfilesJson(jsonText: string): Promise<AiImportProfilesResultDto | null> {
    const transport = this.transport;
    if (!transport?.importAiProfiles) {
      this.recordError('importAiProfiles', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return null;
    }
    this.saving = true;
    this.lastError = null;
    try {
      const result = await transport.importAiProfiles(jsonText);
      this.status = result.status;
      this.logs?.push(
        'INFO',
        'AI',
        `Imported AI profiles: imported=${result.importedCount}, skipped=${result.skippedCount}`,
      );
      return result;
    } catch (err) {
      this.recordError('importAiProfiles', err);
      return null;
    } finally {
      this.saving = false;
    }
  }

  async interactMascot(req: AiMascotRequestDto): Promise<AiMascotReplyDto | null> {
    const transport = this.transport;
    if (!transport?.aiMascotInteract) {
      this.recordError('aiMascotInteract', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return null;
    }
    this.mascotBusy = true;
    this.lastError = null;
    try {
      const reply = await transport.aiMascotInteract(req);
      this.lastMascotReply = reply;
      return reply;
    } catch (err) {
      this.recordError('aiMascotInteract', err);
      return null;
    } finally {
      this.mascotBusy = false;
    }
  }

  async suggestPeq(req: AiPeqRequestDto): Promise<AiPeqSuggestionDto | null> {
    const transport = this.transport;
    if (!transport?.aiSuggestPeq) {
      this.recordError('aiSuggestPeq', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return null;
    }
    this.peqBusy = true;
    this.lastError = null;
    try {
      const suggestion = await transport.aiSuggestPeq(req);
      this.lastPeqSuggestion = suggestion;
      return suggestion;
    } catch (err) {
      this.recordError('aiSuggestPeq', err);
      return null;
    } finally {
      this.peqBusy = false;
    }
  }

  async diagnoseIssue(req: AiDiagnosticRequestDto): Promise<AiDiagnosticAdviceDto | null> {
    const transport = this.transport;
    if (!transport?.aiDiagnoseIssue) {
      this.recordError('aiDiagnoseIssue', {
        code: 'INTERNAL_ERROR',
        message: 'AI transport is not attached',
        recoverable: true,
      } satisfies CommandError);
      return null;
    }
    this.diagnosticBusy = true;
    this.lastError = null;
    try {
      const advice = await transport.aiDiagnoseIssue(req);
      this.lastDiagnosticAdvice = advice;
      return advice;
    } catch (err) {
      this.recordError('aiDiagnoseIssue', err);
      return null;
    } finally {
      this.diagnosticBusy = false;
    }
  }

  clearError(): void {
    this.lastError = null;
  }

  clearPeqSuggestion(): void {
    this.lastPeqSuggestion = null;
  }

  destroy(): void {
    this.generation += 1;
    this.detachSubscription();
    this.transport = null;
  }

  private detachSubscription(): void {
    if (this.unsubscribeStatus) {
      this.unsubscribeStatus();
      this.unsubscribeStatus = null;
    }
  }

  private recordError(operation: string, err: unknown): CommandError {
    const normalized = normalizeCommandError(err);
    this.lastError = normalized;
    this.logs?.push(
      'WARN',
      'AI',
      `${operation} failed (${normalized.code}): ${normalized.message}`,
    );
    this.onError?.(normalized);
    return normalized;
  }
}

/** 应用级共享 AI Store 单例。 */
export const aiStore = new AiStore();

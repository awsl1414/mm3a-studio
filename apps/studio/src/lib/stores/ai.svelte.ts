import { PEQ_LIMITS } from '../constants';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  AiAcousticContextDto,
  AiConnectionTestResultDto,
  AiDiagnosticAdviceDto,
  AiDiagnosticRequestDto,
  AiMascotReplyDto,
  AiMascotRequestDto,
  AiPeqBandProposalDto,
  AiPeqRequestDto,
  AiPeqSuggestionDto,
  AiProviderPresetDto,
  AiStatusDto,
  CommandError,
  PeqBand,
  SaveAiConfigRequest,
  StudioSnapshotDto,
} from '../types';
import type { LogsStore } from './logs.svelte';

export const DEFAULT_AI_PROVIDER_PRESETS: readonly AiProviderPresetDto[] = [
  {
    id: 'offline_rule',
    label: 'Offline Rule Engine',
    providerKind: 'offline_rule',
    defaultBaseUrl: '',
    defaultModel: 'mm3a-rule-v1',
    requiresApiKey: false,
    isLocal: true,
  },
  {
    id: 'ollama',
    label: 'Ollama (Local)',
    providerKind: 'openai_compatible',
    defaultBaseUrl: 'http://127.0.0.1:11434/v1',
    defaultModel: 'qwen2.5:7b',
    requiresApiKey: false,
    isLocal: true,
  },
  {
    id: 'lm_studio',
    label: 'LM Studio (Local)',
    providerKind: 'openai_compatible',
    defaultBaseUrl: 'http://127.0.0.1:1234/v1',
    defaultModel: 'local-model',
    requiresApiKey: false,
    isLocal: true,
  },
  {
    id: 'openai',
    label: 'OpenAI',
    providerKind: 'openai_compatible',
    defaultBaseUrl: 'https://api.openai.com/v1',
    defaultModel: 'gpt-4o-mini',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'deepseek',
    label: 'DeepSeek',
    providerKind: 'openai_compatible',
    defaultBaseUrl: 'https://api.deepseek.com/v1',
    defaultModel: 'deepseek-chat',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'anthropic',
    label: 'Anthropic Claude',
    providerKind: 'anthropic',
    defaultBaseUrl: 'https://api.anthropic.com',
    defaultModel: 'claude-3-5-haiku-latest',
    requiresApiKey: true,
    isLocal: false,
  },
  {
    id: 'custom_openai',
    label: 'Custom OpenAI-Compatible',
    providerKind: 'openai_compatible',
    defaultBaseUrl: '',
    defaultModel: '',
    requiresApiKey: false,
    isLocal: false,
  },
];

export function createDefaultAiStatus(): AiStatusDto {
  return {
    enabled: false,
    providerKind: 'offline_rule',
    baseUrl: '',
    model: 'mm3a-rule-v1',
    timeoutMs: 15_000,
    enableMascotChat: true,
    enablePeqAssistant: true,
    enableDiagnostics: true,
    hasApiKey: false,
    apiKeyMask: null,
    providerPresets: DEFAULT_AI_PROVIDER_PRESETS.map((preset) => ({ ...preset })),
  };
}

/** 将当前调音台 8 段 PEQ 整理为紧凑只读摘要，供 AI 多轮精调参考。 */
export function summarizePeqBandsForAi(bands: readonly PeqBand[] | undefined): string | null {
  if (!bands || bands.length === 0) return null;
  const active = bands
    .slice(0, PEQ_LIMITS.BAND_COUNT)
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
  >,
  locale: string,
  currentPeqSummary?: string | null,
): AiAcousticContextDto {
  return {
    connected: snapshot.connected,
    inputSource: snapshot.inputSource,
    masterVolume: snapshot.masterVolume,
    muted: snapshot.muted,
    eqPreset: snapshot.eqPreset,
    firmwareTrack: snapshot.firmwareTrack,
    locale,
    localHour: new Date().getHours(),
    currentPeqSummary: currentPeqSummary ?? summarizePeqBandsForAi(snapshot.peqBands),
  };
}

/** 将 AI 建议频段安全转换为调音台只读预览载荷（不触发硬件写入）。 */
export function toPreviewPeqBands(bands: readonly AiPeqBandProposalDto[]): PeqBand[] {
  return bands.slice(0, PEQ_LIMITS.BAND_COUNT).map((band, index) => ({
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
 * MM3A Studio 前端 AI 基座状态管理（Svelte 5 Runes）。
 *
 * 严格约束：
 * - 绝不缓存或暴露明文 API Key（仅保留 `hasApiKey` 与末尾 4 位掩码）；
 * - 所有异步错误均透明保存至 `lastError` 并通知上层，绝不静默吞错；
 * - 显式透出 `source`（`remote_llm` vs `local_rule_fallback`）供组件清晰标注来源。
 */
export class AiStore {
  status = $state.raw<AiStatusDto>(createDefaultAiStatus());
  loading = $state(false);
  saving = $state(false);
  testing = $state(false);
  mascotBusy = $state(false);
  peqBusy = $state(false);
  diagnosticBusy = $state(false);

  lastError = $state.raw<CommandError | null>(null);
  lastConnectionTest = $state.raw<AiConnectionTestResultDto | null>(null);
  lastMascotReply = $state.raw<AiMascotReplyDto | null>(null);
  lastPeqSuggestion = $state.raw<AiPeqSuggestionDto | null>(null);
  lastDiagnosticAdvice = $state.raw<AiDiagnosticAdviceDto | null>(null);

  private transport: StudioTransport | null = null;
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

  async attachTransport(transport: StudioTransport): Promise<AiStatusDto | null> {
    this.transport = transport;
    return this.refreshStatus();
  }

  async refreshStatus(): Promise<AiStatusDto | null> {
    const transport = this.transport;
    if (!transport?.getAiStatus) return null;
    const gen = ++this.generation;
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
      this.lastConnectionTest = null;
      this.logs?.push(
        'INFO',
        'AI',
        `Saved AI config: enabled=${updated.enabled}, provider=${updated.providerKind}, hasApiKey=${updated.hasApiKey}`,
      );
      return true;
    } catch (err) {
      this.recordError('saveAiConfig', err);
      return false;
    } finally {
      this.saving = false;
    }
  }

  async testConnection(): Promise<AiConnectionTestResultDto | null> {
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
    this.lastError = null;
    this.lastConnectionTest = null;
    try {
      const result = await transport.testAiConnection();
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
    this.transport = null;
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

export function createAiStore(options?: AiStoreOptions): AiStore {
  return new AiStore(options);
}

/** 供 Wave 3 整合工位一行引用的默认共享 AI Store 单例。 */
export const aiStore = new AiStore();

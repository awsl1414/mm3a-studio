import { AUDIO_DEFAULTS } from '../constants';
import { recommendedPreGainDb } from '../peq-math';
import { OFFLINE_RULE_MODEL_ID } from '../stores/ai.svelte';
import type { StudioTransport } from '../transport';
import type {
  AiModelProfileSummaryDto,
  AiPeqBandProposalDto,
  AiProviderKind,
  AiStatusDto,
  FilterType,
  PeqBand,
} from '../types';
import { AI_MODEL_CATALOG } from './seeds';
import { clone, type MockContext, makeError } from './state';

const VALID_PROVIDERS = new Set([
  'openai_responses',
  'openai_chat_completions',
  'anthropic_messages',
  'google_gemini',
]);
const maskKey = (raw: string | undefined) =>
  raw ? (raw.length <= 4 ? '****' : `****${raw.slice(-4)}`) : null;
const isRemote = (ctx: MockContext) =>
  ctx.aiStatus.enabled && ctx.aiStatus.activeProviderKind !== 'offline_rule';
const aiErr = (msg: string, field: string) =>
  makeError('INVALID_ARGS', msg, { reason: 'ai_invalid_config', field });

function validateBaseUrl(url: string): void {
  const t = url.trim();
  if (!t) return;
  if (!t.startsWith('http://') && !t.startsWith('https://'))
    throw aiErr('Base URL must start with http:// or https://', 'base_url');
  const l = t.toLowerCase();
  if (l.includes('?key=') || l.includes('&key=') || l.includes('api_key='))
    throw aiErr('API keys must not be in URL query', 'base_url');
}

function nextId(ctx: MockContext, hint: string): string {
  const prefix = `ai-${
    hint
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 24) || 'model'
  }`;
  const used = new Set(ctx.aiStatus.profiles.map((p) => p.id));
  if (!used.has(prefix)) return prefix;
  for (let i = 2; i <= 999; i += 1) if (!used.has(`${prefix}-${i}`)) return `${prefix}-${i}`;
  return `${prefix}-${Date.now()}`;
}

function emitStatus(ctx: MockContext): AiStatusDto {
  const active =
    ctx.aiStatus.enabled && ctx.aiStatus.activeProfileId
      ? (ctx.aiStatus.profiles.find((p) => p.id === ctx.aiStatus.activeProfileId) ?? null)
      : null;
  ctx.aiStatus = {
    ...ctx.aiStatus,
    activeProviderKind: active ? active.providerKind : 'offline_rule',
    activeModel: active?.model || OFFLINE_RULE_MODEL_ID,
  };
  const out = clone(ctx.aiStatus);
  ctx.aiStatusBus.emit(out);
  return out;
}

const dedupe = (primary: string, extras: readonly string[] = []) =>
  Array.from(new Set([primary, ...extras].map((s) => s.trim()).filter(Boolean)));

const sigOf = (p: { providerKind: string; baseUrl: string; model: string; name: string }) =>
  `${p.providerKind}|${p.baseUrl.trim().replace(/\/+$/, '').toLowerCase()}|${p.model.trim()}|${p.name.trim()}`;

const ensureAiCap = (enabled: boolean, capability: string) => {
  if (!enabled)
    throw makeError('INVALID_ARGS', `${capability} disabled`, {
      reason: 'ai_capability_disabled',
      capability,
    });
};

const findProfileIdx = (ctx: MockContext, id: string): number => {
  const idx = ctx.aiStatus.profiles.findIndex((p) => p.id === id);
  if (idx < 0) throw aiErr(`Unknown profile: ${id}`, 'profile_id');
  return idx;
};

export type AiHandlers = Required<
  Pick<
    StudioTransport,
    | 'getAiStatus'
    | 'saveAiConfig'
    | 'upsertAiProfile'
    | 'deleteAiProfile'
    | 'duplicateAiProfile'
    | 'activateAiProfile'
    | 'testAiConnection'
    | 'fetchAiProviderModels'
    | 'exportAiProfiles'
    | 'importAiProfiles'
    | 'aiMascotInteract'
    | 'aiSuggestPeq'
    | 'aiDiagnoseIssue'
  >
>;

export function createAiHandlers(ctx: MockContext): AiHandlers {
  return {
    async getAiStatus() {
      await ctx.beforeRpcCall('getAiStatus');
      return clone(ctx.aiStatus);
    },
    async saveAiConfig(req) {
      await ctx.beforeRpcCall('saveAiConfig');
      const known = new Set(ctx.aiStatus.profiles.map((p) => p.id));
      const activeId = req.activeProfileId?.trim() || null;
      if (activeId && !known.has(activeId))
        throw aiErr(`Unknown active profile: ${activeId}`, 'active_profile_id');
      const featureBindings = {
        peqAssistantProfileId: req.featureBindings?.peqAssistantProfileId?.trim() || null,
        mascotChatProfileId: req.featureBindings?.mascotChatProfileId?.trim() || null,
        diagnosticsProfileId: req.featureBindings?.diagnosticsProfileId?.trim() || null,
      };
      for (const [field, id] of Object.entries(featureBindings))
        if (id && !known.has(id)) throw aiErr(`Unknown bound profile ${id}`, field);
      ctx.aiStatus = {
        ...ctx.aiStatus,
        enabled: req.enabled,
        activeProfileId: activeId ?? (req.enabled ? (ctx.aiStatus.profiles[0]?.id ?? null) : null),
        featureBindings,
        enableMascotChat: req.enableMascotChat,
        enablePeqAssistant: req.enablePeqAssistant,
        enableDiagnostics: req.enableDiagnostics,
      };
      return emitStatus(ctx);
    },
    async upsertAiProfile(req) {
      await ctx.beforeRpcCall('upsertAiProfile');
      const name = req.name.trim();
      const timeoutMs = req.timeoutMs ?? 20_000;
      if (!name || name.length > 64) throw aiErr('Profile name must be 1..=64 chars', 'name');
      if (timeoutMs < 2_000 || timeoutMs > 120_000)
        throw aiErr(`Invalid timeout: ${timeoutMs}`, 'timeout_ms');
      validateBaseUrl(req.baseUrl);
      const baseUrl = req.baseUrl.trim().replace(/\/+$/, '');
      const availableModels = dedupe(req.model, req.availableModels ?? []);
      const model = req.model.trim() || availableModels[0] || '';
      const reqId = req.id?.trim() || null;
      const idx = reqId ? ctx.aiStatus.profiles.findIndex((p) => p.id === reqId) : -1;
      const id = idx >= 0 ? ctx.aiStatus.profiles[idx].id : (reqId ?? nextId(ctx, name));
      if (req.clearApiKey) ctx.aiProfileSecrets.delete(id);
      else if (req.apiKey?.trim()) ctx.aiProfileSecrets.set(id, req.apiKey.trim());
      const secret = ctx.aiProfileSecrets.get(id);
      const prev = idx >= 0 ? ctx.aiStatus.profiles[idx] : null;
      const changed =
        prev !== null &&
        (prev.providerKind !== req.providerKind ||
          prev.baseUrl !== baseUrl ||
          prev.model !== model);
      const summary: AiModelProfileSummaryDto = {
        id,
        name,
        providerKind: req.providerKind,
        baseUrl,
        model,
        availableModels,
        timeoutMs,
        hasApiKey: Boolean(secret),
        apiKeyMask: maskKey(secret),
        lastTestOk: changed ? null : (prev?.lastTestOk ?? null),
        lastLatencyMs: changed ? null : (prev?.lastLatencyMs ?? null),
      };
      const profiles = [...ctx.aiStatus.profiles];
      if (idx >= 0) profiles[idx] = summary;
      else profiles.push(summary);
      ctx.aiStatus = {
        ...ctx.aiStatus,
        profiles,
        ...(req.setActive ? { enabled: true, activeProfileId: id } : {}),
      };
      return emitStatus(ctx);
    },
    async deleteAiProfile(profileId) {
      await ctx.beforeRpcCall('deleteAiProfile');
      findProfileIdx(ctx, profileId);
      ctx.aiProfileSecrets.delete(profileId);
      const profiles = ctx.aiStatus.profiles.filter((p) => p.id !== profileId);
      const b = { ...ctx.aiStatus.featureBindings };
      for (const k of [
        'peqAssistantProfileId',
        'mascotChatProfileId',
        'diagnosticsProfileId',
      ] as const) {
        if (b[k] === profileId) b[k] = null;
      }
      const isActive = ctx.aiStatus.activeProfileId === profileId;
      ctx.aiStatus = {
        ...ctx.aiStatus,
        enabled: isActive && profiles.length === 0 ? false : ctx.aiStatus.enabled,
        activeProfileId: isActive
          ? (profiles[0]?.id ?? null)
          : (ctx.aiStatus.activeProfileId ?? null),
        profiles,
        featureBindings: b,
      };
      return emitStatus(ctx);
    },
    async duplicateAiProfile(profileId) {
      await ctx.beforeRpcCall('duplicateAiProfile');
      const src = ctx.aiStatus.profiles[findProfileIdx(ctx, profileId)];
      const name = `${src.name.slice(0, 56)} (Copy)`;
      const id = nextId(ctx, name);
      const secret = ctx.aiProfileSecrets.get(profileId);
      if (secret) ctx.aiProfileSecrets.set(id, secret);
      ctx.aiStatus = {
        ...ctx.aiStatus,
        profiles: [
          ...ctx.aiStatus.profiles,
          { ...clone(src), id, name, lastTestOk: null, lastLatencyMs: null },
        ],
      };
      return emitStatus(ctx);
    },
    async activateAiProfile(profileId, model) {
      await ctx.beforeRpcCall('activateAiProfile');
      const targetId = profileId?.trim() || null;
      if (!targetId) {
        ctx.aiStatus = { ...ctx.aiStatus, enabled: false, activeProfileId: null };
        return emitStatus(ctx);
      }
      const idx = findProfileIdx(ctx, targetId);
      const profiles = [...ctx.aiStatus.profiles];
      const target = { ...profiles[idx] };
      const nextModel = model?.trim();
      if (nextModel) {
        target.model = nextModel;
        if (!target.availableModels.includes(nextModel))
          target.availableModels = [nextModel, ...target.availableModels];
      }
      profiles[idx] = target;
      ctx.aiStatus = { ...ctx.aiStatus, enabled: true, activeProfileId: targetId, profiles };
      return emitStatus(ctx);
    },
    async testAiConnection(req) {
      await ctx.beforeRpcCall('testAiConnection');
      if (req?.draft) {
        validateBaseUrl(req.draft.baseUrl);
        if (!req.draft.baseUrl.trim()) throw aiErr('Base URL is required', 'base_url');
        if (!req.draft.model.trim()) throw aiErr('Model name is required', 'model');
        return {
          ok: true,
          latencyMs: 38,
          modelEcho: req.draft.model.trim(),
          message: '预览模式草稿连通性校验通过。',
        };
      }
      const targetId =
        req?.profileId?.trim() || (ctx.aiStatus.enabled ? ctx.aiStatus.activeProfileId : null);
      if (!targetId)
        return {
          ok: true,
          latencyMs: 0,
          modelEcho: OFFLINE_RULE_MODEL_ID,
          message: '本地规则引擎就绪。',
        };
      const idx = findProfileIdx(ctx, targetId);
      const profile = ctx.aiStatus.profiles[idx];
      if (!profile.baseUrl) throw aiErr('Base URL is required', 'base_url');
      if (!profile.model) throw aiErr('Model name is required', 'model');
      const profiles = [...ctx.aiStatus.profiles];
      profiles[idx] = { ...profile, lastTestOk: true, lastLatencyMs: 42 };
      ctx.aiStatus = { ...ctx.aiStatus, profiles };
      emitStatus(ctx);
      return {
        ok: true,
        latencyMs: 42,
        modelEcho: profile.model,
        message: '预览模式模拟连通性校验通过。',
      };
    },
    async fetchAiProviderModels(req) {
      await ctx.beforeRpcCall('fetchAiProviderModels');
      const existing = req.profileId
        ? ctx.aiStatus.profiles.find((p) => p.id === req.profileId)
        : undefined;
      const providerKind: AiProviderKind =
        req.providerKind ?? existing?.providerKind ?? 'openai_chat_completions';
      const baseUrl = (req.baseUrl?.trim() || existing?.baseUrl || '').replace(/\/+$/, '');
      validateBaseUrl(baseUrl);
      if (!baseUrl) throw aiErr('Base URL is required', 'base_url');
      return {
        providerKind,
        baseUrl,
        models: AI_MODEL_CATALOG[providerKind] ?? AI_MODEL_CATALOG.openai_chat_completions,
      };
    },
    async exportAiProfiles() {
      await ctx.beforeRpcCall('exportAiProfiles');
      return JSON.stringify(
        {
          schemaVersion: 2,
          profiles: ctx.aiStatus.profiles.map(
            ({ id, name, providerKind, baseUrl, model, availableModels, timeoutMs }) => ({
              id,
              name,
              providerKind,
              baseUrl,
              model,
              availableModels: [...availableModels],
              timeoutMs,
            }),
          ),
        },
        null,
        2,
      );
    },
    async importAiProfiles(jsonText) {
      await ctx.beforeRpcCall('importAiProfiles');
      let parsed: unknown;
      try {
        parsed = JSON.parse(jsonText);
      } catch {
        throw aiErr('Invalid JSON bundle', 'json_text');
      }
      const obj = parsed as Record<string, unknown> | null;
      if (
        !obj ||
        typeof obj !== 'object' ||
        obj.schemaVersion !== 2 ||
        !Array.isArray(obj.profiles)
      )
        throw aiErr('Unsupported AI profile bundle', 'schema_version');
      const items = obj.profiles as Array<Record<string, unknown>>;
      if (items.length === 0) throw aiErr('Profile bundle is empty', 'profiles');
      const sigs = new Set(ctx.aiStatus.profiles.map(sigOf));
      const ids = new Set(ctx.aiStatus.profiles.map((p) => p.id));
      const profiles = [...ctx.aiStatus.profiles];
      let importedCount = 0;
      let skippedCount = 0;
      for (const raw of items) {
        const name = typeof raw.name === 'string' ? raw.name.trim() : '';
        const providerKind = typeof raw.providerKind === 'string' ? raw.providerKind : '';
        const baseUrl =
          typeof raw.baseUrl === 'string' ? raw.baseUrl.trim().replace(/\/+$/, '') : '';
        const model = typeof raw.model === 'string' ? raw.model.trim() : '';
        const timeoutMs = typeof raw.timeoutMs === 'number' ? raw.timeoutMs : 15_000;
        if (!name || !VALID_PROVIDERS.has(providerKind))
          throw aiErr('Invalid profile entry', 'profiles');
        validateBaseUrl(baseUrl);
        const sig = sigOf({ providerKind, baseUrl, model, name });
        if (sigs.has(sig)) {
          skippedCount += 1;
          continue;
        }
        let id = typeof raw.id === 'string' && raw.id.trim() ? raw.id.trim() : nextId(ctx, name);
        if (ids.has(id)) id = nextId(ctx, name);
        const availableModels = dedupe(
          model,
          Array.isArray(raw.availableModels)
            ? raw.availableModels.filter((m): m is string => typeof m === 'string')
            : [],
        );
        sigs.add(sig);
        ids.add(id);
        profiles.push({
          id,
          name,
          providerKind: providerKind as AiProviderKind,
          baseUrl,
          model: model || availableModels[0] || '',
          availableModels,
          timeoutMs,
          hasApiKey: false,
          apiKeyMask: null,
          lastTestOk: null,
          lastLatencyMs: null,
        });
        importedCount += 1;
      }
      ctx.aiStatus = { ...ctx.aiStatus, profiles };
      return { importedCount, skippedCount, status: emitStatus(ctx) };
    },
    async aiMascotInteract(req) {
      await ctx.beforeRpcCall('aiMascotInteract');
      ensureAiCap(ctx.aiStatus.enableMascotChat, 'mascot_chat');
      const en = req.context.locale.toLowerCase().startsWith('en');
      const text =
        req.interaction === 'pat'
          ? en
            ? 'Head pats received.'
            : '摸头收到啦，今天想听什么风格呢。'
          : en
            ? `Listening on ${req.context.inputSource}.`
            : `当前在 ${req.context.inputSource} 使用 ${req.context.eqPreset}。`;
      return {
        text,
        mood: req.interaction === 'pat' ? 'playful' : 'calm',
        suggestedPose: req.interaction === 'pat' ? 'sparkle' : 'listen',
        source: isRemote(ctx) ? 'remote_llm' : 'local_rule_fallback',
        fallbackReason: null,
      };
    },
    async aiSuggestPeq(req) {
      await ctx.beforeRpcCall('aiSuggestPeq');
      ensureAiCap(ctx.aiStatus.enablePeqAssistant, 'peq_assistant');
      const prompt = req.prompt.trim();
      if (!prompt) throw aiErr('Prompt cannot be empty', 'prompt');
      const en = req.context.locale.toLowerCase().startsWith('en');
      const has = (...keys: string[]) => keys.some((k) => prompt.toLowerCase().includes(k));
      const rows: Array<[number, number, number, FilterType, string, string]> = [
        [
          65,
          0.72,
          has('影院', 'cinema') ? 3.0 : has('收敛', 'tight') ? -1.5 : 0.5,
          'LowShelf',
          'Sub-bass',
          '超低频',
        ],
        [130, 1.4, has('收敛', 'tight', 'muddy') ? -2.0 : 0.0, 'Peaking', 'Upper bass', '低频厚度'],
        [240, 1.6, -1.8, 'Peaking', 'Desk bounce', '驻波清理'],
        [520, 1.2, has('暖', 'warm') ? 1.0 : 0.0, 'Peaking', 'Mid body', '中频形体'],
        [1_500, 1.3, has('人声', 'vocal') ? 1.8 : 0.5, 'Peaking', 'Vocal focus', '人声结像'],
        [3_200, 1.5, has('人声', 'vocal') ? 2.2 : 0.8, 'Peaking', 'Presence', '清晰度'],
        [
          6_200,
          2.2,
          has('柔和', 'smooth', '耐听') ? -2.2 : -0.6,
          'Peaking',
          'Sibilance',
          '齿音柔化',
        ],
        [
          11_000,
          0.75,
          has('空气', 'airy', '通透') ? 2.2 : has('柔和', 'smooth') ? -1.4 : 0.8,
          'HighShelf',
          'Air',
          '高频空气感',
        ],
      ];
      const bands: AiPeqBandProposalDto[] = rows.map(
        ([freqHz, q, gainDb, filterType, pEn, pZh], index) => ({
          index,
          freqHz,
          q,
          gainDb,
          filterType,
          purpose: en ? pEn : pZh,
        }),
      );
      const proto: PeqBand[] = bands.map((b) => ({
        index: b.index,
        freq_hz: b.freqHz,
        q: b.q,
        gain_db: b.gainDb,
        filter_type: b.filterType,
      }));
      const pg = Math.min(
        0,
        Math.floor(recommendedPreGainDb(proto, AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ) * 10) / 10,
      );
      return {
        summary: en
          ? `Suggested 8-band profile for "${prompt.slice(0, 32)}"`
          : `8 段听感建议：${prompt.slice(0, 28)}`,
        rationale: en
          ? 'Balanced 8-band curve with negative pre-gain headroom.'
          : '8 段近场平衡曲线并自动计算负前置余量。',
        bands,
        recommendedPreGainDb: Object.is(pg, -0) ? 0 : pg,
        source: isRemote(ctx) ? 'remote_llm' : 'local_rule_fallback',
        fallbackReason: null,
      };
    },
    async aiDiagnoseIssue(req) {
      await ctx.beforeRpcCall('aiDiagnoseIssue');
      ensureAiCap(ctx.aiStatus.enableDiagnostics, 'diagnostics');
      const en = req.context.locale.toLowerCase().startsWith('en');
      return {
        summary: en ? 'Read-only acoustic status check completed.' : '已完成只读设备状态排查。',
        steps: en
          ? [`Confirm input (${req.context.inputSource}).`, 'Keep pre-gain <= 0 dB.']
          : [`确认输入通道（${req.context.inputSource}）。`, '保持前置余量 <= 0 dB。'],
        source: isRemote(ctx) ? 'remote_llm' : 'local_rule_fallback',
        fallbackReason: null,
      };
    },
  };
}

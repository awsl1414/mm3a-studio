import { describe, expect, it } from 'vitest';
import { MockStudioTransport } from '../mock-transport';
import {
  AiStore,
  buildAcousticContextFromSnapshot,
  OFFLINE_RULE_MODEL_ID,
  summarizePeqBandsForAi,
  toPreviewPeqBands,
} from '../stores/ai.svelte';

describe('AiStore 与前端多协议多模型中心契约', () => {
  it('支持多配置 CRUD、4 大协议、9 大模板、内联秒切模型、脱敏导出与去重导入，且永不回传明文密钥', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new AiStore();
    const peerStore = new AiStore();

    const initial = await store.attachTransport(transport);
    await peerStore.attachTransport(transport);
    expect(initial).not.toBeNull();
    expect(store.status.schemaVersion).toBe(2);
    expect(store.status.enabled).toBe(false);
    expect(store.status.activeProviderKind).toBe('offline_rule');
    expect(store.status.activeModel).toBe(OFFLINE_RULE_MODEL_ID);
    expect(store.status.providerPresets).toHaveLength(9);

    // 新建 OpenAI Responses 配置（带多模型 + API Key）
    const created = await store.upsertProfile({
      id: 'openai-main',
      name: 'OpenAI Main',
      providerKind: 'openai_responses',
      baseUrl: 'https://api.openai.com/v1',
      model: 'gpt-5-mini',
      availableModels: ['gpt-5-mini', 'gpt-4.1-mini'],
      timeoutMs: 12_000,
      apiKey: 'sk-frontend-secret-7788',
      clearApiKey: false,
      setActive: true,
    });
    expect(created).not.toBeNull();
    expect(store.isRemoteActive).toBe(true);
    expect(store.status.activeProviderKind).toBe('openai_responses');
    expect(store.status.activeModel).toBe('gpt-5-mini');
    expect(store.status.profiles[0].hasApiKey).toBe(true);
    expect(store.status.profiles[0].apiKeyMask).toBe('****7788');
    expect(JSON.stringify(store.status)).not.toContain('sk-frontend-secret');

    // 验证跨窗事件 studio://ai-status-changed 实时同步至 peerStore
    expect(peerStore.status.activeProfileId).toBe('openai-main');
    expect(peerStore.status.activeModel).toBe('gpt-5-mini');

    // 同一配置下内联秒切模型
    const switched = await store.activateProfile('openai-main', 'gpt-4.1-mini');
    expect(switched).toBe(true);
    expect(store.status.activeModel).toBe('gpt-4.1-mini');
    expect(peerStore.status.activeModel).toBe('gpt-4.1-mini');

    // 草稿就地测试 Google Gemini 绝不覆盖当前主配置
    const draftTest = await store.testConnection({
      draft: {
        providerKind: 'google_gemini',
        baseUrl: 'https://generativelanguage.googleapis.com/v1beta',
        model: 'gemini-2.5-flash',
        timeoutMs: 15_000,
        apiKey: 'AIzaSy-draft-only',
      },
    });
    expect(draftTest?.ok).toBe(true);
    expect(draftTest?.modelEcho).toBe('gemini-2.5-flash');
    expect(store.status.activeProfileId).toBe('openai-main');
    expect(store.status.activeModel).toBe('gpt-4.1-mini');

    // 远端模型发现（Gemini）
    const discovered = await store.fetchProviderModels({
      providerKind: 'google_gemini',
      baseUrl: 'https://generativelanguage.googleapis.com/v1beta',
    });
    expect(discovered?.models.some((m) => m.id === 'gemini-2.5-flash')).toBe(true);

    // 独立测试已保存配置
    const conn = await store.testConnection({ profileId: 'openai-main' });
    expect(conn?.ok).toBe(true);
    expect(store.status.profiles[0].lastTestOk).toBe(true);
    expect(store.status.profiles[0].lastLatencyMs).toBe(42);

    // 复制配置 + 分场景指派
    const dupOk = await store.duplicateProfile('openai-main');
    expect(dupOk).toBe(true);
    expect(store.status.profiles).toHaveLength(2);
    const dupId = store.status.profiles[1].id;

    const routed = await store.saveConfig({
      enabled: true,
      activeProfileId: 'openai-main',
      featureBindings: {
        peqAssistantProfileId: dupId,
        mascotChatProfileId: null,
        diagnosticsProfileId: null,
      },
      enableMascotChat: true,
      enablePeqAssistant: true,
      enableDiagnostics: true,
    });
    expect(routed).toBe(true);
    expect(store.effectiveProfileFor('peq_assistant')?.id).toBe(dupId);
    expect(store.effectiveProfileFor('mascot_chat')?.id).toBe('openai-main');

    // 严格脱敏导出 JSON + 重复导入跳过
    const exported = await store.exportProfilesJson();
    expect(exported).not.toBeNull();
    expect(exported).not.toContain('sk-frontend-secret');
    expect(exported).not.toContain('7788');
    expect(exported).not.toContain('apiKey');

    const reimport = await store.importProfilesJson(exported ?? '');
    expect(reimport?.importedCount).toBe(0);
    expect(reimport?.skippedCount).toBe(2);

    // 删除被分场景绑定的配置，自动清理绑定引用
    const delOk = await store.deleteProfile(dupId);
    expect(delOk).toBe(true);
    expect(store.status.profiles).toHaveLength(1);
    expect(store.status.featureBindings.peqAssistantProfileId).toBeNull();

    // 秒切内置离线规则引擎
    const offlineOk = await store.activateProfile(null, null);
    expect(offlineOk).toBe(true);
    expect(store.isRemoteActive).toBe(false);
    expect(store.status.activeProviderKind).toBe('offline_rule');
    expect(store.status.activeModel).toBe(OFFLINE_RULE_MODEL_ID);

    store.destroy();
    peerStore.destroy();
  });

  it('在离线模式下支持桌宠互动、自然语言 8 段 PEQ 建议与只读诊断，且自动钳位预览频段', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new AiStore();
    await store.attachTransport(transport);

    const snap = await transport.getStudioSnapshot();
    const ctx = buildAcousticContextFromSnapshot(snap, 'zh-CN');

    const reply = await store.interactMascot({
      interaction: 'pat',
      context: ctx,
      allowFallback: true,
    });
    expect(reply).not.toBeNull();
    expect(reply?.source).toBe('local_rule_fallback');
    expect(reply?.text).not.toMatch(/[!！]/);

    const suggestion = await store.suggestPeq({
      prompt: '低频收敛、人声更靠前、高频柔和耐听',
      context: ctx,
      allowFallback: true,
    });
    expect(suggestion).not.toBeNull();
    expect(suggestion?.bands).toHaveLength(8);
    expect((suggestion?.recommendedPreGainDb ?? 1) <= 0).toBe(true);

    const previewBands = toPreviewPeqBands(suggestion?.bands ?? []);
    expect(previewBands).toHaveLength(8);
    for (const band of previewBands) {
      expect(band.freq_hz).toBeGreaterThanOrEqual(20);
      expect(band.freq_hz).toBeLessThanOrEqual(20_000);
      expect(band.gain_db).toBeGreaterThanOrEqual(-12);
      expect(band.gain_db).toBeLessThanOrEqual(12);
      expect(band.q).toBeGreaterThanOrEqual(0.3);
      expect(band.q).toBeLessThanOrEqual(10);
    }

    const summary = summarizePeqBandsForAi(previewBands);
    expect(summary).not.toBeNull();

    const advice = await store.diagnoseIssue({
      symptom: '没有声音',
      context: ctx,
      allowFallback: true,
    });
    expect(advice).not.toBeNull();
    expect((advice?.steps.length ?? 0) > 0).toBe(true);
  });

  it('禁止在 URL query string 中拼接密钥，且参数错误时透明写入 lastError 绝不静默吞错', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new AiStore();
    await store.attachTransport(transport);

    const badScheme = await store.upsertProfile({
      name: 'Invalid Scheme',
      providerKind: 'openai_chat_completions',
      baseUrl: 'ftp://invalid.example',
      model: 'gpt-4.1-mini',
      availableModels: ['gpt-4.1-mini'],
      timeoutMs: 15_000,
    });
    expect(badScheme).toBeNull();
    expect(store.lastError?.code).toBe('INVALID_ARGS');

    const badQueryKey = await store.upsertProfile({
      name: 'Leaky Gemini',
      providerKind: 'google_gemini',
      baseUrl: 'https://generativelanguage.googleapis.com/v1beta?key=secret',
      model: 'gemini-2.5-flash',
      availableModels: ['gemini-2.5-flash'],
      timeoutMs: 15_000,
    });
    expect(badQueryKey).toBeNull();
    expect(store.lastError?.code).toBe('INVALID_ARGS');
  });
});

import { describe, expect, it } from 'vitest';
import { MockStudioTransport } from '../mock-transport';
import {
  AiStore,
  buildAcousticContextFromSnapshot,
  summarizePeqBandsForAi,
  toPreviewPeqBands,
} from '../stores/ai.svelte';

describe('AiStore 与前端 AI 基座契约', () => {
  it('支持保存脱敏 API Key、清除密钥与连通性测试，且永不回传明文密钥', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new AiStore();

    const initial = await store.attachTransport(transport);
    expect(initial).not.toBeNull();
    expect(store.status.enabled).toBe(false);
    expect(store.status.hasApiKey).toBe(false);

    const saved = await store.saveConfig({
      enabled: true,
      providerKind: 'openai_compatible',
      baseUrl: 'http://127.0.0.1:11434/v1',
      model: 'qwen2.5:7b',
      timeoutMs: 12_000,
      enableMascotChat: true,
      enablePeqAssistant: true,
      enableDiagnostics: true,
      apiKey: 'sk-frontend-secret-7788',
      clearApiKey: false,
    });
    expect(saved).toBe(true);
    expect(store.status.hasApiKey).toBe(true);
    expect(store.status.apiKeyMask).toBe('****7788');
    expect(JSON.stringify(store.status)).not.toContain('sk-frontend-secret');

    const conn = await store.testConnection();
    expect(conn?.ok).toBe(true);
    expect(conn?.modelEcho).toBe('qwen2.5:7b');

    const cleared = await store.saveConfig({
      enabled: false,
      providerKind: 'offline_rule',
      baseUrl: '',
      model: 'mm3a-rule-v1',
      timeoutMs: 15_000,
      enableMascotChat: true,
      enablePeqAssistant: true,
      enableDiagnostics: true,
      apiKey: null,
      clearApiKey: true,
    });
    expect(cleared).toBe(true);
    expect(store.status.hasApiKey).toBe(false);
    expect(store.status.apiKeyMask).toBeNull();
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

  it('远端或参数错误时透明写入 lastError 绝不静默吞错', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new AiStore();
    await store.attachTransport(transport);

    const ok = await store.saveConfig({
      enabled: true,
      providerKind: 'openai_compatible',
      baseUrl: 'ftp://invalid.example',
      model: 'gpt-4o-mini',
      timeoutMs: 15_000,
      enableMascotChat: true,
      enablePeqAssistant: true,
      enableDiagnostics: true,
    });
    expect(ok).toBe(false);
    expect(store.lastError?.code).toBe('INVALID_ARGS');
  });
});

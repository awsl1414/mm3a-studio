import { afterEach, describe, expect, it } from 'vitest';
import { BOOT_HINT_STORAGE_KEY } from '../boot-hint';
import { FOT_CONSTANTS } from '../constants';
import {
  DEV_FESTIVAL_CLOCK_PRESETS,
  DEV_PLATFORM_PRESETS,
  DevLabEngine,
  detectPlaintextSecrets,
  redactDebugPayload,
} from '../dev/dev-lab-engine.svelte';
import { REDACTED_PLACEHOLDER } from '../dev/redact';
import { ALL_FESTIVAL_IDS, resolveFestivalId } from '../easter-eggs';
import { I18nStore } from '../i18n';
import { MASCOT_DEPARTURE_REASONS, MASCOT_RETURN_REASONS } from '../mascot-pet-machine';
import { MockStudioTransport } from '../mock-transport';
import {
  AiStore,
  AmbientStore,
  DeviceStore,
  LogsStore,
  MascotStore,
  OtaStore,
  ThemeStore,
  ToastStore,
} from '../stores';
import type { CommandError } from '../types';

async function createBoundEngine() {
  const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
  const logsStore = new LogsStore();
  const toastStore = new ToastStore();
  const otaStore = new OtaStore();
  const i18nStore = new I18nStore();
  const themeStore = new ThemeStore({ logs: logsStore, i18n: i18nStore });
  const ambientStore = new AmbientStore({ themeStore, logs: logsStore });
  const mascotStore = new MascotStore({ themeStore });
  const aiStore = new AiStore({ logs: logsStore });
  const deviceStore = new DeviceStore({
    transport: mock,
    logs: logsStore,
    toast: toastStore,
    onPreferencesSynced: (prefs) => themeStore.applyPreferences(prefs),
    onOtaStatusSynced: (ota) => otaStore.syncOtaStatus(ota),
  });

  await deviceStore.init();
  await themeStore.attachTransport(mock);
  await mascotStore.attachTransport(mock);
  await aiStore.attachTransport(mock);

  const engine = new DevLabEngine({
    deviceStore,
    otaStore,
    themeStore,
    ambientStore,
    mascotStore,
    aiStore,
    toastStore,
    logsStore,
  });

  return {
    engine,
    mock,
    logsStore,
    toastStore,
    otaStore,
    themeStore,
    ambientStore,
    mascotStore,
    aiStore,
    deviceStore,
    cleanup() {
      engine.destroy();
      deviceStore.destroy();
      themeStore.destroy();
      ambientStore.destroy();
      mascotStore.destroy();
      otaStore.destroy();
      toastStore.destroy();
      aiStore.destroy();
      mock.dispose();
    },
  };
}

let activeCleanup: (() => void) | null = null;

afterEach(() => {
  activeCleanup?.();
  activeCleanup = null;
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
    delete document.documentElement.dataset.devReducedMotion;
  }
});

describe('dev-lab-engine 虚拟时钟覆写与还原', () => {
  it('覆盖全部 15 个节日预设并精准命中 resolveFestivalId，同时支持时段预设与还原', async () => {
    const ctx = await createBoundEngine();
    activeCleanup = ctx.cleanup;
    const { engine, themeStore, ambientStore } = ctx;

    expect(DEV_FESTIVAL_CLOCK_PRESETS).toHaveLength(ALL_FESTIVAL_IDS.length);
    for (const preset of DEV_FESTIVAL_CLOCK_PRESETS) {
      const effective = engine.applyClockPreset(preset.id);
      expect(resolveFestivalId(effective)).toBe(preset.id);
      expect(engine.getEffectiveNow().getTime()).toBe(effective.getTime());
      expect(ambientStore.activeFestival).toBe(preset.id);
    }

    const lateNight = engine.applyClockPreset('late-night');
    expect(lateNight.getHours()).toBe(1);
    expect(lateNight.getMinutes()).toBe(30);
    expect(themeStore.temporalGreetingId).toBe('late-night');

    const earlyMorning = engine.applyClockPreset('early-morning');
    expect(earlyMorning.getHours()).toBe(7);
    expect(earlyMorning.getMinutes()).toBe(30);

    const afternoon = engine.applyClockPreset('afternoon');
    expect(afternoon.getHours()).toBe(14);
    expect(afternoon.getMinutes()).toBe(0);

    const customDate = engine.setClockDateAndHour('2026-05-20', 13, 14);
    expect(customDate.getFullYear()).toBe(2026);
    expect(customDate.getMonth()).toBe(4);
    expect(customDate.getDate()).toBe(20);
    expect(customDate.getHours()).toBe(13);
    expect(customDate.getMinutes()).toBe(14);
    expect(resolveFestivalId(engine.getEffectiveNow())).toBe('520-day');

    engine.resetClock();
    expect(engine.clockOverrideMs).toBeNull();
    expect(engine.clockPresetId).toBeNull();
    expect(Math.abs(engine.getEffectiveNow().getTime() - Date.now())).toBeLessThan(5_000);
  });
});

describe('dev-lab-engine 复合场景注入与 Snapshot Diff', () => {
  it('一次性声明式注入全部场景维度并生成精确 before/after/diff', async () => {
    const ctx = await createBoundEngine();
    activeCleanup = ctx.cleanup;
    const { engine, deviceStore, ambientStore, themeStore, otaStore } = ctx;

    const result = engine.applyScenario({
      track: 'V2Full',
      transportMode: 'ble',
      online: true,
      peqBandCount: 18,
      platformOverride: 'ios-mobile',
      festivalId: 'spring-festival',
      ambientEffect: 'snowfall',
      ambientIntensity: 'vivid',
      virtualVuLevel: 0.72,
      otaDryRunPhase: 'streaming_50',
      reducedMotionOverride: true,
      themeOverride: 'vdsf-overdrive',
      systemSchemeOverride: 'dark',
    });

    expect(result.ok).toBe(true);
    expect(result.changedFields).toContain('transportMode');
    expect(result.changedFields).toContain('peqBandCount');
    expect(result.changedFields).toContain('platformPreset');
    expect(result.changedFields).toContain('festivalId');
    expect(result.changedFields).toContain('ambientEffect');
    expect(result.changedFields).toContain('virtualVuLevel');
    expect(result.changedFields).toContain('otaDryRunPhase');
    expect(result.changedFields).toContain('reducedMotionOverride');
    expect(result.changedFields).toContain('themeOverride');
    expect(result.changedFields).toContain('systemSchemeOverride');

    expect(deviceStore.snapshot.peqBands).toHaveLength(18);
    expect(deviceStore.snapshot.platform.os).toBe('ios');
    expect(deviceStore.snapshot.platform.isMobile).toBe(true);
    expect(deviceStore.snapshot.platform.supportsUsbHid).toBe(false);
    expect(deviceStore.snapshot.platform.supportsBle).toBe(true);
    expect(deviceStore.snapshot.vu?.left_peak).toBeCloseTo(0.72, 2);
    expect(ambientStore.effect).toBe('snowfall');
    expect(ambientStore.intensity).toBe('vivid');
    expect(ambientStore.previewFestivalOverride).toBe('spring-festival');
    expect(themeStore.theme).toBe('vdsf-overdrive');
    expect(themeStore.overdriveUnlocked).toBe(true);
    expect(otaStore.otaProgress.phase).toBe('streaming');
    expect(otaStore.otaProgress.blocksSent).toBe(Math.floor(FOT_CONSTANTS.BLOCKS / 2));

    // 校验全部 6 个平台预设均能正确注入
    for (const preset of DEV_PLATFORM_PRESETS) {
      const r = engine.applyScenario({ platformOverride: preset.id });
      expect(r.after.platformOs).toBe(preset.capabilities.os);
      expect(r.after.platformIsMobile).toBe(preset.capabilities.isMobile);
    }

    // 一键还原全部覆写
    const resetSummary = engine.resetAll();
    expect(resetSummary.clockOverridden).toBe(false);
    expect(resetSummary.platformPreset).toBeNull();
    expect(resetSummary.virtualVuLevel).toBeNull();
    expect(resetSummary.otaDryRunPhase).toBe('idle');
    expect(resetSummary.reducedMotionOverride).toBeNull();
    expect(resetSummary.peqBandCount).toBe(8);
  });
});

describe('dev-lab-engine 全 8 类事件触发器', () => {
  it('支持节日空投/烟花、5 离位/5 归位桌宠、秘密口令、VDSF、通知、Toast、故障、OTA Dry-Run、AI 与存储 GC', async () => {
    const ctx = await createBoundEngine();
    activeCleanup = ctx.cleanup;
    const {
      engine,
      ambientStore,
      mascotStore,
      toastStore,
      deviceStore,
      otaStore,
      aiStore,
      themeStore,
    } = ctx;

    // 1. 节日空投 & 烟花
    const dropRes = await engine.triggerAction('festival_drop', {
      festivalId: 'mid-autumn',
      count: 6,
    });
    expect(dropRes.ok).toBe(true);
    expect(ambientStore.fallingDrops.length).toBeGreaterThanOrEqual(6);

    const fwRes = await engine.triggerAction('fireworks', {
      variant: 'festival',
      festivalId: 'mid-autumn',
    });
    expect(fwRes.ok).toBe(true);
    expect(ambientStore.pendingBurst?.variant).toBe('festival');

    // 2. 全部 5 种米娅离位 & 5 种归位剧情演出
    for (const reason of MASCOT_DEPARTURE_REASONS) {
      const dep = await engine.triggerAction('mascot_departure', { reason });
      expect(dep.ok).toBe(true);
      expect(mascotStore.departureReason).toBe(reason);
    }
    for (const reason of MASCOT_RETURN_REASONS) {
      const ret = await engine.triggerAction('mascot_return', { reason });
      expect(ret.ok).toBe(true);
      expect(mascotStore.returnReason).toBe(reason);
    }
    const exprRes = await engine.triggerAction('mascot_expression', {
      expression: 'listening',
      pose: 'listen_groove',
      tap: true,
    });
    expect(exprRes.ok).toBe(true);
    expect(engine.mascotExpressionOverride).toBe('listening');
    expect(mascotStore.tapActive).toBe(true);

    // 3. 秘密口令与 VDSF 解锁/重置
    for (const keyword of ['konami', 'snow', 'xmas', 'sakura'] as const) {
      const kwRes = await engine.triggerAction('secret_keyword', { keyword });
      expect(kwRes.ok).toBe(true);
    }
    const vdsfReset = await engine.triggerAction('vdsf_overdrive', { mode: 'reset' });
    expect(vdsfReset.ok).toBe(true);
    expect(themeStore.overdriveUnlocked).toBe(false);

    // 4. 系统通知 & Toast 队列压测
    const notifRes = await engine.triggerAction('system_notification', {
      category: 'deviceEvents',
    });
    expect(notifRes.ok).toBe(true);

    const toastRes = await engine.triggerAction('toast_stress', { count: 5 });
    expect(toastRes.ok).toBe(true);
    expect(toastStore.items.length).toBeGreaterThan(0);

    // 5. 硬件故障模拟（Flash 保护 / HID 冲突 / 休眠唤醒重连 / 清除）
    const flashFault = await engine.triggerAction('hardware_fault', { fault: 'flash_protection' });
    expect(flashFault.ok).toBe(true);
    expect(deviceStore.lastError?.code).toBe('FLASH_PROTECTION_BLOCKED');

    const hidFault = await engine.triggerAction('hardware_fault', { fault: 'hid_collision' });
    expect(hidFault.ok).toBe(true);
    expect(deviceStore.lastError?.code).toBe('PROTOCOL_ERROR');

    const wakeFault = await engine.triggerAction('hardware_fault', { fault: 'wake_reconnect' });
    expect(wakeFault.ok).toBe(true);
    expect(deviceStore.powerLifecycle?.lastEvent).toBe('did_wake');

    await engine.triggerAction('hardware_fault', { fault: 'clear' });
    expect(deviceStore.lastError).toBeNull();

    // 6. OTA Dry-Run 阶段瞬移
    const otaPreflight = await engine.triggerAction('ota_dry_run', { phase: 'preflight_failed' });
    expect(otaPreflight.ok).toBe(true);
    expect(otaPreflight.data?.dryRunOnly).toBe(true);
    expect(otaStore.preflight?.ready).toBe(false);

    await engine.triggerAction('ota_dry_run', { phase: 'final_ack_90_8b_ff' });
    expect(otaStore.otaProgress.blocksSent).toBe(FOT_CONSTANTS.BLOCKS);

    await engine.triggerAction('ota_dry_run', { phase: 'post_commit_hold' });
    expect(otaStore.otaProgress.phase).toBe('post_commit_hold');
    expect(otaStore.isPostCommitHolding).toBe(true);

    await engine.triggerAction('ota_dry_run', { phase: 'rollback_failed' });
    expect(otaStore.otaProgress.phase).toBe('failed');

    // 7. AI 响应模拟（成功 / 429 / 超时 / 401 / 降级离线）与社区边界态
    await engine.triggerAction('ai_simulate', {
      outcome: 'success',
      providerKind: 'anthropic_messages',
    });
    expect(aiStore.lastPeqSuggestion?.source).toBe('remote_llm');

    await engine.triggerAction('ai_simulate', {
      outcome: 'rate_limit_429',
      providerKind: 'openai_responses',
    });
    expect(aiStore.lastError?.details?.httpStatus).toBe(429);

    await engine.triggerAction('ai_simulate', {
      outcome: 'timeout',
      providerKind: 'google_gemini',
    });
    expect(aiStore.lastError?.details?.reason).toBe('ai_request_timeout');

    await engine.triggerAction('ai_simulate', {
      outcome: 'unauthorized_401',
      providerKind: 'openai_chat_completions',
    });
    expect(aiStore.lastError?.details?.httpStatus).toBe(401);

    await engine.triggerAction('ai_simulate', {
      outcome: 'offline_fallback',
      providerKind: 'openai_responses',
    });
    expect(aiStore.lastPeqSuggestion?.source).toBe('local_rule_fallback');

    await engine.triggerAction('community_boundary', { state: 'api_error' });
    expect(deviceStore.communityError).not.toBeNull();
    await engine.triggerAction('community_boundary', { state: 'ok' });
    expect(deviceStore.communityError).toBeNull();

    // 8. 存储维护 GC 演练与提示重置
    const gcRes = await engine.triggerAction('storage_maintenance', { mode: 'aggressive_gc' });
    expect(gcRes.ok).toBe(true);
    expect(engine.maintenanceReport?.dbIntegrityOk).toBe(true);

    themeStore.notifications = {
      ...themeStore.notifications,
      trayMinimizeHintShown: true,
      lastGreetingNoticeKey: '2026-12-25:christmas',
    };
    await engine.triggerAction('storage_maintenance', { mode: 'reset_prompts' });
    expect(themeStore.notifications.trayMinimizeHintShown).toBe(false);
    expect(themeStore.notifications.lastGreetingNoticeKey).toBeNull();
  });
});

describe('dev-lab-engine 强脱敏过滤器（redactDebugPayload）', () => {
  it('100% 脱敏所有敏感键名及内嵌 sk-proj / sk-ant / AIzaSy / Bearer 前缀，并保留 CommandError.code', () => {
    const syntheticApiKey = ['sk', 'ant', 'api03', 'SuperSecretValue998877'].join('-');
    const syntheticOpenAiKey = ['sk', 'proj', 'OpenAiSecretToken123456'].join('-');
    const syntheticGeminiKey = ['AIzaSy', 'B1234567890abcdefghijk'].join('');
    const syntheticBearer = ['Bearer ', 'eyJhbGciOiJIUzI1NiJ9.payload.signature'].join('');

    const rawPayload = {
      apiKey: syntheticApiKey,
      api_key: syntheticOpenAiKey,
      token: 'raw-session-token-xyz',
      password: 'plain-password-123',
      authorization: syntheticBearer,
      nested: {
        note: `Captured header: ${syntheticBearer} and key ${syntheticApiKey}`,
        geminiNote: `endpoint key=${syntheticGeminiKey}`,
        openaiNote: `fallback=${syntheticOpenAiKey}`,
        safeField: 'MM3A V2Full 96kHz PCM',
      },
      err: new Error(`Failed auth with ${syntheticGeminiKey}`),
      commandError: {
        code: 'FLASH_PROTECTION_BLOCKED',
        message: `Blocked while using ${syntheticBearer}`,
        recoverable: true,
      } satisfies CommandError,
    };

    const redacted = redactDebugPayload(rawPayload) as Record<string, unknown>;
    const serialized = JSON.stringify(redacted);

    expect(redacted.apiKey).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.api_key).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.token).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.password).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.authorization).toBe(REDACTED_PLACEHOLDER);

    const nested = redacted.nested as Record<string, string>;
    expect(nested.safeField).toBe('MM3A V2Full 96kHz PCM');
    expect(nested.note).toContain(REDACTED_PLACEHOLDER);
    expect(nested.geminiNote).toContain(REDACTED_PLACEHOLDER);
    expect(nested.openaiNote).toContain(REDACTED_PLACEHOLDER);

    expect(serialized).not.toContain('SuperSecretValue998877');
    expect(serialized).not.toContain('OpenAiSecretToken123456');
    expect(serialized).not.toContain('B1234567890abcdefghijk');
    expect(serialized).not.toContain('eyJhbGciOiJIUzI1NiJ9');
    expect(serialized).not.toContain('plain-password-123');
    expect(serialized).not.toContain('raw-session-token-xyz');

    expect((redacted.commandError as CommandError).code).toBe('FLASH_PROTECTION_BLOCKED');
    expect(detectPlaintextSecrets(serialized, 'test')).toHaveLength(0);
  });
});

describe('dev-lab-engine 运行时不变量自动体检器（runRuntimeInvariants）', () => {
  it('在干净态下全部 PASS，且精准拦截多余 localStorage 业务键、DOM/追踪密钥泄漏与水平溢出', () => {
    const engine = new DevLabEngine();

    // 1. 干净基线：仅允许 boot-hint 键
    const cleanReport = engine.runRuntimeInvariants({
      storageKeysProvider: () => [BOOT_HINT_STORAGE_KEY],
      errorCountOverride: 0,
      viewportOverride: { innerWidth: 1280, innerHeight: 800, scrollWidth: 1280 },
      extraPayloads: [{ status: 'healthy', track: 'V2Full' }],
    });
    expect(cleanReport.ok).toBe(true);
    expect(cleanReport.status).toBe('PASS');
    expect(cleanReport.failCount).toBe(0);

    // 2. 精准拦截非法 localStorage 业务键
    const badStorageReport = engine.runRuntimeInvariants({
      storageKeysProvider: () => [BOOT_HINT_STORAGE_KEY, 'mm3a-studio:peq-presets', 'ai-key'],
      errorCountOverride: 0,
      viewportOverride: { innerWidth: 1280, innerHeight: 800, scrollWidth: 1280 },
    });
    expect(badStorageReport.ok).toBe(false);
    const storageCheck = badStorageReport.checks.find((c) => c.id === 'local_storage_audit');
    expect(storageCheck?.status).toBe('FAIL');
    expect(storageCheck?.details.unexpectedKeys).toEqual(['mm3a-studio:peq-presets', 'ai-key']);

    // 3. 精准拦截 DOM 文本与追踪快照中的明文密钥泄漏
    const syntheticLeak = ['sk', 'ant', 'leak9876543210'].join('-');
    const syntheticGoogle = ['AIzaSy', 'LeakTest987654321'].join('');
    if (typeof document !== 'undefined') {
      const div = document.createElement('div');
      div.textContent = `Debug leaked token: ${syntheticLeak}`;
      document.body.appendChild(div);
    }

    const leakReport = engine.runRuntimeInvariants({
      storageKeysProvider: () => [BOOT_HINT_STORAGE_KEY],
      errorCountOverride: 2,
      viewportOverride: { innerWidth: 920, innerHeight: 620, scrollWidth: 1040 },
      extraPayloads: [{ rawHeader: `Authorization: ${syntheticGoogle}` }],
    });
    expect(leakReport.ok).toBe(false);
    expect(leakReport.checks.find((c) => c.id === 'console_and_rejection_errors')?.status).toBe(
      'FAIL',
    );
    expect(leakReport.checks.find((c) => c.id === 'horizontal_overflow')?.status).toBe('FAIL');
    expect(leakReport.checks.find((c) => c.id === 'secret_leak_audit')?.status).toBe('FAIL');

    engine.destroy();
  });
});

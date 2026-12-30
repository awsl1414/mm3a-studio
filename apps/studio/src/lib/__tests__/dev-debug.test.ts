import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  DEV_SCENARIO_IDS,
  DEV_SCENARIOS,
  DevBridgeClient,
  installStudioDevHarness,
  parseDevQuery,
  REDACTED_PLACEHOLDER,
  redactValue,
  TracingStudioTransport,
} from '../dev';
import { I18nStore } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import {
  AutomationStore,
  DeviceStore,
  LogsStore,
  mountStudioStores,
  OtaStore,
  ThemeStore,
  unmountStudioStores,
} from '../stores';
import type { CommandError } from '../types';

class FakeBroadcastChannel {
  static channels = new Map<string, Set<FakeBroadcastChannel>>();
  readonly name: string;
  onmessage: ((ev: MessageEvent<unknown>) => void) | null = null;
  closed = false;
  postedCount = 0;

  constructor(name: string) {
    this.name = name;
    let peers = FakeBroadcastChannel.channels.get(name);
    if (!peers) {
      peers = new Set();
      FakeBroadcastChannel.channels.set(name, peers);
    }
    peers.add(this);
  }

  postMessage(message: unknown): void {
    if (this.closed) {
      throw new Error('Channel closed');
    }
    this.postedCount += 1;
    const peers = FakeBroadcastChannel.channels.get(this.name);
    if (!peers) return;
    for (const peer of peers) {
      if (peer === this || peer.closed) continue;
      peer.onmessage?.({ data: structuredClone(message) } as MessageEvent<unknown>);
    }
  }

  close(): void {
    this.closed = true;
    FakeBroadcastChannel.channels.get(this.name)?.delete(this);
  }

  static reset(): void {
    FakeBroadcastChannel.channels.clear();
  }
}

async function createTestHarness(querySearch = '') {
  const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
  const bridge = new DevBridgeClient({ enabled: false });
  const tracing = new TracingStudioTransport(mock, { bridge });
  const logsStore = new LogsStore();
  const otaStore = new OtaStore();
  const automationStore = new AutomationStore();
  const i18nStore = new I18nStore();
  const themeStore = new ThemeStore({ logs: logsStore, i18n: i18nStore });
  i18nStore.setLocaleChangeHandler((next) => themeStore.setLocale(next));
  const deviceStore = new DeviceStore({
    transport: tracing,
    logs: logsStore,
    onPreferencesSynced: (prefs) => themeStore.applyPreferences(prefs),
    onOtaStatusSynced: (ota) => otaStore.syncOtaStatus(ota),
  });

  await deviceStore.init();
  await themeStore.attachTransport(tracing);

  const handle = installStudioDevHarness({
    windowKind: 'main',
    transport: tracing,
    deviceStore,
    otaStore,
    themeStore,
    logsStore,
    automationStore,
    i18nStore,
    querySearch,
  });
  await handle.api.ready();

  return {
    mock,
    tracing,
    logsStore,
    otaStore,
    automationStore,
    i18nStore,
    themeStore,
    deviceStore,
    handle,
    cleanup() {
      handle.destroy();
      deviceStore.destroy();
      themeStore.destroy();
      otaStore.destroy();
    },
  };
}

afterEach(() => {
  unmountStudioStores();
  FakeBroadcastChannel.reset();
  vi.restoreAllMocks();
});

describe('dev/redact 递归脱敏与安全截断', () => {
  it('强制脱敏全部敏感凭据键并保留合法 CommandError.code', () => {
    const input = {
      account: 'user@example.com',
      secret: 'top-secret-123',
      password: 'my-password',
      code: '998877',
      token: 'tok-abc',
      authorization: 'Bearer jwt.payload.sig',
      accessToken: 'acc-111',
      refreshToken: 'ref-222',
      nested: {
        clientSecret: 'nested-secret',
        authHeader: { Authorization: 'Basic dXNlcjpwYXNz' },
      },
      commandError: {
        code: 'PROTOCOL_ERROR',
        message: 'HID collision',
        recoverable: true,
        details: { reason: 'hid_command_collision' },
      } satisfies CommandError,
    };

    const redacted = redactValue(input) as Record<string, unknown>;
    expect(redacted.account).toBe('user@example.com');
    expect(redacted.secret).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.password).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.code).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.token).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.authorization).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.accessToken).toBe(REDACTED_PLACEHOLDER);
    expect(redacted.refreshToken).toBe(REDACTED_PLACEHOLDER);
    expect((redacted.nested as Record<string, unknown>).clientSecret).toBe(REDACTED_PLACEHOLDER);
    expect(
      ((redacted.nested as Record<string, unknown>).authHeader as Record<string, unknown>)
        .Authorization,
    ).toBe(REDACTED_PLACEHOLDER);
    expect((redacted.commandError as CommandError).code).toBe('PROTOCOL_ERROR');
  });

  it('截断超大字符串、大数组、循环引用与二进制缓冲', () => {
    const circular: Record<string, unknown> = { label: 'loop' };
    circular.self = circular;

    const result = redactValue(
      {
        hugeText: 'a'.repeat(1_000),
        hugeList: Array.from({ length: 80 }, (_, idx) => idx),
        circular,
        bytes: new Uint8Array(64),
      },
      { maxStringLength: 32, maxArrayLength: 5 },
    ) as Record<string, unknown>;

    expect(String(result.hugeText)).toContain('truncated 1000 chars');
    const list = result.hugeList as unknown[];
    expect(list).toHaveLength(6);
    expect(list[5]).toBe('[+75 more items]');
    expect((result.circular as Record<string, unknown>).self).toBe('[Circular]');
    expect(result.bytes).toBe('[Binary 64 bytes]');
  });
});

describe('dev/scenarios URL Query 引导解析', () => {
  it('正确解析 scenario/track/locale/theme/view/latency/bridge 参数并忽略非法值', () => {
    const parsed = parseDevQuery(
      '?scenario=stock-125&track=V2Debug&locale=en-US&theme=sakura-sky&view=firmware&latency=45&bridge=0',
    );
    expect(parsed).toEqual({
      scenario: 'stock-125',
      track: 'V2Debug',
      locale: 'en-US',
      theme: 'sakura-sky',
      view: 'firmware',
      latencyMs: 45,
      bridgeEnabled: false,
    });

    const fallback = parseDevQuery(
      '?scenario=unknown&track=BadTrack&locale=fr-FR&theme=bad&view=nope&latency=-10&bridge=false',
    );
    expect(fallback).toEqual({
      scenario: undefined,
      track: undefined,
      locale: undefined,
      theme: undefined,
      view: undefined,
      latencyMs: 0,
      bridgeEnabled: false,
    });

    const defaults = parseDevQuery('');
    expect(defaults.latencyMs).toBe(0);
    expect(defaults.bridgeEnabled).toBe(true);
  });
});

describe('MockStudioTransport 增强能力与 BroadcastChannel 防环回同步', () => {
  it('支持离线切换、过期快照推送、故障注入、延迟模拟与 OTA 阶段推进', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const receivedRevisions: number[] = [];
    const unsub = await mock.subscribeSnapshot((snap) => receivedRevisions.push(snap.revision));

    const offSnap = mock.setDisconnected(true);
    expect(offSnap.connected).toBe(false);
    expect(offSnap.stream.transport).toBe('OFFLINE');

    const stale = mock.emitStaleSnapshot();
    expect(stale.revision).toBeLessThan(offSnap.revision);

    const otaStreaming = mock.setMockOtaPhase('streaming');
    expect(otaStreaming.ota.phase).toBe('streaming');
    expect(otaStreaming.ota.blocksSent).toBe(837);

    const customErr: CommandError = {
      code: 'TRANSPORT_IO',
      message: 'Injected HID write failure',
      recoverable: true,
      details: { reason: 'transport_io' },
    };
    mock.injectNextError('setMasterVolume', customErr);
    await expect(mock.setMasterVolume(10)).rejects.toMatchObject({ code: 'TRANSPORT_IO' });

    // 一次性错误消费后，下一次正常执行
    const okSnap = await mock.setMasterVolume(10);
    expect(okSnap.masterVolume).toBe(10);

    // 通配符错误注入与清除
    mock.injectNextError('*', customErr);
    mock.clearInjectedErrors();
    await expect(mock.getStudioSnapshot()).resolves.toMatchObject({ masterVolume: 10 });

    // 延迟模拟
    mock.setSimulatedLatencyMs(15);
    const t0 = Date.now();
    await mock.getStudioSnapshot();
    expect(Date.now() - t0).toBeGreaterThanOrEqual(10);

    expect(receivedRevisions.length).toBeGreaterThanOrEqual(3);
    unsub();
    mock.dispose();
  });

  it('跨标签页 BroadcastChannel 同步 snapshot/preferences/navigate 且无环回广播风暴', async () => {
    const originalBC = globalThis.BroadcastChannel;
    globalThis.BroadcastChannel = FakeBroadcastChannel as unknown as typeof BroadcastChannel;
    try {
      const mainMock = new MockStudioTransport('V2Full', {
        enableBroadcastChannel: true,
        channelName: 'test-mm3a-bus',
      });
      const trayMock = new MockStudioTransport('V2Full', {
        enableBroadcastChannel: true,
        channelName: 'test-mm3a-bus',
      });

      const mainSnaps: number[] = [];
      const traySnaps: number[] = [];
      const mainNavs: string[] = [];
      const trayPrefs: string[] = [];

      await mainMock.subscribeSnapshot((s) => mainSnaps.push(s.masterVolume));
      await trayMock.subscribeSnapshot((s) => traySnaps.push(s.masterVolume));
      await mainMock.subscribeNavigate((tab) => mainNavs.push(tab));
      await trayMock.subscribePreferences((p) => trayPrefs.push(p.theme));

      // 主窗口调整音量 -> 仅广播一次至托盘窗口，托盘不反向回环
      await mainMock.setMasterVolume(13);
      expect(mainSnaps).toEqual([13]);
      expect(traySnaps).toEqual([13]);

      // 主窗口切换主题 -> 托盘收到偏好事件且无回环
      const snap = await mainMock.getStudioSnapshot();
      await mainMock.setVisualPreferences({ ...snap.preferences, theme: 'starlight-monitor' });
      expect(trayPrefs).toEqual(['starlight-monitor']);

      // 托盘导航主窗口 -> 主窗口收到 navigate 事件
      await trayMock.focusMainWindowTab('settings');
      expect(mainNavs).toEqual(['settings']);

      const peers = FakeBroadcastChannel.channels.get('test-mm3a-bus');
      expect(peers?.size).toBe(2);
      const totalPosts = [...(peers ?? [])].reduce((acc, ch) => acc + ch.postedCount, 0);
      // 1 次 setMasterVolume(snapshot) + 1 次 setVisualPreferences(snapshot + prefs) + 1 次 navigate = 4 次单向投递
      expect(totalPosts).toBe(4);

      mainMock.dispose();
      trayMock.dispose();
      expect(FakeBroadcastChannel.channels.get('test-mm3a-bus')?.size ?? 0).toBe(0);
    } finally {
      globalThis.BroadcastChannel = originalBC;
    }
  });
});

describe('TracingStudioTransport 追踪、脱敏、装饰器级故障注入与 Bridge 降级', () => {
  it('记录 IPC/事件追踪、自动脱敏敏感参数并支持独立故障注入与过滤查询', async () => {
    const fetchCalls: Array<{ url: string; body: string }> = [];
    const bridge = new DevBridgeClient({
      enabled: true,
      flushIntervalMs: 10,
      fetchFn: async (input, init) => {
        fetchCalls.push({ url: String(input), body: String(init?.body ?? '') });
        return new Response(null, { status: 204 });
      },
    });
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const tracing = new TracingStudioTransport(mock, { maxEntries: 5, bridge });

    const unsubSnap = await tracing.subscribeSnapshot(() => undefined);
    const unsubNav = await tracing.subscribeNavigate(() => undefined);

    await tracing.getStudioSnapshot();
    await tracing.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'tester@example.com',
      secret: 'super-secret-pass',
    });
    await tracing.setMasterVolume(12);
    mock.emitExternalNavigate('firmware');

    tracing.injectError('setMute', {
      code: 'PROTOCOL_ERROR',
      message: 'Injected decorator fault',
      recoverable: true,
      details: { reason: 'hid_command_collision' },
    });
    await expect(tracing.setMute(true)).rejects.toMatchObject({ code: 'PROTOCOL_ERROR' });

    // 验证环形缓冲最大容量限制（5 条）与脱敏结果
    const allEntries = tracing.getTrace();
    expect(allEntries.length).toBeLessThanOrEqual(5);
    const errEntries = tracing.getTrace({ onlyErrors: true });
    expect(errEntries).toHaveLength(1);
    expect(errEntries[0].method).toBe('setMute');
    expect(errEntries[0].errorCode).toBe('PROTOCOL_ERROR');
    expect(errEntries[0].errorReason).toBe('hid_command_collision');

    const eventEntries = tracing.getTrace({ kind: 'event' });
    expect(eventEntries.length).toBeGreaterThanOrEqual(1);

    await bridge.flush();
    expect(fetchCalls.length).toBeGreaterThanOrEqual(1);
    const parsedBridgePayload = JSON.parse(fetchCalls[0].body) as {
      windowKind: string;
      events: Array<{ kind: string; timestamp: string; data: unknown }>;
    };
    expect(['main', 'popover']).toContain(parsedBridgePayload.windowKind);
    expect(Array.isArray(parsedBridgePayload.events)).toBe(true);
    expect(parsedBridgePayload.events[0]).toHaveProperty('data');
    const combinedBridgeBody = fetchCalls.map((c) => c.body).join('\n');
    expect(combinedBridgeBody).not.toContain('super-secret-pass');
    expect(combinedBridgeBody).toContain(REDACTED_PLACEHOLDER);

    unsubSnap();
    unsubNav();
    tracing.dispose();
  });

  it('DevBridgeClient 遇到网络异常或 404 时静默降级停止，不抛错也不输出 console.error', async () => {
    const errorSpy = vi.spyOn(console, 'error');
    const failingFetch = vi.fn<typeof fetch>().mockRejectedValue(new Error('ECONNREFUSED'));
    const bridge = new DevBridgeClient({
      enabled: true,
      fetchFn: failingFetch,
    });

    bridge.enqueue({
      kind: 'ipc',
      timestamp: new Date().toISOString(),
      data: { method: 'getStudioSnapshot' },
    });
    await bridge.flush();

    expect(bridge.isDisabled()).toBe(true);
    expect(failingFetch).toHaveBeenCalledTimes(1);
    expect(errorSpy).not.toHaveBeenCalled();

    // 降级后后续事件不再发起请求
    bridge.enqueue({
      kind: 'ipc',
      timestamp: new Date().toISOString(),
      data: { method: 'setMasterVolume' },
    });
    await bridge.flush();
    expect(failingFetch).toHaveBeenCalledTimes(1);
  });
});

describe('window.__MM3A_DEV__ 运行时调试句柄、11 场景切换与 DOM 巡检', () => {
  it('覆盖全部 11 个标准场景切换并验证各自核心状态不变量', async () => {
    const ctx = await createTestHarness();
    try {
      const dev = window.__MM3A_DEV__;
      expect(dev).toBeDefined();
      expect(dev?.version).toBe('1.0.0');
      expect(dev?.windowKind).toBe('main');

      const scenarios = dev?.listScenarios() ?? [];
      expect(scenarios).toHaveLength(11);
      expect(scenarios.map((s) => s.id)).toEqual([...DEV_SCENARIO_IDS]);

      for (const meta of DEV_SCENARIOS) {
        const res = await dev?.applyScenario(meta.id);
        expect(res?.ok).toBe(true);
        expect(res?.scenario).toBe(meta.id);
        expect(ctx.deviceStore.snapshot.connected).toBe(meta.connected);
        expect(ctx.deviceStore.snapshot.firmwareTrack).toBe(meta.track);

        if (meta.id === 'stock-125') {
          expect(ctx.deviceStore.showStockFlashGuard).toBe(true);
          expect(ctx.deviceStore.canControlMasterVolume).toBe(false);
        } else if (meta.id === 'v2-lite') {
          expect(ctx.deviceStore.isV2LiteUacVolumeOnly).toBe(true);
        } else if (meta.id === 'v2-debug') {
          expect(ctx.deviceStore.isDebugTrack).toBe(true);
        } else if (meta.id === 'offline') {
          expect(ctx.deviceStore.isOnline).toBe(false);
          expect(ctx.deviceStore.showStockFlashGuard).toBe(false);
        } else if (meta.id === 'linux-udev-denied') {
          expect(ctx.deviceStore.platform.os).toBe('linux');
          expect(ctx.deviceStore.linuxUsbPermission?.state).toBe('permission_denied');
        } else if (meta.id === 'community-error') {
          expect(ctx.deviceStore.isOnline).toBe(true);
          expect(ctx.deviceStore.communityError?.details?.scope).toBe('community');
          expect(ctx.deviceStore.lastError).toBeNull();
          expect(ctx.deviceStore.hardwareError).toBeNull();
          await expect(ctx.tracing.listCommunityPresets()).rejects.toMatchObject({
            details: { reason: 'community_api_error', scope: 'community' },
          });
        } else if (meta.id === 'ota-streaming') {
          expect(ctx.otaStore.otaProgress.phase).toBe('streaming');
          expect(ctx.otaStore.otaProgress.blocksSent).toBe(837);
          expect(ctx.otaStore.progressPercent).toBe(50);
        } else if (meta.id === 'ota-post-commit-hold') {
          expect(ctx.otaStore.otaProgress.phase).toBe('post_commit_hold');
          expect(ctx.otaStore.isPostCommitHolding).toBe(true);
        } else if (meta.id === 'ota-failed') {
          expect(ctx.otaStore.otaProgress.phase).toBe('failed');
          expect(ctx.otaStore.otaProgress.lastError).toBeTruthy();
        } else if (meta.id === 'hid-collision') {
          expect(ctx.deviceStore.isOnline).toBe(true);
          expect(ctx.deviceStore.hardwareError?.code).toBe('PROTOCOL_ERROR');
          expect(ctx.deviceStore.hardwareError?.details?.reason).toBe('hid_command_collision');
          await expect(ctx.tracing.setMasterVolume(8)).rejects.toMatchObject({
            code: 'PROTOCOL_ERROR',
            details: { reason: 'hid_command_collision' },
          });
        }
      }

      const unknown = await dev?.applyScenario('non-existent');
      expect(unknown?.ok).toBe(false);
    } finally {
      ctx.cleanup();
    }
  });

  it('支持 URL Query 引导、状态序列化、错误捕获、过期快照验证、DOM 巡检与干净卸载', async () => {
    const origError = console.error;
    const origWarn = console.warn;

    const ctx = await createTestHarness(
      '?scenario=v2-debug&locale=en-US&theme=sakura-sky&view=debug&latency=5',
    );
    try {
      const dev = window.__MM3A_DEV__;
      expect(dev).toBeDefined();
      expect(ctx.deviceStore.snapshot.firmwareTrack).toBe('V2Debug');
      expect(ctx.i18nStore.locale).toBe('en-US');
      expect(ctx.themeStore.theme).toBe('sakura-sky');
      expect(ctx.deviceStore.activeSection).toBe('debug');
      expect(ctx.tracing.getLatency()).toBe(5);

      // getState 可安全 JSON.stringify 且结构完整
      const state = dev?.getState();
      const serialized = JSON.stringify(state);
      expect(serialized).toContain('"activeSection":"debug"');
      expect(serialized).toContain('"locale":"en-US"');

      // 导航、语言、主题、Linux 权限与 OTA 阶段控制
      expect(dev?.navigate('firmware')).toEqual({ ok: true, activeSection: 'firmware' });
      expect(dev?.setLocale('zh-CN')).toEqual({ ok: true, locale: 'zh-CN' });
      expect(dev?.setTheme('vdsf-overdrive').ok).toBe(true);
      expect(dev?.emitNavigate('settings')).toEqual({ ok: true, activeSection: 'settings' });

      const linuxStatus = await dev?.setLinuxUsbPermission('permission_denied');
      expect(linuxStatus?.state).toBe('permission_denied');

      const otaRes = dev?.triggerOtaPhase('streaming');
      expect(otaRes?.ok).toBe(true);
      expect(otaRes?.ota.phase).toBe('streaming');

      // 推送过期快照验证 DeviceStore revision 去重
      const revBefore = ctx.deviceStore.snapshot.revision;
      const staleRes = dev?.emitStaleSnapshot();
      expect(staleRes?.ok).toBe(true);
      expect(staleRes?.emittedRevision).toBeLessThan(revBefore);
      expect(ctx.deviceStore.snapshot.revision).toBe(revBefore);

      // 捕获 console.warn / console.error 并脱敏敏感字段
      dev?.clearErrors();
      console.warn('probe warning', { token: 'secret-token-xyz' });
      const errors = dev?.getErrors() ?? [];
      expect(errors.some((e) => e.kind === 'console_warn')).toBe(true);
      expect(JSON.stringify(errors)).not.toContain('secret-token-xyz');
      expect(JSON.stringify(errors)).toContain(REDACTED_PLACEHOLDER);

      // DOM 巡检返回标准结构与 testIds
      const probe = document.createElement('div');
      probe.setAttribute('data-testid', 'dev-harness-probe');
      document.body.appendChild(probe);
      try {
        const dom = dev?.inspectDom();
        expect(dom?.testIds).toContain('dev-harness-probe');
        expect(dom?.documentLang).toBe('zh-CN');
        expect(typeof dom?.scroll.hasHorizontalOverflow).toBe('boolean');
        expect(dom?.cssVars).toHaveProperty('--color-studio-bg');
      } finally {
        probe.remove();
      }
    } finally {
      ctx.cleanup();
    }

    // 卸载后彻底恢复原生 console 并移除全局句柄
    expect(window.__MM3A_DEV__).toBeUndefined();
    expect(console.error).toBe(origError);
    expect(console.warn).toBe(origWarn);
  });

  it('mountStudioStores 在 DEV 环境后台自动挂载并在 unmountStudioStores 彻底卸载 __MM3A_DEV__', async () => {
    await mountStudioStores('main');
    await vi.waitFor(() => {
      expect(window.__MM3A_DEV__).toBeDefined();
    });
    expect(window.__MM3A_DEV__?.isPreview).toBe(true);
    await window.__MM3A_DEV__?.ready();

    const state = window.__MM3A_DEV__?.getState();
    expect(state?.windowKind).toBe('main');

    unmountStudioStores();
    expect(window.__MM3A_DEV__).toBeUndefined();
  });
});

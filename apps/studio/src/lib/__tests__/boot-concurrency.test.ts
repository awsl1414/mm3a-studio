import { afterEach, describe, expect, it, vi } from 'vitest';
import { AppShellController } from '../controllers/app-shell-controller.svelte';
import { MockStudioTransport } from '../mock-transport';
import {
  aiStore,
  automationStore,
  deviceStore,
  eqWorkbenchStore,
  glassStore,
  mascotStore,
  mountStudioStores,
  quickPeqStore,
  themeStore,
  unmountStudioStores,
} from '../stores';

// 单元测试聚焦 AppShellController 懒加载状态机，避免在并行全量校验高负载下现场编译整棵 Svelte/lucide 视图树触发超时
vi.mock('../../components/LightSleepView.svelte', () => ({
  default: function MockLightSleepView() {},
}));

interface Deferred<T = void> {
  promise: Promise<T>;
  resolve: (value: T | PromiseLike<T>) => void;
}

function createDeferred<T = void>(): Deferred<T> {
  let resolveFn: ((value: T | PromiseLike<T>) => void) | null = null;
  const promise = new Promise<T>((resolve) => {
    resolveFn = resolve;
  });
  return {
    promise,
    resolve: (value: T | PromiseLike<T>) => {
      resolveFn?.(value);
    },
  };
}

describe('冷启动首帧并发水合与非关键路径解耦', () => {
  afterEach(() => {
    unmountStudioStores();
    vi.restoreAllMocks();
  });

  it('main 窗口关键路径 Store 并发启动，且绝不等待慢速后台 Store 完成后才 resolve', async () => {
    const transport = new MockStudioTransport();
    vi.spyOn(deviceStore, 'init').mockResolvedValue(transport);

    const events: string[] = [];
    const themeGate = createDeferred<void>();
    const glassGate = createDeferred<void>();
    const mascotGate = createDeferred<void>();
    const quickPeqGate = createDeferred<void>();

    const automationGate = createDeferred<void>();
    const eqWorkbenchGate = createDeferred<void>();
    const aiGate = createDeferred<null>();

    vi.spyOn(themeStore, 'attachTransport').mockImplementation(() => {
      events.push('start:theme');
      return themeGate.promise.then(() => {
        events.push('done:theme');
      });
    });
    vi.spyOn(glassStore, 'attachTransport').mockImplementation(() => {
      events.push('start:glass');
      return glassGate.promise.then(() => {
        events.push('done:glass');
      });
    });
    vi.spyOn(mascotStore, 'attachTransport').mockImplementation(() => {
      events.push('start:mascot');
      return mascotGate.promise.then(() => {
        events.push('done:mascot');
      });
    });
    vi.spyOn(quickPeqStore, 'attachTransport').mockImplementation(() => {
      events.push('start:quickPeq');
      return quickPeqGate.promise.then(() => {
        events.push('done:quickPeq');
      });
    });

    vi.spyOn(automationStore, 'attachTransport').mockImplementation(() => {
      events.push('start:automation');
      return automationGate.promise.then(() => {
        events.push('done:automation');
      });
    });
    vi.spyOn(eqWorkbenchStore, 'attachTransport').mockImplementation(() => {
      events.push('start:eqWorkbench');
      return eqWorkbenchGate.promise.then(() => {
        events.push('done:eqWorkbench');
      });
    });
    vi.spyOn(aiStore, 'attachTransport').mockImplementation(() => {
      events.push('start:ai');
      return aiGate.promise.then((res) => {
        events.push('done:ai');
        return res;
      });
    });

    let mountResolved = false;
    const mountPromise = mountStudioStores('main').then(() => {
      mountResolved = true;
    });

    // 等微任务推进后，4 个首帧关键 Store 必须已全部同时进入执行态（真并发，而非串行瀑布）。
    await vi.waitFor(() => {
      expect(events).toEqual(['start:theme', 'start:glass', 'start:mascot', 'start:quickPeq']);
    });
    expect(mountResolved).toBe(false);

    // 逆序完成 4 个关键 Store，验证 mountStudioStores 立刻 resolve，不阻塞于慢速非关键 Store。
    quickPeqGate.resolve();
    mascotGate.resolve();
    glassGate.resolve();
    themeGate.resolve();

    await mountPromise;
    expect(mountResolved).toBe(true);

    // 非首屏 Store 已在后台并发启动，此时均尚未 resolve，但主挂载已经完成。
    expect(events).toContain('start:automation');
    expect(events).toContain('start:eqWorkbench');
    expect(events).toContain('start:ai');
    expect(events).not.toContain('done:automation');
    expect(events).not.toContain('done:eqWorkbench');
    expect(events).not.toContain('done:ai');

    // 释放后台 Store，确认其正常收尾。
    automationGate.resolve();
    eqWorkbenchGate.resolve();
    aiGate.resolve(null);
    await vi.waitFor(() => {
      expect(events).toContain('done:automation');
      expect(events).toContain('done:eqWorkbench');
      expect(events).toContain('done:ai');
    });
  });

  it('popover 与 mascot 窗口仅按各自最小关键路径并发水合', async () => {
    const transport = new MockStudioTransport();
    vi.spyOn(deviceStore, 'init').mockResolvedValue(transport);

    const glassSpy = vi.spyOn(glassStore, 'attachTransport').mockResolvedValue(undefined);
    const themeSpy = vi.spyOn(themeStore, 'attachTransport').mockResolvedValue(undefined);
    const mascotSpy = vi.spyOn(mascotStore, 'attachTransport').mockResolvedValue(undefined);
    const quickPeqSpy = vi.spyOn(quickPeqStore, 'attachTransport').mockResolvedValue(undefined);
    const eqSpy = vi.spyOn(eqWorkbenchStore, 'attachTransport').mockResolvedValue(undefined);
    const aiSpy = vi.spyOn(aiStore, 'attachTransport').mockResolvedValue(null);
    const automationGate = createDeferred<void>();
    const automationSpy = vi
      .spyOn(automationStore, 'attachTransport')
      .mockReturnValue(automationGate.promise);

    await mountStudioStores('popover');
    expect(themeSpy).toHaveBeenCalledTimes(1);
    expect(glassSpy).toHaveBeenCalledTimes(1);
    expect(mascotSpy).toHaveBeenCalledTimes(1);
    expect(quickPeqSpy).toHaveBeenCalledTimes(1);
    expect(eqSpy).not.toHaveBeenCalled();
    expect(aiSpy).not.toHaveBeenCalled();
    expect(automationSpy).toHaveBeenCalledTimes(1);
    automationGate.resolve();

    vi.clearAllMocks();
    vi.spyOn(deviceStore, 'init').mockResolvedValue(transport);
    await mountStudioStores('mascot');
    expect(themeSpy).toHaveBeenCalledTimes(1);
    expect(mascotSpy).toHaveBeenCalledTimes(1);
    expect(glassSpy).not.toHaveBeenCalled();
    expect(quickPeqSpy).not.toHaveBeenCalled();
    expect(eqSpy).not.toHaveBeenCalled();
    expect(aiSpy).not.toHaveBeenCalled();
    expect(automationSpy).not.toHaveBeenCalled();
  });

  it('后台非关键 Store 在 unmountStudioStores 之后才返回时会安全清理且不残留挂载态', async () => {
    const transport = new MockStudioTransport();
    vi.spyOn(deviceStore, 'init').mockResolvedValue(transport);
    vi.spyOn(themeStore, 'attachTransport').mockResolvedValue(undefined);
    vi.spyOn(glassStore, 'attachTransport').mockResolvedValue(undefined);
    vi.spyOn(mascotStore, 'attachTransport').mockResolvedValue(undefined);
    vi.spyOn(quickPeqStore, 'attachTransport').mockResolvedValue(undefined);

    const automationGate = createDeferred<void>();
    const eqGate = createDeferred<void>();
    const aiGate = createDeferred<null>();
    vi.spyOn(automationStore, 'attachTransport').mockReturnValue(automationGate.promise);
    vi.spyOn(eqWorkbenchStore, 'attachTransport').mockReturnValue(eqGate.promise);
    vi.spyOn(aiStore, 'attachTransport').mockReturnValue(aiGate.promise);

    const autoDestroySpy = vi.spyOn(automationStore, 'destroy');
    const eqDestroySpy = vi.spyOn(eqWorkbenchStore, 'destroy');
    const aiDestroySpy = vi.spyOn(aiStore, 'destroy');

    await mountStudioStores('main');
    unmountStudioStores();

    const beforeAuto = autoDestroySpy.mock.calls.length;
    const beforeEq = eqDestroySpy.mock.calls.length;
    const beforeAi = aiDestroySpy.mock.calls.length;

    automationGate.resolve();
    eqGate.resolve();
    aiGate.resolve(null);

    await vi.waitFor(() => {
      expect(autoDestroySpy.mock.calls.length).toBeGreaterThan(beforeAuto);
      expect(eqDestroySpy.mock.calls.length).toBeGreaterThan(beforeEq);
      expect(aiDestroySpy.mock.calls.length).toBeGreaterThan(beforeAi);
    });
  });

  it('AppShellController 初始零加载非首屏视图并在切换页签时按需加载', async () => {
    const shell = new AppShellController();
    expect(shell.LazyEqCommunityView).toBeNull();
    expect(shell.LazyLightSleepView).toBeNull();
    expect(shell.LazyFirmwareView).toBeNull();
    expect(shell.LazySettingsView).toBeNull();
    expect(shell.LazyMobileShell).toBeNull();
    expect(shell.mountedSections.console).toBe(true);
    expect(shell.mountedSections.light_sleep).toBe(false);

    shell.syncActiveSectionState('light_sleep');
    expect(shell.mountedSections.light_sleep).toBe(true);
    await shell.ensureSectionLoaded('light_sleep');
    expect(shell.LazyLightSleepView).not.toBeNull();
  });

  it('popover 冷启期间收到较新的 preferences-updated(rev=5) 时不被初始快照 S0(rev=2) 回滚', async () => {
    const transport = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const initialSnap = await transport.getStudioSnapshot();
    const s0Prefs = {
      ...initialSnap.preferences,
      theme: 'sakura-sky' as const,
      preferencesRevision: 2,
    };
    const p1Prefs = {
      ...s0Prefs,
      theme: 'starlight-monitor' as const,
      preferencesRevision: 5,
    };

    const broadcastHolder: { emit: ((prefs: typeof p1Prefs) => void) | null } = { emit: null };
    vi.spyOn(transport, 'subscribePreferences').mockImplementation(async (cb) => {
      broadcastHolder.emit = cb;
      return () => {
        broadcastHolder.emit = null;
      };
    });
    vi.spyOn(deviceStore, 'init').mockImplementation(async () => {
      deviceStore.snapshot = { ...initialSnap, preferences: s0Prefs };
      return transport;
    });

    const glassGate = createDeferred<void>();
    vi.spyOn(glassStore, 'attachTransport').mockReturnValue(glassGate.promise);
    vi.spyOn(mascotStore, 'attachTransport').mockResolvedValue(undefined);
    vi.spyOn(quickPeqStore, 'attachTransport').mockResolvedValue(undefined);
    vi.spyOn(automationStore, 'attachTransport').mockResolvedValue(undefined);

    const mountPromise = mountStudioStores('popover');
    await vi.waitFor(() => {
      expect(broadcastHolder.emit).not.toBeNull();
    });

    // 在关键水合未结束前收到实时广播 P1 (rev=5)
    broadcastHolder.emit?.(p1Prefs);
    glassGate.resolve();
    await mountPromise;

    expect(themeStore.theme).toBe('starlight-monitor');
    expect(themeStore.preferencesRevision).toBe(5);
  });
});

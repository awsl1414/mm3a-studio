import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import MobileShell from '../../components/mobile/MobileShell.svelte';
import AppModal from '../../components/ui/AppModal.svelte';
import MobileBottomSheet from '../../components/ui/MobileBottomSheet.svelte';
import { type MobileTabId, PLATFORM_CAPABILITY_MATRIX } from '../platform-registry';
import { deviceStore } from '../stores';
import {
  buildNativeIosTabItems,
  DEFAULT_UNAVAILABLE_IOS_TABBAR_CAPABILITIES,
  IOS_NATIVE_TAB_SF_SYMBOLS,
  type NativeIosTabBarBridge,
  type NativeIosTabBarCapabilities,
  NativeIosTabBarStore,
  nativeIosTabBarStore,
} from '../stores/native-ios-tabbar.svelte';

function makeRawSnippet(html: string) {
  return createRawSnippet(() => ({
    render: () => html,
  }));
}

interface MockBridgeHarness {
  bridge: NativeIosTabBarBridge;
  callOrder: string[];
  emitTabSelected: (tabId: MobileTabId) => void;
  emitLockedAttempt: (attemptedTabId?: MobileTabId) => void;
  unlistenTabSelected: ReturnType<typeof vi.fn>;
  unlistenLockedAttempt: ReturnType<typeof vi.fn>;
  getCapabilities: ReturnType<typeof vi.fn>;
  configure: ReturnType<typeof vi.fn>;
  setActiveTab: ReturnType<typeof vi.fn>;
  updateTabs: ReturnType<typeof vi.fn>;
  setAppearance: ReturnType<typeof vi.fn>;
  setLocked: ReturnType<typeof vi.fn>;
  setHidden: ReturnType<typeof vi.fn>;
}

function createMockBridge(options?: {
  nativeIos?: boolean;
  initialCaps?: NativeIosTabBarCapabilities;
  configuredCaps?: NativeIosTabBarCapabilities;
}): MockBridgeHarness {
  const callOrder: string[] = [];
  let tabSelectedHandler: ((tabId: MobileTabId) => void) | null = null;
  let lockedAttemptHandler: ((attemptedTabId?: MobileTabId) => void) | null = null;

  const unlistenTabSelected = vi.fn();
  const unlistenLockedAttempt = vi.fn();

  const initialCaps: NativeIosTabBarCapabilities = options?.initialCaps ?? {
    available: true,
    active: false,
    osMajorVersion: 27,
    heightPt: 62,
    backend: 'uikit-tabbar-controller-ios26',
  };

  const configuredCaps: NativeIosTabBarCapabilities = options?.configuredCaps ?? {
    ...initialCaps,
    active: true,
  };

  const getCapabilities = vi.fn(async () => {
    callOrder.push('getCapabilities');
    return { ...initialCaps };
  });

  const configure = vi.fn(async () => {
    callOrder.push('configure');
    return { ...configuredCaps };
  });

  const setActiveTab = vi.fn(async () => {
    callOrder.push('setActiveTab');
  });

  const updateTabs = vi.fn(async () => {
    callOrder.push('updateTabs');
  });

  const setAppearance = vi.fn(async () => {
    callOrder.push('setAppearance');
  });

  const setLocked = vi.fn(async () => {
    callOrder.push('setLocked');
  });

  const setHidden = vi.fn(async () => {
    callOrder.push('setHidden');
  });

  const bridge: NativeIosTabBarBridge = {
    isNativeIosRuntime: () => options?.nativeIos ?? true,
    getCapabilities,
    configure,
    setActiveTab,
    updateTabs,
    setAppearance,
    setLocked,
    setHidden,
    listenTabSelected: vi.fn(async (handler) => {
      callOrder.push('listenTabSelected');
      tabSelectedHandler = handler;
      return unlistenTabSelected;
    }),
    listenLockedAttempt: vi.fn(async (handler) => {
      callOrder.push('listenLockedAttempt');
      lockedAttemptHandler = handler;
      return unlistenLockedAttempt;
    }),
  };

  return {
    bridge,
    callOrder,
    emitTabSelected: (tabId) => tabSelectedHandler?.(tabId),
    emitLockedAttempt: (attemptedTabId) => lockedAttemptHandler?.(attemptedTabId),
    unlistenTabSelected,
    unlistenLockedAttempt,
    getCapabilities,
    configure,
    setActiveTab,
    updateTabs,
    setAppearance,
    setLocked,
    setHidden,
  };
}

describe('NativeIosTabBarStore：非 iOS 降级、弹窗引用计数栈与状态防抖同步', () => {
  afterEach(() => {
    vi.useRealTimers();
    nativeIosTabBarStore.destroy();
    document.documentElement.removeAttribute('data-native-ios-tabbar');
    document.documentElement.style.removeProperty('--native-ios-tabbar-clearance');
  });

  it('非 Tauri / 非 iOS 环境零 IPC 噪音且恒返 active = false', async () => {
    const harness = createMockBridge({ nativeIos: false });
    const store = new NativeIosTabBarStore({ bridge: harness.bridge });

    const caps = await store.init();
    expect(caps).toEqual(DEFAULT_UNAVAILABLE_IOS_TABBAR_CAPABILITIES);
    expect(store.probed).toBe(true);
    expect(store.available).toBe(false);
    expect(store.active).toBe(false);
    expect(harness.callOrder).toEqual([]);

    await store.syncState({
      items: buildNativeIosTabItems('zh-CN'),
      activeTab: 'console',
      userInterfaceStyle: 'unspecified',
      tintHex: '#0ea5e9',
      locked: false,
    });
    store.pushModalSuppression();
    store.popModalSuppression();

    expect(harness.configure).not.toHaveBeenCalled();
    expect(harness.setHidden).not.toHaveBeenCalled();
    expect(document.documentElement.dataset.nativeIosTabbar).toBe('0');
  });

  it('严格先订阅事件再探测能力，并将原生事件转发到前端回调', async () => {
    const harness = createMockBridge({ nativeIos: true });
    const store = new NativeIosTabBarStore({ bridge: harness.bridge });
    const onTabSelected = vi.fn();
    const onLockedAttempt = vi.fn();

    const caps = await store.init({ onTabSelected, onLockedAttempt });
    expect(caps.available).toBe(true);
    expect(harness.callOrder.indexOf('listenTabSelected')).toBeLessThan(
      harness.callOrder.indexOf('getCapabilities'),
    );
    expect(harness.callOrder.indexOf('listenLockedAttempt')).toBeLessThan(
      harness.callOrder.indexOf('getCapabilities'),
    );

    harness.emitTabSelected('eq_community');
    harness.emitLockedAttempt('settings');
    expect(onTabSelected).toHaveBeenCalledWith('eq_community');
    expect(onLockedAttempt).toHaveBeenCalledWith('settings');

    store.destroy();
    expect(harness.unlistenTabSelected).toHaveBeenCalledTimes(1);
    expect(harness.unlistenLockedAttempt).toHaveBeenCalledTimes(1);
  });

  it('弹窗引用计数栈精确控制 0->1 隐藏、多层嵌套防抖与 1->0 恢复且永不下溢', async () => {
    const harness = createMockBridge({ nativeIos: true });
    const store = new NativeIosTabBarStore({ bridge: harness.bridge });

    await store.init();
    await store.syncState({
      items: buildNativeIosTabItems('zh-CN'),
      activeTab: 'console',
      userInterfaceStyle: 'light',
      tintHex: '#0ea5e9',
      locked: false,
    });
    expect(store.active).toBe(true);
    expect(harness.setHidden).not.toHaveBeenCalled();

    // 第 1 层弹窗打开：0 -> 1 触发隐藏
    store.pushModalSuppression();
    expect(store.modalSuppressionCount).toBe(1);
    expect(store.hiddenByModal).toBe(true);
    expect(harness.setHidden).toHaveBeenCalledTimes(1);
    expect(harness.setHidden).toHaveBeenLastCalledWith(true, true);

    // 第 2 层弹窗叠加：1 -> 2 不重复下发
    store.pushModalSuppression();
    expect(store.modalSuppressionCount).toBe(2);
    expect(harness.setHidden).toHaveBeenCalledTimes(1);

    // 关闭第 2 层：2 -> 1 保持隐藏
    store.popModalSuppression();
    expect(store.modalSuppressionCount).toBe(1);
    expect(store.hiddenByModal).toBe(true);
    expect(harness.setHidden).toHaveBeenCalledTimes(1);

    // 关闭第 1 层：1 -> 0 恢复显示
    store.popModalSuppression();
    expect(store.modalSuppressionCount).toBe(0);
    expect(store.hiddenByModal).toBe(false);
    expect(harness.setHidden).toHaveBeenCalledTimes(2);
    expect(harness.setHidden).toHaveBeenLastCalledWith(false, true);

    // 额外出栈安全钳位为 0，不触发冗余 IPC
    store.popModalSuppression();
    expect(store.modalSuppressionCount).toBe(0);
    expect(harness.setHidden).toHaveBeenCalledTimes(2);
  });

  it('状态同步首次立即 configure，后续连续更新防抖合并且仅下发变更切片', async () => {
    vi.useFakeTimers();
    const harness = createMockBridge({ nativeIos: true });
    const store = new NativeIosTabBarStore({ bridge: harness.bridge, debounceMs: 40 });

    await store.init();
    const zhItems = buildNativeIosTabItems('zh-CN');
    expect(zhItems.map((item) => item.sfSymbol)).toEqual([
      IOS_NATIVE_TAB_SF_SYMBOLS.console,
      IOS_NATIVE_TAB_SF_SYMBOLS.eq_community,
      IOS_NATIVE_TAB_SF_SYMBOLS.device_hub,
      IOS_NATIVE_TAB_SF_SYMBOLS.settings,
    ]);

    // 首次同步立即 configure
    await store.syncState({
      items: zhItems,
      activeTab: 'console',
      userInterfaceStyle: 'unspecified',
      tintHex: '#0EA5E9',
      locked: false,
    });
    expect(harness.configure).toHaveBeenCalledTimes(1);
    expect(harness.configure).toHaveBeenCalledWith({
      items: zhItems,
      activeTab: 'console',
      userInterfaceStyle: 'unspecified',
      tintHex: '#0ea5e9',
      locked: false,
      hidden: false,
    });
    expect(document.documentElement.dataset.nativeIosTabbar).toBe('1');

    // 连续高频变更应防抖合并，仅最终状态生效
    const enItems = buildNativeIosTabItems('en-US');
    void store.syncState({
      items: zhItems,
      activeTab: 'eq_community',
      userInterfaceStyle: 'dark',
      tintHex: '#38bdf8',
      locked: false,
    });
    void store.syncState({
      items: enItems,
      activeTab: 'device_hub',
      userInterfaceStyle: 'dark',
      tintHex: '#38bdf8',
      locked: true,
    });

    expect(harness.setActiveTab).not.toHaveBeenCalled();
    expect(harness.updateTabs).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(45);

    expect(harness.updateTabs).toHaveBeenCalledTimes(1);
    expect(harness.updateTabs).toHaveBeenCalledWith(enItems);
    expect(harness.setActiveTab).toHaveBeenCalledTimes(1);
    expect(harness.setActiveTab).toHaveBeenCalledWith('device_hub');
    expect(harness.setAppearance).toHaveBeenCalledTimes(1);
    expect(harness.setAppearance).toHaveBeenCalledWith({
      userInterfaceStyle: 'dark',
      tintHex: '#38bdf8',
    });
    expect(harness.setLocked).toHaveBeenCalledTimes(1);
    expect(harness.setLocked).toHaveBeenCalledWith(true);

    // 相同状态再次同步应被签名去重，零冗余调用
    await store.syncState(
      {
        items: enItems,
        activeTab: 'device_hub',
        userInterfaceStyle: 'dark',
        tintHex: '#38bdf8',
        locked: true,
      },
      { immediate: true },
    );
    expect(harness.updateTabs).toHaveBeenCalledTimes(1);
    expect(harness.setActiveTab).toHaveBeenCalledTimes(1);
    expect(harness.setAppearance).toHaveBeenCalledTimes(1);
    expect(harness.setLocked).toHaveBeenCalledTimes(1);
  });
});

describe('MobileShell / MobileBottomSheet / AppModal 原生底栏协同', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    nativeIosTabBarStore.destroy();
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
    nativeIosTabBarStore.destroy();
  });

  it('MobileShell 在 nativeTabBarActive=true 时隐藏 Web 底栏并标记 data-native-ios-tabbar="1"', () => {
    instance = mount(MobileShell, {
      target: host,
      props: {
        activeTab: 'console',
        onTabChange: vi.fn(),
        title: 'MM3A Studio',
        connected: true,
        trackLabel: 'v2-full',
        nativeTabBarActive: true,
        children: makeRawSnippet('<div data-testid="shell-body">Content</div>'),
      },
    });
    flushSync();

    const shell = host.querySelector<HTMLElement>('[data-testid="mobile-shell"]');
    expect(shell?.dataset.nativeIosTabbar).toBe('1');
    expect(host.querySelector('[data-testid="mobile-bottom-nav"]')).toBeNull();
    expect(host.querySelector('[data-testid="mobile-scroll-edge-bottom"]')).not.toBeNull();

    void unmount(instance);
    instance = mount(MobileShell, {
      target: host,
      props: {
        activeTab: 'console',
        onTabChange: vi.fn(),
        title: 'MM3A Studio',
        connected: true,
        trackLabel: 'v2-full',
        nativeTabBarActive: false,
        children: makeRawSnippet('<div data-testid="shell-body">Content</div>'),
      },
    });
    flushSync();

    const fallbackShell = host.querySelector<HTMLElement>('[data-testid="mobile-shell"]');
    expect(fallbackShell?.dataset.nativeIosTabbar).toBe('0');
    expect(host.querySelector('[data-testid="mobile-bottom-nav"]')).not.toBeNull();
  });

  it('MobileBottomSheet 与 AppModal 打开/关闭/卸载严格对称增减弹窗避让计数，零泄漏', () => {
    expect(nativeIosTabBarStore.modalSuppressionCount).toBe(0);

    instance = mount(MobileBottomSheet, {
      target: host,
      props: {
        open: true,
        onOpenChange: vi.fn(),
        title: '测试抽屉',
        children: makeRawSnippet('<p>Sheet</p>'),
      },
    });
    flushSync();
    expect(nativeIosTabBarStore.modalSuppressionCount).toBe(1);

    void unmount(instance);
    instance = null;
    flushSync();
    expect(nativeIosTabBarStore.modalSuppressionCount).toBe(0);

    // 移动端 AppModal 代理至 MobileBottomSheet 时应精确入栈 1 次，而非重复入栈 2 次
    const prevSnapshot = deviceStore.snapshot;
    deviceStore.snapshot = {
      ...prevSnapshot,
      platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
    };
    try {
      instance = mount(AppModal, {
        target: host,
        props: {
          open: true,
          onOpenChange: vi.fn(),
          title: '确认操作',
          children: makeRawSnippet('<p>Body</p>'),
        },
      });
      flushSync();
      expect(nativeIosTabBarStore.modalSuppressionCount).toBe(1);

      void unmount(instance);
      instance = null;
      flushSync();
      expect(nativeIosTabBarStore.modalSuppressionCount).toBe(0);
    } finally {
      deviceStore.snapshot = prevSnapshot;
    }
  });
});

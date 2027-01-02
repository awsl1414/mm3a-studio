import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import MobileHeader from '../../components/mobile/MobileHeader.svelte';
import MobileShell from '../../components/mobile/MobileShell.svelte';
import MobileStatusSheet from '../../components/mobile/MobileStatusSheet.svelte';
import { createDisconnectedSnapshot } from '../constants';
import { AppShellController } from '../controllers/app-shell-controller.svelte';
import { PLATFORM_CAPABILITY_MATRIX } from '../platform-registry';
import { deviceStore, i18nStore, otaStore, themeStore, toastStore } from '../stores';
import { glossaryStore } from '../stores/glossary.svelte';
import { createIdleOtaProgress } from '../stores/ota-helpers';

function setPlatformOs(os: 'android' | 'ios', overrides: { isPreview?: boolean } = {}): void {
  const base = createDisconnectedSnapshot();
  deviceStore.snapshot = {
    ...base,
    connected: false,
    transportMode: overrides.isPreview ? 'dev_preview' : 'disconnected',
    platform: { ...PLATFORM_CAPABILITY_MATRIX[os] },
  };
  deviceStore.isPreviewMode = Boolean(overrides.isPreview);
  deviceStore.hydrated = true;
}

describe('Android 原生返回手势栈、状态栏极性与安全区/离线诚实态', () => {
  beforeEach(() => {
    document.body.innerHTML = '';
    delete window.__mm3aHandleAndroidBack;
    delete window.__mm3aAndroidBridge;
    setPlatformOs('android');
    deviceStore.activeSection = 'console';
    glossaryStore.reset();
    otaStore.isFlashing = false;
    otaStore.otaProgress = createIdleOtaProgress();
    toastStore.clear();
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    document.body.innerHTML = '';
    delete window.__mm3aHandleAndroidBack;
    delete window.__mm3aAndroidBridge;
    glossaryStore.reset();
    otaStore.isFlashing = false;
    otaStore.otaProgress = createIdleOtaProgress();
    toastStore.clear();
    vi.restoreAllMocks();
  });

  it('mount 注册并清理 window.__mm3aHandleAndroidBack，同时冷启主动请求原生安全区', () => {
    const requestSafeAreaInsets = vi.fn();
    window.__mm3aAndroidBridge = { requestSafeAreaInsets };

    const shell = new AppShellController();
    const cleanup = shell.mount();
    expect(typeof window.__mm3aHandleAndroidBack).toBe('function');
    expect(requestSafeAreaInsets).toHaveBeenCalledTimes(1);

    cleanup();
    expect(window.__mm3aHandleAndroidBack).toBeUndefined();
  });

  it('返回优先级 1..2：OTA 锁定态先收起只读浮层（术语百科/状态抽屉），随后阻断切页与退出并弹锁定提示', () => {
    const shell = new AppShellController();
    const noticeSpy = vi.spyOn(toastStore, 'pushNotice');
    otaStore.otaProgress = {
      ...createIdleOtaProgress(),
      phase: 'streaming',
    };
    glossaryStore.openModal();
    shell.mobileStatusSheetOpen = true;
    deviceStore.activeSection = 'firmware';
    shell.mobileDeviceHubSubpage = 'firmware';

    // 1. 先关闭术语百科
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(glossaryStore.open).toBe(false);
    expect(shell.mobileStatusSheetOpen).toBe(true);
    expect(noticeSpy).not.toHaveBeenCalled();

    // 2. 再关闭状态抽屉
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(shell.mobileStatusSheetOpen).toBe(false);
    expect(noticeSpy).not.toHaveBeenCalled();

    // 3. 无浮层后，OTA 锁定态拦截切页与退出并弹提示
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(noticeSpy).toHaveBeenCalledWith({ kind: 'ota_navigation_locked' });
    expect(deviceStore.activeSection).toBe('firmware');

    // post_commit_hold 期间同样锁定返回手势
    otaStore.otaProgress = {
      ...createIdleOtaProgress(),
      phase: 'post_commit_hold',
      holdRemainingMs: 4000,
    };
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(noticeSpy).toHaveBeenCalledTimes(2);
  });

  it('返回优先级 2：按术语百科 -> 状态抽屉 -> 通用最顶层 dialog 顺序关闭浮层', () => {
    const shell = new AppShellController();
    const closeBtnClicked = vi.fn();

    const lowerDialog = document.createElement('div');
    lowerDialog.setAttribute('role', 'dialog');
    lowerDialog.setAttribute('data-state', 'open');
    const lowerClose = document.createElement('button');
    lowerClose.setAttribute('data-testid', 'lower-close');
    lowerDialog.appendChild(lowerClose);
    document.body.appendChild(lowerDialog);

    const topDialog = document.createElement('div');
    topDialog.setAttribute('role', 'dialog');
    topDialog.setAttribute('data-state', 'open');
    const topClose = document.createElement('button');
    topClose.setAttribute('data-testid', 'top-sheet-close');
    topClose.addEventListener('click', () => {
      closeBtnClicked();
      topDialog.remove();
    });
    topDialog.appendChild(topClose);
    document.body.appendChild(topDialog);

    glossaryStore.openModal();
    shell.mobileStatusSheetOpen = true;

    // 1. 先关闭术语百科
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(glossaryStore.open).toBe(false);
    expect(shell.mobileStatusSheetOpen).toBe(true);

    // 2. 再关闭状态详情抽屉
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(shell.mobileStatusSheetOpen).toBe(false);

    // 3. 再关闭最顶层 DOM dialog（点击其关闭触发器）
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(closeBtnClicked).toHaveBeenCalledTimes(1);

    // 4. 无关闭按钮的 dialog 通过派发 Escape 关闭
    lowerDialog.remove();
    const escDialog = document.createElement('div');
    escDialog.setAttribute('role', 'dialog');
    escDialog.setAttribute('data-state', 'open');
    let escaped = false;
    escDialog.addEventListener('keydown', (evt) => {
      if (evt.key === 'Escape') {
        escaped = true;
        escDialog.remove();
      }
    });
    document.body.appendChild(escDialog);

    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(escaped).toBe(true);

    // 5. 禁止关闭的 dialog 仍消费返回，避免后台误退出
    const lockedDialog = document.createElement('div');
    lockedDialog.setAttribute('role', 'dialog');
    lockedDialog.setAttribute('data-state', 'open');
    lockedDialog.setAttribute('data-close-disabled', '1');
    document.body.appendChild(lockedDialog);

    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(document.body.contains(lockedDialog)).toBe(true);
  });

  it('返回优先级 3..5：firmware -> light_sleep -> console -> root', () => {
    const shell = new AppShellController();

    // device_hub 子页 firmware -> light_sleep
    deviceStore.activeSection = 'firmware';
    shell.mobileDeviceHubSubpage = 'firmware';
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(shell.mobileDeviceHubSubpage).toBe('light_sleep');
    expect(deviceStore.activeSection).toBe('light_sleep');

    // device_hub (light_sleep) -> console
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(deviceStore.activeSection).toBe('console');

    // 其他非 console 页签（eq_community / settings）-> console
    deviceStore.activeSection = 'eq_community';
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(deviceStore.activeSection).toBe('console');

    deviceStore.activeSection = 'settings';
    expect(shell.handleAndroidBack()).toBe('consumed');
    expect(deviceStore.activeSection).toBe('console');

    // console 根节点且无浮层 -> root
    expect(shell.handleAndroidBack()).toBe('root');
  });

  it('syncAndroidSystemBars 与 visibilitychange 恢复时同步状态栏亮暗极性与安全区', () => {
    const setSystemBarScheme = vi.fn();
    const requestSafeAreaInsets = vi.fn();
    window.__mm3aAndroidBridge = { setSystemBarScheme, requestSafeAreaInsets };

    const shell = new AppShellController();
    shell.syncAndroidSystemBars('dark');
    shell.syncAndroidSystemBars('light');
    expect(setSystemBarScheme).toHaveBeenNthCalledWith(1, 'dark');
    expect(setSystemBarScheme).toHaveBeenNthCalledWith(2, 'light');

    themeStore.appearanceMode = 'dark';
    const visSpy = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    shell.handleDocumentVisibilityChange();
    expect(requestSafeAreaInsets).not.toHaveBeenCalled();

    visSpy.mockReturnValue('visible');
    shell.handleDocumentVisibilityChange();
    expect(setSystemBarScheme).toHaveBeenLastCalledWith('dark');
    expect(requestSafeAreaInsets).toHaveBeenCalledTimes(1);
  });

  it('MobileStatusSheet 在 Android 离线态展示诚实进度提示而非死循环重试按钮', () => {
    setPlatformOs('android');
    const host = document.createElement('div');
    document.body.appendChild(host);
    const onOpenChange = vi.fn();
    const onNavigateEq = vi.fn();

    const instance = mount(MobileStatusSheet, {
      target: host,
      props: {
        open: true,
        onOpenChange,
        trackLabel: 'Stock 1.2.5',
        trackSummary: 'summary',
        isOtaNavLocked: false,
        onNavigateFirmware: vi.fn(),
        onNavigateEq,
        onOpenGlossary: vi.fn(),
      },
    });
    flushSync();

    expect(document.querySelector('[data-testid="mobile-status-android-pending"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="mobile-status-retry"]')).toBeNull();

    const openEqBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-status-open-eq"]',
    );
    expect(openEqBtn).not.toBeNull();
    openEqBtn?.click();
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onNavigateEq).toHaveBeenCalledTimes(1);

    unmount(instance);
  });

  it('MobileStatusSheet 在 iOS 离线态保留真实蓝牙重试扫描按钮', () => {
    setPlatformOs('ios');
    const host = document.createElement('div');
    document.body.appendChild(host);

    const instance = mount(MobileStatusSheet, {
      target: host,
      props: {
        open: true,
        onOpenChange: vi.fn(),
        trackLabel: 'Stock 1.2.5',
        trackSummary: 'summary',
        isOtaNavLocked: false,
        onNavigateFirmware: vi.fn(),
        onNavigateEq: vi.fn(),
        onOpenGlossary: vi.fn(),
      },
    });
    flushSync();

    expect(document.querySelector('[data-testid="mobile-status-android-pending"]')).toBeNull();
    expect(document.querySelector('[data-testid="mobile-status-retry"]')).not.toBeNull();

    unmount(instance);
  });

  it('真实挂载 MobileHeader 与 MobileShell 消费原生 WindowInsets CSS 变量兜底并保持状态胶囊可交互', () => {
    const prevOs = document.documentElement.dataset.os;
    document.documentElement.dataset.os = 'android';
    document.documentElement.style.setProperty('--android-safe-top', '36px');
    document.documentElement.style.setProperty('--android-safe-bottom', '24px');

    const host = document.createElement('div');
    document.body.appendChild(host);
    const onStatusClick = vi.fn();
    const onTabChange = vi.fn();

    let headerInst: ReturnType<typeof mount> | null = null;
    let shellInst: ReturnType<typeof mount> | null = null;
    try {
      headerInst = mount(MobileHeader, {
        target: host,
        props: {
          title: '控制台',
          connected: true,
          trackLabel: 'v2-full',
          onStatusClick,
        },
      });
      shellInst = mount(MobileShell, {
        target: host,
        props: {
          activeTab: 'console',
          onTabChange,
          title: '控制台',
          connected: true,
          trackLabel: 'v2-full',
          children: createRawSnippet(() => ({ render: () => '<div>body</div>' })),
        },
      });
      flushSync();

      const headerBar = host.querySelector<HTMLElement>('.mobile-header-bar');
      const shellContent = host.querySelector<HTMLElement>('.mobile-shell-content');
      const dockAnchor = host.querySelector<HTMLElement>('.mobile-bottom-dock-anchor');
      expect(headerBar).not.toBeNull();
      expect(shellContent).not.toBeNull();
      expect(dockAnchor).not.toBeNull();
      expect(headerBar?.textContent).toContain('控制台');
      expect(headerBar?.textContent).toContain('v2-full');

      const statusPill = host.querySelector<HTMLButtonElement>(
        '[data-testid="mobile-header-status-pill"]',
      );
      expect(statusPill).not.toBeNull();
      statusPill?.click();
      flushSync();
      expect(onStatusClick).toHaveBeenCalledTimes(1);

      const settingsBtn = host.querySelector<HTMLButtonElement>(
        '[data-testid="mobile-bottom-nav"] button[data-segment-id="settings"]',
      );
      expect(settingsBtn).not.toBeNull();
      settingsBtn?.click();
      flushSync();
      expect(onTabChange).toHaveBeenCalledWith('settings');
    } finally {
      if (headerInst) void unmount(headerInst);
      if (shellInst) void unmount(shellInst);
      host.remove();
      document.documentElement.style.removeProperty('--android-safe-top');
      document.documentElement.style.removeProperty('--android-safe-bottom');
      if (prevOs === undefined) delete document.documentElement.dataset.os;
      else document.documentElement.dataset.os = prevOs;
    }
  });
});

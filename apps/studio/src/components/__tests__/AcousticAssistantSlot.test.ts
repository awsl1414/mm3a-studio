import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDisconnectedSnapshot } from '../../lib/constants';
import { deviceStore, i18nStore, mascotStore, themeStore } from '../../lib/stores';
import AcousticAssistantSlot from '../AcousticAssistantSlot.svelte';

describe('AcousticAssistantSlot 音箱静音一键解除、留守态紧凑排版与同心圆角', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
    themeStore.pureMonitorMode = false;
    mascotStore.name = '';
    mascotStore.persona = 'mia';
    mascotStore.size = 'balanced';
    mascotStore.desktopState = {
      ...mascotStore.desktopState,
      supported: true,
      active: false,
      ready: true,
      dockedToPopover: false,
    };
    mascotStore.nearHomeSlot = false;
    deviceStore.isPreviewMode = false;
    deviceStore.hydrated = true;
    const baseSnapshot = createDisconnectedSnapshot();
    deviceStore.snapshot = {
      ...baseSnapshot,
      connected: true,
      firmwareTrack: 'V2Full',
      firmwareVersion: '2.0.0-full',
      transportMode: 'usb_hid',
      muted: true,
      capabilities: {
        ...baseSnapshot.capabilities,
        has_stock_pre_gain_flash_wear_bug: false,
        supports_hid_master_vol: true,
      },
    };
  });

  afterEach(() => {
    vi.restoreAllMocks();
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
  });

  it('在线静音且支持音量控制时，标题静音徽标与静音提示文案均可一键解除音箱静音', () => {
    const toggleMuteSpy = vi.spyOn(deviceStore, 'toggleMute').mockResolvedValue(true);
    instance = mount(AcousticAssistantSlot, { target: host });

    const unmuteChip = host.querySelector<HTMLButtonElement>(
      '[data-testid="mascot-speaker-unmute-chip"]',
    );
    expect(unmuteChip).not.toBeNull();
    expect(unmuteChip?.textContent?.trim()).toBe('音箱静音');
    expect(unmuteChip?.title).toBe('点击恢复音箱出声');

    unmuteChip?.click();
    flushSync();
    expect(toggleMuteSpy).toHaveBeenCalledTimes(1);

    const unmuteLineBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="mascot-unmute-line-btn"]',
    );
    expect(unmuteLineBtn).not.toBeNull();
    expect(unmuteLineBtn?.textContent).toContain('音箱静音中');

    unmuteLineBtn?.click();
    flushSync();
    expect(toggleMuteSpy).toHaveBeenCalledTimes(2);

    // 切换英文后明确显示 Speaker Muted 与点击提示
    i18nStore.setLocale('en-US');
    flushSync();
    expect(unmuteChip?.textContent?.trim()).toBe('Speaker Muted');
    expect(unmuteChip?.title).toBe('Click to unmute speaker');
  });

  it('原厂只读模式静音时渲染只读音箱静音徽标，不误提供软件解除按钮', () => {
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      firmwareTrack: 'Stock125',
      capabilities: {
        ...deviceStore.snapshot.capabilities,
        has_stock_pre_gain_flash_wear_bug: true,
        supports_hid_master_vol: false,
        supports_ble_gaia_f31: false,
      },
    };
    instance = mount(AcousticAssistantSlot, { target: host });

    expect(host.querySelector('[data-testid="mascot-speaker-unmute-chip"]')).toBeNull();
    expect(host.querySelector('[data-testid="mascot-unmute-line-btn"]')).toBeNull();

    const readonlyChip = host.querySelector<HTMLSpanElement>(
      '[data-testid="mascot-speaker-muted-chip"]',
    );
    expect(readonlyChip).not.toBeNull();
    expect(readonlyChip?.textContent?.trim()).toBe('音箱静音');
    expect(readonlyChip?.title).toContain('旋钮');
  });

  it('侧栏立绘与桌面离位留守便签严格遵守外 inner / 内 control 同心圆角与紧凑行高防裁切', () => {
    instance = mount(AcousticAssistantSlot, { target: host });

    const portraitBtn = host.querySelector<HTMLButtonElement>('.slot-portrait-btn');
    expect(portraitBtn).not.toBeNull();
    expect(portraitBtn?.className).toContain('rounded-[var(--studio-radius-control)]');
    expect(portraitBtn?.className).not.toContain('rounded-[var(--studio-radius-inner)]');

    // 切换到桌面召唤离位状态 + 紧凑档位（108px），验证留守便签紧凑排版与同心圆角
    mascotStore.size = 'compact';
    mascotStore.desktopState = {
      ...mascotStore.desktopState,
      supported: true,
      active: true,
      ready: true,
    };
    flushSync();

    const activeCard = host.querySelector<HTMLDivElement>(
      '[data-testid="mascot-desktop-active-card"]',
    );
    expect(activeCard).not.toBeNull();
    expect(activeCard?.className).toContain('rounded-[var(--studio-radius-control)]');
    expect(activeCard?.className).toContain('py-1');
    expect(activeCard?.querySelector('p')?.className).toContain('leading-[14px]');

    // 离位状态下标题栏音箱静音按钮仍可一键解除静音
    const toggleMuteSpy = vi.spyOn(deviceStore, 'toggleMute').mockResolvedValue(true);
    const unmuteChip = host.querySelector<HTMLButtonElement>(
      '[data-testid="mascot-speaker-unmute-chip"]',
    );
    expect(unmuteChip).not.toBeNull();
    unmuteChip?.click();
    flushSync();
    expect(toggleMuteSpy).toHaveBeenCalledTimes(1);
  });

  it('迷你声波条使用 Canvas2D 零 DOM 变更渲染，且页面隐藏、纯净模式或保活视图隐藏时暂停 160ms 定时器', () => {
    vi.useFakeTimers();
    const clearSpy = vi.spyOn(globalThis, 'clearInterval');
    const setSpy = vi.spyOn(globalThis, 'setInterval');
    try {
      deviceStore.snapshot = {
        ...deviceStore.snapshot,
        muted: false,
        masterVolume: 12,
      };
      instance = mount(AcousticAssistantSlot, { target: host });
      flushSync();

      const canvas = host.querySelector<HTMLCanvasElement>('[data-testid="slot-eq-canvas"]');
      expect(canvas).not.toBeNull();
      expect(canvas?.getAttribute('aria-hidden')).toBe('true');
      expect(host.querySelectorAll('.slot-eq-bars > span')).toHaveLength(0);

      const initialStarts = setSpy.mock.calls.length;
      expect(initialStarts).toBeGreaterThanOrEqual(1);

      // 切换纯净模式：立即暂停定时器
      const clearsBeforePure = clearSpy.mock.calls.length;
      themeStore.pureMonitorMode = true;
      flushSync();
      expect(clearSpy.mock.calls.length).toBeGreaterThan(clearsBeforePure);

      // 退出纯净模式：自动恢复定时器
      const startsBeforeRestore = setSpy.mock.calls.length;
      themeStore.pureMonitorMode = false;
      flushSync();
      expect(setSpy.mock.calls.length).toBeGreaterThan(startsBeforeRestore);

      // 模拟 document.hidden === true 并派发 visibilitychange：立即暂停定时器
      const clearsBeforeHidden = clearSpy.mock.calls.length;
      Object.defineProperty(document, 'hidden', { configurable: true, get: () => true });
      document.dispatchEvent(new Event('visibilitychange'));
      expect(clearSpy.mock.calls.length).toBeGreaterThan(clearsBeforeHidden);

      Object.defineProperty(document, 'hidden', { configurable: true, get: () => false });
      document.dispatchEvent(new Event('visibilitychange'));
    } finally {
      vi.useRealTimers();
    }
  });

  it('en-US 窄侧栏未设置自定义昵称时显示短名且悬停 title 保留全称', () => {
    instance = mount(AcousticAssistantSlot, { target: host });
    const headerName = () =>
      host.querySelector<HTMLSpanElement>('[data-testid="mascot-header-name"]');

    // zh-CN 默认名长度 <= 8，保持完整名称
    expect(headerName()?.textContent?.trim()).toBe('星月·米娅');
    expect(headerName()?.title).toBe('星月·米娅');

    // en-US 长角色名（> 8 字符）收敛为短名，title 保留完整角色名
    i18nStore.setLocale('en-US');
    flushSync();
    expect(headerName()?.textContent?.trim()).toBe('Mia');
    expect(headerName()?.title).toBe('Starlight Mia');

    mascotStore.persona = 'haru';
    flushSync();
    expect(headerName()?.textContent?.trim()).toBe('Haru');
    expect(headerName()?.title).toBe('Sakura Haru');

    mascotStore.persona = 'luna';
    flushSync();
    expect(headerName()?.textContent?.trim()).toBe('Luna');
    expect(headerName()?.title).toBe('Night-Flight Luna');

    // 纯空白昵称视同未设置，仍回退到短名
    mascotStore.persona = 'mia';
    mascotStore.name = '   ';
    flushSync();
    expect(headerName()?.textContent?.trim()).toBe('Mia');
    expect(headerName()?.title).toBe('Starlight Mia');

    // 自定义昵称优先原样展示
    mascotStore.name = 'My Buddy';
    flushSync();
    expect(headerName()?.textContent?.trim()).toBe('My Buddy');
    expect(headerName()?.title).toBe('My Buddy');
  });
});

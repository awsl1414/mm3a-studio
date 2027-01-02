import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BT_CODEC_CODES, createDisconnectedSnapshot } from '../../lib/constants';
import { deviceStore, i18nStore, toastStore } from '../../lib/stores';
import FirmwareBadge from '../FirmwareBadge.svelte';
import ToastStack from '../ui/ToastStack.svelte';
import VuMeter from '../VuMeter.svelte';

describe('FirmwareBadge 规范连接与固件胶囊（ConnectionPill）', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
    toastStore.clear();
    deviceStore.clearError();
    deviceStore.activeSection = 'console';
    deviceStore.isPreviewMode = false;
    deviceStore.hydrated = true;
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: true,
      deviceName: 'MOONDROP MM3A',
      firmwareTrack: 'Stock125',
      firmwareVersion: '1.2.5',
      transportMode: 'usb_hid',
    };
  });

  afterEach(() => {
    toastStore.clear();
    deviceStore.clearError();
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
  });

  it('在线态渲染精炼轨道与链路摘要，定宽锁死且点击可展开连接详情 Popover 并跳转固件页', () => {
    instance = mount(FirmwareBadge, { target: host });
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    expect(pill).not.toBeNull();
    if (!pill) return;

    const chevronSlot = pill.querySelector<HTMLSpanElement>(
      '[data-testid="topbar-firmware-chevron-slot"]',
    );
    expect(chevronSlot).not.toBeNull();
    if (!chevronSlot) return;

    expect(pill.textContent?.trim()).toBe('原厂 1.2.5 · USB');
    expect(pill.textContent).not.toContain('MOONDROP MM3A');
    expect(pill.className).toContain('w-[212px]');
    expect(pill.className).toContain('shrink-0');
    expect(pill.dataset.tone).toBe('stock');
    expect(pill.dataset.current).toBe('0');
    expect(pill.title).toContain('MOONDROP MM3A · 固件 1.2.5 · USB');
    expect(pill.getAttribute('aria-label')).toBe(pill.title);
    expect(chevronSlot.querySelector('.firmware-status-chevron')).not.toBeNull();

    // 点击展开连接详情 Popover 并点击「前往固件升级」
    pill.click();
    flushSync();

    const popover = document.querySelector<HTMLElement>(
      '[data-testid="connection-detail-popover"]',
    );
    expect(popover).not.toBeNull();
    expect(popover?.className).toContain('w-[320px]');
    const retryBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="connection-popover-retry-btn"]',
    );
    expect(retryBtn).not.toBeNull();
    expect(retryBtn?.textContent?.trim()).toBe('刷新状态');

    const firmwareBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="connection-popover-firmware-btn"]',
    );
    expect(firmwareBtn).not.toBeNull();
    firmwareBtn?.click();
    flushSync();

    expect(deviceStore.activeSection).toBe('firmware');
    expect(pill.dataset.current).toBe('1');
    expect(pill.className).toContain('w-[212px]');
  });

  it('离线态与各固件轨道切换保持稳定定宽结构与语义色调', () => {
    const baseDisconnected = createDisconnectedSnapshot();
    deviceStore.snapshot = {
      ...baseDisconnected,
      platform: {
        ...baseDisconnected.platform,
        os: 'macos',
        supportsUsbHid: true,
      },
      connected: false,
      firmwareTrack: 'Stock125',
      transportMode: 'disconnected',
    };
    instance = mount(FirmwareBadge, { target: host });
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    expect(pill).not.toBeNull();
    if (!pill) return;

    expect(pill.className).toContain('w-[212px]');
    expect(pill.dataset.tone).toBe('offline');
    expect(pill.textContent?.trim()).toBe('未连接');
    expect(pill.title).toContain('请通过 USB-C 或蓝牙连接');

    // 纯蓝牙平台离线态不含 USB-C 提示
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      platform: {
        ...deviceStore.snapshot.platform,
        os: 'ios',
        supportsUsbHid: false,
      },
    };
    flushSync();
    expect(pill.title).toContain('请通过蓝牙连接音箱');
    expect(pill.title).not.toContain('USB-C');

    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: true,
      deviceName: 'MOONDROP MM3A',
      firmwareTrack: 'V2Full',
      firmwareVersion: '2.0.0-full',
      transportMode: 'ble_gatt',
      capabilities: {
        ...createDisconnectedSnapshot().capabilities,
        has_stock_pre_gain_flash_wear_bug: false,
      },
    };
    flushSync();

    expect(pill.className).toContain('w-[212px]');
    expect(pill.dataset.tone).toBe('custom');
    expect(pill.textContent?.trim()).toBe('v2-full · 蓝牙');
    expect(pill.title).toContain('MOONDROP MM3A · 固件 2.0.0-full · 蓝牙');

    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      firmwareTrack: 'V2Debug',
      firmwareVersion: '2.0.0-debug',
    };
    flushSync();

    expect(pill.className).toContain('w-[212px]');
    expect(pill.dataset.tone).toBe('custom');
    expect(pill.textContent?.trim()).toBe('v2-debug · 蓝牙');
    expect(pill.querySelector('[data-testid="topbar-firmware-chevron-slot"]')).not.toBeNull();
  });

  it('正确识别 Rust 权威 transportMode 枚举值 ble_gaia 与 usb_hid+ble_gaia（含历史兼容值）', () => {
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: true,
      deviceName: 'MOONDROP MM3A',
      firmwareTrack: 'V2Full',
      firmwareVersion: '2.0.0-full',
      transportMode: 'ble_gaia',
      capabilities: {
        ...createDisconnectedSnapshot().capabilities,
        has_stock_pre_gain_flash_wear_bug: false,
      },
    };
    instance = mount(FirmwareBadge, { target: host });
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    expect(pill).not.toBeNull();
    if (!pill) return;

    expect(pill.textContent?.trim()).toBe('v2-full · 蓝牙');
    expect(pill.title).toContain('MOONDROP MM3A · 固件 2.0.0-full · 蓝牙');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(pill.textContent?.trim()).toBe('v2-full · Bluetooth');

    i18nStore.setLocale('zh-CN');
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'usb_hid+ble_gaia',
    };
    flushSync();
    expect(pill.textContent?.trim()).toBe('v2-full · USB + 蓝牙');
    expect(pill.title).toContain('MOONDROP MM3A · 固件 2.0.0-full · USB + 蓝牙');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(pill.textContent?.trim()).toBe('v2-full · USB + Bluetooth');

    i18nStore.setLocale('zh-CN');
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'usb_and_ble',
    };
    flushSync();
    expect(pill.textContent?.trim()).toBe('v2-full · USB + 蓝牙');
  });

  it('预览态在状态胶囊右侧同行并列胶囊化固件轨道切换器', () => {
    deviceStore.isPreviewMode = true;
    instance = mount(FirmwareBadge, { target: host });

    const previewSegment = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="firmware-preview-tracks"]',
    );
    expect(previewSegment).not.toBeNull();
    expect(previewSegment?.className).toContain('rounded-full');
    expect(previewSegment?.className).toContain('h-8');
  });

  it('连接弹窗按钮按在线健康态显示刷新状态、离线或硬件错误态显示重试连接', () => {
    instance = mount(FirmwareBadge, { target: host });
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    expect(pill).not.toBeNull();
    pill?.click();
    flushSync();

    const retryBtn = () =>
      document.querySelector<HTMLButtonElement>('[data-testid="connection-popover-retry-btn"]');
    expect(retryBtn()?.textContent?.trim()).toBe('刷新状态');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(retryBtn()?.textContent?.trim()).toBe('Refresh Status');

    deviceStore.lastError = {
      code: 'DEVICE_NOT_FOUND',
      message: 'broken pipe',
      recoverable: true,
    };
    flushSync();
    expect(retryBtn()?.textContent?.trim()).toBe('Retry');

    i18nStore.setLocale('zh-CN');
    flushSync();
    expect(retryBtn()?.textContent?.trim()).toBe('重试连接');

    deviceStore.clearError();
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: false,
      transportMode: 'disconnected',
    };
    flushSync();
    expect(retryBtn()?.textContent?.trim()).toBe('重试连接');
  });

  it('connecting/scanning 阶段诚实展示正在连接/正在搜索与旋转指示器，仅在 disconnected 后显示未连接与消费级排障提示', async () => {
    const baseDisconnected = createDisconnectedSnapshot();
    deviceStore.snapshot = {
      ...baseDisconnected,
      platform: {
        ...baseDisconnected.platform,
        os: 'macos',
        supportsUsbHid: true,
      },
      connected: false,
      connectionPhase: 'connecting',
      transportMode: 'disconnected',
    };
    instance = mount(FirmwareBadge, { target: host });
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    expect(pill).not.toBeNull();
    if (!pill) return;

    expect(pill.dataset.tone).toBe('connecting');
    expect(pill.textContent?.trim()).toBe('正在连接…');
    expect(pill.querySelector('[data-testid="topbar-firmware-spinner"]')).not.toBeNull();

    // 切换至 scanning 阶段
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      connectionPhase: 'scanning',
    };
    flushSync();
    expect(pill.dataset.tone).toBe('connecting');
    expect(pill.textContent?.trim()).toBe('正在搜索…');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(pill.textContent?.trim()).toBe('Scanning…');

    // 完整探测收口至 disconnected 后才显示「未连接」，并在弹窗展示简洁 USB+蓝牙提示
    i18nStore.setLocale('zh-CN');
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      connectionPhase: 'disconnected',
      discoveryHint: 'usb_keepalive_disabled_hint',
    };
    flushSync();
    expect(pill.dataset.tone).toBe('offline');
    expect(pill.textContent?.trim()).toBe('未连接');
    expect(pill.querySelector('[data-testid="topbar-firmware-spinner"]')).toBeNull();

    pill.click();
    flushSync();
    const tip = document.querySelector<HTMLElement>(
      '[data-testid="connection-popover-discovery-tip"]',
    );
    expect(tip).not.toBeNull();
    expect(tip?.textContent).toContain('USB 模式保持蓝牙连接');

    // 点击「重试连接」：在 refreshSnapshot Promise 解决前必须持续保持加载态与禁用防重复点击
    const deferred: { resolve: () => void } = { resolve: () => undefined };
    const retrySpy = vi.spyOn(deviceStore, 'refreshSnapshot').mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          deferred.resolve = resolve;
        }),
    );
    try {
      const retryBtn = document.querySelector<HTMLButtonElement>(
        '[data-testid="connection-popover-retry-btn"]',
      );
      expect(retryBtn).not.toBeNull();
      retryBtn?.click();
      flushSync();

      expect(retryBtn?.disabled).toBe(true);
      expect(pill.dataset.tone).toBe('connecting');
      expect(pill.querySelector('[data-testid="topbar-firmware-spinner"]')).not.toBeNull();

      deferred.resolve();
      await Promise.resolve();
      await Promise.resolve();
      flushSync();

      expect(retryBtn?.disabled).toBe(false);
      expect(retrySpy).toHaveBeenCalledTimes(1);
    } finally {
      retrySpy.mockRestore();
    }
  });
});

describe('ToastStack 桌面右下角避让定位与 VuMeter 编解码徽章去重', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
    toastStore.clear();
    deviceStore.clearError();
    deviceStore.isPreviewMode = false;
    deviceStore.snapshot = createDisconnectedSnapshot();
  });

  afterEach(() => {
    toastStore.clear();
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
  });

  it('ToastStack 桌面端锚定视口右下角紧凑自适应胶囊，零遮挡顶栏与主操作卡片', () => {
    toastStore.pushNotice({ kind: 'snapshot_refreshed' });
    instance = mount(ToastStack, { target: host });
    flushSync();

    const stack = host.querySelector<HTMLElement>('[data-testid="studio-toast-stack"]');
    expect(stack).not.toBeNull();
    expect(stack?.dataset.placement).toBe('desktop-bottom-right');
    expect(stack?.className).toContain('right-5');
    expect(stack?.className).toContain('bottom-5');
    expect(stack?.className).toContain('items-end');
    expect(stack?.className).toContain('z-[60]');
    expect(stack?.className).not.toContain('left-1/2');
    const capsule = stack?.querySelector<HTMLElement>('[data-toast-id]');
    expect(capsule?.className).toContain('w-fit');
    expect(capsule?.className).not.toContain('w-full');
  });

  it('VuMeter 在蓝牙实时遥测存在 bt_codec 时隐藏矛盾静态编解码标签，保留权威遥测标签', () => {
    const base = createDisconnectedSnapshot();
    deviceStore.snapshot = {
      ...base,
      connected: true,
      inputSource: 'Bluetooth',
      transportMode: 'ble_gatt',
      stream: {
        transport: 'BT',
        bitDepth: 24,
        sampleRateHz: 48_000,
        codecLabel: 'Sony LDAC 990 kbps',
        linkLabel: 'BT 5.3',
      },
      vu: {
        left_peak: 0,
        right_peak: 0,
        average_peak: 0,
        sample_rate_hz: 48_000,
        clipping: false,
        bt_state: 1,
        bt_codec: BT_CODEC_CODES.AAC,
        bt_latency_ms: 280,
      },
    };
    instance = mount(VuMeter, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="vu-meter-codec-badge"]')).toBeNull();
    const telemetryBadge = host.querySelector('[data-testid="vu-meter-telemetry-codec-badge"]');
    expect(telemetryBadge?.textContent?.trim()).toBe('编解码 AAC');
    expect(host.textContent).not.toContain('Sony LDAC 990 kbps');
    expect(host.textContent).toContain('280 ms');

    // 无实时 bt_codec 时仍回退显示静态流编解码标签
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      vu: {
        left_peak: 0,
        right_peak: 0,
        average_peak: 0,
        sample_rate_hz: 48_000,
        clipping: false,
        bt_state: 1,
        bt_codec: null,
        bt_latency_ms: 280,
      },
    };
    flushSync();
    expect(host.querySelector('[data-testid="vu-meter-telemetry-codec-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="vu-meter-codec-badge"]')?.textContent?.trim()).toBe(
      'Sony LDAC 990 kbps',
    );

    // USB 链路即使残留 bt_codec，也仍保留静态 UAC PCM 标签
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      inputSource: 'Usb',
      transportMode: 'usb_hid',
      stream: {
        transport: 'USB',
        bitDepth: 24,
        sampleRateHz: 48_000,
        codecLabel: 'UAC 1.0 PCM',
        linkLabel: 'USB 2.0 FS',
      },
      vu: {
        left_peak: 0,
        right_peak: 0,
        average_peak: 0,
        sample_rate_hz: 48_000,
        clipping: false,
        bt_state: 0,
        bt_codec: BT_CODEC_CODES.AAC,
        bt_latency_ms: 60,
        bt_game_mode: true,
        bt_link_count: 1,
      },
    };
    flushSync();
    expect(host.querySelector('[data-testid="vu-meter-codec-badge"]')?.textContent?.trim()).toBe(
      'UAC 1.0 PCM',
    );
    expect(host.querySelector('[data-testid="vu-meter-telemetry-codec-badge"]')).toBeNull();
    expect(host.textContent).not.toContain('60 ms');
    expect(host.textContent).not.toContain('1 台已连');
  });
});

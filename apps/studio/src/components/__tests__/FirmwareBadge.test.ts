import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { createDisconnectedSnapshot } from '../../lib/constants';
import { deviceStore, i18nStore } from '../../lib/stores';
import FirmwareBadge from '../FirmwareBadge.svelte';

describe('FirmwareBadge 规范连接与固件胶囊（ConnectionPill）', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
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
    expect(
      document.querySelector<HTMLButtonElement>('[data-testid="connection-popover-retry-btn"]'),
    ).not.toBeNull();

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
});

import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { createDisconnectedSnapshot } from '../../lib/constants';
import { deviceStore, i18nStore } from '../../lib/stores';
import FirmwareBadge from '../FirmwareBadge.svelte';

describe('FirmwareBadge 顶栏单行状态胶囊', () => {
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

  it('在线态仅渲染单行精炼轨道文案，定宽锁死且点击跳转至固件页时右侧指示槽保持挂载并平滑淡出', () => {
    instance = mount(FirmwareBadge, { target: host });
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    expect(pill).not.toBeNull();
    if (!pill) return;

    const chevronSlot = pill.querySelector<HTMLSpanElement>(
      '[data-testid="topbar-firmware-chevron-slot"]',
    );
    expect(chevronSlot).not.toBeNull();
    if (!chevronSlot) return;

    expect(pill.textContent?.trim()).toBe('原厂 1.2.5 · 标准模式');
    expect(pill.textContent).not.toContain('MOONDROP MM3A');
    expect(pill.className).toContain('w-[252px]');
    expect(pill.className).toContain('shrink-0');
    expect(pill.className).not.toContain('active:scale-[0.98]');
    expect(pill.dataset.tone).toBe('stock');
    expect(pill.dataset.current).toBe('0');
    expect(pill.getAttribute('aria-current')).toBeNull();
    expect(pill.title).toContain('MOONDROP MM3A · 固件 1.2.5 · USB 连接');
    expect(pill.title).toContain('点击查看固件与升级');
    expect(pill.getAttribute('aria-label')).toBe(pill.title);
    expect(chevronSlot.dataset.hidden).toBe('0');
    expect(chevronSlot.className).toContain('opacity-100');
    expect(chevronSlot.querySelector('.firmware-status-chevron')).not.toBeNull();

    pill.click();
    flushSync();

    expect(deviceStore.activeSection).toBe('firmware');
    expect(pill.dataset.current).toBe('1');
    expect(pill.getAttribute('aria-current')).toBe('page');
    expect(pill.className).toContain('w-[252px]');
    const slotAfterClick = pill.querySelector<HTMLSpanElement>(
      '[data-testid="topbar-firmware-chevron-slot"]',
    );
    expect(slotAfterClick).not.toBeNull();
    expect(slotAfterClick?.dataset.hidden).toBe('1');
    expect(slotAfterClick?.className).toContain('opacity-0');
    expect(slotAfterClick?.querySelector('.firmware-status-chevron')).not.toBeNull();
    expect(pill.title).toBe('MOONDROP MM3A · 固件 1.2.5 · USB 连接');
  });

  it('离线态与各固件轨道切换保持稳定定宽结构与语义色调', () => {
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: false,
      firmwareTrack: 'Stock125',
      transportMode: 'disconnected',
    };
    instance = mount(FirmwareBadge, { target: host });
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    expect(pill).not.toBeNull();
    if (!pill) return;

    expect(pill.className).toContain('w-[252px]');
    expect(pill.dataset.tone).toBe('offline');
    expect(pill.textContent?.trim()).toBe('设备未连接');
    expect(pill.title).toContain('请通过 USB-C 或蓝牙连接');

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

    expect(pill.className).toContain('w-[252px]');
    expect(pill.dataset.tone).toBe('custom');
    expect(pill.textContent?.trim()).toBe('自制固件 v2-full · 完整功能');
    expect(pill.title).toContain('MOONDROP MM3A · 固件 2.0.0-full · 蓝牙连接');

    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      firmwareTrack: 'V2Debug',
      firmwareVersion: '2.0.0-debug',
    };
    flushSync();

    expect(pill.className).toContain('w-[252px]');
    expect(pill.dataset.tone).toBe('custom');
    expect(pill.textContent?.trim()).toBe('自制固件 v2-debug · 开发者诊断');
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

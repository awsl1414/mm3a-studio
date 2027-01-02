import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { capabilitiesForTrack, createDisconnectedSnapshot } from '../../lib/constants';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import { deviceStore, i18nStore, otaStore } from '../../lib/stores';
import { deriveOtaTargetUpgradeNotice, isLegacyV2VolumeDevice } from '../../lib/stores/ota.svelte';
import type { FirmwareTrack, StudioSnapshotDto } from '../../lib/types';
import ConsoleView from '../ConsoleView.svelte';
import FirmwareView from '../FirmwareView.svelte';

function makeSnapshot(
  track: FirmwareTrack,
  overrides: Partial<StudioSnapshotDto> = {},
): StudioSnapshotDto {
  return {
    ...createDisconnectedSnapshot(),
    connected: true,
    firmwareTrack: track,
    firmwareVersion: track === 'Stock125' ? '1.2.5' : `1.2.5-${track.toLowerCase()}`,
    capabilities: capabilitiesForTrack(track),
    transportMode: 'usb+ble',
    inputSource: 'Bluetooth',
    masterVolume: 10,
    masterVolumeMax: 16,
    platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    ...overrides,
  };
}

describe('同轨道重刷与旧版 v2（16 档音量）升级提示回归', () => {
  let host: HTMLDivElement;
  let instance: ReturnType<typeof mount> | null = null;
  let prevSnapshot: StudioSnapshotDto;
  let prevHydrated: boolean;
  let prevSection: typeof deviceStore.activeSection;
  let prevTarget: typeof otaStore.selectedTarget;
  let prevVolumeMode: typeof deviceStore.volumeControlMode;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    prevSnapshot = deviceStore.snapshot;
    prevHydrated = deviceStore.hydrated;
    prevSection = deviceStore.activeSection;
    prevTarget = otaStore.selectedTarget;
    prevVolumeMode = deviceStore.volumeControlMode;
    deviceStore.hydrated = true;
    deviceStore.volumeControlMode = 'absolute';
    i18nStore.setLocale('zh-CN');
    otaStore.clearFot();
    otaStore.selectTarget('v2-full');
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
    deviceStore.snapshot = prevSnapshot;
    deviceStore.hydrated = prevHydrated;
    deviceStore.activeSection = prevSection;
    deviceStore.volumeControlMode = prevVolumeMode;
    otaStore.selectedTarget = prevTarget;
    i18nStore.setLocale('zh-CN');
  });

  it('deriveOtaTargetUpgradeNotice 与 isLegacyV2VolumeDevice 精确判定所有组合', () => {
    expect(
      isLegacyV2VolumeDevice({
        connected: false,
        firmwareTrack: 'V2Full',
        masterVolumeMax: 16,
      }),
    ).toBe(false);
    expect(
      isLegacyV2VolumeDevice({
        connected: true,
        firmwareTrack: 'Stock125',
        masterVolumeMax: 16,
      }),
    ).toBe(false);
    expect(
      isLegacyV2VolumeDevice({
        connected: true,
        firmwareTrack: 'V2Full',
        masterVolumeMax: 16,
      }),
    ).toBe(true);
    expect(
      isLegacyV2VolumeDevice({
        connected: true,
        firmwareTrack: 'V2Full',
        masterVolumeMax: 100,
      }),
    ).toBe(false);

    expect(
      deriveOtaTargetUpgradeNotice({
        connected: true,
        firmwareTrack: 'V2Full',
        masterVolumeMax: 16,
        selectedTarget: 'v2-full',
      }),
    ).toBe('legacy_v2_upgrade');
    expect(
      deriveOtaTargetUpgradeNotice({
        connected: true,
        firmwareTrack: 'V2Full',
        masterVolumeMax: 16,
        selectedTarget: 'v2-lite',
      }),
    ).toBe('legacy_v2_upgrade');
    expect(
      deriveOtaTargetUpgradeNotice({
        connected: true,
        firmwareTrack: 'V2Full',
        masterVolumeMax: 16,
        selectedTarget: 'stock-1.2.5',
      }),
    ).toBeNull();
    expect(
      deriveOtaTargetUpgradeNotice({
        connected: true,
        firmwareTrack: 'V2Full',
        masterVolumeMax: 100,
        selectedTarget: 'v2-full',
      }),
    ).toBe('same_track_v2_reflash');
    expect(
      deriveOtaTargetUpgradeNotice({
        connected: true,
        firmwareTrack: 'V2Full',
        masterVolumeMax: 100,
        selectedTarget: 'v2-debug',
      }),
    ).toBeNull();
    expect(
      deriveOtaTargetUpgradeNotice({
        connected: true,
        firmwareTrack: 'Stock125',
        firmwareVersion: '1.2.5',
        masterVolumeMax: 16,
        selectedTarget: 'stock-1.2.5',
      }),
    ).toBe('same_track_stock_reflash');
    expect(
      deriveOtaTargetUpgradeNotice({
        connected: true,
        firmwareTrack: 'Stock125',
        firmwareVersion: '1.2.6',
        masterVolumeMax: 16,
        selectedTarget: 'stock-1.2.5',
      }),
    ).toBeNull();
  });

  it('FirmwareView 在旧版 v2-full（16 档）选中 v2-full 时展示高亮升级横幅与可升级徽章（双语）', () => {
    deviceStore.snapshot = makeSnapshot('V2Full', {
      firmwareVersion: '1.2.5',
      masterVolumeMax: 16,
    });
    otaStore.selectTarget('v2-full');

    instance = mount(FirmwareView, { target: host });
    flushSync();

    const banner = host.querySelector('[data-testid="firmware-legacy-v2-upgrade-banner"]');
    expect(banner).not.toBeNull();
    expect(banner?.textContent).toContain('可升级至新版 v2-full');
    expect(banner?.textContent).toContain('16 档音量');
    expect(banner?.textContent).toContain('0–100 精细音量');
    expect(host.querySelector('[data-testid="firmware-same-track-notice-banner"]')).toBeNull();
    expect(
      host.querySelector('[data-testid="firmware-current-update-badge"]')?.textContent?.trim(),
    ).toBe('可升级');
    expect(
      host.querySelector('[data-testid="firmware-track-update-badge"]')?.textContent?.trim(),
    ).toBe('可升级');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(banner?.textContent).toContain('Newer v2-full build available');
    expect(banner?.textContent).toContain('16-step volume');
    expect(banner?.textContent).toContain('0–100 fine volume');
    expect(
      host.querySelector('[data-testid="firmware-track-update-badge"]')?.textContent?.trim(),
    ).toBe('Update');

    // 切至回滚原厂 1.2.5 时不展示「解锁 0–100」横幅
    otaStore.selectRollbackStock125();
    flushSync();
    expect(host.querySelector('[data-testid="firmware-legacy-v2-upgrade-banner"]')).toBeNull();
  });

  it('FirmwareView 在最新版 v2-full（100 档）与原厂 1.2.5 同轨道选择时展示克制的单行内联说明而非大横幅', () => {
    deviceStore.snapshot = makeSnapshot('V2Full', {
      firmwareVersion: '1.2.5',
      masterVolumeMax: 100,
      firmwareUpdate: {
        ...createDisconnectedSnapshot().firmwareUpdate,
        state: 'up_to_date',
        updateAvailable: false,
        installedBuildRev: 3,
      },
    });
    otaStore.selectTarget('v2-full');

    instance = mount(FirmwareView, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="firmware-legacy-v2-upgrade-banner"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-current-update-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-track-update-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-same-track-notice-banner"]')).toBeNull();

    const v2Notice = host.querySelector('[data-testid="firmware-same-track-inline-note"]');
    expect(v2Notice).not.toBeNull();
    expect(v2Notice?.textContent).toContain('音箱已是最新 v2-full');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(v2Notice?.textContent).toContain('Speaker already runs the latest v2-full');

    // 原厂 1.2.5 选中原厂 1.2.5
    i18nStore.setLocale('zh-CN');
    deviceStore.snapshot = makeSnapshot('Stock125', {
      firmwareVersion: '1.2.5',
      masterVolumeMax: 16,
      firmwareUpdate: {
        ...createDisconnectedSnapshot().firmwareUpdate,
        state: 'stock_optional_upgrade',
        updateAvailable: false,
        installedBuildRev: null,
      },
    });
    otaStore.selectRollbackStock125();
    flushSync();

    expect(host.querySelector('[data-testid="firmware-same-track-notice-banner"]')).toBeNull();
    const stockNotice = host.querySelector('[data-testid="firmware-same-track-inline-note"]');
    expect(stockNotice).not.toBeNull();
    expect(stockNotice?.textContent).toContain('原厂 1.2.5');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(stockNotice?.textContent).toContain('Stock 1.2.5');

    // 若音箱为更新的原厂 1.2.6，不误报「已是原厂 1.2.5」
    deviceStore.snapshot = makeSnapshot('Stock125', {
      firmwareVersion: '1.2.6',
      masterVolumeMax: 16,
      firmwareUpdate: {
        ...createDisconnectedSnapshot().firmwareUpdate,
        state: 'stock_optional_upgrade',
        updateAvailable: false,
        installedBuildRev: null,
      },
    });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-same-track-inline-note"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-newer-device-stock-banner"]')).not.toBeNull();
  });

  it('FirmwareView 在移动端（iOS）同样展示旧版 v2 升级横幅与徽章', () => {
    deviceStore.snapshot = makeSnapshot('V2Full', {
      masterVolumeMax: 16,
      platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
    });
    otaStore.selectTarget('v2-full');

    instance = mount(FirmwareView, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="firmware-legacy-v2-upgrade-banner"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-track-update-badge"]')).not.toBeNull();
  });

  it('ConsoleView 仅在已连接旧版 v2（masterVolumeMax < 100 且支持软件主音量）时展示 16 档升级直达链接', () => {
    deviceStore.snapshot = makeSnapshot('V2Full', {
      masterVolumeMax: 16,
      capabilities: { ...capabilitiesForTrack('V2Full'), supports_hid_master_vol: true },
    });
    deviceStore.activeSection = 'console';

    instance = mount(ConsoleView, { target: host });
    flushSync();

    const hintBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="console-legacy-v2-volume-hint"]',
    );
    expect(hintBtn).not.toBeNull();
    expect(hintBtn?.textContent?.trim()).toBe(
      '当前固件为 16 档步进 · 重刷新版 v2 固件可解锁 0–100 精细调节 →',
    );

    i18nStore.setLocale('en-US');
    flushSync();
    expect(hintBtn?.textContent?.trim()).toBe(
      '16-step legacy firmware · Reflash latest v2 to unlock 0–100 fine volume →',
    );

    // 相对音量模式下同样可见
    deviceStore.volumeControlMode = 'relative';
    flushSync();
    expect(host.querySelector('[data-testid="console-legacy-v2-volume-hint"]')).not.toBeNull();

    // 点击直达固件升级页
    hintBtn?.click();
    flushSync();
    expect(deviceStore.activeSection).toBe('firmware');

    // 最新版 100 档 v2-full 不展示
    deviceStore.snapshot = makeSnapshot('V2Full', {
      masterVolumeMax: 100,
      capabilities: { ...capabilitiesForTrack('V2Full'), supports_hid_master_vol: true },
    });
    flushSync();
    expect(host.querySelector('[data-testid="console-legacy-v2-volume-hint"]')).toBeNull();

    // 原厂 1.2.5 不展示
    deviceStore.snapshot = makeSnapshot('Stock125', {
      masterVolumeMax: 16,
    });
    flushSync();
    expect(host.querySelector('[data-testid="console-legacy-v2-volume-hint"]')).toBeNull();

    // 离线态不展示
    deviceStore.snapshot = createDisconnectedSnapshot();
    flushSync();
    expect(host.querySelector('[data-testid="console-legacy-v2-volume-hint"]')).toBeNull();

    // 移动端旧版 v2-full 展示且具备 >= 44px 触控高度
    deviceStore.snapshot = makeSnapshot('V2Full', {
      masterVolumeMax: 16,
      platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
    });
    flushSync();
    const mobileHint = host.querySelector<HTMLButtonElement>(
      '[data-testid="console-legacy-v2-volume-hint"]',
    );
    expect(mobileHint).not.toBeNull();
    expect(mobileHint?.className).toContain('min-h-[44px]');
  });
});

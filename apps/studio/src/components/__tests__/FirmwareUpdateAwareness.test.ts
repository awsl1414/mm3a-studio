import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../../App.svelte';
import {
  capabilitiesForTrack,
  createDisconnectedSnapshot,
  createFirmwareUpdateStatus,
} from '../../lib/constants';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import { deviceStore, i18nStore, otaStore } from '../../lib/stores';
import type { FirmwareTrack, StudioSnapshotDto } from '../../lib/types';
import ConsoleView from '../ConsoleView.svelte';
import FirmwareBadge from '../FirmwareBadge.svelte';
import FirmwareView from '../FirmwareView.svelte';
import MobileBottomDock from '../mobile/MobileBottomDock.svelte';

function makeConnectedSnapshot(
  track: FirmwareTrack,
  installedBuildRev: number | null,
  overrides: Partial<StudioSnapshotDto> = {},
): StudioSnapshotDto {
  const base = createDisconnectedSnapshot();
  return {
    ...base,
    connected: true,
    connectionPhase: 'connected',
    transportMode: 'usb_hid+ble_gaia',
    canControlOffTimer: true,
    firmwareTrack: track,
    firmwareVersion: track === 'Stock125' ? '1.2.5' : `1.2.5-${track.toLowerCase()}`,
    firmwareUpdate: createFirmwareUpdateStatus(true, track, installedBuildRev),
    capabilities: {
      ...capabilitiesForTrack(track),
      master_vol_max: track === 'Stock125' ? 16 : 100,
      firmware_build_rev: installedBuildRev,
    },
    masterVolume: track === 'Stock125' ? 12 : 70,
    masterVolumeMax: track === 'Stock125' ? 16 : 100,
    platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    ...overrides,
  };
}

describe('同轨道自定义固件更新感知 UI 端到端行为回归', () => {
  let host: HTMLDivElement;
  let instance: ReturnType<typeof mount> | null = null;
  let prevSnapshot: StudioSnapshotDto;
  let prevHydrated: boolean;
  let prevPreviewMode: boolean;
  let prevSection: typeof deviceStore.activeSection;
  let prevTarget: typeof otaStore.selectedTarget;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    prevSnapshot = deviceStore.snapshot;
    prevHydrated = deviceStore.hydrated;
    prevPreviewMode = deviceStore.isPreviewMode;
    prevSection = deviceStore.activeSection;
    prevTarget = otaStore.selectedTarget;
    deviceStore.hydrated = true;
    deviceStore.isPreviewMode = false;
    deviceStore.activeSection = 'console';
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
    deviceStore.isPreviewMode = prevPreviewMode;
    deviceStore.activeSection = prevSection;
    otaStore.selectedTarget = prevTarget;
    i18nStore.setLocale('zh-CN');
    vi.restoreAllMocks();
  });

  it('未连接时 FirmwareView 仍清晰展示本机内置固件 v2-r2，不误报可升级角标且可展开更新要点', () => {
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    };

    instance = mount(FirmwareView, { target: host });
    flushSync();

    const bundledBadge = host.querySelector('[data-testid="firmware-bundled-version-badge"]');
    expect(bundledBadge?.textContent).toContain('本机内置固件：v2-r2');
    expect(host.querySelector('[data-testid="firmware-current-update-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-current-uptodate-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-one-click-same-track-btn"]')).toBeNull();

    const toggle = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-whats-new-toggle"]',
    );
    expect(toggle).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-whats-new-list"]')).toBeNull();

    toggle?.click();
    flushSync();

    const list = host.querySelector('[data-testid="firmware-whats-new-list"]');
    expect(list).not.toBeNull();
    expect(list?.querySelectorAll('li').length).toBe(4);
  });

  it('已连接旧版 v2-full（installedBuildRev=0 与 1）展示侧栏/底栏红点、顶栏下拉跳转、主控台可收起提示条与固件页版本对比及一键合成', () => {
    // 1. FirmwareView 版本对比与一键生成（installedBuildRev = 0 -> 早期版本）
    deviceStore.snapshot = makeConnectedSnapshot('V2Full', 0);
    const prepareSpy = vi.spyOn(otaStore, 'prepareOfficialFirmware').mockResolvedValue(null);

    instance = mount(FirmwareView, { target: host });
    flushSync();

    expect(
      host.querySelector('[data-testid="firmware-current-update-badge"]')?.textContent,
    ).toContain('可升级');
    expect(
      host.querySelector('[data-testid="firmware-version-comparison"]')?.textContent,
    ).toContain('当前音箱：v2-full（早期版本） → 最新内置：v2-full（v2-r2）');
    expect(
      host.querySelector('[data-testid="firmware-bundled-version-badge"]')?.textContent,
    ).toContain('本机内置固件：v2-r2');

    const oneClickBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-one-click-same-track-btn"]',
    );
    expect(oneClickBtn?.textContent).toContain('一键生成最新 v2-full（v2-r2）');
    otaStore.selectTarget('v2-lite');
    flushSync();
    oneClickBtn?.click();
    flushSync();
    expect(otaStore.selectedTarget).toBe('v2-full');
    expect(prepareSpy).toHaveBeenCalledTimes(1);

    // 切至 installedBuildRev = 1 -> 显示 r1
    deviceStore.snapshot = makeConnectedSnapshot('V2Full', 1);
    flushSync();
    expect(
      host.querySelector('[data-testid="firmware-version-comparison"]')?.textContent,
    ).toContain('当前音箱：v2-full（r1） → 最新内置：v2-full（v2-r2）');

    void unmount(instance);
    instance = null;

    // 2. FirmwareBadge 顶栏胶囊琥珀点 + 下拉快捷跳转固件页
    deviceStore.activeSection = 'console';
    instance = mount(FirmwareBadge, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="topbar-firmware-update-dot"]')).not.toBeNull();
    host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]')?.click();
    flushSync();

    const updateAction = document.body.querySelector<HTMLButtonElement>(
      '[data-testid="connection-popover-firmware-update-action"]',
    );
    expect(updateAction?.textContent).toContain('发现同轨道新版固件 (v2-r2)');
    updateAction?.click();
    flushSync();
    expect(deviceStore.activeSection).toBe('firmware');

    void unmount(instance);
    instance = null;

    // 3. ConsoleView 顶栏单行提示条可跳转且可按会话收起
    deviceStore.activeSection = 'console';
    instance = mount(ConsoleView, { target: host });
    flushSync();

    const strip = host.querySelector('[data-testid="console-firmware-update-strip"]');
    expect(strip?.textContent).toContain(
      '检测到音箱正在运行旧版 v2-full，本机已内置 v2-r2 稳定性更新',
    );
    host.querySelector<HTMLButtonElement>('[data-testid="console-firmware-update-cta"]')?.click();
    flushSync();
    expect(deviceStore.activeSection).toBe('firmware');

    host
      .querySelector<HTMLButtonElement>('[data-testid="console-firmware-update-dismiss"]')
      ?.click();
    flushSync();
    expect(host.querySelector('[data-testid="console-firmware-update-strip"]')).toBeNull();

    void unmount(instance);
    instance = null;

    // 4. 侧栏与移动端底栏红点呈现
    deviceStore.activeSection = 'console';
    instance = mount(App, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-nav-update-dot"]')).not.toBeNull();

    void unmount(instance);
    instance = null;

    instance = mount(MobileBottomDock, {
      target: host,
      props: {
        activeTab: 'console',
        onChange: () => {},
        tabs: [
          { id: 'console', iconKey: 'radio', label: '主控台' },
          { id: 'eq_community', iconKey: 'sliders', label: '调音台' },
          { id: 'device_hub', iconKey: 'cpu', label: '设备与固件', showUpdateDot: true },
          { id: 'settings', iconKey: 'settings', label: '设置' },
        ],
      },
    });
    flushSync();
    expect(host.querySelector('[data-testid="mobile-dock-firmware-update-dot"]')).not.toBeNull();
  });

  it('已升级至最新 v2-full（installedBuildRev=2）展示「已是最新」并隐藏全部更新红点与横幅', () => {
    deviceStore.snapshot = makeConnectedSnapshot('V2Full', 2);

    instance = mount(FirmwareView, { target: host });
    flushSync();
    expect(
      host.querySelector('[data-testid="firmware-current-uptodate-badge"]')?.textContent,
    ).toContain('已是最新');
    expect(
      host.querySelector('[data-testid="firmware-version-uptodate-line"]')?.textContent,
    ).toContain('当前音箱：v2-full（v2-r2）');
    expect(host.querySelector('[data-testid="firmware-current-update-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-one-click-same-track-btn"]')).toBeNull();

    void unmount(instance);
    instance = null;

    instance = mount(FirmwareBadge, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="topbar-firmware-update-dot"]')).toBeNull();

    void unmount(instance);
    instance = null;

    instance = mount(ConsoleView, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="console-firmware-update-strip"]')).toBeNull();

    void unmount(instance);
    instance = null;

    instance = mount(App, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-nav-update-dot"]')).toBeNull();
  });

  it('已连接原厂 Stock125 时绝不显示打扰式更新红点、横幅或下拉升级项', () => {
    deviceStore.snapshot = makeConnectedSnapshot('Stock125', null);

    instance = mount(App, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-nav-update-dot"]')).toBeNull();

    void unmount(instance);
    instance = null;

    instance = mount(FirmwareBadge, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="topbar-firmware-update-dot"]')).toBeNull();
    host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]')?.click();
    flushSync();
    expect(
      document.body.querySelector('[data-testid="connection-popover-firmware-update-action"]'),
    ).toBeNull();

    void unmount(instance);
    instance = null;

    instance = mount(ConsoleView, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="console-firmware-update-strip"]')).toBeNull();

    void unmount(instance);
    instance = null;

    instance = mount(FirmwareView, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-current-update-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-current-uptodate-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-one-click-same-track-btn"]')).toBeNull();
    expect(
      host.querySelector('[data-testid="firmware-bundled-version-badge"]')?.textContent,
    ).toContain('本机内置固件：v2-r2');
  });

  it('纯 BLE 非蓝牙背景态未核验构建号（installedBuildRev=null）不误报可升级红点也不伪造已是最新', () => {
    const status = createFirmwareUpdateStatus(true, 'V2Full', null);
    expect(status.state).toBe('unknown_disconnected');
    expect(status.updateAvailable).toBe(false);
    expect(status.installedBuildRev).toBeNull();

    deviceStore.snapshot = makeConnectedSnapshot('V2Full', null);

    instance = mount(FirmwareView, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-current-update-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-current-uptodate-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-one-click-same-track-btn"]')).toBeNull();
    expect(
      host.querySelector('[data-testid="firmware-bundled-version-badge"]')?.textContent,
    ).toContain('本机内置固件：v2-r2');

    void unmount(instance);
    instance = null;

    instance = mount(ConsoleView, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="console-firmware-update-strip"]')).toBeNull();

    void unmount(instance);
    instance = null;

    instance = mount(App, { target: host });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-nav-update-dot"]')).toBeNull();
  });
});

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

  it('未连接时 FirmwareView 仍清晰展示本机内置固件 v2-r3，不误报可升级角标且可展开更新要点', () => {
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    };

    instance = mount(FirmwareView, { target: host });
    flushSync();

    const bundledBadge = host.querySelector('[data-testid="firmware-bundled-version-badge"]');
    expect(bundledBadge?.textContent).toContain('本机内置固件：v2-r3');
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
    ).toContain('当前音箱：v2-full（早期版本） → 最新内置：v2-full（v2-r3）');
    expect(
      host.querySelector('[data-testid="firmware-bundled-version-badge"]')?.textContent,
    ).toContain('本机内置固件：v2-r3');

    // 同轨 + auto 模式：高亮卡不重复渲染构建按钮，Step 1 仅存在 1 个主 CTA（底部一键准备并进入预检）
    expect(host.querySelector('[data-testid="firmware-one-click-same-track-btn"]')).toBeNull();
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);
    const prepareBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-auto-prepare-btn"]',
    );
    expect(prepareBtn?.textContent).toContain('一键准备 v2-full（v2-r3）并进入预检');

    // 切换至其他轨道（v2-lite）时：高亮卡出现紧凑次级快捷切换按钮，Step 1 仍严格至多 1 个主 CTA
    otaStore.selectTarget('v2-lite');
    flushSync();
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);
    const switchBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-one-click-same-track-btn"]',
    );
    expect(switchBtn?.textContent).toContain('切换到 v2-full（v2-r3）并准备');
    expect(switchBtn?.classList.contains('studio-btn-primary')).toBe(false);
    switchBtn?.click();
    flushSync();
    expect(otaStore.selectedTarget).toBe('v2-full');
    expect(prepareSpy).toHaveBeenCalledTimes(1);

    // 切至 installedBuildRev = 2 -> 显示 r2
    deviceStore.snapshot = makeConnectedSnapshot('V2Full', 2);
    flushSync();
    expect(
      host.querySelector('[data-testid="firmware-version-comparison"]')?.textContent,
    ).toContain('当前音箱：v2-full（r2） → 最新内置：v2-full（v2-r3）');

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
    expect(updateAction?.textContent).toContain('发现同轨道新版固件 (v2-r3)');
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
      '检测到音箱正在运行旧版 v2-full，本机已内置 v2-r3 稳定性更新',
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

  it('已升级至最新 v2-full（installedBuildRev=3）展示「已是最新」并隐藏全部更新红点与横幅', () => {
    deviceStore.snapshot = makeConnectedSnapshot('V2Full', 3);

    instance = mount(FirmwareView, { target: host });
    flushSync();
    expect(
      host.querySelector('[data-testid="firmware-current-uptodate-badge"]')?.textContent,
    ).toContain('已是最新');
    expect(
      host.querySelector('[data-testid="firmware-version-uptodate-line"]')?.textContent,
    ).toContain('当前音箱：v2-full（v2-r3）');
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
    ).toContain('本机内置固件：v2-r3');
  });

  it('纯 BLE 非蓝牙背景态未核验构建号（installedBuildRev=null）诚实展示 UnverifiedInBackground 卡片与展开的更新要点，且绝不重复渲染或误报红点', () => {
    const status = createFirmwareUpdateStatus(true, 'V2Full', null);
    expect(status.state).toBe('unverified_in_background');
    expect(status.updateAvailable).toBe(false);
    expect(status.installedBuildRev).toBeNull();

    deviceStore.snapshot = makeConnectedSnapshot('V2Full', null, {
      transportMode: 'ble_gaia',
      inputSource: 'Usb',
    });
    const prepareSpy = vi.spyOn(otaStore, 'prepareOfficialFirmware').mockResolvedValue(null);

    instance = mount(FirmwareView, { target: host });
    flushSync();

    // 严禁重复渲染更新要点卡，且移除冗余三步引导与大蓝同轨重刷横幅
    expect(host.querySelectorAll('[data-testid="firmware-update-highlights-card"]')).toHaveLength(
      1,
    );
    expect(
      host.querySelector('[data-testid="onboarding-guide-firmware-calm-overview"]'),
    ).toBeNull();
    expect(host.querySelector('[data-testid="firmware-same-track-notice-banner"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-current-update-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-current-uptodate-badge"]')).toBeNull();
    expect(
      host.querySelector('[data-testid="firmware-current-unverified-badge"]')?.textContent,
    ).toContain('版本待核验');
    expect(host.querySelector('[data-testid="firmware-one-click-same-track-btn"]')).toBeNull();
    expect(
      host.querySelector('[data-testid="firmware-unverified-background-hint"]')?.textContent,
    ).toContain('切至蓝牙模式');
    const highlightsList = host.querySelector('[data-testid="firmware-whats-new-list"]');
    expect(highlightsList).not.toBeNull();
    expect(highlightsList?.querySelectorAll('li').length).toBe(4);
    expect(
      host.querySelector('[data-testid="firmware-bundled-version-badge"]')?.textContent,
    ).toContain('本机内置固件：v2-r3');

    // 已处于匹配轨道 + auto 模式时绝不重复渲染 firmware-unverified-build-btn，全页严格单主 CTA
    expect(host.querySelector('[data-testid="firmware-unverified-build-btn"]')).toBeNull();
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);

    // 切至其他轨道后才展示快捷切换按钮，点击后切回 v2-full 并触发准备
    otaStore.selectTarget('v2-lite');
    flushSync();
    const unverifiedSwitchBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-unverified-build-btn"]',
    );
    expect(unverifiedSwitchBtn?.textContent).toContain('切换到 v2-full（v2-r3）并准备');
    unverifiedSwitchBtn?.click();
    flushSync();
    expect(otaStore.selectedTarget).toBe('v2-full');
    expect(prepareSpy).toHaveBeenCalledTimes(1);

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

  it('FirmwareView Step 1 永不重复渲染更新要点卡，Step 2 准确展示非蓝牙模式阻断提示且隐藏无关蓝灯提示，Step 3 失败态提供一键返回预检重试且无重复状态条', () => {
    // 1. UpdateAvailable 态下更新要点卡严格只出现 1 次
    deviceStore.snapshot = makeConnectedSnapshot('V2Full', 0);
    instance = mount(FirmwareView, { target: host });
    flushSync();
    expect(host.querySelectorAll('[data-testid="firmware-update-highlights-card"]')).toHaveLength(
      1,
    );
    expect(host.querySelector('[data-testid="firmware-update-diff-pill"]')?.textContent).toContain(
      '早期版本 → v2-r3',
    );

    // 2. Step 2：蓝牙已连接但处于 USB 输入源（not_in_bluetooth_mode）-> 准确提示「未处于蓝牙模式」且隐藏无关蓝灯长按提示
    otaStore.inspectedPatch = {
      valid: true,
      fileName: 'MM3A-v2-full.fot',
      path: '/tmp/MM3A-v2-full.fot',
      sizeBytes: 857088,
      sha256: 'abc',
      romProductId: '0xC6A3A868',
      bootTag: 'MM3A',
      crcValid: true,
      magicValid: true,
      rejectionReason: null,
      detectedProfile: 'v2-full',
      xresSilentPack: false,
    };
    otaStore.preflight = {
      ready: false,
      fotPath: '/tmp/MM3A-v2-full.fot',
      bleConnected: true,
      usbDisconnected: true,
      gaiaCoreVerified: true,
      batteryOrAcStable: true,
      fotVerified: true,
      blockingReason: 'not_in_bluetooth_mode',
      warnings: [],
      checks: [
        { id: 'ble_link', passed: false, detail: 'not in bt' },
        { id: 'usb_unplugged', passed: true, detail: 'ok' },
        { id: 'gaia_core', passed: true, detail: 'ok' },
        { id: 'ac_power', passed: true, detail: 'ok' },
        { id: 'fot_gate', passed: true, detail: 'ok' },
      ],
    };
    flushSync();
    host
      .querySelector<HTMLButtonElement>(
        '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="2"]',
      )
      ?.click();
    flushSync();

    expect(host.querySelector('[data-testid="firmware-step-2"]')?.textContent).toContain(
      '蓝牙已连接，但音箱未处于蓝牙模式',
    );
    expect(
      host.querySelector('[data-testid="firmware-preflight-blocking-hint"]')?.textContent,
    ).toContain('音箱未处于蓝牙模式');
    expect(host.querySelector('[data-testid="firmware-step2-blue-led-tip"]')).toBeNull();

    // 3. Step 3：失败终态不重复渲染 firmware-ota-status-notice，且提供「返回连接预检重试」一键恢复
    otaStore.preflight = {
      ...otaStore.preflight,
      ready: true,
      blockingReason: null,
      checks: otaStore.preflight.checks.map((c) => ({ ...c, passed: true })),
    };
    flushSync();
    host
      .querySelector<HTMLButtonElement>(
        '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="3"]',
      )
      ?.click();
    flushSync();

    otaStore.preflight = null;
    otaStore.syncOtaStatus({
      phase: 'failed',
      blocksSent: 120,
      totalBlocks: 1674,
      minPostCommitHoldMs: 5000,
      holdRemainingMs: 0,
      lastError: 'BLE link dropped',
    });
    flushSync();

    expect(host.querySelector('[data-testid="firmware-ota-progress-card"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-ota-status-notice"]')).toBeNull();
    const retryBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-ota-retry-preflight-btn"]',
    );
    expect(retryBtn?.textContent).toContain('返回连接预检重试');
    retryBtn?.click();
    flushSync();
    expect(otaStore.otaProgress.phase).toBe('idle');
    expect(host.querySelector('[data-testid="firmware-step-2"]')).not.toBeNull();
  });
});

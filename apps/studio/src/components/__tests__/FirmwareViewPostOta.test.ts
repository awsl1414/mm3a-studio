import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDisconnectedSnapshot, FOT_CONSTANTS } from '../../lib/constants';
import { MockStudioTransport } from '../../lib/mock-transport';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import { buildOtaLinkKey, deviceStore, i18nStore, otaStore } from '../../lib/stores';
import type { FirmwareTrack, OtaPreflightDto, StudioSnapshotDto } from '../../lib/types';
import FirmwareView from '../FirmwareView.svelte';

function makeReadyPreflight(fotPath = '/mock/firmware/patched/MM3A-v2-full.fot'): OtaPreflightDto {
  return {
    ready: true,
    fotPath,
    usbDisconnected: true,
    bleConnected: true,
    gaiaCoreVerified: true,
    batteryOrAcStable: true,
    fotVerified: true,
    blockingReason: null,
    checks: [
      { id: 'fot_gate', passed: true, detail: 'ok' },
      { id: 'ble_link', passed: true, detail: 'ok' },
      { id: 'usb_unplugged', passed: true, detail: 'ok' },
      { id: 'gaia_core', passed: true, detail: 'ok' },
      { id: 'ac_power', passed: true, detail: 'ok' },
    ],
    warnings: [],
  };
}

function makeBleOnlineSnapshot(track: FirmwareTrack): StudioSnapshotDto {
  const base = createDisconnectedSnapshot();
  return {
    ...base,
    connected: true,
    firmwareTrack: track,
    firmwareVersion: track === 'Stock125' ? '1.2.5' : '2.0.0',
    transportMode: 'ble_gaia',
    inputSource: 'Bluetooth',
  };
}

function makeDisconnectedSnapshot(track: FirmwareTrack): StudioSnapshotDto {
  const base = createDisconnectedSnapshot();
  return {
    ...base,
    connected: false,
    firmwareTrack: track,
    firmwareVersion: track === 'Stock125' ? '1.2.5' : '2.0.0',
    transportMode: 'disconnected',
    inputSource: 'Bluetooth',
  };
}

async function flushAsyncTicks(rounds = 4): Promise<void> {
  for (let i = 0; i < rounds; i += 1) {
    await Promise.resolve();
  }
  flushSync();
}

describe('FirmwareView 完刷重启重连体验与二次刷机安全门禁（挂载 DOM 黑盒）', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;
  let transport: MockStudioTransport;
  const prevSnapshot = deviceStore.snapshot;
  const prevPlatform = deviceStore.extendedPlatform;
  const prevPreview = deviceStore.isPreviewMode;
  const prevSection = deviceStore.activeSection;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    transport = new MockStudioTransport('V2Full');
    otaStore.destroy();
    otaStore.attachTransport(transport);
    otaStore.selectedTarget = 'v2-full';
    otaStore.clearFot();
    otaStore.resetChecklist();
    i18nStore.setLocale('zh-CN');
    deviceStore.extendedPlatform = PLATFORM_CAPABILITY_MATRIX.macos;
    deviceStore.isPreviewMode = false;
    deviceStore.activeSection = 'firmware';
    deviceStore.snapshot = makeBleOnlineSnapshot('V2Full');
    otaStore.syncDeviceLinkState(buildOtaLinkKey(deviceStore.snapshot, false));
  });

  afterEach(() => {
    if (instance) {
      unmount(instance);
      instance = null;
    }
    otaStore.destroy();
    deviceStore.snapshot = prevSnapshot;
    deviceStore.extendedPlatform = prevPlatform;
    deviceStore.isPreviewMode = prevPreview;
    deviceStore.activeSection = prevSection;
    i18nStore.setLocale('zh-CN');
    vi.restoreAllMocks();
    host.remove();
  });

  function getStepPill(step: 1 | 2 | 3): HTMLButtonElement | null {
    return host.querySelector(
      `[data-testid="firmware-wizard-stepper"] button[data-wizard-step="${step}"]`,
    );
  }

  async function runFlashToCompleted(sourceTrack: FirmwareTrack): Promise<void> {
    deviceStore.snapshot = makeBleOnlineSnapshot(sourceTrack);
    otaStore.syncDeviceLinkState(buildOtaLinkKey(deviceStore.snapshot, false));

    vi.spyOn(transport, 'runOtaPreflight').mockResolvedValue(makeReadyPreflight());
    vi.spyOn(transport, 'startBleFf15Ota').mockResolvedValue({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    flushSync();

    getStepPill(2)?.click();
    await flushAsyncTicks();
    getStepPill(3)?.click();
    flushSync();

    for (let i = 0; i < 5; i += 1) {
      host
        .querySelector<HTMLInputElement>(
          `[data-testid="firmware-safety-step-${i}"] input[type="checkbox"]`,
        )
        ?.click();
    }
    flushSync();

    await otaStore.startBleFf15Ota(undefined, sourceTrack);
    otaStore.syncOtaStatus({
      phase: 'streaming',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    otaStore.syncOtaStatus({
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 5_000,
      lastError: null,
    });
    otaStore.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    flushSync();
  }

  it('真机完刷全链路（waiting_reboot -> reconnecting -> reconnected）：不掉 01/02、Step 2 不闪红、无重复灰条且提供清晰完成操作', async () => {
    await runFlashToCompleted('V2Full');

    const banner = () => host.querySelector('[data-testid="firmware-ota-completed-banner"]');
    const collapsedStep2 = () => host.querySelector('[data-testid="firmware-collapsed-step-2"]');
    const checkboxes = () =>
      Array.from(
        host.querySelectorAll<HTMLInputElement>(
          '[data-testid^="firmware-safety-step-"] input[type="checkbox"]',
        ),
      );

    // 1. 刚进入 completed（waiting_reboot）：等待指示灯出现，无重复灰条，底部切换为完成动作而非「还差 N 项确认」
    expect(banner()?.getAttribute('data-reconnect-state')).toBe('waiting_reboot');
    expect(banner()?.textContent).toContain('升级已完成 · 音箱约 6 秒后自动重启');
    expect(banner()?.textContent).toContain('等待音箱重启并重连…');
    expect(host.querySelector('[data-testid="firmware-ota-status-notice"]')).toBeNull();
    expect(host.textContent).not.toContain('还差');
    expect(host.textContent).not.toContain('开始无线升级');
    expect(host.querySelector('[data-testid="firmware-ota-done-console-btn"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-ota-restart-btn"]')).not.toBeNull();
    expect(collapsedStep2()?.getAttribute('data-ready')).toBe('1');
    expect(collapsedStep2()?.textContent).toContain('预检通过');
    expect(checkboxes()).toHaveLength(5);
    expect(checkboxes().every((cb) => cb.checked && cb.disabled)).toBe(true);

    // 2. 音箱自动重启断连 -> reconnecting：Step 2 保持绿色预检通过，01/02 不被误取消
    deviceStore.snapshot = makeDisconnectedSnapshot('V2Full');
    await flushAsyncTicks();

    expect(otaStore.postOtaReconnectState).toBe('reconnecting');
    expect(banner()?.getAttribute('data-reconnect-state')).toBe('reconnecting');
    expect(banner()?.textContent).toContain('音箱正在重启，等待重新连接…');
    expect(collapsedStep2()?.getAttribute('data-ready')).toBe('1');
    expect(collapsedStep2()?.textContent).toContain('预检通过');
    expect(collapsedStep2()?.textContent).not.toContain('待运行连接预检');
    expect(otaStore.checkedCount).toBe(5);
    expect(checkboxes().every((cb) => cb.checked && cb.disabled)).toBe(true);
    expect(host.textContent).not.toContain('还差');
    expect(host.querySelector('[data-testid="firmware-ota-status-notice"]')).toBeNull();

    // 3. 音箱重启完成并重新连回蓝牙 -> reconnected：平滑切为翡翠绿上线横幅并展示实时轨道与蓝牙连接
    deviceStore.snapshot = makeBleOnlineSnapshot('V2Full');
    await flushAsyncTicks();

    expect(otaStore.postOtaReconnectState).toBe('reconnected');
    expect(banner()?.getAttribute('data-reconnect-state')).toBe('reconnected');
    expect(banner()?.textContent).toContain('升级完成 · 音箱已重启并重新连接');
    expect(banner()?.textContent).toContain('v2-full · 蓝牙');
    expect(collapsedStep2()?.getAttribute('data-ready')).toBe('1');
    expect(otaStore.checkedCount).toBe(5);
    expect(otaStore.canStartFlash).toBe(false);
    expect(host.querySelector('[data-testid="firmware-ota-status-notice"]')).toBeNull();

    // 双语切换至 en-US 同步验证
    i18nStore.setLocale('en-US');
    flushSync();
    expect(banner()?.textContent).toContain('Update Complete · Speaker Rebooted and Reconnected');
    expect(banner()?.textContent).toContain('v2-full · Bluetooth');
    expect(
      host.querySelector('[data-testid="firmware-ota-done-console-btn"]')?.textContent,
    ).toContain('Back to Console');
    expect(host.querySelector('[data-testid="firmware-ota-restart-btn"]')?.textContent).toContain(
      'Prepare Another Firmware',
    );
  });

  it('点击「重新准备 / 升级其他固件」彻底重置终态、清空旧预检与 01/02 并返回 Step 1，二次刷机仍须重新预检确认', async () => {
    await runFlashToCompleted('V2Full');

    // 经历重启断连与重连
    deviceStore.snapshot = makeDisconnectedSnapshot('V2Full');
    await flushAsyncTicks();
    deviceStore.snapshot = makeBleOnlineSnapshot('V2Full');
    await flushAsyncTicks();
    expect(otaStore.postOtaReconnectState).toBe('reconnected');

    host.querySelector<HTMLButtonElement>('[data-testid="firmware-ota-restart-btn"]')?.click();
    await flushAsyncTicks();

    expect(otaStore.otaProgress.phase).toBe('idle');
    expect(otaStore.postOtaReconnectState).toBe('idle');
    expect(otaStore.pendingPostOtaLinkReset).toBe(false);
    expect(otaStore.preflight).toBeNull();
    expect(otaStore.checklist).toEqual([false, false, true, true, true]);
    expect(otaStore.canStartFlash).toBe(false);
    expect(getStepPill(1)?.getAttribute('data-active')).toBe('1');
    expect(host.querySelector('[data-testid="firmware-ota-completed-banner"]')).toBeNull();
  });

  it('点击「返回主控台」清空完刷终态并切换 activeSection 到 console', async () => {
    await runFlashToCompleted('V2Full');

    deviceStore.snapshot = makeDisconnectedSnapshot('V2Full');
    await flushAsyncTicks();
    deviceStore.snapshot = makeBleOnlineSnapshot('V2Full');
    await flushAsyncTicks();

    host.querySelector<HTMLButtonElement>('[data-testid="firmware-ota-done-console-btn"]')?.click();
    await flushAsyncTicks();

    expect(deviceStore.activeSection).toBe('console');
    expect(otaStore.otaProgress.phase).toBe('idle');
    expect(otaStore.postOtaReconnectState).toBe('idle');
    expect(otaStore.preflight).toBeNull();
    expect(otaStore.checklist).toEqual([false, false, true, true, true]);
  });

  it('从原厂 1.2.5 首刷完成后先保留琥珀色长按旋钮指引，待音箱重启上线后平滑切至已重连成功态', async () => {
    await runFlashToCompleted('Stock125');

    const banner = () => host.querySelector('[data-testid="firmware-ota-completed-banner"]');
    expect(banner()?.getAttribute('data-reconnect-state')).toBe('waiting_reboot');
    expect(banner()?.className).toContain('border-accent-amber');
    expect(banner()?.textContent).toContain('升级已完成 · 请长按音箱旋钮 2–3 秒开机');
    expect(banner()?.textContent).toContain('等待音箱重启并重连…');

    // 音箱断连待机 -> 保持琥珀色指引并显示正在等待重连
    deviceStore.snapshot = makeDisconnectedSnapshot('Stock125');
    await flushAsyncTicks();
    expect(banner()?.getAttribute('data-reconnect-state')).toBe('reconnecting');
    expect(banner()?.className).toContain('border-accent-amber');
    expect(banner()?.textContent).toContain('升级已完成 · 请长按音箱旋钮 2–3 秒开机');
    expect(banner()?.textContent).toContain('音箱正在重启，等待重新连接…');

    // 用户长按旋钮开机，新固件 v2-full 上线 -> 平滑切换为翡翠绿已重连横幅
    deviceStore.snapshot = makeBleOnlineSnapshot('V2Full');
    await flushAsyncTicks();
    expect(banner()?.getAttribute('data-reconnect-state')).toBe('reconnected');
    expect(banner()?.className).toContain('border-accent-emerald');
    expect(banner()?.textContent).toContain('升级完成 · 音箱已重启并重新连接');
    expect(banner()?.textContent).toContain('v2-full · 蓝牙');
  });

  it('完刷后点击折叠 Step 2「修改」立即退出完成态、重置 01/02 并对新上线设备自动重跑连接预检', async () => {
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValue(makeReadyPreflight());
    await runFlashToCompleted('V2Full');
    const callsBeforeEdit = preflightSpy.mock.calls.length;

    deviceStore.snapshot = makeDisconnectedSnapshot('V2Full');
    await flushAsyncTicks();
    deviceStore.snapshot = makeBleOnlineSnapshot('V2Full');
    await flushAsyncTicks();

    host.querySelector<HTMLButtonElement>('[data-testid="firmware-collapsed-step-2"]')?.click();
    await flushAsyncTicks(6);

    expect(otaStore.otaProgress.phase).toBe('idle');
    expect(otaStore.checklist).toEqual([false, false, true, true, true]);
    expect(getStepPill(2)?.getAttribute('data-active')).toBe('1');
    expect(preflightSpy.mock.calls.length).toBeGreaterThan(callsBeforeEdit);
  });
});

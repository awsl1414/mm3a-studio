import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { capabilitiesForTrack, createDisconnectedSnapshot } from '../../lib/constants';
import { enUS, zhCN } from '../../lib/i18n';
import { diffSnapshotToReaction, formatReactionMessage } from '../../lib/mascot-reactions';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import { deviceStore, i18nStore } from '../../lib/stores';
import type { StudioSnapshotDto } from '../../lib/types';
import TrayApp from '../../TrayApp.svelte';
import AutomationView from '../AutomationView.svelte';

function makeOnlineSnapshot(overrides: Partial<StudioSnapshotDto> = {}): StudioSnapshotDto {
  return {
    ...createDisconnectedSnapshot(),
    connected: true,
    firmwareTrack: 'V2Full',
    firmwareVersion: '1.2.5-v2-full',
    capabilities: capabilitiesForTrack('V2Full'),
    transportMode: 'usb+ble',
    inputSource: 'Usb',
    masterVolume: 75,
    masterVolumeMax: 100,
    platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    ...overrides,
  };
}

describe('托盘绝对/相对模式切换、防折行读数、快捷键动态步幅与桌宠文案回归', () => {
  let host: HTMLDivElement;
  let instance: ReturnType<typeof mount> | null = null;
  let prevSnapshot: StudioSnapshotDto;
  let prevHydrated: boolean;
  let prevVolumeMode: typeof deviceStore.volumeControlMode;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    prevSnapshot = deviceStore.snapshot;
    prevHydrated = deviceStore.hydrated;
    prevVolumeMode = deviceStore.volumeControlMode;
    deviceStore.hydrated = true;
    deviceStore.volumeControlMode = 'absolute';
    deviceStore.snapshot = makeOnlineSnapshot();
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
    deviceStore.snapshot = prevSnapshot;
    deviceStore.hydrated = prevHydrated;
    deviceStore.volumeControlMode = prevVolumeMode;
    i18nStore.setLocale('zh-CN');
  });

  it('TrayApp 点击绝对/相对切换按钮会真实切换滑块与步进控件，并提供稳定 testid 与防折行样式', () => {
    instance = mount(TrayApp, { target: host });
    flushSync();

    const muteBtn = host.querySelector<HTMLButtonElement>('[data-testid="tray-mute-btn"]');
    const modeToggle = host.querySelector<HTMLButtonElement>(
      '[data-testid="tray-volume-mode-toggle"]',
    );
    const readout = host.querySelector<HTMLElement>('[data-testid="tray-volume-readout"]');

    expect(muteBtn).not.toBeNull();
    expect(modeToggle).not.toBeNull();
    expect(readout).not.toBeNull();
    expect(readout?.className).toContain('shrink-0');
    expect(readout?.className).toContain('whitespace-nowrap');
    expect(readout?.className).toContain('tabular-nums');
    expect(readout?.getAttribute('title')).toBe(zhCN.common.tray.volumeScaleReadoutTooltip);
    expect(readout?.getAttribute('title')).toContain('0.5 dB');

    // 绝对模式：渲染滑块，隐藏相对进度条与步进按钮
    expect(host.querySelector('input[type="range"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="tray-relative-volume-bar"]')).toBeNull();

    // 点击切换至相对模式：隐藏滑块，渲染进度条与 ±5 / ±1 步进按钮
    modeToggle?.click();
    flushSync();
    expect(deviceStore.volumeControlMode).toBe('relative');
    expect(host.querySelector('input[type="range"]')).toBeNull();
    expect(host.querySelector('[data-testid="tray-relative-volume-bar"]')).not.toBeNull();
    const stepLabels = Array.from(host.querySelectorAll('button')).map((b) =>
      b.textContent?.trim(),
    );
    expect(stepLabels).toContain('-5');
    expect(stepLabels).toContain('+5');

    // 再次点击切回绝对模式
    modeToggle?.click();
    flushSync();
    expect(deviceStore.volumeControlMode).toBe('absolute');
    expect(host.querySelector('input[type="range"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="tray-relative-volume-bar"]')).toBeNull();
  });

  it('AutomationView 随固件音量上限动态渲染 ±5 与 ±2 快捷键标签并展示真实聚焦作用域状态', () => {
    deviceStore.snapshot = makeOnlineSnapshot({ masterVolume: 60, masterVolumeMax: 100 });
    instance = mount(AutomationView, { target: host });
    flushSync();

    expect(host.textContent).toContain('音量 -5');
    expect(host.textContent).toContain('音量 +5');
    expect(host.textContent).toContain('窗口快捷键就绪');

    // 切换至旧版 16 档固件上限后立即刷新为 ±2
    deviceStore.snapshot = makeOnlineSnapshot({ masterVolume: 10, masterVolumeMax: 16 });
    flushSync();
    expect(host.textContent).toContain('音量 -2');
    expect(host.textContent).toContain('音量 +2');

    // 英文界面同样动态匹配 ±5 / ±2
    i18nStore.setLocale('en-US');
    deviceStore.snapshot = makeOnlineSnapshot({ masterVolume: 60, masterVolumeMax: 100 });
    flushSync();
    expect(host.textContent).toContain('Volume -5');
    expect(host.textContent).toContain('Volume +5');
    expect(host.textContent).toContain('In-App Shortcuts Ready');
  });

  it('桌宠音量反应文案清晰附带 /maxStep 上限，区分 100 档与 16 档', () => {
    const finePrev = makeOnlineSnapshot({ masterVolume: 70, masterVolumeMax: 100 });
    const fineNext = makeOnlineSnapshot({ masterVolume: 75, masterVolumeMax: 100 });
    const normalReaction = diffSnapshotToReaction(finePrev, fineNext);
    expect(normalReaction).not.toBeNull();
    if (!normalReaction) return;
    expect(normalReaction.kind).toBe('volume_normal');
    expect(normalReaction.maxVolumeSteps).toBe(100);
    expect(formatReactionMessage(normalReaction, zhCN)).toContain('75/100');
    expect(formatReactionMessage(normalReaction, enUS)).toContain('75/100');

    const highReaction = diffSnapshotToReaction(
      makeOnlineSnapshot({ masterVolume: 80, masterVolumeMax: 100 }),
      makeOnlineSnapshot({ masterVolume: 88, masterVolumeMax: 100 }),
    );
    expect(highReaction).not.toBeNull();
    if (!highReaction) return;
    expect(highReaction.kind).toBe('volume_high_care');
    expect(formatReactionMessage(highReaction, zhCN)).toContain('88/100');
    expect(formatReactionMessage(highReaction, enUS)).toContain('88/100');

    const legacyHigh = diffSnapshotToReaction(
      makeOnlineSnapshot({ masterVolume: 10, masterVolumeMax: 16 }),
      makeOnlineSnapshot({ masterVolume: 14, masterVolumeMax: 16 }),
    );
    expect(legacyHigh).not.toBeNull();
    if (!legacyHigh) return;
    expect(legacyHigh.kind).toBe('volume_high_care');
    expect(formatReactionMessage(legacyHigh, zhCN)).toContain('14/16');
  });
});

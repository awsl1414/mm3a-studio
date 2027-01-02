import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { capabilitiesForTrack, V2_FLAG_USB_KEEPALIVE } from '../../lib/constants';
import { enUS, zhCN } from '../../lib/i18n';
import { deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';
import type { FirmwareTrack, PeqBand, StudioSnapshotDto } from '../../lib/types';
import ConsoleView from '../ConsoleView.svelte';
import EqCommunityView from '../EqCommunityView.svelte';
import MobilePeqWorkbench from '../eq/MobilePeqWorkbench.svelte';
import LightSleepView from '../LightSleepView.svelte';

function cloneSnapshot(src: StudioSnapshotDto): StudioSnapshotDto {
  return JSON.parse(JSON.stringify(src)) as StudioSnapshotDto;
}

function makeSnapshot(
  track: FirmwareTrack,
  overrides: Partial<StudioSnapshotDto> = {},
): StudioSnapshotDto {
  const base = cloneSnapshot(deviceStore.snapshot);
  return {
    ...base,
    connected: true,
    firmwareTrack: track,
    firmwareVersion: track === 'Stock125' ? '1.2.5' : '1.2.5-v2-full',
    capabilities: capabilitiesForTrack(track),
    inputSource: 'Bluetooth',
    transportMode: 'usb_hid',
    eqPreset: 'CustomPeq',
    btGameMode: false,
    ldacEnabled: false,
    multipointEnabled: false,
    stream: {
      ...base.stream,
      transport: 'USB',
    },
    ota: {
      ...base.ota,
      phase: 'idle',
      blocksSent: 0,
      holdRemainingMs: 0,
    },
    ...overrides,
  };
}

describe('W128A: UX 文案防误导、LDAC 低延迟双开提示与 PEQ 实时直通对比', () => {
  let host: HTMLDivElement;
  let origSnapshot: StudioSnapshotDto;
  let origHydrated: boolean;
  let instance: ReturnType<typeof mount> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    origSnapshot = cloneSnapshot(deviceStore.snapshot);
    origHydrated = deviceStore.hydrated;
    deviceStore.hydrated = true;
    i18nStore.setLocale('zh-CN');
    if (eqWorkbenchStore.globalBypass) {
      eqWorkbenchStore.toggleGlobalBypass();
    }
  });

  afterEach(() => {
    if (instance) {
      unmount(instance);
      instance = null;
    }
    host.remove();
    deviceStore.snapshot = origSnapshot;
    deviceStore.hydrated = origHydrated;
    if (eqWorkbenchStore.globalBypass) {
      eqWorkbenchStore.toggleGlobalBypass();
    }
    i18nStore.setLocale('zh-CN');
    vi.restoreAllMocks();
  });

  it('1. 临时/持久与音量提示文案清晰打消磨损焦虑，且保持原标签不变', () => {
    expect(zhCN.common.persistence.temporaryLabel).toBe('临时');
    expect(zhCN.common.persistence.persistentLabel).toBe('持久');
    expect(zhCN.common.persistence.temporaryTooltip).toContain('断电还原');
    expect(zhCN.common.persistence.persistentTooltip).toContain(
      '仅在松手确认且数值变化时写入 1 次',
    );
    expect(enUS.common.persistence.temporaryTooltip).toContain('session only');
    expect(enUS.common.persistence.persistentTooltip).toContain('writes once only when released');

    expect(zhCN.console.gainAndImage.absoluteModeHint).toContain('临时');
    expect(zhCN.console.gainAndImage.absoluteModeHint).toContain('持久');
    expect(zhCN.console.gainAndImage.relativeTempOnlyHint).toContain('内存');
    expect(enUS.console.gainAndImage.absoluteModeHint).toContain('RAM-only');
    expect(enUS.console.gainAndImage.relativeTempOnlyHint).toContain('power-on default volume');
  });

  it('2. 休眠与定时关机说明明确覆盖 5 路输入、蓝牙 3 分钟自动关机联动与重启清零', () => {
    expect(zhCN.lightSleep.sleepAndLabs.autoSleepDesc).toContain('全部 5 路输入');
    expect(zhCN.lightSleep.sleepAndLabs.autoSleepDesc).toContain('3 分钟自动关机');
    expect(zhCN.lightSleep.sleepAndLabs.autoSleepDesc).toContain('唤醒截断');
    expect(zhCN.lightSleep.sleepAndLabs.offTimerDesc).toContain('全局倒计时');
    expect(zhCN.lightSleep.sleepAndLabs.offTimerDesc).toContain('长按旋钮');
    expect(zhCN.lightSleep.sleepAndLabs.offTimerDesc).toContain('重启后自动清零');

    expect(enUS.lightSleep.sleepAndLabs.autoSleepDesc).toContain('all 5 inputs');
    expect(enUS.lightSleep.sleepAndLabs.autoSleepDesc).toContain('3-minute disconnect auto-off');
    expect(enUS.lightSleep.sleepAndLabs.offTimerDesc).toContain('Global countdown');
    expect(enUS.lightSleep.sleepAndLabs.offTimerDesc).toContain('Cleared automatically on reboot');
  });

  it('3. LightSleepView 在游戏低延迟与 LDAC 双开时显示内联提示，且任一关闭即隐藏、两者保持独立', () => {
    deviceStore.snapshot = makeSnapshot('V2Full', {
      btGameMode: false,
      ldacEnabled: true,
    });
    instance = mount(LightSleepView, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="bt-ldac-low-latency-notice"]')).toBeNull();

    deviceStore.snapshot = makeSnapshot('V2Full', {
      btGameMode: true,
      ldacEnabled: false,
    });
    flushSync();
    expect(host.querySelector('[data-testid="bt-ldac-low-latency-notice"]')).toBeNull();

    deviceStore.snapshot = makeSnapshot('V2Full', {
      btGameMode: true,
      ldacEnabled: true,
    });
    flushSync();
    const notice = host.querySelector('[data-testid="bt-ldac-low-latency-notice"]');
    expect(notice).not.toBeNull();
    expect(notice?.textContent).toContain('Mac / iPhone');
    expect(notice?.textContent).toContain('LDAC 990kbps');
  });

  it('4. EqCommunityView 直通按钮使用音频图标（非 Power），并在 v2 CustomPeq 下以 persist=false 实时切换', async () => {
    const customBands: PeqBand[] = Array.from({ length: 8 }, (_, i) => ({
      index: i,
      freq_hz: i === 0 ? 150 : 1_000 + i * 200,
      q: 1.0,
      gain_db: i === 0 ? 3.5 : 0,
      filter_type: 'Peaking',
    }));

    const applySpy = vi.spyOn(deviceStore, 'applyPeqBands').mockResolvedValue(true);

    // 4a. 原厂 Stock125：提示仅预览对比，点击绝不写硬件
    deviceStore.snapshot = makeSnapshot('Stock125', {
      eqPreset: 'CustomPeq',
      peqBands: customBands,
      preGainDb: -3.5,
    });
    eqWorkbenchStore.syncFromDevice(customBands, -3.5, true);

    instance = mount(EqCommunityView, { target: host });
    flushSync();

    const bypassBtn = host.querySelector('[data-testid="eq-pro-bypass-btn"]') as HTMLButtonElement;
    expect(bypassBtn).not.toBeNull();
    expect(bypassBtn.getAttribute('title')).toBe(zhCN.eq.proToolbar.bypassTooltipPreview);
    expect(bypassBtn.querySelector('svg.lucide-power')).toBeNull();
    expect(bypassBtn.querySelector('svg.lucide-audio-lines')).not.toBeNull();

    bypassBtn.click();
    await Promise.resolve();
    flushSync();
    expect(eqWorkbenchStore.globalBypass).toBe(true);
    expect(applySpy).not.toHaveBeenCalled();

    bypassBtn.click();
    await Promise.resolve();
    flushSync();
    expect(eqWorkbenchStore.globalBypass).toBe(false);
    expect(applySpy).not.toHaveBeenCalled();

    // 4b. v2-full 且 CustomPeq：提示实时内存直通，点击发送平直 0 dB 与还原均严格 persist=false
    deviceStore.snapshot = makeSnapshot('V2Full', {
      eqPreset: 'CustomPeq',
      peqBands: customBands,
      preGainDb: -3.5,
    });
    flushSync();

    expect(bypassBtn.getAttribute('title')).toBe(zhCN.eq.proToolbar.bypassTooltipLive);

    bypassBtn.click();
    await Promise.resolve();
    await Promise.resolve();
    flushSync();
    expect(applySpy).toHaveBeenCalledTimes(1);
    expect(applySpy.mock.calls[0]?.[1]).toBe(0);
    expect(applySpy.mock.calls[0]?.[2]).toBe(false);
    expect(applySpy.mock.calls[0]?.[0]?.[0]?.gain_db).toBe(0);
    expect(bypassBtn.disabled).toBe(false);

    bypassBtn.click();
    await Promise.resolve();
    await Promise.resolve();
    flushSync();
    expect(applySpy).toHaveBeenCalledTimes(2);
    expect(applySpy.mock.calls[1]?.[1]).toBe(-3.5);
    expect(applySpy.mock.calls[1]?.[2]).toBe(false);
    expect(applySpy.mock.calls[1]?.[0]?.[0]?.freq_hz).toBe(150);
    expect(applySpy.mock.calls[1]?.[0]?.[0]?.gain_db).toBe(3.5);
  });

  it('5. MobilePeqWorkbench 与 LightSleepView 移动端具备同等直通图标/实时对比、>=44px 触控目标与双开提示换行', async () => {
    const customBands: PeqBand[] = Array.from({ length: 8 }, (_, i) => ({
      index: i,
      freq_hz: i === 0 ? 180 : 1_000 + i * 200,
      q: 1.2,
      gain_db: i === 0 ? 2.5 : 0,
      filter_type: 'Peaking',
    }));
    const applySpy = vi.spyOn(deviceStore, 'applyPeqBands').mockResolvedValue(true);

    deviceStore.snapshot = makeSnapshot('Stock125', {
      eqPreset: 'CustomPeq',
      peqBands: customBands,
      preGainDb: -2.5,
    });
    eqWorkbenchStore.syncFromDevice(customBands, -2.5, true);

    instance = mount(MobilePeqWorkbench, { target: host });
    flushSync();

    const mobileBypassBtn = host.querySelector(
      '[data-testid="mobile-peq-bypass-btn"]',
    ) as HTMLButtonElement;
    expect(mobileBypassBtn).not.toBeNull();
    expect(mobileBypassBtn.className).toContain('min-h-[44px]');
    expect(mobileBypassBtn.className).toContain('min-w-[44px]');
    expect(mobileBypassBtn.querySelector('svg.lucide-power')).toBeNull();
    expect(mobileBypassBtn.querySelector('svg.lucide-audio-lines')).not.toBeNull();
    expect(mobileBypassBtn.getAttribute('title')).toBe(zhCN.eq.proToolbar.bypassTooltipPreview);

    mobileBypassBtn.click();
    await Promise.resolve();
    flushSync();
    expect(applySpy).not.toHaveBeenCalled();
    expect(eqWorkbenchStore.globalBypass).toBe(true);

    mobileBypassBtn.click();
    await Promise.resolve();
    flushSync();
    expect(applySpy).not.toHaveBeenCalled();
    expect(eqWorkbenchStore.globalBypass).toBe(false);

    // 切换为 v2-full CustomPeq：提示与实时 RAM 直通与桌面端完全一致
    deviceStore.snapshot = makeSnapshot('V2Full', {
      eqPreset: 'CustomPeq',
      peqBands: customBands,
      preGainDb: -2.5,
    });
    flushSync();
    expect(mobileBypassBtn.getAttribute('title')).toBe(zhCN.eq.proToolbar.bypassTooltipLive);

    mobileBypassBtn.click();
    await Promise.resolve();
    await Promise.resolve();
    flushSync();
    expect(applySpy).toHaveBeenCalledTimes(1);
    expect(applySpy.mock.calls[0]?.[1]).toBe(0);
    expect(applySpy.mock.calls[0]?.[2]).toBe(false);
    expect(mobileBypassBtn.disabled).toBe(false);

    mobileBypassBtn.click();
    await Promise.resolve();
    await Promise.resolve();
    flushSync();
    expect(applySpy).toHaveBeenCalledTimes(2);
    expect(applySpy.mock.calls[1]?.[1]).toBe(-2.5);
    expect(applySpy.mock.calls[1]?.[2]).toBe(false);

    unmount(instance);
    instance = null;

    // 移动端 LightSleepView 双开提示带自然换行且无横向溢出类
    deviceStore.snapshot = makeSnapshot('V2Full', {
      btGameMode: true,
      ldacEnabled: true,
      platform: {
        ...deviceStore.snapshot.platform,
        formFactor: 'mobile',
        isMobile: true,
      },
    });
    instance = mount(LightSleepView, { target: host });
    flushSync();
    const notice = host.querySelector('[data-testid="bt-ldac-low-latency-notice"]');
    expect(notice).not.toBeNull();
    expect(notice?.querySelector('span')?.className).toContain('break-words');
  });

  it('6. LightSleepView 在 USB 模式保持蓝牙连接开启时显示双同名输出设备提醒，关闭即隐藏（桌面与移动端通用）', () => {
    const base = makeSnapshot('V2Full');
    deviceStore.snapshot = makeSnapshot('V2Full', {
      bootConfig: {
        ...base.bootConfig,
        v2_flags: base.bootConfig.v2_flags & ~V2_FLAG_USB_KEEPALIVE,
      },
    });
    instance = mount(LightSleepView, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="usb-keepalive-dual-device-notice"]')).toBeNull();
    const infoTipBtn = host.querySelector(
      `[aria-label="${zhCN.lightSleep.sleepAndLabs.usbKeepBleTitle}"]`,
    );
    expect(infoTipBtn).not.toBeNull();

    deviceStore.snapshot = makeSnapshot('V2Full', {
      bootConfig: {
        ...base.bootConfig,
        v2_flags: base.bootConfig.v2_flags | V2_FLAG_USB_KEEPALIVE,
      },
    });
    flushSync();

    const notice = host.querySelector('[data-testid="usb-keepalive-dual-device-notice"]');
    expect(notice).not.toBeNull();
    expect(notice?.textContent).toContain('注意区分设备');
    expect(notice?.textContent).toContain('USB 有线');
    expect(notice?.querySelector('span')?.className).toContain('break-words');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(notice?.textContent).toContain('Watch for duplicate outputs');
    expect(notice?.textContent).toContain('MOONDROP MM3A');
  });

  it('7. ConsoleView 主音量问号提示在双语下均渲染线性 0.5 dB 刻度与系统非线性曲线说明', async () => {
    deviceStore.snapshot = makeSnapshot('V2Full', {
      masterVolume: 10,
      masterVolumeMax: 100,
    });
    instance = mount(ConsoleView, { target: host });
    flushSync();

    const trigger = host.querySelector<HTMLButtonElement>(
      '[data-testid="console-volume-mode-tip"]',
    );
    expect(trigger).not.toBeNull();
    trigger?.click();
    await Promise.resolve();
    flushSync();

    const scaleNoteZh = document.querySelector<HTMLElement>(
      '[data-testid="console-volume-scale-note"]',
    );
    expect(scaleNoteZh).not.toBeNull();
    expect(scaleNoteZh?.textContent).toContain('0.5 dB');
    expect(scaleNoteZh?.textContent).toContain('macOS');
    expect(scaleNoteZh?.textContent).toContain('Windows');
    expect(scaleNoteZh?.textContent).toContain('Linux');
    expect(scaleNoteZh?.textContent).toContain('1%');
    expect(scaleNoteZh?.textContent).not.toMatch(/CoreAudio|WASAPI|FourCC|UAC1/i);

    i18nStore.setLocale('en-US');
    flushSync();

    const scaleNoteEn = document.querySelector<HTMLElement>(
      '[data-testid="console-volume-scale-note"]',
    );
    expect(scaleNoteEn).not.toBeNull();
    expect(scaleNoteEn?.textContent).toContain('0.5 dB');
    expect(scaleNoteEn?.textContent).toContain('macOS');
    expect(scaleNoteEn?.textContent).toContain('Windows');
    expect(scaleNoteEn?.textContent).toContain('Linux');
    expect(scaleNoteEn?.textContent).toContain('1%');
    expect(scaleNoteEn?.textContent).not.toMatch(/[\u4e00-\u9fff]/);
    expect(scaleNoteEn?.textContent).not.toMatch(/CoreAudio|WASAPI|FourCC|UAC1/i);
  });
});

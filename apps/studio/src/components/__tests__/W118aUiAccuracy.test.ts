import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { APP_UPDATE_CONSTANTS, capabilitiesForTrack, FOT_CONSTANTS } from '../../lib/constants';
import { enUS, zhCN } from '../../lib/i18n';
import {
  deviceStore,
  i18nStore,
  mascotStore,
  otaStore,
  themeStore,
  updaterStore,
} from '../../lib/stores';
import {
  deriveDeviceFlags,
  resolveStockVolumeNoticeKind,
} from '../../lib/stores/device/capabilities';
import { displayPersistencePolicyForTrack } from '../../lib/switch-policy';
import type { FirmwareTrack, InputSource, StudioSnapshotDto } from '../../lib/types';
import AcousticAssistantSlot from '../AcousticAssistantSlot.svelte';
import ConsoleView from '../ConsoleView.svelte';
import FirmwareView from '../FirmwareView.svelte';
import AppUpdateCard from '../settings/AppUpdateCard.svelte';

function cloneSnapshot(src: StudioSnapshotDto): StudioSnapshotDto {
  return JSON.parse(JSON.stringify(src)) as StudioSnapshotDto;
}

function makeSnapshotFor(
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
    inputSource: 'Usb',
    transportMode: 'usb_hid',
    masterVolume: 10,
    masterVolumeMax: 16,
    muted: false,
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

describe('W118A: apps/studio 交互细节、能力真相与固件恢复说明回归验证', () => {
  let host: HTMLDivElement;
  let origSnapshot: StudioSnapshotDto;
  let origHydrated: boolean;
  let origSection: typeof deviceStore.activeSection;
  let origTarget: typeof otaStore.selectedTarget;
  let origOtaProgress: typeof otaStore.otaProgress;
  let origFotCheck: typeof otaStore.fotCheck;
  let origInspectedPatch: typeof otaStore.inspectedPatch;
  let origActiveFotPath: typeof otaStore.activeFotPath;
  let origPreflight: typeof otaStore.preflight;
  let origSourceTrack: typeof otaStore.sourceTrack;
  let origChecklist: boolean[];
  let origPureMonitor: boolean;
  let instance: ReturnType<typeof mount> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    origSnapshot = cloneSnapshot(deviceStore.snapshot);
    origHydrated = deviceStore.hydrated;
    origSection = deviceStore.activeSection;
    origTarget = otaStore.selectedTarget;
    origOtaProgress = { ...otaStore.otaProgress };
    origFotCheck = otaStore.fotCheck;
    origInspectedPatch = otaStore.inspectedPatch;
    origActiveFotPath = otaStore.activeFotPath;
    origPreflight = otaStore.preflight;
    origSourceTrack = otaStore.sourceTrack;
    origChecklist = [...otaStore.checklist];
    origPureMonitor = themeStore.pureMonitorMode;
    i18nStore.setLocale('zh-CN');
    themeStore.pureMonitorMode = false;
    mascotStore.desktopState = { ...mascotStore.desktopState, active: false, supported: false };
    deviceStore.hydrated = true;
  });

  afterEach(() => {
    if (instance) {
      unmount(instance);
      instance = null;
    }
    host.remove();
    deviceStore.snapshot = origSnapshot;
    deviceStore.hydrated = origHydrated;
    deviceStore.activeSection = origSection;
    otaStore.selectedTarget = origTarget;
    otaStore.otaProgress = origOtaProgress;
    otaStore.fotCheck = origFotCheck;
    otaStore.inspectedPatch = origInspectedPatch;
    otaStore.activeFotPath = origActiveFotPath;
    otaStore.preflight = origPreflight;
    otaStore.sourceTrack = origSourceTrack;
    otaStore.checklist = origChecklist;
    themeStore.pureMonitorMode = origPureMonitor;
    i18nStore.setLocale('zh-CN');
    vi.restoreAllMocks();
  });

  describe('1. 原厂 1.2.5 主输出音量提示与不可回读诚实展示', () => {
    it('resolveStockVolumeNoticeKind 与 deriveDeviceFlags 精确区分 USB / 蓝牙 / 其他输入及读回能力', () => {
      const stockUsb = makeSnapshotFor('Stock125', {
        inputSource: 'Usb',
        transportMode: 'usb_hid',
      });
      expect(resolveStockVolumeNoticeKind(stockUsb)).toBe('usb');
      expect(deriveDeviceFlags(stockUsb).canReadMasterVolume).toBe(false);

      const stockBt = makeSnapshotFor('Stock125', {
        inputSource: 'Bluetooth',
        transportMode: 'ble_gaia',
        stream: { ...stockUsb.stream, transport: 'BLE' },
      });
      expect(resolveStockVolumeNoticeKind(stockBt)).toBe('bluetooth');
      expect(deriveDeviceFlags(stockBt).canReadMasterVolume).toBe(false);

      for (const src of ['Aux', 'Optical', 'Coax'] as InputSource[]) {
        const snap = makeSnapshotFor('Stock125', { inputSource: src });
        expect(resolveStockVolumeNoticeKind(snap)).toBe('other');
      }

      const v2Full = makeSnapshotFor('V2Full');
      expect(deriveDeviceFlags(v2Full).canReadMasterVolume).toBe(true);
    });

    it('ConsoleView 在原厂 1.2.5 USB 下显示旋钮提示且诚实展示不可回读，绝不伪造 10/16 · -16.9 dB', () => {
      deviceStore.snapshot = makeSnapshotFor('Stock125', {
        inputSource: 'Usb',
        transportMode: 'usb_hid',
        masterVolume: 10,
      });

      instance = mount(ConsoleView, { target: host });
      flushSync();

      const notice = host.querySelector('[data-testid="console-stock-volume-notice"]');
      expect(notice?.getAttribute('data-stock-volume-kind')).toBe('usb');
      expect(notice?.textContent).toContain('原厂 USB 需用旋钮调音');

      expect(
        host.querySelector('[data-testid="console-volume-primary"]')?.textContent?.trim(),
      ).toBe('—');
      expect(
        host.querySelector('[data-testid="console-volume-secondary"]')?.textContent?.trim(),
      ).toBe('不可回读');
      expect(host.textContent).not.toContain('10/16');
      expect(host.textContent).not.toContain('-16.9 dB');

      i18nStore.setLocale('en-US');
      flushSync();
      expect(notice?.textContent).toContain('Use speaker knob on stock USB');
      expect(
        host.querySelector('[data-testid="console-volume-secondary"]')?.textContent?.trim(),
      ).toBe('No readback');
    });

    it('ConsoleView 在原厂 1.2.5 蓝牙与 AUX 下分别显示准确提示文案', () => {
      deviceStore.snapshot = makeSnapshotFor('Stock125', {
        inputSource: 'Bluetooth',
        transportMode: 'ble_gaia',
      });
      instance = mount(ConsoleView, { target: host });
      flushSync();

      let notice = host.querySelector('[data-testid="console-stock-volume-notice"]');
      expect(notice?.getAttribute('data-stock-volume-kind')).toBe('bluetooth');
      expect(notice?.textContent).toContain('原厂蓝牙可用系统音量键或旋钮');

      deviceStore.snapshot = makeSnapshotFor('Stock125', {
        inputSource: 'Aux',
        transportMode: 'usb_hid',
      });
      flushSync();
      notice = host.querySelector('[data-testid="console-stock-volume-notice"]');
      expect(notice?.getAttribute('data-stock-volume-kind')).toBe('other');
      expect(notice?.textContent).toContain('原厂模式请用旋钮调音');
    });
  });

  describe('2. 能力徽章真相校验（原厂 lr_reverse 绝不显示开机保持）', () => {
    it('displayPersistencePolicyForTrack 在 Stock125 lr_reverse 下返回仅本次开机临时语义', () => {
      const stockLr = displayPersistencePolicyForTrack('lr_reverse', 'Stock125');
      expect(stockLr.policy).toBe('temporary_only');
      expect(stockLr.displayBadge).toBe('session_only');

      const v2LiteLr = displayPersistencePolicyForTrack('lr_reverse', 'V2Lite');
      expect(v2LiteLr.policy).toBe('persistent_only');
      expect(v2LiteLr.displayBadge).toBeUndefined();

      const v2FullLr = displayPersistencePolicyForTrack('lr_reverse', 'V2Full', { pureBle: false });
      expect(v2FullLr.policy).toBe('dual_mode');
    });

    it('ConsoleView 原厂 1.2.5 下左右声道互换显示「仅本次开机」和「仅蓝牙」，绝不出现「开机保持」', () => {
      deviceStore.snapshot = makeSnapshotFor('Stock125', {
        inputSource: 'Usb',
        transportMode: 'usb_hid',
      });
      instance = mount(ConsoleView, { target: host });
      flushSync();

      const text = host.textContent ?? '';
      expect(text).toContain('仅本次开机');
      expect(text).toContain('仅蓝牙');
      expect(text).not.toContain('开机保持');

      i18nStore.setLocale('en-US');
      flushSync();
      const enText = host.textContent ?? '';
      expect(enText).toContain('Session only');
      expect(enText).toContain('BT Only');
      expect(enText).not.toContain('Saved');
    });

    it('ConsoleView v2-lite 下左右声道互换显示「开机保持」且无「仅蓝牙」徽章', () => {
      deviceStore.snapshot = makeSnapshotFor('V2Lite', {
        inputSource: 'Usb',
        transportMode: 'usb_hid',
      });
      instance = mount(ConsoleView, { target: host });
      flushSync();

      const text = host.textContent ?? '';
      expect(text).toContain('开机保持');
      expect(text).not.toContain('仅蓝牙');
      expect(text).not.toContain('仅本次开机');
    });
  });

  describe('3. 固件升级页蓝灯常亮恢复说明、提示音文案与看板娘两态分离', () => {
    it('提示音与静音提示音包双语准确描述 7 项非人声提示音并指引可恢复开关', () => {
      for (const field of [
        zhCN.firmware.builder.silentPackTitle,
        zhCN.firmware.builder.silentPackDesc,
        zhCN.firmware.builder.advancedBuildOptionsHint,
        zhCN.lightSleep.sleepAndLabs.promptToneTitle,
        zhCN.lightSleep.sleepAndLabs.promptToneDesc,
        zhCN.lightSleep.sleepAndLabs.promptToneAriaLabel,
      ]) {
        expect(field).not.toContain('语音');
      }
      for (const field of [
        enUS.firmware.builder.silentPackTitle,
        enUS.firmware.builder.silentPackDesc,
        enUS.firmware.builder.advancedBuildOptionsHint,
        enUS.lightSleep.sleepAndLabs.promptToneTitle,
        enUS.lightSleep.sleepAndLabs.promptToneDesc,
        enUS.lightSleep.sleepAndLabs.promptToneAriaLabel,
      ]) {
        expect(field.toLowerCase()).not.toContain('voice');
      }

      expect(zhCN.lightSleep.sleepAndLabs.promptToneDesc).toContain('提示音');
      expect(zhCN.lightSleep.sleepAndLabs.promptToneDesc).toContain('蓝牙');
      expect(zhCN.lightSleep.sleepAndLabs.promptToneDesc).toContain('最大音量');
      expect(enUS.lightSleep.sleepAndLabs.promptToneTitle).toBe('Mute Prompt Tones');
      expect(enUS.lightSleep.sleepAndLabs.promptToneDesc.toLowerCase()).toContain('chimes');
      expect(enUS.lightSleep.sleepAndLabs.promptToneDesc.toLowerCase()).toContain('max-volume');

      expect(zhCN.firmware.builder.silentPackDesc).toContain('7');
      expect(zhCN.firmware.builder.silentPackDesc).toContain('提示音');
      expect(zhCN.firmware.builder.silentPackDesc).toContain('蓝牙');
      expect(zhCN.firmware.builder.silentPackDesc).toContain('最大音量');
      expect(zhCN.firmware.builder.advancedBuildOptionsHint).toContain('设备偏好');
      expect(zhCN.firmware.builder.advancedBuildOptionsHint).toContain('静音提示音');

      expect(enUS.firmware.builder.silentPackDesc.toLowerCase()).toContain('7 built-in');
      expect(enUS.firmware.builder.silentPackDesc.toLowerCase()).toContain('prompt chimes');
      expect(enUS.firmware.builder.silentPackDesc.toLowerCase()).toContain('bluetooth');
      expect(enUS.firmware.builder.silentPackDesc.toLowerCase()).toContain('max volume');
      expect(enUS.firmware.builder.advancedBuildOptionsHint).toContain('Device Preferences');
      expect(enUS.firmware.builder.advancedBuildOptionsHint.toLowerCase()).toContain('reversible');
    });

    it('FirmwareView 步骤 1 高级合成选项默认折叠，开启静音包时自动展开', () => {
      const origSilent = otaStore.xresSilentPack;
      const origPreparedSource = otaStore.preparedSource;
      try {
        otaStore.selectedTarget = 'v2-full';
        otaStore.preparedSource = null;
        otaStore.xresSilentPack = false;
        otaStore.otaProgress = { ...otaStore.otaProgress, phase: 'idle', blocksSent: 0 };

        instance = mount(FirmwareView, { target: host });
        flushSync();

        const toggle = host.querySelector<HTMLButtonElement>(
          '[data-testid="firmware-auto-advanced-toggle"]',
        );
        expect(toggle).not.toBeNull();
        expect(toggle?.getAttribute('aria-expanded')).toBe('false');
        expect(host.querySelector('[data-testid="firmware-auto-advanced-panel"]')).toBeNull();

        toggle?.click();
        flushSync();
        expect(toggle?.getAttribute('aria-expanded')).toBe('true');
        const panel = host.querySelector('[data-testid="firmware-auto-advanced-panel"]');
        expect(panel?.textContent).toContain('静音提示音包（永久写死）');
        expect(panel?.textContent).toContain('设备偏好 → 静音提示音');

        unmount(instance);
        instance = null;
        otaStore.xresSilentPack = true;
        instance = mount(FirmwareView, { target: host });
        flushSync();

        expect(
          host
            .querySelector('[data-testid="firmware-auto-advanced-toggle"]')
            ?.getAttribute('aria-expanded'),
        ).toBe('true');
        expect(host.querySelector('[data-testid="firmware-auto-advanced-panel"]')).not.toBeNull();
      } finally {
        otaStore.xresSilentPack = origSilent;
        otaStore.preparedSource = origPreparedSource;
      }
    });

    it('FirmwareView 步骤 3 展示蓝灯常亮恢复说明，且目标为 stock-1.2.5 / v2-lite 时展示 PEQ 清洗说明', () => {
      deviceStore.snapshot = makeSnapshotFor('Stock125');
      otaStore.selectedTarget = 'stock-1.2.5';
      otaStore.otaProgress = {
        ...otaStore.otaProgress,
        phase: 'post_commit_hold',
        blocksSent: 1674,
        totalBlocks: 1674,
        holdRemainingMs: 5000,
      };

      instance = mount(FirmwareView, { target: host });
      flushSync();

      const recoveryCard = host.querySelector('[data-testid="firmware-post-flash-recovery-card"]');
      expect(recoveryCard).not.toBeNull();
      expect(recoveryCard?.textContent).toContain('蓝灯常亮');
      expect(recoveryCard?.textContent).toContain('长按音箱旋钮 2–3 秒');
      expect(recoveryCard?.textContent).not.toContain('E-17');
      expect(recoveryCard?.textContent).not.toMatch(/[!！]/);

      expect(host.querySelector('[data-testid="firmware-rollback-peq-note"]')).not.toBeNull();
      expect(host.textContent).toContain('监听平直');
    });

    it('FirmwareView 从原厂 1.2.5 刷完且蓝牙断连后仍驻留 Step 3 展示蓝灯长按开机指引', () => {
      deviceStore.snapshot = makeSnapshotFor('Stock125', {
        inputSource: 'Bluetooth',
        transportMode: 'ble_gaia',
      });
      otaStore.selectedTarget = 'v2-full';
      otaStore.activeFotPath = '/tmp/mm3a-v2-full.fot';
      otaStore.inspectedPatch = {
        valid: true,
        fileName: 'mm3a-v2-full.fot',
        path: '/tmp/mm3a-v2-full.fot',
        sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        sha256: 'abc123',
        romProductId: '0x1234',
        bootTag: FOT_CONSTANTS.BOOT_TAG,
        crcValid: true,
        magicValid: true,
        rejectionReason: null,
        detectedProfile: 'v2-full',
        xresSilentPack: false,
      };
      otaStore.preflight = {
        ready: true,
        fotPath: '/tmp/mm3a-v2-full.fot',
        bleConnected: true,
        usbDisconnected: true,
        gaiaCoreVerified: true,
        batteryOrAcStable: true,
        fotVerified: true,
        checks: [],
        blockingReason: null,
        warnings: [],
      };
      otaStore.sourceTrack = 'Stock125';
      otaStore.otaProgress = {
        ...otaStore.otaProgress,
        phase: 'post_commit_hold',
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        holdRemainingMs: 1000,
      };

      instance = mount(FirmwareView, { target: host });
      flushSync();

      otaStore.otaProgress = {
        ...otaStore.otaProgress,
        phase: 'completed',
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        holdRemainingMs: 0,
      };
      deviceStore.snapshot = makeSnapshotFor('Stock125', {
        connected: false,
        inputSource: 'Usb',
        transportMode: 'none',
      });
      otaStore.preflight = null;
      flushSync();

      const completedBanner = host.querySelector('[data-testid="firmware-ota-completed-banner"]');
      expect(completedBanner).not.toBeNull();
      expect(completedBanner?.textContent).toContain('升级已完成 · 请长按音箱旋钮 2–3 秒开机');
      expect(completedBanner?.textContent).toContain('长按音箱旋钮 2–3 秒');
      expect(completedBanner?.textContent).toContain('短按无效');
      expect(
        host.querySelector('[data-testid="firmware-post-flash-recovery-card"]'),
      ).not.toBeNull();
      expect(host.querySelector('[data-testid="firmware-step-2"]')).toBeNull();

      otaStore.sourceTrack = 'V2Full';
      flushSync();
      expect(completedBanner?.textContent).toContain('升级已完成 · 音箱约 6 秒后自动重启');
      expect(completedBanner?.textContent).toContain('长按音箱旋钮 2–3 秒');
    });

    it('FirmwareView 步骤 2 在蓝牙未就绪时常显蓝灯常亮长按开机提示', () => {
      deviceStore.snapshot = makeSnapshotFor('Stock125', {
        connected: false,
        inputSource: 'Usb',
        transportMode: 'none',
      });
      otaStore.selectedTarget = 'v2-full';
      otaStore.activeFotPath = '/tmp/mm3a-v2-full.fot';
      otaStore.inspectedPatch = {
        valid: true,
        fileName: 'mm3a-v2-full.fot',
        path: '/tmp/mm3a-v2-full.fot',
        sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        sha256: 'abc123',
        romProductId: '0x1234',
        bootTag: FOT_CONSTANTS.BOOT_TAG,
        crcValid: true,
        magicValid: true,
        rejectionReason: null,
        detectedProfile: 'v2-full',
        xresSilentPack: false,
      };
      otaStore.preflight = null;
      otaStore.otaProgress = {
        ...otaStore.otaProgress,
        phase: 'idle',
        blocksSent: 0,
        holdRemainingMs: 0,
      };
      vi.spyOn(otaStore, 'runPreflight').mockResolvedValue(null);

      instance = mount(FirmwareView, { target: host });
      flushSync();

      host
        .querySelector<HTMLButtonElement>(
          '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="2"]',
        )
        ?.click();
      flushSync();

      const tip = host.querySelector('[data-testid="firmware-step2-blue-led-tip"]');
      expect(tip).not.toBeNull();
      expect(tip?.textContent).toContain('刚刷完固件但蓝灯常亮连不上？');
      expect(tip?.textContent).toContain('长按音箱旋钮 2–3 秒');

      i18nStore.setLocale('en-US');
      flushSync();
      expect(tip?.textContent).toContain('Press and hold the speaker knob for 2-3 seconds');

      otaStore.preflight = {
        ready: true,
        fotPath: '/tmp/mm3a-v2-full.fot',
        bleConnected: true,
        usbDisconnected: true,
        gaiaCoreVerified: true,
        batteryOrAcStable: true,
        fotVerified: true,
        checks: [],
        blockingReason: null,
        warnings: [],
      };
      flushSync();
      expect(host.querySelector('[data-testid="firmware-step2-blue-led-tip"]')).toBeNull();
    });

    it('AcousticAssistantSlot 在固件页空闲态展示准备引导，仅活跃刷写态展示升级护航中', () => {
      deviceStore.snapshot = makeSnapshotFor('Stock125');
      deviceStore.activeSection = 'firmware';
      otaStore.otaProgress = { ...otaStore.otaProgress, phase: 'idle', blocksSent: 0 };

      instance = mount(AcousticAssistantSlot, { target: host });
      flushSync();

      expect(host.textContent).toContain('按步骤完成准备与预检，开始升级后全程护航');
      expect(host.textContent).not.toContain('升级护航中，请保持供电与蓝牙稳定');

      otaStore.otaProgress = { ...otaStore.otaProgress, phase: 'streaming', blocksSent: 42 };
      flushSync();
      expect(host.textContent).toContain('升级护航中，请保持供电与蓝牙稳定');
    });
  });

  describe('4. 应用内外部链接可直接点击跳转', () => {
    it('AppUpdateCard 始终渲染可点击的 GitHub Releases 外链按钮并调用安全打开方法', () => {
      const openSpy = vi.spyOn(updaterStore, 'openExternalUrl').mockResolvedValue(true);
      instance = mount(AppUpdateCard, { target: host });
      flushSync();

      const releasesBtn = host.querySelector<HTMLButtonElement>(
        '[data-testid="app-update-releases-link-btn"]',
      );
      expect(releasesBtn).not.toBeNull();
      releasesBtn?.click();
      expect(openSpy).toHaveBeenCalledWith(APP_UPDATE_CONSTANTS.RELEASES_URL);
    });
  });
});

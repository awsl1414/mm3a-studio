import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  type BtAdvisoryInput,
  deriveBluetoothFeatureAdvisories,
  hasBtComboSafetyBufferFloor,
  isBtStandbyInUsbMode,
} from '../../lib/bluetooth-feature-advisories';
import { capabilitiesForTrack, V2_FLAG_USB_KEEPALIVE } from '../../lib/constants';
import { enUS, zhCN } from '../../lib/i18n';
import { deviceStore, i18nStore } from '../../lib/stores';
import type { FirmwareTrack, StudioSnapshotDto } from '../../lib/types';
import LightSleepConfirmModals from '../LightSleepConfirmModals.svelte';
import LightSleepView from '../LightSleepView.svelte';

function makeInput(overrides: Partial<BtAdvisoryInput> = {}): BtAdvisoryInput {
  return {
    connected: true,
    firmwareTrack: 'V2Full',
    inputSource: 'Bluetooth',
    isPureBle: false,
    btGameMode: false,
    multipointEnabled: false,
    usbKeepaliveEnabled: false,
    ldacEnabled: false,
    ...overrides,
  };
}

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
    canControlOffTimer: true,
    btGameMode: false,
    ldacEnabled: false,
    multipointEnabled: false,
    bootConfig: {
      ...base.bootConfig,
      v2_flags: base.bootConfig.v2_flags & ~V2_FLAG_USB_KEEPALIVE,
    },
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

describe('bluetooth-feature-advisories 纯函数 SSOT 矩阵', () => {
  it('离线或全部风险开关关闭时返回空数组', () => {
    expect(deriveBluetoothFeatureAdvisories(makeInput())).toEqual([]);
    expect(
      deriveBluetoothFeatureAdvisories(
        makeInput({
          connected: false,
          btGameMode: true,
          multipointEnabled: true,
          ldacEnabled: true,
          usbKeepaliveEnabled: true,
        }),
      ),
    ).toEqual([]);
    expect(deriveBluetoothFeatureAdvisories(makeInput({ ldacEnabled: true }))).toEqual([]);
    expect(deriveBluetoothFeatureAdvisories(makeInput({ usbKeepaliveEnabled: true }))).toEqual([]);
  });

  it('单项激活提醒覆盖游戏低延迟与一拖二，且与高风险组合互斥收敛', () => {
    const gameOnly = deriveBluetoothFeatureAdvisories(makeInput({ btGameMode: true }));
    expect(gameOnly.map((a) => [a.id, a.severity])).toEqual([['bt_game_mode_active', 'info']]);

    const mpOnly = deriveBluetoothFeatureAdvisories(makeInput({ multipointEnabled: true }));
    expect(mpOnly.map((a) => [a.id, a.severity])).toEqual([['multipoint_active', 'info']]);
  });

  it('高风险组合与提醒组合严格按 warning -> info 优先级排序并标注 v2-full 安全缓冲', () => {
    const gameMpV2Full = deriveBluetoothFeatureAdvisories(
      makeInput({ btGameMode: true, multipointEnabled: true, firmwareTrack: 'V2Full' }),
    );
    expect(gameMpV2Full).toEqual([
      {
        id: 'bt_game_mode_and_multipoint',
        severity: 'warning',
        testId: 'bt-game-multipoint-warning',
        hasAutoSafetyBufferFloor: true,
      },
    ]);

    const gameMpLite = deriveBluetoothFeatureAdvisories(
      makeInput({ btGameMode: true, multipointEnabled: true, firmwareTrack: 'V2Lite' }),
    );
    expect(gameMpLite[0]?.hasAutoSafetyBufferFloor).toBe(false);
    expect(hasBtComboSafetyBufferFloor('V2Debug')).toBe(true);
    expect(hasBtComboSafetyBufferFloor('Stock125')).toBe(false);

    const gameLdac = deriveBluetoothFeatureAdvisories(
      makeInput({ btGameMode: true, ldacEnabled: true }),
    );
    expect(gameLdac.map((a) => [a.id, a.severity, a.testId])).toEqual([
      ['bt_game_mode_and_ldac', 'warning', 'bt-ldac-low-latency-notice'],
    ]);

    const mpKeepalive = deriveBluetoothFeatureAdvisories(
      makeInput({ multipointEnabled: true, usbKeepaliveEnabled: true }),
    );
    expect(mpKeepalive.map((a) => [a.id, a.severity])).toEqual([
      ['multipoint_and_usb_keepalive', 'info'],
    ]);

    const triple = deriveBluetoothFeatureAdvisories(
      makeInput({ btGameMode: true, multipointEnabled: true, usbKeepaliveEnabled: true }),
    );
    expect(triple.map((a) => [a.id, a.severity])).toEqual([
      ['bt_game_mode_and_multipoint', 'warning'],
      ['multipoint_and_usb_keepalive', 'info'],
    ]);

    const allOn = deriveBluetoothFeatureAdvisories(
      makeInput({
        btGameMode: true,
        multipointEnabled: true,
        ldacEnabled: true,
        usbKeepaliveEnabled: true,
      }),
    );
    expect(allOn.map((a) => [a.id, a.severity])).toEqual([
      ['bt_game_mode_and_multipoint', 'warning'],
      ['bt_game_mode_and_ldac', 'warning'],
      ['multipoint_and_usb_keepalive', 'info'],
    ]);
  });

  it('isBtStandbyInUsbMode 仅在有线 USB 且未开蓝牙保活时返回 true', () => {
    expect(
      isBtStandbyInUsbMode({
        connected: true,
        inputSource: 'Usb',
        isPureBle: false,
        usbKeepaliveEnabled: false,
      }),
    ).toBe(true);
    expect(
      isBtStandbyInUsbMode({
        connected: true,
        inputSource: 'Usb',
        isPureBle: false,
        usbKeepaliveEnabled: true,
      }),
    ).toBe(false);
    expect(
      isBtStandbyInUsbMode({
        connected: true,
        inputSource: 'Usb',
        isPureBle: true,
        usbKeepaliveEnabled: false,
      }),
    ).toBe(false);
    expect(
      isBtStandbyInUsbMode({
        connected: true,
        inputSource: 'Bluetooth',
        isPureBle: false,
        usbKeepaliveEnabled: false,
      }),
    ).toBe(false);
  });
});

describe('LightSleepView & LightSleepConfirmModals 蓝牙交互护栏回归', () => {
  let host: HTMLDivElement;
  let origSnapshot: StudioSnapshotDto;
  let origHydrated: boolean;
  let origLastError: typeof deviceStore.lastError;
  let instance: ReturnType<typeof mount> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    origSnapshot = cloneSnapshot(deviceStore.snapshot);
    origHydrated = deviceStore.hydrated;
    origLastError = deviceStore.lastError;
    deviceStore.hydrated = true;
    deviceStore.lastError = null;
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    if (instance) {
      unmount(instance);
      instance = null;
    }
    host.remove();
    deviceStore.snapshot = origSnapshot;
    deviceStore.hydrated = origHydrated;
    deviceStore.lastError = origLastError;
    i18nStore.setLocale('zh-CN');
    vi.restoreAllMocks();
  });

  it('无风险开关开启时零冗余提示条，逐项开启正确渲染双语组合风险与单项提醒', () => {
    deviceStore.snapshot = makeSnapshot('V2Full');
    instance = mount(LightSleepView, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="bt-advisory-stack"]')).toBeNull();
    // 确认所有 4 项蓝牙控制均配备 InfoTip
    for (const label of [
      zhCN.lightSleep.sleepAndLabs.btGameTitle,
      zhCN.lightSleep.sleepAndLabs.ldacTitle,
      zhCN.lightSleep.sleepAndLabs.multipointTitle,
      zhCN.lightSleep.sleepAndLabs.usbKeepBleTitle,
    ]) {
      expect(host.querySelector(`[aria-label="${label}"]`)).not.toBeNull();
    }

    // 单开游戏低延迟
    deviceStore.snapshot = makeSnapshot('V2Full', { btGameMode: true });
    flushSync();
    const singleGame = host.querySelector('[data-testid="bt-game-mode-active-notice"]');
    expect(singleGame).not.toBeNull();
    expect(singleGame?.textContent).toContain('280ms');

    // 低延迟 + 一拖二 + USB 保活
    const base = makeSnapshot('V2Full');
    deviceStore.snapshot = makeSnapshot('V2Full', {
      btGameMode: true,
      multipointEnabled: true,
      bootConfig: {
        ...base.bootConfig,
        v2_flags: base.bootConfig.v2_flags | V2_FLAG_USB_KEEPALIVE,
      },
    });
    flushSync();

    const comboWarning = host.querySelector('[data-testid="bt-game-multipoint-warning"]');
    expect(comboWarning).not.toBeNull();
    expect(comboWarning?.getAttribute('data-advisory-severity')).toBe('warning');
    expect(comboWarning?.textContent).toContain('+40ms');
    expect(comboWarning?.textContent).toContain('100ms / 120ms');
    expect(host.querySelector('[data-testid="bt-multipoint-usb-keepalive-notice"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="bt-game-mode-active-notice"]')).toBeNull();

    // 切换英文无中文残留
    i18nStore.setLocale('en-US');
    flushSync();
    const stackEn = host.querySelector('[data-testid="bt-advisory-stack"]')?.textContent ?? '';
    expect(stackEn).toContain(enUS.lightSleep.sleepAndLabs.advisories.gameAndMultipointTitle);
    expect(stackEn).not.toMatch(/[\u4e00-\u9fff]/);
  });

  it('有线 USB 且未开启蓝牙保活时显示待机提示并禁用实时配对与列表清空（保留重置并关机）', () => {
    deviceStore.snapshot = makeSnapshot('V2Full', {
      inputSource: 'Usb',
      transportMode: 'usb_hid',
    });
    instance = mount(LightSleepView, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="bt-standby-usb-notice"]')).not.toBeNull();
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="device-bt-pairing-btn"]')?.disabled,
    ).toBe(true);
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="device-bt-clear-pdl-btn"]')?.disabled,
    ).toBe(true);
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="device-bt-reset-poweroff-btn"]')
        ?.disabled,
    ).toBe(false);
    expect(
      host.querySelector<HTMLButtonElement>(
        `button[role="switch"][aria-label="${zhCN.lightSleep.sleepAndLabs.btGameAriaLabel}"]`,
      )?.disabled,
    ).toBe(true);
    expect(
      host.querySelector<HTMLButtonElement>(
        `button[role="switch"][aria-label="${zhCN.lightSleep.sleepAndLabs.multipointAriaLabel}"]`,
      )?.disabled,
    ).toBe(true);

    // 开启 USB 蓝牙保活后立即恢复实时控制
    const base = makeSnapshot('V2Full');
    deviceStore.snapshot = makeSnapshot('V2Full', {
      inputSource: 'Usb',
      transportMode: 'usb_hid',
      bootConfig: {
        ...base.bootConfig,
        v2_flags: base.bootConfig.v2_flags | V2_FLAG_USB_KEEPALIVE,
      },
    });
    flushSync();

    expect(host.querySelector('[data-testid="bt-standby-usb-notice"]')).toBeNull();
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="device-bt-pairing-btn"]')?.disabled,
    ).toBe(false);
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="device-bt-clear-pdl-btn"]')?.disabled,
    ).toBe(false);
  });

  it('LightSleepConfirmModals 在低延迟开启时提示组合风险，并显式呈现清空列表失败错误', async () => {
    deviceStore.snapshot = makeSnapshot('V2Full', { btGameMode: true });
    let mpOpen = true;
    let clearOpen = false;
    instance = mount(LightSleepConfirmModals, {
      target: host,
      props: {
        showMultipointModal: mpOpen,
        showClearPdlModal: clearOpen,
        onMultipointOpenChange: (open) => {
          mpOpen = open;
        },
        onClearPdlOpenChange: (open) => {
          clearOpen = open;
        },
      },
    });
    flushSync();

    const comboWarn = document.querySelector(
      '[data-testid="multipoint-low-latency-combo-warning"]',
    );
    expect(comboWarn).not.toBeNull();
    expect(comboWarn?.textContent).toContain('+40ms');

    unmount(instance);
    instance = null;

    // 测试清空列表失败时不再静默吞错
    vi.spyOn(deviceStore, 'btClearPdl').mockImplementation(async () => {
      deviceStore.lastError = {
        code: 'TRANSPORT_IO',
        message: 'ble write timeout',
        recoverable: true,
        details: { reason: 'ble_timeout', operation: 'BT_CLEAR_PDL', timeoutMs: 3000 },
      };
      return false;
    });
    clearOpen = true;
    instance = mount(LightSleepConfirmModals, {
      target: host,
      props: {
        showMultipointModal: false,
        showClearPdlModal: clearOpen,
        onMultipointOpenChange: () => {},
        onClearPdlOpenChange: (open) => {
          clearOpen = open;
        },
      },
    });
    flushSync();

    const confirmBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="device-bt-clear-pdl-confirm-btn"]',
    );
    expect(confirmBtn).not.toBeNull();
    confirmBtn?.click();
    await Promise.resolve();
    await Promise.resolve();
    flushSync();

    expect(clearOpen).toBe(true);
    const errEl = document.querySelector('[data-testid="bt-clear-pdl-modal-error"]');
    expect(errEl).not.toBeNull();
    expect(errEl?.textContent?.trim().length).toBeGreaterThan(0);
  });

  it('移动端 LightSleepView 关键按钮与色块满足 >=44px 触控高度', () => {
    deviceStore.snapshot = makeSnapshot('V2Full', {
      btGameMode: true,
      multipointEnabled: true,
      platform: {
        ...deviceStore.snapshot.platform,
        formFactor: 'mobile',
        isMobile: true,
      },
    });
    instance = mount(LightSleepView, { target: host });
    flushSync();

    const bootBtns = host.querySelectorAll<HTMLButtonElement>(
      '[data-liquid-segment-slot="boot-default-input"] button',
    );
    expect(bootBtns.length).toBeGreaterThan(0);
    for (const btn of bootBtns) {
      expect(btn.className).toContain('min-h-[44px]');
    }

    const pairingBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="device-bt-pairing-btn"]',
    );
    expect(pairingBtn?.className).toContain('min-h-[44px]');

    const warningSpan = host.querySelector(
      '[data-testid="bt-game-multipoint-warning"] span.break-words',
    );
    expect(warningSpan).not.toBeNull();
  });
});

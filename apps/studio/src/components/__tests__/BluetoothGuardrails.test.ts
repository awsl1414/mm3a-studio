import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  type BtAdvisoryInput,
  deriveBluetoothFeatureAdvisories,
  hasBtComboSafetyBufferFloor,
  isBtStandbyInUsbMode,
} from '../../lib/bluetooth-feature-advisories';
import { capabilitiesForTrack, V2_FLAG_USB_KEEPALIVE } from '../../lib/constants';
import type { TracingStudioTransport } from '../../lib/dev/tracing-transport';
import { enUS, zhCN } from '../../lib/i18n';
import type { MockStudioTransport } from '../../lib/mock-transport';
import { deviceStore, i18nStore, toastStore, unmountStudioStores } from '../../lib/stores';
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

  it('LightSleepConfirmModals 在低延迟开启时提示组合风险，并经真实 Transport 故障注入验证失败不吞错、重试成功后自动关闭弹窗', async () => {
    const tracing = (await deviceStore.init()) as TracingStudioTransport;
    const mock = tracing.getInnerTransport() as MockStudioTransport;
    mock.state.inputSource = 'Bluetooth';
    mock.state.transportMode = 'ble_gaia';
    mock.state.btGameMode = true;
    mock.state.revision += 1;
    mock.emitExternalSnapshot(mock.state);
    flushSync();

    let mpOpen = true;
    let clearOpen = false;
    try {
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

      await unmount(instance);
      instance = null;

      // 真实 Transport 注入 ble_timeout 故障：点击清空配对列表失败时弹窗保持打开并渲染格式化错误
      tracing.injectError('btClearPdl', {
        code: 'TRANSPORT_IO',
        message: 'ble write timeout',
        recoverable: true,
        details: { reason: 'ble_timeout', operation: 'BT_CLEAR_PDL', timeoutMs: 3000 },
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
      await new Promise((r) => setTimeout(r, 0));
      flushSync();

      expect(clearOpen).toBe(true);
      const errEl = document.querySelector('[data-testid="bt-clear-pdl-modal-error"]');
      expect(errEl).not.toBeNull();
      expect(errEl?.textContent?.trim().length).toBeGreaterThan(0);

      // 故障恢复后再次确认：必须成功发送 btClearPdl 并自动关闭弹窗（回归 LightSleepConfirmModals submitting 阻断关闭缺陷）
      confirmBtn?.click();
      await Promise.resolve();
      await new Promise((r) => setTimeout(r, 0));
      flushSync();

      expect(clearOpen).toBe(false);
    } finally {
      if (instance) {
        await unmount(instance);
        instance = null;
      }
      unmountStudioStores();
      tracing.dispose();
    }
  });

  it('真实点击 LightSleepView 蓝牙四项高级功能交杂（低延迟 + 多点连接 + USB 保活 + LDAC）与故障回滚及弹窗自动关闭', async () => {
    const tracing = (await deviceStore.init()) as TracingStudioTransport;
    const mock = tracing.getInnerTransport() as MockStudioTransport;
    mock.state.inputSource = 'Bluetooth';
    mock.state.transportMode = 'usb_hid+ble_gaia';
    mock.state.btGameMode = false;
    mock.state.multipointEnabled = false;
    mock.state.ldacEnabled = false;
    mock.state.bootConfig = {
      ...mock.state.bootConfig,
      v2_flags: mock.state.bootConfig.v2_flags & ~V2_FLAG_USB_KEEPALIVE,
    };
    mock.state.revision += 1;
    mock.emitExternalSnapshot(mock.state);
    flushSync();

    const flushAll = async () => {
      await Promise.resolve();
      await new Promise((r) => setTimeout(r, 0));
      flushSync();
    };

    try {
      instance = mount(LightSleepView, { target: host });
      flushSync();

      const gameSwitch = () =>
        host.querySelector<HTMLButtonElement>(
          `button[role="switch"][aria-label="${zhCN.lightSleep.sleepAndLabs.btGameAriaLabel}"]`,
        );
      const multipointSwitch = () =>
        host.querySelector<HTMLButtonElement>(
          `button[role="switch"][aria-label="${zhCN.lightSleep.sleepAndLabs.multipointAriaLabel}"]`,
        );
      const keepaliveSwitch = () =>
        host.querySelector<HTMLButtonElement>(
          `button[role="switch"][aria-label="${zhCN.lightSleep.sleepAndLabs.usbKeepBleAriaLabel}"]`,
        );
      const ldacSwitch = () =>
        host.querySelector<HTMLButtonElement>(
          `button[role="switch"][aria-label="${zhCN.lightSleep.sleepAndLabs.ldacAriaLabel}"]`,
        );

      // 1. 故障注入：开启低延迟失败时开关 aria-checked 回滚至 false 并呈现错误（回归 StudioSwitch 受控同步）
      tracing.injectError('setSwitchWithPersistence', {
        code: 'TRANSPORT_IO',
        message: 'bt game mode write failed',
        recoverable: true,
      });
      gameSwitch()?.click();
      await flushAll();
      expect(gameSwitch()?.getAttribute('aria-checked')).toBe('false');
      expect(deviceStore.snapshot.btGameMode).toBe(false);
      expect(deviceStore.lastError).not.toBeNull();

      // 2. 重试开启低延迟成功 -> 呈现单功能提示横幅；再开启 LDAC -> 升级为低延迟+LDAC 组合提示
      gameSwitch()?.click();
      await flushAll();
      expect(gameSwitch()?.getAttribute('aria-checked')).toBe('true');
      expect(host.querySelector('[data-testid="bt-game-mode-active-notice"]')).not.toBeNull();

      ldacSwitch()?.click();
      await flushAll();
      expect(ldacSwitch()?.getAttribute('aria-checked')).toBe('true');
      expect(host.querySelector('[data-testid="bt-ldac-low-latency-notice"]')).not.toBeNull();
      expect(host.querySelector('[data-testid="bt-game-mode-active-notice"]')).toBeNull();

      // 3. 点击开启多点连接 -> 弹出确认框，须勾选全部风险确认框后才可确认，确认后弹窗自动关闭、LDAC 关闭且升级为组合告警
      multipointSwitch()?.click();
      await flushAll();
      expect(
        document.querySelector('[data-testid="multipoint-low-latency-combo-warning"]'),
      ).not.toBeNull();
      const mpConfirmBtn = document.querySelector<HTMLButtonElement>(
        '[data-testid="multipoint-confirm-enable-btn"]',
      );
      expect(mpConfirmBtn?.disabled).toBe(true);

      const checkboxes = Array.from(
        document.querySelectorAll<HTMLInputElement>('[role="dialog"] input[type="checkbox"]'),
      );
      expect(checkboxes.length).toBe(2);
      for (const box of checkboxes) {
        box.click();
      }
      flushSync();
      expect(mpConfirmBtn?.disabled).toBe(false);

      mpConfirmBtn?.click();
      await flushAll();

      // 核心回归：确认成功后弹窗遮罩真实自动消失（不再卡在提交态）
      expect(document.querySelector('[data-testid="multipoint-confirm-enable-btn"]')).toBeNull();
      expect(deviceStore.snapshot.multipointEnabled).toBe(true);
      expect(deviceStore.snapshot.ldacEnabled).toBe(false);
      expect(ldacSwitch()?.getAttribute('aria-checked')).toBe('false');
      expect(host.querySelector('[data-testid="bt-game-multipoint-warning"]')).not.toBeNull();
      expect(host.querySelector('[data-testid="bt-game-mode-active-notice"]')).toBeNull();

      // 4. 继续开启 USB 蓝牙保活 -> 双设备保活与多点组合提示同步显现
      keepaliveSwitch()?.click();
      await flushAll();
      expect(keepaliveSwitch()?.getAttribute('aria-checked')).toBe('true');
      expect(host.querySelector('[data-testid="usb-keepalive-dual-device-notice"]')).not.toBeNull();
      expect(
        host.querySelector('[data-testid="bt-multipoint-usb-keepalive-notice"]'),
      ).not.toBeNull();

      // 5. 触发清空配对列表确认弹窗并成功确认 -> 弹窗同样自动关闭
      host.querySelector<HTMLButtonElement>('[data-testid="device-bt-clear-pdl-btn"]')?.click();
      await flushAll();
      const clearConfirm = document.querySelector<HTMLButtonElement>(
        '[data-testid="device-bt-clear-pdl-confirm-btn"]',
      );
      expect(clearConfirm).not.toBeNull();
      clearConfirm?.click();
      await flushAll();
      expect(document.querySelector('[data-testid="device-bt-clear-pdl-confirm-btn"]')).toBeNull();
    } finally {
      if (instance) {
        await unmount(instance);
        instance = null;
      }
      unmountStudioStores();
      tracing.dispose();
    }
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

  it('一拖二开启弹窗与生效横幅展示双机配对指引，且「进入配对」按一拖二状态切换提示与 Toast（无重复弹条）', async () => {
    const tracing = (await deviceStore.init()) as TracingStudioTransport;
    const mock = tracing.getInnerTransport() as MockStudioTransport;
    mock.state.inputSource = 'Bluetooth';
    mock.state.transportMode = 'usb_hid+ble_gaia';
    mock.state.btGameMode = false;
    mock.state.multipointEnabled = false;
    mock.state.ldacEnabled = false;
    mock.state.bootConfig = {
      ...mock.state.bootConfig,
      v2_flags: mock.state.bootConfig.v2_flags & ~V2_FLAG_USB_KEEPALIVE,
    };
    mock.state.revision += 1;
    mock.emitExternalSnapshot(mock.state);
    toastStore.clear();
    flushSync();

    const flushAll = async () => {
      await Promise.resolve();
      await new Promise((r) => setTimeout(r, 0));
      flushSync();
    };

    try {
      instance = mount(LightSleepView, { target: host });
      flushSync();

      const pairingBtn = host.querySelector<HTMLButtonElement>(
        '[data-testid="device-bt-pairing-btn"]',
      );
      const pairingDesc = () => {
        const descId = pairingBtn?.getAttribute('aria-describedby');
        return descId ? host.querySelector(`#${descId}`)?.textContent?.trim() : null;
      };
      expect(pairingBtn?.getAttribute('title')).toBe(
        zhCN.lightSleep.sleepAndLabs.btEnterPairingTooltipSingle,
      );
      expect(pairingDesc()).toBe(zhCN.lightSleep.sleepAndLabs.btEnterPairingTooltipSingle);

      // 单机模式点击「进入配对」：就地替换为单机配对 Toast，仅 1 条且无重复弹条
      pairingBtn?.click();
      await flushAll();
      expect(toastStore.items).toHaveLength(1);
      expect(toastStore.items[0]?.content).toEqual({
        kind: 'raw',
        text: zhCN.lightSleep.sleepAndLabs.btEnterPairingToastSingle,
      });

      // 打开一拖二确认弹窗：文案清晰告知自动关闭 LDAC、短暂重连并自动开放第二台设备配对窗口
      host
        .querySelector<HTMLButtonElement>(
          `button[role="switch"][aria-label="${zhCN.lightSleep.sleepAndLabs.multipointAriaLabel}"]`,
        )
        ?.click();
      await flushAll();
      const dialogText = document.querySelector('[role="dialog"]')?.textContent ?? '';
      expect(dialogText).toContain(zhCN.lightSleep.sleepAndLabs.multipointModalBody);

      for (const box of document.querySelectorAll<HTMLInputElement>(
        '[role="dialog"] input[type="checkbox"]',
      )) {
        box.click();
      }
      flushSync();
      document
        .querySelector<HTMLButtonElement>('[data-testid="multipoint-confirm-enable-btn"]')
        ?.click();
      await flushAll();

      // 一拖二生效横幅展示双机配对步骤指引
      const activeNotice = host.querySelector('[data-testid="bt-multipoint-active-notice"]');
      expect(activeNotice?.textContent).toContain(
        zhCN.lightSleep.sleepAndLabs.advisories.multipointActiveBody,
      );

      // 一拖二模式下「进入配对」提示与 Toast 动态切换为双机语义
      expect(pairingBtn?.getAttribute('title')).toBe(
        zhCN.lightSleep.sleepAndLabs.btEnterPairingTooltipMultipoint,
      );
      expect(pairingDesc()).toBe(zhCN.lightSleep.sleepAndLabs.btEnterPairingTooltipMultipoint);

      toastStore.clear();
      pairingBtn?.click();
      await flushAll();
      expect(toastStore.items).toHaveLength(1);
      expect(toastStore.items[0]?.content).toEqual({
        kind: 'raw',
        text: zhCN.lightSleep.sleepAndLabs.btEnterPairingToastMultipoint,
      });

      // 切换英文无中文残留且指引引用真实按钮名称 Pair Mode
      i18nStore.setLocale('en-US');
      flushSync();
      expect(pairingBtn?.getAttribute('title')).toBe(
        enUS.lightSleep.sleepAndLabs.btEnterPairingTooltipMultipoint,
      );
      expect(
        host.querySelector('[data-testid="bt-multipoint-active-notice"]')?.textContent,
      ).toContain('Pair Mode');
    } finally {
      toastStore.clear();
      if (instance) {
        await unmount(instance);
        instance = null;
      }
      unmountStudioStores();
      tracing.dispose();
    }
  });
});

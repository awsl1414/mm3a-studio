import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import NotificationSettingsCard from '../../components/NotificationSettingsCard.svelte';
import {
  createDisconnectedSnapshot,
  LED_DEFAULTS,
  SAMPLE_ROOM_FR_CSV,
  V2_FLAG_USB_KEEPALIVE,
} from '../constants';
import { createMockSnapshot } from '../defaults';
import { formatCommandError, zhCN } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import { PLATFORM_CAPABILITY_MATRIX } from '../platform-registry';
import { analyzeLogSweepRecording, generateLogSweep, RoomSweepError } from '../room-sweep';
import { deviceStore, i18nStore } from '../stores';
import { DebugStore } from '../stores/debug.svelte';
import { DeviceStore } from '../stores/device.svelte';
import { EqWorkbenchStore } from '../stores/eq-workbench.svelte';
import { LogsStore } from '../stores/logs.svelte';
import { ToastStore } from '../stores/toast.svelte';
import type { StudioTransport } from '../transport';
import type { CommandError, PeqBand, StudioSnapshotDto, SwitchPersistenceRequest } from '../types';

function createWrappedTransport(
  base: MockStudioTransport,
  overrides: Partial<StudioTransport>,
): StudioTransport {
  return new Proxy(base as StudioTransport, {
    get(target, prop, receiver) {
      if (prop in overrides) {
        return overrides[prop as keyof StudioTransport];
      }
      const value = Reflect.get(target, prop, receiver);
      return typeof value === 'function' ? value.bind(target) : value;
    },
  });
}

describe('Studio 前端核心防磨损、错误域隔离、调音与多端回归验证', () => {
  it('左右平衡与 LED 亮度拖动预览仅发 RAM 临时指令，松手提交时才按策略持久化', async () => {
    vi.useFakeTimers();
    try {
      const base = new MockStudioTransport('V2Full');
      const switchCalls: SwitchPersistenceRequest[] = [];
      const transport = createWrappedTransport(base, {
        setSwitchWithPersistence: async (req) => {
          switchCalls.push(req);
          return base.setSwitchWithPersistence(req);
        },
      });
      const store = new DeviceStore({ transport, logs: new LogsStore() });
      await store.init();
      store.setSwitchPersistenceMode('lr_balance', 'persistent');
      store.setSwitchPersistenceMode('led_state', 'persistent');

      // 拖动左右平衡期间必须强制 persistence='temporary'
      store.beginBalanceDrag();
      store.previewLrBalance(1.5);
      vi.advanceTimersByTime(100);
      await Promise.resolve();
      await Promise.resolve();
      expect(switchCalls.filter((c) => c.action.switchId === 'lr_balance')).toHaveLength(1);
      expect(switchCalls[0]?.persistence).toBe('temporary');

      // 松手提交才发送 persistent
      await store.endBalanceDrag(1.5);
      const balanceCalls = switchCalls.filter((c) => c.action.switchId === 'lr_balance');
      expect(balanceCalls.at(-1)?.persistence).toBe('persistent');

      // 拖动 LED 亮度期间必须强制 persistence='temporary'
      store.beginLedBrightnessDrag();
      store.previewLedBrightness(120);
      vi.advanceTimersByTime(120);
      await Promise.resolve();
      await Promise.resolve();
      const ledPreviewCalls = switchCalls.filter((c) => c.action.switchId === 'led_state');
      expect(ledPreviewCalls).toHaveLength(1);
      expect(ledPreviewCalls[0]?.persistence).toBe('temporary');

      // 松手提交按用户策略发送 persistent
      await store.commitLedBrightness(120);
      const ledFinalCalls = switchCalls.filter((c) => c.action.switchId === 'led_state');
      expect(ledFinalCalls.at(-1)?.persistence).toBe('persistent');
    } finally {
      vi.useRealTimers();
    }
  });

  it('非硬件参数校验/能力门控/调试护栏错误绝不污染 hardwareError 链路状态灯', async () => {
    const store = new DeviceStore({
      transport: new MockStudioTransport('V2Full'),
      logs: new LogsStore(),
      toast: new ToastStore(),
    });
    await store.init();

    const nonHardwareErrors: CommandError[] = [
      {
        code: 'INVALID_ARGS',
        message: '19 bands provided',
        recoverable: true,
        details: { reason: 'peq_band_count_exceeded', actualCount: 19, max: 18 },
      },
      {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'HID debug requires USB',
        recoverable: true,
        details: { reason: 'hid_debug_requires_usb' },
      },
      {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'ACM debug guard blocked',
        recoverable: true,
        details: { reason: 'acm_i2c_debug_guard' },
      },
      {
        code: 'FLASH_PROTECTION_BLOCKED',
        message: 'Flash guard',
        recoverable: true,
        details: { reason: 'flash_wear_guard' },
      },
    ];

    for (const err of nonHardwareErrors) {
      store.reportError(err);
      expect(store.lastError).toEqual(err);
      expect(store.hardwareError).toBeNull();
    }

    // 真实传输链路断连才触发 hardwareError
    const linkErr: CommandError = {
      code: 'TRANSPORT_IO',
      message: 'USB write timed out',
      recoverable: true,
    };
    store.reportError(linkErr);
    expect(store.hardwareError).toEqual(linkErr);
  });

  it('纯 BLE 切源尾窗口内并发音量步进会等待切源落定并在瞬时 TRANSPORT_IO 时单次重试', async () => {
    vi.useFakeTimers();
    try {
      const base = new MockStudioTransport('V2Full');
      const bleSnap = createMockSnapshot('V2Full');
      bleSnap.transportMode = 'ble_gatt';
      bleSnap.inputSource = 'Bluetooth';

      let resolveSwitch!: () => void;
      const switchGate = new Promise<void>((r) => {
        resolveSwitch = r;
      });
      let stepAttempt = 0;

      const transport = createWrappedTransport(base, {
        getStudioSnapshot: async () => ({ ...bleSnap }),
        setInputSource: async (source) => {
          await switchGate;
          bleSnap.inputSource = source;
          bleSnap.revision += 1;
          return { ...bleSnap };
        },
        stepMasterVolume: async (delta) => {
          stepAttempt += 1;
          if (stepAttempt === 1) {
            throw {
              code: 'TRANSPORT_IO',
              message: 'BLE GATT busy during source switch tail',
              recoverable: true,
            } satisfies CommandError;
          }
          bleSnap.masterVolume = Math.max(0, Math.min(16, bleSnap.masterVolume + delta));
          bleSnap.revision += 1;
          return { ...bleSnap };
        },
      });

      const store = new DeviceStore({ transport, logs: new LogsStore() });
      await store.init();
      expect(store.isPureBleConnection).toBe(true);

      const switchPromise = store.setInputSource('Aux');
      await vi.advanceTimersByTimeAsync(150);
      const volPromise = store.stepMasterVolume(1);
      await Promise.resolve();

      // 切源尚未结束前，音量步进不会并发抢跑
      expect(stepAttempt).toBe(0);

      resolveSwitch();
      await switchPromise;
      await vi.advanceTimersByTimeAsync(400);
      const ok = await volPromise;

      expect(ok).toBe(true);
      expect(stepAttempt).toBe(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it('EqWorkbenchStore 社区预览自动备份草稿，退出预览 100% 还原且空白模板不弹预览横幅', () => {
    const wb = new EqWorkbenchStore();
    wb.updateBand(0, { freq_hz: 120, gain_db: 3.5, q: 1.8 }, true);
    wb.setPreGain(-2.5, true);
    const originalFirstGain = wb.bands[0]?.gain_db;
    const originalPreGain = wb.preGainDb;

    // 载入社区预设预览
    const previewBands: PeqBand[] = [
      { index: 0, filter_type: 'Peaking', freq_hz: 500, gain_db: -4.0, q: 2.0 },
    ];
    wb.loadExternalPreset(previewBands, -1.0, '社区人声预设', { author: 'Moondrop' });
    expect(wb.previewSourceLabel).toBe('社区人声预设');
    expect(wb.bands[0]?.gain_db).toBe(-4.0);
    expect(wb.preGainDb).toBe(-1.0);

    // 退出预览必须完整还原原草稿
    wb.clearPreviewSource();
    expect(wb.previewSourceLabel).toBeNull();
    expect(wb.bands[0]?.gain_db).toBe(originalFirstGain);
    expect(wb.preGainDb).toBe(originalPreGain);

    // 空白模板传入 null 不弹出预览横幅
    wb.loadExternalPreset(previewBands, 0, null);
    expect(wb.previewSourceLabel).toBeNull();
  });

  it('房间扫频分析拦截极低电平/低信噪比静音录音，防止 AutoEQ 误算极端衰减', () => {
    const sweep = generateLogSweep({ sampleRateHz: 48_000, durationSec: 1.0 });
    const silentRecording = new Float32Array(sweep.sweep.length);
    for (let i = 0; i < silentRecording.length; i += 1) {
      silentRecording[i] = ((i % 7) - 3) * 1e-5;
    }

    expect(() => analyzeLogSweepRecording(silentRecording, sweep)).toThrow(RoomSweepError);
    try {
      analyzeLogSweepRecording(silentRecording, sweep);
    } catch (err) {
      expect(err).toBeInstanceOf(RoomSweepError);
      expect((err as RoomSweepError).code).toBe('signal_too_quiet');
    }
  });

  it('DebugStore 支持跨页寄存器去重不覆盖、调试代理武装切换及纯 BLE 诊断门控', async () => {
    const base = new MockStudioTransport('V2Debug');
    const logs = new LogsStore();
    const device = new DeviceStore({ transport: base, logs });
    await device.init();

    const debug = new DebugStore({
      logs,
      onError: (err) => device.reportError(err),
      onSuccessClearError: () => device.clearError(),
      onNotice: (n) => device.notify(n),
    });
    debug.attachTransport(base);

    // 读取不同页的相同寄存器偏移（P04:0x07 与 P06:0x07）必须并存不覆盖
    await debug.readAcmI2cRegister('0x58', 0x04, 0x07);
    await debug.readAcmI2cRegister('0x58', 0x06, 0x07);
    const matches = debug.registers.filter((r) => r.busAddress === '0x58' && r.regHex === '0x07');
    expect(matches).toHaveLength(2);
    expect(matches.map((r) => r.pageHex).sort()).toEqual(['0x04', '0x06']);

    // 调试代理武装与撤防
    expect(await debug.refreshDebugAgentArmed()).toBe(false);
    expect(await debug.setDebugAgentArmed(true)).toBe(true);
    expect(debug.debugAgentArmed).toBe(true);
    expect(await debug.setDebugAgentArmed(false)).toBe(false);
    expect(debug.debugAgentArmed).toBe(false);

    // 纯 BLE 连接 v2-debug 时禁用 USB 诊断能力
    expect(device.canUseUsbDebug).toBe(true);
    const pureBleDebugSnap: StudioSnapshotDto = {
      ...device.snapshot,
      revision: device.snapshot.revision + 1,
      transportMode: 'ble_gatt',
    };
    device.applySnapshot(pureBleDebugSnap);
    expect(device.isDebugTrack).toBe(true);
    expect(device.isPureBleConnection).toBe(true);
    expect(device.canUseUsbDebug).toBe(false);
  });

  it('夜间熄屏保留自定义 RGB 模式与颜色并记忆熄屏前亮度，USB 保连同步 v2_flags bit 5', async () => {
    const base = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport: base, logs: new LogsStore() });
    await store.init();

    // 设定自定义粉色 RGB 亮度 210
    await store.updateLed({
      mode: 'custom_rgb',
      custom_rgb_enabled: true,
      brightness: 210,
      r: 255,
      g: 102,
      b: 170,
    });
    expect(store.snapshot.led.mode).toBe('custom_rgb');
    expect(store.snapshot.led.brightness).toBe(210);

    // 熄屏后仅亮度归 0，mode 与 RGB 完好保留
    await store.toggleLedBlackout(true);
    expect(store.snapshot.led.brightness).toBe(LED_DEFAULTS.BRIGHTNESS_MIN);
    expect(store.snapshot.led.mode).toBe('custom_rgb');
    expect([store.snapshot.led.r, store.snapshot.led.g, store.snapshot.led.b]).toEqual([
      255, 102, 170,
    ]);

    // 恢复点亮后还原至 210 且保留 mode 与 RGB
    await store.toggleLedBlackout(false);
    expect(store.snapshot.led.brightness).toBe(210);
    expect(store.snapshot.led.mode).toBe('custom_rgb');

    // USB 模式保持蓝牙连接写入 bootConfig.v2_flags bit 5 (0x20)
    await store.setUsbKeepalive(true, true);
    expect(store.usbKeepaliveEnabled).toBe(true);
    expect((store.snapshot.bootConfig.v2_flags & V2_FLAG_USB_KEEPALIVE) !== 0).toBe(true);
    await store.setUsbKeepalive(false, true);
    expect(store.usbKeepaliveEnabled).toBe(false);
  });

  it('AutoEQ 写入遵循 peq_profile 持久化策略，APO 超段错误精确提取段数且诊断日志记录真实链路与段数', async () => {
    const base = new MockStudioTransport('V2Full');
    const applyCalls: Array<{ count: number; persist: boolean }> = [];
    const transport = createWrappedTransport(base, {
      applyPeqBands: async (bands, preGainDb, persist) => {
        applyCalls.push({ count: bands.length, persist });
        return base.applyPeqBands(bands, preGainDb, persist);
      },
    });
    const logs = new LogsStore();
    const store = new DeviceStore({ transport, logs });
    await store.init();

    // AutoEQ 写入遵循 temporary 策略而非硬编码 true
    store.setSwitchPersistenceMode('peq_profile', 'temporary');
    const sol = await store.solveAutoEq({
      measurementText: SAMPLE_ROOM_FR_CSV,
      targetCurve: 'monitor',
      maxBoostDb: 6,
      sampleRateHz: 48_000,
    });
    expect(sol).not.toBeNull();
    if (sol) {
      await store.applyAutoEqSolution(sol);
      expect(applyCalls.at(-1)?.persist).toBe(false);
    }

    // 18 段 PEQ 日志打印真实段数而非硬编码 8-band
    const twelveBands: PeqBand[] = Array.from({ length: 12 }, (_, idx) => ({
      index: idx,
      filter_type: 'Peaking',
      freq_hz: 60 + idx * 100,
      gain_db: 0,
      q: 1.0,
    }));
    await store.applyPeqBands(twelveBands, -1.0, false);
    const peqLog = logs.entries.find((e) => e.source === 'PEQ_ATOMIC');
    expect(peqLog?.message).toContain('Atomic 12-band PEQ');

    // 纯 BLE 切源日志使用 BLE 标签而非硬编码 USB
    const bleSnap: StudioSnapshotDto = {
      ...store.snapshot,
      revision: store.snapshot.revision + 1,
      transportMode: 'ble_gatt',
      inputSource: 'Bluetooth',
    };
    store.applySnapshot(bleSnap);
    await store.setInputSource('Aux');
    const inputLog = logs.entries.find((e) => e.source === 'CMD_INPUT');
    expect(inputLog?.level).toBe('BLE');

    // APO 超段数报错格式精确解析 actualCount，不再输出 "?"
    const formatted = formatCommandError(
      {
        code: 'INVALID_ARGS',
        message: 'Provided 19 filters, maximum is 18',
        recoverable: true,
        details: { reason: 'peq_band_count_exceeded', actualCount: 19, max: 18 },
      },
      zhCN,
      'zh-CN',
    );
    expect(formatted).toContain('19');
    expect(formatted).not.toContain('?');
  });

  it('NotificationSettingsCard 在 iOS 移动端裁剪 3 项桌面专属开关，仅保留设备连接与固件提醒', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const prevPlatform = deviceStore.snapshot.platform;
    let instance: Record<string, unknown> | null = null;
    try {
      i18nStore.setLocale('zh-CN');
      deviceStore.snapshot = {
        ...createDisconnectedSnapshot(),
        platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
      };
      instance = mount(NotificationSettingsCard, { target: host });
      flushSync();

      const text = host.textContent ?? '';
      expect(text).toContain(zhCN.settings.notifications.categories.deviceEvents.title);
      expect(text).toContain(zhCN.settings.notifications.categories.otaEvents.title);
      expect(text).not.toContain(zhCN.settings.notifications.categories.automationAndPower.title);
      expect(text).not.toContain(zhCN.settings.notifications.categories.careGreetings.title);
      expect(text).not.toContain(zhCN.settings.notifications.categories.trayHints.title);
    } finally {
      if (instance) void unmount(instance);
      deviceStore.snapshot = { ...deviceStore.snapshot, platform: prevPlatform };
      host.remove();
    }
  });
});

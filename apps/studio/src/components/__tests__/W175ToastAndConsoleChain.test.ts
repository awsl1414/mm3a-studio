import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BT_CODEC_CODES, createDisconnectedSnapshot } from '../../lib/constants';
import { AppShellController } from '../../lib/controllers/app-shell-controller.svelte';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import { deviceStore, i18nStore, toastStore } from '../../lib/stores';
import { ToastStore } from '../../lib/stores/toast.svelte';
import type { InputSource, StudioSnapshotDto } from '../../lib/types';
import ConsoleView from '../ConsoleView.svelte';
import ToastStack from '../ui/ToastStack.svelte';

function makeOnlineSnapshot(
  overrides: Partial<StudioSnapshotDto> = {},
  platform: (typeof PLATFORM_CAPABILITY_MATRIX)[keyof typeof PLATFORM_CAPABILITY_MATRIX] = PLATFORM_CAPABILITY_MATRIX.macos,
): StudioSnapshotDto {
  const base = createDisconnectedSnapshot();
  return {
    ...base,
    platform,
    connected: true,
    connectionPhase: 'connected',
    firmwareTrack: 'V2Full',
    firmwareVersion: '2.0.0-full',
    transportMode: 'ble_gaia',
    inputSource: 'Usb',
    stream: {
      transport: 'USB',
      bitDepth: 24,
      sampleRateHz: 48_000,
      codecLabel: 'UAC 1.0 PCM',
      linkLabel: '3528:1001',
    },
    vu: {
      left_peak: 0,
      right_peak: 0,
      average_peak: 0,
      sample_rate_hz: 48_000,
      clipping: false,
      bt_state: 1,
      bt_codec: BT_CODEC_CODES.AAC,
    },
    ...overrides,
  };
}

describe('W175 Toast 系统重构与主控台/侧栏链式修复回归', () => {
  let host: HTMLDivElement;
  const mounted: Array<Record<string, unknown>> = [];

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
    toastStore.clear();
    deviceStore.clearError();
    deviceStore.isPreviewMode = false;
    deviceStore.snapshot = makeOnlineSnapshot();
  });

  afterEach(() => {
    toastStore.clear();
    deviceStore.clearError();
    while (mounted.length > 0) {
      const inst = mounted.pop();
      if (inst) void unmount(inst);
    }
    host.remove();
  });

  it('高频切换左右声道/音效/连接刷新时原地合并更新并重置倒计时，不堆叠冗余条目，且超额优先保留未读报错', () => {
    vi.useFakeTimers();
    try {
      const store = new ToastStore();

      // 连续 4 次翻转左右声道：始终只有 1 条且重置倒计时
      const firstId = store.pushNotice({ kind: 'lr_reverse_changed', reversed: true });
      vi.advanceTimersByTime(1_800);
      const secondId = store.pushNotice({ kind: 'lr_reverse_changed', reversed: false });
      const thirdId = store.pushNotice({ kind: 'lr_reverse_changed', reversed: true });
      expect(secondId).toBe(firstId);
      expect(thirdId).toBe(firstId);
      expect(store.items).toHaveLength(1);
      expect(store.items[0].content).toEqual({
        kind: 'notice',
        notice: { kind: 'lr_reverse_changed', reversed: true },
      });

      // 重置后的 2800ms 倒计时在推进 2000ms 后仍未消失
      vi.advanceTimersByTime(2_000);
      expect(store.items).toHaveLength(1);

      // 同类音效切换合并（eq_preset_applied -> community_preset_applied）
      store.pushNotice({ kind: 'eq_preset_applied', preset: 'Music' });
      store.pushNotice({ kind: 'community_preset_applied', presetId: 'hub-vdsf-nearfield' });
      expect(store.items).toHaveLength(2);

      // 同类连接刷新合并（snapshot_refreshed -> connection_restored）
      store.pushNotice({ kind: 'snapshot_refreshed' });
      store.pushNotice({ kind: 'connection_restored' });
      expect(store.items).toHaveLength(3);

      // 插入未读报错后，继续刷入非错误提示：优先淘汰最旧非错误条目，未读报错保持存活
      store.clear();
      const errId = store.pushError({
        code: 'INVALID_ARGS',
        message: 'HID write rejected',
        recoverable: true,
      });
      const n1 = store.pushNotice({ kind: 'input_switched', input: 'Usb' });
      const n2 = store.pushNotice({ kind: 'mute_changed', muted: true });
      const n3 = store.pushNotice({ kind: 'mono_downmix_changed', enabled: true });
      expect(store.items).toHaveLength(3);
      expect(store.items.some((item) => item.id === errId)).toBe(true);
      expect(store.items.some((item) => item.id === n1)).toBe(false);
      expect(store.items.map((item) => item.id)).toEqual([errId, n2, n3]);

      store.destroy();
    } finally {
      vi.useRealTimers();
    }
  });

  it('ToastStack 桌面端短消息渲染紧凑圆胶囊并固定右下角，长文本切 rounded-2xl；移动端锚定顶栏安全区居中', () => {
    toastStore.pushNotice({ kind: 'lr_reverse_changed', reversed: false });
    toastStore.push({
      tone: 'warning',
      content: {
        kind: 'raw',
        text: '这是一条用于验证多行折行圆角切换的较长警告提示文案，确保不会退化为过宽胶囊',
      },
    });
    mounted.push(mount(ToastStack, { target: host }));
    flushSync();

    const stack = host.querySelector<HTMLElement>('[data-testid="studio-toast-stack"]');
    expect(stack?.dataset.placement).toBe('desktop-bottom-right');
    expect(stack?.className).toContain('right-5');
    expect(stack?.className).toContain('bottom-5');
    expect(stack?.className).toContain('items-end');

    const capsules = Array.from(stack?.querySelectorAll<HTMLElement>('[data-toast-id]') ?? []);
    expect(capsules).toHaveLength(2);
    expect(capsules[0].className).toContain('w-fit');
    expect(capsules[0].className).toContain('rounded-full');
    expect(capsules[1].className).toContain('w-fit');
    expect(capsules[1].className).toContain('rounded-2xl');

    // 切换为移动端形态因子：锚定顶栏安全区下方居中
    deviceStore.snapshot = makeOnlineSnapshot({}, PLATFORM_CAPABILITY_MATRIX.android);
    flushSync();
    expect(stack?.dataset.placement).toBe('mobile-top');
    expect(stack?.className).toContain('+56px');
    expect(stack?.className).toContain('left-1/2');
    expect(stack?.className).toContain('items-center');
  });

  it('侧栏 connectionStatus 在 BLE 控制链路下按真实 inputSource 显示 USB/AUX/光纤/同轴采样率，绝不误报 AAC', () => {
    const shell = new AppShellController();

    // 场景 1：BLE 控制链路 + USB DAC 播放（即使 vu.bt_codec 残留 AAC，也必须显示 24-bit/48kHz）
    deviceStore.snapshot = makeOnlineSnapshot({
      transportMode: 'ble_gaia',
      inputSource: 'Usb',
      stream: {
        transport: 'USB',
        bitDepth: 24,
        sampleRateHz: 48_000,
        codecLabel: 'UAC 1.0 PCM',
        linkLabel: '3528:1001',
      },
      vu: {
        left_peak: 0,
        right_peak: 0,
        average_peak: 0,
        sample_rate_hz: 48_000,
        clipping: false,
        bt_state: 1,
        bt_codec: BT_CODEC_CODES.AAC,
      },
    });
    expect(shell.connectionStatus.transport).toBe('蓝牙');
    expect(shell.connectionStatus.detail).toBe('24-bit/48kHz');
    expect(shell.connectionStatus.detail).not.toContain('AAC');

    // 场景 2：BLE 控制链路 + 蓝牙音频输入，才展示真实蓝牙编解码 AAC
    deviceStore.snapshot = makeOnlineSnapshot({
      transportMode: 'ble_gaia',
      inputSource: 'Bluetooth',
      stream: {
        transport: 'BT',
        bitDepth: 24,
        sampleRateHz: 48_000,
        codecLabel: 'AAC 256 kbps',
        linkLabel: 'BLE GATT',
      },
      vu: {
        left_peak: 0,
        right_peak: 0,
        average_peak: 0,
        sample_rate_hz: 48_000,
        clipping: false,
        bt_state: 1,
        bt_codec: BT_CODEC_CODES.AAC,
      },
    });
    expect(shell.connectionStatus.transport).toBe('蓝牙');
    expect(shell.connectionStatus.detail).toBe('AAC');

    // 场景 3：BLE 控制链路 + AUX / Optical / Coax 输入均展示真实非蓝牙音频源与采样率
    const nonBtCases: Array<{
      source: InputSource;
      transport: string;
      sampleRateHz: number;
      expected: string;
    }> = [
      { source: 'Aux', transport: 'AUX', sampleRateHz: 48_000, expected: 'AUX · 48kHz' },
      { source: 'Optical', transport: 'OPT', sampleRateHz: 96_000, expected: '光纤 · 96kHz' },
      { source: 'Coax', transport: 'COAX', sampleRateHz: 96_000, expected: '同轴 · 96kHz' },
    ];
    for (const tc of nonBtCases) {
      deviceStore.snapshot = makeOnlineSnapshot({
        transportMode: 'ble_gaia',
        inputSource: tc.source,
        stream: {
          transport: tc.transport,
          bitDepth: 24,
          sampleRateHz: tc.sampleRateHz,
          codecLabel: 'PCM',
          linkLabel: tc.transport,
        },
      });
      expect(shell.connectionStatus.detail).toBe(tc.expected);
      expect(shell.connectionStatus.detail).not.toContain('AAC');
    }
  });

  it('ConsoleView 桌面快捷音效单行等宽紧凑胶囊不孤立折行，且 USB DAC 白灯带高对比度指示珠样式', () => {
    mounted.push(mount(ConsoleView, { target: host }));
    flushSync();

    const quickEqTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="console-quick-eq"]',
    );
    expect(quickEqTrack).not.toBeNull();
    expect(quickEqTrack?.className).toContain('grid-flow-col');
    expect(quickEqTrack?.className).toContain('auto-cols-fr');
    expect(quickEqTrack?.className).not.toContain('flex-wrap');

    const quickEqButtons = Array.from(
      quickEqTrack?.querySelectorAll<HTMLButtonElement>('button[data-segment-id]') ?? [],
    );
    expect(quickEqButtons).toHaveLength(5);
    expect(quickEqButtons.map((btn) => btn.textContent?.trim())).toEqual([
      '监听',
      '音乐',
      '影音',
      '游戏',
      'PEQ',
    ]);
    expect(quickEqButtons[0].title).toContain('监听平直');
    expect(quickEqButtons[4].title).toContain('自定义 PEQ');

    // USB DAC 白灯指示珠使用高对比度 studio-led-dot-white 样式类
    const usbLedDot = host.querySelector<HTMLElement>('.bg-led-usb');
    expect(usbLedDot).not.toBeNull();
    expect(usbLedDot?.className).toContain('studio-led-dot-white');
  });
});

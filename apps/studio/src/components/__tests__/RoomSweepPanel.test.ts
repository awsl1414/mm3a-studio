import { flushSync, mount, unmount } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createFlatPeqBands } from '../../lib/constants';
import type { TracingStudioTransport } from '../../lib/dev/tracing-transport';
import type { MockStudioTransport } from '../../lib/mock-transport';
import { RoomSweepError } from '../../lib/room-sweep';
import { deviceStore, i18nStore, otaStore, unmountStudioStores } from '../../lib/stores';
import type { StudioSnapshotDto } from '../../lib/types';
import RoomSweepPanel from '../RoomSweepPanel.svelte';

const activeState = new SvelteSet<string>(['active']);

vi.mock('../../lib/view-active-context', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/view-active-context')>();
  return {
    ...actual,
    useViewActive: () => () => activeState.has('active'),
  };
});

const captureSpy = vi.fn();
vi.mock('../../lib/room-sweep', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/room-sweep')>();
  return {
    ...actual,
    captureRoomLogSweep: (...args: unknown[]) => captureSpy(...args),
  };
});

function capturePendingSweep(): {
  signal: () => AbortSignal | undefined;
  aborted: () => boolean;
} {
  let capturedSignal: AbortSignal | undefined;
  captureSpy.mockImplementation(
    (opts?: { signal?: AbortSignal }) =>
      new Promise((_resolve, reject) => {
        capturedSignal = opts?.signal;
        opts?.signal?.addEventListener(
          'abort',
          () => reject(new RoomSweepError('sweep_aborted', 'aborted')),
          { once: true },
        );
      }),
  );
  return {
    signal: () => capturedSignal,
    aborted: () => Boolean(capturedSignal?.aborted),
  };
}

function cloneSnap(snap: StudioSnapshotDto): StudioSnapshotDto {
  return structuredClone(snap);
}

async function flushAsync(): Promise<void> {
  await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
  flushSync();
}

describe('RoomSweepPanel 生命周期、外设扰动与 ADR-002 守卫', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;
  let origSnapshot: StudioSnapshotDto;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    origSnapshot = cloneSnap(deviceStore.snapshot);
    activeState.add('active');
    captureSpy.mockReset();
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    deviceStore.snapshot = origSnapshot;
    activeState.add('active');
    vi.restoreAllMocks();
    host.remove();
  });

  function setOnlineV2Full(overrides?: Partial<StudioSnapshotDto>): void {
    const bands = createFlatPeqBands();
    bands[0] = { ...bands[0], freq_hz: 120, gain_db: 4, filter_type: 'Peaking' };
    deviceStore.snapshot = {
      ...cloneSnap(origSnapshot),
      connected: true,
      muted: false,
      eqPreset: 'CustomPeq',
      preGainDb: -2,
      peqBands: bands,
      firmwareTrack: 'V2Full',
      transportMode: 'usb_hid',
      capabilities: {
        ...origSnapshot.capabilities,
        has_stock_pre_gain_flash_wear_bug: false,
        supports_hid_master_vol: true,
        supports_ble_gaia_f31: true,
        max_peq_bands: 18,
      },
      ...overrides,
    };
    flushSync();
  }

  it('Keep-Alive active 变为 false 时立即中止扫频', async () => {
    setOnlineV2Full({ eqPreset: 'Monitor' });
    const pending = capturePendingSweep();

    instance = mount(RoomSweepPanel, { target: host, props: { onMeasured: () => {} } });
    host.querySelector<HTMLButtonElement>('button')?.click();
    await flushAsync();
    expect(captureSpy).toHaveBeenCalledTimes(1);
    expect(pending.aborted()).toBe(false);

    activeState.delete('active');
    flushSync();
    await flushAsync();
    expect(pending.aborted()).toBe(true);
  });

  it('扫频途中音箱断连立即中止且断连后不向真实 Transport 发射 applyPeqBands 恢复写命令', async () => {
    const tracing = (await deviceStore.init()) as TracingStudioTransport;
    const mock = tracing.getInnerTransport() as MockStudioTransport;
    const nonFlat = createFlatPeqBands();
    nonFlat[0] = { ...nonFlat[0], freq_hz: 120, gain_db: 4, filter_type: 'Peaking' };
    await deviceStore.applyPeqBands(nonFlat, -2, false);
    tracing.clearTrace();
    const pending = capturePendingSweep();

    try {
      instance = mount(RoomSweepPanel, { target: host, props: { onMeasured: () => {} } });
      host.querySelector<HTMLButtonElement>('button')?.click();
      await flushAsync();
      expect(
        tracing.getTrace().filter((e) => e.kind === 'ipc' && e.method === 'applyPeqBands'),
      ).toHaveLength(1); // 仅平直直通 1 次

      mock.setDisconnected(true);
      await flushAsync();

      expect(pending.aborted()).toBe(true);
      expect(
        tracing.getTrace().filter((e) => e.kind === 'ipc' && e.method === 'applyPeqBands'),
      ).toHaveLength(1); // 断连后禁止调 applyPeqBands 恢复
    } finally {
      if (instance) {
        await unmount(instance);
        instance = null;
      }
      unmountStudioStores();
      tracing.dispose();
    }
  });

  it('扫频途中进入 OTA 刷机锁定态立即中止扫频且禁止恢复写 PEQ（回归 RoomSweepPanel OTA 中断守卫）', async () => {
    const tracing = (await deviceStore.init()) as TracingStudioTransport;
    const mock = tracing.getInnerTransport() as MockStudioTransport;
    otaStore.attachTransport(tracing);
    const nonFlat = createFlatPeqBands();
    nonFlat[0] = { ...nonFlat[0], freq_hz: 120, gain_db: 4.5, filter_type: 'Peaking' };
    await deviceStore.applyPeqBands(nonFlat, -2, false);
    tracing.clearTrace();
    const pending = capturePendingSweep();

    try {
      instance = mount(RoomSweepPanel, { target: host, props: { onMeasured: () => {} } });
      host.querySelector<HTMLButtonElement>('button')?.click();
      await flushAsync();
      expect(pending.aborted()).toBe(false);
      expect(
        tracing.getTrace().filter((e) => e.kind === 'ipc' && e.method === 'applyPeqBands'),
      ).toHaveLength(1);

      // OTA 无线升级突然在扫频中途启动
      mock.setMockOtaPhase('streaming');
      await flushAsync();

      expect(pending.aborted()).toBe(true);
      expect(deviceStore.isOtaLocked).toBe(true);
      // 严禁在 OTA 锁定态下调用 applyPeqBands 恢复原 PEQ
      expect(
        tracing.getTrace().filter((e) => e.kind === 'ipc' && e.method === 'applyPeqBands'),
      ).toHaveLength(1);
    } finally {
      if (instance) {
        await unmount(instance);
        instance = null;
      }
      unmountStudioStores();
      tracing.dispose();
    }
  });

  it('扫频途中音箱静音立即中止', async () => {
    setOnlineV2Full({ eqPreset: 'Monitor' });
    const pending = capturePendingSweep();

    instance = mount(RoomSweepPanel, { target: host, props: { onMeasured: () => {} } });
    host.querySelector<HTMLButtonElement>('button')?.click();
    await flushAsync();
    expect(pending.aborted()).toBe(false);

    deviceStore.snapshot = { ...cloneSnap(deviceStore.snapshot), muted: true };
    flushSync();
    await flushAsync();
    expect(pending.aborted()).toBe(true);
  });

  it('Stock125 静音态下解除静音按钮 disabled，且不展示自动平直直通提示不写 Flash', async () => {
    const bands = createFlatPeqBands();
    bands[0] = { ...bands[0], freq_hz: 120, gain_db: 5, filter_type: 'Peaking' };
    deviceStore.snapshot = {
      ...cloneSnap(origSnapshot),
      connected: true,
      muted: true,
      eqPreset: 'CustomPeq',
      preGainDb: -3,
      peqBands: bands,
      firmwareTrack: 'Stock125',
      transportMode: 'usb_hid',
      capabilities: {
        ...origSnapshot.capabilities,
        has_stock_pre_gain_flash_wear_bug: true,
        supports_hid_master_vol: false,
        supports_ble_gaia_f31: false,
        max_peq_bands: 8,
      },
    };
    const applySpy = vi.spyOn(deviceStore, 'applyPeqBands').mockResolvedValue(true);

    instance = mount(RoomSweepPanel, { target: host, props: { onMeasured: () => {} } });
    flushSync();

    const text = host.textContent ?? '';
    expect(text).not.toContain('扫频期间将自动临时直通');

    const unmuteBtn = Array.from(host.querySelectorAll('button')).find((b) =>
      b.textContent?.includes('取消静音'),
    );
    expect(unmuteBtn).toBeDefined();
    expect(unmuteBtn?.disabled).toBe(true);
    expect(applySpy).not.toHaveBeenCalled();
  });

  it('Monitor 预设下扫频不展示自动直通且不调用 applyPeqBands 污染为 CustomPeq', async () => {
    setOnlineV2Full({ eqPreset: 'Monitor' });
    const applySpy = vi.spyOn(deviceStore, 'applyPeqBands').mockResolvedValue(true);
    captureSpy.mockResolvedValue({
      points: [{ freqHz: 100, splDb: 80 }],
      csvText: '100, 80',
      peakInputDbfs: -6,
      clippingDetected: false,
      estimatedLatencyMs: 5,
      snrEstimateDb: 50,
      sampleRateHz: 48_000,
    });
    const onMeasured = vi.fn();

    instance = mount(RoomSweepPanel, { target: host, props: { onMeasured } });
    flushSync();

    expect(host.textContent ?? '').not.toContain('扫频期间将自动临时直通');

    host.querySelector<HTMLButtonElement>('button')?.click();
    await flushAsync();
    expect(applySpy).not.toHaveBeenCalled();
    expect(onMeasured).toHaveBeenCalledTimes(1);
    expect(deviceStore.snapshot.eqPreset).toBe('Monitor');
  });

  it('applyPeqBands 等待期间取消扫频时直接早退不启动 captureRoomLogSweep 且恢复 PEQ', async () => {
    setOnlineV2Full({ eqPreset: 'CustomPeq' });
    let resolveBypass!: (val: boolean) => void;
    const bypassPromise = new Promise<boolean>((resolve) => {
      resolveBypass = resolve;
    });
    const applySpy = vi
      .spyOn(deviceStore, 'applyPeqBands')
      .mockReturnValueOnce(bypassPromise)
      .mockResolvedValueOnce(true);

    instance = mount(RoomSweepPanel, { target: host, props: { onMeasured: () => {} } });
    host.querySelector<HTMLButtonElement>('button')?.click();
    await flushAsync();
    expect(applySpy).toHaveBeenCalledTimes(1);

    // 取消按钮已渲染 -> 在 applyPeqBands 尚未返回时点击取消
    host.querySelector<HTMLButtonElement>('button')?.click();
    flushSync();

    resolveBypass(true);
    await flushAsync();

    expect(captureSpy).not.toHaveBeenCalled();
    expect(applySpy).toHaveBeenCalledTimes(2); // 恢复原 PEQ
  });
});

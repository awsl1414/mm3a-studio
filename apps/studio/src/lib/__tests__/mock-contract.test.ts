// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { createFlatPeqBands } from '../constants';
import { MockStudioTransport } from '../mock-transport';
import type { PeqBand, StorageChangedEventDto, StoragePeqProfileDto } from '../types';

describe('MockStudioTransport W96/W97 契约与 Rust 后端对齐回归', () => {
  it('切换内置预设（Monitor/Cinema/Game/Music）不覆写 CustomPeq 频段与 preGainDb', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const customBands: PeqBand[] = createFlatPeqBands().map((band, idx) =>
      idx === 1 ? { ...band, freq_hz: 155, q: 1.8, gain_db: -3.2, filter_type: 'Peaking' } : band,
    );
    const written = await mock.applyPeqBands(customBands, -2.4, true);
    expect(written.eqPreset).toBe('CustomPeq');
    expect(written.preGainDb).toBe(-2.4);

    for (const preset of ['Monitor', 'Cinema', 'Game', 'Music'] as const) {
      const snap = await mock.setEqPreset(preset);
      expect(snap.eqPreset).toBe(preset);
      expect(snap.peqBands[1]).toEqual(customBands[1]);
      expect(snap.preGainDb).toBe(-2.4);
    }

    const back = await mock.setEqPreset('CustomPeq');
    expect(back.eqPreset).toBe('CustomPeq');
    expect(back.peqBands[1]).toEqual(customBands[1]);
    expect(back.preGainDb).toBe(-2.4);
  });

  it('applyPeqBands 对齐 Rust normalize_display_peq_bands：裁掉索引 >= 8 的尾部 Off，保留真实扩展段', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const padded8: PeqBand[] = [
      ...createFlatPeqBands().map((band, idx) =>
        idx === 0 ? { ...band, gain_db: 1.5, filter_type: 'Peaking' as const } : band,
      ),
      ...Array.from({ length: 10 }, (_, offset) => ({
        index: 8 + offset,
        freq_hz: 1_000,
        q: 1.0,
        gain_db: 0,
        filter_type: 'Off' as const,
      })),
    ];

    const snap8 = await mock.applyPeqBands(padded8, -1.5, true);
    expect(snap8.peqBands).toHaveLength(8);
    expect(snap8.peqBands[0]?.gain_db).toBe(1.5);

    const active12 = padded8.map((band, idx) =>
      idx === 11
        ? { ...band, freq_hz: 3_200, q: 1.6, gain_db: -2.0, filter_type: 'Peaking' as const }
        : band,
    );
    const snap12 = await mock.applyPeqBands(active12, -2.0, false);
    expect(snap12.peqBands).toHaveLength(12);
    expect(snap12.peqBands[11]?.freq_hz).toBe(3_200);
  });

  it('setPeqBand 校验 Off 段的非有限 Q/gain，并裁掉尾段 Off 占位', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    await expect(
      mock.setPeqBand({
        index: 0,
        freq_hz: 1_000,
        q: Number.NaN,
        gain_db: 0,
        filter_type: 'Off',
      }),
    ).rejects.toMatchObject({
      code: 'INVALID_ARGS',
      details: { reason: 'peq_q_out_of_range' },
    });

    const snap = await mock.setPeqBand({
      index: 12,
      freq_hz: 1_000,
      q: 1.0,
      gain_db: 0,
      filter_type: 'Off',
    });
    expect(snap.peqBands).toHaveLength(8);
  });

  it('exportApoText 复用 serializeBandsToApoText 并严格拦截正 preGainDb', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const bands: PeqBand[] = [
      { index: 0, freq_hz: 120, q: 1.4, gain_db: -2.5, filter_type: 'Peaking' },
      { index: 1, freq_hz: 1_000, q: 1.0, gain_db: 0, filter_type: 'Off' },
    ];
    const apo = await mock.exportApoText(bands, -1.5);
    expect(apo).toContain('Preamp: -1.5 dB');
    expect(apo).toContain('Filter 1: ON PK Fc 120 Hz Gain -2.5 dB Q 1.400');
    expect(apo).toContain('# Bypassed Band 2: OFF');

    await expect(mock.exportApoText(bands, 1.0)).rejects.toMatchObject({
      code: 'INVALID_ARGS',
      details: { reason: 'pre_gain_out_of_range' },
    });
  });

  it('Quick PEQ 存储 upsert/reorder 触发 peq_profiles 变更事件并支持退订', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const events: StorageChangedEventDto[] = [];
    const unsub = await mock.subscribeStorageChanged((ev) => events.push(ev));

    const profile: StoragePeqProfileDto = {
      id: 'qp-1',
      kind: 'quick_peq',
      name: 'Nearfield',
      sourceKind: 'custom',
      sourceId: null,
      bandCount: 8,
      preGainDb: -1.0,
      bands: createFlatPeqBands().map((b) => ({
        index: b.index,
        freqHz: b.freq_hz,
        q: b.q,
        gainDb: b.gain_db,
        filterType: b.filter_type,
        enabled: true,
      })),
      tags: [],
      sortOrder: 0,
      isPinnedConsole: true,
      createdAt: 100,
      updatedAt: 100,
    };
    await mock.storageUpsertPeqProfile(profile);
    await mock.storageReorderPeqProfiles(['qp-1']);
    expect(events).toEqual([{ domain: 'peq_profiles', key: 'qp-1' }, { domain: 'peq_profiles' }]);

    unsub();
    await mock.storageDeletePeqProfile('qp-1');
    expect(events).toHaveLength(2);
  });
});

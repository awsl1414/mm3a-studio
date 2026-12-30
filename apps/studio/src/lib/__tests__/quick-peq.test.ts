import { beforeEach, describe, expect, it } from 'vitest';
import { createFlatPeqBands, PEQ_LIMITS } from '../constants';
import { MM3A_CURATED_PRESETS } from '../mm3a-peq-presets';
import { MockStudioTransport } from '../mock-transport';
import {
  countActiveQuickPeqBands,
  isQuickPeqMatchingHardware,
  QUICK_PEQ_MAX_ITEMS,
  QuickPeqStore,
} from '../stores/quick-peq.svelte';
import type { CommunityPresetRemoteDto, PeqBand } from '../types';

function makeCommunityPreset(
  overrides: Partial<CommunityPresetRemoteDto> = {},
): CommunityPresetRemoteDto {
  const bands: PeqBand[] = createFlatPeqBands().map((b, idx) =>
    idx === 0
      ? { ...b, freq_hz: 160, gain_db: -3.0, q: 2.0, filter_type: 'Peaking' }
      : idx === 1
        ? { ...b, freq_hz: 2400, gain_db: 2.5, q: 1.4, filter_type: 'Peaking' }
        : { ...b, filter_type: 'Off' },
  );
  return {
    id: 'comm-preset-1',
    title: 'Desk Vocal Studio',
    summary: 'Balanced nearfield vocal curve',
    tag: 'Vocal',
    tags: ['Vocal', 'Nearfield'],
    author: 'tester',
    region: 'cn',
    downloads: 420,
    likes: 88,
    liked: false,
    favoritesCount: 35,
    favorited: true,
    commentsCount: 5,
    isFeatured: false,
    verified: true,
    bands,
    preGainDb: -1.0,
    ...overrides,
  };
}

describe('QuickPeqStore 主控台可编辑快捷调音配置', () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it('支持 CRUD、参数规范化、非正前置余量钳位、重名拦截与上限约束', () => {
    const store = new QuickPeqStore();
    expect(store.profiles).toHaveLength(0);
    expect(store.canAddMore).toBe(true);

    // 空白名称拒绝
    const emptyRes = store.add({
      name: '   ',
      bands: createFlatPeqBands(),
      preGainDb: 0,
    });
    expect(emptyRes).toEqual({ ok: false, reason: 'empty_name' });

    // 正值 preGainDb 自动钳位至 <= 0，且超过 8 段时优先保留已启用非 Off 的前 8 段
    const extendedBands = Array.from({ length: 10 }, (_, idx) => ({
      index: idx,
      freq_hz: 60 + idx * 200,
      q: 1.2,
      gain_db: idx === 0 ? 3.5 : -1.0,
      filter_type: (idx === 1 ? 'Off' : 'Peaking') as PeqBand['filter_type'],
      enabled: idx !== 2,
    }));
    const added = store.add({
      name: '  深夜书桌  ',
      bands: extendedBands,
      preGainDb: 4.5,
    });
    expect(added.ok).toBe(true);
    if (!added.ok) return;

    expect(added.profile.name).toBe('深夜书桌');
    expect(added.profile.preGainDb).toBeLessThanOrEqual(0);
    expect(added.profile.bands).toHaveLength(PEQ_LIMITS.BAND_COUNT);
    expect(added.profile.bands.map((b) => b.index)).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
    expect(countActiveQuickPeqBands(added.profile)).toBe(8);

    // 同名（忽略大小写）新增拦截
    const dup = store.add({
      name: '深夜书桌',
      bands: createFlatPeqBands(),
      preGainDb: 0,
    });
    expect(dup).toEqual({ ok: false, reason: 'duplicate_name' });

    // 重命名成功与空名/重名拦截
    const second = store.add({
      name: 'Reference Flat',
      bands: createFlatPeqBands(),
      preGainDb: -0.5,
    });
    expect(second.ok).toBe(true);
    if (!second.ok) return;

    expect(store.rename(second.profile.id, '深夜书桌')).toEqual({
      ok: false,
      reason: 'duplicate_name',
    });
    expect(store.rename(second.profile.id, '  ')).toEqual({
      ok: false,
      reason: 'empty_name',
    });
    const renamed = store.rename(second.profile.id, '监听参考');
    expect(renamed.ok).toBe(true);
    expect(store.findById(second.profile.id)?.name).toBe('监听参考');

    // 更新调音参数并钳位 preGainDb
    const updated = store.updateTuning(second.profile.id, createFlatPeqBands(), 2.0);
    expect(updated.ok).toBe(true);
    expect(store.findById(second.profile.id)?.preGainDb).toBe(0);

    // 填满上限 QUICK_PEQ_MAX_ITEMS 后拒绝继续新增
    for (let i = store.count; i < QUICK_PEQ_MAX_ITEMS; i++) {
      const res = store.add({
        name: `Profile #${i + 1}`,
        bands: createFlatPeqBands(),
        preGainDb: -1,
      });
      expect(res.ok).toBe(true);
    }
    expect(store.canAddMore).toBe(false);
    expect(
      store.add({
        name: 'Overflow Profile',
        bands: createFlatPeqBands(),
        preGainDb: 0,
      }),
    ).toEqual({ ok: false, reason: 'limit_reached' });

    // 删除后可重新释放配额
    expect(store.remove(added.profile.id)).toBe(true);
    expect(store.count).toBe(QUICK_PEQ_MAX_ITEMS - 1);
    expect(store.canAddMore).toBe(true);
  });

  it('支持上下调整排序并安全忽略越界移动', () => {
    const store = new QuickPeqStore();
    const a = store.add({ name: 'Alpha', bands: createFlatPeqBands(), preGainDb: 0 });
    const b = store.add({ name: 'Beta', bands: createFlatPeqBands(), preGainDb: 0 });
    const c = store.add({ name: 'Gamma', bands: createFlatPeqBands(), preGainDb: 0 });
    if (!a.ok || !b.ok || !c.ok) throw new Error('expected profiles');

    expect(store.moveUp(a.profile.id)).toBe(false);
    expect(store.moveDown(c.profile.id)).toBe(false);

    expect(store.moveDown(a.profile.id)).toBe(true);
    expect(store.profiles.map((p) => p.name)).toEqual(['Beta', 'Alpha', 'Gamma']);

    expect(store.moveUp(c.profile.id)).toBe(true);
    expect(store.profiles.map((p) => p.name)).toEqual(['Beta', 'Gamma', 'Alpha']);
  });

  it('支持从 MM3A 专属预设与社区预设一键固定、去重与取消固定，并自动补足防削波余量', () => {
    const store = new QuickPeqStore();
    const curated = MM3A_CURATED_PRESETS[0];

    const firstPin = store.pinFromCuratedPreset(curated, '桌面极简 2 段修正');
    expect(firstPin.ok).toBe(true);
    if (firstPin.ok) {
      expect(firstPin.alreadyPinned).toBe(false);
    }
    expect(store.isCuratedPresetPinned(curated.id)).toBe(true);

    // 重复固定同一专属预设直接幂等返回，不产生重复项
    const secondPin = store.pinFromCuratedPreset(curated, '桌面极简 2 段修正');
    expect(secondPin.ok).toBe(true);
    if (secondPin.ok) {
      expect(secondPin.alreadyPinned).toBe(true);
    }
    expect(store.count).toBe(1);

    // 社区预设（带 +2.5 dB 增益但原 preGainDb=0）固定时自动计算防削波余量 <= -2.0 dB
    const commPreset = makeCommunityPreset({ preGainDb: 0 });
    // 先占用同名自定义配置，验证自动重名消歧
    store.add({
      name: commPreset.title,
      bands: createFlatPeqBands(),
      preGainDb: 0,
    });
    const commPin = store.pinFromCommunityPreset(commPreset, 48_000);
    expect(commPin.ok).toBe(true);
    if (commPin.ok) {
      expect(commPin.profile.name).toBe(`${commPreset.title} (2)`);
      expect(commPin.profile.preGainDb).toBeLessThanOrEqual(-2.0);
    }
    expect(store.isCommunityPresetPinned(commPreset.id)).toBe(true);

    // 重复固定社区预设不重复追加
    const commPinAgain = store.pinFromCommunityPreset(commPreset, 48_000);
    expect(commPinAgain.ok).toBe(true);
    if (commPinAgain.ok) {
      expect(commPinAgain.alreadyPinned).toBe(true);
    }
    expect(store.count).toBe(3);

    // 按来源取消固定
    expect(store.unpinBySource('community', commPreset.id)).toBe(true);
    expect(store.isCommunityPresetPinned(commPreset.id)).toBe(false);
    expect(store.unpinBySource('curated', curated.id)).toBe(true);
    expect(store.isCuratedPresetPinned(curated.id)).toBe(false);
  });

  it('支持宿主 L2 SQLite 持久化恢复、跨窗口 storage-changed 实时同步与硬件匹配检测', async () => {
    const transport = new MockStudioTransport('V2Full');
    const storeA = new QuickPeqStore();
    await storeA.attachTransport(transport);
    const curated = MM3A_CURATED_PRESETS[2];
    const pinned = storeA.pinFromCuratedPreset(curated, '单元稳态均衡参考');
    expect(pinned.ok).toBe(true);
    if (!pinned.ok) return;
    await Promise.resolve();

    // 校验硬件匹配判定
    expect(isQuickPeqMatchingHardware(pinned.profile, curated.bands, curated.preGainDb)).toBe(true);
    expect(isQuickPeqMatchingHardware(pinned.profile, createFlatPeqBands(), 0)).toBe(false);

    // 重新实例化连接同一宿主后完整恢复
    const storeB = new QuickPeqStore();
    await storeB.attachTransport(transport);
    expect(storeB.profiles).toHaveLength(1);
    expect(storeB.profiles[0]?.name).toBe('单元稳态均衡参考');
    expect(storeB.isCuratedPresetPinned(curated.id)).toBe(true);

    // 跨窗口经 studio://storage-changed 自动同步最新列表
    storeA.add({ name: 'Cross Window Profile', bands: createFlatPeqBands(), preGainDb: -1.5 });
    await new Promise((r) => setTimeout(r, 10));
    expect(storeB.profiles.map((p) => p.name)).toEqual([
      '单元稳态均衡参考',
      'Cross Window Profile',
    ]);
    storeA.destroy();
    storeB.destroy();
  });
});

import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import CommunityPresetCard from '../../components/eq/CommunityPresetCard.svelte';
import TrayApp from '../../TrayApp.svelte';
import { createDisconnectedSnapshot, createFlatPeqBands, PEQ_LIMITS } from '../constants';
import { enUS, formatActionNotice, zhCN } from '../i18n';
import { MM3A_CURATED_PRESETS } from '../mm3a-peq-presets';
import { MockStudioTransport } from '../mock-transport';
import { deviceStore, i18nStore, quickPeqStore, toastStore, unmountStudioStores } from '../stores';
import {
  countActiveQuickPeqBands,
  isQuickPeqMatchingHardware,
  isQuickPeqProfileActive,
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
    authorAvatarUrl: null,
    authorAvatarDataUrl: null,
    createdAt: null,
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

  it('QuickPeqStore.applyProfile 与 syncFromHardwareSnapshot 统一处理写入、离线回退与跨窗状态收敛', async () => {
    const applyPeqBands = vi.fn().mockResolvedValue(true);
    const onNotice = vi.fn();
    let writable = true;

    const store = new QuickPeqStore({
      canWritePeqHardware: () => writable,
      getSampleRateHz: () => 48_000,
      getPersistMode: () => 'persistent',
      applyPeqBands,
      onNotice,
    });

    const addedA = store.add({
      name: '低频修饰',
      bands: createFlatPeqBands().map((b, i) =>
        i === 0 ? { ...b, freq_hz: 90, gain_db: 4.0, q: 1.2, filter_type: 'Peaking' } : b,
      ),
      preGainDb: 0,
    });
    const addedB = store.add({
      name: '人声突出',
      bands: createFlatPeqBands().map((b, i) =>
        i === 2 ? { ...b, freq_hz: 2_500, gain_db: 3.0, q: 1.5, filter_type: 'Peaking' } : b,
      ),
      preGainDb: -3.5,
    });
    if (!addedA.ok || !addedB.ok) throw new Error('expected profiles');

    // 在线可写：自动叠加防削波余量并写入，设置 activeProfileId
    const applied = await store.applyProfile(addedA.profile);
    expect(applied).toBe(true);
    expect(applyPeqBands).toHaveBeenCalledTimes(1);
    const [writtenBands, writtenPreGain, writtenPersist] = applyPeqBands.mock.calls[0];
    expect(writtenPreGain).toBeLessThan(0);
    expect(writtenPersist).toBe(true);
    expect(store.activeProfileId).toBe(addedA.profile.id);
    expect(onNotice).toHaveBeenCalledWith({ kind: 'eq_preset_applied', preset: 'CustomPeq' });

    // 同频段但 preGain 被防削波下调后的硬件快照仍保留 activeProfileId
    store.syncFromHardwareSnapshot('CustomPeq', writtenBands, writtenPreGain);
    expect(store.activeProfileId).toBe(addedA.profile.id);

    // 另一窗口写入不同曲线 -> 清空陈旧 activeProfileId，避免新旧两项同时高亮
    store.syncFromHardwareSnapshot('CustomPeq', addedB.profile.bands, addedB.profile.preGainDb);
    expect(store.activeProfileId).toBeNull();

    // 切回原厂预设 -> 清空 activeProfileId
    store.setActiveProfileId(addedB.profile.id);
    store.syncFromHardwareSnapshot('Monitor', addedB.profile.bands, addedB.profile.preGainDb);
    expect(store.activeProfileId).toBeNull();

    // 离线或不可写 -> 不伪造写入，走 onUnavailable 回退
    writable = false;
    const onUnavailable = vi.fn();
    const fallbackRes = await store.applyProfile(addedB.profile, onUnavailable);
    expect(fallbackRes).toBe(false);
    expect(applyPeqBands).toHaveBeenCalledTimes(1);
    expect(onUnavailable).toHaveBeenCalledWith(addedB.profile);
  });

  it('QuickPeqStore.applyProfile 拦截 OTA 锁定与超段数方案，并兼容 18 段槽内 <=8 有效段方案下发至 8 段固件', async () => {
    const applyPeqBands = vi.fn().mockResolvedValue(true);
    let otaLocked = false;
    let hwBandLimit = 8;

    const store = new QuickPeqStore({
      getHardwareBandLimit: () => hwBandLimit,
      canWritePeqHardware: () => true,
      isOtaLocked: () => otaLocked,
      getSampleRateHz: () => 48_000,
      getPersistMode: () => 'persistent',
      applyPeqBands,
    });

    // 在 18 段固件下保存 1 套仅含 6 段有效（含索引 10 高位有效段）与 1 套含 10 段有效的方案
    hwBandLimit = 18;
    const sparse18Bands: PeqBand[] = Array.from({ length: 18 }, (_, index) => ({
      index,
      freq_hz: 100 + index * 150,
      q: 1.2,
      gain_db: index < 5 || index === 10 ? -1.5 : 0,
      filter_type: index < 5 || index === 10 ? 'Peaking' : 'Off',
    }));
    const dense18Bands: PeqBand[] = Array.from({ length: 18 }, (_, index) => ({
      index,
      freq_hz: 80 + index * 120,
      q: 1.4,
      gain_db: index < 10 ? -1.2 : 0,
      filter_type: index < 10 ? 'Peaking' : 'Off',
    }));

    const sparseRes = store.add({ name: '稀疏 6 段', bands: sparse18Bands, preGainDb: -1.0 });
    const denseRes = store.add({ name: '10 段扩展', bands: dense18Bands, preGainDb: -1.5 });
    if (!sparseRes.ok || !denseRes.ok) throw new Error('expected profiles');
    expect(sparseRes.profile.bands).toHaveLength(18);

    // 切回 8 段固件（如原厂 1.2.5 / v2-lite）
    hwBandLimit = 8;

    // 1. 仅 6 段有效的 18 槽方案自动压缩为 8 段合法载荷写入，且硬件对账仍保持匹配
    const okSparse = await store.applyProfile(sparseRes.profile);
    expect(okSparse).toBe(true);
    expect(applyPeqBands).toHaveBeenCalledTimes(1);
    const [writtenSparseBands, writtenSparsePreGain] = applyPeqBands.mock.calls[0];
    expect(writtenSparseBands).toHaveLength(8);
    expect(
      isQuickPeqMatchingHardware(sparseRes.profile, writtenSparseBands, writtenSparsePreGain),
    ).toBe(true);

    // 2. 10 段有效方案超出 8 段上限 -> 阻断下发，不向 8 段设备发送非法 18 段载荷
    const onUnavailable = vi.fn();
    const okDense = await store.applyProfile(denseRes.profile, onUnavailable);
    expect(okDense).toBe(false);
    expect(applyPeqBands).toHaveBeenCalledTimes(1);
    expect(store.lastError?.message).toContain('exceeding current 8-band hardware limit');
    expect(onUnavailable).toHaveBeenCalledWith(denseRes.profile);

    // 3. OTA 锁定时直接阻断，既不写入硬件也不触发回退跳转
    otaLocked = true;
    onUnavailable.mockClear();
    const okWhileOta = await store.applyProfile(sparseRes.profile, onUnavailable);
    expect(okWhileOta).toBe(false);
    expect(applyPeqBands).toHaveBeenCalledTimes(1);
    expect(onUnavailable).not.toHaveBeenCalled();
  });

  it('重启软件后仅凭硬件回读的 8/18 段曲线与预增益即可自动匹配并高亮已固定社区调音', () => {
    const store = new QuickPeqStore({ getHardwareBandLimit: () => 8 });
    const communityPreset = makeCommunityPreset({
      id: 'comm-clarity-1',
      title: '中低频修正 清透向调音',
      preGainDb: -1.3,
      bands: [
        { index: 0, freq_hz: 62, q: 1.2, gain_db: -2.0, filter_type: 'Peaking' },
        { index: 1, freq_hz: 150, q: 1.5, gain_db: -2.5, filter_type: 'Peaking' },
        { index: 2, freq_hz: 300, q: 1.1, gain_db: -1.0, filter_type: 'Peaking' },
        { index: 3, freq_hz: 800, q: 1.0, gain_db: 0.0, filter_type: 'Peaking' },
        { index: 4, freq_hz: 2_000, q: 1.3, gain_db: 1.3, filter_type: 'Peaking' },
        { index: 5, freq_hz: 4_500, q: 1.2, gain_db: 0.0, filter_type: 'Peaking' },
        { index: 6, freq_hz: 8_000, q: 1.0, gain_db: 0.0, filter_type: 'Peaking' },
        { index: 7, freq_hz: 12_000, q: 0.9, gain_db: 0.0, filter_type: 'Peaking' },
      ],
    });
    const pinned = store.pinFromCommunityPreset(communityPreset, 48_000);
    expect(pinned.ok).toBe(true);
    if (!pinned.ok) return;
    expect(pinned.profile.preGainDb).toBeCloseTo(-1.3, 1);

    // 模拟冷重启：activeProfileId 为 null，仅由硬件回读的 8 段（或 18 段尾段 Off）与 -1.3 dB 自动高亮
    expect(store.activeProfileId).toBeNull();
    expect(
      isQuickPeqProfileActive(pinned.profile, {
        isOnline: true,
        eqPreset: 'CustomPeq',
        activeProfileId: null,
        hardwareBands: communityPreset.bands,
        hardwarePreGainDb: pinned.profile.preGainDb,
      }),
    ).toBe(true);

    const hw18WithTrailingOff: PeqBand[] = [
      ...communityPreset.bands,
      ...Array.from({ length: 10 }, (_, idx) => ({
        index: 8 + idx,
        freq_hz: 1_000,
        q: 1.0,
        gain_db: 0,
        filter_type: 'Off' as const,
      })),
    ];
    expect(
      isQuickPeqProfileActive(pinned.profile, {
        isOnline: true,
        eqPreset: 'CustomPeq',
        activeProfileId: null,
        hardwareBands: hw18WithTrailingOff,
        hardwarePreGainDb: pinned.profile.preGainDb,
      }),
    ).toBe(true);

    // 若设备处于内置 Monitor 预设，则绝不误亮快捷 PEQ 胶囊
    expect(
      isQuickPeqProfileActive(pinned.profile, {
        isOnline: true,
        eqPreset: 'Monitor',
        activeProfileId: null,
        hardwareBands: communityPreset.bands,
        hardwarePreGainDb: -1.3,
      }),
    ).toBe(false);

    // 显式指定 activeProfileId 时，曲线相同的另一配置不得同时误亮
    const twinA = store.add({
      name: '曲线副本 A',
      bands: communityPreset.bands,
      preGainDb: -1.3,
    });
    const twinB = store.add({
      name: '曲线副本 B',
      bands: communityPreset.bands,
      preGainDb: -1.3,
    });
    if (!twinA.ok || !twinB.ok) throw new Error('expected twin profiles');
    expect(
      isQuickPeqProfileActive(twinA.profile, {
        isOnline: true,
        eqPreset: 'CustomPeq',
        activeProfileId: twinB.profile.id,
        hardwareBands: communityPreset.bands,
        hardwarePreGainDb: -1.3,
      }),
    ).toBe(false);
    expect(
      isQuickPeqProfileActive(twinB.profile, {
        isOnline: true,
        eqPreset: 'CustomPeq',
        activeProfileId: twinB.profile.id,
        hardwareBands: communityPreset.bands,
        hardwarePreGainDb: -1.3,
      }),
    ).toBe(true);

    // 固定 2 段精选预设（尾段为原厂 1000Hz/Q0.75/0dB 安全旁路占位）仍准确统计为 2 段而非 8 段
    const curated2b = MM3A_CURATED_PRESETS[0];
    const pinnedCurated = store.pinFromCuratedPreset(curated2b, '桌面极简 2 段');
    expect(pinnedCurated.ok).toBe(true);
    if (pinnedCurated.ok) {
      expect(countActiveQuickPeqBands(pinnedCurated.profile)).toBe(curated2b.activeBandCount);
    }
  });
});

describe('托盘浮窗「我的快捷调音」跨窗同步与社区固定轻提示', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    window.localStorage.clear();
    i18nStore.setLocale('zh-CN');
    toastStore.clear();
    quickPeqStore.clearAll();
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    unmountStudioStores();
    toastStore.clear();
    vi.restoreAllMocks();
    host.remove();
  });

  it('TrayApp 挂载后自动同步跨窗固定调音，支持一键切换、原厂预设清空高亮与离线跳转', async () => {
    const transport = new MockStudioTransport('V2Full');
    vi.spyOn(deviceStore, 'init').mockImplementation(async () => {
      // 直接以当前 MockTransport 注入 deviceStore，模拟桌面托盘浮窗完整水合链路
      const inner = transport;
      const snap = await inner.getStudioSnapshot();
      deviceStore.snapshot = snap;
      deviceStore.hydrated = true;
      return inner;
    });
    const applyPeqSpy = vi
      .spyOn(deviceStore, 'applyPeqBands')
      .mockImplementation(async (bands, preGainDb, persist = true) => {
        const nextSnap = await transport.applyPeqBands(bands, preGainDb, persist);
        deviceStore.snapshot = nextSnap;
        return true;
      });
    const setEqPresetSpy = vi
      .spyOn(deviceStore, 'setEqPreset')
      .mockImplementation(async (preset) => {
        const nextSnap = await transport.setEqPreset(preset);
        deviceStore.snapshot = nextSnap;
      });
    const focusTabSpy = vi.spyOn(deviceStore, 'focusMainWindowTab').mockResolvedValue(undefined);

    instance = mount(TrayApp, { target: host });

    // 空态展示轻量引导按钮，点击直达主控台 console
    await vi.waitFor(() => {
      expect(host.querySelector('[data-testid="tray-quick-peq-empty-btn"]')).not.toBeNull();
    });
    const emptyBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="tray-quick-peq-empty-btn"]',
    );
    emptyBtn?.click();
    expect(focusTabSpy).toHaveBeenCalledWith('console');

    // 模拟主窗在社区点击「固定到主控台」写入 SQLite -> 触发 studio://storage-changed -> 托盘浮窗实时出现
    const mainQuickPeq = new QuickPeqStore();
    await mainQuickPeq.attachTransport(transport);
    const commPreset = makeCommunityPreset({ id: 'comm-sync-1', title: '清透书桌人声' });
    const pinRes = mainQuickPeq.pinFromCommunityPreset(commPreset, 48_000);
    expect(pinRes.ok).toBe(true);

    await vi.waitFor(() => {
      const items = host.querySelectorAll<HTMLButtonElement>('[data-testid="tray-quick-peq-item"]');
      expect(items).toHaveLength(1);
      expect(items[0]?.textContent?.trim()).toBe('清透书桌人声');
    });

    // 点击快捷调音胶囊 -> 写入真实硬件、高亮当前项并展示 PEQ 徽章
    const itemBtn = host.querySelector<HTMLButtonElement>('[data-testid="tray-quick-peq-item"]');
    expect(itemBtn?.title).toContain('清透书桌人声');
    itemBtn?.click();
    await vi.waitFor(() => {
      expect(applyPeqSpy).toHaveBeenCalledTimes(1);
      expect(itemBtn?.getAttribute('aria-pressed')).toBe('true');
      expect(host.querySelector('[data-testid="tray-custom-peq-badge"]')).not.toBeNull();
    });

    // 点击右上角「管理」按钮 -> 聚焦主控台 console
    focusTabSpy.mockClear();
    const manageBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="tray-quick-peq-manage-btn"]',
    );
    manageBtn?.click();
    expect(focusTabSpy).toHaveBeenCalledWith('console');

    // 切回原厂 4 档预设 -> 同步清空 activeProfileId 并取消自定义胶囊高亮
    const eqRadios = host.querySelectorAll<HTMLButtonElement>(
      '[data-liquid-segment-slot="tray-eq-presets"] [role="radio"]',
    );
    expect(eqRadios.length).toBe(4);
    eqRadios[0]?.click();
    await vi.waitFor(() => {
      expect(setEqPresetSpy).toHaveBeenCalledWith('Monitor');
      expect(quickPeqStore.activeProfileId).toBeNull();
      expect(itemBtn?.getAttribute('aria-pressed')).toBe('false');
    });

    // 离线态下点击快捷调音不伪造写入，改为显示克制提示并跳转主控台调音台
    focusTabSpy.mockClear();
    applyPeqSpy.mockClear();
    deviceStore.snapshot = createDisconnectedSnapshot();
    flushSync();
    expect(host.querySelector('[data-testid="tray-quick-peq-offline-hint"]')).not.toBeNull();
    itemBtn?.click();
    await vi.waitFor(() => {
      expect(applyPeqSpy).not.toHaveBeenCalled();
      expect(focusTabSpy).toHaveBeenCalledWith('eq_community');
    });

    mainQuickPeq.destroy();
  });

  it('CommunityPresetCard 固定与取消固定均发出克制双语轻提示，无感叹号', () => {
    const preset = makeCommunityPreset({ id: 'comm-toast-1', title: '深夜低频修饰' });
    const notifySpy = vi.spyOn(deviceStore, 'notify');

    instance = mount(CommunityPresetCard, {
      target: host,
      props: {
        preset,
        onPreview: vi.fn(),
        onWrite: vi.fn(),
        onToggleLike: vi.fn(),
        onToggleFavorite: vi.fn(),
      },
    });

    const pinBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="community-preset-pin-btn"]',
    );
    expect(pinBtn).not.toBeNull();
    expect(pinBtn?.title).toBe(zhCN.eq.community.pinToConsoleTooltip);

    // 首次点击固定 -> 发出 quick_peq_pinned 提示
    pinBtn?.click();
    flushSync();
    expect(notifySpy).toHaveBeenCalledWith({
      kind: 'quick_peq_pinned',
      title: '深夜低频修饰',
    });
    expect(pinBtn?.getAttribute('aria-pressed')).toBe('true');
    expect(pinBtn?.title).toBe(zhCN.eq.community.pinnedToConsoleTooltip);

    // 再次点击取消固定 -> 发出 quick_peq_unpinned 提示
    pinBtn?.click();
    flushSync();
    expect(notifySpy).toHaveBeenCalledWith({
      kind: 'quick_peq_unpinned',
      title: '深夜低频修饰',
    });
    expect(pinBtn?.getAttribute('aria-pressed')).toBe('false');

    // 验证中英双语提示内容清晰克制且不含感叹号
    const zhPinned = formatActionNotice({ kind: 'quick_peq_pinned', title: 'Vocal' }, zhCN);
    const enPinned = formatActionNotice({ kind: 'quick_peq_pinned', title: 'Vocal' }, enUS);
    const zhUnpinned = formatActionNotice({ kind: 'quick_peq_unpinned', title: 'Vocal' }, zhCN);
    const enUnpinned = formatActionNotice({ kind: 'quick_peq_unpinned', title: 'Vocal' }, enUS);
    expect(zhPinned).toBe('已固定「Vocal」到主控台与托盘浮窗');
    expect(enPinned).toBe('Pinned "Vocal" to Console and Tray');
    expect(zhUnpinned).toBe('已取消固定「Vocal」');
    expect(enUnpinned).toBe('Unpinned "Vocal"');
    for (const text of [zhPinned, enPinned, zhUnpinned, enUnpinned]) {
      expect(text).not.toMatch(/[!！]/);
    }
  });

  it('storageUpsertPeqProfile 失败时暴露结构化错误并回滚列表，moveUp + rename 按序串行落盘', async () => {
    const transport = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const store = new QuickPeqStore();
    await store.attachTransport(transport);

    const addedA = store.add({ name: 'Alpha', bands: createFlatPeqBands(), preGainDb: -1 });
    const addedB = store.add({ name: 'Beta', bands: createFlatPeqBands(), preGainDb: -2 });
    expect(addedA.ok && addedB.ok).toBe(true);
    await store.flushWrites();
    if (!addedA.ok || !addedB.ok) return;

    // 1. 模拟 storageUpsertPeqProfile 拒绝错误：暴露 lastError 并回滚至已持久化真值
    const upsertSpy = vi
      .spyOn(transport, 'storageUpsertPeqProfile')
      .mockRejectedValueOnce(new Error('sqlite busy'));
    const failRes = store.rename(addedA.profile.id, 'Alpha Broken');
    expect(failRes.ok).toBe(true);
    await store.flushWrites();

    expect(store.lastError?.message).toContain('sqlite busy');
    expect(store.findById(addedA.profile.id)?.name).toBe('Alpha');

    // 2. 快速连续 moveUp + rename：reorder 必须严格先于 upsert 完成，不发生乱序覆盖
    const order: string[] = [];
    const reorderGate: { release: (() => void) | null } = { release: null };
    vi.spyOn(transport, 'storageReorderPeqProfiles').mockImplementation(async (ids) => {
      order.push('reorder:start');
      await new Promise<void>((resolve) => {
        reorderGate.release = resolve;
      });
      order.push(`reorder:done:${ids.join(',')}`);
    });
    upsertSpy.mockImplementation(async (dto) => {
      order.push(`upsert:${dto.name}:${dto.sortOrder}`);
      return dto;
    });

    expect(store.moveUp(addedB.profile.id)).toBe(true);
    const renameRes = store.rename(addedB.profile.id, 'Beta Top');
    expect(renameRes.ok).toBe(true);

    await vi.waitFor(() => {
      expect(order).toEqual(['reorder:start']);
    });
    reorderGate.release?.();
    await store.flushWrites();

    expect(order).toEqual([
      'reorder:start',
      `reorder:done:${addedB.profile.id},${addedA.profile.id}`,
      'upsert:Beta Top:0',
    ]);
    expect(store.profiles.map((p) => p.name)).toEqual(['Beta Top', 'Alpha']);
    expect(store.lastError).toBeNull();
    store.destroy();
  });
});

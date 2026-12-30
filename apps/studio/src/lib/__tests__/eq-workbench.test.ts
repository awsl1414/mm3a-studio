import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  MM3A_BASELINE_FR_POINTS,
  PEQ_LIMITS,
  SAMPLE_ROOM_FR_CSV,
  STANDARD_TARGET_CURVES,
} from '../constants';
import { TracingStudioTransport } from '../dev/tracing-transport';
import { MockStudioTransport } from '../mock-transport';
import {
  BYPASS_COEFFS,
  cascadeMagnitudeDb,
  computeBiquadCoeffs,
  evaluateWorkbenchCurves,
  interpolateFrCurveDb,
  parseFrequencyResponseText,
  recommendedPreGainDb,
  sampleMiniSparkline,
  serializeBandsToApoText,
} from '../peq-math';
import { DeviceStore } from '../stores/device.svelte';
import { EqWorkbenchStore } from '../stores/eq-workbench.svelte';
import { LogsStore } from '../stores/logs.svelte';
import type { PeqBand, WorkspacePeqBand } from '../types';

function makeLocalStorageStub(): Storage {
  const data = new Map<string, string>();
  return {
    get length() {
      return data.size;
    },
    clear() {
      data.clear();
    },
    getItem(key: string) {
      return data.get(key) ?? null;
    },
    key(index: number) {
      return [...data.keys()][index] ?? null;
    },
    removeItem(key: string) {
      data.delete(key);
    },
    setItem(key: string, value: string) {
      data.set(key, value);
    },
  };
}

describe('PEQ 频响数学引擎扩展（N 段、归一化视图、迷你预览、FR 解析与 APO 序列化）', () => {
  it('enabled === false 的工作台频段严格视为旁路（0 dB 贡献）', () => {
    const enabledBand: WorkspacePeqBand = {
      id: 'b1',
      index: 0,
      freq_hz: 1_000,
      q: 1.4,
      gain_db: 6.0,
      filter_type: 'Peaking',
      enabled: true,
    };
    const disabledBand: WorkspacePeqBand = {
      ...enabledBand,
      id: 'b2',
      enabled: false,
    };

    expect(computeBiquadCoeffs(disabledBand, 48_000)).toEqual(BYPASS_COEFFS);
    expect(cascadeMagnitudeDb([disabledBand], 1_000, 48_000)).toBe(0);
    expect(recommendedPreGainDb([disabledBand], 48_000)).toBe(0);
    expect(cascadeMagnitudeDb([enabledBand, disabledBand], 1_000, 48_000)).toBeCloseTo(6.0, 1);
  });

  it('interpolateFrCurveDb 在对数频率轴上精确插值并安全处理乱序与越界点', () => {
    const pts = [
      { freqHz: 1_000, splDb: 64 },
      { freqHz: 100, splDb: 60 },
      { freqHz: 10_000, splDb: 58 },
    ];
    // 对数中点 sqrt(100 * 1000) ≈ 316.228 Hz 应为 62 dB
    expect(interpolateFrCurveDb(pts, Math.sqrt(100 * 1_000))).toBeCloseTo(62.0, 3);
    expect(interpolateFrCurveDb(pts, 20)).toBe(60);
    expect(interpolateFrCurveDb(pts, 20_000)).toBe(58);
    expect(interpolateFrCurveDb([], 1_000)).toBe(0);
  });

  it('evaluateWorkbenchCurves 同时支持 60 dB @ 500 Hz 绝对对齐与 0 dB 相对均衡视图', () => {
    const bands: WorkspacePeqBand[] = [
      {
        id: 'b1',
        index: 0,
        freq_hz: 1_000,
        q: 1.5,
        gain_db: 4.0,
        filter_type: 'Peaking',
        enabled: true,
      },
    ];
    const stashBands: WorkspacePeqBand[] = [
      {
        id: 's1',
        index: 0,
        freq_hz: 1_000,
        q: 1.5,
        gain_db: -3.0,
        filter_type: 'Peaking',
        enabled: true,
      },
    ];

    const abs = evaluateWorkbenchCurves({
      bands,
      originalFrPoints: MM3A_BASELINE_FR_POINTS,
      targetPoints: STANDARD_TARGET_CURVES[0].points,
      stashBands,
      selectedBandIndex: 0,
      sampleRateHz: 48_000,
      sampleCount: 120,
      normalizeMode: 'absolute',
      normalizeDb: 60,
      normalizeHz: 500,
    });

    expect(abs.freqsHz).toHaveLength(120);
    expect(abs.targetDb).toHaveLength(120);
    expect(abs.stashEqualizedDb).toHaveLength(120);
    expect(abs.selectedBandDb).toHaveLength(120);

    // 500 Hz 附近原始曲线和目标曲线都对齐到 60 dB
    const idx500 = abs.freqsHz.reduce(
      (best, f, i) => (Math.abs(f - 500) < Math.abs(abs.freqsHz[best] - 500) ? i : best),
      0,
    );
    expect(abs.originalDb[idx500]).toBeCloseTo(60, 0);
    expect(abs.targetDb?.[idx500]).toBeCloseTo(60, 0);

    // 1 kHz 处 equalizedDb - originalDb ≈ +4 dB
    const idx1k = abs.freqsHz.reduce(
      (best, f, i) => (Math.abs(f - 1_000) < Math.abs(abs.freqsHz[best] - 1_000) ? i : best),
      0,
    );
    expect(abs.equalizedDb[idx1k] - abs.originalDb[idx1k]).toBeCloseTo(4.0, 0);
    expect((abs.stashEqualizedDb?.[idx1k] ?? 0) - abs.originalDb[idx1k]).toBeCloseTo(-3.0, 0);
    expect(abs.selectedBandDb?.[idx1k]).toBeCloseTo(4.0, 0);

    // relative 模式以 0 dB 为中心展示纯均衡响应
    const rel = evaluateWorkbenchCurves({
      bands,
      originalFrPoints: MM3A_BASELINE_FR_POINTS,
      targetPoints: STANDARD_TARGET_CURVES[0].points,
      sampleRateHz: 48_000,
      sampleCount: 120,
      normalizeMode: 'relative',
      normalizeDb: 60,
      normalizeHz: 500,
    });
    expect(rel.equalizedDb[idx1k]).toBeCloseTo(rel.peqDb[idx1k], 5);
    expect(rel.originalDb[idx500]).toBeCloseTo(0, 0);
  });

  it('sampleMiniSparkline、parseFrequencyResponseText 与 serializeBandsToApoText 覆盖多段与边界安全', () => {
    const bands: WorkspacePeqBand[] = Array.from({ length: 10 }, (_, idx) => ({
      id: `band-${idx}`,
      index: idx,
      freq_hz: 60 + idx * 500,
      q: 1.4,
      gain_db: idx === 2 ? 3.5 : idx === 5 ? -2.0 : 0,
      filter_type: idx === 9 ? 'Off' : 'Peaking',
      enabled: idx !== 8,
    }));

    const spark = sampleMiniSparkline(bands, 48_000, 32);
    expect(spark.points).toHaveLength(32);
    expect(spark.points[0].x).toBe(0);
    expect(spark.points[31].x).toBe(1);
    expect(spark.maxDb).toBeGreaterThan(2.5);
    expect(spark.minDb).toBeLessThan(-1.5);

    const parsedFr = parseFrequencyResponseText(`
      # comment
      Freq, SPL
      1000, 62.0
      100, 58.0
      100, 60.0
      500\t60.5
      5, 40.0
      25000, 50.0
    `);
    expect(parsedFr).toEqual([
      { freqHz: 100, splDb: 59.0 },
      { freqHz: 500, splDb: 60.5 },
      { freqHz: 1000, splDb: 62.0 },
    ]);

    const apo = serializeBandsToApoText(bands, 3.2);
    // 正值 preamp 强制钳位到 0.0 dB（E-07）
    expect(apo).toContain('Preamp: 0.0 dB');
    // 10 段中 8 段有效、2 段旁路/关闭自动注释
    expect(apo.match(/^Filter \d+: ON /gm)).toHaveLength(8);
    expect(apo.match(/^# Bypassed Band /gm)).toHaveLength(2);
  });
});

describe('EqWorkbenchStore 多段工作台、Undo/Redo、暂存 A/B、目标曲线与硬件下发', () => {
  beforeEach(() => {
    vi.stubGlobal('localStorage', makeLocalStorageStub());
  });

  it('支持 1..16 段增删改、超出 8 段提示、单步拖拽 Undo/Redo 与 50 步容量上限', () => {
    const store = new EqWorkbenchStore();
    expect(store.bands).toHaveLength(8);
    expect(store.hardwareBandLimit).toBe(PEQ_LIMITS.BAND_COUNT);
    expect(store.exceedsHardwareLimit).toBe(false);

    // 扩展到 16 段上限，第 17 段拒绝添加
    for (let i = 0; i < 8; i++) {
      expect(store.addBand()).toBe(true);
    }
    expect(store.bands).toHaveLength(16);
    expect(store.exceedsHardwareLimit).toBe(true);
    expect(store.addBand()).toBe(false);

    // 拖拽开始记录 1 步历史，后续多次 updateBandLive 只占 1 步 Undo
    const prevGain = store.bands[0].gain_db;
    store.beginDragHistory();
    store.updateBandLive(0, { gain_db: 2.0 });
    store.updateBandLive(0, { gain_db: 4.5 });
    store.updateBandLive(0, { gain_db: 5.0 });
    store.commitChange();
    expect(store.bands[0].gain_db).toBe(5.0);

    expect(store.undo()).toBe(true);
    expect(store.bands[0].gain_db).toBe(prevGain);
    expect(store.canRedo).toBe(true);

    expect(store.redo()).toBe(true);
    expect(store.bands[0].gain_db).toBe(5.0);

    // 超过 50 步历史自动截断
    for (let i = 0; i < 65; i++) {
      store.updateBand(0, { gain_db: (i % 10) - 5 }, true);
    }
    let undoCount = 0;
    while (store.undo()) {
      undoCount += 1;
    }
    expect(undoCount).toBe(50);

    // 删除到只剩 1 段时禁止再删
    while (store.bands.length > 1) {
      expect(store.removeBand(store.bands.length - 1)).toBe(true);
    }
    expect(store.removeBand(0)).toBe(false);
  });

  it('暂存 EQ 最多保留 6 份并持久化，支持叠画对比与一键 A/B 切换', () => {
    const store = new EqWorkbenchStore();
    store.updateBand(0, { gain_db: 3.5 });
    store.setPreGain(-3.5);
    const first = store.saveCurrentToStash('Warm Desk');
    expect(store.stashes).toHaveLength(1);

    // 继续修改草稿，然后做 A/B 切换
    store.updateBand(0, { gain_db: -2.0 });
    store.setPreGain(-0.5);
    store.toggleCompareStash(first.id);
    expect(store.compareStashId).toBe(first.id);

    expect(store.toggleAbCompare()).toBe(true);
    expect(store.abActiveStashId).toBe(first.id);
    expect(store.bands[0].gain_db).toBe(3.5);
    expect(store.preGainDb).toBe(-3.5);

    // 再次切换回到原草稿
    expect(store.toggleAbCompare()).toBe(true);
    expect(store.abActiveStashId).toBeNull();
    expect(store.bands[0].gain_db).toBe(-2.0);
    expect(store.preGainDb).toBe(-0.5);

    // 超过 6 份自动保留最新 6 份
    for (let i = 0; i < 8; i++) {
      store.saveCurrentToStash(`Slot ${i + 1}`);
    }
    expect(store.stashes).toHaveLength(6);

    // 新建实例可从 localStorage 恢复暂存
    const rehydrated = new EqWorkbenchStore();
    expect(rehydrated.stashes).toHaveLength(6);

    store.deleteStash(store.stashes[0].id);
    expect(store.stashes).toHaveLength(5);
  });

  it('官方 FR 目录懒加载、自定义目标导入、脏草稿保护与 8 段硬件载荷安全截断写入', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const deviceStore = new DeviceStore({ transport, logs });
    await deviceStore.init();

    const wb = new EqWorkbenchStore({
      getTransport: () => deviceStore.getTransport(),
      getSampleRateHz: () => deviceStore.snapshot.stream.sampleRateHz,
      applyToDevice: (bands, preGainDb, persist) =>
        deviceStore.applyPeqBands(bands, preGainDb, persist),
      logs,
    });

    // 首次从设备同步
    wb.syncFromDevice(deviceStore.snapshot.peqBands, deviceStore.snapshot.preGainDb);
    expect(wb.dirty).toBe(false);

    // 懒加载官方目录并选中官方目标曲线（自动按需拉取点表）
    await wb.loadOfficialFrCatalog();
    expect(wb.officialTargets.length).toBeGreaterThanOrEqual(4);
    const officialTargetId = wb.officialTargets[0].id;
    await wb.selectTargetCurve(officialTargetId);
    expect(wb.selectedTargetId).toBe(officialTargetId);
    expect(wb.activeTargetPoints?.length).toBeGreaterThan(20);

    // 导入自定义目标曲线并删除
    const custom = wb.importCustomTargetFile('MyRoom.frd', SAMPLE_ROOM_FR_CSV);
    expect(custom).not.toBeNull();
    expect(wb.selectedTargetId).toBe(custom?.id);
    expect(wb.activeTargetPoints?.length).toBeGreaterThanOrEqual(8);
    if (custom) {
      wb.removeCustomTarget(custom.id);
      expect(wb.customTargets).toHaveLength(0);
    }

    // 载入 10 段外部方案并设为脏草稿
    const tenBands: PeqBand[] = Array.from({ length: 10 }, (_, idx) => ({
      index: idx,
      freq_hz: 50 + idx * 800,
      q: 1.4,
      gain_db: idx === 0 ? 4.0 : 1.0,
      filter_type: 'Peaking',
    }));
    wb.loadExternalPreset(tenBands, 2.0, 'External 10-Band');
    expect(wb.bands).toHaveLength(10);
    expect(wb.exceedsHardwareLimit).toBe(true);
    expect(wb.preGainDb).toBeLessThanOrEqual(0);
    expect(wb.previewSourceLabel).toBe('External 10-Band');
    expect(wb.dirty).toBe(true);

    // 非强制 syncFromDevice 不冲掉用户正在编辑的脏草稿
    wb.syncFromDevice(deviceStore.snapshot.peqBands, deviceStore.snapshot.preGainDb, false);
    expect(wb.bands).toHaveLength(10);

    // buildHardwarePayload 严格输出 8 段唯一索引 0..7 + truncatedCount=2
    const payload = wb.buildHardwarePayload();
    expect(payload.bands).toHaveLength(8);
    expect(payload.bands.map((b) => b.index)).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
    expect(payload.preGainDb).toBeLessThanOrEqual(0);
    expect(payload.truncatedCount).toBe(2);

    // 写入设备成功后清 dirty 与 previewSourceLabel
    wb.applyRecommendedPreGain();
    const ok = await wb.writeToDevice();
    expect(ok).toBe(true);
    expect(wb.dirty).toBe(false);
    expect(wb.previewSourceLabel).toBeNull();
    expect(deviceStore.snapshot.peqBands).toHaveLength(8);
    expect(deviceStore.snapshot.preGainDb).toBeLessThanOrEqual(0);

    // 回归 P1-3：在工作台修改未下发的草稿并经 buildHardwarePayload 发布至社区，提交的是工作台草稿而非旧硬件快照
    await deviceStore.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'wb_publisher',
      secret: 'Pass123456',
    });
    wb.updateBand(2, { freq_hz: 2_500, gain_db: -3.5, q: 2.2 });
    wb.setPreGain(-2.0);
    expect(wb.dirty).toBe(true);
    const hwDraft = wb.buildHardwarePayload();
    const publishedDraft = await deviceStore.publishCurrentPeqToCommunity(
      {
        title: 'Unsaved Workbench Publish',
        summary: 'Published directly from EqWorkbenchStore draft',
        tag: 'VDSF',
        region: 'cn',
      },
      { bands: hwDraft.bands, preGainDb: hwDraft.preGainDb },
    );
    expect(publishedDraft).not.toBeNull();
    expect(publishedDraft?.bands[2].freq_hz).toBe(2_500);
    expect(publishedDraft?.bands[2].gain_db).toBe(-3.5);
    expect(publishedDraft?.preGainDb).toBe(-2.0);

    deviceStore.destroy();
  });
});

describe('DeviceStore 社区全栈数据层（范围/排序/标签/游客与云端收藏/删除/头像/追踪代理）', () => {
  beforeEach(() => {
    vi.stubGlobal('localStorage', makeLocalStorageStub());
  });

  it('MockStudioTransport 与 TracingStudioTransport 完整支持社区全套新接口与自定义目标 AutoEQ', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const tracing = new TracingStudioTransport(mock);
    const logs = new LogsStore();
    const store = new DeviceStore({ transport: tracing, logs });
    await store.init();
    await store.refreshCommunityAll();

    expect(store.communityPresets.length).toBeGreaterThanOrEqual(6);
    expect(store.communityTags.length).toBeGreaterThanOrEqual(6);
    expect(store.communityError).toBeNull();
    expect(
      store.communityPresets.every((p) => p.authorAvatarDataUrl?.startsWith('data:image/svg+xml')),
    ).toBe(true);

    // 游客态本地收藏（localStorage 持久化）与范围筛选
    const targetPreset = store.communityPresets[1];
    expect(store.isPresetFavorited(targetPreset.id)).toBe(false);
    await store.toggleCommunityFavorite(targetPreset.id);
    expect(store.isPresetFavorited(targetPreset.id)).toBe(true);
    expect(store.localFavoriteIds).toContain(targetPreset.id);

    store.setCommunityScope('favorites');
    expect(store.sortedCommunityPresets.map((p) => p.id)).toEqual([targetPreset.id]);

    // 标签过滤与多维排序
    store.setCommunityScope('all');
    store.setCommunitySort('likes');
    const byLikes = store.sortedCommunityPresets;
    expect(byLikes[0].likes).toBeGreaterThanOrEqual(byLikes[1].likes);

    store.setCommunitySort('comments');
    const byComments = store.sortedCommunityPresets;
    expect(byComments[0].commentsCount).toBeGreaterThanOrEqual(byComments[1].commentsCount);

    store.setCommunityTag('tag-vdsf');
    expect(
      store.sortedCommunityPresets.every((p) => p.tag === 'VDSF' || p.tags.includes('VDSF')),
    ).toBe(true);
    store.setCommunityTag(null);

    // 登录后携带完整用户资料与 SVG 头像，支持云端收藏、发布与删除我的预设
    const signedIn = await store.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'acoustic_dev',
      secret: 'Pass123456',
    });
    expect(signedIn).toBe(true);
    expect(store.communitySession.avatarDataUrl?.startsWith('data:image/svg+xml')).toBe(true);
    expect(store.communitySession.username).toBe('acoustic_dev');

    const favBefore = store.communityPresets[0].favoritesCount;
    await store.toggleCommunityFavorite(store.communityPresets[0].id);
    expect(store.communityPresets[0].favorited).toBe(true);
    expect(store.communityPresets[0].favoritesCount).toBe(favBefore + 1);

    const published = await store.publishCurrentPeqToCommunity({
      title: 'My Custom Studio Curve',
      summary: 'Nearfield calibrated',
      tag: 'VDSF',
      region: 'cn',
    });
    expect(published).not.toBeNull();
    store.setCommunityScope('mine');
    expect(store.sortedCommunityPresets.some((p) => p.id === published?.id)).toBe(true);

    if (published) {
      const deleted = await store.deleteMyCommunityPreset(published.id);
      expect(deleted).toBe(true);
      expect(store.communityPresets.some((p) => p.id === published.id)).toBe(false);
    }

    // 自定义目标点表驱动 AutoEQ 求解
    const customSolved = await store.solveAutoEq({
      measurementText: SAMPLE_ROOM_FR_CSV,
      targetCurve: 'monitor',
      maxBoostDb: 6,
      customTargetPoints: STANDARD_TARGET_CURVES[1].points,
    });
    expect(customSolved).not.toBeNull();
    expect(customSolved?.recommendedPreGainDb).toBeLessThanOrEqual(0);

    // TracingStudioTransport 完整追踪新增方法
    const avatar = await tracing.fetchCommunityAvatar('/avatars/moondrop-lab.svg');
    expect(avatar?.startsWith('data:image/svg+xml')).toBe(true);
    const catalog = await tracing.fetchOfficialFrCatalog();
    expect(catalog.referenceCurves.length).toBeGreaterThanOrEqual(4);
    const refPts = await tracing.fetchReferenceCurvePoints(catalog.referenceCurves[0].file);
    expect(refPts.length).toBeGreaterThan(20);
    const tracedMethods = tracing.getTrace().map((e) => e.method);
    expect(tracedMethods).toContain('listCommunityTags');
    expect(tracedMethods).toContain('toggleCommunityFavorite');
    expect(tracedMethods).toContain('deleteCommunityPreset');
    expect(tracedMethods).toContain('fetchOfficialFrCatalog');
    expect(tracedMethods).toContain('fetchReferenceCurvePoints');

    store.destroy();
  });

  it('社区错误写入 communityError 供画廊内横幅重试，绝不染红 hardwareError', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    mock.applyDevScenario('community-error');
    const store = new DeviceStore({ transport: mock, logs: new LogsStore() });
    await store.init();
    await store.refreshCommunityAll();

    expect(store.communityError).not.toBeNull();
    expect(store.communityError?.details?.scope).toBe('community');
    expect(store.hardwareError).toBeNull();

    store.destroy();
  });
});

import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  BAND_NODE_COLORS,
  capabilitiesForTrack,
  createFlatPeqBands,
  MM3A_BAND_COUNT_PRESETS,
  MM3A_BASELINE_FR_POINTS,
  type Mm3aBandCountPresetId,
  PEQ_LIMITS,
  resolveHardwarePeqLimit,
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
import { summarizePeqBandsForAi, toPreviewPeqBands } from '../stores/ai.svelte';
import { DeviceStore } from '../stores/device.svelte';
import {
  CHANNEL_STRIP_BANK_SIZE,
  EqWorkbenchStore,
  resolveChannelStripBank,
} from '../stores/eq-workbench.svelte';
import { LogsStore } from '../stores/logs.svelte';
import {
  isQuickPeqMatchingHardware,
  normalizeQuickPeqBands,
  QuickPeqStore,
} from '../stores/quick-peq.svelte';
import type { AiPeqBandProposalDto, PeqBand, WorkspacePeqBand } from '../types';
import { useViewActive } from '../view-active-context';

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

  it('支持 1..18 段增删改、超出 8 段提示、单步拖拽 Undo/Redo 与 50 步容量上限', () => {
    const store = new EqWorkbenchStore();
    expect(store.bands).toHaveLength(8);
    expect(store.hardwareBandLimit).toBe(PEQ_LIMITS.BAND_COUNT);
    expect(store.exceedsHardwareLimit).toBe(false);

    // 扩展到 18 段上限，第 19 段拒绝添加
    for (let i = 0; i < 10; i++) {
      expect(store.addBand()).toBe(true);
    }
    expect(store.bands).toHaveLength(PEQ_LIMITS.WORKBENCH_MAX_BANDS);
    expect(store.bands).toHaveLength(18);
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

  it('暂存 EQ 最多保留 6 份并经宿主存储持久化，支持叠画对比与一键 A/B 切换', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new EqWorkbenchStore();
    await store.attachTransport(transport);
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
    await new Promise((r) => setTimeout(r, 10));

    // 新建实例连接同一宿主可从 L2 SQLite 恢复暂存
    const rehydrated = new EqWorkbenchStore();
    await rehydrated.attachTransport(transport);
    expect(rehydrated.stashes).toHaveLength(6);

    store.deleteStash(store.stashes[0].id);
    expect(store.stashes).toHaveLength(5);
    store.destroy();
    rehydrated.destroy();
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

    // 在工作台修改未下发的草稿并经 buildHardwarePayload 发布至社区，提交的是工作台草稿而非旧硬件快照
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

  it('支持全局直通、设备直比 A-B、13 套预设载入、单段复位、按频排序、一键削波余量与画布双击加段', () => {
    const store = new EqWorkbenchStore();

    // 先模拟首次与设备同步（设备当前为 1 kHz +2.5 dB / preGain -2.5 dB）
    const deviceBands: PeqBand[] = store.bands.map((b, i) => ({
      index: i,
      freq_hz: i === 0 ? 1_000 : b.freq_hz,
      q: 1.0,
      gain_db: i === 0 ? 2.5 : 0,
      filter_type: i === 0 ? 'Peaking' : 'Off',
    }));
    store.syncFromDevice(deviceBands, -2.5, false);
    expect(store.dirty).toBe(false);

    // 1. 载入 2 段预设（单步 Undo、自动关闭 globalBypass）
    store.toggleGlobalBypass();
    expect(store.globalBypass).toBe(true);
    expect(store.loadCuratedPreset('mm3a_desktop_minimal_2b')).toBe(true);
    expect(store.globalBypass).toBe(false);
    expect(store.activeCuratedPresetId).toBe('mm3a_desktop_minimal_2b');
    expect(store.bands).toHaveLength(8);
    expect(store.activeBandsCount).toBe(2);
    expect(store.bands[0].freq_hz).toBe(160);
    expect(store.bands[0].gain_db).toBe(-3.0);
    expect(store.preGainDb).toBe(0);
    expect(store.dirty).toBe(true);
    expect(store.loadCuratedPreset('unknown_id')).toBe(false);

    // 2. 全局直通：不改草稿参数，仅临时让 effectivePreviewBands 输出 0 dB 平直，退出即恢复
    const draftAt160 = cascadeMagnitudeDb(store.bands, 160, 48_000);
    expect(draftAt160).toBeLessThan(-3.0);
    expect(cascadeMagnitudeDb(store.effectivePreviewBands, 160, 48_000)).toBeCloseTo(draftAt160, 4);
    store.toggleGlobalBypass();
    expect(store.globalBypass).toBe(true);
    expect(store.bands[0].gain_db).toBe(-3.0);
    expect(cascadeMagnitudeDb(store.effectivePreviewBands, 160, 48_000)).toBe(0);
    store.toggleGlobalBypass();
    expect(store.globalBypass).toBe(false);
    expect(cascadeMagnitudeDb(store.effectivePreviewBands, 160, 48_000)).toBeCloseTo(draftAt160, 4);

    // 3. 设备当前曲线 vs 草稿一键 A-B（无需先手动暂存）
    store.toggleDeviceVsDraftCompare();
    expect(store.deviceCompareMode).toBe(true);
    expect(cascadeMagnitudeDb(store.effectivePreviewBands, 1_000, 48_000)).toBeCloseTo(2.5, 1);
    expect(store.effectivePreviewPreGainDb).toBe(-2.5);
    store.toggleDeviceVsDraftCompare();
    expect(store.deviceCompareMode).toBe(false);
    expect(cascadeMagnitudeDb(store.effectivePreviewBands, 160, 48_000)).toBeCloseTo(draftAt160, 4);

    // 4. 画布双击 addBandAt：2 段预设空闲槽位可继续加到 8 段，满 8 段后返回 false
    expect(store.addBandAt(2_400, 4.5)).toBe(true);
    expect(store.selectedBandIndex).toBe(2);
    expect(store.bands[2].freq_hz).toBe(2_400);
    expect(store.bands[2].gain_db).toBe(4.5);
    expect(store.activeBandsCount).toBe(3);

    // 5. applySuggestedPreGain 单步对齐削波余量并可撤销
    expect(store.headroomAnalysis.isClipping).toBe(true);
    store.applySuggestedPreGain();
    expect(store.headroomAnalysis.isClipping).toBe(false);
    expect(store.preGainDb).toBeLessThanOrEqual(-4.5);
    expect(store.undo()).toBe(true);
    expect(store.preGainDb).toBe(0);

    // 6. resetBand 仅将目标段归零并复位 PK / Q 1.0（保留频点），单步可撤销
    store.updateBand(0, { filter_type: 'LowShelf', q: 0.71, gain_db: -4.2 });
    const freqBeforeReset = store.bands[0].freq_hz;
    store.resetBand(0);
    expect(store.bands[0].freq_hz).toBe(freqBeforeReset);
    expect(store.bands[0].gain_db).toBe(0);
    expect(store.bands[0].q).toBe(1.0);
    expect(store.bands[0].filter_type).toBe('Peaking');
    expect(store.bands[0].enabled).toBe(true);
    expect(store.undo()).toBe(true);
    expect(store.bands[0].filter_type).toBe('LowShelf');
    expect(store.bands[0].gain_db).toBe(-4.2);

    // 7. sortBandsByFreq 启用段按 freq_hz 升序在前、关闭段排后并重编号 0..n-1，单步可撤销
    store.updateBand(0, { freq_hz: 8_000, filter_type: 'Peaking', enabled: true });
    store.selectBand(0);
    const trackedId = store.bands[0].id;
    store.sortBandsByFreq();
    const activeAfterSort = store.bands.filter((b) => b.enabled && b.filter_type !== 'Off');
    expect(activeAfterSort.map((b) => b.freq_hz)).toEqual([320, 2_400, 8_000]);
    expect(store.bands.map((b) => b.index)).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
    expect(store.bands[store.selectedBandIndex].id).toBe(trackedId);
    expect(store.undo()).toBe(true);
    expect(store.bands[0].freq_hz).toBe(8_000);

    // 8. 满 8 段启用时 addBandAt 严格返回 false
    expect(store.loadCuratedPreset('mm3a_vdsf_reference_8b')).toBe(true);
    expect(store.activeBandsCount).toBe(8);
    expect(store.addBandAt(500, 1.5)).toBe(false);
    // 单步 Undo 恢复到载入 8 段预设前的状态
    expect(store.undo()).toBe(true);
    expect(store.activeCuratedPresetId).toBeNull();
  });

  it('MockStudioTransport.solveAutoEq 支持 minFreqHz/maxFreqHz 限频段求解与非法区间拒绝', async () => {
    const mock = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const bounded = await mock.solveAutoEq({
      measurementText: SAMPLE_ROOM_FR_CSV,
      targetCurve: 'monitor',
      maxBoostDb: 6,
      minFreqHz: 20,
      maxFreqHz: 500,
    });
    expect(bounded.bands).toHaveLength(8);
    expect(bounded.recommendedPreGainDb).toBeLessThanOrEqual(0);
    const active = bounded.bands.filter(
      (b) =>
        b.filter_type !== 'Off' &&
        !(b.filter_type === 'Peaking' && b.freq_hz === 1_000 && b.q === 0.75 && b.gain_db === 0),
    );
    expect(active.length).toBeGreaterThan(0);
    for (const band of active) {
      expect(band.freq_hz).toBeGreaterThanOrEqual(20);
      expect(band.freq_hz).toBeLessThanOrEqual(500);
    }

    await expect(
      mock.solveAutoEq({
        measurementText: SAMPLE_ROOM_FR_CSV,
        targetCurve: 'monitor',
        maxBoostDb: 6,
        minFreqHz: 1_000,
        maxFreqHz: 300,
      }),
    ).rejects.toMatchObject({
      code: 'INVALID_ARGS',
      details: { reason: 'autoeq_invalid_freq_range' },
    });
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
    await store.refreshCommunityAll();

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

describe('18 段硬件 PEQ 能力发现、MM3A 段数预设、Bank 分组与社区 8 段限制', () => {
  beforeEach(() => {
    vi.stubGlobal('localStorage', makeLocalStorageStub());
  });

  it('resolveHardwarePeqLimit 直接消费原生 capabilities.max_peq_bands（8 与 18，零轨道猜测兜底）', () => {
    const v2FullCaps = capabilitiesForTrack('V2Full');
    const stockCaps = capabilitiesForTrack('Stock125');
    const v2LiteCaps = capabilitiesForTrack('V2Lite');
    const v2DebugCaps = capabilitiesForTrack('V2Debug');

    expect(resolveHardwarePeqLimit({ capabilities: { ...v2FullCaps, max_peq_bands: 8 } })).toBe(8);
    expect(resolveHardwarePeqLimit({ capabilities: { ...v2FullCaps, max_peq_bands: 18 } })).toBe(
      18,
    );
    expect(resolveHardwarePeqLimit({ capabilities: stockCaps })).toBe(8);
    expect(resolveHardwarePeqLimit({ capabilities: v2LiteCaps })).toBe(8);
    expect(resolveHardwarePeqLimit({ capabilities: v2FullCaps })).toBe(18);
    expect(resolveHardwarePeqLimit({ capabilities: v2DebugCaps })).toBe(18);
    expect(resolveHardwarePeqLimit(null)).toBe(8);
  });

  it('7 档 MM3A 段数预设（3/5/8/10/12/16/18）平直初始化、遵守硬件门槛并支持单步 Undo', () => {
    expect(MM3A_BAND_COUNT_PRESETS.map((p) => p.count)).toEqual([3, 5, 8, 10, 12, 16, 18]);
    expect(BAND_NODE_COLORS).toHaveLength(18);

    for (const preset of MM3A_BAND_COUNT_PRESETS) {
      expect(preset.anchors).toHaveLength(preset.count);
      const flatBands: PeqBand[] = preset.anchors.map((a, index) => ({
        index,
        freq_hz: a.freq_hz,
        q: a.q,
        gain_db: 0,
        filter_type: a.filter_type,
      }));
      // 所有段数预设初始严格 0.0 dB 平直
      for (const freq of [25, 62, 160, 500, 1_000, 2_500, 8_000, 14_000]) {
        expect(cascadeMagnitudeDb(flatBands, freq, 48_000)).toBeCloseTo(0, 5);
      }
    }

    // 8 段硬件上限：开放 3/5/8，拒绝 10/12/16/18
    const store8 = new EqWorkbenchStore({ getHardwareBandLimit: () => 8 });
    expect(store8.hardwareBandLimit).toBe(8);
    expect(store8.applyBandCountPreset(3)).toBe(true);
    expect(store8.bands).toHaveLength(3);
    expect(store8.bands.map((b) => b.filter_type)).toEqual(['LowShelf', 'Peaking', 'HighShelf']);
    expect(store8.applyBandCountPreset(5)).toBe(true);
    expect(store8.bands).toHaveLength(5);
    expect(store8.applyBandCountPreset(8)).toBe(true);
    expect(store8.bands).toHaveLength(8);
    for (const locked of [10, 12, 16, 18] as const satisfies readonly Mm3aBandCountPresetId[]) {
      expect(store8.applyBandCountPreset(locked)).toBe(false);
    }
    expect(store8.bands).toHaveLength(8);

    // 18 段硬件上限：开放全部 7 档并支持单步 Undo
    const store18 = new EqWorkbenchStore({ getHardwareBandLimit: () => 18 });
    expect(store18.hardwareBandLimit).toBe(18);
    store18.updateBand(0, { gain_db: 3.0 });
    store18.setPreGain(-3.0);

    expect(store18.applyBandCountPreset(18)).toBe(true);
    expect(store18.bands).toHaveLength(18);
    expect(store18.bands[0].freq_hz).toBe(25);
    expect(store18.bands[0].q).toBe(0.71);
    expect(store18.bands[17].freq_hz).toBe(14_000);
    expect(store18.preGainDb).toBe(0);
    expect(store18.exceedsHardwareLimit).toBe(false);

    // 单步 Undo 完整恢复切换前状态
    expect(store18.undo()).toBe(true);
    expect(store18.bands).toHaveLength(8);
    expect(store18.bands[0].gain_db).toBe(3.0);
    expect(store18.preGainDb).toBe(-3.0);

    for (const count of [10, 12, 16, 18] as const satisfies readonly Mm3aBandCountPresetId[]) {
      expect(store18.applyBandCountPreset(count)).toBe(true);
      expect(store18.bands).toHaveLength(count);
    }
  });

  it('18 段 RBJ 计算、硬件载荷确定性补齐 Off 槽位、18 段暂存与 APO/AI/QuickPeq 兼容', async () => {
    const transport = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const store = new EqWorkbenchStore({ getHardwareBandLimit: () => 18 });
    await store.attachTransport(transport);

    // 5 段方案下发 18 段硬件时，槽位 5..7 归一化为安全平直 Peaking (1000 Hz / Q 0.75 / 0 dB)，槽位 8..17 补齐为 Off
    expect(store.applyBandCountPreset(5)).toBe(true);
    store.updateBand(1, { gain_db: -3.5 });
    const paddedPayload = store.buildHardwarePayload();
    expect(paddedPayload.bands).toHaveLength(18);
    expect(paddedPayload.truncatedCount).toBe(0);
    expect(paddedPayload.bands.map((b) => b.index)).toEqual(
      Array.from({ length: 18 }, (_, idx) => idx),
    );
    for (let i = 5; i < 8; i++) {
      expect(paddedPayload.bands[i]).toEqual({
        index: i,
        freq_hz: 1_000,
        q: 0.75,
        gain_db: 0,
        filter_type: 'Peaking',
      });
    }
    for (let i = 8; i < 18; i++) {
      expect(paddedPayload.bands[i]).toEqual({
        index: i,
        freq_hz: 1_000,
        q: 0.75,
        gain_db: 0,
        filter_type: 'Off',
      });
    }

    // 18 段非平直曲线 RBJ 级联、APO 导出与本地暂存完整保留全部 18 段
    expect(store.applyBandCountPreset(18)).toBe(true);
    store.updateBand(3, { gain_db: 4.5 });
    store.updateBand(14, { gain_db: -2.5 });
    expect(cascadeMagnitudeDb(store.bands, 63, 48_000)).toBeCloseTo(4.5, 1);
    expect(cascadeMagnitudeDb(store.bands, 2_500, 48_000)).toBeCloseTo(-2.5, 1);
    expect(recommendedPreGainDb(store.bands, 48_000)).toBeLessThanOrEqual(-4.5);

    const fullPayload = store.buildHardwarePayload();
    expect(fullPayload.bands).toHaveLength(18);
    expect(fullPayload.truncatedCount).toBe(0);

    const apoText = serializeBandsToApoText(store.bands, -4.5);
    expect(apoText.match(/^Filter \d+: ON /gm)).toHaveLength(18);

    store.saveCurrentToStash('Full 18-Band Room');
    await new Promise((r) => setTimeout(r, 10));
    const rehydrated = new EqWorkbenchStore({ getHardwareBandLimit: () => 18 });
    await rehydrated.attachTransport(transport);
    expect(rehydrated.stashes[0]?.bands).toHaveLength(18);
    expect(rehydrated.stashes[0]?.bands[14]?.gain_db).toBe(-2.5);

    // QuickPeqStore 兼容 18 段存取与 8/18 段硬件匹配
    const quickStore = new QuickPeqStore({ getHardwareBandLimit: () => 18 });
    const added18 = quickStore.add({
      name: 'Studio 18B',
      bands: store.bands,
      preGainDb: -4.5,
    });
    expect(added18.ok).toBe(true);
    if (added18.ok) {
      expect(added18.profile.bands).toHaveLength(18);
      expect(isQuickPeqMatchingHardware(added18.profile, fullPayload.bands, -4.5)).toBe(true);
      // 18 段含高槽位激活参数时，不能误判为与 8 段硬件一致
      expect(isQuickPeqMatchingHardware(added18.profile, fullPayload.bands.slice(0, 8), -4.5)).toBe(
        false,
      );
    }
    const norm8 = normalizeQuickPeqBands(paddedPayload.bands.slice(0, 5), 8);
    expect(norm8).toHaveLength(8);
    expect(
      isQuickPeqMatchingHardware(
        {
          id: 'q8',
          name: 'Q8',
          sourceKind: 'custom',
          sourceId: null,
          preGainDb: 0,
          bands: norm8,
          createdAt: new Date().toISOString(),
          updatedAt: new Date().toISOString(),
        },
        paddedPayload.bands,
        0,
      ),
    ).toBe(true);

    // AI 建议预览与摘要支持至 18 段不截断
    const aiProposals: AiPeqBandProposalDto[] = store.bands.map((b, index) => ({
      index,
      freqHz: b.freq_hz,
      q: b.q,
      gainDb: b.gain_db,
      filterType: b.filter_type,
      purpose: 'room',
    }));
    const aiPreview = toPreviewPeqBands(aiProposals, 18);
    expect(aiPreview).toHaveLength(18);
    const aiSummary = summarizePeqBandsForAi(aiPreview, 18);
    expect(aiSummary).toContain('2500Hz -2.5dB');

    store.destroy();
    rehydrated.destroy();
  });

  it('推子台 Bank 切换映射与官方社区 8 段上限防静默截断校验', () => {
    expect(CHANNEL_STRIP_BANK_SIZE).toBe(9);
    for (let i = 0; i < 9; i++) {
      expect(resolveChannelStripBank(i)).toBe('bank1');
    }
    for (let i = 9; i < 18; i++) {
      expect(resolveChannelStripBank(i)).toBe('bank2');
    }

    // 12 段全部启用时超过社区 8 段上限：buildCommunityPayload 必须显式拒绝而非静默截断
    const store = new EqWorkbenchStore({ getHardwareBandLimit: () => 18 });
    expect(store.applyBandCountPreset(12)).toBe(true);
    expect(store.exceedsCommunityLimit).toBe(true);
    const blocked = store.buildCommunityPayload();
    expect(blocked.ok).toBe(false);
    expect(blocked.exceededActiveCount).toBe(4);
    expect(blocked.bands).toHaveLength(0);

    // 旁通多余 5 段后仅剩 7 段有效：无损整理为标准 8 段社区格式（7 有效 + 1 Off）
    for (let i = 7; i < 12; i++) {
      store.toggleBandEnabled(i);
    }
    expect(store.activeBandsCount).toBe(7);
    expect(store.exceedsCommunityLimit).toBe(false);
    const allowed = store.buildCommunityPayload();
    expect(allowed.ok).toBe(true);
    expect(allowed.exceededActiveCount).toBe(0);
    expect(allowed.bands).toHaveLength(8);
    expect(allowed.bands.filter((b) => b.filter_type !== 'Off')).toHaveLength(7);
    expect(allowed.bands[7].filter_type).toBe('Off');
  });

  it('视图激活上下文在孤立单测下回退为激活态，且官方目录与社区刷新支持 TTL 防重打', async () => {
    const isActive = useViewActive();
    expect(isActive()).toBe(true);

    const transport = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const frSpy = vi.spyOn(transport, 'fetchOfficialFrCatalog');
    const presetsSpy = vi.spyOn(transport, 'listCommunityPresets');
    const logs = new LogsStore();
    const deviceStore = new DeviceStore({ transport, logs });
    await deviceStore.init();

    const wb = new EqWorkbenchStore({
      getTransport: () => deviceStore.getTransport(),
      getSampleRateHz: () => deviceStore.snapshot.stream.sampleRateHz,
      logs,
    });

    await wb.loadOfficialFrCatalog({ force: false });
    await wb.loadOfficialFrCatalog({ force: false });
    expect(frSpy).toHaveBeenCalledTimes(1);
    await wb.loadOfficialFrCatalog();
    expect(frSpy).toHaveBeenCalledTimes(2);

    await deviceStore.refreshCommunityAll({ force: false });
    await deviceStore.refreshCommunityAll({ force: false });
    expect(presetsSpy).toHaveBeenCalledTimes(1);
    await deviceStore.refreshCommunityAll();
    expect(presetsSpy).toHaveBeenCalledTimes(2);

    deviceStore.destroy();
  });

  it('clampQ 保留 3 位小数精度且离线 APO 导出器对齐 Rust LPQ/HPQ 无 Gain 与 3 位 Q 格式', () => {
    const butterworthQ = 707 / 1000;
    const store = new EqWorkbenchStore({ getHardwareBandLimit: () => 18 });
    store.updateBand(
      0,
      { filter_type: 'HighPass', freq_hz: 45, q: butterworthQ, gain_db: 0 },
      true,
    );
    store.updateBand(
      1,
      { filter_type: 'LowPass', freq_hz: 16_000, q: butterworthQ, gain_db: 0 },
      true,
    );
    store.updateBand(2, { filter_type: 'Peaking', freq_hz: 160, q: 2.345, gain_db: -2.5 }, true);

    expect(store.bands[0].q).toBe(butterworthQ);
    expect(store.bands[1].q).toBe(butterworthQ);
    expect(store.bands[2].q).toBe(2.345);

    const apo = serializeBandsToApoText(store.bands.slice(0, 3), -1.5);
    expect(apo).toContain('Filter 1: ON HPQ Fc 45 Hz Q 0.707');
    expect(apo).toContain('Filter 2: ON LPQ Fc 16000 Hz Q 0.707');
    expect(apo).toContain('Filter 3: ON PK Fc 160 Hz Gain -2.5 dB Q 2.345');
    expect(apo).not.toMatch(/ON (?:HPQ|LPQ)[^\n]*Gain/);
  });

  it('冷启异步收到硬件 8/18 段曲线时完整同步且零误亮未写入，尾段 Off 与禁用段语义等价', async () => {
    let hwLimit = 18;
    const communityBands: PeqBand[] = [
      { index: 0, freq_hz: 62, q: 1.2, gain_db: -2.0, filter_type: 'Peaking' },
      { index: 1, freq_hz: 150, q: 1.5, gain_db: -2.5, filter_type: 'Peaking' },
      { index: 2, freq_hz: 300, q: 1.1, gain_db: -1.0, filter_type: 'Peaking' },
      { index: 3, freq_hz: 800, q: 1.0, gain_db: 0.0, filter_type: 'Peaking' },
      { index: 4, freq_hz: 2_000, q: 1.3, gain_db: 1.3, filter_type: 'Peaking' },
      { index: 5, freq_hz: 4_500, q: 1.2, gain_db: 0.8, filter_type: 'Peaking' },
      { index: 6, freq_hz: 8_000, q: 1.0, gain_db: 0.5, filter_type: 'Peaking' },
      { index: 7, freq_hz: 12_000, q: 0.9, gain_db: 0.0, filter_type: 'Peaking' },
    ];
    const padded18FromHw: PeqBand[] = [
      ...communityBands,
      ...Array.from({ length: 10 }, (_, offset) => ({
        index: 8 + offset,
        freq_hz: 1_000,
        q: 1.0,
        gain_db: 0.0,
        filter_type: 'Off' as const,
      })),
    ];

    const appliedSnaps: Array<{ bands: PeqBand[]; preGainDb: number }> = [];
    const wb = new EqWorkbenchStore({
      getHardwareBandLimit: () => hwLimit,
      applyToDevice: async (bands, preGainDb) => {
        appliedSnaps.push({ bands, preGainDb });
        // 模拟真实后端写入 18 段后推送裁剪好的 8 段（或 18 段带尾部 Off）快照回流
        wb.syncFromDevice(bands, preGainDb, false);
        return true;
      },
    });

    // 1. 冷启首帧收到离线默认平直快照，随后异步收到硬件回读的 18 段（8..17 为 Off）+ -1.3 dB
    wb.syncFromDevice(createFlatPeqBands(), 0, false);
    expect(wb.dirty).toBe(false);

    wb.syncFromDevice(padded18FromHw, -1.3, false);
    expect(wb.bands).toHaveLength(8);
    expect(wb.bands[1].gain_db).toBe(-2.5);
    expect(wb.preGainDb).toBe(-1.3);
    expect(wb.dirty).toBe(false);

    // 2. 写入 8 段调音到 18 段 v2-full 硬件：载荷补齐 18 段，工作台保持 8 段且 dirty === false
    wb.updateBand(0, { gain_db: -3.2 }, true);
    expect(wb.dirty).toBe(true);
    const wrote = await wb.writeToDevice(true);
    expect(wrote).toBe(true);
    expect(appliedSnaps.at(-1)?.bands).toHaveLength(18);
    expect(wb.bands).toHaveLength(8);
    expect(wb.dirty).toBe(false);

    // 3. UI 中旁通某段（enabled=false, filter_type='Peaking'）写入硬件后读回 FilterType::Off(Q=1.0) 不误亮未写入
    wb.toggleBandEnabled(7);
    expect(wb.bands[7].enabled).toBe(false);
    expect(wb.bands[7].filter_type).toBe('Peaking');
    const wroteBypassed = await wb.writeToDevice(false);
    expect(wroteBypassed).toBe(true);
    expect(wb.dirty).toBe(false);

    // 4. 硬件真实启用第 12 段（索引 11）且 12..17 为 Off 时，完整保留 12 段且 dirty === false
    const hwWith12Active = padded18FromHw.map((b, i) =>
      i === 11
        ? { ...b, freq_hz: 3_200, q: 1.8, gain_db: -1.6, filter_type: 'Peaking' as const }
        : b,
    );
    wb.syncFromDevice(hwWith12Active, -1.6, false);
    expect(wb.bands).toHaveLength(12);
    expect(wb.bands[11].freq_hz).toBe(3_200);
    expect(wb.dirty).toBe(false);
    expect(wb.exceedsHardwareLimit).toBe(false);

    const wb8 = new EqWorkbenchStore({ getHardwareBandLimit: () => 8 });
    wb8.syncFromDevice(hwWith12Active, -1.6, false);
    expect(wb8.bands).toHaveLength(12);
    expect(wb8.dirty).toBe(false);
    expect(wb8.exceedsHardwareLimit).toBe(true);
    hwLimit = 8;
    expect(hwLimit).toBe(8);
  });

  it('CUJ-1 健壮性：断连保留 prePreviewDraft、精选预设清空预览、Undo 同步清横幅、防连点写锁与 18→8 截断报告', async () => {
    let hwLimit = 18;
    let resolveWrite!: (ok: boolean) => void;
    let writeCalls = 0;

    const wb = new EqWorkbenchStore({
      getHardwareBandLimit: () => hwLimit,
      applyToDevice: () => {
        writeCalls += 1;
        return new Promise<boolean>((resolve) => {
          resolveWrite = resolve;
        });
      },
    });

    // 1. 编辑草稿 +4 dB -> 预览社区预设 A -> 断连 -> 退出预览仍还原 +4 dB
    wb.syncFromDevice(createFlatPeqBands(), 0, false);
    wb.updateBand(0, { gain_db: 4.0 }, true);
    const previewBandsA = createFlatPeqBands().map((b, i) =>
      i === 0 ? { ...b, gain_db: -3.5 } : b,
    );
    wb.loadExternalPreset(previewBandsA, -2.0, 'Community A');
    expect(wb.bands[0].gain_db).toBe(-3.5);
    expect(wb.previewSourceLabel).toBe('Community A');

    wb.clearDeviceTransientState('disconnected');
    expect(wb.previewSourceLabel).toBe('Community A');
    wb.clearPreviewSource();
    expect(wb.previewSourceLabel).toBeNull();
    expect(wb.bands[0].gain_db).toBe(4.0);

    // 2. 预览 A -> Undo 同步清除预览横幅
    wb.loadExternalPreset(previewBandsA, -2.0, 'Community A');
    expect(wb.previewSourceLabel).toBe('Community A');
    expect(wb.undo()).toBe(true);
    expect(wb.previewSourceLabel).toBeNull();
    expect(wb.bands[0].gain_db).toBe(4.0);

    // 3. 预览 A -> 加载精选预设 -> 再预览 B -> 退出预览还原精选预设（而非老草稿）
    wb.loadExternalPreset(previewBandsA, -2.0, 'Community A');
    expect(wb.loadCuratedPreset('mm3a_vdsf_reference_8b')).toBe(true);
    const curatedBand0Gain = wb.bands[0].gain_db;
    const previewBandsB = createFlatPeqBands().map((b, i) =>
      i === 0 ? { ...b, gain_db: 6.0 } : b,
    );
    wb.loadExternalPreset(previewBandsB, -6.0, 'Community B');
    wb.clearPreviewSource();
    expect(wb.bands[0].gain_db).toBe(curatedBand0Gain);

    // 4. 18 段脏草稿切回 8 段硬件并写入：并发双击仅发 1 次请求，且返回 truncatedCount
    const eighteenActive = Array.from({ length: 18 }, (_, i) => ({
      index: i,
      freq_hz: 31 + i * 200,
      q: 1.0,
      gain_db: i % 2 === 0 ? 1.5 : -1.5,
      filter_type: 'Peaking' as const,
    }));
    wb.syncFromDevice(eighteenActive, -2.0, true);
    hwLimit = 8;
    const p1 = wb.writeToDeviceWithReport(true);
    const p2 = wb.writeToDeviceWithReport(true);
    expect(wb.isWritingHardware).toBe(true);
    expect(writeCalls).toBe(1);
    resolveWrite(true);
    const [r1, r2] = await Promise.all([p1, p2]);
    expect(r1).toEqual({ ok: true, truncatedCount: 10 });
    expect(r2).toEqual({ ok: false, truncatedCount: 0 });
    expect(wb.isWritingHardware).toBe(false);
    expect(wb.lastWriteTruncatedCount).toBe(10);
  });

  it('内置 13 套预设在段 0..7 零 Off，工作台禁用第 2 段下发 Peaking 0 dB 且第 10 段保留 Off', async () => {
    const { MM3A_CURATED_PRESETS } = await import('../mm3a-peq-presets');
    expect(MM3A_CURATED_PRESETS).toHaveLength(13);
    for (const preset of MM3A_CURATED_PRESETS) {
      expect(preset.bands).toHaveLength(8);
      for (let i = 0; i < 8; i++) {
        expect(preset.bands[i]?.filter_type, `${preset.id} band ${i}`).not.toBe('Off');
      }
    }

    const wb = new EqWorkbenchStore({ getHardwareBandLimit: () => 18 });
    expect(wb.applyBandCountPreset(12)).toBe(true);
    wb.toggleBandEnabled(2);
    wb.toggleBandEnabled(10);
    const payload = wb.buildHardwarePayload();
    expect(payload.bands[2]).toEqual({
      index: 2,
      freq_hz: 1_000,
      q: 0.75,
      gain_db: 0,
      filter_type: 'Peaking',
    });
    expect(payload.bands[10]?.filter_type).toBe('Off');
    wb.destroy();
  });

  it('toggleGlobalBypassLive 仅在可安全写 RAM 的 v2 上以 persist=false 实时直通并保护草稿不被平直快照覆盖', async () => {
    const calls: Array<{ bands: PeqBand[]; preGainDb: number; persist: boolean }> = [];
    let shouldFail = false;
    const wb = new EqWorkbenchStore({
      getHardwareBandLimit: () => 18,
      applyToDevice: async (bands, preGainDb, persist) => {
        calls.push({ bands, preGainDb, persist });
        return !shouldFail;
      },
    });

    const activeBands: PeqBand[] = Array.from({ length: 8 }, (_, i) => ({
      index: i,
      freq_hz: i === 0 ? 120 : 1_000 + i * 200,
      q: 1.0,
      gain_db: i === 0 ? 4.0 : 0,
      filter_type: 'Peaking',
    }));
    wb.syncFromDevice(activeBands, -4.0, true);
    expect(wb.dirty).toBe(false);

    // 1. 离线或原厂 Stock125（canLiveHardwareBypass=false）：绝不下发硬件写入
    const offlineOn = await wb.toggleGlobalBypassLive({ canLiveHardwareBypass: false });
    expect(offlineOn).toEqual({ bypass: true, hardwareApplied: false, ok: true });
    expect(calls).toHaveLength(0);
    const offlineOff = await wb.toggleGlobalBypassLive({ canLiveHardwareBypass: false });
    expect(offlineOff).toEqual({ bypass: false, hardwareApplied: false, ok: true });
    expect(calls).toHaveLength(0);

    // 2. v2 实时直通开启：发送 18 段平直 0 dB + preGainDb=0 + persist=false
    const enterRes = await wb.toggleGlobalBypassLive({ canLiveHardwareBypass: true });
    expect(enterRes).toEqual({ bypass: true, hardwareApplied: true, ok: true });
    expect(calls).toHaveLength(1);
    expect(calls[0]?.persist).toBe(false);
    expect(calls[0]?.preGainDb).toBe(0);
    expect(calls[0]?.bands).toHaveLength(18);
    expect(calls[0]?.bands[0]).toEqual({
      index: 0,
      freq_hz: 1_000,
      q: 0.75,
      gain_db: 0,
      filter_type: 'Peaking',
    });
    expect(calls[0]?.bands[8]?.filter_type).toBe('Off');

    // 后端推回平直快照时不得覆盖用户原本的草稿与基线
    wb.syncFromDevice(calls[0].bands, 0, false);
    expect(wb.bands[0].freq_hz).toBe(120);
    expect(wb.bands[0].gain_db).toBe(4.0);
    expect(wb.preGainDb).toBe(-4.0);
    expect(wb.dirty).toBe(false);

    // 3. 退出直通：若硬件写入失败，回滚 UI 状态以保持真实听感一致
    shouldFail = true;
    const failExit = await wb.toggleGlobalBypassLive({ canLiveHardwareBypass: true });
    expect(failExit).toEqual({ bypass: true, hardwareApplied: true, ok: false });
    expect(wb.globalBypass).toBe(true);

    // 4. 恢复成功：下发原活跃频段与 -4.0 dB 预增益，且严格 persist=false
    shouldFail = false;
    const exitRes = await wb.toggleGlobalBypassLive({ canLiveHardwareBypass: true });
    expect(exitRes).toEqual({ bypass: false, hardwareApplied: true, ok: true });
    expect(calls).toHaveLength(3);
    expect(calls[2]?.persist).toBe(false);
    expect(calls[2]?.preGainDb).toBe(-4.0);
    expect(calls[2]?.bands[0]?.freq_hz).toBe(120);
    expect(calls[2]?.bands[0]?.gain_db).toBe(4.0);
    wb.destroy();
  });
});

import { describe, expect, it } from 'vitest';
import { VU_METER_CONFIG } from '../constants';
import {
  createSilentBallistics,
  dbToActiveSegmentCount,
  dbToNormalized,
  dbToSegmentIndex,
  formatDbfsReadout,
  normalizedToDb,
  rawPeakToDbfs,
  rawPeakToNormalized,
  resolveFloatingPeakIndex,
  segmentColorZone,
  stepChannelBallistics,
  VU_SCALE_KNOTS,
} from '../vu-meter-math';

describe('vu-meter-math: 固件真对数 dBFS 标尺、色区与单段峰值', () => {
  it('按固件 0..65535 峰峰值真量程精确换算 dBFS，修正 32768 导致的 +6 dB 偏差', () => {
    expect(VU_METER_CONFIG.PEAK_SCALE).toBe(65_535);
    expect(rawPeakToDbfs(0)).toBe(Number.NEGATIVE_INFINITY);
    expect(rawPeakToDbfs(-10)).toBe(Number.NEGATIVE_INFINITY);
    expect(rawPeakToDbfs(65_535)).toBeCloseTo(0, 5);
    // 32768 在 0..65535 满量程下应为 -6.02 dBFS，而非旧代码的 0.0 dBFS
    expect(rawPeakToDbfs(32_768)).toBeCloseTo(-6.0205, 3);
    // 固件削波阈值 0xFE00 (65024) 位于约 -0.068 dBFS
    expect(rawPeakToDbfs(0xfe00)).toBeCloseTo(-0.068, 2);
    // 固件自动待机静默门槛 0xD2 (210) 低于 -48 dBFS 底噪下限
    expect(rawPeakToDbfs(0xd2)).toBeLessThan(VU_METER_CONFIG.FLOOR_DB);
    expect(rawPeakToNormalized(0xd2)).toBe(0);
    expect(formatDbfsReadout(rawPeakToDbfs(0xd2))).toBe('-∞ dB');
    expect(formatDbfsReadout(0)).toBe('0.0 dB');
    expect(formatDbfsReadout(-0.01)).toBe('0.0 dB');
    expect(formatDbfsReadout(-6.02)).toBe('-6.0 dB');
  });

  it('底部刻度锚点与 dbToNormalized / normalizedToDb 精确可逆且严格对齐 24 段边界', () => {
    for (const knot of VU_SCALE_KNOTS) {
      expect(dbToNormalized(knot.db)).toBeCloseTo(knot.normalized, 10);
      expect(normalizedToDb(knot.normalized)).toBeCloseTo(knot.db, 10);
      // 每个刻度均落在 24 段的精确整数分界上
      expect(Math.round(knot.normalized * 24)).toBeCloseTo(knot.normalized * 24, 10);
    }
    // 任意采样点双向往返误差 < 1e-9
    for (const sampleDb of [-47.5, -36, -24, -14.2, -9.5, -6, -3.5, -1.2, -0.1]) {
      expect(normalizedToDb(dbToNormalized(sampleDb))).toBeCloseTo(sampleDb, 8);
    }
  });

  it('色区阈值严格对齐 -9 dB 与 -3 dB 刻度，-3 dB 以下绝不误亮红色段', () => {
    // 0..15 为绿区 (< -9 dB)，16..19 为琥珀区 (-9..-3 dB)，20..23 为玫红区 (>= -3 dB)
    for (let i = 0; i < 16; i++) {
      expect(segmentColorZone(i)).toBe('emerald');
    }
    for (let i = 16; i < 20; i++) {
      expect(segmentColorZone(i)).toBe('amber');
    }
    for (let i = 20; i < 24; i++) {
      expect(segmentColorZone(i)).toBe('rose');
    }

    // 边界电平精确命中对应色区
    expect(segmentColorZone(dbToSegmentIndex(-9.1))).toBe('emerald');
    expect(segmentColorZone(dbToSegmentIndex(-9.0))).toBe('amber');
    expect(segmentColorZone(dbToSegmentIndex(-3.1))).toBe('amber');
    expect(segmentColorZone(dbToSegmentIndex(-3.0))).toBe('rose');
    expect(segmentColorZone(dbToSegmentIndex(0))).toBe('rose');
  });

  it('离散峰值严格只对应单一索引且仅当高于条形时浮空显示', () => {
    expect(dbToSegmentIndex(Number.NEGATIVE_INFINITY)).toBe(-1);
    expect(dbToSegmentIndex(-48)).toBe(-1);
    expect(dbToActiveSegmentCount(-48)).toBe(0);

    // 任意浮点电平均仅映射到单个离散段索引
    for (const db of [-47.9, -44.6, -30, -18, -9.01, -9, -6, -3.01, -3, -0.2, 0]) {
      const idx = dbToSegmentIndex(db);
      expect(Number.isInteger(idx)).toBe(true);
      expect(idx).toBeGreaterThanOrEqual(0);
      expect(idx).toBeLessThan(24);
    }

    // 峰值高于条形 -> 返回唯一浮空索引；峰值等于或低于条形 -> 返回 -1
    const floating = resolveFloatingPeakIndex(-42, -6);
    expect(floating).toBe(dbToSegmentIndex(-6));
    expect(resolveFloatingPeakIndex(-6, -6)).toBe(-1);
    expect(resolveFloatingPeakIndex(-3, -12)).toBe(-1);
  });
});

describe('vu-meter-math: 时间基准弹道与自动停表收敛', () => {
  it('支持瞬态捕获、平滑条形回落、峰值驻留后平滑下跌，并在无新输入时完全收敛归零', () => {
    let state = createSilentBallistics();

    // 1. 瞬态到达 -6 dBFS：条形与峰值立即捕获
    const hit = stepChannelBallistics(state, -6, 0);
    state = hit.state;
    expect(state.barDb).toBeCloseTo(-6, 5);
    expect(state.peakDb).toBeCloseTo(-6, 5);
    expect(state.peakHoldRemainingMs).toBe(VU_METER_CONFIG.PEAK_HOLD_MS);
    expect(hit.settled).toBe(true);

    // 2. 切入静默（-Infinity）：在驻留窗口内（600 ms < 700 ms）条形平滑下跌，峰值保持在 -6 dB
    for (let t = 0; t < 600; t += 20) {
      const res = stepChannelBallistics(state, Number.NEGATIVE_INFINITY, 20);
      state = res.state;
      expect(res.settled).toBe(false);
    }
    expect(state.barDb).toBeLessThan(-25);
    expect(state.peakDb).toBeCloseTo(-6, 5);

    // 3. 超过 700 ms 驻留期后，峰值以 20 dB/s 平滑回落（无需任何新遥测输入）
    for (let t = 0; t < 600; t += 20) {
      const res = stepChannelBallistics(state, Number.NEGATIVE_INFINITY, 20);
      state = res.state;
    }
    expect(state.peakDb).toBeLessThan(-14);
    expect(state.peakDb).toBeGreaterThan(-20);

    // 4. 继续按时间推进至完全收敛（settled === true），可立即停止 rAF
    let settled = false;
    for (let i = 0; i < 200; i++) {
      const res = stepChannelBallistics(state, Number.NEGATIVE_INFINITY, 20);
      state = res.state;
      if (res.settled) {
        settled = true;
        break;
      }
    }
    expect(settled).toBe(true);
    expect(state.barDb).toBe(VU_METER_CONFIG.FLOOR_DB);
    expect(state.peakDb).toBe(VU_METER_CONFIG.FLOOR_DB);
  });

  it('reducedMotion (instant=true) 立即对齐目标并收敛，零持续动画帧', () => {
    const start = { barDb: -6, peakDb: -2, peakHoldRemainingMs: 500 };
    const res = stepChannelBallistics(start, -30, 16, { instant: true });
    expect(res.settled).toBe(true);
    expect(res.state.barDb).toBe(-30);
    expect(res.state.peakDb).toBe(-30);
    expect(res.state.peakHoldRemainingMs).toBe(0);
  });

  it('超大 dt（后台切回）被限幅到 MAX_DT_MS，防止弹道瞬间跳变', () => {
    const start = { barDb: -6, peakDb: -6, peakHoldRemainingMs: 0 };
    const res = stepChannelBallistics(start, Number.NEGATIVE_INFINITY, 5_000);
    const maxBarDrop = (VU_METER_CONFIG.BAR_RELEASE_DB_PER_SEC * VU_METER_CONFIG.MAX_DT_MS) / 1_000;
    expect(start.barDb - res.state.barDb).toBeCloseTo(maxBarDrop, 5);
  });
});

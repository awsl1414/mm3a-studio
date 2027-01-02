import { VU_METER_CONFIG } from './constants';

export type VuColorZone = 'emerald' | 'amber' | 'rose';

export interface VuScaleKnot {
  readonly db: number;
  readonly normalized: number;
  readonly label: string;
}

export interface VuChannelBallistics {
  /** 当前平滑条形电平（dBFS，`<= FLOOR_DB` 表示静默）。 */
  barDb: number;
  /** 当前峰值保持电平（dBFS，`<= FLOOR_DB` 表示无可见峰值）。 */
  peakDb: number;
  /** 峰值保持剩余停顿时间（ms）。 */
  peakHoldRemainingMs: number;
}

export interface VuBallisticsStepResult {
  readonly state: VuChannelBallistics;
  /** 条形与峰值均已收敛至目标电平，外部 rAF 循环可立即停表实现 0% 空闲 CPU/GPU。 */
  readonly settled: boolean;
}

/**
 * 演播室分段对数 dBFS 刻度锚点（24 段精确对齐，顶部 -18..0 dBFS 分辨率逐级加密）：
 * - `-48 .. -30 dB`：5 段（3.60 dB/段）
 * - `-30 .. -18 dB`：5 段（2.40 dB/段）
 * - `-18 ..  -9 dB`：6 段（1.50 dB/段） -> 绿区 `0..15`（严格 `< -9 dB`）
 * - ` -9 ..  -3 dB`：4 段（1.50 dB/段） -> 琥珀区 `16..19`（`-9..-3 dB`）
 * - ` -3 ..   0 dB`：4 段（0.75 dB/段） -> 玫红区 `20..23`（`>= -3 dB`）
 */
export const VU_SCALE_KNOTS: readonly VuScaleKnot[] = [
  { db: -48, normalized: 0 / 24, label: '-48' },
  { db: -30, normalized: 5 / 24, label: '-30' },
  { db: -18, normalized: 10 / 24, label: '-18' },
  { db: -9, normalized: 16 / 24, label: '-9' },
  { db: -3, normalized: 20 / 24, label: '-3' },
  { db: 0, normalized: 24 / 24, label: '0' },
] as const;

const SEGMENT_BOUNDARY_EPSILON = 1e-9;

/**
 * 将固件原始 16-bit 峰峰值（`0..65535`）转换为真对数 dBFS（`(-Infinity, 0]`）。
 */
export function rawPeakToDbfs(raw: number): number {
  if (!Number.isFinite(raw) || raw <= 0) return Number.NEGATIVE_INFINITY;
  const clamped = Math.min(VU_METER_CONFIG.PEAK_SCALE, raw);
  return 20 * Math.log10(clamped / VU_METER_CONFIG.PEAK_SCALE);
}

/**
 * 将 dBFS 值按单调分段演播室标尺映射到 `[0, 1]` 归一化位置；
 * 数值读数、条形填充、色区阈值与底部刻度 X 坐标全部共享本函数作为单一真相源。
 */
export function dbToNormalized(dbfs: number): number {
  if (!Number.isFinite(dbfs) || dbfs <= VU_METER_CONFIG.FLOOR_DB) return 0;
  if (dbfs >= VU_METER_CONFIG.CEILING_DB) return 1;

  for (let i = 0; i < VU_SCALE_KNOTS.length - 1; i++) {
    const lo = VU_SCALE_KNOTS[i];
    const hi = VU_SCALE_KNOTS[i + 1];
    if (dbfs <= hi.db) {
      const ratio = (dbfs - lo.db) / (hi.db - lo.db);
      return lo.normalized + ratio * (hi.normalized - lo.normalized);
    }
  }
  return 1;
}

/**
 * `dbToNormalized` 的精确反函数：将 `[0, 1]` 归一化位置还原为对应 dBFS 刻度。
 */
export function normalizedToDb(normalized: number): number {
  if (!Number.isFinite(normalized) || normalized <= 0) return VU_METER_CONFIG.FLOOR_DB;
  if (normalized >= 1) return VU_METER_CONFIG.CEILING_DB;

  for (let i = 0; i < VU_SCALE_KNOTS.length - 1; i++) {
    const lo = VU_SCALE_KNOTS[i];
    const hi = VU_SCALE_KNOTS[i + 1];
    if (normalized <= hi.normalized) {
      const ratio = (normalized - lo.normalized) / (hi.normalized - lo.normalized);
      return lo.db + ratio * (hi.db - lo.db);
    }
  }
  return VU_METER_CONFIG.CEILING_DB;
}

/**
 * 将原始硬件峰峰值（`0..65535`）直接转换为对数标尺 `[0, 1]` 能量值，
 * 供 VuMeter、桌宠、听感助手与环境律动共用，统一静默底噪门限与听感动态。
 */
export function rawPeakToNormalized(raw: number): number {
  return dbToNormalized(rawPeakToDbfs(raw));
}

/**
 * 格式化 dBFS 数值读数；低于或等于底噪下限（`-48 dB`）时返回 `'-∞ dB'`。
 */
export function formatDbfsReadout(dbfs: number): string {
  if (!Number.isFinite(dbfs) || dbfs <= VU_METER_CONFIG.FLOOR_DB) {
    return '-∞ dB';
  }
  const clamped = Math.max(VU_METER_CONFIG.FLOOR_DB, Math.min(VU_METER_CONFIG.CEILING_DB, dbfs));
  const rounded = Math.abs(clamped) < 0.05 ? 0 : clamped;
  return `${rounded.toFixed(1)} dB`;
}

/**
 * 返回离散段 `index`（`0..segments-1`）对应的色区（严格对齐 `-9 dB` 与 `-3 dB` 刻度）。
 */
export function segmentColorZone(
  index: number,
  segments: number = VU_METER_CONFIG.SEGMENTS,
): VuColorZone {
  const segStartDb = normalizedToDb(index / segments);
  if (segStartDb >= VU_METER_CONFIG.ROSE_DB - SEGMENT_BOUNDARY_EPSILON) {
    return 'rose';
  }
  if (segStartDb >= VU_METER_CONFIG.AMBER_DB - SEGMENT_BOUNDARY_EPSILON) {
    return 'amber';
  }
  return 'emerald';
}

/**
 * 将电平（dBFS）映射为单个离散段索引 `0..segments-1`；静默时返回 `-1`。
 * 峰值保持严格点亮此单一索引，绝不同时点亮相邻两段。
 */
export function dbToSegmentIndex(
  dbfs: number,
  segments: number = VU_METER_CONFIG.SEGMENTS,
): number {
  if (!Number.isFinite(dbfs) || dbfs <= VU_METER_CONFIG.FLOOR_DB) {
    return -1;
  }
  const norm = dbToNormalized(dbfs);
  return Math.min(
    segments - 1,
    Math.max(0, Math.floor(norm * segments + SEGMENT_BOUNDARY_EPSILON)),
  );
}

/**
 * 返回当前条形电平应点亮的连续段数（`0..segments`），对应点亮索引 `0..count-1`。
 */
export function dbToActiveSegmentCount(
  dbfs: number,
  segments: number = VU_METER_CONFIG.SEGMENTS,
): number {
  const idx = dbToSegmentIndex(dbfs, segments);
  return idx < 0 ? 0 : idx + 1;
}

/**
 * 返回独立浮空峰值保持段索引；仅当峰值严格高于当前条形最高段时返回 `peakIndex`，否则返回 `-1`。
 */
export function resolveFloatingPeakIndex(
  barDb: number,
  peakDb: number,
  segments: number = VU_METER_CONFIG.SEGMENTS,
): number {
  const peakIdx = dbToSegmentIndex(peakDb, segments);
  if (peakIdx < 0) return -1;
  const activeMaxIdx = dbToSegmentIndex(barDb, segments);
  return peakIdx > activeMaxIdx ? peakIdx : -1;
}

export function createSilentBallistics(): VuChannelBallistics {
  return {
    barDb: VU_METER_CONFIG.FLOOR_DB,
    peakDb: VU_METER_CONFIG.FLOOR_DB,
    peakHoldRemainingMs: 0,
  };
}

/**
 * 推进单声道时间弹道状态（`dtMs` 来自 `requestAnimationFrame` 时间差）：
 * - 瞬态起音（bar 上升立即捕获）；
 * - 平滑回落（bar 约 `36 dB/s`）；
 * - 峰值驻留（`700 ms`）后以 `20 dB/s` 平滑回落，即使没有新遥测帧也会按真实时间归零；
 * - `instant: true`（减少动效）下直接对齐目标值并立即收敛。
 */
export function stepChannelBallistics(
  prev: VuChannelBallistics,
  targetRawDb: number,
  dtMs: number,
  options?: { instant?: boolean },
): VuBallisticsStepResult {
  const floorDb = VU_METER_CONFIG.FLOOR_DB;
  const ceilingDb = VU_METER_CONFIG.CEILING_DB;
  const eps = VU_METER_CONFIG.SETTLE_EPSILON_DB;
  const targetDb =
    !Number.isFinite(targetRawDb) || targetRawDb <= floorDb
      ? floorDb
      : Math.min(ceilingDb, targetRawDb);

  if (options?.instant) {
    return {
      state: {
        barDb: targetDb,
        peakDb: targetDb,
        peakHoldRemainingMs: 0,
      },
      settled: true,
    };
  }

  const clampedDtMs = Math.max(
    0,
    Math.min(VU_METER_CONFIG.MAX_DT_MS, Number.isFinite(dtMs) ? dtMs : 0),
  );
  const dtSec = clampedDtMs / 1_000;

  let nextBarDb: number;
  if (targetDb >= prev.barDb) {
    nextBarDb = targetDb;
  } else {
    nextBarDb = Math.max(targetDb, prev.barDb - VU_METER_CONFIG.BAR_RELEASE_DB_PER_SEC * dtSec);
    if (Math.abs(nextBarDb - targetDb) <= eps) {
      nextBarDb = targetDb;
    }
  }

  const floorForPeak = Math.max(nextBarDb, targetDb);
  let nextPeakDb: number;
  let nextHoldMs: number;

  if (targetDb >= prev.peakDb && targetDb > floorDb) {
    nextPeakDb = targetDb;
    nextHoldMs = VU_METER_CONFIG.PEAK_HOLD_MS;
  } else if (prev.peakDb > floorDb) {
    if (prev.peakHoldRemainingMs > 0) {
      const remaining = prev.peakHoldRemainingMs - clampedDtMs;
      if (remaining >= 0) {
        nextPeakDb = Math.max(prev.peakDb, floorForPeak);
        nextHoldMs = remaining;
      } else {
        nextHoldMs = 0;
        const fallSec = -remaining / 1_000;
        nextPeakDb = Math.max(
          floorForPeak,
          prev.peakDb - VU_METER_CONFIG.PEAK_FALL_DB_PER_SEC * fallSec,
        );
      }
    } else {
      nextHoldMs = 0;
      nextPeakDb = Math.max(
        floorForPeak,
        prev.peakDb - VU_METER_CONFIG.PEAK_FALL_DB_PER_SEC * dtSec,
      );
    }
    if (nextPeakDb - floorForPeak <= eps) {
      nextPeakDb = floorForPeak;
    }
  } else {
    nextPeakDb = floorDb;
    nextHoldMs = 0;
  }

  const barSettled = Math.abs(nextBarDb - targetDb) <= eps;
  const peakSettled = nextPeakDb <= floorForPeak + eps;

  return {
    state: {
      barDb: nextBarDb,
      peakDb: nextPeakDb,
      peakHoldRemainingMs: nextHoldMs,
    },
    settled: barSettled && peakSettled,
  };
}

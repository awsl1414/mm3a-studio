/**
 * MM3A 动态主音量缩放、dB 映射、步进增量与刻度辅助（SSOT）。
 * 同时支持 v2.2+ 精细 100 档（0.50 dB/步，-50.0..=0.0 dB）与原厂/旧版 16 档（-45.0..=0.0 dB）。
 */

export const MASTER_VOL_MAX_LEGACY = 16;
export const MASTER_VOL_MAX_FINE = 100;
export const MASTER_VOL_RANGE_DB_LEGACY = 45.0;
export const MASTER_VOL_RANGE_DB_FINE = 50.0;

/** 规范化硬件主音量档位上限（异常值防御性回退至旧版 16 档）。 */
export function resolveMasterVolumeMax(maxVol?: number | null): number {
  if (typeof maxVol === 'number' && Number.isFinite(maxVol) && maxVol >= 1) {
    return Math.round(maxVol);
  }
  return MASTER_VOL_MAX_LEGACY;
}

/** 相对主音量快捷步进增量集合（旧版 16 档基线）。 */
export const VOLUME_STEP_DELTAS = [-2, -1, 1, 2] as const;
export type VolumeStepDelta = (typeof VOLUME_STEP_DELTAS)[number];

/** 主控台相对音量模式的扩展原子步进增量集合（旧版 16 档基线）。 */
export const VOLUME_STEP_DELTAS_EXTENDED = [-3, -2, -1, 1, 2, 3] as const;
export type ExtendedVolumeStepDelta = (typeof VOLUME_STEP_DELTAS_EXTENDED)[number];

/** 按真实硬件主音量上限返回相对步进增量集合：`>= 100` 返回 `±1 / ±5`（扩展含 `±10`），`<= 32` 返回 `±1 / ±2`（扩展含 `±3`）。 */
export function getVolumeStepDeltas(
  maxVol: number = MASTER_VOL_MAX_LEGACY,
  extended = false,
): readonly number[] {
  const effectiveMax = resolveMasterVolumeMax(maxVol);
  if (effectiveMax >= MASTER_VOL_MAX_FINE) {
    return extended ? [-10, -5, -1, 1, 5, 10] : [-5, -1, 1, 5];
  }
  return extended ? VOLUME_STEP_DELTAS_EXTENDED : VOLUME_STEP_DELTAS;
}

export interface VolumeQuickTarget {
  readonly percent: number;
  readonly step: number;
  readonly label: string;
}

/** 主控台绝对音量模式的快捷目标档位（旧版 16 档基线）。 */
export const ABSOLUTE_VOLUME_QUICK_TARGETS = [
  { percent: 25, step: 4 },
  { percent: 50, step: 8 },
  { percent: 75, step: 12 },
  { percent: 100, step: 16 },
] as const;

/** 按真实硬件主音量上限返回 25%/50%/75%/100% 绝对音量快捷目标与展示文案。 */
export function getAbsoluteVolumeQuickTargets(
  maxVol: number = MASTER_VOL_MAX_LEGACY,
): readonly VolumeQuickTarget[] {
  const effectiveMax = resolveMasterVolumeMax(maxVol);
  if (effectiveMax === MASTER_VOL_MAX_FINE) {
    return [
      { percent: 25, step: 25, label: '25%' },
      { percent: 50, step: 50, label: '50%' },
      { percent: 75, step: 75, label: '75%' },
      { percent: 100, step: 100, label: '100%' },
    ];
  }
  return [25, 50, 75, 100].map((percent) => {
    const step = Math.round((percent / 100) * effectiveMax);
    return { percent, step, label: `${percent}% (${step})` };
  });
}

export interface VolumeScaleTick {
  readonly step: number;
  readonly desktopLabel: string;
  readonly mobileLabel: string;
}

/** 按真实硬件主音量上限将硬件步进映射为有限分贝值（对齐 `mm3a_protocol::master_volume_step_to_db`）。 */
export function volumeStepToDb(step: number, maxVol: number = MASTER_VOL_MAX_LEGACY): number {
  const effectiveMax = resolveMasterVolumeMax(maxVol);
  const rangeDb =
    effectiveMax >= MASTER_VOL_MAX_FINE ? MASTER_VOL_RANGE_DB_FINE : MASTER_VOL_RANGE_DB_LEGACY;
  const clamped = Math.max(0, Math.min(effectiveMax, Math.round(step)));
  return (clamped / effectiveMax) * rangeDb - rangeDb;
}

/** 按真实硬件主音量上限返回主控台滑块 5 档分贝刻度。 */
export function getVolumeScaleTicks(
  maxVol: number = MASTER_VOL_MAX_LEGACY,
): readonly VolumeScaleTick[] {
  const effectiveMax = resolveMasterVolumeMax(maxVol);
  const ratios = [0, 0.25, 0.5, 0.75, 1] as const;
  return ratios.map((ratio) => {
    const step = Math.round(ratio * effectiveMax);
    const db = volumeStepToDb(step, effectiveMax);
    const desktopDb = Math.abs(db) < 0.05 ? '0.0' : db.toFixed(1);
    const mobileLabel = ratio === 1 ? '0 dB' : `${Math.round(db)}`;
    return {
      step,
      desktopLabel: `${desktopDb} dB (${step})`,
      mobileLabel,
    };
  });
}

/** 按真实硬件主音量上限执行相对步进并安全钳位至 `0..=maxVol`。 */
export function computeSteppedVolume(
  currentStep: number,
  delta: number,
  maxVol: number = MASTER_VOL_MAX_LEGACY,
): number {
  const effectiveMax = resolveMasterVolumeMax(maxVol);
  return Math.max(0, Math.min(effectiveMax, Math.round(currentStep + delta)));
}

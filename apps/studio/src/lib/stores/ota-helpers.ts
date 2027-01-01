import { FOT_CONSTANTS } from '../constants';
import type { FirmwareTrack, OtaStatusDto, OtaTargetProfile, PatchProfileId } from '../types';

export const OTA_TARGET_PROFILE_IDS: readonly OtaTargetProfile[] = [
  'v2-full',
  'v2-lite',
  'v2-debug',
  'stock-1.2.5',
];

export const OTA_SAFETY_STEP_COUNT = 5;

export const OFFICIAL_BASELINE_VERSION = '1.2.5';

export type FotPrecheckErrorCode =
  'mislabeled_qualcomm_e10' | 'invalid_size' | 'invalid_magic' | 'invalid_product_id';

export type PreparedFirmwareSource =
  'auto_download' | 'auto_cache' | 'local_import' | 'local_build';

export interface FotPrecheckResult {
  valid: boolean;
  fileName: string;
  sizeBytes: number;
  errorCode: FotPrecheckErrorCode | null;
  actualProductId?: string;
}

export type OtaStatusNotice =
  | { kind: 'fot_valid'; fileName: string; sizeBytes: number }
  | {
      kind: 'fot_error';
      errorCode: FotPrecheckErrorCode;
      sizeBytes: number;
      actualProductId?: string;
    }
  | { kind: 'file_read_failed' }
  | { kind: 'patch_built'; fileName: string; profile: PatchProfileId; xresSilentPack: boolean }
  | {
      kind: 'official_prepared';
      fileName: string;
      profile: OtaTargetProfile;
      fromCache: boolean;
      baselineVersion: string;
      xresSilentPack: boolean;
    }
  | { kind: 'rollback_selected' }
  | { kind: 'preflight_ready' }
  | { kind: 'preflight_blocked'; reason: string }
  | { kind: 'ota_in_progress'; phase: 'handshaking' | 'streaming'; target: OtaTargetProfile }
  | { kind: 'post_commit_hold_active'; remainingSec: number }
  | { kind: 'ota_completed'; target: OtaTargetProfile; sourceTrack?: FirmwareTrack | null }
  | { kind: 'ota_failed'; message: string }
  | { kind: 'preview_simulated'; target: OtaTargetProfile }
  | { kind: 'preview_switched'; target: OtaTargetProfile }
  | { kind: 'ready_for_ble_flash' };

export function isSameOtaStatus(
  prev: OtaStatusDto,
  next: OtaStatusDto,
  minHoldMs: number,
  holdRemainingMs: number,
): boolean {
  return (
    prev.phase === next.phase &&
    prev.blocksSent === next.blocksSent &&
    prev.totalBlocks === next.totalBlocks &&
    prev.minPostCommitHoldMs === minHoldMs &&
    prev.holdRemainingMs === holdRemainingMs &&
    prev.lastError === next.lastError
  );
}

export function isTerminalOtaPhase(phase: OtaStatusDto['phase']): boolean {
  return (
    phase === 'completed' || phase === 'failed' || phase === 'idle' || phase === 'preview_simulated'
  );
}

export function resolveTerminalOtaNotice(
  status: OtaStatusDto,
  prevPhase: OtaStatusDto['phase'],
  selectedTarget: OtaTargetProfile,
  sourceTrack: FirmwareTrack | null,
  currentNotice: OtaStatusNotice | null,
): OtaStatusNotice | null {
  if (status.phase === 'completed') {
    return { kind: 'ota_completed', target: selectedTarget, sourceTrack };
  }
  if (status.phase === 'failed') {
    return { kind: 'ota_failed', message: status.lastError ?? 'BLE FF15 OTA failed' };
  }
  if (status.phase === 'preview_simulated') {
    return { kind: 'preview_simulated', target: selectedTarget };
  }
  if (
    prevPhase === 'post_commit_hold' ||
    prevPhase === 'handshaking' ||
    prevPhase === 'streaming'
  ) {
    return null;
  }
  return currentNotice;
}

/**
 * 解析固件语义版本号（支持 `v1.2.5`、`1.2.5`、`1.3`），非法格式返回 `null`。
 */
export function parseFirmwareVersion(
  raw: string | null | undefined,
): [number, number, number] | null {
  if (!raw) return null;
  const cleaned = raw.trim().replace(/^[vV]/, '').split('-')[0] ?? '';
  if (!cleaned) return null;
  const parts = cleaned.split('.');
  if (parts.length < 2 || parts.length > 3) return null;
  const nums = parts.map((p) => (/^\d+$/.test(p) ? Number.parseInt(p, 10) : Number.NaN));
  if (nums.some((n) => !Number.isFinite(n) || n < 0)) return null;
  return [nums[0] ?? 0, nums[1] ?? 0, nums[2] ?? 0];
}

/**
 * 判断候选固件语义版本号是否严格高于基准版本号。
 */
export function isFirmwareVersionGreater(
  candidate: string | null | undefined,
  baseline: string = OFFICIAL_BASELINE_VERSION,
): boolean {
  const c = parseFirmwareVersion(candidate);
  const b = parseFirmwareVersion(baseline);
  if (!c || !b) return false;
  if (c[0] !== b[0]) return c[0] > b[0];
  if (c[1] !== b[1]) return c[1] > b[1];
  return c[2] > b[2];
}

/**
 * 前端侧 `.fot` 快速预检门禁（Fail-Closed，实际刷写前仍由 Rust `mm3a-fot::inspect_fot` 执行全扇区 CRC-16 与 SHA-256 校验）。
 * 仅返回结构化错误码与上下文参数，展示文案由渲染层按当前 `i18nStore.locale` 实时派生。
 */
export function precheckFotBuffer(fileName: string, buffer: ArrayBuffer): FotPrecheckResult {
  const bytes = new Uint8Array(buffer);
  const sizeBytes = bytes.byteLength;
  const qualcommMagicLen = FOT_CONSTANTS.QUALCOMM_MAGIC.length;

  // 勘误 E-10：显式识别官方误标为 MM3A-1.2.2.bin 的高通 APPUHDR5 固件。
  if (sizeBytes >= qualcommMagicLen) {
    const prefix = String.fromCharCode(...bytes.slice(0, qualcommMagicLen));
    if (prefix === FOT_CONSTANTS.QUALCOMM_MAGIC || sizeBytes === FOT_CONSTANTS.QUALCOMM_122_SIZE) {
      return {
        valid: false,
        fileName,
        sizeBytes,
        errorCode: 'mislabeled_qualcomm_e10',
      };
    }
  }

  if (sizeBytes !== FOT_CONSTANTS.EXPECTED_SIZE) {
    return {
      valid: false,
      fileName,
      sizeBytes,
      errorCode: 'invalid_size',
    };
  }

  const magicValid = FOT_CONSTANTS.MAGIC_BYTES.every((expected, idx) => bytes[idx] === expected);
  if (!magicValid) {
    return {
      valid: false,
      fileName,
      sizeBytes,
      errorCode: 'invalid_magic',
    };
  }

  const view = new DataView(buffer);
  const romProductId = view.getUint32(FOT_CONSTANTS.ROM_PRODUCT_ID_OFFSET, true);
  if (romProductId !== FOT_CONSTANTS.ROM_PRODUCT_ID) {
    return {
      valid: false,
      fileName,
      sizeBytes,
      errorCode: 'invalid_product_id',
      actualProductId: `0x${romProductId.toString(16).toUpperCase().padStart(8, '0')}`,
    };
  }

  return {
    valid: true,
    fileName,
    sizeBytes,
    errorCode: null,
  };
}

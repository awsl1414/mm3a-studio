import { FOT_CONSTANTS, PEQ_LIMITS } from '../constants';
import type {
  FirmwareTrack,
  InputSource,
  OtaStatusDto,
  OtaTargetProfile,
  PatchProfileId,
} from '../types';

export const OTA_TARGET_PROFILE_IDS: readonly OtaTargetProfile[] = [
  'v2-full',
  'v2-lite',
  'v2-debug',
  'stock-1.2.5',
];

export const OTA_SAFETY_STEP_COUNT = 5;

export const OFFICIAL_BASELINE_VERSION = '1.2.5';

export function isOtaPhaseActive(phase: string): boolean {
  return phase === 'handshaking' || phase === 'streaming' || phase === 'post_commit_hold';
}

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

export interface OtaLinkSnapshot {
  connected: boolean;
  transportMode: string;
  inputSource: InputSource;
  firmwareTrack: FirmwareTrack;
  previewMode?: boolean;
}

/**
 * 将底层 `transportMode` 规范化为影响 OTA 安全预检的四态分类（`ble`/`usb`/`dual`/`disconnected`）。
 */
export function classifyOtaTransportMode(connected: boolean, transportMode: string): string {
  if (!connected) return 'disconnected';
  const lower = transportMode.trim().toLowerCase();
  if (!lower || lower === 'disconnected' || lower === 'powered_off') return 'disconnected';
  const hasUsb = lower.includes('usb') || lower.includes('hid');
  const hasBle = lower.includes('ble') || lower.includes('gaia') || lower.includes('gatt');
  if (lower.includes('dual') || (hasUsb && hasBle)) return 'dual';
  if (hasUsb) return 'usb';
  if (hasBle) return 'ble';
  return lower;
}

/**
 * 构建用于判定 OTA 预检结果是否失效的实时设备拓扑指纹。
 */
export function buildOtaLinkKey(snapshot: OtaLinkSnapshot, previewMode?: boolean): string {
  const mode = classifyOtaTransportMode(snapshot.connected, snapshot.transportMode);
  const preview = previewMode ?? snapshot.previewMode ?? false;
  return `${snapshot.connected ? '1' : '0'}|${mode}|${snapshot.inputSource}|${snapshot.firmwareTrack}|${preview ? '1' : '0'}`;
}

export function hasLinkDependentPreflightState(
  preflight: unknown,
  isRunningPreflight: boolean,
  checklist: readonly boolean[],
  statusNotice: OtaStatusNotice | null,
): boolean {
  return (
    preflight !== null ||
    isRunningPreflight ||
    Boolean(checklist[0]) ||
    Boolean(checklist[1]) ||
    isPreflightNotice(statusNotice)
  );
}

export function resolveStartOtaBlockingError(input: {
  profileMismatch: boolean;
  detectedPatchProfile: OtaTargetProfile | null;
  selectedTarget: OtaTargetProfile;
  preflightReady: boolean;
  preflightBlockingReason: string | null | undefined;
  allChecked: boolean;
  fotValidated: boolean;
  isOtaActive: boolean;
  isFlashing: boolean;
}): import('../types').CommandError | null {
  if (input.profileMismatch && input.detectedPatchProfile) {
    return buildStartOtaMismatchError(input.selectedTarget, input.detectedPatchProfile);
  }
  if (
    !input.preflightReady &&
    input.allChecked &&
    input.fotValidated &&
    !input.isOtaActive &&
    !input.isFlashing
  ) {
    return buildStartOtaPreflightError(input.preflightBlockingReason ?? 'ota_preflight_failed');
  }
  return null;
}

export function isPreflightNotice(notice: OtaStatusNotice | null): boolean {
  return notice?.kind === 'preflight_ready' || notice?.kind === 'preflight_blocked';
}

export function resetLinkDependentChecklist(checklist: readonly boolean[]): boolean[] {
  if (!checklist[0] && !checklist[1]) return [...checklist];
  return checklist.map((val, idx) => (idx === 0 || idx === 1 ? false : val));
}

export function createEmptyChecklist(): boolean[] {
  return Array.from({ length: OTA_SAFETY_STEP_COUNT }, () => false);
}

export function resolveInspectPathArgs<T>(
  transportOrPath: T | string,
  maybePath: string | undefined,
  resolveTransport: (explicit?: T | null) => T | null,
): { transport: T | null; path: string } {
  if (typeof transportOrPath === 'string') {
    return { transport: resolveTransport(), path: transportOrPath };
  }
  return { transport: resolveTransport(transportOrPath), path: maybePath ?? '' };
}

export function resolveBuildOfflinePatchArgs<T>(
  transportOrProfile: T | PatchProfileId,
  profileOrBaseline: PatchProfileId | string,
  baselineOrSilent: string | boolean,
  maybeSilent: boolean | undefined,
  resolveTransport: (explicit?: T | null) => T | null,
): {
  transport: T | null;
  profile: PatchProfileId;
  baselinePath: string;
  xresSilentPack: boolean;
} {
  const isImplicit = typeof transportOrProfile === 'string';
  return {
    transport: isImplicit ? resolveTransport() : resolveTransport(transportOrProfile),
    profile: (isImplicit ? transportOrProfile : profileOrBaseline) as PatchProfileId,
    baselinePath: (isImplicit ? profileOrBaseline : baselineOrSilent) as string,
    xresSilentPack: Boolean(isImplicit ? baselineOrSilent : maybeSilent),
  };
}

export function buildFotBytesNotice(fileName: string, result: FotPrecheckResult): OtaStatusNotice {
  return result.valid
    ? { kind: 'fot_valid', fileName, sizeBytes: result.sizeBytes }
    : {
        kind: 'fot_error',
        errorCode: result.errorCode ?? 'invalid_size',
        sizeBytes: result.sizeBytes,
        actualProductId: result.actualProductId,
      };
}

export function createIdleOtaProgress(): OtaStatusDto {
  return {
    phase: 'idle',
    blocksSent: 0,
    totalBlocks: FOT_CONSTANTS.BLOCKS,
    minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
    holdRemainingMs: 0,
    lastError: null,
  };
}

export function toBasicFotCheck(
  valid: boolean,
  fileName: string,
  sizeBytes: number,
): FotPrecheckResult {
  return { valid, fileName, sizeBytes, errorCode: null };
}

export function buildCachedBaselineStatus(
  prepared: {
    baselineVersion: string;
    baselinePath: string;
    latestOfficialVersion: string | null;
    latestOfficialDesc: string | null;
    hasNewerOfficialVersion: boolean;
    inspect: { sizeBytes: number; sha256: string };
  },
  requestedTarget: OtaTargetProfile,
  existingSha256: string | null,
): {
  hasCachedBaseline: boolean;
  baselineVersion: string;
  cachedBaselinePath: string;
  cachedBaselineSizeBytes: number;
  cachedBaselineSha256: string | null;
  latestOfficialVersion: string | null;
  latestOfficialDesc: string | null;
  hasNewerOfficialVersion: boolean;
} {
  return {
    hasCachedBaseline: true,
    baselineVersion: prepared.baselineVersion,
    cachedBaselinePath: prepared.baselinePath,
    cachedBaselineSizeBytes: prepared.inspect.sizeBytes,
    cachedBaselineSha256:
      requestedTarget === 'stock-1.2.5' ? prepared.inspect.sha256 : existingSha256,
    latestOfficialVersion: prepared.latestOfficialVersion,
    latestOfficialDesc: prepared.latestOfficialDesc,
    hasNewerOfficialVersion: prepared.hasNewerOfficialVersion,
  };
}

export function normalizeStartOtaStatus(
  status: OtaStatusDto,
  selectedTarget: OtaTargetProfile,
  sourceTrack: FirmwareTrack | null,
): {
  nextStatus: OtaStatusDto;
  startHoldMs: number | null;
  notice: OtaStatusNotice | null;
  useSyncFallback: boolean;
} {
  const enforcedMinHold = Math.max(
    FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
    status.minPostCommitHoldMs,
  );
  if (status.phase === 'post_commit_hold') {
    const holdMs = Math.max(
      FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      status.holdRemainingMs || enforcedMinHold,
    );
    return {
      nextStatus: { ...status, minPostCommitHoldMs: enforcedMinHold, holdRemainingMs: holdMs },
      startHoldMs: holdMs,
      notice: null,
      useSyncFallback: false,
    };
  }
  const normalized: OtaStatusDto = {
    ...status,
    minPostCommitHoldMs: enforcedMinHold,
    holdRemainingMs: 0,
  };
  if (status.phase === 'handshaking' || status.phase === 'streaming') {
    return {
      nextStatus: normalized,
      startHoldMs: null,
      notice: { kind: 'ota_in_progress', phase: status.phase, target: selectedTarget },
      useSyncFallback: false,
    };
  }
  if (status.phase === 'preview_simulated') {
    return {
      nextStatus: normalized,
      startHoldMs: null,
      notice: { kind: 'preview_simulated', target: selectedTarget },
      useSyncFallback: false,
    };
  }
  if (status.phase === 'completed') {
    return {
      nextStatus: normalized,
      startHoldMs: null,
      notice: { kind: 'ota_completed', target: selectedTarget, sourceTrack },
      useSyncFallback: false,
    };
  }
  if (status.phase === 'failed') {
    return {
      nextStatus: normalized,
      startHoldMs: null,
      notice: { kind: 'ota_failed', message: status.lastError ?? 'BLE FF15 OTA failed' },
      useSyncFallback: false,
    };
  }
  return { nextStatus: status, startHoldMs: null, notice: null, useSyncFallback: true };
}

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

export function isFinishedOtaPhase(phase: OtaStatusDto['phase']): boolean {
  return phase === 'completed' || phase === 'failed' || phase === 'preview_simulated';
}

export function isStaleOtaNotice(notice: OtaStatusNotice | null): boolean {
  return (
    notice?.kind === 'ota_completed' ||
    notice?.kind === 'ota_failed' ||
    notice?.kind === 'preview_simulated'
  );
}

export function resolvePostCommitHoldSync(
  prev: OtaStatusDto,
  status: OtaStatusDto,
  enforcedMinHold: number,
  holdEndsAtMs: number | null,
  nowMs: number,
): { nextStatus: OtaStatusDto | null; startHoldMs: number | null } {
  const incomingMs = status.holdRemainingMs > 0 ? status.holdRemainingMs : enforcedMinHold;
  if (holdEndsAtMs === null) {
    return {
      nextStatus: { ...status, minPostCommitHoldMs: enforcedMinHold, holdRemainingMs: incomingMs },
      startHoldMs: incomingMs,
    };
  }
  const localRemaining = Math.max(0, holdEndsAtMs - nowMs);
  const shouldShrink = status.holdRemainingMs > 0 && status.holdRemainingMs < localRemaining;
  const effectiveMs = shouldShrink ? status.holdRemainingMs : localRemaining;
  return {
    nextStatus: isSameOtaStatus(prev, status, enforcedMinHold, effectiveMs)
      ? null
      : { ...status, minPostCommitHoldMs: enforcedMinHold, holdRemainingMs: effectiveMs },
    startHoldMs: shouldShrink ? status.holdRemainingMs : null,
  };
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

export function buildStartOtaMismatchError(
  targetProfile: OtaTargetProfile,
  detectedProfile: OtaTargetProfile,
): import('../types').CommandError {
  return {
    code: 'FOT_VALIDATION_FAILED',
    message: 'Selected target profile does not match firmware image',
    recoverable: true,
    details: { reason: 'ota_target_profile_mismatch', targetProfile, detectedProfile },
  };
}

export function buildStartOtaPreflightError(reason: string): import('../types').CommandError {
  return {
    code: 'OTA_PREFLIGHT_FAILED',
    message: 'OTA preflight checks have not passed',
    recoverable: true,
    details: { reason },
  };
}

export function buildOtaChecklistTuple(
  checklist: readonly boolean[],
): [boolean, boolean, boolean, boolean, boolean] {
  return [
    Boolean(checklist[0]),
    Boolean(checklist[1]),
    Boolean(checklist[2]),
    Boolean(checklist[3]),
    Boolean(checklist[4]),
  ];
}

export function buildOfficialPreparedNotice(
  prepared: import('../types').PreparedOfficialFirmwareDto,
  profile: OtaTargetProfile,
): OtaStatusNotice {
  return {
    kind: 'official_prepared',
    fileName: prepared.inspect.fileName,
    profile,
    fromCache: prepared.fromCache,
    baselineVersion: prepared.baselineVersion,
    xresSilentPack: prepared.inspect.xresSilentPack,
  };
}

export function buildHoldProgressSnapshot(
  prev: OtaStatusDto,
  remainingMs: number,
  enforceMinHold: boolean,
): { status: OtaStatusDto; notice: OtaStatusNotice } {
  return {
    status: {
      ...prev,
      phase: 'post_commit_hold',
      minPostCommitHoldMs: enforceMinHold
        ? Math.max(FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS, prev.minPostCommitHoldMs)
        : prev.minPostCommitHoldMs,
      holdRemainingMs: remainingMs,
    },
    notice: { kind: 'post_commit_hold_active', remainingSec: Math.ceil(remainingMs / 1_000) },
  };
}

export function isFotResetNeeded(
  prevSource: PreparedFirmwareSource | null,
  prevPath: string,
  nextSource: PreparedFirmwareSource | null,
  nextPath: string,
): boolean {
  return (
    (prevSource !== null && prevSource !== nextSource) || (prevPath !== '' && prevPath !== nextPath)
  );
}

export type OtaTargetUpgradeNoticeKind =
  'legacy_v2_upgrade' | 'same_track_v2_reflash' | 'same_track_stock_reflash';

const OTA_TARGET_BY_TRACK: Record<FirmwareTrack, OtaTargetProfile> = {
  Stock125: 'stock-1.2.5',
  V2Lite: 'v2-lite',
  V2Full: 'v2-full',
  V2Debug: 'v2-debug',
};

export function firmwareTrackToOtaTarget(track: FirmwareTrack): OtaTargetProfile {
  return OTA_TARGET_BY_TRACK[track];
}

export function isV2FirmwareTrack(track: FirmwareTrack): boolean {
  return track === 'V2Lite' || track === 'V2Full' || track === 'V2Debug';
}

export function isLegacyV2VolumeDevice(snapshot: {
  connected: boolean;
  firmwareTrack: FirmwareTrack;
  masterVolumeMax: number;
}): boolean {
  return (
    snapshot.connected &&
    isV2FirmwareTrack(snapshot.firmwareTrack) &&
    snapshot.masterVolumeMax < PEQ_LIMITS.MASTER_VOL_MAX_FINE
  );
}

/** 判断设备是否已连接自定义 v2 轨道且存在同轨道新版固件可升级（原厂 1.2.5 与未连接恒返回 false）。 */
export function hasSameTrackFirmwareUpdate(snapshot: {
  connected: boolean;
  firmwareTrack: FirmwareTrack;
  firmwareUpdate?: { updateAvailable: boolean } | null;
}): boolean {
  return (
    snapshot.connected &&
    isV2FirmwareTrack(snapshot.firmwareTrack) &&
    Boolean(snapshot.firmwareUpdate?.updateAvailable)
  );
}

export function deriveOtaTargetUpgradeNotice(input: {
  connected: boolean;
  firmwareTrack: FirmwareTrack;
  firmwareVersion?: string | null;
  masterVolumeMax: number;
  selectedTarget: OtaTargetProfile;
}): OtaTargetUpgradeNoticeKind | null {
  if (!input.connected) return null;
  const currentTarget = firmwareTrackToOtaTarget(input.firmwareTrack);
  const isV2 = isV2FirmwareTrack(input.firmwareTrack);

  if (isV2 && input.masterVolumeMax < PEQ_LIMITS.MASTER_VOL_MAX_FINE) {
    return input.selectedTarget !== 'stock-1.2.5' ? 'legacy_v2_upgrade' : null;
  }
  if (isV2 && input.selectedTarget === currentTarget) {
    return 'same_track_v2_reflash';
  }
  if (
    input.firmwareTrack === 'Stock125' &&
    input.selectedTarget === 'stock-1.2.5' &&
    !isFirmwareVersionGreater(input.firmwareVersion, OFFICIAL_BASELINE_VERSION)
  ) {
    return 'same_track_stock_reflash';
  }
  return null;
}

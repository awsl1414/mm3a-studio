import { FOT_CONSTANTS } from '../constants';
import {
  type FotPrecheckErrorCode,
  OFFICIAL_BASELINE_VERSION,
  type OtaStatusNotice,
  type OtaTargetProfile,
  type PreparedFirmwareSource,
} from '../stores/ota.svelte';
import type { DetectedFotProfile, FirmwareTrack } from '../types';
import type { Messages } from './types';

function isV2FirmwareTrack(track: FirmwareTrack | null | undefined): boolean {
  return track === 'V2Lite' || track === 'V2Full' || track === 'V2Debug';
}

export function formatOtaPreparedSourceLabel(
  preparedSource: PreparedFirmwareSource | null,
  m: Messages,
): string | null {
  if (!preparedSource) return null;
  return m.firmware.autoFetch.sourceLabels[preparedSource];
}

export function formatOtaTargetDisplayLabel(
  targetProfile: OtaTargetProfile,
  baselineVersion: string | null | undefined,
  m: Messages,
): string {
  if (targetProfile === 'stock-1.2.5' && baselineVersion && baselineVersion.trim()) {
    return m.firmware.autoFetch.stockVersionLabel(baselineVersion.trim());
  }
  return targetProfile;
}

export function formatOtaDetectedProfileLabel(
  detectedProfile: DetectedFotProfile,
  targetProfile: OtaTargetProfile,
  baselineVersion: string | null | undefined,
  m: Messages,
): string {
  if (detectedProfile === 'unknown' && targetProfile === 'stock-1.2.5' && baselineVersion?.trim()) {
    return m.firmware.autoFetch.stockVersionLabel(baselineVersion.trim());
  }
  return detectedProfile;
}

export function formatOtaFirmwareSafetyStep(
  preparedSource: PreparedFirmwareSource | null,
  m: Messages,
  targetProfile?: OtaTargetProfile | null,
  baselineVersion?: string | null,
): string {
  if (!preparedSource) {
    return m.firmware.step2.safetySteps[3];
  }
  if (targetProfile === 'stock-1.2.5') {
    const resolvedVersion = baselineVersion?.trim() || OFFICIAL_BASELINE_VERSION;
    if (preparedSource === 'auto_cache') {
      return m.firmware.step2.safetyStepStockFirmwareBySource.auto_cache(resolvedVersion);
    }
    if (preparedSource === 'auto_download') {
      return m.firmware.step2.safetyStepStockFirmwareBySource.auto_download(resolvedVersion);
    }
  }
  return m.firmware.step2.safetyStepFirmwareBySource[preparedSource];
}

export function formatOtaSafetySteps(
  preparedSource: PreparedFirmwareSource | null,
  m: Messages,
  targetProfile?: OtaTargetProfile | null,
  baselineVersion?: string | null,
): readonly [string, string, string, string, string] {
  return [
    m.firmware.step2.safetySteps[0],
    m.firmware.step2.safetySteps[1],
    m.firmware.step2.safetySteps[2],
    formatOtaFirmwareSafetyStep(preparedSource, m, targetProfile, baselineVersion),
    m.firmware.step2.safetySteps[4],
  ];
}

export function formatOtaCompletedBanner(
  sourceTrack: FirmwareTrack | null | undefined,
  m: Messages,
): string {
  if (sourceTrack === 'Stock125') {
    return m.firmware.progress.completedFromStock125Banner;
  }
  if (isV2FirmwareTrack(sourceTrack)) {
    return m.firmware.progress.completedFromV2Banner;
  }
  return m.firmware.progress.completedBanner;
}

export function formatFotPrecheckError(
  errorCode: FotPrecheckErrorCode,
  sizeBytes: number,
  m: Messages,
  formatNumber: (value: number) => string,
  actualProductId?: string,
): string {
  switch (errorCode) {
    case 'mislabeled_qualcomm_e10':
      return m.firmware.precheckErrors.mislabeled_qualcomm_e10(formatNumber(sizeBytes));
    case 'invalid_size':
      return m.firmware.precheckErrors.invalid_size(
        formatNumber(FOT_CONSTANTS.EXPECTED_SIZE),
        formatNumber(sizeBytes),
      );
    case 'invalid_magic':
      return m.firmware.precheckErrors.invalid_magic;
    case 'invalid_product_id':
      return m.firmware.precheckErrors.invalid_product_id(actualProductId ?? '0x00000000');
  }
}

export function formatOtaPreflightBlockingReason(reason: string, m: Messages): string {
  const dict = m.firmware.preflight.blockingReasons as Record<string, string>;
  return dict[reason] ?? dict.unknown;
}

export function formatOtaPreflightCheckDetail(
  check: { id: string; passed: boolean; detail: string },
  m: Messages,
  blockingReason?: string | null,
): string {
  if (check.id === 'ble_link' && !check.passed && blockingReason === 'not_in_bluetooth_mode') {
    return m.firmware.preflight.checks.ble_link.notInBluetoothMode;
  }
  const dict = m.firmware.preflight.checks as Record<string, { passed: string; failed: string }>;
  const localized = dict[check.id];
  if (localized) {
    return check.passed ? localized.passed : localized.failed;
  }
  return check.detail;
}

export function formatOtaStatusNotice(
  notice: OtaStatusNotice,
  m: Messages,
  formatNumber: (value: number) => string,
): string {
  switch (notice.kind) {
    case 'fot_valid':
      return m.firmware.statusNotices.fotValid(notice.fileName, formatNumber(notice.sizeBytes));
    case 'fot_error':
      return formatFotPrecheckError(
        notice.errorCode,
        notice.sizeBytes,
        m,
        formatNumber,
        notice.actualProductId,
      );
    case 'file_read_failed':
      return m.firmware.statusNotices.fileReadFailed;
    case 'patch_built':
      return m.firmware.statusNotices.patchBuilt(
        notice.fileName,
        notice.profile,
        notice.xresSilentPack ? m.firmware.statusNotices.silentPackSuffix : '',
      );
    case 'official_prepared': {
      const silentSuffix = notice.xresSilentPack ? m.firmware.statusNotices.silentPackSuffix : '';
      return notice.fromCache
        ? m.firmware.statusNotices.officialPreparedFromCache(
            notice.fileName,
            notice.profile,
            notice.baselineVersion,
            silentSuffix,
          )
        : m.firmware.statusNotices.officialPreparedFromDownload(
            notice.fileName,
            notice.profile,
            notice.baselineVersion,
            silentSuffix,
          );
    }
    case 'rollback_selected':
      return m.firmware.statusNotices.rollbackSelected;
    case 'preflight_ready':
      return m.firmware.statusNotices.preflightReady;
    case 'preflight_blocked':
      return m.firmware.statusNotices.preflightBlocked(
        formatOtaPreflightBlockingReason(notice.reason, m),
      );
    case 'ota_in_progress':
      return notice.phase === 'handshaking'
        ? m.firmware.statusNotices.otaHandshaking(notice.target)
        : m.firmware.statusNotices.otaStreaming(notice.target);
    case 'post_commit_hold_active':
      return m.firmware.statusNotices.postCommitHoldActive(notice.remainingSec);
    case 'ota_completed':
      if (notice.sourceTrack === 'Stock125') {
        return m.firmware.statusNotices.otaCompletedFromStock125(notice.target);
      }
      if (isV2FirmwareTrack(notice.sourceTrack)) {
        return m.firmware.statusNotices.otaCompletedFromV2(notice.target);
      }
      return m.firmware.statusNotices.otaCompleted(notice.target);
    case 'ota_failed':
      return m.firmware.statusNotices.otaFailed(notice.message);
    case 'preview_simulated':
      return m.firmware.statusNotices.previewSimulated(notice.target);
    case 'preview_switched':
      return m.firmware.statusNotices.previewSwitched(notice.target);
    case 'ready_for_ble_flash':
      return m.firmware.statusNotices.readyForBleFlash;
  }
}

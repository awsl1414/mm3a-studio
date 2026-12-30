import { FOT_CONSTANTS } from '../constants';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  CommandError,
  OtaPreflightDto,
  OtaStatusDto,
  OtaTargetProfile,
  PatchFotInspectDto,
  PatchProfileId,
} from '../types';

export type { OtaTargetProfile };

export const OTA_TARGET_PROFILE_IDS: readonly OtaTargetProfile[] = [
  'v2-full',
  'v2-lite',
  'v2-debug',
  'stock-1.2.5',
];

export const OTA_SAFETY_STEP_COUNT = 5;

export type FotPrecheckErrorCode =
  'mislabeled_qualcomm_e10' | 'invalid_size' | 'invalid_magic' | 'invalid_product_id';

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
  | { kind: 'rollback_selected' }
  | { kind: 'preflight_ready' }
  | { kind: 'preflight_blocked'; reason: string }
  | { kind: 'ota_in_progress'; phase: 'handshaking' | 'streaming'; target: OtaTargetProfile }
  | { kind: 'post_commit_hold_active'; remainingSec: number }
  | { kind: 'ota_completed'; target: OtaTargetProfile }
  | { kind: 'ota_failed'; message: string }
  | { kind: 'preview_simulated'; target: OtaTargetProfile }
  | { kind: 'preview_switched'; target: OtaTargetProfile }
  | { kind: 'ready_for_ble_flash' };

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

export class OtaStore {
  selectedTarget = $state<OtaTargetProfile>('v2-full');
  /** 全部 5 项安全确认默认严格为 false（未勾选）。 */
  checklist = $state<boolean[]>(Array.from({ length: OTA_SAFETY_STEP_COUNT }, () => false));
  fotCheck = $state<FotPrecheckResult | null>(null);
  inspectedPatch = $state<PatchFotInspectDto | null>(null);
  preflight = $state<OtaPreflightDto | null>(null);
  baselineFotPath = $state('');
  xresSilentPack = $state(false);
  isBuildingPatch = $state(false);
  isRunningPreflight = $state(false);
  isFlashing = $state(false);
  lastError = $state<CommandError | null>(null);
  statusNotice = $state<OtaStatusNotice | null>(null);
  otaProgress = $state<OtaStatusDto>({
    phase: 'idle',
    blocksSent: 0,
    totalBlocks: FOT_CONSTANTS.BLOCKS,
    minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
    holdRemainingMs: 0,
    lastError: null,
  });

  private holdTimer: ReturnType<typeof setInterval> | null = null;
  private holdEndsAtMs: number | null = null;

  checkedCount = $derived(this.checklist.filter(Boolean).length);
  allChecked = $derived(this.checklist.every(Boolean));
  fotValidated = $derived(Boolean(this.fotCheck?.valid || this.inspectedPatch?.valid));
  activeFotPath = $derived(
    this.inspectedPatch?.valid
      ? this.inspectedPatch.path
      : this.fotCheck?.valid
        ? this.fotCheck.fileName
        : '',
  );
  isOtaActive = $derived(
    ['handshaking', 'streaming', 'post_commit_hold'].includes(this.otaProgress.phase),
  );
  isPostCommitHolding = $derived(
    this.otaProgress.phase === 'post_commit_hold' || this.otaProgress.holdRemainingMs > 0,
  );
  progressPercent = $derived(
    Math.min(
      100,
      Math.round((this.otaProgress.blocksSent / Math.max(1, this.otaProgress.totalBlocks)) * 100),
    ),
  );
  holdRemainingSec = $derived(Math.ceil(this.otaProgress.holdRemainingMs / 1_000));
  canStartFlash = $derived(
    this.allChecked &&
      this.fotValidated &&
      !this.isFlashing &&
      !this.isPostCommitHolding &&
      !this.isOtaActive,
  );

  selectTarget(target: OtaTargetProfile): void {
    if (this.isOtaActive || this.isFlashing) return;
    this.selectedTarget = target;
  }

  selectRollbackStock125(): void {
    if (this.isOtaActive || this.isFlashing) return;
    this.selectedTarget = 'stock-1.2.5';
    this.xresSilentPack = false;
    this.statusNotice = { kind: 'rollback_selected' };
  }

  toggleStep(index: number): void {
    if (this.isOtaActive || this.isFlashing) return;
    if (index < 0 || index >= this.checklist.length) return;
    this.checklist = this.checklist.map((val, i) => (i === index ? !val : val));
  }

  resetChecklist(): void {
    if (this.isOtaActive || this.isFlashing) return;
    this.checklist = Array.from({ length: OTA_SAFETY_STEP_COUNT }, () => false);
  }

  setStatusNotice(notice: OtaStatusNotice | null): void {
    this.statusNotice = notice;
  }

  syncOtaStatus(status: OtaStatusDto): void {
    const prevPhase = this.otaProgress.phase;
    const enforcedMinHold = Math.max(
      FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      status.minPostCommitHoldMs,
    );

    if (
      status.phase === 'completed' ||
      status.phase === 'failed' ||
      status.phase === 'idle' ||
      status.phase === 'preview_simulated'
    ) {
      this.stopHoldTimerOnly();
      this.otaProgress = {
        ...status,
        minPostCommitHoldMs: enforcedMinHold,
        holdRemainingMs: 0,
      };
      if (status.phase === 'completed') {
        this.statusNotice = { kind: 'ota_completed', target: this.selectedTarget };
      } else if (status.phase === 'failed') {
        this.statusNotice = {
          kind: 'ota_failed',
          message: status.lastError ?? 'BLE FF15 OTA failed',
        };
      } else if (status.phase === 'preview_simulated') {
        this.statusNotice = { kind: 'preview_simulated', target: this.selectedTarget };
      } else if (
        prevPhase === 'post_commit_hold' ||
        prevPhase === 'handshaking' ||
        prevPhase === 'streaming'
      ) {
        this.statusNotice = null;
      }
      return;
    }

    if (status.phase === 'handshaking' || status.phase === 'streaming') {
      this.stopHoldTimerOnly();
      this.otaProgress = {
        ...status,
        minPostCommitHoldMs: enforcedMinHold,
        holdRemainingMs: 0,
      };
      this.statusNotice = {
        kind: 'ota_in_progress',
        phase: status.phase,
        target: this.selectedTarget,
      };
      return;
    }

    if (status.phase === 'post_commit_hold') {
      const incomingMs = status.holdRemainingMs > 0 ? status.holdRemainingMs : enforcedMinHold;
      if (this.holdEndsAtMs === null) {
        this.otaProgress = {
          ...status,
          minPostCommitHoldMs: enforcedMinHold,
          holdRemainingMs: incomingMs,
        };
        this.startOrShrinkHoldCountdown(incomingMs);
      } else {
        const localRemaining = Math.max(0, this.holdEndsAtMs - Date.now());
        const effectiveMs =
          status.holdRemainingMs > 0 && status.holdRemainingMs < localRemaining
            ? status.holdRemainingMs
            : localRemaining;
        this.otaProgress = {
          ...status,
          minPostCommitHoldMs: enforcedMinHold,
          holdRemainingMs: effectiveMs,
        };
        if (status.holdRemainingMs > 0 && status.holdRemainingMs < localRemaining) {
          this.startOrShrinkHoldCountdown(status.holdRemainingMs);
        }
      }
      return;
    }

    this.otaProgress = {
      ...status,
      minPostCommitHoldMs: enforcedMinHold,
    };
  }

  inspectFotBytes(fileName: string, buffer: ArrayBuffer): FotPrecheckResult {
    const result = precheckFotBuffer(fileName, buffer);
    this.fotCheck = result;
    this.inspectedPatch = null;
    this.preflight = null;
    this.lastError = null;
    this.statusNotice = result.valid
      ? { kind: 'fot_valid', fileName, sizeBytes: result.sizeBytes }
      : {
          kind: 'fot_error',
          errorCode: result.errorCode ?? 'invalid_size',
          sizeBytes: result.sizeBytes,
          actualProductId: result.actualProductId,
        };
    return result;
  }

  async inspectFotPath(
    transport: StudioTransport,
    path: string,
  ): Promise<PatchFotInspectDto | null> {
    this.lastError = null;
    try {
      const inspected = await transport.inspectFotFile(path);
      this.inspectedPatch = inspected;
      this.fotCheck = {
        valid: inspected.valid,
        fileName: inspected.fileName,
        sizeBytes: inspected.sizeBytes,
        errorCode: null,
      };
      this.preflight = null;
      this.statusNotice = {
        kind: 'fot_valid',
        fileName: inspected.fileName,
        sizeBytes: inspected.sizeBytes,
      };
      return inspected;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      this.inspectedPatch = null;
      return null;
    }
  }

  async buildOfflinePatch(
    transport: StudioTransport,
    profile: PatchProfileId,
    baselinePath: string,
    xresSilentPack: boolean,
  ): Promise<PatchFotInspectDto | null> {
    this.isBuildingPatch = true;
    this.lastError = null;
    try {
      const built = await transport.buildOfflinePatchFot({
        profile,
        baselineFotPath: baselinePath,
        xresSilentPack,
      });
      this.selectedTarget = profile;
      this.baselineFotPath = baselinePath;
      this.xresSilentPack = xresSilentPack;
      this.inspectedPatch = built;
      this.fotCheck = {
        valid: built.valid,
        fileName: built.fileName,
        sizeBytes: built.sizeBytes,
        errorCode: null,
      };
      this.preflight = null;
      this.statusNotice = {
        kind: 'patch_built',
        fileName: built.fileName,
        profile,
        xresSilentPack,
      };
      return built;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return null;
    } finally {
      this.isBuildingPatch = false;
    }
  }

  async runPreflight(transport: StudioTransport): Promise<OtaPreflightDto | null> {
    if (!this.activeFotPath) return null;
    this.isRunningPreflight = true;
    this.lastError = null;
    try {
      const report = await transport.runOtaPreflight(this.activeFotPath);
      this.preflight = report;
      this.statusNotice = report.ready
        ? { kind: 'preflight_ready' }
        : { kind: 'preflight_blocked', reason: report.blockingReason ?? 'unknown' };
      return report;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return null;
    } finally {
      this.isRunningPreflight = false;
    }
  }

  /**
   * 启动受安全门禁保护的 BLE FF15 OTA 传输；强制 5 项清单全勾选，
   * 并在收到 90 8B FF 终块确认后锁定不可中断的 >= 5 秒保连倒计时。
   */
  async startBleFf15Ota(transport: StudioTransport): Promise<OtaStatusDto | null> {
    if (!this.canStartFlash) return null;
    const checklistTuple: readonly [boolean, boolean, boolean, boolean, boolean] = [
      Boolean(this.checklist[0]),
      Boolean(this.checklist[1]),
      Boolean(this.checklist[2]),
      Boolean(this.checklist[3]),
      Boolean(this.checklist[4]),
    ];
    this.isFlashing = true;
    this.lastError = null;
    try {
      const status = await transport.startBleFf15Ota({
        fotPath: this.activeFotPath,
        targetProfile: this.selectedTarget,
        safetyChecklist: checklistTuple,
      });
      const enforcedMinHold = Math.max(
        FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        status.minPostCommitHoldMs,
      );
      if (status.phase === 'post_commit_hold') {
        const holdMs = Math.max(
          FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
          status.holdRemainingMs || enforcedMinHold,
        );
        this.otaProgress = {
          ...status,
          minPostCommitHoldMs: enforcedMinHold,
          holdRemainingMs: holdMs,
        };
        this.startOrShrinkHoldCountdown(holdMs);
      } else if (status.phase === 'handshaking' || status.phase === 'streaming') {
        this.stopHoldTimerOnly();
        this.otaProgress = {
          ...status,
          minPostCommitHoldMs: enforcedMinHold,
          holdRemainingMs: 0,
        };
        this.statusNotice = {
          kind: 'ota_in_progress',
          phase: status.phase,
          target: this.selectedTarget,
        };
      } else if (status.phase === 'preview_simulated') {
        this.stopHoldTimerOnly();
        this.otaProgress = {
          ...status,
          minPostCommitHoldMs: enforcedMinHold,
          holdRemainingMs: 0,
        };
        this.statusNotice = { kind: 'preview_simulated', target: this.selectedTarget };
      } else if (status.phase === 'completed') {
        this.stopHoldTimerOnly();
        this.otaProgress = {
          ...status,
          minPostCommitHoldMs: enforcedMinHold,
          holdRemainingMs: 0,
        };
        this.statusNotice = { kind: 'ota_completed', target: this.selectedTarget };
      } else if (status.phase === 'failed') {
        this.stopHoldTimerOnly();
        this.otaProgress = {
          ...status,
          minPostCommitHoldMs: enforcedMinHold,
          holdRemainingMs: 0,
        };
        this.statusNotice = {
          kind: 'ota_failed',
          message: status.lastError ?? 'BLE FF15 OTA failed',
        };
      } else {
        this.syncOtaStatus(status);
      }
      return this.otaProgress;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return null;
    } finally {
      this.isFlashing = false;
    }
  }

  /**
   * 不可取消的 >= 5 秒保连倒计时（90 8B FF 终块确认防蓝灯死机红线）。
   * 若本地已启动倒计时，仅允许按更短剩余时间同步，绝不因重复快照重置回 5 秒。
   */
  private startOrShrinkHoldCountdown(durationMs: number): void {
    const safeDurationMs = Math.max(0, durationMs);
    const now = Date.now();
    const targetEnd = now + safeDurationMs;
    if (this.holdEndsAtMs !== null && targetEnd >= this.holdEndsAtMs) {
      return;
    }
    this.holdEndsAtMs = targetEnd;
    this.otaProgress = {
      ...this.otaProgress,
      phase: 'post_commit_hold',
      minPostCommitHoldMs: Math.max(
        FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        this.otaProgress.minPostCommitHoldMs,
      ),
      holdRemainingMs: safeDurationMs,
    };
    this.statusNotice = {
      kind: 'post_commit_hold_active',
      remainingSec: Math.ceil(safeDurationMs / 1_000),
    };

    if (this.holdTimer) return;
    this.holdTimer = setInterval(() => {
      const remaining = Math.max(0, (this.holdEndsAtMs ?? 0) - Date.now());
      if (remaining <= 0) {
        this.stopHoldTimerOnly();
        this.otaProgress = {
          ...this.otaProgress,
          phase: 'completed',
          holdRemainingMs: 0,
        };
        this.statusNotice = { kind: 'ota_completed', target: this.selectedTarget };
        return;
      }
      this.otaProgress = {
        ...this.otaProgress,
        phase: 'post_commit_hold',
        holdRemainingMs: remaining,
      };
      this.statusNotice = {
        kind: 'post_commit_hold_active',
        remainingSec: Math.ceil(remaining / 1_000),
      };
    }, FOT_CONSTANTS.HOLD_TICK_INTERVAL_MS);
  }

  private stopHoldTimerOnly(): void {
    if (this.holdTimer) {
      clearInterval(this.holdTimer);
      this.holdTimer = null;
    }
    this.holdEndsAtMs = null;
  }

  destroy(): void {
    this.stopHoldTimerOnly();
  }

  clearFot(): void {
    if (this.isOtaActive || this.isFlashing) return;
    this.fotCheck = null;
    this.inspectedPatch = null;
    this.preflight = null;
    this.lastError = null;
    this.statusNotice = null;
  }
}

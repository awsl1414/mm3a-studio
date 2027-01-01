import { FOT_CONSTANTS } from '../constants';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  CommandError,
  FirmwareTrack,
  OtaPreflightDto,
  OtaStatusDto,
  OtaTargetProfile,
  PatchFotInspectDto,
  PatchProfileId,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';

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
  | { kind: 'ota_completed'; target: OtaTargetProfile; sourceTrack?: FirmwareTrack | null }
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
  /** 刷写发起前记录的设备源轨道（用于升级完成后按原厂 1.2.5 与 v2 轨道分流精确重启指引）。 */
  sourceTrack = $state<FirmwareTrack | null>(null);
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

  private transport: StudioTransport | null = null;
  private readonly getSourceTrack: (() => FirmwareTrack | null) | null;
  private holdTimer: ReturnType<typeof setInterval> | null = null;
  private holdEndsAtMs: number | null = null;
  private readonly inspectGate = new LatestRequestGate();
  private readonly preflightGate = new LatestRequestGate();

  constructor(options: { getSourceTrack?: () => FirmwareTrack | null } = {}) {
    this.getSourceTrack = options.getSourceTrack ?? null;
  }

  attachTransport(transport: StudioTransport | null): void {
    this.transport = transport;
  }

  private resolveTransport(explicit?: StudioTransport | null): StudioTransport | null {
    return explicit ?? this.transport;
  }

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
    const prev = this.otaProgress;
    const prevPhase = prev.phase;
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
      if (
        prev.phase === status.phase &&
        prev.blocksSent === status.blocksSent &&
        prev.totalBlocks === status.totalBlocks &&
        prev.minPostCommitHoldMs === enforcedMinHold &&
        prev.holdRemainingMs === 0 &&
        prev.lastError === status.lastError &&
        this.holdEndsAtMs === null
      ) {
        return;
      }
      this.stopHoldTimerOnly();
      this.otaProgress = {
        ...status,
        minPostCommitHoldMs: enforcedMinHold,
        holdRemainingMs: 0,
      };
      if (status.phase === 'completed') {
        this.statusNotice = {
          kind: 'ota_completed',
          target: this.selectedTarget,
          sourceTrack: this.sourceTrack,
        };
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
      if (this.sourceTrack === null && !this.isOtaActive) {
        this.sourceTrack = this.getSourceTrack?.() ?? null;
      }
      if (
        prev.phase === status.phase &&
        prev.blocksSent === status.blocksSent &&
        prev.totalBlocks === status.totalBlocks &&
        prev.minPostCommitHoldMs === enforcedMinHold &&
        prev.holdRemainingMs === 0 &&
        prev.lastError === status.lastError &&
        this.holdEndsAtMs === null
      ) {
        return;
      }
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
        if (
          prev.phase !== status.phase ||
          prev.blocksSent !== status.blocksSent ||
          prev.totalBlocks !== status.totalBlocks ||
          prev.minPostCommitHoldMs !== enforcedMinHold ||
          prev.holdRemainingMs !== effectiveMs ||
          prev.lastError !== status.lastError
        ) {
          this.otaProgress = {
            ...status,
            minPostCommitHoldMs: enforcedMinHold,
            holdRemainingMs: effectiveMs,
          };
        }
        if (status.holdRemainingMs > 0 && status.holdRemainingMs < localRemaining) {
          this.startOrShrinkHoldCountdown(status.holdRemainingMs);
        }
      }
      return;
    }

    if (
      prev.phase === status.phase &&
      prev.blocksSent === status.blocksSent &&
      prev.totalBlocks === status.totalBlocks &&
      prev.minPostCommitHoldMs === enforcedMinHold &&
      prev.holdRemainingMs === status.holdRemainingMs &&
      prev.lastError === status.lastError
    ) {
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

  async pickBaselineFot(title: string): Promise<string | null> {
    if (this.isOtaActive || this.isFlashing) return null;
    const transport = this.transport;
    if (!transport) return null;
    try {
      const picked = await transport.pickFotFile(title);
      if (picked) {
        this.baselineFotPath = picked;
      }
      return picked;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return null;
    }
  }

  /**
   * 桌面真机走原生文件选择器并立即执行全扇区校验；浏览器预览态返回 `'use_file_input'` 交由 `<input type="file">` 兜底。
   */
  async pickAndInspectFot(
    title: string,
  ): Promise<'picked' | 'cancelled' | 'use_file_input' | 'error'> {
    if (this.isOtaActive || this.isFlashing) return 'cancelled';
    const transport = this.transport;
    if (!transport || transport.isPreview) {
      return 'use_file_input';
    }
    try {
      const picked = await transport.pickFotFile(title);
      if (!picked) return 'cancelled';
      await this.inspectFotPath(picked);
      return 'picked';
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return 'error';
    }
  }

  async inspectFotFile(file: File): Promise<FotPrecheckResult | null> {
    if (this.isOtaActive || this.isFlashing) return null;
    try {
      const buffer = await file.arrayBuffer();
      return this.inspectFotBytes(file.name, buffer);
    } catch {
      this.clearFot();
      this.setStatusNotice({ kind: 'file_read_failed' });
      return null;
    }
  }

  inspectFotPath(path: string): Promise<PatchFotInspectDto | null>;
  inspectFotPath(transport: StudioTransport, path: string): Promise<PatchFotInspectDto | null>;
  async inspectFotPath(
    transportOrPath: StudioTransport | string,
    maybePath?: string,
  ): Promise<PatchFotInspectDto | null> {
    const transport =
      typeof transportOrPath === 'string'
        ? this.resolveTransport()
        : this.resolveTransport(transportOrPath);
    const path = typeof transportOrPath === 'string' ? transportOrPath : (maybePath ?? '');
    if (!transport || !path.trim()) return null;

    const ticket = this.inspectGate.next();
    this.lastError = null;
    try {
      const inspected = await transport.inspectFotFile(path);
      if (!this.inspectGate.isLatest(ticket)) {
        return inspected;
      }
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
      if (this.inspectGate.isLatest(ticket)) {
        this.lastError = normalizeCommandError(err);
        this.inspectedPatch = null;
      }
      return null;
    } finally {
      this.inspectGate.settle(ticket);
    }
  }

  buildOfflinePatch(
    profile: PatchProfileId,
    baselinePath: string,
    xresSilentPack: boolean,
  ): Promise<PatchFotInspectDto | null>;
  buildOfflinePatch(
    transport: StudioTransport,
    profile: PatchProfileId,
    baselinePath: string,
    xresSilentPack: boolean,
  ): Promise<PatchFotInspectDto | null>;
  async buildOfflinePatch(
    transportOrProfile: StudioTransport | PatchProfileId,
    profileOrBaseline: PatchProfileId | string,
    baselineOrSilent: string | boolean,
    maybeSilent?: boolean,
  ): Promise<PatchFotInspectDto | null> {
    const isImplicitTransport = typeof transportOrProfile === 'string';
    const transport = isImplicitTransport
      ? this.resolveTransport()
      : this.resolveTransport(transportOrProfile);
    const profile = (
      isImplicitTransport ? transportOrProfile : profileOrBaseline
    ) as PatchProfileId;
    const baselinePath = (isImplicitTransport ? profileOrBaseline : baselineOrSilent) as string;
    const xresSilentPack = Boolean(isImplicitTransport ? baselineOrSilent : maybeSilent);

    if (!transport) return null;
    this.isBuildingPatch = true;
    this.lastError = null;
    try {
      const built = await transport.buildOfflinePatchFot({
        profile,
        baselineFotPath: baselinePath,
        xresSilentPack,
      });
      this.inspectGate.invalidate();
      this.preflightGate.invalidate();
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

  async runPreflight(explicitTransport?: StudioTransport): Promise<OtaPreflightDto | null> {
    const transport = this.resolveTransport(explicitTransport);
    if (!transport || !this.activeFotPath) return null;
    const ticket = this.preflightGate.next();
    this.isRunningPreflight = true;
    this.lastError = null;
    try {
      const report = await transport.runOtaPreflight(this.activeFotPath);
      if (!this.preflightGate.isLatest(ticket)) {
        return report;
      }
      this.preflight = report;
      this.statusNotice = report.ready
        ? { kind: 'preflight_ready' }
        : { kind: 'preflight_blocked', reason: report.blockingReason ?? 'unknown' };
      return report;
    } catch (err) {
      if (this.preflightGate.isLatest(ticket)) {
        this.lastError = normalizeCommandError(err);
      }
      return null;
    } finally {
      if (this.preflightGate.isLatest(ticket)) {
        this.isRunningPreflight = false;
      }
      this.preflightGate.settle(ticket);
    }
  }

  /**
   * 启动受安全门禁保护的 BLE FF15 OTA 传输；强制 5 项清单全勾选，
   * 并在收到 90 8B FF 终块确认后锁定不可中断的 >= 5 秒保连倒计时。
   */
  async startBleFf15Ota(
    explicitTransport?: StudioTransport,
    explicitSourceTrack?: FirmwareTrack | null,
  ): Promise<OtaStatusDto | null> {
    const transport = this.resolveTransport(explicitTransport);
    if (!transport || !this.canStartFlash) return null;
    const checklistTuple: readonly [boolean, boolean, boolean, boolean, boolean] = [
      Boolean(this.checklist[0]),
      Boolean(this.checklist[1]),
      Boolean(this.checklist[2]),
      Boolean(this.checklist[3]),
      Boolean(this.checklist[4]),
    ];
    this.sourceTrack =
      explicitSourceTrack !== undefined ? explicitSourceTrack : (this.getSourceTrack?.() ?? null);
    this.isFlashing = true;
    this.lastError = null;
    try {
      const status = await transport.startBleFf15Ota({
        fotPath: this.activeFotPath,
        targetProfile: this.selectedTarget,
        safetyChecklist: [...checklistTuple],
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
        this.statusNotice = {
          kind: 'ota_completed',
          target: this.selectedTarget,
          sourceTrack: this.sourceTrack,
        };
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
        this.statusNotice = {
          kind: 'ota_completed',
          target: this.selectedTarget,
          sourceTrack: this.sourceTrack,
        };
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
    this.inspectGate.invalidate();
    this.preflightGate.invalidate();
    this.isRunningPreflight = false;
    this.stopHoldTimerOnly();
    this.transport = null;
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

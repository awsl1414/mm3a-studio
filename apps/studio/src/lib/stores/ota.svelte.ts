import { FOT_CONSTANTS } from '../constants';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  CommandError,
  FirmwareTrack,
  OfficialFirmwareCacheStatusDto,
  OtaPreflightDto,
  OtaStatusDto,
  OtaTargetProfile,
  PatchFotInspectDto,
  PatchProfileId,
  PreparedOfficialFirmwareDto,
} from '../types';
import type { FotPrecheckResult, OtaStatusNotice, PreparedFirmwareSource } from './ota-helpers';
import * as otaH from './ota-helpers';
import {
  OtaGateRegistry,
  OtaHoldCountdown,
  type PostOtaReconnectState,
  resolveCompletedLinkTransition,
  resolveInitialPostOtaReconnect,
} from './ota-post-flash';

export * from './ota-helpers';
export {
  type ParsedOtaLinkKey,
  type PostOtaReconnectState,
  parseOtaLinkKey,
} from './ota-post-flash';
export type { OtaTargetProfile };

export class OtaStore {
  selectedTarget = $state<OtaTargetProfile>('v2-full');
  /** 全部 5 项安全确认默认严格为 false（未勾选）。 */
  checklist = $state<boolean[]>(otaH.createEmptyChecklist());
  fotCheck = $state<FotPrecheckResult | null>(null);
  inspectedPatch = $state<PatchFotInspectDto | null>(null);
  preflight = $state<OtaPreflightDto | null>(null);
  baselineFotPath = $state('');
  xresSilentPack = $state(false);
  isBuildingPatch = $state(false);
  isPreparingOfficial = $state(false);
  officialCacheStatus = $state<OfficialFirmwareCacheStatusDto | null>(null);
  latestOfficialVersion = $state<string | null>(null);
  latestOfficialDesc = $state<string | null>(null);
  hasNewerOfficialVersion = $state(false);
  preparedBaselineVersion = $state<string | null>(null);
  preparedSource = $state<PreparedFirmwareSource | null>(null);
  isRunningPreflight = $state(false);
  isFlashing = $state(false);
  /** 刷写发起前记录的设备源轨道（用于升级完成后按原厂 1.2.5 与 v2 轨道分流精确重启指引）。 */
  sourceTrack = $state<FirmwareTrack | null>(null);
  lastError = $state<CommandError | null>(null);
  statusNotice = $state<OtaStatusNotice | null>(null);
  otaProgress = $state<OtaStatusDto>(otaH.createIdleOtaProgress());
  /** 刷写完成后追踪音箱重启断连与重新上线，避免完刷页停滞或误清预检与安全确认。 */
  postOtaReconnectState = $state<PostOtaReconnectState>('idle');
  /** 完刷阶段若观察到链路变化，暂存延迟复位标记；离开完成态后强制清空预检与 01/02 勾选。 */
  pendingPostOtaLinkReset = $state(false);

  private transport: StudioTransport | null = null;
  private readonly getSourceTrack: (() => FirmwareTrack | null) | null;
  private readonly getLinkKey: (() => string) | null;
  private readonly getIsMobile: (() => boolean) | null;
  private lastLinkKey: string | null = null;
  private latestLockedLinkKey: string | null = null;
  private readonly holdCountdown = new OtaHoldCountdown();
  /** 新一轮准备开始后屏蔽后端延迟回推的旧终态，直到进入下一轮活跃阶段或显式发起刷机才解除。 */
  private suppressStaleTerminalSync = false;
  private readonly gates = new OtaGateRegistry();

  constructor(
    options: {
      getSourceTrack?: () => FirmwareTrack | null;
      getLinkKey?: () => string;
      getIsMobile?: () => boolean;
    } = {},
  ) {
    this.getSourceTrack = options.getSourceTrack ?? null;
    this.getLinkKey = options.getLinkKey ?? null;
    this.getIsMobile = options.getIsMobile ?? null;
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
  isOtaActive = $derived(otaH.isOtaPhaseActive(this.otaProgress.phase));
  isPostCommitHolding = $derived(
    this.otaProgress.phase === 'post_commit_hold' || this.otaProgress.holdRemainingMs > 0,
  );
  isOtaLocked = $derived(this.isOtaActive || this.isFlashing || this.isPostCommitHolding);
  progressPercent = $derived(
    Math.min(
      100,
      Math.round((this.otaProgress.blocksSent / Math.max(1, this.otaProgress.totalBlocks)) * 100),
    ),
  );
  holdRemainingSec = $derived(Math.ceil(this.otaProgress.holdRemainingMs / 1_000));
  detectedPatchProfile = $derived(
    this.inspectedPatch?.valid && this.inspectedPatch.detectedProfile !== 'unknown'
      ? this.inspectedPatch.detectedProfile
      : null,
  );
  profileMismatch = $derived(
    this.detectedPatchProfile !== null && this.detectedPatchProfile !== this.selectedTarget,
  );
  silentPackOutOfSync = $derived(
    this.selectedTarget !== 'stock-1.2.5' &&
      Boolean(this.inspectedPatch?.valid) &&
      this.preparedSource !== 'local_import' &&
      Boolean(this.inspectedPatch?.xresSilentPack) !== this.xresSilentPack,
  );
  canStartFlash = $derived(
    this.allChecked &&
      this.fotValidated &&
      Boolean(this.preflight?.ready) &&
      !this.profileMismatch &&
      !this.silentPackOutOfSync &&
      !this.isOtaLocked &&
      this.otaProgress.phase !== 'completed' &&
      !this.pendingPostOtaLinkReset,
  );

  private initPostOtaReconnectState(): void {
    const liveKey = this.getLinkKey?.() ?? this.latestLockedLinkKey ?? this.lastLinkKey;
    const init = resolveInitialPostOtaReconnect(liveKey);
    this.postOtaReconnectState = init.reconnectState;
    this.pendingPostOtaLinkReset = init.pendingLinkReset;
    if (liveKey !== null) this.lastLinkKey = liveKey;
    this.latestLockedLinkKey = null;
  }

  private clearPostOtaTracking(): void {
    this.postOtaReconnectState = 'idle';
    this.pendingPostOtaLinkReset = false;
    this.latestLockedLinkKey = null;
  }

  private clearLinkDependentPreflightState(): void {
    this.gates.preflight.invalidate();
    this.isRunningPreflight = false;
    this.preflight = null;
    if (otaH.isPreflightNotice(this.statusNotice)) this.statusNotice = null;
    this.checklist = otaH.resetLinkDependentChecklist(this.checklist);
  }

  private invalidatePrepGates(): void {
    this.gates.invalidatePrep();
    this.isBuildingPatch = false;
    this.isPreparingOfficial = false;
    this.isRunningPreflight = false;
  }

  resetTerminalProgressIfIdle(): boolean {
    if (this.isOtaLocked) return false;
    if (!otaH.isFinishedOtaPhase(this.otaProgress.phase)) return false;
    const shouldResetLinkState =
      this.otaProgress.phase === 'completed' || this.pendingPostOtaLinkReset;
    this.holdCountdown.stop();
    this.suppressStaleTerminalSync = true;
    this.otaProgress = otaH.createIdleOtaProgress();
    this.sourceTrack = null;
    this.clearPostOtaTracking();
    if (shouldResetLinkState) {
      this.clearLinkDependentPreflightState();
      const liveKey = this.getLinkKey?.();
      if (liveKey !== undefined) this.lastLinkKey = liveKey;
    }
    if (otaH.isStaleOtaNotice(this.statusNotice)) this.statusNotice = null;
    return true;
  }

  selectTarget(target: OtaTargetProfile): void {
    if (this.isOtaLocked) return;
    this.resetTerminalProgressIfIdle();
    this.selectedTarget = target;
    if (target !== 'stock-1.2.5' && this.statusNotice?.kind === 'rollback_selected') {
      this.statusNotice = null;
    }
  }

  selectRollbackStock125(): void {
    if (this.isOtaLocked) return;
    this.resetTerminalProgressIfIdle();
    this.selectedTarget = 'stock-1.2.5';
    this.xresSilentPack = false;
    this.statusNotice = { kind: 'rollback_selected' };
  }

  toggleStep(index: number): void {
    if (this.isOtaLocked || this.otaProgress.phase === 'completed') return;
    if (index < 0 || index >= this.checklist.length) return;
    this.checklist = this.checklist.map((val, i) => (i === index ? !val : val));
  }

  resetChecklist(): void {
    if (this.isOtaLocked) return;
    this.checklist = otaH.createEmptyChecklist();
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

    if (otaH.isTerminalOtaPhase(status.phase)) {
      if (this.suppressStaleTerminalSync && otaH.isFinishedOtaPhase(status.phase)) {
        return;
      }
      if (
        otaH.isSameOtaStatus(prev, status, enforcedMinHold, 0) &&
        this.holdCountdown.targetEndMs === null
      ) {
        return;
      }
      this.holdCountdown.stop();
      this.otaProgress = { ...status, minPostCommitHoldMs: enforcedMinHold, holdRemainingMs: 0 };
      if (status.phase === 'completed') {
        if (prevPhase !== 'completed') this.initPostOtaReconnectState();
      } else {
        this.clearPostOtaTracking();
      }
      this.statusNotice = otaH.resolveTerminalOtaNotice(
        status,
        prevPhase,
        this.selectedTarget,
        this.sourceTrack,
        this.statusNotice,
      );
      return;
    }

    if (status.phase === 'handshaking' || status.phase === 'streaming') {
      this.suppressStaleTerminalSync = false;
      this.clearPostOtaTracking();
      this.invalidatePrepGates();
      if (this.sourceTrack === null && !this.isOtaActive) {
        this.sourceTrack = this.getSourceTrack?.() ?? null;
      }
      if (
        otaH.isSameOtaStatus(prev, status, enforcedMinHold, 0) &&
        this.holdCountdown.targetEndMs === null
      ) {
        return;
      }
      this.holdCountdown.stop();
      this.otaProgress = { ...status, minPostCommitHoldMs: enforcedMinHold, holdRemainingMs: 0 };
      this.statusNotice = {
        kind: 'ota_in_progress',
        phase: status.phase,
        target: this.selectedTarget,
      };
      return;
    }

    if (status.phase === 'post_commit_hold') {
      this.suppressStaleTerminalSync = false;
      if (this.postOtaReconnectState !== 'idle' || this.pendingPostOtaLinkReset) {
        this.postOtaReconnectState = 'idle';
        this.pendingPostOtaLinkReset = false;
      }
      this.invalidatePrepGates();
      const holdUpdate = otaH.resolvePostCommitHoldSync(
        prev,
        status,
        enforcedMinHold,
        this.holdCountdown.targetEndMs,
        Date.now(),
      );
      if (holdUpdate.nextStatus) this.otaProgress = holdUpdate.nextStatus;
      if (holdUpdate.startHoldMs !== null) this.startOrShrinkHoldCountdown(holdUpdate.startHoldMs);
      return;
    }

    if (otaH.isSameOtaStatus(prev, status, enforcedMinHold, status.holdRemainingMs)) {
      return;
    }

    this.otaProgress = {
      ...status,
      minPostCommitHoldMs: enforcedMinHold,
    };
  }

  private resetFirmwareStepIfChanged(
    prevSource: PreparedFirmwareSource | null,
    prevPath: string,
    nextSource: PreparedFirmwareSource | null,
    nextPath: string,
  ): void {
    if (otaH.isFotResetNeeded(prevSource, prevPath, nextSource, nextPath) && this.checklist[3]) {
      this.checklist = this.checklist.map((val, idx) => (idx === 3 ? false : val));
    }
  }

  private resetPreparedFotState(clearNotice: boolean): void {
    const prevSource = this.preparedSource;
    const prevPath = this.activeFotPath;
    this.fotCheck = null;
    this.inspectedPatch = null;
    this.preparedBaselineVersion = null;
    this.preparedSource = null;
    this.preflight = null;
    this.resetFirmwareStepIfChanged(prevSource, prevPath, null, '');
    if (clearNotice) {
      this.lastError = null;
      this.statusNotice = null;
    }
  }

  inspectFotBytes(fileName: string, buffer: ArrayBuffer): FotPrecheckResult {
    const result = otaH.precheckFotBuffer(fileName, buffer);
    if (this.isOtaLocked) return result;
    this.resetTerminalProgressIfIdle();
    this.invalidatePrepGates();
    const prevSource = this.preparedSource;
    const prevPath = this.activeFotPath;
    this.fotCheck = result;
    this.inspectedPatch = null;
    this.preparedBaselineVersion = null;
    this.preparedSource = result.valid ? 'local_import' : null;
    this.preflight = null;
    this.resetFirmwareStepIfChanged(prevSource, prevPath, this.preparedSource, this.activeFotPath);
    this.lastError = null;
    this.statusNotice = otaH.buildFotBytesNotice(fileName, result);
    return result;
  }

  async pickBaselineFot(title: string): Promise<string | null> {
    if (this.isOtaLocked) return null;
    const transport = this.transport;
    if (!transport) return null;
    try {
      const picked = await transport.pickFotFile(title);
      if (this.isOtaLocked) return null;
      if (picked) this.baselineFotPath = picked;
      return picked;
    } catch (err) {
      if (!this.isOtaLocked) this.lastError = normalizeCommandError(err);
      return null;
    }
  }

  async pickAndInspectFot(
    title: string,
  ): Promise<'picked' | 'cancelled' | 'use_file_input' | 'error'> {
    if (this.isOtaLocked) return 'cancelled';
    const transport = this.transport;
    if (!transport || transport.isPreview || this.getIsMobile?.()) return 'use_file_input';
    try {
      const picked = await transport.pickFotFile(title);
      if (!picked || this.isOtaLocked) return 'cancelled';
      await this.inspectFotPath(picked);
      return this.isOtaLocked ? 'cancelled' : 'picked';
    } catch (err) {
      if (!this.isOtaLocked) this.lastError = normalizeCommandError(err);
      return 'error';
    }
  }

  private commitPreparedPatch(
    inspected: PatchFotInspectDto,
    source: PreparedFirmwareSource | null,
    baselineVersion: string | null,
    notice: OtaStatusNotice,
  ): void {
    const prevSource = this.preparedSource;
    const prevPath = this.activeFotPath;
    this.inspectedPatch = inspected;
    this.preparedBaselineVersion = inspected.valid ? baselineVersion : null;
    this.preparedSource = inspected.valid ? source : null;
    this.fotCheck = otaH.toBasicFotCheck(inspected.valid, inspected.fileName, inspected.sizeBytes);
    this.preflight = null;
    this.resetFirmwareStepIfChanged(prevSource, prevPath, this.preparedSource, this.activeFotPath);
    this.statusNotice = notice;
  }

  private applyInspectedPatchResult(inspected: PatchFotInspectDto): void {
    this.gates.invalidateOtherPrep('inspect');
    this.commitPreparedPatch(inspected, 'local_import', null, {
      kind: 'fot_valid',
      fileName: inspected.fileName,
      sizeBytes: inspected.sizeBytes,
    });
  }

  async inspectFotFile(file: File): Promise<FotPrecheckResult | null> {
    if (this.isOtaLocked) return null;
    try {
      const buffer = await file.arrayBuffer();
      if (this.isOtaLocked) return null;
      const transport = this.transport;
      if (!transport || transport.isPreview || !transport.importFotBytes) {
        return this.inspectFotBytes(file.name, buffer);
      }
      const localCheck = otaH.precheckFotBuffer(file.name, buffer);
      if (!localCheck.valid) return this.inspectFotBytes(file.name, buffer);
      this.resetTerminalProgressIfIdle();
      const ticket = this.gates.inspect.next();
      this.lastError = null;
      try {
        const inspected = await transport.importFotBytes(file.name, new Uint8Array(buffer));
        if (this.gates.inspect.isLatest(ticket) && !this.isOtaLocked) {
          this.applyInspectedPatchResult(inspected);
        }
        return this.isOtaLocked ? null : this.fotCheck;
      } catch (err) {
        if (this.gates.inspect.isLatest(ticket) && !this.isOtaLocked) {
          this.clearFot();
          this.lastError = normalizeCommandError(err);
        }
        return null;
      } finally {
        this.gates.inspect.settle(ticket);
      }
    } catch {
      if (!this.isOtaLocked) {
        this.clearFot();
        this.setStatusNotice({ kind: 'file_read_failed' });
      }
      return null;
    }
  }

  inspectFotPath(path: string): Promise<PatchFotInspectDto | null>;
  inspectFotPath(transport: StudioTransport, path: string): Promise<PatchFotInspectDto | null>;
  async inspectFotPath(
    transportOrPath: StudioTransport | string,
    maybePath?: string,
  ): Promise<PatchFotInspectDto | null> {
    if (this.isOtaLocked) return null;
    const { transport, path } = otaH.resolveInspectPathArgs(transportOrPath, maybePath, (t) =>
      this.resolveTransport(t),
    );
    if (!transport || !path.trim()) return null;

    this.resetTerminalProgressIfIdle();
    const ticket = this.gates.inspect.next();
    this.lastError = null;
    try {
      const inspected = await transport.inspectFotFile(path);
      if (this.gates.inspect.isLatest(ticket) && !this.isOtaLocked) {
        this.applyInspectedPatchResult(inspected);
      }
      return inspected;
    } catch (err) {
      if (this.gates.inspect.isLatest(ticket) && !this.isOtaLocked) {
        this.lastError = normalizeCommandError(err);
        this.resetPreparedFotState(false);
      }
      return null;
    } finally {
      this.gates.inspect.settle(ticket);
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
    if (this.isOtaLocked) return null;
    const { transport, profile, baselinePath, xresSilentPack } = otaH.resolveBuildOfflinePatchArgs(
      transportOrProfile,
      profileOrBaseline,
      baselineOrSilent,
      maybeSilent,
      (t) => this.resolveTransport(t),
    );
    if (!transport) return null;
    this.resetTerminalProgressIfIdle();
    const ticket = this.gates.build.next();
    this.isBuildingPatch = true;
    this.lastError = null;
    try {
      const built = await transport.buildOfflinePatchFot({
        profile,
        baselineFotPath: baselinePath,
        xresSilentPack,
      });
      if (!this.gates.build.isLatest(ticket) || this.isOtaLocked) return built;
      this.gates.invalidateOtherPrep('build');
      this.selectedTarget = profile;
      this.baselineFotPath = baselinePath;
      this.xresSilentPack = xresSilentPack;
      this.commitPreparedPatch(built, 'local_build', otaH.OFFICIAL_BASELINE_VERSION, {
        kind: 'patch_built',
        fileName: built.fileName,
        profile,
        xresSilentPack,
      });
      return built;
    } catch (err) {
      if (this.gates.build.isLatest(ticket) && !this.isOtaLocked) {
        this.lastError = normalizeCommandError(err);
      }
      return null;
    } finally {
      if (this.gates.build.isLatest(ticket)) this.isBuildingPatch = false;
      this.gates.build.settle(ticket);
    }
  }

  /**
   * 刷新本地官方 `1.2.5` 基线固件缓存状态及最近一次线上版本探测结果。
   */
  async refreshOfficialCacheStatus(
    explicitTransport?: StudioTransport,
  ): Promise<OfficialFirmwareCacheStatusDto | null> {
    const transport = this.resolveTransport(explicitTransport);
    if (!transport) return null;
    const ticket = this.gates.cacheStatus.next();
    try {
      const status = await transport.getOfficialFirmwareCacheStatus();
      if (!this.gates.cacheStatus.isLatest(ticket)) {
        return status;
      }
      this.officialCacheStatus = status;
      this.latestOfficialVersion = status.latestOfficialVersion;
      this.latestOfficialDesc = status.latestOfficialDesc;
      this.hasNewerOfficialVersion = status.hasNewerOfficialVersion;
      if (status.hasCachedBaseline && status.cachedBaselinePath && !this.baselineFotPath.trim()) {
        this.baselineFotPath = status.cachedBaselinePath;
      }
      return status;
    } catch (err) {
      if (this.gates.cacheStatus.isLatest(ticket)) {
        console.warn('[OtaStore] Failed to refresh official firmware cache status:', err);
      }
      return null;
    } finally {
      this.gates.cacheStatus.settle(ticket);
    }
  }

  /**
   * 全端一键自动下载官方固件、校验完整性并在本地合成目标固件（经 `LatestRequestGate` 防止竞态覆盖）。
   */
  async prepareOfficialFirmware(
    options: { forceRedownload?: boolean; preferLatestStock?: boolean } = {},
    explicitTransport?: StudioTransport,
  ): Promise<PreparedOfficialFirmwareDto | null> {
    if (this.isOtaLocked) return null;
    const transport = this.resolveTransport(explicitTransport);
    if (!transport) return null;

    this.resetTerminalProgressIfIdle();
    const requestedTarget = this.selectedTarget;
    const requestedSilent = requestedTarget !== 'stock-1.2.5' && this.xresSilentPack;
    const ticket = this.gates.prepare.next();
    this.isPreparingOfficial = true;
    this.lastError = null;
    try {
      const prepared = await transport.prepareOfficialFirmware({
        targetProfile: requestedTarget,
        xresSilentPack: requestedSilent,
        forceRedownload: Boolean(options.forceRedownload),
        preferLatestStock: Boolean(options.preferLatestStock),
      });
      if (!this.gates.prepare.isLatest(ticket) || this.isOtaLocked) return prepared;
      this.gates.invalidateOtherPrep('prepare');
      this.gates.cacheStatus.invalidate();

      this.commitPreparedPatch(
        prepared.inspect,
        prepared.fromCache ? 'auto_cache' : 'auto_download',
        prepared.baselineVersion,
        otaH.buildOfficialPreparedNotice(prepared, requestedTarget),
      );
      if (prepared.baselineVersion === otaH.OFFICIAL_BASELINE_VERSION) {
        this.baselineFotPath = prepared.baselinePath;
        this.officialCacheStatus = otaH.buildCachedBaselineStatus(
          prepared,
          requestedTarget,
          this.officialCacheStatus?.cachedBaselineSha256 ?? null,
        );
      }
      this.latestOfficialVersion = prepared.latestOfficialVersion;
      this.latestOfficialDesc = prepared.latestOfficialDesc;
      this.hasNewerOfficialVersion = prepared.hasNewerOfficialVersion;
      return prepared;
    } catch (err) {
      if (this.gates.prepare.isLatest(ticket) && !this.isOtaLocked) {
        this.lastError = normalizeCommandError(err);
      }
      return null;
    } finally {
      if (this.gates.prepare.isLatest(ticket)) this.isPreparingOfficial = false;
      this.gates.prepare.settle(ticket);
    }
  }

  /**
   * 当实时设备连接/输入源/轨道/预览拓扑变化时作废预检与慢请求竞态；
   * 活跃锁定期间免疫，完刷展示期间仅延迟标记复位而不破坏完成页视图。
   */
  invalidatePreflightOnLinkChange(): boolean {
    if (this.isOtaLocked) return false;
    if (this.otaProgress.phase === 'completed') {
      this.pendingPostOtaLinkReset = true;
      return false;
    }
    const hadState = otaH.hasLinkDependentPreflightState(
      this.preflight,
      this.isRunningPreflight,
      this.checklist,
      this.statusNotice,
    );
    this.clearLinkDependentPreflightState();
    return hadState;
  }

  syncDeviceLinkState(linkKey: string): boolean {
    if (this.isOtaLocked) {
      this.latestLockedLinkKey = linkKey;
      return false;
    }
    if (this.otaProgress.phase === 'completed') {
      const next = resolveCompletedLinkTransition({
        prevLinkKey: this.lastLinkKey,
        nextLinkKey: linkKey,
        currentState: this.postOtaReconnectState,
        pendingLinkReset: this.pendingPostOtaLinkReset,
      });
      this.lastLinkKey = linkKey;
      this.postOtaReconnectState = next.nextState;
      this.pendingPostOtaLinkReset = next.pendingLinkReset;
      return false;
    }
    if (this.lastLinkKey === null) {
      this.lastLinkKey = linkKey;
      return false;
    }
    if (this.lastLinkKey === linkKey) return false;
    this.lastLinkKey = linkKey;
    return this.invalidatePreflightOnLinkChange();
  }

  async runPreflight(explicitTransport?: StudioTransport): Promise<OtaPreflightDto | null> {
    if (this.isOtaLocked) return null;
    const transport = this.resolveTransport(explicitTransport);
    if (!transport || !this.activeFotPath) return null;
    this.resetTerminalProgressIfIdle();
    const startLinkKey = this.getLinkKey ? this.getLinkKey() : this.lastLinkKey;
    if (startLinkKey !== null) this.lastLinkKey = startLinkKey;
    const ticket = this.gates.preflight.next();
    this.isRunningPreflight = true;
    this.lastError = null;
    try {
      const report = await transport.runOtaPreflight(this.activeFotPath);
      const currentLinkKey = this.getLinkKey ? this.getLinkKey() : this.lastLinkKey;
      if (
        !this.gates.preflight.isLatest(ticket) ||
        this.isOtaLocked ||
        (startLinkKey !== null && currentLinkKey !== startLinkKey)
      ) {
        return report;
      }
      this.preflight = report;
      this.statusNotice = report.ready
        ? { kind: 'preflight_ready' }
        : { kind: 'preflight_blocked', reason: report.blockingReason ?? 'unknown' };
      return report;
    } catch (err) {
      if (this.gates.preflight.isLatest(ticket) && !this.isOtaLocked) {
        this.lastError = normalizeCommandError(err);
      }
      return null;
    } finally {
      if (this.gates.preflight.isLatest(ticket)) this.isRunningPreflight = false;
      this.gates.preflight.settle(ticket);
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
    if (!transport) return null;
    const blockingErr = otaH.resolveStartOtaBlockingError({
      profileMismatch: this.profileMismatch,
      detectedPatchProfile: this.detectedPatchProfile,
      selectedTarget: this.selectedTarget,
      preflightReady: Boolean(this.preflight?.ready),
      preflightBlockingReason: this.preflight?.blockingReason,
      allChecked: this.allChecked,
      fotValidated: this.fotValidated,
      isOtaActive: this.isOtaActive,
      isFlashing: this.isFlashing,
    });
    if (blockingErr) {
      this.lastError = blockingErr;
      return null;
    }
    if (!this.canStartFlash) return null;
    const safetyChecklist = otaH.buildOtaChecklistTuple(this.checklist);
    this.sourceTrack =
      explicitSourceTrack !== undefined ? explicitSourceTrack : (this.getSourceTrack?.() ?? null);
    this.isFlashing = true;
    this.invalidatePrepGates();
    this.lastError = null;
    try {
      const status = await transport.startBleFf15Ota({
        fotPath: this.activeFotPath,
        targetProfile: this.selectedTarget,
        safetyChecklist,
      });
      this.suppressStaleTerminalSync = false;
      const resolved = otaH.normalizeStartOtaStatus(status, this.selectedTarget, this.sourceTrack);
      if (resolved.startHoldMs !== null) {
        this.clearPostOtaTracking();
        this.otaProgress = resolved.nextStatus;
        this.startOrShrinkHoldCountdown(resolved.startHoldMs);
      } else if (resolved.useSyncFallback) {
        this.syncOtaStatus(status);
      } else {
        this.holdCountdown.stop();
        this.otaProgress = resolved.nextStatus;
        if (resolved.nextStatus.phase === 'completed') {
          this.initPostOtaReconnectState();
        } else {
          this.clearPostOtaTracking();
        }
        this.statusNotice = resolved.notice;
      }
      return this.otaProgress;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return null;
    } finally {
      this.isFlashing = false;
    }
  }

  private startOrShrinkHoldCountdown(durationMs: number): void {
    this.holdCountdown.startOrShrink(durationMs, (remainingMs, enforceMinHold) => {
      const snap = otaH.buildHoldProgressSnapshot(this.otaProgress, remainingMs, enforceMinHold);
      this.otaProgress = snap.status;
      this.statusNotice = snap.notice;
    });
  }

  destroy(): void {
    this.gates.invalidateAll();
    this.isBuildingPatch = false;
    this.isPreparingOfficial = false;
    this.isRunningPreflight = false;
    this.lastLinkKey = null;
    this.clearPostOtaTracking();
    this.suppressStaleTerminalSync = false;
    this.holdCountdown.stop();
    this.transport = null;
  }

  clearFot(): void {
    if (this.isOtaLocked) return;
    this.resetTerminalProgressIfIdle();
    this.invalidatePrepGates();
    this.resetPreparedFotState(true);
  }
}

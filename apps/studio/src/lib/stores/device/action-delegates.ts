import { clampPreGainDb } from '../../constants';
import type { SwitchControlId, SwitchPersistenceMode } from '../../switch-policy';
import type { StudioTransport } from '../../transport';
import type {
  ActionNotice,
  ApoImportResult,
  AutoEqSolveRequest,
  AutoEqSolveResult,
  CommandError,
  CommunityPreset,
  EqPreset,
  FirmwareTrack,
  InputSource,
  NavSection,
  PeqBand,
  StudioSnapshotDto,
} from '../../types';
import type { LatestRequestGate } from '../../utils/latest-request-gate';
import type { LogsStore } from '../logs.svelte';
import {
  applyAutoEqSolutionAction,
  applyCommunityPresetAction,
  applyPeqBandsAction,
  type DeviceActionHost,
  exportApoTextAction,
  importApoTextAction,
  setBootDefaultInputAction,
  setEqPresetAction,
  setMultipointLabsAction,
  setPreGainDbAction,
  setUsbKeepaliveAction,
  solveAutoEqAction,
  switchFirmwareTrackPreviewAction,
  updateOffTimerAction,
  updatePeqBandAction,
} from './actions';
import {
  btClearPdlAction,
  btEnterPairingAction,
  clearBtPairAndPowerOffAction,
  focusMainTabAction,
  runWindowAction,
  toggleBtGameModeAction,
  toggleLdacAction,
  toggleLrReverseAction,
  toggleMonoDownmixAction,
  togglePromptToneMutedAction,
} from './actions-flags';
import type { DeviceControlWrites } from './control-writes';
import { DeviceDomainDelegates } from './domain-delegates';
import type { LatestWriteQueue } from './write-queue';

/**
 * 封装开关翻转、PEQ/AutoEQ、蓝牙高级操作与跨窗口命令的薄委托基类，
 * 使 `DeviceStore` 主文件聚焦于响应式状态、快照同步与生命周期编排。
 */
export abstract class DeviceActionDelegates
  extends DeviceDomainDelegates
  implements DeviceActionHost
{
  abstract readonly snapshot: StudioSnapshotDto;
  abstract readonly logs: LogsStore;
  abstract readonly activeTransportLogLevel: 'USB' | 'BLE';
  abstract readonly controlWriteQueue: LatestWriteQueue;
  protected abstract readonly isOtaGuarded: boolean;

  protected abstract readonly controlWrites: DeviceControlWrites;
  protected abstract readonly autoEqGate: LatestRequestGate;
  protected abstract readonly apoImportGate: LatestRequestGate;

  abstract getTransport(): StudioTransport | null;
  abstract notify(notice: ActionNotice): void;
  abstract reportError(err: CommandError): void;
  abstract runCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
    options?: { skipDisconnectRefresh?: boolean },
  ): Promise<boolean>;
  abstract runTransportQuery<T>(
    logSource: string,
    action: (transport: StudioTransport) => Promise<T>,
    isCurrent?: () => boolean,
  ): Promise<T | null>;
  abstract getSwitchPersistenceMode(id: SwitchControlId): SwitchPersistenceMode;
  abstract setInputSource(input: InputSource): Promise<void>;

  toggleLrReverse(): Promise<void> {
    return toggleLrReverseAction(this, this.controlWrites.enqueueBooleanFlag);
  }
  toggleMonoDownmix(): Promise<void> {
    return toggleMonoDownmixAction(this, this.controlWrites.enqueueBooleanFlag);
  }
  toggleBtGameMode(): Promise<void> {
    return toggleBtGameModeAction(this, this.controlWrites.enqueueBooleanFlag);
  }
  togglePromptToneMuted(): Promise<void> {
    return togglePromptToneMutedAction(this, this.controlWrites.enqueueBooleanFlag);
  }
  toggleLdac(): Promise<void> {
    return toggleLdacAction(this, this.controlWrites.enqueueBooleanFlag);
  }

  updateOffTimer(enabled: boolean, minutes: number): Promise<boolean> {
    return updateOffTimerAction(this, enabled, minutes);
  }
  setEqPreset(preset: EqPreset): Promise<void> {
    return setEqPresetAction(this, preset);
  }
  updatePeqBand(band: PeqBand): Promise<boolean> {
    return updatePeqBandAction(this, band);
  }
  setPreGainDb(preGainDb: number): Promise<boolean> {
    return setPreGainDbAction(this, preGainDb);
  }
  applyPeqBands(bands: PeqBand[], preGainDb: number, persist = true): Promise<boolean> {
    return applyPeqBandsAction(this, bands, preGainDb, persist);
  }
  applyCommunityPreset(preset: CommunityPreset): Promise<void> {
    return applyCommunityPresetAction(this, preset);
  }
  applyRemoteCommunityPeqBands(
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
    title: string,
    presetId: string,
  ): Promise<boolean> {
    return this.runCommand(
      'MOONDROP_HUB',
      (t) => t.applyPeqBands(bands, preGainDb, persist),
      () => {
        this.logs.push(
          'INFO',
          'MOONDROP_HUB',
          `Applied remote preset "${presetId}" (preGain=${preGainDb.toFixed(1)} dB, persist=${persist})`,
        );
        this.notify({ kind: 'community_remote_preset_applied', title });
      },
    );
  }
  setBootDefaultInput(source: InputSource | null): Promise<void> {
    return setBootDefaultInputAction(this, source).then(() => undefined);
  }
  setUsbKeepalive(enabled: boolean, persist?: boolean): Promise<boolean> {
    return setUsbKeepaliveAction(this, enabled, persist);
  }
  async switchFirmwareTrackPreview(track: FirmwareTrack): Promise<void> {
    if (this.isOtaGuarded) {
      this.notify({ kind: 'ota_navigation_locked' });
      return;
    }
    await switchFirmwareTrackPreviewAction(this, this.getTransport(), track);
  }
  solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult | null> {
    return solveAutoEqAction(this, this.autoEqGate, req);
  }
  applyAutoEqSolution(solution: AutoEqSolveResult): Promise<boolean> {
    return applyAutoEqSolutionAction(this, solution);
  }
  importApoText(text: string): Promise<ApoImportResult | null> {
    return importApoTextAction(this, this.apoImportGate, text);
  }
  exportApoText(bands: PeqBand[], preGainDb: number): Promise<string | null> {
    return exportApoTextAction(this, bands, preGainDb);
  }
  exportCurrentApoText(): Promise<string | null> {
    return this.exportApoText(this.snapshot.peqBands, clampPreGainDb(this.snapshot.preGainDb));
  }

  btEnterPairing(): Promise<boolean> {
    return btEnterPairingAction(this);
  }
  btClearPdl(): Promise<boolean> {
    return btClearPdlAction(this);
  }
  clearBtPairAndPowerOff(confirmed: boolean): Promise<boolean> {
    return clearBtPairAndPowerOffAction(this, confirmed);
  }
  setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<boolean> {
    return setMultipointLabsAction(this, enabled, acknowledgeLabsRisk, disableLdacAutomatically);
  }

  notifyMainWindowReady(): Promise<void> {
    const t = this.getTransport();
    return runWindowAction(t?.notifyMainWindowReady?.bind(t), (err) => {
      this.logs.push('WARN', 'WINDOW', `${err.code}: ${err.message}`);
    });
  }
  openMainWindow(): Promise<void> {
    const t = this.getTransport();
    return runWindowAction(t ? () => t.openMainWindow() : undefined, (err) =>
      this.reportError(err),
    );
  }
  focusMainWindowTab(tab?: NavSection): Promise<void> {
    return focusMainTabAction(tab, this.getTransport(), (err) => this.reportError(err));
  }
  hideTrayWindow(): Promise<void> {
    const t = this.getTransport();
    return runWindowAction(t ? () => t.hideTrayWindow() : undefined, (err) =>
      this.reportError(err),
    );
  }
}

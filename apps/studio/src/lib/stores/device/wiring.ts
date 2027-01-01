import type { SwitchControlId, SwitchPersistenceMode } from '../../switch-policy';
import type { StudioTransport } from '../../transport';
import type {
  ActionNotice,
  CommandError,
  InputSource,
  PeqBand,
  StudioSnapshotDto,
} from '../../types';
import type { CommunityStore } from '../community.svelte';
import type { DebugStore } from '../debug.svelte';
import type { LinuxUsbStore } from '../linux-usb.svelte';
import type { LogsStore } from '../logs.svelte';
import { type DeviceActionHost, logSleepSnapshot } from './actions';
import { DeviceCommandRunner } from './command-runner';
import { DeviceControlWrites } from './control-writes';
import type { VolumeDeltaNotice } from './equality';
import { InputSwitchController } from './input-controller';
import { DeviceSliderController } from './slider-controls';
import { createDeviceSubStores } from './sub-stores';
import type { LatestWriteQueue } from './write-queue';

export interface DeviceWiringHost {
  actionHost: DeviceActionHost;
  logs: LogsStore;
  controlWriteQueue: LatestWriteQueue;
  existing?: {
    community?: CommunityStore;
    debug?: DebugStore;
    linuxUsb?: LinuxUsbStore;
  };
  getTransport: () => StudioTransport | null;
  getSnapshot: () => StudioSnapshotDto;
  getIsOnline: () => boolean;
  getIsPureBle: () => boolean;
  getLastError: () => CommandError | null;
  nextErrorSeq: () => number;
  getErrorSeq: () => number;
  clearError: () => void;
  recordError: (err: CommandError) => void;
  applySnapshot: (snap: StudioSnapshotDto) => boolean;
  refreshSnapshotSilent: () => void;
  refreshSnapshot: () => Promise<void>;
  notify: (notice: ActionNotice) => void;
  isLinuxOs: () => boolean;
  getCanControlVolume: () => boolean;
  getCanControlBalance: () => boolean;
  getCanControlLed: () => boolean;
  getCanControlLedBlackout: () => boolean;
  getFlashWearOnPreGain: () => boolean;
  getVolumeUnmuteOnUp: () => boolean;
  getDisplayedLedBrightness: () => number;
  getSwitchPersistenceMode: (id: SwitchControlId) => SwitchPersistenceMode;
  shouldPersistControl: (id: 'master_volume' | 'lr_balance' | 'led_state') => boolean;
  getPendingVolume: () => number | null;
  setPendingVolume: (v: number | null) => void;
  getPendingBalance: () => number | null;
  setPendingBalance: (v: number | null) => void;
  getPendingLed: () => number | null;
  setPendingLed: (v: number | null) => void;
  setPendingInput: (input: InputSource | null) => void;
  setInputBusy: (busy: boolean) => void;
  setVolumeDeltaNotice: (n: VolumeDeltaNotice | null) => void;
  applyRemoteCommunityPeqBands: (
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
    title: string,
    presetId: string,
  ) => Promise<boolean>;
}

export function createDeviceControllers(host: DeviceWiringHost): {
  community: CommunityStore;
  debug: DebugStore;
  linuxUsb: LinuxUsbStore;
  inputController: InputSwitchController;
  commandRunner: DeviceCommandRunner;
  sliders: DeviceSliderController;
  controlWrites: DeviceControlWrites;
} {
  const inputController = new InputSwitchController({
    host: host.actionHost,
    getIsOnline: host.getIsOnline,
    getIsPureBle: host.getIsPureBle,
    getLastError: host.getLastError,
    setPendingInput: host.setPendingInput,
    setBusy: host.setInputBusy,
  });

  const commandRunner = new DeviceCommandRunner({
    getTransport: host.getTransport,
    getIsOnline: host.getIsOnline,
    getIsPureBle: host.getIsPureBle,
    getInPureBleTailWindow: () => inputController.inPureBleTailWindow,
    waitForPureBleSettle: () => inputController.waitForPureBleSettle(),
    logs: host.logs,
    nextErrorSeq: host.nextErrorSeq,
    getErrorSeq: host.getErrorSeq,
    clearError: host.clearError,
    recordError: host.recordError,
    applySnapshot: (snap) => host.applySnapshot(snap),
    refreshSnapshotSilent: host.refreshSnapshotSilent,
  });

  const sliders = new DeviceSliderController({
    logs: host.logs,
    getSnapshot: host.getSnapshot,
    getCanControlVolume: host.getCanControlVolume,
    getCanControlBalance: host.getCanControlBalance,
    getCanControlLed: host.getCanControlLed,
    getFlashWearOnPreGain: host.getFlashWearOnPreGain,
    getVolumeUnmuteOnUp: host.getVolumeUnmuteOnUp,
    shouldPersistControl: host.shouldPersistControl,
    getPendingVolume: host.getPendingVolume,
    setPendingVolume: host.setPendingVolume,
    getPendingBalance: host.getPendingBalance,
    setPendingBalance: host.setPendingBalance,
    getPendingLed: host.getPendingLed,
    setPendingLed: host.setPendingLed,
    setVolumeDeltaNotice: host.setVolumeDeltaNotice,
    notifyVolumeStepped: (delta, volume, maxVolume) =>
      host.notify({ kind: 'volume_stepped', delta, volume, maxVolume }),
    recordError: host.recordError,
    runCommand: (src, action, onSuccess) => commandRunner.runCommand(src, action, onSuccess),
    runPureBleAwareControlCommand: (src, action, onSuccess) =>
      commandRunner.runPureBleAwareControlCommand(src, action, onSuccess),
  });

  const subStores = createDeviceSubStores({
    logs: host.logs,
    existing: host.existing,
    getSnapshot: host.getSnapshot,
    isLinuxOs: host.isLinuxOs,
    shouldPersistPeqProfile: () => host.getSwitchPersistenceMode('peq_profile') === 'persistent',
    applyRemoteCommunityPeqBands: host.applyRemoteCommunityPeqBands,
    onNotice: host.notify,
    onError: host.recordError,
    onClearError: host.clearError,
    onLinuxUsbAuthorized: async () => {
      host.clearError();
      await host.refreshSnapshot();
    },
  });

  const controlWrites = new DeviceControlWrites({
    logs: host.logs,
    controlWriteQueue: host.controlWriteQueue,
    sliders,
    getSnapshot: host.getSnapshot,
    getFlashWearOnPreGain: host.getFlashWearOnPreGain,
    getCanControlLedBlackout: host.getCanControlLedBlackout,
    getDisplayedLedBrightness: host.getDisplayedLedBrightness,
    getSwitchPersistenceMode: host.getSwitchPersistenceMode,
    clearPendingLedBrightnessIfIdle: () => host.setPendingLed(null),
    onSleepLogged: (snap, mode) => logSleepSnapshot(host.actionHost, snap, mode),
    notify: host.notify,
    runCommand: (src, action, onSuccess) => commandRunner.runCommand(src, action, onSuccess),
    runPureBleAwareControlCommand: (src, action, onSuccess) =>
      commandRunner.runPureBleAwareControlCommand(src, action, onSuccess),
  });

  return {
    community: subStores.community,
    debug: subStores.debug,
    linuxUsb: subStores.linuxUsb,
    inputController,
    commandRunner,
    sliders,
    controlWrites,
  };
}

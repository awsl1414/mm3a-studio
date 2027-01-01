import type { ActionNotice, CommandError, PeqBand, StudioSnapshotDto } from '../../types';
import type { CommunityStore } from '../community.svelte';
import { CommunityStore as DefaultCommunityStore } from '../community.svelte';
import type { DebugStore } from '../debug.svelte';
import { DebugStore as DefaultDebugStore } from '../debug.svelte';
import type { LinuxUsbStore } from '../linux-usb.svelte';
import { LinuxUsbStore as DefaultLinuxUsbStore } from '../linux-usb.svelte';
import type { LogsStore } from '../logs.svelte';

export interface CreateDeviceSubStoresOptions {
  logs: LogsStore;
  existing?: {
    community?: CommunityStore;
    debug?: DebugStore;
    linuxUsb?: LinuxUsbStore;
  };
  getSnapshot: () => StudioSnapshotDto;
  isLinuxOs: () => boolean;
  shouldPersistPeqProfile: () => boolean;
  applyRemoteCommunityPeqBands: (
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
    title: string,
    presetId: string,
  ) => Promise<boolean>;
  onNotice: (notice: ActionNotice) => void;
  onError: (err: CommandError) => void;
  onClearError: () => void;
  onLinuxUsbAuthorized: () => Promise<void>;
}

export function createDeviceSubStores(opts: CreateDeviceSubStoresOptions): {
  community: CommunityStore;
  debug: DebugStore;
  linuxUsb: LinuxUsbStore;
} {
  const community =
    opts.existing?.community ??
    new DefaultCommunityStore({
      logs: opts.logs,
      onNotice: opts.onNotice,
      getDefaultPeqPayload: () => {
        const snap = opts.getSnapshot();
        return { bands: snap.peqBands, preGainDb: snap.preGainDb };
      },
      getSampleRateHz: () => opts.getSnapshot().stream.sampleRateHz,
      getMaxPeqBands: () => opts.getSnapshot().capabilities.max_peq_bands,
      shouldPersistPeqProfile: opts.shouldPersistPeqProfile,
      applyPeqBandsToDevice: opts.applyRemoteCommunityPeqBands,
    });

  const debug =
    opts.existing?.debug ??
    new DefaultDebugStore({
      logs: opts.logs,
      onError: opts.onError,
      onSuccessClearError: opts.onClearError,
      onNotice: opts.onNotice,
    });

  const linuxUsb =
    opts.existing?.linuxUsb ??
    new DefaultLinuxUsbStore({
      logs: opts.logs,
      isLinuxOs: opts.isLinuxOs,
      onError: opts.onError,
      onNotice: opts.onNotice,
      onAuthorized: opts.onLinuxUsbAuthorized,
    });

  return { community, debug, linuxUsb };
}

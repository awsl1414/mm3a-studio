import {
  createDefaultSwitchPersistenceModes,
  SWITCH_POLICY_LIST,
  type SwitchControlId,
  type SwitchPersistenceMode,
} from '../../switch-policy';
import { normalizeCommandError, type StudioTransport } from '../../transport';
import type {
  NavSection,
  OtaExitBlockedEventDto,
  PowerLifecycleStatusDto,
  StereoVuTelemetry,
  StudioSnapshotDto,
} from '../../types';
import type { LatestRequestGate } from '../../utils/latest-request-gate';
import type { LogsStore } from '../logs.svelte';
import {
  KV_KEY_SWITCH_PERSISTENCE_MODES,
  KV_KEY_VOLUME_CONTROL_MODE,
  KV_KEY_VOLUME_UNMUTE_ON_UP,
  type VolumeControlMode,
} from './equality';

export function parseSwitchPersistenceModes(
  raw: unknown,
): Record<SwitchControlId, SwitchPersistenceMode> {
  const next = createDefaultSwitchPersistenceModes();
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    return next;
  }
  const record = raw as Record<string, unknown>;
  for (const entry of SWITCH_POLICY_LIST) {
    const val = record[entry.id];
    if (val === 'temporary' || val === 'persistent') {
      next[entry.id] = val;
    }
  }
  return next;
}

export async function subscribeDeviceEvents(params: {
  transport: StudioTransport;
  isCurrent: () => boolean;
  onStorageReload: (scope: 'all' | 'console' | 'favorites') => void;
  onSnapshot: (incoming: StudioSnapshotDto) => void;
  onVuTelemetry: (vu: StereoVuTelemetry | null) => void;
  onNavigate: (tab: NavSection) => void;
  onPowerLifecycle: (status: PowerLifecycleStatusDto) => void;
  onOtaExitBlocked: (evt: OtaExitBlockedEventDto) => void;
}): Promise<Array<() => void>> {
  const { transport, isCurrent } = params;
  const unsubs = await Promise.all([
    transport.subscribeStorageChanged
      ? transport.subscribeStorageChanged((event) => {
          if (!isCurrent()) return;
          if (event.domain === 'all') params.onStorageReload('all');
          else if (event.domain === 'kv_state' && event.namespace === 'console')
            params.onStorageReload('console');
          else if (
            event.domain === 'community_favorites' ||
            (event.domain === 'kv_state' && event.namespace === 'community')
          ) {
            params.onStorageReload('favorites');
          }
        })
      : Promise.resolve(null),
    transport.subscribeSnapshot((incoming) => {
      if (isCurrent()) params.onSnapshot(incoming);
    }),
    transport.subscribeVuTelemetry
      ? transport.subscribeVuTelemetry((vu) => {
          if (isCurrent()) params.onVuTelemetry(vu);
        })
      : Promise.resolve(null),
    transport.subscribeNavigate((tab) => {
      if (isCurrent()) params.onNavigate(tab);
    }),
    transport.subscribePowerLifecycle
      ? transport.subscribePowerLifecycle((status) => {
          if (isCurrent()) params.onPowerLifecycle(status);
        })
      : Promise.resolve(null),
    transport.subscribeOtaExitBlocked
      ? transport.subscribeOtaExitBlocked((evt) => {
          if (isCurrent()) params.onOtaExitBlocked(evt);
        })
      : Promise.resolve(null),
  ]);
  return unsubs.filter((fn): fn is () => void => fn !== null);
}

export async function reloadConsoleStorage(params: {
  transport: StudioTransport;
  gate: LatestRequestGate;
  logs: LogsStore;
  setVolumeControlMode: (mode: VolumeControlMode) => void;
  setVolumeUnmuteOnUp: (enabled: boolean) => void;
  setSwitchPersistenceModes: (modes: Record<SwitchControlId, SwitchPersistenceMode>) => void;
}): Promise<void> {
  if (!params.transport.storageGetKvNamespace) return;
  const ticket = params.gate.next();
  try {
    const entries = await params.transport.storageGetKvNamespace('console');
    if (!params.gate.isLatest(ticket)) return;
    const modeEntry = entries.find((e) => e.key === KV_KEY_VOLUME_CONTROL_MODE);
    if (modeEntry) {
      params.setVolumeControlMode(modeEntry.value === 'relative' ? 'relative' : 'absolute');
    }
    const unmuteEntry = entries.find((e) => e.key === KV_KEY_VOLUME_UNMUTE_ON_UP);
    if (unmuteEntry && typeof unmuteEntry.value === 'boolean') {
      params.setVolumeUnmuteOnUp(unmuteEntry.value);
    }
    const persistenceEntry = entries.find((e) => e.key === KV_KEY_SWITCH_PERSISTENCE_MODES);
    if (persistenceEntry) {
      params.setSwitchPersistenceModes(parseSwitchPersistenceModes(persistenceEntry.value));
    }
  } catch (err) {
    params.logs.push(
      'WARN',
      'STORAGE',
      `reload console prefs failed: ${normalizeCommandError(err).message}`,
    );
  } finally {
    params.gate.settle(ticket);
  }
}

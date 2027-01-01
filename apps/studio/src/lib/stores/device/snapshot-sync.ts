import type { ExtendedPlatformCapabilities } from '../../platform-registry';
import type { StudioSnapshotDto } from '../../types';
import { decorateSnapshotWithPlatformOverride } from './capabilities';
import {
  type DeviceContextResetReason,
  deviceFieldsEqual,
  otaStatusEqual,
  visualPreferencesEqual,
} from './equality';

export type SnapshotEvaluationResult =
  | { kind: 'stale' }
  | { kind: 'vu_only'; effective: StudioSnapshotDto }
  | {
      kind: 'apply';
      effective: StudioSnapshotDto;
      resetReason: DeviceContextResetReason | null;
      notifyPrefs: boolean;
      notifyOta: boolean;
      notifyDevice: boolean;
    };

/**
 * 对比传入快照与当前状态，过滤乱序旧 revision 并判定需要触发的增量通知范围。
 */
export function evaluateIncomingSnapshot(params: {
  prev: StudioSnapshotDto;
  incoming: StudioSnapshotDto;
  wasHydrated: boolean;
  forceRehydrate: boolean;
  lastAppliedRevision: number;
  previewPlatformOverride: ExtendedPlatformCapabilities | null;
}): SnapshotEvaluationResult {
  const { prev, incoming, wasHydrated, forceRehydrate, lastAppliedRevision } = params;
  const highWaterRev = Math.max(prev.revision, lastAppliedRevision);
  if (
    highWaterRev > 0 &&
    (wasHydrated && !forceRehydrate
      ? incoming.revision <= highWaterRev
      : incoming.revision < highWaterRev)
  ) {
    return { kind: 'stale' };
  }
  const effective = decorateSnapshotWithPlatformOverride(incoming, params.previewPlatformOverride);
  const deviceChanged = !deviceFieldsEqual(prev, effective);
  const prefsChanged = !visualPreferencesEqual(prev.preferences, effective.preferences);
  const otaChanged = !otaStatusEqual(prev.ota, effective.ota);

  if (wasHydrated && !forceRehydrate && !deviceChanged && !prefsChanged && !otaChanged) {
    return { kind: 'vu_only', effective };
  }

  const disconnectedNow = prev.connected && !effective.connected;
  const trackChanged = prev.firmwareTrack !== effective.firmwareTrack;
  const resetReason: DeviceContextResetReason | null =
    wasHydrated && (disconnectedNow || trackChanged)
      ? disconnectedNow
        ? 'disconnected'
        : 'track_changed'
      : null;

  return {
    kind: 'apply',
    effective,
    resetReason,
    notifyPrefs: !wasHydrated || forceRehydrate || prefsChanged,
    notifyOta: !wasHydrated || forceRehydrate || otaChanged,
    notifyDevice: !wasHydrated || forceRehydrate || deviceChanged,
  };
}

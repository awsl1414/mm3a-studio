import { normalizeCommandError, type StudioTransport } from '../../transport';
import { resolveStudioTransport } from '../../transport-factory';
import type {
  NavSection,
  OtaExitBlockedEventDto,
  PowerLifecycleStatusDto,
  StereoVuTelemetry,
  StudioSnapshotDto,
} from '../../types';
import type { LogsStore } from '../logs.svelte';
import { subscribeDeviceEvents } from './subscriptions';

export interface BootstrapDeviceTransportOptions {
  injectedTransport: StudioTransport | null;
  logs: LogsStore;
  passive?: boolean;
  isCurrent: () => boolean;
  onTransportReady: (transport: StudioTransport, unsubs: Array<() => void>) => void;
  onStorageReload: (scope: 'all' | 'console' | 'favorites') => Promise<void>;
  onSnapshot: (snapshot: StudioSnapshotDto, options?: { forceRehydrate?: boolean }) => void;
  onVuTelemetry: (vu: StereoVuTelemetry | null) => void;
  onNavigate: (tab: NavSection) => void;
  onPowerLifecycle: (status: PowerLifecycleStatusDto) => void;
  onOtaExitBlocked: (evt: OtaExitBlockedEventDto) => void;
  onAfterInitialSnapshot: () => void;
}

/**
 * 解析传输层、订阅设备事件并拉取首帧快照与持久化配置；
 * 通过 `isCurrent` 门控防止组件销毁或并发重入导致旧订阅泄漏。
 */
export async function bootstrapDeviceTransport(
  opts: BootstrapDeviceTransportOptions,
): Promise<StudioTransport | null> {
  const transport = opts.injectedTransport ?? (await resolveStudioTransport());
  if (!opts.isCurrent()) return null;

  const activeUnsubs = await subscribeDeviceEvents({
    transport,
    isCurrent: opts.isCurrent,
    onStorageReload: opts.onStorageReload,
    onSnapshot: (incoming) => opts.onSnapshot(incoming),
    onVuTelemetry: opts.onVuTelemetry,
    onNavigate: opts.onNavigate,
    onPowerLifecycle: opts.onPowerLifecycle,
    onOtaExitBlocked: opts.onOtaExitBlocked,
  });
  if (!opts.isCurrent()) {
    for (const fn of activeUnsubs) fn();
    return null;
  }
  opts.onTransportReady(transport, activeUnsubs);

  const [initial] = await Promise.all([
    transport.getStudioSnapshot(opts.passive ? { passive: true } : undefined),
    opts.onStorageReload('all'),
  ]);
  if (!opts.isCurrent()) return null;
  opts.onSnapshot(initial, { forceRehydrate: true });
  opts.onAfterInitialSnapshot();
  void transport
    .getPowerLifecycleStatus()
    .then((s) => {
      if (opts.isCurrent()) opts.onPowerLifecycle(s);
    })
    .catch((err) => {
      const n = normalizeCommandError(err);
      opts.logs.push('WARN', 'POWER', `${n.code}: ${n.message}`);
    });
  return transport;
}

export async function refreshDeviceSnapshotAction(params: {
  runCommand: (
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
    options?: { skipDisconnectRefresh?: boolean },
  ) => Promise<boolean>;
  logs: LogsStore;
  silent: boolean;
  onRefreshed: (snap: StudioSnapshotDto) => void;
  afterRefresh: () => void;
}): Promise<void> {
  await params.runCommand(
    'HID 0x4B',
    (t) => t.getStudioSnapshot(),
    (snap) => {
      const level =
        snap.transportMode === 'ble_gatt' ||
        snap.transportMode === 'ble_gaia' ||
        snap.transportMode === 'preview_ble_gatt'
          ? 'BLE'
          : 'USB';
      params.logs.push(
        level,
        level === 'BLE' ? 'BLE' : 'HID 0x4B',
        `Snapshot rev=${snap.revision} phase=${snap.connectionPhase} fw=${snap.firmwareVersion}`,
      );
      if (!params.silent) params.onRefreshed(snap);
    },
    { skipDisconnectRefresh: true },
  );
  params.afterRefresh();
}

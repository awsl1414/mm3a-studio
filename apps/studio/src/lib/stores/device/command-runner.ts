import { normalizeCommandError, type StudioTransport } from '../../transport';
import type { CommandError, StudioSnapshotDto } from '../../types';
import type { LogsStore } from '../logs.svelte';
import {
  DISCONNECT_REFRESH_DEBOUNCE_MS,
  isSwitchHandoffPendingError,
  PURE_BLE_RETRY_BACKOFF_MS,
  shouldTriggerDisconnectRefresh,
} from './equality';

export interface DeviceCommandRunnerHost {
  getTransport: () => StudioTransport | null;
  getIsOnline: () => boolean;
  getIsPureBle: () => boolean;
  getInPureBleTailWindow: () => boolean;
  waitForPureBleSettle: () => Promise<void>;
  logs: LogsStore;
  nextErrorSeq: () => number;
  getErrorSeq: () => number;
  clearError: () => void;
  recordError: (err: CommandError) => void;
  applySnapshot: (snap: StudioSnapshotDto) => boolean;
  refreshSnapshotSilent: () => void;
}

export class DeviceCommandRunner {
  private disconnectRefreshTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly host: DeviceCommandRunnerHost) {}

  clearTimers(): void {
    if (this.disconnectRefreshTimer) {
      clearTimeout(this.disconnectRefreshTimer);
      this.disconnectRefreshTimer = null;
    }
  }

  private scheduleDisconnectRefresh(): void {
    this.clearTimers();
    this.disconnectRefreshTimer = setTimeout(() => {
      this.disconnectRefreshTimer = null;
      if (this.host.getIsOnline() && this.host.getTransport()) {
        this.host.refreshSnapshotSilent();
      }
    }, DISCONNECT_REFRESH_DEBOUNCE_MS);
  }

  async runCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
    options?: { skipDisconnectRefresh?: boolean },
  ): Promise<boolean> {
    const transport = this.host.getTransport();
    if (!transport) {
      this.host.recordError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      return false;
    }
    const startErrorSeq = this.host.getErrorSeq();
    try {
      const updated = await action(transport);
      if (this.host.getErrorSeq() === startErrorSeq) this.host.clearError();
      this.host.applySnapshot(updated);
      onSuccess?.(updated);
      return true;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      if (isSwitchHandoffPendingError(normalized)) {
        // 主动切源宽限期内后端正在快速重挂，静默等待收敛，避免误弹红错或盲刷新打断交接。
        this.host.logs.push('INFO', logSource, `${normalized.code}: ${normalized.message}`);
        return false;
      }
      this.host.recordError(normalized);
      this.host.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      if (
        !options?.skipDisconnectRefresh &&
        shouldTriggerDisconnectRefresh(
          normalized,
          this.host.getIsOnline(),
          this.host.getIsPureBle(),
        )
      ) {
        this.scheduleDisconnectRefresh();
      }
      return false;
    }
  }

  runPureBleAwareControlCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
  ): Promise<boolean> {
    if (!this.host.getIsPureBle()) return this.runCommand(logSource, action, onSuccess);
    return (async () => {
      await this.host.waitForPureBleSettle();
      const transport = this.host.getTransport();
      if (!transport || !this.host.getInPureBleTailWindow()) {
        return this.runCommand(logSource, action, onSuccess);
      }
      const startErrorSeq = this.host.getErrorSeq();
      try {
        const updated = await action(transport);
        if (this.host.getErrorSeq() === startErrorSeq) this.host.clearError();
        this.host.applySnapshot(updated);
        onSuccess?.(updated);
        return true;
      } catch (err) {
        const normalized = normalizeCommandError(err);
        if (isSwitchHandoffPendingError(normalized)) {
          this.host.logs.push('INFO', logSource, `${normalized.code}: ${normalized.message}`);
          return false;
        }
        if (normalized.code === 'TRANSPORT_IO') {
          await new Promise<void>((resolve) => {
            setTimeout(resolve, PURE_BLE_RETRY_BACKOFF_MS);
          });
          await this.host.waitForPureBleSettle();
          return this.runCommand(logSource, action, onSuccess);
        }
        this.host.recordError(normalized);
        this.host.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
        if (
          shouldTriggerDisconnectRefresh(
            normalized,
            this.host.getIsOnline(),
            this.host.getIsPureBle(),
          )
        ) {
          this.scheduleDisconnectRefresh();
        }
        return false;
      }
    })();
  }

  async runTransportQuery<T>(
    logSource: string,
    action: (transport: StudioTransport) => Promise<T>,
    isCurrent?: () => boolean,
  ): Promise<T | null> {
    const transport = this.host.getTransport();
    if (!transport) {
      if (!isCurrent || isCurrent()) {
        this.host.recordError({
          code: 'DEVICE_NOT_FOUND',
          message: 'Transport is not initialized yet',
          recoverable: true,
          details: { reason: 'no_transport' },
        });
      }
      return null;
    }
    const startErrorSeq = this.host.getErrorSeq();
    try {
      const result = await action(transport);
      if ((!isCurrent || isCurrent()) && this.host.getErrorSeq() === startErrorSeq) {
        this.host.clearError();
      }
      return result;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      if (!isCurrent || isCurrent()) this.host.recordError(normalized);
      this.host.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }
}

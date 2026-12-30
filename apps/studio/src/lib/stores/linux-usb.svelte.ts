import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  ActionNotice,
  CommandError,
  LinuxUsbAuthResultDto,
  LinuxUsbPermissionStatusDto,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';
import type { LogsStore } from './logs.svelte';

export interface LinuxUsbStoreOptions {
  logs: LogsStore;
  isLinuxOs: () => boolean;
  onError?: (err: CommandError) => void;
  onNotice?: (notice: ActionNotice) => void;
  onAuthorized?: () => Promise<void> | void;
}

/**
 * Linux USB HID (`udev` / `hidraw` 权限) 专责领域 Store。
 */
export class LinuxUsbStore {
  permission = $state<LinuxUsbPermissionStatusDto | null>(null);
  authorizing = $state(false);

  private transport: StudioTransport | null = null;
  private readonly logs: LogsStore;
  private readonly isLinuxOs: () => boolean;
  private readonly onError?: (err: CommandError) => void;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly onAuthorized?: () => Promise<void> | void;
  private readonly permissionGate = new LatestRequestGate();

  constructor(options: LinuxUsbStoreOptions) {
    this.logs = options.logs;
    this.isLinuxOs = options.isLinuxOs;
    this.onError = options.onError;
    this.onNotice = options.onNotice;
    this.onAuthorized = options.onAuthorized;
  }

  attachTransport(transport: StudioTransport | null): void {
    this.transport = transport;
  }

  destroy(): void {
    this.permissionGate.invalidate();
    this.authorizing = false;
    this.transport = null;
  }

  async refreshPermission(): Promise<LinuxUsbPermissionStatusDto | null> {
    if (!this.transport || !this.isLinuxOs()) return null;
    const ticket = this.permissionGate.next();
    try {
      const status = await this.transport.getLinuxUsbPermissionStatus();
      if (this.permissionGate.isLatest(ticket)) {
        this.permission = status;
      }
      return status;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'LINUX_UDEV', `${normalized.code}: ${normalized.message}`);
      return null;
    } finally {
      this.permissionGate.settle(ticket);
    }
  }

  async installUdevRules(): Promise<LinuxUsbAuthResultDto | null> {
    if (!this.transport || this.authorizing) return null;
    this.authorizing = true;
    try {
      const result = await this.transport.installLinuxUdevRules();
      this.permissionGate.invalidate();
      this.permission = result.status;
      if (result.cancelled) {
        this.onNotice?.({ kind: 'linux_usb_auth_cancelled' });
      } else if (result.authorized) {
        this.onNotice?.({ kind: 'linux_usb_authorized' });
        await this.onAuthorized?.();
      } else if (result.message) {
        this.onError?.({
          code: 'TRANSPORT_IO',
          message: result.message,
          recoverable: true,
          details: { reason: 'linux_udev_install_failed' },
        });
      }
      return result;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.onError?.(normalized);
      this.logs.push('WARN', 'LINUX_UDEV', `${normalized.code}: ${normalized.message}`);
      return null;
    } finally {
      this.authorizing = false;
    }
  }
}

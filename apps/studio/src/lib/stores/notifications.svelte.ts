import { normalizeCommandError, type StudioTransport } from '../transport';
import type { CommandError, NotificationPermission } from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';

export type NotificationFeedbackState =
  | { kind: 'sent' }
  | { kind: 'permission_denied' }
  | { kind: 'unsupported' }
  | { kind: 'cooldown' }
  | { kind: 'disabled' }
  | { kind: 'plugin_error'; error?: CommandError; rawDetail?: string }
  | null;

/**
 * 原生系统通知权限与受控测试派发专责领域 Store。
 * 仅保存结构化状态与 `CommandError`，展示译文由渲染层实时格式化。
 */
export class NotificationsStore {
  permission = $state<NotificationPermission>('prompt');
  checkingPermission = $state(false);
  requestingPermission = $state(false);
  sendingTest = $state(false);
  feedback = $state<NotificationFeedbackState>(null);

  private transport: StudioTransport | null = null;
  private readonly permissionGate = new LatestRequestGate();

  attachTransport(transport: StudioTransport | null): void {
    this.transport = transport;
  }

  clearFeedback(): void {
    this.feedback = null;
  }

  async refreshPermission(): Promise<NotificationPermission> {
    const transport = this.transport;
    if (!transport) {
      this.permission = 'unsupported';
      return this.permission;
    }
    const ticket = this.permissionGate.next();
    this.checkingPermission = true;
    try {
      const next = await transport.getNotificationPermission();
      if (this.permissionGate.isLatest(ticket)) {
        this.permission = next;
      }
      return next;
    } catch (err) {
      if (this.permissionGate.isLatest(ticket)) {
        this.permission = 'unsupported';
        this.feedback = {
          kind: 'plugin_error',
          error: normalizeCommandError(err),
        };
      }
      return 'unsupported';
    } finally {
      if (this.permissionGate.isLatest(ticket)) {
        this.checkingPermission = false;
      }
      this.permissionGate.settle(ticket);
    }
  }

  async requestPermission(): Promise<NotificationPermission> {
    const transport = this.transport;
    if (!transport) {
      this.permission = 'unsupported';
      this.feedback = { kind: 'unsupported' };
      return this.permission;
    }
    this.requestingPermission = true;
    this.feedback = null;
    try {
      const next = await transport.requestNotificationPermission();
      this.permissionGate.invalidate();
      this.permission = next;
      if (next === 'denied') {
        this.feedback = { kind: 'permission_denied' };
      } else if (next === 'unsupported') {
        this.feedback = { kind: 'unsupported' };
      }
      return next;
    } catch (err) {
      this.feedback = {
        kind: 'plugin_error',
        error: normalizeCommandError(err),
      };
      return this.permission;
    } finally {
      this.requestingPermission = false;
    }
  }

  async sendTestNotification(title: string, body: string): Promise<boolean> {
    const transport = this.transport;
    if (!transport) {
      this.permission = 'unsupported';
      this.feedback = { kind: 'unsupported' };
      return false;
    }
    this.sendingTest = true;
    this.feedback = null;
    try {
      const result = await transport.sendSystemNotification({
        category: 'test',
        title,
        body,
        dedupeKey: 'settings-test-notification',
        cooldownMs: 1_500,
      });
      this.permissionGate.invalidate();
      this.permission = result.permission;
      if (result.sent) {
        this.feedback = { kind: 'sent' };
        return true;
      }
      switch (result.skipReason) {
        case 'permissionDenied':
          this.feedback = { kind: 'permission_denied' };
          break;
        case 'unsupported':
          this.feedback = { kind: 'unsupported' };
          break;
        case 'cooldownSuppressed':
          this.feedback = { kind: 'cooldown' };
          break;
        case 'disabledByUser':
        case 'categoryDisabled':
          this.feedback = { kind: 'disabled' };
          break;
        default:
          this.feedback = {
            kind: 'plugin_error',
            rawDetail: result.errorMessage ?? result.skipReason ?? 'unknown',
          };
          break;
      }
      return false;
    } catch (err) {
      this.feedback = {
        kind: 'plugin_error',
        error: normalizeCommandError(err),
      };
      return false;
    } finally {
      this.sendingTest = false;
    }
  }

  destroy(): void {
    this.permissionGate.invalidate();
    this.checkingPermission = false;
    this.requestingPermission = false;
    this.sendingTest = false;
    this.transport = null;
  }
}

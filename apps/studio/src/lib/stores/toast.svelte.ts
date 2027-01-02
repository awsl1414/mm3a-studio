import { TOAST_MAX_VISIBLE, TOAST_TIMING_MS } from '../constants';
import type { ActionNotice, CommandError, ToastContent, ToastItem, ToastTone } from '../types';

export interface PushToastOptions {
  tone: ToastTone;
  content: ToastContent;
  durationMs?: number;
  dedupeKey?: string;
}

interface TimerState {
  remainingMs: number;
  startedAt: number | null;
  handle: ReturnType<typeof setTimeout> | null;
  paused: boolean;
}

function defaultDurationForTone(tone: ToastTone): number {
  switch (tone) {
    case 'success':
      return TOAST_TIMING_MS.SUCCESS;
    case 'info':
      return TOAST_TIMING_MS.INFO;
    case 'warning':
      return TOAST_TIMING_MS.WARNING;
    case 'error':
      return TOAST_TIMING_MS.ERROR;
    case 'quote':
      return TOAST_TIMING_MS.QUOTE;
  }
}

function resolveNoticeDedupeKey(notice: ActionNotice): string {
  switch (notice.kind) {
    case 'snapshot_refreshed':
    case 'connection_restored':
    case 'connection_not_found':
      return 'notice:connection_status';
    case 'eq_preset_applied':
    case 'community_preset_applied':
    case 'community_remote_preset_applied':
    case 'autoeq_applied':
      return 'notice:eq_apply';
    case 'quick_peq_pinned':
    case 'quick_peq_unpinned':
      return 'notice:quick_peq_pin';
    case 'bt_pairing_entered':
    case 'bt_pdl_cleared':
    case 'bt_pair_cleared_and_powered_off':
      return 'notice:bt_pair';
    case 'theme_changed':
    case 'glass_mode_changed':
    case 'glass_intensity_changed':
    case 'pure_monitor_changed':
      return 'notice:appearance';
    case 'custom_theme_saved':
    case 'custom_theme_deleted':
    case 'custom_theme_imported':
    case 'custom_theme_exported':
      return 'notice:custom_theme';
    case 'i2c_register_read':
    case 'i2c_register_written':
      return 'notice:i2c_register';
    case 'apo_imported':
    case 'apo_exported':
      return 'notice:apo_io';
    case 'community_signed_in':
    case 'community_signed_out':
    case 'community_registered':
      return 'notice:community_auth';
    case 'linux_usb_authorized':
    case 'linux_usb_auth_cancelled':
      return 'notice:linux_usb_auth';
    default:
      return `notice:${notice.kind}`;
  }
}

/**
 * 应用内轻薄微反馈胶囊队列：
 * - 最多同时展示 `TOAST_MAX_VISIBLE`（3）条，超出时优先淘汰最旧非错误条目以保留未读报错；
 * - 同类高频切换（如左右声道互换、输入源/音效切换、连接刷新）原地合并更新并重置倒计时；
 * - 全类型严格自动消失，且支持 hover / focus-within 暂停与移开恢复剩余倒计时；
 * - 仅存结构化载荷（不缓存译文），语言切换时实时以新语言渲染。
 */
export class ToastStore {
  items = $state<ToastItem[]>([]);

  private nextId = 1;
  private timers = new Map<string, TimerState>();
  private readonly maxVisible: number;

  constructor(maxVisible: number = TOAST_MAX_VISIBLE) {
    this.maxVisible = Math.max(1, maxVisible);
  }

  push(options: PushToastOptions): string {
    const durationMs = Math.max(
      100,
      Math.round(options.durationMs ?? defaultDurationForTone(options.tone)),
    );
    const now = Date.now();
    const dedupeKey =
      options.dedupeKey?.trim() ||
      (options.content.kind === 'raw' ? `raw:${options.content.text}` : undefined);

    if (dedupeKey) {
      const existing = this.items.find((item) => item.dedupeKey === dedupeKey);
      if (existing) {
        this.clearTimer(existing.id);
        const updated: ToastItem = {
          ...existing,
          tone: options.tone,
          content: options.content,
          durationMs,
          createdAt: now,
        };
        this.items = [...this.items.filter((item) => item.id !== existing.id), updated];
        this.startTimer(updated.id, durationMs);
        return updated.id;
      }
    }

    const id = `toast-${this.nextId++}`;
    const entry: ToastItem = {
      id,
      tone: options.tone,
      content: options.content,
      durationMs,
      dedupeKey,
      createdAt: now,
    };

    const nextItems = [...this.items, entry];
    while (nextItems.length > this.maxVisible) {
      const nonErrorIdx = nextItems.findIndex((item) => item.tone !== 'error');
      const evictIdx = Math.max(nonErrorIdx, 0);
      const [evicted] = nextItems.splice(evictIdx, 1);
      if (evicted) {
        this.clearTimer(evicted.id);
        this.timers.delete(evicted.id);
      }
    }
    this.items = nextItems;
    this.startTimer(id, durationMs);
    return id;
  }

  pushNotice(notice: ActionNotice): string {
    const isWarning =
      notice.kind === 'community_preset_failed' ||
      notice.kind === 'linux_usb_auth_cancelled' ||
      notice.kind === 'ota_navigation_locked';
    const isInfo = notice.kind === 'usb_keep_ble_auto_enabled';
    return this.push({
      tone: isWarning ? 'warning' : isInfo ? 'info' : 'success',
      content: { kind: 'notice', notice },
      durationMs: isWarning
        ? TOAST_TIMING_MS.WARNING
        : isInfo
          ? TOAST_TIMING_MS.INFO
          : TOAST_TIMING_MS.SUCCESS,
      dedupeKey: resolveNoticeDedupeKey(notice),
    });
  }

  pushError(error: CommandError): string {
    const reason = typeof error.details?.reason === 'string' ? error.details.reason : '';
    return this.push({
      tone: 'error',
      content: { kind: 'error', error },
      durationMs: TOAST_TIMING_MS.ERROR,
      dedupeKey: `error:${error.code}:${reason}`,
    });
  }

  pushSecretQuote(index: number): string {
    return this.push({
      tone: 'quote',
      content: { kind: 'secret_quote', index },
      durationMs: TOAST_TIMING_MS.QUOTE,
      dedupeKey: 'easter-egg:secret-quote',
    });
  }

  pushOtaExitBlocked(holdRemainingMs: number): string {
    return this.push({
      tone: 'warning',
      content: { kind: 'ota_exit_blocked', holdRemainingMs },
      durationMs: TOAST_TIMING_MS.WARNING,
      dedupeKey: 'ota:exit-blocked',
    });
  }

  pause(id: string): void {
    const timerState = this.timers.get(id);
    if (!timerState || timerState.paused) return;
    if (timerState.handle !== null) {
      clearTimeout(timerState.handle);
      timerState.handle = null;
    }
    if (timerState.startedAt !== null) {
      const elapsed = Math.max(0, Date.now() - timerState.startedAt);
      timerState.remainingMs = Math.max(0, timerState.remainingMs - elapsed);
      timerState.startedAt = null;
    }
    timerState.paused = true;
  }

  resume(id: string): void {
    const timerState = this.timers.get(id);
    if (!timerState?.paused) return;
    if (!this.items.some((item) => item.id === id)) {
      this.timers.delete(id);
      return;
    }
    timerState.paused = false;
    const remaining = Math.max(50, timerState.remainingMs);
    timerState.startedAt = Date.now();
    timerState.handle = setTimeout(() => {
      this.dismiss(id);
    }, remaining);
  }

  dismiss(id: string): void {
    this.clearTimer(id);
    this.timers.delete(id);
    if (this.items.some((item) => item.id === id)) {
      this.items = this.items.filter((item) => item.id !== id);
    }
  }

  dismissByDedupeKey(dedupeKey: string): void {
    const target = this.items.find((item) => item.dedupeKey === dedupeKey);
    if (target) {
      this.dismiss(target.id);
    }
  }

  clear(): void {
    for (const id of [...this.timers.keys()]) {
      this.clearTimer(id);
    }
    this.timers.clear();
    this.items = [];
  }

  destroy(): void {
    this.clear();
  }

  private startTimer(id: string, durationMs: number): void {
    this.clearTimer(id);
    const state: TimerState = {
      remainingMs: durationMs,
      startedAt: Date.now(),
      paused: false,
      handle: setTimeout(() => {
        this.dismiss(id);
      }, durationMs),
    };
    this.timers.set(id, state);
  }

  private clearTimer(id: string): void {
    const existing = this.timers.get(id);
    if (existing?.handle !== null && existing?.handle !== undefined) {
      clearTimeout(existing.handle);
      existing.handle = null;
    }
  }
}

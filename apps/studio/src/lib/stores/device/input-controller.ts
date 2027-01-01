import { INPUT_SOURCE_MAP, V2_FLAG_USB_KEEPALIVE } from '../../constants';
import { normalizeCommandError } from '../../transport';
import type { CommandError, InputSource, StudioSnapshotDto } from '../../types';
import type { DeviceActionHost } from './actions';
import {
  INPUT_SWITCH_INTENT_DEBOUNCE_MS,
  INPUT_SWITCH_QUEUE_REDEBOUNCE_MS,
  isRecoverableInputSwitchReason,
  isSwitchHandoffPendingError,
  PURE_BLE_SWITCH_TAIL_WINDOW_MS,
} from './equality';

export interface InputSwitchControllerOptions {
  host: DeviceActionHost;
  getIsOnline: () => boolean;
  getIsPureBle: () => boolean;
  getLastError: () => CommandError | null;
  setPendingInput: (input: InputSource | null) => void;
  setBusy: (busy: boolean) => void;
}

/**
 * 200 ms 首跳意图合并防抖 + 0 延迟乐观高亮 + single-flight latest-wins（120 ms 尾防抖排空队列）
 * 输入源切换控制器，并在纯蓝牙切源期间对外暴露长尾稳定等待钩子。
 */
export class InputSwitchController {
  private inFlight = false;
  private queued: InputSource | null = null;
  private flushPromise: Promise<void> | null = null;
  private debounceTimer: ReturnType<typeof setTimeout> | null = null;
  private debounceTarget: InputSource | null = null;
  private queueDebounceTimer: ReturnType<typeof setTimeout> | null = null;
  private queueDebounceResolve: ((target: InputSource | null) => void) | null = null;
  private debounceWaiters: Array<() => void> = [];
  private lastPureBleSwitchAt = 0;

  constructor(private readonly opts: InputSwitchControllerOptions) {}

  get inPureBleTailWindow(): boolean {
    return (
      this.opts.getIsPureBle() &&
      Date.now() - this.lastPureBleSwitchAt <= PURE_BLE_SWITCH_TAIL_WINDOW_MS
    );
  }

  private resolveWaiters(): void {
    for (const resolve of this.debounceWaiters.splice(0)) resolve();
  }

  private resetQueueDebounceTimer(): void {
    if (this.queueDebounceTimer) clearTimeout(this.queueDebounceTimer);
    this.queueDebounceTimer = setTimeout(() => {
      this.queueDebounceTimer = null;
      const resolve = this.queueDebounceResolve;
      this.queueDebounceResolve = null;
      resolve?.(this.queued);
    }, INPUT_SWITCH_QUEUE_REDEBOUNCE_MS);
  }

  private waitForQueueRedebounce(): Promise<InputSource | null> {
    if (this.queued === null) return Promise.resolve(null);
    return new Promise<InputSource | null>((resolve) => {
      this.queueDebounceResolve = resolve;
      this.resetQueueDebounceTimer();
    });
  }

  clear(): void {
    this.queued = null;
    this.debounceTarget = null;
    if (this.debounceTimer) {
      clearTimeout(this.debounceTimer);
      this.debounceTimer = null;
    }
    if (this.queueDebounceTimer) {
      clearTimeout(this.queueDebounceTimer);
      this.queueDebounceTimer = null;
    }
    const resolveQueue = this.queueDebounceResolve;
    this.queueDebounceResolve = null;
    resolveQueue?.(null);
    this.resolveWaiters();
    this.opts.setBusy(false);
    this.opts.setPendingInput(null);
  }

  async waitForPureBleSettle(): Promise<void> {
    if (!this.opts.getIsPureBle()) return;
    if (this.debounceTimer !== null) {
      await new Promise<void>((resolve) => {
        this.debounceWaiters.push(resolve);
      });
    }
    if (this.flushPromise) await this.flushPromise;
  }

  request(input: InputSource): Promise<void> {
    const snap: StudioSnapshotDto = this.opts.host.snapshot;
    if (this.inFlight) {
      this.opts.setPendingInput(input);
      this.queued = input;
      if (this.queueDebounceTimer !== null) {
        this.resetQueueDebounceTimer();
      }
      return this.flushPromise ?? Promise.resolve();
    }
    if (input === snap.inputSource) {
      if (this.debounceTimer) {
        clearTimeout(this.debounceTimer);
        this.debounceTimer = null;
      }
      this.debounceTarget = null;
      this.opts.setPendingInput(null);
      this.opts.setBusy(false);
      this.resolveWaiters();
      return Promise.resolve();
    }
    this.opts.setPendingInput(input);
    this.opts.setBusy(true);
    this.debounceTarget = input;
    if (this.debounceTimer) clearTimeout(this.debounceTimer);
    return new Promise<void>((resolve) => {
      this.debounceWaiters.push(resolve);
      this.debounceTimer = setTimeout(() => {
        this.debounceTimer = null;
        const target = this.debounceTarget;
        this.debounceTarget = null;
        const finish = () => this.resolveWaiters();
        if (target === null || target === this.opts.host.snapshot.inputSource) {
          this.opts.setPendingInput(null);
          this.opts.setBusy(false);
          finish();
          return;
        }
        void this.dispatchSingleFlight(target).finally(finish);
      }, INPUT_SWITCH_INTENT_DEBOUNCE_MS);
    });
  }

  private dispatchSingleFlight(initialTarget: InputSource): Promise<void> {
    if (this.inFlight) {
      this.queued = initialTarget;
      return this.flushPromise ?? Promise.resolve();
    }
    if (initialTarget === this.opts.host.snapshot.inputSource) {
      this.opts.setPendingInput(null);
      this.opts.setBusy(false);
      return Promise.resolve();
    }
    this.inFlight = true;
    this.opts.setBusy(true);
    const promise = (async () => {
      let next: InputSource | null = initialTarget;
      try {
        while (next !== null) {
          const current: InputSource = next;
          this.queued = null;
          const snap = this.opts.host.snapshot;
          if (current === snap.inputSource) {
            next = this.queued;
            continue;
          }
          const willAutoEnableUsbKeepBle =
            current === 'Usb' &&
            this.opts.getIsPureBle() &&
            snap.capabilities.supports_ble_gaia_f31 &&
            (snap.bootConfig.v2_flags & V2_FLAG_USB_KEEPALIVE) === 0;
          // command-runner 会抑制 switch_handoff_pending 写入 lastError，这里前置捕获以免漏判可恢复交接态。
          let handoffPending = false;
          const ok = await this.opts.host.runCommand(
            'CMD_INPUT',
            async (t) => {
              try {
                return await t.setInputSource(current);
              } catch (rawErr) {
                if (isSwitchHandoffPendingError(normalizeCommandError(rawErr))) {
                  handoffPending = true;
                }
                throw rawErr;
              }
            },
            () => {
              this.opts.host.logs.push(
                this.opts.host.activeTransportLogLevel,
                'CMD_INPUT',
                `Input -> ${INPUT_SOURCE_MAP[current].shortLabel}`,
              );
              if (this.queued === null) {
                this.opts.host.notify({ kind: 'input_switched', input: current });
              }
              if (willAutoEnableUsbKeepBle) {
                this.opts.host.notify({ kind: 'usb_keep_ble_auto_enabled' });
              }
            },
          );
          if (!ok) {
            const err = this.opts.getLastError();
            const reason = typeof err?.details?.reason === 'string' ? err.details.reason : '';
            const recoverable = handoffPending || isRecoverableInputSwitchReason(reason);
            const fatal =
              !this.opts.getIsOnline() ||
              (!handoffPending &&
                (err?.code === 'DEVICE_NOT_FOUND' ||
                  err?.code === 'DAEMON_UNAVAILABLE' ||
                  (err?.code === 'TRANSPORT_IO' && !recoverable)));
            if (fatal || this.queued === null) {
              this.queued = null;
              break;
            }
          }
          if (this.queued !== null) {
            next = await this.waitForQueueRedebounce();
            continue;
          }
          next = null;
        }
      } finally {
        this.inFlight = false;
        this.flushPromise = null;
        if (this.opts.getIsPureBle()) this.lastPureBleSwitchAt = Date.now();
        if (!this.debounceTimer) {
          this.opts.setBusy(false);
          this.opts.setPendingInput(null);
        }
      }
    })();
    this.flushPromise = promise;
    return promise;
  }
}

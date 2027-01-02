import { FOT_CONSTANTS } from '../constants';
import { LatestRequestGate } from '../utils/latest-request-gate';

export type OtaPrepGateName = 'inspect' | 'build' | 'prepare';

/**
 * 统一管理 OTA 准备阶段的并发竞态门禁（`LatestRequestGate`），确保任一路径完成后作废过期慢请求。
 */
export class OtaGateRegistry {
  readonly inspect = new LatestRequestGate();
  readonly build = new LatestRequestGate();
  readonly preflight = new LatestRequestGate();
  readonly prepare = new LatestRequestGate();
  readonly cacheStatus = new LatestRequestGate();

  invalidatePrep(): void {
    this.inspect.invalidate();
    this.build.invalidate();
    this.preflight.invalidate();
    this.prepare.invalidate();
  }

  invalidateOtherPrep(keep: OtaPrepGateName): void {
    if (keep !== 'inspect') this.inspect.invalidate();
    if (keep !== 'build') this.build.invalidate();
    if (keep !== 'prepare') this.prepare.invalidate();
    this.preflight.invalidate();
  }

  invalidateAll(): void {
    this.invalidatePrep();
    this.cacheStatus.invalidate();
  }
}

export type PostOtaReconnectState = 'idle' | 'waiting_reboot' | 'reconnecting' | 'reconnected';

export interface ParsedOtaLinkKey {
  connected: boolean;
  mode: string;
  inputSource: string;
  firmwareTrack: string;
  preview: boolean;
}

/**
 * 解析由 `buildOtaLinkKey` 生成的设备拓扑指纹；格式无效时返回 `null`。
 */
export function parseOtaLinkKey(linkKey: string | null | undefined): ParsedOtaLinkKey | null {
  if (!linkKey) return null;
  const parts = linkKey.split('|');
  if (parts.length < 5) return null;
  return {
    connected: parts[0] === '1',
    mode: parts[1] ?? '',
    inputSource: parts[2] ?? '',
    firmwareTrack: parts[3] ?? '',
    preview: parts[4] === '1',
  };
}

/**
 * 刚进入 `completed` 终态时判定初始重连阶段：若设备在保连期间已先断连，直接进入 `reconnecting`。
 */
export function resolveInitialPostOtaReconnect(linkKey: string | null | undefined): {
  reconnectState: PostOtaReconnectState;
  pendingLinkReset: boolean;
} {
  const parsed = parseOtaLinkKey(linkKey);
  if (parsed && !parsed.connected) {
    return { reconnectState: 'reconnecting', pendingLinkReset: true };
  }
  return { reconnectState: 'waiting_reboot', pendingLinkReset: false };
}

/**
 * 在 `otaProgress.phase === 'completed'` 展示期间追踪音箱重启断连与上线重连；
 * 仅推进状态并置位延迟复位标记，不破坏完成页上已通过的预检与 5/5 安全清单展示。
 */
export function resolveCompletedLinkTransition(input: {
  prevLinkKey: string | null;
  nextLinkKey: string;
  currentState: PostOtaReconnectState;
  pendingLinkReset: boolean;
}): {
  nextState: PostOtaReconnectState;
  pendingLinkReset: boolean;
} {
  const nextParsed = parseOtaLinkKey(input.nextLinkKey);
  const linkChanged = input.prevLinkKey !== null && input.prevLinkKey !== input.nextLinkKey;

  if (nextParsed && !nextParsed.connected) {
    return { nextState: 'reconnecting', pendingLinkReset: true };
  }

  if (nextParsed?.connected && (input.currentState === 'reconnecting' || linkChanged)) {
    return { nextState: 'reconnected', pendingLinkReset: true };
  }

  return {
    nextState: input.currentState,
    pendingLinkReset: input.pendingLinkReset || linkChanged,
  };
}

/**
 * 不可取消的 >= 5 秒保连倒计时器（终块确认防死机红线）。
 * 本地已启动倒计时时仅允许按更短剩余时间同步，绝不因重复快照重置回 5 秒，也绝不单方面推进为 completed。
 */
export class OtaHoldCountdown {
  private timer: ReturnType<typeof setInterval> | null = null;
  private endsAtMs: number | null = null;

  get targetEndMs(): number | null {
    return this.endsAtMs;
  }

  startOrShrink(
    durationMs: number,
    onUpdate: (remainingMs: number, enforceMinHold: boolean) => void,
  ): void {
    const safeDurationMs = Math.max(0, durationMs);
    const targetEnd = Date.now() + safeDurationMs;
    if (this.endsAtMs !== null && targetEnd >= this.endsAtMs) return;
    this.endsAtMs = targetEnd;
    onUpdate(safeDurationMs, true);

    if (this.timer) return;
    this.timer = setInterval(() => {
      const remaining = Math.max(0, (this.endsAtMs ?? 0) - Date.now());
      if (remaining <= 0) {
        // 保留 endsAtMs 非空，防止后端后续快照二次拉起 5 秒倒计时。
        if (this.timer) {
          clearInterval(this.timer);
          this.timer = null;
        }
        onUpdate(0, false);
        return;
      }
      onUpdate(remaining, false);
    }, FOT_CONSTANTS.HOLD_TICK_INTERVAL_MS);
  }

  stop(): void {
    if (this.timer) {
      clearInterval(this.timer);
      this.timer = null;
    }
    this.endsAtMs = null;
  }
}

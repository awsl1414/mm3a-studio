import type { StudioWindowKind } from '../i18n';
import { redactValue } from './redact';

export const DEV_BRIDGE_ENDPOINT = '/__mm3a_dev/ingest';

export type DevBridgeEventKind = 'ipc' | 'event' | 'console' | 'error';

export interface DevBridgeEvent {
  kind: DevBridgeEventKind;
  timestamp: string;
  data: unknown;
}

export interface DevBridgeClientOptions {
  enabled?: boolean;
  endpoint?: string;
  windowKind?: StudioWindowKind;
  flushIntervalMs?: number;
  maxBatchSize?: number;
  maxQueueSize?: number;
  fetchFn?: typeof fetch;
}

const DEFAULT_FLUSH_INTERVAL_MS = 250;
const DEFAULT_MAX_BATCH_SIZE = 25;
const DEFAULT_MAX_QUEUE_SIZE = 200;

function detectWindowKind(): StudioWindowKind {
  if (typeof window !== 'undefined') {
    if (window.location?.pathname?.endsWith('tray.html')) {
      return 'popover';
    }
    if (window.location?.pathname?.endsWith('mascot.html')) {
      return 'mascot';
    }
  }
  return 'main';
}

/**
 * 仅在真实浏览器 HTTP/HTTPS dev 会话下默认启用 bridge 上报；
 * Vitest / happy-dom / 非浏览器环境下自动静默关闭，避免产生无意义网络错误。
 */
export function isBrowserDevBridgeEligible(): boolean {
  if (typeof window === 'undefined' || typeof fetch !== 'function') {
    return false;
  }
  if (import.meta.env.MODE === 'test' || import.meta.env.VITEST) {
    return false;
  }
  if (typeof navigator !== 'undefined' && /HappyDOM|jsdom/i.test(navigator.userAgent)) {
    return false;
  }
  const protocol = window.location?.protocol;
  return protocol === 'http:' || protocol === 'https:';
}

/**
 * 开发态静默批量遥测上报客户端，严格对齐 `/__mm3a_dev/ingest` 协议
 * (`{ windowKind, events: [{ kind, timestamp, data }], state? }`)。
 * 目标端点不可达或返回非 2xx 时立即显式标记 `bridgeDisabled = true` 降级停止，
 * 绝不向控制台输出报错或阻塞 UI。
 */
export class DevBridgeClient {
  private readonly endpoint: string;
  private readonly flushIntervalMs: number;
  private readonly maxBatchSize: number;
  private readonly maxQueueSize: number;
  private readonly fetchFn: typeof fetch | null;
  private windowKind: StudioWindowKind;
  private bridgeDisabled: boolean;
  private queue: DevBridgeEvent[] = [];
  private pendingState: Record<string, unknown> | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private flushing = false;

  constructor(options?: DevBridgeClientOptions) {
    this.endpoint = options?.endpoint ?? DEV_BRIDGE_ENDPOINT;
    this.windowKind = options?.windowKind ?? detectWindowKind();
    this.flushIntervalMs = Math.max(10, options?.flushIntervalMs ?? DEFAULT_FLUSH_INTERVAL_MS);
    this.maxBatchSize = Math.max(1, options?.maxBatchSize ?? DEFAULT_MAX_BATCH_SIZE);
    this.maxQueueSize = Math.max(
      this.maxBatchSize,
      options?.maxQueueSize ?? DEFAULT_MAX_QUEUE_SIZE,
    );
    this.fetchFn =
      options?.fetchFn ?? (typeof fetch === 'function' ? fetch.bind(globalThis) : null);

    const eligible =
      options?.enabled !== undefined ? options.enabled : isBrowserDevBridgeEligible();
    this.bridgeDisabled = !eligible || this.fetchFn === null;
  }

  setWindowKind(windowKind: StudioWindowKind): void {
    this.windowKind = windowKind;
  }

  getWindowKind(): StudioWindowKind {
    return this.windowKind;
  }

  isDisabled(): boolean {
    return this.bridgeDisabled;
  }

  enqueue(event: DevBridgeEvent): void {
    if (this.bridgeDisabled) return;

    const sanitized: DevBridgeEvent = {
      kind: event.kind,
      timestamp: event.timestamp,
      data: redactValue(event.data),
    };

    if (this.queue.length >= this.maxQueueSize) {
      this.queue.shift();
    }
    this.queue.push(sanitized);

    if (this.queue.length >= this.maxBatchSize) {
      void this.flush();
      return;
    }

    this.scheduleFlush();
  }

  reportState(state: Record<string, unknown>): void {
    if (this.bridgeDisabled) return;
    this.pendingState = redactValue(state) as Record<string, unknown>;
    this.scheduleFlush();
  }

  private scheduleFlush(): void {
    if (this.timer !== null || this.bridgeDisabled) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.flush();
    }, this.flushIntervalMs);
  }

  async flush(): Promise<void> {
    if (
      this.bridgeDisabled ||
      this.flushing ||
      (this.queue.length === 0 && this.pendingState === null) ||
      !this.fetchFn
    ) {
      return;
    }
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }

    const batch = this.queue.splice(0, this.maxBatchSize);
    const stateSnapshot = this.pendingState;
    this.pendingState = null;

    const body: Record<string, unknown> = {
      windowKind: this.windowKind,
    };
    if (batch.length > 0) {
      body.events = batch;
    }
    if (stateSnapshot !== null) {
      body.state = stateSnapshot;
    }

    this.flushing = true;
    try {
      const response = await this.fetchFn(this.endpoint, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(body),
        keepalive: true,
      });
      if (!response.ok) {
        this.disableSilently();
      }
    } catch {
      this.disableSilently();
    } finally {
      this.flushing = false;
    }

    if (!this.bridgeDisabled && (this.queue.length > 0 || this.pendingState !== null)) {
      this.scheduleFlush();
    }
  }

  private disableSilently(): void {
    this.bridgeDisabled = true;
    this.queue = [];
    this.pendingState = null;
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
  }

  dispose(): void {
    this.disableSilently();
  }
}

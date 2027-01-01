import { normalizeCommandError, type StudioTransport } from '../../transport';
import type { CommandError, VisualPreferencesDto } from '../../types';
import type { LogsStore } from '../logs.svelte';

export interface ThemePrefsWriterCallbacks {
  getTransport: () => StudioTransport | null;
  logs: LogsStore;
  onSynced: (prefs: VisualPreferencesDto) => void;
  onRollback: (prefs: VisualPreferencesDto) => void;
  onClearError: () => void;
  onError: (err: CommandError) => void;
}

/**
 * 串行追踪视觉偏好写入请求，并在存在在途写入时暂存外部广播，
 * 避免跨窗口回响覆盖用户的乐观更新或误吞较新的远端偏好。
 */
export class ThemePrefsWriter {
  private writeSeq = 0;
  private writesInFlight = 0;
  private deferredBroadcast: VisualPreferencesDto | null = null;
  private readonly inFlightPayloadSigs = new Set<string>();

  constructor(private readonly cb: ThemePrefsWriterCallbacks) {}

  handleIncomingBroadcast(prefs: VisualPreferencesDto, sig: string): boolean {
    if (this.writesInFlight > 0) {
      if (!this.inFlightPayloadSigs.has(sig)) this.deferredBroadcast = prefs;
      return false;
    }
    return true;
  }

  reset(): void {
    this.deferredBroadcast = null;
    this.inFlightPayloadSigs.clear();
  }

  async run(
    tag: string,
    payloadSig: string,
    rollbackFallback: VisualPreferencesDto | null,
    getAuthoritative: () => VisualPreferencesDto | null,
    invokeWrite: (transport: StudioTransport) => Promise<VisualPreferencesDto>,
  ): Promise<void> {
    const transport = this.cb.getTransport();
    if (!transport) return;
    const seq = ++this.writeSeq;
    this.inFlightPayloadSigs.add(payloadSig);
    this.writesInFlight += 1;
    try {
      const synced = await invokeWrite(transport);
      if (seq === this.writeSeq) {
        this.cb.onClearError();
        this.cb.onSynced(synced);
      }
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.cb.logs.push('WARN', tag, normalized.message);
      if (seq === this.writeSeq) {
        this.cb.onError(normalized);
        const target = this.deferredBroadcast ?? getAuthoritative() ?? rollbackFallback;
        this.deferredBroadcast = null;
        if (target) this.cb.onRollback(target);
      }
    } finally {
      this.writesInFlight = Math.max(0, this.writesInFlight - 1);
      if (this.writesInFlight === 0) {
        this.inFlightPayloadSigs.clear();
        const deferred = this.deferredBroadcast;
        if (deferred) {
          this.deferredBroadcast = null;
          this.cb.onSynced(deferred);
        }
      }
    }
  }
}

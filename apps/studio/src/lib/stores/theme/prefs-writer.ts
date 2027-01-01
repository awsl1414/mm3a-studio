import { normalizeCommandError, type StudioTransport } from '../../transport';
import type { CommandError, VisualPreferencesDto } from '../../types';
import type { LogsStore } from '../logs.svelte';

export function getPreferencesRevision(prefs: VisualPreferencesDto | null | undefined): number {
  const rev = prefs?.preferencesRevision;
  return typeof rev === 'number' && Number.isFinite(rev) && rev > 0 ? rev : 0;
}

export interface ThemePrefsWriterCallbacks {
  getTransport: () => StudioTransport | null;
  logs: LogsStore;
  onSynced: (prefs: VisualPreferencesDto, source: 'local' | 'live') => void;
  onRollback: (prefs: VisualPreferencesDto) => void;
  onClearError: () => void;
  onError: (err: CommandError) => void;
}

/**
 * 串行追踪视觉偏好写入请求，并在存在在途写入时暂存外部广播；
 * 仅当暂存广播的 `preferencesRevision` 严格高于刚提交的权威结果时才回放，
 * 彻底消除“旧广播覆写刚提交新值”的双窗分歧。
 */
export class ThemePrefsWriter {
  private writeSeq = 0;
  private writesInFlight = 0;
  private deferredBroadcast: VisualPreferencesDto | null = null;
  private lastResolvedSynced: VisualPreferencesDto | null = null;
  private lastWriteSucceeded = false;
  private readonly inFlightPayloadSigs = new Set<string>();

  constructor(private readonly cb: ThemePrefsWriterCallbacks) {}

  handleIncomingBroadcast(prefs: VisualPreferencesDto, sig: string): boolean {
    if (this.writesInFlight > 0) {
      if (!this.inFlightPayloadSigs.has(sig)) {
        const incomingRev = getPreferencesRevision(prefs);
        const currentDeferredRev = getPreferencesRevision(this.deferredBroadcast);
        if (!this.deferredBroadcast || incomingRev >= currentDeferredRev) {
          this.deferredBroadcast = prefs;
        }
      }
      return false;
    }
    return true;
  }

  reset(): void {
    this.deferredBroadcast = null;
    this.lastResolvedSynced = null;
    this.lastWriteSucceeded = false;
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
        this.lastWriteSucceeded = true;
        this.lastResolvedSynced = synced;
        this.cb.onClearError();
        this.cb.onSynced(synced, 'local');
      }
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.cb.logs.push('WARN', tag, normalized.message);
      if (seq === this.writeSeq) {
        this.lastWriteSucceeded = false;
        this.cb.onError(normalized);
        const authoritative = getAuthoritative();
        const deferred = this.deferredBroadcast;
        const target =
          deferred && getPreferencesRevision(deferred) >= getPreferencesRevision(authoritative)
            ? deferred
            : (authoritative ?? deferred ?? rollbackFallback);
        this.deferredBroadcast = null;
        if (target) this.cb.onRollback(target);
      }
    } finally {
      this.writesInFlight = Math.max(0, this.writesInFlight - 1);
      if (this.writesInFlight === 0) {
        this.inFlightPayloadSigs.clear();
        const deferred = this.deferredBroadcast;
        const synced = this.lastResolvedSynced;
        const succeeded = this.lastWriteSucceeded;
        this.deferredBroadcast = null;
        this.lastResolvedSynced = null;
        this.lastWriteSucceeded = false;
        if (deferred) {
          const deferredRev = getPreferencesRevision(deferred);
          const syncedRev = getPreferencesRevision(synced);
          const isStrictlyNewer = deferredRev > 0 && deferredRev > syncedRev;
          if (isStrictlyNewer || (!succeeded && deferredRev >= syncedRev)) {
            this.cb.onSynced(deferred, 'live');
          }
        }
      }
    }
  }
}

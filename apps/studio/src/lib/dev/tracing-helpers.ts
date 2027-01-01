export interface TraceEntry {
  seq: number;
  kind: 'ipc' | 'event';
  timestamp: string;
  method: string;
  args: unknown;
  durationMs: number;
  ok: boolean;
  errorCode?: string;
  errorReason?: string;
  snapshotRevisionBefore?: number;
  snapshotRevisionAfter?: number;
}

export interface TraceQueryOptions {
  limit?: number;
  kind?: 'ipc' | 'event';
  method?: string;
  onlyErrors?: boolean;
}

export function extractSnapshotRevision(value: unknown): number | undefined {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return undefined;
  }
  const candidate = value as Record<string, unknown>;
  if (
    typeof candidate.revision === 'number' &&
    typeof candidate.connected === 'boolean' &&
    typeof candidate.firmwareTrack === 'string'
  ) {
    return candidate.revision;
  }
  return undefined;
}

export function nowMs(): number {
  return typeof performance !== 'undefined' && typeof performance.now === 'function'
    ? performance.now()
    : Date.now();
}

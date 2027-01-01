import { normalizeCommandError, type StudioTransport } from '../../transport';
import type { CommandError } from '../../types';
import type { LogsStore } from '../logs.svelte';

export function persistConsoleKvEntry<T>(params: {
  transport: StudioTransport | null;
  logs: LogsStore;
  key: string;
  value: T;
  label: string;
  rollback: () => void;
  onError: (err: CommandError) => void;
}): void {
  void params.transport?.storageSetKvEntry?.(params.key, 'console', params.value).catch((err) => {
    params.rollback();
    const normalized = normalizeCommandError(err);
    params.onError(normalized);
    params.logs.push('WARN', 'STORAGE', `persist ${params.label} failed: ${normalized.message}`);
  });
}

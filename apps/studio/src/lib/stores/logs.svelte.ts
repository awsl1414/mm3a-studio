import type { DebugLogEntry } from '../types';

export const MAX_DEBUG_LOG_ENTRIES = 80;

export class LogsStore {
  entries = $state.raw<DebugLogEntry[]>([]);
  private seq = 1;

  push(level: DebugLogEntry['level'], source: string, message: string): void {
    const now = new Date();
    const pad = (n: number, len = 2) => String(n).padStart(len, '0');
    const timestamp = `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}.${pad(now.getMilliseconds(), 3)}`;
    const nextEntry: DebugLogEntry = {
      id: this.seq++,
      timestamp,
      level,
      source,
      message,
    };
    this.entries = [nextEntry, ...this.entries].slice(0, MAX_DEBUG_LOG_ENTRIES);
  }

  seed(initial: readonly DebugLogEntry[]): void {
    if (this.entries.length > 0) return;
    this.entries = initial.map((entry) => ({ ...entry }));
    this.seq = initial.reduce((max, item) => Math.max(max, item.id), 0) + 1;
  }

  clear(): void {
    this.entries = [];
  }
}

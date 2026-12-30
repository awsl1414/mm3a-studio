import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  ActionNotice,
  CommandError,
  DebugRamSnapshotDto,
  I2cRegisterSnapshot,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';
import type { LogsStore } from './logs.svelte';

export interface DebugStoreOptions {
  logs: LogsStore;
  onError?: (err: CommandError) => void;
  onSuccessClearError?: () => void;
  onNotice?: (notice: ActionNotice) => void;
}

/**
 * 免拆机 I2C 寄存器读写与 RAM 快照诊断专责领域 Store（仅 v2-debug 轨道有效）。
 */
export class DebugStore {
  ramSnapshot = $state<DebugRamSnapshotDto | null>(null);
  registers = $state<I2cRegisterSnapshot[]>([]);
  loadingRamSnapshot = $state(false);

  private transport: StudioTransport | null = null;
  private readonly logs: LogsStore;
  private readonly onError?: (err: CommandError) => void;
  private readonly onSuccessClearError?: () => void;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly ramSnapshotGate = new LatestRequestGate();

  constructor(options: DebugStoreOptions) {
    this.logs = options.logs;
    this.onError = options.onError;
    this.onSuccessClearError = options.onSuccessClearError;
    this.onNotice = options.onNotice;
  }

  attachTransport(transport: StudioTransport | null): void {
    this.transport = transport;
  }

  destroy(): void {
    this.ramSnapshotGate.invalidate();
    this.loadingRamSnapshot = false;
    this.transport = null;
  }

  private async runQuery<T>(
    logSource: string,
    action: (transport: StudioTransport) => Promise<T>,
    isCurrent?: () => boolean,
  ): Promise<T | null> {
    if (!this.transport) {
      if (!isCurrent || isCurrent()) {
        this.onError?.({
          code: 'DEVICE_NOT_FOUND',
          message: 'Transport is not initialized yet',
          recoverable: true,
          details: { reason: 'no_transport' },
        });
      }
      return null;
    }
    try {
      const result = await action(this.transport);
      if (!isCurrent || isCurrent()) {
        this.onSuccessClearError?.();
      }
      return result;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      if (!isCurrent || isCurrent()) {
        this.onError?.(normalized);
      }
      this.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  async readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot | null> {
    const result = await this.runQuery('ACM_I2C', (t) =>
      t.readAcmI2cRegister(busAddress, page, reg),
    );
    if (result) {
      this.upsertRegister(result);
      this.logs.push(
        'I2C',
        `ACM8625S@${busAddress}`,
        `READ page=0x${page.toString(16).toUpperCase().padStart(2, '0')} ${result.regHex} -> ${result.valueHex}`,
      );
      this.onNotice?.({ kind: 'i2c_register_read', busAddress, regHex: result.regHex });
    }
    return result;
  }

  async writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot | null> {
    const result = await this.runQuery('ACM_I2C', (t) =>
      t.writeAcmI2cRegister(busAddress, page, reg, value),
    );
    if (result) {
      this.upsertRegister(result);
      this.logs.push(
        'I2C',
        `ACM8625S@${busAddress}`,
        `WRITE page=0x${page.toString(16).toUpperCase().padStart(2, '0')} ${result.regHex}=${result.valueHex}`,
      );
      this.onNotice?.({ kind: 'i2c_register_written', busAddress, regHex: result.regHex });
    }
    return result;
  }

  async readRamSnapshot(): Promise<DebugRamSnapshotDto | null> {
    const ticket = this.ramSnapshotGate.next();
    this.loadingRamSnapshot = true;
    try {
      const snapshot = await this.runQuery(
        'DEBUG_RAM',
        (t) => t.readDebugRamSnapshot(),
        () => this.ramSnapshotGate.isLatest(ticket),
      );
      if (snapshot && this.ramSnapshotGate.isLatest(ticket)) {
        this.ramSnapshot = snapshot;
        this.registers = snapshot.registers.map((item) => ({ ...item }));
        this.logs.push(
          'INFO',
          'DEBUG_RAM',
          `Captured RAM snapshot flags=${snapshot.v2FlagsHex} crc8=${snapshot.v2CfgCrc8Hex}`,
        );
        this.onNotice?.({ kind: 'debug_ram_snapshot_captured' });
      }
      return snapshot;
    } finally {
      if (this.ramSnapshotGate.isLatest(ticket)) {
        this.loadingRamSnapshot = false;
      }
      this.ramSnapshotGate.settle(ticket);
    }
  }

  private upsertRegister(entry: I2cRegisterSnapshot): void {
    const idx = this.registers.findIndex(
      (item) => item.busAddress === entry.busAddress && item.regHex === entry.regHex,
    );
    if (idx >= 0) {
      this.registers = this.registers.map((item, i) => (i === idx ? entry : item));
    } else {
      this.registers = [entry, ...this.registers];
    }
  }
}

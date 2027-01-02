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
  isOtaLocked?: () => boolean;
  canWriteI2c?: () => boolean;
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
  debugAgentArmed = $state(false);
  armingBusy = $state(false);

  private transport: StudioTransport | null = null;
  private readonly logs: LogsStore;
  private readonly isOtaLocked?: () => boolean;
  private readonly canWriteI2c?: () => boolean;
  private readonly onError?: (err: CommandError) => void;
  private readonly onSuccessClearError?: () => void;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly ramSnapshotGate = new LatestRequestGate();
  private readonly armedGate = new LatestRequestGate();

  constructor(options: DebugStoreOptions) {
    this.logs = options.logs;
    this.isOtaLocked = options.isOtaLocked;
    this.canWriteI2c = options.canWriteI2c;
    this.onError = options.onError;
    this.onSuccessClearError = options.onSuccessClearError;
    this.onNotice = options.onNotice;
  }

  attachTransport(transport: StudioTransport | null): void {
    this.transport = transport;
  }

  destroy(): void {
    this.ramSnapshotGate.invalidate();
    this.armedGate.invalidate();
    this.loadingRamSnapshot = false;
    this.armingBusy = false;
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
      const pageHex = result.pageHex ?? `0x${page.toString(16).toUpperCase().padStart(2, '0')}`;
      const normalizedEntry: I2cRegisterSnapshot = { ...result, pageHex };
      this.upsertRegister(normalizedEntry);
      this.logs.push(
        'I2C',
        `ACM8625S@${busAddress}`,
        `READ page=${pageHex} ${normalizedEntry.regHex} -> ${normalizedEntry.valueHex}`,
      );
      this.onNotice?.({ kind: 'i2c_register_read', busAddress, regHex: normalizedEntry.regHex });
      return normalizedEntry;
    }
    return result;
  }

  async writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot | null> {
    if (this.isOtaLocked?.()) {
      const err: CommandError = {
        code: 'OTA_IN_PROGRESS_BLOCKED',
        message: 'OTA firmware update is in progress; ACM8625S I2C write is blocked',
        recoverable: true,
        details: { reason: 'ota_in_progress_blocked', scope: 'debug' },
      };
      this.onError?.(err);
      this.logs.push('WARN', 'ACM_I2C', `${err.code}: ${err.message}`);
      return null;
    }
    if (this.canWriteI2c && !this.canWriteI2c()) {
      const err: CommandError = {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'USB debug capability is unavailable; ACM8625S I2C write is blocked',
        recoverable: true,
        details: { reason: 'acm_i2c_debug_guard', scope: 'debug' },
      };
      this.onError?.(err);
      this.logs.push('WARN', 'ACM_I2C', `${err.code}: ${err.message}`);
      return null;
    }
    const result = await this.runQuery('ACM_I2C', (t) =>
      t.writeAcmI2cRegister(busAddress, page, reg, value),
    );
    if (result) {
      const pageHex = result.pageHex ?? `0x${page.toString(16).toUpperCase().padStart(2, '0')}`;
      const normalizedEntry: I2cRegisterSnapshot = { ...result, pageHex };
      this.upsertRegister(normalizedEntry);
      this.logs.push(
        'I2C',
        `ACM8625S@${busAddress}`,
        `WRITE page=${pageHex} ${normalizedEntry.regHex}=${normalizedEntry.valueHex}`,
      );
      this.onNotice?.({ kind: 'i2c_register_written', busAddress, regHex: normalizedEntry.regHex });
      return normalizedEntry;
    }
    return result;
  }

  async refreshDebugAgentArmed(): Promise<boolean | null> {
    const ticket = this.armedGate.next();
    try {
      const armed = await this.runQuery(
        'DEBUG_AGENT',
        async (t) => (t.getDebugAgentArmed ? t.getDebugAgentArmed() : false),
        () => this.armedGate.isLatest(ticket),
      );
      if (armed !== null && this.armedGate.isLatest(ticket)) {
        this.debugAgentArmed = armed;
      }
      return armed;
    } finally {
      this.armedGate.settle(ticket);
    }
  }

  async setDebugAgentArmed(armed: boolean): Promise<boolean | null> {
    this.armingBusy = true;
    try {
      const next = await this.runQuery('DEBUG_AGENT', async (t) => {
        if (!t.setDebugAgentArmed) {
          throw {
            code: 'UNSUPPORTED_CAPABILITY',
            message: 'Debug agent arming is unavailable on this transport',
            recoverable: true,
            details: { reason: 'unsupported_capability', feature: 'acm_i2c_debug' },
          } satisfies CommandError;
        }
        return t.setDebugAgentArmed(armed);
      });
      if (next !== null) {
        this.debugAgentArmed = next;
        this.logs.push('INFO', 'DEBUG_AGENT', `Debug agent ${next ? 'ARMED' : 'DISARMED'}`);
        this.onNotice?.({ kind: 'debug_agent_armed_changed', armed: next });
      }
      return next;
    } finally {
      this.armingBusy = false;
    }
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
        if (typeof snapshot.debugAgentArmed === 'boolean') {
          this.debugAgentArmed = snapshot.debugAgentArmed;
        }
        this.registers = snapshot.registers.map((item) => ({
          ...item,
          pageHex: item.pageHex ?? '0x00',
        }));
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
    const entryPage = entry.pageHex ?? '0x00';
    const normalized: I2cRegisterSnapshot = { ...entry, pageHex: entryPage };
    const idx = this.registers.findIndex(
      (item) =>
        item.busAddress === normalized.busAddress &&
        (item.pageHex ?? '0x00') === entryPage &&
        item.regHex === normalized.regHex,
    );
    if (idx >= 0) {
      this.registers = this.registers.map((item, i) => (i === idx ? normalized : item));
    } else {
      this.registers = [normalized, ...this.registers];
    }
  }
}

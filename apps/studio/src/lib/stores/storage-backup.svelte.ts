import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  CommandError,
  MaintenanceReportDto,
  StorageImportMode,
  StorageImportReportDto,
} from '../types';
import { downloadBackupJson } from '../utils/file-download';
import { LatestRequestGate } from '../utils/latest-request-gate';

export type StorageBackupFeedback =
  | { kind: 'export_success'; fileName: string }
  | { kind: 'import_success'; report: StorageImportReportDto }
  | { kind: 'maintenance_cleaned'; bytesFreed: number }
  | { kind: 'empty_input' }
  | null;

/**
 * 分级存储备份（整库脱敏 JSON 导入导出）与健康维护报告专责领域 Store。
 * 仅存储结构化反馈事件与 `CommandError`，展示文案由组件按当前语言实时格式化。
 */
export class StorageBackupStore {
  maintenanceReport = $state.raw<MaintenanceReportDto | null>(null);
  busyExport = $state(false);
  busyImport = $state(false);
  busyMaintenance = $state(false);
  feedback = $state<StorageBackupFeedback>(null);
  lastError = $state<CommandError | null>(null);

  private transport: StudioTransport | null = null;
  private readonly reportGate = new LatestRequestGate();
  private watchGeneration = 0;

  attachTransport(transport: StudioTransport | null): void {
    this.transport = transport;
  }

  clearFeedback(): void {
    this.feedback = null;
    this.lastError = null;
  }

  clearError(): void {
    this.lastError = null;
  }

  async refreshMaintenanceReport(): Promise<MaintenanceReportDto | null> {
    const transport = this.transport;
    if (!transport?.storageGetMaintenanceReport) return null;
    const ticket = this.reportGate.next();
    try {
      const report = await transport.storageGetMaintenanceReport();
      if (this.reportGate.isLatest(ticket)) {
        this.maintenanceReport = report;
      }
      return report;
    } catch (err) {
      if (this.reportGate.isLatest(ticket)) {
        this.lastError = normalizeCommandError(err);
      }
      return null;
    } finally {
      this.reportGate.settle(ticket);
    }
  }

  /**
   * 为数据备份卡片绑定生命周期订阅：挂载首帧后拉取维护报告，并在存储变更事件到来时刷新。
   */
  watchMaintenanceReport(): () => void {
    const gen = ++this.watchGeneration;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    let rafId: number | null = null;

    const startSync = () => {
      if (disposed || gen !== this.watchGeneration) return;
      void this.refreshMaintenanceReport();
      const transport = this.transport;
      if (transport?.subscribeStorageChanged) {
        void transport
          .subscribeStorageChanged(() => {
            if (!disposed && gen === this.watchGeneration) {
              void this.refreshMaintenanceReport();
            }
          })
          .then((cleanup) => {
            if (disposed || gen !== this.watchGeneration) {
              cleanup();
            } else {
              unlisten = cleanup;
            }
          })
          .catch((err) => {
            if (!disposed && gen === this.watchGeneration) {
              this.lastError = normalizeCommandError(err);
            }
          });
      }
    };

    if (typeof requestAnimationFrame === 'function') {
      rafId = requestAnimationFrame(() => {
        rafId = null;
        startSync();
      });
    } else {
      startSync();
    }

    return () => {
      disposed = true;
      if (rafId !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(rafId);
      }
      unlisten?.();
    };
  }

  async exportBundle(): Promise<string | null> {
    const transport = this.transport;
    if (!transport?.storageExportBundleJson || this.busyExport) return null;
    this.busyExport = true;
    this.feedback = null;
    this.lastError = null;
    try {
      const jsonText = await transport.storageExportBundleJson();
      const dateStamp = new Date().toISOString().slice(0, 10);
      const suggestedName = `mm3a-studio-backup-${dateStamp}.json`;
      if (transport.exportTextFile) {
        const savedPath = await transport.exportTextFile(suggestedName, jsonText);
        if (savedPath === null) {
          return null;
        }
        this.feedback = { kind: 'export_success', fileName: savedPath };
        return savedPath;
      }
      if (transport.isPreview) {
        const fileName = downloadBackupJson(jsonText);
        this.feedback = { kind: 'export_success', fileName };
        return fileName;
      }
      this.lastError = normalizeCommandError({
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'Host export command is unavailable on this transport',
        recoverable: true,
        details: { reason: 'export_unavailable' },
      });
      return null;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return null;
    } finally {
      this.busyExport = false;
    }
  }

  async importBundle(
    rawJson: string,
    mode: StorageImportMode,
  ): Promise<StorageImportReportDto | null> {
    const trimmed = rawJson.trim();
    if (!trimmed) {
      this.lastError = null;
      this.feedback = { kind: 'empty_input' };
      return null;
    }
    const transport = this.transport;
    if (!transport?.storageImportBundleJson || this.busyImport) return null;
    this.busyImport = true;
    this.feedback = null;
    this.lastError = null;
    try {
      const report = await transport.storageImportBundleJson(trimmed, mode);
      this.feedback = { kind: 'import_success', report };
      await this.refreshMaintenanceReport();
      return report;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return null;
    } finally {
      this.busyImport = false;
    }
  }

  async runMaintenance(aggressiveCacheCleanup = true): Promise<MaintenanceReportDto | null> {
    const transport = this.transport;
    if (!transport?.storageRunMaintenanceNow || this.busyMaintenance) return null;
    this.busyMaintenance = true;
    this.feedback = null;
    this.lastError = null;
    try {
      const report = await transport.storageRunMaintenanceNow(aggressiveCacheCleanup);
      this.reportGate.invalidate();
      this.maintenanceReport = report;
      this.feedback = { kind: 'maintenance_cleaned', bytesFreed: report.bytesFreed };
      return report;
    } catch (err) {
      this.lastError = normalizeCommandError(err);
      return null;
    } finally {
      this.busyMaintenance = false;
    }
  }

  destroy(): void {
    this.watchGeneration += 1;
    this.reportGate.invalidate();
    this.busyExport = false;
    this.busyImport = false;
    this.busyMaintenance = false;
    this.transport = null;
  }
}

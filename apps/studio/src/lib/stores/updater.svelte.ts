import { type AppUpdaterApi, type AppUpdateUnlistenFn, getAppUpdaterApi } from '../api/updater';
import { APP_UPDATE_CONSTANTS, createDefaultAppUpdatePreferences } from '../constants';
import { normalizeCommandError } from '../transport';
import type {
  AppUpdateCheckResultDto,
  AppUpdateInstallSource,
  AppUpdatePreferencesDto,
  AppUpdateProgressEventDto,
  AppUpdateProgressStage,
  CommandError,
} from '../types';

export type PackageManagerInstallSource = Exclude<AppUpdateInstallSource, 'direct' | 'mobile'>;

export function isPackageManagerInstallSource(
  source: AppUpdateInstallSource | null | undefined,
): source is PackageManagerInstallSource {
  return source === 'homebrew_cask' || source === 'pacman' || source === 'deb' || source === 'rpm';
}

import { LatestRequestGate } from '../utils/latest-request-gate';

export type AppUpdateStatus =
  'idle' | 'checking' | 'up_to_date' | 'available' | 'downloading' | 'ready_to_restart' | 'error';

export interface AppUpdaterStoreDeps {
  api?: AppUpdaterApi;
  isOtaInProgress: () => boolean;
  onPreferencesSynced?: (prefs: AppUpdatePreferencesDto) => void;
  onLog?: (level: 'INFO' | 'WARN', scope: string, message: string) => void;
}

function createOtaBlockedError(action: string): CommandError {
  return {
    code: 'OTA_IN_PROGRESS_BLOCKED',
    message: `Speaker wireless firmware update is in progress; ${action} is blocked`,
    recoverable: true,
    details: {
      reason: 'ota_in_progress_blocked',
      action,
      adr: 'ADR-005',
    },
  };
}

function normalizeVersionToken(version: string | null | undefined): string | null {
  const cleaned = version?.trim().replace(/^[vV]/, '') ?? '';
  return cleaned.length > 0 ? cleaned : null;
}

export class AppUpdaterStore {
  status = $state<AppUpdateStatus>('idle');
  currentVersion = $state<string>(APP_UPDATE_CONSTANTS.CURRENT_VERSION);
  checkResult = $state<AppUpdateCheckResultDto | null>(null);
  preferences = $state<AppUpdatePreferencesDto>(createDefaultAppUpdatePreferences());
  downloadedBytes = $state<number>(0);
  totalBytes = $state<number | null>(null);
  progressPercent = $state<number | null>(null);
  progressStage = $state<AppUpdateProgressStage | null>(null);
  installedVersion = $state<string | null>(null);
  lastError = $state<CommandError | null>(null);
  lastCheckedAtMs = $state<number | null>(null);
  updatingPreferences = $state<boolean>(false);

  private readonly apiProvider: () => AppUpdaterApi;
  private readonly isOtaInProgressFn: () => boolean;
  private readonly onPreferencesSynced?: (prefs: AppUpdatePreferencesDto) => void;
  private readonly onLog?: (level: 'INFO' | 'WARN', scope: string, message: string) => void;
  private readonly checkGate = new LatestRequestGate();
  private readonly prefsGate = new LatestRequestGate();
  private lastCommittedPrefs: AppUpdatePreferencesDto | null = null;
  private attachGeneration = 0;
  private unlistenProgress: AppUpdateUnlistenFn | null = null;
  private startupTimer: ReturnType<typeof setTimeout> | null = null;
  private checkInFlight = false;
  private installInFlight = false;
  private mounted = false;

  constructor(deps: AppUpdaterStoreDeps) {
    this.apiProvider = () => deps.api ?? getAppUpdaterApi();
    this.isOtaInProgressFn = deps.isOtaInProgress;
    this.onPreferencesSynced = deps.onPreferencesSynced;
    this.onLog = deps.onLog;
  }

  get isOtaBlocked(): boolean {
    return this.isOtaInProgressFn();
  }

  get isBusy(): boolean {
    return this.status === 'checking' || this.status === 'downloading';
  }

  get isSkippedVersion(): boolean {
    const latest = normalizeVersionToken(this.checkResult?.latestVersion);
    const skipped = normalizeVersionToken(this.preferences.skippedVersion);
    return Boolean(this.checkResult?.updateAvailable && latest && skipped && latest === skipped);
  }

  get hasVisibleUpdate(): boolean {
    return Boolean(
      this.checkResult?.updateAvailable &&
        !this.isSkippedVersion &&
        (this.status === 'available' || this.status === 'ready_to_restart'),
    );
  }

  get isPreviewRuntime(): boolean {
    return this.apiProvider().isPreview;
  }

  get installSource(): AppUpdateInstallSource | null {
    return this.checkResult?.installSource ?? null;
  }

  get isManagedByPackageManager(): boolean {
    return isPackageManagerInstallSource(this.checkResult?.installSource);
  }

  get packageManagerCommand(): string | null {
    const cmd = this.checkResult?.packageManagerCommand?.trim();
    return cmd && cmd.length > 0 ? cmd : null;
  }

  applyPreferencesFromHost(prefs: AppUpdatePreferencesDto | undefined): void {
    if (!prefs) return;
    const normalized: AppUpdatePreferencesDto = {
      autoCheckOnStartup: Boolean(prefs.autoCheckOnStartup),
      includePrereleases: Boolean(prefs.includePrereleases),
      skippedVersion: normalizeVersionToken(prefs.skippedVersion),
    };
    this.preferences = normalized;
    this.lastCommittedPrefs = { ...normalized };
  }

  async attach(options?: { scheduleStartup?: boolean; startupDelayMs?: number }): Promise<void> {
    this.mounted = true;
    const gen = ++this.attachGeneration;
    const api = this.apiProvider();
    if (!this.unlistenProgress) {
      try {
        const unlisten = await api.listenProgress((event) => {
          this.handleProgressEvent(event);
        });
        if (!this.mounted || gen !== this.attachGeneration) {
          unlisten();
          return;
        }
        this.unlistenProgress = unlisten;
      } catch (err) {
        if (!this.mounted || gen !== this.attachGeneration) return;
        const normalized = normalizeCommandError(err);
        this.onLog?.('WARN', 'UPDATER', `${normalized.code}: ${normalized.message}`);
      }
    }

    try {
      const persisted = await api.getAppUpdatePreferences();
      if (!this.mounted || gen !== this.attachGeneration) return;
      this.applyPreferencesFromHost(persisted);
    } catch (err) {
      if (!this.mounted || gen !== this.attachGeneration) return;
      const normalized = normalizeCommandError(err);
      this.onLog?.('WARN', 'UPDATER', `${normalized.code}: ${normalized.message}`);
    }

    if (
      this.mounted &&
      gen === this.attachGeneration &&
      options?.scheduleStartup &&
      this.preferences.autoCheckOnStartup &&
      !api.isPreview
    ) {
      this.scheduleStartupCheck(
        options.startupDelayMs ?? APP_UPDATE_CONSTANTS.STARTUP_CHECK_DELAY_MS,
      );
    }
  }

  scheduleStartupCheck(delayMs: number = APP_UPDATE_CONSTANTS.STARTUP_CHECK_DELAY_MS): void {
    this.clearStartupTimer();
    if (!this.preferences.autoCheckOnStartup) return;
    this.startupTimer = setTimeout(
      () => {
        this.startupTimer = null;
        if (!this.mounted || !this.preferences.autoCheckOnStartup) return;
        void this.checkForUpdates({ silent: true });
      },
      Math.max(0, delayMs),
    );
  }

  private clearStartupTimer(): void {
    if (this.startupTimer !== null) {
      clearTimeout(this.startupTimer);
      this.startupTimer = null;
    }
  }

  handleProgressEvent(event: AppUpdateProgressEventDto): void {
    this.progressStage = event.stage;
    if (
      event.stage === 'downloading' ||
      event.stage === 'verifying' ||
      event.stage === 'installing'
    ) {
      if (this.status !== 'ready_to_restart') {
        this.status = 'downloading';
      }
      this.downloadedBytes = Math.max(0, event.downloadedBytes);
      this.totalBytes = event.totalBytes ?? this.totalBytes;
      if (typeof event.percent === 'number' && Number.isFinite(event.percent)) {
        this.progressPercent = Math.max(0, Math.min(100, Math.round(event.percent)));
      } else if (this.totalBytes && this.totalBytes > 0) {
        this.progressPercent = Math.max(
          0,
          Math.min(100, Math.round((this.downloadedBytes / this.totalBytes) * 100)),
        );
      }
    } else if (event.stage === 'ready_to_restart') {
      this.installedVersion = event.version || this.checkResult?.latestVersion || null;
      this.progressPercent = 100;
      this.status = 'ready_to_restart';
    }
  }

  async checkForUpdates(options?: {
    includePrereleases?: boolean;
    silent?: boolean;
  }): Promise<AppUpdateCheckResultDto | null> {
    if (this.checkInFlight || this.installInFlight) {
      return this.checkResult;
    }
    this.checkInFlight = true;
    const reqId = this.checkGate.next();
    const prevStatus = this.status;
    if (!options?.silent) {
      this.status = 'checking';
      this.lastError = null;
    }

    try {
      const includePre = options?.includePrereleases ?? this.preferences.includePrereleases;
      const result = await this.apiProvider().checkAppUpdate(includePre);
      if (!this.checkGate.isLatest(reqId)) {
        return null;
      }
      this.currentVersion = result.currentVersion || this.currentVersion;
      this.checkResult = result;
      this.lastCheckedAtMs = result.checkedAtMs || Date.now();
      this.lastError = null;
      if (this.status !== 'ready_to_restart') {
        this.status = result.updateAvailable ? 'available' : 'up_to_date';
      }
      return result;
    } catch (err) {
      if (!this.checkGate.isLatest(reqId)) {
        return null;
      }
      const normalized = normalizeCommandError(err);
      this.onLog?.('WARN', 'UPDATER', `${normalized.code}: ${normalized.message}`);
      if (options?.silent) {
        this.status = prevStatus;
      } else {
        this.lastError = normalized;
        this.status = 'error';
      }
      return null;
    } finally {
      this.checkInFlight = false;
    }
  }

  async installUpdate(autoRestart = false): Promise<boolean> {
    if (this.installInFlight) {
      return false;
    }
    if (this.isOtaInProgressFn()) {
      this.lastError = createOtaBlockedError('install_app_update');
      return false;
    }
    if (this.isManagedByPackageManager) {
      const source = this.checkResult?.installSource ?? 'homebrew_cask';
      const cmd = this.packageManagerCommand;
      this.lastError = {
        code: 'UNSUPPORTED_CAPABILITY',
        message: cmd
          ? `App is managed by ${source}; run ${cmd} to upgrade`
          : `App is managed by ${source}; use your package manager to upgrade`,
        recoverable: true,
        details: {
          reason: 'managed_by_package_manager',
          installSource: source,
          packageManagerCommand: cmd,
        },
      };
      return false;
    }
    if (!this.checkResult?.updateAvailable || !this.checkResult.canAutoInstall) {
      this.lastError = {
        code: 'INVALID_ARGS',
        message: 'No auto-installable update is currently available',
        recoverable: true,
        details: { reason: 'app_update_unavailable' },
      };
      return false;
    }

    this.installInFlight = true;
    this.lastError = null;
    this.downloadedBytes = 0;
    this.totalBytes = null;
    this.progressPercent = 0;
    this.progressStage = 'downloading';
    this.status = 'downloading';

    try {
      const res = await this.apiProvider().installAppUpdate(autoRestart);
      this.installedVersion = res.installedVersion;
      this.progressPercent = 100;
      this.progressStage = 'ready_to_restart';
      this.status = 'ready_to_restart';
      return true;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.lastError = normalized;
      this.onLog?.('WARN', 'UPDATER', `${normalized.code}: ${normalized.message}`);
      this.status = this.checkResult?.updateAvailable ? 'available' : 'error';
      return false;
    } finally {
      this.installInFlight = false;
    }
  }

  async restartToApply(): Promise<boolean> {
    if (this.isOtaInProgressFn()) {
      this.lastError = createOtaBlockedError('restart_to_apply_update');
      return false;
    }
    try {
      this.lastError = null;
      await this.apiProvider().restartToApplyUpdate();
      return true;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.lastError = normalized;
      this.onLog?.('WARN', 'UPDATER', `${normalized.code}: ${normalized.message}`);
      return false;
    }
  }

  async openExternalUrl(url: string): Promise<boolean> {
    try {
      this.lastError = null;
      await this.apiProvider().openAppUpdateUrl(url);
      return true;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.lastError = normalized;
      this.onLog?.('WARN', 'UPDATER', `${normalized.code}: ${normalized.message}`);
      return false;
    }
  }

  async updatePreferences(patch: Partial<AppUpdatePreferencesDto>): Promise<boolean> {
    const next: AppUpdatePreferencesDto = {
      autoCheckOnStartup: patch.autoCheckOnStartup ?? this.preferences.autoCheckOnStartup,
      includePrereleases: patch.includePrereleases ?? this.preferences.includePrereleases,
      skippedVersion:
        patch.skippedVersion !== undefined
          ? normalizeVersionToken(patch.skippedVersion)
          : this.preferences.skippedVersion,
    };
    const prev = this.lastCommittedPrefs ? { ...this.lastCommittedPrefs } : { ...this.preferences };
    const ticket = this.prefsGate.next();
    this.preferences = next;
    this.updatingPreferences = true;
    try {
      const saved = await this.apiProvider().setAppUpdatePreferences(next);
      const normalizedSaved: AppUpdatePreferencesDto = {
        autoCheckOnStartup: Boolean(saved.autoCheckOnStartup),
        includePrereleases: Boolean(saved.includePrereleases),
        skippedVersion: normalizeVersionToken(saved.skippedVersion),
      };
      this.lastCommittedPrefs = { ...normalizedSaved };
      if (!this.prefsGate.isLatest(ticket)) return true;
      this.preferences = normalizedSaved;
      this.onPreferencesSynced?.(this.preferences);
      return true;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.onLog?.('WARN', 'UPDATER', `${normalized.code}: ${normalized.message}`);
      if (this.prefsGate.isLatest(ticket)) {
        this.preferences = this.lastCommittedPrefs ? { ...this.lastCommittedPrefs } : prev;
        this.lastError = normalized;
      }
      return false;
    } finally {
      if (this.prefsGate.isLatest(ticket)) {
        this.updatingPreferences = false;
      }
      this.prefsGate.settle(ticket);
    }
  }

  async skipCurrentVersion(): Promise<boolean> {
    const target = normalizeVersionToken(this.checkResult?.latestVersion);
    if (!target) return false;
    return this.updatePreferences({ skippedVersion: target });
  }

  async clearSkippedVersion(): Promise<boolean> {
    if (!this.preferences.skippedVersion) return true;
    return this.updatePreferences({ skippedVersion: null });
  }

  clearError(): void {
    this.lastError = null;
    if (this.status === 'error') {
      this.status = this.checkResult?.updateAvailable ? 'available' : 'idle';
    }
  }

  destroy(): void {
    this.mounted = false;
    this.attachGeneration += 1;
    this.clearStartupTimer();
    this.checkGate.invalidate();
    this.prefsGate.invalidate();
    this.updatingPreferences = false;
    if (this.unlistenProgress) {
      this.unlistenProgress();
      this.unlistenProgress = null;
    }
    this.checkInFlight = false;
    this.installInFlight = false;
  }
}

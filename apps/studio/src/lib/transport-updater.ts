import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { APP_UPDATE_CONSTANTS, createDefaultAppUpdatePreferences } from './constants';
import { inferInitialPlatformOs, isTauriRuntime } from './transport';
import type {
  AppUpdateCheckResultDto,
  AppUpdateInstallResultDto,
  AppUpdatePreferencesDto,
  AppUpdateProgressEventDto,
} from './types';

export const APP_UPDATE_PROGRESS_EVENT = 'app-update-progress';

export interface AppUpdaterBridge {
  readonly isPreview: boolean;
  checkAppUpdate(includePrereleases?: boolean): Promise<AppUpdateCheckResultDto>;
  installAppUpdate(autoRestart?: boolean): Promise<AppUpdateInstallResultDto>;
  restartToApplyUpdate(): Promise<void>;
  getAppUpdatePreferences(): Promise<AppUpdatePreferencesDto>;
  setAppUpdatePreferences(preferences: AppUpdatePreferencesDto): Promise<AppUpdatePreferencesDto>;
  openAppUpdateUrl(url: string): Promise<string>;
  listenProgress(handler: (event: AppUpdateProgressEventDto) => void): Promise<UnlistenFn>;
}

export type AppUpdateUnlistenFn = UnlistenFn;

function createPreviewUpdaterBridge(): AppUpdaterBridge {
  let cachedPrefs: AppUpdatePreferencesDto = createDefaultAppUpdatePreferences();
  return {
    isPreview: true,
    async checkAppUpdate(): Promise<AppUpdateCheckResultDto> {
      return {
        currentVersion: APP_UPDATE_CONSTANTS.CURRENT_VERSION,
        latestVersion: null,
        tagName: null,
        updateAvailable: false,
        isPrerelease: false,
        canAutoInstall: false,
        installSource: 'direct',
        packageManagerCommand: null,
        releaseNotes: null,
        publishedAt: null,
        releaseUrl: APP_UPDATE_CONSTANTS.RELEASES_URL,
        manifestUrl: null,
        androidApkUrl: null,
        checkedAtMs: Date.now(),
        platform: inferInitialPlatformOs(),
      };
    },
    async installAppUpdate(): Promise<AppUpdateInstallResultDto> {
      throw {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'Preview environment does not support native app self-update installation',
        recoverable: true,
        details: { reason: 'app_update_unavailable' },
      };
    },
    async restartToApplyUpdate(): Promise<void> {
      throw {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'Preview environment does not support native restart',
        recoverable: true,
        details: { reason: 'app_update_not_ready' },
      };
    },
    async getAppUpdatePreferences(): Promise<AppUpdatePreferencesDto> {
      return { ...cachedPrefs };
    },
    async setAppUpdatePreferences(
      preferences: AppUpdatePreferencesDto,
    ): Promise<AppUpdatePreferencesDto> {
      cachedPrefs = {
        autoCheckOnStartup: Boolean(preferences.autoCheckOnStartup),
        includePrereleases: Boolean(preferences.includePrereleases),
        skippedVersion: preferences.skippedVersion?.trim() || null,
      };
      return { ...cachedPrefs };
    },
    async openAppUpdateUrl(url: string): Promise<string> {
      if (typeof window !== 'undefined' && url.startsWith('https://')) {
        window.open(url, '_blank', 'noopener,noreferrer');
      }
      return url;
    },
    async listenProgress(): Promise<UnlistenFn> {
      return () => undefined;
    },
  };
}

/**
 * 应用自升级 Tauri 2 IPC 唯一网关：
 * 严格将 `@tauri-apps/api/*` 导入收口在 `lib/transport*.ts` 架构白名单内，
 * 非 Tauri 浏览器预览态自动提供确定性只读回退。
 */
export function createAppUpdaterBridge(): AppUpdaterBridge {
  if (!isTauriRuntime()) {
    return createPreviewUpdaterBridge();
  }
  return {
    isPreview: false,
    checkAppUpdate(includePrereleases?: boolean): Promise<AppUpdateCheckResultDto> {
      return invoke<AppUpdateCheckResultDto>('check_app_update', {
        includePrereleases: includePrereleases ?? null,
      });
    },
    installAppUpdate(autoRestart?: boolean): Promise<AppUpdateInstallResultDto> {
      return invoke<AppUpdateInstallResultDto>('install_app_update', {
        autoRestart: autoRestart ?? false,
      });
    },
    restartToApplyUpdate(): Promise<void> {
      return invoke<void>('restart_to_apply_update');
    },
    getAppUpdatePreferences(): Promise<AppUpdatePreferencesDto> {
      return invoke<AppUpdatePreferencesDto>('get_app_update_preferences');
    },
    setAppUpdatePreferences(
      preferences: AppUpdatePreferencesDto,
    ): Promise<AppUpdatePreferencesDto> {
      return invoke<AppUpdatePreferencesDto>('set_app_update_preferences', { preferences });
    },
    openAppUpdateUrl(url: string): Promise<string> {
      return invoke<string>('open_app_update_url', { url });
    },
    listenProgress(handler: (event: AppUpdateProgressEventDto) => void): Promise<UnlistenFn> {
      return listen<AppUpdateProgressEventDto>(APP_UPDATE_PROGRESS_EVENT, (event) => {
        if (event.payload && typeof event.payload.stage === 'string') {
          handler(event.payload);
        }
      });
    },
  };
}

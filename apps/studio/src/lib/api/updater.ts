import {
  type AppUpdaterBridge,
  type AppUpdateUnlistenFn,
  createAppUpdaterBridge,
} from '../transport-updater';
import type {
  AppUpdateCheckResultDto,
  AppUpdateInstallResultDto,
  AppUpdatePreferencesDto,
  AppUpdateProgressEventDto,
} from '../types';

export type { AppUpdaterBridge as AppUpdaterApi, AppUpdateUnlistenFn };

let defaultApiSingleton: AppUpdaterBridge | null = null;

export function getAppUpdaterApi(): AppUpdaterBridge {
  if (!defaultApiSingleton) {
    defaultApiSingleton = createAppUpdaterBridge();
  }
  return defaultApiSingleton;
}

export function checkAppUpdate(includePrereleases?: boolean): Promise<AppUpdateCheckResultDto> {
  return getAppUpdaterApi().checkAppUpdate(includePrereleases);
}

export function installAppUpdate(autoRestart?: boolean): Promise<AppUpdateInstallResultDto> {
  return getAppUpdaterApi().installAppUpdate(autoRestart);
}

export function restartToApplyUpdate(): Promise<void> {
  return getAppUpdaterApi().restartToApplyUpdate();
}

export function getAppUpdatePreferences(): Promise<AppUpdatePreferencesDto> {
  return getAppUpdaterApi().getAppUpdatePreferences();
}

export function setAppUpdatePreferences(
  preferences: AppUpdatePreferencesDto,
): Promise<AppUpdatePreferencesDto> {
  return getAppUpdaterApi().setAppUpdatePreferences(preferences);
}

export function openAppUpdateUrl(url: string): Promise<string> {
  return getAppUpdaterApi().openAppUpdateUrl(url);
}

export function listenAppUpdateProgress(
  handler: (event: AppUpdateProgressEventDto) => void,
): Promise<AppUpdateUnlistenFn> {
  return getAppUpdaterApi().listenProgress(handler);
}

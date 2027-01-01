import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppUpdaterApi } from '../api/updater';
import { enUS, formatCommandError, zhCN } from '../i18n';
import { AppUpdaterStore } from '../stores/updater.svelte';
import type {
  AppUpdateCheckResultDto,
  AppUpdateInstallResultDto,
  AppUpdatePreferencesDto,
  AppUpdateProgressEventDto,
} from '../types';

function createSampleCheckResult(
  overrides: Partial<AppUpdateCheckResultDto> = {},
): AppUpdateCheckResultDto {
  return {
    currentVersion: '0.1.0',
    latestVersion: '0.2.0',
    tagName: 'v0.2.0',
    updateAvailable: true,
    isPrerelease: true,
    canAutoInstall: true,
    installSource: 'direct',
    packageManagerCommand: null,
    releaseNotes: 'Added native self-updater and audio improvements.',
    publishedAt: '2026-12-31T10:00:00Z',
    releaseUrl: 'https://github.com/awsl1414/mm3a-studio/releases/tag/v0.2.0',
    manifestUrl: 'https://github.com/awsl1414/mm3a-studio/releases/download/v0.2.0/latest.json',
    androidApkUrl:
      'https://github.com/awsl1414/mm3a-studio/releases/download/v0.2.0/MM3A-Studio-v0.2.0-arm64-v8a.apk',
    checkedAtMs: 1_767_225_600_000,
    platform: 'macos',
    ...overrides,
  };
}

function createFakeUpdaterApi(overrides: Partial<AppUpdaterApi> = {}): {
  api: AppUpdaterApi;
  emitProgress: (event: AppUpdateProgressEventDto) => void;
  getSavedPrefs: () => AppUpdatePreferencesDto;
} {
  let progressHandler: ((event: AppUpdateProgressEventDto) => void) | null = null;
  let savedPrefs: AppUpdatePreferencesDto = {
    autoCheckOnStartup: true,
    includePrereleases: true,
    skippedVersion: null,
  };

  const api: AppUpdaterApi = {
    isPreview: false,
    checkAppUpdate: vi.fn(async () => createSampleCheckResult()),
    installAppUpdate: vi.fn(
      async (): Promise<AppUpdateInstallResultDto> => ({
        installedVersion: '0.2.0',
        readyToRestart: true,
        restarted: false,
      }),
    ),
    restartToApplyUpdate: vi.fn(async () => undefined),
    getAppUpdatePreferences: vi.fn(async () => ({ ...savedPrefs })),
    setAppUpdatePreferences: vi.fn(async (prefs: AppUpdatePreferencesDto) => {
      savedPrefs = { ...prefs };
      return { ...savedPrefs };
    }),
    openAppUpdateUrl: vi.fn(async (url: string) => url),
    listenProgress: vi.fn(async (handler) => {
      progressHandler = handler;
      return () => {
        progressHandler = null;
      };
    }),
    ...overrides,
  };

  return {
    api,
    emitProgress: (event) => progressHandler?.(event),
    getSavedPrefs: () => savedPrefs,
  };
}

describe('AppUpdaterStore 状态机、进度流、OTA 安全阻断与偏好持久化', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('正常检新、忽略版本与恢复提醒状态流转完整', async () => {
    const { api } = createFakeUpdaterApi();
    const store = new AppUpdaterStore({
      api,
      isOtaInProgress: () => false,
    });
    await store.attach();

    const res = await store.checkForUpdates();
    expect(res?.latestVersion).toBe('0.2.0');
    expect(store.status).toBe('available');
    expect(store.hasVisibleUpdate).toBe(true);
    expect(store.isSkippedVersion).toBe(false);

    // 忽略当前版本后，侧边栏小红点（hasVisibleUpdate）自动隐藏
    await store.skipCurrentVersion();
    expect(store.preferences.skippedVersion).toBe('0.2.0');
    expect(store.isSkippedVersion).toBe(true);
    expect(store.hasVisibleUpdate).toBe(false);

    // 清除忽略后重新恢复可见提示
    await store.clearSkippedVersion();
    expect(store.preferences.skippedVersion).toBeNull();
    expect(store.hasVisibleUpdate).toBe(true);

    store.destroy();
  });

  it('BLE OTA 活动期间硬拦截安装与重启，绝不调用后端安装/重启指令', async () => {
    let otaActive = true;
    const { api } = createFakeUpdaterApi();
    const store = new AppUpdaterStore({
      api,
      isOtaInProgress: () => otaActive,
    });
    await store.attach();
    await store.checkForUpdates();

    expect(store.isOtaBlocked).toBe(true);

    const installed = await store.installUpdate();
    expect(installed).toBe(false);
    expect(store.lastError?.code).toBe('OTA_IN_PROGRESS_BLOCKED');
    expect(api.installAppUpdate).not.toHaveBeenCalled();

    const restarted = await store.restartToApply();
    expect(restarted).toBe(false);
    expect(store.lastError?.code).toBe('OTA_IN_PROGRESS_BLOCKED');
    expect(api.restartToApplyUpdate).not.toHaveBeenCalled();

    // OTA 结束后恢复正常安装与重启
    otaActive = false;
    expect(store.isOtaBlocked).toBe(false);
    const okInstall = await store.installUpdate();
    expect(okInstall).toBe(true);
    expect(store.status).toBe('ready_to_restart');
    expect(api.installAppUpdate).toHaveBeenCalledTimes(1);

    const okRestart = await store.restartToApply();
    expect(okRestart).toBe(true);
    expect(api.restartToApplyUpdate).toHaveBeenCalledTimes(1);

    store.destroy();
  });

  it('流式进度事件正确驱动下载百分比、校验阶段与待重启状态', async () => {
    let resolveInstall!: (res: AppUpdateInstallResultDto) => void;
    const { api, emitProgress } = createFakeUpdaterApi({
      installAppUpdate: vi.fn(
        () =>
          new Promise<AppUpdateInstallResultDto>((resolve) => {
            resolveInstall = resolve;
          }),
      ),
    });
    const store = new AppUpdaterStore({
      api,
      isOtaInProgress: () => false,
    });
    await store.attach();
    await store.checkForUpdates();

    const installPromise = store.installUpdate();
    expect(store.status).toBe('downloading');

    emitProgress({
      stage: 'downloading',
      version: '0.2.0',
      downloadedBytes: 5_242_880,
      totalBytes: 10_485_760,
      percent: 50,
    });
    expect(store.downloadedBytes).toBe(5_242_880);
    expect(store.totalBytes).toBe(10_485_760);
    expect(store.progressPercent).toBe(50);

    emitProgress({
      stage: 'verifying',
      version: '0.2.0',
      downloadedBytes: 10_485_760,
      totalBytes: 10_485_760,
      percent: 100,
    });
    expect(store.progressStage).toBe('verifying');
    expect(store.progressPercent).toBe(100);

    resolveInstall({
      installedVersion: '0.2.0',
      readyToRestart: true,
      restarted: false,
    });
    await installPromise;
    expect(store.status).toBe('ready_to_restart');
    expect(store.installedVersion).toBe('0.2.0');

    store.destroy();
  });

  it('网络错误可清晰透传并在重试成功后恢复', async () => {
    let shouldFail = true;
    const { api } = createFakeUpdaterApi({
      checkAppUpdate: vi.fn(async () => {
        if (shouldFail) {
          throw {
            code: 'TRANSPORT_IO',
            message: 'network timeout',
            recoverable: true,
            details: { reason: 'app_update_network_failed' },
          };
        }
        return createSampleCheckResult({
          updateAvailable: false,
          latestVersion: null,
          tagName: null,
          canAutoInstall: false,
        });
      }),
    });

    const store = new AppUpdaterStore({
      api,
      isOtaInProgress: () => false,
    });
    await store.attach();

    const first = await store.checkForUpdates();
    expect(first).toBeNull();
    expect(store.status).toBe('error');
    expect(store.lastError?.code).toBe('TRANSPORT_IO');

    shouldFail = false;
    const second = await store.checkForUpdates();
    expect(second?.updateAvailable).toBe(false);
    expect(store.status).toBe('up_to_date');
    expect(store.lastError).toBeNull();

    store.destroy();
  });

  it('启动后延迟 4 秒静默检新，且静默失败不弹出报错状态', async () => {
    const { api } = createFakeUpdaterApi({
      checkAppUpdate: vi.fn(async () => {
        throw {
          code: 'TRANSPORT_IO',
          message: 'offline',
          recoverable: true,
          details: { reason: 'app_update_network_failed' },
        };
      }),
    });

    const store = new AppUpdaterStore({
      api,
      isOtaInProgress: () => false,
    });
    await store.attach({ scheduleStartup: true, startupDelayMs: 4_000 });
    expect(api.checkAppUpdate).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(4_000);
    expect(api.checkAppUpdate).toHaveBeenCalledTimes(1);
    expect(store.status).toBe('idle');
    expect(store.lastError).toBeNull();

    store.destroy();
  });

  it('包管理器托管安装（Homebrew / Pacman / DEB / RPM）Fail-Closed 拦截应用内安装并透传升级命令', async () => {
    const cases = [
      {
        installSource: 'homebrew_cask' as const,
        packageManagerCommand: 'brew upgrade --cask mm3a-studio',
        expectedZhName: 'Homebrew',
      },
      {
        installSource: 'pacman' as const,
        packageManagerCommand: 'yay -Syu mm3a-studio-pre-bin',
        expectedZhName: 'Pacman',
      },
      {
        installSource: 'deb' as const,
        packageManagerCommand: 'sudo apt install ./MM3A-Studio-v0.2.0-amd64.deb',
        expectedZhName: 'DEB',
      },
      {
        installSource: 'rpm' as const,
        packageManagerCommand: 'sudo dnf upgrade ./MM3A-Studio-v0.2.0-x86_64.rpm',
        expectedZhName: 'RPM',
      },
    ];

    for (const item of cases) {
      const { api } = createFakeUpdaterApi({
        checkAppUpdate: vi.fn(async () =>
          createSampleCheckResult({
            canAutoInstall: false,
            installSource: item.installSource,
            packageManagerCommand: item.packageManagerCommand,
          }),
        ),
      });
      const store = new AppUpdaterStore({
        api,
        isOtaInProgress: () => false,
      });
      await store.attach();
      await store.checkForUpdates();

      expect(store.installSource).toBe(item.installSource);
      expect(store.isManagedByPackageManager).toBe(true);
      expect(store.packageManagerCommand).toBe(item.packageManagerCommand);

      const installed = await store.installUpdate();
      expect(installed).toBe(false);
      expect(api.installAppUpdate).not.toHaveBeenCalled();
      expect(store.lastError?.code).toBe('UNSUPPORTED_CAPABILITY');
      expect(store.lastError?.details?.reason).toBe('managed_by_package_manager');
      expect(store.lastError?.details?.installSource).toBe(item.installSource);
      expect(store.lastError?.details?.packageManagerCommand).toBe(item.packageManagerCommand);

      const err = store.lastError;
      expect(err).not.toBeNull();
      if (!err) throw new Error('expected managed_by_package_manager error');

      const zhFormatted = formatCommandError(err, zhCN, 'zh-CN');
      expect(zhFormatted).toContain(item.expectedZhName);
      expect(zhFormatted).toContain(item.packageManagerCommand);

      const enFormatted = formatCommandError(err, enUS, 'en-US');
      expect(enFormatted).toContain(item.expectedZhName);
      expect(enFormatted).toContain(item.packageManagerCommand);

      store.destroy();
    }
  });
});

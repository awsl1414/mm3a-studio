import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { deviceStore, i18nStore, updaterStore } from '../../lib/stores';
import type { AppUpdateCheckResultDto, AppUpdateInstallSource } from '../../lib/types';
import AppUpdateCard from '../settings/AppUpdateCard.svelte';

function makeCheckResult(
  overrides: Partial<AppUpdateCheckResultDto> = {},
): AppUpdateCheckResultDto {
  return {
    currentVersion: '1.0.0-rc.1',
    latestVersion: '1.0.0-rc.2',
    tagName: 'v1.0.0-rc.2',
    updateAvailable: true,
    isPrerelease: true,
    canAutoInstall: false,
    installSource: 'homebrew_cask',
    packageManagerCommand: 'brew upgrade --cask mm3a-studio',
    releaseNotes: 'Package manager friendly release.',
    publishedAt: '2026-12-31T10:00:00Z',
    releaseUrl: 'https://github.com/awsl1414/mm3a-studio/releases/tag/v1.0.0-rc.2',
    manifestUrl: null,
    androidApkUrl: null,
    checkedAtMs: 1_767_225_600_000,
    platform: 'macos',
    ...overrides,
  };
}

describe('AppUpdateCard 包管理器接管展示与交互验证', () => {
  let host: HTMLDivElement;
  let instance: ReturnType<typeof mount> | null = null;
  let origStatus: typeof updaterStore.status;
  let origCheckResult: typeof updaterStore.checkResult;
  let origCurrentVersion: string;
  let origLastError: typeof updaterStore.lastError;
  let origPlatform: typeof deviceStore.snapshot.platform;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    origStatus = updaterStore.status;
    origCheckResult = updaterStore.checkResult;
    origCurrentVersion = updaterStore.currentVersion;
    origLastError = updaterStore.lastError;
    origPlatform = { ...deviceStore.snapshot.platform };
    i18nStore.setLocale('zh-CN');
    updaterStore.lastError = null;
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      platform: {
        ...deviceStore.snapshot.platform,
        os: 'macos',
        formFactor: 'desktop',
        isMobile: false,
      },
    };
  });

  afterEach(() => {
    if (instance) {
      unmount(instance);
      instance = null;
    }
    host.remove();
    updaterStore.status = origStatus;
    updaterStore.checkResult = origCheckResult;
    updaterStore.currentVersion = origCurrentVersion;
    updaterStore.lastError = origLastError;
    deviceStore.snapshot = { ...deviceStore.snapshot, platform: origPlatform };
    i18nStore.setLocale('zh-CN');
    vi.restoreAllMocks();
  });

  it('Homebrew Cask 有新版本时不渲染原地安装按钮，展示徽标、升级命令与一键复制按钮', async () => {
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    });

    updaterStore.currentVersion = '1.0.0-rc.1';
    updaterStore.status = 'available';
    updaterStore.checkResult = makeCheckResult({
      installSource: 'homebrew_cask',
      packageManagerCommand: 'brew upgrade --cask mm3a-studio',
      canAutoInstall: false,
    });

    instance = mount(AppUpdateCard, { target: host });
    flushSync();

    const badge = host.querySelector('[data-testid="app-update-install-source-badge"]');
    expect(badge?.getAttribute('data-install-source')).toBe('homebrew_cask');
    expect(badge?.textContent).toContain('由 Homebrew 管理');

    expect(host.querySelector('[data-testid="app-update-install-btn"]')).toBeNull();
    expect(host.querySelector('[data-testid="app-update-open-release-btn"]')).not.toBeNull();

    const cmdText = host.querySelector('[data-testid="app-update-pkg-command-text"]');
    expect(cmdText?.textContent?.trim()).toBe('brew upgrade --cask mm3a-studio');

    const copyBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="app-update-copy-command-btn"]',
    );
    expect(copyBtn).not.toBeNull();
    copyBtn?.click();
    await vi.waitFor(() => {
      flushSync();
      expect(writeText).toHaveBeenCalledWith('brew upgrade --cask mm3a-studio');
      expect(copyBtn?.textContent).toContain('已复制');
    });

    i18nStore.setLocale('en-US');
    flushSync();
    expect(badge?.textContent).toContain('Managed by Homebrew');
  });

  it('Pacman / DEB / RPM 均展示对应管理徽标、专属命令，且最新状态下仍提示包管理器接管', () => {
    const cases: Array<{
      source: AppUpdateInstallSource;
      zhBadge: string;
      enBadge: string;
      command: string;
      zhUpToDateSub: string;
      enUpToDateSub: string;
    }> = [
      {
        source: 'pacman',
        zhBadge: '由 Pacman 管理',
        enBadge: 'Managed by Pacman',
        command: 'yay -Syu mm3a-studio-pre-bin',
        zhUpToDateSub: 'Pacman',
        enUpToDateSub: 'Pacman',
      },
      {
        source: 'deb',
        zhBadge: '由 DEB 管理',
        enBadge: 'Managed by DEB',
        command: 'sudo apt install ./MM3A-Studio-v1.0.0-rc.2-amd64.deb',
        zhUpToDateSub: 'DEB',
        enUpToDateSub: 'DEB',
      },
      {
        source: 'rpm',
        zhBadge: '由 RPM 管理',
        enBadge: 'Managed by RPM',
        command: 'sudo dnf upgrade ./MM3A-Studio-v1.0.0-rc.2-x86_64.rpm',
        zhUpToDateSub: 'RPM',
        enUpToDateSub: 'RPM',
      },
    ];

    instance = mount(AppUpdateCard, { target: host });

    for (const item of cases) {
      i18nStore.setLocale('zh-CN');
      updaterStore.currentVersion = '1.0.0-rc.1';
      updaterStore.status = 'available';
      updaterStore.checkResult = makeCheckResult({
        installSource: item.source,
        packageManagerCommand: item.command,
        canAutoInstall: false,
      });
      flushSync();

      const badge = host.querySelector('[data-testid="app-update-install-source-badge"]');
      expect(badge?.textContent).toContain(item.zhBadge);
      expect(host.querySelector('[data-testid="app-update-install-btn"]')).toBeNull();
      expect(
        host.querySelector('[data-testid="app-update-pkg-command-text"]')?.textContent?.trim(),
      ).toBe(item.command);

      // 最新状态下轻盈单行说明
      updaterStore.status = 'up_to_date';
      updaterStore.checkResult = makeCheckResult({
        updateAvailable: false,
        latestVersion: null,
        tagName: null,
        installSource: item.source,
        packageManagerCommand: item.command,
      });
      flushSync();

      const upToDateText = host.querySelector('[data-testid="app-update-up-to-date-text"]');
      expect(upToDateText?.textContent).toContain(item.zhUpToDateSub);

      i18nStore.setLocale('en-US');
      flushSync();
      expect(badge?.textContent).toContain(item.enBadge);
      expect(upToDateText?.textContent).toContain(item.enUpToDateSub);
    }
  });

  it('独立安装（direct + canAutoInstall=true）正常保留下载并安装按钮且不展示包管理器徽标', () => {
    updaterStore.currentVersion = '1.0.0-rc.1';
    updaterStore.status = 'available';
    updaterStore.checkResult = makeCheckResult({
      installSource: 'direct',
      packageManagerCommand: null,
      canAutoInstall: true,
      manifestUrl:
        'https://github.com/awsl1414/mm3a-studio/releases/download/v1.0.0-rc.2/latest.json',
    });

    instance = mount(AppUpdateCard, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="app-update-install-source-badge"]')).toBeNull();
    expect(host.querySelector('[data-testid="app-update-pkg-command-box"]')).toBeNull();
    expect(host.querySelector('[data-testid="app-update-install-btn"]')).not.toBeNull();
  });
});

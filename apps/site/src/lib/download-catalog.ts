import {
  type CliArchId,
  isSafeAssetFileName,
  type LinuxFormatId,
  type ReleaseAssetSlotId,
  shellQuotePosix,
} from './release-manifest.ts';
import type { BiText } from './site-data.ts';
import { REPO_URL } from './site-data.ts';
import type { SiteLocale, VisitorArch, VisitorPlatform } from './site-state.svelte';

export const HOMEBREW_TAP_URL = 'https://github.com/awsl1414/homebrew-tap';
export const HOMEBREW_CASK_SNIPPET =
  'brew tap awsl1414/tap\nbrew trust awsl1414/tap\nbrew install --cask mm3a-studio';
export const HOMEBREW_CLI_SNIPPET =
  'brew tap awsl1414/tap\nbrew trust awsl1414/tap\nbrew install mm3a-cli';
export const PACKAGING_GUIDE_URL = `${REPO_URL}/blob/main/packaging/README.md`;
export const CLI_SOURCE_SNIPPET =
  'cargo install --git https://github.com/awsl1414/mm3a-studio mm3a-cli mm3a-daemon';
export const SHA256_VERIFY_SNIPPET = 'shasum -a 256 MM3A-Studio-*';
export const SHA256_VERIFY_WIN_SNIPPET = 'Get-FileHash MM3A-Studio-* -Algorithm SHA256';

export function isIntelMacVisitor(platform: VisitorPlatform, arch: VisitorArch): boolean {
  return platform === 'macos' && arch === 'x64';
}

export function isHomebrewCliSupported(cliArch: CliArchId): boolean {
  return cliArch === 'macos-arm64' || cliArch === 'linux-x64';
}

const SAFE_LINUX_FALLBACK_NAMES: Record<LinuxFormatId, string> = {
  appimage: 'MM3A-Studio-latest-amd64.AppImage',
  deb: 'MM3A-Studio-latest-amd64.deb',
  pacman: 'MM3A-Studio-latest-x86_64.pkg.tar.zst',
  rpm: 'MM3A-Studio-latest-x86_64.rpm',
};

/**
 * 生成安全的 POSIX Shell 安装命令：先校验文件名仅含白名单字符，再用单引号转义，杜绝命令注入。
 */
export function buildLinuxInstallCommand(format: LinuxFormatId, fileName: string): string {
  const safeFile = isSafeAssetFileName(fileName)
    ? fileName.trim()
    : SAFE_LINUX_FALLBACK_NAMES[format];
  const quotedPath = shellQuotePosix(`./${safeFile}`);
  switch (format) {
    case 'pacman':
      return `sudo pacman -U ${quotedPath}`;
    case 'deb':
      return `sudo apt install ${quotedPath}`;
    case 'rpm':
      return `sudo dnf install ${quotedPath}`;
    case 'appimage':
      return `chmod +x ${quotedPath} && ${quotedPath}`;
  }
}

export function getHeroDownloadCta(
  platform: VisitorPlatform,
  arch: VisitorArch,
  locale: SiteLocale,
): string {
  const isZh = locale === 'zh-CN';
  switch (platform) {
    case 'macos':
      return isZh ? '下载 macOS 版' : 'Download for macOS';
    case 'windows':
      return isZh ? '下载 Windows 版' : 'Download for Windows';
    case 'linux':
      return isZh
        ? arch === 'arm64'
          ? '下载 Linux (ARM64)'
          : '下载 Linux (x86_64)'
        : arch === 'arm64'
          ? 'Download Linux (ARM64)'
          : 'Download Linux (x86_64)';
    case 'android':
      return isZh ? '下载 Android APK' : 'Download Android APK';
    case 'ios':
      return isZh ? '获取 iOS 版' : 'Get for iOS';
  }
}

export interface ReleaseAssetCatalogMeta {
  slotId: ReleaseAssetSlotId;
  platform: BiText;
  arch: string;
  format: BiText;
  recommended?: boolean;
}

export const RELEASE_ASSET_CATALOG: readonly ReleaseAssetCatalogMeta[] = [
  {
    slotId: 'macos-arm64-dmg',
    platform: { zh: 'macOS', en: 'macOS' },
    arch: 'Apple Silicon (ARM64)',
    format: { zh: 'DMG 安装镜像（自升级）', en: 'DMG Disk Image (Auto-Update)' },
    recommended: true,
  },
  {
    slotId: 'windows-x64-exe',
    platform: { zh: 'Windows', en: 'Windows' },
    arch: 'x86_64 (x64)',
    format: { zh: 'EXE 安装包（自升级）', en: 'EXE Installer (Auto-Update)' },
    recommended: true,
  },
  {
    slotId: 'windows-x64-msi',
    platform: { zh: 'Windows', en: 'Windows' },
    arch: 'x86_64 (x64)',
    format: { zh: 'MSI 企业静默安装', en: 'MSI Enterprise Installer' },
  },
  {
    slotId: 'linux-x64-appimage',
    platform: { zh: 'Linux', en: 'Linux' },
    arch: 'x86_64',
    format: { zh: 'AppImage（通用·自升级）', en: 'AppImage (Auto-Update)' },
    recommended: true,
  },
  {
    slotId: 'linux-x64-deb',
    platform: { zh: 'Linux', en: 'Linux' },
    arch: 'x86_64',
    format: { zh: 'DEB (Debian / Ubuntu)', en: 'DEB (Debian / Ubuntu)' },
  },
  {
    slotId: 'linux-x64-pacman',
    platform: { zh: 'Linux', en: 'Linux' },
    arch: 'x86_64',
    format: { zh: 'Pacman (Arch / Manjaro)', en: 'Pacman (Arch / Manjaro)' },
  },
  {
    slotId: 'linux-x64-rpm',
    platform: { zh: 'Linux', en: 'Linux' },
    arch: 'x86_64',
    format: { zh: 'RPM (Fedora / openSUSE)', en: 'RPM (Fedora / openSUSE)' },
  },
  {
    slotId: 'linux-arm64-appimage',
    platform: { zh: 'Linux', en: 'Linux' },
    arch: 'ARM64',
    format: { zh: 'AppImage（通用·自升级）', en: 'AppImage (Auto-Update)' },
    recommended: true,
  },
  {
    slotId: 'linux-arm64-deb',
    platform: { zh: 'Linux', en: 'Linux' },
    arch: 'ARM64',
    format: { zh: 'DEB (Debian / Ubuntu)', en: 'DEB (Debian / Ubuntu)' },
  },
  {
    slotId: 'linux-arm64-pacman',
    platform: { zh: 'Linux', en: 'Linux' },
    arch: 'ARM64',
    format: { zh: 'Pacman (Arch ARM)', en: 'Pacman (Arch ARM)' },
  },
  {
    slotId: 'linux-arm64-rpm',
    platform: { zh: 'Linux', en: 'Linux' },
    arch: 'ARM64',
    format: { zh: 'RPM (Fedora / RHEL)', en: 'RPM (Fedora / RHEL)' },
  },
  {
    slotId: 'android-arm64-apk',
    platform: { zh: 'Android', en: 'Android' },
    arch: 'ARM64-v8a',
    format: { zh: 'APK 安装包', en: 'APK Package' },
    recommended: true,
  },
  {
    slotId: 'ios-arm64-ipa',
    platform: { zh: 'iOS', en: 'iOS' },
    arch: 'ARM64',
    format: { zh: 'IPA 侧载包', en: 'IPA Package' },
    recommended: true,
  },
  {
    slotId: 'cli-macos-arm64',
    platform: { zh: 'CLI 工具', en: 'CLI' },
    arch: 'macOS ARM64',
    format: { zh: 'tar.gz 压缩包', en: 'tar.gz Archive' },
  },
  {
    slotId: 'cli-windows-x64',
    platform: { zh: 'CLI 工具', en: 'CLI' },
    arch: 'Windows x64',
    format: { zh: 'zip 压缩包', en: 'zip Archive' },
  },
  {
    slotId: 'cli-linux-x64',
    platform: { zh: 'CLI 工具', en: 'CLI' },
    arch: 'Linux x86_64',
    format: { zh: 'tar.gz 压缩包', en: 'tar.gz Archive' },
  },
  {
    slotId: 'cli-linux-arm64',
    platform: { zh: 'CLI 工具', en: 'CLI' },
    arch: 'Linux ARM64',
    format: { zh: 'tar.gz 压缩包', en: 'tar.gz Archive' },
  },
  {
    slotId: 'checksums',
    platform: { zh: '校验清单', en: 'Checksums' },
    arch: 'All',
    format: { zh: 'SHA-256 摘要文件', en: 'SHA-256 Manifest' },
  },
];

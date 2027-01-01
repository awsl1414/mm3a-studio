/**
 * GitHub Releases 多架构 / 多格式 18 槽位清单水合引擎：
 * - 与正式发版资产命名契约 100% 对齐，独立追踪 macOS / Windows (exe/msi) / Linux (x86_64 & ARM64 × AppImage/DEB/Pacman/RPM) / Android / iOS / CLI 4 架构 / SHA256SUMS.txt；
 * - 严格隔离 amd64/x86_64/x64 与 arm64/aarch64，过滤 .sig/.asc/.minisig/.app.tar.gz 等签名与更新元数据；
 * - 默认提供零死链静态占位清单，浏览器按需水合 GitHub Releases API 时自动回填真实文件名、直链、体积与摘要。
 */
import {
  RELEASES_ALL_URL,
  RELEASES_API_URL,
  RELEASES_LIST_API_URL,
  RELEASES_URL,
} from './site-data.ts';
import type { VisitorArch, VisitorPlatform } from './site-state.svelte';

export const ALL_ASSET_SLOT_IDS = [
  'macos-arm64-dmg',
  'windows-x64-exe',
  'windows-x64-msi',
  'linux-x64-appimage',
  'linux-x64-deb',
  'linux-x64-pacman',
  'linux-x64-rpm',
  'linux-arm64-appimage',
  'linux-arm64-deb',
  'linux-arm64-pacman',
  'linux-arm64-rpm',
  'android-arm64-apk',
  'ios-arm64-ipa',
  'cli-macos-arm64',
  'cli-windows-x64',
  'cli-linux-x64',
  'cli-linux-arm64',
  'checksums',
] as const;

export type ReleaseAssetSlotId = (typeof ALL_ASSET_SLOT_IDS)[number];
export type WindowsFormatId = 'exe' | 'msi';
export type LinuxFormatId = 'appimage' | 'deb' | 'pacman' | 'rpm';
export type CliArchId = 'macos-arm64' | 'linux-x64' | 'linux-arm64' | 'windows-x64';

export interface ReleaseAssetSlot {
  id: ReleaseAssetSlotId;
  fileName: string;
  downloadUrl: string;
  sizeBytes: number | null;
  sha256: string | null;
  available: boolean;
}

export interface ReleaseManifestState {
  source: 'fallback' | 'github-api';
  tagName: string | null;
  publishedAt: string | null;
  releaseUrl: string;
  changelogUrl: string;
  assets: Record<ReleaseAssetSlotId, ReleaseAssetSlot>;
}

export interface GithubReleaseAsset {
  name?: string;
  browser_download_url?: string;
  size?: number;
  digest?: string | null;
}

export interface GithubReleasePayload {
  tag_name?: string;
  published_at?: string;
  html_url?: string;
  draft?: boolean;
  prerelease?: boolean;
  assets?: GithubReleaseAsset[];
}

const FALLBACK_NAME_TEMPLATES: Record<ReleaseAssetSlotId, (tag: string) => string> = {
  'macos-arm64-dmg': (tag) => `MM3A-Studio-${tag}-aarch64.dmg`,
  'windows-x64-exe': (tag) => `MM3A-Studio-${tag}-x64-setup.exe`,
  'windows-x64-msi': (tag) => `MM3A-Studio-${tag}-x64.msi`,
  'linux-x64-appimage': (tag) => `MM3A-Studio-${tag}-amd64.AppImage`,
  'linux-x64-deb': (tag) => `MM3A-Studio-${tag}-amd64.deb`,
  'linux-x64-pacman': (tag) => `MM3A-Studio-${tag}-x86_64.pkg.tar.zst`,
  'linux-x64-rpm': (tag) => `MM3A-Studio-${tag}-x86_64.rpm`,
  'linux-arm64-appimage': (tag) => `MM3A-Studio-${tag}-arm64.AppImage`,
  'linux-arm64-deb': (tag) => `MM3A-Studio-${tag}-arm64.deb`,
  'linux-arm64-pacman': (tag) => `MM3A-Studio-${tag}-aarch64.pkg.tar.zst`,
  'linux-arm64-rpm': (tag) => `MM3A-Studio-${tag}-aarch64.rpm`,
  'android-arm64-apk': (tag) => `MM3A-Studio-${tag}-arm64-v8a.apk`,
  'ios-arm64-ipa': (tag) => `MM3A-Studio-${tag}-ios.ipa`,
  'cli-macos-arm64': (tag) => `mm3a-cli-${tag}-macos-aarch64.tar.gz`,
  'cli-windows-x64': (tag) => `mm3a-cli-${tag}-windows-x64.zip`,
  'cli-linux-x64': (tag) => `mm3a-cli-${tag}-linux-x86_64.tar.gz`,
  'cli-linux-arm64': (tag) => `mm3a-cli-${tag}-linux-aarch64.tar.gz`,
  checksums: () => 'SHA256SUMS.txt',
};

function buildFallbackAssets(
  tag: string,
  downloadUrl: string,
): Record<ReleaseAssetSlotId, ReleaseAssetSlot> {
  const entries = ALL_ASSET_SLOT_IDS.map((id) => [
    id,
    {
      id,
      fileName: FALLBACK_NAME_TEMPLATES[id](tag),
      downloadUrl,
      sizeBytes: null,
      sha256: null,
      available: false,
    },
  ]);
  return Object.fromEntries(entries) as Record<ReleaseAssetSlotId, ReleaseAssetSlot>;
}

export function createFallbackReleaseManifest(tag = 'latest'): ReleaseManifestState {
  return {
    source: 'fallback',
    tagName: null,
    publishedAt: null,
    releaseUrl: RELEASES_URL,
    changelogUrl: RELEASES_ALL_URL,
    assets: buildFallbackAssets(tag, RELEASES_URL),
  };
}

export function resolveRecommendedSlotId(
  platform: VisitorPlatform,
  arch: VisitorArch,
): ReleaseAssetSlotId {
  switch (platform) {
    case 'macos':
      return 'macos-arm64-dmg';
    case 'windows':
      return 'windows-x64-exe';
    case 'linux':
      return arch === 'arm64' ? 'linux-arm64-appimage' : 'linux-x64-appimage';
    case 'android':
      return 'android-arm64-apk';
    case 'ios':
      return 'ios-arm64-ipa';
  }
}

export function resolveWindowsSlotId(format: WindowsFormatId): ReleaseAssetSlotId {
  return format === 'msi' ? 'windows-x64-msi' : 'windows-x64-exe';
}

export function resolveLinuxSlotId(arch: VisitorArch, format: LinuxFormatId): ReleaseAssetSlotId {
  if (arch === 'arm64') {
    switch (format) {
      case 'appimage':
        return 'linux-arm64-appimage';
      case 'deb':
        return 'linux-arm64-deb';
      case 'pacman':
        return 'linux-arm64-pacman';
      case 'rpm':
        return 'linux-arm64-rpm';
    }
  }
  switch (format) {
    case 'appimage':
      return 'linux-x64-appimage';
    case 'deb':
      return 'linux-x64-deb';
    case 'pacman':
      return 'linux-x64-pacman';
    case 'rpm':
      return 'linux-x64-rpm';
  }
}

export function resolveDefaultCliArch(platform: VisitorPlatform, arch: VisitorArch): CliArchId {
  if (platform === 'windows') {
    return 'windows-x64';
  }
  if (platform === 'linux') {
    return arch === 'arm64' ? 'linux-arm64' : 'linux-x64';
  }
  return 'macos-arm64';
}

export function resolveCliSlotId(cliArch: CliArchId): ReleaseAssetSlotId {
  switch (cliArch) {
    case 'macos-arm64':
      return 'cli-macos-arm64';
    case 'linux-x64':
      return 'cli-linux-x64';
    case 'linux-arm64':
      return 'cli-linux-arm64';
    case 'windows-x64':
      return 'cli-windows-x64';
  }
}

function isIgnoredAuxAsset(lowerName: string): boolean {
  return (
    lowerName.endsWith('.sig') ||
    lowerName.endsWith('.asc') ||
    lowerName.endsWith('.minisig') ||
    lowerName.endsWith('.sha256') ||
    lowerName.endsWith('.sha256sum') ||
    lowerName.endsWith('.zsync') ||
    lowerName.endsWith('.blockmap') ||
    lowerName.endsWith('.app.tar.gz') ||
    lowerName === 'latest.json'
  );
}

function isCliAsset(lowerName: string): boolean {
  return lowerName.startsWith('mm3a-cli') || lowerName.includes('-cli-');
}

function hasX64Arch(lowerName: string): boolean {
  return /(?:^|[-_.])(?:x86_64|amd64|x64)(?:[-_.]|$)/.test(lowerName);
}

function hasArm64Arch(lowerName: string): boolean {
  return /(?:^|[-_.])(?:aarch64|arm64)(?:[-_.]|$)/.test(lowerName);
}

function matchAsset(
  assets: readonly GithubReleaseAsset[],
  matchers: readonly ((lowerName: string) => boolean)[],
): GithubReleaseAsset | undefined {
  for (const matcher of matchers) {
    const found = assets.find((item) => {
      if (!item.name || !item.browser_download_url) {
        return false;
      }
      const lower = item.name.trim().toLowerCase();
      if (isIgnoredAuxAsset(lower)) {
        return false;
      }
      return matcher(lower);
    });
    if (found) {
      return found;
    }
  }
  return undefined;
}

function extractSha256(digest: string | null | undefined): string | null {
  if (!digest) {
    return null;
  }
  const normalized = digest.trim().replace(/^sha256:/i, '');
  return /^[a-f0-9]{64}$/i.test(normalized) ? normalized : null;
}

export function formatBytes(bytes: number | null): string | null {
  if (bytes === null || !Number.isFinite(bytes) || bytes <= 0) {
    return null;
  }
  const mb = bytes / (1024 * 1024);
  if (mb >= 1) {
    return `${mb.toFixed(1)} MB`;
  }
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

export function hydrateReleaseManifestFromPayload(
  payload: GithubReleasePayload,
): ReleaseManifestState {
  const tagName = payload.tag_name?.trim() || null;
  const releaseUrl = payload.html_url || RELEASES_URL;
  const fallbackAssets = buildFallbackAssets(tagName ?? 'latest', releaseUrl);
  const list = Array.isArray(payload.assets) ? payload.assets : [];

  const pick = (
    id: ReleaseAssetSlotId,
    ...matchers: ((lowerName: string) => boolean)[]
  ): ReleaseAssetSlot => {
    const found = matchAsset(list, matchers);
    if (!found?.name || !found.browser_download_url) {
      return fallbackAssets[id];
    }
    return {
      id,
      fileName: found.name,
      downloadUrl: found.browser_download_url,
      sizeBytes: typeof found.size === 'number' ? found.size : null,
      sha256: extractSha256(found.digest),
      available: true,
    };
  };

  return {
    source: 'github-api',
    tagName,
    publishedAt: payload.published_at ? payload.published_at.slice(0, 10) : null,
    releaseUrl,
    changelogUrl: RELEASES_ALL_URL,
    assets: {
      'macos-arm64-dmg': pick(
        'macos-arm64-dmg',
        (n) => !isCliAsset(n) && n.endsWith('.dmg') && hasArm64Arch(n) && !hasX64Arch(n),
        (n) => !isCliAsset(n) && n.endsWith('.dmg') && !hasX64Arch(n),
      ),
      'windows-x64-exe': pick(
        'windows-x64-exe',
        (n) =>
          !isCliAsset(n) &&
          n.endsWith('.exe') &&
          n.includes('setup') &&
          hasX64Arch(n) &&
          !hasArm64Arch(n),
        (n) => !isCliAsset(n) && n.endsWith('.exe') && hasX64Arch(n) && !hasArm64Arch(n),
      ),
      'windows-x64-msi': pick(
        'windows-x64-msi',
        (n) => !isCliAsset(n) && n.endsWith('.msi') && hasX64Arch(n) && !hasArm64Arch(n),
      ),
      'linux-x64-appimage': pick(
        'linux-x64-appimage',
        (n) => !isCliAsset(n) && n.endsWith('.appimage') && hasX64Arch(n) && !hasArm64Arch(n),
      ),
      'linux-x64-deb': pick(
        'linux-x64-deb',
        (n) => !isCliAsset(n) && n.endsWith('.deb') && hasX64Arch(n) && !hasArm64Arch(n),
      ),
      'linux-x64-pacman': pick(
        'linux-x64-pacman',
        (n) => !isCliAsset(n) && n.endsWith('.pkg.tar.zst') && hasX64Arch(n) && !hasArm64Arch(n),
      ),
      'linux-x64-rpm': pick(
        'linux-x64-rpm',
        (n) => !isCliAsset(n) && n.endsWith('.rpm') && hasX64Arch(n) && !hasArm64Arch(n),
      ),
      'linux-arm64-appimage': pick(
        'linux-arm64-appimage',
        (n) => !isCliAsset(n) && n.endsWith('.appimage') && hasArm64Arch(n) && !hasX64Arch(n),
      ),
      'linux-arm64-deb': pick(
        'linux-arm64-deb',
        (n) => !isCliAsset(n) && n.endsWith('.deb') && hasArm64Arch(n) && !hasX64Arch(n),
      ),
      'linux-arm64-pacman': pick(
        'linux-arm64-pacman',
        (n) => !isCliAsset(n) && n.endsWith('.pkg.tar.zst') && hasArm64Arch(n) && !hasX64Arch(n),
      ),
      'linux-arm64-rpm': pick(
        'linux-arm64-rpm',
        (n) => !isCliAsset(n) && n.endsWith('.rpm') && hasArm64Arch(n) && !hasX64Arch(n),
      ),
      'android-arm64-apk': pick(
        'android-arm64-apk',
        (n) => !isCliAsset(n) && n.endsWith('.apk') && hasArm64Arch(n) && !hasX64Arch(n),
        (n) => !isCliAsset(n) && n.endsWith('.apk') && !hasX64Arch(n),
      ),
      'ios-arm64-ipa': pick(
        'ios-arm64-ipa',
        (n) => !isCliAsset(n) && n.endsWith('.ipa') && !n.includes('unsigned'),
        (n) => !isCliAsset(n) && n.endsWith('.ipa'),
      ),
      'cli-macos-arm64': pick(
        'cli-macos-arm64',
        (n) =>
          isCliAsset(n) &&
          n.endsWith('.tar.gz') &&
          (n.includes('macos') || n.includes('darwin')) &&
          hasArm64Arch(n) &&
          !hasX64Arch(n),
      ),
      'cli-windows-x64': pick(
        'cli-windows-x64',
        (n) =>
          isCliAsset(n) &&
          n.endsWith('.zip') &&
          (n.includes('windows') || n.includes('win')) &&
          hasX64Arch(n) &&
          !hasArm64Arch(n),
      ),
      'cli-linux-x64': pick(
        'cli-linux-x64',
        (n) =>
          isCliAsset(n) &&
          n.endsWith('.tar.gz') &&
          n.includes('linux') &&
          hasX64Arch(n) &&
          !hasArm64Arch(n),
      ),
      'cli-linux-arm64': pick(
        'cli-linux-arm64',
        (n) =>
          isCliAsset(n) &&
          n.endsWith('.tar.gz') &&
          n.includes('linux') &&
          hasArm64Arch(n) &&
          !hasX64Arch(n),
      ),
      checksums: pick(
        'checksums',
        (n) => n === 'sha256sums.txt',
        (n) => n.includes('sha256') && n.endsWith('.txt'),
      ),
    },
  };
}

export async function fetchLatestReleaseManifest(
  signal?: AbortSignal,
): Promise<ReleaseManifestState | null> {
  const headers = {
    Accept: 'application/vnd.github+json',
  };

  try {
    const response = await fetch(RELEASES_API_URL, { headers, signal });
    if (response.ok) {
      const payload = (await response.json()) as GithubReleasePayload;
      if (payload && typeof payload === 'object' && !payload.draft && payload.tag_name) {
        return hydrateReleaseManifestFromPayload(payload);
      }
    }

    // 仅存在 Pre-release 时 /releases/latest 返回 404，自动回退拉取最新非草稿发行版。
    const listResponse = await fetch(RELEASES_LIST_API_URL, { headers, signal });
    if (!listResponse.ok) {
      return null;
    }
    const list = (await listResponse.json()) as unknown;
    if (!Array.isArray(list)) {
      return null;
    }
    const latest = list.find(
      (item): item is GithubReleasePayload =>
        Boolean(item) &&
        typeof item === 'object' &&
        !(item as GithubReleasePayload).draft &&
        Boolean((item as GithubReleasePayload).tag_name),
    );
    if (!latest) {
      return null;
    }
    return hydrateReleaseManifestFromPayload(latest);
  } catch {
    return null;
  }
}

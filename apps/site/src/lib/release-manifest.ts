/**
 * GitHub Releases 下载与升级清单模型：
 * - 默认提供零死链的静态 GitHub Releases 占位清单（含资产命名模板与 SHA-256 校验槽位）；
 * - 浏览器端按需静默探测 GitHub Releases API，若存在已发布版本则自动水合真实版本号、资产直链、体积与发布日期；
 * - 若离线、404 或限流，则静默保留静态占位清单，绝不阻塞页面或产生控制台报错。
 */
import {
  RELEASES_ALL_URL,
  RELEASES_API_URL,
  RELEASES_LIST_API_URL,
  RELEASES_URL,
} from './site-data';

export type ReleaseAssetSlotId =
  'macos' | 'android' | 'ios' | 'windows' | 'linux' | 'cli' | 'checksums';

export interface ReleaseAssetSlot {
  id: ReleaseAssetSlotId;
  fileName: string;
  downloadUrl: string;
  sizeBytes: number | null;
  sha256: string | null;
}

export interface ReleaseManifestState {
  source: 'fallback' | 'github-api';
  tagName: string | null;
  publishedAt: string | null;
  releaseUrl: string;
  changelogUrl: string;
  assets: Record<ReleaseAssetSlotId, ReleaseAssetSlot>;
}

interface GithubReleaseAsset {
  name?: string;
  browser_download_url?: string;
  size?: number;
  digest?: string | null;
}

interface GithubReleasePayload {
  tag_name?: string;
  published_at?: string;
  html_url?: string;
  draft?: boolean;
  prerelease?: boolean;
  assets?: GithubReleaseAsset[];
}

export function createFallbackReleaseManifest(): ReleaseManifestState {
  return {
    source: 'fallback',
    tagName: null,
    publishedAt: null,
    releaseUrl: RELEASES_URL,
    changelogUrl: RELEASES_ALL_URL,
    assets: {
      macos: {
        id: 'macos',
        fileName: 'MM3A-Studio-latest-aarch64.dmg',
        downloadUrl: RELEASES_URL,
        sizeBytes: null,
        sha256: null,
      },
      android: {
        id: 'android',
        fileName: 'MM3A-Studio-latest-arm64-v8a.apk',
        downloadUrl: RELEASES_URL,
        sizeBytes: null,
        sha256: null,
      },
      ios: {
        id: 'ios',
        fileName: 'MM3A-Studio-latest-ios-unsigned.ipa',
        downloadUrl: RELEASES_URL,
        sizeBytes: null,
        sha256: null,
      },
      windows: {
        id: 'windows',
        fileName: 'MM3A-Studio-latest-x64-setup.exe / .msi',
        downloadUrl: RELEASES_URL,
        sizeBytes: null,
        sha256: null,
      },
      linux: {
        id: 'linux',
        fileName: 'MM3A-Studio-latest-amd64.AppImage / .deb',
        downloadUrl: RELEASES_URL,
        sizeBytes: null,
        sha256: null,
      },
      cli: {
        id: 'cli',
        fileName: 'mm3a-cli-latest-binaries.tar.gz',
        downloadUrl: RELEASES_URL,
        sizeBytes: null,
        sha256: null,
      },
      checksums: {
        id: 'checksums',
        fileName: 'SHA256SUMS.txt',
        downloadUrl: RELEASES_URL,
        sizeBytes: null,
        sha256: null,
      },
    },
  };
}

function matchAsset(
  assets: readonly GithubReleaseAsset[],
  matcher: (lowerName: string) => boolean,
): GithubReleaseAsset | undefined {
  return assets.find((item) => {
    if (!item.name || !item.browser_download_url) {
      return false;
    }
    return matcher(item.name.toLowerCase());
  });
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
  const base = createFallbackReleaseManifest();
  const list = Array.isArray(payload.assets) ? payload.assets : [];
  const releaseUrl = payload.html_url || RELEASES_URL;

  const pick = (
    id: ReleaseAssetSlotId,
    matcher: (lowerName: string) => boolean,
  ): ReleaseAssetSlot => {
    const found = matchAsset(list, matcher);
    if (!found?.name || !found.browser_download_url) {
      return { ...base.assets[id], downloadUrl: releaseUrl };
    }
    return {
      id,
      fileName: found.name,
      downloadUrl: found.browser_download_url,
      sizeBytes: typeof found.size === 'number' ? found.size : null,
      sha256: extractSha256(found.digest),
    };
  };

  return {
    source: 'github-api',
    tagName: payload.tag_name ?? null,
    publishedAt: payload.published_at ? payload.published_at.slice(0, 10) : null,
    releaseUrl,
    changelogUrl: RELEASES_ALL_URL,
    assets: {
      macos: pick('macos', (n) => n.endsWith('.dmg')),
      android: pick('android', (n) => n.endsWith('.apk')),
      ios: pick('ios', (n) => n.endsWith('.ipa')),
      windows: pick('windows', (n) => n.endsWith('.msi') || n.endsWith('.exe')),
      linux: pick(
        'linux',
        (n) => n.endsWith('.appimage') || n.endsWith('.deb') || n.endsWith('.rpm'),
      ),
      cli: pick('cli', (n) => n.includes('cli') && (n.endsWith('.tar.gz') || n.endsWith('.zip'))),
      checksums: pick('checksums', (n) => n.includes('sha256') && n.endsWith('.txt')),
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

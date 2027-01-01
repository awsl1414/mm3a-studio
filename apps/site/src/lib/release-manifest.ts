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

export type ReleaseChannel = 'stable' | 'preview';

export interface ReleaseManifestState {
  source: 'fallback' | 'github-api';
  channel: ReleaseChannel;
  tagName: string | null;
  publishedAt: string | null;
  releaseUrl: string;
  changelogUrl: string;
  assets: Record<ReleaseAssetSlotId, ReleaseAssetSlot>;
}

export interface DualChannelReleaseState {
  source: 'fallback' | 'github-api';
  stable: ReleaseManifestState | null;
  preview: ReleaseManifestState | null;
  defaultChannel: ReleaseChannel;
  hasNewerPreview: boolean;
}

export interface ParsedSemver {
  major: number;
  minor: number;
  patch: number;
  prerelease: readonly string[];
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

const STABLE_TAG_RE = /^v(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)$/;
const PREVIEW_TAG_RE = /^v(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)-rc\.(?:[1-9]\d*)$/;
const SEMVER_RE =
  /^v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/;
const NUMERIC_IDENT_RE = /^\d+$/;

export function parseSemver(input: string): ParsedSemver | null {
  const match = SEMVER_RE.exec(input.trim());
  if (!match) {
    return null;
  }
  const prerelease = match[4] ? match[4].split('.') : [];
  // SemVer 2.0.0 禁止纯数字预发布标识符带前导零
  if (prerelease.some((id) => NUMERIC_IDENT_RE.test(id) && id.length > 1 && id.startsWith('0'))) {
    return null;
  }
  return {
    major: Number(match[1]),
    minor: Number(match[2]),
    patch: Number(match[3]),
    prerelease,
  };
}

export function compareSemver(a: string, b: string): number {
  const pa = parseSemver(a);
  const pb = parseSemver(b);
  if (!pa && !pb) {
    return 0;
  }
  if (!pa) {
    return -1;
  }
  if (!pb) {
    return 1;
  }
  if (pa.major !== pb.major) {
    return pa.major < pb.major ? -1 : 1;
  }
  if (pa.minor !== pb.minor) {
    return pa.minor < pb.minor ? -1 : 1;
  }
  if (pa.patch !== pb.patch) {
    return pa.patch < pb.patch ? -1 : 1;
  }
  const aPre = pa.prerelease;
  const bPre = pb.prerelease;
  if (aPre.length === 0 && bPre.length === 0) {
    return 0;
  }
  if (aPre.length === 0) {
    return 1;
  }
  if (bPre.length === 0) {
    return -1;
  }
  const len = Math.min(aPre.length, bPre.length);
  for (let i = 0; i < len; i++) {
    const idA = aPre[i] ?? '';
    const idB = bPre[i] ?? '';
    if (idA === idB) {
      continue;
    }
    const numA = NUMERIC_IDENT_RE.test(idA);
    const numB = NUMERIC_IDENT_RE.test(idB);
    if (numA && numB) {
      return Number(idA) < Number(idB) ? -1 : 1;
    }
    if (numA !== numB) {
      return numA ? -1 : 1;
    }
    return idA < idB ? -1 : 1;
  }
  if (aPre.length === bPre.length) {
    return 0;
  }
  return aPre.length < bPre.length ? -1 : 1;
}

export function isStableReleaseTag(tag: string | null | undefined): boolean {
  return typeof tag === 'string' && STABLE_TAG_RE.test(tag.trim());
}

export function isPreviewReleaseTag(tag: string | null | undefined): boolean {
  return typeof tag === 'string' && PREVIEW_TAG_RE.test(tag.trim());
}

export function createFallbackReleaseManifest(tag = 'latest'): ReleaseManifestState {
  return {
    source: 'fallback',
    channel: 'stable',
    tagName: null,
    publishedAt: null,
    releaseUrl: RELEASES_URL,
    changelogUrl: RELEASES_ALL_URL,
    assets: buildFallbackAssets(tag, RELEASES_URL),
  };
}

export function createFallbackDualChannelState(): DualChannelReleaseState {
  return {
    source: 'fallback',
    stable: null,
    preview: null,
    defaultChannel: 'stable',
    hasNewerPreview: false,
  };
}

export function getActiveReleaseManifest(
  state: DualChannelReleaseState,
  channel: ReleaseChannel,
): ReleaseManifestState {
  if (channel === 'preview' && state.preview) {
    return state.preview;
  }
  if (channel === 'stable' && state.stable) {
    return state.stable;
  }
  return state.stable ?? state.preview ?? createFallbackReleaseManifest();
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
  channelOverride?: ReleaseChannel,
): ReleaseManifestState {
  const tagName = payload.tag_name?.trim() || null;
  const channel: ReleaseChannel =
    channelOverride ?? (payload.prerelease || isPreviewReleaseTag(tagName) ? 'preview' : 'stable');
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
    channel,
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

function pickHighestRelease(
  releases: readonly GithubReleasePayload[],
  predicate: (item: GithubReleasePayload, tag: string) => boolean,
): GithubReleasePayload | null {
  let best: GithubReleasePayload | null = null;
  let bestTag = '';

  for (const item of releases) {
    if (!item || typeof item !== 'object' || item.draft) {
      continue;
    }
    const tag = item.tag_name?.trim();
    if (!tag || !predicate(item, tag)) {
      continue;
    }
    if (!best || compareSemver(tag, bestTag) > 0) {
      best = item;
      bestTag = tag;
    }
  }

  return best;
}

export function resolveDualChannelReleases(
  releases: readonly GithubReleasePayload[],
): DualChannelReleaseState {
  const bestStable = pickHighestRelease(
    releases,
    (item, tag) => !item.prerelease && isStableReleaseTag(tag),
  );
  const bestPreview = pickHighestRelease(
    releases,
    (item, tag) => Boolean(item.prerelease) && isPreviewReleaseTag(tag),
  );

  const stable = bestStable ? hydrateReleaseManifestFromPayload(bestStable, 'stable') : null;
  const preview = bestPreview ? hydrateReleaseManifestFromPayload(bestPreview, 'preview') : null;

  if (!stable && !preview) {
    return createFallbackDualChannelState();
  }

  // 仅有预览版时直接激活 preview，不展示不存在的稳定版占位链接。
  if (!stable && preview) {
    return {
      source: 'github-api',
      stable: null,
      preview,
      defaultChannel: 'preview',
      hasNewerPreview: false,
    };
  }

  const hasNewerPreview = Boolean(
    stable?.tagName && preview?.tagName && compareSemver(preview.tagName, stable.tagName) > 0,
  );

  return {
    source: 'github-api',
    stable,
    preview,
    defaultChannel: 'stable',
    hasNewerPreview,
  };
}

export async function fetchDualChannelReleases(
  signal?: AbortSignal,
): Promise<DualChannelReleaseState | null> {
  const headers = {
    Accept: 'application/vnd.github+json',
  };

  try {
    let previewCandidate: GithubReleasePayload | null = null;
    let shouldFallbackLatest = false;

    const listResponse = await fetch(RELEASES_LIST_API_URL, { headers, signal });
    if (listResponse.ok) {
      const list = (await listResponse.json()) as unknown;
      if (Array.isArray(list)) {
        const items = list as GithubReleasePayload[];
        const resolved = resolveDualChannelReleases(items);
        if (resolved.source === 'github-api' && (resolved.stable || items.length < 20)) {
          return resolved;
        }
        // 前 20 条均为预览版或无稳定版时，额外请求 /releases/latest 补齐最新稳定版。
        if (items.length >= 20 && !resolved.stable) {
          previewCandidate = pickHighestRelease(
            items,
            (item, tag) => Boolean(item.prerelease) && isPreviewReleaseTag(tag),
          );
          shouldFallbackLatest = true;
        } else {
          return null;
        }
      } else {
        shouldFallbackLatest = true;
      }
    } else {
      shouldFallbackLatest = true;
    }

    if (shouldFallbackLatest) {
      const latestResponse = await fetch(RELEASES_API_URL, { headers, signal });
      if (latestResponse.ok) {
        const payload = (await latestResponse.json()) as GithubReleasePayload;
        const candidates = previewCandidate ? [payload, previewCandidate] : [payload];
        const resolved = resolveDualChannelReleases(candidates);
        if (resolved.source === 'github-api') {
          return resolved;
        }
      }
      if (previewCandidate) {
        const resolved = resolveDualChannelReleases([previewCandidate]);
        if (resolved.source === 'github-api') {
          return resolved;
        }
      }
    }

    return null;
  } catch {
    return null;
  }
}

export async function fetchLatestReleaseManifest(
  signal?: AbortSignal,
): Promise<ReleaseManifestState | null> {
  const dual = await fetchDualChannelReleases(signal);
  if (!dual) {
    return null;
  }
  return getActiveReleaseManifest(dual, dual.defaultChannel);
}

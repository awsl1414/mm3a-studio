import {
  ALL_ASSET_SLOT_IDS,
  type DualChannelReleaseState,
  type GithubReleasePayload,
  isPreviewReleaseTag,
  pickHighestRelease,
  type ReleaseManifestState,
  resolveDualChannelReleases,
} from './release-manifest.ts';
import {
  isAllowedGithubDownloadUrl,
  isSafeAssetFileName,
  sanitizeGithubReleaseUrl,
} from './release-security.ts';
import { RELEASES_API_URL, RELEASES_LIST_API_URL } from './site-data.ts';

export const DEFAULT_RELEASE_FETCH_TIMEOUT_MS = 8_000;
export const RELEASE_CACHE_TTL_MS = 5 * 60 * 1000;
const RELEASE_CACHE_KEY = 'mm3a-site-release-cache-v1';

export type ReleaseFetchStatus =
  'hydrated' | 'cache' | 'rate-limited' | 'timeout' | 'offline' | 'aborted';

export interface ReleaseFetchResult {
  state: DualChannelReleaseState | null;
  status: ReleaseFetchStatus;
}

export interface FetchReleaseOptions {
  signal?: AbortSignal;
  timeoutMs?: number;
  bypassCache?: boolean;
}

interface CachedReleasePayload {
  expiresAt: number;
  state: DualChannelReleaseState;
}

function isValidCachedManifest(manifest: ReleaseManifestState | null): boolean {
  if (manifest === null) {
    return true;
  }
  if (sanitizeGithubReleaseUrl(manifest.releaseUrl, '') === '') {
    return false;
  }
  for (const slotId of ALL_ASSET_SLOT_IDS) {
    const slot = manifest.assets?.[slotId];
    if (!slot || !isSafeAssetFileName(slot.fileName)) {
      return false;
    }
    const urlOk = slot.available
      ? isAllowedGithubDownloadUrl(slot.downloadUrl)
      : sanitizeGithubReleaseUrl(slot.downloadUrl, '') !== '';
    if (!urlOk) {
      return false;
    }
  }
  return true;
}

function readCachedDualChannelState(now = Date.now()): DualChannelReleaseState | null {
  try {
    if (typeof globalThis.sessionStorage === 'undefined') {
      return null;
    }
    const raw = globalThis.sessionStorage.getItem(RELEASE_CACHE_KEY);
    if (!raw) {
      return null;
    }
    const parsed = JSON.parse(raw) as Partial<CachedReleasePayload>;
    if (
      typeof parsed.expiresAt !== 'number' ||
      parsed.expiresAt <= now ||
      !parsed.state ||
      parsed.state.source !== 'github-api'
    ) {
      return null;
    }
    if (
      !isValidCachedManifest(parsed.state.stable) ||
      !isValidCachedManifest(parsed.state.preview)
    ) {
      return null;
    }
    return parsed.state;
  } catch {
    return null;
  }
}

function writeCachedDualChannelState(state: DualChannelReleaseState, now = Date.now()): void {
  try {
    if (typeof globalThis.sessionStorage === 'undefined') {
      return;
    }
    const payload: CachedReleasePayload = {
      expiresAt: now + RELEASE_CACHE_TTL_MS,
      state,
    };
    globalThis.sessionStorage.setItem(RELEASE_CACHE_KEY, JSON.stringify(payload));
  } catch {
    // 隐私模式或存储受限时静默跳过缓存写入
  }
}

export function clearReleaseManifestCache(): void {
  try {
    if (typeof globalThis.sessionStorage !== 'undefined') {
      globalThis.sessionStorage.removeItem(RELEASE_CACHE_KEY);
    }
  } catch {
    // 忽略受限存储
  }
}

function isRateLimitedStatus(status: number): boolean {
  return status === 403 || status === 429;
}

function createTimedAbortController(
  outerSignal?: AbortSignal,
  timeoutMs = DEFAULT_RELEASE_FETCH_TIMEOUT_MS,
): {
  signal: AbortSignal;
  wasTimedOut: () => boolean;
  cleanup: () => void;
} {
  const controller = new AbortController();
  let timedOut = false;

  const onOuterAbort = () => {
    controller.abort(outerSignal?.reason);
  };

  if (outerSignal) {
    if (outerSignal.aborted) {
      controller.abort(outerSignal.reason);
    } else {
      outerSignal.addEventListener('abort', onOuterAbort, { once: true });
    }
  }

  const timer =
    timeoutMs > 0 && !controller.signal.aborted
      ? setTimeout(() => {
          timedOut = true;
          controller.abort(new Error('GitHub Releases request timed out'));
        }, timeoutMs)
      : null;

  return {
    signal: controller.signal,
    wasTimedOut: () => timedOut,
    cleanup: () => {
      if (timer !== null) {
        clearTimeout(timer);
      }
      if (outerSignal) {
        outerSignal.removeEventListener('abort', onOuterAbort);
      }
    },
  };
}

export async function fetchDualChannelReleasesWithStatus(
  options: FetchReleaseOptions = {},
): Promise<ReleaseFetchResult> {
  const {
    signal: outerSignal,
    timeoutMs = DEFAULT_RELEASE_FETCH_TIMEOUT_MS,
    bypassCache = false,
  } = options;

  if (!bypassCache) {
    const cached = readCachedDualChannelState();
    if (cached) {
      return { state: cached, status: 'cache' };
    }
  }

  if (outerSignal?.aborted) {
    return { state: null, status: 'aborted' };
  }

  const headers = {
    Accept: 'application/vnd.github+json',
  };

  const timed = createTimedAbortController(outerSignal, timeoutMs);

  try {
    let previewCandidate: GithubReleasePayload | null = null;
    let shouldFallbackLatest = false;

    const listResponse = await fetch(RELEASES_LIST_API_URL, { headers, signal: timed.signal });
    if (isRateLimitedStatus(listResponse.status)) {
      return { state: null, status: 'rate-limited' };
    }

    if (listResponse.ok) {
      const list = (await listResponse.json()) as unknown;
      if (Array.isArray(list)) {
        const items = list as GithubReleasePayload[];
        const resolved = resolveDualChannelReleases(items);
        if (resolved.source === 'github-api' && (resolved.stable || items.length < 20)) {
          writeCachedDualChannelState(resolved);
          return { state: resolved, status: 'hydrated' };
        }
        // 前 20 条均为预览版或无稳定版时，额外请求 /releases/latest 补齐最新稳定版。
        if (items.length >= 20 && !resolved.stable) {
          previewCandidate = pickHighestRelease(
            items,
            (item, tag) => Boolean(item.prerelease) && isPreviewReleaseTag(tag),
          );
          shouldFallbackLatest = true;
        } else {
          return { state: null, status: 'offline' };
        }
      } else {
        shouldFallbackLatest = true;
      }
    } else {
      shouldFallbackLatest = true;
    }

    if (shouldFallbackLatest) {
      const latestResponse = await fetch(RELEASES_API_URL, { headers, signal: timed.signal });
      if (isRateLimitedStatus(latestResponse.status)) {
        if (previewCandidate) {
          const resolved = resolveDualChannelReleases([previewCandidate]);
          if (resolved.source === 'github-api') {
            writeCachedDualChannelState(resolved);
            return { state: resolved, status: 'hydrated' };
          }
        }
        return { state: null, status: 'rate-limited' };
      }

      if (latestResponse.ok) {
        const payload = (await latestResponse.json()) as GithubReleasePayload;
        const candidates = previewCandidate ? [payload, previewCandidate] : [payload];
        const resolved = resolveDualChannelReleases(candidates);
        if (resolved.source === 'github-api') {
          writeCachedDualChannelState(resolved);
          return { state: resolved, status: 'hydrated' };
        }
      }
      if (previewCandidate) {
        const resolved = resolveDualChannelReleases([previewCandidate]);
        if (resolved.source === 'github-api') {
          writeCachedDualChannelState(resolved);
          return { state: resolved, status: 'hydrated' };
        }
      }
    }

    return { state: null, status: 'offline' };
  } catch {
    if (outerSignal?.aborted) {
      return { state: null, status: 'aborted' };
    }
    if (timed.wasTimedOut()) {
      return { state: null, status: 'timeout' };
    }
    return { state: null, status: 'offline' };
  } finally {
    timed.cleanup();
  }
}

export async function fetchDualChannelReleases(
  signal?: AbortSignal,
  options?: Omit<FetchReleaseOptions, 'signal'>,
): Promise<DualChannelReleaseState | null> {
  const result = await fetchDualChannelReleasesWithStatus({
    signal,
    ...options,
  });
  return result.state;
}

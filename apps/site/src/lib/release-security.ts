import { RELEASES_URL } from './site-data.ts';

const SAFE_ASSET_FILENAME_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,254}$/;
const GITHUB_ALLOWED_ORIGIN = 'https://github.com';
const GITHUB_RELEASES_PATH_PREFIX = '/awsl1414/mm3a-studio/releases/';
const GITHUB_DOWNLOAD_PATH_PREFIX = '/awsl1414/mm3a-studio/releases/download/';

function hasPathTraversal(pathname: string): boolean {
  if (pathname.includes('\\') || pathname.includes('..')) {
    return true;
  }
  try {
    const decoded = decodeURIComponent(pathname);
    return decoded.includes('\\') || /(?:^|\/)\.\.(?:\/|$)/.test(decoded);
  } catch {
    return true;
  }
}

export function isSafeAssetFileName(name: string | null | undefined): name is string {
  if (typeof name !== 'string') {
    return false;
  }
  const trimmed = name.trim();
  if (!SAFE_ASSET_FILENAME_RE.test(trimmed)) {
    return false;
  }
  return !trimmed.includes('..');
}

export function isAllowedGithubDownloadUrl(raw: string | null | undefined): boolean {
  if (typeof raw !== 'string' || !raw.trim()) {
    return false;
  }
  try {
    const url = new URL(raw.trim());
    if (
      url.protocol !== 'https:' ||
      url.origin !== GITHUB_ALLOWED_ORIGIN ||
      url.username !== '' ||
      url.password !== ''
    ) {
      return false;
    }
    if (hasPathTraversal(url.pathname)) {
      return false;
    }
    if (!url.pathname.startsWith(GITHUB_DOWNLOAD_PATH_PREFIX)) {
      return false;
    }
    const remainder = url.pathname.slice(GITHUB_DOWNLOAD_PATH_PREFIX.length);
    return remainder.includes('/') && !remainder.endsWith('/');
  } catch {
    return false;
  }
}

export function sanitizeGithubReleaseUrl(
  raw: string | null | undefined,
  fallback = RELEASES_URL,
): string {
  if (typeof raw !== 'string' || !raw.trim()) {
    return fallback;
  }
  try {
    const url = new URL(raw.trim());
    if (
      url.protocol !== 'https:' ||
      url.origin !== GITHUB_ALLOWED_ORIGIN ||
      url.username !== '' ||
      url.password !== ''
    ) {
      return fallback;
    }
    if (hasPathTraversal(url.pathname)) {
      return fallback;
    }
    if (!url.pathname.startsWith(GITHUB_RELEASES_PATH_PREFIX)) {
      return fallback;
    }
    return url.href;
  } catch {
    return fallback;
  }
}

export function shellQuotePosix(arg: string): string {
  return `'${arg.replace(/'/g, "'\\''")}'`;
}

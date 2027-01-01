import { type CommandError, isCommandError } from './types';

export type InitialPlatformOs = 'macos' | 'windows' | 'linux' | 'unknown';

export interface NavigatorPlatformSource {
  userAgent?: string;
  userAgentData?: { platform?: string };
}

/**
 * 仅在原生 Tauri 宿主环境下同步推断初始操作系统（普通浏览器与 Headless Chromium 恒返回 `'unknown'`，
 * 避免污染跨视图零跳变几何基线）；仅使用非弃用 `userAgentData.platform` 与 `userAgent`，首份 Rust 快照返回后以宿主真值覆盖。
 */
export function inferInitialPlatformOs(
  nav: NavigatorPlatformSource | undefined,
  tauriRuntime: boolean,
): InitialPlatformOs {
  if (!tauriRuntime || !nav) {
    return 'unknown';
  }
  const raw = `${nav.userAgentData?.platform ?? ''} ${nav.userAgent ?? ''}`.toLowerCase().trim();
  if (!raw || /\b(?:iphone|ipad|ipod|android)\b/.test(raw)) {
    return 'unknown';
  }
  if (/(?:macos|macintosh|mac os x|darwin|\bmac\b)/.test(raw)) {
    return 'macos';
  }
  if (/(?:windows|win64|win32|\bwin\b)/.test(raw)) {
    return 'windows';
  }
  if (/\blinux\b/.test(raw)) {
    return 'linux';
  }
  return 'unknown';
}

export function normalizeCommandError(err: unknown): CommandError {
  if (isCommandError(err)) {
    return err;
  }
  if (typeof err === 'string' && err.trim().length > 0) {
    try {
      const parsed: unknown = JSON.parse(err);
      if (isCommandError(parsed)) {
        return parsed;
      }
    } catch {
      // 保留原始文本消息。
    }
    return {
      code: 'INTERNAL_ERROR',
      message: err,
      recoverable: true,
    };
  }
  if (err instanceof Error) {
    return {
      code: 'INTERNAL_ERROR',
      message: err.message || 'Unknown IPC error',
      recoverable: true,
    };
  }
  return {
    code: 'INTERNAL_ERROR',
    message: 'Backend IPC command invocation failed',
    recoverable: true,
  };
}

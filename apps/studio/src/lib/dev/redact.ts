import { isCommandError } from '../types';

export const REDACTED_PLACEHOLDER = '[REDACTED]';

export interface RedactOptions {
  maxDepth?: number;
  maxStringLength?: number;
  maxArrayLength?: number;
  maxObjectKeys?: number;
}

const DEFAULT_MAX_DEPTH = 8;
const DEFAULT_MAX_STRING_LENGTH = 512;
const DEFAULT_MAX_ARRAY_LENGTH = 50;
const DEFAULT_MAX_OBJECT_KEYS = 100;

const ALWAYS_SENSITIVE_EXACT_KEYS = new Set<string>([
  'secret',
  'password',
  'token',
  'authorization',
  'accesstoken',
  'refreshtoken',
  'access_token',
  'refresh_token',
  'idtoken',
  'id_token',
  'apikey',
  'api_key',
  'cookie',
  'set-cookie',
]);

const SENSITIVE_SUFFIX_PATTERN = /(secret|password|token)$/i;

/**
 * 判断字段名是否为敏感凭据键。
 * `code` 作为独立键默认视为验证码/授权码进行脱敏；仅在父对象为合法 `CommandError`
 * （拥有强类型 `ErrorCode`、消息与 `recoverable` 标志）时保留错误码语义。
 */
export function isSensitiveKey(key: string, parentObj?: Record<string, unknown>): boolean {
  const normalized = key.trim().toLowerCase();
  if (!normalized) return false;
  if (ALWAYS_SENSITIVE_EXACT_KEYS.has(normalized)) {
    return true;
  }
  if (normalized === 'code') {
    if (parentObj && isCommandError(parentObj)) {
      return false;
    }
    return true;
  }
  return SENSITIVE_SUFFIX_PATTERN.test(normalized);
}

function truncateString(value: string, maxStringLength: number): string {
  if (value.length <= maxStringLength) {
    return value;
  }
  return `${value.slice(0, maxStringLength)}...[truncated ${value.length} chars]`;
}

function redactInner(
  value: unknown,
  opts: Required<RedactOptions>,
  depth: number,
  seen: WeakSet<object>,
): unknown {
  if (value === null || value === undefined) {
    return value;
  }
  if (typeof value === 'boolean') {
    return value;
  }
  if (typeof value === 'number') {
    return Number.isFinite(value) ? value : String(value);
  }
  if (typeof value === 'bigint') {
    return value.toString();
  }
  if (typeof value === 'string') {
    return truncateString(value, opts.maxStringLength);
  }
  if (typeof value === 'function') {
    return '[Function]';
  }
  if (typeof value === 'symbol') {
    return value.toString();
  }

  if (value instanceof Date) {
    return Number.isNaN(value.getTime()) ? 'Invalid Date' : value.toISOString();
  }
  if (value instanceof ArrayBuffer) {
    return `[ArrayBuffer ${value.byteLength} bytes]`;
  }
  if (ArrayBuffer.isView(value)) {
    return `[Binary ${value.byteLength} bytes]`;
  }

  if (depth >= opts.maxDepth) {
    return '[MaxDepth]';
  }

  if (typeof value !== 'object') {
    return String(value);
  }

  if (seen.has(value)) {
    return '[Circular]';
  }
  seen.add(value);

  try {
    if (value instanceof Error) {
      return {
        name: value.name,
        message: truncateString(value.message, opts.maxStringLength),
        ...(value.stack ? { stack: truncateString(value.stack, opts.maxStringLength) } : {}),
      };
    }

    if (Array.isArray(value)) {
      const limit = Math.min(value.length, opts.maxArrayLength);
      const out: unknown[] = [];
      for (let i = 0; i < limit; i++) {
        out.push(redactInner(value[i], opts, depth + 1, seen));
      }
      if (value.length > opts.maxArrayLength) {
        out.push(`[+${value.length - opts.maxArrayLength} more items]`);
      }
      return out;
    }

    if (value instanceof Map) {
      const entries = [...value.entries()];
      const limit = Math.min(entries.length, opts.maxArrayLength);
      const out: Array<[unknown, unknown]> = [];
      for (let i = 0; i < limit; i++) {
        const [k, v] = entries[i];
        const keyStr = typeof k === 'string' ? k : String(k);
        out.push([
          truncateString(keyStr, opts.maxStringLength),
          isSensitiveKey(keyStr) ? REDACTED_PLACEHOLDER : redactInner(v, opts, depth + 1, seen),
        ]);
      }
      return out;
    }

    if (value instanceof Set) {
      const items = [...value.values()];
      const limit = Math.min(items.length, opts.maxArrayLength);
      const out: unknown[] = [];
      for (let i = 0; i < limit; i++) {
        out.push(redactInner(items[i], opts, depth + 1, seen));
      }
      if (items.length > opts.maxArrayLength) {
        out.push(`[+${items.length - opts.maxArrayLength} more items]`);
      }
      return out;
    }

    const record = value as Record<string, unknown>;
    const keys = Object.keys(record);
    const limit = Math.min(keys.length, opts.maxObjectKeys);
    const out: Record<string, unknown> = {};
    for (let i = 0; i < limit; i++) {
      const key = keys[i];
      if (isSensitiveKey(key, record)) {
        out[key] = REDACTED_PLACEHOLDER;
      } else {
        out[key] = redactInner(record[key], opts, depth + 1, seen);
      }
    }
    if (keys.length > opts.maxObjectKeys) {
      out.__truncatedKeys = keys.length - opts.maxObjectKeys;
    }
    return out;
  } finally {
    seen.delete(value);
  }
}

/**
 * 递归脱敏并安全截断任意负载，确保调试追踪、错误日志与 `window.__MM3A_DEV__.getState()`
 * 既可安全 `JSON.stringify`，又绝不泄露明文密码、验证码或 Token。
 */
export function redactValue(value: unknown, options?: RedactOptions): unknown {
  const resolved: Required<RedactOptions> = {
    maxDepth: Math.max(1, options?.maxDepth ?? DEFAULT_MAX_DEPTH),
    maxStringLength: Math.max(16, options?.maxStringLength ?? DEFAULT_MAX_STRING_LENGTH),
    maxArrayLength: Math.max(1, options?.maxArrayLength ?? DEFAULT_MAX_ARRAY_LENGTH),
    maxObjectKeys: Math.max(1, options?.maxObjectKeys ?? DEFAULT_MAX_OBJECT_KEYS),
  };
  return redactInner(value, resolved, 0, new WeakSet<object>());
}

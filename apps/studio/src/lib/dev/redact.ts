export const REDACTED_PLACEHOLDER = '[REDACTED]';
export const MAX_REDACTION_DEPTH = 32;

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
  'passwd',
  'code',
  'token',
  'authorization',
  'accesstoken',
  'access_token',
  'refreshtoken',
  'refresh_token',
  'clientsecret',
  'client_secret',
  'idtoken',
  'id_token',
  'apikey',
  'api_key',
  'authtoken',
  'auth_token',
  'bearer',
  'credential',
  'credentials',
  'privatekey',
  'private_key',
  'cookie',
  'set-cookie',
  'otp',
  'pin',
  'verifycode',
  'verify_code',
  'emailcode',
  'email_code',
]);

const SAFE_DIAGNOSTIC_CODE_KEYS = new Set<string>([
  'errorcode',
  'error_code',
  'statuscode',
  'status_code',
  'exitcode',
  'exit_code',
  'apicode',
  'api_code',
  'avatarerrorcode',
  'avatar_error_code',
  'activesourcecode',
  'active_source_code',
  'btstatecode',
  'bt_state_code',
  'btcodeccode',
  'bt_codec_code',
]);

const SENSITIVE_KEY_PATTERN =
  /(?:api[_-]?key|private[_-]?key|secret|password|passwd|token|authorization|bearer|credential)/i;
const SENSITIVE_SUFFIX_PATTERN = /(secret|password|passwd|token|code)$/i;
const STRUCTURED_ERROR_CODE_PATTERN = /^[A-Z][A-Z0-9_]{2,}$/;

export interface SecretPatternSpec {
  id: string;
  regex: RegExp;
}

export const SECRET_TEXT_PATTERNS: readonly SecretPatternSpec[] = [
  { id: 'bearer-header', regex: /\bBearer\s+[^\s'",;\]}]+/gi },
  { id: 'openai-proj-key', regex: /\bsk-proj-[A-Za-z0-9_-]{6,}/g },
  { id: 'anthropic-key', regex: /\bsk-ant-[A-Za-z0-9_-]{6,}/g },
  { id: 'openai-legacy-key', regex: /\bsk-[A-Za-z0-9_-]{6,}/g },
  { id: 'google-api-key', regex: /\bAIzaSy[A-Za-z0-9_-]{6,}/g },
  { id: 'github-pat', regex: /\bgh[pousr]_[A-Za-z0-9]{10,}/g },
];

function isStructuredErrorCodeEntry(
  normalizedKey: string,
  parentObj: Record<string, unknown> | undefined,
): boolean {
  if (!parentObj || normalizedKey !== 'code') {
    return false;
  }
  return (
    typeof parentObj.code === 'string' &&
    typeof parentObj.message === 'string' &&
    STRUCTURED_ERROR_CODE_PATTERN.test(parentObj.code)
  );
}

/**
 * 判断字段名是否为敏感凭据键。
 * `code` 作为独立键默认视为验证码/授权码脱敏；仅在父对象满足结构化错误码契约时保留。
 */
export function isSensitiveKey(key: string, parentObj?: Record<string, unknown>): boolean {
  const normalized = key.trim().toLowerCase();
  if (!normalized) return false;
  if (isStructuredErrorCodeEntry(normalized, parentObj)) {
    return false;
  }
  if (ALWAYS_SENSITIVE_EXACT_KEYS.has(normalized)) {
    return true;
  }
  if (SAFE_DIAGNOSTIC_CODE_KEYS.has(normalized)) {
    return false;
  }
  if (SENSITIVE_KEY_PATTERN.test(normalized)) {
    return true;
  }
  return SENSITIVE_SUFFIX_PATTERN.test(normalized);
}

/** 清洗字符串内嵌的明文凭据前缀（Bearer / sk-* / AIzaSy* / ghp_*），确保响应永不回传明文密钥。 */
export function scrubSensitiveText(input: string): string {
  let out = input;
  for (const spec of SECRET_TEXT_PATTERNS) {
    spec.regex.lastIndex = 0;
    out = out.replace(spec.regex, REDACTED_PLACEHOLDER);
  }
  return out;
}

/** 轻量递归脱敏（无长度截断，供 Vite Dev Bridge JSON 序列化与 diff 复用）。 */
export function redactSensitive(
  value: unknown,
  seen: WeakSet<object> = new WeakSet(),
  depth = 0,
): unknown {
  if (depth > MAX_REDACTION_DEPTH) {
    return '[MAX_DEPTH]';
  }
  if (typeof value === 'string') {
    return scrubSensitiveText(value);
  }
  if (value === null || typeof value !== 'object') {
    return value;
  }
  if (seen.has(value)) {
    return '[CIRCULAR]';
  }
  seen.add(value);
  try {
    if (Array.isArray(value)) {
      return value.map((item) => redactSensitive(item, seen, depth + 1));
    }
    const record = value as Record<string, unknown>;
    const out: Record<string, unknown> = {};
    for (const [key, entry] of Object.entries(record)) {
      out[key] = isSensitiveKey(key, record)
        ? REDACTED_PLACEHOLDER
        : redactSensitive(entry, seen, depth + 1);
    }
    return out;
  } finally {
    seen.delete(value);
  }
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
  if (value === null || value === undefined || typeof value === 'boolean') {
    return value;
  }
  if (typeof value === 'number') {
    return Number.isFinite(value) ? value : String(value);
  }
  if (typeof value === 'bigint' || typeof value === 'symbol') {
    return value.toString();
  }
  if (typeof value === 'string') {
    return truncateString(scrubSensitiveText(value), opts.maxStringLength);
  }
  if (typeof value === 'function') {
    return '[Function]';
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
        message: truncateString(scrubSensitiveText(value.message), opts.maxStringLength),
        ...(value.stack
          ? { stack: truncateString(scrubSensitiveText(value.stack), opts.maxStringLength) }
          : {}),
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
          truncateString(scrubSensitiveText(keyStr), opts.maxStringLength),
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
 * 既可安全 `JSON.stringify`，又绝不泄露明文密码、验证码、密钥前缀或 Token。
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

import { readFile } from 'node:fs/promises';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { resolve } from 'node:path';
import type { Plugin } from 'vite';

export const DEV_BRIDGE_PREFIX = '/__mm3a_dev';
export const DEV_DEBUG_PREFIX = '/__mm3a_debug';
export const DEV_BRIDGE_SERVICE = 'mm3a-studio-dev-bridge';
export const DEV_BRIDGE_VERSION = '1.0.0';
export const DEFAULT_MAX_EVENTS = 500;
export const DEFAULT_MAX_BODY_BYTES = 256 * 1024;
export const DEFAULT_EVENTS_LIMIT = 100;
export const MAX_REDACTION_DEPTH = 32;
export const MAX_SNAPSHOT_HISTORY = 20;
export const MAX_PENDING_COMMANDS = 100;
export const DEFAULT_MAX_DIFF_ENTRIES = 200;
export const BOOT_HINT_STORAGE_KEY = 'mm3a-studio:boot-hint';
export const REDACTED_VALUE = '[REDACTED]';

const VALID_WINDOWS = new Set(['main', 'popover', 'mascot']);
const VALID_EVENT_KINDS = new Set(['ipc', 'event', 'console', 'error']);

const EXACT_REDACTED_KEYS = new Set([
  'secret',
  'password',
  'passwd',
  'code',
  'token',
  'authorization',
  'access_token',
  'accesstoken',
  'refresh_token',
  'refreshtoken',
  'client_secret',
  'clientsecret',
  'id_token',
  'idtoken',
  'api_key',
  'apikey',
  'auth_token',
  'authtoken',
  'bearer',
  'credential',
  'credentials',
  'private_key',
  'privatekey',
  'cookie',
  'set-cookie',
  'otp',
  'pin',
  'verifycode',
  'verify_code',
  'emailcode',
  'email_code',
]);

const SAFE_DIAGNOSTIC_CODE_KEYS = new Set([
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

interface SecretPatternSpec {
  id: string;
  regex: RegExp;
}

const SECRET_TEXT_PATTERNS: readonly SecretPatternSpec[] = [
  { id: 'bearer-header', regex: /\bBearer\s+[^\s'",;\]}]+/gi },
  { id: 'openai-proj-key', regex: /\bsk-proj-[A-Za-z0-9_-]{6,}/g },
  { id: 'anthropic-key', regex: /\bsk-ant-[A-Za-z0-9_-]{6,}/g },
  { id: 'openai-legacy-key', regex: /\bsk-[A-Za-z0-9_-]{6,}/g },
  { id: 'google-api-key', regex: /\bAIzaSy[A-Za-z0-9_-]{6,}/g },
  { id: 'github-pat', regex: /\bgh[pousr]_[A-Za-z0-9]{10,}/g },
];

export const DEV_LAB_SCENARIO_PRESETS: Readonly<Record<string, Readonly<Record<string, unknown>>>> =
  {
    'v2full-18band': {
      track: 'V2Full',
      transportMode: 'usb',
      online: true,
      peqBandCount: 18,
    },
    'ios-mobile': {
      track: 'V2Full',
      transportMode: 'ble',
      online: true,
      platformOverride: 'ios-mobile',
    },
    'android-mobile': {
      track: 'V2Full',
      transportMode: 'ble',
      online: true,
      platformOverride: 'android-mobile',
    },
    'christmas-egg': {
      track: 'V2Full',
      online: true,
      festivalId: 'christmas',
      clockPresetId: 'christmas',
      ambientEffect: 'festive-seasonal',
      ambientIntensity: 'vivid',
    },
    'ota-hold-5s': {
      track: 'V2Full',
      transportMode: 'ble',
      online: true,
      otaDryRunPhase: 'post_commit_hold',
    },
    'stock-125': {
      track: 'Stock125',
      transportMode: 'usb',
      online: true,
      peqBandCount: 8,
    },
    'v2-lite': {
      track: 'V2Lite',
      transportMode: 'usb',
      online: true,
      peqBandCount: 8,
    },
    'v2-debug': {
      track: 'V2Debug',
      transportMode: 'usb',
      online: true,
      peqBandCount: 18,
    },
    offline: {
      online: false,
      transportMode: 'disconnected',
    },
    'overdrive-vu': {
      track: 'V2Full',
      transportMode: 'usb',
      online: true,
      themeOverride: 'vdsf-overdrive',
      virtualVuLevel: 0.78,
      ambientEffect: 'soundwave-fireflies',
    },
  };

export const VALID_DEV_LAB_ACTIONS = new Set([
  'festival_drop',
  'fireworks',
  'mascot_departure',
  'mascot_return',
  'mascot_expression',
  'mascot_window_toggle',
  'secret_keyword',
  'vdsf_overdrive',
  'system_notification',
  'toast_stress',
  'hardware_fault',
  'ota_dry_run',
  'ai_simulate',
  'community_boundary',
  'storage_maintenance',
]);

const TRIGGER_ACTION_ALIASES: Readonly<
  Record<string, { action: string; defaultPayload?: Record<string, unknown> }>
> = {
  wake_reconnect: { action: 'hardware_fault', defaultPayload: { fault: 'wake_reconnect' } },
  flash_protection: { action: 'hardware_fault', defaultPayload: { fault: 'flash_protection' } },
  hid_collision: { action: 'hardware_fault', defaultPayload: { fault: 'hid_collision' } },
  storage_gc: { action: 'storage_maintenance', defaultPayload: { mode: 'run_gc' } },
};

const SCENARIO_PAYLOAD_KEYS = new Set([
  'track',
  'transportMode',
  'online',
  'platformOverride',
  'festivalId',
  'ambientEffect',
  'ambientIntensity',
  'virtualVuLevel',
  'otaDryRunPhase',
  'reducedMotionOverride',
  'themeOverride',
  'systemSchemeOverride',
  'peqBandCount',
  'clockPresetId',
]);

export type DevWindowKind = 'main' | 'popover' | 'mascot';
export type DevEventKind = 'ipc' | 'event' | 'console' | 'error';
export type DiffEntryKind = 'added' | 'removed' | 'changed';

export interface DevBridgeEventRecord {
  seq: number;
  windowKind: DevWindowKind;
  kind: DevEventKind;
  timestamp: string;
  data: unknown;
}

export interface DevBridgeWindowHealth {
  lastSeenAt: string;
  scenario: string | null;
  activeSection: string | null;
  errorCount: number;
  traceCount: number;
}

export interface DevBridgeStateRecord {
  updatedAt: string;
  state: unknown;
}

export interface StructuredDiffEntry {
  path: string;
  kind: DiffEntryKind;
  before?: unknown;
  after?: unknown;
}

export interface StructuredDiffSummary {
  totalChanges: number;
  added: number;
  removed: number;
  changed: number;
  truncated: boolean;
  changedPaths: string[];
  entries: StructuredDiffEntry[];
}

export interface DevDebugCommandRecord {
  id: string;
  seq: number;
  kind: 'scenario' | 'trigger';
  windowKind: DevWindowKind;
  createdAt: string;
  preset?: string | null;
  action?: string;
  payload: Record<string, unknown>;
}

export interface DevDebugInvariantCheck {
  id: string;
  status: 'PASS' | 'FAIL';
  message: string;
  details: Record<string, unknown>;
}

export interface DevDebugInvariantsReport {
  ok: boolean;
  status: 'PASS' | 'FAIL';
  source: 'runtime' | 'bridge-telemetry';
  windowKind: DevWindowKind;
  checkedAt: string;
  passCount: number;
  failCount: number;
  checks: DevDebugInvariantCheck[];
}

export interface StudioDevDebugOptions {
  maxEvents?: number;
  maxBodyBytes?: number;
  contractPath?: string;
}

export type ConnectMiddleware = (
  req: IncomingMessage,
  res: ServerResponse,
  next: () => void,
) => void;

class HttpError extends Error {
  readonly statusCode: number;
  readonly code: string;

  constructor(statusCode: number, code: string, message: string) {
    super(message);
    this.statusCode = statusCode;
    this.code = code;
  }
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

const STRUCTURED_ERROR_CODE_PATTERN = /^[A-Z][A-Z0-9_]{2,}$/;

function isStructuredErrorCodeEntry(
  key: string,
  parentObj: Record<string, unknown> | undefined,
): boolean {
  if (!parentObj || key.trim().toLowerCase() !== 'code') {
    return false;
  }
  return (
    typeof parentObj.code === 'string' &&
    typeof parentObj.message === 'string' &&
    STRUCTURED_ERROR_CODE_PATTERN.test(parentObj.code)
  );
}

function shouldRedactKey(key: string, parentObj?: Record<string, unknown>): boolean {
  const normalized = key.trim().toLowerCase();
  if (!normalized) return false;
  if (isStructuredErrorCodeEntry(normalized, parentObj)) {
    return false;
  }
  if (EXACT_REDACTED_KEYS.has(normalized)) {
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
    out = out.replace(spec.regex, REDACTED_VALUE);
  }
  return out;
}

function detectSecretHitsInValue(
  value: unknown,
  path: string,
  hits: Array<{ path: string; patternId: string }>,
  seen: WeakSet<object> = new WeakSet(),
  depth = 0,
): void {
  if (hits.length >= 20 || depth > 12 || value === null || value === undefined) {
    return;
  }
  if (typeof value === 'string') {
    for (const spec of SECRET_TEXT_PATTERNS) {
      spec.regex.lastIndex = 0;
      if (spec.regex.test(value)) {
        hits.push({ path, patternId: spec.id });
      }
    }
    return;
  }
  if (typeof value !== 'object' || seen.has(value)) {
    return;
  }
  seen.add(value);
  try {
    if (Array.isArray(value)) {
      for (let i = 0; i < value.length && hits.length < 20; i += 1) {
        detectSecretHitsInValue(value[i], `${path}[${i}]`, hits, seen, depth + 1);
      }
      return;
    }
    for (const [k, v] of Object.entries(value)) {
      if (hits.length >= 20) break;
      detectSecretHitsInValue(v, path ? `${path}.${k}` : k, hits, seen, depth + 1);
    }
  } finally {
    seen.delete(value);
  }
}

function isLoopbackAddress(address: string | undefined): boolean {
  if (!address) return false;
  const normalized = address.trim().toLowerCase();
  return (
    normalized === '127.0.0.1' ||
    normalized === '::1' ||
    normalized === '::ffff:127.0.0.1' ||
    normalized === 'localhost'
  );
}

function isLoopbackHostname(hostname: string): boolean {
  const normalized = hostname
    .trim()
    .toLowerCase()
    .replace(/^\[|\]$/g, '');
  return normalized === '127.0.0.1' || normalized === 'localhost' || normalized === '::1';
}

function assertLocalRequestOrigin(req: IncomingMessage): void {
  const remoteAddress = req.socket?.remoteAddress;
  if (!isLoopbackAddress(remoteAddress)) {
    throw new HttpError(
      403,
      'FORBIDDEN_ORIGIN',
      `Dev bridge only accepts loopback requests (got ${remoteAddress ?? 'unknown'})`,
    );
  }

  const rawOrigin = req.headers.origin;
  if (rawOrigin !== undefined) {
    const originStr = Array.isArray(rawOrigin) ? rawOrigin[0] : rawOrigin;
    let originUrl: URL;
    try {
      originUrl = new URL(originStr);
    } catch {
      throw new HttpError(403, 'FORBIDDEN_ORIGIN', `Invalid Origin header: ${originStr}`);
    }
    if (
      (originUrl.protocol !== 'http:' && originUrl.protocol !== 'https:') ||
      !isLoopbackHostname(originUrl.hostname)
    ) {
      throw new HttpError(
        403,
        'FORBIDDEN_ORIGIN',
        `Cross-origin request rejected by dev bridge: ${originStr}`,
      );
    }
    const rawHost = req.headers.host;
    const hostStr = Array.isArray(rawHost) ? rawHost[0] : rawHost;
    if (hostStr && originUrl.host.toLowerCase() !== hostStr.trim().toLowerCase()) {
      throw new HttpError(
        403,
        'FORBIDDEN_ORIGIN',
        `Cross-origin host mismatch rejected by dev bridge: ${originStr}`,
      );
    }
  }
}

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
      out[key] = shouldRedactKey(key, record)
        ? REDACTED_VALUE
        : redactSensitive(entry, seen, depth + 1);
    }
    return out;
  } finally {
    seen.delete(value);
  }
}

/**
 * 计算两份脱敏快照之间的确定性结构化 JSON diff。
 * 供 Agent 快速定位场景注入或单次动作对状态树的影响路径，避免传输整棵大快照。
 */
export function computeStructuredDiff(
  before: unknown,
  after: unknown,
  options: { maxEntries?: number; maxDepth?: number } = {},
): StructuredDiffSummary {
  const maxEntries = Math.max(1, options.maxEntries ?? DEFAULT_MAX_DIFF_ENTRIES);
  const maxDepth = Math.max(1, options.maxDepth ?? 12);
  const safeBefore = redactSensitive(before);
  const safeAfter = redactSensitive(after);

  const entries: StructuredDiffEntry[] = [];
  let truncated = false;

  const pushEntry = (entry: StructuredDiffEntry): void => {
    if (entries.length >= maxEntries) {
      truncated = true;
      return;
    }
    entries.push(entry);
  };

  const walk = (left: unknown, right: unknown, currentPath: string, depth: number): void => {
    if (truncated || Object.is(left, right)) {
      return;
    }

    if (depth >= maxDepth) {
      if (JSON.stringify(left) !== JSON.stringify(right)) {
        pushEntry({ path: currentPath || '$', kind: 'changed', before: left, after: right });
      }
      return;
    }

    if (Array.isArray(left) && Array.isArray(right)) {
      const len = Math.max(left.length, right.length);
      for (let i = 0; i < len && !truncated; i += 1) {
        const itemPath = currentPath ? `${currentPath}[${i}]` : `[${i}]`;
        if (i >= left.length) {
          pushEntry({ path: itemPath, kind: 'added', after: right[i] });
        } else if (i >= right.length) {
          pushEntry({ path: itemPath, kind: 'removed', before: left[i] });
        } else {
          walk(left[i], right[i], itemPath, depth + 1);
        }
      }
      return;
    }

    if (isPlainObject(left) && isPlainObject(right)) {
      const keys = Array.from(new Set([...Object.keys(left), ...Object.keys(right)])).sort();
      for (const key of keys) {
        if (truncated) break;
        const childPath = currentPath ? `${currentPath}.${key}` : key;
        const inLeft = Object.hasOwn(left, key);
        const inRight = Object.hasOwn(right, key);
        if (!inLeft && inRight) {
          pushEntry({ path: childPath, kind: 'added', after: right[key] });
        } else if (inLeft && !inRight) {
          pushEntry({ path: childPath, kind: 'removed', before: left[key] });
        } else {
          walk(left[key], right[key], childPath, depth + 1);
        }
      }
      return;
    }

    pushEntry({ path: currentPath || '$', kind: 'changed', before: left, after: right });
  };

  walk(safeBefore, safeAfter, '', 0);

  let added = 0;
  let removed = 0;
  let changed = 0;
  for (const entry of entries) {
    if (entry.kind === 'added') added += 1;
    else if (entry.kind === 'removed') removed += 1;
    else changed += 1;
  }

  return {
    totalChanges: entries.length,
    added,
    removed,
    changed,
    truncated,
    changedPaths: entries.map((e) => e.path),
    entries,
  };
}

function sendJson(res: ServerResponse, statusCode: number, payload: unknown): void {
  const body = JSON.stringify(payload);
  res.statusCode = statusCode;
  res.setHeader('Content-Type', 'application/json; charset=utf-8');
  res.setHeader('Cache-Control', 'no-store');
  res.setHeader('Content-Length', Buffer.byteLength(body));
  res.end(body);
}

function sendRedactedJson(res: ServerResponse, statusCode: number, payload: unknown): void {
  sendJson(res, statusCode, redactSensitive(payload));
}

function readJsonBody(req: IncomingMessage, maxBodyBytes: number): Promise<unknown> {
  const contentLengthHeader = req.headers['content-length'];
  if (typeof contentLengthHeader === 'string') {
    const declaredLength = Number(contentLengthHeader);
    if (Number.isFinite(declaredLength) && declaredLength > maxBodyBytes) {
      req.resume();
      return Promise.reject(
        new HttpError(413, 'PAYLOAD_TOO_LARGE', `Request body exceeds ${maxBodyBytes} bytes limit`),
      );
    }
  }

  return new Promise((resolvePromise, rejectPromise) => {
    const chunks: Buffer[] = [];
    let totalBytes = 0;
    let settled = false;

    const fail = (error: HttpError) => {
      if (settled) return;
      settled = true;
      rejectPromise(error);
    };

    req.on('data', (chunk: Buffer | string) => {
      if (settled) return;
      const buf = typeof chunk === 'string' ? Buffer.from(chunk) : chunk;
      totalBytes += buf.length;
      if (totalBytes > maxBodyBytes) {
        req.pause();
        req.resume();
        fail(
          new HttpError(
            413,
            'PAYLOAD_TOO_LARGE',
            `Request body exceeds ${maxBodyBytes} bytes limit`,
          ),
        );
        return;
      }
      chunks.push(buf);
    });

    req.on('end', () => {
      if (settled) return;
      settled = true;
      const raw = Buffer.concat(chunks).toString('utf8');
      if (!raw.trim()) {
        rejectPromise(new HttpError(400, 'INVALID_JSON', 'Request body must be valid JSON'));
        return;
      }
      try {
        resolvePromise(JSON.parse(raw));
      } catch {
        rejectPromise(new HttpError(400, 'INVALID_JSON', 'Request body must be valid JSON'));
      }
    });

    req.on('error', (err) => {
      fail(new HttpError(400, 'REQUEST_READ_ERROR', err.message));
    });
  });
}

function parseWindowParam(raw: string | null): DevWindowKind | undefined {
  if (raw === null || raw === '') {
    return undefined;
  }
  if (!VALID_WINDOWS.has(raw)) {
    throw new HttpError(400, 'INVALID_WINDOW', `Invalid window parameter: ${raw}`);
  }
  return raw as DevWindowKind;
}

function parseEventKindParam(raw: string | null): DevEventKind | undefined {
  if (raw === null || raw === '') {
    return undefined;
  }
  if (!VALID_EVENT_KINDS.has(raw)) {
    throw new HttpError(400, 'INVALID_KIND', `Invalid kind parameter: ${raw}`);
  }
  return raw as DevEventKind;
}

function parseNonNegativeIntParam(raw: string | null, name: string): number | undefined {
  if (raw === null || raw === '') {
    return undefined;
  }
  const num = Number(raw);
  if (!Number.isInteger(num) || num < 0) {
    throw new HttpError(400, 'INVALID_PARAM', `Invalid ${name} parameter: ${raw}`);
  }
  return num;
}

function parseLimitParam(raw: string | null, maxEvents: number): number {
  if (raw === null || raw === '') {
    return Math.min(DEFAULT_EVENTS_LIMIT, maxEvents);
  }
  const num = Number(raw);
  if (!Number.isInteger(num) || num < 1) {
    throw new HttpError(400, 'INVALID_PARAM', `Invalid limit parameter: ${raw}`);
  }
  return Math.min(num, Math.min(500, maxEvents));
}

function extractStringField(obj: Record<string, unknown>, keys: readonly string[]): string | null {
  for (const key of keys) {
    const val = obj[key];
    if (typeof val === 'string' && val.length > 0) {
      return val;
    }
  }
  return null;
}

function normalizeTriggerAction(rawAction: string): {
  action: string;
  defaultPayload: Record<string, unknown>;
} {
  const normalized = rawAction.trim().toLowerCase().replace(/-/g, '_');
  if (VALID_DEV_LAB_ACTIONS.has(normalized)) {
    return { action: normalized, defaultPayload: {} };
  }
  const alias = TRIGGER_ACTION_ALIASES[normalized];
  if (alias) {
    return { action: alias.action, defaultPayload: { ...(alias.defaultPayload ?? {}) } };
  }
  throw new HttpError(
    400,
    'INVALID_TRIGGER_ACTION',
    `Unsupported trigger action "${rawAction}". Allowed: ${Array.from(VALID_DEV_LAB_ACTIONS).join(', ')}`,
  );
}

function extractRuntimeInvariants(
  raw: unknown,
  windowKind: DevWindowKind,
): DevDebugInvariantsReport | null {
  if (!isPlainObject(raw) || !Array.isArray(raw.checks)) {
    return null;
  }
  const checks: DevDebugInvariantCheck[] = [];
  for (const item of raw.checks) {
    if (!isPlainObject(item) || typeof item.id !== 'string') continue;
    const status = item.status === 'FAIL' ? 'FAIL' : 'PASS';
    checks.push({
      id: item.id,
      status,
      message: typeof item.message === 'string' ? scrubSensitiveText(item.message) : '',
      details: isPlainObject(item.details)
        ? (redactSensitive(item.details) as Record<string, unknown>)
        : {},
    });
  }
  if (checks.length === 0) return null;
  const failCount = checks.filter((c) => c.status === 'FAIL').length;
  const passCount = checks.length - failCount;
  const ok = failCount === 0 && raw.ok !== false;
  return {
    ok,
    status: ok ? 'PASS' : 'FAIL',
    source: 'runtime',
    windowKind,
    checkedAt:
      typeof raw.checkedAt === 'string' && raw.checkedAt.length > 0
        ? raw.checkedAt
        : new Date().toISOString(),
    passCount,
    failCount,
    checks,
  };
}

export function createDevBridgeMiddleware(options: StudioDevDebugOptions = {}): ConnectMiddleware {
  const maxEvents = Math.max(1, options.maxEvents ?? DEFAULT_MAX_EVENTS);
  const maxBodyBytes = Math.max(1, options.maxBodyBytes ?? DEFAULT_MAX_BODY_BYTES);
  const contractPath =
    options.contractPath ??
    resolve(import.meta.dirname, 'src/lib/__fixtures__/studio-contract.fixture.json');
  const startedAt = Date.now();

  let nextSeq = 1;
  let nextCommandSeq = 1;
  let events: DevBridgeEventRecord[] = [];
  let pendingCommands: DevDebugCommandRecord[] = [];
  const states = new Map<DevWindowKind, DevBridgeStateRecord>();
  const stateHistory = new Map<DevWindowKind, DevBridgeStateRecord[]>();
  const windows = new Map<DevWindowKind, DevBridgeWindowHealth>();
  const invariantsReports = new Map<DevWindowKind, DevDebugInvariantsReport>();
  let lastUpdatedWindow: DevWindowKind = 'main';

  const recordStateSnapshot = (
    windowKind: DevWindowKind,
    sanitizedState: Record<string, unknown>,
    nowIso: string,
  ): void => {
    const entry: DevBridgeStateRecord = { updatedAt: nowIso, state: sanitizedState };
    states.set(windowKind, entry);
    lastUpdatedWindow = windowKind;

    const history = stateHistory.get(windowKind) ?? [];
    history.push(entry);
    if (history.length > MAX_SNAPSHOT_HISTORY) {
      history.splice(0, history.length - MAX_SNAPSHOT_HISTORY);
    }
    stateHistory.set(windowKind, history);

    if (sanitizedState.invariants !== undefined) {
      const parsedReport = extractRuntimeInvariants(sanitizedState.invariants, windowKind);
      if (parsedReport) {
        invariantsReports.set(windowKind, parsedReport);
      }
    }
  };

  const pushEvent = (
    windowKind: DevWindowKind,
    kind: DevEventKind,
    data: unknown,
    timestamp: string,
  ): void => {
    events.push({
      seq: nextSeq++,
      windowKind,
      kind,
      timestamp,
      data: redactSensitive(data),
    });
    if (events.length > maxEvents) {
      events.splice(0, events.length - maxEvents);
    }
    const existingHealth: DevBridgeWindowHealth = windows.get(windowKind) ?? {
      lastSeenAt: timestamp,
      scenario: null,
      activeSection: null,
      errorCount: 0,
      traceCount: 0,
    };
    existingHealth.traceCount += 1;
    if (kind === 'error') {
      existingHealth.errorCount += 1;
    }
    existingHealth.lastSeenAt = timestamp;
    windows.set(windowKind, existingHealth);
  };

  const enqueueCommand = (record: DevDebugCommandRecord): void => {
    pendingCommands.push(record);
    if (pendingCommands.length > MAX_PENDING_COMMANDS) {
      pendingCommands.splice(0, pendingCommands.length - MAX_PENDING_COMMANDS);
    }
  };

  const resolveTargetWindow = (explicit: DevWindowKind | undefined): DevWindowKind => {
    if (explicit) return explicit;
    if (stateHistory.has('main') || states.has('main') || invariantsReports.has('main')) {
      return 'main';
    }
    return lastUpdatedWindow;
  };

  const buildTelemetryInvariants = (windowKind: DevWindowKind): DevDebugInvariantsReport => {
    const checkedAt = new Date().toISOString();
    const health = windows.get(windowKind);
    const errorCount = health?.errorCount ?? 0;
    const latestRecord = states.get(windowKind);
    const latestState = isPlainObject(latestRecord?.state) ? latestRecord.state : {};

    const checks: DevDebugInvariantCheck[] = [];

    checks.push({
      id: 'console_and_rejection_errors',
      status: errorCount === 0 ? 'PASS' : 'FAIL',
      message:
        errorCount === 0
          ? '0 console or uncaught error events recorded on bridge'
          : `Recorded ${errorCount} error event(s) for window "${windowKind}"`,
      details: { errorCount, windowKind },
    });

    const domState = isPlainObject(latestState.dom) ? latestState.dom : null;
    const horizontalOverflow =
      domState !== null &&
      (domState.horizontalOverflow === true ||
        (isPlainObject(domState.scroll) && domState.scroll.hasHorizontalOverflow === true));
    checks.push({
      id: 'horizontal_overflow',
      status: horizontalOverflow ? 'FAIL' : 'PASS',
      message: horizontalOverflow
        ? 'Horizontal overflow reported in latest DOM snapshot'
        : 'No horizontal overflow reported',
      details: { horizontalOverflow },
    });

    const storageKeysRaw = Array.isArray(latestState.localStorageKeys)
      ? latestState.localStorageKeys.filter((k): k is string => typeof k === 'string')
      : [];
    const unexpectedKeys = storageKeysRaw.filter((k) => k !== BOOT_HINT_STORAGE_KEY);
    checks.push({
      id: 'local_storage_audit',
      status: unexpectedKeys.length === 0 ? 'PASS' : 'FAIL',
      message:
        unexpectedKeys.length === 0
          ? `localStorage allowlist OK (allowed: ${BOOT_HINT_STORAGE_KEY})`
          : `Disallowed localStorage key(s) detected: ${unexpectedKeys.join(', ')}`,
      details: {
        allowedKey: BOOT_HINT_STORAGE_KEY,
        foundKeys: storageKeysRaw,
        unexpectedKeys,
      },
    });

    const secretHits: Array<{ path: string; patternId: string }> = [];
    detectSecretHitsInValue(latestState, 'state', secretHits);
    for (let i = 0; i < events.length && secretHits.length < 20; i += 1) {
      if (events[i].windowKind === windowKind) {
        detectSecretHitsInValue(events[i].data, `events[${i}]`, secretHits);
      }
    }
    checks.push({
      id: 'secret_leak_audit',
      status: secretHits.length === 0 ? 'PASS' : 'FAIL',
      message:
        secretHits.length === 0
          ? 'Zero plaintext credential patterns in bridge state and events'
          : `Detected ${secretHits.length} plaintext credential pattern(s)`,
      details: { leakCount: secretHits.length, hits: secretHits },
    });

    const failCount = checks.filter((c) => c.status === 'FAIL').length;
    const passCount = checks.length - failCount;
    return {
      ok: failCount === 0,
      status: failCount === 0 ? 'PASS' : 'FAIL',
      source: 'bridge-telemetry',
      windowKind,
      checkedAt,
      passCount,
      failCount,
      checks,
    };
  };

  const handleIngest = async (req: IncomingMessage, res: ServerResponse): Promise<void> => {
    const parsed = await readJsonBody(req, maxBodyBytes);
    if (!isPlainObject(parsed)) {
      throw new HttpError(400, 'INVALID_PAYLOAD', 'Ingest payload must be a JSON object');
    }

    const windowKind = parseWindowParam(
      typeof parsed.windowKind === 'string' ? parsed.windowKind : null,
    );
    if (!windowKind) {
      throw new HttpError(
        400,
        'INVALID_WINDOW',
        'windowKind must be "main", "popover", or "mascot"',
      );
    }

    let pendingEvents: Array<{
      kind: DevEventKind;
      timestamp: string;
      data: unknown;
    }> = [];

    if (parsed.events !== undefined) {
      if (!Array.isArray(parsed.events)) {
        throw new HttpError(400, 'INVALID_EVENTS', 'events must be an array');
      }
      const nowIso = new Date().toISOString();
      pendingEvents = parsed.events.map((item, idx) => {
        if (!isPlainObject(item)) {
          throw new HttpError(400, 'INVALID_EVENT', `events[${idx}] must be an object`);
        }
        const kind = parseEventKindParam(typeof item.kind === 'string' ? item.kind : null);
        if (!kind) {
          throw new HttpError(
            400,
            'INVALID_KIND',
            `events[${idx}].kind must be one of ipc, event, console, error`,
          );
        }
        const timestamp =
          typeof item.timestamp === 'string' && item.timestamp.length > 0 ? item.timestamp : nowIso;
        return {
          kind,
          timestamp,
          data: redactSensitive(item.data),
        };
      });
    }

    let sanitizedState: Record<string, unknown> | undefined;
    if (parsed.state !== undefined) {
      if (!isPlainObject(parsed.state)) {
        throw new HttpError(400, 'INVALID_STATE', 'state must be an object');
      }
      sanitizedState = redactSensitive(parsed.state) as Record<string, unknown>;
    }

    const nowIso = new Date().toISOString();
    const existingHealth: DevBridgeWindowHealth = windows.get(windowKind) ?? {
      lastSeenAt: nowIso,
      scenario: null,
      activeSection: null,
      errorCount: 0,
      traceCount: 0,
    };

    for (const ev of pendingEvents) {
      events.push({
        seq: nextSeq++,
        windowKind,
        kind: ev.kind,
        timestamp: ev.timestamp,
        data: ev.data,
      });
      existingHealth.traceCount += 1;
      if (ev.kind === 'error') {
        existingHealth.errorCount += 1;
      }
    }

    if (events.length > maxEvents) {
      events.splice(0, events.length - maxEvents);
    }

    if (sanitizedState !== undefined) {
      recordStateSnapshot(windowKind, sanitizedState, nowIso);
      const scenario = extractStringField(sanitizedState, ['scenario']);
      const activeSection = extractStringField(sanitizedState, ['activeSection', 'view']);
      if (scenario !== null) {
        existingHealth.scenario = scenario;
      }
      if (activeSection !== null) {
        existingHealth.activeSection = activeSection;
      }
    }

    if (parsed.invariants !== undefined) {
      const report = extractRuntimeInvariants(parsed.invariants, windowKind);
      if (report) {
        invariantsReports.set(windowKind, report);
      }
    }

    existingHealth.lastSeenAt = nowIso;
    windows.set(windowKind, existingHealth);

    sendJson(res, 200, { ok: true, accepted: pendingEvents.length });
  };

  const handleDebugScenario = async (req: IncomingMessage, res: ServerResponse): Promise<void> => {
    const parsed = await readJsonBody(req, maxBodyBytes);
    if (!isPlainObject(parsed)) {
      throw new HttpError(400, 'INVALID_PAYLOAD', 'Scenario payload must be a JSON object');
    }

    const windowKind =
      parseWindowParam(typeof parsed.windowKind === 'string' ? parsed.windowKind : null) ?? 'main';

    let presetName: string | null = null;
    let resolvedScenario: Record<string, unknown> = {};

    if (typeof parsed.preset === 'string' && parsed.preset.trim().length > 0) {
      presetName = parsed.preset.trim();
      const presetSpec = DEV_LAB_SCENARIO_PRESETS[presetName];
      if (!presetSpec) {
        throw new HttpError(
          400,
          'UNKNOWN_SCENARIO_PRESET',
          `Unknown scenario preset "${presetName}". Available: ${Object.keys(DEV_LAB_SCENARIO_PRESETS).join(', ')}`,
        );
      }
      resolvedScenario = { ...presetSpec };
    }

    if (parsed.scenario !== undefined) {
      if (typeof parsed.scenario === 'string') {
        const key = parsed.scenario.trim();
        const presetSpec = DEV_LAB_SCENARIO_PRESETS[key];
        if (!presetSpec) {
          throw new HttpError(
            400,
            'UNKNOWN_SCENARIO_PRESET',
            `Unknown scenario preset "${key}". Available: ${Object.keys(DEV_LAB_SCENARIO_PRESETS).join(', ')}`,
          );
        }
        presetName = key;
        resolvedScenario = { ...resolvedScenario, ...presetSpec };
      } else if (isPlainObject(parsed.scenario)) {
        resolvedScenario = { ...resolvedScenario, ...parsed.scenario };
      } else {
        throw new HttpError(400, 'INVALID_SCENARIO', 'scenario must be an object or preset name');
      }
    }

    for (const [k, v] of Object.entries(parsed)) {
      if (SCENARIO_PAYLOAD_KEYS.has(k)) {
        resolvedScenario[k] = v;
      }
    }

    if (Object.keys(resolvedScenario).length === 0) {
      throw new HttpError(
        400,
        'EMPTY_SCENARIO',
        'Provide a preset name or at least one scenario field',
      );
    }

    const sanitizedScenario = redactSensitive(resolvedScenario) as Record<string, unknown>;
    const nowIso = new Date().toISOString();

    const prevRecord = states.get(windowKind);
    const beforeState: Record<string, unknown> = isPlainObject(prevRecord?.state)
      ? { ...prevRecord.state }
      : {};
    const afterState: Record<string, unknown> = {
      ...beforeState,
      ...sanitizedScenario,
      ...(presetName ? { scenario: presetName } : {}),
    };

    recordStateSnapshot(windowKind, afterState, nowIso);
    const existingHealth: DevBridgeWindowHealth = windows.get(windowKind) ?? {
      lastSeenAt: nowIso,
      scenario: null,
      activeSection: null,
      errorCount: 0,
      traceCount: 0,
    };
    if (presetName) {
      existingHealth.scenario = presetName;
    }
    existingHealth.lastSeenAt = nowIso;
    windows.set(windowKind, existingHealth);

    const cmdSeq = nextCommandSeq++;
    const commandId = `scenario-${cmdSeq}`;
    enqueueCommand({
      id: commandId,
      seq: cmdSeq,
      kind: 'scenario',
      windowKind,
      createdAt: nowIso,
      preset: presetName,
      payload: sanitizedScenario,
    });

    const diff = computeStructuredDiff(beforeState, afterState);
    pushEvent(
      windowKind,
      'event',
      {
        type: 'dev_lab_scenario',
        commandId,
        preset: presetName,
        scenario: sanitizedScenario,
        changedFields: diff.changedPaths,
      },
      nowIso,
    );

    sendRedactedJson(res, 200, {
      ok: true,
      commandId,
      windowKind,
      preset: presetName,
      scenario: sanitizedScenario,
      appliedAt: nowIso,
      before: beforeState,
      after: afterState,
      diff,
      changedFields: diff.changedPaths,
    });
  };

  const handleDebugTrigger = async (req: IncomingMessage, res: ServerResponse): Promise<void> => {
    const parsed = await readJsonBody(req, maxBodyBytes);
    if (!isPlainObject(parsed)) {
      throw new HttpError(400, 'INVALID_PAYLOAD', 'Trigger payload must be a JSON object');
    }

    if (typeof parsed.action !== 'string' || parsed.action.trim().length === 0) {
      throw new HttpError(400, 'MISSING_ACTION', 'Trigger request requires a non-empty action');
    }

    const windowKind =
      parseWindowParam(typeof parsed.windowKind === 'string' ? parsed.windowKind : null) ?? 'main';
    const { action, defaultPayload } = normalizeTriggerAction(parsed.action);

    let extraPayload: Record<string, unknown> = {};
    if (parsed.payload !== undefined) {
      if (!isPlainObject(parsed.payload)) {
        throw new HttpError(400, 'INVALID_PAYLOAD', 'Trigger payload field must be a JSON object');
      }
      extraPayload = parsed.payload;
    }

    const mergedPayload = redactSensitive({
      ...defaultPayload,
      ...extraPayload,
    }) as Record<string, unknown>;
    const nowIso = new Date().toISOString();
    const cmdSeq = nextCommandSeq++;
    const commandId = `trigger-${cmdSeq}`;

    enqueueCommand({
      id: commandId,
      seq: cmdSeq,
      kind: 'trigger',
      windowKind,
      createdAt: nowIso,
      action,
      payload: mergedPayload,
    });

    pushEvent(
      windowKind,
      'event',
      {
        type: 'dev_lab_trigger',
        commandId,
        action,
        payload: mergedPayload,
      },
      nowIso,
    );

    sendRedactedJson(res, 200, {
      ok: true,
      commandId,
      windowKind,
      action,
      payload: mergedPayload,
      queuedAt: nowIso,
      summary: `Dispatched trigger "${action}" to ${windowKind}`,
    });
  };

  const handleDebugInvariantsGet = (url: URL, res: ServerResponse): void => {
    const windowKind = resolveTargetWindow(parseWindowParam(url.searchParams.get('window')));
    const reported = invariantsReports.get(windowKind);
    const report = reported ?? buildTelemetryInvariants(windowKind);
    sendRedactedJson(res, 200, report);
  };

  const handleDebugInvariantsPost = async (
    req: IncomingMessage,
    res: ServerResponse,
  ): Promise<void> => {
    const parsed = await readJsonBody(req, maxBodyBytes);
    if (!isPlainObject(parsed)) {
      throw new HttpError(400, 'INVALID_PAYLOAD', 'Invariants report must be a JSON object');
    }
    const windowKind =
      parseWindowParam(typeof parsed.windowKind === 'string' ? parsed.windowKind : null) ?? 'main';
    const rawReport = isPlainObject(parsed.report) ? parsed.report : parsed;
    const extracted = extractRuntimeInvariants(rawReport, windowKind);
    if (!extracted) {
      throw new HttpError(
        400,
        'INVALID_INVARIANTS_REPORT',
        'Invariants payload must contain a non-empty checks array',
      );
    }
    invariantsReports.set(windowKind, extracted);
    sendRedactedJson(res, 200, { ok: true, windowKind, report: extracted });
  };

  const handleDebugDiffSnapshot = (url: URL, res: ServerResponse): void => {
    const windowKind = resolveTargetWindow(parseWindowParam(url.searchParams.get('window')));
    const history = stateHistory.get(windowKind) ?? [];
    if (history.length === 0) {
      sendRedactedJson(res, 200, {
        ok: true,
        windowKind,
        snapshotCount: 0,
        hasPrevious: false,
        hasLatest: false,
        beforeUpdatedAt: null,
        afterUpdatedAt: null,
        diff: computeStructuredDiff({}, {}),
      });
      return;
    }

    if (history.length === 1) {
      sendRedactedJson(res, 200, {
        ok: true,
        windowKind,
        snapshotCount: 1,
        hasPrevious: false,
        hasLatest: true,
        beforeUpdatedAt: null,
        afterUpdatedAt: history[0].updatedAt,
        diff: computeStructuredDiff(history[0].state, history[0].state),
      });
      return;
    }

    const previous = history[history.length - 2];
    const latest = history[history.length - 1];
    const diff = computeStructuredDiff(previous.state, latest.state);
    sendRedactedJson(res, 200, {
      ok: true,
      windowKind,
      snapshotCount: history.length,
      hasPrevious: true,
      hasLatest: true,
      beforeUpdatedAt: previous.updatedAt,
      afterUpdatedAt: latest.updatedAt,
      diff,
    });
  };

  const handleDebugCommands = (url: URL, res: ServerResponse): void => {
    const windowFilter = parseWindowParam(url.searchParams.get('window'));
    const since = parseNonNegativeIntParam(url.searchParams.get('since'), 'since');
    const filtered = pendingCommands.filter((cmd) => {
      if (windowFilter !== undefined && cmd.windowKind !== windowFilter) return false;
      if (since !== undefined && cmd.seq <= since) return false;
      return true;
    });
    sendRedactedJson(res, 200, {
      ok: true,
      total: filtered.length,
      commands: filtered,
    });
  };

  const handleEvents = (url: URL, res: ServerResponse): void => {
    const windowFilter = parseWindowParam(url.searchParams.get('window'));
    const kindFilter = parseEventKindParam(url.searchParams.get('kind'));
    const since = parseNonNegativeIntParam(url.searchParams.get('since'), 'since');
    const limit = parseLimitParam(url.searchParams.get('limit'), maxEvents);

    const filtered = events.filter((ev) => {
      if (windowFilter !== undefined && ev.windowKind !== windowFilter) return false;
      if (kindFilter !== undefined && ev.kind !== kindFilter) return false;
      if (since !== undefined && ev.seq <= since) return false;
      return true;
    });

    const sliced = since !== undefined ? filtered.slice(0, limit) : filtered.slice(-limit);

    sendRedactedJson(res, 200, {
      ok: true,
      total: filtered.length,
      events: sliced,
    });
  };

  const handleState = (url: URL, res: ServerResponse): void => {
    const windowFilter = parseWindowParam(url.searchParams.get('window'));
    if (windowFilter !== undefined) {
      const entry = states.get(windowFilter);
      sendRedactedJson(res, 200, {
        ok: true,
        states: entry ? { [windowFilter]: entry } : {},
      });
      return;
    }
    sendRedactedJson(res, 200, {
      ok: true,
      states: Object.fromEntries(states.entries()),
    });
  };

  const handleContract = async (res: ServerResponse): Promise<void> => {
    try {
      const raw = await readFile(contractPath, 'utf8');
      const contract: unknown = JSON.parse(raw);
      sendJson(res, 200, { ok: true, contract });
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Failed to load contract fixture';
      throw new HttpError(500, 'CONTRACT_READ_FAILED', message);
    }
  };

  const dispatch = async (req: IncomingMessage, res: ServerResponse): Promise<void> => {
    assertLocalRequestOrigin(req);
    const method = (req.method ?? 'GET').toUpperCase();
    const url = new URL(req.url ?? '/', 'http://127.0.0.1');
    const route = url.pathname;

    if (route === `${DEV_BRIDGE_PREFIX}/health`) {
      if (method !== 'GET') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected GET');
      }
      sendJson(res, 200, {
        ok: true,
        service: DEV_BRIDGE_SERVICE,
        version: DEV_BRIDGE_VERSION,
        uptimeMs: Math.max(0, Date.now() - startedAt),
        windows: Object.fromEntries(windows.entries()),
      });
      return;
    }

    if (route === `${DEV_BRIDGE_PREFIX}/ingest`) {
      if (method !== 'POST') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected POST');
      }
      await handleIngest(req, res);
      return;
    }

    if (route === `${DEV_BRIDGE_PREFIX}/events`) {
      if (method !== 'GET') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected GET');
      }
      handleEvents(url, res);
      return;
    }

    if (route === `${DEV_BRIDGE_PREFIX}/state`) {
      if (method !== 'GET') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected GET');
      }
      handleState(url, res);
      return;
    }

    if (route === `${DEV_BRIDGE_PREFIX}/clear`) {
      if (method !== 'POST') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected POST');
      }
      events = [];
      pendingCommands = [];
      states.clear();
      stateHistory.clear();
      windows.clear();
      invariantsReports.clear();
      nextSeq = 1;
      nextCommandSeq = 1;
      sendJson(res, 200, { ok: true });
      return;
    }

    if (route === `${DEV_BRIDGE_PREFIX}/contract`) {
      if (method !== 'GET') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected GET');
      }
      await handleContract(res);
      return;
    }

    if (route === `${DEV_DEBUG_PREFIX}/scenario`) {
      if (method !== 'POST') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected POST');
      }
      await handleDebugScenario(req, res);
      return;
    }

    if (route === `${DEV_DEBUG_PREFIX}/trigger`) {
      if (method !== 'POST') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected POST');
      }
      await handleDebugTrigger(req, res);
      return;
    }

    if (route === `${DEV_DEBUG_PREFIX}/invariants`) {
      if (method === 'GET') {
        handleDebugInvariantsGet(url, res);
        return;
      }
      if (method === 'POST') {
        await handleDebugInvariantsPost(req, res);
        return;
      }
      throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected GET or POST');
    }

    if (route === `${DEV_DEBUG_PREFIX}/diff-snapshot`) {
      if (method !== 'GET') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected GET');
      }
      handleDebugDiffSnapshot(url, res);
      return;
    }

    if (route === `${DEV_DEBUG_PREFIX}/commands`) {
      if (method !== 'GET') {
        throw new HttpError(405, 'METHOD_NOT_ALLOWED', 'Expected GET');
      }
      handleDebugCommands(url, res);
      return;
    }

    throw new HttpError(404, 'NOT_FOUND', `Unknown dev bridge route: ${route}`);
  };

  return (req, res, next) => {
    const rawUrl = req.url ?? '/';
    const queryIdx = rawUrl.indexOf('?');
    const pathname = queryIdx === -1 ? rawUrl : rawUrl.slice(0, queryIdx);
    if (
      !pathname.startsWith(`${DEV_BRIDGE_PREFIX}/`) &&
      !pathname.startsWith(`${DEV_DEBUG_PREFIX}/`)
    ) {
      next();
      return;
    }

    dispatch(req, res).catch((err: unknown) => {
      if (res.headersSent) {
        res.end();
        return;
      }
      if (err instanceof HttpError) {
        sendRedactedJson(res, err.statusCode, {
          ok: false,
          error: { code: err.code, message: err.message },
        });
        return;
      }
      const message = err instanceof Error ? err.message : 'Internal dev bridge error';
      sendRedactedJson(res, 500, {
        ok: false,
        error: { code: 'INTERNAL_ERROR', message },
      });
    });
  };
}

export function createStudioDevDebugPlugin(options: StudioDevDebugOptions = {}): Plugin {
  return {
    name: 'mm3a-studio-dev-debug',
    apply: 'serve',
    configureServer(server) {
      server.middlewares.use(createDevBridgeMiddleware(options));
    },
  };
}

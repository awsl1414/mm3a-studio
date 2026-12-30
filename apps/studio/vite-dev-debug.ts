import { readFile } from 'node:fs/promises';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { resolve } from 'node:path';
import type { Plugin } from 'vite';

export const DEV_BRIDGE_PREFIX = '/__mm3a_dev';
export const DEV_BRIDGE_SERVICE = 'mm3a-studio-dev-bridge';
export const DEV_BRIDGE_VERSION = '1.0.0';
export const DEFAULT_MAX_EVENTS = 500;
export const DEFAULT_MAX_BODY_BYTES = 256 * 1024;
export const DEFAULT_EVENTS_LIMIT = 100;
export const MAX_REDACTION_DEPTH = 32;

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

const SENSITIVE_SUFFIX_PATTERN = /(secret|password|passwd|token|code)$/i;

export type DevWindowKind = 'main' | 'popover' | 'mascot';
export type DevEventKind = 'ipc' | 'event' | 'console' | 'error';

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

function shouldRedactKey(key: string): boolean {
  const normalized = key.trim().toLowerCase();
  if (!normalized) return false;
  if (EXACT_REDACTED_KEYS.has(normalized)) {
    return true;
  }
  if (SAFE_DIAGNOSTIC_CODE_KEYS.has(normalized)) {
    return false;
  }
  return SENSITIVE_SUFFIX_PATTERN.test(normalized);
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
    const out: Record<string, unknown> = {};
    for (const [key, entry] of Object.entries(value)) {
      out[key] = shouldRedactKey(key) ? '[REDACTED]' : redactSensitive(entry, seen, depth + 1);
    }
    return out;
  } finally {
    seen.delete(value);
  }
}

function sendJson(res: ServerResponse, statusCode: number, payload: unknown): void {
  const body = JSON.stringify(payload);
  res.statusCode = statusCode;
  res.setHeader('Content-Type', 'application/json; charset=utf-8');
  res.setHeader('Cache-Control', 'no-store');
  res.setHeader('Content-Length', Buffer.byteLength(body));
  res.end(body);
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

export function createDevBridgeMiddleware(options: StudioDevDebugOptions = {}): ConnectMiddleware {
  const maxEvents = Math.max(1, options.maxEvents ?? DEFAULT_MAX_EVENTS);
  const maxBodyBytes = Math.max(1, options.maxBodyBytes ?? DEFAULT_MAX_BODY_BYTES);
  const contractPath =
    options.contractPath ??
    resolve(import.meta.dirname, 'src/lib/__fixtures__/studio-contract.fixture.json');
  const startedAt = Date.now();

  let nextSeq = 1;
  let events: DevBridgeEventRecord[] = [];
  const states = new Map<DevWindowKind, DevBridgeStateRecord>();
  const windows = new Map<DevWindowKind, DevBridgeWindowHealth>();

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
      states.set(windowKind, { updatedAt: nowIso, state: sanitizedState });
      const scenario = extractStringField(sanitizedState, ['scenario']);
      const activeSection = extractStringField(sanitizedState, ['activeSection', 'view']);
      if (scenario !== null) {
        existingHealth.scenario = scenario;
      }
      if (activeSection !== null) {
        existingHealth.activeSection = activeSection;
      }
    }

    existingHealth.lastSeenAt = nowIso;
    windows.set(windowKind, existingHealth);

    sendJson(res, 200, { ok: true, accepted: pendingEvents.length });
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

    sendJson(res, 200, {
      ok: true,
      total: filtered.length,
      events: sliced,
    });
  };

  const handleState = (url: URL, res: ServerResponse): void => {
    const windowFilter = parseWindowParam(url.searchParams.get('window'));
    if (windowFilter !== undefined) {
      const entry = states.get(windowFilter);
      sendJson(res, 200, {
        ok: true,
        states: entry ? { [windowFilter]: entry } : {},
      });
      return;
    }
    sendJson(res, 200, {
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
      states.clear();
      windows.clear();
      nextSeq = 1;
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

    throw new HttpError(404, 'NOT_FOUND', `Unknown dev bridge route: ${route}`);
  };

  return (req, res, next) => {
    const rawUrl = req.url ?? '/';
    const queryIdx = rawUrl.indexOf('?');
    const pathname = queryIdx === -1 ? rawUrl : rawUrl.slice(0, queryIdx);
    if (!pathname.startsWith(`${DEV_BRIDGE_PREFIX}/`)) {
      next();
      return;
    }

    dispatch(req, res).catch((err: unknown) => {
      if (res.headersSent) {
        res.end();
        return;
      }
      if (err instanceof HttpError) {
        sendJson(res, err.statusCode, {
          ok: false,
          error: { code: err.code, message: err.message },
        });
        return;
      }
      const message = err instanceof Error ? err.message : 'Internal dev bridge error';
      sendJson(res, 500, {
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

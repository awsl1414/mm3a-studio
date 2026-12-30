#!/usr/bin/env node
/**
 * MM3A Studio 零依赖 Agent CDP 调试探针 CLI。
 *
 * 使用 Node 原生 `WebSocket` + `http`/`https` + Chrome DevTools Protocol (CDP)，
 * 支持直达任意预设场景/窗口/主题/语言/视口，提取 Store 状态、DOM 几何报告、IPC 轨迹、
 * 运行时错误、自定义异步表达式求值与 PNG 截图，以及实时查询 Vite Dev Bridge。
 */

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import https from 'node:https';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, '..');
const STUDIO_DIR = path.join(REPO_ROOT, 'apps', 'studio');

const DEFAULT_DEV_BRIDGE_URL = 'http://127.0.0.1:1420';
const DEFAULT_MAIN_VIEWPORT = { width: 1220, height: 780 };
const DEFAULT_POPOVER_VIEWPORT = { width: 360, height: 520 };
const VALID_WINDOWS = new Set(['main', 'popover']);
const VALID_TAIL_MODES = new Set(['health', 'events', 'state', 'clear']);

export const SCENARIOS = [
  {
    id: 'v2-full',
    purpose: 'Custom firmware v2-full connected over USB with full capabilities',
    recommendedParams: {
      scenario: 'v2-full',
      track: 'v2-full',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'console',
    },
  },
  {
    id: 'stock-125',
    purpose: 'Stock firmware 1.2.5 with Flash wear protection lock enabled',
    recommendedParams: {
      scenario: 'stock-125',
      track: 'stock-125',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'console',
    },
  },
  {
    id: 'v2-lite',
    purpose: 'Custom firmware v2-lite with volatile volume and subset capabilities',
    recommendedParams: {
      scenario: 'v2-lite',
      track: 'v2-lite',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'console',
    },
  },
  {
    id: 'v2-debug',
    purpose: 'Custom firmware v2-debug with diagnostic controls enabled',
    recommendedParams: {
      scenario: 'v2-debug',
      track: 'v2-debug',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'debug',
    },
  },
  {
    id: 'offline',
    purpose: 'No device connected (disconnected / empty state)',
    recommendedParams: {
      scenario: 'offline',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'console',
    },
  },
  {
    id: 'linux-udev-denied',
    purpose: 'Linux HID permission denied requiring udev rule setup guidance',
    recommendedParams: {
      scenario: 'linux-udev-denied',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'console',
    },
  },
  {
    id: 'community-error',
    purpose: 'Community API request failure / error presentation state',
    recommendedParams: {
      scenario: 'community-error',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'eq_community',
    },
  },
  {
    id: 'ota-streaming',
    purpose: 'BLE FF15 OTA transfer actively streaming blocks',
    recommendedParams: {
      scenario: 'ota-streaming',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'firmware',
    },
  },
  {
    id: 'ota-post-commit-hold',
    purpose: 'BLE FF15 OTA received 90 8B FF and holds link for >= 5s guard',
    recommendedParams: {
      scenario: 'ota-post-commit-hold',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'firmware',
    },
  },
  {
    id: 'ota-failed',
    purpose: 'BLE FF15 OTA failure and recovery guidance state',
    recommendedParams: {
      scenario: 'ota-failed',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'firmware',
    },
  },
  {
    id: 'hid-collision',
    purpose: 'HID 0x4B command collision error handling state',
    recommendedParams: {
      scenario: 'hid-collision',
      locale: 'zh-CN',
      theme: 'starlight-monitor',
      view: 'debug',
    },
  },
];

export const DEFAULT_MATRIX_SCENARIOS = [
  'v2-full',
  'stock-125',
  'v2-lite',
  'v2-debug',
  'offline',
  'linux-udev-denied',
  'community-error',
  'ota-post-commit-hold',
];

const QUERY_PARAM_KEYS = ['scenario', 'track', 'locale', 'theme', 'view', 'latency'];

class CliError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function logVerbose(enabled, message) {
  if (enabled) {
    process.stderr.write(`[studio-debug] ${message}\n`);
  }
}

function writeJson(payload) {
  process.stdout.write(`${JSON.stringify(payload, null, 2)}\n`);
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      if (!addr || typeof addr === 'string') {
        server.close();
        reject(new CliError('PORT_ALLOC_FAILED', 'Unable to allocate a free local TCP port'));
        return;
      }
      const { port } = addr;
      server.close(() => resolve(port));
    });
  });
}

function detectBrowserBinary() {
  const envCandidates = [process.env.CHROME_PATH, process.env.CHROMIUM_PATH].filter(Boolean);
  for (const candidate of envCandidates) {
    if (fs.existsSync(candidate)) {
      return candidate;
    }
  }

  const commandNames = [
    'google-chrome-stable',
    'google-chrome',
    'chromium',
    'chromium-browser',
    'microsoft-edge-stable',
    'microsoft-edge',
  ];

  const locator = process.platform === 'win32' ? 'where' : 'which';
  for (const name of commandNames) {
    const res = spawnSync(locator, [name], { encoding: 'utf8' });
    if (res.status === 0 && res.stdout) {
      const firstLine = res.stdout.trim().split(/\r?\n/)[0]?.trim();
      if (firstLine && fs.existsSync(firstLine)) {
        return firstLine;
      }
    }
  }

  const absolutePaths = [
    '/usr/bin/google-chrome-stable',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
    '/snap/bin/chromium',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Chromium.app/Contents/MacOS/Chromium',
  ];

  for (const absPath of absolutePaths) {
    if (fs.existsSync(absPath)) {
      return absPath;
    }
  }

  return null;
}

function httpRequest(urlString, { method = 'GET', timeoutMs = 5_000 } = {}) {
  return new Promise((resolve, reject) => {
    const parsed = new URL(urlString);
    const client = parsed.protocol === 'https:' ? https : http;
    const req = client.request(parsed, { method }, (res) => {
      let body = '';
      res.setEncoding('utf8');
      res.on('data', (chunk) => {
        body += chunk;
      });
      res.on('end', () => {
        resolve({ statusCode: res.statusCode ?? 0, body });
      });
    });
    req.on('error', reject);
    req.setTimeout(timeoutMs, () => {
      req.destroy(new CliError('HTTP_TIMEOUT', `HTTP ${method} timeout: ${urlString}`));
    });
    req.end();
  });
}

async function waitForHttpOk(url, timeoutMs, label) {
  const deadline = Date.now() + timeoutMs;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const { statusCode, body } = await httpRequest(url, { timeoutMs: 3_000 });
      if (statusCode >= 200 && statusCode < 400) {
        return body;
      }
      lastError = new Error(`HTTP ${statusCode}`);
    } catch (err) {
      lastError = err;
    }
    await delay(150);
  }
  throw new CliError(
    'SERVER_READY_TIMEOUT',
    `Timed out waiting for ${label} (${url}): ${lastError?.message ?? 'unknown'}`,
  );
}

function killProcessTree(proc, signal = 'SIGTERM') {
  if (!proc || proc.exitCode !== null) return;
  try {
    if (process.platform !== 'win32' && proc.pid) {
      process.kill(-proc.pid, signal);
    } else {
      proc.kill(signal);
    }
  } catch {
    // Process may have already exited.
  }
}

async function stopProcessTree(proc, timeoutMs = 2_000) {
  if (!proc || proc.exitCode !== null) return;
  killProcessTree(proc, 'SIGTERM');
  const deadline = Date.now() + timeoutMs;
  while (proc.exitCode === null && Date.now() < deadline) {
    await delay(50);
  }
  if (proc.exitCode === null) {
    killProcessTree(proc, 'SIGKILL');
  }
}

export function parseViewport(raw, windowKind = 'main') {
  if (raw === undefined || raw === null || raw === '') {
    return windowKind === 'popover'
      ? { ...DEFAULT_POPOVER_VIEWPORT }
      : { ...DEFAULT_MAIN_VIEWPORT };
  }
  const match = /^(\d+)x(\d+)$/i.exec(String(raw).trim());
  if (!match) {
    throw new CliError(
      'INVALID_VIEWPORT',
      `Invalid viewport "${raw}", expected WxH (e.g. 1220x780)`,
    );
  }
  const width = Number(match[1]);
  const height = Number(match[2]);
  if (!Number.isInteger(width) || !Number.isInteger(height) || width < 100 || height < 100) {
    throw new CliError('INVALID_VIEWPORT', `Viewport dimensions out of range: ${raw}`);
  }
  return { width, height };
}

export function buildScenarioUrl(baseUrl, options = {}) {
  const windowKind = options.window ?? 'main';
  if (!VALID_WINDOWS.has(windowKind)) {
    throw new CliError(
      'INVALID_WINDOW',
      `Invalid window "${windowKind}", expected main or popover`,
    );
  }
  let base;
  try {
    base = new URL(baseUrl);
  } catch {
    throw new CliError('INVALID_URL', `Invalid base URL: ${baseUrl}`);
  }
  const targetPath = windowKind === 'popover' ? '/tray.html' : '/';
  const target = new URL(targetPath, base.origin);
  for (const [k, v] of base.searchParams.entries()) {
    target.searchParams.set(k, v);
  }
  for (const key of QUERY_PARAM_KEYS) {
    const val = options[key];
    if (val !== undefined && val !== null && String(val).length > 0) {
      target.searchParams.set(key, String(val));
    }
  }
  return target.toString();
}

export function parseCliArgs(argv) {
  const command = argv[0];
  if (!command || command === '--help' || command === '-h') {
    return { command: 'help', options: {} };
  }

  const options = {};
  const booleanFlags = new Set(['full-page', 'fail-on-error', 'verbose', 'no-popover']);
  const valueFlags = new Set([
    'url',
    'window',
    'scenario',
    'scenarios',
    'track',
    'locale',
    'locales',
    'theme',
    'view',
    'latency',
    'viewport',
    'screenshot',
    'screenshot-dir',
    'wait-ms',
    'expr',
    'expr-file',
    'mode',
    'kind',
    'since',
    'limit',
  ]);

  const toCamel = (name) => name.replace(/-([a-z])/g, (_, ch) => ch.toUpperCase());

  for (let i = 1; i < argv.length; i++) {
    const token = argv[i];
    if (!token.startsWith('--')) {
      throw new CliError('INVALID_ARG', `Unexpected positional argument: ${token}`);
    }
    const stripped = token.slice(2);
    const eqIdx = stripped.indexOf('=');
    let key = stripped;
    let inlineValue;
    if (eqIdx !== -1) {
      key = stripped.slice(0, eqIdx);
      inlineValue = stripped.slice(eqIdx + 1);
    }

    if (booleanFlags.has(key)) {
      if (inlineValue !== undefined) {
        if (inlineValue === 'true' || inlineValue === '1') {
          options[toCamel(key)] = true;
        } else if (inlineValue === 'false' || inlineValue === '0') {
          options[toCamel(key)] = false;
        } else {
          throw new CliError('INVALID_ARG', `Invalid boolean value for --${key}: ${inlineValue}`);
        }
      } else {
        options[toCamel(key)] = true;
      }
      continue;
    }

    if (!valueFlags.has(key)) {
      throw new CliError('INVALID_ARG', `Unknown option: --${key}`);
    }

    let value = inlineValue;
    if (value === undefined) {
      if (i + 1 >= argv.length) {
        throw new CliError('MISSING_ARG_VALUE', `Option --${key} requires a value`);
      }
      value = argv[++i];
    }
    options[toCamel(key)] = value;
  }

  return { command, options };
}

function parseNonNegativeIntOption(raw, name, fallback = undefined) {
  if (raw === undefined || raw === null || raw === '') {
    return fallback;
  }
  const num = Number(raw);
  if (!Number.isInteger(num) || num < 0) {
    throw new CliError('INVALID_ARG', `Option --${name} must be a non-negative integer: ${raw}`);
  }
  return num;
}

class CdpClient {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.ws = null;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
  }

  async connect() {
    await new Promise((resolve, reject) => {
      const ws = new WebSocket(this.wsUrl);
      this.ws = ws;
      ws.addEventListener('open', () => resolve(), { once: true });
      ws.addEventListener('error', (err) => reject(err), { once: true });
      ws.addEventListener('message', (event) => {
        const msg = JSON.parse(String(event.data));
        if (typeof msg.id === 'number') {
          const entry = this.pending.get(msg.id);
          if (!entry) return;
          this.pending.delete(msg.id);
          if (msg.error) {
            entry.reject(new CliError('CDP_ERROR', `CDP ${entry.method}: ${msg.error.message}`));
          } else {
            entry.resolve(msg.result ?? {});
          }
          return;
        }
        if (msg.method) {
          const handlers = this.listeners.get(msg.method);
          if (handlers) {
            for (const handler of handlers) {
              handler(msg.params ?? {});
            }
          }
        }
      });
      ws.addEventListener('close', () => {
        for (const entry of this.pending.values()) {
          entry.reject(new CliError('CDP_CLOSED', 'CDP WebSocket closed unexpectedly'));
        }
        this.pending.clear();
      });
    });
  }

  on(method, handler) {
    const set = this.listeners.get(method) ?? new Set();
    set.add(handler);
    this.listeners.set(method, set);
    return () => {
      set.delete(handler);
    };
  }

  send(method, params = {}) {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      return Promise.reject(new CliError('CDP_CLOSED', `CDP socket not open for ${method}`));
    }
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, method });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async evaluate(expression) {
    const res = await this.send('Runtime.evaluate', {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (res.exceptionDetails) {
      const desc =
        res.exceptionDetails.exception?.description ??
        res.exceptionDetails.text ??
        'Runtime.evaluate exception';
      throw new CliError('EVAL_FAILED', desc);
    }
    return res.result?.value;
  }

  close() {
    if (this.ws && this.ws.readyState === WebSocket.OPEN) {
      this.ws.close();
    }
  }
}

async function waitFrames(cdp, count = 3) {
  await cdp.evaluate(`new Promise((resolve) => {
    let remaining = ${count};
    function step() {
      if (--remaining <= 0) {
        setTimeout(resolve, 40);
      } else {
        requestAnimationFrame(step);
      }
    }
    requestAnimationFrame(step);
  })`);
}

async function setViewport(cdp, width, height) {
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await waitFrames(cdp, 2);
}

async function waitForPageReady(cdp, timeoutMs = 15_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const ready = await cdp.evaluate(
      `document.readyState === 'complete' && Boolean(document.body && document.body.children.length > 0)`,
    );
    if (ready) break;
    await delay(100);
  }

  // Wait briefly for window.__MM3A_DEV__ to mount if the dev harness is active.
  const harnessDeadline = Date.now() + 5_000;
  while (Date.now() < harnessDeadline) {
    const hasHarness = await cdp.evaluate(
      `typeof window.__MM3A_DEV__ === 'object' && window.__MM3A_DEV__ !== null`,
    );
    if (hasHarness) {
      await cdp.evaluate(`(async () => {
        if (typeof window.__MM3A_DEV__?.ready === 'function') {
          await window.__MM3A_DEV__.ready();
        }
      })()`);
      await waitFrames(cdp, 3);
      return true;
    }
    const appMounted = await cdp.evaluate(
      `Boolean(document.querySelector('[data-testid="studio-sidebar"], [data-testid="tray-popover-card"], #app > *'))`,
    );
    if (appMounted && Date.now() + 4_500 > harnessDeadline) {
      // Allow up to ~500ms after DOM mount for harness registration before falling back.
      await delay(100);
      const retry = await cdp.evaluate(
        `typeof window.__MM3A_DEV__ === 'object' && window.__MM3A_DEV__ !== null`,
      );
      if (retry) {
        await cdp.evaluate(`(async () => {
          if (typeof window.__MM3A_DEV__?.ready === 'function') {
            await window.__MM3A_DEV__.ready();
          }
        })()`);
        await waitFrames(cdp, 3);
        return true;
      }
      await waitFrames(cdp, 3);
      return false;
    }
    await delay(100);
  }
  await waitFrames(cdp, 3);
  return false;
}

async function collectFallbackDomReport(cdp) {
  return cdp.evaluate(`(() => {
    const round2 = (v) => Math.round(v * 100) / 100;
    const docEl = document.documentElement;
    const mainEl = document.querySelector('[data-testid="studio-main"]');
    const trayEl = document.querySelector('[data-testid="tray-popover-card"]');

    const docScrollWidth = docEl.scrollWidth;
    const docClientWidth = docEl.clientWidth;
    const docScrollHeight = docEl.scrollHeight;
    const docClientHeight = docEl.clientHeight;
    const mainScrollWidth = mainEl ? mainEl.scrollWidth : null;
    const mainClientWidth = mainEl ? mainEl.clientWidth : null;
    const trayScrollWidth = trayEl ? trayEl.scrollWidth : null;
    const trayClientWidth = trayEl ? trayEl.clientWidth : null;

    const describeEl = (el) => {
      const testId = el.getAttribute('data-testid');
      if (testId) return '[data-testid="' + testId + '"]';
      if (el.id) return '#' + el.id;
      const cls = typeof el.className === 'string' && el.className.trim()
        ? '.' + el.className.trim().split(/\\s+/).slice(0, 2).join('.')
        : '';
      return el.tagName.toLowerCase() + cls;
    };

    const overflowingElements = [];
    const elements = document.querySelectorAll('body *');
    for (const el of elements) {
      if (overflowingElements.length >= 10) break;
      const rect = el.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) continue;
      if (rect.right > docClientWidth + 1) {
        overflowingElements.push({
          selector: describeEl(el),
          right: round2(rect.right),
          viewportWidth: docClientWidth,
          overflowPx: round2(rect.right - docClientWidth),
        });
      }
    }

    const docOverflowX = docScrollWidth > docClientWidth;
    const mainOverflowX = mainEl !== null && mainScrollWidth > mainClientWidth;
    const trayOverflowX = trayEl !== null && trayScrollWidth > trayClientWidth;

    return {
      source: 'fallback',
      title: document.title,
      lang: docEl.lang,
      theme: docEl.dataset.theme || '',
      docScrollWidth,
      docClientWidth,
      docScrollHeight,
      docClientHeight,
      mainScrollWidth,
      mainClientWidth,
      trayScrollWidth,
      trayClientWidth,
      horizontalOverflow: docOverflowX || mainOverflowX || trayOverflowX,
      verticalOverflow: docScrollHeight > docClientHeight,
      overflowingElements,
    };
  })()`);
}

async function readHarnessSnapshot(cdp, harnessAvailable) {
  let state = null;
  let trace = [];
  let dom = null;

  if (harnessAvailable) {
    state = await cdp.evaluate(`(async () => {
      if (typeof window.__MM3A_DEV__?.getState !== 'function') return null;
      return await window.__MM3A_DEV__.getState();
    })()`);
    trace = await cdp.evaluate(`(async () => {
      if (typeof window.__MM3A_DEV__?.getTrace !== 'function') return [];
      const res = await window.__MM3A_DEV__.getTrace();
      return Array.isArray(res) ? res : [];
    })()`);
    dom = await cdp.evaluate(`(async () => {
      if (typeof window.__MM3A_DEV__?.inspectDom !== 'function') return null;
      return await window.__MM3A_DEV__.inspectDom();
    })()`);
  }

  if (!dom) {
    dom = await collectFallbackDomReport(cdp);
  }
  return { state, trace, dom };
}

function detectHorizontalOverflow(dom) {
  if (!dom || typeof dom !== 'object') return false;
  if (typeof dom.horizontalOverflow === 'boolean' && dom.horizontalOverflow) {
    return true;
  }
  if (
    typeof dom.docScrollWidth === 'number' &&
    typeof dom.docClientWidth === 'number' &&
    dom.docScrollWidth > dom.docClientWidth
  ) {
    return true;
  }
  if (
    typeof dom.mainScrollWidth === 'number' &&
    typeof dom.mainClientWidth === 'number' &&
    dom.mainScrollWidth > dom.mainClientWidth
  ) {
    return true;
  }
  if (
    typeof dom.trayScrollWidth === 'number' &&
    typeof dom.trayClientWidth === 'number' &&
    dom.trayScrollWidth > dom.trayClientWidth
  ) {
    return true;
  }
  return false;
}

async function captureScreenshot(cdp, outputPath, fullPage = false) {
  const absPath = path.resolve(outputPath);
  fs.mkdirSync(path.dirname(absPath), { recursive: true });
  const params = { format: 'png' };
  if (fullPage) {
    const metrics = await cdp.send('Page.getLayoutMetrics');
    const contentSize = metrics.cssContentSize ?? metrics.contentSize;
    if (contentSize && contentSize.width > 0 && contentSize.height > 0) {
      params.captureBeyondViewport = true;
      params.clip = {
        x: 0,
        y: 0,
        width: Math.ceil(contentSize.width),
        height: Math.ceil(contentSize.height),
        scale: 1,
      };
    } else {
      params.captureBeyondViewport = true;
    }
  }
  const { data } = await cdp.send('Page.captureScreenshot', params);
  fs.writeFileSync(absPath, Buffer.from(data, 'base64'));
  return absPath;
}

function wrapUserExpression(expr) {
  const trimmed = expr.trim();
  if (!trimmed) {
    throw new CliError('INVALID_EXPR', 'Evaluation expression cannot be empty');
  }
  try {
    // Syntax-check only (function is never invoked in Node).
    new Function(`return (async () => (${trimmed}))`);
    return `(async () => (${trimmed}))()`;
  } catch {
    return `(async () => {\n${trimmed}\n})()`;
  }
}

async function withBrowserSession({ url, initialViewport, verbose }, runFn) {
  const browserPath = detectBrowserBinary();
  if (!browserPath) {
    throw new CliError(
      'CHROME_NOT_FOUND',
      'Chrome/Chromium executable not found (set CHROME_PATH or CHROMIUM_PATH)',
    );
  }
  logVerbose(verbose, `browser=${browserPath}`);

  let viteProc = null;
  let chromeProc = null;
  let cdp = null;
  let userDataDir = null;
  let baseUrl = url;

  const cleanup = async () => {
    if (cdp) {
      try {
        cdp.close();
      } catch {
        // ignore
      }
      cdp = null;
    }
    await Promise.all([stopProcessTree(chromeProc), stopProcessTree(viteProc)]);
    chromeProc = null;
    viteProc = null;
    if (userDataDir) {
      try {
        fs.rmSync(userDataDir, { recursive: true, force: true });
      } catch {
        // ignore
      }
      userDataDir = null;
    }
  };

  const onSignal = (sig) => {
    void cleanup().finally(() => {
      process.exit(sig === 'SIGINT' ? 130 : 143);
    });
  };
  const sigintHandler = () => onSignal('SIGINT');
  const sigtermHandler = () => onSignal('SIGTERM');
  process.once('SIGINT', sigintHandler);
  process.once('SIGTERM', sigtermHandler);

  try {
    if (!baseUrl) {
      const vitePort = await getFreePort();
      const viteBin = path.join(STUDIO_DIR, 'node_modules', '.bin', 'vite');
      if (!fs.existsSync(viteBin)) {
        throw new CliError('VITE_NOT_FOUND', `Vite binary not found at ${viteBin}`);
      }
      const viteStderr = [];
      viteProc = spawn(
        viteBin,
        ['--host', '127.0.0.1', '--port', String(vitePort), '--strictPort'],
        {
          cwd: STUDIO_DIR,
          detached: process.platform !== 'win32',
          stdio: ['ignore', 'pipe', 'pipe'],
          env: { ...process.env, FORCE_COLOR: '0' },
        },
      );
      viteProc.stderr?.on('data', (chunk) => viteStderr.push(String(chunk)));
      baseUrl = `http://127.0.0.1:${vitePort}`;
      await waitForHttpOk(baseUrl, 20_000, 'Vite dev server');
      logVerbose(verbose, `started temporary vite at ${baseUrl}`);
    }

    const cdpPort = await getFreePort();
    userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm3a-studio-debug-'));

    chromeProc = spawn(
      browserPath,
      [
        '--headless=new',
        '--disable-gpu',
        '--disable-dev-shm-usage',
        '--no-first-run',
        '--no-default-browser-check',
        '--disable-background-networking',
        '--disable-sync',
        `--remote-debugging-port=${cdpPort}`,
        `--user-data-dir=${userDataDir}`,
        `--window-size=${initialViewport.width},${initialViewport.height}`,
        'about:blank',
      ],
      {
        detached: process.platform !== 'win32',
        stdio: ['ignore', 'pipe', 'pipe'],
      },
    );

    const cdpListBody = await waitForHttpOk(
      `http://127.0.0.1:${cdpPort}/json/list`,
      15_000,
      'Chrome CDP endpoint',
    );
    const targets = JSON.parse(cdpListBody);
    const pageTarget = targets.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
    if (!pageTarget) {
      throw new CliError('CDP_TARGET_NOT_FOUND', 'No page target exposed by Chrome CDP');
    }

    cdp = new CdpClient(pageTarget.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Log.enable');

    return await runFn({ cdp, baseUrl });
  } finally {
    process.removeListener('SIGINT', sigintHandler);
    process.removeListener('SIGTERM', sigtermHandler);
    await cleanup();
  }
}

function attachErrorCollectors(cdp) {
  const consoleErrors = [];
  const pageErrors = [];

  const offConsole = cdp.on('Runtime.consoleAPICalled', (params) => {
    if (params.type === 'error') {
      const text = (params.args ?? [])
        .map((arg) => arg.value ?? arg.description ?? '')
        .join(' ')
        .trim();
      consoleErrors.push(text || 'console.error');
    }
  });
  const offException = cdp.on('Runtime.exceptionThrown', (params) => {
    const text =
      params.exceptionDetails?.exception?.description ??
      params.exceptionDetails?.text ??
      'uncaught exception';
    pageErrors.push(text);
  });
  const offLog = cdp.on('Log.entryAdded', (params) => {
    if (params.entry?.level === 'error') {
      const urlSuffix = params.entry.url ? ` (${params.entry.url})` : '';
      consoleErrors.push(`${params.entry.text ?? 'log.error'}${urlSuffix}`);
    }
  });

  return {
    consoleErrors,
    pageErrors,
    detach: () => {
      offConsole();
      offException();
      offLog();
    },
  };
}

async function runInspect(options) {
  const windowKind = options.window ?? 'main';
  const viewport = parseViewport(options.viewport, windowKind);
  const waitMs = parseNonNegativeIntOption(options.waitMs, 'wait-ms', 0);

  return withBrowserSession(
    { url: options.url, initialViewport: viewport, verbose: Boolean(options.verbose) },
    async ({ cdp, baseUrl }) => {
      const targetUrl = buildScenarioUrl(baseUrl, { ...options, window: windowKind });
      const collectors = attachErrorCollectors(cdp);
      try {
        await setViewport(cdp, viewport.width, viewport.height);
        await cdp.send('Page.navigate', { url: targetUrl });
        const harnessAvailable = await waitForPageReady(cdp);
        if (waitMs > 0) {
          await delay(waitMs);
        }

        const { state, trace, dom } = await readHarnessSnapshot(cdp, harnessAvailable);
        const screenshotPath = options.screenshot
          ? await captureScreenshot(cdp, options.screenshot, Boolean(options.fullPage))
          : null;

        const hasOverflow = detectHorizontalOverflow(dom);
        const failed =
          Boolean(options.failOnError) &&
          (collectors.consoleErrors.length > 0 || collectors.pageErrors.length > 0 || hasOverflow);

        return {
          exitCode: failed ? 1 : 0,
          payload: {
            ok: !failed,
            url: targetUrl,
            window: windowKind,
            viewport,
            harnessAvailable,
            state,
            dom,
            trace,
            consoleErrors: collectors.consoleErrors,
            pageErrors: collectors.pageErrors,
            screenshotPath,
          },
        };
      } finally {
        collectors.detach();
      }
    },
  );
}

async function runEval(options) {
  if (options.expr && options.exprFile) {
    throw new CliError('INVALID_ARG', 'Specify either --expr or --expr-file, not both');
  }
  let expr = options.expr;
  if (options.exprFile) {
    const exprPath = path.resolve(options.exprFile);
    if (!fs.existsSync(exprPath)) {
      throw new CliError('FILE_NOT_FOUND', `Expression file not found: ${exprPath}`);
    }
    expr = fs.readFileSync(exprPath, 'utf8');
  }
  if (!expr?.trim()) {
    throw new CliError('MISSING_ARG', 'eval requires --expr <js> or --expr-file <path>');
  }

  const wrapped = wrapUserExpression(expr);
  const windowKind = options.window ?? 'main';
  const viewport = parseViewport(options.viewport, windowKind);
  const waitMs = parseNonNegativeIntOption(options.waitMs, 'wait-ms', 0);

  return withBrowserSession(
    { url: options.url, initialViewport: viewport, verbose: Boolean(options.verbose) },
    async ({ cdp, baseUrl }) => {
      const targetUrl = buildScenarioUrl(baseUrl, { ...options, window: windowKind });
      const collectors = attachErrorCollectors(cdp);
      try {
        await setViewport(cdp, viewport.width, viewport.height);
        await cdp.send('Page.navigate', { url: targetUrl });
        const harnessAvailable = await waitForPageReady(cdp);
        if (waitMs > 0) {
          await delay(waitMs);
        }

        const result = await cdp.evaluate(wrapped);
        await waitFrames(cdp, 3);

        const {
          state: stateAfter,
          trace: traceAfter,
          dom: domAfter,
        } = await readHarnessSnapshot(cdp, harnessAvailable);
        const screenshotPath = options.screenshot
          ? await captureScreenshot(cdp, options.screenshot, Boolean(options.fullPage))
          : null;

        const hasOverflow = detectHorizontalOverflow(domAfter);
        const failed =
          Boolean(options.failOnError) &&
          (collectors.consoleErrors.length > 0 || collectors.pageErrors.length > 0 || hasOverflow);

        return {
          exitCode: failed ? 1 : 0,
          payload: {
            ok: !failed,
            url: targetUrl,
            window: windowKind,
            viewport,
            harnessAvailable,
            result: result ?? null,
            stateAfter,
            traceAfter,
            consoleErrors: collectors.consoleErrors,
            pageErrors: collectors.pageErrors,
            domAfter,
            screenshotPath,
          },
        };
      } finally {
        collectors.detach();
      }
    },
  );
}

async function runMatrix(options) {
  const scenarios = options.scenarios
    ? options.scenarios
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean)
    : [...DEFAULT_MATRIX_SCENARIOS];
  const locales = options.locales
    ? options.locales
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean)
    : ['zh-CN', 'en-US'];

  if (scenarios.length === 0) {
    throw new CliError('INVALID_ARG', 'At least one scenario is required for matrix');
  }
  if (locales.length === 0) {
    throw new CliError('INVALID_ARG', 'At least one locale is required for matrix');
  }

  const mainViewport = parseViewport(options.viewport, 'main');
  const waitMs = parseNonNegativeIntOption(options.waitMs, 'wait-ms', 0);
  const screenshotDir = options.screenshotDir ? path.resolve(options.screenshotDir) : null;
  if (screenshotDir) {
    fs.mkdirSync(screenshotDir, { recursive: true });
  }

  const cases = [];
  for (const locale of locales) {
    for (const scenario of scenarios) {
      cases.push({
        id: `main:${scenario}:${locale}`,
        window: 'main',
        scenario,
        locale,
        viewport: mainViewport,
      });
    }
    if (!options.noPopover) {
      cases.push({
        id: `popover:${scenarios[0]}:${locale}`,
        window: 'popover',
        scenario: scenarios[0],
        locale,
        viewport: { ...DEFAULT_POPOVER_VIEWPORT },
      });
    }
  }

  return withBrowserSession(
    { url: options.url, initialViewport: mainViewport, verbose: Boolean(options.verbose) },
    async ({ cdp, baseUrl }) => {
      const results = [];
      for (const item of cases) {
        const targetUrl = buildScenarioUrl(baseUrl, {
          window: item.window,
          scenario: item.scenario,
          locale: item.locale,
          theme: options.theme,
          view: options.view,
          latency: options.latency,
        });
        const collectors = attachErrorCollectors(cdp);
        try {
          await setViewport(cdp, item.viewport.width, item.viewport.height);
          await cdp.send('Page.navigate', { url: targetUrl });
          const harnessAvailable = await waitForPageReady(cdp);
          if (waitMs > 0) {
            await delay(waitMs);
          }
          const { dom } = await readHarnessSnapshot(cdp, harnessAvailable);
          const horizontalOverflow = detectHorizontalOverflow(dom);
          const screenshotPath = screenshotDir
            ? await captureScreenshot(
                cdp,
                path.join(screenshotDir, `${item.window}-${item.scenario}-${item.locale}.png`),
                false,
              )
            : null;
          const ok =
            collectors.consoleErrors.length === 0 &&
            collectors.pageErrors.length === 0 &&
            !horizontalOverflow;
          results.push({
            id: item.id,
            window: item.window,
            scenario: item.scenario,
            locale: item.locale,
            url: targetUrl,
            viewport: item.viewport,
            ok,
            harnessAvailable,
            horizontalOverflow,
            consoleErrors: collectors.consoleErrors,
            pageErrors: collectors.pageErrors,
            dom,
            screenshotPath,
            error: null,
          });
        } catch (err) {
          results.push({
            id: item.id,
            window: item.window,
            scenario: item.scenario,
            locale: item.locale,
            url: targetUrl,
            viewport: item.viewport,
            ok: false,
            harnessAvailable: false,
            horizontalOverflow: false,
            consoleErrors: collectors.consoleErrors,
            pageErrors: collectors.pageErrors,
            dom: null,
            screenshotPath: null,
            error: {
              code: err instanceof CliError ? err.code : 'CASE_ERROR',
              message: err instanceof Error ? err.message : String(err),
            },
          });
        } finally {
          collectors.detach();
        }
      }

      const passedCases = results.filter((r) => r.ok).length;
      const failedCases = results.length - passedCases;
      return {
        exitCode: failedCases === 0 ? 0 : 1,
        payload: {
          ok: failedCases === 0,
          totalCases: results.length,
          passedCases,
          failedCases,
          results,
        },
      };
    },
  );
}

export async function runTail(options = {}) {
  const mode = options.mode ?? 'events';
  if (!VALID_TAIL_MODES.has(mode)) {
    throw new CliError(
      'INVALID_MODE',
      `Invalid tail mode "${mode}", expected health, events, state, or clear`,
    );
  }
  const baseUrl = options.url ?? DEFAULT_DEV_BRIDGE_URL;
  let base;
  try {
    base = new URL(baseUrl);
  } catch {
    throw new CliError('INVALID_URL', `Invalid dev bridge URL: ${baseUrl}`);
  }

  let method = 'GET';
  let endpointPath = '/__mm3a_dev/events';
  const query = new URLSearchParams();

  if (mode === 'health') {
    endpointPath = '/__mm3a_dev/health';
  } else if (mode === 'clear') {
    method = 'POST';
    endpointPath = '/__mm3a_dev/clear';
  } else if (mode === 'state') {
    endpointPath = '/__mm3a_dev/state';
    if (options.window) query.set('window', options.window);
  } else {
    endpointPath = '/__mm3a_dev/events';
    if (options.window) query.set('window', options.window);
    if (options.kind) query.set('kind', options.kind);
    if (options.since !== undefined) query.set('since', String(options.since));
    if (options.limit !== undefined) query.set('limit', String(options.limit));
  }

  const target = new URL(endpointPath, base.origin);
  target.search = query.toString();

  let response;
  try {
    response = await httpRequest(target.toString(), { method, timeoutMs: 5_000 });
  } catch (err) {
    throw new CliError(
      'DEV_BRIDGE_UNREACHABLE',
      `Failed to connect to dev bridge at ${target.toString()}: ${err instanceof Error ? err.message : String(err)}`,
    );
  }

  let parsed;
  try {
    parsed = JSON.parse(response.body);
  } catch {
    throw new CliError(
      'INVALID_BRIDGE_RESPONSE',
      `Dev bridge returned non-JSON response (HTTP ${response.statusCode})`,
    );
  }

  const ok = response.statusCode >= 200 && response.statusCode < 300 && parsed?.ok !== false;
  return {
    exitCode: ok ? 0 : 1,
    payload: parsed,
  };
}

function getHelpPayload() {
  return {
    ok: true,
    usage: 'node scripts/studio-debug.mjs <scenarios|inspect|eval|matrix|tail> [options]',
    commands: {
      scenarios: 'List all 11 preset scenario IDs, purposes, and recommended query parameters.',
      inspect: 'Open a scenario/window in headless Chrome and dump state, DOM, trace, and errors.',
      eval: 'Evaluate an async JS expression (--expr or --expr-file) inside a ready scenario page.',
      matrix: 'Batch-inspect a scenario/locale matrix plus popover window in one browser session.',
      tail: 'Query or clear the running Vite dev bridge (/__mm3a_dev/*).',
    },
  };
}

async function main() {
  try {
    const { command, options } = parseCliArgs(process.argv.slice(2));
    if (command === 'help') {
      writeJson(getHelpPayload());
      return;
    }
    if (command === 'scenarios') {
      writeJson({ ok: true, scenarios: SCENARIOS });
      return;
    }
    if (command === 'inspect') {
      const { exitCode, payload } = await runInspect(options);
      writeJson(payload);
      process.exitCode = exitCode;
      return;
    }
    if (command === 'eval') {
      const { exitCode, payload } = await runEval(options);
      writeJson(payload);
      process.exitCode = exitCode;
      return;
    }
    if (command === 'matrix') {
      const { exitCode, payload } = await runMatrix(options);
      writeJson(payload);
      process.exitCode = exitCode;
      return;
    }
    if (command === 'tail') {
      const { exitCode, payload } = await runTail(options);
      writeJson(payload);
      process.exitCode = exitCode;
      return;
    }
    throw new CliError('UNKNOWN_COMMAND', `Unknown command: ${command}`);
  } catch (err) {
    const code = err instanceof CliError ? err.code : 'UNEXPECTED_ERROR';
    const message = err instanceof Error ? err.message : String(err);
    writeJson({
      ok: false,
      error: { code, message },
    });
    process.exitCode = 1;
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === __filename) {
  void main();
}

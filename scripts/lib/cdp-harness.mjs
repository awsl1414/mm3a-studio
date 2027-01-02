/**
 * 共享 Headless Chromium / CDP / HTTP / 进程树管理基础设施。
 *
 * 供 studio-debug、verify_studio_e2e_ux、verify_studio_ui_geometry 与
 * verify_studio_mobile_geometry 复用，统一修复进程树强杀竞态、WebSocket 提前关闭、
 * `/json/list` 空页启动竞态与 HTTPS 探测缺失。
 */

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import https from 'node:https';
import net from 'node:net';

function defaultCreateError(_code, message) {
  return new Error(message);
}

function isFileSafe(targetPath) {
  try {
    return fs.statSync(targetPath).isFile();
  } catch {
    return false;
  }
}

export function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export function getFreePort({ createError = defaultCreateError } = {}) {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      if (!addr || typeof addr === 'string') {
        server.close();
        reject(createError('PORT_ALLOC_FAILED', '无法获取空闲监听端口'));
        return;
      }
      const { port } = addr;
      server.close(() => resolve(port));
    });
  });
}

export function detectBrowserBinary() {
  const envCandidates = [process.env.CHROME_PATH, process.env.CHROMIUM_PATH].filter(Boolean);
  for (const candidate of envCandidates) {
    if (isFileSafe(candidate)) {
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
      if (firstLine && isFileSafe(firstLine)) {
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
    ...(process.platform === 'win32'
      ? [
          'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
          'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
          'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
          'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
          process.env.LOCALAPPDATA
            ? `${process.env.LOCALAPPDATA}\\Google\\Chrome\\Application\\chrome.exe`
            : '',
        ].filter(Boolean)
      : []),
  ];

  for (const absPath of absolutePaths) {
    if (isFileSafe(absPath)) {
      return absPath;
    }
  }

  return null;
}

export function httpGetText(url, timeoutMs = 3_000) {
  return new Promise((resolve, reject) => {
    const parsed = new URL(url);
    const client = parsed.protocol === 'https:' ? https : http;
    const req = client.get(parsed, (res) => {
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
      req.destroy(new Error(`HTTP GET timeout: ${url}`));
    });
  });
}

export async function waitForHttpOk(
  url,
  timeoutMs,
  label,
  { createError = defaultCreateError, fetchFn = httpGetText } = {},
) {
  const deadline = Date.now() + timeoutMs;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const { statusCode, body } = await fetchFn(url, 3_000);
      if (statusCode >= 200 && statusCode < 400) {
        return body;
      }
      lastError = new Error(`HTTP ${statusCode}`);
    } catch (err) {
      lastError = err;
    }
    await delay(150);
  }
  throw createError(
    'SERVER_READY_TIMEOUT',
    `等待 ${label} (${url}) 超时: ${lastError?.message ?? 'unknown'}`,
  );
}

/**
 * 轮询 Chrome CDP `/json/list` 直到首个 `type === 'page'` 目标注册完成，
 * 避免 Chrome 刚监听端口但尚无页签时触发误报。
 */
export async function waitForPageTarget(
  cdpPort,
  timeoutMs = 15_000,
  { createError = defaultCreateError } = {},
) {
  const url = `http://127.0.0.1:${cdpPort}/json/list`;
  const deadline = Date.now() + timeoutMs;
  let lastDetail = 'empty target list';
  while (Date.now() < deadline) {
    try {
      const { statusCode, body } = await httpGetText(url, 3_000);
      if (statusCode >= 200 && statusCode < 400) {
        const targets = JSON.parse(body);
        const pageTarget = Array.isArray(targets)
          ? targets.find((t) => t?.type === 'page' && t?.webSocketDebuggerUrl)
          : null;
        if (pageTarget) return pageTarget;
        lastDetail = body.slice(0, 200);
      } else {
        lastDetail = `HTTP ${statusCode}`;
      }
    } catch (err) {
      lastDetail = err instanceof Error ? err.message : String(err);
    }
    await delay(120);
  }
  throw createError('CDP_TARGET_NOT_FOUND', `未找到可用 CDP page target (${url}): ${lastDetail}`);
}

export class CdpClient {
  constructor(wsUrl, { createError = defaultCreateError } = {}) {
    this.wsUrl = wsUrl;
    this.createError = createError;
    this.ws = null;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
  }

  async connect(timeoutMs = 10_000) {
    await new Promise((resolve, reject) => {
      let settled = false;
      const ws = new WebSocket(this.wsUrl);
      this.ws = ws;
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        try {
          ws.close();
        } catch {
          // 忽略关闭竞争
        }
        reject(this.createError('CDP_CONNECT_TIMEOUT', `CDP 连接超时: ${this.wsUrl}`));
      }, timeoutMs);

      const finish = (err) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        if (err) reject(err);
        else resolve();
      };

      ws.addEventListener('open', () => finish(), { once: true });
      ws.addEventListener(
        'error',
        (err) => finish(err instanceof Error ? err : this.createError('CDP_ERROR', String(err))),
        { once: true },
      );
      ws.addEventListener('message', (event) => {
        let msg;
        try {
          msg = JSON.parse(String(event.data));
        } catch {
          return;
        }
        if (typeof msg.id === 'number') {
          const entry = this.pending.get(msg.id);
          if (!entry) return;
          this.pending.delete(msg.id);
          if (entry.timer) clearTimeout(entry.timer);
          if (msg.error) {
            entry.reject(
              this.createError('CDP_ERROR', `CDP ${entry.method}: ${msg.error.message}`),
            );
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
        if (!settled) {
          finish(this.createError('CDP_CLOSED', 'CDP WebSocket closed before open'));
        }
        for (const entry of this.pending.values()) {
          if (entry.timer) clearTimeout(entry.timer);
          entry.reject(this.createError('CDP_CLOSED', 'CDP WebSocket closed unexpectedly'));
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

  send(method, params = {}, { timeoutMs = 30_000 } = {}) {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      return Promise.reject(this.createError('CDP_CLOSED', `CDP socket not open for ${method}`));
    }
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const timer =
        timeoutMs > 0
          ? setTimeout(() => {
              if (!this.pending.has(id)) return;
              this.pending.delete(id);
              reject(
                this.createError(
                  'CDP_CALL_TIMEOUT',
                  `CDP ${method} timed out after ${timeoutMs}ms`,
                ),
              );
            }, timeoutMs)
          : null;
      this.pending.set(id, { resolve, reject, method, timer });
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
      throw this.createError('EVAL_FAILED', desc);
    }
    return res.result?.value;
  }

  close() {
    if (
      this.ws &&
      (this.ws.readyState === WebSocket.OPEN || this.ws.readyState === WebSocket.CONNECTING)
    ) {
      this.ws.close();
    }
  }
}

export function killProcessTree(proc, signal = 'SIGTERM') {
  // 不以 proc.killed 短路：Node 在首次发出 SIGTERM 后即置 killed=true，但进程组仍可能存活等待 SIGKILL。
  if (!proc || proc.exitCode !== null || proc.signalCode !== null) return;
  try {
    if (process.platform === 'win32' && proc.pid) {
      spawnSync('taskkill', ['/PID', String(proc.pid), '/T', '/F'], { stdio: 'ignore' });
    } else if (process.platform !== 'win32' && proc.pid) {
      process.kill(-proc.pid, signal);
    } else {
      proc.kill(signal);
    }
  } catch {
    // 忽略进程已退出的竞态错误
  }
}

export async function stopProcessTree(proc, timeoutMs = 2_000) {
  if (!proc || proc.exitCode !== null || proc.signalCode !== null) return;
  killProcessTree(proc, 'SIGTERM');
  const deadline = Date.now() + timeoutMs;
  while (proc.exitCode === null && proc.signalCode === null && Date.now() < deadline) {
    await delay(50);
  }
  if (proc.exitCode === null && proc.signalCode === null) {
    killProcessTree(proc, 'SIGKILL');
  }
}

export async function waitForSelector(cdp, selector, timeoutMs = 10_000, pollMs = 100) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const found = await cdp.evaluate(
      `Boolean(document.querySelector(${JSON.stringify(selector)}))`,
    );
    if (found) return;
    await delay(pollMs);
  }
  throw new Error(`等待元素超时: ${selector}`);
}

export async function waitFrames(cdp, count = 3, settleMs = 40) {
  await cdp.evaluate(`new Promise((resolve) => {
    let remaining = ${count};
    function step() {
      if (--remaining <= 0) {
        setTimeout(resolve, ${settleMs});
      } else {
        requestAnimationFrame(step);
      }
    }
    requestAnimationFrame(step);
  })`);
}

export async function clickSelector(cdp, selector, { wait = false, timeoutMs = 10_000 } = {}) {
  if (wait) {
    await waitForSelector(cdp, selector, timeoutMs);
  }
  const ok = await cdp.evaluate(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!el) return false;
    el.click();
    return true;
  })()`);
  if (!ok) {
    throw new Error(`未找到可点击元素: ${selector}`);
  }
  await waitFrames(cdp, 3);
}

export async function setViewport(
  cdp,
  width,
  height,
  { dpr = 1, mobile = false, frames = 3, touch = false } = {},
) {
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: dpr,
    mobile,
  });
  if (touch) {
    await cdp.send('Emulation.setTouchEmulationEnabled', {
      enabled: true,
      maxTouchPoints: 5,
    });
  }
  await waitFrames(cdp, frames);
}

export async function navigateAndReady(
  cdp,
  url,
  readySelector,
  { timeoutMs = 15_000, waitDevReady = false, devReadyTimeoutMs = 5_000, frames = 4 } = {},
) {
  await cdp.send('Page.navigate', { url });
  await waitForSelector(cdp, readySelector, timeoutMs);
  if (waitDevReady) {
    await cdp.evaluate(`(async () => {
      const deadline = Date.now() + ${devReadyTimeoutMs};
      while (
        (!window.__MM3A_DEV__ || typeof window.__MM3A_DEV__.ready !== 'function') &&
        Date.now() < deadline
      ) {
        await new Promise((resolve) => setTimeout(resolve, 20));
      }
      if (window.__MM3A_DEV__ && typeof window.__MM3A_DEV__.ready === 'function') {
        await window.__MM3A_DEV__.ready();
      }
    })()`);
  }
  await waitFrames(cdp, frames);
}

export function formatTable(headers, rows) {
  const widths = headers.map((h, i) =>
    Math.max(h.length, ...rows.map((r) => String(r[i] ?? '').length)),
  );
  const line = (cols) => `| ${cols.map((c, i) => String(c ?? '').padEnd(widths[i])).join(' | ')} |`;
  const sep = `|-${widths.map((w) => '-'.repeat(w)).join('-|-')}-|`;
  return [line(headers), sep, ...rows.map(line)].join('\n');
}

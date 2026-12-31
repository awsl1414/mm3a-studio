#!/usr/bin/env node
/**
 * MM3A Studio 真实浏览器零跳变（0 px CLS）与防溢出自动化几何门禁。
 *
 * 零第三方重依赖：直接使用 Node 22+ 原生 `WebSocket` + `http` + Chrome DevTools Protocol (CDP)
 * 驱动本机已安装的 Headless Chromium / Chrome，对全部 7 个主页面（双语 14 视图）、
 * 920×620 最小窗口与 360×520 托盘快捷浮窗执行真实像素级断言。
 */

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, '..');
const STUDIO_DIR = path.join(REPO_ROOT, 'apps', 'studio');

const NAV_PAGES = [
  'console',
  'eq_community',
  'light_sleep',
  'firmware',
  'automation',
  'settings',
  'debug',
];

const LOCALES = ['zh-CN', 'en-US'];

const DESKTOP_VIEWPORT = { width: 1220, height: 780 };
const MIN_VIEWPORT = { width: 920, height: 620 };
const TRAY_VIEWPORT = { width: 360, height: 520 };
const MASCOT_VIEWPORT = { width: 260, height: 280 };

const REQUIRE_BROWSER = process.env.MM3A_REQUIRE_UI_GEOMETRY === '1';

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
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
        reject(new Error('无法获取空闲监听端口'));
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

function httpGetText(url) {
  return new Promise((resolve, reject) => {
    const req = http.get(url, (res) => {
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
    req.setTimeout(3_000, () => {
      req.destroy(new Error(`HTTP GET timeout: ${url}`));
    });
  });
}

async function waitForHttpOk(url, timeoutMs, label) {
  const deadline = Date.now() + timeoutMs;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const { statusCode, body } = await httpGetText(url);
      if (statusCode >= 200 && statusCode < 400) {
        return body;
      }
      lastError = new Error(`HTTP ${statusCode}`);
    } catch (err) {
      lastError = err;
    }
    await delay(150);
  }
  throw new Error(`等待 ${label} (${url}) 超时: ${lastError?.message ?? 'unknown'}`);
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
            entry.reject(new Error(`CDP ${entry.method} failed: ${msg.error.message}`));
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
          entry.reject(new Error('CDP WebSocket closed unexpectedly'));
        }
        this.pending.clear();
      });
    });
  }

  on(method, handler) {
    const set = this.listeners.get(method) ?? new Set();
    set.add(handler);
    this.listeners.set(method, set);
  }

  send(method, params = {}) {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      return Promise.reject(new Error(`CDP socket not open for ${method}`));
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
      throw new Error(desc);
    }
    return res.result?.value;
  }

  close() {
    if (this.ws && this.ws.readyState === WebSocket.OPEN) {
      this.ws.close();
    }
  }
}

async function waitForSelector(cdp, selector, timeoutMs = 10_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const found = await cdp.evaluate(
      `Boolean(document.querySelector(${JSON.stringify(selector)}))`,
    );
    if (found) return;
    await delay(100);
  }
  throw new Error(`等待元素超时: ${selector}`);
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

async function clickSelector(cdp, selector, timeoutMs = 10_000) {
  await waitForSelector(cdp, selector, timeoutMs);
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

async function setViewport(cdp, width, height) {
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await waitFrames(cdp, 3);
}

async function navigateAndReady(cdp, url, readySelector) {
  await cdp.send('Page.navigate', { url });
  await waitForSelector(cdp, readySelector, 15_000);
  await waitFrames(cdp, 4);
}

function formatTable(headers, rows) {
  const widths = headers.map((h, i) =>
    Math.max(h.length, ...rows.map((r) => String(r[i] ?? '').length)),
  );
  const line = (cols) => `| ${cols.map((c, i) => String(c ?? '').padEnd(widths[i])).join(' | ')} |`;
  const sep = `|-${widths.map((w) => '-'.repeat(w)).join('-|-')}-|`;
  return [line(headers), sep, ...rows.map(line)].join('\n');
}

function killProcessTree(proc) {
  if (!proc || proc.killed || proc.exitCode !== null) return;
  try {
    if (process.platform !== 'win32' && proc.pid) {
      process.kill(-proc.pid, 'SIGTERM');
    } else {
      proc.kill('SIGTERM');
    }
  } catch {
    // 忽略进程已退出的竞态错误
  }
}

async function stopProcessTree(proc, timeoutMs = 2_000) {
  if (!proc || proc.exitCode !== null) return;
  killProcessTree(proc);
  const deadline = Date.now() + timeoutMs;
  while (proc.exitCode === null && Date.now() < deadline) {
    await delay(50);
  }
  if (proc.exitCode === null) {
    try {
      if (process.platform !== 'win32' && proc.pid) {
        process.kill(-proc.pid, 'SIGKILL');
      } else {
        proc.kill('SIGKILL');
      }
    } catch {
      // 忽略进程已退出的竞态错误
    }
  }
}

async function measureMainPageGeometry(cdp) {
  return cdp.evaluate(`(() => {
    const round2 = (v) => Math.round(v * 100) / 100;
    const header = document.querySelector('[data-testid="studio-header"]');
    const sidebar = document.querySelector('[data-testid="studio-sidebar"]');
    const assistant = document.querySelector('[data-testid="studio-assistant-slot"]');
    const deviceCard = document.querySelector('[data-testid="studio-device-status"]');
    const main = document.querySelector('[data-testid="studio-main"]');
    const pill = document.querySelector('[data-testid="topbar-firmware-pill"]');
    const pillLabel = pill?.querySelector('[data-testid="topbar-firmware-label"]');
    const pillChevronSlot = pill?.querySelector('[data-testid="topbar-firmware-chevron-slot"]');
    if (!header || !sidebar || !assistant || !deviceCard || !main || !pill) {
      throw new Error('缺少关键布局锚点元素');
    }
    const hr = header.getBoundingClientRect();
    const sr = sidebar.getBoundingClientRect();
    const ar = assistant.getBoundingClientRect();
    const dr = deviceCard.getBoundingClientRect();
    const mr = main.getBoundingClientRect();
    const pr = pill.getBoundingClientRect();

    const headerControls = Array.from(header.querySelectorAll('button, a, select')).map((el) => ({
      text: (el.textContent || '').trim(),
      title: el.getAttribute('title') || '',
      ariaLabel: el.getAttribute('aria-label') || '',
    }));

    const forbiddenHeaderControl = headerControls.find((ctrl) => {
      const joined = (ctrl.text + ' ' + ctrl.title + ' ' + ctrl.ariaLabel).toLowerCase();
      return (
        joined.includes('语言') ||
        joined.includes('language') ||
        joined.includes('中文 / en') ||
        joined.includes('en / zh') ||
        joined.includes('主题') ||
        joined.includes('theme')
      );
    });

    return {
      lang: document.documentElement.lang,
      theme: document.documentElement.dataset.theme || '',
      headerHeight: round2(hr.height),
      sidebarWidth: round2(sr.width),
      assistantTop: round2(ar.top),
      assistantHeight: round2(ar.height),
      deviceCardTop: round2(dr.top),
      deviceCardHeight: round2(dr.height),
      mainWidth: round2(mr.width),
      pillX: round2(pr.x),
      pillY: round2(pr.y),
      pillWidth: round2(pr.width),
      pillHeight: round2(pr.height),
      pillChevronSlotMounted: Boolean(pillChevronSlot),
      pillChevronHidden: pillChevronSlot?.getAttribute('data-hidden') ?? '',
      pillLabelTruncated: pillLabel ? pillLabel.scrollWidth > pillLabel.clientWidth : false,
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
      mainScrollWidth: main.scrollWidth,
      mainClientWidth: main.clientWidth,
      forbiddenHeaderControl: forbiddenHeaderControl || null,
    };
  })()`);
}

async function measureDebugKeyValueRows(cdp) {
  return cdp.evaluate(`(() => {
    const summary = document.querySelector('[data-testid="debug-kv-summary"]');
    if (!summary) {
      throw new Error('未找到 DebugView KeyValueRow 诊断汇总区');
    }
    const rows = Array.from(summary.querySelectorAll('[data-ui-primitive="key-value-row"]'));
    return rows.map((row) => {
      const valueEl = row.querySelector('[data-ui-kv-value]');
      const labelEl = row.firstElementChild;
      const valueRects = valueEl ? valueEl.getClientRects() : [];
      const valueBox = valueEl ? valueEl.getBoundingClientRect() : { height: 0 };
      return {
        label: (labelEl?.textContent || '').trim(),
        value: (valueEl?.textContent || '').trim(),
        lineCount: valueRects.length,
        height: Math.round(valueBox.height * 100) / 100,
      };
    });
  })()`);
}

async function measureTrayGeometry(cdp) {
  return cdp.evaluate(`(() => {
    const round2 = (v) => Math.round(v * 100) / 100;
    const card = document.querySelector('[data-testid="tray-popover-card"]');
    if (!card) {
      throw new Error('未找到托盘浮窗卡片 [data-testid="tray-popover-card"]');
    }
    const header = card.querySelector('header');
    const dragRegions = card.querySelectorAll('[data-tauri-drag-region]');
    const nonDragButtons = card.querySelectorAll('button[data-tauri-drag-region="false"]');
    const headerControls = header
      ? Array.from(header.querySelectorAll('button, a, select')).map((el) => ({
          text: (el.textContent || '').trim(),
          title: el.getAttribute('title') || '',
          ariaLabel: el.getAttribute('aria-label') || '',
        }))
      : [];

    const forbiddenHeaderControl = headerControls.find((ctrl) => {
      const joined = (ctrl.text + ' ' + ctrl.title + ' ' + ctrl.ariaLabel).toLowerCase();
      return (
        joined.includes('语言') ||
        joined.includes('language') ||
        joined.includes('主题') ||
        joined.includes('theme')
      );
    });

    const cardRect = card.getBoundingClientRect();
    return {
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
      docScrollHeight: document.documentElement.scrollHeight,
      docClientHeight: document.documentElement.clientHeight,
      cardScrollWidth: card.scrollWidth,
      cardClientWidth: card.clientWidth,
      cardScrollHeight: card.scrollHeight,
      cardClientHeight: card.clientHeight,
      cardWidth: round2(cardRect.width),
      cardHeight: round2(cardRect.height),
      dragRegionCount: dragRegions.length,
      nonDragButtonCount: nonDragButtons.length,
      forbiddenHeaderControl: forbiddenHeaderControl || null,
    };
  })()`);
}

async function measureMascotGeometry(cdp) {
  return cdp.evaluate(`(() => {
    const round2 = (v) => Math.round(v * 100) / 100;
    const stage = document.querySelector('[data-testid="desktop-mascot-stage"]');
    if (!stage) {
      throw new Error('未找到桌面桌宠舞台 [data-testid="desktop-mascot-stage"]');
    }
    const stageRect = stage.getBoundingClientRect();
    const charHit = stage.querySelector('[data-mascot-hit="character"]');
    const bodyBg = getComputedStyle(document.body).backgroundColor;
    return {
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
      docScrollHeight: document.documentElement.scrollHeight,
      docClientHeight: document.documentElement.clientHeight,
      stageWidth: round2(stageRect.width),
      stageHeight: round2(stageRect.height),
      hasCharacterHit: Boolean(charHit),
      bodyBackgroundColor: bodyBg,
    };
  })()`);
}

async function run() {
  const browserPath = detectBrowserBinary();
  if (!browserPath) {
    const msg =
      '未检测到本机 Chrome / Chromium 可执行文件（可设置 CHROME_PATH 或安装 google-chrome / chromium）。';
    if (REQUIRE_BROWSER) {
      console.error(`[UI-GEOMETRY] FAIL: ${msg}（MM3A_REQUIRE_UI_GEOMETRY=1）`);
      process.exit(1);
    }
    console.warn(`[UI-GEOMETRY] SKIP: ${msg}`);
    process.exit(0);
  }

  console.log(`[UI-GEOMETRY] 使用浏览器: ${browserPath}`);

  const vitePort = await getFreePort();
  const cdpPort = await getFreePort();
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm3a-ui-geometry-'));

  let viteProc = null;
  let chromeProc = null;
  let cdp = null;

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
    try {
      fs.rmSync(userDataDir, { recursive: true, force: true });
    } catch {
      // ignore
    }
  };

  const handleSignal = (sig) => {
    void cleanup().finally(() => {
      process.exit(sig === 'SIGINT' ? 130 : 143);
    });
  };
  process.once('SIGINT', () => handleSignal('SIGINT'));
  process.once('SIGTERM', () => handleSignal('SIGTERM'));

  try {
    const viteBin = path.join(STUDIO_DIR, 'node_modules', '.bin', 'vite');
    const viteLogs = [];
    viteProc = spawn(viteBin, ['--host', '127.0.0.1', '--port', String(vitePort), '--strictPort'], {
      cwd: STUDIO_DIR,
      detached: process.platform !== 'win32',
      stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, FORCE_COLOR: '0' },
    });
    viteProc.stdout?.on('data', (chunk) => viteLogs.push(String(chunk)));
    viteProc.stderr?.on('data', (chunk) => viteLogs.push(String(chunk)));

    const baseUrl = `http://127.0.0.1:${vitePort}`;
    await waitForHttpOk(baseUrl, 20_000, 'Vite dev server');
    console.log(`[UI-GEOMETRY] Vite 开发服务已就绪: ${baseUrl}`);

    const chromeLogs = [];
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
        `--window-size=${DESKTOP_VIEWPORT.width},${DESKTOP_VIEWPORT.height}`,
        'about:blank',
      ],
      {
        detached: process.platform !== 'win32',
        stdio: ['ignore', 'pipe', 'pipe'],
      },
    );
    chromeProc.stderr?.on('data', (chunk) => chromeLogs.push(String(chunk)));

    const cdpListBody = await waitForHttpOk(
      `http://127.0.0.1:${cdpPort}/json/list`,
      15_000,
      'Chrome CDP endpoint',
    );
    const targets = JSON.parse(cdpListBody);
    const pageTarget = targets.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
    if (!pageTarget) {
      throw new Error(`未找到可用 CDP page target: ${cdpListBody}`);
    }

    cdp = new CdpClient(pageTarget.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Log.enable');

    const runtimeErrors = [];
    cdp.on('Runtime.consoleAPICalled', (params) => {
      if (params.type === 'error') {
        const text = (params.args ?? [])
          .map((arg) => arg.value ?? arg.description ?? '')
          .join(' ')
          .trim();
        runtimeErrors.push(`console.error: ${text || 'unknown'}`);
      }
    });
    cdp.on('Runtime.exceptionThrown', (params) => {
      const text =
        params.exceptionDetails?.exception?.description ??
        params.exceptionDetails?.text ??
        'uncaught exception';
      runtimeErrors.push(`exception: ${text}`);
    });
    cdp.on('Log.entryAdded', (params) => {
      if (params.entry?.level === 'error') {
        const urlSuffix = params.entry.url ? ` (${params.entry.url})` : '';
        runtimeErrors.push(`log.error: ${params.entry.text ?? 'unknown'}${urlSuffix}`);
      }
    });

    const failures = [];

    // =========================================================================
    // 检查 1：1220×780 桌面标准视口 × zh-CN & en-US（全部 7 页 = 14 视图）
    // =========================================================================
    await setViewport(cdp, DESKTOP_VIEWPORT.width, DESKTOP_VIEWPORT.height);
    await navigateAndReady(cdp, `${baseUrl}/`, '[data-testid="studio-sidebar"]');

    const desktopMeasurements = [];

    for (const locale of LOCALES) {
      await clickSelector(cdp, 'button[data-nav-id="settings"]');
      await waitForSelector(cdp, '[data-testid="settings-subnav"]', 10_000);
      await clickSelector(cdp, '[data-testid="settings-subnav"] button[data-segment-id="general"]');
      await clickSelector(cdp, `button[data-locale-id="${locale}"]`);
      const activeLang = await cdp.evaluate('document.documentElement.lang');
      if (activeLang !== locale) {
        failures.push(`语言切换失败：期望 ${locale}，实际 ${activeLang}`);
      }

      for (const pageId of NAV_PAGES) {
        await clickSelector(cdp, `button[data-nav-id="${pageId}"]`);
        const geom = await measureMainPageGeometry(cdp);
        desktopMeasurements.push({ locale, pageId, ...geom });

        if (geom.docScrollWidth > geom.docClientWidth) {
          failures.push(
            `[1220×780 ${locale}/${pageId}] 文档横向溢出: scrollWidth=${geom.docScrollWidth} > clientWidth=${geom.docClientWidth}`,
          );
        }
        if (geom.mainScrollWidth > geom.mainClientWidth) {
          failures.push(
            `[1220×780 ${locale}/${pageId}] 主滚动区横向溢出: scrollWidth=${geom.mainScrollWidth} > clientWidth=${geom.mainClientWidth}`,
          );
        }
        if (geom.forbiddenHeaderControl) {
          failures.push(
            `[1220×780 ${locale}/${pageId}] 主窗顶栏违规包含语言/主题按钮: ${JSON.stringify(geom.forbiddenHeaderControl)}`,
          );
        }
        if (!geom.pillChevronSlotMounted) {
          failures.push(`[1220×780 ${locale}/${pageId}] 顶栏状态胶囊右侧指示槽意外卸载`);
        }
        if (geom.pillLabelTruncated) {
          failures.push(`[1220×780 ${locale}/${pageId}] 顶栏状态胶囊文案发生截断`);
        }
        if (geom.sidebarWidth !== 224) {
          failures.push(
            `[1220×780 ${locale}/${pageId}] 侧栏宽度非 224px: 实际 ${geom.sidebarWidth}px`,
          );
        }
        if (geom.headerHeight !== 52) {
          failures.push(
            `[1220×780 ${locale}/${pageId}] 顶栏高度非 52px: 实际 ${geom.headerHeight}px`,
          );
        }

        if (pageId === 'debug') {
          await waitForSelector(cdp, '[data-testid="debug-kv-summary"]', 10_000);
          await waitFrames(cdp, 2);
          const kvRows = await measureDebugKeyValueRows(cdp);
          if (kvRows.length < 7) {
            failures.push(
              `[1220×780 ${locale}/debug] KeyValueRow 数量不足：期望 >= 7，实际 ${kvRows.length}`,
            );
          }
          for (const row of kvRows) {
            if (row.lineCount !== 1 || row.height > 22) {
              failures.push(
                `[1220×780 ${locale}/debug] KeyValueRow 发生折行: ${row.label} => "${row.value}" (lines=${row.lineCount}, height=${row.height}px)`,
              );
            }
          }
        }
      }
    }

    const anchorKeys = [
      'headerHeight',
      'sidebarWidth',
      'assistantTop',
      'assistantHeight',
      'deviceCardTop',
      'deviceCardHeight',
      'mainWidth',
      'pillX',
      'pillY',
      'pillWidth',
      'pillHeight',
    ];
    const baseline = desktopMeasurements[0];
    const deltas = {};
    for (const key of anchorKeys) {
      let maxDelta = 0;
      for (const row of desktopMeasurements) {
        const diff = Math.round(Math.abs(row[key] - baseline[key]) * 100) / 100;
        if (diff > maxDelta) maxDelta = diff;
      }
      deltas[key] = maxDelta;
      if (maxDelta !== 0) {
        failures.push(
          `[1220×780 14 视图零跳变失败] ${key} 最大偏移 Δ = ${maxDelta} px（严格要求 === 0 px）`,
        );
      }
    }

    // 校验跨固件轨道切换及 ConnectionPill 详情弹窗跳转固件页时胶囊 x/y/w/h Δ = 0 px
    const pillRectKeys = ['pillX', 'pillY', 'pillWidth', 'pillHeight'];
    for (const locale of LOCALES) {
      await clickSelector(cdp, 'button[data-nav-id="settings"]');
      await waitForSelector(cdp, '[data-testid="settings-subnav"]', 10_000);
      await clickSelector(cdp, '[data-testid="settings-subnav"] button[data-segment-id="general"]');
      await clickSelector(cdp, `button[data-locale-id="${locale}"]`);
      await clickSelector(cdp, 'button[data-nav-id="console"]');
      const previewTrackCount = await cdp.evaluate(
        `document.querySelectorAll('[data-liquid-segment-slot="firmware-preview-tracks"] [role="radio"]').length`,
      );
      for (let idx = 0; idx < previewTrackCount; idx += 1) {
        await cdp.evaluate(`(() => {
          const radios = document.querySelectorAll('[data-liquid-segment-slot="firmware-preview-tracks"] [role="radio"]');
          radios[${idx}]?.click();
        })()`);
        await waitFrames(cdp, 3);
        const trackGeom = await measureMainPageGeometry(cdp);
        if (trackGeom.pillLabelTruncated) {
          failures.push(`[1220×780 ${locale}/track#${idx}] 顶栏状态胶囊轨道文案发生截断`);
        }
        for (const key of pillRectKeys) {
          if (trackGeom[key] !== baseline[key]) {
            failures.push(
              `[1220×780 ${locale}/track#${idx}] 切换固件轨道后 ${key} 偏移: ${baseline[key]} -> ${trackGeom[key]}`,
            );
          }
        }
      }
      if (previewTrackCount > 0) {
        await cdp.evaluate(`(() => {
          const radios = document.querySelectorAll('[data-liquid-segment-slot="firmware-preview-tracks"] [role="radio"]');
          radios[0]?.click();
        })()`);
        await waitFrames(cdp, 3);
      }
      await clickSelector(cdp, '[data-testid="topbar-firmware-pill"]');
      await waitForSelector(cdp, '[data-testid="connection-detail-popover"]', 3_000);
      await clickSelector(cdp, '[data-testid="connection-popover-firmware-btn"]');
      const afterPillClickGeom = await measureMainPageGeometry(cdp);
      for (const key of pillRectKeys) {
        if (afterPillClickGeom[key] !== baseline[key]) {
          failures.push(
            `[1220×780 ${locale}/pill-click->firmware] 通过连接胶囊进入固件页后 ${key} 偏移: ${baseline[key]} -> ${afterPillClickGeom[key]}`,
          );
        }
      }
    }

    // Settings 正交外观模式（light）+ 主题切换（sakura-sky）+ 自定义主题弹窗实时预览（--color-studio-bg）校验
    await clickSelector(cdp, 'button[data-nav-id="settings"]');
    await clickSelector(
      cdp,
      '[data-testid="settings-subnav"] button[data-segment-id="appearance"]',
    );
    await clickSelector(
      cdp,
      '[data-testid="appearance-mode-segment"] button[data-segment-id="light"]',
    );
    await clickSelector(cdp, 'button[data-theme-card-id="sakura-sky"]');
    const sakuraCheck = await cdp.evaluate(`(() => {
      const style = getComputedStyle(document.documentElement);
      return {
        theme: document.documentElement.dataset.theme,
        scheme: document.documentElement.dataset.scheme,
        bg: style.getPropertyValue('--color-studio-bg').trim().toLowerCase(),
      };
    })()`);
    const sakuraGeom = await measureMainPageGeometry(cdp);
    if (
      sakuraCheck.theme !== 'sakura-sky' ||
      sakuraCheck.scheme !== 'light' ||
      sakuraCheck.bg !== '#f2f2f7'
    ) {
      failures.push(
        `[Settings 亮色主题校验失败] 期望 sakura-sky/light/#f2f2f7，实际 ${JSON.stringify(sakuraCheck)}`,
      );
    }
    if (
      sakuraGeom.docScrollWidth > sakuraGeom.docClientWidth ||
      sakuraGeom.mainScrollWidth > sakuraGeom.mainClientWidth
    ) {
      failures.push('[Settings 亮色主题] 切换 sakura-sky 后出现横向溢出');
    }
    for (const key of anchorKeys) {
      if (sakuraGeom[key] !== baseline[key]) {
        failures.push(
          `[Settings 亮色主题] 切换 sakura-sky 后 ${key} 偏移: ${baseline[key]} -> ${sakuraGeom[key]}`,
        );
      }
    }

    await clickSelector(cdp, '[data-testid="new-custom-theme-btn"]');
    await waitForSelector(cdp, '#theme-token-bg', 5_000);
    const previewHex = '#1a2b3c';
    const previewBg = await cdp.evaluate(`(() => {
      const input = document.querySelector('#theme-token-bg');
      if (!input) return '';
      input.value = ${JSON.stringify(previewHex)};
      input.dispatchEvent(new Event('input', { bubbles: true }));
      return getComputedStyle(document.documentElement).getPropertyValue('--color-studio-bg').trim().toLowerCase();
    })()`);
    await waitFrames(cdp, 2);
    const previewBgSettled = await cdp.evaluate(
      `getComputedStyle(document.documentElement).getPropertyValue('--color-studio-bg').trim().toLowerCase()`,
    );
    const effectivePreviewBg = previewBgSettled || previewBg;
    if (effectivePreviewBg !== previewHex) {
      failures.push(
        `[CustomThemeEditor 实时预览失败] 期望 --color-studio-bg=${previewHex}，实际 "${effectivePreviewBg}"`,
      );
    }
    const editorGeom = await measureMainPageGeometry(cdp);
    if (
      editorGeom.docScrollWidth > editorGeom.docClientWidth ||
      editorGeom.mainScrollWidth > editorGeom.mainClientWidth
    ) {
      failures.push('[CustomThemeEditor] 打开自定义主题编辑器后出现横向溢出');
    }
    for (const key of anchorKeys) {
      if (editorGeom[key] !== baseline[key]) {
        failures.push(
          `[CustomThemeEditor] 打开实时预览后 ${key} 偏移: ${baseline[key]} -> ${editorGeom[key]}`,
        );
      }
    }

    // 关闭主题编辑器弹窗并恢复默认暗色主题与中文，进入最小视口测试
    await cdp.evaluate(`(() => {
      const modal = document.querySelector('[data-ui-primitive="app-modal"]');
      const closeBtn = modal?.querySelector('button[aria-label]');
      closeBtn?.click();
    })()`);
    await waitFrames(cdp, 3);
    await clickSelector(
      cdp,
      '[data-testid="appearance-mode-segment"] button[data-segment-id="dark"]',
    );
    await clickSelector(cdp, 'button[data-theme-card-id="starlight-monitor"]');
    await clickSelector(cdp, '[data-testid="settings-subnav"] button[data-segment-id="general"]');
    await clickSelector(cdp, 'button[data-locale-id="zh-CN"]');
    await clickSelector(
      cdp,
      '[data-testid="settings-subnav"] button[data-segment-id="appearance"]',
    );

    // =========================================================================
    // 检查 2：920×620 最小窗口视口（全 7 页零横向溢出 + 顶栏单行胶囊 Δ = 0 px）
    // =========================================================================
    await setViewport(cdp, MIN_VIEWPORT.width, MIN_VIEWPORT.height);
    const minViewportRows = [];
    let minBaseline = null;
    for (const pageId of NAV_PAGES) {
      await clickSelector(cdp, `button[data-nav-id="${pageId}"]`);
      const geom = await measureMainPageGeometry(cdp);
      if (!minBaseline) minBaseline = geom;
      const overflow =
        geom.docScrollWidth > geom.docClientWidth || geom.mainScrollWidth > geom.mainClientWidth;
      const headerWrapped = geom.headerHeight !== baseline.headerHeight;
      const pillShifted = ['pillX', 'pillY', 'pillWidth', 'pillHeight'].some(
        (k) => geom[k] !== minBaseline[k],
      );
      minViewportRows.push({
        pageId,
        doc: `${geom.docScrollWidth}/${geom.docClientWidth}`,
        main: `${geom.mainScrollWidth}/${geom.mainClientWidth}`,
        pill: `${geom.pillX},${geom.pillY} (${geom.pillWidth}×${geom.pillHeight})`,
        headerH: `${geom.headerHeight}px`,
        status: overflow || headerWrapped || pillShifted ? 'FAIL' : 'PASS',
      });
      if (overflow) {
        failures.push(
          `[920×620 ${pageId}] 出现横向溢出: doc=${geom.docScrollWidth}/${geom.docClientWidth}, main=${geom.mainScrollWidth}/${geom.mainClientWidth}`,
        );
      }
      if (headerWrapped) {
        failures.push(
          `[920×620 ${pageId}] 桌面顶栏发生折行跳变: headerHeight=${geom.headerHeight}px（期望与标准视口一致 ${baseline.headerHeight}px）`,
        );
      }
      for (const key of ['pillX', 'pillY', 'pillWidth', 'pillHeight']) {
        if (geom[key] !== minBaseline[key]) {
          failures.push(
            `[920×620 ${pageId}] 顶栏胶囊发生跳变: ${key} ${minBaseline[key]} -> ${geom[key]}`,
          );
        }
      }
    }

    // =========================================================================
    // 检查 3：TrayApp（/tray.html）360×520 托盘快捷浮窗视口
    // =========================================================================
    await setViewport(cdp, TRAY_VIEWPORT.width, TRAY_VIEWPORT.height);
    await navigateAndReady(cdp, `${baseUrl}/tray.html`, '[data-testid="tray-popover-card"]');
    const trayGeom = await measureTrayGeometry(cdp);
    if (trayGeom.docScrollWidth > trayGeom.docClientWidth) {
      failures.push(
        `[Tray 360×520] 文档横向溢出: ${trayGeom.docScrollWidth} > ${trayGeom.docClientWidth}`,
      );
    }
    if (trayGeom.docScrollHeight > trayGeom.docClientHeight) {
      failures.push(
        `[Tray 360×520] 文档纵向溢出: ${trayGeom.docScrollHeight} > ${trayGeom.docClientHeight}`,
      );
    }
    if (trayGeom.cardScrollWidth > trayGeom.cardClientWidth) {
      failures.push(
        `[Tray 360×520] 浮窗卡片横向溢出: ${trayGeom.cardScrollWidth} > ${trayGeom.cardClientWidth}`,
      );
    }
    if (trayGeom.cardScrollHeight > trayGeom.cardClientHeight) {
      failures.push(
        `[Tray 360×520] 浮窗卡片纵向溢出: ${trayGeom.cardScrollHeight} > ${trayGeom.cardClientHeight}`,
      );
    }
    if (trayGeom.dragRegionCount < 1) {
      failures.push('[Tray 360×520] 缺少 [data-tauri-drag-region] 拖拽区域');
    }
    if (trayGeom.nonDragButtonCount < 2) {
      failures.push(
        `[Tray 360×520] 期望至少 2 个 button[data-tauri-drag-region="false"]（Pin + Close），实际 ${trayGeom.nonDragButtonCount}`,
      );
    }
    if (trayGeom.forbiddenHeaderControl) {
      failures.push(
        `[Tray 360×520] 浮窗顶栏违规包含语言/主题按钮: ${JSON.stringify(trayGeom.forbiddenHeaderControl)}`,
      );
    }

    // =========================================================================
    // 检查 4：MascotPetApp（/mascot.html）260×280 独立透明桌宠视口
    // =========================================================================
    await setViewport(cdp, MASCOT_VIEWPORT.width, MASCOT_VIEWPORT.height);
    await navigateAndReady(cdp, `${baseUrl}/mascot.html`, '[data-testid="desktop-mascot-stage"]');
    const mascotGeom = await measureMascotGeometry(cdp);
    if (mascotGeom.docScrollWidth > mascotGeom.docClientWidth) {
      failures.push(
        `[Mascot 260×280] 文档横向溢出: ${mascotGeom.docScrollWidth} > ${mascotGeom.docClientWidth}`,
      );
    }
    if (mascotGeom.docScrollHeight > mascotGeom.docClientHeight) {
      failures.push(
        `[Mascot 260×280] 文档纵向溢出: ${mascotGeom.docScrollHeight} > ${mascotGeom.docClientHeight}`,
      );
    }
    if (!mascotGeom.hasCharacterHit) {
      failures.push('[Mascot 260×280] 缺少角色交互命中区 [data-mascot-hit="character"]');
    }
    const isTransparentBody =
      mascotGeom.bodyBackgroundColor === 'rgba(0, 0, 0, 0)' ||
      mascotGeom.bodyBackgroundColor === 'transparent';
    if (!isTransparentBody) {
      failures.push(`[Mascot 260×280] 桌宠窗口背景未保持透明: ${mascotGeom.bodyBackgroundColor}`);
    }

    if (runtimeErrors.length > 0) {
      for (const err of runtimeErrors) {
        failures.push(`[Browser Error] ${err}`);
      }
    }

    // 输出清晰表格化实测像素报告
    console.log('\n=== 检查 1：1220×780 桌面标准视口 × 全 7 页 × 双语（14 视图实测像素） ===');
    console.log(
      formatTable(
        [
          'Locale',
          'Page',
          'Header H',
          'Aside W',
          'Asst Top',
          'Asst H',
          'Dev Top',
          'Dev H',
          'Main W',
          'Pill Rect (x,y w×h)',
          'Overflow',
        ],
        desktopMeasurements.map((r) => [
          r.locale,
          r.pageId,
          `${r.headerHeight}px`,
          `${r.sidebarWidth}px`,
          `${r.assistantTop}px`,
          `${r.assistantHeight}px`,
          `${r.deviceCardTop}px`,
          `${r.deviceCardHeight}px`,
          `${r.mainWidth}px`,
          `${r.pillX},${r.pillY} ${r.pillWidth}×${r.pillHeight}`,
          r.docScrollWidth > r.docClientWidth || r.mainScrollWidth > r.mainClientWidth
            ? 'OVERFLOW'
            : '0',
        ]),
      ),
    );

    console.log('\n=== 14 视图最大几何偏移（严格 === 0 px） ===');
    console.log(
      formatTable(
        ['Metric', 'Baseline', 'Max Delta', 'Result'],
        anchorKeys.map((k) => [
          k,
          `${baseline[k]}px`,
          `${deltas[k]}px`,
          deltas[k] === 0 ? 'PASS' : 'FAIL',
        ]),
      ),
    );

    console.log('\n=== 主题与自定义实时预览校验 ===');
    console.log(
      formatTable(
        ['Check', 'Observed', 'Result'],
        [
          [
            'Sakura Sky (light)',
            `theme=${sakuraCheck.theme}, --color-studio-bg=${sakuraCheck.bg}`,
            sakuraCheck.theme === 'sakura-sky' && sakuraCheck.bg === '#f2f2f7' ? 'PASS' : 'FAIL',
          ],
          [
            'Custom Theme Live Preview',
            `--color-studio-bg=${effectivePreviewBg}`,
            effectivePreviewBg === previewHex ? 'PASS' : 'FAIL',
          ],
        ],
      ),
    );

    console.log('\n=== 检查 2：920×620 最小窗口视口（全 7 页零横向溢出 + 顶栏胶囊 Δ = 0 px） ===');
    console.log(
      formatTable(
        ['Page', 'Doc scroll/client', 'Main scroll/client', 'Header H', 'Pill Rect', 'Result'],
        minViewportRows.map((r) => [r.pageId, r.doc, r.main, r.headerH, r.pill, r.status]),
      ),
    );

    console.log('\n=== 检查 3：360×520 托盘快捷浮窗（/tray.html） ===');
    console.log(
      formatTable(
        ['Metric', 'Observed', 'Result'],
        [
          [
            'Doc W/H Overflow',
            `${trayGeom.docScrollWidth}/${trayGeom.docClientWidth} × ${trayGeom.docScrollHeight}/${trayGeom.docClientHeight}`,
            trayGeom.docScrollWidth <= trayGeom.docClientWidth &&
            trayGeom.docScrollHeight <= trayGeom.docClientHeight
              ? 'PASS'
              : 'FAIL',
          ],
          [
            'Card W/H Overflow',
            `${trayGeom.cardScrollWidth}/${trayGeom.cardClientWidth} × ${trayGeom.cardScrollHeight}/${trayGeom.cardClientHeight}`,
            trayGeom.cardScrollWidth <= trayGeom.cardClientWidth &&
            trayGeom.cardScrollHeight <= trayGeom.cardClientHeight
              ? 'PASS'
              : 'FAIL',
          ],
          [
            'Drag Regions',
            `${trayGeom.dragRegionCount}`,
            trayGeom.dragRegionCount >= 1 ? 'PASS' : 'FAIL',
          ],
          [
            'Non-Drag Header Buttons (Pin+Close)',
            `${trayGeom.nonDragButtonCount}`,
            trayGeom.nonDragButtonCount >= 2 ? 'PASS' : 'FAIL',
          ],
          [
            'Console / Page Errors',
            `${runtimeErrors.length}`,
            runtimeErrors.length === 0 ? 'PASS' : 'FAIL',
          ],
        ],
      ),
    );

    console.log('\n=== 检查 4：260×280 独立透明桌面桌宠窗口（/mascot.html） ===');
    console.log(
      formatTable(
        ['Metric', 'Observed', 'Result'],
        [
          [
            'Doc W/H Overflow',
            `${mascotGeom.docScrollWidth}/${mascotGeom.docClientWidth} × ${mascotGeom.docScrollHeight}/${mascotGeom.docClientHeight}`,
            mascotGeom.docScrollWidth <= mascotGeom.docClientWidth &&
            mascotGeom.docScrollHeight <= mascotGeom.docClientHeight
              ? 'PASS'
              : 'FAIL',
          ],
          [
            'Stage Size & Character Hit',
            `${mascotGeom.stageWidth}×${mascotGeom.stageHeight}, hit=${mascotGeom.hasCharacterHit}`,
            mascotGeom.hasCharacterHit ? 'PASS' : 'FAIL',
          ],
          ['Transparent Body', mascotGeom.bodyBackgroundColor, isTransparentBody ? 'PASS' : 'FAIL'],
        ],
      ),
    );

    if (failures.length > 0) {
      console.error('\n[UI-GEOMETRY] 门禁未通过:');
      for (const item of failures) {
        console.error(`  - ${item}`);
      }
      process.exitCode = 1;
      return;
    }

    console.log(
      '\n[UI-GEOMETRY] PASS: 全 7 页 × 双语 + 920×620 + 360×520 托盘浮窗全部通过（Δ = 0 px，0 溢出，0 控制台错误）。',
    );
  } finally {
    await cleanup();
  }
}

run().catch((err) => {
  console.error('[UI-GEOMETRY] 运行异常:', err);
  process.exit(1);
});

#!/usr/bin/env node
/**
 * MM3A Studio 现代旗舰手机优先 5 视口移动几何与能力裁剪自动化门禁。
 *
 * 覆盖视口矩阵（Headless Chromium CDP，零重依赖）：
 *   1. 390×844 @3x (ios_mobile)     — 旗舰核心主基准（含 zh-CN / en-US 双语遍历）
 *   2. 402×874 @3x (ios_mobile)     — 旗舰 Pro
 *   3. 430×932 @3x (android_mobile) — 大屏旗舰 / Android OTG+BLE
 *   4. 768×1024 @2x (tablet)        — 平板双列自适应
 *   5. 360×800 @3x (android_mobile) — 零横向溢出清洁底线
 *
 * 同时验证 MM3A_BUILD_TARGET=mobile 独立构建产物中 0 个桌宠 WebP、0 个 tray/mascot 入口与 0 个 DevLab 泄漏。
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

const SKIP_BUILD_CHECK = process.argv.includes('--skip-build-check');
const REQUIRE_BROWSER = process.env.MM3A_REQUIRE_UI_GEOMETRY === '1';

const MOBILE_VIEWPORT_MATRIX = [
  {
    id: 'flagship-core-390',
    label: '390×844 (iOS Core)',
    width: 390,
    height: 844,
    dpr: 3,
    platformQuery: 'ios_mobile',
    locales: ['zh-CN', 'en-US'],
    deepCheck: true,
  },
  {
    id: 'flagship-pro-402',
    label: '402×874 (iOS Pro)',
    width: 402,
    height: 874,
    dpr: 3,
    platformQuery: 'ios_mobile',
    locales: ['zh-CN'],
    deepCheck: false,
  },
  {
    id: 'flagship-max-430',
    label: '430×932 (Android Max)',
    width: 430,
    height: 932,
    dpr: 3,
    platformQuery: 'android_mobile',
    locales: ['zh-CN'],
    deepCheck: false,
  },
  {
    id: 'tablet-768',
    label: '768×1024 (Tablet)',
    width: 768,
    height: 1024,
    dpr: 2,
    platformQuery: 'tablet',
    locales: ['zh-CN'],
    deepCheck: true,
  },
  {
    id: 'floor-360',
    label: '360×800 (Android Floor)',
    width: 360,
    height: 800,
    dpr: 3,
    platformQuery: 'android_mobile',
    locales: ['zh-CN'],
    deepCheck: true,
  },
];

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

async function waitForSelector(cdp, selector, timeoutMs = 12_000) {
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

async function clickSelector(cdp, selector) {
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

async function setMobileViewport(cdp, width, height, dpr) {
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: dpr,
    mobile: true,
  });
  await cdp.send('Emulation.setTouchEmulationEnabled', {
    enabled: true,
    maxTouchPoints: 5,
  });
  await waitFrames(cdp, 3);
}

async function measureMobileChromeAndOverflow(cdp) {
  return cdp.evaluate(`(() => {
    const header = document.querySelector('[data-testid="mobile-header"]');
    const nav = document.querySelector('[data-testid="mobile-bottom-nav"]');
    const main = document.querySelector('[data-testid="mobile-shell-main"]');
    const tabButtons = nav
      ? Array.from(nav.querySelectorAll('button[data-mobile-tab]')).map((btn) => {
          const r = btn.getBoundingClientRect();
          return {
            id: btn.dataset.mobileTab || '',
            width: Math.round(r.width * 100) / 100,
            height: Math.round(r.height * 100) / 100,
          };
        })
      : [];

    const navRect = nav ? nav.getBoundingClientRect() : null;
    const headerRect = header ? header.getBoundingClientRect() : null;

    return {
      hasHeader: Boolean(header),
      hasBottomNav: Boolean(nav),
      headerHeight: headerRect ? Math.round(headerRect.height * 100) / 100 : 0,
      navBottom: navRect ? Math.round(navRect.bottom * 100) / 100 : 0,
      viewportWidth: window.innerWidth,
      viewportHeight: window.innerHeight,
      tabButtons,
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
      mainScrollWidth: main ? main.scrollWidth : 0,
      mainClientWidth: main ? main.clientWidth : 0,
      desktopLeaks: {
        sidebar: document.querySelectorAll('[data-testid="studio-sidebar"]').length,
        assistant: document.querySelectorAll('[data-testid="studio-assistant-slot"]').length,
        ambientCanvas: document.querySelectorAll('[data-testid="ambient-effects-canvas"]').length,
        automationNav: document.querySelectorAll('button[data-nav-id="automation"]').length,
        debugNav: document.querySelectorAll('button[data-nav-id="debug"]').length,
      },
    };
  })()`);
}

function assertChromeAndOverflow(metrics, contextLabel, failures) {
  if (!metrics.hasHeader) {
    failures.push(`${contextLabel}: 缺少 [data-testid="mobile-header"]`);
  }
  if (!metrics.hasBottomNav) {
    failures.push(`${contextLabel}: 缺少 [data-testid="mobile-bottom-nav"]`);
  }
  if (metrics.tabButtons.length !== 4) {
    failures.push(`${contextLabel}: 底部导航按钮数量期望 4，实际 ${metrics.tabButtons.length}`);
  }
  for (const btn of metrics.tabButtons) {
    if (btn.width < 44 || btn.height < 44) {
      failures.push(
        `${contextLabel}: 底部 Tab "${btn.id}" 触控区不足 44×44px（${btn.width}×${btn.height}px）`,
      );
    }
  }
  if (metrics.navBottom > metrics.viewportHeight + 1) {
    failures.push(
      `${contextLabel}: 底部悬浮 Dock 溢出视口底边（bottom=${metrics.navBottom} > viewport=${metrics.viewportHeight}）`,
    );
  }
  if (metrics.docScrollWidth > metrics.docClientWidth + 1) {
    failures.push(
      `${contextLabel}: 文档横向溢出（scrollWidth=${metrics.docScrollWidth} > clientWidth=${metrics.docClientWidth}）`,
    );
  }
  if (metrics.mainScrollWidth > metrics.mainClientWidth + 1) {
    failures.push(
      `${contextLabel}: 主滚动区横向溢出（mainScrollWidth=${metrics.mainScrollWidth} > mainClientWidth=${metrics.mainClientWidth}）`,
    );
  }
  for (const [key, count] of Object.entries(metrics.desktopLeaks)) {
    if (count > 0) {
      failures.push(`${contextLabel}: 移动端泄漏桌面组件 ${key}（count=${count}）`);
    }
  }
}

function verifyMobileBuildPurity() {
  const tempOutDir = path.join(STUDIO_DIR, 'dist-mobile-verify');
  const cleanTempDir = () => {
    fs.rmSync(tempOutDir, { recursive: true, force: true });
  };
  cleanTempDir();
  try {
    console.log('[UI-MOBILE-GEOMETRY] 正在校验 MM3A_BUILD_TARGET=mobile 单入口构建与纯净度...');
    const buildRes = spawnSync(
      'pnpm',
      ['--filter', '@mm3a/studio', 'exec', 'vite', 'build', '--outDir', 'dist-mobile-verify'],
      {
        cwd: REPO_ROOT,
        env: { ...process.env, MM3A_BUILD_TARGET: 'mobile', FORCE_COLOR: '0' },
        encoding: 'utf8',
      },
    );
    if (buildRes.status !== 0) {
      throw new Error(
        `MM3A_BUILD_TARGET=mobile 构建失败:\n${buildRes.stdout ?? ''}\n${buildRes.stderr ?? ''}`,
      );
    }

    const purityRes = spawnSync(
      process.execPath,
      [
        path.join(REPO_ROOT, 'scripts', 'verify_dist_purity.mjs'),
        '--target=mobile',
        '--dist',
        tempOutDir,
      ],
      { cwd: REPO_ROOT, encoding: 'utf8' },
    );
    if (purityRes.status !== 0) {
      throw new Error(
        `移动端产物纯净度门禁失败:\n${purityRes.stdout ?? ''}\n${purityRes.stderr ?? ''}`,
      );
    }
    console.log(purityRes.stdout.trim());
  } finally {
    cleanTempDir();
  }
}

async function run() {
  const browserPath = detectBrowserBinary();
  if (!browserPath) {
    const msg =
      '[UI-MOBILE-GEOMETRY] 未检测到可用 Chrome/Chromium 可执行文件，跳过真实浏览器移动几何门禁（设置 MM3A_REQUIRE_UI_GEOMETRY=1 或 CHROME_PATH 强制启用）。';
    if (REQUIRE_BROWSER) {
      console.error(msg);
      process.exit(1);
    }
    console.warn(msg);
    process.exit(0);
  }

  if (!SKIP_BUILD_CHECK) {
    verifyMobileBuildPurity();
  }

  const vitePort = await getFreePort();
  const cdpPort = await getFreePort();
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm3a-mobile-geo-'));

  let viteProc = null;
  let chromeProc = null;
  let cdp = null;

  try {
    const viteBin = path.join(
      STUDIO_DIR,
      'node_modules',
      '.bin',
      process.platform === 'win32' ? 'vite.cmd' : 'vite',
    );
    if (!fs.existsSync(viteBin)) {
      throw new Error(`未找到 Vite 可执行文件：${viteBin}，请先执行 pnpm install`);
    }

    viteProc = spawn(viteBin, ['--host', '127.0.0.1', '--port', String(vitePort), '--strictPort'], {
      cwd: STUDIO_DIR,
      detached: process.platform !== 'win32',
      stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, FORCE_COLOR: '0' },
    });

    const baseUrl = `http://127.0.0.1:${vitePort}`;
    await waitForHttpOk(baseUrl, 20_000, 'Vite dev server');
    console.log(`[UI-MOBILE-GEOMETRY] Vite 开发服务已就绪: ${baseUrl}`);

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
        '--window-size=430,932',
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
    const summaryRows = [];

    for (const vp of MOBILE_VIEWPORT_MATRIX) {
      await setMobileViewport(cdp, vp.width, vp.height, vp.dpr);

      for (const locale of vp.locales) {
        const url = `${baseUrl}/?mm3a_platform=${encodeURIComponent(vp.platformQuery)}&locale=${encodeURIComponent(locale)}`;
        await cdp.send('Page.navigate', { url });
        await waitForSelector(cdp, '[data-testid="mobile-shell"]', 15_000);
        await waitForSelector(
          cdp,
          '[data-testid="mobile-bottom-nav"] button[data-mobile-tab]',
          10_000,
        );
        await waitFrames(cdp, 4);

        const scopePrefix = `[${vp.label} | ${locale}]`;

        // Tab 1: Console
        const consoleMetrics = await measureMobileChromeAndOverflow(cdp);
        assertChromeAndOverflow(consoleMetrics, `${scopePrefix} console`, failures);

        // Tab 2: EQ & Community (Workbench + 18-band + MobileBandInspector + Community)
        await clickSelector(cdp, 'button[data-mobile-tab="eq_community"]');
        await waitForSelector(cdp, '[data-testid="mobile-peq-workbench"]', 8_000);
        await waitFrames(cdp, 3);

        const eqMetrics = await measureMobileChromeAndOverflow(cdp);
        assertChromeAndOverflow(eqMetrics, `${scopePrefix} eq_workbench`, failures);

        const peqAudit = await cdp.evaluate(`(() => {
          const modeSeg = document.querySelector('[data-testid="mobile-peq-mode-segment"]');
          const chartSticky = document.querySelector('[data-testid="mobile-peq-chart-sticky"]');
          const inspector = document.querySelector('[data-testid="mobile-band-inspector"]');
          const desktopStripCount = document.querySelectorAll('[data-testid="eq-channel-strip"]').length;
          const steppers = [
            'inspector-gain-dec',
            'inspector-gain-inc',
            'inspector-freq-dec',
            'inspector-freq-inc',
            'inspector-q-dec',
            'inspector-q-inc',
          ].map((id) => {
            const el = document.querySelector('[data-testid="' + id + '"]');
            const r = el ? el.getBoundingClientRect() : null;
            return {
              id,
              width: r ? Math.round(r.width * 100) / 100 : 0,
              height: r ? Math.round(r.height * 100) / 100 : 0,
            };
          });
          const chartRect = chartSticky ? chartSticky.getBoundingClientRect() : null;
          return {
            hasModeSeg: Boolean(modeSeg),
            hasChartSticky: Boolean(chartSticky),
            chartHeight: chartRect ? Math.round(chartRect.height * 100) / 100 : 0,
            hasInspector: Boolean(inspector),
            desktopStripCount,
            steppers,
          };
        })()`);

        if (!peqAudit.hasModeSeg) {
          failures.push(`${scopePrefix} eq_workbench: 缺少顶部分段切换 mobile-peq-mode-segment`);
        }
        if (!peqAudit.hasChartSticky) {
          failures.push(`${scopePrefix} eq_workbench: 缺少吸顶频响画布 mobile-peq-chart-sticky`);
        } else if (peqAudit.chartHeight < 180 || peqAudit.chartHeight > 290) {
          failures.push(
            `${scopePrefix} eq_workbench: 吸顶频响画布高度异常（${peqAudit.chartHeight}px，期望 180..290px）`,
          );
        }
        if (!peqAudit.hasInspector) {
          failures.push(`${scopePrefix} eq_workbench: 缺少聚焦单段精调卡 mobile-band-inspector`);
        }
        if (peqAudit.desktopStripCount > 0) {
          failures.push(
            `${scopePrefix} eq_workbench: 移动端泄漏桌面窄竖条 eq-channel-strip（count=${peqAudit.desktopStripCount}）`,
          );
        }
        for (const step of peqAudit.steppers) {
          if (step.width < 44 || step.height < 44) {
            failures.push(
              `${scopePrefix} eq_workbench: 步进按钮 ${step.id} 触控区不足 44×44px（${step.width}×${step.height}px）`,
            );
          }
        }

        if (vp.deepCheck) {
          // 切换 18 段模板并断言 18 枚胶囊零横向文档溢出
          await clickSelector(cdp, '[data-testid="mobile-peq-template-trigger"]');
          await waitForSelector(cdp, 'button[data-template-count="18"]', 5_000);
          await clickSelector(cdp, 'button[data-template-count="18"]');
          await waitFrames(cdp, 3);

          const band18Audit = await cdp.evaluate(`(() => {
            const pills = document.querySelectorAll('[data-testid="mobile-peq-band-pills"] button[data-band-pill]');
            const minPillHeight = Array.from(pills).reduce(
              (acc, el) => Math.min(acc, el.getBoundingClientRect().height),
              Number.POSITIVE_INFINITY,
            );
            return {
              pillCount: pills.length,
              minPillHeight: Math.round(minPillHeight * 100) / 100,
              docScrollWidth: document.documentElement.scrollWidth,
              docClientWidth: document.documentElement.clientWidth,
            };
          })()`);

          if (band18Audit.pillCount !== 18) {
            failures.push(
              `${scopePrefix} eq_18band: 切换 18 段模板后胶囊数期望 18，实际 ${band18Audit.pillCount}`,
            );
          }
          if (band18Audit.minPillHeight < 40) {
            failures.push(
              `${scopePrefix} eq_18band: 频段胶囊高度不足 40px（最小 ${band18Audit.minPillHeight}px）`,
            );
          }
          if (band18Audit.docScrollWidth > band18Audit.docClientWidth + 1) {
            failures.push(
              `${scopePrefix} eq_18band: 18 段胶囊轨触发文档横向溢出（${band18Audit.docScrollWidth} > ${band18Audit.docClientWidth}）`,
            );
          }

          // 切换至官方社区并校验零溢出
          await clickSelector(
            cdp,
            '[data-testid="mobile-peq-mode-segment"] button[data-segment-id="community"]',
          );
          await waitForSelector(cdp, '[data-testid="mobile-peq-community-panel"]', 5_000);
          await waitFrames(cdp, 3);
          const communityMetrics = await measureMobileChromeAndOverflow(cdp);
          assertChromeAndOverflow(communityMetrics, `${scopePrefix} eq_community`, failures);

          await clickSelector(
            cdp,
            '[data-testid="mobile-peq-mode-segment"] button[data-segment-id="workbench"]',
          );
        }

        // Tab 3: Device Hub (Light & Sleep + Firmware)
        await clickSelector(cdp, 'button[data-mobile-tab="device_hub"]');
        await waitForSelector(cdp, '[data-testid="mobile-device-hub-segment"]', 8_000);
        await waitFrames(cdp, 3);

        const lightMetrics = await measureMobileChromeAndOverflow(cdp);
        assertChromeAndOverflow(lightMetrics, `${scopePrefix} light_sleep`, failures);

        await clickSelector(
          cdp,
          '[data-testid="mobile-device-hub-segment"] button[data-segment-id="firmware"]',
        );
        await waitFrames(cdp, 3);

        const fwMetrics = await measureMobileChromeAndOverflow(cdp);
        assertChromeAndOverflow(fwMetrics, `${scopePrefix} firmware`, failures);

        const fwAudit = await cdp.evaluate(`(() => {
          const offlineBuilderCount = document.querySelectorAll('[data-testid="firmware-offline-builder"]').length;
          const safetyRows = [0, 1, 2, 3, 4].map((idx) => {
            const el = document.querySelector('[data-testid="firmware-safety-step-' + idx + '"]');
            return el ? Math.round(el.getBoundingClientRect().height * 100) / 100 : 0;
          });
          return { offlineBuilderCount, safetyRows };
        })()`);

        if (fwAudit.offlineBuilderCount > 0) {
          failures.push(
            `${scopePrefix} firmware: 移动端未裁剪离线构建器 firmware-offline-builder（count=${fwAudit.offlineBuilderCount}）`,
          );
        }
        for (let idx = 0; idx < fwAudit.safetyRows.length; idx += 1) {
          if (fwAudit.safetyRows[idx] < 44) {
            failures.push(
              `${scopePrefix} firmware: 安全清单第 ${idx + 1} 行触控高不足 44px（${fwAudit.safetyRows[idx]}px）`,
            );
          }
        }

        // Tab 4: Settings
        await clickSelector(cdp, 'button[data-mobile-tab="settings"]');
        await waitFrames(cdp, 3);

        const settingsMetrics = await measureMobileChromeAndOverflow(cdp);
        assertChromeAndOverflow(settingsMetrics, `${scopePrefix} settings`, failures);

        const forbiddenSettingsCards = await cdp.evaluate(`(() => {
          const ids = ['ambient_effects', 'linux_usb_auth', 'window_and_tray', 'desktop_mascot'];
          return ids
            .map((id) => ({
              id,
              count: document.querySelectorAll('[data-settings-card="' + id + '"]').length,
            }))
            .filter((item) => item.count > 0);
        })()`);

        for (const leaked of forbiddenSettingsCards) {
          failures.push(
            `${scopePrefix} settings: 移动端泄漏桌面专属设置卡 ${leaked.id}（count=${leaked.count}）`,
          );
        }

        summaryRows.push({
          viewport: `${vp.width}×${vp.height}`,
          platform: vp.platformQuery,
          locale,
          tabs: consoleMetrics.tabButtons.length,
          chartHeight: peqAudit.chartHeight,
          overflow: Math.max(
            consoleMetrics.docScrollWidth - consoleMetrics.docClientWidth,
            eqMetrics.docScrollWidth - eqMetrics.docClientWidth,
            lightMetrics.docScrollWidth - lightMetrics.docClientWidth,
            fwMetrics.docScrollWidth - fwMetrics.docClientWidth,
            settingsMetrics.docScrollWidth - settingsMetrics.docClientWidth,
          ),
        });
      }
    }

    if (runtimeErrors.length > 0) {
      for (const err of runtimeErrors) {
        failures.push(`运行时错误: ${err}`);
      }
    }

    console.log('\n[UI-MOBILE-GEOMETRY] 多视口移动端几何验收汇总：');
    for (const row of summaryRows) {
      console.log(
        `  • ${row.viewport.padEnd(9)} | ${row.platform.padEnd(14)} | ${row.locale} | dock=${row.tabs} tabs | FR=${row.chartHeight}px | maxOverflow=${row.overflow}px`,
      );
    }

    if (failures.length > 0) {
      console.error(`\n✗ 移动端多视口几何门禁发现 ${failures.length} 项失败：`);
      for (const item of failures) {
        console.error(`  - ${item}`);
      }
      process.exitCode = 1;
      return;
    }

    console.log(
      `\n✓ 移动端多视口几何门禁全部通过（${summaryRows.length} 组视口×语言矩阵，0 溢出，0 桌面泄漏，0 控制台报错）`,
    );
  } finally {
    if (cdp) {
      cdp.close();
    }
    await stopProcessTree(chromeProc);
    await stopProcessTree(viteProc);
    fs.rmSync(userDataDir, { recursive: true, force: true });
  }
}

run().catch((err) => {
  console.error('[UI-MOBILE-GEOMETRY] 执行异常:', err);
  process.exit(1);
});

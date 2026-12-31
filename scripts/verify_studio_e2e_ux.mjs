#!/usr/bin/env node
/**
 * MM3A Studio 端到端实操点击 + 多分辨率视觉/动效/对比度自动化测试套件。
 *
 * 特点与安全红线：
 * 1. 零第三方重依赖：Node 22+ 原生 WebSocket + http + Chrome DevTools Protocol (CDP)；
 * 2. 100% 离线安全：严格运行在本地预览 + MockStudioTransport 离线模拟环境，绝不访问真机 HID/BLE/OTA；
 * 3. 可长期复用：支持 `--screenshot-dir <dir>`、`--no-screenshots`、`--skip-build`、`--dpr <1|2>`，
 *    默认仅落盘至系统临时目录，绝不污染 Git 仓库；
 * 4. 全链路严格断言：0 console.error、0 pageerror、0 uncaught exception、0 布局溢出/跳变、0 低对比糊字。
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

const DESKTOP_VIEWPORT = { width: 1220, height: 780 };
const FULLSCREEN_VIEWPORT = { width: 1920, height: 1080 };
const TRAY_VIEWPORT = { width: 360, height: 520 };
const MASCOT_VIEWPORT = { width: 260, height: 280 };

const REQUIRE_BROWSER =
  process.env.MM3A_REQUIRE_UI_E2E === '1' || process.env.MM3A_REQUIRE_UI_GEOMETRY === '1';

function parseArgs(argv) {
  let screenshotDir = path.join(os.tmpdir(), 'mm3a-e2e-ux');
  let saveScreenshots = true;
  let skipBuild = false;
  let dpr = 2;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--skip-build') {
      skipBuild = true;
    } else if (arg === '--no-screenshots') {
      saveScreenshots = false;
    } else if (arg === '--screenshot-dir') {
      const value = argv[i + 1];
      if (!value) {
        throw new Error('--screenshot-dir 缺少目录路径参数');
      }
      screenshotDir = path.resolve(process.cwd(), value);
      saveScreenshots = true;
      i += 1;
    } else if (arg.startsWith('--screenshot-dir=')) {
      const value = arg.slice('--screenshot-dir='.length);
      if (!value) {
        throw new Error('--screenshot-dir 缺少目录路径参数');
      }
      screenshotDir = path.resolve(process.cwd(), value);
      saveScreenshots = true;
    } else if (arg === '--dpr') {
      const value = Number(argv[i + 1]);
      if (!Number.isFinite(value) || value < 1 || value > 3) {
        throw new Error('--dpr 必须为 1 到 3 之间的数值');
      }
      dpr = value;
      i += 1;
    } else if (arg.startsWith('--dpr=')) {
      const value = Number(arg.slice('--dpr='.length));
      if (!Number.isFinite(value) || value < 1 || value > 3) {
        throw new Error('--dpr 必须为 1 到 3 之间的数值');
      }
      dpr = value;
    } else if (arg === '--help' || arg === '-h') {
      console.log(
        [
          'Usage: node scripts/verify_studio_e2e_ux.mjs [options]',
          '',
          'Options:',
          '  --screenshot-dir <dir>  Export PNG screenshots to <dir> (default: /tmp/mm3a-e2e-ux)',
          '  --no-screenshots        Run all assertions without writing PNG files',
          '  --skip-build            Skip pre-flight production build + dist purity check',
          '  --dpr <1..3>            Device pixel ratio for viewport & screenshots (default: 2)',
        ].join('\n'),
      );
      process.exit(0);
    } else {
      throw new Error(`未知参数: ${arg}`);
    }
  }

  return { screenshotDir, saveScreenshots, skipBuild, dpr };
}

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

function formatTable(headers, rows) {
  const widths = headers.map((h, i) =>
    Math.max(h.length, ...rows.map((r) => String(r[i] ?? '').length)),
  );
  const line = (cols) => `| ${cols.map((c, i) => String(c ?? '').padEnd(widths[i])).join(' | ')} |`;
  const sep = `|-${widths.map((w) => '-'.repeat(w)).join('-|-')}-|`;
  return [line(headers), sep, ...rows.map(line)].join('\n');
}

async function waitForSelector(cdp, selector, timeoutMs = 10_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const found = await cdp.evaluate(
      `Boolean(document.querySelector(${JSON.stringify(selector)}))`,
    );
    if (found) return;
    await delay(80);
  }
  throw new Error(`等待元素超时: ${selector}`);
}

async function waitFrames(cdp, count = 4) {
  await cdp.evaluate(`new Promise((resolve) => {
    let remaining = ${count};
    function step() {
      if (--remaining <= 0) {
        setTimeout(resolve, 45);
      } else {
        requestAnimationFrame(step);
      }
    }
    requestAnimationFrame(step);
  })`);
}

async function setViewport(cdp, width, height, dpr, mobile = false) {
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: dpr,
    mobile,
  });
  await waitFrames(cdp, 4);
}

async function navigateAndReady(cdp, url, readySelector) {
  await cdp.send('Page.navigate', { url });
  await waitForSelector(cdp, readySelector, 15_000);
  await cdp.evaluate(`(async () => {
    const deadline = Date.now() + 5000;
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
  await waitFrames(cdp, 5);
}

async function getElementCenter(cdp, selector, scrollIntoView = true) {
  const box = await cdp.evaluate(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!el) return null;
    if (${scrollIntoView}) {
      el.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
    }
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return null;
    return {
      x: r.left + r.width * 0.5,
      y: r.top + r.height * 0.5,
      left: r.left,
      top: r.top,
      width: r.width,
      height: r.height,
      disabled: Boolean(el.disabled || el.getAttribute('aria-disabled') === 'true'),
    };
  })()`);
  if (!box) {
    throw new Error(`未找到可见元素: ${selector}`);
  }
  return box;
}

async function realClick(cdp, selector, { button = 'left', waitMs = 90 } = {}) {
  const box = await getElementCenter(cdp, selector, true);
  await waitFrames(cdp, 2);
  const settledBox = await getElementCenter(cdp, selector, false);
  const x = Math.round(settledBox.x);
  const y = Math.round(settledBox.y);
  const buttonsMask = button === 'right' ? 2 : 1;

  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x,
    y,
    button: 'none',
    buttons: 0,
  });
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    x,
    y,
    button,
    buttons: buttonsMask,
    clickCount: 1,
  });
  await delay(25);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    x,
    y,
    button,
    buttons: 0,
    clickCount: 1,
  });
  if (waitMs > 0) {
    await delay(waitMs);
  }
  await waitFrames(cdp, 3);
  return box;
}

async function realDrag(cdp, startX, startY, endX, endY, { steps = 10, stepDelayMs = 18 } = {}) {
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: Math.round(startX),
    y: Math.round(startY),
    button: 'none',
    buttons: 0,
  });
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    x: Math.round(startX),
    y: Math.round(startY),
    button: 'left',
    buttons: 1,
    clickCount: 1,
  });
  await delay(20);
  for (let s = 1; s <= steps; s += 1) {
    const t = s / steps;
    const x = Math.round(startX + (endX - startX) * t);
    const y = Math.round(startY + (endY - startY) * t);
    await cdp.send('Input.dispatchMouseEvent', {
      type: 'mouseMoved',
      x,
      y,
      button: 'left',
      buttons: 1,
    });
    await delay(stepDelayMs);
  }
  const midDragHook = await cdp.evaluate(`(() => ({
    draggingSegments: document.querySelectorAll('[data-dragging="1"]').length,
  }))()`);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    x: Math.round(endX),
    y: Math.round(endY),
    button: 'left',
    buttons: 0,
    clickCount: 1,
  });
  await delay(140);
  await waitFrames(cdp, 5);
  return midDragHook;
}

async function captureScreenshot(cdp, options, filename, { transparent = false } = {}) {
  if (!options.saveScreenshots) return null;
  fs.mkdirSync(options.screenshotDir, { recursive: true });
  if (transparent) {
    await cdp.send('Emulation.setDefaultBackgroundColorOverride', {
      color: { r: 0, g: 0, b: 0, a: 0 },
    });
  }
  await waitFrames(cdp, 3);
  const { data } = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    fromSurface: true,
  });
  if (transparent) {
    await cdp.send('Emulation.setDefaultBackgroundColorOverride');
  }
  const outPath = path.join(options.screenshotDir, filename);
  fs.writeFileSync(outPath, Buffer.from(data, 'base64'));
  return outPath;
}

async function captureImmediateScreenshot(cdp, options, filename) {
  if (!options.saveScreenshots) return null;
  fs.mkdirSync(options.screenshotDir, { recursive: true });
  const { data } = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    fromSurface: true,
  });
  const outPath = path.join(options.screenshotDir, filename);
  fs.writeFileSync(outPath, Buffer.from(data, 'base64'));
  return outPath;
}

async function verifySegmentMidflightSlide(
  cdp,
  options,
  { slotName, fromId, toId, axis, screenshotName, scrollSelector = null, minMarginPx = 8 },
) {
  const trackSel = `[data-liquid-segment-slot="${slotName}"]`;
  const fromSel = `${trackSel} button[data-segment-id="${fromId}"]`;
  const toSel = `${trackSel} button[data-segment-id="${toId}"]`;
  const thumbSel = `${trackSel} .lg-seg-thumb`;

  // 1. 先切回起点并彻底停稳
  await realClick(cdp, fromSel, { waitMs: 520 });
  if (scrollSelector) {
    await cdp.evaluate(`(() => {
      document.querySelector(${JSON.stringify(scrollSelector)})?.scrollIntoView({
        block: 'center',
        inline: 'nearest',
        behavior: 'instant',
      });
    })()`);
    await waitFrames(cdp, 3);
  }

  const setup = await cdp.evaluate(`(() => {
    const track = document.querySelector(${JSON.stringify(trackSel)});
    const thumb = document.querySelector(${JSON.stringify(thumbSel)});
    const targetBtn = document.querySelector(${JSON.stringify(toSel)});
    if (!track || !thumb || !targetBtn) return null;
    const tr = thumb.getBoundingClientRect();
    const br = targetBtn.getBoundingClientRect();
    return {
      startCoord: ${axis === 'horizontal' ? 'tr.left' : 'tr.top'},
      endCoord: ${axis === 'horizontal' ? 'br.left' : 'br.top'},
      clickX: Math.round(br.left + br.width * 0.5),
      clickY: Math.round(br.top + br.height * 0.5),
      initialEngine: track.dataset.opticalEngine || '',
    };
  })()`);
  if (!setup) {
    throw new Error(`未找到滑移验证目标: ${slotName} (${fromId} -> ${toId})`);
  }

  const lowBound = Math.min(setup.startCoord, setup.endCoord) + minMarginPx;
  const highBound = Math.max(setup.startCoord, setup.endCoord) - minMarginPx;
  const span = Math.abs(setup.endCoord - setup.startCoord);

  // 在页面内挂轻薄 MutationObserver 全帧记录真实 WebGL2 遥测，避免截图回读阻塞导致漏采峰值帧
  await cdp.evaluate(`(() => {
    const track = document.querySelector(${JSON.stringify(trackSel)});
    const thumb = document.querySelector(${JSON.stringify(thumbSel)});
    if (!track || !thumb) return;
    if (window.__mm3aMidflightObs) {
      window.__mm3aMidflightObs.disconnect();
    }
    const frames = [];
    const tStart = performance.now();
    const recordFrame = () => {
      const canvas = track.querySelector('canvas[data-liquid-droplet-canvas="1"]');
      const navContainer = track.closest('nav');
      let navHorizScrollbarH = 0;
      let navOverflowXHidden = true;
      if (navContainer) {
        const navStyle = getComputedStyle(navContainer);
        navOverflowXHidden = navStyle.overflowX === 'hidden' || navStyle.overflowX === 'clip';
        const borderY =
          (Number.parseFloat(navStyle.borderTopWidth) || 0) +
          (Number.parseFloat(navStyle.borderBottomWidth) || 0);
        navHorizScrollbarH = Math.max(
          0,
          Math.round(navContainer.offsetHeight - navContainer.clientHeight - borderY),
        );
      }
      const r = thumb.getBoundingClientRect();
      frames.push({
        elapsedMs: Math.round(performance.now() - tStart),
        coord: Math.round((${axis === 'horizontal' ? 'r.left' : 'r.top'}) * 100) / 100,
        opticalEngine: track.dataset.opticalEngine || '',
        glActive: track.dataset.glActive || '0',
        dropletAlpha: Number(track.dataset.dropletAlpha || '0'),
        scaleX: Number(track.dataset.dropletScaleX || '1'),
        scaleY: Number(track.dataset.dropletScaleY || '1'),
        dispersionGain: Number(track.dataset.dispersionGain || '0'),
        jellyEnergy: Number(track.dataset.jellyEnergy || '0'),
        glErrors: Number(canvas?.dataset.glErrors || '0'),
        navHorizScrollbarH,
        navOverflowXHidden,
      });
    };
    const obs = new MutationObserver(recordFrame);
    obs.observe(track, {
      attributes: true,
      attributeFilter: [
        'data-gl-active',
        'data-droplet-alpha',
        'data-droplet-scale-x',
        'data-droplet-scale-y',
        'data-dispersion-gain',
      ],
    });
    window.__mm3aMidflightObs = obs;
    window.__mm3aMidflightFrames = frames;
  })()`);

  // 2. 派发真实指针点击但不阻塞等待动画结束
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: setup.clickX,
    y: setup.clickY,
    button: 'none',
    buttons: 0,
  });
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    x: setup.clickX,
    y: setup.clickY,
    button: 'left',
    buttons: 1,
    clickCount: 1,
  });
  await delay(12);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    x: setup.clickX,
    y: setup.clickY,
    button: 'left',
    buttons: 0,
    clickCount: 1,
  });

  // 3. 高频采样中段帧并在 WebGL2 液滴掠过中间项时定格抓拍 Retina 实拍图
  const t0 = Date.now();
  const samples = [];
  let capturedShotPath = null;
  while (Date.now() - t0 < 400) {
    await delay(8);
    const snap = await cdp.evaluate(`(() => {
      const track = document.querySelector(${JSON.stringify(trackSel)});
      const thumb = document.querySelector(${JSON.stringify(thumbSel)});
      if (!track || !thumb) return null;
      const canvas = track.querySelector('canvas[data-liquid-droplet-canvas="1"]');
      const navContainer = track.closest('nav');
      let navHorizScrollbarH = 0;
      let navOverflowXHidden = true;
      if (navContainer) {
        const navStyle = getComputedStyle(navContainer);
        navOverflowXHidden = navStyle.overflowX === 'hidden' || navStyle.overflowX === 'clip';
        const borderY =
          (Number.parseFloat(navStyle.borderTopWidth) || 0) +
          (Number.parseFloat(navStyle.borderBottomWidth) || 0);
        navHorizScrollbarH = Math.max(
          0,
          Math.round(navContainer.offsetHeight - navContainer.clientHeight - borderY),
        );
      }
      const r = thumb.getBoundingClientRect();
      return {
        coord: Math.round((${axis === 'horizontal' ? 'r.left' : 'r.top'}) * 100) / 100,
        animating: thumb.dataset.animating === '1',
        opticalEngine: track.dataset.opticalEngine || '',
        glActive: track.dataset.glActive || '0',
        dropletAlpha: Number(track.dataset.dropletAlpha || '0'),
        scaleX: Number(track.dataset.dropletScaleX || '1'),
        scaleY: Number(track.dataset.dropletScaleY || '1'),
        dispersionGain: Number(track.dataset.dispersionGain || '0'),
        jellyEnergy: Number(track.dataset.jellyEnergy || '0'),
        glErrors: Number(canvas?.dataset.glErrors || '0'),
        navHorizScrollbarH,
        navOverflowXHidden,
      };
    })()`);
    if (!snap) break;
    const elapsedMs = Date.now() - t0;
    const progress = span > 0 ? Math.abs(snap.coord - setup.startCoord) / span : 1;
    samples.push({ elapsedMs, progress: Math.round(progress * 100) / 100, ...snap });

    const isMidRange = snap.coord > lowBound && snap.coord < highBound;
    if (
      !capturedShotPath &&
      screenshotName &&
      isMidRange &&
      progress >= 0.14 &&
      progress <= 0.72 &&
      snap.opticalEngine === 'webgl2' &&
      snap.glActive === '1' &&
      snap.dropletAlpha > 0.5 &&
      snap.dispersionGain > 0.5
    ) {
      capturedShotPath = await captureImmediateScreenshot(cdp, options, screenshotName);
    }

    if (elapsedMs > 200 && !snap.animating && snap.glActive === '0' && capturedShotPath) {
      break;
    }
  }

  // 等待 3-DOF 果冻弹簧完全停稳，核验静息 0% GPU 与零重影，并回收全帧遥测
  await delay(520);
  await waitFrames(cdp, 3);
  const { settled, observedFrames } = await cdp.evaluate(`(() => {
    if (window.__mm3aMidflightObs) {
      window.__mm3aMidflightObs.disconnect();
      delete window.__mm3aMidflightObs;
    }
    const observedFrames = Array.isArray(window.__mm3aMidflightFrames)
      ? window.__mm3aMidflightFrames
      : [];
    delete window.__mm3aMidflightFrames;
    const track = document.querySelector(${JSON.stringify(trackSel)});
    const canvas = track?.querySelector('canvas[data-liquid-droplet-canvas="1"]');
    const navContainer = track?.closest('nav') ?? null;
    let navHorizScrollbarH = 0;
    let navOverflowXHidden = true;
    if (navContainer) {
      const navStyle = getComputedStyle(navContainer);
      navOverflowXHidden = navStyle.overflowX === 'hidden' || navStyle.overflowX === 'clip';
      const borderY =
        (Number.parseFloat(navStyle.borderTopWidth) || 0) +
        (Number.parseFloat(navStyle.borderBottomWidth) || 0);
      navHorizScrollbarH = Math.max(
        0,
        Math.round(navContainer.offsetHeight - navContainer.clientHeight - borderY),
      );
    }
    return {
      observedFrames,
      settled: {
        opticalEngine: track?.dataset.opticalEngine || '',
        glActive: track?.dataset.glActive || '0',
        dropletAlpha: Number(track?.dataset.dropletAlpha || '0'),
        glErrors: Number(canvas?.dataset.glErrors || '0'),
        navHorizScrollbarH,
        navOverflowXHidden,
      },
    };
  })()`);

  const allSamples = observedFrames.length > 0 ? observedFrames : samples;
  const midRefractSamples = allSamples.filter(
    (s) =>
      s.coord > lowBound &&
      s.coord < highBound &&
      s.opticalEngine === 'webgl2' &&
      s.glActive === '1' &&
      s.dropletAlpha > 0.5 &&
      s.dispersionGain > 0.5,
  );

  const activeSamples = allSamples.filter(
    (s) => s.opticalEngine === 'webgl2' && s.glActive === '1',
  );
  const maxDropletAlpha = activeSamples.reduce((acc, s) => Math.max(acc, s.dropletAlpha), 0);
  const maxDispersionGain = activeSamples.reduce((acc, s) => Math.max(acc, s.dispersionGain), 0);
  const maxScaleX = activeSamples.reduce((acc, s) => Math.max(acc, s.scaleX), 1);
  const maxScaleY = activeSamples.reduce((acc, s) => Math.max(acc, s.scaleY), 1);
  const maxGlErrors = Math.max(
    settled.glErrors,
    allSamples.reduce((acc, s) => Math.max(acc, s.glErrors), 0),
  );
  const maxNavHorizScrollbarH = Math.max(
    settled.navHorizScrollbarH ?? 0,
    allSamples.reduce((acc, s) => Math.max(acc, s.navHorizScrollbarH ?? 0), 0),
  );
  const navOverflowXHidden =
    (settled.navOverflowXHidden ?? true) && allSamples.every((s) => s.navOverflowXHidden !== false);
  const scalePassed = axis === 'horizontal' ? maxScaleY > 1.12 : maxScaleX > 1.04;
  const settledPassed =
    settled.opticalEngine === 'webgl2' &&
    settled.glActive === '0' &&
    settled.dropletAlpha === 0 &&
    maxGlErrors === 0;

  return {
    passed:
      midRefractSamples.length >= 1 &&
      scalePassed &&
      settledPassed &&
      navOverflowXHidden &&
      maxNavHorizScrollbarH === 0 &&
      (!options.saveScreenshots || !screenshotName || Boolean(capturedShotPath)),
    startCoord: Math.round(setup.startCoord * 100) / 100,
    endCoord: Math.round(setup.endCoord * 100) / 100,
    midCount: midRefractSamples.length,
    midCoords: midRefractSamples.slice(0, 4).map((s) => `${s.coord}@${s.elapsedMs}ms`),
    opticalEngine: settled.opticalEngine || setup.initialEngine,
    maxDropletAlpha: Math.round(maxDropletAlpha * 1000) / 1000,
    maxDispersionGain: Math.round(maxDispersionGain * 1000) / 1000,
    maxScaleX: Math.round(maxScaleX * 1000) / 1000,
    maxScaleY: Math.round(maxScaleY * 1000) / 1000,
    settledGlActive: settled.glActive,
    settledDropletAlpha: settled.dropletAlpha,
    glErrors: maxGlErrors,
    maxNavHorizScrollbarH,
    navOverflowXHidden,
    capturedShotPath,
  };
}
async function scrollMainToTop(cdp) {
  await cdp.evaluate(`(() => {
    const main = document.querySelector('[data-testid="studio-main"]');
    if (main) main.scrollTop = 0;
  })()`);
  await waitFrames(cdp, 2);
}

async function measureMainPageGeometry(cdp) {
  return cdp.evaluate(`(() => {
    const round2 = (v) => Math.round(v * 100) / 100;
    const header = document.querySelector('[data-testid="studio-header"]');
    const sidebar = document.querySelector('[data-testid="studio-sidebar"]');
    const assistant = document.querySelector('[data-testid="studio-assistant-slot"]');
    const deviceCard = document.querySelector('[data-testid="studio-device-status"]');
    const main = document.querySelector('[data-testid="studio-main"]');
    const pageContainer = document.querySelector('[data-ui-primitive="page-container"]');
    const activeNavBtn = document.querySelector(
      '[data-testid="studio-sidebar"] button[data-nav-id][data-active="1"]',
    );
    const navThumb = activeNavBtn?.closest('[data-liquid-segment-slot]')?.querySelector('.lg-seg-thumb');
    const heading = header ? header.querySelector('h2') : null;
    if (!header || !sidebar || !assistant || !deviceCard || !main) {
      throw new Error('缺少关键布局锚点元素');
    }
    const hr = header.getBoundingClientRect();
    const sr = sidebar.getBoundingClientRect();
    const ar = assistant.getBoundingClientRect();
    const dr = deviceCard.getBoundingClientRect();
    const mr = main.getBoundingClientRect();
    const pcr = pageContainer ? pageContainer.getBoundingClientRect() : null;
    const thumbTransform = navThumb ? getComputedStyle(navThumb).transform : '';
    const thumbTranslateY = navThumb ? round2(navThumb.getBoundingClientRect().top - sr.top) : null;
    return {
      heading: (heading?.textContent || '').trim(),
      theme: document.documentElement.dataset.theme || '',
      glass: document.documentElement.dataset.glass || '',
      glassIntensity: document.documentElement.dataset.glassIntensity || '',
      headerHeight: round2(hr.height),
      sidebarWidth: round2(sr.width),
      assistantTop: round2(ar.top),
      assistantHeight: round2(ar.height),
      deviceCardTop: round2(dr.top),
      deviceCardHeight: round2(dr.height),
      mainWidth: round2(mr.width),
      pageContainerWidth: pcr ? round2(pcr.width) : 0,
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
      mainScrollWidth: main.scrollWidth,
      mainClientWidth: main.clientWidth,
      thumbTransform,
      thumbTranslateY: thumbTranslateY !== null ? round2(thumbTranslateY) : null,
    };
  })()`);
}

async function auditNoLateNightBanner(cdp) {
  return cdp.evaluate(`(() => {
    const offending = [];
    const fixedEls = Array.from(document.querySelectorAll('body *'));
    for (const el of fixedEls) {
      const style = getComputedStyle(el);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      const text = (el.textContent || '').trim();
      if (!text.includes('深夜伴听')) continue;
      const pos = style.position;
      const isToastOrBanner =
        pos === 'fixed' ||
        pos === 'sticky' ||
        el.getAttribute('role') === 'status' ||
        el.getAttribute('role') === 'alert' ||
        el.dataset.uiPrimitive === 'status-banner';
      if (isToastOrBanner) {
        const r = el.getBoundingClientRect();
        if (r.width > 0 && r.height > 0) {
          offending.push({
            tag: el.tagName.toLowerCase(),
            role: el.getAttribute('role') || '',
            position: pos,
            text: text.slice(0, 60),
          });
        }
      }
    }
    return offending;
  })()`);
}

async function auditNoLowOpacityControls(cdp) {
  return cdp.evaluate(`(() => {
    const offenders = [];
    const candidates = Array.from(
      document.querySelectorAll('button, input, select, textarea, a, [role="radio"], [role="switch"], [role="menuitem"], [data-ui-primitive]')
    );
    for (const el of candidates) {
      if (el.getAttribute('aria-hidden') === 'true') continue;
      if (el.classList.contains('eq-v-fader-input')) continue;
      if (el.classList.contains('invisible')) continue;
      if (el.tagName === 'INPUT' && el.type === 'file') continue;
      if (el.closest('svg[aria-hidden="true"]')) continue;
      const style = getComputedStyle(el);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      const r = el.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) continue;
      const opacity = Number(style.opacity);
      if (Number.isFinite(opacity) && opacity < 0.6) {
        const text = (el.textContent || el.getAttribute('aria-label') || '').trim().slice(0, 50);
        offenders.push({
          tag: el.tagName.toLowerCase(),
          text,
          opacity: Math.round(opacity * 100) / 100,
          disabled: Boolean(el.disabled || el.getAttribute('aria-disabled') === 'true'),
          className: String(el.className || '').slice(0, 90),
        });
      }
    }
    return offenders;
  })()`);
}

function runPreflightBuild() {
  console.log('[UI-E2E] 预检：构建 @mm3a/studio 生产包并验证产物纯净度...');
  const buildRes = spawnSync('pnpm', ['--filter', '@mm3a/studio', 'build'], {
    cwd: REPO_ROOT,
    stdio: 'inherit',
  });
  if (buildRes.status !== 0) {
    throw new Error(`前端生产构建失败（exit=${buildRes.status}）`);
  }
  const purityRes = spawnSync('node', ['scripts/verify_dist_purity.mjs'], {
    cwd: REPO_ROOT,
    stdio: 'inherit',
  });
  if (purityRes.status !== 0) {
    throw new Error(`生产包纯净度检查失败（exit=${purityRes.status}）`);
  }
}

async function run() {
  const options = parseArgs(process.argv.slice(2));
  const browserPath = detectBrowserBinary();
  if (!browserPath) {
    const msg =
      '未检测到本机 Chrome / Chromium 可执行文件（可设置 CHROME_PATH 或安装 google-chrome / chromium）。';
    if (REQUIRE_BROWSER) {
      console.error(`[UI-E2E] FAIL: ${msg}`);
      process.exit(1);
    }
    console.warn(`[UI-E2E] SKIP: ${msg}`);
    process.exit(0);
  }

  if (!options.skipBuild) {
    runPreflightBuild();
  }

  console.log(`[UI-E2E] 使用浏览器: ${browserPath}`);
  if (options.saveScreenshots) {
    console.log(`[UI-E2E] 截图输出目录: ${options.screenshotDir} (DPR=${options.dpr}x)`);
  }

  const vitePort = await getFreePort();
  const cdpPort = await getFreePort();
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm3a-ui-e2e-'));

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

  const results = [];
  const failures = [];
  const screenshots = [];

  const record = (suite, check, passed, detail) => {
    results.push({ suite, check, passed, detail });
    if (!passed) {
      failures.push(`[${suite}] ${check}: ${detail}`);
    }
  };

  const saveShot = async (filename, opts) => {
    const outPath = await captureScreenshot(cdp, options, filename, opts);
    if (outPath) screenshots.push(filename);
    return outPath;
  };

  try {
    const viteBin = path.join(STUDIO_DIR, 'node_modules', '.bin', 'vite');
    viteProc = spawn(viteBin, ['--host', '127.0.0.1', '--port', String(vitePort), '--strictPort'], {
      cwd: STUDIO_DIR,
      detached: process.platform !== 'win32',
      stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, FORCE_COLOR: '0' },
    });

    const baseUrl = `http://127.0.0.1:${vitePort}`;
    await waitForHttpOk(baseUrl, 20_000, 'Vite preview server');
    console.log(`[UI-E2E] 本地离线 Mock 预览服务已就绪: ${baseUrl}`);

    chromeProc = spawn(
      browserPath,
      [
        '--headless=new',
        '--use-gl=angle',
        '--use-angle=swiftshader',
        '--enable-unsafe-swiftshader',
        '--ignore-gpu-blocklist',
        '--disable-dev-shm-usage',
        '--no-first-run',
        '--no-default-browser-check',
        '--disable-background-networking',
        '--disable-sync',
        '--force-color-profile=srgb',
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

    // =========================================================================
    // Suite 1: 主窗口 1220×780 暗黑（starlight-monitor）全 7 页真实点击巡检
    // =========================================================================
    await setViewport(cdp, DESKTOP_VIEWPORT.width, DESKTOP_VIEWPORT.height, options.dpr);
    await navigateAndReady(
      cdp,
      `${baseUrl}/?theme=starlight-monitor&locale=zh-CN`,
      '[data-testid="studio-sidebar"]',
    );
    await waitForSelector(cdp, '[data-testid="studio-assistant-slot"]', 10_000);

    const anchorKeys = [
      'headerHeight',
      'sidebarWidth',
      'assistantTop',
      'assistantHeight',
      'deviceCardTop',
      'deviceCardHeight',
      'mainWidth',
    ];
    const pageGeoms = [];
    const navThumbYs = [];
    const lateNightOffendersAll = [];
    const lowOpacityOffendersAll = [];

    for (const pageId of NAV_PAGES) {
      await realClick(cdp, `button[data-nav-id="${pageId}"]`, { waitMs: 180 });
      await scrollMainToTop(cdp);
      const geom = await measureMainPageGeometry(cdp);
      pageGeoms.push({ pageId, ...geom });
      navThumbYs.push(geom.thumbTranslateY);

      const overflow =
        geom.docScrollWidth > geom.docClientWidth || geom.mainScrollWidth > geom.mainClientWidth;
      record(
        'Main-1220',
        `Navigate & overflow (${pageId})`,
        !overflow && geom.heading.length > 0,
        `title="${geom.heading}", thumbY=${geom.thumbTranslateY}px, main=${geom.mainScrollWidth}/${geom.mainClientWidth}`,
      );

      const lateNight = await auditNoLateNightBanner(cdp);
      if (lateNight.length > 0) {
        lateNightOffendersAll.push({ pageId, items: lateNight });
      }
      const lowOpacity = await auditNoLowOpacityControls(cdp);
      if (lowOpacity.length > 0) {
        lowOpacityOffendersAll.push({ pageId, items: lowOpacity });
      }
    }

    const baseGeom = pageGeoms[0];
    let maxAnchorDelta = 0;
    let worstAnchorKey = 'none';
    for (const key of anchorKeys) {
      for (const g of pageGeoms) {
        const d = Math.round(Math.abs(g[key] - baseGeom[key]) * 100) / 100;
        if (d > maxAnchorDelta) {
          maxAnchorDelta = d;
          worstAnchorKey = `${g.pageId}.${key}`;
        }
      }
    }
    record(
      'Main-1220',
      '7-page zero layout shift (Δ === 0 px)',
      maxAnchorDelta === 0,
      `maxDelta=${maxAnchorDelta}px (${worstAnchorKey})`,
    );

    const thumbMovedMonotonic =
      navThumbYs.every((v) => typeof v === 'number') &&
      navThumbYs.every((v, idx) => idx === 0 || v > navThumbYs[idx - 1]);
    record(
      'Main-1220',
      'Nav LiquidGlassSegment capsule translates across all 7 tabs',
      thumbMovedMonotonic,
      `Y=[${navThumbYs.join(', ')}]`,
    );

    record(
      'Main-1220',
      'No persistent bottom-right late-night banner',
      lateNightOffendersAll.length === 0,
      lateNightOffendersAll.length === 0
        ? '0 persistent banners'
        : JSON.stringify(lateNightOffendersAll),
    );

    // 切回控制台拍暗色标准图，同时实测侧栏纵向液滴滑移中段位移与折射（主控台 -> 设置）
    await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 420 });
    await scrollMainToTop(cdp);
    await saveShot('01-console-dark-1220.png');

    const sidebarMidflight = await verifySegmentMidflightSlide(cdp, options, {
      slotName: 'main-nav-listen',
      fromId: 'console',
      toId: 'light_sleep',
      axis: 'vertical',
      screenshotName: '16-midflight-sidebar-vertical.png',
      minMarginPx: 12,
    });
    if (sidebarMidflight.capturedShotPath) {
      screenshots.push('16-midflight-sidebar-vertical.png');
    }
    record(
      'Main-1220',
      'Sidebar vertical LiquidGlassSegment mid-flight slide & WebGL2 refraction (console -> light_sleep)',
      sidebarMidflight.passed,
      `startY=${sidebarMidflight.startCoord} -> mid=[${sidebarMidflight.midCoords.join(', ')}] -> endY=${sidebarMidflight.endCoord}, engine=${sidebarMidflight.opticalEngine}, alpha=${sidebarMidflight.maxDropletAlpha}, disp=${sidebarMidflight.maxDispersionGain}, scaleX=${sidebarMidflight.maxScaleX}, navBarH=${sidebarMidflight.maxNavHorizScrollbarH}px(overflowXHidden=${sidebarMidflight.navOverflowXHidden}), settled=${sidebarMidflight.settledGlActive}/${sidebarMidflight.settledDropletAlpha}, err=${sidebarMidflight.glErrors}`,
    );
    await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 260 });
    await scrollMainToTop(cdp);

    await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('offline')`);
    await waitFrames(cdp, 4);
    const offlineLowOpacityConsole = await auditNoLowOpacityControls(cdp);
    await realClick(cdp, 'button[data-nav-id="light_sleep"]', { waitMs: 140 });
    const offlineLowOpacityLight = await auditNoLowOpacityControls(cdp);
    await realClick(cdp, 'button[data-nav-id="settings"]', { waitMs: 140 });
    const offlineLowOpacitySettings = await auditNoLowOpacityControls(cdp);
    await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
    await waitFrames(cdp, 4);

    const combinedLowOpacity = [
      ...lowOpacityOffendersAll,
      ...(offlineLowOpacityConsole.length > 0
        ? [{ pageId: 'offline/console', items: offlineLowOpacityConsole }]
        : []),
      ...(offlineLowOpacityLight.length > 0
        ? [{ pageId: 'offline/light_sleep', items: offlineLowOpacityLight }]
        : []),
      ...(offlineLowOpacitySettings.length > 0
        ? [{ pageId: 'offline/settings', items: offlineLowOpacitySettings }]
        : []),
    ];
    record(
      'Main-1220',
      'No low-contrast opacity < 0.6 in connected/offline/disabled states',
      combinedLowOpacity.length === 0,
      combinedLowOpacity.length === 0
        ? '0 low-opacity controls'
        : JSON.stringify(combinedLowOpacity.slice(0, 4)),
    );

    // =========================================================================
    // Suite 2: 全屏 1920×1080 排布专项 + 8 段 PEQ 完整同屏 + AI 听感调音助手
    // =========================================================================
    await setViewport(cdp, FULLSCREEN_VIEWPORT.width, FULLSCREEN_VIEWPORT.height, options.dpr);
    await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 180 });
    await scrollMainToTop(cdp);
    const consoleFs = await measureMainPageGeometry(cdp);
    const vuDbCheck = await cdp.evaluate(`(() => {
      const left = document.querySelector('[data-testid="vu-meter-left-db"]');
      const right = document.querySelector('[data-testid="vu-meter-right-db"]');
      return {
        leftLines: left ? left.getClientRects().length : 0,
        rightLines: right ? right.getClientRects().length : 0,
        leftText: (left?.textContent || '').trim(),
        rightText: (right?.textContent || '').trim(),
      };
    })()`);
    const consoleFsRatio =
      consoleFs.mainWidth > 0 ? consoleFs.pageContainerWidth / consoleFs.mainWidth : 0;
    record(
      'Fullscreen-1920',
      'Console balanced expansion, single-line VU dB & zero overflow',
      consoleFs.docScrollWidth <= consoleFs.docClientWidth &&
        consoleFs.mainScrollWidth <= consoleFs.mainClientWidth &&
        consoleFs.pageContainerWidth >= 1400 &&
        consoleFsRatio >= 0.82 &&
        vuDbCheck.leftLines === 1 &&
        vuDbCheck.rightLines === 1,
      `container=${consoleFs.pageContainerWidth}px / main=${consoleFs.mainWidth}px (${Math.round(consoleFsRatio * 100)}%), vuLines=${vuDbCheck.leftLines}/${vuDbCheck.rightLines} (${vuDbCheck.leftText} / ${vuDbCheck.rightText})`,
    );
    await saveShot('14-console-fullscreen-1920.png');

    await realClick(cdp, 'button[data-nav-id="eq_community"]', { waitMs: 220 });
    await scrollMainToTop(cdp);

    const eqFsMetrics = await cdp.evaluate(`(() => {
      const strip = document.querySelector('[data-testid="eq-channel-strip"]');
      const scrollBox = strip ? strip.querySelector('.eq-strip-scroll') : null;
      const container = document.querySelector('[data-ui-primitive="page-container"]');
      const main = document.querySelector('[data-testid="studio-main"]');
      if (!strip || !scrollBox || !container || !main) {
        throw new Error('EQ 页面缺少关键容器');
      }
      const stripRect = strip.getBoundingClientRect();
      const bands = [];
      for (let i = 0; i < 8; i += 1) {
        const el = document.querySelector('[data-testid="eq-channel-band-' + i + '"]');
        if (!el) continue;
        const r = el.getBoundingClientRect();
        bands.push({
          index: i,
          left: Math.round(r.left * 10) / 10,
          right: Math.round(r.right * 10) / 10,
          width: Math.round(r.width * 10) / 10,
          clipped:
            r.left < stripRect.left - 1 ||
            r.right > stripRect.right + 1 ||
            r.right > window.innerWidth + 1,
        });
      }
      return {
        bandCount: bands.length,
        clippedBands: bands.filter((b) => b.clipped),
        stripScrollWidth: scrollBox.scrollWidth,
        stripClientWidth: scrollBox.clientWidth,
        containerWidth: Math.round(container.getBoundingClientRect().width),
        mainWidth: Math.round(main.getBoundingClientRect().width),
        gridCols: getComputedStyle(scrollBox).display,
      };
    })()`);

    const eqFsOk =
      eqFsMetrics.bandCount === 8 &&
      eqFsMetrics.clippedBands.length === 0 &&
      eqFsMetrics.stripScrollWidth <= eqFsMetrics.stripClientWidth + 1 &&
      eqFsMetrics.containerWidth >= 1400;
    record(
      'Fullscreen-1920',
      'EQ all 8 PEQ faders visible without clipping or dead whitespace',
      eqFsOk,
      `bands=${eqFsMetrics.bandCount}, clipped=${eqFsMetrics.clippedBands.length}, strip=${eqFsMetrics.stripScrollWidth}/${eqFsMetrics.stripClientWidth}, container=${eqFsMetrics.containerWidth}/${eqFsMetrics.mainWidth}px, display=${eqFsMetrics.gridCols}`,
    );

    // 真实交互 AI 听感调音助手：展开 -> 输入自然语言 -> 生成 -> 校验 8 段 & preGain <= 0 -> 载入调音台预览
    const beforePreviewGains = await cdp.evaluate(`(() => {
      return Array.from({ length: 8 }, (_, i) => {
        const inp = document.querySelector('[data-testid="eq-channel-band-' + i + '"] input[type="range"]');
        return inp ? Number(inp.value) : null;
      });
    })()`);

    await realClick(cdp, '[data-ui-primitive="ai-peq-assistant"] button[aria-expanded]', {
      waitMs: 140,
    });
    await waitForSelector(cdp, '#ai-peq-prompt-input', 5_000);

    const promptValue = '低频收紧一点，人声靠前，高频柔和耐听';
    await cdp.evaluate(`(() => {
      const input = document.querySelector('#ai-peq-prompt-input');
      if (!input) throw new Error('未找到 AI 提示词输入框');
      input.focus();
      input.value = ${JSON.stringify(promptValue)};
      input.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    await waitFrames(cdp, 2);

    // 点击生成按钮（位于输入框同行的主按钮）
    await realClick(cdp, '[data-ui-primitive="ai-peq-assistant"] #ai-peq-prompt-input + button', {
      waitMs: 220,
    });
    await waitForSelector(cdp, '[data-ui-primitive="ai-peq-assistant"] tbody tr', 6_000);

    const aiProposal = await cdp.evaluate(`(() => {
      const panel = document.querySelector('[data-ui-primitive="ai-peq-assistant"]');
      const rows = Array.from(panel.querySelectorAll('tbody tr'));
      const text = panel.textContent || '';
      const preGainMatch = text.match(/([-+]?\\d+(?:\\.\\d+)?)\\s*dB/);
      const preGainDb = preGainMatch ? Number(preGainMatch[1]) : NaN;
      const gains = rows.map((tr) => {
        const cells = tr.querySelectorAll('td');
        return Number((cells[3]?.textContent || '').replace('dB', '').trim());
      });
      const clampedOk = gains.every((g) => Number.isFinite(g) && g >= -18 && g <= 12);
      return {
        bandCount: rows.length,
        preGainDb,
        clampedOk,
        gains,
      };
    })()`);

    record(
      'Fullscreen-1920',
      'AI PEQ assistant generates safe 8-band proposal (preGain <= 0 dB)',
      aiProposal.bandCount === 8 &&
        aiProposal.clampedOk &&
        Number.isFinite(aiProposal.preGainDb) &&
        aiProposal.preGainDb <= 0,
      `bands=${aiProposal.bandCount}, preGain=${aiProposal.preGainDb}dB, gains=[${aiProposal.gains.join(', ')}]`,
    );

    // 点击「载入调音台预览」
    await realClick(cdp, '[data-ui-primitive="ai-peq-assistant"] button.bg-accent-cyan', {
      waitMs: 240,
    });
    await waitFrames(cdp, 5);

    const afterPreview = await cdp.evaluate(`(() => {
      const gains = Array.from({ length: 8 }, (_, i) => {
        const inp = document.querySelector('[data-testid="eq-channel-band-' + i + '"] input[type="range"]');
        return inp ? Number(inp.value) : null;
      });
      const hasDirtyDot = Boolean(document.querySelector('.eq-dirty-dot'));
      const previewNotice = Boolean(
        document.querySelector('[data-ui-primitive="ai-peq-assistant"] [data-ui-primitive="status-banner"]'),
      );
      return { gains, hasDirtyDot, previewNotice };
    })()`);

    const gainsChanged =
      JSON.stringify(beforePreviewGains) !== JSON.stringify(afterPreview.gains) &&
      afterPreview.gains.some((g) => g !== 0);
    record(
      'Fullscreen-1920',
      'AI PEQ load into workbench updates curve & faders without errors',
      gainsChanged && afterPreview.hasDirtyDot && afterPreview.previewNotice,
      `dirty=${afterPreview.hasDirtyDot}, notice=${afterPreview.previewNotice}, gains=[${afterPreview.gains.join(', ')}]`,
    );

    // 滚动使主频响图完整标尺 + 8 段 PEQ + AI 调音助手同屏清晰呈现并截图
    await cdp.evaluate(`(() => {
      const main = document.querySelector('[data-testid="studio-main"]');
      if (main) main.scrollTop = 92;
    })()`);
    await waitFrames(cdp, 4);
    await saveShot('03-eq-fullscreen-1920.png');

    // 在 1920×1080 巡检 lighting 与 settings 均衡度与零溢出
    for (const fsPage of ['light_sleep', 'settings']) {
      await realClick(cdp, `button[data-nav-id="${fsPage}"]`, { waitMs: 160 });
      await scrollMainToTop(cdp);
      const g = await measureMainPageGeometry(cdp);
      const ratio = g.mainWidth > 0 ? g.pageContainerWidth / g.mainWidth : 0;
      record(
        'Fullscreen-1920',
        `Layout balance & zero overflow (${fsPage})`,
        g.docScrollWidth <= g.docClientWidth &&
          g.mainScrollWidth <= g.mainClientWidth &&
          g.pageContainerWidth >= 1400 &&
          ratio >= 0.82,
        `container=${g.pageContainerWidth}/${g.mainWidth}px (${Math.round(ratio * 100)}%)`,
      );
    }

    // =========================================================================
    // Suite 3: 设置页交互 + 液态玻璃折射 + 透镜拖曳 + 分段拖动 + 主题/通知/AI
    // =========================================================================
    await setViewport(cdp, DESKTOP_VIEWPORT.width, DESKTOP_VIEWPORT.height, options.dpr);
    await realClick(cdp, 'button[data-nav-id="settings"]', { waitMs: 180 });
    await scrollMainToTop(cdp);

    // 3.1 玻璃材质模式 off -> frosted -> liquid
    const modeObserved = [];
    for (const mode of ['off', 'frosted', 'liquid']) {
      await realClick(
        cdp,
        `[data-liquid-segment-slot="glass-surface-mode"] button[data-segment-id="${mode}"]`,
        { waitMs: 120 },
      );
      const current = await cdp.evaluate('document.documentElement.dataset.glass');
      modeObserved.push(`${mode}=>${current}`);
    }
    record(
      'Settings-Glass',
      'Glass surface mode switches (off -> frosted -> liquid)',
      modeObserved.join(',') === 'off=>off,frosted=>frosted,liquid=>liquid',
      modeObserved.join(', '),
    );

    // 3.2 光感强度 subtle -> balanced -> vivid 并验证透光率/模糊度真实差异
    const intensityMetrics = [];
    for (const intensity of ['subtle', 'balanced', 'vivid']) {
      await realClick(
        cdp,
        `[data-liquid-segment-slot="glass-surface-intensity"] button[data-segment-id="${intensity}"]`,
        { waitMs: 120 },
      );
      const snap = await cdp.evaluate(`(() => {
        const s = getComputedStyle(document.documentElement);
        return {
          attr: document.documentElement.dataset.glassIntensity,
          surfaceMix: s.getPropertyValue('--lg-surface-mix').trim(),
          blur: s.getPropertyValue('--lg-blur').trim(),
          topRim: s.getPropertyValue('--lg-top-rim-alpha').trim(),
        };
      })()`);
      intensityMetrics.push({ expected: intensity, ...snap });
    }
    const uniqueSurfaceMix = new Set(intensityMetrics.map((m) => m.surfaceMix));
    const uniqueBlur = new Set(intensityMetrics.map((m) => m.blur));
    const intensityAllMatched =
      intensityMetrics.every((m) => m.attr === m.expected) &&
      uniqueSurfaceMix.size === 3 &&
      uniqueBlur.size === 3;
    record(
      'Settings-Glass',
      'Glass intensity levels differ in computed optics (subtle/balanced/vivid)',
      intensityAllMatched,
      intensityMetrics.map((m) => `${m.attr}(mix=${m.surfaceMix},blur=${m.blur})`).join(' | '),
    );

    // 3.2b 实测光感强度水平液滴折射滑移中段帧（柔和 -> 通透 掠过「均衡」）+ 定格实拍图
    const horizMidflight = await verifySegmentMidflightSlide(cdp, options, {
      slotName: 'glass-surface-intensity',
      fromId: 'subtle',
      toId: 'vivid',
      axis: 'horizontal',
      screenshotName: '15-midflight-segment-horizontal.png',
      scrollSelector: '[data-testid="glass-optical-lab"]',
      minMarginPx: 8,
    });
    if (horizMidflight.capturedShotPath) {
      screenshots.push('15-midflight-segment-horizontal.png');
    }
    record(
      'Settings-Glass',
      'Horizontal LiquidGlassSegment mid-flight slide & WebGL2 refraction (subtle -> vivid)',
      horizMidflight.passed,
      `startX=${horizMidflight.startCoord} -> mid=[${horizMidflight.midCoords.join(', ')}] -> endX=${horizMidflight.endCoord}, engine=${horizMidflight.opticalEngine}, alpha=${horizMidflight.maxDropletAlpha}, disp=${horizMidflight.maxDispersionGain}, scaleY=${horizMidflight.maxScaleY}, settled=${horizMidflight.settledGlActive}/${horizMidflight.settledDropletAlpha}, err=${horizMidflight.glErrors}`,
    );

    // 3.3 实时光学预览透镜胶囊真实 pointer 拖曳 + WebGL2 5 通道色散引擎验证
    const loupeBefore = await cdp.evaluate(`(() => {
      const el = document.querySelector('[data-testid="glass-optical-loupe"]');
      if (!el) throw new Error('未找到 glass-optical-loupe');
      el.scrollIntoView({ block: 'center', behavior: 'instant' });
      const r = el.getBoundingClientRect();
      const stage = document.querySelector('[data-testid="glass-optical-lab"]').getBoundingClientRect();
      return {
        cx: r.left + r.width * 0.5,
        cy: r.top + r.height * 0.5,
        transform: el.style.transform,
        stageLeft: stage.left,
        stageTop: stage.top,
        stageWidth: stage.width,
        stageHeight: stage.height,
      };
    })()`);
    await waitFrames(cdp, 2);

    const targetDragX = loupeBefore.stageLeft + 88;
    const targetDragY = loupeBefore.stageTop + 56;
    await realDrag(cdp, loupeBefore.cx, loupeBefore.cy, targetDragX, targetDragY, {
      steps: 10,
      stepDelayMs: 18,
    });

    const loupeAfter = await cdp.evaluate(`(() => {
      const el = document.querySelector('[data-testid="glass-optical-loupe"]');
      const glCanvas = document.querySelector('[data-testid="glass-optical-loupe-gl"]');
      const r = el.getBoundingClientRect();
      return {
        cx: r.left + r.width * 0.5,
        cy: r.top + r.height * 0.5,
        transform: el.style.transform,
        opticalEngine: glCanvas ? glCanvas.dataset.opticalEngine || '' : '',
        glReady: glCanvas ? glCanvas.dataset.glReady || '0' : '0',
        glErrors: glCanvas ? glCanvas.dataset.glErrors || '' : '',
      };
    })()`);

    const loupeMoveDist = Math.hypot(
      loupeAfter.cx - loupeBefore.cx,
      loupeAfter.cy - loupeBefore.cy,
    );
    record(
      'Settings-Glass',
      'Optical loupe pointer drag updates transform & WebGL2 engine ready',
      loupeMoveDist >= 15 &&
        loupeAfter.opticalEngine === 'webgl2' &&
        loupeAfter.glReady === '1' &&
        loupeAfter.glErrors === '0',
      `delta=${Math.round(loupeMoveDist)}px, engine=${loupeAfter.opticalEngine}, glReady=${loupeAfter.glReady}, glErrors=${loupeAfter.glErrors}`,
    );

    // 3.4 对 LiquidGlassSegment 派发按住拖动跨选项切换事件（从 vivid 拖向 balanced）
    const segDragBoxes = await cdp.evaluate(`(() => {
      const vividBtn = document.querySelector('[data-liquid-segment-slot="glass-surface-intensity"] button[data-segment-id="vivid"]');
      const balancedBtn = document.querySelector('[data-liquid-segment-slot="glass-surface-intensity"] button[data-segment-id="balanced"]');
      if (!vividBtn || !balancedBtn) throw new Error('未找到光感强度分段按钮');
      vividBtn.scrollIntoView({ block: 'center', behavior: 'instant' });
      const vr = vividBtn.getBoundingClientRect();
      const br = balancedBtn.getBoundingClientRect();
      return {
        startX: vr.left + vr.width * 0.5,
        startY: vr.top + vr.height * 0.5,
        endX: br.left + br.width * 0.5,
        endY: br.top + br.height * 0.5,
      };
    })()`);
    await waitFrames(cdp, 2);
    const segDragHook = await realDrag(
      cdp,
      segDragBoxes.startX,
      segDragBoxes.startY,
      segDragBoxes.endX,
      segDragBoxes.endY,
      { steps: 8, stepDelayMs: 18 },
    );
    const intensityAfterDrag = await cdp.evaluate(
      'document.documentElement.dataset.glassIntensity',
    );
    record(
      'Settings-Glass',
      'LiquidGlassSegment hold-and-drag switches active option smoothly',
      segDragHook.draggingSegments >= 1 && intensityAfterDrag === 'balanced',
      `midDragActive=${segDragHook.draggingSegments}, committed=${intensityAfterDrag}`,
    );

    // 3.5 正交外观模式（浅色 / 深色 / 跟随系统）与主题家族独立切换校验
    const appearanceSegmentSel = '[data-testid="appearance-mode-segment"]';
    await realClick(cdp, `${appearanceSegmentSel} button[data-segment-id="system"]`, {
      waitMs: 120,
    });
    await realClick(cdp, 'button[data-theme-card-id="starlight-monitor"]', { waitMs: 120 });
    const systemKeptAfterThemeClick = await cdp.evaluate(
      `document.querySelector('${appearanceSegmentSel} button[data-segment-id="system"]')?.getAttribute('aria-checked')`,
    );
    record(
      'Settings-Theme',
      'Switching theme family preserves appearanceMode=system orthogonally',
      systemKeptAfterThemeClick === 'true',
      `systemAriaChecked=${systemKeptAfterThemeClick}`,
    );

    await realClick(cdp, `${appearanceSegmentSel} button[data-segment-id="light"]`, {
      waitMs: 140,
    });
    const starlightLightCheck = await cdp.evaluate(`(() => ({
      theme: document.documentElement.dataset.theme,
      scheme: document.documentElement.dataset.scheme,
      bg: getComputedStyle(document.documentElement).getPropertyValue('--color-studio-bg').trim().toLowerCase(),
    }))()`);
    record(
      'Settings-Theme',
      'starlight-monitor supports dedicated light palette (#f1f4f9) orthogonally',
      starlightLightCheck.theme === 'starlight-monitor' &&
        starlightLightCheck.scheme === 'light' &&
        starlightLightCheck.bg === '#f1f4f9',
      JSON.stringify(starlightLightCheck),
    );

    // 恢复锁定深色 + starlight-monitor，确保后续暗黑截图稳定
    await realClick(cdp, `${appearanceSegmentSel} button[data-segment-id="dark"]`, {
      waitMs: 140,
    });
    await realClick(cdp, 'button[data-theme-card-id="starlight-monitor"]', { waitMs: 140 });

    // 3.6 交互 NotificationSettingsCard（切至「通用与系统」分区：切换开关 + 点击授权/测试通知）
    await realClick(cdp, '[data-testid="settings-subnav"] button[data-segment-id="general"]', {
      waitMs: 140,
    });
    const notifyCardRes = await (async () => {
      const catSwitchSelector =
        'button[role="switch"][aria-label*="设备连接"], button[role="switch"][aria-label*="Device"]';
      const catBefore = await cdp.evaluate(
        `document.querySelector(${JSON.stringify(catSwitchSelector)})?.getAttribute('aria-checked')`,
      );
      await realClick(cdp, catSwitchSelector, { waitMs: 90 });
      const catMid = await cdp.evaluate(
        `document.querySelector(${JSON.stringify(catSwitchSelector)})?.getAttribute('aria-checked')`,
      );
      await realClick(cdp, catSwitchSelector, { waitMs: 90 });

      const permBefore = await cdp.evaluate(
        `document.querySelector('[data-testid="notification-permission-badge"]')?.dataset.permission || ''`,
      );
      // 若处于 prompt，先点击授权再点测试通知
      const actionBtnSelector = '[data-testid="notification-permission-badge"]';
      await cdp.evaluate(`(() => {
        const badge = document.querySelector(${JSON.stringify(actionBtnSelector)});
        const card = badge?.closest('section');
        if (card) card.scrollIntoView({ block: 'center', behavior: 'instant' });
      })()`);
      await waitFrames(cdp, 2);

      // 定位通知卡片顶栏右侧的琥珀主操作按钮（授权或发送测试通知）
      const clickAmberBtn = async () => {
        const pos = await cdp.evaluate(`(() => {
          const badge = document.querySelector('[data-testid="notification-permission-badge"]');
          const card = badge?.closest('section');
          const btn = card?.querySelector('button.bg-accent-amber');
          if (!btn) return null;
          btn.scrollIntoView({ block: 'center', behavior: 'instant' });
          const r = btn.getBoundingClientRect();
          return { x: r.left + r.width * 0.5, y: r.top + r.height * 0.5 };
        })()`);
        if (!pos) return false;
        await cdp.send('Input.dispatchMouseEvent', {
          type: 'mousePressed',
          x: Math.round(pos.x),
          y: Math.round(pos.y),
          button: 'left',
          buttons: 1,
          clickCount: 1,
        });
        await delay(25);
        await cdp.send('Input.dispatchMouseEvent', {
          type: 'mouseReleased',
          x: Math.round(pos.x),
          y: Math.round(pos.y),
          button: 'left',
          buttons: 0,
          clickCount: 1,
        });
        await delay(160);
        await waitFrames(cdp, 3);
        return true;
      };

      if (permBefore === 'prompt') {
        await clickAmberBtn();
      }
      await clickAmberBtn();
      await waitForSelector(cdp, '[data-testid="notification-feedback-banner"]', 5_000);
      const feedbackText = await cdp.evaluate(
        `(document.querySelector('[data-testid="notification-feedback-banner"]')?.textContent || '').trim()`,
      );
      const permAfter = await cdp.evaluate(
        `document.querySelector('[data-testid="notification-permission-badge"]')?.dataset.permission || ''`,
      );
      return { catBefore, catMid, permBefore, permAfter, feedbackText };
    })();

    record(
      'Settings-Notify',
      'NotificationSettingsCard toggle & test notification structured feedback',
      notifyCardRes.catBefore !== notifyCardRes.catMid &&
        notifyCardRes.permAfter === 'granted' &&
        notifyCardRes.feedbackText.length > 0,
      `switch=${notifyCardRes.catBefore}->${notifyCardRes.catMid}, perm=${notifyCardRes.permBefore}->${notifyCardRes.permAfter}, feedback="${notifyCardRes.feedbackText.slice(0, 32)}"`,
    );

    // 3.7 交互 AiSettingsCard（切至「AI 助手」分区：切换服务商预设 + 点击连通性测试）
    await realClick(cdp, '[data-testid="settings-subnav"] button[data-segment-id="ai"]', {
      waitMs: 140,
    });
    const aiCardRes = await (async () => {
      const ollamaClicked = await cdp.evaluate(`(() => {
        const buttons = Array.from(document.querySelectorAll('section button'));
        const target = buttons.find((b) => (b.textContent || '').includes('Ollama'));
        if (!target) return false;
        target.scrollIntoView({ block: 'center', behavior: 'instant' });
        target.click();
        return true;
      })()`);
      await waitFrames(cdp, 3);
      const hasUrlInput = await cdp.evaluate(
        `Boolean(document.querySelector('input[type="url"]'))`,
      );

      const testClicked = await cdp.evaluate(`(() => {
        const buttons = Array.from(document.querySelectorAll('section button'));
        const target = buttons.find(
          (b) =>
            (b.textContent || '').includes('测试连通性') ||
            (b.textContent || '').includes('测试连接') ||
            (b.textContent || '').includes('Test Connection'),
        );
        if (!target) return false;
        target.scrollIntoView({ block: 'center', behavior: 'instant' });
        target.click();
        return true;
      })()`);
      await delay(220);
      await waitFrames(cdp, 4);

      const testBanner = await cdp.evaluate(`(() => {
        const banners = Array.from(document.querySelectorAll('[data-ui-primitive="status-banner"]'));
        const hit = banners.find(
          (b) =>
            (b.textContent || '').includes('连通') ||
            (b.textContent || '').includes('连接') ||
            (b.textContent || '').includes('ms') ||
            (b.textContent || '').includes('Connected'),
        );
        return (hit?.textContent || '').trim();
      })()`);

      // 切回本地规则引擎保持干净状态
      await cdp.evaluate(`(() => {
        const buttons = Array.from(document.querySelectorAll('section button'));
        const offline = buttons.find(
          (b) => (b.textContent || '').includes('本地规则') || (b.textContent || '').includes('Offline'),
        );
        offline?.click();
      })()`);
      await waitFrames(cdp, 2);

      return { ollamaClicked, hasUrlInput, testClicked, testBanner };
    })();

    record(
      'Settings-AI',
      'AiSettingsCard preset switch & connectivity test pass cleanly',
      aiCardRes.ollamaClicked &&
        aiCardRes.hasUrlInput &&
        aiCardRes.testClicked &&
        aiCardRes.testBanner.length > 0,
      `ollama=${aiCardRes.ollamaClicked}, urlInput=${aiCardRes.hasUrlInput}, banner="${aiCardRes.testBanner.slice(0, 42)}"`,
    );

    // 切回「外观与材质」拍摄暗色设置页（确保处于暗色 starlight-monitor 并定位到玻璃材质光学实验室 + 主题区）
    await realClick(cdp, '[data-testid="settings-subnav"] button[data-segment-id="appearance"]', {
      waitMs: 160,
    });
    await cdp.evaluate(`(() => {
      const lab = document.querySelector('[data-testid="glass-optical-lab"]');
      lab?.scrollIntoView({ block: 'center', behavior: 'instant' });
    })()`);
    await waitFrames(cdp, 4);
    const settingsDarkCheck = await cdp.evaluate(`(() => ({
      theme: document.documentElement.dataset.theme,
      scheme: document.documentElement.dataset.scheme,
    }))()`);
    record(
      'Settings-Theme',
      'Settings dark glass screenshot captured in starlight-monitor dark',
      settingsDarkCheck.theme === 'starlight-monitor' && settingsDarkCheck.scheme === 'dark',
      JSON.stringify(settingsDarkCheck),
    );
    await saveShot('04-settings-glass-dark-1220.png');

    // 验证 sakura-sky 深色版（夜樱星岚 #0e0c14），再切换至浅色版（晴空樱白 #f2f2f7）拍摄浅色截图
    await realClick(cdp, 'button[data-theme-card-id="sakura-sky"]', { waitMs: 160 });
    const sakuraDarkCheck = await cdp.evaluate(`(() => ({
      theme: document.documentElement.dataset.theme,
      scheme: document.documentElement.dataset.scheme,
      bg: getComputedStyle(document.documentElement).getPropertyValue('--color-studio-bg').trim().toLowerCase(),
    }))()`);
    record(
      'Settings-Theme',
      'sakura-sky dark variant renders deep twilight ink (#0e0c14)',
      sakuraDarkCheck.theme === 'sakura-sky' &&
        sakuraDarkCheck.scheme === 'dark' &&
        sakuraDarkCheck.bg === '#0e0c14',
      JSON.stringify(sakuraDarkCheck),
    );

    await realClick(cdp, `${appearanceSegmentSel} button[data-segment-id="light"]`, {
      waitMs: 180,
    });
    const lightCheck = await cdp.evaluate(`(() => ({
      theme: document.documentElement.dataset.theme,
      scheme: document.documentElement.dataset.scheme,
      bg: getComputedStyle(document.documentElement).getPropertyValue('--color-studio-bg').trim().toLowerCase(),
    }))()`);
    record(
      'Settings-Theme',
      'Switch to sakura-sky light theme (#f2f2f7)',
      lightCheck.theme === 'sakura-sky' &&
        lightCheck.scheme === 'light' &&
        lightCheck.bg === '#f2f2f7',
      JSON.stringify(lightCheck),
    );

    await cdp.evaluate(`(() => {
      const lab = document.querySelector('[data-testid="glass-optical-lab"]');
      lab?.scrollIntoView({ block: 'center', behavior: 'instant' });
    })()`);
    await waitFrames(cdp, 4);
    await saveShot('05-settings-glass-light-1220.png');

    await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 180 });
    await scrollMainToTop(cdp);
    await saveShot('02-console-light-1220.png');

    // 切回暗黑 starlight-monitor
    await realClick(cdp, 'button[data-nav-id="settings"]', { waitMs: 140 });
    await realClick(cdp, `${appearanceSegmentSel} button[data-segment-id="dark"]`, {
      waitMs: 160,
    });
    await realClick(cdp, 'button[data-theme-card-id="starlight-monitor"]', { waitMs: 160 });
    const darkRestored = await cdp.evaluate(`(() => ({
      theme: document.documentElement.dataset.theme,
      scheme: document.documentElement.dataset.scheme,
      bg: getComputedStyle(document.documentElement).getPropertyValue('--color-studio-bg').trim().toLowerCase(),
    }))()`);
    record(
      'Settings-Theme',
      'Switch back to starlight-monitor dark theme (#0b0c10)',
      darkRestored.theme === 'starlight-monitor' &&
        darkRestored.scheme === 'dark' &&
        darkRestored.bg === '#0b0c10',
      JSON.stringify(darkRestored),
    );

    // =========================================================================
    // Suite 4: 灯光、固件、自动化、调试台实操点击
    // =========================================================================
    // 4.1 灯光与休眠
    await realClick(cdp, 'button[data-nav-id="light_sleep"]', { waitMs: 180 });
    await scrollMainToTop(cdp);
    const ledModesObserved = [];
    for (const ledMode of ['stock', 'custom_rgb', 'vu_rhythm']) {
      await realClick(
        cdp,
        `[data-liquid-segment-slot="led-mode-segment"] button[data-segment-id="${ledMode}"]`,
        { waitMs: 120 },
      );
      const active = await cdp.evaluate(
        `document.querySelector('[data-liquid-segment-slot="led-mode-segment"] button[data-active="1"]')?.dataset.segmentId || ''`,
      );
      ledModesObserved.push(`${ledMode}=>${active}`);
    }
    // 切换持久化/临时策略控件
    await realClick(
      cdp,
      '[data-liquid-segment-slot="persistence-led_state"] button[data-segment-id="temporary"]',
      { waitMs: 100 },
    );
    const persistTemp = await cdp.evaluate(
      `document.querySelector('[data-liquid-segment-slot="persistence-led_state"] button[data-active="1"]')?.dataset.segmentId || ''`,
    );
    await realClick(
      cdp,
      '[data-liquid-segment-slot="persistence-led_state"] button[data-segment-id="persistent"]',
      { waitMs: 100 },
    );
    const persistSaved = await cdp.evaluate(
      `document.querySelector('[data-liquid-segment-slot="persistence-led_state"] button[data-active="1"]')?.dataset.segmentId || ''`,
    );
    record(
      'LightSleep',
      'LED mode (stock/custom_rgb/vu_rhythm) & PersistencePolicyControl toggle',
      ledModesObserved.join(',') === 'stock=>stock,custom_rgb=>custom_rgb,vu_rhythm=>vu_rhythm' &&
        persistTemp === 'temporary' &&
        persistSaved === 'persistent',
      `${ledModesObserved.join(', ')}; policy=${persistTemp}->${persistSaved}`,
    );
    await scrollMainToTop(cdp);
    await saveShot('06-lighting-vu-1220.png');

    // 4.2 固件升级（聚焦 3 步向导：轨道卡片 + 离线构建切换 + Step 3 安全确认清单）
    await realClick(cdp, 'button[data-nav-id="firmware"]', { waitMs: 180 });
    await scrollMainToTop(cdp);

    const trackClicks = [];
    for (const track of ['v2-lite', 'v2-full', 'v2-debug']) {
      await cdp.evaluate(`(() => {
        const cards = Array.from(document.querySelectorAll('[data-liquid-segment-slot="firmware-target-tracks"] button[role="radio"]'));
        const hit = cards.find((b) => (b.textContent || '').toLowerCase().includes(${JSON.stringify(track)}));
        hit?.click();
      })()`);
      await waitFrames(cdp, 3);
      const selectedTrack = await cdp.evaluate(
        `document.querySelector('[data-liquid-segment-slot="firmware-target-tracks"] button[aria-checked="true"]')?.textContent || ''`,
      );
      trackClicks.push(`${track}=>${selectedTrack.toLowerCase().includes(track) ? track : 'miss'}`);
    }
    await realClick(cdp, '[data-testid="firmware-source-mode"] button[data-segment-id="build"]', {
      waitMs: 120,
    });
    const hasOfflineBuilder = await cdp.evaluate(
      `Boolean(document.querySelector('[data-testid="firmware-offline-builder"]'))`,
    );
    await realClick(cdp, '[data-testid="firmware-source-mode"] button[data-segment-id="import"]', {
      waitMs: 100,
    });
    await realClick(cdp, '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="3"]', {
      waitMs: 140,
    });
    const fwSafetyInitial = await cdp.evaluate(`(() => {
      const boxes = Array.from(document.querySelectorAll('section input[type="checkbox"]')).filter(
        (cb) => {
          const text = (cb.closest('label')?.textContent || '').trim();
          return /^0[1-5]\\./.test(text);
        },
      );
      return {
        count: boxes.length,
        checkedCount: boxes.filter((b) => b.checked).length,
      };
    })()`);
    record(
      'Firmware',
      'All 5 OTA safety checklist checkboxes default unchecked',
      fwSafetyInitial.count === 5 && fwSafetyInitial.checkedCount === 0,
      `count=${fwSafetyInitial.count}, checked=${fwSafetyInitial.checkedCount}`,
    );
    record(
      'Firmware',
      '3-step wizard track cards & offline build mode toggle',
      trackClicks.join(',') === 'v2-lite=>v2-lite,v2-full=>v2-full,v2-debug=>v2-debug' &&
        hasOfflineBuilder,
      `tracks=[${trackClicks.join(', ')}]; offlineBuilder=${hasOfflineBuilder}`,
    );
    await realClick(cdp, '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="1"]', {
      waitMs: 100,
    });
    await scrollMainToTop(cdp);
    await saveShot('07-firmware-1220.png');

    // 4.3 自动化与快捷键
    await realClick(cdp, 'button[data-nav-id="automation"]', { waitMs: 180 });
    await scrollMainToTop(cdp);
    const autoCheck = await cdp.evaluate(`(() => {
      const activePage =
        document.querySelector('[data-ui-primitive="page-container"]') ||
        document.querySelector('[data-testid="studio-main"]');
      const mainText = activePage?.textContent || '';
      const hasDuplicateTrayMinimize = mainText.includes('关闭窗口最小化到托盘');
      const hasDuplicateLaunchAtLogin = mainText.includes('开机自动启动');
      const hotkeySwitches = Array.from(activePage?.querySelectorAll('button[role="switch"]') || []);
      return {
        hasDuplicateTrayMinimize,
        hasDuplicateLaunchAtLogin,
        switchCount: hotkeySwitches.length,
      };
    })()`);

    // 点击一个快捷键触发按钮 + 模拟前台进程匹配场景 + 校验 CLI 默认折叠
    const autoInteract = await (async () => {
      const triggerBtnOk = await cdp.evaluate(`(() => {
        const btn = document.querySelector('[data-testid="hotkey-trigger-btn"]');
        if (!btn) return false;
        btn.click();
        return true;
      })()`);
      await waitFrames(cdp, 3);

      await cdp.evaluate(`(() => {
        const activePage =
          document.querySelector('[data-ui-primitive="page-container"]') ||
          document.querySelector('[data-testid="studio-main"]');
        const input = activePage?.querySelector('input[type="text"]');
        if (input) {
          input.value = 'foobar2000';
          input.dispatchEvent(new Event('input', { bubbles: true }));
        }
      })()`);
      await waitFrames(cdp, 2);
      const simOk = await cdp.evaluate(`(() => {
        const btn = document.querySelector('[data-testid="scene-test-btn"]');
        if (!btn || btn.disabled) return false;
        btn.click();
        return true;
      })()`);
      await waitFrames(cdp, 4);
      return { triggerBtnOk, simOk };
    })();

    record(
      'Automation',
      'No duplicate tray/autostart switches; hotkey & scene controls functional',
      !autoCheck.hasDuplicateTrayMinimize &&
        !autoCheck.hasDuplicateLaunchAtLogin &&
        autoCheck.switchCount >= 4 &&
        autoInteract.triggerBtnOk &&
        autoInteract.simOk,
      `dupTray=${autoCheck.hasDuplicateTrayMinimize}, dupAutostart=${autoCheck.hasDuplicateLaunchAtLogin}, switches=${autoCheck.switchCount}, trigger=${autoInteract.triggerBtnOk}, sim=${autoInteract.simOk}`,
    );
    await scrollMainToTop(cdp);
    await saveShot('08-automation-1220.png');

    // 4.4 工程调试台
    await realClick(cdp, 'button[data-nav-id="debug"]', { waitMs: 180 });
    await scrollMainToTop(cdp);

    // 切换到 v2-debug 场景以便实操点击 I2C 目标功放 0x58/0x5C（先测筛选再解锁 I2C）
    const busFilters = [];
    for (const bus of ['0x58', '0x5C', 'all']) {
      await realClick(
        cdp,
        `[data-liquid-segment-slot="debug-bus-filter"] button[data-segment-id="${bus}"]`,
        { waitMs: 100 },
      );
      const rowCount = await cdp.evaluate(
        `document.querySelectorAll('[data-ui-primitive="page-container"] tbody tr').length`,
      );
      busFilters.push(`${bus}:${rowCount}`);
    }

    await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-debug')`);
    await waitFrames(cdp, 4);
    const targetBusSeq = [];
    for (const amp of ['0x5C', '0x58']) {
      await realClick(
        cdp,
        `[data-liquid-segment-slot="debug-i2c-target-bus"] button[data-segment-id="${amp}"]`,
        { waitMs: 100 },
      );
      const active = await cdp.evaluate(
        `document.querySelector('[data-liquid-segment-slot="debug-i2c-target-bus"] button[data-active="1"]')?.dataset.segmentId || ''`,
      );
      targetBusSeq.push(`${amp}=>${active}`);
    }

    const logFilters = [];
    for (const lvl of ['INFO', 'I2C', 'USB', 'ALL']) {
      await realClick(
        cdp,
        `[data-liquid-segment-slot="debug-log-level-filter"] button[data-segment-id="${lvl}"]`,
        { waitMs: 90 },
      );
      const active = await cdp.evaluate(
        `document.querySelector('[data-liquid-segment-slot="debug-log-level-filter"] button[data-active="1"]')?.dataset.segmentId || ''`,
      );
      logFilters.push(`${lvl}=>${active}`);
    }

    const kvRows = await cdp.evaluate(`(() => {
      const summary = document.querySelector('[data-testid="debug-kv-summary"]');
      if (!summary) throw new Error('未找到 debug-kv-summary');
      return Array.from(summary.querySelectorAll('[data-ui-primitive="key-value-row"]')).map((row) => {
        const valueEl = row.querySelector('[data-ui-kv-value]');
        const rects = valueEl ? valueEl.getClientRects() : [];
        const box = valueEl ? valueEl.getBoundingClientRect() : { height: 0 };
        return {
          value: (valueEl?.textContent || '').trim(),
          lineCount: rects.length,
          height: Math.round(box.height * 100) / 100,
        };
      });
    })()`);
    const kvSingleLineOk =
      kvRows.length >= 7 && kvRows.every((r) => r.lineCount === 1 && r.height <= 22);
    record(
      'Debug',
      'Bus filter, I2C amp target (0x58/0x5C), log tabs & single-line debug-kv-summary',
      targetBusSeq.join(',') === '0x5C=>0x5C,0x58=>0x58' &&
        logFilters.join(',') === 'INFO=>INFO,I2C=>I2C,USB=>USB,ALL=>ALL' &&
        kvSingleLineOk,
      `bus=[${busFilters.join(', ')}], amp=[${targetBusSeq.join(', ')}], kvRows=${kvRows.length} (singleLine=${kvSingleLineOk})`,
    );
    await scrollMainToTop(cdp);
    await saveShot('09-debug-1220.png');
    await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
    await waitFrames(cdp, 3);

    // =========================================================================
    // Suite 5: 托盘浮窗 /tray.html（360×520）暗色 + 浅色双主题实操
    // =========================================================================
    await setViewport(cdp, TRAY_VIEWPORT.width, TRAY_VIEWPORT.height, options.dpr);

    for (const trayCase of [
      { theme: 'starlight-monitor', shot: '10-tray-dark-360x520.png', label: 'Dark' },
      { theme: 'sakura-sky', shot: '11-tray-light-360x520.png', label: 'Light' },
    ]) {
      await navigateAndReady(
        cdp,
        `${baseUrl}/tray.html?theme=${trayCase.theme}&locale=zh-CN`,
        '[data-testid="tray-popover-card"]',
      );

      // 真实点击输入源
      const inputSwitches = [];
      for (const src of ['Bluetooth', 'Usb', 'Aux', 'Optical', 'Coax', 'Usb']) {
        await realClick(
          cdp,
          `[data-liquid-segment-slot="tray-input-matrix"] button[data-segment-id="${src}"]`,
          { waitMs: 85 },
        );
        const active = await cdp.evaluate(
          `document.querySelector('[data-liquid-segment-slot="tray-input-matrix"] button[data-active="1"]')?.dataset.segmentId || ''`,
        );
        inputSwitches.push(active === src);
      }

      // 真实点击 EQ 预设
      const eqBtns = await cdp.evaluate(`(() =>
        Array.from(document.querySelectorAll('[data-liquid-segment-slot="tray-eq-presets"] button[data-segment-id]')).map(
          (b) => b.dataset.segmentId,
        )
      )()`);
      let eqClickOk = eqBtns.length >= 4;
      for (const eqId of eqBtns.slice(0, 3)) {
        await realClick(
          cdp,
          `[data-liquid-segment-slot="tray-eq-presets"] button[data-segment-id="${eqId}"]`,
          { waitMs: 85 },
        );
        const active = await cdp.evaluate(
          `document.querySelector('[data-liquid-segment-slot="tray-eq-presets"] button[data-active="1"]')?.dataset.segmentId || ''`,
        );
        if (active !== eqId) eqClickOk = false;
      }

      // 真实点击音量步进与静音翻转
      const volBefore = await cdp.evaluate(
        `Number(document.querySelector('input[type="range"]')?.value ?? -1)`,
      );
      await cdp.evaluate(`(() => {
        const btns = Array.from(document.querySelectorAll('button'));
        const stepUp = btns.find((b) => (b.textContent || '').trim() === '+1');
        stepUp?.click();
      })()`);
      await waitFrames(cdp, 3);
      const volAfter = await cdp.evaluate(
        `Number(document.querySelector('input[type="range"]')?.value ?? -1)`,
      );
      // 点击静音再恢复
      const muteToggleOk = await (async () => {
        const clicked1 = await cdp.evaluate(`(() => {
          const btn = Array.from(document.querySelectorAll('button')).find(
            (b) => (b.textContent || '').includes('主音量') || (b.textContent || '').includes('Master') || (b.textContent || '').includes('静音') || (b.textContent || '').includes('Muted'),
          );
          if (!btn) return false;
          btn.click();
          return true;
        })()`);
        await waitFrames(cdp, 3);
        const isMuted = await cdp.evaluate(
          `(document.body.textContent || '').includes('已静音') || (document.body.textContent || '').includes('Muted')`,
        );
        await cdp.evaluate(`(() => {
          const btn = Array.from(document.querySelectorAll('button')).find(
            (b) => (b.textContent || '').includes('已静音') || (b.textContent || '').includes('Muted'),
          );
          btn?.click();
        })()`);
        await waitFrames(cdp, 3);
        return clicked1 && isMuted;
      })();

      const trayAudit = await cdp.evaluate(`(() => {
        const card = document.querySelector('[data-testid="tray-popover-card"]');
        const r = card.getBoundingClientRect();
        const text = document.body.textContent || '';
        return {
          left: Math.round(r.left * 100) / 100,
          top: Math.round(r.top * 100) / 100,
          width: Math.round(r.width * 100) / 100,
          height: Math.round(r.height * 100) / 100,
          docScrollWidth: document.documentElement.scrollWidth,
          docClientWidth: document.documentElement.clientWidth,
          docScrollHeight: document.documentElement.scrollHeight,
          docClientHeight: document.documentElement.clientHeight,
          cardScrollWidth: card.scrollWidth,
          cardClientWidth: card.clientWidth,
          cardScrollHeight: card.scrollHeight,
          cardClientHeight: card.clientHeight,
          hasLateNightRow: text.includes('深夜伴听'),
          theme: document.documentElement.dataset.theme,
        };
      })()`);

      const trayLowOpacity = await auditNoLowOpacityControls(cdp);
      // 顺带校验托盘离线态无低对比糊字，再恢复 v2-full 截图
      await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('offline')`);
      await waitFrames(cdp, 4);
      const trayOfflineLowOpacity = await auditNoLowOpacityControls(cdp);
      await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
      await waitFrames(cdp, 4);

      const zeroGapFlush =
        trayAudit.left === 0 &&
        trayAudit.top === 0 &&
        trayAudit.width === TRAY_VIEWPORT.width &&
        trayAudit.height === TRAY_VIEWPORT.height;
      const zeroOverflow =
        trayAudit.docScrollWidth <= trayAudit.docClientWidth &&
        trayAudit.docScrollHeight <= trayAudit.docClientHeight &&
        trayAudit.cardScrollWidth <= trayAudit.cardClientWidth &&
        trayAudit.cardScrollHeight <= trayAudit.cardClientHeight;

      record(
        `Tray-${trayCase.label}`,
        '360x520 flush fit, zero overflow, no late-night row, clicks & contrast OK',
        zeroGapFlush &&
          zeroOverflow &&
          !trayAudit.hasLateNightRow &&
          inputSwitches.every(Boolean) &&
          eqClickOk &&
          volAfter !== volBefore &&
          muteToggleOk &&
          trayLowOpacity.length === 0 &&
          trayOfflineLowOpacity.length === 0,
        `rect=${trayAudit.left},${trayAudit.top} ${trayAudit.width}x${trayAudit.height}, overflow=${!zeroOverflow}, lateNight=${trayAudit.hasLateNightRow}, vol=${volBefore}->${volAfter}, mute=${muteToggleOk}, lowOpacity=${trayLowOpacity.length + trayOfflineLowOpacity.length}`,
      );

      await delay(320);
      await saveShot(trayCase.shot);
    }

    // =========================================================================
    // Suite 6: 独立透明桌宠 /mascot.html（260×280）实操
    // =========================================================================
    await setViewport(cdp, MASCOT_VIEWPORT.width, MASCOT_VIEWPORT.height, options.dpr);
    await navigateAndReady(
      cdp,
      `${baseUrl}/mascot.html?theme=starlight-monitor&locale=zh-CN`,
      '[data-testid="desktop-mascot-stage"]',
    );

    const mascotInit = await cdp.evaluate(`(() => {
      const stage = document.querySelector('[data-testid="desktop-mascot-stage"]');
      const r = stage.getBoundingClientRect();
      return {
        bodyBg: getComputedStyle(document.body).backgroundColor,
        docScrollWidth: document.documentElement.scrollWidth,
        docClientWidth: document.documentElement.clientWidth,
        docScrollHeight: document.documentElement.scrollHeight,
        docClientHeight: document.documentElement.clientHeight,
        stageWidth: Math.round(r.width),
        stageHeight: Math.round(r.height),
        hasCharHit: Boolean(document.querySelector('[data-mascot-hit="character"]')),
      };
    })()`);

    const mascotTransparentOk =
      mascotInit.bodyBg === 'rgba(0, 0, 0, 0)' || mascotInit.bodyBg === 'transparent';
    const mascotNoOverflow =
      mascotInit.docScrollWidth <= mascotInit.docClientWidth &&
      mascotInit.docScrollHeight <= mascotInit.docClientHeight;

    record(
      'Mascot-260x280',
      'Transparent background & zero overflow',
      mascotTransparentOk && mascotNoOverflow && mascotInit.hasCharHit,
      `bg=${mascotInit.bodyBg}, stage=${mascotInit.stageWidth}x${mascotInit.stageHeight}, doc=${mascotInit.docScrollWidth}/${mascotInit.docClientWidth}x${mascotInit.docScrollHeight}/${mascotInit.docClientHeight}`,
    );

    await saveShot('12-mascot-idle-260x280.png', { transparent: true });

    // 真实单击米娅弹出二次元台词气泡（注意 210ms 单双击区分计时器）
    await realClick(cdp, '[data-mascot-hit="character"]', { button: 'left', waitMs: 360 });
    await waitForSelector(cdp, '[data-mascot-hit="bubble"]', 4_000);
    const bubbleInfo = await cdp.evaluate(`(() => {
      const el = document.querySelector('[data-mascot-hit="bubble"]');
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return {
        text: (el.textContent || '').trim(),
        insideViewport:
          r.left >= 0 && r.top >= 0 && r.right <= window.innerWidth && r.bottom <= window.innerHeight,
      };
    })()`);
    record(
      'Mascot-260x280',
      'Single click displays anime dialogue bubble cleanly inside stage',
      Boolean(bubbleInfo && bubbleInfo.text.length > 0 && bubbleInfo.insideViewport),
      bubbleInfo ? `text="${bubbleInfo.text.slice(0, 42)}"` : 'missing bubble',
    );
    await saveShot('12b-mascot-bubble-260x280.png', { transparent: true });

    // 真实右键弹出玻璃快捷菜单
    await realClick(cdp, '[data-mascot-hit="character"]', { button: 'right', waitMs: 180 });
    await waitForSelector(cdp, '[data-mascot-hit="menu"]', 4_000);
    const menuInfo = await cdp.evaluate(`(() => {
      const menu = document.querySelector('[data-mascot-hit="menu"]');
      if (!menu) return null;
      const items = menu.querySelectorAll('[role="menuitem"]');
      const r = menu.getBoundingClientRect();
      return {
        itemCount: items.length,
        insideViewport:
          r.left >= 0 && r.top >= 0 && r.right <= window.innerWidth && r.bottom <= window.innerHeight,
      };
    })()`);
    const mascotMenuLowOpacity = await auditNoLowOpacityControls(cdp);
    record(
      'Mascot-260x280',
      'Right-click opens glass context menu inside stage with high contrast',
      Boolean(
        menuInfo &&
          menuInfo.itemCount >= 5 &&
          menuInfo.insideViewport &&
          mascotMenuLowOpacity.length === 0,
      ),
      menuInfo
        ? `items=${menuInfo.itemCount}, inBounds=${menuInfo.insideViewport}, lowOpacity=${mascotMenuLowOpacity.length}`
        : 'missing menu',
    );
    await saveShot('13-mascot-bubble-menu-260x280.png', { transparent: true });

    // =========================================================================
    // Suite 6.5: 移动端 390×844 底栏拖拉中段 WebGL2 折射与 1.4x 膨起实拍
    // =========================================================================
    await setViewport(cdp, 390, 844, 3, true);
    await navigateAndReady(
      cdp,
      `${baseUrl}/?mm3a_platform=ios_mobile&theme=sakura-sky&locale=zh-CN`,
      '[data-testid="mobile-shell"]',
    );
    await waitForSelector(
      cdp,
      '[data-liquid-segment-slot="mobile-bottom-dock"] button[data-segment-id="console"]',
      10_000,
    );
    await waitFrames(cdp, 4);

    const mobileDockBoxes = await cdp.evaluate(`(() => {
      const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
      const startBtn = track?.querySelector('button[data-segment-id="console"]');
      const endBtn = track?.querySelector('button[data-segment-id="device_hub"]');
      if (!track || !startBtn || !endBtn) return null;
      const sr = startBtn.getBoundingClientRect();
      const er = endBtn.getBoundingClientRect();
      return {
        startX: Math.round(sr.left + sr.width * 0.5),
        startY: Math.round(sr.top + sr.height * 0.5),
        endX: Math.round(er.left + er.width * 0.5),
        endY: Math.round(er.top + er.height * 0.5),
      };
    })()`);
    if (!mobileDockBoxes) {
      throw new Error('未找到移动端底栏 mobile-bottom-dock 按钮');
    }

    await cdp.send('Input.dispatchMouseEvent', {
      type: 'mouseMoved',
      x: mobileDockBoxes.startX,
      y: mobileDockBoxes.startY,
      button: 'none',
      buttons: 0,
    });
    await cdp.send('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x: mobileDockBoxes.startX,
      y: mobileDockBoxes.startY,
      button: 'left',
      buttons: 1,
      clickCount: 1,
    });
    // 按住蓄压使 3-DOF 果冻液滴先垂直膨起突破底栏边界，再平滑跨图标拖拉
    await delay(90);

    const mobileDragSamples = [];
    let mobileDockMidShotPath = null;
    const mobileDragSteps = 10;
    for (let s = 1; s <= mobileDragSteps; s += 1) {
      const t = s / mobileDragSteps;
      const x = Math.round(
        mobileDockBoxes.startX + (mobileDockBoxes.endX - mobileDockBoxes.startX) * t,
      );
      const y = Math.round(
        mobileDockBoxes.startY + (mobileDockBoxes.endY - mobileDockBoxes.startY) * t,
      );
      await cdp.send('Input.dispatchMouseEvent', {
        type: 'mouseMoved',
        x,
        y,
        button: 'left',
        buttons: 1,
      });
      await delay(20);
      const snap = await cdp.evaluate(`(() => {
        const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
        const canvas = track?.querySelector('canvas[data-liquid-droplet-canvas="1"]');
        if (!track) return null;
        return {
          opticalEngine: track.dataset.opticalEngine || '',
          glActive: track.dataset.glActive || '0',
          dragging: track.dataset.dragging || '0',
          dropletAlpha: Number(track.dataset.dropletAlpha || '0'),
          scaleX: Number(track.dataset.dropletScaleX || '1'),
          scaleY: Number(track.dataset.dropletScaleY || '1'),
          dispersionGain: Number(track.dataset.dispersionGain || '0'),
          jellyEnergy: Number(track.dataset.jellyEnergy || '0'),
          glErrors: Number(canvas?.dataset.glErrors || '0'),
        };
      })()`);
      if (snap) {
        mobileDragSamples.push({ step: s, ...snap });
        if (
          !mobileDockMidShotPath &&
          s >= 5 &&
          snap.opticalEngine === 'webgl2' &&
          snap.glActive === '1' &&
          snap.dropletAlpha > 0.5 &&
          snap.dispersionGain > 0.5
        ) {
          mobileDockMidShotPath = await captureImmediateScreenshot(
            cdp,
            options,
            '17-midflight-mobile-dock-drag.png',
          );
          if (mobileDockMidShotPath) {
            screenshots.push('17-midflight-mobile-dock-drag.png');
          }
        }
      }
    }

    await cdp.send('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      x: mobileDockBoxes.endX,
      y: mobileDockBoxes.endY,
      button: 'left',
      buttons: 0,
      clickCount: 1,
    });
    await delay(560);
    await waitFrames(cdp, 3);

    const mobileDockSettled = await cdp.evaluate(`(() => {
      const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
      const canvas = track?.querySelector('canvas[data-liquid-droplet-canvas="1"]');
      const activeBtn = track?.querySelector('button[data-active="1"]');
      return {
        opticalEngine: track?.dataset.opticalEngine || '',
        glActive: track?.dataset.glActive || '0',
        dropletAlpha: Number(track?.dataset.dropletAlpha || '0'),
        glErrors: Number(canvas?.dataset.glErrors || '0'),
        activeId: activeBtn?.dataset.segmentId || '',
        docScrollWidth: document.documentElement.scrollWidth,
        docClientWidth: document.documentElement.clientWidth,
      };
    })()`);

    const mobileActiveSamples = mobileDragSamples.filter(
      (s) =>
        s.opticalEngine === 'webgl2' &&
        s.glActive === '1' &&
        s.dropletAlpha > 0.5 &&
        s.dispersionGain > 0.5,
    );
    const mobileMaxScaleY = mobileDragSamples.reduce((acc, s) => Math.max(acc, s.scaleY), 1);
    const mobileMaxDisp = mobileDragSamples.reduce((acc, s) => Math.max(acc, s.dispersionGain), 0);
    const mobileMaxAlpha = mobileDragSamples.reduce((acc, s) => Math.max(acc, s.dropletAlpha), 0);
    const mobileGlErrors = Math.max(
      mobileDockSettled.glErrors,
      mobileDragSamples.reduce((acc, s) => Math.max(acc, s.glErrors), 0),
    );
    const mobileDockPassed =
      mobileActiveSamples.length >= 1 &&
      mobileMaxScaleY >= 1.3 &&
      mobileDockSettled.opticalEngine === 'webgl2' &&
      mobileDockSettled.glActive === '0' &&
      mobileDockSettled.dropletAlpha === 0 &&
      mobileDockSettled.activeId === 'device_hub' &&
      mobileDockSettled.docScrollWidth <= mobileDockSettled.docClientWidth &&
      mobileGlErrors === 0 &&
      (!options.saveScreenshots || Boolean(mobileDockMidShotPath));

    record(
      'Mobile-390x844',
      'Mobile bottom dock drag mid-flight WebGL2 refraction & >=1.30x vertical swell',
      mobileDockPassed,
      `activeFrames=${mobileActiveSamples.length}, maxScaleY=${mobileMaxScaleY.toFixed(3)}, maxDisp=${mobileMaxDisp.toFixed(3)}, maxAlpha=${mobileMaxAlpha.toFixed(3)}, active=${mobileDockSettled.activeId}, settled=${mobileDockSettled.glActive}/${mobileDockSettled.dropletAlpha}, overflow=${mobileDockSettled.docScrollWidth}/${mobileDockSettled.docClientWidth}, err=${mobileGlErrors}`,
    );

    // =========================================================================
    // Suite 7: 全局零报错门禁
    // =========================================================================
    record(
      'Runtime',
      'Zero console.error / pageerror / uncaught exceptions',
      runtimeErrors.length === 0,
      runtimeErrors.length === 0 ? '0 errors' : runtimeErrors.join(' | '),
    );

    console.log('\n=== MM3A Studio 端到端实操点击与多分辨率视觉验收报告 ===');
    console.log(
      formatTable(
        ['Suite', 'Check', 'Result', 'Observed'],
        results.map((r) => [r.suite, r.check, r.passed ? 'PASS' : 'FAIL', r.detail]),
      ),
    );

    if (screenshots.length > 0) {
      console.log(`\n=== 已导出实拍 PNG 截图（共 ${screenshots.length} 张）===`);
      for (const name of screenshots) {
        console.log(`  - ${path.join(options.screenshotDir, name)}`);
      }
    }

    if (failures.length > 0) {
      console.error(`\n[UI-E2E] FAIL: ${failures.length} 项未通过:`);
      for (const f of failures) {
        console.error(`  - ${f}`);
      }
      process.exitCode = 1;
      return;
    }

    console.log(
      `\n[UI-E2E] PASS: 全部 ${results.length}/${results.length} 项实操点击、动效、对比度与多分辨率断言通过（0 报错，0 溢出）。`,
    );
  } finally {
    await cleanup();
  }
}

run().catch((err) => {
  console.error('[UI-E2E] 运行异常:', err);
  process.exit(1);
});

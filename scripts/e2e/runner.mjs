/**
 * MM3A Studio E2E CLI 参数解析、构建预检、本地预览与 Headless Chrome 生命周期编排器。
 */

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import {
  CdpClient,
  detectBrowserBinary,
  formatTable,
  getFreePort,
  stopProcessTree,
  waitForHttpOk,
  waitForPageTarget,
} from '../lib/cdp-harness.mjs';
import { captureScreenshot, DESKTOP_VIEWPORT } from './assertions.mjs';
import { runBusinessJourneysSuite } from './business-journeys-suite.mjs';
import { runFeaturePagesSuite, runMainWindowSuite, runSettingsSuite } from './desktop-suites.mjs';
import { runMobileTouchSuite } from './mobile-touch-suite.mjs';
import { runOtaLockGeometrySuite } from './ota-lock-suite.mjs';
import { runPeqCommunitySuite } from './peq-community.mjs';
import { runPopoverMascotSuites } from './popover-mascot.mjs';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, '..', '..');
const STUDIO_DIR = path.join(REPO_ROOT, 'apps', 'studio');

const REQUIRE_BROWSER =
  process.env.MM3A_REQUIRE_UI_E2E === '1' || process.env.MM3A_REQUIRE_UI_GEOMETRY === '1';

export function parseArgs(argv) {
  let screenshotDir = path.join(os.tmpdir(), 'mm3a-e2e-ux');
  let saveScreenshots = true;
  let skipBuild = false;
  let dpr = 2;
  let onlySuites = null;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--skip-build') {
      skipBuild = true;
    } else if (arg === '--no-screenshots') {
      saveScreenshots = false;
    } else if (arg === '--screenshot-dir') {
      const value = argv[i + 1];
      if (!value) throw new Error('--screenshot-dir 缺少目录路径参数');
      screenshotDir = path.resolve(process.cwd(), value);
      saveScreenshots = true;
      i += 1;
    } else if (arg.startsWith('--screenshot-dir=')) {
      const value = arg.slice('--screenshot-dir='.length);
      if (!value) throw new Error('--screenshot-dir 缺少目录路径参数');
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
    } else if (arg === '--only') {
      const value = argv[i + 1];
      if (!value) throw new Error('--only 缺少套件名参数');
      onlySuites = new Set(
        value
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      );
      i += 1;
    } else if (arg.startsWith('--only=')) {
      const value = arg.slice('--only='.length);
      if (!value) throw new Error('--only 缺少套件名参数');
      onlySuites = new Set(
        value
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      );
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
          '  --only <suites>         Run selected suites only (comma-separated: main,peq,settings,feature,popover,touch,ota,journeys)',
        ].join('\n'),
      );
      process.exit(0);
    } else {
      throw new Error(`未知参数: ${arg}`);
    }
  }

  return { screenshotDir, saveScreenshots, skipBuild, dpr, onlySuites };
}

function runPreflightBuild() {
  console.log('[UI-E2E] 预检：构建 @mm3a/studio 生产包并验证产物纯净度...');
  const viteJs = path.join(STUDIO_DIR, 'node_modules', 'vite', 'bin', 'vite.js');
  if (!fs.existsSync(viteJs)) {
    throw new Error(`未找到 Vite 入口脚本：${viteJs}，请先执行 pnpm install`);
  }
  const buildRes = spawnSync(process.execPath, [viteJs, 'build'], {
    cwd: STUDIO_DIR,
    stdio: 'inherit',
  });
  if (buildRes.status !== 0) {
    throw new Error(`前端生产构建失败（exit=${buildRes.status}）`);
  }
  const purityRes = spawnSync(process.execPath, ['scripts/verify_dist_purity.mjs'], {
    cwd: REPO_ROOT,
    stdio: 'inherit',
  });
  if (purityRes.status !== 0) {
    throw new Error(`生产包纯净度检查失败（exit=${purityRes.status}）`);
  }
}

export async function runE2eUxSuite(argv = process.argv.slice(2)) {
  const options = parseArgs(argv);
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

  if (!options.skipBuild) runPreflightBuild();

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
        // 清理阶段忽略关闭已断开连接的异常
      }
      cdp = null;
    }
    await Promise.all([stopProcessTree(chromeProc), stopProcessTree(viteProc)]);
    chromeProc = null;
    viteProc = null;
    try {
      fs.rmSync(userDataDir, { recursive: true, force: true });
    } catch {
      // 忽略临时目录清理竞争
    }
  };

  const onSigInt = () => {
    void cleanup().finally(() => process.exit(130));
  };
  const onSigTerm = () => {
    void cleanup().finally(() => process.exit(143));
  };
  process.once('SIGINT', onSigInt);
  process.once('SIGTERM', onSigTerm);

  const results = [];
  const failures = [];
  const screenshots = [];

  const record = (suite, check, passed, detail) => {
    results.push({ suite, check, passed, detail });
    if (!passed) failures.push(`[${suite}] ${check}: ${detail}`);
  };

  const saveShot = async (filename, opts) => {
    const outPath = await captureScreenshot(cdp, options, filename, opts);
    if (outPath) screenshots.push(filename);
    return outPath;
  };

  try {
    const viteJs = path.join(STUDIO_DIR, 'node_modules', 'vite', 'bin', 'vite.js');
    if (!fs.existsSync(viteJs)) {
      throw new Error(`未找到 Vite 入口脚本：${viteJs}，请先执行 pnpm install`);
    }
    viteProc = spawn(
      process.execPath,
      [viteJs, '--host', '127.0.0.1', '--port', String(vitePort), '--strictPort', '--bypass-lock'],
      {
        cwd: STUDIO_DIR,
        detached: process.platform !== 'win32',
        stdio: 'ignore',
        env: { ...process.env, FORCE_COLOR: '0' },
      },
    );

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
      { detached: process.platform !== 'win32', stdio: 'ignore' },
    );

    const pageTarget = await waitForPageTarget(cdpPort, 15_000);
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

    const ctx = { cdp, baseUrl, options, record, saveShot, screenshots };
    const shouldRun = (id) => !options.onlySuites || options.onlySuites.has(id);
    if (shouldRun('main')) await runMainWindowSuite(ctx);
    if (shouldRun('peq')) await runPeqCommunitySuite(ctx);
    if (shouldRun('settings')) await runSettingsSuite(ctx);
    if (shouldRun('feature')) await runFeaturePagesSuite(ctx);
    if (shouldRun('popover')) await runPopoverMascotSuites(ctx);
    if (shouldRun('touch')) await runMobileTouchSuite(ctx);
    if (shouldRun('ota')) await runOtaLockGeometrySuite(ctx);
    if (shouldRun('journeys')) await runBusinessJourneysSuite(ctx);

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
      for (const f of failures) console.error(`  - ${f}`);
      process.exitCode = 1;
      return;
    }

    console.log(
      `\n[UI-E2E] PASS: 全部 ${results.length}/${results.length} 项实操点击、动效、对比度与多分辨率断言通过（0 报错，0 溢出）。`,
    );
  } finally {
    process.removeListener('SIGINT', onSigInt);
    process.removeListener('SIGTERM', onSigTerm);
    await cleanup();
  }
}

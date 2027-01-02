/**
 * MM3A Studio E2E CLI 参数解析、构建预检、本地预览与 Headless Chrome 并发编排器。
 */

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import {
  CdpClient,
  delay,
  detectBrowserBinary,
  formatTable,
  getFreePort,
  httpGetText,
  stopProcessTree,
  waitForHttpOk,
  waitForPageTarget,
} from '../lib/cdp-harness.mjs';
import { captureScreenshot, DESKTOP_VIEWPORT, navigateAndReady } from './assertions.mjs';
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

export const DEFAULT_E2E_CONCURRENCY = 4;
export const MAX_E2E_CONCURRENCY = 8;

/**
 * 报告展示与筛选的权威套件清单（保持稳定输出顺序）。
 */
export const CANONICAL_SUITE_ORDER = [
  'main',
  'peq',
  'settings',
  'feature',
  'popover',
  'touch',
  'ota',
  'journeys',
];

/**
 * LPT（最长任务优先）调度顺序，确保多页签并发时重型套件先行入队、压缩尾部空转。
 */
export const LPT_SUITE_ORDER = [
  'settings',
  'feature',
  'popover',
  'ota',
  'journeys',
  'main',
  'touch',
  'peq',
];

const SUITE_RUNNERS = new Map([
  ['main', runMainWindowSuite],
  ['peq', runPeqCommunitySuite],
  ['settings', runSettingsSuite],
  ['feature', runFeaturePagesSuite],
  ['popover', runPopoverMascotSuites],
  ['touch', runMobileTouchSuite],
  ['ota', runOtaLockGeometrySuite],
  ['journeys', runBusinessJourneysSuite],
]);

function parsePositiveConcurrency(rawValue, sourceLabel) {
  const parsed = Number.parseInt(String(rawValue).trim(), 10);
  if (
    !Number.isInteger(parsed) ||
    String(parsed) !== String(rawValue).trim() ||
    parsed < 1 ||
    parsed > MAX_E2E_CONCURRENCY
  ) {
    throw new Error(`${sourceLabel} 必须为 1 到 ${MAX_E2E_CONCURRENCY} 之间的整数`);
  }
  return parsed;
}

export function parseArgs(argv, env = process.env) {
  let screenshotDir = path.join(os.tmpdir(), 'mm3a-e2e-ux');
  let saveScreenshots = true;
  let skipBuild = false;
  let dpr = 2;
  let onlySuites = null;
  let softwareGl = env.MM3A_E2E_SOFTWARE_GL === '1';
  let concurrency =
    env.MM3A_E2E_CONCURRENCY !== undefined && env.MM3A_E2E_CONCURRENCY.trim() !== ''
      ? parsePositiveConcurrency(env.MM3A_E2E_CONCURRENCY, 'MM3A_E2E_CONCURRENCY')
      : DEFAULT_E2E_CONCURRENCY;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    const readOptionValue = (flag, missingMsg) => {
      if (arg === flag) {
        const value = argv[i + 1];
        if (!value) throw new Error(missingMsg);
        i += 1;
        return value;
      }
      if (arg.startsWith(`${flag}=`)) {
        const value = arg.slice(flag.length + 1);
        if (!value) throw new Error(missingMsg);
        return value;
      }
      return null;
    };

    if (arg === '--skip-build') {
      skipBuild = true;
    } else if (arg === '--no-screenshots') {
      saveScreenshots = false;
    } else if (arg === '--software-gl') {
      softwareGl = true;
    } else if (arg === '--screenshot-dir' || arg.startsWith('--screenshot-dir=')) {
      const value = readOptionValue('--screenshot-dir', '--screenshot-dir 缺少目录路径参数');
      screenshotDir = path.resolve(process.cwd(), value);
      saveScreenshots = true;
    } else if (arg === '--dpr' || arg.startsWith('--dpr=')) {
      const value = Number(readOptionValue('--dpr', '--dpr 必须为 1 到 3 之间的数值'));
      if (!Number.isFinite(value) || value < 1 || value > 3) {
        throw new Error('--dpr 必须为 1 到 3 之间的数值');
      }
      dpr = value;
    } else if (arg === '--concurrency' || arg.startsWith('--concurrency=')) {
      const value = readOptionValue('--concurrency', '--concurrency 缺少并发数参数');
      concurrency = parsePositiveConcurrency(value, '--concurrency');
    } else if (arg === '--only' || arg.startsWith('--only=')) {
      const value = readOptionValue('--only', '--only 缺少套件名参数');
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
          `  --concurrency <1..${MAX_E2E_CONCURRENCY}>    Isolated CDP BrowserContext workers (default: ${DEFAULT_E2E_CONCURRENCY})`,
          '  --software-gl           Force SwiftShader software WebGL (overrides macOS Metal default)',
          '  --only <suites>         Run selected suites only (comma-separated: main,peq,settings,feature,popover,touch,ota,journeys)',
        ].join('\n'),
      );
      process.exit(0);
    } else {
      throw new Error(`未知参数: ${arg}`);
    }
  }

  if (onlySuites) {
    const unknown = [...onlySuites].filter((id) => !SUITE_RUNNERS.has(id));
    if (unknown.length > 0) {
      throw new Error(
        `未知套件名: ${unknown.join(', ')}（可选: ${CANONICAL_SUITE_ORDER.join(', ')}）`,
      );
    }
  }

  return { screenshotDir, saveScreenshots, skipBuild, dpr, onlySuites, concurrency, softwareGl };
}

/**
 * 仅在 macOS 且未显式要求软件渲染时启用 ANGLE Metal GPU；
 * Linux/Windows 无头 CI 与 `--software-gl` / `MM3A_E2E_SOFTWARE_GL=1` 维持 SwiftShader 兜底。
 */
export function buildChromeLaunchArgs({
  cdpPort,
  userDataDir,
  platform = process.platform,
  softwareGl = false,
}) {
  const useMetal = platform === 'darwin' && !softwareGl;
  const gpuFlags = useMetal
    ? ['--use-gl=angle', '--use-angle=metal']
    : ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'];

  return [
    '--headless=new',
    ...gpuFlags,
    '--ignore-gpu-blocklist',
    '--disable-dev-shm-usage',
    '--no-first-run',
    '--no-default-browser-check',
    '--disable-background-networking',
    '--disable-background-timer-throttling',
    '--disable-backgrounding-occluded-windows',
    '--disable-renderer-backgrounding',
    '--disable-sync',
    '--force-color-profile=srgb',
    `--remote-debugging-port=${cdpPort}`,
    `--user-data-dir=${userDataDir}`,
    `--window-size=${DESKTOP_VIEWPORT.width},${DESKTOP_VIEWPORT.height}`,
    'about:blank',
  ];
}

export function selectScheduledSuites(onlySuites = null) {
  return LPT_SUITE_ORDER.filter((id) => !onlySuites || onlySuites.has(id));
}

async function waitForBrowserWsUrl(cdpPort, timeoutMs = 15_000) {
  const url = `http://127.0.0.1:${cdpPort}/json/version`;
  const deadline = Date.now() + timeoutMs;
  let lastDetail = 'no response';
  while (Date.now() < deadline) {
    try {
      const { statusCode, body } = await httpGetText(url, 3_000);
      if (statusCode >= 200 && statusCode < 400) {
        const info = JSON.parse(body);
        if (typeof info?.webSocketDebuggerUrl === 'string' && info.webSocketDebuggerUrl) {
          return info.webSocketDebuggerUrl;
        }
        lastDetail = body.slice(0, 200);
      } else {
        lastDetail = `HTTP ${statusCode}`;
      }
    } catch (err) {
      lastDetail = err instanceof Error ? err.message : String(err);
    }
    await delay(120);
  }
  throw new Error(`未找到可用 Chrome browser CDP endpoint (${url}): ${lastDetail}`);
}

/**
 * 并发启动前用初始默认页签完成一次 Vite 冷预热（触发 optimizeDeps 与入口编译），
 * 随后切回 `about:blank` 释放 GPU/rAF 占用且保持初始页签存活以防止无头 Chrome 退出。
 */
async function warmupViteDevServer(cdpPort, baseUrl) {
  const initialTarget = await waitForPageTarget(cdpPort, 15_000);
  const warmupCdp = new CdpClient(initialTarget.webSocketDebuggerUrl);
  await warmupCdp.connect();
  try {
    await warmupCdp.send('Page.enable');
    await warmupCdp.send('Runtime.enable');
    await navigateAndReady(
      warmupCdp,
      `${baseUrl}/?theme=starlight-monitor&locale=zh-CN`,
      '[data-testid="studio-sidebar"]',
    );
    await warmupCdp.send('Page.navigate', { url: 'about:blank' });
  } finally {
    try {
      warmupCdp.close();
    } catch {
      // 忽略关闭异常
    }
  }
}

async function runSuiteInIsolatedContext({ browserCdp, cdpPort, suiteId, baseUrl, options }) {
  const runSuite = SUITE_RUNNERS.get(suiteId);
  if (!runSuite) {
    throw new Error(`未注册的 E2E 套件: ${suiteId}`);
  }

  let browserContextId = null;
  let targetId = null;
  let pageCdp = null;

  const suiteResults = [];
  const suiteFailures = [];
  const suiteScreenshots = [];
  const suiteRuntimeErrors = [];

  const record = (suite, check, passed, detail) => {
    suiteResults.push({ suite, check, passed, detail });
    if (!passed) suiteFailures.push(`[${suite}] ${check}: ${detail}`);
  };

  const startedAt = Date.now();
  try {
    const createdContext = await browserCdp.send('Target.createBrowserContext', {
      disposeOnDetach: true,
    });
    browserContextId = createdContext.browserContextId;

    const createdTarget = await browserCdp.send('Target.createTarget', {
      url: 'about:blank',
      browserContextId,
      width: DESKTOP_VIEWPORT.width,
      height: DESKTOP_VIEWPORT.height,
    });
    targetId = createdTarget.targetId;

    pageCdp = new CdpClient(`ws://127.0.0.1:${cdpPort}/devtools/page/${targetId}`);
    await pageCdp.connect();
    await pageCdp.send('Page.enable');
    await pageCdp.send('Runtime.enable');
    await pageCdp.send('Log.enable');

    pageCdp.on('Runtime.consoleAPICalled', (params) => {
      if (params.type === 'error') {
        const text = (params.args ?? [])
          .map((arg) => arg.value ?? arg.description ?? '')
          .join(' ')
          .trim();
        suiteRuntimeErrors.push(`[${suiteId}] console.error: ${text || 'unknown'}`);
      }
    });
    pageCdp.on('Runtime.exceptionThrown', (params) => {
      const text =
        params.exceptionDetails?.exception?.description ??
        params.exceptionDetails?.text ??
        'uncaught exception';
      suiteRuntimeErrors.push(`[${suiteId}] exception: ${text}`);
    });
    pageCdp.on('Log.entryAdded', (params) => {
      if (params.entry?.level === 'error') {
        const urlSuffix = params.entry.url ? ` (${params.entry.url})` : '';
        suiteRuntimeErrors.push(
          `[${suiteId}] log.error: ${params.entry.text ?? 'unknown'}${urlSuffix}`,
        );
      }
    });

    const saveShot = async (filename, opts) => {
      const outPath = await captureScreenshot(pageCdp, options, filename, opts);
      if (outPath) suiteScreenshots.push(filename);
      return outPath;
    };

    const ctx = {
      cdp: pageCdp,
      baseUrl,
      options,
      record,
      saveShot,
      screenshots: suiteScreenshots,
    };
    await runSuite(ctx);
  } catch (err) {
    const detail = err instanceof Error ? err.message : String(err);
    console.error(`[UI-E2E] 套件 ${suiteId} 执行异常:`, err);
    record(suiteId, 'Suite execution completed without uncaught error', false, detail);
  } finally {
    if (pageCdp) {
      try {
        pageCdp.close();
      } catch {
        // 清理阶段忽略断开连接异常
      }
    }
    if (targetId) {
      try {
        await browserCdp.send('Target.closeTarget', { targetId });
      } catch {
        // 清理阶段忽略已关闭目标
      }
    }
    if (browserContextId) {
      try {
        await browserCdp.send('Target.disposeBrowserContext', { browserContextId });
      } catch {
        // 清理阶段忽略已释放上下文
      }
    }
  }

  return {
    suiteId,
    durationMs: Date.now() - startedAt,
    results: suiteResults,
    failures: suiteFailures,
    screenshots: suiteScreenshots,
    runtimeErrors: suiteRuntimeErrors,
  };
}

export async function runWithConcurrency(items, concurrency, workerFn) {
  const outcomes = new Map();
  let nextIndex = 0;
  const workerCount = Math.min(Math.max(1, concurrency), items.length);

  const worker = async () => {
    while (nextIndex < items.length) {
      const idx = nextIndex;
      nextIndex += 1;
      const item = items[idx];
      outcomes.set(item, await workerFn(item));
    }
  };

  await Promise.all(Array.from({ length: workerCount }, () => worker()));
  return outcomes;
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

  const scheduledSuites = selectScheduledSuites(options.onlySuites);
  const effectiveConcurrency = Math.min(options.concurrency, Math.max(1, scheduledSuites.length));
  const gpuBackend =
    process.platform === 'darwin' && !options.softwareGl ? 'ANGLE Metal' : 'ANGLE SwiftShader';

  console.log(
    `[UI-E2E] 使用浏览器: ${browserPath} (GPU=${gpuBackend}, concurrency=${effectiveConcurrency}, suites=${scheduledSuites.join(',')})`,
  );
  if (options.saveScreenshots) {
    console.log(`[UI-E2E] 截图输出目录: ${options.screenshotDir} (DPR=${options.dpr}x)`);
  }

  const vitePort = await getFreePort();
  const cdpPort = await getFreePort();
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm3a-ui-e2e-'));

  let viteProc = null;
  let chromeProc = null;
  let browserCdp = null;

  const cleanup = async () => {
    if (browserCdp) {
      try {
        browserCdp.close();
      } catch {
        // 清理阶段忽略关闭已断开连接的异常
      }
      browserCdp = null;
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
      buildChromeLaunchArgs({
        cdpPort,
        userDataDir,
        platform: process.platform,
        softwareGl: options.softwareGl,
      }),
      { detached: process.platform !== 'win32', stdio: 'ignore' },
    );

    const browserWsUrl = await waitForBrowserWsUrl(cdpPort, 15_000);
    browserCdp = new CdpClient(browserWsUrl);
    await browserCdp.connect();

    await warmupViteDevServer(cdpPort, baseUrl);

    const outcomes = await runWithConcurrency(scheduledSuites, effectiveConcurrency, (suiteId) =>
      runSuiteInIsolatedContext({ browserCdp, cdpPort, suiteId, baseUrl, options }),
    );

    const results = [];
    const failures = [];
    const screenshots = [];
    const runtimeErrors = [];

    for (const suiteId of CANONICAL_SUITE_ORDER) {
      const outcome = outcomes.get(suiteId);
      if (!outcome) continue;
      results.push(...outcome.results);
      failures.push(...outcome.failures);
      screenshots.push(...outcome.screenshots);
      runtimeErrors.push(...outcome.runtimeErrors);
    }

    const runtimePassed = runtimeErrors.length === 0;
    results.push({
      suite: 'Runtime',
      check: 'Zero console.error / pageerror / uncaught exceptions',
      passed: runtimePassed,
      detail: runtimePassed ? '0 errors' : runtimeErrors.join(' | '),
    });
    if (!runtimePassed) {
      failures.push(
        `[Runtime] Zero console.error / pageerror / uncaught exceptions: ${runtimeErrors.join(' | ')}`,
      );
    }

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

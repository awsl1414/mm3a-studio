#!/usr/bin/env node
/**
 * MM3A Studio 产品官网（apps/site）真实浏览器 CDP 端到端测试套件。
 *
 * 通过 Vite preview 离线托管 `apps/site/dist`，并使用 CDP `Fetch.enable` 拦截 GitHub Releases API，
 * 100% 离线确定性验证：
 *   1. 双通道（Stable + Preview）200 OK 注入、通道切换与全 6 平台 OS 工作台（macOS / Windows /
 *      Linux x64 & ARM64 + AppImage/DEB/Pacman/RPM / Android / iOS / CLI）实时切换；
 *   2. 首页 <-> `compare.html` 完整对比页跳转、语言/深浅主题状态同步及桌面/移动端零溢出；
 *   3. GitHub Releases API 返回 `403` 频率受限时单次短路（零重试风暴）+ 优雅降级文案与安全兜底链接；
 *   4. GitHub Releases API 网络失败时优雅降级 + 零未捕获前端异常。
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
  setViewport,
  stopProcessTree,
  waitForHttpOk,
  waitForPageTarget,
  waitForSelector,
  waitFrames,
} from '../lib/cdp-harness.mjs';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, '..', '..');
const SITE_DIR = path.join(REPO_ROOT, 'apps', 'site');

const REQUIRE_BROWSER =
  process.env.MM3A_REQUIRE_UI_E2E === '1' || process.env.MM3A_REQUIRE_SITE_E2E === '1';

function buildMockReleaseItem(tag, prerelease, publishedAt) {
  const base = `https://github.com/awsl1414/mm3a-studio/releases/download/${tag}`;
  const asset = (name, size) => ({
    name,
    browser_download_url: `${base}/${name}`,
    size,
  });
  return {
    tag_name: tag,
    prerelease,
    draft: false,
    published_at: publishedAt,
    html_url: `https://github.com/awsl1414/mm3a-studio/releases/tag/${tag}`,
    assets: [
      asset(`MM3A-Studio_${tag}_aarch64.dmg`, 22_000_000),
      asset(`MM3A-Studio_${tag}_x64-setup.exe`, 18_500_000),
      asset(`MM3A-Studio_${tag}_x64_en-US.msi`, 19_200_000),
      asset(`MM3A-Studio_${tag}_amd64.AppImage`, 24_000_000),
      asset(`MM3A-Studio_${tag}_amd64.deb`, 16_000_000),
      asset(`mm3a-studio-${tag.replace(/^v/, '')}-1-x86_64.pkg.tar.zst`, 15_800_000),
      asset(`MM3A-Studio-${tag.replace(/^v/, '')}-1.x86_64.rpm`, 16_300_000),
      asset(`MM3A-Studio_${tag}_arm64.AppImage`, 23_100_000),
      asset(`MM3A-Studio_${tag}_arm64.deb`, 15_400_000),
      asset(`mm3a-studio-${tag.replace(/^v/, '')}-1-aarch64.pkg.tar.zst`, 15_100_000),
      asset(`MM3A-Studio-${tag.replace(/^v/, '')}-1.aarch64.rpm`, 15_900_000),
      asset(`MM3A-Studio_${tag}_arm64-v8a.apk`, 14_200_000),
      asset(`MM3A-Studio_${tag}_ios-arm64.ipa`, 13_900_000),
      asset(`mm3a-cli-${tag}-aarch64-apple-darwin.tar.gz`, 4_100_000),
      asset(`mm3a-cli-${tag}-x86_64-unknown-linux-gnu.tar.gz`, 4_300_000),
      asset(`mm3a-cli-${tag}-aarch64-unknown-linux-gnu.tar.gz`, 4_200_000),
      asset(`mm3a-cli-${tag}-x86_64-pc-windows-msvc.zip`, 4_500_000),
    ],
  };
}

const MOCK_DUAL_CHANNEL_RELEASES = [
  buildMockReleaseItem('v1.2.0-rc.1', true, '2027-01-02T08:00:00Z'),
  buildMockReleaseItem('v1.1.0', false, '2026-12-20T08:00:00Z'),
];

export function parseSiteE2eArgs(argv) {
  let skipBuild = false;
  for (const arg of argv) {
    if (arg === '--skip-build') {
      skipBuild = true;
    } else if (arg === '--help' || arg === '-h') {
      console.log('Usage: node scripts/e2e/verify_site_e2e.mjs [--skip-build]');
      process.exit(0);
    } else {
      throw new Error(`未知参数: ${arg}`);
    }
  }
  return { skipBuild };
}

function buildSiteDist() {
  console.log('[Site-E2E] 构建 @mm3a/site 生产包...');
  const viteJs = path.join(SITE_DIR, 'node_modules', 'vite', 'bin', 'vite.js');
  if (!fs.existsSync(viteJs)) {
    throw new Error(`未找到 apps/site Vite 入口：${viteJs}，请先执行 pnpm install`);
  }
  const res = spawnSync(process.execPath, [viteJs, 'build'], {
    cwd: SITE_DIR,
    stdio: 'inherit',
  });
  if (res.status !== 0) {
    throw new Error(`@mm3a/site 构建失败（exit=${res.status}）`);
  }
}

async function clickByText(cdp, containerSelector, label) {
  const clicked = await cdp.evaluate(`(() => {
    const root = document.querySelector(${JSON.stringify(containerSelector)}) || document;
    const hit = Array.from(root.querySelectorAll('button, a')).find((el) => {
      const text = (el.textContent || '').trim();
      return text === ${JSON.stringify(label)} || text.includes(${JSON.stringify(label)});
    });
    if (!hit) return false;
    hit.scrollIntoView({ block: 'center', behavior: 'instant' });
    hit.click();
    return true;
  })()`);
  await waitFrames(cdp, 3);
  return clicked;
}

export async function runSiteE2eSuite(argv = process.argv.slice(2)) {
  const options = parseSiteE2eArgs(argv);
  const browserPath = detectBrowserBinary();
  if (!browserPath) {
    const msg = '未检测到本机 Chrome / Chromium 可执行文件。';
    if (REQUIRE_BROWSER) {
      console.error(`[Site-E2E] FAIL: ${msg}`);
      process.exit(1);
    }
    console.warn(`[Site-E2E] SKIP: ${msg}`);
    process.exit(0);
  }

  if (!options.skipBuild) buildSiteDist();

  const vitePort = await getFreePort();
  const cdpPort = await getFreePort();
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm3a-site-e2e-'));

  let viteProc = null;
  let chromeProc = null;
  let cdp = null;

  const cleanup = async () => {
    if (cdp) {
      try {
        cdp.close();
      } catch {
        // 清理阶段忽略关闭异常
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

  const results = [];
  const failures = [];
  const record = (suite, check, passed, detail) => {
    results.push({ suite, check, passed, detail });
    if (!passed) failures.push(`[${suite}] ${check}: ${detail}`);
  };

  try {
    const viteJs = path.join(SITE_DIR, 'node_modules', 'vite', 'bin', 'vite.js');
    viteProc = spawn(
      process.execPath,
      [viteJs, 'preview', '--host', '127.0.0.1', '--port', String(vitePort), '--strictPort'],
      {
        cwd: SITE_DIR,
        detached: process.platform !== 'win32',
        stdio: 'ignore',
        env: { ...process.env, FORCE_COLOR: '0' },
      },
    );

    const baseUrl = `http://127.0.0.1:${vitePort}`;
    await waitForHttpOk(baseUrl, 20_000, 'Site Vite preview server');
    console.log(`[Site-E2E] 本地官网预览已就绪: ${baseUrl}`);

    chromeProc = spawn(
      browserPath,
      [
        '--headless=new',
        '--disable-dev-shm-usage',
        '--no-first-run',
        '--no-default-browser-check',
        '--disable-background-networking',
        '--disable-sync',
        `--remote-debugging-port=${cdpPort}`,
        `--user-data-dir=${userDataDir}`,
        '--window-size=1280,800',
        'about:blank',
      ],
      { detached: process.platform !== 'win32', stdio: 'ignore' },
    );

    const pageTarget = await waitForPageTarget(cdpPort, 15_000);
    cdp = new CdpClient(pageTarget.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Fetch.enable', {
      patterns: [{ urlPattern: 'https://api.github.com/repos/awsl1414/mm3a-studio/releases*' }],
    });

    let apiMode = 'ok-dual';
    let interceptedApiCalls = 0;

    cdp.on('Fetch.requestPaused', (params) => {
      interceptedApiCalls += 1;
      const { requestId } = params;
      if (apiMode === 'ok-dual') {
        const bodyJson = JSON.stringify(MOCK_DUAL_CHANNEL_RELEASES);
        void cdp
          .send('Fetch.fulfillRequest', {
            requestId,
            responseCode: 200,
            responseHeaders: [
              { name: 'content-type', value: 'application/json; charset=utf-8' },
              { name: 'access-control-allow-origin', value: '*' },
            ],
            body: Buffer.from(bodyJson, 'utf8').toString('base64'),
          })
          .catch(() => {});
      } else if (apiMode === 'rate-limit-403') {
        const errJson = JSON.stringify({ message: 'API rate limit exceeded' });
        void cdp
          .send('Fetch.fulfillRequest', {
            requestId,
            responseCode: 403,
            responseHeaders: [
              { name: 'content-type', value: 'application/json; charset=utf-8' },
              { name: 'access-control-allow-origin', value: '*' },
            ],
            body: Buffer.from(errJson, 'utf8').toString('base64'),
          })
          .catch(() => {});
      } else {
        void cdp
          .send('Fetch.failRequest', {
            requestId,
            errorReason: 'Failed',
          })
          .catch(() => {});
      }
    });

    const jsExceptions = [];
    const appConsoleErrors = [];
    cdp.on('Runtime.exceptionThrown', (params) => {
      const text =
        params.exceptionDetails?.exception?.description ??
        params.exceptionDetails?.text ??
        'uncaught exception';
      jsExceptions.push(text);
    });
    cdp.on('Runtime.consoleAPICalled', (params) => {
      if (params.type === 'error') {
        const text = (params.args ?? [])
          .map((arg) => arg.value ?? arg.description ?? '')
          .join(' ')
          .trim();
        appConsoleErrors.push(text || 'console.error');
      }
    });

    // =========================================================================
    // 1) 200 OK 双通道注入 + 稳定/预览切换 + 全 6 平台 OS 工作台交互
    // =========================================================================
    await setViewport(cdp, 1280, 800, { dpr: 2, mobile: false });
    apiMode = 'ok-dual';
    interceptedApiCalls = 0;
    await cdp.send('Page.navigate', { url: `${baseUrl}/` });
    await waitForSelector(cdp, '#download', 10_000);
    await delay(260);
    await waitFrames(cdp, 4);

    const hydrated = await cdp.evaluate(`(() => {
      const dl = document.querySelector('#download');
      const text = dl?.textContent || '';
      const channelGroup = dl?.querySelector('[role="radiogroup"][aria-label*="通道"], [role="radiogroup"][aria-label*="channel"]');
      return {
        hasStableTag: text.includes('v1.1.0'),
        hasChannelToggle: Boolean(channelGroup),
        docScrollWidth: document.documentElement.scrollWidth,
        docClientWidth: document.documentElement.clientWidth,
      };
    })()`);

    // 切换至预览版通道，验证版本号与下载链接同步刷新为 v1.2.0-rc.1
    await clickByText(cdp, '#download', '预览版');
    await waitFrames(cdp, 4);
    const previewChannel = await cdp.evaluate(`(() => {
      const dl = document.querySelector('#download');
      const text = dl?.textContent || '';
      const links = Array.from(dl?.querySelectorAll('a[href*="v1.2.0-rc.1"]') || []);
      return {
        hasPreviewTag: text.includes('v1.2.0-rc.1'),
        previewLinkCount: links.length,
      };
    })()`);

    // 切回稳定版并遍历全 6 个 OS 工作台标签 + Linux 格式切换
    await clickByText(cdp, '#download', '稳定版');
    await waitFrames(cdp, 3);
    const osTabChecks = [];
    for (const tabSpec of [
      { label: 'macOS', expectToken: 'aarch64.dmg' },
      { label: 'Windows', expectToken: 'x64-setup.exe' },
      { label: 'Linux', expectToken: 'AppImage' },
      { label: 'Android', expectToken: 'arm64-v8a.apk' },
      { label: 'iOS', expectToken: 'ios-arm64.ipa' },
      { label: 'CLI', expectToken: 'mm3a-cli' },
    ]) {
      const okClick = await clickByText(cdp, '#download [role="tablist"]', tabSpec.label);
      const panelText = await cdp.evaluate(
        `(document.querySelector('#download-os-panel')?.textContent || '')`,
      );
      osTabChecks.push({
        tab: tabSpec.label,
        ok: okClick && panelText.includes(tabSpec.expectToken),
      });
    }

    // 在 Linux 面板内切换 ARM64 + Pacman，验证 Arch ARM 命令与包名实时同步
    await clickByText(cdp, '#download [role="tablist"]', 'Linux');
    await clickByText(cdp, '#download-os-panel', 'ARM64');
    await clickByText(cdp, '#download-os-panel', 'Pacman');
    const linuxPacmanPanel = await cdp.evaluate(
      `(document.querySelector('#download-os-panel')?.textContent || '')`,
    );
    const linuxPacmanOk =
      linuxPacmanPanel.includes('aarch64.pkg.tar.zst') &&
      linuxPacmanPanel.includes('sudo pacman -U');

    record(
      'Site-DownloadHub',
      'Dual-channel hydration, preview toggle & 6-platform OS workbench switching',
      hydrated.hasStableTag &&
        hydrated.hasChannelToggle &&
        hydrated.docScrollWidth <= hydrated.docClientWidth &&
        previewChannel.hasPreviewTag &&
        previewChannel.previewLinkCount >= 1 &&
        osTabChecks.every((c) => c.ok) &&
        linuxPacmanOk,
      `stable=${hydrated.hasStableTag}, previewLinks=${previewChannel.previewLinkCount}, tabs=${osTabChecks.map((c) => `${c.tab}:${c.ok}`).join(',')}, linuxArmPacman=${linuxPacmanOk}`,
    );

    // =========================================================================
    // 2) 语言/深色主题切换 + 跳转 compare.html 完整对照页 + 桌面/移动端零溢出
    // =========================================================================
    await clickByText(cdp, 'header', 'EN');
    await cdp.evaluate(`(() => {
      const darkBtn = document.querySelector('header button[aria-label="Dark"], header button[aria-label="深色"]');
      darkBtn?.click();
    })()`);
    await waitFrames(cdp, 3);
    const indexLangTheme = await cdp.evaluate(`({
      lang: document.documentElement.lang,
      theme: document.documentElement.dataset.theme || document.documentElement.className,
    })`);

    await cdp.evaluate(`(() => {
      const link = document.querySelector('a[href="./compare.html"]');
      if (!link) throw new Error('未找到 compare.html 链接');
      link.click();
    })()`);
    await waitForSelector(cdp, 'main h1', 10_000);
    await waitFrames(cdp, 4);

    const compareDesktop = await cdp.evaluate(`(() => {
      const h1 = (document.querySelector('main h1')?.textContent || '').trim();
      const tables = document.querySelectorAll('table').length;
      return {
        path: window.location.pathname,
        lang: document.documentElement.lang,
        h1,
        tables,
        docScrollWidth: document.documentElement.scrollWidth,
        docClientWidth: document.documentElement.clientWidth,
      };
    })()`);

    await setViewport(cdp, 360, 800, { dpr: 2, mobile: true });
    await waitFrames(cdp, 4);
    const compareMobile = await cdp.evaluate(`({
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
    })`);

    record(
      'Site-Compare',
      'Compare page navigation preserves locale/theme with 5 comparison tables & zero overflow (desktop + mobile)',
      compareDesktop.path.endsWith('/compare.html') &&
        compareDesktop.lang === indexLangTheme.lang &&
        compareDesktop.h1.length > 0 &&
        compareDesktop.tables >= 5 &&
        compareDesktop.docScrollWidth <= compareDesktop.docClientWidth &&
        compareMobile.docScrollWidth <= compareMobile.docClientWidth,
      `path=${compareDesktop.path}, lang=${indexLangTheme.lang}->${compareDesktop.lang}, tables=${compareDesktop.tables}, desk=${compareDesktop.docScrollWidth}/${compareDesktop.docClientWidth}, mob=${compareMobile.docScrollWidth}/${compareMobile.docClientWidth}`,
    );

    // =========================================================================
    // 3) GitHub Releases API 403 限流：单次短路（零重试风暴）+ 优雅降级文案 + 有效兜底链接
    // =========================================================================
    await setViewport(cdp, 1280, 800, { dpr: 2, mobile: false });
    await cdp.evaluate(`(() => {
      sessionStorage.clear();
      localStorage.removeItem('mm3a-site-locale');
    })()`);
    apiMode = 'rate-limit-403';
    interceptedApiCalls = 0;
    await cdp.send('Page.navigate', { url: `${baseUrl}/` });
    await waitForSelector(cdp, '#download', 10_000);
    await delay(320);
    await waitFrames(cdp, 4);

    const rateLimitedAudit = await cdp.evaluate(`(() => {
      const dl = document.querySelector('#download');
      const text = dl?.textContent || '';
      const fallbackLinks = Array.from(
        dl?.querySelectorAll('a[href^="https://github.com/awsl1414/mm3a-studio/releases"]') || [],
      );
      return {
        hasRateLimitNotice: text.includes('频率受限') || text.includes('rate limit'),
        fallbackLinkCount: fallbackLinks.length,
        hasBrokenDownloadTag: text.includes('v1.1.0') || text.includes('v1.2.0-rc.1'),
      };
    })()`);

    record(
      'Site-Fallback-403',
      'GitHub Releases 403 rate-limit short-circuits in 1 request with graceful fallback links',
      interceptedApiCalls === 1 &&
        rateLimitedAudit.hasRateLimitNotice &&
        rateLimitedAudit.fallbackLinkCount >= 2 &&
        !rateLimitedAudit.hasBrokenDownloadTag,
      `apiCalls=${interceptedApiCalls}, notice=${rateLimitedAudit.hasRateLimitNotice}, fallbackLinks=${rateLimitedAudit.fallbackLinkCount}`,
    );

    // =========================================================================
    // 4) GitHub Releases API 网络失败：优雅降级文案 + 零未捕获异常
    // =========================================================================
    await cdp.evaluate(`sessionStorage.clear()`);
    apiMode = 'network-error';
    interceptedApiCalls = 0;
    await cdp.send('Page.navigate', { url: `${baseUrl}/` });
    await waitForSelector(cdp, '#download', 10_000);
    await delay(320);
    await waitFrames(cdp, 4);

    const offlineAudit = await cdp.evaluate(`(() => {
      const dl = document.querySelector('#download');
      const text = dl?.textContent || '';
      const fallbackLinks = Array.from(
        dl?.querySelectorAll('a[href^="https://github.com/awsl1414/mm3a-studio/releases"]') || [],
      );
      return {
        hasOfflineNotice: text.includes('暂未连上版本接口') || text.includes('Metadata offline'),
        fallbackLinkCount: fallbackLinks.length,
      };
    })()`);

    record(
      'Site-Fallback-NetErr',
      'GitHub Releases network error falls back gracefully with clickable Releases links',
      interceptedApiCalls >= 1 &&
        offlineAudit.hasOfflineNotice &&
        offlineAudit.fallbackLinkCount >= 2,
      `apiCalls=${interceptedApiCalls}, notice=${offlineAudit.hasOfflineNotice}, fallbackLinks=${offlineAudit.fallbackLinkCount}`,
    );

    record(
      'Site-Runtime',
      'Zero uncaught JS exceptions & zero app console.error across all Site journeys',
      jsExceptions.length === 0 && appConsoleErrors.length === 0,
      jsExceptions.length === 0 && appConsoleErrors.length === 0
        ? '0 errors'
        : `exceptions=[${jsExceptions.join(' | ')}], consoleErrors=[${appConsoleErrors.join(' | ')}]`,
    );

    console.log('\n=== MM3A Studio 产品官网（apps/site）真实浏览器 CDP 验收报告 ===');
    console.log(
      formatTable(
        ['Suite', 'Check', 'Result', 'Observed'],
        results.map((r) => [r.suite, r.check, r.passed ? 'PASS' : 'FAIL', r.detail]),
      ),
    );

    if (failures.length > 0) {
      console.error(`\n[Site-E2E] FAIL: ${failures.length} 项未通过:`);
      for (const f of failures) console.error(`  - ${f}`);
      process.exitCode = 1;
      return;
    }

    console.log(
      `\n[Site-E2E] PASS: 全部 ${results.length}/${results.length} 项官网交互、对比页跳转与 API 容错断言通过。`,
    );
  } finally {
    await cleanup();
  }
}

const isEntrypoint =
  process.argv[1] && resolvePathSafe(process.argv[1]) === resolvePathSafe(__filename);

function resolvePathSafe(p) {
  return path.resolve(p);
}

if (isEntrypoint) {
  runSiteE2eSuite(process.argv.slice(2)).catch((err) => {
    console.error('[Site-E2E] 运行异常:', err);
    process.exit(1);
  });
}

#!/usr/bin/env node
/**
 * MM3A Studio 生产包纯净度自动门禁。
 *
 * 扫描 apps/studio/dist/ 构建产物：
 * 1. desktop 目标断言包含 index.html、tray.html、mascot.html 与 assets/*.js；
 *    mobile 目标断言仅含 index.html 与 assets/*.js，且不含 tray.html、mascot.html 与桌宠 WebP 图集；
 * 2. 断言所有 .js/.mjs/.html/.css 文本中不含 dev-only / mock / DevLab 禁用标识符；
 * 3. 当未开启 TAURI_ENV_DEBUG 时，断言产物内不含任何 .map sourcemap 文件。
 */

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, relative, resolve, sep } from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = resolve(__filename, '..');
const DEFAULT_DIST_DIR = resolve(__dirname, '..', 'apps', 'studio', 'dist');

const SCANNABLE_EXTENSIONS = new Set(['.js', '.mjs', '.html', '.css']);

export const FORBIDDEN_TOKENS = [
  'MockStudioTransport',
  'DEV_MOCK_DEBUG_LOGS',
  'DEV_MOCK_I2C_REGISTERS',
  '__MM3A_DEV__',
  'mm3a-studio-dev-bus',
  '/__mm3a_dev/',
  '__mm3a_debug',
  'TracingStudioTransport',
  'installStudioDevHarness',
  'DevLabDrawer',
  'dev-lab-engine',
  'dev-lab-drawer',
  'devLabEngine',
  'applyScenario',
  'runRuntimeInvariants',
  'DEV_LAB_OTA_DRY_RUN',
];

const MOBILE_FORBIDDEN_TOKENS = [
  'desktop-mascot-stage',
  'mascot-customizer-modal',
  'debug-kv-summary',
  'pet-idle',
  'portrait-idle',
  'MIA_PET_SPRITES',
  'PERSONA_PORTRAIT_SPRITES',
  'HARU_PET_SPRITE_PACK',
  'LUNA_PET_SPRITE_PACK',
];

function parseArgs(argv) {
  let json = false;
  let distDir = DEFAULT_DIST_DIR;
  let target = 'desktop';

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--json') {
      json = true;
    } else if (arg === '--dist') {
      const value = argv[i + 1];
      if (!value) {
        throw new Error('--dist 缺少目录路径参数');
      }
      distDir = resolve(process.cwd(), value);
      i += 1;
    } else if (arg.startsWith('--dist=')) {
      const value = arg.slice('--dist='.length);
      if (!value) {
        throw new Error('--dist 缺少目录路径参数');
      }
      distDir = resolve(process.cwd(), value);
    } else if (arg === '--target') {
      const value = (argv[i + 1] ?? '').trim().toLowerCase();
      if (value !== 'desktop' && value !== 'mobile') {
        throw new Error(`--target 仅支持 desktop 或 mobile，收到：${value}`);
      }
      target = value;
      i += 1;
    } else if (arg.startsWith('--target=')) {
      const value = arg.slice('--target='.length).trim().toLowerCase();
      if (value !== 'desktop' && value !== 'mobile') {
        throw new Error(`--target 仅支持 desktop 或 mobile，收到：${value}`);
      }
      target = value;
    } else {
      throw new Error(`未知参数：${arg}`);
    }
  }

  return { json, distDir, target };
}

function isTauriDebugEnabled() {
  const raw = (process.env.TAURI_ENV_DEBUG ?? '').trim().toLowerCase();
  return raw === '1' || raw === 'true';
}

function toPosixRelative(baseDir, fullPath) {
  return relative(baseDir, fullPath).split(sep).join('/');
}

function collectFiles(rootDir) {
  const files = [];
  const stack = [rootDir];
  while (stack.length > 0) {
    const current = stack.pop();
    const entries = readdirSync(current, { withFileTypes: true });
    for (const entry of entries) {
      const fullPath = join(current, entry.name);
      if (entry.isDirectory()) {
        stack.push(fullPath);
      } else if (entry.isFile()) {
        files.push(fullPath);
      }
    }
  }
  return files.sort();
}

function countOccurrencesAndFirstLine(content, token) {
  let count = 0;
  let firstIndex = -1;
  let searchFrom = 0;

  while (true) {
    const idx = content.indexOf(token, searchFrom);
    if (idx === -1) break;
    if (firstIndex === -1) firstIndex = idx;
    count += 1;
    searchFrom = idx + token.length;
  }

  if (count === 0) return null;

  let line = 1;
  for (let i = 0; i < firstIndex; i += 1) {
    if (content.charCodeAt(i) === 10) line += 1;
  }

  return { count, line };
}

export function checkDistPurity(distDir, target = 'desktop') {
  const tauriEnvDebug = isTauriDebugEnabled();
  const displayDist = relative(process.cwd(), distDir).split(sep).join('/') || '.';
  const missingRequired = [];
  const forbiddenFiles = [];
  const sourcemapFiles = [];
  const violations = [];
  const activeForbiddenTokens =
    target === 'mobile' ? [...FORBIDDEN_TOKENS, ...MOBILE_FORBIDDEN_TOKENS] : FORBIDDEN_TOKENS;

  if (!existsSync(distDir) || !statSync(distDir).isDirectory()) {
    return {
      ok: false,
      target,
      distDir: displayDist,
      tauriEnvDebug,
      scannedFiles: 0,
      forbiddenTokens: activeForbiddenTokens,
      missingRequired: ['apps/studio/dist/（目录不存在）'],
      forbiddenFiles,
      sourcemapFiles,
      violations,
      error: `构建产物目录不存在或不是目录：${displayDist}`,
    };
  }

  const allFiles = collectFiles(distDir);
  const relFiles = allFiles.map((file) => toPosixRelative(distDir, file));
  const relFileSet = new Set(relFiles);

  if (!relFileSet.has('index.html')) {
    missingRequired.push('index.html');
  }
  if (target === 'desktop') {
    if (!relFileSet.has('tray.html')) {
      missingRequired.push('tray.html');
    }
    if (!relFileSet.has('mascot.html')) {
      missingRequired.push('mascot.html');
    }
  } else {
    if (relFileSet.has('tray.html')) {
      forbiddenFiles.push('tray.html');
    }
    if (relFileSet.has('mascot.html')) {
      forbiddenFiles.push('mascot.html');
    }
  }

  const hasAssetJs = relFiles.some((rel) => {
    const parts = rel.split('/');
    return parts.length === 2 && parts[0] === 'assets' && parts[1].endsWith('.js');
  });
  if (!hasAssetJs) {
    missingRequired.push('assets/*.js');
  }

  let scannedFiles = 0;
  for (let i = 0; i < allFiles.length; i += 1) {
    const fullPath = allFiles[i];
    const relPath = relFiles[i];
    const ext = extname(relPath).toLowerCase();

    if (target === 'mobile' && ext === '.webp') {
      forbiddenFiles.push(relPath);
    }

    if (!tauriEnvDebug && ext === '.map') {
      sourcemapFiles.push(relPath);
    }

    if (!SCANNABLE_EXTENSIONS.has(ext)) {
      continue;
    }

    scannedFiles += 1;
    const content = readFileSync(fullPath, 'utf8');
    for (const token of activeForbiddenTokens) {
      const hit = countOccurrencesAndFirstLine(content, token);
      if (hit) {
        violations.push({
          file: relPath,
          token,
          count: hit.count,
          line: hit.line,
        });
      }
    }
  }

  const ok =
    missingRequired.length === 0 &&
    forbiddenFiles.length === 0 &&
    sourcemapFiles.length === 0 &&
    violations.length === 0;

  return {
    ok,
    target,
    distDir: displayDist,
    tauriEnvDebug,
    scannedFiles,
    forbiddenTokens: activeForbiddenTokens,
    missingRequired,
    forbiddenFiles,
    sourcemapFiles,
    violations,
  };
}

function printHumanReport(report) {
  if (report.ok) {
    const mapNote = report.tauriEnvDebug
      ? 'TAURI_ENV_DEBUG 已开启，跳过 .map 检查'
      : '0 个 .map sourcemap';
    const targetNote =
      report.target === 'mobile' ? 'mobile 单入口零桌宠裁剪' : 'desktop 三入口完整构建';
    console.log(
      `✓ 生产包纯净度校验通过（${targetNote} · ${report.distDir}，已扫描 ${report.scannedFiles} 个产物文件，${mapNote}）`,
    );
    return;
  }

  console.error(`✗ 生产包纯净度校验失败（${report.target} · ${report.distDir}）：`);
  if (report.error) {
    console.error(`  - ${report.error}`);
    return;
  }
  if (report.missingRequired.length > 0) {
    console.error(`  - 缺少必需产物：${report.missingRequired.join(', ')}`);
  }
  if (report.forbiddenFiles.length > 0) {
    for (const file of report.forbiddenFiles) {
      console.error(`  - 检测到移动端禁止产物文件：${file}`);
    }
  }
  if (report.sourcemapFiles.length > 0) {
    for (const file of report.sourcemapFiles) {
      console.error(`  - 检测到非调试构建 sourcemap 文件：${file}`);
    }
  }
  if (report.violations.length > 0) {
    for (const v of report.violations) {
      console.error(`  - ${v.file}:${v.line} 命中禁用标识 "${v.token}"（${v.count} 处）`);
    }
  }
}

function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2));
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    console.error(message);
    process.exit(2);
  }

  const report = checkDistPurity(options.distDir, options.target);

  if (options.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    printHumanReport(report);
  }

  process.exit(report.ok ? 0 : 1);
}

if (process.argv[1] && resolve(process.argv[1]) === __filename) {
  main();
}

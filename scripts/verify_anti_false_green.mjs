#!/usr/bin/env node
/**
 * MM3A Studio 静态防假绿灯与防吞错硬门禁（零豁免、极速 < 100ms）。
 *
 * 覆盖 4 条跨层防回归红线：
 *   1. no-swallowed-daemon-error-as-offline
 *      禁止 `apps/studio/src-tauri/src/services/device/snapshot.rs` 用
 *      `let Ok(...) = daemon.*.await else { return self.transition_disconnected... }`
 *      盲目吞掉 `ota_in_progress_blocked` 等业务错误并伪装为设备离线。
 *   2. no-silent-always-on-top
 *      禁止 `apps/studio/src-tauri/src/tray.rs` 与 `apps/studio/src-tauri/src/mascot/anchor.rs`
 *      用 `let _ = .*set_always_on_top` 静默吞掉置顶失败（必须记录日志或显式处理）。
 *   3. no-site-copy-regression
 *      扫描 `apps/site/{index.html,compare.html,src/**}`（跳过注释与测试文件，排除代码逻辑 `!`），
 *      拦截用户可见文案中的 `变砖`、`anti-brick`、中文全角感叹号 `！` 或内部波次号 `W\d+` / `PRP-\d+`。
 *   4. no-component-object-url-export
 *      扫描 `apps/studio/src/components/` 下全部 `.svelte`，禁止组件内手写 `URL.createObjectURL` /
 *      同步 `revokeObjectURL` 破坏 WKWebView 下载，强制收口至统一 `downloadTextFile` / 宿主导出服务。
 */

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, relative, resolve, sep } from 'node:path';
import { performance } from 'node:perf_hooks';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import { stripRustCommentsAndLiterals, stripRustTestItems } from './lib/rust-lexer.mjs';

const __filename = fileURLToPath(import.meta.url);
const __dirname = resolve(__filename, '..');
const DEFAULT_ROOT_DIR = resolve(__dirname, '..');

export const ANTI_FALSE_GREEN_RULES = [
  {
    id: 'no-swallowed-daemon-error-as-offline',
    severity: 'error',
    summary: '禁止 snapshot.rs 将 daemon.*.await 错误盲目吞成 transition_disconnected',
  },
  {
    id: 'no-silent-always-on-top',
    severity: 'error',
    summary: '禁止 tray.rs 与 mascot/anchor.rs 使用 let _ = ...set_always_on_top 静默吞错',
  },
  {
    id: 'no-site-copy-regression',
    severity: 'error',
    summary: '禁止 apps/site 用户可见文案出现 变砖 / anti-brick / ！ / Wxx / PRP-xx',
  },
  {
    id: 'no-component-object-url-export',
    severity: 'error',
    summary: '禁止 .svelte 组件内直接调用 URL.createObjectURL / URL.revokeObjectURL',
  },
];

const SITE_TEXT_EXTENSIONS = new Set(['.html', '.svelte', '.ts', '.js', '.mjs', '.json', '.css']);

const SITE_FORBIDDEN_PATTERNS = [
  { label: '恐吓词 "变砖"', pattern: /变砖/g },
  { label: '恐吓词 "anti-brick"', pattern: /anti-brick/gi },
  { label: '中文全角感叹号 "！"', pattern: /！/g },
  { label: '内部波次号 "W<n>"', pattern: /(?<![A-Za-z0-9_])W\d+(?![A-Za-z0-9_])/g },
  { label: '内部提案号 "PRP-<n>"', pattern: /(?<![A-Za-z0-9_])PRP-\d+(?![A-Za-z0-9_])/gi },
];

function toPosix(p) {
  return p.split(sep).join('/');
}

function lineNumberAt(text, index) {
  let line = 1;
  for (let i = 0; i < index && i < text.length; i += 1) {
    if (text.charCodeAt(i) === 10) line += 1;
  }
  return line;
}

function maskNewlinesPreserving(slice) {
  return slice.replace(/[^\n]/g, ' ');
}

/**
 * 保留换行符地擦除 HTML / CSS / JS 块注释与行注释（避免 `http://` 被误当作行注释）。
 */
function stripSiteComments(source, ext) {
  let out = source;
  // HTML / Svelte 注释
  if (ext === '.html' || ext === '.svelte') {
    out = out.replace(/<!--[\s\S]*?-->/g, maskNewlinesPreserving);
  }
  // 块注释 /* ... */
  if (ext !== '.html' && ext !== '.json') {
    out = out.replace(/\/\*[\s\S]*?\*\//g, maskNewlinesPreserving);
  }
  // 行注释（仅在行首或空白之后出现的 `//`，保留 `https://` 等字符串内 URL）
  if (ext === '.ts' || ext === '.js' || ext === '.mjs' || ext === '.svelte') {
    out = out.replace(/(^|[\t ])\/\/[^\n]*/gm, (_, prefix) => prefix);
  }
  return out;
}

function collectFilesRecursive(dir, predicate) {
  if (!existsSync(dir) || !statSync(dir).isDirectory()) return [];
  const results = [];
  const stack = [dir];
  while (stack.length > 0) {
    const current = stack.pop();
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      const fullPath = join(current, entry.name);
      if (entry.isDirectory()) {
        if (entry.name === 'node_modules' || entry.name === 'dist' || entry.name === '.astro') {
          continue;
        }
        stack.push(fullPath);
      } else if (entry.isFile() && predicate(fullPath, entry.name)) {
        results.push(fullPath);
      }
    }
  }
  return results.sort();
}

function checkSnapshotSwallowedDaemonError(rootDir) {
  const relPath = 'apps/studio/src-tauri/src/services/device/snapshot.rs';
  const fullPath = join(rootDir, relPath);
  if (!existsSync(fullPath)) return { scanned: 0, violations: [] };

  const raw = readFileSync(fullPath, 'utf8');
  const cleaned = stripRustTestItems(stripRustCommentsAndLiterals(raw, { stripLiterals: true }));
  const rawLines = raw.split(/\r?\n/);
  const violations = [];

  const pattern =
    /\blet\s+Ok\s*\([\s\S]{0,160}?\)\s*=\s*daemon\s*\.\s*[a-zA-Z0-9_]+\s*\([\s\S]{0,160}?\)\s*\.await\s+else\s*\{[\s\S]{0,220}?\btransition_disconnected/g;

  for (const match of cleaned.matchAll(pattern)) {
    const line = lineNumberAt(cleaned, match.index ?? 0);
    const snippet = (rawLines[line - 1] ?? '').trim().slice(0, 140);
    violations.push({
      ruleId: 'no-swallowed-daemon-error-as-offline',
      severity: 'error',
      file: relPath,
      line,
      message: `daemon.*.await 失败后直接转为 transition_disconnected，严禁吞掉 ota_in_progress_blocked 等业务错误：${snippet}`,
    });
  }

  return { scanned: 1, violations };
}

function checkSilentAlwaysOnTop(rootDir) {
  const targets = [
    'apps/studio/src-tauri/src/tray.rs',
    'apps/studio/src-tauri/src/mascot/anchor.rs',
  ];
  const violations = [];
  let scanned = 0;
  const pattern = /\blet\s+_\s*=\s*[^;\n]*\bset_always_on_top\s*\(/g;

  for (const relPath of targets) {
    const fullPath = join(rootDir, relPath);
    if (!existsSync(fullPath)) continue;
    scanned += 1;
    const raw = readFileSync(fullPath, 'utf8');
    const cleaned = stripRustTestItems(stripRustCommentsAndLiterals(raw, { stripLiterals: true }));
    const rawLines = raw.split(/\r?\n/);

    for (const match of cleaned.matchAll(pattern)) {
      const line = lineNumberAt(cleaned, match.index ?? 0);
      const snippet = (rawLines[line - 1] ?? '').trim().slice(0, 140);
      violations.push({
        ruleId: 'no-silent-always-on-top',
        severity: 'error',
        file: relPath,
        line,
        message: `禁止静默丢弃 set_always_on_top 结果，须记录 tracing::warn! 或显式处理：${snippet}`,
      });
    }
  }

  return { scanned, violations };
}

function checkSiteCopyRegression(rootDir) {
  const targets = [];
  for (const htmlName of ['index.html', 'compare.html']) {
    const p = join(rootDir, 'apps', 'site', htmlName);
    if (existsSync(p)) targets.push(p);
  }
  const siteSrc = join(rootDir, 'apps', 'site', 'src');
  targets.push(
    ...collectFilesRecursive(siteSrc, (_fullPath, name) => {
      if (name.includes('.test.') || name.includes('.spec.')) return false;
      return SITE_TEXT_EXTENSIONS.has(extname(name).toLowerCase());
    }),
  );

  const violations = [];
  for (const fullPath of targets) {
    const relPath = toPosix(relative(rootDir, fullPath));
    const ext = extname(fullPath).toLowerCase();
    const raw = readFileSync(fullPath, 'utf8');
    const cleaned = stripSiteComments(raw, ext);
    const rawLines = raw.split(/\r?\n/);

    for (const { label, pattern } of SITE_FORBIDDEN_PATTERNS) {
      pattern.lastIndex = 0;
      for (const match of cleaned.matchAll(pattern)) {
        const line = lineNumberAt(cleaned, match.index ?? 0);
        const snippet = (rawLines[line - 1] ?? '').trim().slice(0, 140);
        violations.push({
          ruleId: 'no-site-copy-regression',
          severity: 'error',
          file: relPath,
          line,
          message: `官网文案命中禁用项 ${label}（对齐 ui-copy-standards）：${snippet}`,
        });
      }
    }
  }

  return { scanned: targets.length, violations };
}

function checkComponentObjectUrlExport(rootDir) {
  const componentsDir = join(rootDir, 'apps', 'studio', 'src', 'components');
  const targets = collectFilesRecursive(
    componentsDir,
    (_fullPath, name) => extname(name).toLowerCase() === '.svelte',
  );

  const violations = [];
  const pattern = /\bURL\s*\.\s*(?:createObjectURL|revokeObjectURL)\s*\(/g;

  for (const fullPath of targets) {
    const relPath = toPosix(relative(rootDir, fullPath));
    const raw = readFileSync(fullPath, 'utf8');
    const cleaned = stripSiteComments(raw, '.svelte');
    const rawLines = raw.split(/\r?\n/);

    for (const match of cleaned.matchAll(pattern)) {
      const line = lineNumberAt(cleaned, match.index ?? 0);
      const snippet = (rawLines[line - 1] ?? '').trim().slice(0, 140);
      violations.push({
        ruleId: 'no-component-object-url-export',
        severity: 'error',
        file: relPath,
        line,
        message: `组件内禁止直接调用 URL.createObjectURL/revokeObjectURL，请收口至统一 downloadTextFile / 宿主导出服务：${snippet}`,
      });
    }
  }

  return { scanned: targets.length, violations };
}

/**
 * 执行全部 4 项防假绿灯静态审计（零豁免严格模式）。
 */
export function runAntiFalseGreenAudit({ rootDir = DEFAULT_ROOT_DIR } = {}) {
  const start = performance.now();
  const checks = [
    checkSnapshotSwallowedDaemonError(rootDir),
    checkSilentAlwaysOnTop(rootDir),
    checkSiteCopyRegression(rootDir),
    checkComponentObjectUrlExport(rootDir),
  ];

  const filesScanned = checks.reduce((acc, c) => acc + c.scanned, 0);
  const violations = checks.flatMap((c) => c.violations);

  return {
    ok: violations.length === 0,
    filesScanned,
    violations,
    durationMs: performance.now() - start,
  };
}

function main() {
  const result = runAntiFalseGreenAudit();
  if (!result.ok) {
    console.error(
      `✗ 防假绿灯与防吞错门禁失败（${result.violations.length} 处违规，扫描 ${result.filesScanned} 个文件，耗时 ${result.durationMs.toFixed(1)}ms）`,
    );
    for (const v of result.violations) {
      console.error(`  - [${v.ruleId}] ${v.file}:${v.line} ${v.message}`);
    }
    process.exit(1);
  }
  console.log(
    `✓ 防假绿灯与防吞错门禁通过（${ANTI_FALSE_GREEN_RULES.length} 条零豁免红线，扫描 ${result.filesScanned} 个文件，耗时 ${result.durationMs.toFixed(1)}ms）`,
  );
}

const isEntrypoint =
  process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}

#!/usr/bin/env node
/**
 * MM3A Studio 跨技术栈 UI 架构守门员（Agent-First 零依赖静态分析器）。
 *
 * 正交规则模块目录：`scripts/ui-arch/`
 *   - shared.mjs            规则表、路径/行号工具、豁免协议
 *   - lexers.mjs            CSS/HTML/JS/Svelte 行号保持词法剥离与区块扫描器
 *   - css-rules.mjs         Tailwind v4 双变换、transition-all、WKWebView SVG 滤镜、对比度与聚焦/悬停规则
 *   - svelte-perf-rules.mjs 存储边界、IPC 分层、GL 热路径屏障、回流循环与组件行数红线
 *   - hygiene-rules.mjs     源码注释卫生与已弃用 Web/Node API 守门员
 *
 * （纯 Rust 规则 `no-whole-window-clear-glass`、`no-unconditional-set-theme-override`
 *  与 `clippy-too-many-lines-ratchet` 已迁移至 `scripts/verify_rust_architecture.mjs`。）
 */

import { readFileSync } from 'node:fs';
import { relative, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import { auditCssRules, auditSvelteTemplateAndCss, parseCssRules } from './ui-arch/css-rules.mjs';
import {
  auditDeprecatedWebNodeApis,
  auditProcessTaskIdComments,
  extractCommentLines,
  matchProcessTaskIdInComment,
} from './ui-arch/hygiene-rules.mjs';
import {
  scanSvelteOpenTags,
  stripCssComments,
  stripJsCommentsAndLiterals,
} from './ui-arch/lexers.mjs';
import {
  collectFiles,
  isSuppressed,
  KNOWN_RULE_IDS,
  parseSuppressions,
  RULE_DEFINITIONS,
  toPosix,
} from './ui-arch/shared.mjs';
import {
  auditBusinessWebStorage,
  auditDirectTauriApiUsage,
  auditFrontendFileLineLimits,
  auditGlSyncStalls,
  auditSvelteDecouplingAndPerf,
  COMPONENT_SCRIPT_ERROR_MAX_LINES,
  COMPONENT_SCRIPT_RATCHET_LIMITS,
  COMPONENT_SCRIPT_WARN_MAX_LINES,
  FRONTEND_FILE_ERROR_MAX_LINES,
  FRONTEND_FILE_RATCHET_LIMITS,
} from './ui-arch/svelte-perf-rules.mjs';

export {
  COMPONENT_SCRIPT_ERROR_MAX_LINES,
  COMPONENT_SCRIPT_RATCHET_LIMITS,
  COMPONENT_SCRIPT_WARN_MAX_LINES,
  extractCommentLines,
  FRONTEND_FILE_ERROR_MAX_LINES,
  FRONTEND_FILE_RATCHET_LIMITS,
  matchProcessTaskIdInComment,
  parseCssRules,
  parseSuppressions,
  RULE_DEFINITIONS,
  scanSvelteOpenTags,
  stripCssComments,
  stripJsCommentsAndLiterals,
};

const __filename = fileURLToPath(import.meta.url);
const __dirname = resolve(__filename, '..');
const DEFAULT_ROOT_DIR = resolve(__dirname, '..');

export function runArchitectureAudit({ rootDir = DEFAULT_ROOT_DIR, ruleFilter = null } = {}) {
  const start = performance.now();
  const absRoot = resolve(rootDir);
  const studioSrc = resolve(absRoot, 'apps', 'studio', 'src');

  const violations = [];
  let suppressedCount = 0;

  const record = ({
    ruleId,
    severity,
    file,
    line,
    snippet,
    reason,
    fixHint,
    suppressions,
    extraSuppressions = [],
  }) => {
    if (ruleFilter && !ruleFilter.has(ruleId)) return;
    const suppressed =
      isSuppressed(suppressions, line, ruleId) ||
      extraSuppressions.some((item) => isSuppressed(item.suppressions, item.line, ruleId));
    if (suppressed) {
      suppressedCount += 1;
      return;
    }
    const def = RULE_DEFINITIONS.find((r) => r.id === ruleId);
    violations.push({
      ruleId,
      severity: severity ?? def?.severity ?? 'error',
      file,
      line,
      snippet,
      reason,
      fixHint,
    });
  };

  const cssFiles = collectFiles(studioSrc, new Set(['.css']));
  const globalClassTransformRules = new Map();

  for (const fullPath of cssFiles) {
    const relFile = toPosix(relative(absRoot, fullPath));
    const source = readFileSync(fullPath, 'utf8');
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);
    const { rules, keyframes } = parseCssRules(source, 0);
    const classMap = auditCssRules({
      rules,
      keyframes,
      relFile,
      lines,
      suppressions,
      isSvelteFile: false,
      record,
    });
    for (const [cls, entries] of classMap.entries()) {
      if (!globalClassTransformRules.has(cls)) globalClassTransformRules.set(cls, []);
      globalClassTransformRules.get(cls).push(...entries);
    }
  }

  const svelteFiles = collectFiles(studioSrc, new Set(['.svelte'])).filter(
    (p) => !toPosix(p).includes('/__tests__/'),
  );
  for (const fullPath of svelteFiles) {
    const relFile = toPosix(relative(absRoot, fullPath));
    const source = readFileSync(fullPath, 'utf8');
    auditSvelteTemplateAndCss({
      source,
      relFile,
      globalClassTransformRules,
      auditDecouplingAndPerf: auditSvelteDecouplingAndPerf,
      record,
    });
  }

  const scannedComments = auditProcessTaskIdComments({ rootDir: absRoot, record });
  const scannedWebNodeApi = auditDeprecatedWebNodeApis({ rootDir: absRoot, record });
  const scannedBusinessWebStorage = auditBusinessWebStorage({ rootDir: absRoot, record });
  const scannedDirectTauriApi = auditDirectTauriApiUsage({ rootDir: absRoot, record });
  const scannedGlSyncStalls = auditGlSyncStalls({ rootDir: absRoot, record });
  const scannedFrontendFiles = auditFrontendFileLineLimits({ rootDir: absRoot, record });

  violations.sort((a, b) => {
    if (a.severity !== b.severity) return a.severity === 'error' ? -1 : 1;
    if (a.file !== b.file) return a.file.localeCompare(b.file);
    if (a.line !== b.line) return a.line - b.line;
    return a.ruleId.localeCompare(b.ruleId);
  });

  const errorCount = violations.filter((v) => v.severity === 'error').length;
  const warningCount = violations.filter((v) => v.severity === 'warning').length;
  const durationMs = Math.round((performance.now() - start) * 100) / 100;

  return {
    ok: errorCount === 0,
    rootDir: toPosix(absRoot),
    scannedFiles: {
      css: cssFiles.length,
      svelte: svelteFiles.length,
      comments: scannedComments,
      webNodeApi: scannedWebNodeApi,
      businessWebStorage: scannedBusinessWebStorage,
      directTauriApi: scannedDirectTauriApi,
      glSyncStalls: scannedGlSyncStalls,
      frontendFiles: scannedFrontendFiles,
      // 各审计通道扫描总数（含前端文件行数通道）
      total:
        cssFiles.length +
        svelteFiles.length +
        scannedComments +
        scannedWebNodeApi +
        scannedBusinessWebStorage +
        scannedDirectTauriApi +
        scannedGlSyncStalls +
        scannedFrontendFiles,
    },
    durationMs,
    rules: RULE_DEFINITIONS,
    summary: {
      errors: errorCount,
      warnings: warningCount,
      suppressed: suppressedCount,
    },
    violations,
  };
}

function parseCliArgs(argv) {
  let json = false;
  let rootDir = DEFAULT_ROOT_DIR;
  let failOnError = true;
  let failOnWarning = false;
  const selectedRules = [];

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--json') {
      json = true;
    } else if (arg === '--fail-on-error') {
      failOnError = true;
    } else if (arg === '--no-fail-on-error') {
      failOnError = false;
    } else if (arg === '--fail-on-warning') {
      failOnWarning = true;
    } else if (arg === '--root') {
      const value = argv[i + 1];
      if (!value) throw new Error('--root 缺少目录路径参数');
      rootDir = resolve(process.cwd(), value);
      i += 1;
    } else if (arg.startsWith('--root=')) {
      const value = arg.slice('--root='.length);
      if (!value) throw new Error('--root 缺少目录路径参数');
      rootDir = resolve(process.cwd(), value);
    } else if (arg === '--rule') {
      const value = argv[i + 1];
      if (!value) throw new Error('--rule 缺少规则 ID');
      selectedRules.push(
        ...value
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      );
      i += 1;
    } else if (arg.startsWith('--rule=')) {
      selectedRules.push(
        ...arg
          .slice('--rule='.length)
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      );
    } else {
      throw new Error(`未知参数：${arg}`);
    }
  }

  for (const id of selectedRules) {
    if (!KNOWN_RULE_IDS.has(id)) {
      throw new Error(`未知规则 ID：${id}（可选：${[...KNOWN_RULE_IDS].join(', ')}）`);
    }
  }

  return {
    json,
    rootDir,
    failOnError,
    failOnWarning,
    ruleFilter: selectedRules.length > 0 ? new Set(selectedRules) : null,
  };
}

function printHumanReport(report) {
  const { errors, warnings, suppressed } = report.summary;
  const stats = `扫描 CSS ${report.scannedFiles.css} / Svelte ${report.scannedFiles.svelte} / 全仓注释 ${report.scannedFiles.comments} 个文件，耗时 ${report.durationMs.toFixed(1)}ms`;

  if (errors === 0 && warnings === 0) {
    const supNote = suppressed > 0 ? `，白名单放行 ${suppressed} 处` : '';
    console.log(`✓ UI 架构守门员校验通过（0 违规，0 警告${supNote}；${stats}）`);
    return;
  }

  const headerIcon = errors > 0 ? '✗' : '!';
  const out = errors > 0 ? console.error : console.log;
  out(`${headerIcon} UI 架构守门员发现 ${errors} 项错误、${warnings} 项警告（${stats}）：`);

  for (const v of report.violations) {
    const tag = v.severity === 'error' ? 'ERROR' : 'WARN ';
    out(`\n  [${tag}] ${v.ruleId}  ${v.file}:${v.line}`);
    if (v.snippet) out(`    代码: ${v.snippet}`);
    out(`    原因: ${v.reason}`);
    out(`    修复: ${v.fixHint}`);
  }
}

function main() {
  let options;
  try {
    options = parseCliArgs(process.argv.slice(2));
  } catch (err) {
    console.error(err instanceof Error ? err.message : String(err));
    process.exit(2);
  }

  const report = runArchitectureAudit({
    rootDir: options.rootDir,
    ruleFilter: options.ruleFilter,
  });

  if (options.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    printHumanReport(report);
  }

  const shouldFail =
    (options.failOnError && report.summary.errors > 0) ||
    (options.failOnWarning && report.summary.warnings > 0);

  process.exit(shouldFail ? 1 : 0);
}

const isEntrypoint =
  process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}

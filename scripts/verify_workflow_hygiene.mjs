#!/usr/bin/env node
/**
 * GitHub Actions 工作流卫生与反内联巨块静态门禁（零重依赖，< 50ms）。
 *
 * 强制约束：
 *   1. workflow-inline-script-ratchet: 扫描 `.github/workflows/*.yml` 中所有 `run: |` / `script: |`
 *      多行脚本块的有效行数（跳过空行与 `#` 注释）。超过 30 行的块必须受显式只降不升棘轮表锁定，
 *      严禁新增任何 `> 30` 行的无单测 YAML 内联脚本，也严禁存量块继续膨胀。
 *   2. workflow-no-deprecated-action: 校验全部 `uses:`（排除脚本块内部与注释），拦截已弃用或
 *      运行在旧版 Node runtime（如 `actions/github-script@v7` / `node20` 旧主版本）的动作回归。
 */

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, resolve, sep } from 'node:path';
import { performance } from 'node:perf_hooks';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = resolve(__filename, '..');
const DEFAULT_ROOT_DIR = resolve(__dirname, '..');

/** 新增 YAML 内联多行脚本块的有效行数硬上限（超过须抽离至 scripts/ 并配单测）。 */
export const MAX_INLINE_SCRIPT_LINES = 30;

/**
 * 存量 `> 30` 有效行内联脚本块的只降不升棘轮表。
 * key: 相对仓库根目录路径；value: `{ maxBlocks, sortedEffectiveCaps }`（按降序锁死每块最大有效行数）。
 * 抽离或精简后请同步下调数值直至彻底移除条目。
 */
export const WORKFLOW_INLINE_BLOCK_RATCHET = new Map([
  [
    '.github/workflows/release.yml',
    {
      maxBlocks: 11,
      sortedEffectiveCaps: [192, 64, 57, 57, 48, 45, 45, 40, 35, 35, 32],
    },
  ],
  [
    '.github/workflows/upstream-firmware-watch.yml',
    {
      maxBlocks: 1,
      sortedEffectiveCaps: [37],
    },
  ],
]);

/**
 * GitHub Actions 最低允许主版本（拦截旧主版本 / 已弃用 node20 动作回归）。
 * 键为 `owner/repo`（小写），值为当前仓允许的最小主版本号。
 */
export const DEPRECATED_ACTION_MIN_MAJOR = new Map([
  ['actions/checkout', 5],
  ['actions/setup-node', 5],
  ['actions/setup-python', 6],
  ['actions/setup-java', 5],
  ['actions/upload-artifact', 5],
  ['actions/download-artifact', 5],
  ['actions/configure-pages', 5],
  ['actions/upload-pages-artifact', 4],
  ['actions/deploy-pages', 4],
  ['actions/attest-build-provenance', 3],
  ['actions/github-script', 8],
  ['pnpm/action-setup', 5],
  ['softprops/action-gh-release', 3],
]);

function toPosix(p) {
  return p.split(sep).join('/');
}

function isCommentLine(trimmed, kind) {
  if (trimmed.length === 0) return true;
  if (kind === 'script') {
    return trimmed.startsWith('//') || trimmed.startsWith('#');
  }
  return trimmed.startsWith('#');
}

/**
 * 解析单个 YAML 文件中的全部 `run: |` / `script: |` 多行块与真实 `uses:` 引用（跳过脚本块内部）。
 */
export function parseWorkflowFile(content) {
  const lines = content.split(/\r?\n/);
  const blocks = [];
  const usesEntries = [];
  const deprecatedRuntimeLines = [];

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    const trimmed = line.trim();
    if (trimmed.startsWith('#')) continue;

    const blockMatch = line.match(
      /^(\s*)(-\s*)?(run|script):\s*[|>](?:[-+]?\d|\d[-+]|[-+])?\s*(?:#.*)?$/,
    );
    if (blockMatch) {
      const baseIndent = blockMatch[1].length + (blockMatch[2] ? blockMatch[2].length : 0);
      const kind = blockMatch[3];
      const startLine = i + 1;
      let j = i + 1;
      let effectiveLines = 0;
      let firstContent = '';

      while (j < lines.length) {
        const bodyLine = lines[j];
        const bodyTrimmed = bodyLine.trim();
        if (bodyTrimmed.length === 0) {
          j += 1;
          continue;
        }
        const indent = bodyLine.match(/^\s*/)[0].length;
        if (indent <= baseIndent) {
          break;
        }
        if (!isCommentLine(bodyTrimmed, kind)) {
          effectiveLines += 1;
          if (!firstContent) {
            firstContent = bodyTrimmed.slice(0, 80);
          }
        }
        j += 1;
      }

      blocks.push({
        kind,
        startLine,
        endLine: j,
        rawLines: j - startLine,
        effectiveLines,
        preview: firstContent,
      });

      i = j - 1;
      continue;
    }

    // 检查顶层/步骤属性中的 `uses:`，忽略行尾注释
    const usesMatch = line.match(/^\s*(?:-\s*)?uses:\s*['"]?([^\s'"#]+)['"]?/);
    if (usesMatch) {
      usesEntries.push({
        line: i + 1,
        ref: usesMatch[1],
      });
    }

    // 拦截显式 `using: node20` 或 `FORCE_JAVASCRIPT_ACTIONS_TO_NODE24: false` 等旧运行时回退
    if (
      /\bnode20\b/i.test(trimmed) ||
      /FORCE_JAVASCRIPT_ACTIONS_TO_NODE24\s*:\s*['"]?false/i.test(trimmed)
    ) {
      deprecatedRuntimeLines.push({
        line: i + 1,
        snippet: trimmed.slice(0, 120),
      });
    }
  }

  return { blocks, usesEntries, deprecatedRuntimeLines };
}

function collectWorkflowFiles(rootDir) {
  const workflowsDir = join(rootDir, '.github', 'workflows');
  if (!existsSync(workflowsDir) || !statSync(workflowsDir).isDirectory()) {
    return [];
  }
  return readdirSync(workflowsDir)
    .filter((name) => name.endsWith('.yml') || name.endsWith('.yaml'))
    .sort()
    .map((name) => join(workflowsDir, name));
}

function validateUsesRef(relPath, entry) {
  const { ref, line } = entry;
  // 本地动作（./...）与 docker:// 引用跳过主版本检查
  if (ref.startsWith('./') || ref.startsWith('docker://')) {
    return null;
  }
  const atIdx = ref.lastIndexOf('@');
  if (atIdx <= 0) {
    return null;
  }
  const actionName = ref.slice(0, atIdx).toLowerCase();
  const rawVersion = ref.slice(atIdx + 1);
  const isFullSha = /^[0-9a-f]{40}$/i.test(rawVersion);

  // 非 actions/* 第三方动作强制使用 40 位完整 commit SHA 锁定，防范上游可变标签劫持
  if (!actionName.startsWith('actions/')) {
    if (!isFullSha) {
      return {
        ruleId: 'workflow-no-deprecated-action',
        severity: 'error',
        file: relPath,
        line,
        message: `第三方动作 ${ref} 未锁定至完整 40 位 commit SHA（禁止使用可变标签或分支引用）`,
      };
    }
    return null;
  }

  if (isFullSha) {
    return null;
  }

  const majorMatch = rawVersion.match(/^v(\d+)(?:\.|$)/i);
  const minMajor = DEPRECATED_ACTION_MIN_MAJOR.get(actionName);
  if (!majorMatch) {
    return {
      ruleId: 'workflow-no-deprecated-action',
      severity: 'error',
      file: relPath,
      line,
      message: `检测到非固定主版本或非 SHA 的动作引用 ${ref}（须使用完整 40 位 commit SHA 或 vN 稳定主版本标签）`,
    };
  }
  if (minMajor === undefined) {
    return null;
  }
  const major = Number.parseInt(majorMatch[1], 10);
  if (major < minMajor) {
    return {
      ruleId: 'workflow-no-deprecated-action',
      severity: 'error',
      file: relPath,
      line,
      message: `检测到已弃用或旧运行时动作 ${ref}（最低要求 ${actionName}@v${minMajor} 及以上）`,
    };
  }
  return null;
}

/**
 * 执行工作流卫生静态审计，返回 `{ ok, filesScanned, oversizedBlocks, violations, durationMs }`。
 */
export function runWorkflowHygieneAudit({
  rootDir = DEFAULT_ROOT_DIR,
  ratchet = WORKFLOW_INLINE_BLOCK_RATCHET,
  maxLines = MAX_INLINE_SCRIPT_LINES,
} = {}) {
  const start = performance.now();
  const files = collectWorkflowFiles(rootDir);
  const violations = [];
  const oversizedSummary = [];

  for (const fullPath of files) {
    const relPath = toPosix(relative(rootDir, fullPath));
    const content = readFileSync(fullPath, 'utf8');
    const { blocks, usesEntries, deprecatedRuntimeLines } = parseWorkflowFile(content);

    const oversized = blocks.filter((b) => b.effectiveLines > maxLines);
    const ratchetEntry = ratchet.get(relPath);

    if (oversized.length > 0) {
      const sortedActual = [...oversized].sort((a, b) => b.effectiveLines - a.effectiveLines);
      oversizedSummary.push({
        file: relPath,
        count: sortedActual.length,
        effectiveCounts: sortedActual.map((b) => b.effectiveLines),
      });

      if (!ratchetEntry) {
        for (const blk of sortedActual) {
          violations.push({
            ruleId: 'workflow-inline-script-ratchet',
            severity: 'error',
            file: relPath,
            line: blk.startLine,
            message: `新增超过 ${maxLines} 有效行的 ${blk.kind}: | 内联脚本块（实际 ${blk.effectiveLines} 行，请抽离至 scripts/ 并附带单测）：${blk.preview}`,
          });
        }
      } else {
        if (sortedActual.length > ratchetEntry.maxBlocks) {
          violations.push({
            ruleId: 'workflow-inline-script-ratchet',
            severity: 'error',
            file: relPath,
            line: sortedActual[0].startLine,
            message: `${relPath} 超过 ${maxLines} 有效行的内联脚本块数增加：当前 ${sortedActual.length} > 棘轮上限 ${ratchetEntry.maxBlocks}（请抽离新增脚本至 scripts/ 并配单测）`,
          });
        }
        const pairCount = Math.min(sortedActual.length, ratchetEntry.sortedEffectiveCaps.length);
        for (let idx = 0; idx < pairCount; idx += 1) {
          const blk = sortedActual[idx];
          const cap = ratchetEntry.sortedEffectiveCaps[idx];
          if (blk.effectiveLines > cap) {
            violations.push({
              ruleId: 'workflow-inline-script-ratchet',
              severity: 'error',
              file: relPath,
              line: blk.startLine,
              message: `${relPath} 内联脚本块膨胀：第 ${idx + 1} 大块当前 ${blk.effectiveLines} 行 > 棘轮上限 ${cap} 行（L${blk.startLine}-L${blk.endLine}，请抽离至 scripts/）`,
            });
          }
        }
        if (sortedActual.length > ratchetEntry.sortedEffectiveCaps.length) {
          for (
            let idx = ratchetEntry.sortedEffectiveCaps.length;
            idx < sortedActual.length;
            idx += 1
          ) {
            const blk = sortedActual[idx];
            violations.push({
              ruleId: 'workflow-inline-script-ratchet',
              severity: 'error',
              file: relPath,
              line: blk.startLine,
              message: `超出棘轮表的新增 > ${maxLines} 有效行内联脚本块（${blk.effectiveLines} 行，L${blk.startLine}-L${blk.endLine}）：${blk.preview}`,
            });
          }
        }
      }
    }

    for (const entry of usesEntries) {
      const violation = validateUsesRef(relPath, entry);
      if (violation) violations.push(violation);
    }

    for (const dep of deprecatedRuntimeLines) {
      violations.push({
        ruleId: 'workflow-no-deprecated-action',
        severity: 'error',
        file: relPath,
        line: dep.line,
        message: `检测到已弃用 node20 运行时引用或禁用 Node 24 标记：${dep.snippet}`,
      });
    }
  }

  return {
    ok: violations.length === 0,
    filesScanned: files.length,
    oversizedSummary,
    violations,
    durationMs: performance.now() - start,
  };
}

function main() {
  const result = runWorkflowHygieneAudit();
  if (!result.ok) {
    console.error(
      `✗ 工作流卫生门禁失败（${result.violations.length} 处违规，扫描 ${result.filesScanned} 个文件，耗时 ${result.durationMs.toFixed(1)}ms）`,
    );
    for (const v of result.violations) {
      console.error(`  - [${v.ruleId}] ${v.file}:${v.line} ${v.message}`);
    }
    process.exit(1);
  }
  const ratchetDesc = result.oversizedSummary
    .map((s) => `${s.file} (${s.count} 块，最大 ${s.effectiveCounts[0]} 行)`)
    .join('，');
  console.log(
    `✓ 工作流卫生门禁通过（扫描 ${result.filesScanned} 个 workflow，棘轮锁定：${ratchetDesc || '无存量超限块'}，耗时 ${result.durationMs.toFixed(1)}ms）`,
  );
}

const isEntrypoint =
  process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}

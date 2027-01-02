#!/usr/bin/env node
/**
 * 预算受控三阶段 DAG 全仓验证编排器（CLI 入口与执行引擎）。
 *
 * 阶段分工（详见 `scripts/lib/verify-plan.mjs`）：
 * - 第 1 阶段（极速静态与治理，零重型编译竞争）：rulesync、openspec、API Schema、直接二进制 Biome、
 *   UI/Rust 架构与防假绿灯/工作流守门、隔离全量 scripts 单测、cargo fmt、固件静态与版本校验。
 * - 第 2 阶段（重型工具链受控双泳道，活跃核数严格 <= hw.ncpu）：
 *   Lane A（Rust 单 Cargo 拥有者：clippy -> 8x no-default -> 预算并行测试 -> 复用缓存的 DTO/Interop -> iOS 双目标）；
 *   Lane B（Studio Web -> Firmware unittest/Unicorn -> pre-release 官网校验与 CDP E2E）。
 * - 第 3 阶段（pre-release 独占 GPU 浏览器 E2E）：Studio 4-Tab Metal GPU 实操断言。
 */

import { resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';
import {
  AGENTS_MD_MAX_BYTES,
  detectInstalledIosTargets,
  detectOfficialFirmwarePath,
  findFirmwarePythonFiles,
  resolveMainWorktreeRoot,
  resolvePythonBin,
  runTaskGroup,
  validateAgentsMdBudget,
} from './lib/verify-env.mjs';
import {
  buildVerificationPlan,
  computeVerifyBudgets,
  NO_DEFAULT_FEATURE_CRATES,
  VALID_ONLY_VALUES,
  VALID_PROFILES,
  VALID_SKIP_VALUES,
} from './lib/verify-plan.mjs';

export {
  AGENTS_MD_MAX_BYTES,
  buildVerificationPlan,
  computeVerifyBudgets,
  detectInstalledIosTargets,
  detectOfficialFirmwarePath,
  findFirmwarePythonFiles,
  NO_DEFAULT_FEATURE_CRATES,
  resolveMainWorktreeRoot,
  resolvePythonBin,
  VALID_ONLY_VALUES,
  VALID_PROFILES,
  VALID_SKIP_VALUES,
  validateAgentsMdBudget,
};

export function parseOnlyGroups(rawValue) {
  const parts = String(rawValue ?? '')
    .split(',')
    .map((part) => part.trim());

  if (parts.length === 0 || parts.some((part) => part.length === 0)) {
    throw new Error(`--only 参数值 "${rawValue}" 无效（可选：${VALID_ONLY_VALUES.join(', ')}）`);
  }

  for (const part of parts) {
    if (!VALID_ONLY_VALUES.includes(part)) {
      throw new Error(`--only 参数值 "${part}" 无效（可选：${VALID_ONLY_VALUES.join(', ')}）`);
    }
  }

  if (parts.includes('all')) {
    return ['all'];
  }
  return [...new Set(parts)];
}

export function parseSkipGroups(rawValue) {
  const parts = String(rawValue ?? '')
    .split(',')
    .map((part) => part.trim());

  if (parts.length === 0 || parts.some((part) => part.length === 0)) {
    throw new Error(`--skip 参数值 "${rawValue}" 无效（可选：${VALID_SKIP_VALUES.join(', ')}）`);
  }

  for (const part of parts) {
    if (!VALID_SKIP_VALUES.includes(part)) {
      throw new Error(`--skip 参数值 "${part}" 无效（可选：${VALID_SKIP_VALUES.join(', ')}）`);
    }
  }

  return [...new Set(parts)];
}

export function parseArgs(argv, env = process.env) {
  let profile = 'default';
  let rawOnly = null;
  let rawSkip = null;
  let requireUnicorn = env.MM3A_REQUIRE_UNICORN === '1';

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--only') {
      const value = argv[i + 1];
      if (!value) {
        throw new Error(`--only 缺少参数值（可选：${VALID_ONLY_VALUES.join(', ')}）`);
      }
      rawOnly = value;
      i += 1;
    } else if (arg.startsWith('--only=')) {
      rawOnly = arg.slice('--only='.length);
    } else if (arg === '--skip') {
      const value = argv[i + 1];
      if (!value) {
        throw new Error(`--skip 缺少参数值（可选：${VALID_SKIP_VALUES.join(', ')}）`);
      }
      rawSkip = value;
      i += 1;
    } else if (arg.startsWith('--skip=')) {
      rawSkip = arg.slice('--skip='.length);
    } else if (arg === '--profile') {
      const value = argv[i + 1];
      if (!value || !VALID_PROFILES.includes(value)) {
        throw new Error(
          `--profile 参数值 "${value ?? ''}" 无效（可选：${VALID_PROFILES.join(', ')}）`,
        );
      }
      profile = value;
      i += 1;
    } else if (arg.startsWith('--profile=')) {
      const value = arg.slice('--profile='.length);
      if (!VALID_PROFILES.includes(value)) {
        throw new Error(`--profile 参数值 "${value}" 无效（可选：${VALID_PROFILES.join(', ')}）`);
      }
      profile = value;
    } else if (arg === '--require-unicorn') {
      requireUnicorn = true;
    } else {
      throw new Error(`未知参数：${arg}`);
    }
  }

  const onlyGroups = rawOnly === null ? ['all'] : parseOnlyGroups(rawOnly);
  const skipGroups = rawSkip === null ? [] : parseSkipGroups(rawSkip);

  return { profile, onlyGroups, skipGroups, requireUnicorn };
}

function makeSkippedResult(group, skipMessage) {
  return {
    id: group.id,
    label: group.label,
    ok: true,
    skipped: true,
    skipMessage,
    durationSec: 0,
  };
}

async function runSequentialLane(groups, failedIds, executor) {
  const results = [];
  for (const group of groups) {
    const blockedBy = (group.dependsOn ?? []).filter((dep) => failedIds.has(dep));
    if (blockedBy.length > 0) {
      results.push(
        makeSkippedResult(group, `前置依赖存在失败（${blockedBy.join(', ')}），已跳过该项`),
      );
      continue;
    }
    const res = await executor(group);
    if (!res.ok) {
      failedIds.add(group.id);
    }
    results.push(res);
  }
  return results;
}

export async function executeVerificationPlan(plan, executor = runTaskGroup) {
  const results = [];
  const failedIds = new Set();

  if (plan.wave1.length > 0) {
    const wave1Results = await Promise.all(plan.wave1.map((group) => executor(group)));
    for (const res of wave1Results) {
      if (!res.ok) failedIds.add(res.id);
      results.push(res);
    }
  }

  const wave1Failed = failedIds.size > 0;
  const allWave2Groups = [...plan.wave2.laneA, ...plan.wave2.laneB];

  if (allWave2Groups.length > 0) {
    if (wave1Failed) {
      const reason =
        '前置静态与治理阶段存在失败，已跳过重型工具链阶段（请修复后复跑；若为干净 worktree 缺 rulesync 产物请先运行 make sync）';
      for (const group of allWave2Groups) {
        results.push(makeSkippedResult(group, reason));
      }
    } else {
      const [laneAResults, laneBResults] = await Promise.all([
        runSequentialLane(plan.wave2.laneA, failedIds, executor),
        runSequentialLane(plan.wave2.laneB, failedIds, executor),
      ]);
      results.push(...laneAResults, ...laneBResults);
    }
  }

  if (plan.wave3.length > 0) {
    if (failedIds.size > 0) {
      const reason = '前置校验阶段存在失败，已跳过浏览器 E2E 阶段';
      for (const group of plan.wave3) {
        results.push(makeSkippedResult(group, reason));
      }
    } else {
      const wave3Results = await Promise.all(plan.wave3.map((group) => executor(group)));
      for (const res of wave3Results) {
        if (!res.ok) failedIds.add(res.id);
        results.push(res);
      }
    }
  }

  return results;
}

function reportResults(results, plan, totalSec) {
  let failedCount = 0;
  let skippedCount = 0;
  const { budgets, profile } = plan;
  console.log(
    `[verify] profile=${profile} | cpu=${budgets.cpuCount} | budget(rust=${budgets.rustBudget}, web=${budgets.webBudget}, unicorn=${budgets.unicornWorkers})`,
  );

  for (const res of results) {
    if (res.skipped) {
      skippedCount += 1;
      console.log(`- ${res.label}（已跳过：${res.skipMessage}）`);
    } else if (res.ok) {
      console.log(`✓ ${res.label} (${res.durationSec.toFixed(2)}s)`);
      for (const note of res.notes ?? []) {
        console.log(`  - ${note}`);
      }
    } else {
      failedCount += 1;
      console.error(
        `✗ ${res.label} (${res.durationSec.toFixed(2)}s) [失败：${res.failedStep}，退出码 ${res.code}]`,
      );
    }
  }

  for (const res of results) {
    if (res.ok) continue;
    console.error(`\n--- ${res.failedStep} ---`);
    if (res.stdout) {
      process.stderr.write(res.stdout.endsWith('\n') ? res.stdout : `${res.stdout}\n`);
    }
    if (res.stderr) {
      process.stderr.write(res.stderr.endsWith('\n') ? res.stderr : `${res.stderr}\n`);
    }
    console.error(`--- 结束 ${res.failedStep} ---`);
  }

  if (failedCount > 0) {
    console.error(
      `\n校验失败（${failedCount}/${results.length} 项失败），耗时 ${totalSec.toFixed(2)}s`,
    );
    return false;
  }

  const passedCount = results.length - skippedCount;
  const skipSuffix = skippedCount > 0 ? `，${skippedCount} 项跳过` : '';
  console.log(
    `\n校验通过（${passedCount}/${results.length}${skipSuffix}），耗时 ${totalSec.toFixed(2)}s`,
  );
  return true;
}

async function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2));
  } catch (err) {
    console.error(err instanceof Error ? err.message : String(err));
    process.exit(2);
  }

  const plan = buildVerificationPlan(options);
  const totalStart = performance.now();
  const results = await executeVerificationPlan(plan);
  const totalSec = (performance.now() - totalStart) / 1000;
  const ok = reportResults(results, plan, totalSec);
  if (!ok) {
    process.exit(1);
  }
}

const isEntrypoint =
  process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}

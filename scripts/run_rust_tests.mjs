#!/usr/bin/env node
/**
 * 零外部依赖的预算受控并行 Rust 测试运行器。
 *
 * 策略：
 * 1. 自动探测 `cargo-nextest`（除非设置 `MM3A_NO_NEXTEST=1` 或 `--no-nextest`）：
 *    执行 `cargo nextest run --workspace --all-features --test-threads <budget>`，
 *    随后执行 `--doc` 与 `apps/studio/src-tauri/vendor/mm3a-os-audio` 测试。
 * 2. 零依赖回退路径（未安装 `cargo-nextest`）：
 *    通过 `cargo test --no-run --message-format=json` 一次编译全部测试二进制，
 *    按 LPT（重任务优先）调度在严格核数预算 `workers * threadsPerBin <= budget <= hw.ncpu`
 *    内并发执行，避免线程过载导致时序断言抖动，同时在同池内错峰执行 `--doc` 与 `mm3a-os-audio`。
 */

import { spawn, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { availableParallelism } from 'node:os';
import { dirname, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = resolve(SCRIPT_DIR, '..');
const OS_AUDIO_MANIFEST = resolve(
  REPO_ROOT,
  'apps',
  'studio',
  'src-tauri',
  'vendor',
  'mm3a-os-audio',
  'Cargo.toml',
);

/**
 * 已知重型测试目标的 LPT 权重表（按实测 wall-clock 降序排列，重任务必须先入队）。
 * 键名统一将连字符规范化为下划线，以同时匹配 `mm3a-fot` / `mm3a_fot` 等目标名。
 */
export const LPT_TARGET_WEIGHTS = Object.freeze({
  mm3a_studio_lib: 100,
  daemon_cross_process: 90,
  uds_concurrent_integration: 85,
  fot_container_fail_closed: 80,
  __doc_tests__: 78,
  mm3a_fot: 75,
  mm3a_core: 70,
  ble_ff15_ota_machine: 65,
  peq_rollback_and_ota_gates: 60,
  blackbox_cross_feature: 55,
  mm3a_storage: 50,
  cli_contracts: 45,
  mm3a_os_audio: 40,
});

const TEST_SUMMARY_RE =
  /test result:\s+(?:ok|FAILED)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;/g;

/**
 * 规范化目标名以便匹配 LPT 权重表。
 * @param {string} targetName
 */
export function normalizeTargetName(targetName) {
  return String(targetName || '')
    .trim()
    .replaceAll('-', '_');
}

/**
 * 计算受控 CPU 预算方案，严格保证 `workers * threadsPerBin <= budget <= cpuCount`。
 *
 * 规则：
 * - `effectiveBudget = clamp(requestedBudget ?? cpuCount, 1, cpuCount)`
 * - 当 `effectiveBudget <= 1`：`workers = 1, threadsPerBin = 1`
 * - 否则：`workers = min(4, max(2, floor(effectiveBudget / 2)))`，`threadsPerBin = max(1, floor(effectiveBudget / workers))`
 *
 * @param {number | null | undefined} requestedBudget
 * @param {number} [cpuCount]
 */
export function computeBudgetPlan(requestedBudget, cpuCount = availableParallelism()) {
  const safeCpu = Math.max(1, Math.floor(Number(cpuCount) || 1));
  const parsedReq =
    requestedBudget === null || requestedBudget === undefined
      ? safeCpu
      : Math.floor(Number(requestedBudget));
  if (!Number.isFinite(parsedReq) || parsedReq < 1) {
    throw new Error(`非法 CPU 预算值：${requestedBudget}（必须为 >= 1 的整数）`);
  }
  const budget = Math.min(safeCpu, Math.max(1, parsedReq));
  if (budget === 1) {
    return {
      cpuCount: safeCpu,
      budget: 1,
      workers: 1,
      threadsPerBin: 1,
      maxActiveThreads: 1,
    };
  }
  const workers = Math.min(4, Math.max(2, Math.floor(budget / 2)));
  const threadsPerBin = Math.max(1, Math.floor(budget / workers));
  return {
    cpuCount: safeCpu,
    budget,
    workers,
    threadsPerBin,
    maxActiveThreads: workers * threadsPerBin,
  };
}

/**
 * 返回目标对应的 LPT 调度权重（未知目标返回 0）。
 * @param {string} targetName
 */
export function getLptWeight(targetName) {
  const normalized = normalizeTargetName(targetName);
  return LPT_TARGET_WEIGHTS[normalized] ?? 0;
}

/**
 * 按 LPT（Longest Processing Time first）对测试任务降序排序，同权重按目标名与路径确定性排序。
 * @template {{ targetName: string; executable?: string; label?: string }} T
 * @param {T[]} tasks
 * @returns {T[]}
 */
export function sortTasksByLpt(tasks) {
  return [...tasks].sort((a, b) => {
    const weightDiff = getLptWeight(b.targetName) - getLptWeight(a.targetName);
    if (weightDiff !== 0) return weightDiff;
    const nameDiff = a.targetName.localeCompare(b.targetName);
    if (nameDiff !== 0) return nameDiff;
    return (a.executable ?? a.label ?? '').localeCompare(b.executable ?? b.label ?? '');
  });
}

/**
 * 从 `cargo test --no-run --message-format=json` 的 stdout 中解析去重后的测试二进制与编译诊断。
 * @param {string} stdout
 */
export function parseCargoTestArtifacts(stdout) {
  /** @type {Map<string, { executable: string; targetName: string; packageId: string; manifestDir: string; kind: string[] }>} */
  const byExecutable = new Map();
  /** @type {string[]} */
  const renderedMessages = [];

  for (const rawLine of stdout.split('\n')) {
    const line = rawLine.trim();
    if (!line.startsWith('{')) continue;
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      continue;
    }
    if (msg.reason === 'compiler-message' && typeof msg.message?.rendered === 'string') {
      renderedMessages.push(msg.message.rendered);
      continue;
    }
    if (
      msg.reason === 'compiler-artifact' &&
      msg.profile?.test === true &&
      typeof msg.executable === 'string' &&
      msg.executable.length > 0
    ) {
      if (!byExecutable.has(msg.executable)) {
        byExecutable.set(msg.executable, {
          executable: msg.executable,
          targetName: String(msg.target?.name ?? 'unknown'),
          packageId: String(msg.package_id ?? ''),
          manifestDir:
            typeof msg.manifest_path === 'string' ? dirname(msg.manifest_path) : REPO_ROOT,
          kind: Array.isArray(msg.target?.kind) ? msg.target.kind : [],
        });
      }
    }
  }

  return {
    binaries: [...byExecutable.values()],
    renderedMessages,
  };
}

/**
 * 从 libtest / rustdoc 输出中累计 passed / failed / ignored 计数。
 * @param {string} output
 */
export function parseTestSummaryCounts(output) {
  let passed = 0;
  let failed = 0;
  let ignored = 0;
  for (const match of output.matchAll(TEST_SUMMARY_RE)) {
    passed += Number(match[1]);
    failed += Number(match[2]);
    ignored += Number(match[3]);
  }
  return { passed, failed, ignored };
}

/**
 * 解析命令行参数。
 * 支持：`--budget <N>`、`--crate <pkg>`（可多次，别名 `-p <pkg>`）、`--no-nextest`、`--no-doc`、`--no-os-audio`、
 * 以及透传测试过滤参数（支持 `--` 分隔符）。
 *
 * @param {string[]} argv
 * @param {Record<string, string | undefined>} [env]
 */
export function parseCliArgs(argv, env = process.env) {
  /** @type {number | null} */
  let requestedBudget = null;
  if (env.MM3A_RUST_TEST_BUDGET) {
    requestedBudget = Number(env.MM3A_RUST_TEST_BUDGET);
  }
  /** @type {string[]} */
  const crates = [];
  /** @type {string[]} */
  const filterArgs = [];
  let noNextest = env.MM3A_NO_NEXTEST === '1';
  let noDoc = false;
  let noOsAudio = false;
  let inPassThrough = false;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (inPassThrough) {
      filterArgs.push(arg);
      continue;
    }
    if (arg === '--') {
      inPassThrough = true;
      continue;
    }
    if (arg === '--budget') {
      const next = argv[i + 1];
      if (!next) {
        throw new Error('--budget 需要指定正整数参数');
      }
      requestedBudget = Number(next);
      i += 1;
      continue;
    }
    if (arg.startsWith('--budget=')) {
      requestedBudget = Number(arg.slice('--budget='.length));
      continue;
    }
    if (arg === '--crate' || arg === '-p' || arg === '--package') {
      const next = argv[i + 1];
      if (!next) {
        throw new Error(`${arg} 需要指定 crate 名称`);
      }
      crates.push(next);
      i += 1;
      continue;
    }
    if (arg.startsWith('--crate=')) {
      crates.push(arg.slice('--crate='.length));
      continue;
    }
    if (arg === '--no-nextest') {
      noNextest = true;
      continue;
    }
    if (arg === '--no-doc') {
      noDoc = true;
      continue;
    }
    if (arg === '--no-os-audio') {
      noOsAudio = true;
      continue;
    }
    filterArgs.push(arg);
  }

  return {
    requestedBudget,
    crates,
    filterArgs,
    noNextest,
    noDoc,
    noOsAudio,
  };
}

function hasCargoNextest() {
  const probe = spawnSync('cargo', ['nextest', '--version'], {
    cwd: REPO_ROOT,
    stdio: 'ignore',
  });
  return !probe.error && probe.status === 0;
}

/**
 * 异步执行子进程并收集完整 stdout/stderr。
 * @param {string} cmd
 * @param {string[]} args
 * @param {{ cwd?: string; env?: NodeJS.ProcessEnv; label: string; targetName: string }} options
 */
function runProcessAsync(cmd, args, options) {
  return new Promise((resolvePromise) => {
    const t0 = performance.now();
    const child = spawn(cmd, args, {
      cwd: options.cwd ?? REPO_ROOT,
      env: options.env ?? process.env,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    const stdoutChunks = [];
    const stderrChunks = [];
    child.stdout.on('data', (chunk) => stdoutChunks.push(chunk));
    child.stderr.on('data', (chunk) => stderrChunks.push(chunk));
    child.on('error', (err) => {
      resolvePromise({
        label: options.label,
        targetName: options.targetName,
        exitCode: 1,
        stdout: Buffer.concat(stdoutChunks).toString('utf8'),
        stderr: `${Buffer.concat(stderrChunks).toString('utf8')}\nspawn error: ${err.message}`,
        durationMs: performance.now() - t0,
      });
    });
    child.on('close', (code, signal) => {
      const stderr = Buffer.concat(stderrChunks).toString('utf8');
      resolvePromise({
        label: options.label,
        targetName: options.targetName,
        exitCode: code ?? (signal ? 128 : 1),
        stdout: Buffer.concat(stdoutChunks).toString('utf8'),
        stderr: signal ? `${stderr}\nterminated by signal: ${signal}` : stderr,
        durationMs: performance.now() - t0,
      });
    });
  });
}

/**
 * 以固定并发上限 `maxWorkers` 执行任务队列（保持全部任务执行完毕，返回全量结果用于统一汇报）。
 * @template T, R
 * @param {T[]} items
 * @param {number} maxWorkers
 * @param {(item: T) => Promise<R>} workerFn
 * @returns {Promise<R[]>}
 */
async function runBoundedPool(items, maxWorkers, workerFn) {
  const results = new Array(items.length);
  let nextIndex = 0;

  async function worker() {
    while (true) {
      const current = nextIndex;
      nextIndex += 1;
      if (current >= items.length) return;
      results[current] = await workerFn(items[current]);
    }
  }

  const concurrency = Math.max(1, Math.min(maxWorkers, items.length));
  await Promise.all(Array.from({ length: concurrency }, () => worker()));
  return results;
}

/**
 * 为 libtest / rustdoc 构造最终测试参数（若用户未显式传 `--test-threads` 则自动追加预算值）。
 * @param {string[]} filterArgs
 * @param {number} threadsPerBin
 */
export function buildLibtestArgs(filterArgs, threadsPerBin) {
  const hasExplicitThreads = filterArgs.some(
    (arg) => arg === '--test-threads' || arg.startsWith('--test-threads='),
  );
  if (hasExplicitThreads) {
    return [...filterArgs];
  }
  return ['--test-threads', String(threadsPerBin), ...filterArgs];
}

function buildScopeArgs(crates) {
  if (crates.length === 0) {
    return ['--workspace'];
  }
  return crates.flatMap((pkg) => ['-p', pkg]);
}

function shouldRunOsAudio(opts) {
  if (opts.noOsAudio || !existsSync(OS_AUDIO_MANIFEST)) {
    return false;
  }
  // 指定 `--crate` 时仅在显式包含 `mm3a-os-audio` 时运行；无 `--crate` 且无过滤词时默认全量运行
  if (opts.crates.length > 0) {
    return opts.crates.includes('mm3a-os-audio');
  }
  return opts.filterArgs.length === 0;
}

function createDocTestTask(scopeArgs, filterArgs, threadsPerBin) {
  return {
    label: 'cargo test --doc',
    targetName: '__doc_tests__',
    cmd: 'cargo',
    args: [
      'test',
      ...scopeArgs,
      '--all-features',
      '--doc',
      '--',
      ...buildLibtestArgs(filterArgs, threadsPerBin),
    ],
    cwd: REPO_ROOT,
  };
}

function createOsAudioTestTask(threadsPerBin) {
  return {
    label: 'cargo test mm3a-os-audio',
    targetName: 'mm3a_os_audio',
    cmd: 'cargo',
    args: [
      'test',
      '--manifest-path',
      OS_AUDIO_MANIFEST,
      '--',
      ...buildLibtestArgs([], threadsPerBin),
    ],
    cwd: REPO_ROOT,
  };
}

function reportFailures(failures) {
  for (const fail of failures) {
    console.error(
      `\n[FAIL] ${fail.label} (exit=${fail.exitCode}, ${(fail.durationMs / 1000).toFixed(2)}s)`,
    );
    if (fail.stdout.trim()) console.error(fail.stdout.trim());
    if (fail.stderr.trim()) console.error(fail.stderr.trim());
  }
}

async function runWithNextest(opts, plan) {
  const t0 = performance.now();
  const workspaceCrates = opts.crates.filter((pkg) => pkg !== 'mm3a-os-audio');
  const runWorkspace = opts.crates.length === 0 || workspaceCrates.length > 0;
  const runAudio = shouldRunOsAudio(opts);

  const tasks = [];
  if (runWorkspace) {
    const scopeArgs = buildScopeArgs(workspaceCrates);
    const nextestArgs = [
      'nextest',
      'run',
      ...scopeArgs,
      '--all-features',
      '--test-threads',
      String(plan.budget),
      ...(opts.filterArgs.length > 0 ? ['--', ...opts.filterArgs] : []),
    ];
    const nextestRes = spawnSync('cargo', nextestArgs, { cwd: REPO_ROOT, stdio: 'inherit' });
    if (nextestRes.error || nextestRes.status !== 0) return nextestRes.status || 1;
    if (!opts.noDoc) tasks.push(createDocTestTask(scopeArgs, opts.filterArgs, plan.threadsPerBin));
  }
  if (runAudio) tasks.push(createOsAudioTestTask(plan.threadsPerBin));

  if (tasks.length > 0) {
    const results = await runBoundedPool(tasks, plan.workers, (task) =>
      runProcessAsync(task.cmd, task.args, task),
    );
    const failures = results.filter((r) => r.exitCode !== 0);
    if (failures.length > 0) {
      reportFailures(failures);
      return 1;
    }
  }

  const elapsedSec = ((performance.now() - t0) / 1000).toFixed(2);
  console.log(
    `OK [run_rust_tests/nextest]: budget=${plan.budget}/${plan.cpuCount} threads, elapsed=${elapsedSec}s`,
  );
  return 0;
}

async function runWithParallelBinaries(opts, plan) {
  const t0 = performance.now();
  const workspaceCrates = opts.crates.filter((pkg) => pkg !== 'mm3a-os-audio');
  const runWorkspace = opts.crates.length === 0 || workspaceCrates.length > 0;
  const runAudio = shouldRunOsAudio(opts);

  /** @type {Array<{ label: string; targetName: string; executable?: string; cmd: string; args: string[]; cwd: string }>} */
  const scheduledTasks = [];
  let compileSec = 0;
  let binaryCount = 0;

  if (runWorkspace) {
    const scopeArgs = buildScopeArgs(workspaceCrates);
    const compileStart = performance.now();
    const compileRes = spawnSync(
      'cargo',
      ['test', ...scopeArgs, '--all-features', '--no-run', '--message-format=json'],
      {
        cwd: REPO_ROOT,
        encoding: 'utf8',
        maxBuffer: 64 * 1024 * 1024,
        stdio: ['ignore', 'pipe', 'pipe'],
      },
    );
    compileSec = (performance.now() - compileStart) / 1000;

    if (compileRes.error) {
      console.error(`启动 cargo test --no-run 失败: ${compileRes.error.message}`);
      return 1;
    }

    const { binaries, renderedMessages } = parseCargoTestArtifacts(compileRes.stdout || '');
    if (compileRes.status !== 0) {
      for (const msg of renderedMessages) process.stderr.write(msg);
      if (compileRes.stderr) process.stderr.write(compileRes.stderr);
      return compileRes.status || 1;
    }

    binaryCount = binaries.length;
    const libtestArgs = buildLibtestArgs(opts.filterArgs, plan.threadsPerBin);
    for (const bin of binaries) {
      scheduledTasks.push({
        label: `${bin.targetName} (${bin.kind.join(',') || 'test'})`,
        targetName: bin.targetName,
        executable: bin.executable,
        cmd: bin.executable,
        args: libtestArgs,
        cwd: bin.manifestDir,
      });
    }
    if (!opts.noDoc) {
      scheduledTasks.push(createDocTestTask(scopeArgs, opts.filterArgs, plan.threadsPerBin));
    }
  }
  if (runAudio) scheduledTasks.push(createOsAudioTestTask(plan.threadsPerBin));

  const orderedTasks = sortTasksByLpt(scheduledTasks);
  const results = await runBoundedPool(orderedTasks, plan.workers, (task) =>
    runProcessAsync(task.cmd, task.args, task),
  );

  let totalPassed = 0;
  let totalFailed = 0;
  let totalIgnored = 0;
  const failures = [];
  for (const res of results) {
    const counts = parseTestSummaryCounts(`${res.stdout}\n${res.stderr}`);
    totalPassed += counts.passed;
    totalFailed += counts.failed;
    totalIgnored += counts.ignored;
    if (res.exitCode !== 0) failures.push(res);
  }

  const totalSec = ((performance.now() - t0) / 1000).toFixed(2);
  if (failures.length > 0) {
    reportFailures(failures);
    console.error(
      `\nFAIL [run_rust_tests/parallel-bins]: ${failures.length}/${results.length} tasks failed ` +
        `(${totalPassed} passed, ${totalFailed} failed, ${totalIgnored} ignored) in ${totalSec}s`,
    );
    return 1;
  }

  const slowest = [...results]
    .sort((a, b) => b.durationMs - a.durationMs)
    .slice(0, 3)
    .map((r) => `${r.targetName}=${(r.durationMs / 1000).toFixed(2)}s`)
    .join(', ');
  console.log(
    `OK [run_rust_tests/parallel-bins]: ${binaryCount} bins` +
      `${opts.noDoc ? '' : ' + doc'}${runAudio ? ' + mm3a-os-audio' : ''} ` +
      `(${totalPassed} passed, ${totalFailed} failed, ${totalIgnored} ignored) ` +
      `| budget=${plan.workers}x${plan.threadsPerBin}=${plan.maxActiveThreads}<=${plan.budget}/${plan.cpuCount} ` +
      `| compile=${compileSec.toFixed(2)}s total=${totalSec}s | top=[${slowest}]`,
  );
  return 0;
}

async function main() {
  let opts;
  try {
    opts = parseCliArgs(process.argv.slice(2), process.env);
  } catch (err) {
    console.error(err instanceof Error ? err.message : String(err));
    process.exit(2);
  }

  let plan;
  try {
    plan = computeBudgetPlan(opts.requestedBudget);
  } catch (err) {
    console.error(err instanceof Error ? err.message : String(err));
    process.exit(2);
  }

  const useNextest = !opts.noNextest && hasCargoNextest();
  const exitCode = useNextest
    ? await runWithNextest(opts, plan)
    : await runWithParallelBinaries(opts, plan);
  process.exit(exitCode);
}

const isEntrypoint =
  process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}

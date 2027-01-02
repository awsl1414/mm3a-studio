import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, realpathSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';

export const AGENTS_MD_MAX_BYTES = 6500;

export const PYTHON_DEPRECATION_ERROR_FLAGS = [
  '-W',
  'error::DeprecationWarning',
  '-W',
  'error::PendingDeprecationWarning',
];

export const REQUIRED_IOS_TARGETS = ['aarch64-apple-ios-sim', 'aarch64-apple-ios'];

export const BUILD_FORBIDDEN_WARNING_PATTERNS = [
  {
    name: 'vite-plugin-svelte 编译器警告',
    pattern: /\[vite-plugin-svelte\]/i,
  },
  {
    name: 'Vite 分包体积超限警告',
    pattern: /\(!\)\s*Some chunks are larger/i,
  },
];

const LOCAL_NODE_BIN_ENTRYPOINTS = new Map([
  ['biome', ['node_modules', '@biomejs', 'biome', 'bin', 'biome']],
  ['openspec', ['node_modules', '@fission-ai', 'openspec', 'bin', 'openspec.js']],
  ['rulesync', ['node_modules', 'rulesync', 'dist', 'cli', 'index.js']],
]);

export function resolveLocalBin(name, cwd = process.cwd()) {
  const jsParts = LOCAL_NODE_BIN_ENTRYPOINTS.get(name);
  if (jsParts) {
    const jsEntry = resolve(cwd, ...jsParts);
    if (existsSync(jsEntry)) {
      return { cmd: process.execPath, prefixArgs: [jsEntry] };
    }
  }
  const binName = process.platform === 'win32' ? `${name}.cmd` : name;
  const candidate = resolve(cwd, 'node_modules', '.bin', binName);
  if (existsSync(candidate)) {
    return { cmd: candidate, prefixArgs: [] };
  }
  return { cmd: 'pnpm', prefixArgs: ['exec', name] };
}

function quoteWinCmdArg(arg) {
  const s = String(arg);
  if (/^[A-Za-z0-9_./:=+-]+$/.test(s)) return s;
  return `"${s.replace(/"/g, '""')}"`;
}

function tryRealpath(targetPath) {
  try {
    return typeof realpathSync.native === 'function'
      ? realpathSync.native(targetPath)
      : realpathSync(targetPath);
  } catch {
    return resolve(targetPath);
  }
}

export function resolveMainWorktreeRoot(cwd = process.cwd()) {
  const probe = spawnSync('git', ['rev-parse', '--git-common-dir'], {
    cwd,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  });
  if (probe.status !== 0) return null;

  const rawCommonDir = probe.stdout.trim();
  if (!rawCommonDir) return null;

  const commonDirAbs = tryRealpath(resolve(cwd, rawCommonDir));
  const commonParts = commonDirAbs.split(/[\\/]/);
  if (commonParts[commonParts.length - 1] !== '.git') return null;

  const mainRoot = dirname(commonDirAbs);
  if (tryRealpath(mainRoot) === tryRealpath(cwd)) return null;
  return mainRoot;
}

function venvPythonCandidates(root) {
  if (process.platform === 'win32') {
    return [
      resolve(root, '.venv', 'Scripts', 'python.exe'),
      resolve(root, '.venv', 'bin', 'python3'),
      resolve(root, '.venv', 'bin', 'python'),
    ];
  }
  return [
    resolve(root, '.venv', 'bin', 'python3'),
    resolve(root, '.venv', 'bin', 'python'),
    resolve(root, '.venv', 'Scripts', 'python.exe'),
  ];
}

export function resolvePythonBin(cwd = process.cwd()) {
  const venvCandidates = [...venvPythonCandidates(cwd)];
  const mainRoot = resolveMainWorktreeRoot(cwd);
  if (mainRoot) {
    venvCandidates.push(...venvPythonCandidates(mainRoot));
  }
  for (const bin of [...venvCandidates, 'python3', 'python']) {
    if (bin.includes('/') || bin.includes('\\')) {
      if (!existsSync(bin)) continue;
    }
    const probe = spawnSync(bin, ['--version'], { stdio: 'ignore' });
    if (probe.status === 0) return bin;
  }
  return 'python3';
}

export function findFirmwarePythonFiles(cwd = process.cwd()) {
  const rootDir = resolve(cwd, 'firmware', 'tools');
  if (!existsSync(rootDir)) return [];
  const results = [];
  const stack = [rootDir];
  while (stack.length > 0) {
    const current = stack.pop();
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      if (entry.isDirectory()) {
        if (entry.name === '__pycache__') continue;
        stack.push(join(current, entry.name));
      } else if (entry.isFile() && entry.name.endsWith('.py')) {
        results.push(relative(cwd, join(current, entry.name)));
      }
    }
  }
  return results.sort();
}

function collectJsonFiles(rootDir) {
  if (!existsSync(rootDir)) return [];
  const results = [];
  const stack = [rootDir];
  while (stack.length > 0) {
    const current = stack.pop();
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      const fullPath = join(current, entry.name);
      if (entry.isDirectory()) {
        stack.push(fullPath);
      } else if (entry.isFile() && entry.name.endsWith('.json')) {
        results.push(fullPath);
      }
    }
  }
  return results.sort();
}

export function readPackageScripts(pkgPath) {
  if (!existsSync(pkgPath)) return null;
  try {
    const pkg = JSON.parse(readFileSync(pkgPath, 'utf8'));
    return pkg.scripts && typeof pkg.scripts === 'object' ? pkg.scripts : {};
  } catch {
    return null;
  }
}

export function listScriptsTestFiles(cwd = process.cwd()) {
  const testsDir = resolve(cwd, 'scripts', '__tests__');
  if (!existsSync(testsDir)) return [];
  return readdirSync(testsDir)
    .filter((entry) => entry.endsWith('.test.mjs'))
    .sort()
    .map((entry) => join('scripts', '__tests__', entry));
}

export function detectOfficialFirmwarePath(cwd = process.cwd(), env = process.env) {
  const envDir = env.MM3A_OFFICIAL_FW_DIR;
  const candidates = [];
  if (envDir) {
    candidates.push(join(envDir, 'MM3A-1.2.5.fot'));
  }
  candidates.push(resolve(cwd, 'firmware', 'assets', 'official', 'MM3A-1.2.5.fot'));
  const mainRoot = resolveMainWorktreeRoot(cwd);
  if (mainRoot) {
    candidates.push(resolve(mainRoot, 'firmware', 'assets', 'official', 'MM3A-1.2.5.fot'));
  }
  for (const path of candidates) {
    if (existsSync(path)) return path;
  }
  return null;
}

export function hasPythonUnicornAndCapstone(pyBin) {
  const probe = spawnSync(pyBin, ['-c', 'import unicorn, capstone'], { stdio: 'ignore' });
  return probe.status === 0;
}

export function detectInstalledIosTargets(platform = process.platform) {
  if (platform !== 'darwin') {
    return {
      supportedPlatform: false,
      installedTargets: [],
      missingTargets: [...REQUIRED_IOS_TARGETS],
      ready: false,
      reason: `非 macOS 平台（${platform}）`,
    };
  }
  const probe = spawnSync('rustup', ['target', 'list', '--installed'], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  });
  if (probe.status !== 0) {
    return {
      supportedPlatform: true,
      installedTargets: [],
      missingTargets: [...REQUIRED_IOS_TARGETS],
      ready: false,
      reason: '未能通过 rustup 探测已安装目标',
    };
  }
  const installed = new Set(
    probe.stdout
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean),
  );
  const missingTargets = REQUIRED_IOS_TARGETS.filter((t) => !installed.has(t));
  return {
    supportedPlatform: true,
    installedTargets: REQUIRED_IOS_TARGETS.filter((t) => installed.has(t)),
    missingTargets,
    ready: missingTargets.length === 0,
    reason:
      missingTargets.length > 0 ? `缺少已安装 iOS 目标：${missingTargets.join(', ')}` : undefined,
  };
}

export function validateAgentsMdBudget(cwd = process.cwd()) {
  const start = performance.now();
  const agentsPath = resolve(cwd, 'AGENTS.md');
  const claudePath = resolve(cwd, 'CLAUDE.md');
  const errors = [];

  if (existsSync(claudePath)) {
    errors.push(
      '检测到多余的根级 CLAUDE.md：Claude Code 直接共享根 AGENTS.md，禁止生成冗余 CLAUDE.md（请删除并核对 .rulesync/ 配置）。',
    );
  }

  let byteNote = null;
  if (existsSync(agentsPath)) {
    const content = readFileSync(agentsPath, 'utf8');
    const byteLen = Buffer.byteLength(content, 'utf8');
    if (byteLen > AGENTS_MD_MAX_BYTES) {
      errors.push(
        `AGENTS.md 字节数超限：当前 ${byteLen} B > Layer-1 预算上限 ${AGENTS_MD_MAX_BYTES} B（请精简 .rulesync/rules/overview.md 并运行 make sync）。`,
      );
    } else {
      byteNote = `AGENTS.md = ${byteLen} B / ${AGENTS_MD_MAX_BYTES} B，且无冗余 CLAUDE.md`;
    }
  }

  if (errors.length > 0) {
    return {
      label: 'AGENTS.md Layer-1 字节预算与零冗余 CLAUDE.md 校验',
      failedStep: 'agents-md-byte-budget',
      ok: false,
      code: 1,
      stdout: '',
      stderr: errors.join('\n'),
      durationSec: (performance.now() - start) / 1000,
    };
  }

  return {
    label: 'AGENTS.md Layer-1 字节预算与零冗余 CLAUDE.md 校验',
    ok: true,
    notes: byteNote ? [byteNote] : ['AGENTS.md 暂未生成，已确认无冗余 CLAUDE.md'],
    durationSec: (performance.now() - start) / 1000,
  };
}

export function validateApiSchemas(cwd = process.cwd()) {
  const start = performance.now();
  const apiDir = resolve(cwd, 'api');
  const files = collectJsonFiles(apiDir);
  if (files.length === 0) {
    return {
      label: 'API Schema 契约校验（api/**/*.json）',
      ok: true,
      skipped: true,
      skipMessage: '暂未找到 api/**/*.json',
      durationSec: (performance.now() - start) / 1000,
    };
  }

  const errors = [];
  for (const file of files) {
    const rel = relative(cwd, file);
    let doc;
    try {
      doc = JSON.parse(readFileSync(file, 'utf8'));
    } catch (err) {
      errors.push(`${rel}: JSON 解析失败 (${err instanceof Error ? err.message : String(err)})`);
      continue;
    }
    if (!doc || typeof doc !== 'object' || Array.isArray(doc)) {
      errors.push(`${rel}: 顶层必须是 JSON 对象`);
      continue;
    }
    if (typeof doc.openapi === 'string') {
      if (!doc.openapi.startsWith('3.1')) {
        errors.push(`${rel}: OpenAPI 版本必须为 3.1.x（实际 ${doc.openapi}）`);
      }
      if (!doc.info || typeof doc.info !== 'object') {
        errors.push(`${rel}: 缺少 info 对象`);
      }
      if (!doc.paths || typeof doc.paths !== 'object') {
        errors.push(`${rel}: 缺少 paths 对象`);
      }
    } else if (typeof doc.$schema === 'string') {
      if (typeof doc.$id !== 'string' || doc.$id.length === 0) {
        errors.push(`${rel}: JSON Schema 缺少非空 $id`);
      }
      if (typeof doc.title !== 'string' || doc.title.length === 0) {
        errors.push(`${rel}: JSON Schema 缺少非空 title`);
      }
    } else {
      errors.push(`${rel}: 既非 OpenAPI 3.1 文档也非带 $schema 的 JSON Schema`);
    }
  }

  if (errors.length > 0) {
    return {
      label: `API Schema 契约校验（${files.length} 个文件）`,
      failedStep: 'API Schema 基本不变量校验',
      ok: false,
      code: 1,
      stdout: '',
      stderr: errors.join('\n'),
      durationSec: (performance.now() - start) / 1000,
    };
  }

  return {
    label: `API Schema 契约校验（${files.length} 个文件）`,
    ok: true,
    durationSec: (performance.now() - start) / 1000,
  };
}

export function runCommand(cmd, args, options = {}) {
  return new Promise((resolvePromise) => {
    const stdoutChunks = [];
    const stderrChunks = [];

    let child;
    try {
      const needsWinCmdWrapper =
        process.platform === 'win32' &&
        (cmd === 'pnpm' || cmd.endsWith('.cmd') || cmd.endsWith('.bat'));
      const spawnCmd = needsWinCmdWrapper ? process.env.ComSpec || 'cmd.exe' : cmd;
      const spawnArgs = needsWinCmdWrapper
        ? ['/d', '/s', '/c', `"${[quoteWinCmdArg(cmd), ...args.map(quoteWinCmdArg)].join(' ')}"`]
        : args;
      child = spawn(spawnCmd, spawnArgs, {
        cwd: options.cwd ?? process.cwd(),
        env: {
          ...process.env,
          PYTHONUTF8: '1',
          PYTHONIOENCODING: 'utf-8',
          ...(options.env ?? {}),
        },
        windowsVerbatimArguments: needsWinCmdWrapper,
        stdio: ['ignore', 'pipe', 'pipe'],
      });
    } catch (err) {
      resolvePromise({
        ok: false,
        code: 1,
        stdout: '',
        stderr: err instanceof Error ? err.message : String(err),
      });
      return;
    }

    child.stdout.on('data', (chunk) => stdoutChunks.push(chunk));
    child.stderr.on('data', (chunk) => stderrChunks.push(chunk));

    child.on('error', (err) => {
      resolvePromise({
        ok: false,
        code: 1,
        stdout: Buffer.concat(stdoutChunks).toString('utf8'),
        stderr: `${Buffer.concat(stderrChunks).toString('utf8')}\n${err.message}`.trim(),
      });
    });

    child.on('close', (code, signal) => {
      resolvePromise({
        ok: code === 0,
        code: code ?? (signal ? 1 : 0),
        signal,
        stdout: Buffer.concat(stdoutChunks).toString('utf8'),
        stderr: Buffer.concat(stderrChunks).toString('utf8'),
      });
    });
  });
}

export async function runStepSequence(steps) {
  for (const step of steps) {
    if (typeof step.customFn === 'function') {
      const customResult = await step.customFn();
      if (!customResult.ok) {
        return {
          ok: false,
          failedStep: customResult.failedStep ?? step.label,
          code: customResult.code ?? 1,
          stdout: customResult.stdout ?? '',
          stderr: customResult.stderr ?? '',
        };
      }
      continue;
    }
    const result = await runCommand(step.cmd, step.args, {
      env: step.env,
      cwd: step.cwd,
    });
    if (!result.ok) {
      return {
        ok: false,
        failedStep: step.label,
        code: result.code,
        stdout: result.stdout,
        stderr: result.stderr,
      };
    }
    if (typeof step.validateOutput === 'function') {
      const outputError = step.validateOutput(result);
      if (outputError) {
        return {
          ok: false,
          failedStep: step.label,
          code: 1,
          stdout: result.stdout,
          stderr: [result.stderr, outputError].filter(Boolean).join('\n'),
        };
      }
    }
  }
  return { ok: true };
}

export async function runTaskGroup(group) {
  const start = performance.now();
  if (typeof group.customFn === 'function') {
    const res = await group.customFn();
    return { id: group.id, ...res };
  }
  if (group.skipMessage) {
    return {
      id: group.id,
      label: group.label,
      ok: true,
      skipped: true,
      skipMessage: group.skipMessage,
      durationSec: (performance.now() - start) / 1000,
    };
  }

  if (Array.isArray(group.parallelLanes)) {
    const laneResults = await Promise.all(group.parallelLanes.map((lane) => runStepSequence(lane)));
    const failed = laneResults.filter((res) => !res.ok);
    if (failed.length > 0) {
      if (failed.length === 1) {
        return {
          id: group.id,
          label: group.label,
          ...failed[0],
          durationSec: (performance.now() - start) / 1000,
        };
      }
      const stderrParts = failed.map((res) => {
        const blocks = [`[失败：${res.failedStep}，退出码 ${res.code}]`];
        if (res.stdout) blocks.push(res.stdout.trimEnd());
        if (res.stderr) blocks.push(res.stderr.trimEnd());
        return blocks.join('\n');
      });
      return {
        id: group.id,
        label: group.label,
        failedStep: failed.map((res) => res.failedStep).join('；'),
        ok: false,
        code: failed[0].code,
        stdout: '',
        stderr: stderrParts.join('\n\n'),
        durationSec: (performance.now() - start) / 1000,
      };
    }
    return {
      id: group.id,
      label: group.label,
      ok: true,
      notes: group.notes ?? [],
      durationSec: (performance.now() - start) / 1000,
    };
  }

  const seqResult = await runStepSequence(group.steps ?? []);
  if (!seqResult.ok) {
    return {
      id: group.id,
      label: group.label,
      ...seqResult,
      durationSec: (performance.now() - start) / 1000,
    };
  }

  return {
    id: group.id,
    label: group.label,
    ok: true,
    notes: group.notes ?? [],
    durationSec: (performance.now() - start) / 1000,
  };
}

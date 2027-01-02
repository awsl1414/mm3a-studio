#!/usr/bin/env node
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, realpathSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';

const VALID_ONLY_VALUES = ['all', 'agents', 'spec', 'api', 'rust', 'web', 'firmware'];
const NO_DEFAULT_FEATURE_CRATES = [
  'mm3a-protocol',
  'mm3a-fot',
  'mm3a-transport',
  'mm3a-community',
  'mm3a-ai',
  'mm3a-storage',
  'mm3a-core',
  'mm3a-daemon',
];
export const AGENTS_MD_MAX_BYTES = 6500;
const PYTHON_DEPRECATION_ERROR_FLAGS = [
  '-W',
  'error::DeprecationWarning',
  '-W',
  'error::PendingDeprecationWarning',
];
const BUILD_FORBIDDEN_WARNING_PATTERNS = [
  {
    name: 'vite-plugin-svelte 编译器警告',
    pattern: /\[vite-plugin-svelte\]/i,
  },
  {
    name: 'Vite 分包体积超限警告',
    pattern: /\(!\)\s*Some chunks are larger/i,
  },
];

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

function parseArgs(argv) {
  let rawOnly = 'all';

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--only') {
      const value = argv[i + 1];
      if (!value) {
        console.error(`--only 缺少参数值（可选：${VALID_ONLY_VALUES.join(', ')}）`);
        process.exit(2);
      }
      rawOnly = value;
      i += 1;
    } else if (arg.startsWith('--only=')) {
      rawOnly = arg.slice('--only='.length);
    } else {
      console.error(`未知参数：${arg}`);
      process.exit(2);
    }
  }

  let onlyGroups;
  try {
    onlyGroups = parseOnlyGroups(rawOnly);
  } catch (err) {
    console.error(err instanceof Error ? err.message : String(err));
    process.exit(2);
  }

  return { onlyGroups };
}

const LOCAL_NODE_BIN_ENTRYPOINTS = new Map([
  ['biome', ['node_modules', '@biomejs', 'biome', 'bin', 'biome']],
  ['openspec', ['node_modules', '@fission-ai', 'openspec', 'bin', 'openspec.js']],
  ['rulesync', ['node_modules', 'rulesync', 'dist', 'cli', 'index.js']],
]);

function resolveLocalBin(name) {
  const jsParts = LOCAL_NODE_BIN_ENTRYPOINTS.get(name);
  if (jsParts) {
    const jsEntry = resolve(process.cwd(), ...jsParts);
    if (existsSync(jsEntry)) {
      return { cmd: process.execPath, prefixArgs: [jsEntry] };
    }
  }
  const binName = process.platform === 'win32' ? `${name}.cmd` : name;
  const candidate = resolve(process.cwd(), 'node_modules', '.bin', binName);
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

function readStudioPackageScripts(cwd) {
  const pkgPath = resolve(cwd, 'apps', 'studio', 'package.json');
  if (!existsSync(pkgPath)) return null;
  try {
    const pkg = JSON.parse(readFileSync(pkgPath, 'utf8'));
    return pkg.scripts && typeof pkg.scripts === 'object' ? pkg.scripts : {};
  } catch {
    return null;
  }
}

export function detectOfficialFirmwarePath(cwd = process.cwd()) {
  const envDir = process.env.MM3A_OFFICIAL_FW_DIR;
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

function hasPythonUnicornAndCapstone(pyBin) {
  const probe = spawnSync(pyBin, ['-c', 'import unicorn, capstone'], { stdio: 'ignore' });
  return probe.status === 0;
}

export function validateAgentsMdBudget(cwd) {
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

function validateApiSchemas(cwd) {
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

function runCommand(cmd, args) {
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
        env: {
          ...process.env,
          PYTHONUTF8: '1',
          PYTHONIOENCODING: 'utf-8',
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

async function runStepSequence(steps) {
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
    const result = await runCommand(step.cmd, step.args);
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

async function runGroup(group) {
  const start = performance.now();
  if (group.customFn) {
    return group.customFn();
  }
  if (group.skipMessage) {
    return {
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
      label: group.label,
      ok: true,
      notes: group.notes ?? [],
      durationSec: (performance.now() - start) / 1000,
    };
  }

  const seqResult = await runStepSequence(group.steps);
  if (!seqResult.ok) {
    return {
      label: group.label,
      ...seqResult,
      durationSec: (performance.now() - start) / 1000,
    };
  }

  return {
    label: group.label,
    ok: true,
    notes: group.notes ?? [],
    durationSec: (performance.now() - start) / 1000,
  };
}

export function buildGroups({ onlyGroups }) {
  const cwd = process.cwd();
  const rulesync = resolveLocalBin('rulesync');
  const openspec = resolveLocalBin('openspec');
  const pyBin = resolvePythonBin(cwd);
  const includeAll = onlyGroups.includes('all');
  const includeAgents = includeAll || onlyGroups.includes('agents');
  const includeRust = includeAll || onlyGroups.includes('rust');

  const agentGroups = [
    {
      label: 'rulesync doctor 与 generate --check',
      steps: [
        { label: 'rulesync doctor', cmd: rulesync.cmd, args: [...rulesync.prefixArgs, 'doctor'] },
        {
          label: 'rulesync generate --check',
          cmd: rulesync.cmd,
          args: [...rulesync.prefixArgs, 'generate', '--check'],
        },
      ],
    },
    {
      label: 'AGENTS.md Layer-1 字节预算与零冗余 CLAUDE.md 校验',
      customFn: () => validateAgentsMdBudget(cwd),
    },
  ];

  const specGroups = [
    {
      label: 'openspec doctor',
      steps: [
        { label: 'openspec doctor', cmd: openspec.cmd, args: [...openspec.prefixArgs, 'doctor'] },
      ],
    },
    {
      label: 'openspec validate --all --strict',
      steps: [
        {
          label: 'openspec validate --all --strict',
          cmd: openspec.cmd,
          args: [...openspec.prefixArgs, 'validate', '--all', '--strict'],
        },
      ],
    },
    {
      label: 'openspec validate --archived',
      steps: [
        {
          label: 'openspec validate --archived',
          cmd: openspec.cmd,
          args: [...openspec.prefixArgs, 'validate', '--archived'],
        },
      ],
    },
  ];

  const apiGroups = [
    {
      label: 'API Schema 契约校验（api/**/*.json）',
      customFn: () => validateApiSchemas(cwd),
    },
  ];
  const hasDtoSchemaGen = existsSync(resolve(cwd, 'scripts', 'generate_studio_types.mjs'));

  const hasCargoToml = existsSync(resolve(cwd, 'Cargo.toml'));
  const osAudioManifest = resolve(
    cwd,
    'apps',
    'studio',
    'src-tauri',
    'vendor',
    'mm3a-os-audio',
    'Cargo.toml',
  );
  const rustSteps = hasCargoToml
    ? [
        {
          label: 'node scripts/verify_rust_architecture.mjs',
          cmd: 'node',
          args: ['scripts/verify_rust_architecture.mjs'],
        },
        // 零豁免防假绿灯硬门禁（待同波次并行修复合入 dev 后全面零违规通过）
        {
          label: 'node scripts/verify_anti_false_green.mjs',
          cmd: 'node',
          args: ['scripts/verify_anti_false_green.mjs'],
        },
        { label: 'cargo fmt --check', cmd: 'cargo', args: ['fmt', '--check'] },
        {
          label: 'cargo clippy --workspace --all-targets -- -D warnings',
          cmd: 'cargo',
          args: ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings'],
        },
        {
          label: 'cargo clippy --workspace --all-targets --all-features -- -D warnings',
          cmd: 'cargo',
          args: [
            'clippy',
            '--workspace',
            '--all-targets',
            '--all-features',
            '--',
            '-D',
            'warnings',
          ],
        },
        ...NO_DEFAULT_FEATURE_CRATES.map((crate) => ({
          label: `cargo check -p ${crate} --no-default-features`,
          cmd: 'cargo',
          args: ['check', '-p', crate, '--no-default-features'],
        })),
        {
          label: 'cargo test --workspace --all-features',
          cmd: 'cargo',
          args: ['test', '--workspace', '--all-features'],
        },
        ...(existsSync(osAudioManifest)
          ? [
              {
                label:
                  'cargo test --manifest-path apps/studio/src-tauri/vendor/mm3a-os-audio/Cargo.toml',
                cmd: 'cargo',
                args: [
                  'test',
                  '--manifest-path',
                  'apps/studio/src-tauri/vendor/mm3a-os-audio/Cargo.toml',
                ],
              },
            ]
          : []),
      ]
    : [];

  const rustGroups = [
    hasCargoToml
      ? {
          label: 'Rust fmt、clippy（含 --all-features）、no-default-features 与 test',
          steps: rustSteps,
        }
      : {
          label: 'Rust fmt、clippy 与 test',
          skipMessage: '暂未找到 Cargo.toml',
          steps: [],
        },
  ];

  const rustGuardsCoveredByRust = includeRust && hasCargoToml;
  const studioScripts = readStudioPackageScripts(cwd);
  const webLanes = [];
  const webNotes = [];
  if (studioScripts) {
    // 各独立子任务并发执行；仅 verify_dist_purity.mjs 严格串行挂在 vite build 之后。
    // 当同次运行已包含 authoritative 的 agents / rust 组时跳过重复静态门禁，单独 --only web 仍保持自包含。
    webLanes.push(
      [
        {
          label: 'pnpm exec biome check --error-on-warnings .',
          cmd: 'pnpm',
          args: ['exec', 'biome', 'check', '--error-on-warnings', '.'],
        },
      ],
      [
        {
          label: 'node scripts/verify_ui_architecture.mjs',
          cmd: 'node',
          args: ['scripts/verify_ui_architecture.mjs'],
        },
      ],
      [
        {
          label: 'node scripts/verify_workflow_hygiene.mjs',
          cmd: 'node',
          args: ['scripts/verify_workflow_hygiene.mjs'],
        },
      ],
    );
    if (!rustGuardsCoveredByRust) {
      webLanes.push(
        [
          {
            label: 'node scripts/verify_rust_architecture.mjs',
            cmd: 'node',
            args: ['scripts/verify_rust_architecture.mjs'],
          },
        ],
        [
          {
            label: 'node scripts/verify_anti_false_green.mjs',
            cmd: 'node',
            args: ['scripts/verify_anti_false_green.mjs'],
          },
        ],
      );
    }
    if (!includeAgents) {
      webLanes.push([
        {
          label: 'agents-md-byte-budget',
          customFn: () => validateAgentsMdBudget(cwd),
        },
      ]);
    }
    webLanes.push(
      [
        {
          label: 'scripts/__tests__/*.test.mjs（全量脚本单测）',
          ...(() => {
            const testsDir = resolve(cwd, 'scripts', '__tests__');
            const testFiles = existsSync(testsDir)
              ? readdirSync(testsDir)
                  .filter((entry) => entry.endsWith('.test.mjs'))
                  .sort()
                  .map((entry) => join('scripts', '__tests__', entry))
              : [];
            return {
              cmd: 'node',
              args: ['--test', ...testFiles],
            };
          })(),
        },
      ],
      [
        {
          label: 'pnpm --filter @mm3a/studio check',
          cmd: 'pnpm',
          args: ['--filter', '@mm3a/studio', 'check'],
        },
      ],
    );
    if (studioScripts.test) {
      webLanes.push([
        {
          label: 'pnpm --filter @mm3a/studio test',
          cmd: 'pnpm',
          args: ['--filter', '@mm3a/studio', 'test'],
        },
      ]);
    } else {
      webNotes.push('Vitest 未配置（apps/studio/package.json 无 scripts.test）');
    }
    webLanes.push([
      {
        label: 'pnpm --filter @mm3a/studio build',
        cmd: 'pnpm',
        args: ['--filter', '@mm3a/studio', 'build'],
        validateOutput(result) {
          const combined = `${result.stdout}\n${result.stderr}`;
          const matched = BUILD_FORBIDDEN_WARNING_PATTERNS.filter(({ pattern }) =>
            pattern.test(combined),
          );
          if (matched.length === 0) return null;
          return `生产构建输出包含禁止放行的警告：${matched.map((m) => m.name).join('、')}`;
        },
      },
      {
        label: 'node scripts/verify_dist_purity.mjs',
        cmd: 'node',
        args: ['scripts/verify_dist_purity.mjs'],
      },
    ]);
  }
  const webGroups = [
    studioScripts
      ? {
          label: 'Web Biome、UI 架构守门员、check、Vitest（条件）、build 与产物纯净度',
          parallelLanes: webLanes,
          steps: webLanes.flat(),
          notes: webNotes,
        }
      : {
          label: 'Web Biome、check 与 build',
          skipMessage: '暂未找到 apps/studio/package.json',
          steps: [],
        },
  ];

  const pyFiles = findFirmwarePythonFiles();
  const hasBaselineChecker = existsSync(
    resolve(cwd, 'firmware', 'tools', 'check_upstream_firmware.py'),
  );
  const hasBuildPatch = existsSync(resolve(cwd, 'firmware', 'tools', 'build_patch.py'));
  const hasFwTests = existsSync(resolve(cwd, 'firmware', 'tools', 'test_firmware_tools.py'));
  const hasFotInterop = existsSync(resolve(cwd, 'scripts', 'verify_fot_interop.py'));
  const hasUnicornVerify = existsSync(resolve(cwd, 'firmware', 'tools', 'mm3a_unicorn_verify.py'));

  const firmwareSteps = [];
  const firmwareNotes = [];
  if (pyFiles.length > 0) {
    firmwareSteps.push({
      label: `${pyBin} -m py_compile（${pyFiles.length} 个文件）`,
      cmd: pyBin,
      args: [...PYTHON_DEPRECATION_ERROR_FLAGS, '-m', 'py_compile', ...pyFiles],
    });
  }
  if (hasBaselineChecker) {
    firmwareSteps.push({
      label: 'check_upstream_firmware.py --check-local',
      cmd: pyBin,
      args: [
        ...PYTHON_DEPRECATION_ERROR_FLAGS,
        'firmware/tools/check_upstream_firmware.py',
        '--check-local',
      ],
    });
  }
  if (hasBuildPatch) {
    firmwareSteps.push({
      label: 'build_patch.py --validate-profiles',
      cmd: pyBin,
      args: [
        ...PYTHON_DEPRECATION_ERROR_FLAGS,
        'firmware/tools/build_patch.py',
        '--validate-profiles',
      ],
    });
  }
  if (hasFwTests) {
    firmwareSteps.push({
      label: 'firmware/tools unittest 离线回归',
      cmd: pyBin,
      args: [
        ...PYTHON_DEPRECATION_ERROR_FLAGS,
        '-m',
        'unittest',
        'discover',
        '-s',
        'firmware/tools',
        '-p',
        'test_*.py',
      ],
    });
  }

  const requireUnicorn = process.env.MM3A_REQUIRE_UNICORN === '1';
  const officialFw = detectOfficialFirmwarePath(cwd);
  const unicornReady =
    hasUnicornVerify && officialFw !== null && hasPythonUnicornAndCapstone(pyBin);
  if (hasUnicornVerify && (requireUnicorn || unicornReady)) {
    firmwareSteps.push({
      label: 'mm3a_unicorn_verify.py --require-firmware',
      cmd: pyBin,
      args: [
        ...PYTHON_DEPRECATION_ERROR_FLAGS,
        'firmware/tools/mm3a_unicorn_verify.py',
        '--require-firmware',
      ],
    });
  } else if (hasUnicornVerify) {
    const reasons = [];
    if (!officialFw) reasons.push('缺少本地官方 MM3A-1.2.5.fot');
    if (!hasPythonUnicornAndCapstone(pyBin)) reasons.push('缺少 Python unicorn/capstone 模块');
    firmwareNotes.push(`Unicorn 离线仿真门禁已跳过：${reasons.join('，')}`);
  }

  const firmwareGroups = [
    firmwareSteps.length > 0
      ? {
          label: '固件工具 py_compile、台账、Profile、单测与 Unicorn（条件）',
          steps: firmwareSteps,
          notes: firmwareNotes,
        }
      : {
          label: '固件工具 py_compile 与基线台账校验',
          skipMessage: '暂未找到 firmware/tools/**/*.py',
          steps: [],
        },
  ];

  // 跨语言互验依赖 cargo build mm3a-cli；与下方 DTO 生成器共用 Cargo target 目录锁，保持 after 串行避免争用。
  const interopGroups =
    hasFotInterop && hasCargoToml
      ? [
          {
            label: '跨层 .fot、v2_cfg_t/ext 与 Rust↔Unicorn 真字节互验',
            steps: [
              {
                label: 'scripts/verify_fot_interop.py',
                cmd: pyBin,
                args: [...PYTHON_DEPRECATION_ERROR_FLAGS, 'scripts/verify_fot_interop.py'],
              },
            ],
          },
        ]
      : [];

  // DTO 零漂移校验依赖 cargo run --features dto-schema，置于 after 串行阶段避免与 rust 组争用构建锁。
  const apiDtoAfterGroups =
    hasDtoSchemaGen && hasCargoToml
      ? [
          {
            label: 'Rust DTO ↔ TS types.generated.ts 零漂移校验',
            steps: [
              {
                label: 'node scripts/generate_studio_types.mjs --check',
                cmd: 'node',
                args: ['scripts/generate_studio_types.mjs', '--check'],
              },
            ],
          },
        ]
      : [];

  const groupMap = {
    agents: { parallel: agentGroups, after: [] },
    spec: { parallel: specGroups, after: [] },
    api: { parallel: apiGroups, after: apiDtoAfterGroups },
    rust: { parallel: rustGroups, after: [] },
    web: { parallel: webGroups, after: [] },
    firmware: { parallel: firmwareGroups, after: interopGroups },
  };
  const selected = onlyGroups.includes('all')
    ? ['agents', 'spec', 'api', 'rust', 'web', 'firmware']
    : onlyGroups;
  const parallel = [];
  const after = [];
  for (const key of selected) {
    parallel.push(...groupMap[key].parallel);
    after.push(...groupMap[key].after);
  }
  return { parallel, after };
}

function reportResults(results) {
  let failedCount = 0;
  let skippedCount = 0;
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

  return { failedCount, skippedCount };
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const { parallel, after } = buildGroups(options);
  const totalStart = performance.now();

  const results = await Promise.all(parallel.map(runGroup));
  const firstFailed = results.some((r) => !r.ok);
  if (after.length > 0) {
    if (!firstFailed) {
      for (const group of after) {
        results.push(await runGroup(group));
      }
    } else {
      for (const group of after) {
        results.push({
          label: group.label,
          ok: true,
          skipped: true,
          skipMessage:
            '前置并行校验组存在失败，已跳过串行门禁（请修复后复跑；若为干净 worktree 缺 rulesync 产物请先运行 make sync）',
          durationSec: 0,
        });
      }
    }
  }

  const totalSec = (performance.now() - totalStart) / 1000;
  const { failedCount, skippedCount } = reportResults(results);

  if (failedCount > 0) {
    console.error(
      `\n校验失败（${failedCount}/${results.length} 项失败），耗时 ${totalSec.toFixed(2)}s`,
    );
    process.exit(1);
  }

  const passedCount = results.length - skippedCount;
  const skipSuffix = skippedCount > 0 ? `，${skippedCount} 项跳过` : '';
  console.log(
    `\n校验通过（${passedCount}/${results.length}${skipSuffix}），耗时 ${totalSec.toFixed(2)}s`,
  );
}

const isEntrypoint =
  process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}

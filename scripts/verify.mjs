#!/usr/bin/env node
import { spawn } from 'node:child_process';
import { existsSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';

const VALID_ONLY_VALUES = ['all', 'agents', 'spec', 'rust', 'web', 'firmware'];

function parseArgs(argv) {
  let only = 'all';

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--only') {
      const value = argv[i + 1];
      if (!value) {
        console.error(`Missing value for --only (expected: ${VALID_ONLY_VALUES.join(', ')})`);
        process.exit(2);
      }
      only = value;
      i += 1;
    } else if (arg.startsWith('--only=')) {
      only = arg.slice('--only='.length);
    } else {
      console.error(`Unknown argument: ${arg}`);
      process.exit(2);
    }
  }

  if (!VALID_ONLY_VALUES.includes(only)) {
    console.error(`Invalid --only value "${only}" (expected: ${VALID_ONLY_VALUES.join(', ')})`);
    process.exit(2);
  }

  return { only };
}

function resolveLocalBin(name) {
  const candidate = resolve(process.cwd(), 'node_modules', '.bin', name);
  if (existsSync(candidate)) {
    return { cmd: candidate, prefixArgs: [] };
  }
  return { cmd: 'pnpm', prefixArgs: ['exec', name] };
}

function findFirmwarePythonFiles() {
  const dir = resolve(process.cwd(), 'firmware', 'tools');
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((entry) => entry.endsWith('.py'))
    .sort()
    .map((entry) => join('firmware', 'tools', entry));
}

function runCommand(cmd, args) {
  return new Promise((resolvePromise) => {
    const stdoutChunks = [];
    const stderrChunks = [];

    let child;
    try {
      child = spawn(cmd, args, {
        env: process.env,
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

async function runGroup(group) {
  const start = performance.now();
  if (group.skipMessage) {
    return {
      label: group.label,
      ok: true,
      skipped: true,
      skipMessage: group.skipMessage,
      durationSec: (performance.now() - start) / 1000,
    };
  }

  for (const step of group.steps) {
    const result = await runCommand(step.cmd, step.args);
    if (!result.ok) {
      return {
        label: group.label,
        failedStep: step.label,
        ok: false,
        code: result.code,
        stdout: result.stdout,
        stderr: result.stderr,
        durationSec: (performance.now() - start) / 1000,
      };
    }
  }

  return {
    label: group.label,
    ok: true,
    durationSec: (performance.now() - start) / 1000,
  };
}

function buildGroups({ only }) {
  const cwd = process.cwd();
  const rulesync = resolveLocalBin('rulesync');
  const openspec = resolveLocalBin('openspec');

  const agentGroups = [
    {
      label: 'rulesync doctor & generate --check',
      steps: [
        {
          label: 'rulesync doctor',
          cmd: rulesync.cmd,
          args: [...rulesync.prefixArgs, 'doctor'],
        },
        {
          label: 'rulesync generate --check',
          cmd: rulesync.cmd,
          args: [...rulesync.prefixArgs, 'generate', '--check'],
        },
      ],
    },
  ];

  const specGroups = [
    {
      label: 'openspec doctor',
      steps: [
        {
          label: 'openspec doctor',
          cmd: openspec.cmd,
          args: [...openspec.prefixArgs, 'doctor'],
        },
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

  const hasCargoToml = existsSync(resolve(cwd, 'Cargo.toml'));
  const rustGroups = [
    hasCargoToml
      ? {
          label: 'rust fmt, clippy & test',
          steps: [
            { label: 'cargo fmt --check', cmd: 'cargo', args: ['fmt', '--check'] },
            {
              label: 'cargo clippy --workspace --all-targets -- -D warnings',
              cmd: 'cargo',
              args: ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings'],
            },
            { label: 'cargo test --workspace', cmd: 'cargo', args: ['test', '--workspace'] },
          ],
        }
      : {
          label: 'rust fmt, clippy & test',
          skipMessage: 'no Cargo.toml yet',
          steps: [],
        },
  ];

  const hasStudioPackage = existsSync(resolve(cwd, 'apps', 'studio', 'package.json'));
  const webGroups = [
    hasStudioPackage
      ? {
          label: 'web biome, check & build',
          steps: [
            {
              label: 'pnpm exec biome check .',
              cmd: 'pnpm',
              args: ['exec', 'biome', 'check', '.'],
            },
            {
              label: 'pnpm --filter @mm3a/studio check',
              cmd: 'pnpm',
              args: ['--filter', '@mm3a/studio', 'check'],
            },
            {
              label: 'pnpm --filter @mm3a/studio build',
              cmd: 'pnpm',
              args: ['--filter', '@mm3a/studio', 'build'],
            },
          ],
        }
      : {
          label: 'web biome, check & build',
          skipMessage: 'no apps/studio/package.json yet',
          steps: [],
        },
  ];

  const pyFiles = findFirmwarePythonFiles();
  const firmwareGroups = [
    pyFiles.length > 0
      ? {
          label: 'firmware tools py_compile',
          steps: [
            {
              label: `python3 -m py_compile (${pyFiles.length} files)`,
              cmd: 'python3',
              args: ['-m', 'py_compile', ...pyFiles],
            },
          ],
        }
      : {
          label: 'firmware tools py_compile',
          skipMessage: 'no firmware/tools/*.py yet',
          steps: [],
        },
  ];

  if (only === 'agents') return agentGroups;
  if (only === 'spec') return specGroups;
  if (only === 'rust') return rustGroups;
  if (only === 'web') return webGroups;
  if (only === 'firmware') return firmwareGroups;
  return [...agentGroups, ...specGroups, ...rustGroups, ...webGroups, ...firmwareGroups];
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const groups = buildGroups(options);
  const totalStart = performance.now();

  const results = await Promise.all(groups.map(runGroup));
  const totalSec = (performance.now() - totalStart) / 1000;

  let failedCount = 0;
  let skippedCount = 0;
  for (const res of results) {
    if (res.skipped) {
      skippedCount += 1;
      console.log(`- ${res.label} (skipped: ${res.skipMessage})`);
    } else if (res.ok) {
      console.log(`✓ ${res.label} (${res.durationSec.toFixed(2)}s)`);
    } else {
      failedCount += 1;
      console.error(
        `✗ ${res.label} (${res.durationSec.toFixed(2)}s) [failed: ${res.failedStep}, exit ${res.code}]`,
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
    console.error(`--- end ${res.failedStep} ---`);
  }

  if (failedCount > 0) {
    console.error(
      `\nverify failed (${failedCount}/${results.length} failed) in ${totalSec.toFixed(2)}s`,
    );
    process.exit(1);
  }

  const passedCount = results.length - skippedCount;
  const skipSuffix = skippedCount > 0 ? `, ${skippedCount} skipped` : '';
  console.log(
    `\nverify passed (${passedCount}/${results.length}${skipSuffix}) in ${totalSec.toFixed(2)}s`,
  );
}

main();

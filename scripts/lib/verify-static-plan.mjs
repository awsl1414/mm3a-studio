import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import {
  listScriptsTestFiles,
  PYTHON_DEPRECATION_ERROR_FLAGS,
  readPackageScripts,
  validateAgentsMdBudget,
  validateApiSchemas,
} from './verify-env.mjs';

export function buildSiteVerifyGroup({ cwd, biome, includeBiome }) {
  const siteScripts = readPackageScripts(resolve(cwd, 'apps', 'site', 'package.json'));
  if (!siteScripts) {
    return {
      id: 'site-verify',
      label: '产品官网单测、类型检查与构建',
      skipMessage: '暂未找到 apps/site/package.json',
      steps: [],
    };
  }

  const siteLanes = [];
  if (siteScripts.test) {
    siteLanes.push([
      {
        label: 'pnpm --filter @mm3a/site test',
        cmd: 'pnpm',
        args: ['--filter', '@mm3a/site', 'test'],
      },
    ]);
  }
  siteLanes.push(
    [
      {
        label: 'pnpm --filter @mm3a/site check',
        cmd: 'pnpm',
        args: ['--filter', '@mm3a/site', 'check'],
      },
    ],
    [
      {
        label: 'pnpm --filter @mm3a/site build',
        cmd: 'pnpm',
        args: ['--filter', '@mm3a/site', 'build'],
      },
    ],
  );
  if (includeBiome) {
    siteLanes.push([
      {
        label: 'biome check --error-on-warnings apps/site',
        cmd: biome.cmd,
        args: [...biome.prefixArgs, 'check', '--error-on-warnings', 'apps/site'],
      },
    ]);
  }

  return {
    id: 'site-verify',
    label: includeBiome
      ? '产品官网并发校验（test + check + build + Biome）'
      : '产品官网并发校验（test + check + build；Biome 已由全仓门禁覆盖）',
    parallelLanes: siteLanes,
    steps: siteLanes.flat(),
  };
}

export function buildWave1Groups(ctx) {
  const {
    cwd,
    isPreRelease,
    includeAgents,
    includeSpec,
    includeApi,
    includeRust,
    includeWeb,
    includeFirmware,
    includeSite,
    rustActive,
    webActive,
    siteInLaneB,
    rulesync,
    openspec,
    biome,
    pyBin,
    pyFiles,
    hasBaselineChecker,
    hasBuildPatch,
    firmwareEnv,
  } = ctx;
  const wave1 = [];

  if (includeAgents) {
    wave1.push(
      {
        id: 'agents-rulesync',
        label: 'rulesync doctor 与 generate --check',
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
      {
        id: 'agents-budget',
        label: 'AGENTS.md Layer-1 字节预算与零冗余 CLAUDE.md 校验',
        customFn: () => validateAgentsMdBudget(cwd),
      },
    );
  }

  if (includeSpec) {
    wave1.push(
      {
        id: 'spec-doctor',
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
        id: 'spec-validate-strict',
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
        id: 'spec-validate-archived',
        label: 'openspec validate --archived',
        steps: [
          {
            label: 'openspec validate --archived',
            cmd: openspec.cmd,
            args: [...openspec.prefixArgs, 'validate', '--archived'],
          },
        ],
      },
    );
  }

  if (includeApi) {
    wave1.push({
      id: 'api-schema',
      label: 'API Schema 契约校验（api/**/*.json）',
      customFn: () => validateApiSchemas(cwd),
    });
  }

  if (isPreRelease) {
    wave1.push({
      id: 'release-version',
      label: '全仓 6 处版本号真相源一致性校验',
      steps: [
        {
          label: 'node scripts/bump_version.mjs --check',
          cmd: 'node',
          args: ['scripts/bump_version.mjs', '--check'],
        },
      ],
    });
  }

  if (rustActive) {
    wave1.push(
      {
        id: 'rust-arch',
        label: 'Rust 架构与特征隔离守门员',
        steps: [
          {
            label: 'node scripts/verify_rust_architecture.mjs',
            cmd: 'node',
            args: ['scripts/verify_rust_architecture.mjs'],
          },
        ],
      },
      {
        id: 'rust-anti-false-green',
        label: '防假绿灯与零吞错红线守门员',
        steps: [
          {
            label: 'node scripts/verify_anti_false_green.mjs',
            cmd: 'node',
            args: ['scripts/verify_anti_false_green.mjs'],
          },
        ],
      },
      {
        id: 'rust-fmt',
        label: 'cargo fmt --check',
        steps: [{ label: 'cargo fmt --check', cmd: 'cargo', args: ['fmt', '--check'] }],
      },
    );
  } else if (includeRust) {
    wave1.push({
      id: 'rust-skip',
      label: 'Rust fmt、clippy 与 test',
      skipMessage: '暂未找到 Cargo.toml',
      steps: [],
    });
  }

  if (webActive) {
    wave1.push(
      {
        id: 'web-biome',
        label: 'Biome 静态检查与格式校验（直接本地二进制）',
        steps: [
          {
            label: 'biome check --error-on-warnings .',
            cmd: biome.cmd,
            args: [...biome.prefixArgs, 'check', '--error-on-warnings', '.'],
          },
        ],
      },
      {
        id: 'web-ui-arch',
        label: 'UI 架构与液态玻璃静态守门员',
        steps: [
          {
            label: 'node scripts/verify_ui_architecture.mjs',
            cmd: 'node',
            args: ['scripts/verify_ui_architecture.mjs'],
          },
        ],
      },
      {
        id: 'web-workflow',
        label: 'GitHub Actions 工作流卫生与棘轮校验',
        steps: [
          {
            label: 'node scripts/verify_workflow_hygiene.mjs',
            cmd: 'node',
            args: ['scripts/verify_workflow_hygiene.mjs'],
          },
        ],
      },
    );

    if (!rustActive) {
      wave1.push(
        {
          id: 'rust-arch',
          label: 'Rust 架构与特征隔离守门员',
          steps: [
            {
              label: 'node scripts/verify_rust_architecture.mjs',
              cmd: 'node',
              args: ['scripts/verify_rust_architecture.mjs'],
            },
          ],
        },
        {
          id: 'rust-anti-false-green',
          label: '防假绿灯与零吞错红线守门员',
          steps: [
            {
              label: 'node scripts/verify_anti_false_green.mjs',
              cmd: 'node',
              args: ['scripts/verify_anti_false_green.mjs'],
            },
          ],
        },
      );
    }
    if (!includeAgents) {
      wave1.push({
        id: 'agents-budget',
        label: 'AGENTS.md Layer-1 字节预算与零冗余 CLAUDE.md 校验',
        customFn: () => validateAgentsMdBudget(cwd),
      });
    }

    const scriptTestFiles = listScriptsTestFiles(cwd);
    if (scriptTestFiles.length > 0) {
      wave1.push({
        id: 'web-scripts-test',
        label: 'scripts/__tests__/*.test.mjs（隔离全量脚本单测）',
        steps: [
          {
            label: 'scripts/__tests__/*.test.mjs（全量脚本单测）',
            cmd: 'node',
            args: ['--test', ...scriptTestFiles],
          },
        ],
      });
    }
  } else if (includeWeb) {
    wave1.push({
      id: 'web-skip',
      label: 'Web Biome、check 与 build',
      skipMessage: '暂未找到 apps/studio/package.json',
      steps: [],
    });
  }

  if (includeFirmware) {
    const fwStaticSteps = [];
    if (pyFiles.length > 0) {
      fwStaticSteps.push({
        label: `${pyBin} -m py_compile（${pyFiles.length} 个文件）`,
        cmd: pyBin,
        args: [...PYTHON_DEPRECATION_ERROR_FLAGS, '-m', 'py_compile', ...pyFiles],
        env: firmwareEnv,
      });
    }
    if (hasBaselineChecker) {
      fwStaticSteps.push({
        label: 'check_upstream_firmware.py --check-local',
        cmd: pyBin,
        args: [
          ...PYTHON_DEPRECATION_ERROR_FLAGS,
          'firmware/tools/check_upstream_firmware.py',
          '--check-local',
        ],
        env: firmwareEnv,
      });
    }
    if (hasBuildPatch) {
      fwStaticSteps.push({
        label: 'build_patch.py --validate-profiles',
        cmd: pyBin,
        args: [
          ...PYTHON_DEPRECATION_ERROR_FLAGS,
          'firmware/tools/build_patch.py',
          '--validate-profiles',
        ],
        env: firmwareEnv,
      });
    }
    wave1.push(
      fwStaticSteps.length > 0
        ? {
            id: 'firmware-static',
            label: '固件工具 py_compile、基线台账与 Profile 校验',
            steps: fwStaticSteps,
          }
        : {
            id: 'firmware-static',
            label: '固件工具 py_compile 与基线台账校验',
            skipMessage: '暂未找到 firmware/tools/**/*.py',
            steps: [],
          },
    );
  }

  if (includeSite && !siteInLaneB) {
    wave1.push(buildSiteVerifyGroup({ cwd, biome, includeBiome: !webActive }));
  }

  return wave1;
}

export function buildTestFastPlan({ cwd, cpuCount, pyBin, firmwareEnv, computeVerifyBudgets }) {
  const hasCargoToml = existsSync(resolve(cwd, 'Cargo.toml'));
  const studioScripts = readPackageScripts(resolve(cwd, 'apps', 'studio', 'package.json'));
  const hasFwTests = existsSync(resolve(cwd, 'firmware', 'tools', 'test_firmware_tools.py'));
  const scriptTestFiles = listScriptsTestFiles(cwd);

  const hasLaneA = hasCargoToml;
  const hasLaneB = Boolean(studioScripts?.test) || hasFwTests;
  const budgets = computeVerifyBudgets({ cpuCount, hasLaneA, hasLaneB });

  const wave1 = scriptTestFiles.length
    ? [
        {
          id: 'web-scripts-test',
          label: 'scripts/__tests__/*.test.mjs（隔离全量脚本单测）',
          steps: [
            {
              label: 'scripts/__tests__/*.test.mjs（全量脚本单测）',
              cmd: 'node',
              args: ['--test', ...scriptTestFiles],
            },
          ],
        },
      ]
    : [];

  const laneA = hasCargoToml
    ? [
        {
          id: 'rust-test-fast',
          label: `Rust 预算受控并行测试（budget=${budgets.rustBudget}/${budgets.cpuCount}）`,
          steps: [
            {
              label: `node scripts/run_rust_tests.mjs --budget ${budgets.rustBudget}`,
              cmd: 'node',
              args: ['scripts/run_rust_tests.mjs', '--budget', String(budgets.rustBudget)],
            },
          ],
        },
      ]
    : [];

  const laneB = [];
  if (studioScripts?.test) {
    laneB.push({
      id: 'web-test-fast',
      label: `@mm3a/studio Vitest 单元测试（workers=${budgets.webBudget}）`,
      steps: [
        {
          label: 'pnpm --filter @mm3a/studio test',
          cmd: 'pnpm',
          args: ['--filter', '@mm3a/studio', 'test'],
          env: { MM3A_VITEST_WORKERS: String(budgets.webBudget) },
        },
      ],
    });
  }
  if (hasFwTests) {
    laneB.push({
      id: 'firmware-test-fast',
      label: 'firmware/tools unittest 离线回归',
      steps: [
        {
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
          env: firmwareEnv,
        },
      ],
    });
  }

  return {
    profile: 'test-fast',
    selectedGroups: ['rust', 'web', 'firmware'],
    requireUnicorn: false,
    budgets,
    wave1,
    wave2: { laneA, laneB },
    wave3: [],
  };
}

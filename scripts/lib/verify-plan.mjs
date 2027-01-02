import { existsSync } from 'node:fs';
import { availableParallelism } from 'node:os';
import { dirname, resolve } from 'node:path';
import {
  BUILD_FORBIDDEN_WARNING_PATTERNS,
  detectInstalledIosTargets,
  detectOfficialFirmwarePath,
  findFirmwarePythonFiles,
  hasPythonUnicornAndCapstone,
  PYTHON_DEPRECATION_ERROR_FLAGS,
  readPackageScripts,
  resolveLocalBin,
  resolvePythonBin,
} from './verify-env.mjs';
import {
  buildSiteVerifyGroup,
  buildTestFastPlan,
  buildWave1Groups,
} from './verify-static-plan.mjs';

export const VALID_ONLY_VALUES = [
  'all',
  'agents',
  'spec',
  'api',
  'rust',
  'web',
  'firmware',
  'site',
];
export const VALID_SKIP_VALUES = ['agents', 'spec', 'api', 'rust', 'web', 'firmware', 'site'];
export const VALID_PROFILES = ['default', 'pre-release', 'test-fast'];

// 禁止合并为单条 cargo check：dev-dependencies 特性统一会静默打开 test-utils/mock 破坏特征隔离门禁。
export const NO_DEFAULT_FEATURE_CRATES = [
  'mm3a-protocol',
  'mm3a-fot',
  'mm3a-transport',
  'mm3a-community',
  'mm3a-ai',
  'mm3a-storage',
  'mm3a-core',
  'mm3a-daemon',
];

const DEFAULT_ALL_GROUPS = ['agents', 'spec', 'api', 'rust', 'web', 'firmware'];
const PRE_RELEASE_GROUPS = ['agents', 'spec', 'api', 'rust', 'web', 'firmware', 'site'];

/**
 * 计算重型阶段双泳道 CPU 预算，严格保证总重型并发上限 <= cpuCount。
 */
export function computeVerifyBudgets({
  cpuCount = availableParallelism(),
  hasLaneA = true,
  hasLaneB = true,
} = {}) {
  const safeCpu = Math.max(1, Math.floor(Number(cpuCount) || 1));

  if (!hasLaneA && !hasLaneB) {
    return {
      cpuCount: safeCpu,
      rustBudget: 0,
      webBudget: 0,
      unicornWorkers: 0,
      totalHeavyBudget: 0,
    };
  }
  if (hasLaneA && !hasLaneB) {
    return {
      cpuCount: safeCpu,
      rustBudget: safeCpu,
      webBudget: 0,
      unicornWorkers: 0,
      totalHeavyBudget: safeCpu,
    };
  }
  if (!hasLaneA && hasLaneB) {
    const webBudget = Math.min(safeCpu, Math.min(6, Math.max(2, safeCpu - 2)));
    const unicornWorkers = Math.min(5, safeCpu);
    return {
      cpuCount: safeCpu,
      rustBudget: 0,
      webBudget,
      unicornWorkers,
      totalHeavyBudget: Math.max(webBudget, unicornWorkers),
    };
  }
  if (safeCpu === 1) {
    return { cpuCount: 1, rustBudget: 1, webBudget: 1, unicornWorkers: 1, totalHeavyBudget: 1 };
  }

  const rustBudget = Math.max(1, Math.min(safeCpu - 1, Math.round(safeCpu * 0.6)));
  const webBudget = Math.max(1, safeCpu - rustBudget);
  const unicornWorkers = Math.max(1, Math.min(5, webBudget));
  return {
    cpuCount: safeCpu,
    rustBudget,
    webBudget,
    unicornWorkers,
    totalHeavyBudget: rustBudget + webBudget,
  };
}

function buildLaneAGroups(ctx) {
  const { rustActive, dtoActive, interopActive, iosActive, budgets, pyBin, firmwareEnv, probes } =
    ctx;
  const laneA = [];
  const cargoReuseEnv = rustActive ? { MM3A_CARGO_ALL_FEATURES: '1' } : {};

  if (rustActive) {
    laneA.push({
      id: 'rust-heavy',
      label: `Rust clippy、8× no-default-features 与预算并行测试（budget=${budgets.rustBudget}/${budgets.cpuCount}）`,
      steps: [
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
          label: `node scripts/run_rust_tests.mjs --budget ${budgets.rustBudget}`,
          cmd: 'node',
          args: ['scripts/run_rust_tests.mjs', '--budget', String(budgets.rustBudget)],
        },
      ],
    });
  }

  if (dtoActive) {
    laneA.push({
      id: 'api-dto',
      dependsOn: rustActive ? ['rust-heavy'] : [],
      label: 'Rust DTO ↔ TS types.generated.ts 零漂移校验',
      steps: [
        {
          label: 'node scripts/generate_studio_types.mjs --check',
          cmd: 'node',
          args: ['scripts/generate_studio_types.mjs', '--check'],
          env: cargoReuseEnv,
        },
      ],
    });
  }

  if (interopActive) {
    laneA.push({
      id: 'firmware-interop',
      dependsOn: rustActive ? ['rust-heavy'] : [],
      label: '跨层 .fot、v2_cfg_t/ext 与 Rust↔Unicorn 真字节互验',
      steps: [
        {
          label: 'scripts/verify_fot_interop.py',
          cmd: pyBin,
          args: [...PYTHON_DEPRECATION_ERROR_FLAGS, 'scripts/verify_fot_interop.py'],
          env: { ...firmwareEnv, ...cargoReuseEnv },
        },
      ],
    });
  }

  if (iosActive) {
    const iosProbe = probes.iosTargets ?? detectInstalledIosTargets();
    laneA.push(
      iosProbe.ready
        ? {
            id: 'ios-check',
            dependsOn: rustActive ? ['rust-heavy'] : [],
            label: 'Rust iOS 双目标串行交叉编译校验（sim + device）',
            steps: [
              {
                label:
                  'cargo check --manifest-path apps/studio/src-tauri/Cargo.toml --target aarch64-apple-ios-sim',
                cmd: 'cargo',
                args: [
                  'check',
                  '--manifest-path',
                  'apps/studio/src-tauri/Cargo.toml',
                  '--target',
                  'aarch64-apple-ios-sim',
                ],
              },
              {
                label:
                  'cargo check --manifest-path apps/studio/src-tauri/Cargo.toml --target aarch64-apple-ios',
                cmd: 'cargo',
                args: [
                  'check',
                  '--manifest-path',
                  'apps/studio/src-tauri/Cargo.toml',
                  '--target',
                  'aarch64-apple-ios',
                ],
              },
            ],
          }
        : {
            id: 'ios-check',
            dependsOn: rustActive ? ['rust-heavy'] : [],
            label: 'Rust iOS 双目标串行交叉编译校验（sim + device）',
            skipMessage: iosProbe.reason ?? '当前环境未安装 iOS 交叉编译目标',
            steps: [],
          },
    );
  }

  return laneA;
}

function buildLaneBGroups(ctx) {
  const {
    cwd,
    webActive,
    studioScripts,
    fwHeavyActive,
    hasFwTests,
    hasUnicornVerify,
    requireUnicorn,
    officialFw,
    siteInLaneB,
    biome,
    budgets,
    pyBin,
    firmwareEnv,
    probes,
  } = ctx;
  const laneB = [];

  if (webActive) {
    const webLanes = [
      [
        {
          label: 'pnpm --filter @mm3a/studio check',
          cmd: 'pnpm',
          args: ['--filter', '@mm3a/studio', 'check'],
        },
      ],
    ];
    const webNotes = [];
    if (studioScripts.test) {
      webLanes.push([
        {
          label: 'pnpm --filter @mm3a/studio test',
          cmd: 'pnpm',
          args: ['--filter', '@mm3a/studio', 'test'],
          env: { MM3A_VITEST_WORKERS: String(budgets.webBudget) },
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

    laneB.push({
      id: 'web-heavy',
      label: `Web Studio svelte-check、Vitest（workers=${budgets.webBudget}）、build 与产物纯净度`,
      parallelLanes: webLanes,
      steps: webLanes.flat(),
      notes: webNotes,
    });
  }

  if (fwHeavyActive) {
    const fwHeavySteps = [];
    const fwNotes = [];
    if (hasFwTests) {
      fwHeavySteps.push({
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
      });
    }

    const unicornInstalled =
      probes.hasUnicorn !== undefined ? probes.hasUnicorn : hasPythonUnicornAndCapstone(pyBin);
    const unicornReady = hasUnicornVerify && officialFw !== null && unicornInstalled;
    if (hasUnicornVerify && (requireUnicorn || unicornReady)) {
      fwHeavySteps.push({
        label: 'mm3a_unicorn_verify.py --require-firmware',
        cmd: pyBin,
        args: [
          ...PYTHON_DEPRECATION_ERROR_FLAGS,
          'firmware/tools/mm3a_unicorn_verify.py',
          '--require-firmware',
        ],
        env: { ...firmwareEnv, MM3A_UNICORN_WORKERS: String(budgets.unicornWorkers) },
      });
    } else if (hasUnicornVerify) {
      const reasons = [];
      if (!officialFw) reasons.push('缺少本地官方 MM3A-1.2.5.fot');
      if (!unicornInstalled) reasons.push('缺少 Python unicorn/capstone 模块');
      fwNotes.push(`Unicorn 离线仿真门禁已跳过：${reasons.join('，')}`);
    }

    laneB.push({
      id: 'firmware-heavy',
      label: `固件单测与 Unicorn 三档仿真（workers=${budgets.unicornWorkers}）`,
      steps: fwHeavySteps,
      notes: fwNotes,
    });
  }

  if (siteInLaneB) {
    laneB.push(buildSiteVerifyGroup({ cwd, biome, includeBiome: !webActive }));
    if (existsSync(resolve(cwd, 'scripts', 'e2e', 'verify_site_e2e.mjs'))) {
      laneB.push({
        id: 'site-e2e',
        dependsOn: ['site-verify'],
        label: '产品官网真实浏览器 CDP E2E（--skip-build）',
        steps: [
          {
            label: 'node scripts/e2e/verify_site_e2e.mjs --skip-build',
            cmd: 'node',
            args: ['scripts/e2e/verify_site_e2e.mjs', '--skip-build'],
          },
        ],
      });
    }
  }

  return laneB;
}

export function buildVerificationPlan({
  profile = 'default',
  onlyGroups = ['all'],
  skipGroups = [],
  requireUnicorn = false,
  cwd = process.cwd(),
  cpuCount = availableParallelism(),
  env = process.env,
  probes = {},
} = {}) {
  const pyBin = probes.pyBin ?? resolvePythonBin(cwd);
  const officialFw =
    probes.officialFw !== undefined ? probes.officialFw : detectOfficialFirmwarePath(cwd, env);
  const firmwareEnv = {};
  if (officialFw && !env.MM3A_OFFICIAL_FW_DIR) {
    firmwareEnv.MM3A_OFFICIAL_FW_DIR = dirname(officialFw);
  }
  if (requireUnicorn) {
    firmwareEnv.MM3A_REQUIRE_UNICORN = '1';
  }

  if (profile === 'test-fast') {
    return buildTestFastPlan({ cwd, cpuCount, pyBin, firmwareEnv, computeVerifyBudgets });
  }

  const isPreRelease = profile === 'pre-release';
  const baseGroups = onlyGroups.includes('all')
    ? isPreRelease
      ? PRE_RELEASE_GROUPS
      : DEFAULT_ALL_GROUPS
    : onlyGroups;
  const skipSet = new Set(skipGroups);
  const selectedGroups = baseGroups.filter((g) => !skipSet.has(g));
  const has = (g) => selectedGroups.includes(g);

  const hasCargoToml = existsSync(resolve(cwd, 'Cargo.toml'));
  const studioScripts = readPackageScripts(resolve(cwd, 'apps', 'studio', 'package.json'));
  const hasFwTests = existsSync(resolve(cwd, 'firmware', 'tools', 'test_firmware_tools.py'));
  const hasUnicornVerify = existsSync(resolve(cwd, 'firmware', 'tools', 'mm3a_unicorn_verify.py'));

  const includeAgents = has('agents');
  const includeSpec = has('spec');
  const includeApi = has('api');
  const includeRust = has('rust');
  const includeWeb = has('web');
  const includeFirmware = has('firmware');
  const includeSite = has('site');

  const rustActive = includeRust && hasCargoToml;
  const webActive = includeWeb && Boolean(studioScripts);
  const dtoActive =
    includeApi && existsSync(resolve(cwd, 'scripts', 'generate_studio_types.mjs')) && hasCargoToml;
  const interopActive =
    includeFirmware && existsSync(resolve(cwd, 'scripts', 'verify_fot_interop.py')) && hasCargoToml;
  const iosActive = isPreRelease && hasCargoToml;
  const fwHeavyActive = includeFirmware && (hasFwTests || hasUnicornVerify);
  const siteInLaneB = isPreRelease && includeSite;

  const budgets = computeVerifyBudgets({
    cpuCount,
    hasLaneA: rustActive || dtoActive || interopActive || iosActive,
    hasLaneB: webActive || fwHeavyActive || siteInLaneB,
  });

  const ctx = {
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
    dtoActive,
    interopActive,
    iosActive,
    fwHeavyActive,
    siteInLaneB,
    studioScripts,
    hasFwTests,
    hasUnicornVerify,
    requireUnicorn,
    officialFw,
    rulesync: resolveLocalBin('rulesync', cwd),
    openspec: resolveLocalBin('openspec', cwd),
    biome: resolveLocalBin('biome', cwd),
    pyBin,
    pyFiles: findFirmwarePythonFiles(cwd),
    hasBaselineChecker: existsSync(resolve(cwd, 'firmware', 'tools', 'check_upstream_firmware.py')),
    hasBuildPatch: existsSync(resolve(cwd, 'firmware', 'tools', 'build_patch.py')),
    firmwareEnv,
    budgets,
    probes,
  };

  const wave1 = buildWave1Groups(ctx);
  const laneA = buildLaneAGroups(ctx);
  const laneB = buildLaneBGroups(ctx);
  const wave3 =
    isPreRelease && webActive && existsSync(resolve(cwd, 'scripts', 'verify_studio_e2e_ux.mjs'))
      ? [
          {
            id: 'studio-e2e-fast',
            dependsOn: ['web-heavy'],
            label: 'Studio 4-Tab Metal GPU 端到端实操断言（--no-screenshots --skip-build）',
            steps: [
              {
                label: 'node scripts/verify_studio_e2e_ux.mjs --no-screenshots --skip-build',
                cmd: 'node',
                args: ['scripts/verify_studio_e2e_ux.mjs', '--no-screenshots', '--skip-build'],
              },
            ],
          },
        ]
      : [];

  return {
    profile,
    selectedGroups,
    requireUnicorn,
    budgets,
    wave1,
    wave2: { laneA, laneB },
    wave3,
  };
}

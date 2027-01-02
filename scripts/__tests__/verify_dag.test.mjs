#!/usr/bin/env node
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildVerificationPlan,
  computeVerifyBudgets,
  executeVerificationPlan,
  NO_DEFAULT_FEATURE_CRATES,
  parseArgs,
  parseSkipGroups,
} from '../verify.mjs';

function collectAllGroups(plan) {
  return [...plan.wave1, ...plan.wave2.laneA, ...plan.wave2.laneB, ...plan.wave3];
}

function collectAllSteps(plan) {
  return collectAllGroups(plan).flatMap((group) => group.steps ?? []);
}

test('computeVerifyBudgets: 全核数梯度下双泳道总预算严格 <= cpuCount 且每泳道 >= 1', () => {
  for (const cpuCount of [1, 2, 4, 6, 8, 10, 12, 16, 32]) {
    const dual = computeVerifyBudgets({ cpuCount, hasLaneA: true, hasLaneB: true });
    assert.ok(dual.rustBudget >= 1, `cpu=${cpuCount} rustBudget 必须 >= 1`);
    assert.ok(dual.webBudget >= 1, `cpu=${cpuCount} webBudget 必须 >= 1`);
    assert.ok(dual.unicornWorkers >= 1 && dual.unicornWorkers <= 5);
    if (cpuCount > 1) {
      assert.ok(
        dual.rustBudget + dual.webBudget <= cpuCount,
        `cpu=${cpuCount} 总预算 ${dual.rustBudget}+${dual.webBudget} 不得超过核数`,
      );
      assert.equal(dual.totalHeavyBudget, dual.rustBudget + dual.webBudget);
    }

    const rustOnly = computeVerifyBudgets({ cpuCount, hasLaneA: true, hasLaneB: false });
    assert.equal(rustOnly.rustBudget, cpuCount);
    assert.equal(rustOnly.webBudget, 0);

    const webOnly = computeVerifyBudgets({ cpuCount, hasLaneA: false, hasLaneB: true });
    assert.equal(webOnly.rustBudget, 0);
    assert.ok(webOnly.webBudget >= 1 && webOnly.webBudget <= cpuCount);
    assert.ok(webOnly.unicornWorkers >= 1 && webOnly.unicornWorkers <= Math.min(5, cpuCount));
  }
});

test('parseArgs & parseSkipGroups: 支持 --profile / --only / --skip / --require-unicorn 并校验非法值', () => {
  assert.deepEqual(parseArgs([], {}), {
    profile: 'default',
    onlyGroups: ['all'],
    skipGroups: [],
    requireUnicorn: false,
  });

  assert.deepEqual(
    parseArgs(['--profile', 'pre-release', '--require-unicorn', '--skip=firmware,site'], {}),
    {
      profile: 'pre-release',
      onlyGroups: ['all'],
      skipGroups: ['firmware', 'site'],
      requireUnicorn: true,
    },
  );

  assert.deepEqual(parseArgs(['--only', 'site'], { MM3A_REQUIRE_UNICORN: '1' }), {
    profile: 'default',
    onlyGroups: ['site'],
    skipGroups: [],
    requireUnicorn: true,
  });

  assert.deepEqual(parseSkipGroups('rust, web ,rust'), ['rust', 'web']);
  assert.throws(() => parseArgs(['--profile', 'unknown'], {}), /无效/);
  assert.throws(() => parseArgs(['--skip', 'all'], {}), /无效/);
  assert.throws(() => parseArgs(['--unknown-flag'], {}), /未知参数/);
});

test('buildVerificationPlan (default): Wave 1 与 Wave 2 严格隔离、8 项 no-default-features 永不合并、特性与预算透传准确', () => {
  const plan = buildVerificationPlan({
    profile: 'default',
    onlyGroups: ['all'],
    requireUnicorn: true,
    cpuCount: 10,
    probes: {
      pyBin: '/fake/.venv/bin/python3',
      officialFw: '/fake/official/MM3A-1.2.5.fot',
      hasUnicorn: true,
    },
    env: {},
  });

  assert.deepEqual(plan.budgets, {
    cpuCount: 10,
    rustBudget: 6,
    webBudget: 4,
    unicornWorkers: 4,
    totalHeavyBudget: 10,
  });

  // 第 1 阶段必须隔离 scripts-test、biome（直接二进制，不走 pnpm exec）与全部快速静态守门
  const wave1Ids = plan.wave1.map((g) => g.id);
  for (const required of [
    'agents-rulesync',
    'agents-budget',
    'spec-doctor',
    'spec-validate-strict',
    'spec-validate-archived',
    'api-schema',
    'rust-arch',
    'rust-anti-false-green',
    'rust-fmt',
    'web-biome',
    'web-ui-arch',
    'web-workflow',
    'web-scripts-test',
    'firmware-static',
  ]) {
    assert.ok(wave1Ids.includes(required), `Wave 1 缺少 ${required}`);
  }

  const biomeStep = plan.wave1.find((g) => g.id === 'web-biome')?.steps?.[0];
  assert.ok(biomeStep, '必须存在 web-biome 步骤');
  assert.notEqual(biomeStep.cmd, 'pnpm', '本地已安装 biome 时不得走 pnpm exec 包装');

  // 第 2 阶段 Lane A：clippy (default + all-features) + 8 项独立 no-default-features + run_rust_tests + DTO + Interop
  assert.deepEqual(
    plan.wave2.laneA.map((g) => g.id),
    ['rust-heavy', 'api-dto', 'firmware-interop'],
  );

  const rustSteps = plan.wave2.laneA[0].steps;
  const noDefaultSteps = rustSteps.filter(
    (s) => s.cmd === 'cargo' && s.args[0] === 'check' && s.args.includes('--no-default-features'),
  );
  assert.equal(noDefaultSteps.length, NO_DEFAULT_FEATURE_CRATES.length);
  for (const crate of NO_DEFAULT_FEATURE_CRATES) {
    assert.ok(
      noDefaultSteps.some((s) => s.args.includes('-p') && s.args.includes(crate)),
      `缺少独立 --no-default-features 检查：${crate}`,
    );
  }

  const rustTestStep = rustSteps.find(
    (s) => s.cmd === 'node' && s.args[0] === 'scripts/run_rust_tests.mjs',
  );
  assert.deepEqual(rustTestStep?.args, ['scripts/run_rust_tests.mjs', '--budget', '6']);

  const dtoStep = plan.wave2.laneA.find((g) => g.id === 'api-dto')?.steps?.[0];
  assert.equal(dtoStep?.env?.MM3A_CARGO_ALL_FEATURES, '1');

  const interopStep = plan.wave2.laneA.find((g) => g.id === 'firmware-interop')?.steps?.[0];
  assert.equal(interopStep?.env?.MM3A_CARGO_ALL_FEATURES, '1');
  assert.equal(interopStep?.env?.MM3A_REQUIRE_UNICORN, '1');

  // 第 2 阶段 Lane B：先 Web（含 MM3A_VITEST_WORKERS=4）后 Firmware（含 MM3A_UNICORN_WORKERS=4）错峰串行
  assert.deepEqual(
    plan.wave2.laneB.map((g) => g.id),
    ['web-heavy', 'firmware-heavy'],
  );
  const vitestStep = plan.wave2.laneB[0].steps.find(
    (s) => s.label === 'pnpm --filter @mm3a/studio test',
  );
  assert.equal(vitestStep?.env?.MM3A_VITEST_WORKERS, '4');

  const unicornStep = plan.wave2.laneB[1].steps.find(
    (s) => s.label === 'mm3a_unicorn_verify.py --require-firmware',
  );
  assert.equal(unicornStep?.env?.MM3A_UNICORN_WORKERS, '4');
  assert.equal(unicornStep?.env?.MM3A_REQUIRE_UNICORN, '1');

  assert.deepEqual(plan.wave3, []);
});

test('buildVerificationPlan (pre-release): 覆盖全部发版门禁且 5 项历史重复检查严格去重（出现次数 === 1）', () => {
  const plan = buildVerificationPlan({
    profile: 'pre-release',
    requireUnicorn: true,
    cpuCount: 10,
    probes: {
      pyBin: '/fake/.venv/bin/python3',
      officialFw: '/fake/official/MM3A-1.2.5.fot',
      hasUnicorn: true,
      iosTargets: {
        supportedPlatform: true,
        installedTargets: ['aarch64-apple-ios-sim', 'aarch64-apple-ios'],
        missingTargets: [],
        ready: true,
      },
    },
    env: {},
  });

  const allGroups = collectAllGroups(plan);
  const allSteps = collectAllSteps(plan);
  const countByLabel = (label) => allSteps.filter((s) => s.label === label).length;

  // 完整覆盖所有发版检查（零遗漏）
  for (const requiredId of [
    'agents-rulesync',
    'agents-budget',
    'spec-doctor',
    'spec-validate-strict',
    'spec-validate-archived',
    'api-schema',
    'release-version',
    'rust-arch',
    'rust-anti-false-green',
    'rust-fmt',
    'web-biome',
    'web-ui-arch',
    'web-workflow',
    'web-scripts-test',
    'firmware-static',
    'rust-heavy',
    'api-dto',
    'firmware-interop',
    'ios-check',
    'web-heavy',
    'firmware-heavy',
    'site-verify',
    'site-e2e',
    'studio-e2e-fast',
  ]) {
    assert.equal(
      allGroups.filter((g) => g.id === requiredId).length,
      1,
      `pre-release 计划必须且仅包含 1 次 ${requiredId}`,
    );
  }

  // 验证 5 处历史重复门禁均已彻底去重
  assert.equal(countByLabel('rulesync generate --check'), 1);
  assert.equal(countByLabel('node scripts/generate_studio_types.mjs --check'), 1);
  assert.equal(countByLabel('node scripts/verify_workflow_hygiene.mjs'), 1);
  assert.equal(countByLabel('node scripts/verify_anti_false_green.mjs'), 1);
  assert.equal(countByLabel('biome check --error-on-warnings .'), 1);
  assert.equal(
    countByLabel('biome check --error-on-warnings apps/site'),
    0,
    'pre-release 中根 biome check . 已覆盖 apps/site，不应重复运行',
  );

  // iOS 双目标必须严格串行（先 sim 后 device）
  const iosGroup = plan.wave2.laneA.find((g) => g.id === 'ios-check');
  assert.equal(iosGroup?.parallelLanes, undefined);
  assert.deepEqual(
    iosGroup?.steps.map((s) => s.args.at(-1)),
    ['aarch64-apple-ios-sim', 'aarch64-apple-ios'],
  );

  // site-e2e 依赖 site-verify 且使用 --skip-build；studio-e2e-fast 在第 3 阶段且使用 --no-screenshots --skip-build
  const siteE2e = plan.wave2.laneB.find((g) => g.id === 'site-e2e');
  assert.deepEqual(siteE2e?.dependsOn, ['site-verify']);
  assert.ok(siteE2e?.steps?.[0]?.args.includes('--skip-build'));

  const studioE2e = plan.wave3.find((g) => g.id === 'studio-e2e-fast');
  assert.ok(studioE2e?.steps?.[0]?.args.includes('--no-screenshots'));
  assert.ok(studioE2e?.steps?.[0]?.args.includes('--skip-build'));
});

test('buildVerificationPlan (--only site & --profile test-fast & --skip): 精确过滤与独立完备性', () => {
  const siteOnly = buildVerificationPlan({ onlyGroups: ['site'], cpuCount: 10 });
  assert.equal(siteOnly.wave1.length, 1);
  assert.equal(siteOnly.wave1[0].id, 'site-verify');
  assert.equal(siteOnly.wave1[0].parallelLanes.length, 4);
  assert.ok(
    siteOnly.wave1[0].steps.some((s) => s.label === 'biome check --error-on-warnings apps/site'),
    '单独运行 --only site 时必须包含 apps/site Biome 校验',
  );
  assert.equal(siteOnly.wave2.laneA.length, 0);
  assert.equal(siteOnly.wave2.laneB.length, 0);

  const testFast = buildVerificationPlan({ profile: 'test-fast', cpuCount: 10 });
  assert.deepEqual(
    testFast.wave1.map((g) => g.id),
    ['web-scripts-test'],
  );
  assert.deepEqual(
    testFast.wave2.laneA.map((g) => g.id),
    ['rust-test-fast'],
  );
  assert.deepEqual(
    testFast.wave2.laneB.map((g) => g.id),
    ['web-test-fast', 'firmware-test-fast'],
  );
  assert.equal(testFast.budgets.rustBudget + testFast.budgets.webBudget, 10);

  const skipped = buildVerificationPlan({
    onlyGroups: ['all'],
    skipGroups: ['firmware', 'spec'],
    cpuCount: 10,
  });
  const skippedIds = collectAllGroups(skipped).map((g) => g.id);
  assert.equal(skippedIds.includes('firmware-static'), false);
  assert.equal(skippedIds.includes('firmware-heavy'), false);
  assert.equal(skippedIds.includes('firmware-interop'), false);
  assert.equal(skippedIds.includes('spec-doctor'), false);
});

test('executeVerificationPlan: Wave 1 失败阻断 Wave 2/3；Lane A 依赖失败跳过下游但不阻断独立 Lane B', async () => {
  const plan = {
    profile: 'pre-release',
    wave1: [{ id: 'w1-ok', label: 'w1-ok' }],
    wave2: {
      laneA: [
        { id: 'rust-heavy', label: 'rust-heavy' },
        { id: 'api-dto', label: 'api-dto', dependsOn: ['rust-heavy'] },
      ],
      laneB: [
        { id: 'web-heavy', label: 'web-heavy' },
        { id: 'site-verify', label: 'site-verify' },
        { id: 'site-e2e', label: 'site-e2e', dependsOn: ['site-verify'] },
      ],
    },
    wave3: [{ id: 'studio-e2e-fast', label: 'studio-e2e-fast' }],
  };

  const executed = [];
  const results = await executeVerificationPlan(plan, async (group) => {
    executed.push(group.id);
    if (group.id === 'rust-heavy') {
      return {
        id: group.id,
        label: group.label,
        ok: false,
        failedStep: 'clippy',
        code: 1,
        durationSec: 0.1,
      };
    }
    return { id: group.id, label: group.label, ok: true, durationSec: 0.05 };
  });

  assert.deepEqual(executed, ['w1-ok', 'rust-heavy', 'web-heavy', 'site-verify', 'site-e2e']);
  const byId = Object.fromEntries(results.map((r) => [r.id, r]));
  assert.equal(byId['api-dto'].skipped, true);
  assert.equal(byId['studio-e2e-fast'].skipped, true);
  assert.equal(byId['site-e2e'].ok, true);

  // 第 1 阶段失败时应直接跳过第 2、3 阶段
  const w1FailExecuted = [];
  const w1FailResults = await executeVerificationPlan(plan, async (group) => {
    w1FailExecuted.push(group.id);
    return {
      id: group.id,
      label: group.label,
      ok: false,
      failedStep: 'biome',
      code: 1,
      durationSec: 0.1,
    };
  });
  assert.deepEqual(w1FailExecuted, ['w1-ok']);
  assert.equal(w1FailResults.filter((r) => r.skipped).length, 6);
});

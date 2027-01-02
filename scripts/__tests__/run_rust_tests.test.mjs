#!/usr/bin/env node
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildLibtestArgs,
  computeBudgetPlan,
  parseCargoTestArtifacts,
  parseCliArgs,
  parseTestSummaryCounts,
  sortTasksByLpt,
} from '../run_rust_tests.mjs';

test('computeBudgetPlan: 严格满足 workers * threadsPerBin <= budget <= cpuCount 约束', () => {
  const cases = [
    { req: undefined, cpu: 10, expWorkers: 4, expThreads: 2, expBudget: 10 },
    { req: 8, cpu: 10, expWorkers: 4, expThreads: 2, expBudget: 8 },
    { req: 6, cpu: 10, expWorkers: 3, expThreads: 2, expBudget: 6 },
    { req: 5, cpu: 10, expWorkers: 2, expThreads: 2, expBudget: 5 },
    { req: 4, cpu: 10, expWorkers: 2, expThreads: 2, expBudget: 4 },
    { req: 3, cpu: 10, expWorkers: 2, expThreads: 1, expBudget: 3 },
    { req: 2, cpu: 10, expWorkers: 2, expThreads: 1, expBudget: 2 },
    { req: 1, cpu: 10, expWorkers: 1, expThreads: 1, expBudget: 1 },
    // 超过物理核数必须被钳制到 cpuCount
    { req: 32, cpu: 10, expWorkers: 4, expThreads: 2, expBudget: 10 },
    { req: 16, cpu: 16, expWorkers: 4, expThreads: 4, expBudget: 16 },
  ];

  for (const c of cases) {
    const plan = computeBudgetPlan(c.req, c.cpu);
    assert.equal(plan.budget, c.expBudget);
    assert.equal(plan.workers, c.expWorkers);
    assert.equal(plan.threadsPerBin, c.expThreads);
    assert.equal(plan.maxActiveThreads, plan.workers * plan.threadsPerBin);
    assert.ok(
      plan.maxActiveThreads <= plan.budget,
      `active=${plan.maxActiveThreads} 超过 budget=${plan.budget}`,
    );
    assert.ok(plan.budget <= c.cpu, `budget=${plan.budget} 超过 cpu=${c.cpu}`);
  }

  assert.throws(() => computeBudgetPlan(0, 10), /非法 CPU 预算值/);
  assert.throws(() => computeBudgetPlan(-2, 10), /非法 CPU 预算值/);
});

test('sortTasksByLpt: 重型测试二进制与 doc-tests 优先入队且同权重确定性排序', () => {
  const input = [
    { targetName: 'zeta_small', executable: '/tmp/zeta' },
    { targetName: 'mm3a-core', executable: '/tmp/mm3a_core' },
    { targetName: 'alpha_small', executable: '/tmp/alpha' },
    { targetName: 'uds_concurrent_integration', executable: '/tmp/uds' },
    { targetName: 'mm3a_studio_lib', executable: '/tmp/studio' },
    { targetName: 'mm3a-fot', executable: '/tmp/mm3a_fot' },
    { targetName: 'daemon_cross_process', executable: '/tmp/daemon' },
    { targetName: '__doc_tests__', executable: undefined },
  ];

  const ordered = sortTasksByLpt(input);
  assert.deepEqual(
    ordered.map((item) => item.targetName),
    [
      'mm3a_studio_lib',
      'daemon_cross_process',
      'uds_concurrent_integration',
      '__doc_tests__',
      'mm3a-fot',
      'mm3a-core',
      'alpha_small',
      'zeta_small',
    ],
  );
});

test('parseCargoTestArtifacts: 精确提取去重测试可执行文件并忽略非测试产物', () => {
  const sampleJsonl = [
    'not json',
    JSON.stringify({
      reason: 'compiler-artifact',
      package_id: 'path+file:///repo/crates/mm3a-cli#0.1.0',
      manifest_path: '/repo/crates/mm3a-cli/Cargo.toml',
      target: { name: 'mm3a-cli', kind: ['bin'] },
      profile: { test: false },
      executable: '/repo/target/debug/mm3a-cli',
    }),
    JSON.stringify({
      reason: 'compiler-artifact',
      package_id: 'path+file:///repo/crates/mm3a-fot#0.1.0',
      manifest_path: '/repo/crates/mm3a-fot/Cargo.toml',
      target: { name: 'mm3a_fot', kind: ['lib'] },
      profile: { test: true },
      executable: '/repo/target/debug/deps/mm3a_fot-abc123',
    }),
    JSON.stringify({
      reason: 'compiler-artifact',
      package_id: 'path+file:///repo/crates/mm3a-fot#0.1.0',
      manifest_path: '/repo/crates/mm3a-fot/Cargo.toml',
      target: { name: 'mm3a_fot', kind: ['lib'] },
      profile: { test: true },
      executable: '/repo/target/debug/deps/mm3a_fot-abc123',
    }),
    JSON.stringify({
      reason: 'compiler-message',
      message: { rendered: 'warning: sample\n' },
    }),
  ].join('\n');

  const { binaries, renderedMessages } = parseCargoTestArtifacts(sampleJsonl);
  assert.equal(binaries.length, 1);
  assert.equal(binaries[0].targetName, 'mm3a_fot');
  assert.equal(binaries[0].manifestDir, '/repo/crates/mm3a-fot');
  assert.deepEqual(renderedMessages, ['warning: sample\n']);
});

test('parseCliArgs 与 buildLibtestArgs: 正确解析 --budget / --crate / 透传过滤参数与环境变量', () => {
  const opts = parseCliArgs(
    ['--budget', '6', '--crate', 'mm3a-fot', '--no-doc', 'ota_gate', '--', '--nocapture'],
    { MM3A_NO_NEXTEST: '1' },
  );
  assert.equal(opts.requestedBudget, 6);
  assert.deepEqual(opts.crates, ['mm3a-fot']);
  assert.equal(opts.noDoc, true);
  assert.equal(opts.noNextest, true);
  assert.deepEqual(opts.filterArgs, ['ota_gate', '--nocapture']);

  assert.deepEqual(buildLibtestArgs(['ota_gate'], 2), ['--test-threads', '2', 'ota_gate']);
  assert.deepEqual(buildLibtestArgs(['--test-threads=1', 'ota_gate'], 2), [
    '--test-threads=1',
    'ota_gate',
  ]);
});

test('parseTestSummaryCounts: 累加多段 libtest/rustdoc 输出统计', () => {
  const out = [
    'test result: ok. 12 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out;',
    'test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;',
  ].join('\n');
  assert.deepEqual(parseTestSummaryCounts(out), { passed: 15, failed: 0, ignored: 1 });
});

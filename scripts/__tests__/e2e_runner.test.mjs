#!/usr/bin/env node
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildChromeLaunchArgs,
  CANONICAL_SUITE_ORDER,
  DEFAULT_E2E_CONCURRENCY,
  LPT_SUITE_ORDER,
  parseArgs,
  runWithConcurrency,
  selectScheduledSuites,
} from '../e2e/runner.mjs';

test('parseArgs handles defaults, concurrency, software-gl, env overrides and validation', () => {
  const defaults = parseArgs([], {});
  assert.equal(defaults.concurrency, DEFAULT_E2E_CONCURRENCY);
  assert.equal(defaults.softwareGl, false);
  assert.equal(defaults.onlySuites, null);

  const envControlled = parseArgs([], {
    MM3A_E2E_CONCURRENCY: '2',
    MM3A_E2E_SOFTWARE_GL: '1',
  });
  assert.equal(envControlled.concurrency, 2);
  assert.equal(envControlled.softwareGl, true);

  const cliOverrides = parseArgs(
    ['--concurrency', '1', '--software-gl', '--only', 'peq,settings', '--no-screenshots'],
    { MM3A_E2E_CONCURRENCY: '6' },
  );
  assert.equal(cliOverrides.concurrency, 1);
  assert.equal(cliOverrides.softwareGl, true);
  assert.equal(cliOverrides.saveScreenshots, false);
  assert.deepEqual([...cliOverrides.onlySuites], ['peq', 'settings']);

  const eqForm = parseArgs(['--concurrency=3', '--only=feature'], {});
  assert.equal(eqForm.concurrency, 3);
  assert.deepEqual([...eqForm.onlySuites], ['feature']);

  assert.throws(() => parseArgs(['--concurrency', '0'], {}), /必须为 1 到 8 之间的整数/);
  assert.throws(() => parseArgs(['--concurrency=9'], {}), /必须为 1 到 8 之间的整数/);
  assert.throws(() => parseArgs(['--concurrency=2.5'], {}), /必须为 1 到 8 之间的整数/);
  assert.throws(() => parseArgs(['--only', 'nonexistent'], {}), /未知套件名/);
});

test('buildChromeLaunchArgs enables ANGLE Metal on macOS and SwiftShader elsewhere or with --software-gl', () => {
  const macDefault = buildChromeLaunchArgs({
    cdpPort: 9222,
    userDataDir: '/tmp/profile',
    platform: 'darwin',
    softwareGl: false,
  });
  assert.ok(macDefault.includes('--use-gl=angle'));
  assert.ok(macDefault.includes('--use-angle=metal'));
  assert.ok(!macDefault.includes('--use-angle=swiftshader'));
  assert.ok(!macDefault.includes('--enable-unsafe-swiftshader'));
  assert.ok(macDefault.includes('--disable-background-timer-throttling'));
  assert.ok(macDefault.includes('--disable-backgrounding-occluded-windows'));
  assert.ok(macDefault.includes('--disable-renderer-backgrounding'));

  const macSoftwareGl = buildChromeLaunchArgs({
    cdpPort: 9222,
    userDataDir: '/tmp/profile',
    platform: 'darwin',
    softwareGl: true,
  });
  assert.ok(macSoftwareGl.includes('--use-angle=swiftshader'));
  assert.ok(macSoftwareGl.includes('--enable-unsafe-swiftshader'));
  assert.ok(!macSoftwareGl.includes('--use-angle=metal'));

  for (const platform of ['linux', 'win32']) {
    const args = buildChromeLaunchArgs({
      cdpPort: 9222,
      userDataDir: '/tmp/profile',
      platform,
      softwareGl: false,
    });
    assert.ok(args.includes('--use-angle=swiftshader'));
    assert.ok(args.includes('--enable-unsafe-swiftshader'));
    assert.ok(!args.includes('--use-angle=metal'));
  }
});

test('selectScheduledSuites preserves LPT order and covers canonical suites exactly', () => {
  assert.deepEqual([...LPT_SUITE_ORDER].sort(), [...CANONICAL_SUITE_ORDER].sort());
  assert.deepEqual(selectScheduledSuites(null), [
    'settings',
    'feature',
    'popover',
    'ota',
    'journeys',
    'main',
    'touch',
    'peq',
  ]);
  assert.deepEqual(selectScheduledSuites(new Set(['peq', 'settings', 'main'])), [
    'settings',
    'main',
    'peq',
  ]);
});

test('runWithConcurrency bounds in-flight workers and returns outcomes for every item', async () => {
  let active = 0;
  let peak = 0;
  const items = ['a', 'b', 'c', 'd', 'e', 'f'];
  const outcomes = await runWithConcurrency(items, 2, async (item) => {
    active += 1;
    peak = Math.max(peak, active);
    await new Promise((resolve) => setTimeout(resolve, 15));
    active -= 1;
    return `${item}:ok`;
  });

  assert.equal(peak, 2);
  assert.equal(outcomes.size, items.length);
  for (const item of items) {
    assert.equal(outcomes.get(item), `${item}:ok`);
  }
});

#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  computeStructuredDiff,
  createDevBridgeMiddleware,
  createStudioDevDebugPlugin,
  DEV_LAB_SCENARIO_PRESETS,
  redactSensitive,
  scrubSensitiveText,
} from '../../apps/studio/vite-dev-debug.ts';
import {
  buildScenarioUrl,
  computeJsonDiff,
  parseCliArgs,
  parseViewport,
  redactSensitivePayload,
  resolveScenarioInput,
  runDiffSnapshot,
  runInspectStorage,
  runInvariants,
  runScenario,
  runTail,
  runTrigger,
  SCENARIOS,
} from '../studio-debug.mjs';
import { checkDistPurity, FORBIDDEN_TOKENS } from '../verify_dist_purity.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const CLI_PATH = path.resolve(__dirname, '../studio-debug.mjs');

async function withBridgeServer(options, fn) {
  const middleware = createDevBridgeMiddleware(options);
  const server = http.createServer((req, res) => {
    middleware(req, res, () => {
      res.statusCode = 404;
      res.setHeader('Content-Type', 'application/json; charset=utf-8');
      res.end(JSON.stringify({ ok: false, error: { code: 'FALLTHROUGH', message: 'not bridge' } }));
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const baseUrl = `http://127.0.0.1:${server.address().port}`;
  try {
    await fn(baseUrl);
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
}

function runCliAsync(args) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [CLI_PATH, ...args], {
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let stdout = '';
    let stderr = '';
    child.stdout.setEncoding('utf8');
    child.stderr.setEncoding('utf8');
    child.stdout.on('data', (chunk) => {
      stdout += chunk;
    });
    child.stderr.on('data', (chunk) => {
      stderr += chunk;
    });
    child.on('error', reject);
    child.on('close', (code) => resolve({ status: code ?? 1, stdout, stderr }));
  });
}

async function fetchJson(url, init) {
  const res = await fetch(url, init);
  return { status: res.status, body: await res.json() };
}

function postJson(url, body) {
  return fetchJson(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
}

test('vite-dev-debug plugin is serve-only and enforces loopback/origin checks', async () => {
  const plugin = createStudioDevDebugPlugin();
  assert.equal(plugin.name, 'mm3a-studio-dev-debug');
  assert.equal(plugin.apply, 'serve');
  assert.equal(typeof plugin.configureServer, 'function');

  const middleware = createDevBridgeMiddleware({});
  const runSynthetic = (remoteAddress) =>
    new Promise((resolve) => {
      const req = {
        method: 'GET',
        url: '/__mm3a_dev/health',
        headers: { host: '127.0.0.1:1420' },
        socket: { remoteAddress },
      };
      const res = {
        statusCode: 200,
        headersSent: false,
        setHeader() {},
        end(body) {
          this.headersSent = true;
          resolve({ status: this.statusCode, body: JSON.parse(String(body)) });
        },
      };
      middleware(req, res, () => resolve({ status: 404, body: {} }));
    });

  assert.equal((await runSynthetic('192.168.1.42')).status, 403);
  assert.equal((await runSynthetic(undefined)).status, 403);
  assert.equal((await runSynthetic('::1')).status, 200);

  await withBridgeServer({}, async (baseUrl) => {
    for (const origin of ['https://evil.example', 'http://127.0.0.1:9999', 'null']) {
      const res = await fetchJson(`${baseUrl}/__mm3a_dev/health`, {
        headers: { Origin: origin },
      });
      assert.equal(res.status, 403);
      assert.equal(res.body.error.code, 'FORBIDDEN_ORIGIN');
    }
    const ok = await fetchJson(`${baseUrl}/__mm3a_dev/health`, { headers: { Origin: baseUrl } });
    assert.equal(ok.status, 200);
    assert.equal(ok.body.ok, true);
  });
});

test('Node redaction and structured JSON diff scrub secrets and handle circular refs', () => {
  const payload = {
    secret: 's1',
    cookie: 'sid=abc',
    'set-cookie': 'sid=xyz; HttpOnly',
    otp: '654321',
    pin: '8848',
    passwd: 'legacy-password',
    apiKey: 'sk-ant-api03-SECRETVALUE123456',
    openaiApiKey: 'sk-proj-OpenAiSecret987654',
    token: 'tok-live-abcdef',
    password: 'my-secret-password',
    note: 'Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig sk-ant-xyz987654321',
    nested: {
      Authorization: 'Bearer abc',
      smsCode: '445566',
      message: 'AIzaSyAbCdEfGhIjKlMnOpQrStUvWxYz ghp_1234567890abcdef',
      statusCode: 200,
      btCodecCode: 4,
      safe: 'ok',
    },
    list: [{ accessToken: 'a1', errorCode: 'HID_COLLISION' }],
  };
  payload.self = payload;

  for (const fn of [redactSensitive, redactSensitivePayload]) {
    const out = fn(payload);
    const serialized = JSON.stringify(out);
    assert.equal(out.secret, '[REDACTED]');
    assert.equal(out.apiKey, '[REDACTED]');
    assert.equal(out.openaiApiKey, '[REDACTED]');
    assert.equal(out.nested.statusCode, 200);
    assert.equal(out.nested.btCodecCode, 4);
    assert.equal(out.nested.safe, 'ok');
    assert.equal(out.list[0].accessToken, '[REDACTED]');
    assert.equal(out.list[0].errorCode, 'HID_COLLISION');
    assert.equal(out.self, '[CIRCULAR]');
    for (const leak of ['sk-ant-', 'sk-proj-', 'AIzaSy', 'Bearer ', 'ghp_', 'my-secret-password']) {
      assert.ok(!serialized.includes(leak), `must not leak ${leak}`);
    }
  }
  assert.equal(
    scrubSensitiveText('Authorization: Bearer topSecret123456'),
    'Authorization: [REDACTED]',
  );

  const before = {
    track: 'Stock125',
    peqBandCount: 8,
    bands: [0, 1, 2],
    obsoleteFlag: true,
    apiKey: 'sk-ant-beforeSecret123456',
  };
  const after = {
    track: 'V2Full',
    peqBandCount: 18,
    bands: [0, 9, 2, 3],
    note: 'AIzaSyAfterSecretKey999999',
    apiKey: 'sk-ant-afterSecret789012',
  };
  for (const diffFn of [computeStructuredDiff, computeJsonDiff]) {
    const diff = diffFn(before, after);
    assert.equal(diff.truncated, false);
    assert.ok(diff.changedPaths.includes('track'));
    assert.ok(diff.changedPaths.includes('bands[1]'));
    assert.ok(diff.changedPaths.includes('obsoleteFlag'));
    assert.ok(!diff.changedPaths.includes('apiKey'));
    const text = JSON.stringify(diff);
    assert.ok(!text.includes('sk-ant-') && !text.includes('AIzaSy'));
    const capped = diffFn(before, after, { maxEntries: 2 });
    assert.equal(capped.truncated, true);
    assert.equal(capped.totalChanges, 2);
  }
});

test('dev bridge handles ingest, ring cap, filters, contract, clear, and error guards', async () => {
  await withBridgeServer({ maxEvents: 3, maxBodyBytes: 4096 }, async (baseUrl) => {
    assert.equal((await fetchJson(`${baseUrl}/not-bridge`)).status, 404);
    const h0 = await fetchJson(`${baseUrl}/__mm3a_dev/health`);
    assert.equal(h0.body.service, 'mm3a-studio-dev-bridge');

    const i1 = await postJson(`${baseUrl}/__mm3a_dev/ingest`, {
      windowKind: 'main',
      state: { scenario: 'v2-full', token: 'secret-state-token' },
      events: [
        { kind: 'ipc', data: { cmd: 'get_snapshot', authorization: 'Bearer x' } },
        { kind: 'error', data: { message: 'boom', secret: 'top-secret' } },
      ],
    });
    assert.deepEqual(i1.body, { ok: true, accepted: 2 });
    await postJson(`${baseUrl}/__mm3a_dev/ingest`, {
      windowKind: 'popover',
      state: { scenario: 'stock-125' },
      events: [
        { kind: 'console', data: { line: 'hello' } },
        { kind: 'event', data: { name: 'snapshot', code: '9999' } },
      ],
    });

    const allEvents = await fetchJson(`${baseUrl}/__mm3a_dev/events`);
    assert.deepEqual(
      allEvents.body.events.map((e) => e.seq),
      [2, 3, 4],
    );
    assert.equal(allEvents.body.events[0].data.secret, '[REDACTED]');
    assert.equal(allEvents.body.events[2].data.code, '[REDACTED]');

    const popoverEv = await fetchJson(`${baseUrl}/__mm3a_dev/events?window=popover&since=3`);
    assert.equal(popoverEv.body.total, 1);
    assert.equal(popoverEv.body.events[0].seq, 4);

    const stateAll = await fetchJson(`${baseUrl}/__mm3a_dev/state`);
    assert.equal(stateAll.body.states.main.state.token, '[REDACTED]');
    assert.equal((await fetchJson(`${baseUrl}/__mm3a_dev/contract`)).body.ok, true);
    assert.deepEqual((await fetchJson(`${baseUrl}/__mm3a_dev/clear`, { method: 'POST' })).body, {
      ok: true,
    });
    assert.equal((await fetchJson(`${baseUrl}/__mm3a_dev/events`)).body.total, 0);
  });

  await withBridgeServer({ maxBodyBytes: 64 }, async (baseUrl) => {
    const big = await postJson(`${baseUrl}/__mm3a_dev/ingest`, {
      windowKind: 'main',
      state: { pad: 'x'.repeat(200) },
    });
    assert.equal(big.status, 413);
    assert.equal(big.body.error.code, 'PAYLOAD_TOO_LARGE');

    const badWin = await postJson(`${baseUrl}/__mm3a_dev/ingest`, { windowKind: 'other' });
    assert.equal(badWin.status, 400);
    assert.equal(badWin.body.error.code, 'INVALID_WINDOW');

    const wrongMethod = await fetchJson(`${baseUrl}/__mm3a_dev/health`, { method: 'POST' });
    assert.equal(wrongMethod.status, 405);
  });
});

test('studio-debug CLI parses args, builds URLs, lists scenarios, and talks to dev bridge', async () => {
  assert.equal(SCENARIOS.length, 11);
  assert.ok(DEV_LAB_SCENARIO_PRESETS['v2full-18band']);
  assert.ok(DEV_LAB_SCENARIO_PRESETS['ota-hold-5s']);

  const parsed = parseCliArgs([
    'inspect',
    '--window',
    'popover',
    '--scenario=ota-post-commit-hold',
    '--locale',
    'en-US',
    '--viewport',
    '360x520',
    '--fail-on-error',
  ]);
  assert.equal(parsed.command, 'inspect');
  assert.equal(parsed.options.scenario, 'ota-post-commit-hold');
  assert.deepEqual(parseViewport(undefined, 'main'), { width: 1220, height: 780 });
  assert.deepEqual(parseViewport('920x620', 'main'), { width: 920, height: 620 });

  const trayUrl = new URL(
    buildScenarioUrl('http://127.0.0.1:1420', { window: 'popover', scenario: 'stock-125' }),
  );
  assert.equal(trayUrl.pathname, '/tray.html');
  assert.equal(trayUrl.searchParams.get('scenario'), 'stock-125');
  assert.equal(resolveScenarioInput('christmas-egg').preset, 'christmas-egg');
  assert.deepEqual(resolveScenarioInput('{"track":"V2Full","peqBandCount":18}').scenario, {
    track: 'V2Full',
    peqBandCount: 18,
  });

  const cliList = spawnSync(process.execPath, [CLI_PATH, 'scenarios'], { encoding: 'utf8' });
  assert.equal(cliList.status, 0);
  assert.equal(JSON.parse(cliList.stdout).scenarios.length, 11);

  const cliErr = spawnSync(
    process.execPath,
    [CLI_PATH, 'tail', '--url', 'http://127.0.0.1:1', '--mode', 'health'],
    { encoding: 'utf8' },
  );
  assert.notEqual(cliErr.status, 0);
  assert.equal(JSON.parse(cliErr.stdout).error.code, 'DEV_BRIDGE_UNREACHABLE');

  await withBridgeServer({}, async (baseUrl) => {
    const emptyDiff = await fetchJson(`${baseUrl}/__mm3a_debug/diff-snapshot`);
    assert.equal(emptyDiff.body.hasPrevious, false);

    const s1 = await runScenario({ url: baseUrl, target: 'v2full-18band' });
    assert.equal(s1.exitCode, 0);
    assert.equal(s1.payload.scenario.peqBandCount, 18);

    const s2 = await runScenario({ url: baseUrl, target: 'ota-hold-5s' });
    assert.equal(s2.exitCode, 0);
    assert.equal(s2.payload.scenario.otaDryRunPhase, 'post_commit_hold');

    const diff = await runDiffSnapshot({ url: baseUrl, window: 'main' });
    assert.equal(diff.exitCode, 0);
    assert.ok(diff.payload.diff.changedPaths.includes('otaDryRunPhase'));

    const trig = await runTrigger({
      url: baseUrl,
      action: 'wake_reconnect',
      payload: '{"note":"Bearer leakMe123456"}',
    });
    assert.equal(trig.exitCode, 0);
    assert.equal(trig.payload.action, 'hardware_fault');
    assert.ok(!JSON.stringify(trig.payload).includes('Bearer '));

    const badTrig = await postJson(`${baseUrl}/__mm3a_debug/trigger`, {
      action: 'unknown_action_xyz',
    });
    assert.equal(badTrig.status, 400);
    assert.equal(badTrig.body.error.code, 'INVALID_TRIGGER_ACTION');

    assert.equal((await runInvariants({ url: baseUrl })).payload.status, 'PASS');

    await postJson(`${baseUrl}/__mm3a_dev/ingest`, {
      windowKind: 'main',
      state: {
        localStorageKeys: ['mm3a-studio:boot-hint', 'illegal-business-key'],
        preferences: { theme: 'sakura-sky', apiKey: 'sk-ant-storageSecret123456' },
      },
      events: [{ kind: 'error', data: { message: 'forced failure' } }],
    });

    const storage = await runInspectStorage({ url: baseUrl, mode: 'run_gc' });
    assert.equal(storage.exitCode, 0);
    assert.equal(storage.payload.storage.l2Preferences.apiKey, '[REDACTED]');

    const health = await runTail({ url: baseUrl, mode: 'health' });
    assert.equal(health.exitCode, 0);
    assert.equal((await runTail({ url: baseUrl, mode: 'events', limit: '5' })).exitCode, 0);

    const cliInvFail = await runCliAsync(['invariants', '--url', baseUrl]);
    assert.equal(cliInvFail.status, 1);
    assert.equal(JSON.parse(cliInvFail.stdout).status, 'FAIL');
    assert.ok(!cliInvFail.stdout.includes('sk-ant-') && !cliInvFail.stdout.includes('Bearer '));

    const cliDiff = await runCliAsync(['diff-snapshot', '--url', baseUrl]);
    assert.equal(cliDiff.status, 0);
    assert.equal(JSON.parse(cliDiff.stdout).ok, true);
  });
});

test('verify_dist_purity blocks debug symbols and passes clean bundle', () => {
  for (const token of [
    'DevLabDrawer',
    'dev-lab-engine',
    'devLabEngine',
    '__mm3a_debug',
    'applyScenario',
    'runRuntimeInvariants',
  ]) {
    assert.ok(FORBIDDEN_TOKENS.includes(token), `FORBIDDEN_TOKENS must include ${token}`);
  }

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm3a-dist-purity-test-'));
  try {
    fs.mkdirSync(path.join(tmpDir, 'assets'), { recursive: true });
    for (const page of ['index.html', 'tray.html', 'mascot.html']) {
      fs.writeFileSync(path.join(tmpDir, page), '<!doctype html><title>MM3A</title>');
    }
    fs.writeFileSync(
      path.join(tmpDir, 'assets', 'index.js'),
      'const leaked = ["DevLabDrawer", "dev-lab-engine", "__mm3a_debug", "applyScenario", "runRuntimeInvariants"];\n',
    );
    const dirty = checkDistPurity(tmpDir);
    assert.equal(dirty.ok, false);
    assert.equal(new Set(dirty.violations.map((v) => v.token)).size, 5);

    fs.writeFileSync(path.join(tmpDir, 'assets', 'index.js'), 'console.info("clean");\n');
    assert.equal(checkDistPurity(tmpDir).ok, true);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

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
} from '../apps/studio/vite-dev-debug.ts';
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
} from './studio-debug.mjs';
import { checkDistPurity, FORBIDDEN_TOKENS } from './verify_dist_purity.mjs';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const CLI_PATH = path.join(__dirname, 'studio-debug.mjs');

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
  const addr = server.address();
  const baseUrl = `http://127.0.0.1:${addr.port}`;
  try {
    await fn(baseUrl);
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
}

async function runCliAsync(args) {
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
    child.on('close', (code) => {
      resolve({ status: code ?? 1, stdout, stderr });
    });
  });
}

async function fetchJson(url, init) {
  const res = await fetch(url, init);
  const body = await res.json();
  return { status: res.status, body };
}

test('createStudioDevDebugPlugin is serve-only', () => {
  const plugin = createStudioDevDebugPlugin();
  assert.equal(plugin.name, 'mm3a-studio-dev-debug');
  assert.equal(plugin.apply, 'serve');
  assert.equal(typeof plugin.configureServer, 'function');
});

test('redactSensitive recursively replaces sensitive keys and handles circular refs', () => {
  const payload = {
    secret: 's1',
    cookie: 'sid=abc',
    'set-cookie': 'sid=xyz; HttpOnly',
    otp: '654321',
    pin: '8848',
    passwd: 'legacy-password',
    verifyCode: '998877',
    emailCode: '112233',
    nested: {
      password: 'p1',
      code: '123456',
      token: 't1',
      Authorization: 'Bearer abc',
      clientSecret: 'cs-1',
      userPassword: 'up-1',
      sessionToken: 'st-1',
      smsCode: '445566',
      statusCode: 200,
      btCodecCode: 4,
      safe: 'ok',
    },
    list: [{ token: 't2', accessToken: 'a1', errorCode: 'HID_COLLISION' }],
  };
  payload.self = payload;

  const redacted = redactSensitive(payload);
  assert.equal(redacted.secret, '[REDACTED]');
  assert.equal(redacted.cookie, '[REDACTED]');
  assert.equal(redacted['set-cookie'], '[REDACTED]');
  assert.equal(redacted.otp, '[REDACTED]');
  assert.equal(redacted.pin, '[REDACTED]');
  assert.equal(redacted.passwd, '[REDACTED]');
  assert.equal(redacted.verifyCode, '[REDACTED]');
  assert.equal(redacted.emailCode, '[REDACTED]');
  assert.equal(redacted.nested.password, '[REDACTED]');
  assert.equal(redacted.nested.code, '[REDACTED]');
  assert.equal(redacted.nested.token, '[REDACTED]');
  assert.equal(redacted.nested.Authorization, '[REDACTED]');
  assert.equal(redacted.nested.clientSecret, '[REDACTED]');
  assert.equal(redacted.nested.userPassword, '[REDACTED]');
  assert.equal(redacted.nested.sessionToken, '[REDACTED]');
  assert.equal(redacted.nested.smsCode, '[REDACTED]');
  assert.equal(redacted.nested.statusCode, 200);
  assert.equal(redacted.nested.btCodecCode, 4);
  assert.equal(redacted.nested.safe, 'ok');
  assert.equal(redacted.list[0].token, '[REDACTED]');
  assert.equal(redacted.list[0].accessToken, '[REDACTED]');
  assert.equal(redacted.list[0].errorCode, 'HID_COLLISION');
  assert.equal(redacted.self, '[CIRCULAR]');
});

test('dev bridge rejects non-loopback remoteAddress and cross-origin requests', async () => {
  const middleware = createDevBridgeMiddleware({});
  const runSyntheticReq = (remoteAddress, headers = {}) =>
    new Promise((resolve) => {
      const req = {
        method: 'GET',
        url: '/__mm3a_dev/health',
        headers: { host: '127.0.0.1:1420', ...headers },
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
      middleware(req, res, () => {
        resolve({ status: 404, body: { ok: false, error: { code: 'FALLTHROUGH' } } });
      });
    });

  const lanDenied = await runSyntheticReq('192.168.1.42');
  assert.equal(lanDenied.status, 403);
  assert.equal(lanDenied.body.ok, false);
  assert.equal(lanDenied.body.error.code, 'FORBIDDEN_ORIGIN');

  const missingAddrDenied = await runSyntheticReq(undefined);
  assert.equal(missingAddrDenied.status, 403);
  assert.equal(missingAddrDenied.body.error.code, 'FORBIDDEN_ORIGIN');

  const ipv6LoopbackAllowed = await runSyntheticReq('::1');
  assert.equal(ipv6LoopbackAllowed.status, 200);
  assert.equal(ipv6LoopbackAllowed.body.ok, true);

  await withBridgeServer({}, async (baseUrl) => {
    const evilOrigin = await fetchJson(`${baseUrl}/__mm3a_dev/health`, {
      headers: { Origin: 'https://evil.example' },
    });
    assert.equal(evilOrigin.status, 403);
    assert.equal(evilOrigin.body.ok, false);
    assert.equal(evilOrigin.body.error.code, 'FORBIDDEN_ORIGIN');

    const wrongPortOrigin = await fetchJson(`${baseUrl}/__mm3a_dev/health`, {
      headers: { Origin: 'http://127.0.0.1:9999' },
    });
    assert.equal(wrongPortOrigin.status, 403);
    assert.equal(wrongPortOrigin.body.error.code, 'FORBIDDEN_ORIGIN');

    const nullOrigin = await fetchJson(`${baseUrl}/__mm3a_dev/health`, {
      headers: { Origin: 'null' },
    });
    assert.equal(nullOrigin.status, 403);
    assert.equal(nullOrigin.body.error.code, 'FORBIDDEN_ORIGIN');

    const sameOriginOk = await fetchJson(`${baseUrl}/__mm3a_dev/health`, {
      headers: { Origin: baseUrl },
    });
    assert.equal(sameOriginOk.status, 200);
    assert.equal(sameOriginOk.body.ok, true);
  });
});

test('dev bridge handles health, ingest, redaction, events filter, ring cap, state, clear, and contract', async () => {
  await withBridgeServer({ maxEvents: 3, maxBodyBytes: 4096 }, async (baseUrl) => {
    const nonBridge = await fetchJson(`${baseUrl}/some-app-route`);
    assert.equal(nonBridge.status, 404);
    assert.equal(nonBridge.body.error.code, 'FALLTHROUGH');

    const health0 = await fetchJson(`${baseUrl}/__mm3a_dev/health`);
    assert.equal(health0.status, 200);
    assert.equal(health0.body.ok, true);
    assert.equal(health0.body.service, 'mm3a-studio-dev-bridge');
    assert.equal(health0.body.version, '1.0.0');
    assert.equal(typeof health0.body.uptimeMs, 'number');
    assert.deepEqual(health0.body.windows, {});

    const ingest1 = await fetchJson(`${baseUrl}/__mm3a_dev/ingest`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        windowKind: 'main',
        state: {
          scenario: 'v2-full',
          activeSection: 'console',
          token: 'secret-state-token',
        },
        events: [
          { kind: 'ipc', data: { cmd: 'get_snapshot', authorization: 'Bearer x' } },
          { kind: 'error', data: { message: 'boom', secret: 'top-secret' } },
        ],
      }),
    });
    assert.equal(ingest1.status, 200);
    assert.deepEqual(ingest1.body, { ok: true, accepted: 2 });

    const ingest2 = await fetchJson(`${baseUrl}/__mm3a_dev/ingest`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        windowKind: 'popover',
        state: { scenario: 'stock-125', view: 'tray' },
        events: [
          { kind: 'console', data: { line: 'hello' } },
          { kind: 'event', data: { name: 'snapshot', code: '9999' } },
        ],
      }),
    });
    assert.equal(ingest2.status, 200);
    assert.deepEqual(ingest2.body, { ok: true, accepted: 2 });

    // Ring buffer cap is 3, so seq 1 should be evicted and seq 2..4 remain.
    const allEvents = await fetchJson(`${baseUrl}/__mm3a_dev/events`);
    assert.equal(allEvents.status, 200);
    assert.equal(allEvents.body.total, 3);
    assert.deepEqual(
      allEvents.body.events.map((e) => e.seq),
      [2, 3, 4],
    );
    assert.equal(allEvents.body.events[0].data.secret, '[REDACTED]');
    assert.equal(allEvents.body.events[2].data.code, '[REDACTED]');

    const popoverEvents = await fetchJson(
      `${baseUrl}/__mm3a_dev/events?window=popover&since=3&limit=10`,
    );
    assert.equal(popoverEvents.status, 200);
    assert.equal(popoverEvents.body.total, 1);
    assert.equal(popoverEvents.body.events[0].kind, 'event');
    assert.equal(popoverEvents.body.events[0].seq, 4);

    const errEvents = await fetchJson(`${baseUrl}/__mm3a_dev/events?kind=error`);
    assert.equal(errEvents.status, 200);
    assert.equal(errEvents.body.total, 1);
    assert.equal(errEvents.body.events[0].windowKind, 'main');

    const stateAll = await fetchJson(`${baseUrl}/__mm3a_dev/state`);
    assert.equal(stateAll.status, 200);
    assert.equal(stateAll.body.states.main.state.token, '[REDACTED]');
    assert.equal(stateAll.body.states.popover.state.scenario, 'stock-125');

    const stateMain = await fetchJson(`${baseUrl}/__mm3a_dev/state?window=main`);
    assert.equal(stateMain.status, 200);
    assert.deepEqual(Object.keys(stateMain.body.states), ['main']);

    const health1 = await fetchJson(`${baseUrl}/__mm3a_dev/health`);
    assert.equal(health1.body.windows.main.scenario, 'v2-full');
    assert.equal(health1.body.windows.main.activeSection, 'console');
    assert.equal(health1.body.windows.main.errorCount, 1);
    assert.equal(health1.body.windows.main.traceCount, 2);
    assert.equal(health1.body.windows.popover.errorCount, 0);
    assert.equal(health1.body.windows.popover.traceCount, 2);

    const contractRes = await fetchJson(`${baseUrl}/__mm3a_dev/contract`);
    assert.equal(contractRes.status, 200);
    assert.equal(contractRes.body.ok, true);
    assert.equal(typeof contractRes.body.contract, 'object');
    assert.ok(contractRes.body.contract !== null);

    const clearRes = await fetchJson(`${baseUrl}/__mm3a_dev/clear`, { method: 'POST' });
    assert.equal(clearRes.status, 200);
    assert.deepEqual(clearRes.body, { ok: true });

    const afterClear = await fetchJson(`${baseUrl}/__mm3a_dev/events`);
    assert.equal(afterClear.body.total, 0);
    assert.deepEqual(afterClear.body.events, []);
  });
});

test('dev bridge rejects oversized payloads and invalid requests', async () => {
  await withBridgeServer({ maxBodyBytes: 64 }, async (baseUrl) => {
    const big = await fetchJson(`${baseUrl}/__mm3a_dev/ingest`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ windowKind: 'main', state: { pad: 'x'.repeat(200) } }),
    });
    assert.equal(big.status, 413);
    assert.equal(big.body.ok, false);
    assert.equal(big.body.error.code, 'PAYLOAD_TOO_LARGE');

    const badWindow = await fetchJson(`${baseUrl}/__mm3a_dev/ingest`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ windowKind: 'other' }),
    });
    assert.equal(badWindow.status, 400);
    assert.equal(badWindow.body.error.code, 'INVALID_WINDOW');

    const wrongMethod = await fetchJson(`${baseUrl}/__mm3a_dev/health`, { method: 'POST' });
    assert.equal(wrongMethod.status, 405);
    assert.equal(wrongMethod.body.error.code, 'METHOD_NOT_ALLOWED');
  });
});

test('studio-debug CLI parses options, builds URLs, and lists all 11 scenarios', () => {
  assert.equal(SCENARIOS.length, 11);
  assert.deepEqual(
    SCENARIOS.map((s) => s.id),
    [
      'v2-full',
      'stock-125',
      'v2-lite',
      'v2-debug',
      'offline',
      'linux-udev-denied',
      'community-error',
      'ota-streaming',
      'ota-post-commit-hold',
      'ota-failed',
      'hid-collision',
    ],
  );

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
    '--full-page',
  ]);
  assert.equal(parsed.command, 'inspect');
  assert.deepEqual(parsed.options, {
    window: 'popover',
    scenario: 'ota-post-commit-hold',
    locale: 'en-US',
    viewport: '360x520',
    failOnError: true,
    fullPage: true,
  });

  assert.deepEqual(parseViewport(undefined, 'main'), { width: 1220, height: 780 });
  assert.deepEqual(parseViewport(undefined, 'popover'), { width: 360, height: 520 });
  assert.deepEqual(parseViewport('920x620', 'main'), { width: 920, height: 620 });

  const mainUrl = buildScenarioUrl('http://127.0.0.1:1420', {
    window: 'main',
    scenario: 'v2-full',
    track: 'v2-full',
    locale: 'zh-CN',
    theme: 'sakura-sky',
    view: 'settings',
    latency: '120',
  });
  const parsedMain = new URL(mainUrl);
  assert.equal(parsedMain.pathname, '/');
  assert.equal(parsedMain.searchParams.get('scenario'), 'v2-full');
  assert.equal(parsedMain.searchParams.get('track'), 'v2-full');
  assert.equal(parsedMain.searchParams.get('locale'), 'zh-CN');
  assert.equal(parsedMain.searchParams.get('theme'), 'sakura-sky');
  assert.equal(parsedMain.searchParams.get('view'), 'settings');
  assert.equal(parsedMain.searchParams.get('latency'), '120');

  const trayUrl = buildScenarioUrl('http://127.0.0.1:1420', {
    window: 'popover',
    scenario: 'stock-125',
  });
  const parsedTray = new URL(trayUrl);
  assert.equal(parsedTray.pathname, '/tray.html');
  assert.equal(parsedTray.searchParams.get('scenario'), 'stock-125');

  const cliRes = spawnSync(process.execPath, [CLI_PATH, 'scenarios'], { encoding: 'utf8' });
  assert.equal(cliRes.status, 0);
  const cliJson = JSON.parse(cliRes.stdout);
  assert.equal(cliJson.ok, true);
  assert.equal(cliJson.scenarios.length, 11);
});

test('studio-debug tail communicates with dev bridge and handles failures', async () => {
  await withBridgeServer({}, async (baseUrl) => {
    await fetchJson(`${baseUrl}/__mm3a_dev/ingest`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        windowKind: 'main',
        state: { scenario: 'v2-lite', activeSection: 'automation' },
        events: [{ kind: 'ipc', data: { op: 'ping' } }],
      }),
    });

    const health = await runTail({ url: baseUrl, mode: 'health' });
    assert.equal(health.exitCode, 0);
    assert.equal(health.payload.ok, true);
    assert.equal(health.payload.windows.main.scenario, 'v2-lite');

    const events = await runTail({
      url: baseUrl,
      mode: 'events',
      window: 'main',
      kind: 'ipc',
      since: '0',
      limit: '5',
    });
    assert.equal(events.exitCode, 0);
    assert.equal(events.payload.total, 1);

    const state = await runTail({ url: baseUrl, mode: 'state', window: 'main' });
    assert.equal(state.exitCode, 0);
    assert.equal(state.payload.states.main.state.activeSection, 'automation');

    const clear = await runTail({ url: baseUrl, mode: 'clear' });
    assert.equal(clear.exitCode, 0);
    assert.deepEqual(clear.payload, { ok: true });
  });

  const cliErr = spawnSync(
    process.execPath,
    [CLI_PATH, 'tail', '--url', 'http://127.0.0.1:1', '--mode', 'health'],
    {
      encoding: 'utf8',
    },
  );
  assert.notEqual(cliErr.status, 0);
  const errJson = JSON.parse(cliErr.stdout);
  assert.equal(errJson.ok, false);
  assert.equal(errJson.error.code, 'DEV_BRIDGE_UNREACHABLE');
});

test('strong redaction blocks apiKey, token, password, Bearer, sk-ant-*, sk-proj-*, and AIzaSy* everywhere', () => {
  const dirty = {
    apiKey: 'sk-ant-api03-SECRETVALUE123456',
    openaiApiKey: 'sk-proj-OpenAiSecret987654',
    token: 'tok-live-abcdef',
    password: 'my-secret-password',
    note: 'Header was Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig and key sk-ant-xyz987654321',
    nested: {
      message: 'Google key AIzaSyAbCdEfGhIjKlMnOpQrStUvWxYz and token ghp_1234567890abcdef',
      statusCode: 200,
      btCodecCode: 4,
    },
    logs: ['auth=Bearer secret_token_42', 'safe line'],
  };

  for (const fn of [redactSensitive, redactSensitivePayload]) {
    const out = fn(dirty);
    const serialized = JSON.stringify(out);
    assert.equal(out.apiKey, '[REDACTED]');
    assert.equal(out.openaiApiKey, '[REDACTED]');
    assert.equal(out.token, '[REDACTED]');
    assert.equal(out.password, '[REDACTED]');
    assert.equal(out.nested.statusCode, 200);
    assert.equal(out.nested.btCodecCode, 4);
    assert.equal(out.logs[1], 'safe line');
    assert.ok(!serialized.includes('sk-ant-'), 'must not leak sk-ant-*');
    assert.ok(!serialized.includes('sk-proj-'), 'must not leak sk-proj-*');
    assert.ok(!serialized.includes('AIzaSy'), 'must not leak AIzaSy*');
    assert.ok(!serialized.includes('Bearer '), 'must not leak Bearer *');
    assert.ok(!serialized.includes('ghp_'), 'must not leak ghp_*');
    assert.ok(!serialized.includes('my-secret-password'), 'must not leak password value');
  }

  assert.equal(
    scrubSensitiveText('Authorization: Bearer topSecret123456'),
    'Authorization: [REDACTED]',
  );
});

test('structured JSON diff handles nested objects, arrays, truncation, and redacts secrets', () => {
  const before = {
    track: 'Stock125',
    peqBandCount: 8,
    platform: { os: 'macos', isMobile: false },
    bands: [0, 1, 2],
    obsoleteFlag: true,
    apiKey: 'sk-ant-beforeSecret123456',
  };
  const after = {
    track: 'V2Full',
    peqBandCount: 18,
    platform: { os: 'ios', isMobile: true, supportsBle: true },
    bands: [0, 9, 2, 3],
    note: 'AIzaSyAfterSecretKey999999',
    apiKey: 'sk-ant-afterSecret789012',
  };

  for (const diffFn of [computeStructuredDiff, computeJsonDiff]) {
    const diff = diffFn(before, after);
    assert.equal(diff.truncated, false);
    assert.ok(diff.changedPaths.includes('track'));
    assert.ok(diff.changedPaths.includes('peqBandCount'));
    assert.ok(diff.changedPaths.includes('platform.os'));
    assert.ok(diff.changedPaths.includes('platform.isMobile'));
    assert.ok(diff.changedPaths.includes('platform.supportsBle'));
    assert.ok(diff.changedPaths.includes('bands[1]'));
    assert.ok(diff.changedPaths.includes('bands[3]'));
    assert.ok(diff.changedPaths.includes('obsoleteFlag'));
    assert.ok(diff.changedPaths.includes('note'));
    assert.ok(!diff.changedPaths.includes('apiKey'));

    const removed = diff.entries.find((e) => e.path === 'obsoleteFlag');
    assert.equal(removed?.kind, 'removed');
    assert.equal(removed?.before, true);

    const added = diff.entries.find((e) => e.path === 'platform.supportsBle');
    assert.equal(added?.kind, 'added');
    assert.equal(added?.after, true);

    const serialized = JSON.stringify(diff);
    assert.ok(!serialized.includes('sk-ant-'));
    assert.ok(!serialized.includes('AIzaSy'));

    const capped = diffFn(before, after, { maxEntries: 2 });
    assert.equal(capped.truncated, true);
    assert.equal(capped.totalChanges, 2);
  }
});

test('dev debug endpoints support scenario, trigger, invariants, diff-snapshot, and redaction', async () => {
  await withBridgeServer({}, async (baseUrl) => {
    const emptyDiff = await fetchJson(`${baseUrl}/__mm3a_debug/diff-snapshot`);
    assert.equal(emptyDiff.status, 200);
    assert.equal(emptyDiff.body.hasPrevious, false);
    assert.equal(emptyDiff.body.hasLatest, false);

    const scen1 = await fetchJson(`${baseUrl}/__mm3a_debug/scenario`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ preset: 'v2full-18band' }),
    });
    assert.equal(scen1.status, 200);
    assert.equal(scen1.body.ok, true);
    assert.equal(scen1.body.preset, 'v2full-18band');
    assert.equal(scen1.body.scenario.peqBandCount, 18);
    assert.ok(scen1.body.changedFields.includes('peqBandCount'));

    const scen2 = await fetchJson(`${baseUrl}/__mm3a_debug/scenario`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        preset: 'ios-mobile',
        scenario: {
          apiKey: 'sk-ant-secret999999',
          note: 'Bearer super_secret_token_99',
        },
      }),
    });
    assert.equal(scen2.status, 200);
    assert.equal(scen2.body.preset, 'ios-mobile');
    assert.equal(scen2.body.after.platformOverride, 'ios-mobile');
    assert.ok(scen2.body.changedFields.includes('transportMode'));
    const scen2Text = JSON.stringify(scen2.body);
    assert.ok(!scen2Text.includes('sk-ant-'));
    assert.ok(!scen2Text.includes('Bearer '));

    const diffRes = await fetchJson(`${baseUrl}/__mm3a_debug/diff-snapshot?window=main`);
    assert.equal(diffRes.status, 200);
    assert.equal(diffRes.body.hasPrevious, true);
    assert.equal(diffRes.body.hasLatest, true);
    assert.ok(diffRes.body.diff.changedPaths.includes('transportMode'));
    assert.ok(diffRes.body.diff.changedPaths.includes('platformOverride'));

    const trigRes = await fetchJson(`${baseUrl}/__mm3a_debug/trigger`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        action: 'festival_drop',
        payload: {
          festivalId: 'christmas',
          count: 6,
          token: 'AIzaSyTriggerLeak123456',
        },
      }),
    });
    assert.equal(trigRes.status, 200);
    assert.equal(trigRes.body.ok, true);
    assert.equal(trigRes.body.action, 'festival_drop');
    assert.equal(trigRes.body.payload.token, '[REDACTED]');
    assert.ok(!JSON.stringify(trigRes.body).includes('AIzaSy'));

    const badTrig = await fetchJson(`${baseUrl}/__mm3a_debug/trigger`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ action: 'unknown_action_xyz' }),
    });
    assert.equal(badTrig.status, 400);
    assert.equal(badTrig.body.error.code, 'INVALID_TRIGGER_ACTION');

    const invClean = await fetchJson(`${baseUrl}/__mm3a_debug/invariants`);
    assert.equal(invClean.status, 200);
    assert.equal(invClean.body.ok, true);
    assert.equal(invClean.body.status, 'PASS');
    assert.equal(invClean.body.failCount, 0);

    // Inject an error event + disallowed localStorage key and verify invariants FAIL.
    await fetchJson(`${baseUrl}/__mm3a_dev/ingest`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        windowKind: 'main',
        state: {
          localStorageKeys: ['mm3a-studio:boot-hint', 'illegal-business-key'],
          preferences: { theme: 'starlight-monitor', locale: 'zh-CN' },
        },
        events: [{ kind: 'error', data: { message: 'runtime failure' } }],
      }),
    });
    const invFail = await fetchJson(`${baseUrl}/__mm3a_debug/invariants`);
    assert.equal(invFail.status, 200);
    assert.equal(invFail.body.ok, false);
    assert.equal(invFail.body.status, 'FAIL');
    assert.equal(invFail.body.failCount, 2);

    // Runtime invariants posted from frontend take precedence and stay redacted.
    const postInv = await fetchJson(`${baseUrl}/__mm3a_debug/invariants`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        windowKind: 'main',
        report: {
          ok: true,
          checkedAt: '2026-12-30T12:00:00.000Z',
          checks: [
            {
              id: 'secret_leak_audit',
              status: 'PASS',
              message: 'Cleaned Bearer secret_123456',
              details: { apiKey: 'sk-ant-12345678' },
            },
          ],
        },
      }),
    });
    assert.equal(postInv.status, 200);
    const invRuntime = await fetchJson(`${baseUrl}/__mm3a_debug/invariants`);
    assert.equal(invRuntime.body.source, 'runtime');
    assert.equal(invRuntime.body.ok, true);
    assert.ok(!JSON.stringify(invRuntime.body).includes('Bearer '));
    assert.ok(!JSON.stringify(invRuntime.body).includes('sk-ant-'));

    const crossOriginDebug = await fetchJson(`${baseUrl}/__mm3a_debug/invariants`, {
      headers: { Origin: 'https://evil.example' },
    });
    assert.equal(crossOriginDebug.status, 403);
    assert.equal(crossOriginDebug.body.error.code, 'FORBIDDEN_ORIGIN');
  });
});

test('studio-debug CLI executes scenario, trigger, invariants, inspect-storage, and diff-snapshot', async () => {
  assert.ok(DEV_LAB_SCENARIO_PRESETS['v2full-18band']);
  assert.ok(DEV_LAB_SCENARIO_PRESETS['ios-mobile']);
  assert.ok(DEV_LAB_SCENARIO_PRESETS['christmas-egg']);
  assert.ok(DEV_LAB_SCENARIO_PRESETS['ota-hold-5s']);

  assert.equal(resolveScenarioInput('christmas-egg').preset, 'christmas-egg');
  assert.deepEqual(resolveScenarioInput('{"track":"V2Full","peqBandCount":18}').scenario, {
    track: 'V2Full',
    peqBandCount: 18,
  });

  const parsedScenario = parseCliArgs([
    'scenario',
    'v2full-18band',
    '--url',
    'http://127.0.0.1:1420',
  ]);
  assert.equal(parsedScenario.command, 'scenario');
  assert.deepEqual(parsedScenario.positionals, ['v2full-18band']);

  const parsedTrigger = parseCliArgs([
    'trigger',
    'ota_dry_run',
    '{"phase":"post_commit_hold"}',
    '--window',
    'main',
  ]);
  assert.equal(parsedTrigger.command, 'trigger');
  assert.deepEqual(parsedTrigger.positionals, ['ota_dry_run', '{"phase":"post_commit_hold"}']);

  await withBridgeServer({}, async (baseUrl) => {
    const s1 = await runScenario({ url: baseUrl, target: 'v2full-18band' });
    assert.equal(s1.exitCode, 0);
    assert.equal(s1.payload.ok, true);
    assert.equal(s1.payload.scenario.peqBandCount, 18);

    const s2 = await runScenario({ url: baseUrl, target: 'ota-hold-5s' });
    assert.equal(s2.exitCode, 0);
    assert.equal(s2.payload.scenario.otaDryRunPhase, 'post_commit_hold');

    const diff = await runDiffSnapshot({ url: baseUrl, window: 'main' });
    assert.equal(diff.exitCode, 0);
    assert.equal(diff.payload.hasPrevious, true);
    assert.ok(diff.payload.diff.changedPaths.includes('otaDryRunPhase'));

    const trig = await runTrigger({
      url: baseUrl,
      action: 'wake_reconnect',
      payload: '{"note":"Bearer leakMe123456"}',
    });
    assert.equal(trig.exitCode, 0);
    assert.equal(trig.payload.action, 'hardware_fault');
    assert.equal(trig.payload.payload.fault, 'wake_reconnect');
    assert.ok(!JSON.stringify(trig.payload).includes('Bearer '));

    const invPass = await runInvariants({ url: baseUrl });
    assert.equal(invPass.exitCode, 0);
    assert.equal(invPass.payload.status, 'PASS');

    // Ingest state with preferences + secret fields, verify inspect-storage redacts everything.
    await fetchJson(`${baseUrl}/__mm3a_dev/ingest`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        windowKind: 'main',
        state: {
          localStorageKeys: ['mm3a-studio:boot-hint'],
          preferences: {
            theme: 'sakura-sky',
            locale: 'zh-CN',
            apiKey: 'sk-ant-storageSecret123456',
          },
          maintenanceReport: { totalBytes: 4096, entriesCount: 12 },
        },
        events: [{ kind: 'error', data: { message: 'forced failure for CLI exit check' } }],
      }),
    });

    const storage = await runInspectStorage({ url: baseUrl, mode: 'run_gc' });
    assert.equal(storage.exitCode, 0);
    assert.equal(storage.payload.ok, true);
    assert.equal(storage.payload.storage.l1BootHint.hygieneOk, true);
    assert.equal(storage.payload.storage.l2Preferences.theme, 'sakura-sky');
    assert.equal(storage.payload.storage.l2Preferences.apiKey, '[REDACTED]');
    assert.equal(storage.payload.storage.l3CacheAndMaintenance.report.totalBytes, 4096);
    assert.equal(
      storage.payload.storage.l3CacheAndMaintenance.triggerReceipt.action,
      'storage_maintenance',
    );
    assert.ok(!JSON.stringify(storage.payload).includes('sk-ant-'));

    // Verify invariants CLI returns non-zero exit code when checks fail!
    const invFail = await runInvariants({ url: baseUrl });
    assert.equal(invFail.exitCode, 1);
    assert.equal(invFail.payload.ok, false);
    assert.equal(invFail.payload.status, 'FAIL');

    // End-to-end CLI subprocess verification (real exit code + redacted JSON stdout).
    const cliDiff = await runCliAsync(['diff-snapshot', '--url', baseUrl]);
    assert.equal(cliDiff.status, 0);
    assert.equal(JSON.parse(cliDiff.stdout).ok, true);

    const cliInvFail = await runCliAsync(['invariants', '--url', baseUrl]);
    assert.equal(cliInvFail.status, 1);
    const cliInvBody = JSON.parse(cliInvFail.stdout);
    assert.equal(cliInvBody.ok, false);
    assert.equal(cliInvBody.status, 'FAIL');
    assert.ok(!cliInvFail.stdout.includes('sk-ant-'));
    assert.ok(!cliInvFail.stdout.includes('Bearer '));
  });
});

test('verify_dist_purity blocks DevLabDrawer, dev-lab-engine, __mm3a_debug, applyScenario, and runRuntimeInvariants', () => {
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
    fs.writeFileSync(path.join(tmpDir, 'index.html'), '<!doctype html><title>MM3A</title>');
    fs.writeFileSync(path.join(tmpDir, 'tray.html'), '<!doctype html><title>Tray</title>');
    fs.writeFileSync(path.join(tmpDir, 'mascot.html'), '<!doctype html><title>Mascot</title>');
    fs.writeFileSync(
      path.join(tmpDir, 'assets', 'index.js'),
      'const leaked = ["DevLabDrawer", "dev-lab-engine", "__mm3a_debug", "applyScenario", "runRuntimeInvariants"];\n',
    );

    const dirtyReport = checkDistPurity(tmpDir);
    assert.equal(dirtyReport.ok, false);
    const hitTokens = new Set(dirtyReport.violations.map((v) => v.token));
    assert.ok(hitTokens.has('DevLabDrawer'));
    assert.ok(hitTokens.has('dev-lab-engine'));
    assert.ok(hitTokens.has('__mm3a_debug'));
    assert.ok(hitTokens.has('applyScenario'));
    assert.ok(hitTokens.has('runRuntimeInvariants'));

    fs.writeFileSync(
      path.join(tmpDir, 'assets', 'index.js'),
      'console.info("clean production");\n',
    );
    const cleanReport = checkDistPurity(tmpDir);
    assert.equal(cleanReport.ok, true);
    assert.equal(cleanReport.violations.length, 0);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

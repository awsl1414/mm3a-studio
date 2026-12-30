#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import http from 'node:http';
import path from 'node:path';
import process from 'node:process';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  createDevBridgeMiddleware,
  createStudioDevDebugPlugin,
  redactSensitive,
} from '../apps/studio/vite-dev-debug.ts';
import {
  buildScenarioUrl,
  parseCliArgs,
  parseViewport,
  runTail,
  SCENARIOS,
} from './studio-debug.mjs';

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

#!/usr/bin/env node
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  CdpClient,
  detectBrowserBinary,
  getFreePort,
  killProcessTree,
  waitForHttpOk,
  waitForPageTarget,
} from '../lib/cdp-harness.mjs';

test('killProcessTree escalates even when proc.killed is true and skips exited procs', () => {
  const sent = [];
  const fakeActive = {
    pid: null,
    killed: true,
    exitCode: null,
    signalCode: null,
    kill(sig) {
      sent.push(sig);
    },
  };
  killProcessTree(fakeActive, 'SIGKILL');
  assert.deepEqual(sent, ['SIGKILL']);

  const fakeExited = {
    pid: null,
    killed: false,
    exitCode: 0,
    signalCode: null,
    kill() {
      sent.push('SHOULD_NOT_SEND');
    },
  };
  killProcessTree(fakeExited, 'SIGTERM');
  assert.deepEqual(sent, ['SIGKILL']);
});

test('detectBrowserBinary ignores directory paths in CHROME_PATH', () => {
  const tmpDir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-chrome-dir-'));
  const prevChrome = process.env.CHROME_PATH;
  const prevChromium = process.env.CHROMIUM_PATH;
  try {
    delete process.env.CHROMIUM_PATH;
    process.env.CHROME_PATH = tmpDir;
    assert.notEqual(detectBrowserBinary(), tmpDir);

    const fakeBin = path.join(tmpDir, 'fake-chrome');
    writeFileSync(fakeBin, '#!/bin/sh\n', 'utf8');
    process.env.CHROME_PATH = fakeBin;
    assert.equal(detectBrowserBinary(), fakeBin);
  } finally {
    if (prevChrome === undefined) delete process.env.CHROME_PATH;
    else process.env.CHROME_PATH = prevChrome;
    if (prevChromium === undefined) delete process.env.CHROMIUM_PATH;
    else process.env.CHROMIUM_PATH = prevChromium;
    rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('waitForHttpOk and waitForPageTarget retry transient states cleanly', async () => {
  let listHits = 0;
  let healthHits = 0;
  const server = http.createServer((req, res) => {
    if (req.url === '/health') {
      healthHits += 1;
      res.statusCode = healthHits < 2 ? 503 : 200;
      res.end(healthHits < 2 ? 'starting' : 'ok');
      return;
    }
    if (req.url === '/json/list') {
      listHits += 1;
      res.statusCode = 200;
      res.setHeader('Content-Type', 'application/json');
      const body =
        listHits < 2
          ? []
          : [
              { type: 'service_worker', webSocketDebuggerUrl: 'ws://127.0.0.1:1/sw' },
              { type: 'page', webSocketDebuggerUrl: 'ws://127.0.0.1:1/page' },
            ];
      res.end(JSON.stringify(body));
      return;
    }
    res.statusCode = 404;
    res.end('nope');
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();
  try {
    const body = await waitForHttpOk(`http://127.0.0.1:${port}/health`, 2_000, 'test health');
    assert.equal(body, 'ok');
    assert.ok(healthHits >= 2);

    const target = await waitForPageTarget(port, 2_000);
    assert.equal(target.webSocketDebuggerUrl, 'ws://127.0.0.1:1/page');
    assert.ok(listHits >= 2);
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
});

test('CdpClient uses custom createError factory and returns free port', async () => {
  const port = await getFreePort();
  assert.ok(Number.isInteger(port) && port > 0);

  const client = new CdpClient('ws://127.0.0.1:1/nope', {
    createError: (code, msg) => Object.assign(new Error(msg), { code }),
  });
  await assert.rejects(
    () => client.send('Page.enable'),
    (err) => err.code === 'CDP_CLOSED',
  );
  client.close();
});

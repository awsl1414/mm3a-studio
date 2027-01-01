#!/usr/bin/env node
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  buildMsiEnv,
  buildNsisEnv,
  buildTauriPassArgs,
  buildWindowsOverlays,
  runWindowsReleaseBuild,
  toWindowsMsiVersion,
  WINDOWS_TARGET,
} from '../build_windows_release.mjs';

function withTempDir(fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-win-release-test-'));
  try {
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function writeNonEmptyFile(filePath, content = 'fake-artifact') {
  mkdirSync(path.dirname(filePath), { recursive: true });
  writeFileSync(filePath, content, 'utf8');
}

test('toWindowsMsiVersion: 正式版保持不变，rc.N（1..65535）映射为 X.Y.Z-N', () => {
  assert.equal(toWindowsMsiVersion('1.0.0'), '1.0.0');
  assert.equal(toWindowsMsiVersion('1.0.0-rc.2'), '1.0.0-2');
  assert.equal(toWindowsMsiVersion('1.2.3-rc.65535'), '1.2.3-65535');
});

test('toWindowsMsiVersion: 非法格式或越界 rc 编号 fail-closed 抛错', () => {
  for (const bad of [
    '1.0.0-rc.0',
    '1.0.0-rc.65536',
    '1.0.0-beta.1',
    '1.0.0-rc.01',
    '1.0.0+build.1',
    'v1.0.0',
    '',
    'not-a-version',
  ]) {
    assert.throws(() => toWindowsMsiVersion(bad), /Invalid Windows/);
  }
});

test('buildWindowsOverlays: 仅预览版在 MSI 覆盖中写入 version，且 MSI 始终关闭 updater', () => {
  const stableUnsigned = buildWindowsOverlays({
    version: '1.2.3',
    hasUpdaterKey: false,
    certThumbprint: '',
  });
  assert.equal(stableUnsigned.msiVersion, '1.2.3');
  assert.deepEqual(stableUnsigned.noUpdaterOverlay, {
    bundle: { createUpdaterArtifacts: false },
  });
  assert.equal(stableUnsigned.signOverlay, null);
  assert.deepEqual(stableUnsigned.msiOverlay, {
    bundle: { createUpdaterArtifacts: false },
  });
  assert.equal('version' in stableUnsigned.msiOverlay, false);

  const rcSigned = buildWindowsOverlays({
    version: '1.0.0-rc.2',
    hasUpdaterKey: true,
    certThumbprint: 'ABCDEF0123456789',
  });
  assert.equal(rcSigned.msiVersion, '1.0.0-2');
  assert.equal(rcSigned.noUpdaterOverlay, null);
  assert.deepEqual(rcSigned.signOverlay, {
    bundle: {
      windows: {
        certificateThumbprint: 'ABCDEF0123456789',
        digestAlgorithm: 'sha256',
        timestampUrl: 'http://timestamp.digicert.com',
      },
    },
  });
  assert.deepEqual(rcSigned.msiOverlay, {
    bundle: { createUpdaterArtifacts: false },
    version: '1.0.0-2',
  });
});

test('buildNsisEnv / buildMsiEnv: NSIS 按需保留私钥，MSI 始终剥离更新私钥', () => {
  const baseEnv = {
    PATH: '/usr/bin',
    TAURI_SIGNING_PRIVATE_KEY: 'secret-key',
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: 'secret-password',
  };

  const nsisWithKey = buildNsisEnv(baseEnv, true);
  assert.equal(nsisWithKey.TAURI_SIGNING_PRIVATE_KEY, 'secret-key');
  assert.equal(nsisWithKey.TAURI_SIGNING_PRIVATE_KEY_PASSWORD, 'secret-password');

  const nsisNoKey = buildNsisEnv(baseEnv, false);
  assert.equal('TAURI_SIGNING_PRIVATE_KEY' in nsisNoKey, false);
  assert.equal('TAURI_SIGNING_PRIVATE_KEY_PASSWORD' in nsisNoKey, false);

  const msiEnv = buildMsiEnv(baseEnv);
  assert.equal('TAURI_SIGNING_PRIVATE_KEY' in msiEnv, false);
  assert.equal('TAURI_SIGNING_PRIVATE_KEY_PASSWORD' in msiEnv, false);
  assert.equal(msiEnv.PATH, '/usr/bin');
});

test('buildTauriPassArgs: 严格生成 build(nsis) 与 bundle(msi) 参数', () => {
  assert.deepEqual(buildTauriPassArgs({ pass: 'nsis', overlayPaths: ['/tmp/a.json'] }), [
    'build',
    '--target',
    WINDOWS_TARGET,
    '--bundles',
    'nsis',
    '--ci',
    '--config',
    '/tmp/a.json',
  ]);
  assert.deepEqual(buildTauriPassArgs({ pass: 'msi', overlayPaths: ['/tmp/b.json'] }), [
    'bundle',
    '--target',
    WINDOWS_TARGET,
    '--bundles',
    'msi',
    '--ci',
    '--config',
    '/tmp/b.json',
  ]);
});

test('runWindowsReleaseBuild: 预览版双阶段零重编构建与签名产物复制', () => {
  withTempDir((repoRoot) => {
    const calls = [];
    const overlaySnapshots = [];

    const result = runWindowsReleaseBuild({
      repoRoot,
      tag: 'v1.0.0-rc.2',
      version: '1.0.0-rc.2',
      env: {
        TAURI_SIGNING_PRIVATE_KEY: 'dummy-private-key',
        TAURI_SIGNING_PRIVATE_KEY_PASSWORD: 'dummy-password',
        WINDOWS_CERT_THUMBPRINT: 'THUMB1234',
      },
      resolveTauriCli: () => ({
        cmd: process.execPath,
        prefixArgs: ['/fake/tauri.js'],
        cwd: path.join(repoRoot, 'apps', 'studio'),
      }),
      logger: { log: () => {} },
      runCommand: (cmd, args, opts) => {
        const configPaths = [];
        for (let i = 0; i < args.length; i += 1) {
          if (args[i] === '--config') {
            configPaths.push(args[i + 1]);
          }
        }
        overlaySnapshots.push(
          configPaths.map((filePath) => ({
            filePath,
            content: JSON.parse(readFileSync(filePath, 'utf8')),
          })),
        );
        calls.push({ cmd, args, opts });

        if (args.includes('nsis')) {
          const nsisDir = path.join(
            repoRoot,
            'target',
            WINDOWS_TARGET,
            'release',
            'bundle',
            'nsis',
          );
          const exePath = path.join(nsisDir, 'MM3A Studio_1.0.0-rc.2_x64-setup.exe');
          writeNonEmptyFile(exePath, 'exe-bytes');
          writeNonEmptyFile(`${exePath}.sig`, 'sig-bytes');
        } else if (args.includes('msi')) {
          const msiDir = path.join(repoRoot, 'target', WINDOWS_TARGET, 'release', 'bundle', 'msi');
          writeNonEmptyFile(path.join(msiDir, 'MM3A Studio_1.0.0-2_x64_en-US.msi'), 'msi-bytes');
        }
        return 0;
      },
    });

    assert.equal(result.msiVersion, '1.0.0-2');
    assert.equal(calls.length, 2);

    // Pass 1: nsis with signing overlay and updater key intact
    assert.equal(calls[0].args[1], 'build');
    assert.equal(calls[0].opts.env.TAURI_SIGNING_PRIVATE_KEY, 'dummy-private-key');
    assert.deepEqual(overlaySnapshots[0][0].content, {
      bundle: {
        windows: {
          certificateThumbprint: 'THUMB1234',
          digestAlgorithm: 'sha256',
          timestampUrl: 'http://timestamp.digicert.com',
        },
      },
    });

    // Pass 2: msi bundle without recompiling, updater disabled + stripped, version overridden
    assert.equal(calls[1].args[1], 'bundle');
    assert.equal('TAURI_SIGNING_PRIVATE_KEY' in calls[1].opts.env, false);
    assert.equal('TAURI_SIGNING_PRIVATE_KEY_PASSWORD' in calls[1].opts.env, false);
    assert.deepEqual(overlaySnapshots[1][0].content, {
      bundle: { createUpdaterArtifacts: false },
      version: '1.0.0-2',
    });
    assert.deepEqual(overlaySnapshots[1][1].content, overlaySnapshots[0][0].content);

    // Temporary overlays cleaned up
    assert.equal(existsSync(overlaySnapshots[1][0].filePath), false);

    // Final release artifacts exist
    const distDir = path.join(repoRoot, 'dist-release');
    assert.equal(
      readFileSync(path.join(distDir, 'MM3A-Studio-v1.0.0-rc.2-x64-setup.exe'), 'utf8'),
      'exe-bytes',
    );
    assert.equal(
      readFileSync(path.join(distDir, 'MM3A-Studio-v1.0.0-rc.2-x64-setup.exe.sig'), 'utf8'),
      'sig-bytes',
    );
    assert.equal(
      readFileSync(path.join(distDir, 'MM3A-Studio-v1.0.0-rc.2-x64.msi'), 'utf8'),
      'msi-bytes',
    );
  });
});

test('runWindowsReleaseBuild: 正式版无签名私钥时正确跳过 .sig 且 MSI 不覆盖 version', () => {
  withTempDir((repoRoot) => {
    const overlaySnapshots = [];

    runWindowsReleaseBuild({
      repoRoot,
      tag: 'v1.2.3',
      version: '1.2.3',
      env: {},
      resolveTauriCli: () => ({
        cmd: process.execPath,
        prefixArgs: ['/fake/tauri.js'],
        cwd: path.join(repoRoot, 'apps', 'studio'),
      }),
      logger: { log: () => {} },
      runCommand: (_cmd, args) => {
        const configPaths = [];
        for (let i = 0; i < args.length; i += 1) {
          if (args[i] === '--config') {
            configPaths.push(args[i + 1]);
          }
        }
        overlaySnapshots.push(configPaths.map((p) => JSON.parse(readFileSync(p, 'utf8'))));

        if (args.includes('nsis')) {
          writeNonEmptyFile(
            path.join(
              repoRoot,
              'target',
              WINDOWS_TARGET,
              'release',
              'bundle',
              'nsis',
              'MM3A Studio_1.2.3_x64-setup.exe',
            ),
          );
        } else {
          writeNonEmptyFile(
            path.join(
              repoRoot,
              'target',
              WINDOWS_TARGET,
              'release',
              'bundle',
              'msi',
              'MM3A Studio_1.2.3_x64_en-US.msi',
            ),
          );
        }
        return 0;
      },
    });

    assert.deepEqual(overlaySnapshots[0], [{ bundle: { createUpdaterArtifacts: false } }]);
    assert.deepEqual(overlaySnapshots[1], [{ bundle: { createUpdaterArtifacts: false } }]);
    assert.equal(
      existsSync(path.join(repoRoot, 'dist-release', 'MM3A-Studio-v1.2.3-x64.msi')),
      true,
    );
    assert.equal(
      existsSync(path.join(repoRoot, 'dist-release', 'MM3A-Studio-v1.2.3-x64-setup.exe')),
      true,
    );
    assert.equal(
      existsSync(path.join(repoRoot, 'dist-release', 'MM3A-Studio-v1.2.3-x64-setup.exe.sig')),
      false,
    );
  });
});

test('runWindowsReleaseBuild: TAG/VERSION 不匹配、缺失 .sig 或命令失败均 fail-closed', () => {
  withTempDir((repoRoot) => {
    assert.throws(
      () =>
        runWindowsReleaseBuild({
          repoRoot,
          tag: 'v1.0.0-rc.3',
          version: '1.0.0-rc.2',
          env: {},
          resolveTauriCli: () => ({ cmd: process.execPath, prefixArgs: [], cwd: repoRoot }),
          runCommand: () => 0,
        }),
      /metadata mismatch/,
    );

    assert.throws(
      () =>
        runWindowsReleaseBuild({
          repoRoot,
          tag: 'v1.0.0-rc.2',
          version: '1.0.0-rc.2',
          env: { TAURI_SIGNING_PRIVATE_KEY: 'dummy-key' },
          resolveTauriCli: () => ({ cmd: process.execPath, prefixArgs: [], cwd: repoRoot }),
          logger: { log: () => {} },
          runCommand: (_cmd, args) => {
            if (args.includes('nsis')) {
              writeNonEmptyFile(
                path.join(
                  repoRoot,
                  'target',
                  WINDOWS_TARGET,
                  'release',
                  'bundle',
                  'nsis',
                  'MM3A Studio_1.0.0-rc.2_x64-setup.exe',
                ),
              );
            }
            return 0;
          },
        }),
      /updater signature not found/,
    );

    assert.throws(
      () =>
        runWindowsReleaseBuild({
          repoRoot,
          tag: 'v1.0.0-rc.2',
          version: '1.0.0-rc.2',
          env: {},
          resolveTauriCli: () => ({ cmd: process.execPath, prefixArgs: [], cwd: repoRoot }),
          logger: { log: () => {} },
          runCommand: (_cmd, args) => (args.includes('msi') ? 1 : 0),
        }),
      /tauri build|nsis|msi/,
    );
  });
});

#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  buildUpdaterManifest,
  expectedPlatformArtifacts,
  validateVersionAndTag,
} from '../generate_updater_manifest.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SCRIPT_PATH = path.resolve(__dirname, '..', 'generate_updater_manifest.mjs');

const SAMPLE_SIG_MAC = 'dW50cnVzdGVkIGNvbW1lbnQ6IG1hY29zIHNpZ25hdHVyZQpSV1N0ZXN0bWFj';
const SAMPLE_SIG_WIN = 'dW50cnVzdGVkIGNvbW1lbnQ6IHdpbmRvd3Mgc2lnbmF0dXJlClJXU3Rlc3R3aW4=';
const SAMPLE_SIG_LINUX = 'dW50cnVzdGVkIGNvbW1lbnQ6IGxpbnV4IHNpZ25hdHVyZQpSV1N0ZXN0bGludXg=';
const SAMPLE_SIG_LINUX_ARM64 =
  'dW50cnVzdGVkIGNvbW1lbnQ6IGxpbnV4LWFybTY0IHNpZ25hdHVyZQpSV1N0ZXN0YXJtNjQ=';

function withTempDir(fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-updater-manifest-test-'));
  try {
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function runScript(args) {
  return spawnSync(process.execPath, [SCRIPT_PATH, ...args], {
    encoding: 'utf8',
  });
}

test('buildUpdaterManifest: 汇集四端签名产物（含 linux-aarch64）生成完整合规的 Tauri 2 latest.json', () => {
  withTempDir((assetsDir) => {
    const tag = 'v0.2.0';
    const specs = expectedPlatformArtifacts(tag);
    const sigByTarget = {
      'darwin-aarch64': SAMPLE_SIG_MAC,
      'windows-x86_64': SAMPLE_SIG_WIN,
      'linux-x86_64': SAMPLE_SIG_LINUX,
      'linux-aarch64': SAMPLE_SIG_LINUX_ARM64,
    };

    for (const spec of specs) {
      writeFileSync(path.join(assetsDir, spec.bundleFile), 'dummy-binary', 'utf8');
      writeFileSync(path.join(assetsDir, spec.sigFile), `${sigByTarget[spec.target]}\n`, 'utf8');
    }

    const manifest = buildUpdaterManifest({
      version: '0.2.0',
      tag,
      assetsDir,
      repo: 'awsl1414/mm3a-studio',
      notes: 'Self-updater release notes',
      pubDate: '2026-12-31T15:30:00Z',
      requireAllPlatforms: true,
    });

    assert.equal(manifest.version, '0.2.0');
    assert.equal(manifest.notes, 'Self-updater release notes');
    assert.equal(manifest.pub_date, '2026-12-31T15:30:00.000Z');
    assert.deepEqual(Object.keys(manifest.platforms).sort(), [
      'darwin-aarch64',
      'linux-aarch64',
      'linux-x86_64',
      'windows-x86_64',
    ]);
    assert.equal(
      manifest.platforms['darwin-aarch64'].url,
      'https://github.com/awsl1414/mm3a-studio/releases/download/v0.2.0/MM3A-Studio-v0.2.0-aarch64.app.tar.gz',
    );
    assert.equal(manifest.platforms['darwin-aarch64'].signature, SAMPLE_SIG_MAC);
    assert.equal(
      manifest.platforms['windows-x86_64'].url,
      'https://github.com/awsl1414/mm3a-studio/releases/download/v0.2.0/MM3A-Studio-v0.2.0-x64-setup.exe',
    );
    assert.equal(manifest.platforms['windows-x86_64'].signature, SAMPLE_SIG_WIN);
    assert.equal(
      manifest.platforms['linux-x86_64'].url,
      'https://github.com/awsl1414/mm3a-studio/releases/download/v0.2.0/MM3A-Studio-v0.2.0-amd64.AppImage',
    );
    assert.equal(manifest.platforms['linux-x86_64'].signature, SAMPLE_SIG_LINUX);
    assert.equal(
      manifest.platforms['linux-aarch64'].url,
      'https://github.com/awsl1414/mm3a-studio/releases/download/v0.2.0/MM3A-Studio-v0.2.0-arm64.AppImage',
    );
    assert.equal(manifest.platforms['linux-aarch64'].signature, SAMPLE_SIG_LINUX_ARM64);
  });
});

test('buildUpdaterManifest: 无签名产物时 --allow-empty 优雅跳过，默认模式 fail-closed', () => {
  withTempDir((assetsDir) => {
    const skipped = buildUpdaterManifest({
      version: '0.1.0',
      tag: 'v0.1.0',
      assetsDir,
      allowEmpty: true,
    });
    assert.equal(skipped, null);

    assert.throws(
      () =>
        buildUpdaterManifest({
          version: '0.1.0',
          tag: 'v0.1.0',
          assetsDir,
          allowEmpty: false,
        }),
      /No desktop updater \.sig artifacts found/,
    );
  });
});

test('buildUpdaterManifest: 存在孤立 .sig、空签名、缺失必选平台或非法版本均 fail-closed', () => {
  assert.throws(() => validateVersionAndTag('v0.2.0', 'v0.2.0'), /Invalid version/);
  assert.throws(() => validateVersionAndTag('0.2.0', 'v0.3.0'), /does not match/);

  withTempDir((assetsDir) => {
    writeFileSync(
      path.join(assetsDir, 'MM3A-Studio-v0.2.0-aarch64.app.tar.gz.sig'),
      SAMPLE_SIG_MAC,
      'utf8',
    );
    assert.throws(
      () =>
        buildUpdaterManifest({
          version: '0.2.0',
          tag: 'v0.2.0',
          assetsDir,
        }),
      /matching bundle .* is missing/,
    );
  });

  withTempDir((assetsDir) => {
    writeFileSync(path.join(assetsDir, 'MM3A-Studio-v0.2.0-amd64.AppImage'), 'bin', 'utf8');
    writeFileSync(path.join(assetsDir, 'MM3A-Studio-v0.2.0-amd64.AppImage.sig'), '   \n', 'utf8');
    assert.throws(
      () =>
        buildUpdaterManifest({
          version: '0.2.0',
          tag: 'v0.2.0',
          assetsDir,
        }),
      /Signature file is empty/,
    );
  });

  withTempDir((assetsDir) => {
    writeFileSync(path.join(assetsDir, 'MM3A-Studio-v0.2.0-amd64.AppImage'), 'bin', 'utf8');
    writeFileSync(
      path.join(assetsDir, 'MM3A-Studio-v0.2.0-amd64.AppImage.sig'),
      SAMPLE_SIG_LINUX,
      'utf8',
    );
    assert.throws(
      () =>
        buildUpdaterManifest({
          version: '0.2.0',
          tag: 'v0.2.0',
          assetsDir,
          requireAllPlatforms: true,
        }),
      /Missing required updater signatures.*darwin-aarch64.*linux-aarch64/,
    );
  });

  withTempDir((assetsDir) => {
    writeFileSync(path.join(assetsDir, 'MM3A-Studio-v0.2.0-amd64.AppImage'), 'bin', 'utf8');
    writeFileSync(
      path.join(assetsDir, 'MM3A-Studio-v0.2.0-amd64.AppImage.sig'),
      'not-base64!!!',
      'utf8',
    );
    assert.throws(
      () => buildUpdaterManifest({ version: '0.2.0', tag: 'v0.2.0', assetsDir }),
      /not valid Base64/,
    );
  });

  withTempDir((assetsDir) => {
    writeFileSync(path.join(assetsDir, 'MM3A-Studio-v0.2.0-amd64.AppImage'), 'bin', 'utf8');
    writeFileSync(
      path.join(assetsDir, 'MM3A-Studio-v0.2.0-amd64.AppImage.sig'),
      Buffer.from('plain text without minisign header', 'utf8').toString('base64'),
      'utf8',
    );
    assert.throws(
      () => buildUpdaterManifest({ version: '0.2.0', tag: 'v0.2.0', assetsDir }),
      /valid Tauri Minisign envelope/,
    );
  });
});

test('CLI 模式: 读取 --notes-file 并输出 latest.json，无签名时 --allow-empty 零退出不落盘', () => {
  withTempDir((tmpDir) => {
    const assetsDir = path.join(tmpDir, 'assets');
    const emptyDir = path.join(tmpDir, 'empty');
    const notesPath = path.join(tmpDir, 'notes.md');
    writeFileSync(notesPath, '## 0.2.0-rc.1\n- Added GitHub Releases updater', 'utf8');

    // 创建 assets 目录与单平台产物
    const spec = expectedPlatformArtifacts('v0.2.0-rc.1')[0];
    mkdirSync(assetsDir, { recursive: true });
    mkdirSync(emptyDir, { recursive: true });
    writeFileSync(path.join(assetsDir, spec.bundleFile), 'tar-gz-bytes', 'utf8');
    writeFileSync(path.join(assetsDir, spec.sigFile), SAMPLE_SIG_MAC, 'utf8');

    const okRes = runScript([
      '--version',
      '0.2.0-rc.1',
      '--tag',
      'v0.2.0-rc.1',
      '--assets-dir',
      assetsDir,
      '--notes-file',
      notesPath,
      '--pub-date',
      '2026-12-31T16:00:00Z',
    ]);
    assert.equal(okRes.status, 0, okRes.stderr);

    const outFile = path.join(assetsDir, 'latest.json');
    assert.equal(existsSync(outFile), true);
    const parsed = JSON.parse(readFileSync(outFile, 'utf8'));
    assert.equal(parsed.version, '0.2.0-rc.1');
    assert.match(parsed.notes, /Added GitHub Releases updater/);
    assert.equal(parsed.platforms['darwin-aarch64'].signature, SAMPLE_SIG_MAC);

    const skipRes = runScript([
      '--version',
      '0.2.0-rc.1',
      '--tag',
      'v0.2.0-rc.1',
      '--assets-dir',
      emptyDir,
      '--allow-empty',
    ]);
    assert.equal(skipRes.status, 0, skipRes.stderr);
    assert.equal(existsSync(path.join(emptyDir, 'latest.json')), false);
  });
});

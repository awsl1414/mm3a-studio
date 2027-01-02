#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  parseChecksums,
  parseCliArgs,
  renderTapFiles,
  validateVersion,
} from '../render_homebrew_tap.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SCRIPT_PATH = path.resolve(__dirname, '..', 'render_homebrew_tap.mjs');

const SAMPLE_VERSION = '0.1.0';
const SAMPLE_MACOS_DMG_SHA = '5d2534df7e32a32bc5b7febfa2f5b4b3bd5dd511ca1e68195086dfa187a89271';
const SAMPLE_CLI_MACOS_SHA = '9586c9e28a6334634ce2a4d9dda838a8ef8c4fd1486ba9c00508595c89b1af41';
const SAMPLE_CLI_LINUX_SHA = 'b34a23029d155cdc3db54c98d2a00d6642a4c4ecb3d2e93778890b95b0661ee7';
const SAMPLE_CLI_LINUX_ARM64_SHA =
  '7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b';

const SAMPLE_CHECKSUMS = `${SAMPLE_MACOS_DMG_SHA}  MM3A-Studio-v0.1.0-aarch64.dmg
${SAMPLE_CLI_MACOS_SHA}  mm3a-cli-v0.1.0-macos-aarch64.tar.gz
${SAMPLE_CLI_LINUX_SHA}  mm3a-cli-v0.1.0-linux-x86_64.tar.gz
${SAMPLE_CLI_LINUX_ARM64_SHA}  mm3a-cli-v0.1.0-linux-aarch64.tar.gz
059612fae42c4db700d78424ea9a826525c1a0a0988db37f431ab04ae625633a  mm3a-cli-v0.1.0-windows-x64.zip
`;

function withTempDir(fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-homebrew-tap-test-'));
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

test('renderTapFiles: 正常渲染 Cask、Formula 与 README 内容完整且符合预期', () => {
  const files = renderTapFiles({
    version: SAMPLE_VERSION,
    checksumsContent: SAMPLE_CHECKSUMS,
  });

  assert.deepEqual(Object.keys(files).sort(), [
    'Casks/mm3a-studio.rb',
    'Formula/mm3a-cli.rb',
    'README.md',
  ]);

  const cask = files['Casks/mm3a-studio.rb'];
  assert.match(cask, /cask "mm3a-studio" do/);
  assert.match(cask, /version "0\.1\.0"/);
  assert.match(cask, new RegExp(`sha256 "${SAMPLE_MACOS_DMG_SHA}"`));
  assert.match(cask, /depends_on arch: :arm64/);
  assert.match(cask, /depends_on macos: :sonoma/);
  assert.match(cask, /app "MM3A Studio\.app"/);
  assert.match(cask, /xattr -cr "\/Applications\/MM3A Studio\.app"/);

  const formula = files['Formula/mm3a-cli.rb'];
  assert.match(formula, /class Mm3aCli < Formula/);
  assert.doesNotMatch(formula, /^\s*version "/m);
  assert.match(formula, /releases\/download\/v0\.1\.0\/mm3a-cli-v0\.1\.0-macos-aarch64\.tar\.gz/);
  assert.match(formula, /releases\/download\/v0\.1\.0\/mm3a-cli-v0\.1\.0-linux-x86_64\.tar\.gz/);
  assert.match(formula, /releases\/download\/v0\.1\.0\/mm3a-cli-v0\.1\.0-linux-aarch64\.tar\.gz/);
  assert.match(formula, /on_macos do/);
  assert.match(formula, /on_arm do/);
  assert.match(formula, new RegExp(`sha256 "${SAMPLE_CLI_MACOS_SHA}"`));
  assert.match(formula, /on_linux do/);
  assert.match(formula, /on_intel do/);
  assert.match(formula, new RegExp(`sha256 "${SAMPLE_CLI_LINUX_SHA}"`));
  assert.match(formula, new RegExp(`sha256 "${SAMPLE_CLI_LINUX_ARM64_SHA}"`));
  assert.match(formula, /bin\.install "mm3a-cli"/);
  assert.match(formula, /#\{bin\}\/mm3a-cli --version/);

  const readme = files['README.md'];
  assert.match(readme, /brew tap awsl1414\/tap && brew trust awsl1414\/tap/);
  assert.match(readme, /brew install --cask awsl1414\/tap\/mm3a-studio/);
  assert.match(readme, /brew install awsl1414\/tap\/mm3a-cli/);
  assert.match(readme, /v0\.1\.0/);
  assert.match(readme, /xattr -cr/);
});

test('renderTapFiles: notarized=true 时省略 ad-hoc 与 xattr 提示', () => {
  const files = renderTapFiles({
    version: SAMPLE_VERSION,
    checksumsContent: SAMPLE_CHECKSUMS,
    notarized: true,
  });

  assert.doesNotMatch(files['Casks/mm3a-studio.rb'], /not Apple notarized/);
  assert.doesNotMatch(files['Casks/mm3a-studio.rb'], /xattr -cr/);
  assert.doesNotMatch(files['README.md'], /not Apple notarized/);
  assert.doesNotMatch(files['README.md'], /xattr -cr/);
  assert.match(files['README.md'], /brew tap awsl1414\/tap && brew trust awsl1414\/tap/);
});

test('renderTapFiles: 缺失任一必需资产时 fail-closed 报错', () => {
  const missingLinux = `${SAMPLE_MACOS_DMG_SHA}  MM3A-Studio-v0.1.0-aarch64.dmg
${SAMPLE_CLI_MACOS_SHA}  mm3a-cli-v0.1.0-macos-aarch64.tar.gz
`;

  assert.throws(
    () =>
      renderTapFiles({
        version: SAMPLE_VERSION,
        checksumsContent: missingLinux,
      }),
    /Missing required release assets.*mm3a-cli-v0\.1\.0-linux-x86_64\.tar\.gz/,
  );
});

test('validateVersion & parseChecksums: 拒绝非法版本号、非法校验和行与冲突哈希', () => {
  assert.throws(() => validateVersion('v0.1.0'), /Invalid version/);
  assert.throws(() => validateVersion('0.1'), /Invalid version/);
  assert.throws(() => validateVersion('0.1.0; rm -rf /'), /Invalid version/);

  assert.throws(
    () => parseChecksums('not-a-valid-sha256  MM3A-Studio-v0.1.0-aarch64.dmg\n'),
    /Malformed checksum line/,
  );

  const conflicting = `${SAMPLE_MACOS_DMG_SHA}  MM3A-Studio-v0.1.0-aarch64.dmg
${SAMPLE_CLI_MACOS_SHA}  ./MM3A-Studio-v0.1.0-aarch64.dmg
`;
  assert.throws(() => parseChecksums(conflicting), /Conflicting SHA-256 entries/);
});

test('CLI 模式: 写入渲染产物并通过 --check 零漂移校验，篡改后 --check 返回非零', () => {
  withTempDir((tmpDir) => {
    const checksumsPath = path.join(tmpDir, 'SHA256SUMS.txt');
    const outDir = path.join(tmpDir, 'tap');
    writeFileSync(checksumsPath, SAMPLE_CHECKSUMS, 'utf8');

    const renderRes = runScript([
      '--version',
      SAMPLE_VERSION,
      '--checksums',
      checksumsPath,
      '--out-dir',
      outDir,
    ]);
    assert.equal(renderRes.status, 0, renderRes.stderr);
    assert.ok(existsSync(path.join(outDir, 'Casks/mm3a-studio.rb')));
    assert.ok(existsSync(path.join(outDir, 'Formula/mm3a-cli.rb')));
    assert.ok(existsSync(path.join(outDir, 'README.md')));

    const checkOk = runScript([
      '--version',
      SAMPLE_VERSION,
      '--checksums',
      checksumsPath,
      '--out-dir',
      outDir,
      '--check',
    ]);
    assert.equal(checkOk.status, 0, checkOk.stderr);

    const formulaPath = path.join(outDir, 'Formula/mm3a-cli.rb');
    const original = readFileSync(formulaPath, 'utf8');
    writeFileSync(formulaPath, `${original}\n# drift\n`, 'utf8');

    const checkDrift = runScript([
      '--version',
      SAMPLE_VERSION,
      '--checksums',
      checksumsPath,
      '--out-dir',
      outDir,
      '--check',
    ]);
    assert.notEqual(checkDrift.status, 0);
    assert.match(checkDrift.stderr, /drift detected/i);
    assert.match(checkDrift.stderr, /Formula\/mm3a-cli\.rb/);
  });
});

test('CLI 模式: 缺失资产或非法参数时非零退出', () => {
  withTempDir((tmpDir) => {
    const badChecksums = path.join(tmpDir, 'SHA256SUMS.txt');
    writeFileSync(
      badChecksums,
      `${SAMPLE_MACOS_DMG_SHA}  MM3A-Studio-v0.1.0-aarch64.dmg\n`,
      'utf8',
    );

    const missingRes = runScript([
      '--version',
      SAMPLE_VERSION,
      '--checksums',
      badChecksums,
      '--out-dir',
      path.join(tmpDir, 'out'),
    ]);
    assert.notEqual(missingRes.status, 0);
    assert.match(missingRes.stderr, /Missing required release assets/);

    const badVersionRes = runScript([
      '--version',
      'v0.1.0',
      '--checksums',
      badChecksums,
      '--out-dir',
      path.join(tmpDir, 'out'),
    ]);
    assert.notEqual(badVersionRes.status, 0);
    assert.match(badVersionRes.stderr, /Invalid version/);

    assert.throws(() => parseCliArgs(['--version']), /Missing value for option --version/);
    assert.throws(
      () => parseCliArgs(['--version', '--check']),
      /Missing value for option --version/,
    );
  });
});

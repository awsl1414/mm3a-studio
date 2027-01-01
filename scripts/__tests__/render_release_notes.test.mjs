#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  extractChangelogSection,
  renderReleaseNotes,
  resolveReleaseChannel,
} from '../render_release_notes.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SCRIPT_PATH = path.resolve(__dirname, '..', 'render_release_notes.mjs');

function withTempDir(fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-release-notes-test-'));
  try {
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function touch(dir, name, content = 'bin') {
  writeFileSync(path.join(dir, name), content, 'utf8');
}

const SAMPLE_CHANGELOG = `# Changelog

## [1.0.0] - 2027-01-01

> MM3A Studio 1.0 首个正式版。

### 核心亮点

- 新增 Linux ARM64 与 Arch Pacman 发行包。

## [0.9.0] - 2026-12-01

- 旧版本条目。
`;

test('extractChangelogSection: 精准提取当前版本章节，缺失时返回兜底文案', () => {
  const body = extractChangelogSection(SAMPLE_CHANGELOG, '1.0.0', 'v1.0.0');
  assert.match(body, /首个正式版/);
  assert.match(body, /Arch Pacman/);
  assert.doesNotMatch(body, /旧版本条目/);

  const fallback = extractChangelogSection(SAMPLE_CHANGELOG, '2.0.0', 'v2.0.0');
  assert.match(fallback, /MM3A Studio v2\.0\.0/);
});

test('renderReleaseNotes: 全量产物下输出 clash-verge-rev 风格推荐下载、折叠安装与验签区块', () => {
  withTempDir((assetsDir) => {
    const tag = 'v1.0.0';
    const allAssets = [
      `MM3A-Studio-${tag}-aarch64.dmg`,
      `mm3a-cli-${tag}-macos-aarch64.tar.gz`,
      `MM3A-Studio-${tag}-x64-setup.exe`,
      `MM3A-Studio-${tag}-x64.msi`,
      `mm3a-cli-${tag}-windows-x64.zip`,
      `MM3A-Studio-${tag}-amd64.AppImage`,
      `MM3A-Studio-${tag}-amd64.deb`,
      `MM3A-Studio-${tag}-x86_64.pkg.tar.zst`,
      `MM3A-Studio-${tag}-x86_64.rpm`,
      `mm3a-cli-${tag}-linux-x86_64.tar.gz`,
      `MM3A-Studio-${tag}-arm64.AppImage`,
      `MM3A-Studio-${tag}-arm64.deb`,
      `MM3A-Studio-${tag}-aarch64.pkg.tar.zst`,
      `MM3A-Studio-${tag}-aarch64.rpm`,
      `mm3a-cli-${tag}-linux-aarch64.tar.gz`,
      `MM3A-Studio-${tag}-arm64-v8a.apk`,
      `MM3A-Studio-${tag}-ios.ipa`,
      'latest.json',
      'SHA256SUMS.txt',
    ];
    for (const file of allAssets) {
      touch(assetsDir, file);
    }

    const md = renderReleaseNotes({
      tag,
      repo: 'awsl1414/mm3a-studio',
      assetsDir,
      changelogBody: extractChangelogSection(SAMPLE_CHANGELOG, '1.0.0', tag),
    });

    assert.match(md, /^## 下载地址/m);
    assert.match(md, /推荐/);
    assert.match(
      md,
      /brew tap awsl1414\/tap && brew trust awsl1414\/tap && brew install --cask mm3a-studio/,
    );
    assert.match(md, /x86_64（常用 PC）/);
    assert.match(md, /ARM64（树莓派 \/ ARM 笔记本 \/ Arch ARM）/);
    assert.match(md, /MM3A-Studio-v1\.0\.0-x86_64\.pkg\.tar\.zst/);
    assert.match(md, /MM3A-Studio-v1\.0\.0-aarch64\.pkg\.tar\.zst/);
    assert.match(md, /mm3a-cli-v1\.0\.0-linux-aarch64\.tar\.gz/);
    assert.match(md, /正式签名版/);
    assert.match(md, /已签发 `latest\.json`/);
    assert.match(md, /sudo pacman -U/);
    assert.match(md, /xattr -cr/);
    assert.match(md, /install-udev\.sh/);
    assert.match(md, /<details>\n<summary>展开本版完整更新日志<\/summary>/);
    assert.match(
      md,
      /<summary>安装与升级说明（macOS \/ Windows \/ Linux \/ Android \/ iOS）<\/summary>/,
    );
    assert.match(md, /直接安装包（支持应用内验签自升级）/);
    assert.match(md, /包管理器安装（由对应包管理器统一更新）/);
    assert.match(md, /预览版（`vX\.Y\.Z-rc\.N`）与正式版（`vX\.Y\.Z`）共享完全一致的签名/);
    assert.match(md, /<summary>开发者验签与构建证明（Sigstore \+ SHA256SUMS\.txt）<\/summary>/);
    assert.match(md, /gh attestation verify <downloaded-file> -R awsl1414\/mm3a-studio/);
    assert.doesNotMatch(md, /SHA256SUMS\.txt\.asc`（GPG 分离签名）/);
    assert.doesNotMatch(md, /暂未提供/);
    assert.doesNotMatch(md, /W119A/);
  });
});

test('renderReleaseNotes: 缺失资产绝不生成 404 死链，并自动识别未签名 iOS 包', () => {
  withTempDir((assetsDir) => {
    const tag = 'v1.0.0';
    touch(assetsDir, `MM3A-Studio-${tag}-aarch64.dmg`);
    touch(assetsDir, `MM3A-Studio-${tag}-ios-unsigned.ipa`);

    const md = renderReleaseNotes({
      tag,
      repo: 'awsl1414/mm3a-studio',
      assetsDir,
      changelogBody: '简短更新摘要。',
    });

    assert.match(
      md,
      /\[MM3A-Studio-v1\.0\.0-aarch64\.dmg\]\(https:\/\/github\.com\/awsl1414\/mm3a-studio\/releases\/download\/v1\.0\.0\/MM3A-Studio-v1\.0\.0-aarch64\.dmg\)/,
    );
    assert.match(md, /侧载未签名版/);
    assert.match(md, /MM3A-Studio-v1\.0\.0-aarch64\.pkg\.tar\.zst（暂未提供）/);
    assert.doesNotMatch(
      md,
      /releases\/download\/v1\.0\.0\/MM3A-Studio-v1\.0\.0-aarch64\.pkg\.tar\.zst/,
    );
    assert.doesNotMatch(md, /releases\/download\/v1\.0\.0\/MM3A-Studio-v1\.0\.0-x64-setup\.exe/);
    assert.match(md, /未配置签名密钥/);
  });
});

test('CLI 模式: 同时输出 updater-notes.txt 与 release-notes.md', () => {
  withTempDir((tmpDir) => {
    const changelogPath = path.join(tmpDir, 'CHANGELOG.md');
    const assetsDir = path.join(tmpDir, 'assets');
    const updaterOut = path.join(tmpDir, 'updater-notes.txt');
    const releaseOut = path.join(tmpDir, 'release-notes.md');
    mkdirSync(assetsDir, { recursive: true });
    writeFileSync(changelogPath, SAMPLE_CHANGELOG, 'utf8');
    touch(assetsDir, 'MM3A-Studio-v1.0.0-arm64.AppImage');

    const res = spawnSync(
      process.execPath,
      [
        SCRIPT_PATH,
        '--tag',
        'v1.0.0',
        '--repo',
        'awsl1414/mm3a-studio',
        '--changelog',
        changelogPath,
        '--assets-dir',
        assetsDir,
        '--updater-notes-out',
        updaterOut,
        '--out',
        releaseOut,
      ],
      { encoding: 'utf8' },
    );

    assert.equal(res.status, 0, res.stderr);
    assert.equal(existsSync(updaterOut), true);
    assert.equal(existsSync(releaseOut), true);
    assert.match(readFileSync(updaterOut, 'utf8'), /Arch Pacman/);
    assert.match(readFileSync(releaseOut, 'utf8'), /## 下载地址/);
  });
});

test('renderReleaseNotes: stable vs prerelease 双通道渲染与非法/冲突参数 Fail-Closed 拦截', () => {
  assert.equal(resolveReleaseChannel('v1.1.0'), 'stable');
  assert.equal(resolveReleaseChannel('v0.9.0'), 'stable');
  assert.equal(resolveReleaseChannel('v1.1.0-rc.1'), 'prerelease');
  assert.equal(resolveReleaseChannel('v1.1.0-rc.12'), 'prerelease');
  for (const invalid of [
    'v1.1.0-alpha.1',
    'v1.1.0-beta.1',
    'v1.1.0-rc.0',
    'v1.1.0-rc.01',
    'v1.1.0-rc',
    'v1.1.0-rc.1+build.1',
    '1.1.0',
  ]) {
    assert.throws(() => resolveReleaseChannel(invalid), /Invalid release tag/);
  }
  assert.throws(() => resolveReleaseChannel('v1.1.0', { channel: 'prerelease' }));
  assert.throws(() => resolveReleaseChannel('v1.1.0', { prerelease: true }));
  assert.throws(() => resolveReleaseChannel('v1.1.0-rc.1', { channel: 'stable' }));
  assert.throws(() => resolveReleaseChannel('v1.1.0-rc.1', { prerelease: false }));
  assert.throws(() => resolveReleaseChannel('v1.1.0', { channel: 'stable', prerelease: true }));

  withTempDir((assetsDir) => {
    const preTag = 'v1.1.0-rc.1';
    touch(assetsDir, `MM3A-Studio-${preTag}-aarch64.dmg`);
    touch(assetsDir, 'latest.json');
    touch(assetsDir, 'SHA256SUMS.txt.asc');

    const preMd = renderReleaseNotes({
      tag: preTag,
      repo: 'awsl1414/mm3a-studio',
      assetsDir,
      changelogBody: '预览版体验新功能。',
      channel: 'prerelease',
    });

    assert.match(preMd, /^> \[!WARNING\]/);
    assert.match(preMd, /预览版（Pre-release）/);
    assert.match(preMd, /releases\/latest/);
    assert.match(preMd, /设置 → 应用更新/);
    assert.match(preMd, /接收预览版更新/);
    assert.match(preMd, /mm3a-studio-pre-bin/);
    assert.match(preMd, /mm3a-studio-bin/);
    assert.match(preMd, /Homebrew：仅正式版自动同步/);
    assert.match(preMd, /已签发 `SHA256SUMS\.txt\.asc`/);
    assert.match(preMd, /gpg --verify SHA256SUMS\.txt\.asc SHA256SUMS\.txt/);

    const stableMd = renderReleaseNotes({
      tag: 'v1.1.0',
      repo: 'awsl1414/mm3a-studio',
      assetsDir,
      changelogBody: '正式版更新。',
      channel: 'stable',
    });

    assert.doesNotMatch(stableMd, /预览版（Pre-release）/);
    assert.doesNotMatch(stableMd, /mm3a-studio-pre-bin/);
    assert.match(stableMd, /brew tap awsl1414\/tap/);
  });
});

#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  bumpVersions,
  checkVersions,
  hasChangelogSection,
  isPrereleaseVersion,
  normalizeSemver,
  toPkgbuildPkgver,
} from '../bump_version.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SCRIPT_PATH = path.resolve(__dirname, '..', 'bump_version.mjs');

function createFixtureRepo(initialVersion = '1.0.0', changelogExtra = '') {
  const root = mkdtempSync(path.join(os.tmpdir(), 'mm3a-bump-version-test-'));
  const write = (rel, content) => {
    const abs = path.join(root, rel);
    mkdirSync(path.dirname(abs), { recursive: true });
    writeFileSync(abs, content, 'utf8');
  };

  write(
    'Cargo.toml',
    `[workspace]
resolver = "3"
members = ["crates/mm3a-core"]

[workspace.package]
version = "${initialVersion}"
edition = "2024"

[workspace.dependencies]
serde = { version = "1.0.219", features = ["derive"] }
tokio = "1.44.0"
`,
  );

  for (const rel of [
    'package.json',
    'apps/studio/package.json',
    'apps/studio/src-tauri/tauri.conf.json',
    'apps/site/package.json',
  ]) {
    write(
      rel,
      `${JSON.stringify(
        {
          name: rel,
          version: initialVersion,
          nested: { version: '9.9.9' },
        },
        null,
        2,
      )}\n`,
    );
  }

  write(
    'packaging/linux/PKGBUILD',
    `pkgname=mm3a-studio
pkgver=${initialVersion}
pkgrel=3
pkgdesc='MM3A Studio'
url='https://github.com/awsl1414/mm3a-studio'
source=("\${pkgname}-\${pkgver}.tar.gz::\${url}/archive/refs/tags/v\${pkgver}.tar.gz")
sha256sums=('SKIP')
`,
  );

  write(
    'CHANGELOG.md',
    `# Changelog

## [${initialVersion}] - 2027-01-01

- 初始版本。
${changelogExtra}`,
  );

  return root;
}

function withFixture(initialVersion, fn, changelogExtra = '') {
  const root = createFixtureRepo(initialVersion, changelogExtra);
  try {
    return fn(root);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

test('normalizeSemver / toPkgbuildPkgver / isPrereleaseVersion 基础契约', () => {
  assert.equal(normalizeSemver('v1.2.3-beta.1'), '1.2.3-beta.1');
  assert.equal(toPkgbuildPkgver('1.2.3'), '1.2.3');
  assert.equal(toPkgbuildPkgver('1.2.3-beta.1'), '1.2.3_beta.1');
  assert.equal(toPkgbuildPkgver('1.2.3-rc.2+build.4'), '1.2.3_rc.2');
  assert.equal(isPrereleaseVersion('1.2.3'), false);
  assert.equal(isPrereleaseVersion('1.2.3-beta.1'), true);
  assert.equal(isPrereleaseVersion('1.2.3-rc.1'), true);
  assert.equal(isPrereleaseVersion('0.9.0'), true);
  assert.throws(() => normalizeSemver('not-a-semver'));
});

test('bumpVersions: 预览版同步 6 处真相源且不误改依赖项或嵌套 version', () => {
  withFixture('1.0.0', (root) => {
    const res = bumpVersions({ rootDir: root, version: 'v1.1.0-beta.1' });
    assert.equal(res.version, '1.1.0-beta.1');
    assert.equal(res.pkgver, '1.1.0_beta.1');
    assert.equal(res.prerelease, true);
    assert.equal(res.hasChangelog, false);

    const cargo = readFileSync(path.join(root, 'Cargo.toml'), 'utf8');
    assert.match(cargo, /\[workspace\.package\]\nversion = "1\.1\.0-beta\.1"/);
    assert.match(cargo, /serde = \{ version = "1\.0\.219"/);
    assert.match(cargo, /tokio = "1\.44\.0"/);

    for (const rel of [
      'package.json',
      'apps/studio/package.json',
      'apps/studio/src-tauri/tauri.conf.json',
      'apps/site/package.json',
    ]) {
      const json = JSON.parse(readFileSync(path.join(root, rel), 'utf8'));
      assert.equal(json.version, '1.1.0-beta.1');
      assert.equal(json.nested.version, '9.9.9');
    }

    const pkgbuild = readFileSync(path.join(root, 'packaging/linux/PKGBUILD'), 'utf8');
    assert.match(pkgbuild, /^pkgver=1\.1\.0_beta\.1$/m);
    assert.match(pkgbuild, /^pkgrel=1$/m);
    assert.match(pkgbuild, /\/archive\/refs\/tags\/v1\.1\.0-beta\.1\.tar\.gz/);

    const check = checkVersions({ rootDir: root, expectedVersion: '1.1.0-beta.1' });
    assert.equal(check.ok, true);
  });
});

test(`bumpVersions: 正式版回切后 PKGBUILD source 恢复 v\${pkgver}`, () => {
  withFixture('1.0.0', (root) => {
    bumpVersions({ rootDir: root, version: '1.1.0-rc.1' });
    const res = bumpVersions({ rootDir: root, version: '1.1.0' });
    assert.equal(res.prerelease, false);

    const pkgbuild = readFileSync(path.join(root, 'packaging/linux/PKGBUILD'), 'utf8');
    assert.match(pkgbuild, /^pkgver=1\.1\.0$/m);
    assert.match(pkgbuild, /^pkgrel=1$/m);
    assert.match(pkgbuild, /\/archive\/refs\/tags\/v\$\{pkgver\}\.tar\.gz/);

    const check = checkVersions({ rootDir: root, expectedVersion: '1.1.0' });
    assert.equal(check.ok, true);
  });
});

test('bumpVersions --dry-run 不写入磁盘，checkVersions 精准捕获不一致', () => {
  withFixture('1.0.0', (root) => {
    const dryRes = spawnSync(
      process.execPath,
      [SCRIPT_PATH, '1.1.0-beta.1', '--dry-run', '--root', root],
      {
        encoding: 'utf8',
      },
    );
    assert.equal(dryRes.status, 0, dryRes.stderr);
    assert.match(dryRes.stdout, /\[dry-run\]/);
    assert.match(dryRes.stdout, /CHANGELOG\.md/);
    assert.match(dryRes.stdout, /dev 分支/);

    // 确认未写盘（Cargo.toml 仍为 1.0.0，PKGBUILD 仍为 pkgver=1.0.0 / pkgrel=3）
    assert.match(readFileSync(path.join(root, 'Cargo.toml'), 'utf8'), /version = "1\.0\.0"/);
    const untouchedPkgbuild = readFileSync(path.join(root, 'packaging/linux/PKGBUILD'), 'utf8');
    assert.match(untouchedPkgbuild, /^pkgver=1\.0\.0$/m);
    assert.match(untouchedPkgbuild, /^pkgrel=3$/m);
    const stillOld = checkVersions({ rootDir: root, expectedVersion: '1.0.0' });
    assert.equal(stillOld.ok, false);
    assert.equal(stillOld.mismatches.length, 1);
    assert.equal(stillOld.mismatches[0].path, 'packaging/linux/PKGBUILD');

    // 制造单文件漂移
    writeFileSync(
      path.join(root, 'apps/site/package.json'),
      JSON.stringify({ name: 'site', version: '2.0.0' }, null, 2),
      'utf8',
    );
    const failRes = spawnSync(process.execPath, [SCRIPT_PATH, '--check', '--root', root], {
      encoding: 'utf8',
    });
    assert.equal(failRes.status, 1);
    assert.match(failRes.stderr, /apps\/site\/package\.json/);
  });
});

test('hasChangelogSection 与真实仓库 --check 校验通过', () => {
  assert.equal(hasChangelogSection('## [1.1.0-beta.1] - 2027-01-02\n', '1.1.0-beta.1'), true);
  assert.equal(hasChangelogSection('## [1.1.0] - 2027-01-02\n', '1.1.0-beta.1'), false);

  const realCheck = checkVersions();
  assert.equal(realCheck.ok, true, `Real repo mismatch: ${JSON.stringify(realCheck.mismatches)}`);
});

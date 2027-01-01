#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  buildArchPacmanPackage,
  parsePkgbuild,
  renderPkgInfo,
  toPacmanPkgver,
  verifyPacmanPackage,
} from '../build_arch_pacman_pkg.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..');
const SCRIPT_PATH = path.resolve(__dirname, '..', 'build_arch_pacman_pkg.mjs');
const PKGBUILD_PATH = path.join(REPO_ROOT, 'packaging', 'linux', 'PKGBUILD');

function withTempDir(fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-pacman-test-'));
  try {
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function createFakeStage(baseDir) {
  const stageDir = path.join(baseDir, 'stage');
  const writeStageFile = (rel, content, mode = 0o644) => {
    const full = path.join(stageDir, rel);
    mkdirSync(path.dirname(full), { recursive: true });
    writeFileSync(full, content, 'utf8');
    chmodSync(full, mode);
  };

  writeStageFile('usr/bin/mm3a-studio', '#!/bin/sh\necho mm3a-studio\n', 0o755);
  writeStageFile(
    'usr/share/applications/mm3a-studio.desktop',
    '[Desktop Entry]\nName=MM3A Studio\nExec=mm3a-studio\nIcon=mm3a-studio\nType=Application\n',
  );
  writeStageFile('usr/share/icons/hicolor/32x32/apps/mm3a-studio.png', 'png32-bytes');
  writeStageFile('usr/share/icons/hicolor/128x128/apps/mm3a-studio.png', 'png128-bytes');
  writeStageFile(
    'usr/lib/udev/rules.d/70-mm3a-studio.rules',
    'KERNEL=="hidraw*", ATTRS{idVendor}=="35d8", ATTRS{idProduct}=="012e", MODE="0660", TAG+="uaccess"\n',
  );

  const daemonBin = path.join(baseDir, 'mm3a-daemon');
  const cliBin = path.join(baseDir, 'mm3a-cli');
  writeFileSync(daemonBin, '#!/bin/sh\necho mm3a-daemon\n', 'utf8');
  writeFileSync(cliBin, '#!/bin/sh\necho mm3a-cli\n', 'utf8');
  chmodSync(daemonBin, 0o755);
  chmodSync(cliBin, 0o755);

  return { stageDir, daemonBin, cliBin };
}

test('parsePkgbuild: 从仓库 packaging/linux/PKGBUILD 精确解析 SSOT 元数据', () => {
  const meta = parsePkgbuild(readFileSync(PKGBUILD_PATH, 'utf8'));
  assert.equal(meta.pkgname, 'mm3a-studio');
  assert.equal(meta.pkgrel, '1');
  assert.match(meta.pkgdesc, /MOONDROP MM3A/);
  assert.equal(meta.url, 'https://github.com/awsl1414/mm3a-studio');
  assert.deepEqual(meta.licenses, ['MIT']);
  assert.ok(meta.depends.includes('webkit2gtk-4.1'));
  assert.ok(meta.depends.includes('hidapi'));
  assert.ok(meta.depends.includes('systemd-libs'));
});

test('toPacmanPkgver 与 renderPkgInfo: 仅允许 X.Y.Z 与 X.Y.Z-rc.N 并生成 ALPM v2 .PKGINFO', () => {
  assert.equal(toPacmanPkgver('1.0.0', '1'), '1.0.0-1');
  assert.equal(toPacmanPkgver('1.0.0-rc.1', '1'), '1.0.0_rc.1-1');
  assert.equal(toPacmanPkgver('v1.2.3-rc.1', '2'), '1.2.3_rc.1-2');
  for (const invalid of [
    'bad-ver',
    '1.0.0-alpha.1',
    '1.0.0-beta.1',
    '1.0.0-rc.0',
    '1.0.0-rc.01',
    '1.0.0-rc.1+build.1',
  ]) {
    assert.throws(() => toPacmanPkgver(invalid, '1'), /Invalid version/);
  }

  const meta = parsePkgbuild(readFileSync(PKGBUILD_PATH, 'utf8'));
  const pkgInfo = renderPkgInfo({
    meta,
    pkgver: '1.0.0-1',
    arch: 'aarch64',
    size: 4096,
    builddate: 1798761600,
  });
  assert.match(pkgInfo, /^pkgname = mm3a-studio$/m);
  assert.match(pkgInfo, /^pkgbase = mm3a-studio$/m);
  assert.match(pkgInfo, /^pkgver = 1\.0\.0-1$/m);
  assert.match(pkgInfo, /^arch = aarch64$/m);
  assert.match(pkgInfo, /^size = 4096$/m);
  assert.match(pkgInfo, /^builddate = 1798761600$/m);
  assert.match(pkgInfo, /^depend = webkit2gtk-4\.1$/m);
});

test('buildArchPacmanPackage + CLI --verify: 生成兼容 pacman 的 x86_64 与 aarch64 .pkg.tar.zst', {
  skip:
    process.platform === 'win32' ? 'Windows 环境不打包 Arch Pacman 归档，缺少 bsdtar/zstd' : false,
}, () => {
  withTempDir((tmpDir) => {
    const { stageDir, daemonBin, cliBin } = createFakeStage(tmpDir);
    for (const arch of ['x86_64', 'aarch64']) {
      const outPkg = path.join(tmpDir, `MM3A-Studio-v1.0.0-${arch}.pkg.tar.zst`);
      const res = buildArchPacmanPackage({
        version: '1.0.0',
        arch,
        stageDir,
        daemonPath: daemonBin,
        cliPath: cliBin,
        out: outPkg,
        builddate: 1798761600,
      });

      assert.equal(existsSync(outPkg), true);
      assert.equal(res.arch, arch);
      assert.equal(res.pkgver, '1.0.0-1');

      const verified = verifyPacmanPackage(outPkg);
      assert.equal(verified.entries[0], '.PKGINFO');
      assert.equal(verified.entries[1], '.MTREE');
      assert.equal(verified.entries[2], '.INSTALL');
      assert.ok(verified.entries.includes('usr/bin/mm3a-studio'));
      assert.ok(verified.entries.includes('usr/bin/mm3a-daemon'));
      assert.ok(verified.entries.includes('usr/bin/mm3a-cli'));
      assert.ok(verified.entries.includes('usr/lib/udev/rules.d/70-mm3a-studio.rules'));
      assert.ok(verified.entries.includes('usr/lib/systemd/user/mm3a-daemon.service'));
      assert.ok(verified.entries.includes('usr/share/mm3a-studio/install-source.txt'));
      assert.ok(verified.entries.includes('usr/share/applications/mm3a-studio.desktop'));
      assert.ok(verified.entries.includes('usr/share/icons/hicolor/32x32/apps/mm3a-studio.png'));

      const decompressed = spawnSync('zstd', ['-dc', '--', outPkg], {
        maxBuffer: 64 * 1024 * 1024,
      });
      assert.equal(decompressed.status, 0);
      const markerRes = spawnSync(
        'bsdtar',
        ['-xOf', '-', 'usr/share/mm3a-studio/install-source.txt'],
        { input: decompressed.stdout, encoding: 'utf8' },
      );
      assert.equal(markerRes.status, 0, markerRes.stderr);
      assert.equal(markerRes.stdout, 'pacman\n');

      const cliRes = spawnSync(process.execPath, [SCRIPT_PATH, '--verify', outPkg], {
        encoding: 'utf8',
      });
      assert.equal(cliRes.status, 0, cliRes.stderr);
      assert.match(cliRes.stdout, /Verified pacman package/);
    }

    const rcOutPkg = path.join(tmpDir, 'MM3A-Studio-v1.0.0-rc.1-x86_64.pkg.tar.zst');
    const rcRes = buildArchPacmanPackage({
      version: '1.0.0-rc.1',
      arch: 'x86_64',
      stageDir,
      daemonPath: daemonBin,
      cliPath: cliBin,
      out: rcOutPkg,
      builddate: 1798761600,
    });
    assert.equal(rcRes.pkgver, '1.0.0_rc.1-1');
    verifyPacmanPackage(rcOutPkg);
  });
});

test('buildArchPacmanPackage: 缺少必需文件或非法架构时 fail-closed 报错', () => {
  withTempDir((tmpDir) => {
    const emptyStage = path.join(tmpDir, 'empty');
    mkdirSync(emptyStage, { recursive: true });
    assert.throws(
      () =>
        buildArchPacmanPackage({
          version: '1.0.0',
          arch: 'x86_64',
          stageDir: emptyStage,
          out: path.join(tmpDir, 'bad.pkg.tar.zst'),
        }),
      /Missing required staged file/,
    );

    assert.throws(
      () =>
        buildArchPacmanPackage({
          version: '1.0.0',
          arch: 'riscv64',
          stageDir: emptyStage,
          out: path.join(tmpDir, 'bad.pkg.tar.zst'),
        }),
      /Unsupported arch/,
    );
  });
});

test('packaging/linux/PKGBUILD 显式使用 _tagver、desktop 入口与 hicolor 图标', () => {
  const pkgbuild = readFileSync(PKGBUILD_PATH, 'utf8');
  const rootPkg = JSON.parse(readFileSync(path.join(REPO_ROOT, 'package.json'), 'utf8'));
  const escapedTagver = rootPkg.version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  assert.match(pkgbuild, new RegExp(`^_tagver=${escapedTagver}$`, 'm'));
  assert.match(
    pkgbuild,
    /^source=\("\$\{pkgname\}-\$\{_tagver\}\.tar\.gz::\$\{url\}\/archive\/refs\/tags\/v\$\{_tagver\}\.tar\.gz"\)$/m,
  );
  const cdMatches = pkgbuild.match(/cd "\$\{srcdir\}\/\$\{pkgname\}-\$\{_tagver\}"/g) ?? [];
  assert.equal(cdMatches.length, 3);
  assert.doesNotMatch(pkgbuild, /cd "\$\{srcdir\}\/\$\{pkgname\}-\$\{pkgver\}"/);
  assert.match(pkgbuild, /mm3a-studio\.desktop/);
  assert.match(pkgbuild, /icons\/hicolor\/32x32\/apps\/mm3a-studio\.png/);
  assert.match(pkgbuild, /icons\/hicolor\/128x128\/apps\/mm3a-studio\.png/);
  assert.match(pkgbuild, /icons\/hicolor\/256x256\/apps\/mm3a-studio\.png/);
  assert.match(
    pkgbuild,
    /printf 'pacman\\n' > "\$\{pkgdir\}\/usr\/share\/mm3a-studio\/install-source\.txt"/,
  );
  assert.match(pkgbuild, /chmod 644 "\$\{pkgdir\}\/usr\/share\/mm3a-studio\/install-source\.txt"/);
});

#!/usr/bin/env node
/**
 * 确定性构建 Arch Linux / Arch Linux ARM 原生 `pacman` 安装包（`.pkg.tar.zst`）。
 *
 * 特点：
 * - 零 npm 依赖，纯 Node 24 CLI + `bsdtar` + `zstd`（解包 `.deb` 时需 `dpkg-deb`，亦支持 `--stage-dir`）；
 * - 从 `packaging/linux/PKGBUILD` 单一真相源（SSOT）解析 `pkgname`/`pkgrel`/`pkgdesc`/`url`/`license`/`depends`；
 * - 生成规范 ALPM v2 `.PKGINFO`、`.INSTALL` 与 `.MTREE`，严格将元数据条目排在归档最前（numeric-owner 0:0）；
 * - 内置 `--verify` 校验条目完整性、路径安全性与元数据可读性。
 */

import { spawnSync } from 'node:child_process';
import {
  chmodSync,
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { pathToFileURL } from 'node:url';

const DEFAULT_REPO_ROOT = path.resolve(import.meta.dirname, '..');
const DEFAULT_PKGBUILD = path.join(DEFAULT_REPO_ROOT, 'packaging', 'linux', 'PKGBUILD');
const DEFAULT_INSTALL_SCRIPT = path.join(
  DEFAULT_REPO_ROOT,
  'packaging',
  'linux',
  'mm3a-studio.install',
);
const DEFAULT_SERVICE_FILE = path.join(
  DEFAULT_REPO_ROOT,
  'packaging',
  'linux',
  'mm3a-daemon.service',
);
const DEFAULT_LICENSE_FILE = path.join(DEFAULT_REPO_ROOT, 'LICENSE');
const DEFAULT_PACKAGER = 'logan_reed <liulingzhang.work@icloud.com>';

const SUPPORTED_ARCHES = new Set(['x86_64', 'aarch64']);
export const STABLE_VERSION_RE = /^[0-9]+\.[0-9]+\.[0-9]+$/;
export const RC_VERSION_RE = /^[0-9]+\.[0-9]+\.[0-9]+-rc\.[1-9][0-9]*$/;
const REQUIRED_METADATA_ORDER = ['.PKGINFO', '.MTREE', '.INSTALL'];
const REQUIRED_PAYLOAD_FILES = [
  'usr/bin/mm3a-studio',
  'usr/bin/mm3a-daemon',
  'usr/bin/mm3a-cli',
  'usr/lib/udev/rules.d/70-mm3a-studio.rules',
  'usr/lib/systemd/user/mm3a-daemon.service',
  'usr/share/mm3a-studio/install-source.txt',
];
const INSTALL_SOURCE_REL = 'usr/share/mm3a-studio/install-source.txt';
const REQUIRED_PKGINFO_KEYS = [
  'pkgname',
  'pkgbase',
  'pkgver',
  'pkgdesc',
  'url',
  'builddate',
  'packager',
  'size',
  'arch',
  'license',
  'depend',
];

function stripQuotes(token) {
  const trimmed = token.trim();
  if (
    (trimmed.startsWith("'") && trimmed.endsWith("'")) ||
    (trimmed.startsWith('"') && trimmed.endsWith('"'))
  ) {
    return trimmed.slice(1, -1);
  }
  return trimmed;
}

function parseBashArray(content, key) {
  const re = new RegExp(`^\\s*${key}=\\(([\\s\\S]*?)\\)`, 'm');
  const match = content.match(re);
  if (!match) {
    return null;
  }
  const body = match[1];
  const items = [];
  const tokenRe = /'([^']*)'|"([^"]*)"|([^\s#]+)/g;
  for (const line of body.split(/\r?\n/)) {
    const cleanLine = line.replace(/#.*$/, '');
    let tokenMatch = tokenRe.exec(cleanLine);
    while (tokenMatch !== null) {
      const value = tokenMatch[1] ?? tokenMatch[2] ?? tokenMatch[3];
      if (value) {
        items.push(value);
      }
      tokenMatch = tokenRe.exec(cleanLine);
    }
    tokenRe.lastIndex = 0;
  }
  return items;
}

function parseScalar(content, key) {
  const re = new RegExp(`^\\s*${key}=(.+)$`, 'm');
  const match = content.match(re);
  if (!match) {
    return null;
  }
  const raw = match[1].trim();
  if (raw.startsWith("'") || raw.startsWith('"')) {
    const quote = raw[0];
    const endQuote = raw.indexOf(quote, 1);
    if (endQuote !== -1) {
      return raw.slice(1, endQuote);
    }
  }
  return stripQuotes(raw.replace(/\s+#.*$/, ''));
}

/**
 * 从 `packaging/linux/PKGBUILD` 解析元数据（SSOT）。
 */
export function parsePkgbuild(content) {
  const pkgname = parseScalar(content, 'pkgname');
  const pkgrel = parseScalar(content, 'pkgrel') || '1';
  const pkgdesc = parseScalar(content, 'pkgdesc');
  const url = parseScalar(content, 'url');
  const licenses = parseBashArray(content, 'license');
  const depends = parseBashArray(content, 'depends');

  const missing = [];
  if (!pkgname) missing.push('pkgname');
  if (!pkgdesc) missing.push('pkgdesc');
  if (!url) missing.push('url');
  if (!licenses || licenses.length === 0) missing.push('license');
  if (!depends || depends.length === 0) missing.push('depends');
  if (missing.length > 0) {
    throw new Error(`PKGBUILD missing required fields: ${missing.join(', ')}`);
  }

  return {
    pkgname,
    pkgrel,
    pkgdesc,
    url,
    licenses,
    depends,
  };
}

/**
 * 将确定性发版号（仅 `X.Y.Z` 或 `X.Y.Z-rc.N`，`N >= 1`）转换为合法 pacman `pkgver-pkgrel`。
 */
export function toPacmanPkgver(rawVersion, pkgrel = '1') {
  const version = String(rawVersion ?? '')
    .trim()
    .replace(/^v/, '');
  if (!STABLE_VERSION_RE.test(version) && !RC_VERSION_RE.test(version)) {
    throw new Error(
      `Invalid version "${rawVersion}": only "X.Y.Z" (stable) and "X.Y.Z-rc.N" (preview, N >= 1) are allowed`,
    );
  }
  const cleanRel = String(pkgrel ?? '1').trim();
  if (!/^[0-9]+(?:\.[0-9]+)?$/.test(cleanRel)) {
    throw new Error(`Invalid pkgrel "${pkgrel}": expected positive integer`);
  }
  const sanitized = version.replace('-', '_');
  return `${sanitized}-${cleanRel}`;
}

/**
 * 渲染规范 ALPM v2 `.PKGINFO` 文本。
 */
export function renderPkgInfo({
  meta,
  pkgver,
  arch,
  size,
  builddate,
  packager = DEFAULT_PACKAGER,
}) {
  if (!SUPPORTED_ARCHES.has(arch)) {
    throw new Error(
      `Unsupported pacman arch "${arch}": expected one of ${[...SUPPORTED_ARCHES].join(', ')}`,
    );
  }
  const lines = [
    '# Generated by mm3a-studio scripts/build_arch_pacman_pkg.mjs',
    `pkgname = ${meta.pkgname}`,
    `pkgbase = ${meta.pkgname}`,
    `pkgver = ${pkgver}`,
    `pkgdesc = ${meta.pkgdesc}`,
    `url = ${meta.url}`,
    `builddate = ${builddate}`,
    `packager = ${packager}`,
    `size = ${size}`,
    `arch = ${arch}`,
    ...meta.licenses.map((lic) => `license = ${lic}`),
    ...meta.depends.map((dep) => `depend = ${dep}`),
  ];
  return `${lines.join('\n')}\n`;
}

function runCommand(cmd, args, opts = {}) {
  const env = {
    ...process.env,
    LC_ALL: 'C',
    // 阻止 macOS bsdtar 生成 AppleDouble `._*` 扩展属性伴生文件
    COPYFILE_DISABLE: '1',
    ...(opts.env ?? {}),
  };
  const result = spawnSync(cmd, args, {
    encoding: opts.encoding ?? 'utf8',
    maxBuffer: 64 * 1024 * 1024,
    ...opts,
    env,
  });
  if (result.error) {
    throw new Error(`Failed to execute ${cmd}: ${result.error.message}`);
  }
  if (result.status !== 0) {
    const stderr = typeof result.stderr === 'string' ? result.stderr.trim() : '';
    const stdout = typeof result.stdout === 'string' ? result.stdout.trim() : '';
    throw new Error(
      `Command failed (${result.status}): ${cmd} ${args.join(' ')}\n${stderr || stdout}`.trim(),
    );
  }
  return result;
}

function collectRelativeEntries(rootDir, currentRel = '') {
  const absDir = currentRel ? path.join(rootDir, currentRel) : rootDir;
  const names = readdirSync(absDir)
    .filter((name) => name !== '.DS_Store' && !name.startsWith('._'))
    .sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));

  const entries = [];
  for (const name of names) {
    const rel = currentRel ? `${currentRel}/${name}` : name;
    const abs = path.join(rootDir, rel);
    const stat = lstatSync(abs);
    entries.push({ rel, stat });
    if (stat.isDirectory()) {
      entries.push(...collectRelativeEntries(rootDir, rel));
    }
  }
  return entries;
}

function computeInstalledSize(pkgRoot) {
  let total = 0;
  for (const entry of collectRelativeEntries(pkgRoot)) {
    if (entry.rel.startsWith('.')) {
      continue;
    }
    if (entry.stat.isFile()) {
      total += entry.stat.size;
    }
  }
  return total;
}

function ensureSafeArchiveEntry(entry) {
  const normalized = entry.replace(/^\.\//, '');
  if (!normalized || normalized.includes('\0') || normalized.includes('\\')) {
    throw new Error(`Unsafe archive entry: "${entry}"`);
  }
  if (normalized.startsWith('/') || /^[A-Za-z]:/.test(normalized)) {
    throw new Error(`Absolute archive path rejected: "${entry}"`);
  }
  const segments = normalized.split('/');
  if (segments.some((seg) => seg === '..')) {
    throw new Error(`Path traversal entry rejected: "${entry}"`);
  }
  return normalized.replace(/\/+$/, '');
}

function decompressZstdPackage(pkgPath) {
  const decompressed = spawnSync('zstd', ['-dc', '--', pkgPath], {
    maxBuffer: 256 * 1024 * 1024,
  });
  if (decompressed.error) {
    throw new Error(`Failed to execute zstd: ${decompressed.error.message}`);
  }
  if (decompressed.status !== 0) {
    throw new Error(
      `zstd failed to decompress ${pkgPath}: ${decompressed.stderr.toString('utf8').trim()}`,
    );
  }
  return decompressed.stdout;
}

function runBsdtarOnBuffer(tarBuffer, pkgPath, bsdtarArgs, { binary = false } = {}) {
  const tarRes = spawnSync('bsdtar', bsdtarArgs, {
    input: tarBuffer,
    ...(binary ? {} : { encoding: 'utf8' }),
    maxBuffer: 64 * 1024 * 1024,
    env: { ...process.env, LC_ALL: 'C', COPYFILE_DISABLE: '1' },
  });
  if (tarRes.error) {
    throw new Error(`Failed to execute bsdtar: ${tarRes.error.message}`);
  }
  if (tarRes.status !== 0) {
    const errMsg = binary ? tarRes.stderr.toString('utf8').trim() : tarRes.stderr.trim();
    throw new Error(`bsdtar failed on ${pkgPath}: ${errMsg}`);
  }
  return tarRes.stdout;
}

/**
 * 校验生成的 `.pkg.tar.zst`：可读、元数据前置、无路径穿越、条目与 `.PKGINFO`/`.MTREE`/`.INSTALL` 齐备。
 */
export function verifyPacmanPackage(pkgPath) {
  if (!existsSync(pkgPath) || !statSync(pkgPath).isFile()) {
    throw new Error(`Pacman package not found: ${pkgPath}`);
  }
  // 单次解压后复用内存 tar 缓冲区，避免 5 次重复启动 zstd 解压整个包
  const tarBuffer = decompressZstdPackage(pkgPath);
  const rawList = runBsdtarOnBuffer(tarBuffer, pkgPath, ['-tf', '-']);
  const entries = rawList
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .map(ensureSafeArchiveEntry);

  if (entries.length === 0) {
    throw new Error(`Pacman package is empty: ${pkgPath}`);
  }

  for (let i = 0; i < REQUIRED_METADATA_ORDER.length; i += 1) {
    const expected = REQUIRED_METADATA_ORDER[i];
    if (entries[i] !== expected) {
      throw new Error(
        `Metadata ordering violation in ${pkgPath}: expected entry #${i + 1} to be "${expected}", got "${entries[i] ?? '<missing>'}"`,
      );
    }
  }

  const entrySet = new Set(entries);
  for (const rel of REQUIRED_PAYLOAD_FILES) {
    if (!entrySet.has(rel)) {
      throw new Error(`Missing required payload file "${rel}" in ${pkgPath}`);
    }
  }
  const installSourceText = runBsdtarOnBuffer(tarBuffer, pkgPath, [
    '-xOf',
    '-',
    INSTALL_SOURCE_REL,
  ]);
  if (installSourceText !== 'pacman\n') {
    throw new Error(
      `Invalid ${INSTALL_SOURCE_REL} content in ${pkgPath}: expected "pacman\\n", got ${JSON.stringify(installSourceText)}`,
    );
  }

  const hasDesktop = entries.some(
    (entry) => entry.startsWith('usr/share/applications/') && entry.endsWith('.desktop'),
  );
  if (!hasDesktop) {
    throw new Error(`Missing .desktop entry under usr/share/applications/ in ${pkgPath}`);
  }
  const hasIcon = entries.some(
    (entry) =>
      entry.startsWith('usr/share/icons/hicolor/') &&
      entry.includes('/apps/') &&
      entry.endsWith('.png'),
  );
  if (!hasIcon) {
    throw new Error(`Missing hicolor PNG icon under usr/share/icons/hicolor/ in ${pkgPath}`);
  }

  const pkgInfoText = runBsdtarOnBuffer(tarBuffer, pkgPath, ['-xOf', '-', '.PKGINFO']);
  const foundKeys = new Set();
  for (const line of pkgInfoText.split(/\r?\n/)) {
    const match = line.match(/^([a-z0-9_]+)\s*=\s*(.+)$/);
    if (match) {
      foundKeys.add(match[1]);
    }
  }
  for (const key of REQUIRED_PKGINFO_KEYS) {
    if (!foundKeys.has(key)) {
      throw new Error(`.PKGINFO missing required key "${key}" in ${pkgPath}`);
    }
  }

  const installText = runBsdtarOnBuffer(tarBuffer, pkgPath, ['-xOf', '-', '.INSTALL']);
  if (!installText.includes('post_install')) {
    throw new Error(`.INSTALL missing post_install() hook in ${pkgPath}`);
  }

  const mtreeBytes = runBsdtarOnBuffer(tarBuffer, pkgPath, ['-xOf', '-', '.MTREE'], {
    binary: true,
  });
  if (mtreeBytes.length === 0) {
    throw new Error(`Failed to extract .MTREE from ${pkgPath}`);
  }
  const mtreeGunzip = spawnSync('gzip', ['-dc'], {
    input: mtreeBytes,
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
  });
  if (mtreeGunzip.error) {
    throw new Error(`Failed to execute gzip while verifying .MTREE: ${mtreeGunzip.error.message}`);
  }
  if (mtreeGunzip.status !== 0 || !mtreeGunzip.stdout.startsWith('#mtree')) {
    throw new Error(`.MTREE in ${pkgPath} is not a valid gzip-compressed mtree manifest`);
  }

  return {
    entries,
    entryCount: entries.length,
    pkgInfoKeys: [...foundKeys].sort(),
  };
}

function copyIntoStage(srcPath, destPath, mode) {
  if (!existsSync(srcPath)) {
    throw new Error(`Required input file not found: ${srcPath}`);
  }
  mkdirSync(path.dirname(destPath), { recursive: true });
  cpSync(srcPath, destPath);
  if (mode !== undefined) {
    chmodSync(destPath, mode);
  }
}

/**
 * 构建并校验 Arch Linux `.pkg.tar.zst`。
 */
export function buildArchPacmanPackage({
  version,
  arch,
  out,
  debPath = '',
  stageDir = '',
  daemonPath = '',
  cliPath = '',
  pkgbuildPath = DEFAULT_PKGBUILD,
  installScriptPath = DEFAULT_INSTALL_SCRIPT,
  servicePath = DEFAULT_SERVICE_FILE,
  licensePath = DEFAULT_LICENSE_FILE,
  packager = DEFAULT_PACKAGER,
  builddate,
}) {
  if (!SUPPORTED_ARCHES.has(arch)) {
    throw new Error(
      `Unsupported arch "${arch}": expected one of ${[...SUPPORTED_ARCHES].join(', ')}`,
    );
  }
  if (Boolean(debPath) === Boolean(stageDir)) {
    throw new Error('Specify exactly one of --deb or --stage-dir');
  }
  if (!out) {
    throw new Error('Missing required --out <path>');
  }

  const pkgbuildContent = readFileSync(pkgbuildPath, 'utf8');
  const meta = parsePkgbuild(pkgbuildContent);
  const pkgver = toPacmanPkgver(version, meta.pkgrel);
  let resolvedBuildDate;
  if (builddate !== undefined && builddate !== '') {
    resolvedBuildDate = Number.parseInt(String(builddate), 10);
  } else if (process.env.SOURCE_DATE_EPOCH) {
    resolvedBuildDate = Number.parseInt(process.env.SOURCE_DATE_EPOCH, 10);
  } else {
    resolvedBuildDate = Math.floor(Date.now() / 1000);
  }

  if (!Number.isFinite(resolvedBuildDate) || resolvedBuildDate <= 0) {
    throw new Error(`Invalid builddate: ${builddate}`);
  }

  const workDir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-pacman-build-'));
  try {
    const pkgRoot = path.join(workDir, 'pkgroot');
    mkdirSync(pkgRoot, { recursive: true });

    if (debPath) {
      if (!existsSync(debPath)) {
        throw new Error(`DEB package not found: ${debPath}`);
      }
      const debExtractDir = path.join(workDir, 'deb-extract');
      mkdirSync(debExtractDir, { recursive: true });
      runCommand('dpkg-deb', ['-x', debPath, debExtractDir]);
      copyIntoStage(
        path.join(debExtractDir, 'usr', 'bin', 'mm3a-studio'),
        path.join(pkgRoot, 'usr', 'bin', 'mm3a-studio'),
        0o755,
      );

      const appsSrc = path.join(debExtractDir, 'usr', 'share', 'applications');
      if (existsSync(appsSrc)) {
        cpSync(appsSrc, path.join(pkgRoot, 'usr', 'share', 'applications'), { recursive: true });
      }
      const iconsSrc = path.join(debExtractDir, 'usr', 'share', 'icons', 'hicolor');
      if (existsSync(iconsSrc)) {
        cpSync(iconsSrc, path.join(pkgRoot, 'usr', 'share', 'icons', 'hicolor'), {
          recursive: true,
        });
      }
      const udevSrc = path.join(
        debExtractDir,
        'usr',
        'lib',
        'udev',
        'rules.d',
        '70-mm3a-studio.rules',
      );
      copyIntoStage(
        udevSrc,
        path.join(pkgRoot, 'usr', 'lib', 'udev', 'rules.d', '70-mm3a-studio.rules'),
        0o644,
      );
    } else {
      if (!existsSync(stageDir)) {
        throw new Error(`Stage directory not found: ${stageDir}`);
      }
      cpSync(stageDir, pkgRoot, { recursive: true });
    }

    if (daemonPath) {
      copyIntoStage(daemonPath, path.join(pkgRoot, 'usr', 'bin', 'mm3a-daemon'), 0o755);
    }
    if (cliPath) {
      copyIntoStage(cliPath, path.join(pkgRoot, 'usr', 'bin', 'mm3a-cli'), 0o755);
    }
    if (servicePath) {
      const destService = path.join(
        pkgRoot,
        'usr',
        'lib',
        'systemd',
        'user',
        'mm3a-daemon.service',
      );
      if (existsSync(servicePath)) {
        copyIntoStage(servicePath, destService, 0o644);
      } else if (!existsSync(destService)) {
        throw new Error(`Systemd unit file not found: ${servicePath}`);
      }
    }
    if (licensePath && existsSync(licensePath)) {
      copyIntoStage(
        licensePath,
        path.join(pkgRoot, 'usr', 'share', 'licenses', meta.pkgname, 'LICENSE'),
        0o644,
      );
    }

    const installSourcePath = path.join(pkgRoot, INSTALL_SOURCE_REL);
    mkdirSync(path.dirname(installSourcePath), { recursive: true });
    writeFileSync(installSourcePath, 'pacman\n', { encoding: 'utf8', mode: 0o644 });
    chmodSync(installSourcePath, 0o644);

    // 检查必需负载文件是否已就绪
    for (const rel of REQUIRED_PAYLOAD_FILES) {
      const abs = path.join(pkgRoot, rel);
      if (!existsSync(abs)) {
        throw new Error(`Missing required staged file "${rel}" before packing`);
      }
    }

    const size = computeInstalledSize(pkgRoot);
    const pkgInfo = renderPkgInfo({
      meta,
      pkgver,
      arch,
      size,
      builddate: resolvedBuildDate,
      packager,
    });
    writeFileSync(path.join(pkgRoot, '.PKGINFO'), pkgInfo, { encoding: 'utf8', mode: 0o644 });
    copyIntoStage(installScriptPath, path.join(pkgRoot, '.INSTALL'), 0o644);

    // 收集除 `.MTREE` 外的所有条目，保证元数据在 `.MTREE` 与最终归档中均处于确定性顺序
    const payloadEntries = collectRelativeEntries(pkgRoot)
      .map((item) => item.rel)
      .filter((rel) => !rel.startsWith('.'));

    const mtreeTargets = ['.PKGINFO', '.INSTALL', ...payloadEntries];
    const mtreeListPath = path.join(workDir, 'mtree-files.txt');
    writeFileSync(mtreeListPath, `${mtreeTargets.join('\n')}\n`, 'utf8');

    runCommand(
      'bsdtar',
      [
        '-czf',
        '.MTREE',
        '--format=mtree',
        '--options=!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link',
        '--no-recursion',
        '--uid',
        '0',
        '--gid',
        '0',
        '--uname',
        'root',
        '--gname',
        'root',
        '-T',
        mtreeListPath,
      ],
      { cwd: pkgRoot },
    );

    const archiveTargets = ['.PKGINFO', '.MTREE', '.INSTALL', ...payloadEntries];
    const archiveListPath = path.join(workDir, 'archive-files.txt');
    writeFileSync(archiveListPath, `${archiveTargets.join('\n')}\n`, 'utf8');

    const tarOut = spawnSync(
      'bsdtar',
      [
        '-cf',
        '-',
        '--format=pax',
        '--numeric-owner',
        '--uid',
        '0',
        '--gid',
        '0',
        '--uname',
        '',
        '--gname',
        '',
        '--no-recursion',
        '-T',
        archiveListPath,
      ],
      {
        cwd: pkgRoot,
        maxBuffer: 256 * 1024 * 1024,
        env: { ...process.env, LC_ALL: 'C', COPYFILE_DISABLE: '1' },
      },
    );
    if (tarOut.error) {
      throw new Error(`Failed to execute bsdtar: ${tarOut.error.message}`);
    }
    if (tarOut.status !== 0) {
      throw new Error(`bsdtar archive creation failed: ${tarOut.stderr.toString('utf8').trim()}`);
    }

    const absOut = path.resolve(out);
    mkdirSync(path.dirname(absOut), { recursive: true });
    const zstdRes = spawnSync('zstd', ['-q', '-f', '-T0', '-19', '-o', absOut], {
      input: tarOut.stdout,
      maxBuffer: 16 * 1024 * 1024,
      env: { ...process.env, LC_ALL: 'C' },
    });
    if (zstdRes.error) {
      throw new Error(`Failed to execute zstd: ${zstdRes.error.message}`);
    }
    if (zstdRes.status !== 0) {
      throw new Error(`zstd compression failed: ${zstdRes.stderr.toString('utf8').trim()}`);
    }

    const verification = verifyPacmanPackage(absOut);
    return {
      outPath: absOut,
      pkgver,
      arch,
      size,
      entryCount: verification.entryCount,
    };
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
}

function parseCliArgs(argv) {
  const opts = {
    version: '',
    arch: '',
    debPath: '',
    stageDir: '',
    daemonPath: '',
    cliPath: '',
    out: '',
    verify: '',
    pkgbuildPath: DEFAULT_PKGBUILD,
    installScriptPath: DEFAULT_INSTALL_SCRIPT,
    servicePath: DEFAULT_SERVICE_FILE,
    licensePath: DEFAULT_LICENSE_FILE,
    packager: DEFAULT_PACKAGER,
    builddate: '',
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    const next = () => {
      if (i + 1 >= argv.length) {
        throw new Error(`Missing value for option ${arg}`);
      }
      i += 1;
      return argv[i];
    };
    switch (arg) {
      case '--version':
        opts.version = next();
        break;
      case '--arch':
        opts.arch = next();
        break;
      case '--deb':
        opts.debPath = next();
        break;
      case '--stage-dir':
        opts.stageDir = next();
        break;
      case '--daemon':
        opts.daemonPath = next();
        break;
      case '--cli':
        opts.cliPath = next();
        break;
      case '--pkgbuild':
        opts.pkgbuildPath = next();
        break;
      case '--install-script':
        opts.installScriptPath = next();
        break;
      case '--service':
        opts.servicePath = next();
        break;
      case '--license':
        opts.licensePath = next();
        break;
      case '--packager':
        opts.packager = next();
        break;
      case '--build-date':
        opts.builddate = next();
        break;
      case '--out':
        opts.out = next();
        break;
      case '--verify':
        opts.verify = next();
        break;
      case '-h':
      case '--help':
        console.log(
          [
            'Usage:',
            '  node scripts/build_arch_pacman_pkg.mjs --version <ver> --arch <x86_64|aarch64> (--deb <path> | --stage-dir <dir>) --out <file.pkg.tar.zst> [--daemon <bin>] [--cli <bin>] [--pkgbuild <path>] [--install-script <path>] [--service <path>] [--license <path>] [--build-date <epoch>]',
            '  node scripts/build_arch_pacman_pkg.mjs --verify <file.pkg.tar.zst>',
          ].join('\n'),
        );
        process.exit(0);
        break;
      default:
        throw new Error(`Unknown CLI argument: ${arg}`);
    }
  }
  return opts;
}

function main() {
  const opts = parseCliArgs(process.argv.slice(2));
  if (opts.verify) {
    const info = verifyPacmanPackage(opts.verify);
    console.log(
      `Verified pacman package ${opts.verify} (${info.entryCount} entries, metadata: ${REQUIRED_METADATA_ORDER.join(', ')})`,
    );
    return;
  }

  const res = buildArchPacmanPackage(opts);
  console.log(
    `Built & verified ${res.outPath} (pkgver=${res.pkgver}, arch=${res.arch}, size=${res.size} bytes, ${res.entryCount} entries)`,
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (err) {
    console.error(`[build_arch_pacman_pkg] ${err instanceof Error ? err.message : String(err)}`);
    process.exit(1);
  }
}

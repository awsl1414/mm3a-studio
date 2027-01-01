#!/usr/bin/env node
/**
 * Windows x64 双安装包（NSIS + MSI）零重编构建与版本映射脚本。
 *
 * 原因：
 * - Windows Installer（WiX）`ProductVersion` 仅接受纯数字 `Major.Minor.Patch.Build`（每段 <= 65535），
 *   拒绝 `-rc.N`；Tauri 2 的 WiX 打包器会把 `X.Y.Z-N` 直接转为 `X.Y.Z.N`。
 * - 第一阶段用真实 SemVer（如 `1.0.0-rc.2`）执行 `tauri build --bundles nsis`，保证运行时
 *   `mm3a-studio.exe` 上报真实版本，并在配置私钥时生成 NSIS 自动更新签名（`.exe.sig`）。
 * - 第二阶段用 `tauri bundle --bundles msi` 直接复用已编译二进制（零重编 Rust），强制关闭
 *   `bundle.createUpdaterArtifacts`（Windows 自动更新只走 NSIS `.exe.sig`），并仅在预览版覆盖
 *   顶层 `version` 为 `X.Y.Z-N`。
 */

import { spawnSync } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

export const WINDOWS_TARGET = 'x86_64-pc-windows-msvc';
export const STABLE_VERSION_RE = /^[0-9]+\.[0-9]+\.[0-9]+$/;
export const RC_VERSION_RE = /^([0-9]+\.[0-9]+\.[0-9]+)-rc\.([1-9][0-9]*)$/;
export const MAX_MSI_PRERELEASE_NUM = 65535;
const DEFAULT_TIMESTAMP_URL = 'http://timestamp.digicert.com';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const DEFAULT_REPO_ROOT = path.resolve(__dirname, '..');

/**
 * 将发布版本确定性映射为 Tauri 2 WiX MSI 兼容版本。
 * - 正式版 `X.Y.Z` 原样返回；
 * - 预览版 `X.Y.Z-rc.N`（1 <= N <= 65535）映射为 `X.Y.Z-N`；
 * - 其他格式或越界值一律 fail-closed 抛错。
 */
export function toWindowsMsiVersion(version) {
  if (typeof version !== 'string') {
    throw new Error(`Invalid Windows release version: expected string, got ${typeof version}`);
  }
  const trimmed = version.trim();
  if (STABLE_VERSION_RE.test(trimmed)) {
    return trimmed;
  }
  const rcMatch = trimmed.match(RC_VERSION_RE);
  if (rcMatch) {
    const [, baseVersion, rcNumStr] = rcMatch;
    const rcNum = Number.parseInt(rcNumStr, 10);
    if (!Number.isSafeInteger(rcNum) || rcNum < 1 || rcNum > MAX_MSI_PRERELEASE_NUM) {
      throw new Error(
        `Invalid Windows MSI prerelease number in "${trimmed}": rc number must be an integer between 1 and ${MAX_MSI_PRERELEASE_NUM}.`,
      );
    }
    return `${baseVersion}-${rcNum}`;
  }
  throw new Error(
    `Invalid Windows release version "${trimmed}": only "X.Y.Z" (stable) and "X.Y.Z-rc.N" (1 <= N <= ${MAX_MSI_PRERELEASE_NUM}) are allowed for MSI bundling.`,
  );
}

export function buildWindowsOverlays({ version, hasUpdaterKey, certThumbprint }) {
  const msiVersion = toWindowsMsiVersion(version);
  const normalizedThumbprint = typeof certThumbprint === 'string' ? certThumbprint.trim() : '';

  const noUpdaterOverlay = hasUpdaterKey ? null : { bundle: { createUpdaterArtifacts: false } };
  const signOverlay = normalizedThumbprint
    ? {
        bundle: {
          windows: {
            certificateThumbprint: normalizedThumbprint,
            digestAlgorithm: 'sha256',
            timestampUrl: DEFAULT_TIMESTAMP_URL,
          },
        },
      }
    : null;

  const msiOverlay = {
    bundle: {
      createUpdaterArtifacts: false,
    },
  };
  if (msiVersion !== version.trim()) {
    msiOverlay.version = msiVersion;
  }

  return { msiVersion, noUpdaterOverlay, signOverlay, msiOverlay };
}

export function buildNsisEnv(baseEnv, hasUpdaterKey) {
  const nextEnv = { ...baseEnv };
  if (!hasUpdaterKey) {
    delete nextEnv.TAURI_SIGNING_PRIVATE_KEY;
    delete nextEnv.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  }
  return nextEnv;
}

export function buildMsiEnv(baseEnv) {
  const nextEnv = { ...baseEnv };
  delete nextEnv.TAURI_SIGNING_PRIVATE_KEY;
  delete nextEnv.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  return nextEnv;
}

export function buildTauriPassArgs({ pass, overlayPaths = [], target = WINDOWS_TARGET }) {
  const configArgs = overlayPaths.flatMap((overlayPath) => ['--config', overlayPath]);
  if (pass === 'nsis') {
    return ['build', '--target', target, '--bundles', 'nsis', '--ci', ...configArgs];
  }
  if (pass === 'msi') {
    return ['bundle', '--target', target, '--bundles', 'msi', '--ci', ...configArgs];
  }
  throw new Error(`Unsupported Windows Tauri pass: ${String(pass)}`);
}

/**
 * 直接用当前 Node 进程驱动本地 `@tauri-apps/cli/tauri.js`，避免 Windows 下
 * `spawn('pnpm', ..., { shell: true })` 触发 DEP0190 与参数转义风险。
 */
export function resolveTauriCliCommand(repoRoot) {
  const studioDir = path.join(repoRoot, 'apps', 'studio');
  const tauriJs = path.join(studioDir, 'node_modules', '@tauri-apps', 'cli', 'tauri.js');
  if (!existsSync(tauriJs)) {
    throw new Error(
      `Tauri CLI entrypoint not found at ${tauriJs}. Run "pnpm install --frozen-lockfile" first.`,
    );
  }
  return {
    cmd: process.execPath,
    prefixArgs: [tauriJs],
    cwd: studioDir,
  };
}

function defaultRunCommand(cmd, args, { cwd, env }) {
  const result = spawnSync(cmd, args, {
    cwd,
    env,
    stdio: 'inherit',
  });
  if (result.error) {
    throw result.error;
  }
  return result.status ?? 1;
}

function writeOverlayFile(dir, name, payload) {
  const filePath = path.join(dir, name);
  writeFileSync(filePath, `${JSON.stringify(payload, null, 2)}\n`, 'utf8');
  return filePath;
}

function findRequiredArtifact(dir, matcher, description) {
  if (!existsSync(dir)) {
    throw new Error(`Expected ${description} directory not found: ${dir}`);
  }
  const candidates = readdirSync(dir)
    .filter((entry) => matcher(entry))
    .sort();
  for (const name of candidates) {
    const fullPath = path.join(dir, name);
    const stat = statSync(fullPath);
    if (stat.isFile() && stat.size > 0) {
      return fullPath;
    }
  }
  throw new Error(`Expected ${description} not found or empty under ${dir}`);
}

function assertNonEmptyFile(filePath, description) {
  if (!existsSync(filePath)) {
    throw new Error(`Expected ${description} not found: ${filePath}`);
  }
  const stat = statSync(filePath);
  if (!stat.isFile() || stat.size === 0) {
    throw new Error(`Expected ${description} is not a non-empty file: ${filePath}`);
  }
}

export function runWindowsReleaseBuild({
  repoRoot = DEFAULT_REPO_ROOT,
  tag,
  version,
  env = process.env,
  hasUpdaterKey = (env.TAURI_SIGNING_PRIVATE_KEY ?? '').trim().length > 0,
  certThumbprint = (env.WINDOWS_CERT_THUMBPRINT ?? '').trim(),
  runCommand = defaultRunCommand,
  resolveTauriCli = resolveTauriCliCommand,
  logger = console,
} = {}) {
  const cleanTag = typeof tag === 'string' ? tag.trim() : '';
  const cleanVersion = typeof version === 'string' ? version.trim() : '';
  if (!cleanTag) {
    throw new Error('Missing required TAG environment variable.');
  }
  if (!cleanVersion) {
    throw new Error('Missing required VERSION environment variable.');
  }
  if (cleanTag !== `v${cleanVersion}`) {
    throw new Error(
      `Release metadata mismatch: TAG="${cleanTag}" does not match vVERSION="v${cleanVersion}".`,
    );
  }

  const { msiVersion, noUpdaterOverlay, signOverlay, msiOverlay } = buildWindowsOverlays({
    version: cleanVersion,
    hasUpdaterKey,
    certThumbprint,
  });

  if (msiVersion !== cleanVersion) {
    logger.log(
      `Windows MSI version override enabled: runtime/NSIS="${cleanVersion}" -> MSI="${msiVersion}".`,
    );
  } else {
    logger.log(`Windows MSI version matches release version: "${msiVersion}".`);
  }

  if (hasUpdaterKey) {
    logger.log(
      'TAURI_SIGNING_PRIVATE_KEY configured; enabling Windows NSIS updater signature (.sig).',
    );
  } else {
    logger.log(
      'TAURI_SIGNING_PRIVATE_KEY not configured; disabling Tauri updater artifacts for Windows build.',
    );
  }

  if (certThumbprint) {
    logger.log(
      'WINDOWS_CERT_THUMBPRINT detected; Authenticode signing enabled for NSIS and MSI installers.',
    );
  } else {
    logger.log('WINDOWS_CERT_THUMBPRINT not configured; building unsigned Windows installers.');
  }

  const distDir = path.join(repoRoot, 'dist-release');
  mkdirSync(distDir, { recursive: true });

  const workTmp = mkdtempSync(path.join(os.tmpdir(), 'mm3a-win-release-'));
  const copiedFiles = [];

  try {
    const tauriCli = resolveTauriCli(repoRoot);
    const signOverlayPath = signOverlay
      ? writeOverlayFile(workTmp, 'tauri.winsign.json', signOverlay)
      : null;

    // Pass 1: Compile with true SemVer version and bundle NSIS (+ updater .sig when key exists).
    const nsisOverlayPaths = [];
    if (noUpdaterOverlay) {
      nsisOverlayPaths.push(writeOverlayFile(workTmp, 'tauri.no-updater.json', noUpdaterOverlay));
    }
    if (signOverlayPath) {
      nsisOverlayPaths.push(signOverlayPath);
    }
    const nsisArgs = [
      ...tauriCli.prefixArgs,
      ...buildTauriPassArgs({ pass: 'nsis', overlayPaths: nsisOverlayPaths }),
    ];
    const nsisStatus = runCommand(tauriCli.cmd, nsisArgs, {
      cwd: tauriCli.cwd,
      env: buildNsisEnv(env, hasUpdaterKey),
    });
    if (nsisStatus !== 0) {
      throw new Error(`tauri build (nsis) failed with exit code ${nsisStatus}`);
    }

    const nsisDir = path.join(repoRoot, 'target', WINDOWS_TARGET, 'release', 'bundle', 'nsis');
    const exePath = findRequiredArtifact(
      nsisDir,
      (name) => name.endsWith('-setup.exe'),
      'Windows NSIS -setup.exe installer',
    );
    const exeDest = path.join(distDir, `MM3A-Studio-${cleanTag}-x64-setup.exe`);
    copyFileSync(exePath, exeDest);
    copiedFiles.push(exeDest);

    if (hasUpdaterKey) {
      const exeSigPath = `${exePath}.sig`;
      assertNonEmptyFile(exeSigPath, 'Windows NSIS updater signature');
      const exeSigDest = path.join(distDir, `MM3A-Studio-${cleanTag}-x64-setup.exe.sig`);
      copyFileSync(exeSigPath, exeSigDest);
      copiedFiles.push(exeSigDest);
    }

    // Pass 2: Package MSI without recompiling Rust; updater artifacts stay disabled for MSI.
    const msiOverlayPaths = [writeOverlayFile(workTmp, 'tauri.msi.json', msiOverlay)];
    if (signOverlayPath) {
      msiOverlayPaths.push(signOverlayPath);
    }
    const msiArgs = [
      ...tauriCli.prefixArgs,
      ...buildTauriPassArgs({ pass: 'msi', overlayPaths: msiOverlayPaths }),
    ];
    const msiStatus = runCommand(tauriCli.cmd, msiArgs, {
      cwd: tauriCli.cwd,
      env: buildMsiEnv(env),
    });
    if (msiStatus !== 0) {
      throw new Error(`tauri bundle (msi) failed with exit code ${msiStatus}`);
    }

    const msiDir = path.join(repoRoot, 'target', WINDOWS_TARGET, 'release', 'bundle', 'msi');
    const msiPath = findRequiredArtifact(
      msiDir,
      (name) => name.endsWith('.msi'),
      'Windows .msi installer',
    );
    const msiDest = path.join(distDir, `MM3A-Studio-${cleanTag}-x64.msi`);
    copyFileSync(msiPath, msiDest);
    copiedFiles.push(msiDest);

    return { msiVersion, copiedFiles };
  } finally {
    rmSync(workTmp, { recursive: true, force: true });
  }
}

function main() {
  runWindowsReleaseBuild({
    tag: process.env.TAG,
    version: process.env.VERSION,
    env: process.env,
  });
}

const isEntrypoint =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}

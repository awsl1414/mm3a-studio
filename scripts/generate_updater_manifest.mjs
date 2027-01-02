#!/usr/bin/env node
/**
 * 确定性生成 Tauri 2 Updater `latest.json` 清单：
 * 汇集四端桌面签名产物（`darwin-aarch64` / `windows-x86_64` / `linux-x86_64` / `linux-aarch64`）的 `.sig`
 * Minisign 签名与 GitHub Releases 下载直链，供客户端验签自升级消费。
 */

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { pathToFileURL } from 'node:url';

export const DEFAULT_REPO = 'awsl1414/mm3a-studio';

const SEMVER_RE = /^[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const REPO_RE = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;

/**
 * 规范化校验发布版本号（不含前导 `v`）与 Git tag（必须等于 `v<version>`）。
 */
export function validateVersionAndTag(version, tag) {
  const cleanVersion = String(version ?? '').trim();
  if (!SEMVER_RE.test(cleanVersion)) {
    throw new Error(`Invalid version "${version}": expected SemVer without leading "v"`);
  }
  const cleanTag = String(tag ?? `v${cleanVersion}`).trim();
  if (cleanTag !== `v${cleanVersion}`) {
    throw new Error(`Tag "${cleanTag}" does not match expected "v${cleanVersion}"`);
  }
  return { version: cleanVersion, tag: cleanTag };
}

export function validateRepo(repo) {
  const clean = String(repo ?? DEFAULT_REPO).trim();
  if (!REPO_RE.test(clean)) {
    throw new Error(`Invalid GitHub repository "${repo}": expected "<owner>/<repo>"`);
  }
  return clean;
}

/**
 * 返回四大桌面目标平台的确定性发行包与 `.sig` 文件名映射。
 */
export function expectedPlatformArtifacts(tag) {
  return [
    {
      target: 'darwin-aarch64',
      bundleFile: `MM3A-Studio-${tag}-aarch64.app.tar.gz`,
      sigFile: `MM3A-Studio-${tag}-aarch64.app.tar.gz.sig`,
    },
    {
      target: 'windows-x86_64',
      bundleFile: `MM3A-Studio-${tag}-x64-setup.exe`,
      sigFile: `MM3A-Studio-${tag}-x64-setup.exe.sig`,
    },
    {
      target: 'linux-x86_64',
      bundleFile: `MM3A-Studio-${tag}-amd64.AppImage`,
      sigFile: `MM3A-Studio-${tag}-amd64.AppImage.sig`,
    },
    {
      target: 'linux-aarch64',
      bundleFile: `MM3A-Studio-${tag}-arm64.AppImage`,
      sigFile: `MM3A-Studio-${tag}-arm64.AppImage.sig`,
    },
  ];
}

function normalizeSignature(raw, sigPath) {
  const trimmed = raw.trim();
  if (!trimmed) {
    throw new Error(`Signature file is empty: ${sigPath}`);
  }
  if (/[\0]/.test(trimmed)) {
    throw new Error(`Signature file contains invalid NUL bytes: ${sigPath}`);
  }
  // Tauri 2 updater 要求标准 Base64 编码的 2 行 Minisign 信封（首行以 `untrusted comment:` 开头）
  const compact = trimmed.replace(/\s+/g, '');
  if (compact.length % 4 !== 0 || !/^[A-Za-z0-9+/]+={0,2}$/.test(compact)) {
    throw new Error(`Signature file is not valid Base64: ${sigPath}`);
  }
  const decoded = Buffer.from(compact, 'base64').toString('utf8');
  const lines = decoded.split(/\r?\n/).filter((line) => line.trim().length > 0);
  if (lines.length < 2 || !lines[0].startsWith('untrusted comment:')) {
    throw new Error(
      `Signature file does not decode to a valid Tauri Minisign envelope ("untrusted comment:" + signature line): ${sigPath}`,
    );
  }
  return trimmed;
}

function normalizePubDate(pubDate) {
  const raw = pubDate ? String(pubDate).trim() : new Date().toISOString();
  const parsed = Date.parse(raw);
  if (Number.isNaN(parsed)) {
    throw new Error(`Invalid pub_date "${pubDate}": expected ISO-8601 timestamp`);
  }
  return new Date(parsed).toISOString();
}

/**
 * 扫描 `assetsDir` 中的桌面更新包与 `.sig` 签名对，构造严格符合 Tauri 2 规范的 `latest.json` 对象。
 *
 * - 若存在 `.sig` 但缺少对应归档文件：fail-closed 抛错；
 * - 若 `requireAllPlatforms` 为 true 且四端未齐备：fail-closed 抛错；
 * - 若无任何 `.sig` 且 `allowEmpty` 为 true：返回 `null`（便于未配置私钥时优雅跳过）。
 */
export function buildUpdaterManifest({
  version,
  tag,
  assetsDir,
  repo = DEFAULT_REPO,
  notes = '',
  pubDate,
  requireAllPlatforms = false,
  allowEmpty = false,
}) {
  const { version: cleanVersion, tag: cleanTag } = validateVersionAndTag(version, tag);
  const cleanRepo = validateRepo(repo);
  if (!assetsDir || !existsSync(assetsDir)) {
    throw new Error(`Assets directory does not exist: ${assetsDir}`);
  }

  const specs = expectedPlatformArtifacts(cleanTag);
  const platforms = {};
  const missingTargets = [];

  for (const spec of specs) {
    const bundlePath = path.join(assetsDir, spec.bundleFile);
    const sigPath = path.join(assetsDir, spec.sigFile);
    const hasSig = existsSync(sigPath);
    const hasBundle = existsSync(bundlePath);

    if (!hasSig) {
      missingTargets.push(spec.target);
      continue;
    }
    if (!hasBundle) {
      throw new Error(
        `Found signature "${spec.sigFile}" for ${spec.target}, but matching bundle "${spec.bundleFile}" is missing in ${assetsDir}`,
      );
    }

    const signature = normalizeSignature(readFileSync(sigPath, 'utf8'), sigPath);
    const url = `https://github.com/${cleanRepo}/releases/download/${cleanTag}/${spec.bundleFile}`;
    platforms[spec.target] = {
      signature,
      url,
    };
  }

  const foundTargets = Object.keys(platforms);
  if (requireAllPlatforms && missingTargets.length > 0) {
    throw new Error(
      `Missing required updater signatures for platforms: ${missingTargets.join(', ')}`,
    );
  }
  if (foundTargets.length === 0) {
    if (allowEmpty) {
      return null;
    }
    throw new Error(
      `No desktop updater .sig artifacts found in ${assetsDir} (expected any of: ${specs.map((s) => s.sigFile).join(', ')})`,
    );
  }

  const cleanNotes =
    String(notes ?? '').trim() || `MM3A Studio ${cleanTag} desktop release update.`;

  return {
    version: cleanVersion,
    notes: cleanNotes,
    pub_date: normalizePubDate(pubDate),
    platforms,
  };
}

function parseCliArgs(argv) {
  const opts = {
    version: '',
    tag: '',
    assetsDir: '',
    repo: DEFAULT_REPO,
    notes: '',
    notesFile: '',
    pubDate: '',
    out: '',
    requireAllPlatforms: false,
    allowEmpty: false,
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
      case '--tag':
        opts.tag = next();
        break;
      case '--assets-dir':
        opts.assetsDir = next();
        break;
      case '--repo':
        opts.repo = next();
        break;
      case '--notes':
        opts.notes = next();
        break;
      case '--notes-file':
        opts.notesFile = next();
        break;
      case '--pub-date':
        opts.pubDate = next();
        break;
      case '--out':
        opts.out = next();
        break;
      case '--require-all-platforms':
        opts.requireAllPlatforms = true;
        break;
      case '--allow-empty':
        opts.allowEmpty = true;
        break;
      case '-h':
      case '--help':
        console.log(
          'Usage: node scripts/generate_updater_manifest.mjs --version <semver> [--tag v<semver>] --assets-dir <dir> [--repo owner/repo] [--notes <text> | --notes-file <path>] [--pub-date <iso>] [--out <path>] [--require-all-platforms] [--allow-empty]',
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
  let notes = opts.notes;
  if (opts.notesFile) {
    notes = readFileSync(opts.notesFile, 'utf8');
  }
  const manifest = buildUpdaterManifest({
    version: opts.version,
    tag: opts.tag || `v${opts.version}`,
    assetsDir: opts.assetsDir,
    repo: opts.repo,
    notes,
    pubDate: opts.pubDate || undefined,
    requireAllPlatforms: opts.requireAllPlatforms,
    allowEmpty: opts.allowEmpty,
  });

  if (!manifest) {
    console.log(
      `No updater .sig files found in ${opts.assetsDir}; skipped generating latest.json (--allow-empty).`,
    );
    return;
  }

  const outPath = opts.out || path.join(opts.assetsDir, 'latest.json');
  writeFileSync(outPath, `${JSON.stringify(manifest, null, 2)}\n`, 'utf8');
  console.log(
    `Generated ${outPath} for v${manifest.version} with platforms: ${Object.keys(manifest.platforms).join(', ')}`,
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (err) {
    console.error(
      `[generate_updater_manifest] ${err instanceof Error ? err.message : String(err)}`,
    );
    process.exit(1);
  }
}

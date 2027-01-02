#!/usr/bin/env node
/**
 * 同步并校验全仓库 6 处版本号真相源（SSOT）的零依赖 Node 24 CLI。
 *
 * 同步范围：
 *   1. Cargo.toml（仅 `[workspace.package]` 下的 `version`）
 *   2. package.json
 *   3. apps/studio/package.json
 *   4. apps/studio/src-tauri/tauri.conf.json
 *   5. apps/site/package.json
 *   6. packaging/linux/PKGBUILD（`_tagver`、`pkgver`、`pkgrel=1` 与引用 `${_tagver}` 的 `source=`）
 *
 * 本脚本严禁自动执行 `git commit` / `git tag` / `git push`，仅写盘（或 `--dry-run` 预览）并打印手动指引。
 */

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { pathToFileURL } from 'node:url';
import { RC_VERSION_RE, STABLE_VERSION_RE, toPacmanPkgver } from './build_arch_pacman_pkg.mjs';

const DEFAULT_REPO_ROOT = path.resolve(import.meta.dirname, '..');
const EXPECTED_PKGBUILD_SOURCE_LINE =
  // biome-ignore lint/suspicious/noTemplateCurlyInString: PKGBUILD Bash 变量占位符，需保持原样匹配与写入
  'source=("${pkgname}-${_tagver}.tar.gz::${url}/archive/refs/tags/v${_tagver}.tar.gz")';

const JSON_MANIFEST_PATHS = [
  'package.json',
  'apps/studio/package.json',
  'apps/studio/src-tauri/tauri.conf.json',
  'apps/site/package.json',
];

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

export function normalizeSemver(rawVersion) {
  const version = String(rawVersion ?? '')
    .trim()
    .replace(/^v/, '');
  if (!STABLE_VERSION_RE.test(version) && !RC_VERSION_RE.test(version)) {
    throw new Error(
      `Invalid version "${rawVersion}": only "X.Y.Z" (stable) and "X.Y.Z-rc.N" (preview, N >= 1) are allowed; alpha/beta/rc.0/custom suffixes are rejected`,
    );
  }
  return version;
}

export function toPkgbuildPkgver(rawVersion) {
  const version = normalizeSemver(rawVersion);
  return toPacmanPkgver(version, '1').replace(/-1$/, '');
}

export function isPrereleaseVersion(rawVersion) {
  const version = normalizeSemver(rawVersion);
  return RC_VERSION_RE.test(version);
}

function readCargoWorkspaceVersion(content) {
  const sectionMatch = /^\[workspace\.package\][^\n]*\r?\n([\s\S]*?)(?=\r?\n\[|$)/m.exec(content);
  if (!sectionMatch) {
    throw new Error('Cargo.toml missing [workspace.package] section');
  }
  const versionMatch = /^([ \t]*version[ \t]*=[ \t]*)"([^"]+)"/m.exec(sectionMatch[1]);
  if (!versionMatch) {
    throw new Error('Cargo.toml [workspace.package] missing version field');
  }
  return versionMatch[2].trim();
}

function replaceCargoWorkspaceVersion(content, nextVersion) {
  const sectionRe = /(^\[workspace\.package\][^\n]*\r?\n)([\s\S]*?)(?=\r?\n\[|$)/m;
  const sectionMatch = sectionRe.exec(content);
  if (!sectionMatch) {
    throw new Error('Cargo.toml missing [workspace.package] section');
  }
  const body = sectionMatch[2];
  const versionRe = /^([ \t]*version[ \t]*=[ \t]*)"([^"]+)"/m;
  const versionMatch = versionRe.exec(body);
  if (!versionMatch) {
    throw new Error('Cargo.toml [workspace.package] missing version field');
  }
  const updatedBody = body.replace(versionRe, (_m, prefix) => `${prefix}"${nextVersion}"`);
  return {
    previous: versionMatch[2].trim(),
    next: nextVersion,
    content: content.replace(sectionRe, (_m, header) => `${header}${updatedBody}`),
  };
}

function readJsonTopLevelVersion(content, relPath) {
  const parsed = JSON.parse(content);
  if (typeof parsed.version !== 'string' || parsed.version.trim() === '') {
    throw new Error(`${relPath} missing string "version" field`);
  }
  return parsed.version.trim();
}

function replaceJsonTopLevelVersion(content, relPath, nextVersion) {
  const previous = readJsonTopLevelVersion(content, relPath);
  // 优先匹配顶层（2 空格或 1 Tab 缩进）"version" 字段，避免误改嵌套对象内的同名键
  const anchoredRe = /^((?: {2}|\t)"version"[ \t]*:[ \t]*)"([^"]+)"/m;
  const fallbackRe = /^([ \t]*"version"[ \t]*:[ \t]*)"([^"]+)"/m;
  const matchRe = anchoredRe.test(content) ? anchoredRe : fallbackRe;
  if (!matchRe.test(content)) {
    throw new Error(`${relPath} could not locate top-level "version" field`);
  }
  const updated = content.replace(matchRe, (_m, prefix) => `${prefix}"${nextVersion}"`);
  const parsedAfter = JSON.parse(updated);
  if (parsedAfter.version !== nextVersion) {
    throw new Error(`${relPath} replacement did not update top-level "version" field`);
  }
  return {
    previous,
    next: nextVersion,
    content: updated,
  };
}

function parsePkgbuildFields(content) {
  const tagverMatch = /^_tagver=([^\s#]+)/m.exec(content);
  const pkgverMatch = /^pkgver=([^\s#]+)/m.exec(content);
  const pkgrelMatch = /^pkgrel=([^\s#]+)/m.exec(content);
  const sourceMatch = /^source=\(([^\n]+)\)/m.exec(content);
  if (!tagverMatch) {
    throw new Error('packaging/linux/PKGBUILD missing _tagver=');
  }
  if (!pkgverMatch) {
    throw new Error('packaging/linux/PKGBUILD missing pkgver=');
  }
  if (!pkgrelMatch) {
    throw new Error('packaging/linux/PKGBUILD missing pkgrel=');
  }
  if (!sourceMatch) {
    throw new Error('packaging/linux/PKGBUILD missing source=(...)');
  }
  return {
    tagver: tagverMatch[1].trim(),
    pkgver: pkgverMatch[1].trim(),
    pkgrel: pkgrelMatch[1].trim(),
    sourceLine: sourceMatch[1].trim(),
  };
}

function resolvePkgbuildSourceTag(sourceLine, pkgver, tagver) {
  const match = /\/archive\/refs\/tags\/(v[^"')/\s]+)\.tar\.gz/.exec(sourceLine);
  if (!match) {
    return null;
  }
  return match[1]
    .replace(/\$\{_tagver\}|\$_tagver/g, tagver)
    .replace(/\$\{pkgver\}|\$pkgver/g, pkgver);
}

function replacePkgbuildVersion(content, nextVersion) {
  const {
    tagver: prevTagver,
    pkgver: prevPkgver,
    pkgrel: prevPkgrel,
    sourceLine,
  } = parsePkgbuildFields(content);
  const nextPkgver = toPkgbuildPkgver(nextVersion);

  let updated = content.replace(/^_tagver=[^\r\n]*/m, `_tagver=${nextVersion}`);
  updated = updated.replace(/^pkgver=[^\r\n]*/m, `pkgver=${nextPkgver}`);
  updated = updated.replace(/^pkgrel=[^\r\n]*/m, 'pkgrel=1');
  updated = updated.replace(/^source=\([^\r\n]*\)/m, EXPECTED_PKGBUILD_SOURCE_LINE);

  return {
    previous: `_tagver=${prevTagver}, ${prevPkgver}-${prevPkgrel}`,
    next: `_tagver=${nextVersion}, ${nextPkgver}-1`,
    previousSource: `source=(${sourceLine})`,
    nextSource: EXPECTED_PKGBUILD_SOURCE_LINE,
    content: updated,
  };
}

export function checkVersions({ rootDir = DEFAULT_REPO_ROOT, expectedVersion = '' } = {}) {
  const cargoPath = path.join(rootDir, 'Cargo.toml');
  const cargoVersion = readCargoWorkspaceVersion(readFileSync(cargoPath, 'utf8'));
  const target = expectedVersion ? normalizeSemver(expectedVersion) : cargoVersion;
  const expectedPkgver = toPkgbuildPkgver(target);
  const expectedSourceTag = `v${target}`;

  const entries = [
    {
      path: 'Cargo.toml',
      actual: cargoVersion,
      expected: target,
      ok: cargoVersion === target,
    },
  ];

  for (const relPath of JSON_MANIFEST_PATHS) {
    const absPath = path.join(rootDir, relPath);
    const actual = readJsonTopLevelVersion(readFileSync(absPath, 'utf8'), relPath);
    entries.push({
      path: relPath,
      actual,
      expected: target,
      ok: actual === target,
    });
  }

  const pkgbuildPath = path.join(rootDir, 'packaging/linux/PKGBUILD');
  const pkgbuild = parsePkgbuildFields(readFileSync(pkgbuildPath, 'utf8'));
  const resolvedSourceTag = resolvePkgbuildSourceTag(
    pkgbuild.sourceLine,
    pkgbuild.pkgver,
    pkgbuild.tagver,
  );
  const actualSourceLine = `source=(${pkgbuild.sourceLine})`;
  const pkgbuildOk =
    pkgbuild.tagver === target &&
    pkgbuild.pkgver === expectedPkgver &&
    pkgbuild.pkgrel === '1' &&
    resolvedSourceTag === expectedSourceTag &&
    actualSourceLine === EXPECTED_PKGBUILD_SOURCE_LINE;
  entries.push({
    path: 'packaging/linux/PKGBUILD',
    actual: `_tagver=${pkgbuild.tagver}, pkgver=${pkgbuild.pkgver}, pkgrel=${pkgbuild.pkgrel}, tag=${resolvedSourceTag ?? '<unrecognized>'}, ${actualSourceLine}`,
    expected: `_tagver=${target}, pkgver=${expectedPkgver}, pkgrel=1, tag=${expectedSourceTag}, ${EXPECTED_PKGBUILD_SOURCE_LINE}`,
    ok: pkgbuildOk,
  });

  const mismatches = entries.filter((entry) => !entry.ok);
  return {
    ok: mismatches.length === 0,
    version: target,
    pkgver: expectedPkgver,
    entries,
    mismatches,
  };
}

export function hasChangelogSection(changelogText, version) {
  const cleanVersion = normalizeSemver(version);
  const headerRe = new RegExp(`^## \\[${escapeRegExp(cleanVersion)}\\]`, 'm');
  return headerRe.test(changelogText);
}

export function bumpVersions({ rootDir = DEFAULT_REPO_ROOT, version, dryRun = false } = {}) {
  const nextVersion = normalizeSemver(version);
  const changes = [];

  const cargoPath = path.join(rootDir, 'Cargo.toml');
  const cargoRaw = readFileSync(cargoPath, 'utf8');
  const cargoRes = replaceCargoWorkspaceVersion(cargoRaw, nextVersion);
  changes.push({
    path: 'Cargo.toml',
    previous: cargoRes.previous,
    next: cargoRes.next,
    changed: cargoRes.content !== cargoRaw,
  });
  if (!dryRun && cargoRes.content !== cargoRaw) {
    writeFileSync(cargoPath, cargoRes.content, 'utf8');
  }

  for (const relPath of JSON_MANIFEST_PATHS) {
    const absPath = path.join(rootDir, relPath);
    const raw = readFileSync(absPath, 'utf8');
    const res = replaceJsonTopLevelVersion(raw, relPath, nextVersion);
    changes.push({
      path: relPath,
      previous: res.previous,
      next: res.next,
      changed: res.content !== raw,
    });
    if (!dryRun && res.content !== raw) {
      writeFileSync(absPath, res.content, 'utf8');
    }
  }

  const pkgbuildPath = path.join(rootDir, 'packaging/linux/PKGBUILD');
  const pkgbuildRaw = readFileSync(pkgbuildPath, 'utf8');
  const pkgbuildRes = replacePkgbuildVersion(pkgbuildRaw, nextVersion);
  changes.push({
    path: 'packaging/linux/PKGBUILD',
    previous: pkgbuildRes.previous,
    next: pkgbuildRes.next,
    previousSource: pkgbuildRes.previousSource,
    nextSource: pkgbuildRes.nextSource,
    changed: pkgbuildRes.content !== pkgbuildRaw,
  });
  if (!dryRun && pkgbuildRes.content !== pkgbuildRaw) {
    writeFileSync(pkgbuildPath, pkgbuildRes.content, 'utf8');
  }

  const changelogPath = path.join(rootDir, 'CHANGELOG.md');
  const changelogExists = existsSync(changelogPath);
  const hasChangelog = changelogExists
    ? hasChangelogSection(readFileSync(changelogPath, 'utf8'), nextVersion)
    : false;

  return {
    version: nextVersion,
    tag: `v${nextVersion}`,
    pkgver: toPkgbuildPkgver(nextVersion),
    prerelease: isPrereleaseVersion(nextVersion),
    dryRun,
    changes,
    hasChangelog,
  };
}

function formatNextSteps(result) {
  const tag = result.tag;
  const branch = result.prerelease ? 'dev' : 'main';
  const channelLabel = result.prerelease ? '预览版（vX.Y.Z-rc.N）' : '正式版（vX.Y.Z）';
  const lines = [
    '',
    `下一步手动操作指引（${channelLabel} · 目标分支 ${branch}）：`,
    '  1. 检查改动并确认版本号一致：',
    '     git diff && node scripts/bump_version.mjs --check',
  ];
  if (!result.hasChangelog) {
    lines.push(`  2. 补充 CHANGELOG.md 中的 ## [${result.version}] 章节后再提交。`);
  } else {
    lines.push(`  2. 确认 CHANGELOG.md 的 ## [${result.version}] 内容完整。`);
  }
  lines.push(
    `  3. 在 ${branch} 分支提交版本变更（本脚本不会自动提交/打标/推送）：`,
    `     git add Cargo.toml package.json apps/studio/package.json apps/studio/src-tauri/tauri.conf.json apps/site/package.json packaging/linux/PKGBUILD`,
    `     git commit -m "chore(release): bump version to ${tag}"`,
    `  4. 打标并按需推送以触发 .github/workflows/release.yml：`,
    `     git tag ${tag}`,
    `     git push origin ${branch} ${tag}`,
  );
  if (result.prerelease) {
    lines.push(
      '  说明：预览版 tag 须位于 dev（或 main）分支；不会触发 Homebrew Tap 同步，仅发 GitHub Pre-release 与预览版自升级清单。',
    );
  } else {
    lines.push(
      '  说明：正式版 tag 须位于 main 分支（release.yml 强制校验分支祖先关系）；发布后将自动触发 Homebrew Tap 同步。',
    );
  }
  return lines.join('\n');
}

function parseCliArgs(argv) {
  const opts = {
    version: '',
    expected: '',
    dryRun: false,
    check: false,
    rootDir: DEFAULT_REPO_ROOT,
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
      case '--dry-run':
        opts.dryRun = true;
        break;
      case '--check':
        opts.check = true;
        break;
      case '--expected':
        opts.expected = next();
        break;
      case '--root':
        opts.rootDir = path.resolve(next());
        break;
      case '-h':
      case '--help':
        console.log(
          [
            'Usage:',
            '  node scripts/bump_version.mjs <version> [--dry-run] [--root <dir>]',
            '  node scripts/bump_version.mjs --check [--expected <version>] [--root <dir>]',
          ].join('\n'),
        );
        process.exit(0);
        break;
      default:
        if (arg.startsWith('-')) {
          throw new Error(`Unknown CLI argument: ${arg}`);
        }
        if (opts.version) {
          throw new Error(`Unexpected extra positional argument: ${arg}`);
        }
        opts.version = arg;
        break;
    }
  }
  return opts;
}

function main() {
  const opts = parseCliArgs(process.argv.slice(2));
  if (opts.check) {
    const expected = opts.expected || opts.version;
    const result = checkVersions({ rootDir: opts.rootDir, expectedVersion: expected });
    if (!result.ok) {
      console.error(`Version consistency check failed (expected ${result.version}):`);
      for (const m of result.mismatches) {
        console.error(`  - ${m.path}: actual (${m.actual}) != expected (${m.expected})`);
      }
      process.exit(1);
    }
    console.log(
      `✓ All 6 version sources match ${result.version} (PKGBUILD _tagver=${result.version}, pkgver=${result.pkgver}-1, tag=v${result.version})`,
    );
    return;
  }

  if (!opts.version) {
    throw new Error(
      'Missing <version> argument. Usage: node scripts/bump_version.mjs <version> [--dry-run] | --check',
    );
  }

  const result = bumpVersions({
    rootDir: opts.rootDir,
    version: opts.version,
    dryRun: opts.dryRun,
  });
  const modeLabel = result.dryRun ? '[dry-run] Would update' : 'Updated';
  console.log(`${modeLabel} 6 version sources to ${result.version} (tag=${result.tag}):`);
  for (const item of result.changes) {
    const status = item.changed ? `${item.previous} -> ${item.next}` : `${item.next} (unchanged)`;
    console.log(`  - ${item.path}: ${status}`);
    if (item.nextSource && item.previousSource !== item.nextSource) {
      console.log(`    source: ${item.nextSource}`);
    }
  }
  if (!result.hasChangelog) {
    console.warn(
      `\n⚠ 提醒：CHANGELOG.md 中未检测到 "## [${result.version}]" 章节，发布前请记得补写本版更新日志。`,
    );
  }
  console.log(formatNextSteps(result));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (err) {
    console.error(`[bump_version] ${err instanceof Error ? err.message : String(err)}`);
    process.exit(1);
  }
}

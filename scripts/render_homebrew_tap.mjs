#!/usr/bin/env node
/**
 * Render Homebrew Tap files (`Casks/mm3a-studio.rb`, `Formula/mm3a-cli.rb`, `README.md`)
 * from a GitHub Release `SHA256SUMS.txt` manifest.
 *
 * Fail-closed contract:
 * - Rejects malformed SemVer strings, repository slugs, checksum lines, or missing assets.
 * - `--check` compares rendered content byte-for-byte against `--out-dir` without writing.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const DEFAULT_SOURCE_REPO = 'awsl1414/mm3a-studio';
export const DEFAULT_TAP_REPO = 'awsl1414/homebrew-tap';

const SEMVER_RE = /^[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?$/;
const REPO_SLUG_RE = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;
const CHECKSUM_LINE_RE = /^([0-9a-fA-F]{64})[ \t]+\*?(.+)$/;

export function validateVersion(rawVersion) {
  if (typeof rawVersion !== 'string') {
    throw new Error('Missing required --version argument (expected SemVer such as 0.1.0)');
  }
  const version = rawVersion.trim();
  if (!SEMVER_RE.test(version)) {
    throw new Error(
      `Invalid version "${rawVersion}": expected SemVer without leading "v" (e.g. 0.1.0 or 0.2.0-rc.1)`,
    );
  }
  return version;
}

export function validateRepo(rawRepo, flagName = '--repo') {
  if (typeof rawRepo !== 'string') {
    throw new Error(`Invalid ${flagName} argument: expected "<owner>/<repo>"`);
  }
  const repo = rawRepo.trim();
  if (!REPO_SLUG_RE.test(repo)) {
    throw new Error(`Invalid ${flagName} "${rawRepo}": expected "<owner>/<repo>"`);
  }
  return repo;
}

export function deriveTapShortName(tapRepo) {
  const [owner, name] = validateRepo(tapRepo, '--tap-repo').split('/');
  const shortName = name.startsWith('homebrew-') ? name.slice('homebrew-'.length) : name;
  return `${owner}/${shortName}`;
}

export function expectedAssetNames(version) {
  const validVersion = validateVersion(version);
  const tag = `v${validVersion}`;
  return {
    macosDmg: `MM3A-Studio-${tag}-aarch64.dmg`,
    cliMacosArm64: `mm3a-cli-${tag}-macos-aarch64.tar.gz`,
    cliLinuxX64: `mm3a-cli-${tag}-linux-x86_64.tar.gz`,
    cliLinuxArm64: `mm3a-cli-${tag}-linux-aarch64.tar.gz`,
  };
}

export function parseChecksums(content, sourceLabel = 'SHA256SUMS.txt') {
  if (typeof content !== 'string') {
    throw new Error(`Invalid checksums input for ${sourceLabel}`);
  }
  const map = new Map();
  const lines = content.split(/\r?\n/);

  for (let index = 0; index < lines.length; index += 1) {
    const rawLine = lines[index];
    const line = rawLine.trim();
    if (!line) {
      continue;
    }

    const match = CHECKSUM_LINE_RE.exec(line);
    if (!match) {
      throw new Error(
        `Malformed checksum line at ${sourceLabel}:${index + 1}: "${rawLine}" (expected "<64-hex-sha256>  <filename>")`,
      );
    }

    const sha256 = match[1].toLowerCase();
    const rawPath = match[2].trim();
    if (!rawPath) {
      throw new Error(`Missing filename at ${sourceLabel}:${index + 1}`);
    }

    const fileName = path.posix.basename(rawPath.replace(/\\/g, '/'));
    const existing = map.get(fileName);
    if (existing && existing !== sha256) {
      throw new Error(
        `Conflicting SHA-256 entries for "${fileName}" in ${sourceLabel}: ${existing} vs ${sha256}`,
      );
    }
    map.set(fileName, sha256);
  }

  return map;
}

export function resolveRequiredChecksums(checksumMap, version) {
  const assets = expectedAssetNames(version);
  const missing = [];
  const resolved = {};

  for (const [slot, fileName] of Object.entries(assets)) {
    const sha256 = checksumMap.get(fileName);
    if (!sha256) {
      missing.push(fileName);
    } else {
      resolved[slot] = { fileName, sha256 };
    }
  }

  if (missing.length > 0) {
    throw new Error(`Missing required release assets in checksums file: ${missing.join(', ')}`);
  }

  return resolved;
}

export function renderCask({ version, repo, macosDmgSha256, notarized = false }) {
  const validVersion = validateVersion(version);
  const validRepo = validateRepo(repo);

  const caveatsBlock = notarized
    ? ''
    : `
  caveats <<~EOS
    MM3A Studio is currently ad-hoc signed and not Apple notarized.
    If macOS Gatekeeper blocks the first launch, run:
      xattr -cr "/Applications/MM3A Studio.app"
  EOS
`;

  return `cask "mm3a-studio" do
  version "${validVersion}"
  sha256 "${macosDmgSha256}"

  url "https://github.com/${validRepo}/releases/download/v#{version}/MM3A-Studio-v#{version}-aarch64.dmg"
  name "MM3A Studio"
  desc "Desktop controller and firmware workbench for MOONDROP MM3A speakers"
  homepage "https://github.com/${validRepo}"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "MM3A Studio.app"

  zap trash: [
    "~/Library/Application Support/com.mm3a.studio",
    "~/Library/Caches/com.mm3a.studio",
    "~/Library/Preferences/com.mm3a.studio.plist",
    "~/Library/Saved Application State/com.mm3a.studio.savedState",
    "~/Library/WebKit/com.mm3a.studio",
  ]${caveatsBlock}end
`;
}

export function renderFormula({
  version,
  repo,
  cliMacosArm64Sha256,
  cliLinuxX64Sha256,
  cliLinuxArm64Sha256,
}) {
  const validVersion = validateVersion(version);
  const validRepo = validateRepo(repo);

  return `class Mm3aCli < Formula
  desc "CLI and local daemon for MOONDROP MM3A speakers"
  homepage "https://github.com/${validRepo}"
  license "MIT"

  livecheck do
    url :homepage
    strategy :github_latest
  end

  on_macos do
    on_arm do
      url "https://github.com/${validRepo}/releases/download/v${validVersion}/mm3a-cli-v${validVersion}-macos-aarch64.tar.gz"
      sha256 "${cliMacosArm64Sha256}"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/${validRepo}/releases/download/v${validVersion}/mm3a-cli-v${validVersion}-linux-x86_64.tar.gz"
      sha256 "${cliLinuxX64Sha256}"
    end

    on_arm do
      url "https://github.com/${validRepo}/releases/download/v${validVersion}/mm3a-cli-v${validVersion}-linux-aarch64.tar.gz"
      sha256 "${cliLinuxArm64Sha256}"
    end
  end

  def install
    bin.install "mm3a-cli"
    bin.install "mm3a-daemon" if File.exist?("mm3a-daemon")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/mm3a-cli --version")
    assert_match version.to_s, shell_output("#{bin}/mm3a-daemon --version") if (bin/"mm3a-daemon").exist?
  end
end
`;
}

export function renderTapReadme({ version, repo, tapRepo = DEFAULT_TAP_REPO, notarized = false }) {
  const validVersion = validateVersion(version);
  const validRepo = validateRepo(repo);
  const tapShort = deriveTapShortName(tapRepo);
  const gatekeeperNote = notarized
    ? ''
    : `
> **Gatekeeper note / 首次打开提示**：\`MM3A Studio.app\` is currently ad-hoc signed and not Apple notarized. If macOS Gatekeeper blocks launch, run:
>
> \`\`\`bash
> xattr -cr "/Applications/MM3A Studio.app"
> \`\`\`
`;

  return `# Homebrew Tap for MM3A Studio

Official Homebrew Tap for [MM3A Studio](https://github.com/${validRepo}) — desktop controller, CLI (\`mm3a-cli\`), and local daemon (\`mm3a-daemon\`) for MOONDROP MM3A (\`MD-SP-007\`) active speakers.

水月雨 **MOONDROP MM3A（\`MD-SP-007\`）** 全平台控制工作台与命令行工具官方 Homebrew Tap（当前版本 \`v${validVersion}\`）。

## Install / 安装

### macOS Desktop App (Apple Silicon) / macOS 桌面应用

\`\`\`bash
brew tap ${tapShort} && brew trust ${tapShort}
brew install --cask ${tapShort}/mm3a-studio
\`\`\`
${gatekeeperNote}
### CLI & Local Daemon (macOS Apple Silicon & Linux x86_64 / ARM64) / CLI 与本地守护进程

\`\`\`bash
brew install ${tapShort}/mm3a-cli
\`\`\`

Verify installation / 验证安装：

\`\`\`bash
mm3a-cli --version
mm3a-daemon --version
\`\`\`

## Upgrade / 升级

\`\`\`bash
brew upgrade --cask ${tapShort}/mm3a-studio
brew upgrade ${tapShort}/mm3a-cli
\`\`\`

## Uninstall / 卸载

\`\`\`bash
brew uninstall --cask mm3a-studio
# Optional: remove local app data / 可选：连同本地配置一并清理
# brew uninstall --cask --zap mm3a-studio

brew uninstall mm3a-cli
\`\`\`

## Source & Releases / 源码与发行版

- Main repository: <https://github.com/${validRepo}>
- GitHub Releases & \`SHA256SUMS.txt\`: <https://github.com/${validRepo}/releases>
- Auto-synced from \`${validRepo}\` release workflow (\`scripts/render_homebrew_tap.mjs\`).
`;
}

export function renderTapFiles({
  version,
  checksumsContent,
  checksumsLabel = 'SHA256SUMS.txt',
  repo = DEFAULT_SOURCE_REPO,
  tapRepo = DEFAULT_TAP_REPO,
  notarized = false,
}) {
  const validVersion = validateVersion(version);
  const validRepo = validateRepo(repo);
  const validTapRepo = validateRepo(tapRepo, '--tap-repo');
  const checksumMap = parseChecksums(checksumsContent, checksumsLabel);
  const resolved = resolveRequiredChecksums(checksumMap, validVersion);

  return {
    'Casks/mm3a-studio.rb': renderCask({
      version: validVersion,
      repo: validRepo,
      macosDmgSha256: resolved.macosDmg.sha256,
      notarized,
    }),
    'Formula/mm3a-cli.rb': renderFormula({
      version: validVersion,
      repo: validRepo,
      cliMacosArm64Sha256: resolved.cliMacosArm64.sha256,
      cliLinuxX64Sha256: resolved.cliLinuxX64.sha256,
      cliLinuxArm64Sha256: resolved.cliLinuxArm64.sha256,
    }),
    'README.md': renderTapReadme({
      version: validVersion,
      repo: validRepo,
      tapRepo: validTapRepo,
      notarized,
    }),
  };
}

export function parseCliArgs(argv) {
  const options = {
    version: undefined,
    checksums: undefined,
    outDir: undefined,
    repo: DEFAULT_SOURCE_REPO,
    tapRepo: DEFAULT_TAP_REPO,
    notarized: false,
    check: false,
    help: false,
  };

  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    const nextValue = () => {
      if (index + 1 >= argv.length || argv[index + 1].startsWith('-')) {
        throw new Error(`Missing value for option ${arg}`);
      }
      index += 1;
      return argv[index];
    };
    switch (arg) {
      case '--version':
        options.version = nextValue();
        break;
      case '--checksums':
        options.checksums = nextValue();
        break;
      case '--out-dir':
        options.outDir = nextValue();
        break;
      case '--repo':
        options.repo = nextValue();
        break;
      case '--tap-repo':
        options.tapRepo = nextValue();
        break;
      case '--notarized':
        options.notarized = true;
        break;
      case '--check':
        options.check = true;
        break;
      case '-h':
      case '--help':
        options.help = true;
        break;
      default:
        throw new Error(`Unknown argument: "${arg}"`);
    }
  }

  return options;
}

function formatUsage() {
  return `Usage:
  node scripts/render_homebrew_tap.mjs \\
    --version <semver> \\
    --checksums <path-to-SHA256SUMS.txt> \\
    --out-dir <output-dir> \\
    [--repo <owner/repo>] \\
    [--tap-repo <owner/homebrew-tap>] \\
    [--notarized] \\
    [--check]
`;
}

export function runCli(argv = process.argv.slice(2)) {
  const options = parseCliArgs(argv);
  if (options.help) {
    process.stdout.write(formatUsage());
    return 0;
  }

  if (!options.version) {
    throw new Error('Missing required option: --version <semver>');
  }
  if (!options.checksums) {
    throw new Error('Missing required option: --checksums <path>');
  }
  if (!options.outDir) {
    throw new Error('Missing required option: --out-dir <dir>');
  }

  const checksumsPath = path.resolve(options.checksums);
  if (!existsSync(checksumsPath)) {
    throw new Error(`Checksums file not found: ${checksumsPath}`);
  }
  const checksumsContent = readFileSync(checksumsPath, 'utf8');
  const renderedFiles = renderTapFiles({
    version: options.version,
    checksumsContent,
    checksumsLabel: checksumsPath,
    repo: options.repo,
    tapRepo: options.tapRepo,
    notarized: options.notarized,
  });

  const outDir = path.resolve(options.outDir);

  if (options.check) {
    const drifted = [];
    for (const [relPath, expectedContent] of Object.entries(renderedFiles)) {
      const targetPath = path.join(outDir, relPath);
      if (!existsSync(targetPath)) {
        drifted.push(`${relPath} (missing)`);
        continue;
      }
      const actualContent = readFileSync(targetPath, 'utf8');
      if (actualContent !== expectedContent) {
        drifted.push(`${relPath} (content drift)`);
      }
    }

    if (drifted.length > 0) {
      throw new Error(
        `Homebrew tap drift detected under ${outDir}:\n  - ${drifted.join('\n  - ')}`,
      );
    }

    process.stdout.write(
      `Homebrew tap files are up to date (${Object.keys(renderedFiles).length} files checked in ${outDir}).\n`,
    );
    return 0;
  }

  for (const [relPath, content] of Object.entries(renderedFiles)) {
    const targetPath = path.join(outDir, relPath);
    mkdirSync(path.dirname(targetPath), { recursive: true });
    writeFileSync(targetPath, content, 'utf8');
  }

  process.stdout.write(
    `Rendered ${Object.keys(renderedFiles).length} Homebrew tap files for v${options.version} into ${outDir}.\n`,
  );
  return 0;
}

const isMainModule =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));

if (isMainModule) {
  try {
    process.exitCode = runCli();
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    process.stderr.write(`error: ${message}\n`);
    process.exitCode = 1;
  }
}

#!/usr/bin/env node
/**
 * 渲染参考 clash-verge-rev 风格的 GitHub Release Notes：
 * - 顶部醒目「下载地址」区块，清晰标注各平台推荐安装包与分架构直链；
 * - 仅对 `assetsDir` 中真实存在的发行包生成下载链接，杜绝 404 死链；
 * - 提取 `CHANGELOG.md` 对应版本更新内容（亦支持 `--updater-notes-out` 供 `latest.json` 复用）；
 * - 折叠 `<details>` 收纳安装指引与开发者验签/构建证明（Sigstore + `SHA256SUMS.txt`）。
 */

import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { pathToFileURL } from 'node:url';

import { RC_VERSION_RE, STABLE_VERSION_RE } from './build_arch_pacman_pkg.mjs';

export const DEFAULT_REPO = 'awsl1414/mm3a-studio';
const REPO_RE = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

export function validateTagAndRepo(tag, repo = DEFAULT_REPO) {
  const cleanTag = String(tag ?? '').trim();
  const rawVersion = cleanTag.startsWith('v') ? cleanTag.slice(1) : '';
  if (!STABLE_VERSION_RE.test(rawVersion) && !RC_VERSION_RE.test(rawVersion)) {
    throw new Error(
      `Invalid release tag "${tag}": only "vX.Y.Z" (stable) and "vX.Y.Z-rc.N" (preview, N >= 1) are allowed`,
    );
  }
  const cleanRepo = String(repo ?? DEFAULT_REPO).trim();
  if (!REPO_RE.test(cleanRepo)) {
    throw new Error(`Invalid GitHub repository "${repo}": expected "<owner>/<repo>"`);
  }
  return { tag: cleanTag, version: rawVersion, repo: cleanRepo };
}

/**
 * 从 `CHANGELOG.md` 文本提取指定版本章节正文。
 */
export function extractChangelogSection(changelogText, version, tag) {
  const cleanVersion = String(version ?? '')
    .trim()
    .replace(/^v/, '');
  const cleanTag = String(tag ?? `v${cleanVersion}`).trim();
  const headerRe = new RegExp(`^## \\[${escapeRegExp(cleanVersion)}\\].*$`, 'm');
  const match = headerRe.exec(changelogText);
  if (!match) {
    return `MM3A Studio ${cleanTag} 多平台发行版构建产物。`;
  }
  const start = match.index + match[0].length;
  const rest = changelogText.slice(start);
  const nextMatch = /^## \[/m.exec(rest);
  const section = nextMatch ? rest.slice(0, nextMatch.index) : rest;
  return section.trim() || `MM3A Studio ${cleanTag} 多平台发行版构建产物。`;
}

function downloadUrl(repo, tag, filename) {
  return `https://github.com/${repo}/releases/download/${tag}/${filename}`;
}

function assetCell(assetsDir, repo, tag, filename, label) {
  const fullPath = path.join(assetsDir, filename);
  if (!existsSync(fullPath)) {
    return `${label}（暂未提供）`;
  }
  return `[${label}](${downloadUrl(repo, tag, filename)})`;
}

function formatChangelogBlock(notesBody) {
  const lines = notesBody.trim().split(/\r?\n/);
  const firstSubheadingIdx = lines.findIndex((line) => /^###\s+/.test(line));
  if (firstSubheadingIdx === -1) {
    return notesBody.trim();
  }
  const lead = lines.slice(0, firstSubheadingIdx).join('\n').trim();
  const detail = lines.slice(firstSubheadingIdx).join('\n').trim();
  if (!lead) {
    return `<details>\n<summary>展开本版完整更新日志</summary>\n\n${detail}\n\n</details>`;
  }
  return `${lead}\n\n<details>\n<summary>展开本版完整更新日志</summary>\n\n${detail}\n\n</details>`;
}

export function resolveReleaseChannel(tag, { prerelease, channel } = {}) {
  const { tag: cleanTag, version } = validateTagAndRepo(tag);
  const hasExplicitChannel = channel !== undefined && channel !== '';
  const hasExplicitPrerelease = prerelease !== undefined;

  if (hasExplicitChannel && channel !== 'stable' && channel !== 'prerelease') {
    throw new Error(`Invalid release channel "${channel}": expected "stable" or "prerelease"`);
  }
  if (hasExplicitChannel && hasExplicitPrerelease) {
    const channelIsPre = channel === 'prerelease';
    if (channelIsPre !== Boolean(prerelease)) {
      throw new Error(
        `Conflicting release channel options: channel="${channel}" and prerelease=${Boolean(prerelease)}`,
      );
    }
  }

  const derivedChannel = RC_VERSION_RE.test(version) ? 'prerelease' : 'stable';
  if (hasExplicitChannel && channel !== derivedChannel) {
    throw new Error(
      `Release tag "${cleanTag}" requires channel="${derivedChannel}", got channel="${channel}" (preview tags must use vX.Y.Z-rc.N)`,
    );
  }
  if (hasExplicitPrerelease && Boolean(prerelease) !== (derivedChannel === 'prerelease')) {
    throw new Error(
      `Release tag "${cleanTag}" requires prerelease=${derivedChannel === 'prerelease'}, got prerelease=${Boolean(prerelease)} (preview tags must use vX.Y.Z-rc.N)`,
    );
  }
  return derivedChannel;
}

/**
 * 渲染完整 GitHub Release Notes Markdown。
 */
export function renderReleaseNotes({
  tag,
  repo = DEFAULT_REPO,
  assetsDir,
  changelogBody,
  collapseDetails = true,
  prerelease,
  channel,
}) {
  const { tag: cleanTag, repo: cleanRepo } = validateTagAndRepo(tag, repo);
  if (!assetsDir || !existsSync(assetsDir)) {
    throw new Error(`Assets directory does not exist: ${assetsDir}`);
  }
  const resolvedChannel = resolveReleaseChannel(cleanTag, { prerelease, channel });
  const isPrerelease = resolvedChannel === 'prerelease';

  const files = {
    macDmg: `MM3A-Studio-${cleanTag}-aarch64.dmg`,
    macCli: `mm3a-cli-${cleanTag}-macos-aarch64.tar.gz`,
    winExe: `MM3A-Studio-${cleanTag}-x64-setup.exe`,
    winMsi: `MM3A-Studio-${cleanTag}-x64.msi`,
    winCli: `mm3a-cli-${cleanTag}-windows-x64.zip`,
    linuxX64AppImage: `MM3A-Studio-${cleanTag}-amd64.AppImage`,
    linuxX64Deb: `MM3A-Studio-${cleanTag}-amd64.deb`,
    linuxX64Pacman: `MM3A-Studio-${cleanTag}-x86_64.pkg.tar.zst`,
    linuxX64Rpm: `MM3A-Studio-${cleanTag}-x86_64.rpm`,
    linuxX64Cli: `mm3a-cli-${cleanTag}-linux-x86_64.tar.gz`,
    linuxArmAppImage: `MM3A-Studio-${cleanTag}-arm64.AppImage`,
    linuxArmDeb: `MM3A-Studio-${cleanTag}-arm64.deb`,
    linuxArmPacman: `MM3A-Studio-${cleanTag}-aarch64.pkg.tar.zst`,
    linuxArmRpm: `MM3A-Studio-${cleanTag}-aarch64.rpm`,
    linuxArmCli: `mm3a-cli-${cleanTag}-linux-aarch64.tar.gz`,
    androidApk: `MM3A-Studio-${cleanTag}-arm64-v8a.apk`,
    iosSignedIpa: `MM3A-Studio-${cleanTag}-ios.ipa`,
    iosUnsignedIpa: `MM3A-Studio-${cleanTag}-ios-unsigned.ipa`,
  };

  const hasIosSigned = existsSync(path.join(assetsDir, files.iosSignedIpa));
  const hasIosUnsigned = existsSync(path.join(assetsDir, files.iosUnsignedIpa));
  const iosAsset = hasIosSigned ? files.iosSignedIpa : files.iosUnsignedIpa;
  const iosDownload = hasIosSigned
    ? assetCell(
        assetsDir,
        cleanRepo,
        cleanTag,
        files.iosSignedIpa,
        `${files.iosSignedIpa}（正式签名版）`,
      )
    : hasIosUnsigned
      ? assetCell(
          assetsDir,
          cleanRepo,
          cleanTag,
          files.iosUnsignedIpa,
          `${files.iosUnsignedIpa}（侧载未签名版）`,
        )
      : '暂未提供';

  const updaterReady = existsSync(path.join(assetsDir, 'latest.json'));
  const hasGpgAsc = existsSync(path.join(assetsDir, 'SHA256SUMS.txt.asc'));
  const updaterStatus = updaterReady
    ? '已签发 `latest.json`（仅直接安装包支持应用内自动验签自升级）'
    : '未配置签名密钥（桌面端应用内将自动引导前往本页手动下载）';
  const gpgStatus = hasGpgAsc
    ? '已签发 `SHA256SUMS.txt.asc`（GPG 分离签名）'
    : '可选（未配置 `GPG_PRIVATE_KEY` 时跳过，可依赖 Sigstore 构建证明与 `SHA256SUMS.txt`）';
  const iosStatus = hasIosSigned
    ? '正式签名 IPA（`xcodebuild archive` + `-exportArchive`）'
    : hasIosUnsigned
      ? '未签名 IPA（支持 AltStore / SideStore / Sideloadly / Xcode Personal Team 侧载）'
      : '本版未包含 iOS 安装包';

  const linkOrDash = (filename, label) =>
    assetCell(assetsDir, cleanRepo, cleanTag, filename, label);

  const macHomebrewNote = isPrerelease
    ? 'Homebrew：仅正式版自动同步，预览版请直接下载上方 DMG'
    : 'Homebrew（由 Homebrew 更新）：`brew tap awsl1414/tap && brew trust awsl1414/tap && brew install --cask mm3a-studio`';

  const previewBanner = isPrerelease
    ? [
        '> [!WARNING]',
        `> **预览版（Pre-release）提示**：此版本基于 \`dev\` 分支构建，用于提前体验新功能。日常追求稳定使用的用户请前往 [Latest Stable Release](https://github.com/${cleanRepo}/releases/latest) 下载正式版。`,
        '> - 桌面端用户可在「设置 → 应用更新」中开启「接收预览版更新」，即可自动接收本通道的验签应用内自升级。',
        '> - Arch Linux 预览用户可通过 `aur-packages` 的 `mm3a-studio-pre-bin` 追踪预览通道（正式版用户请继续使用 `mm3a-studio-bin`）。',
      ].join('\n')
    : '';

  const downloadSection = [
    '## 下载地址',
    '',
    '> 首次安装不知道选哪个？优先选择标注 **推荐** 的安装包即可。',
    '',
    '| 平台 | 架构 / 发行版 | 推荐与直链 |',
    '| --- | --- | --- |',
    `| **macOS** | Apple Silicon（M 系列芯片） | **推荐（支持应用内自升级）**：${linkOrDash(files.macDmg, files.macDmg)}<br>${macHomebrewNote} |`,
    `| **Windows** | x64（64 位） | **推荐（支持应用内自升级）**：${linkOrDash(files.winExe, files.winExe)}<br>企业静默部署：${linkOrDash(files.winMsi, files.winMsi)} |`,
    `| **Linux** | **x86_64（常用 PC）** | **通用便携版（推荐，支持应用内自升级）**：${linkOrDash(files.linuxX64AppImage, files.linuxX64AppImage)}<br>Debian / Ubuntu（由 APT/包管理器更新）：${linkOrDash(files.linuxX64Deb, files.linuxX64Deb)}<br>Arch Linux / Manjaro（由 Pacman/AUR 更新）：${linkOrDash(files.linuxX64Pacman, files.linuxX64Pacman)}<br>Fedora / openSUSE（由 DNF/Zypper 更新）：${linkOrDash(files.linuxX64Rpm, files.linuxX64Rpm)} |`,
    `| **Linux** | **ARM64（树莓派 / ARM 笔记本 / Arch ARM）** | **通用便携版（推荐，支持应用内自升级）**：${linkOrDash(files.linuxArmAppImage, files.linuxArmAppImage)}<br>Debian / Ubuntu（由 APT/包管理器更新）：${linkOrDash(files.linuxArmDeb, files.linuxArmDeb)}<br>Arch Linux ARM（由 Pacman/AUR 更新）：${linkOrDash(files.linuxArmPacman, files.linuxArmPacman)}<br>Fedora / RHEL（由 DNF/RPM 更新）：${linkOrDash(files.linuxArmRpm, files.linuxArmRpm)} |`,
    `| **Android** | ARM64（\`arm64-v8a\`） | **推荐**：${linkOrDash(files.androidApk, files.androidApk)} |`,
    `| **iOS** | ARM64 | ${iosDownload} |`,
    `| **命令行工具** | \`mm3a-cli\` + \`mm3a-daemon\` | macOS ARM64：${linkOrDash(files.macCli, files.macCli)}<br>Windows x64：${linkOrDash(files.winCli, files.winCli)}<br>Linux x86_64：${linkOrDash(files.linuxX64Cli, files.linuxX64Cli)}<br>Linux ARM64：${linkOrDash(files.linuxArmCli, files.linuxArmCli)} |`,
  ].join('\n');

  const bodyText = String(changelogBody ?? '').trim();
  const changelogSection = bodyText
    ? `## 更新内容\n\n${collapseDetails ? formatChangelogBlock(bodyText) : bodyText}`
    : '';

  const aurPkgNote = isPrerelease ? '预览版 `mm3a-studio-pre-bin`' : '正式版 `mm3a-studio-bin`';

  const installDetails = [
    '<details>',
    '<summary>安装与升级说明（macOS / Windows / Linux / Android / iOS）</summary>',
    '',
    '- **升级方式区分**：',
    '  - **直接安装包（支持应用内验签自升级）**：macOS `.dmg`、Windows `-setup.exe`、Linux `.AppImage`；',
    `  - **包管理器安装（由对应包管理器统一更新）**：Homebrew Cask、Arch Linux Pacman / AUR（${aurPkgNote}）、Debian / Ubuntu \`.deb\` 与 Fedora / RHEL \`.rpm\`。`,
    `- **macOS（\`${files.macDmg}\`）**：若为未公证构建首次打开遇到系统提示，可执行 \`xattr -cr "/Applications/MM3A Studio.app"\` 后启动。`,
    `- **Windows（\`${files.winExe}\` / \`${files.winMsi}\`）**：若未配置代码签名证书，SmartScreen 可能提示未知发布者，可先参考下方验签信息核验后再点击「更多信息 → 仍要运行」。`,
    '- **Linux（`.AppImage` / `.deb` / `.pkg.tar.zst` / `.rpm`）**：',
    '  - **Arch Linux / Manjaro / Arch Linux ARM**：使用 `sudo pacman -U MM3A-Studio-<tag>-<arch>.pkg.tar.zst` 安装（自动安装 udev 规则与 `mm3a-daemon` systemd 用户单元）；如需启用后台守护进程可执行 `systemctl --user enable --now mm3a-daemon.service`。',
    '  - **Debian / Ubuntu / Fedora**：安装 `.deb` 或 `.rpm` 后自动配置免 Root USB 访问权限，后续请通过对应包管理器升级；',
    '  - **便携版 `.AppImage`**：赋予可执行权限后直接运行并支持应用内验签自升级，如需 USB 直连可运行 `packaging/linux/install-udev.sh` 完成授权。',
    `- **Android（\`${files.androidApk}\`）**：正式发布签名包，适配最新 Android 机型，支持蓝牙与 USB-C OTG 双通道连接。`,
    `- **iOS（\`${iosAsset}\`）**：纯蓝牙无线直连（无需 MFi 认证）；未签名包支持 AltStore / SideStore / Sideloadly / Xcode Personal Team 侧载。`,
    '',
    '</details>',
  ].join('\n');

  const verifyDetails = [
    '<details>',
    '<summary>开发者验签与构建证明（Sigstore + SHA256SUMS.txt）</summary>',
    '',
    '#### 签名、自升级与构建证明状态',
    '',
    '> 预览版（`vX.Y.Z-rc.N`）与正式版（`vX.Y.Z`）共享完全一致的签名、校验清单与构建证明矩阵。',
    '',
    '| 平台 / 产物 | 分发包 | 签名与防篡改状态 |',
    '| --- | --- | --- |',
    '| **全端构建证明** | 全部发行包 + `latest.json` + `SHA256SUMS.txt` | **已签发 GitHub Sigstore / SLSA Build Provenance** |',
    `| **校验清单 GPG 签名** | \`SHA256SUMS.txt.asc\` | ${gpgStatus} |`,
    `| **桌面应用自升级** | \`latest.json\` + \`.app.tar.gz.sig\` / \`-setup.exe.sig\` / \`.AppImage.sig\`（x86_64 & ARM64） | ${updaterStatus} |`,
    `| **Android** | \`${files.androidApk}\` | 正式发布签名安装包 |`,
    `| **macOS** | \`${files.macDmg}\` / \`${files.macCli}\` | 条件自动签名（已配 Developer ID 时自动签名/公证；未配证书时为 Ad-hoc） |`,
    `| **Windows** | \`${files.winExe}\` / \`${files.winMsi}\` / \`${files.winCli}\` | 条件自动签名（已配代码签名证书时 \`signtool\` SHA-256 加签；未配时无签） |`,
    '| **Linux（x86_64 & ARM64）** | `.AppImage` / `.deb` / `.pkg.tar.zst` / `.rpm` / `mm3a-cli` | GitHub Sigstore / SLSA 构建证明 + `SHA256SUMS.txt` |',
    `| **iOS** | \`${iosAsset}\` | ${iosStatus} |`,
    '',
    '#### 校验命令',
    '',
    '使用 [GitHub CLI (`gh`)](https://cli.github.com/) 可对本页任意发行包或 `SHA256SUMS.txt` 进行来源验证：',
    '',
    '```bash',
    `gh attestation verify <downloaded-file> -R ${cleanRepo}`,
    '```',
    '',
    '同时可校验 `SHA256SUMS.txt`：',
    '- macOS：`shasum -a 256 -c SHA256SUMS.txt --ignore-missing`',
    '- Linux：`sha256sum -c --ignore-missing SHA256SUMS.txt`',
    ...(hasGpgAsc ? ['- GPG 验签：`gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt`'] : []),
    '',
    `详细验签与证书接入指南见 [\`docs/RELEASE_SIGNING.md\`](https://github.com/${cleanRepo}/blob/${cleanTag}/docs/RELEASE_SIGNING.md)。`,
    '',
    '</details>',
  ].join('\n');

  const sections = [
    previewBanner,
    downloadSection,
    changelogSection,
    '---',
    installDetails,
    verifyDetails,
  ].filter(Boolean);
  return `${sections.join('\n\n')}\n`;
}

function parseCliArgs(argv) {
  const opts = {
    tag: '',
    version: '',
    repo: DEFAULT_REPO,
    assetsDir: '',
    changelog: 'CHANGELOG.md',
    notesFile: '',
    out: '',
    updaterNotesOut: '',
    prerelease: undefined,
    channel: '',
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
      case '--tag':
        opts.tag = next();
        break;
      case '--version':
        opts.version = next();
        break;
      case '--repo':
        opts.repo = next();
        break;
      case '--assets-dir':
        opts.assetsDir = next();
        break;
      case '--changelog':
        opts.changelog = next();
        break;
      case '--notes-file':
        opts.notesFile = next();
        break;
      case '--out':
        opts.out = next();
        break;
      case '--updater-notes-out':
        opts.updaterNotesOut = next();
        break;
      case '--prerelease':
        opts.prerelease = true;
        break;
      case '--channel':
        opts.channel = next();
        break;
      case '-h':
      case '--help':
        console.log(
          'Usage: node scripts/render_release_notes.mjs --tag <vX.Y.Z|vX.Y.Z-rc.N> [--repo owner/repo] [--channel stable|prerelease] [--prerelease] [--assets-dir <dir>] [--changelog CHANGELOG.md | --notes-file <path>] [--updater-notes-out <path>] [--out <path>]',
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
  const tag = opts.tag || (opts.version ? `v${opts.version.replace(/^v/, '')}` : '');
  const { tag: cleanTag, version, repo } = validateTagAndRepo(tag, opts.repo);

  const changelogBody = opts.notesFile
    ? readFileSync(opts.notesFile, 'utf8').trim()
    : extractChangelogSection(readFileSync(opts.changelog, 'utf8'), version, cleanTag);

  if (opts.updaterNotesOut) {
    const absUpdaterOut = path.resolve(opts.updaterNotesOut);
    mkdirSync(path.dirname(absUpdaterOut), { recursive: true });
    writeFileSync(absUpdaterOut, `${changelogBody}\n`, 'utf8');
    console.log(`Extracted changelog notes to ${absUpdaterOut}`);
  }

  if (opts.out) {
    if (!opts.assetsDir) {
      throw new Error('Missing required --assets-dir when rendering --out');
    }
    const markdown = renderReleaseNotes({
      tag: cleanTag,
      repo,
      assetsDir: opts.assetsDir,
      changelogBody,
      prerelease: opts.prerelease,
      channel: opts.channel || undefined,
    });
    const absOut = path.resolve(opts.out);
    mkdirSync(path.dirname(absOut), { recursive: true });
    writeFileSync(absOut, markdown, 'utf8');
    console.log(`Rendered release notes to ${absOut}`);
  } else if (!opts.updaterNotesOut) {
    throw new Error('Specify --out <path> and/or --updater-notes-out <path>');
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (err) {
    console.error(`[render_release_notes] ${err instanceof Error ? err.message : String(err)}`);
    process.exit(1);
  }
}

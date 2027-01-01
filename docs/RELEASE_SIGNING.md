# MM3A Studio 全端签名、构建证明与验签运维指南

本文档为 `mm3a-studio` 发行版（GitHub Releases）全端代码签名、GitHub Sigstore / SLSA 构建证明、用户侧验签命令以及维护者一键导入 GitHub Secrets 的单一职责权威指南。

> **本地免费开发签名说明**：本机自用构建（macOS 免费 Personal Team、iOS 7 天免费侧载、Android Debug 签名）分别维护在 [packaging/macos/SIGNING_AND_NOTARIZATION.md](../packaging/macos/SIGNING_AND_NOTARIZATION.md)、[packaging/ios/IOS_BUILD.md](../packaging/ios/IOS_BUILD.md) 与 [packaging/android/ANDROID_BUILD.md](../packaging/android/ANDROID_BUILD.md)，与本公开发行签名文档互不重复。

---

## 1. 全端 7 组签名、自升级与防篡改现状矩阵

| 平台 / 层级      | 发行产物                                                                                                                           | 当前状态                                       | 签名 / 防篡改机制                                                                                                                                                                                                                                                                                                                                                                                                               | 所需 GitHub Secrets                                                                                                                                                                                                       |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **全端构建证明** | 全部发行包 + `latest.json` + `SHA256SUMS.txt`（及可选 `SHA256SUMS.txt.asc`）                                                       | **已上线（零成本）**                           | 官方 `actions/attest-build-provenance@v4`（GitHub OIDC + Sigstore / SLSA Build Provenance）                                                                                                                                                                                                                                                                                                                                     | 无需 Secret（由 `publish` job 最小权限 `id-token: write` + `attestations: write` 自动签发）                                                                                                                               |
| **校验清单 GPG** | `SHA256SUMS.txt.asc`                                                                                                               | **条件自动签名就绪**（未配时跳过）             | 已配置 `GPG_PRIVATE_KEY`（及可选 `GPG_PASSPHRASE`）时，在 `publish` 阶段使用临时隔离 `GNUPGHOME` 对 `SHA256SUMS.txt` 执行 `--armor --detach-sign` 签发并自验 `SHA256SUMS.txt.asc`，随后纳入 SLSA 构建证明与 Release 资产                                                                                                                                                                                                        | 可选：`GPG_PRIVATE_KEY`、`GPG_PASSPHRASE`                                                                                                                                                                                 |
| **应用自升级**   | `latest.json`<br>`.app.tar.gz` + `.sig` / `-setup.exe.sig` / `-amd64.AppImage.sig` / `-arm64.AppImage.sig`                         | **条件自动签名就绪**（公钥已内嵌）             | Tauri 2 Updater **Ed25519 Minisign** 密码学验签：四端桌面目标（`darwin-aarch64` / `windows-x86_64` / `linux-x86_64` / `linux-aarch64`）构建自动生成 `.sig`，`publish` 阶段在配置 `TAURI_SIGNING_PRIVATE_KEY` 时向 `scripts/generate_updater_manifest.mjs` **强制传 `--require-all-platforms`**（四端缺一即失败，杜绝静默漏签），聚合生成 `latest.json` 并纳入 `SHA256SUMS.txt` 与 SLSA 构建证明；仅未配私钥时走 `--allow-empty` | `TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`                                                                                                                                                         |
| **Android**      | `MM3A-Studio-<tag>-arm64-v8a.apk`                                                                                                  | **已上线（正式签名）**                         | 4096-bit RSA PKCS12 正式签名（APK Signature Scheme v2/v3）+ `zipalign -P 16` 16 KB ELF 页对齐 + `apksigner verify`                                                                                                                                                                                                                                                                                                              | `ANDROID_KEYSTORE_BASE64`、`ANDROID_KEYSTORE_PASSWORD`、`ANDROID_KEY_ALIAS`、`ANDROID_KEY_PASSWORD`                                                                                                                       |
| **macOS**        | `MM3A-Studio-<tag>-aarch64.dmg`<br>`mm3a-cli-<tag>-macos-aarch64.tar.gz`                                                           | **条件自动签名就绪**（未配证书为 Ad-hoc）      | 已配证书时：临时钥匙串导入 `.p12` + Tauri 签名/公证（兼容 **App Store Connect API Key** 与 **Apple ID** 双路径）+ `codesign --options runtime --timestamp` 加签 `mm3a-cli`/`mm3a-daemon` 并 `codesign --verify --strict`                                                                                                                                                                                                        | 签名：`APPLE_CERTIFICATE`、`APPLE_CERTIFICATE_PASSWORD`、`APPLE_SIGNING_IDENTITY`<br>公证 A（推荐）：`APPLE_API_ISSUER`、`APPLE_API_KEY`、`APPLE_API_KEY_BASE64`<br>公证 B：`APPLE_ID`、`APPLE_PASSWORD`、`APPLE_TEAM_ID` |
| **iOS**          | `MM3A-Studio-<tag>-ios.ipa`（或无签 `ios-unsigned.ipa`）                                                                           | **条件自动签名就绪**（未配证书为无签侧载 IPA） | 已配 4 项必需 Secret 时：临时钥匙串导入 `.p12` + 安装 `.mobileprovision` + 动态生成 `ExportOptions.plist`（默认 `release-testing`）执行 `xcodebuild archive` + `xcodebuild -exportArchive` 产出正式签名 IPA；未配时 100% 保留无签 IPA 路径                                                                                                                                                                                      | `IOS_CERTIFICATE_BASE64`、`IOS_CERTIFICATE_PASSWORD`、`IOS_PROVISION_PROFILE_BASE64`、`IOS_TEAM_ID`<br>可选：`IOS_EXPORT_METHOD`（默认 `release-testing`）                                                                |
| **Windows**      | `MM3A-Studio-<tag>-x64.msi`<br>`MM3A-Studio-<tag>-x64-setup.exe`<br>`mm3a-cli-<tag>-windows-x64.zip`                               | **条件自动签名就绪**（未配证书为无签）         | 已配证书时：导入 `CurrentUser\My` + Tauri 安装包 SHA-256 + DigiCert RFC3161 时间戳签名 + `signtool.exe sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256` 加签 `mm3a-cli.exe`/`mm3a-daemon.exe` 并 `signtool verify /pa /v`                                                                                                                                                                                          | `WINDOWS_CERTIFICATE_BASE64`、`WINDOWS_CERTIFICATE_PASSWORD`                                                                                                                                                              |
| **Linux**        | `x86_64` & `ARM64`：`.AppImage` / `.deb` / `.pkg.tar.zst`（Arch Pacman）/ `.rpm`<br>`mm3a-cli-<tag>-linux-{x86_64,aarch64}.tar.gz` | **已上线（SLSA + SHA-256）**                   | GitHub Sigstore / SLSA 构建证明 + `SHA256SUMS.txt`                                                                                                                                                                                                                                                                                                                                                                              | 无需额外 Secret                                                                                                                                                                                                           |

> **预览版与正式版签名矩阵完全一致**：`dev` 分支发布的预览版（`vX.Y.Z-rc.N`）与 `main` 分支发布的正式版（`vX.Y.Z`）**100% 共享完整签名、验签与构建证明链路**，不存在任何因 `prerelease == 'true'` 而跳过签名的步骤（含 `TAURI_SIGNING_PRIVATE_KEY` 四端 `--require-all-platforms` 强校验、`ANDROID_KEYSTORE_*` APK 正式签名、条件 `APPLE_*` / `WINDOWS_*` / `IOS_*` 签名、`SHA256SUMS.txt`、可选 `SHA256SUMS.txt.asc` GPG 分离签名以及 GitHub Sigstore / SLSA Build Provenance 全产物构建证明）。
>
> **Homebrew Tap 自动同步**：仅**正式版（`channel == stable`）**发版完成后，`.github/workflows/release.yml` 的 `update-homebrew-tap` job 会按 `SHA256SUMS.txt` 自动渲染 Cask/Formula，配置 `HOMEBREW_TAP_TOKEN` 后可自动推送至 `awsl1414/homebrew-tap`；**预览版（`prerelease`）绝不触发 Homebrew Tap 更新**。

### 包管理器托管更新边界

为避免应用内自升级覆盖包管理器维护的系统文件，桌面端按安装来源明确划分更新责任：

- **直接安装包（支持应用内验签自升级）**：macOS `.dmg`、Windows NSIS `-setup.exe`、Linux `.AppImage`（经 `latest.json` + Ed25519 Minisign 验签后更新）。
- **包管理器安装（由对应包管理器统一更新）**：Homebrew Cask（`mm3a-studio`）、Arch Linux Pacman / AUR（正式版 `mm3a-studio-bin`、预览版 `mm3a-studio-pre-bin`）、Debian / Ubuntu `.deb` 与 Fedora / RHEL `.rpm`。其中 Arch Pacman 包（`scripts/build_arch_pacman_pkg.mjs` 与 `packaging/linux/PKGBUILD`）会在包内写入 `/usr/share/mm3a-studio/install-source.txt`（内容为 `pacman\n`，权限 `0644`），供客户端运行期确定性识别 Pacman 托管安装。

---

## 1.5 双通道发布标准流程（方案 A：`main` 正式版 / `dev` 预览版）

为隔离稳定用户体验与新功能早期尝鲜，发布流水线采用确定性双通道门禁：

| 通道                       | 源分支                            | Tag 规范                | GitHub Release                    | Tauri 应用内自升级                            | Homebrew Tap                        | AUR 软件包            |
| -------------------------- | --------------------------------- | ----------------------- | --------------------------------- | --------------------------------------------- | ----------------------------------- | --------------------- |
| **正式版（`stable`）**     | **仅 `main`**（强制校验祖先关系） | `vX.Y.Z`                | Latest Stable                     | 默认订阅（`Stable`）                          | 自动同步 `mm3a-studio` / `mm3a-cli` | `mm3a-studio-bin`     |
| **预览版（`prerelease`）** | **`dev`**（亦兼容 `main`）        | `vX.Y.Z-rc.N`（`N>=1`） | Pre-release（顶部含醒目预览提示） | 需在「设置 → 应用更新」开启「接收预览版更新」 | **跳过，绝不同步**                  | `mm3a-studio-pre-bin` |

### 门禁防呆规则（`.github/workflows/release.yml`）

1. **唯一双轨格式与 Fail-Closed 校验**：
   - 仅允许 **`vX.Y.Z`**（正则 `^v\d+\.\d+\.\d+$` → `channel=stable`、`prerelease=false`）与 **`vX.Y.Z-rc.N`**（正则 `^v\d+\.\d+\.\d+-rc\.[1-9]\d*$` → `channel=prerelease`、`prerelease=true`）。
   - `-alpha`、`-beta`、`rc.0`、build metadata 及自定义后缀一律报错拒绝，不存在 `v0.x` 隐式预览特例。
2. **`prerelease` 只读校验防呆**：
   - 发布通道 100% 由 Tag 本身唯一决定；若手动触发 `workflow_dispatch` 时在 `vX.Y.Z` 上勾选 `prerelease=true`，流水线直接报错拒绝并提示预览版必须使用 `vX.Y.Z-rc.N`。
   - 对 `vX.Y.Z-rc.N` 强制判定为 `channel=prerelease`、`prerelease=true`（即使未勾选 `prerelease` 也不会被标为正式版）。
3. **分支祖先强门禁（fail-closed）**：
   - `channel=stable` 强制验证 `git merge-base --is-ancestor "${GITHUB_SHA}" origin/main`，不在 `main` 上直接失败退出。
   - `channel=prerelease` 验证提交属于 `origin/dev` 或 `origin/main`。
4. **6 处版本号真相源一键同步与校验**：
   - 统一使用 `make bump-version VERSION=<ver>`（底层调用 `scripts/bump_version.mjs`），一次性同步 `Cargo.toml`（仅 `[workspace.package]`）、根 `package.json`、`apps/studio/package.json`、`apps/studio/src-tauri/tauri.conf.json`、`apps/site/package.json` 与 `packaging/linux/PKGBUILD`（同步 `_tagver` 原始版本号、Pacman 合法 `pkgver` 如 `1.0.0_rc.1`、`pkgrel=1`，并固定 `source=` 引用 `${_tagver}`）。
   - 脚本**绝不自动执行 `git commit` / `git tag` / `git push`**，仅输出下一步手动操作指引与 `CHANGELOG.md` 章节提醒；`release.yml` 在 `prepare` 阶段调用 `node scripts/bump_version.mjs --check --expected "${VERSION}"` 确保全部 6 处零漂移。

### 发版操作步骤

**发预览版（在 `dev` 分支）：**

```bash
# 1. 预览改动（不写盘），确认无误后执行同步
make bump-version VERSION=1.1.0-rc.1 ARGS="--dry-run"
make bump-version VERSION=1.1.0-rc.1
make check-version

# 2. 补充 CHANGELOG.md 对应 ## [1.1.0-rc.1] 章节后手动提交并打标
git add Cargo.toml package.json apps/studio/package.json apps/studio/src-tauri/tauri.conf.json apps/site/package.json packaging/linux/PKGBUILD CHANGELOG.md
git commit -m "chore(release): bump version to v1.1.0-rc.1"
git tag v1.1.0-rc.1
git push origin dev v1.1.0-rc.1
```

**发正式版（先将 `dev` 合并回 `main`）：**

```bash
# 在 main 分支确认改动与校验通过
make bump-version VERSION=1.1.0
make check-version

git add Cargo.toml package.json apps/studio/package.json apps/studio/src-tauri/tauri.conf.json apps/site/package.json packaging/linux/PKGBUILD CHANGELOG.md
git commit -m "chore(release): bump version to v1.1.0"
git tag v1.1.0
git push origin main v1.1.0
```

---

## 2. 用户侧验签命令速查

下载任意发行包后，推荐按「**Sigstore 构建证明 → SHA-256 清单 → 平台原生签名**」顺序核验文件来源与完整性。

### 2.1 全端通用：GitHub Sigstore / SLSA 构建证明（推荐）

需要安装 [GitHub CLI (`gh`)](https://cli.github.com/)（`>= 2.49.0`）：

```bash
# 验证任意已下载的发行包（DMG / MSI / EXE / APK / IPA / DEB / RPM / PKG.TAR.ZST / AppImage / tar.gz / zip）
gh attestation verify MM3A-Studio-v0.1.0-aarch64.dmg -R awsl1414/mm3a-studio

# 亦可直接验证 SHA256SUMS.txt 清单本身是否由官方 Release 流水线构建生成
gh attestation verify SHA256SUMS.txt -R awsl1414/mm3a-studio
```

验证通过后，`gh` 会输出 `Verification succeeded!` 并列出对应的 GitHub Actions workflow、commit SHA 与 Sigstore 透明日志（Rekor）记录。

### 2.2 全端通用：SHA-256 哈希核对

将目标发行包与同版本的 `SHA256SUMS.txt` 放在同一目录：

```bash
# macOS
shasum -a 256 -c SHA256SUMS.txt --ignore-missing

# Linux
sha256sum -c --ignore-missing SHA256SUMS.txt
```

Windows PowerShell：

```powershell
Get-FileHash .\MM3A-Studio-v0.1.0-x64-setup.exe -Algorithm SHA256
Select-String -Path .\SHA256SUMS.txt -Pattern 'MM3A-Studio-v0.1.0-x64-setup.exe'
```

### 2.3 Android APK 正式签名与 16 KB 页对齐核验

```bash
apksigner verify --verbose --print-certs MM3A-Studio-v0.1.0-arm64-v8a.apk
zipalign -c -P 16 -v 4 MM3A-Studio-v0.1.0-arm64-v8a.apk
```

### 2.4 macOS 签名与公证核验

```bash
# 核验 .app 包签名完整性与 Hardened Runtime
codesign --verify --deep --strict --verbose=2 "/Applications/MM3A Studio.app"

# 核验 CLI 与守护进程二进制
codesign --verify --strict --verbose=2 "$(command -v mm3a-cli)"
codesign --verify --strict --verbose=2 "$(command -v mm3a-daemon)"

# 已接入 Developer ID 与公证后的 Gatekeeper 评估
spctl --assess --type open --context context:primary-signature --verbose MM3A-Studio-v0.1.0-aarch64.dmg
```

> 若当前发行版处于 Ad-hoc 阶段且 Gatekeeper 阻止首次运行，请先通过 `gh attestation verify` 确认来源无篡改，再执行 `xattr -cr "/Applications/MM3A Studio.app"` 放行。

### 2.5 Windows Authenticode 签名核验

```powershell
# 使用 Windows SDK signtool.exe 校验签名链与时间戳
signtool verify /pa /v .\MM3A-Studio-v0.1.0-x64-setup.exe
signtool verify /pa /v .\mm3a-cli.exe

# 或使用内置 PowerShell 命令（无需安装 Windows SDK）
Get-AuthenticodeSignature .\MM3A-Studio-v0.1.0-x64-setup.exe | Format-List Status, SignerCertificate, TimeStamperCertificate
```

---

## 3. 维护者一键补签与 Secrets 导入指引

`.github/workflows/release.yml` 已预置全端条件签名钩子。未来购置或申请到对应平台证书后，**无需修改任何代码或工作流文件**，运行仓内交互式脚本导入 GitHub Secrets 即可在下次发版自动生效。

### 3.1 使用 `scripts/configure_signing_secrets.sh`

脚本特性：

- 强制先检 `gh auth status` 与目标仓库；
- 所有密码与 Token 均采用隐藏输入并通过 stdin 管道提交 `gh secret set`，**绝不落盘、绝不回显明文、绝不经命令行参数暴露**；
- 内置 `openssl` / `security` / `keytool` 本地预校验与 `--dry-run` 演练模式。

```bash
# 查看全端 7 组 Secrets 当前就绪矩阵
scripts/configure_signing_secrets.sh status

# 进入交互式菜单按需导入任意平台
scripts/configure_signing_secrets.sh

# 安全演练模式（仅校验文件、密码与编码，不写入 GitHub）
scripts/configure_signing_secrets.sh --dry-run updater
scripts/configure_signing_secrets.sh --dry-run macos

# 直接调用单个平台子命令
scripts/configure_signing_secrets.sh updater
scripts/configure_signing_secrets.sh macos
scripts/configure_signing_secrets.sh ios
scripts/configure_signing_secrets.sh windows
scripts/configure_signing_secrets.sh android
scripts/configure_signing_secrets.sh homebrew
```

### 3.2 接入 Tauri 2 应用自升级签名（Ed25519 Minisign）

`apps/studio/src-tauri/tauri.conf.json` 已永久内嵌对应的 Ed25519 Minisign 公钥（Key ID `2D641FCD3F101E9F`），桌面端在下载任意自动更新包后都会执行强密码学验签；BLE 无线蓝牙固件升级（`FF15` OTA）进行期间，客户端与 Rust 后端同步实施 ADR-005 硬门禁，拒绝执行应用安装或重启。

1. **生成或定位离线私钥**：使用 `tauri signer generate -w ~/.tauri/mm3a-studio.key` 生成（或复用既有已与 `tauri.conf.json` 公钥配对的 `~/.tauri/mm3a-studio.key` 与口令）。**注意：私钥与口令绝不入库，更换密钥对必须同步更新 `tauri.conf.json` 的 `plugins.updater.pubkey` 并提前一版过渡。**
2. **上传至 GitHub Secrets**：运行 `scripts/configure_signing_secrets.sh updater`，脚本会校验 Minisign 私钥头并通过 stdin 管道写入 `TAURI_SIGNING_PRIVATE_KEY` 与 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。
3. **发版产物与自动清单**：配置 Secrets 后，`.github/workflows/release.yml` 会在 macOS（`darwin-aarch64`）、Windows（`windows-x86_64`）、Linux x86_64（`linux-x86_64`）与 Linux ARM64（`linux-aarch64`）自动产出 `.sig`（以及 macOS `.app.tar.gz`），并在 `publish` 阶段通过 `scripts/generate_updater_manifest.mjs` 确定性生成 `latest.json` 上传至 GitHub Release；未配置 Secrets 时流水线优雅关闭 `createUpdaterArtifacts`，不阻断常规打包，应用内自动引导用户前往发布页手动更新。

### 3.3 接入 Apple Developer Program（macOS + iOS）

1. **macOS Developer ID Application + 公证**：
   - 在 Apple Developer 签发 **Developer ID Application** 证书，在钥匙串导出为 `.p12` 并设置强密码；
   - 在 App Store Connect → **Users and Access → Integrations → App Store Connect API** 生成 API Key（推荐），记录 `Issuer ID`、`Key ID` 并下载一次性 `.p8` 私钥（亦可继续使用 Apple ID + App 专用密码）；
   - 运行 `scripts/configure_signing_secrets.sh macos`，脚本会自动提取 `.p12` 的 `CN` 供确认并自动 Base64 编码 `.p12` 与 `.p8`。
2. **iOS 正式分发 IPA**：
   - 准备 **Apple Distribution**（或 **Apple Development**）`.p12` 证书，以及匹配 `com.mm3a.studio` 的 `.mobileprovision` 描述文件；
   - 运行 `scripts/configure_signing_secrets.sh ios`；
   - `IOS_EXPORT_METHOD` 默认采用 Xcode 15.3+/16+ 现代枚举值 `release-testing`（对应旧版已弃用的 `ad-hoc`）；也可按需选择 `app-store-connect`、`debugging` 或 `enterprise`。

### 3.4 接入 Windows Authenticode（含开源免费 SignPath 路径）

- **商业证书 / Azure Trusted Signing**：取得标准 `.pfx`（带私钥）后运行 `scripts/configure_signing_secrets.sh windows`，流水线会自动对 `.msi`、`-setup.exe`、`mm3a-cli.exe` 与 `mm3a-daemon.exe` 执行 SHA-256 签名并加盖 DigiCert RFC3161 时间戳。
- **免费开源方案（SignPath Foundation）**：若希望零费用消除 Windows SmartScreen 警告，可向 [SignPath Foundation](https://signpath.org/) 申请开源项目免费代码签名；通过审核后可按 SignPath 官方 GitHub Action 接入工作流，无须导出本地 `.pfx` 私钥。

### 3.5 接入 Homebrew Tap 自动同步（`HOMEBREW_TAP_TOKEN`）

1. 在 GitHub → **Settings → Developer settings → Personal access tokens → Fine-grained tokens** 创建令牌；
2. Repository access 仅勾选 `awsl1414/homebrew-tap`，Permissions 仅授予 **Contents: Read and write**；
3. 运行 `scripts/configure_signing_secrets.sh homebrew` 导入令牌。

---

## 4. 密钥安全与异地备份红线

1. **严禁入库**：任何 `.p12`、`.pfx`、`.p8`、`.jks`、`.keystore`、`.mobileprovision`、Tauri Minisign `.key`/`.env`、私钥明文或 Base64 文本**绝对禁止**提交到 Git 仓库、Issue、PR 或公开日志。
2. **离线双份异地备份**：Android Release Keystore（一旦丢失将导致无法覆盖升级既有 APK）、Tauri Minisign 自升级私钥（一旦丢失将导致既有桌面端无法自动验签升级）与 Apple/Windows 私钥必须至少保存两份加密备份（例如：受主密码保护的密码管理器 + 离线加密存储介质），并分别保管密钥文件与口令。
3. **最小权限与定期轮换**：`HOMEBREW_TAP_TOKEN` 必须使用单仓最小权限 Fine-grained PAT 并设置过期提醒；Apple App Store Connect API Key 与分发证书临近到期前，通过 `scripts/configure_signing_secrets.sh` 平滑轮换。
4. **泄露应急响应**：一旦怀疑任意证书或 Token 泄露，须立即在对应发证机构（Apple Developer / CA / GitHub）吊销凭据、覆盖对应 GitHub Secret，并在下一次发布公告中说明吊销范围。

---

## 5. GitHub 仓库门面与社交预览图提醒

- **Social Preview 横幅（需网页端手动上传）**：仓库内已维护 `docs/assets/showcase/social-preview.png`（`1280 × 640 px` PNG，2:1 OpenGraph 标准尺寸）。GitHub 暂未开放 Social Preview 的 REST/CLI 上传接口，维护者需在 `https://github.com/awsl1414/mm3a-studio/settings` → **General → Social preview → Edit → Upload an image...** 手动上传。
- **仓库展示开关检查**：确认 Settings → General → Features 已按需开启 **Sponsorships**（配合 `.github/FUNDING.yml` 点亮 Sponsor 按钮）与可选的 **Discussions**；正式版发版后勾选 `Set as the latest release` 并分别在浅色/深色模式下核对 `README.md` 与 `README.en.md` 展示效果。

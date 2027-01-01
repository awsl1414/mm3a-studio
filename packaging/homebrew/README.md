# Homebrew Tap for MM3A Studio

Official Homebrew Tap for [MM3A Studio](https://github.com/awsl1414/mm3a-studio) — desktop controller, CLI (`mm3a-cli`), and local daemon (`mm3a-daemon`) for MOONDROP MM3A (`MD-SP-007`) active speakers.

水月雨 **MOONDROP MM3A（`MD-SP-007`）** 全平台控制工作台与命令行工具官方 Homebrew Tap（当前版本 `v0.1.0`）。

## Install / 安装

### macOS Desktop App (Apple Silicon) / macOS 桌面应用

```bash
brew install --cask awsl1414/tap/mm3a-studio
```

> **Gatekeeper note / 首次打开提示**：`MM3A Studio.app` is currently ad-hoc signed and not Apple notarized. If macOS Gatekeeper blocks launch, run:
>
> ```bash
> xattr -cr "/Applications/MM3A Studio.app"
> ```

### CLI & Local Daemon (macOS Apple Silicon & Linux x86_64) / CLI 与本地守护进程

```bash
brew install awsl1414/tap/mm3a-cli
```

Verify installation / 验证安装：

```bash
mm3a-cli --version
mm3a-daemon --version
```

## Upgrade / 升级

```bash
brew upgrade --cask awsl1414/tap/mm3a-studio
brew upgrade awsl1414/tap/mm3a-cli
```

## Uninstall / 卸载

```bash
brew uninstall --cask mm3a-studio
# Optional: remove local app data / 可选：连同本地配置一并清理
# brew uninstall --cask --zap mm3a-studio

brew uninstall mm3a-cli
```

## Source & Releases / 源码与发行版

- Main repository: <https://github.com/awsl1414/mm3a-studio>
- GitHub Releases & `SHA256SUMS.txt`: <https://github.com/awsl1414/mm3a-studio/releases>
- Auto-synced from `awsl1414/mm3a-studio` release workflow (`scripts/render_homebrew_tap.mjs`).

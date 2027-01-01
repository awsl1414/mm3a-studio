# 更新日志（Changelog）

本项目遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 规范与语义化版本（[Semantic Versioning](https://semver.org/lang/zh-CN/)）。

## [1.0.0-rc.3] - 2027-01-01

> **MM3A Studio 1.0 首个全 6 平台完整发布的候选预览版（Release Candidate 3）。** 面向水月雨 **MOONDROP MM3A（`MD-SP-007`）** 有源监听音箱，一次性完整交付 **macOS / Windows（EXE + MSI）/ Linux（x86_64 & ARM64，含 Arch Linux Pacman）/ Android / iOS** 与 **`mm3a-cli`** 全套产物，并与正式版享有同等完整签名与构建溯源校验。

### 核心亮点与更新（Highlights）

- **全 6 平台与全架构完整交付**：
  - **Windows x64**：同时提供支持验签自升级的 **NSIS `.exe`** 安装包与 **`.msi`** 静默部署安装包（预览版自动按 Windows Installer 规范映射 MSI 内部版本号，运行时保留真实 `1.0.0-rc.3` 版本号）；
  - **macOS Apple Silicon**：原生双层液态玻璃（Liquid Glass）三窗工作台（主控台 + 状态栏快捷浮窗 + 可选透明桌宠），支持 DMG 安装与验签自升级；
  - **Linux（`x86_64` & `ARM64`）**：全架构提供 AppImage（支持验签自升级）、`.deb`、`.rpm` 与内置安装来源标记的 **Arch Linux / Manjaro Pacman 包（`.pkg.tar.zst`）**；
  - **移动端（Android / iOS）与 `mm3a-cli`**：Android 正式签名 16 KB 对齐 ARM64 APK、iOS 零 MFi 侧载 IPA 与 4 架构 `mm3a-cli` 命令行工具包。
- **包管理器托管更新体验**：
  - 自动识别 **Homebrew Cask**、**Arch Linux / Manjaro（Pacman / AUR 正式版 `mm3a-studio-bin` 与预览版 `mm3a-studio-pre-bin`）**、**Debian / Ubuntu（`.deb`）** 与 **Fedora / openSUSE（`.rpm`）** 安装来源；
  - 托管安装下仍会第一时间检测并提醒新版本，展示对应包管理器升级命令与一键复制按钮，并严格禁止应用内原地覆写托管文件；独立安装包（macOS DMG、Windows `.exe`、Linux `AppImage`）继续享受签名校验的应用内一键自升级。
- **预览版同等完整签名与全链路校验**：
  - 预览版（`vX.Y.Z-rc.N`）与正式版（`vX.Y.Z`）享有同等完整的四端应用自升级签名（macOS / Windows / Linux x86_64 / Linux ARM64 `latest.json`）、Android 正式发布签名、`SHA256SUMS.txt` 与 GitHub Sigstore / SLSA 构建溯源证明。

## [1.0.0-rc.2] - 2027-01-01

> **MM3A Studio 1.0 全平台候选预览版（Release Candidate 2）。** 在 `rc.1` 基础上完成全 6 平台构建修复、包管理器托管更新适配与预览通道同等完整签名校验，全面覆盖 **macOS / Windows / Linux（x86_64 & ARM64，含 Arch Linux Pacman）/ Android / iOS** 与 **`mm3a-cli`**。

### 新增与改进（Added & Changed）

- **包管理器托管更新体验**：
  - 自动识别 **Homebrew Cask**、**Arch Linux / Manjaro（Pacman / AUR 正式版与预览版）**、**Debian / Ubuntu（`.deb`）** 与 **Fedora / openSUSE（`.rpm`）** 安装来源；
  - 托管安装下仍会第一时间检测并提醒新版本，展示对应包管理器升级命令与一键复制按钮，同时严格禁止应用内原地覆写托管文件，避免与系统包数据库冲突；
  - 独立安装包（macOS DMG、Windows `.exe`、Linux `AppImage`）继续享受签名校验的应用内一键自升级。
- **预览版同等完整签名与全链路校验**：
  - 预览版（`vX.Y.Z-rc.N`）与正式版（`vX.Y.Z`）享有同等完整的应用自升级签名校验（覆盖 macOS / Windows / Linux x86_64 / Linux ARM64 四端）、Android 正式发布签名、`SHA256SUMS.txt` 与 GitHub Sigstore / SLSA 构建溯源证明；
  - Pacman 安装包内置安装来源标记，并在官网下载中心、常见问答与说明文档中同步说明各平台更新方式与校验流程。

### 修复（Fixed）

- 修复 Windows、Linux（x86_64 / ARM64）、Android 与 iOS 跨平台构建条件编译问题，确保全 6 平台产物与桌面 4 端自动更新清单一次完整产出。

## [1.0.0-rc.1] - 2027-01-01

> **MM3A Studio 1.0 全平台候选预览版（Release Candidate 1）。** 专为水月雨 **MOONDROP MM3A（`MD-SP-007`）** 有源监听音箱打造的全平台控制工作台、18 段硬件 PEQ 声学调音中枢与开源自定义固件 `v2` 生态，现已全面覆盖 **macOS / Windows / Linux（x86_64 & ARM64，含 Arch Linux Pacman）/ Android / iOS** 与 **`mm3a-cli`**。

### 核心亮点（Highlights）

- **全 5 端原生覆盖与桌面三窗形态**：
  - **桌面端（macOS / Windows / Linux x86_64 & ARM64）**：主控台 + 状态栏快捷浮窗 + 可选透明伴听桌宠三窗协同；支持快捷调音跨窗实时同步与 macOS 浮窗顶部安全区自适应；macOS 原生适配双层液态玻璃（Liquid Glass）并提供三档材质自由切换，支持全局快捷键与系统休眠唤醒无感恢复。
  - **Linux 全架构原生分发**：除 `x86_64` 外，正式新增 **Linux ARM64**（树莓派 / ARM 笔记本 / Arch ARM）全套产物与 **Arch Linux / Manjaro 原生 Pacman 安装包（`.pkg.tar.zst`）**，并支持 Linux x86_64 与 ARM64 AppImage 应用内验签自升级。
  - **移动端（Android / iOS）**：Android（正式签名 ARM64 APK）与 iOS（零 MFi 侧载 IPA，适配原生液态玻璃底栏）均支持蓝牙无线直连控制、社区调音试听、只读 AI 声学顾问与纯蓝牙无线固件升级。
  - **命令行与自动化（`mm3a-cli` / `mm3a-daemon`）**：单连接复用守护进程与标准 `--json` 输出，提供 macOS ARM64 / Windows x64 / Linux x86_64 / Linux ARM64 四架构发行包，轻松接入 Raycast、Stream Deck 与桌面脚本。
- **免刷机即享专业声学与稳定体验（兼容原厂 1.2.5 固件）**：
  - 桌面端 **USB-C + 蓝牙双轨无冲突直连**，后台静置低功耗轻盈驻留，启动与重连自动回读音箱真实均衡器曲线并隔离内置预设。
  - **全链路原厂 PEQ 防爆音保护**：彻底根除空频段在原厂 `1.2.5` 下触发的滤波器发散爆音隐患，全栈内置预设、工作台与回滚流程均采用安全直通编码。
  - **60 fps 实时频响曲线与专业工具链**：支持削波红线预警、Equalizer APO / REW `.txt` 无损导入导出与 **实时 AutoEQ 自动拟合**。
  - **水月雨社区（[hub.moondroplab.tech](https://hub.moondroplab.tech)）安全沙盒试听**：一键试听社区热门调音，退出试听 100% 无损还原原有曲线与预增益，不覆盖个人配置；社区上游异常时自动优雅降级，不阻塞本地控箱。
  - **多协议只读 AI 声学顾问**：支持 OpenAI、Anthropic、Gemini 及本地 / 局域网模型（含思考型推理模型）；物理级只读设计，只做曲线诊断与参数建议，不写入硬件。
- **自定义固件 `v2` 解锁硬件完全体（按需可选 `v2-lite` / `v2-full` / `v2-debug`）**：
  - **全 5 端一键自动获取官方固件并校验合成**：桌面、Android 与 iOS 均可一键匿名从水月雨官方源下载 `1.2.5` 基线，自动完成完整性核验并缓存本地，一键合成目标固件或安全回滚原厂 `1.2.5`（仓库与安装包零专有二进制入库，保留本地离线导入兜底）。
  - **回滚原厂自动安全清洗**：从 `v2` 刷回原厂 `1.2.5` 或 `v2-lite` 前自动清洗共享 PEQ 槽位并切回监听平直预设，确保双向升降级零爆音；`v2-lite` / `v2-full` / `v2-debug` 全三档共享调音防爆音护栏。
  - **官方新版固件自动感知与安全兼容模式**：内置官方新版本识别机制，不对不兼容的新版固件误打补丁；音箱运行较新原厂固件时客户端自动以原厂安全兼容模式运行，项目端每日自动巡检官方目录并提醒适配升级。
  - **18 段原生硬件 PEQ + 内存即时试听**：释放双功放全部算力，高频微调直走易失内存不消耗内置存储寿命；内置 **2.5 kHz 主动分频高音安全护栏** 与 **房间麦克风扫频校准向导**。
  - **全通路软静音防爆音 + 5 路输入直切防断联**：显著抑制切源与调音切换爆音，根治快速切换蓝牙 / USB / AUX / 光纤 / 同轴导致的 USB 断联，支持开机默认输入源记忆。
  - **原厂缺失的硬件级精控**：`0.05 dB` 硅片级左右声道平衡、`-3 dB` 相位无损单声道监听、左右声道物理互换（开机保持）、USB 模式原生键盘音量键直控、指示灯亮度分级调光 / 夜间熄灯、精准步进音量与一键清空蓝牙配对表。
- **安全护栏、双通道自升级与开源透明**：
  - **纯蓝牙无线安全 OTA**：自动拦截 AUX 模式或 USB 直连风险，提供刷完若卡蓝灯/自动关机时的 2–3 秒长按旋钮安心恢复说明，每版固件均经离线仿真全量校验。
  - **双通道自升级与全链路溯源**：正式版（`vX.Y.Z`）与预览版（`vX.Y.Z-rc.N`）严格隔离，桌面端在「设置 → 应用更新」开启「接收预览版更新」即可自动验签升级；全产物附带 GitHub Sigstore / SLSA 构建证明与 `SHA256SUMS.txt`。
  - **100% 开源零遥测**：本地敏感凭据由系统钥匙串安全隔离，零广告、零后台上报。

### 相关链接

- **产品官网**：<https://awsl1414.github.io/mm3a-studio/>
- **完整功能与固件增强对照表**：<https://awsl1414.github.io/mm3a-studio/compare.html>

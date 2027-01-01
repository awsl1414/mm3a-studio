# 更新日志（Changelog）

本项目遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 规范与语义化版本（[Semantic Versioning](https://semver.org/lang/zh-CN/)）。

## [Unreleased]

### 修复（Fixed）

- **托盘快捷调音同步与浮窗显示**：主控台与菜单栏快捷浮窗的常用调音设置现已实时保持同步，并优化了 macOS 快捷浮窗在屏幕顶部附近的边界自适应，避免内容被裁切。
- **重连真实曲线回读与预览状态提示**：应用重启或重新连接音箱后自动回读硬件当前的均衡器曲线，隔离内置预设与用户修改，并完善了多段数均衡器的预览与同步状态提示。

## [1.0.0] - 2027-01-01

> **MM3A Studio 1.0 首个正式版发布！** 专为水月雨 **MOONDROP MM3A（`MD-SP-007`）** 有源监听音箱打造的全平台控制工作台、18 段硬件 PEQ 声学调音中枢与开源自定义固件 `v2` 生态，现已全面覆盖 **macOS / Windows / Linux / Android / iOS** 与 **`mm3a-cli`**。

### 核心亮点（Highlights）

- **全 5 端原生覆盖与桌面三窗形态**：
  - **桌面端（macOS / Windows / Linux）**：主控台 + 状态栏快捷浮窗 + 可选透明伴听桌宠三窗协同；macOS 原生适配双层液态玻璃（Liquid Glass）并提供三档材质自由切换，支持全局快捷键与系统休眠唤醒无感恢复。
  - **移动端（Android / iOS）**：Android 支持蓝牙 + USB-C OTG 双通道直连（正式签名 ARM64 APK，16 KB 页对齐）；iOS 支持纯蓝牙无线直连（零 MFi、个人 Apple ID 即可侧载）并适配原生液态玻璃底栏。
  - **命令行与自动化（`mm3a-cli` / `mm3a-daemon`）**：单连接复用守护进程与标准 `--json` 输出，轻松接入 Raycast、Stream Deck 与桌面脚本。
- **免刷机即享专业声学与稳定体验（兼容原厂固件）**：
  - 桌面端 **USB-C + 蓝牙双轨无冲突直连**，后台静置低功耗轻盈驻留，冷启建链迅速稳定。
  - **60 fps 实时频响曲线与专业工具链**：支持削波红线预警、Equalizer APO / REW `.txt` 无损导入导出与 **实时 AutoEQ 自动拟合**。
  - **水月雨 Hub 社区安全沙盒试听**：一键试听社区热门调音，退出试听 100% 无损还原原有曲线与预增益，绝不误覆盖个人配置。
  - **多协议只读 AI 声学顾问**：支持 OpenAI、Anthropic、Gemini 及本地 / 局域网模型（含思考型推理模型）；物理级只读设计，只做曲线诊断与参数建议，绝不越权写入硬件。
- **自定义固件 `v2` 解锁硬件完全体（按需可选 `v2-lite` / `v2-full` / `v2-debug`）**：
  - **18 段原生硬件 PEQ + 内存零磨损试听**：释放双功放全部算力，高频微调直走易失内存不消耗 Flash 寿命；内置 **2.5 kHz 主动分频防烧高音护栏** 与 **房间麦克风扫频校准向导**。
  - **全通路软静音防爆音 + 5 路输入直切防断联**：显著抑制切源与调音切换爆音，根治快速切换蓝牙 / USB / AUX / 光纤 / 同轴导致的 USB 断联，支持开机默认输入源记忆。
  - **原厂缺失的硬件级精控**：`0.05 dB` 硅片级左右声道平衡、`-3 dB` 相位无损单声道监听、左右声道物理互换、原生系统音量键直控、指示灯亮度分级调光 / 夜间熄灯、精准步进音量与一键清空蓝牙配对表。
- **安全护栏、自升级与开源透明**：
  - **纯蓝牙无线安全 OTA**：自动拦截 AUX 模式或 USB 直连风险，每版固件均经离线 CPU 指令级仿真全量门禁校验，支持免按键自动重启与一键回滚原厂固件。
  - **应用内验签自升级与全链路溯源**：1.0 起默认订阅 Stable 正式通道，内置 Ed25519 验签自升级（OTA 刷机期间硬拦截重启）、全产物 GitHub Sigstore / SLSA 构建证明与 Homebrew 一键安装（`brew tap awsl1414/tap && brew install --cask mm3a-studio`）。
  - **100% 开源零遥测**：本地敏感凭据由系统钥匙串安全隔离，零广告、零后台上报。

### 相关链接

- **产品官网**：<https://awsl1414.github.io/mm3a-studio/>
- **完整功能与固件增强对照表**：<https://awsl1414.github.io/mm3a-studio/compare.html>

## [0.1.0] - 2026-12-31

> **首个公开预览版（Pre-release）**：覆盖全 5 平台原生工作台、独立 CLI / 守护进程、BT8961B 自定义固件 v2 工具链与双语产品官网。

### 新增（Added）

- **Rust 核心与 CLI / 守护进程（9 Crates）**：
  - 完整落地 `mm3a-protocol`、`mm3a-fot`、`mm3a-transport`、`mm3a-community`、`mm3a-ai`、`mm3a-storage`、`mm3a-core`、`mm3a-daemon`、`mm3a-cli`，全仓开启 `unsafe_code = "forbid"`、`deprecated = "deny"` 与零 `unwrap()`/`panic!` 工程约束。
  - 实现四层 SQLite WAL 离线存储与 L4 系统钥匙串（Keyring）密钥纵深防御，`mm3a-daemon` 单拥有者连接复用与 `mm3a-cli --json`（Schema `1.0.0`）契约输出。
- **BT8961B 自定义固件 `v2` 与安全 OTA 平台**：
  - 声明式离线补丁构建支持 `v2-lite`、`v2-full`、`v2-debug` 三档配置：解锁 18 段对称 PEQ、原生系统音量键（UAC1 FU2 易失调节）、5 路输入直切（含 `F23 SET` 同源幂等护栏防 USB `MODE 6` 控制器重启）与开机默认源、真静音位（E-19）、动态自动休眠、WS2812B 指示灯调光、60/80 ms 蓝牙低延迟模式（E-18）、非蓝牙背景态放行严格 4 字节只读 `GAIA F0 CORE`（`op ∈ {0x01, 0x04, 0x05}`）以及 Module D `sw_reset_kick(4)` 免按键自动冷启（E-17）。
  - 集成 Unicorn 7/7 离线指令级仿真门禁与 Python ↔ Rust 跨语言 `.fot` / `v2_cfg_t` 互验；内置 BLE `FF15` 安全无线 OTA 向导（强制拔除 USB-C、5 项显式确认、默认 `20 ms` 实机稳定流控、macOS CoreBluetooth `1 s` 写卡顿自恢复与 `10 s` 写入硬超时、终块 `90 8B FF` 后保连 ≥ 5 秒、按源轨道区分的原厂 `1.2.5` 首刷长按旋钮 2–3 s 开机引导、旧版 `v2` 非蓝牙背景态 `ATT 0x08 → F31 op 0x07` 探测回退及原厂 `1.2.5` 一键回滚）。
- **桌面三窗口工作台与视觉体验（macOS / Windows / Linux）**：
  - 落地主控台 `main` + 托盘快捷浮窗 `popover` + 独立透明桌宠 `mascot` 三窗口协同形态，支持 macOS 26/27 官方 `NSGlassEffectView` 防直透双层液态玻璃与 240Hz 液滴弹簧引擎。
  - 内置三位旗舰二次元桌宠（星月·米娅 / 樱羽·小晴 / 夜航·露娜）与纯净监听模式一键切换；集成水月雨 Hub 社区调音与评论同步、房间麦克风校准扫频（AutoEQ）及多协议只读声学 AI 助手。
- **移动端原生工作台（Android / iOS）**：
  - **Android**：支持 BLE GATT + USB-C OTG HID `0x4B` 双通道直连，提供 16 KB ELF 页对齐的正式签名 ARM64 APK，适配 Android 10–17 Edge-to-Edge 全面屏。
  - **iOS**：采用纯 BLE GATT 无线直连（零 MFi、支持个人免费 Apple ID 侧载）并集成原生 iOS 26/27 液态玻璃底部导航栏。
- **独立双语产品官网（`apps/site`）**：
  - 上线简体中文 / English 双语产品官网，接入 GitHub Pages 自动部署与 GitHub Releases API 自动水合（兼容 Pre-release 回退探测与 `SHA256SUMS.txt` 校验槽位）。

### 优化（Changed）

- **三端实机性能调优与零警告门禁**：
  - 消除桌面 WebKit 空闲动画自旋、压缩 IOSurface 显存占用、修复 Android WebGL2 渲染阻塞、以原生 `NSWorkspace` 取代 1Hz `osascript` 轮询，并在静音态跳过 VU 状态变更。
  - 建立覆盖 `rulesync`、OpenSpec、API Schema、Rust、Web（Biome / `svelte-check` / Vitest / 产物纯净度）、产品官网、Firmware / Unicorn 与跨语言互验的并行零警告门禁。

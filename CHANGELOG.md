# 更新日志（Changelog）

本项目遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 规范与语义化版本（[Semantic Versioning](https://semver.org/lang/zh-CN/)）。

## [Unreleased]

## [1.0.0] - 2027-01-01

> **首个正式版（Stable Release）**：完成全 5 平台原生工作台（macOS / Windows / Linux / Android / iOS）、`mm3a-cli` / `mm3a-daemon`、BT8961B 自定义固件 `v2`（27 洞 / 67 锚点，三档补丁数 `62/96/101`）、全端自升级与商业级双语展示生态闭环；自 `1.0.0` 起应用自升级默认订阅 **Stable** 正式通道。

### 新增（Added）

- **全端 GitHub Releases 自升级与分发证明（W70–W77）**：桌面端集成 `tauri-plugin-updater` 与 Ed25519 Minisign 验签，支持 `Stable` / `Pre-release` 双轨切换、`.github/workflows/release.yml` 签名产出 `latest.json`，并在 BLE `FF15` OTA 刷机活跃期间硬拦截安装与重启；移动端内置新版本检测与发行包跳转引导。同步落地 Homebrew Tap 自动渲染（`mm3a-studio` Cask / `mm3a-cli` Formula）、GitHub Sigstore / SLSA 构建证明、6 端签名钩子、`docs/RELEASE_SIGNING.md` 与 `scripts/configure_signing_secrets.sh` 一键导入工具。
- **固件 `C18`/`C19` 切模式防杂音软静音抑制与 BLE `F23 SET USB` 固件级保活（W78B）**：新增纯净 XIP 洞位 `C18`（316 B）与 `C19`（216 B，全仓共 27 洞 / 67 锚点，三档补丁数 `62/96/101`）；4 张 `ACM8625S` 初始化表末改为 `0x0E` 防提前 `Play`，落地幂等 `0x0F→15 ms→0x0E` 软静音斜坡、翻转 `v2_acm_i2s_reinit_safe` 时序、4 路 Exit 软静音与 USB/AUX/SPDIF Enter 稳态延时（`25/40/30 ms`）、物理模式键常态去冗余重刷、跨模用户手动静音保护及 `hw_spk_unmute` 同步恢复；`PROMPT_MUTE == 1` 时跳过 `mp3_res_play` 空等直跳 `0x1002377A` 完整恢复 `dac_dvol` 等栈态；`v2-full+` 下 BLE `F23 SET USB` 原子置位易失 RAM `0x0002BBE3 |= 0x20`（0 Flash 写）；Unicorn 新增 `Case U-09`（T-01..T-09）三档全绿。
- **专业声学护栏、硬件调试台与多协议只读 AI（W84–W88）**：
  - **`AUX` 模式 OTA 强拦截与纯蓝牙 `PRE_GAIN` 精确保序**：在 `AUX` 输入态强制阻断 BLE `FF15` OTA 启动；纯蓝牙链路写入 PEQ 增益前按安全顺序预压 `PRE_GAIN`，防止峰值削波爆音。
  - **双 `ACM8625S` `0.05 dB` 硅片级左右平衡实证**：按右主 `0x58` / 左从 `0x5C` 寄存器实测步进与量程（理论误差 `< 0.00003 dB`），并提供 2.5 kHz 主动分频硬件禁区拦截。
  - **房间扫频安全护栏与社区沙盒试听无损恢复**：麦克风校准扫频增加安全护栏与异常中断兜底；水月雨 Hub 社区调音试听退出 100% 无损恢复原始硬件曲线，并补齐清晰的 `预增益` 标签。
  - **多协议只读 AI 与硬件调试台升级**：支持本地/局域网 HTTP 端点与思考型推理模型适配（严格保持只读零自动改写）；硬件调试台升级为全中文寄存器表，并在纯蓝牙只读链路下清晰隔离不可写能力。
- **商业级双语展示、技术 SEO 与赞助生态（W91–W92）**：
  - 重构中英双语商业级 `README.md` / `README.en.md` 与社区模板（`CONTRIBUTING.md`、`SECURITY.md`、Issue/PR 模板），首屏内置 4 列 × 8 维度完整功能增强对比矩阵与高清场景图。
  - 官网 `apps/site` 全面补齐技术 SEO（Open Graph / Twitter Card / Canonical / JSON-LD `SoftwareApplication` + `FAQPage` / `robots.txt` / `sitemap.xml` / `site.webmanifest` / `og-cover.png`），新增 `#compare` 全维度对比区与 `#sponsor` 微信赞赏支持区块。

### 优化（Changed）

- **macOS 原生事件监听与冷启性能跃迁（W88）**：以原生 `NSWorkspace` 通知替代外部 `log stream` 子进程，macOS 后台整树静置 CPU 下降 **21.8×**（`11.78% → 0.54%`，`0` 孤儿进程）；去重冷启 USB 探测并将建链耗时提速 **3.27×**（`1,374 ms → 420 ms`）。
- **节日彩蛋克制重构与全端视觉对比度提升（W86–W87）**：消除冷启突袭弹窗，改为边栏轻入口、顶部独立身份横幅与日级去重；全面修复桌面与移动端明暗主题及无玻璃模式下的高对比度可读性。
- **产品官网零跳变与下载体验（W71）**：通过 CSS Grid 叠层消除交互布局跳变与抖动（`0.00px`），增强下载中心一键复制与平台识别体验。

### 修复（Fixed）

- **四层端到端快速切源 USB 断联与非 BT 重连死锁根治（W78A）**：`NativeBleTransport` 对 `OTA TX (FF14)` 改为按需懒订阅以消除非蓝牙背景态 Guard v2 `ATT 0x08` 建链死锁；`probe_via_ble` 对 `F31 op 0x07` 瞬态超时放宽读超时（`>= 1,000 ms`）并短退避复探防止误降级 `V2Full→V2Lite`；`SessionState` 缓存 `usb_keepalive_ram_armed` 并为 BLE 切源配置 `1,200 ms` 读超时与 3 次退避重试（`250/400/600 ms`）及静默保护窗；`device_service` 严禁单次 `ble_timeout` 自杀式驱逐健康 BLE 句柄（须连续 `>= 3` 次且探活失败）；前端 `DeviceStore` 引入 `120 ms` 意图合并防抖并忽略单次 `ble_timeout` 盲刷新。
- **BLE OTA 加固与固件 Guard 完善（W72–W73）**：收敛 macOS CoreBluetooth `20 ms` 默认流控与 `1 s`/`10 s` 写超时自恢复，补充旧版 `v2` 非蓝牙背景态 `ATT 0x08 → F31 op 0x07` 探测回退及原厂 `1.2.5` 首刷长按旋钮 2–3 s 开机引导；固件 `C1`/`C4` 放行严格 4 字节只读 `GAIA F0 CORE`（`op ∈ {0x01, 0x04, 0x05}`）并确保 `F23 SET` 同源幂等防 USB `MODE 6` 控制器重启。
- **`mm3a-cli` Tokio 运行时 Panic 修复与状态徽章裁切门禁（W88）**：修复 `mm3a-cli` 在 `block_on` 路径调用休眠引发的运行时 Panic，补齐 Equalizer APO 18 段上限与 tracing 日志埋点；修复 `v2-debug` 顶部截断状态徽章的字形裁切（`leading-none → leading-snug`）并写入 UI 架构永久门禁。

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

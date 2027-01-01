<div align="center">

<img src="apps/site/public/favicon.svg" alt="MM3A Studio Logo" width="76" height="76" />

<h1>MM3A Studio</h1>

<p>
  <strong>面向水月雨 MOONDROP MM3A（<code>MD-SP-007</code>）的全平台声学控台、官方社区客户端与自定义固件 v2 平台</strong>
</p>

<p>
  零强制刷机开箱即用 · 原生 18 段硬件 PEQ 与 AutoEQ · 双 <code>ACM8625S</code> 0.05 dB 声道平衡 · 安全 BLE <code>FF15</code> 无线 OTA
</p>

<p>
  <strong>简体中文</strong> ·
  <a href="./README.en.md">English</a> ·
  <a href="https://awsl1414.github.io/mm3a-studio/">在线官网</a> ·
  <a href="#-功能增强全景对比">功能全景对比</a> ·
  <a href="#-开箱即用安装">下载安装</a> ·
  <a href="#-赞赏与支持">赞赏支持</a>
</p>

<p>
  <a href="https://github.com/awsl1414/mm3a-studio/releases"><img src="https://img.shields.io/github/v/release/awsl1414/mm3a-studio?include_prereleases&style=flat-square&label=Release&color=0ea5e9" alt="GitHub Release" /></a>
  <a href="https://github.com/awsl1414/mm3a-studio/actions/workflows/ci.yml"><img src="https://github.com/awsl1414/mm3a-studio/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
  <img src="https://img.shields.io/badge/Platforms-macOS%20%7C%20Win%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-1e293b?style=flat-square" alt="Platforms" />
  <a href="https://github.com/awsl1414/homebrew-tap"><img src="https://img.shields.io/badge/Homebrew-awsl1414%2Ftap-f59e0b?style=flat-square&logo=homebrew&logoColor=white" alt="Homebrew Tap" /></a>
  <img src="https://img.shields.io/badge/Stack-Rust%20%C2%B7%20Tauri%202%20%C2%B7%20Svelte%205-0f172a?style=flat-square" alt="Tech Stack" />
  <img src="https://img.shields.io/badge/License-MIT-10b981?style=flat-square" alt="MIT License" />
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/showcase/hero-desktop-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/showcase/hero-desktop-light.webp" />
  <img src="docs/assets/showcase/hero-desktop-dark.webp" alt="MM3A Studio Desktop Console (Adaptive Light/Dark)" width="100%" />
</picture>

</div>

---

## ✨ 功能增强全景对比

> **双轨自适应，零强制刷机**：同一套 MM3A Studio 自动探测音箱固件能力位图——**原厂 `1.2.5` 固件免刷机即享全端控台、社区沙盒、只读 AI 与 Flash 寿命保护**；需要原生系统音量键、5 路输入直切、18 段硬件 PEQ 与 0.05 dB 硅片级平衡时，可通过内置安全 BLE `FF15` OTA 向导平滑升级 `v2-lite` / `v2-full`（并随时一键无损回滚）。

**图例**：`❌` 不支持 · `⚠️` 存在局限或 Flash 磨损风险 · `✅` 完整支持 · `🌟` 旗舰独占增强

| 功能维度                            |                原厂 App + 原厂固件                |                                                                MM3A Studio + 原厂固件<br/>`免刷机即享`                                                                 |                            MM3A Studio + `v2-lite`<br/>`纯净增强`                            |                                                                             MM3A Studio + `v2-full`<br/>`旗舰全能`                                                                             |
| :---------------------------------- | :-----------------------------------------------: | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------: | :------------------------------------------------------------------------------------------: | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------: |
| **1. 多端覆盖与窗口形态**           |                   ❌ 仅手机单端                   |                      ✅ **全 5 端原生**：macOS / Win / Linux 三窗（主控+托盘+桌宠）+ iOS 液态玻璃 + Android BLE/OTG + `mm3a-cli` / `mm3a-daemon`                       |                               ✅ 全 5 端原生 + CLI / 守护进程                                |                                                                            🌟 全 5 端原生 + 全套硬件遥测与调试面板                                                                             |
| **2. 连接通信与切源稳定性**         |    ⚠️ 单 BLE 易断联；无输入直切；无采样率显示     |                                       ✅ 桌面 USB-C HID + BLE 双轨仲裁；后台 `0.54%` CPU、`420 ms` 冷启建链；诚实显示真实输入态                                        |            🌟 5 路输入直切（BT/USB/AUX/OPT/COAX）+ `F23` 同源幂等守卫防 USB 重启             |                                               🌟 全三档防抖 + `F23 SET USB` 固件级易失 RAM 保活 + 硬件真实采样率（`44.1–96 kHz`）与 20 Hz VU 表                                                |
| **3. 听感保护与杂音根治**           |       ⚠️ 切源偶发爆音/电流冲击；调音易爆音        |                                                  ✅ 遵循 `PRE_GAIN` 写入前预压增益（Pre-Ducking）与防削波余量自动钳位                                                  | 🌟 固件 `C18`/`C19` 切源软静音斜坡（`0x0F→15 ms→0x0E`）+ 跨模用户静音保护 + 无提示音跳过空等 |                                                            🌟 全套切源软静音斜坡 + 开机强制静音 / 可选 `XRES` 静音包 + 防爆音解静音                                                            |
| **4. PEQ 调音与专业声学工具**       |       ⚠️ 9 段手机滑块；无曲线图；无导入导出       |                             ✅ 8 段硬件 PEQ + 60 fps 频响叠加曲线 + 削波预警 + Equalizer APO / REW `.txt` 无损互通 + `1.43 ms` Rust AutoEQ                             |           ✅ 8 段零 Flash 磨损编辑（仅显式保存落盘）+ 全套专业频响与 AutoEQ 工作台           |                                         🌟 **原生 18 段对称硬件 PEQ** + `HID 0x3E` RAM 零磨损试听 + 房间扫频校准向导 + `C10` 2.5 kHz 分频防烧高音护栏                                          |
| **5. 原厂缺失的硬件精控**           | ❌ 无平衡/单声道/直切/原生音量；`0x23` 磨损 Flash |                        ✅ 调用原厂隐藏 GAIA（L/R 互换 `F30`、永久静音提示音 `F14`、Sony LDAC `F16`、远程关机 `F24`）并严禁高频 `0x23` 护 Flash                         | 🌟 13 B 原地恢复 **UAC1 FU2 原生系统音量键**（17 档零磨损）+ 全 5 路 L/R 互换 + 静态关闭休眠 | 🌟 双 `ACM8625S` **0.05 dB 左右平衡**（误差 `< 0.00003 dB`，拖动零磨损）+ 单声道 `-3 dB` 监听 + WS2812B 调光/熄灯/律动 + 动态休眠超时 + 60/80 ms 蓝牙游戏低延迟 + 不关机清空配对表（二次确认） |
| **6. 官方社区与只读 AI 助手**       |       ⚠️ 官方 App 社区浏览，切出不自动复原        | ✅ 水月雨 Hub 社区浏览/同步 + **试听安全沙盒**（退出 100% 恢复原配置与预增益）+ 多协议**只读 AI 声学助手**（OpenAI / Anthropic / Gemini / 本地模型，物理级只读防火墙） |                        ✅ 社区沙盒 + 只读 AI 声学助手（8 段自动求解）                        |                                                                 🌟 社区沙盒 + 只读 AI 声学助手（18 段全解锁推荐与防削波校验）                                                                  |
| **7. 安全 OTA、自升级与开源透明**   |         ❌ 闭源黑盒；曾发生固件误推送风险         |        ✅ 内置 BLE `FF15` 安全 OTA 向导（强制校验 `857,088 B` + `0xC6A3A868`、拦截 AUX/USB 风险）+ Ed25519 自升级 + SLSA 溯源 + Keychain 隔离 + 100% 开源零遥测        |    🌟 Unicorn 7+1 离线仿真防变砖门禁 + Module D 免按键自动冷启 + 一键无损回滚原厂 `1.2.5`    |                                                                 🌟 完整防变砖仿真门禁 + 免按键升级 + 一键无损回滚原厂 `1.2.5`                                                                  |
| **8. 视觉材质、快捷联动与个性体验** |        ❌ 固定移动端界面，无快捷键/自动化         |                 ✅ macOS 原生液态玻璃三档可调（关材质零阉割动效）+ 明暗正交双变体 & JSON 主题工坊 + 全局快捷键/应用联动 + 克制伴听桌宠（一键纯净监听）                 |                             ✅ 全套三窗材质、快捷联动与桌宠体验                              |                                                                       🌟 桌宠与 WS2812B 灯效直连硬件 20 Hz 实时电平律动                                                                        |

> **硬件开发者专用轨道 `v2-debug`**：在 `v2-full` 全量能力之上，额外开放受 `2.5 kHz` 分频保护护栏约束的双 `ACM8625S` I²C 寄存器读写与 `EP0 RingLog` 环形诊断日志导出，免拆机完成声学与固件排障。

---

## 📊 实测量化性能指标

全部数据来自桌面端、移动端与固件仿真流水线实机剖析结果，拒绝纸面估算：

| 指标维度                     | 实测结果                                  | 工程实现要点                                                        |
| :--------------------------- | :---------------------------------------- | :------------------------------------------------------------------ |
| **macOS 后台静置 CPU**       | **`0.54%`**                               | 原生 `NSWorkspace` 事件监听取代子进程轮询，静音态零无效帧刷新       |
| **冷启动建链耗时**           | **`420 ms`**                              | Rust Async-First 并发枚举 USB HID `0x4B` 与 BLE GATT，零主线程阻塞  |
| **桌面 UI & 18 段 PEQ 渲染** | **`60 fps` · `0 ms` 强制回流**            | GPU 合成管线 + Canvas 频响绘图，20 Hz 实时 VU 表实现 **`0` Layout** |
| **双 `ACM8625S` 平衡精度**   | **`0.05 dB` 步进（误差 `< 0.00003 dB`）** | 硅片级寄存器查表写入，Ch1/Ch2 同步维持 2.5 kHz 主动分频相位一致     |
| **18 段 AutoEQ 求解速度**    | **`1.43 ms`**                             | 核心算法下沉 Rust 原生求解，自动计算防削波 `PRE_GAIN` 负余量        |
| **iOS 移动端体积与功耗**     | **`448 kB` gzip · `0.03%` 空闲 CPU**      | 原生 iOS 液态玻璃底栏插件 + 零 MFi 纯 BLE GATT，轻盈省电            |

---

## 📸 真实产品界面画廊

### 18 段硬件 PEQ、AutoEQ 与水月雨官方社区工作台

<p align="center">
  <img src="docs/assets/showcase/peq-18band-workbench.webp" alt="18-Band PEQ & AutoEQ Workbench" width="100%" />
</p>

### iOS 原生液态玻璃 4 Tab 交互（零 MFi 纯 BLE 直连）

<p align="center">
  <img src="docs/assets/showcase/mobile-ios-showcase.webp" alt="iOS Native Liquid Glass 4-Tab Showcase" width="100%" />
</p>

### 托盘快捷浮窗 · 克制伴听桌宠 · Android BLE + USB OTG 双通道

<p align="center">
  <img src="docs/assets/showcase/desktop-ecosystem-showcase.webp" alt="Desktop Tray Popover, Companion Mascot, and Android Showcase" width="100%" />
</p>

---

## 🚀 开箱即用安装

### 方式一：Homebrew 一键安装（macOS / Linux）

```bash
# 添加官方 Tap 并安装桌面端（macOS Apple Silicon）
brew tap awsl1414/tap
brew install --cask mm3a-studio

# 安装独立 CLI 与本地守护进程（macOS Apple Silicon / Linux x86_64）
brew install mm3a-cli

# 后续一键升级
brew upgrade --cask mm3a-studio && brew upgrade mm3a-cli
```

### 方式二：GitHub Releases 全 6 端直装

前往 [**GitHub Releases**](https://github.com/awsl1414/mm3a-studio/releases) 或 [**官方产品页**](https://awsl1414.github.io/mm3a-studio/) 下载对应平台安装包：

| 平台             | 发行包                                     | 通道与签名说明                                                                                                                 |
| :--------------- | :----------------------------------------- | :----------------------------------------------------------------------------------------------------------------------------- |
| **macOS**        | `MM3A-Studio-<tag>-aarch64.dmg`            | USB HID + UAC1 + BLE；内置 Ed25519 自升级；Ad-hoc 阶段首次被 Gatekeeper 拦截可执行 `xattr -cr "/Applications/MM3A Studio.app"` |
| **Windows**      | `MM3A-Studio-<tag>-x64-setup.exe` / `.msi` | USB HID + UAC1 + BLE；内置 Ed25519 自升级                                                                                      |
| **Linux**        | `.deb` / `.rpm` / `.AppImage`              | 安装包自动部署 `70-mm3a-studio.rules`（免 root USB 权限）；支持 XDG Portal 全局快捷键                                          |
| **Android**      | `MM3A-Studio-<tag>-arm64-v8a.apk`          | **BLE GATT + USB-C OTG HID**；已启用 4096-bit RSA 正式签名与 16 KB ELF 页对齐                                                  |
| **iOS**          | `MM3A-Studio-<tag>-ios*.ipa`               | **纯 BLE GATT（零 MFi 认证限制）**，支持个人免费 Apple ID 侧载                                                                 |
| **CLI / Daemon** | `mm3a-cli-<tag>-<target>.tar.gz` / `.zip`  | 稳定 `--json` 契约，无缝接入 Shell / Raycast / Alfred / Stream Deck                                                            |

### 密码学来源校验（Sigstore / SLSA 构建证明）

全部 GitHub Releases 发行包、`latest.json` 与 `SHA256SUMS.txt` 均附带 **GitHub Sigstore / SLSA 构建证明**，可用官方 `gh` 一键验真：

```bash
gh attestation verify MM3A-Studio-v0.1.0-aarch64.dmg -R awsl1414/mm3a-studio
gh attestation verify SHA256SUMS.txt -R awsl1414/mm3a-studio
```

> 桌面端内置基于 `tauri-plugin-updater` 的 **Ed25519 Minisign 验签自升级**（支持 `Stable` / `Pre-release` 双轨切换），并在 BLE `FF15` OTA 刷机活跃期间自动硬拦截更新安装与重启，确保零中断风险。完整 7 组签名与验签速查见 [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md)。

<details>
<summary><strong>🛠️ 开发者本地构建与 9 组验证金字塔命令（点击展开）</strong></summary>

```bash
# 安装 Node 工具链（pnpm + rulesync + openspec + biome）
pnpm install

# 安装 Python Unicorn 离线仿真依赖（独立 .venv）
uv sync --group sim

# 同步多 Agent 规则、技能与钩子（严禁手改生成目录）
make sync

# 一站式并行验证门禁（Agent + OpenSpec + API + Rust + Web + Site + Firmware + Unicorn + 跨语言互验）
make verify

# 按域快速验证
node scripts/verify.mjs --only agents     # rulesync 零漂移与健康度
node scripts/verify.mjs --only spec       # OpenSpec 严格校验
node scripts/verify.mjs --only api        # OpenAPI / JSON Schema 不变量
node scripts/verify.mjs --only rust       # Cargo workspace (fmt/clippy/test)
node scripts/verify.mjs --only web        # Biome + svelte-check + Vitest + dist 纯净度
node scripts/verify.mjs --only firmware   # 固件工具 + Profile + Unicorn + 跨语言互验
```

</details>

---

## 🏗️ 系统架构一览

```mermaid
flowchart LR
  subgraph UI["全端界面层 (Tauri 2 + Svelte 5)"]
    Main["桌面主控台 (main)"]
    Tray["托盘快捷浮窗 (popover)"]
    Mascot["透明伴听桌宠 (mascot)"]
    Mobile["iOS / Android 移动工作台"]
    CLI["mm3a-cli (--json)"]
  end

  subgraph Core["Rust Edition 2024 核心引擎 (零 unsafe / 零 panic)"]
    Daemon["mm3a-daemon (单拥有者连接仲裁)"]
    Engine["mm3a-core (双轨 DeviceCapabilities 状态机)"]
    Proto["mm3a-protocol & mm3a-fot (纯协议与补丁校验)"]
    Hub["mm3a-community (Hub 试听安全沙盒)"]
    AI["mm3a-ai (物理只读声学防火墙)"]
    Store["mm3a-storage (SQLite WAL + L4 Keychain)"]
  end

  subgraph Hardware["MOONDROP MM3A 硬件层 (BT8961B + 双 ACM8625S)"]
    HID["USB-C HID 0x4B / UAC1 FU2"]
    BLE["BLE GATT (GAIA / FF15 OTA)"]
    FW["原厂 1.2.5 或自定义固件 v2 (Unicorn 7+1 门禁)"]
  end

  Main --> Engine
  Tray --> Engine
  Mascot --> Engine
  Mobile --> Engine
  CLI --> Daemon
  Daemon --> Engine
  Engine --> Proto
  Engine --> Hub
  Engine --> AI
  Engine --> Store
  Proto --> HID
  Proto --> BLE
  HID --> FW
  BLE --> FW
```

---

## 🛡️ 硬件安全红线与透明非目标

- **严禁有线 USB 刷机，强制纯 BLE `FF15` 安全 OTA**：MM3A 的 `XCOD` 分区为单 Bank 原地覆写，有线刷机存在物理级硬砖风险。本项目物理封锁有线刷机路径，刷机向导强制要求拔除 USB-C 线、处于稳定蓝牙模式、校验官方基线精确大小（`857,088 B`）与 ROM Product ID（`0xC6A3A868`），并在终块 `90 8B FF` 后保持蓝牙连接 ≥ 5 秒。
- **Unicorn 7+1 离线指令级仿真门禁**：全部固件补丁（27 洞 / 67 锚点，`62/96/101` 三档补丁）在构建与 CI 中均须通过 RV32IMC Unicorn Check 1..7 + `Case U-09`（切模式软静音与保活全路径验证）及 Python ↔ Rust 跨语言 `.fot` 互验。
- **AI 物理只读防火墙**：`mm3a-ai` 仅消费只读声学上下文并输出结构化调音建议，架构上无权接触 `mm3a-transport` 或向音箱下发任何写命令。
- **四层存储与 L4 密钥隔离**：API Key 与社区登录凭证统一交由操作系统 Keychain / Credential Manager / Secret Service 隔离保管（L4），永不明文落盘或写入日志。
- **零专有固件分发与诚实硬件边界**：仓库绝不包含任何官方专有二进制（`*.fot` / `*.bin` / `*.elf`）；所有固件构建均由用户本地提供官方基线镜像完成。经二进制逆向证实，MM3A 硬件不支持 LHDC / LC3 / aptX / UAC 2.0，本软件绝不提供虚假开关；与水月雨（MOONDROP）无官方隶属关系。

---

## ☕ 赞赏与支持

<div align="center">

如果 **MM3A Studio** 改善了你的桌面听音体验、帮你的 MM3A 摆脱了切源与音量困扰，欢迎点击右上角 **⭐ Star** 支持项目，或者扫码请作者喝杯咖啡。

所有代码、离线补丁工具链、Unicorn 仿真测试与工程文档**永久开源透明、零付费墙、零遥测追踪**。

<br />

<img src="docs/assets/sponsor/wechat-reward.jpg" alt="微信赞赏码" width="220" />

<p><sub>微信扫码赞赏 · 感谢每一位开源同行者与声学发烧友的支持</sub></p>

</div>

---

## 📚 文档导航索引

| 文档                                                                           | 内容职责                                                                           |
| :----------------------------------------------------------------------------- | :--------------------------------------------------------------------------------- |
| [docs/FEATURE_TREE.md](./docs/FEATURE_TREE.md)                                 | 全 5 平台功能树、双轨能力矩阵与显式非目标                                          |
| [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)                                 | Monorepo 分层、三窗口架构、传输仲裁与可靠性设计                                    |
| [docs/HARDWARE_PROTOCOL_SPEC.md](./docs/HARDWARE_PROTOCOL_SPEC.md)             | 硬件 BOM、`.fot` 容器、HID `0x4B`、UAC1 FU2、BLE GAIA 与勘误 E-01..E-19 唯一真相源 |
| [docs/MOONDROP_COMMUNITY_API.md](./docs/MOONDROP_COMMUNITY_API.md)             | 水月雨官方社区 API 契约与多区域端点说明                                            |
| [docs/ROADMAP.md](./docs/ROADMAP.md)                                           | 分阶段里程碑与真机验证关口                                                         |
| [docs/REAL_DEVICE_VERIFICATION_SOP.md](./docs/REAL_DEVICE_VERIFICATION_SOP.md) | 实体 MM3A 音箱物理验证 SOP 与双向回滚签收流程                                      |
| [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md)                           | 全端 7 组签名状态、SLSA 构建证明验签命令与维护者指南                               |
| [CONTRIBUTING.md](./CONTRIBUTING.md)                                           | 贡献指南、开发流程与提交流程门禁                                                   |
| [SECURITY.md](./SECURITY.md)                                                   | 硬件安全边界、OTA 防护与安全漏洞私密报告指引                                       |
| [CHANGELOG.md](./CHANGELOG.md)                                                 | 版本发布历史与完整变更记录                                                         |

<div align="center">
  <sub>Licensed under the <strong>MIT License</strong> · Crafted for MOONDROP MM3A enthusiasts worldwide</sub>
</div>

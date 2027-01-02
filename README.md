<div align="center">

<img src="apps/studio/public/favicon.svg" alt="MM3A Studio Logo" width="76" height="76" />

<h1>MM3A Studio</h1>

<p>
  <strong>水月雨 MOONDROP MM3A 桌面监听音箱的全平台控台——免刷机开箱即用，按需解锁 18 段专业调音与静音无爆音切源</strong>
</p>

<p>
  macOS · Windows · Linux · iPhone · Android · 命令行 ｜ 100% 开源免费 · 零广告零遥测
</p>

<p>
  <strong>简体中文</strong> ·
  <a href="./README.en.md">English</a> ·
  <a href="https://awsl1414.github.io/mm3a-studio/">在线官网</a> ·
  <a href="#-相比水月雨官方升级了什么">相比官方强在哪</a> ·
  <a href="#-快速下载与上手">立即下载</a> ·
  <a href="https://awsl1414.github.io/mm3a-studio/compare.html">完整功能对照</a> ·
  <a href="#-赞赏与支持">赞赏支持</a>
</p>

<p>
  <a href="https://github.com/awsl1414/mm3a-studio/releases"><img src="https://img.shields.io/github/v/release/awsl1414/mm3a-studio?style=flat-square&label=Release&color=0ea5e9" alt="GitHub Release" /></a>
  <a href="https://github.com/awsl1414/mm3a-studio/actions/workflows/ci.yml"><img src="https://github.com/awsl1414/mm3a-studio/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
  <img src="https://img.shields.io/badge/Platforms-macOS%20%7C%20Win%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-1e293b?style=flat-square" alt="Platforms" />
  <a href="https://github.com/awsl1414/homebrew-tap"><img src="https://img.shields.io/badge/Homebrew-awsl1414%2Ftap-f59e0b?style=flat-square&logo=homebrew&logoColor=white" alt="Homebrew Tap" /></a>
  <img src="https://img.shields.io/badge/License-MIT-10b981?style=flat-square" alt="MIT License" />
</p>

<p>
  <sub><strong>非官方声明：</strong>本项目为独立开源社区项目，与水月雨（MOONDROP）官方无隶属或背书关系；所有产品名与商标归各自权利人所有。</sub>
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/showcase/hero-desktop-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/showcase/hero-desktop-light.webp" />
  <img src="docs/assets/showcase/hero-desktop-dark.webp" alt="MM3A Studio 桌面主控台（自适应明暗主题）" width="100%" />
</picture>

</div>

---

## ✨ 相比水月雨官方，升级了什么？

> **零强制刷机**：装上就能直接控制原厂音箱；如果想解锁 18 段硬件调音、消除切源爆音和声道平衡，再通过纯蓝牙一键安全升级自定义固件，随时可无损恢复原厂。

| 对比维度   | 官方 App                                          | 免刷机直连         | 升级自定义固件         |
| :--------- | :------------------------------------------------ | :----------------- | :--------------------- |
| 多端使用   | 手机 App 与[网页版](https://hub.moondroplab.tech) | 电脑、手机、命令行 | 全平台加实时状态       |
| 专业调音   | 官方 8 段 PEQ                                     | 8 段曲线与自动拟合 | 18 段与实时直通对比    |
| 切源防爆音 | 易断联、偶发爆音                                  | 双通道连接防掉线   | 全通路防爆音与快切稳连 |
| 硬件精控   | 蓝牙音量、无平衡                                  | 声道互换、关提示音 | 精细音量、同步、平衡   |
| 社区与顾问 | 试听易覆盖原设置                                  | 无损试听、词典、AI | 18 段无损、词典与 AI   |
| 安全与隐私 | 闭源黑盒                                          | 开源免费、零遥测   | 一键取包、清洗与回滚   |

可选固件提供两档：**v2-lite** 主打切源与跨采样率（`48k ↔ 96k`）软静音防爆音、快速切源不断联（USB 与蓝牙无缝衔接无断连闪跳）、降低 2.4 GHz 蓝牙广播干扰、5 路输入直切、**0–100（0.5 dB 步进）精细主音量**与**桌面端（macOS / Windows / Linux）软件 ↔ 系统 USB 音频双向音量与静音同步**，以及声道互换开机保持；**v2-full** 解锁完整 18 段硬件调音与纯内存实时直通（Bypass）原声 A/B 对比、0.05 dB 左右声道平衡、单声道监听、指示灯熄灭/调光，以及蓝牙一拖二与游戏低延迟并行时的自动稳定缓冲保护。全 5 端（macOS / Windows / Linux / Android / iOS）均内置「声学与功能词典」（通用音响名词与软件专属功能双分类速查），并支持一键自动获取并校验官方 `1.2.5` 基线；回滚官方 `1.2.5` 前会自动清洗自定义 PEQ 并切回监听平直（并等比映射兼容音量，避免回滚后突变满音）。首次从原厂 `1.2.5` 升级完成后若停留在蓝灯常亮待机或关机状态（短按无效），长按音箱旋钮 2–3 秒即可正常开机进入新固件。

👉 **[查看全部 8 大维度完整功能与固件对照表（含工程师调试版）→](https://awsl1414.github.io/mm3a-studio/compare.html)**

---

## 🚀 快速下载与上手

### 方式一：Homebrew 一键安装（macOS / Linux）

```bash
# 添加社区 Tap 并授信（Homebrew 5.x 首次安装需执行一次 trust）
brew tap awsl1414/tap
brew trust awsl1414/tap
brew install --cask mm3a-studio

# 安装独立命令行工具（macOS / Linux）
brew install mm3a-cli

# 后续一键升级
brew upgrade --cask mm3a-studio && brew upgrade mm3a-cli
```

> **包管理器托管更新**：通过 Homebrew 安装的版本由 Homebrew 统一更新（应用内仍会提醒新版本并给出对应升级命令，不原地覆写托管文件）；Arch Linux / AUR、DEB 与 RPM 同理。

### 方式二：下载全 6 端正式版安装包（`v1.0.0`）

> **双通道更新与同等签名**：日常使用默认接收**正式版（`vX.Y.Z`）**；如需提前体验新功能，可在桌面端「设置 → 应用更新」开启「接收预览版更新」（预览版为 `vX.Y.Z-rc.N`，Arch Linux 可使用 `mm3a-studio-pre-bin` 独立追踪，正式版用户继续使用 `mm3a-studio-bin`）。预览版与正式版享有同等完整的应用自升级签名、Android 发布签名、SHA-256 校验与 Sigstore 构建溯源证明。

前往 [**GitHub Releases（v1.0.0）**](https://github.com/awsl1414/mm3a-studio/releases) 或 [**官方产品页**](https://awsl1414.github.io/mm3a-studio/) 下载对应平台的正式版安装包：

| 平台              | 正式版安装包（v1.0.0）                         | 特点与首次打开提示                                                                                                                                                                                                               |
| :---------------- | :--------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **macOS**         | `MM3A-Studio-v1.0.0-aarch64.dmg`               | 支持 USB-C 与蓝牙双连接；直接安装 DMG 支持应用内验签一键自升级（Homebrew 版请用 `brew upgrade --cask mm3a-studio` 更新）；首次打开若系统提示无法验证开发者，在终端运行 `xattr -cr "/Applications/MM3A Studio.app"` 即可          |
| **Windows**       | `MM3A-Studio-v1.0.0-x64-setup.exe` / `.msi`    | 支持 USB-C 与蓝牙双连接；`.exe` 支持应用内验签一键自升级，内置开机自启与托盘快捷浮窗（`.msi` 适合企业或管理工具更新）                                                                                                            |
| **Linux**         | `.AppImage` / `.deb` / `.pkg.tar.zst` / `.rpm` | 支持 **x86_64** 与 **ARM64**；`AppImage` 支持应用内验签一键自升级，安装包自动配置免管理员 USB 权限；`DEB` / `Pacman` / `AUR` / `RPM` 由包管理器统一更新（如 `yay -Syu mm3a-studio-bin` 或 `mm3a-studio-pre-bin`、`apt` / `dnf`） |
| **Android**       | `MM3A-Studio-v1.0.0-arm64-v8a.apk`             | 纯蓝牙无线直连控制、社区调音、只读 AI 与无线固件升级（暂不含 USB 有线控制），正式签名安装包，原生适配返回手势栈、状态栏亮暗对比度与大热区触控                                                                                    |
| **iOS**           | `MM3A-Studio-v1.0.0-ios*.ipa`                  | 纯蓝牙无线直连（无需数据线），支持使用个人免费 Apple ID 侧载安装，适配原生液态玻璃底栏                                                                                                                                           |
| **命令行（CLI）** | `mm3a-cli-v1.0.0-<target>.tar.gz` / `.zip`     | 支持脚本自动化与标准 JSON 输出，轻松接入 Raycast、Alfred 与 Stream Deck                                                                                                                                                          |

### 各平台支持与验证状态

| 平台                       | 验证状态                   | 说明                                                                                                                                      |
| :------------------------- | :------------------------- | :---------------------------------------------------------------------------------------------------------------------------------------- |
| **macOS (Apple Silicon)**  | 已实机验证                 | 实体 MM3A 已验证 USB、蓝牙与自定义固件升级                                                                                                |
| **Android (ARM64)**        | 已实机验证                 | 实体 MM3A 已验证蓝牙控制与无线固件升级（暂不含 USB 有线控制）                                                                             |
| **iOS (侧载)**             | 模拟器与 CI 验证           | 个人签名侧载可用，欢迎前往 [GitHub Issues](https://github.com/awsl1414/mm3a-studio/issues) 反馈真机蓝牙体验                               |
| **Windows (x64)**          | CI 打包构建 / 欢迎实机反馈 | 自动构建与基础测试通过，欢迎前往 [GitHub Issues](https://github.com/awsl1414/mm3a-studio/issues) 反馈                                     |
| **Linux (x86_64 / ARM64)** | CI 打包构建 / 欢迎实机反馈 | 自动构建 AppImage / deb / Arch Pacman / rpm 与基础测试通过，欢迎前往 [GitHub Issues](https://github.com/awsl1414/mm3a-studio/issues) 反馈 |
| **命令行 (CLI)**           | macOS 已实机验证           | Windows 与 Linux 已通过 CI 打包构建                                                                                                       |

### 两种使用方式（10 秒选好不纠结）

- **零门槛直接用（推荐新手）**：装好软件，连上 USB-C 线或蓝牙打开即用——不改动音箱固件，即可直接控制音箱、使用 8 段调音与自动拟合、内置「声学与功能词典」（双分类速查 PEQ、Q 值、防削波、直通与临时/持久等概念）、安全试听水月雨社区（[hub.moondroplab.tech](https://hub.moondroplab.tech)）方案并向 AI 声学顾问咨询。原厂 `1.2.5` 在蓝牙下支持系统音量键调节，在 USB 模式下锁死为音箱旋钮调音（无音量档位回读）；蓝牙下开启的左右声道互换仅本次开机有效。
- **无线解锁完全体（进阶推荐）**：在桌面端、Android 或 iOS 应用内打开「固件升级向导」，按指引拔掉 USB-C 线、通过纯蓝牙无线升级：
  - **一键自动获取并校验合成（全 5 端支持）**：无需四处寻找官方 `.fot` 文件——应用内一键匿名从水月雨官方源下载 `1.2.5` 基线，自动完成完整性与 SHA-256 校验并缓存本地，自动合成目标固件或直接回滚原厂（仓库与安装包不内置任何官方专有二进制，同时保留本地离线导入兜底）。
  - **`v2-lite`（纯净防爆音）**：全通路跨采样率软静音过渡（切源、USB / 蓝牙 / 光纤 / 同轴实时切 `48k ↔ 96k`）、快速切源不断联（USB 与蓝牙无缝衔接，避免短暂断连闪跳）、放宽常驻蓝牙广播间隔降低 2.4 GHz 干扰、**0–100（0.5 dB 步进）精细主音量**、电脑 USB 键盘原生系统音量键与 **macOS / Windows / Linux 双向音量和静音同步**、5 路输入一键直切、左右声道互换开机保持，以及纯内存无损 PEQ 实时直通（Bypass）对比与防爆音护栏。
  - **`v2-full`（旗舰全能）**：包含 `v2-lite` 全部能力（含全通路跨采样率软静音、0–100 精细音量、双向系统音量同步与快切无缝衔接），并解锁 18 段硬件调音（试听与实时直通 A/B 对比均走内存，不损耗音箱存储芯片寿命）、0.05 dB 超精细左右声道平衡、单声道监听（切换同样全程软静音保护）、指示灯调暗/熄灯、可自定义无信号自动休眠与蓝牙游戏低延迟（与一拖二并行时自动追加保护缓冲，缓解多设备卡顿）。
  - **官方新版自动感知、安全回滚与蓝灯恢复**：若水月雨发布官方新版固件，客户端会自动识别且不会向不兼容新版误打补丁；音箱运行较新原厂固件时自动进入安全兼容模式，项目端每日自动巡检官方目录并提醒适配升级。随时可在应用内通过纯蓝牙一键无损恢复原厂 `1.2.5`，回滚前会自动清洗自定义 PEQ、切回监听平直状态并等比转换音量档位确保安全。首次从原厂 `1.2.5` 升级完成后，若音箱停留在蓝灯常亮待机或关机状态（短按无效），无需拔插电源，长按音箱旋钮 2–3 秒即可正常开机进入新固件。

> [!WARNING]
> **刷写风险与免责提示**：自定义 `v2` 固件（`v2-lite` / `v2-full` / `v2-debug`）为社区开源非官方修改版，与水月雨（MOONDROP）官方无隶属关系；本工具完全支持**免刷机**直接使用原厂 `1.2.5`。任何固件刷写均存在固有硬件风险：途中突然断电、蓝牙中断、关闭或切后台应用以及硬件个体差异，均可能导致设备无法正常启动，并可能影响官方厂商保修，**请自行评估并承担刷写风险**。刷写时请务必保持稳定交流供电、先拔除 USB-C 数据线、音箱靠近手机或电脑且维持蓝牙连接，完成前勿关闭应用或休眠设备。设备可正常开机且蓝牙可达时，随时可刷回官方原厂 `1.2.5`。

---

## 📸 真实界面一览

### 18 段硬件调音台、自动拟合与水月雨社区

<p align="center">
  <img src="docs/assets/showcase/peq-18band-workbench.webp" alt="18 段硬件调音台、自动拟合与水月雨社区" width="100%" />
</p>

### iPhone 与 Android 随手掌控

<p align="center">
  <img src="docs/assets/showcase/mobile-ios-showcase.webp" alt="iPhone 与 Android 移动端界面展示" width="100%" />
</p>

### 桌面状态栏快捷浮窗与伴听伙伴

<p align="center">
  <img src="docs/assets/showcase/desktop-ecosystem-showcase.webp" alt="桌面状态栏快捷浮窗、伴听伙伴与 Android 界面展示" width="100%" />
</p>

---

## 🛡️ 为什么用起来更省心？

- **轻巧流畅，后台无感**：桌面端常驻后台几乎零耗电，打开软件即可快速连上音箱，实时拖动 18 段调音曲线跟手顺滑；支持 macOS 原生液态玻璃与一键纯净监听模式，手机端同样轻盈省电。
- **安全无线升级与官方新版兼容**：全 5 端均支持一键匿名获取官方 `1.2.5` 基线、自动 SHA-256 核验并本地合成（不内置官方专有二进制，保留本地离线导入兜底）；无线升级前自动拦截 AUX 或插着 USB 线刷机的风险；内置防削波预增益、高音分频安全护栏与全档位共享的 PEQ 防爆音护栏；每版固件均经离线模拟验证并支持随时恢复原厂，回滚前自动清洗自定义 PEQ 并切回监听平直。遇到水月雨官方新版固件时自动切入安全兼容模式，配合项目端每日巡检提醒适配升级。
- **AI 只读顾问，只出主意不改音箱**：内置只读声学顾问支持 OpenAI、Anthropic、Gemini 与本地模型，帮你读懂频响曲线、排查人声发闷或低频轰头并给出调音建议；从架构上与硬件写入物理隔离，只提供参考建议，不会改动你的音箱。
- **100% 开源免费、零广告零遥测**：登录凭据与 API Key 仅加密保存在你本机的系统钥匙串中，不上传第三方；社区调音试听退出即 100% 还原原配置；诚实呈现硬件真实能力，不提供虚假开关。（本项目为独立开源社区作品，与水月雨官方无隶属关系。）

---

## ☕ 赞赏与支持

<div align="center">

如果 **MM3A Studio** 改善了你的桌面听音体验、帮你摆脱了切源爆音与音量调节的困扰，欢迎点击右上角 **⭐ Star** 支持项目，或者扫码请作者喝杯咖啡。

所有代码、免费软件安装包、无线固件工具与文档**永久开源免费、无付费墙、零广告零遥测**。

<br />

<img src="docs/assets/sponsor/wechat-reward.jpg" alt="微信赞赏码" width="220" />

<p><sub>微信扫码赞赏 · 感谢每一位开源同行者与声学发烧友的支持</sub></p>

</div>

---

## 🛠️ 面向开发者：技术架构、校验与文档导航

> 以下内容面向开源贡献者、安全审计与固件研究者；日常使用音箱无需了解这些底层细节。

<details>
<summary><strong>展开系统架构图与技术栈（Rust · Tauri 2 · Svelte 5 · 自定义固件工具链）</strong></summary>

<br />

核心引擎基于 **Rust Edition 2024**（工作区启用 `unsafe_code = "deny"` 与零 `unwrap()`/`panic!`，仅原生 FFI 隔离 crate `mm3a-macos-glass`、`mm3a-ios-tabbar`、`mm3a-os-audio` 允许最小范围 `unsafe` 并附 `// SAFETY:` 不变量说明），前端采用 **Tauri 2 + Svelte 5**（其中 WebGL2 液态玻璃光学着色器与移动端底栏物理基于 MIT 协议移植适配自 [`bilalgursen/liquid-glass`](https://github.com/bilalgursen/liquid-glass)，保留原始授权于 `apps/studio/src/lib/liquid-glass/LICENSE-UPSTREAM-MIT.txt`），自定义固件工具链针对 **BT8961B（RV32IMC）+ 双 ACM8625S** 实现离线补丁构建与 Unicorn 指令级防变砖仿真门禁；仓库绝不包含任何官方专有二进制镜像（`*.fot` / `*.bin` / `*.elf`）。

```mermaid
flowchart LR
  subgraph UI["全端界面层 (Tauri 2 + Svelte 5)"]
    Main["桌面主控台 (main)"]
    Tray["托盘快捷浮窗 (popover)"]
    Mascot["透明伴听桌宠 (mascot)"]
    Mobile["iOS / Android 移动工作台"]
    CLI["mm3a-cli (--json)"]
  end

  subgraph Core["Rust Edition 2024 核心引擎 (unsafe deny / 零 panic)"]
    Daemon["mm3a-daemon (单拥有者连接仲裁)"]
    Engine["mm3a-core (双轨 DeviceCapabilities 状态机)"]
    Proto["mm3a-protocol & mm3a-fot (纯协议与补丁校验)"]
    Hub["mm3a-community (Hub 试听安全沙盒)"]
    AI["mm3a-ai (物理只读声学防火墙)"]
    Store["mm3a-storage (SQLite WAL + 系统钥匙串)"]
  end

  subgraph Hardware["MOONDROP MM3A 硬件层 (BT8961B + 双 ACM8625S)"]
    HID["USB-C HID / UAC1"]
    BLE["BLE GATT (GAIA / 安全无线 OTA)"]
    FW["原厂固件或自定义固件 v2"]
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

</details>

<details>
<summary><strong>展开安装包密码学验签命令（Sigstore / SLSA · v1.0.0）</strong></summary>

<br />

全部 GitHub Releases 发行包（含正式版 `vX.Y.Z` 与预览版 `vX.Y.Z-rc.N`）、`latest.json` 与 `SHA256SUMS.txt` 均享有同等完整的 **GitHub Sigstore / SLSA 构建溯源证明**、SHA-256 校验与 Android 发布签名，可使用官方 `gh` 一键验真：

```bash
gh attestation verify MM3A-Studio-v1.0.0-aarch64.dmg -R awsl1414/mm3a-studio
gh attestation verify SHA256SUMS.txt -R awsl1414/mm3a-studio
```

桌面端直接安装包（macOS `DMG` / Windows `.exe` / Linux `AppImage`）内置基于 `tauri-plugin-updater` 的 **Ed25519 Minisign 验签一键自升级**（正式版与预览版双轨同等签名），并在无线固件升级期间自动拦截更新安装与重启。通过包管理器（Homebrew / Pacman / AUR / DEB / RPM）安装的版本由对应包管理器统一更新，应用内仅提醒新版本并给出对应升级命令，不原地覆写托管文件。完整签名与验签速查见 [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md)。

</details>

<details>
<summary><strong>展开本地开发构建与验证命令</strong></summary>

<br />

```bash
# 安装 Node 工具链（pnpm + rulesync + openspec + biome）
pnpm install

# 安装 Python Unicorn 离线仿真依赖（独立 .venv）
uv sync --group sim

# 同步多 Agent 规则、技能与钩子（严禁手改生成目录）
make sync

# 日常高频全栈快速单测（Rust + Vitest + 脚本 + 固件）
make test-fast

# 一站式预算受控三阶段 DAG 验证门禁（含 Unicorn 仿真用 make verify-unicorn）
make verify

# 发版前去重全量总检（含 Unicorn + 官网 + Studio/Site E2E + 版本一致性 + iOS 双目标）
make pre-release-check

# 按域快速验证
node scripts/verify.mjs --only agents     # rulesync 零漂移与健康度
node scripts/verify.mjs --only spec       # OpenSpec 严格校验
node scripts/verify.mjs --only api        # OpenAPI / JSON Schema 与 DTO 零漂移
node scripts/verify.mjs --only rust       # Cargo workspace (fmt/clippy/no-default/并行 test)
node scripts/verify.mjs --only web        # Biome + svelte-check + Vitest + dist 纯净度
node scripts/verify.mjs --only firmware   # 固件工具 + Profile + Unicorn + 跨语言互验
node scripts/verify.mjs --only site       # 官网并发校验（等价 make site-verify）
```

</details>

### 开发者文档导航

| 文档                                                                           | 内容职责                                                          |
| :----------------------------------------------------------------------------- | :---------------------------------------------------------------- |
| [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)                                 | Monorepo 分层、三窗口架构、传输仲裁与可靠性设计                   |
| [docs/HARDWARE_PROTOCOL_SPEC.md](./docs/HARDWARE_PROTOCOL_SPEC.md)             | 硬件 BOM、`.fot` 容器、HID / UAC1 / BLE GAIA 协议与勘误唯一真相源 |
| [docs/FEATURE_TREE.md](./docs/FEATURE_TREE.md)                                 | 全 5 平台功能树、双轨能力矩阵与显式非目标                         |
| [docs/ROADMAP.md](./docs/ROADMAP.md)                                           | 分阶段里程碑与真机验证关口                                        |
| [docs/MOONDROP_COMMUNITY_API.md](./docs/MOONDROP_COMMUNITY_API.md)             | 水月雨官方社区 API 契约与多区域端点说明                           |
| [docs/REAL_DEVICE_VERIFICATION_SOP.md](./docs/REAL_DEVICE_VERIFICATION_SOP.md) | 实体 MM3A 音箱物理验证 SOP 与双向回滚签收流程                     |
| [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md)                           | 全端签名状态、SLSA 构建证明验签命令与维护者指南                   |
| [CONTRIBUTING.md](./CONTRIBUTING.md)                                           | 贡献指南、开发流程与提交验证门禁                                  |
| [SECURITY.md](./SECURITY.md)                                                   | 硬件安全边界、OTA 防护与安全漏洞私密报告指引                      |
| [GitHub Releases](https://github.com/awsl1414/mm3a-studio/releases)            | 全 6 端正式版安装包下载与构建证明校验                             |
| [GitHub Issues](https://github.com/awsl1414/mm3a-studio/issues)                | 问题反馈、真机兼容性报告与功能建议                                |
| [CHANGELOG.md](./CHANGELOG.md)                                                 | 版本发布历史与完整变更记录                                        |

<div align="center">
  <sub>Licensed under the <strong>MIT License</strong> · 液态玻璃光学引擎与底栏动效致谢 <a href="https://github.com/bilalgursen/liquid-glass">bilalgursen/liquid-glass</a>（MIT） · 独立开源社区项目，与水月雨（MOONDROP）官方无隶属或背书关系，所有产品名与商标归各自权利人所有。</sub>
</div>

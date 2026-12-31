# mm3a-studio（MM3A Studio）

面向水月雨 **MOONDROP MM3A（`MD-SP-007`）** 桌面有源音箱的全平台统一控制工作台、水月雨官方社区（`hub.moondroplab.tech`）集成客户端，以及统一自定义固件 `v2` 工程与离线仿真验证平台。

> **核心定位**：单一应用自动探测原厂 `1.2.5` 与自定义固件 `v2-lite` / `v2-full` 真实能力，开箱即用、零强制刷机；在保护 BT8961B 内置 16 Mbit SPI NOR Flash 寿命的前提下，通过内置安全 BLE `FF15` OTA 向导平滑解锁原生 macOS/Windows/Linux 硬件音量、全 5 路输入直切、动态自动休眠与声学扩展。

## 核心能力速览

- **全 5 平台覆盖**：macOS / Windows / Linux（桌面**三窗口**：主控台 Main Studio `main` + 托盘快捷浮窗 Tray Quick Popover `popover` + 独立透明桌宠 `mascot`）、Android（BLE GATT + USB OTG HID）、iOS（BLE GATT，无需 MFi）。
- **双轨自适应架构**：自动识别原厂 `1.2.5` 与自定义固件 `v2-lite` / `v2-full`；原厂模式下禁绝高频 `HID 0x23` 音量拖动以防磨损 Flash，并充分调用原厂隐藏的 BLE GAIA 能力（L/R 互换 `F30`、EQ/PEQ `F5`、永久静音提示音 `F14`、Sony LDAC `F16`、远程关机 `F24`）。
- **5 大核心能力**：
  1. 分频安全的全 5 路输入 L/R 声道互换；
  2. 5 路输入源直接切换（BT / USB / AUX / 光纤 / 同轴）及可选开机默认源；
  3. 直接硬件音量控制（13 B 原地恢复 UAC1 Feature Unit `ID=2` 解锁系统原生音量键 + 易失主音量 + 修复 `0x23` Flash 磨损）；
  4. 运行时动态自动休眠开关与自定义超时（`HID 0x39` / `0x2A` + GAIA `F31`）；
  5. 快捷模式、EQ 预设与自定义 PEQ 切换（原厂 / `v2-lite` 支持 8 段，`v2-full` / `v2-debug` 原生解锁对称 18 段）。
- **已确认扩展能力**：实时立体声硬件 VU 表与真实采样率徽章、0.05 dB 演播室 L/R 平衡与一键单声道、房间麦克风校准扫频 + AutoEQ + Equalizer APO/REW 导入导出、24-bit WS2812B LED 引擎、永久提示音静音、60/80 ms 蓝牙低延迟游戏模式、Sony LDAC 96 kHz 开关、蓝牙一拖二（Labs 实验门控）、水月雨 Hub 社区调音与账号云同步、一键安全 BLE `FF15` OTA 刷机与回滚向导、免拆机固件调试台、全局快捷键 / 场景自动触发 / 休眠唤醒恢复与独立 `mm3a-cli --json`。

完整功能边界与显式非目标见 [docs/FEATURE_TREE.md](./docs/FEATURE_TREE.md)。

## 技术栈

| 层级                        | 技术选型                                                                                                                                     |
| --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| 核心层（Rust Edition 2024） | `mm3a-protocol`（零 I/O）、`mm3a-fot`、`mm3a-transport`、`mm3a-community`、`mm3a-ai`、`mm3a-storage`、`mm3a-core`、`mm3a-daemon`、`mm3a-cli` |
| 全平台壳层                  | Tauri 2（桌面三窗口 + 托盘 + Android / iOS），内部 IPC 以 **Rust 强类型 DTO** 为唯一真相源                                                   |
| 前端界面                    | Svelte 5（Runes）+ TypeScript + Vite 8 + Tailwind CSS v4 + `bits-ui` / `shadcn-svelte` + Biome 2.6                                           |
| 固件与仿真                  | Bluetrum `BT8961B` RV32IMC 补丁工程 + Python / Unicorn 离线仿真门禁                                                                          |
| API 契约                    | 外部/跨进程 API（社区 API、守护进程 RPC、`mm3a-cli --json`）采用 **API-First**（`api/`）                                                     |
| 治理工具                    | `rulesync` 57.x + `OpenSpec 2.x` + `scripts/verify.mjs` 并行门禁                                                                             |

## 快速开始

> 当前仓库已落地 `api/` 三套契约、Rust 核心底座（含 `mm3a-daemon` 单拥有者守护进程）、`firmware/` 声明式补丁与仿真工具链、`mm3a-cli` 契约化 CLI、全 5 平台 `packaging/` 集成配置以及多平台 CI 矩阵；桌面端 `apps/studio` 加固与实体音箱验证关口见 [docs/ROADMAP.md](./docs/ROADMAP.md) 与 [docs/REAL_DEVICE_VERIFICATION_SOP.md](./docs/REAL_DEVICE_VERIFICATION_SOP.md)。

```bash
# 安装 Node 工具链依赖（rulesync、openspec、biome）
pnpm install

# 同步多 Agent 规则、技能、命令与钩子（严禁手改生成目录）
make sync

# 查看所有可用命令
make help

# 运行一站式并行验证门禁（Agent + OpenSpec + API + Rust + Web + Firmware + 跨语言互验）
make verify

# 清理过期 Rust 编译单元与孤立 worktree target（基于 .kache.toml）
make clean-artifacts
```

### 按域快速验证

```bash
node scripts/verify.mjs --only agents     # 仅校验 rulesync 漂移与健康度
node scripts/verify.mjs --only spec       # 仅校验 OpenSpec 全部严格检查
node scripts/verify.mjs --only api        # 仅校验 api/**/*.json OpenAPI/Schema 不变量
node scripts/verify.mjs --only rust       # 仅校验 Cargo workspace (fmt/clippy/no-default-features/test)
node scripts/verify.mjs --only web        # 仅校验 Biome + svelte-check + Vitest(条件) + build
node scripts/verify.mjs --only firmware   # 仅校验固件工具、Profile、单测、Unicorn(条件) 与跨语言互验
python3 scripts/verify_fot_interop.py     # 独立运行 Python ↔ Rust .fot 与 v2_cfg_t 互验
```

## 文档地图（单一职责）

- [docs/FEATURE_TREE.md](./docs/FEATURE_TREE.md) — 全 5 平台功能树、双轨能力对比与显式非目标
- [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) — Monorepo 架构、双轨能力模型、三窗口桌面端、5 端传输与可靠性设计
- [docs/ROADMAP.md](./docs/ROADMAP.md) — 分阶段演进里程碑与真机验证关口
- [docs/HARDWARE_PROTOCOL_SPEC.md](./docs/HARDWARE_PROTOCOL_SPEC.md) — 硬件 BOM、`.fot` 容器、HID `0x4B`、UAC1 FU2、BLE GAIA、固件 `v2` 布局与 19 项勘误（E-01..E-19）唯一真相源
- [docs/MOONDROP_COMMUNITY_API.md](./docs/MOONDROP_COMMUNITY_API.md) — 水月雨官方社区 API 契约与多区域端点清单
- [docs/VISUAL_DESIGN_AND_EASTER_EGGS.md](./docs/VISUAL_DESIGN_AND_EASTER_EGGS.md) — 正交外观极性 × 双变体内置主题、自定义主题工坊、三位旗舰伙伴（米娅/小晴/露娜）与 UI 彩蛋规范
- [docs/research/README.md](./docs/research/README.md) — 面向 Agent 与开发者的完整逆向知识库索引（总蓝图、ADR、11 份深度报告与 4 篇中文导读）
- `firmware/baselines/manifest.json` + [firmware/baselines/UPSTREAM_UPDATE_SOP.md](./firmware/baselines/UPSTREAM_UPDATE_SOP.md) — 官方固件更新探测、25 个代码洞 / 48 处锚点 / NVRAM / 禁令台账与补丁持续迁移规程
- [docs/REAL_DEVICE_VERIFICATION_SOP.md](./docs/REAL_DEVICE_VERIFICATION_SOP.md) — 实体 MM3A 音箱 Phase 0 / Phase 1 / Phase 2 真机物理验证 SOP、双向回滚流程与签收记录表
- [packaging/README.md](./packaging/README.md) — 全 5 平台（Linux `udev`/Wayland、macOS 非沙盒签名、Windows、Android OTG/BLE、iOS 纯 BLE 零 MFi）系统集成与打包配置入口
  - **Linux USB 权限免手动配置**：`.deb` / `.rpm` / Arch `PKGBUILD` 安装包会自动内置并重载 `70-mm3a-studio.rules`（`35d8:012e`，`0660` + `uaccess`）；未走安装包时可通过应用内一键授权或执行 `make install-udev`（`packaging/linux/install-udev.sh`）完成授权。
- [api/README.md](./api/README.md) — 外部与跨进程 API-First 契约目录规范（`moondrop-community` / `cli-json` / `daemon-rpc`）

## 安全与免责声明

- 本项目为社区开源工程，与水月雨（MOONDROP）无隶属关系。
- 仓库内**绝不**分发任何官方专有固件二进制（`*.fot` / `*.bin` / `*.elf`）；所有固件构建均需用户本地提供经 `857,088 B` + ROM Product ID `0xC6A3A868` 严格校验的官方镜像。
- 刷写自定义固件存在单 Bank `XCOD` 断电变砖物理边界，请严格遵循刷机向导安全 SOP（稳定蓝牙模式、拔除 USB-C 线、交流供电稳定、收到 `90 8B FF` 后保持 BLE 连接 ≥ 5 秒）。

---
root: true
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "mm3a-studio 项目总览、技术栈、工程原则与治理规范"
globs: ["**/*"]
---

# mm3a-studio 项目总览

**mm3a-studio（MM3A Studio）** 是面向水月雨 **MOONDROP MM3A (`MD-SP-007`)** 桌面有源音箱的全平台统一工作台、水月雨官方社区（`hub.moondroplab.tech`）集成客户端，以及统一自定义固件 v2 工程与离线仿真验证平台。

## 1. 目标平台与产品形态（5 端）

- **桌面端（macOS / Windows / Linux）**：Tauri 2 **双窗口形态** — 主控台窗口（Main Studio）+ 托盘快捷控制浮窗（Tray Quick Popover），支持全局快捷键、应用/场景自动触发、休眠/唤醒恢复、开机自启与静默最小化到托盘。
- **移动端**：Android（BLE GATT + USB OTG HID）与 iOS（BLE GATT，零 MFi 需求）。
- **独立命令行**：`mm3a-cli`（稳定 JSON 输出契约，供脚本、Raycast、Alfred、Stream Deck 与 Linux Wayland 快捷键调用）。
- **双轨自适应策略**：单一应用自动探测原厂 `1.2.5` 与自定义固件 `v2-lite` / `v2-full` 能力位图，按真实能力渲染控件；内置安全 BLE `FF15` OTA 刷机与回滚向导。

## 2. 技术栈

- **Rust Edition 2024 Workspace**：`mm3a-protocol`、`mm3a-fot`、`mm3a-transport`、`mm3a-community`、`mm3a-core`、`mm3a-cli`（及后续守护进程/IPC 适配）。
- **桌面与移动外壳**：Tauri 2（`apps/studio`），内部 Command/Event IPC 采用 **Rust 强类型 DTO 单一真相源**（不采用 `tauri-specta` RC）。
- **前端界面**：Svelte 5（Runes）+ TypeScript + Vite 8 + Tailwind CSS v4 + `bits-ui` / `shadcn-svelte` + Biome 2.6。
- **固件工程**：Bluetrum `BT8961B` RV32IMC 补丁工程与 Python + Unicorn 离线仿真门禁（`firmware/`）。
- **双层治理**：`rulesync`（Agent 规则与技能单一真相源）+ `OpenSpec 2.x`（行为规格单一真相源）。

## 3. 核心文档地图（单一职责）

| 文档 | 职责 |
|---|---|
| `README.md` | 项目门面、核心能力、快速开始、常用命令与导航 |
| `docs/FEATURE_TREE.md` | 全产品功能树（5 大核心 + 已确认扩展）与显式非目标 |
| `docs/ARCHITECTURE.md` | Monorepo 架构、双轨能力模型、双窗口与 5 端传输、守护进程并发与可靠性 |
| `docs/ROADMAP.md` | 分阶段里程碑（S0–S5 / v2-lite → v2-full → P1/P2） |
| `docs/HARDWARE_PROTOCOL_SPEC.md` | 硬件 BOM、`.fot` 容器、HID `0x4B`、UAC1 FU2、BLE GAIA、`v2` Cave/NVRAM 与 E-01..E-16 勘误唯一真相源 |
| `docs/MOONDROP_COMMUNITY_API.md` | 水月雨官方社区（`mitsukiai` / `cdn-service`）API 契约与多区域配置 |
| `api/README.md` | 外部与跨进程 API-First 契约目录规范 |

## 4. 核心工程原则

1. **简体中文优先**：所有文档、规则、子代理、OpenSpec 提案/设计/规格/任务与代码注释使用清晰自然的简体中文；保留准确的英文技术标识、协议名、CLI 参数及 OpenSpec 的 `SHALL`/`MUST` 关键词。
2. **唯一真相源（Single Source of Truth）**：协议帧、能力位图、NVRAM 布局与 API 模型仅在对应权威文档与 Rust/Schema 中定义一次，禁止跨层复制硬编码副本。
3. **API-First 与内部 IPC 分治**：外部/跨进程 API（MOONDROP 社区客户端、本地守护进程 RPC、`mm3a-cli --json`）先在 `api/` 定义 Schema 契约再实现；Tauri 2 内部 Command/Event IPC 直接以 Rust 强类型 DTO 为唯一真相源。
4. **零弃用与零历史兼容垃圾**：禁用已弃用或即将弃用的 API/依赖/参数；遇到弃用警告当场替换。双轨自适应是面向真实硬件能力探测的产品特性，禁止堆叠无意义的历史兼容兜底分支。
5. **只改治理源头**：严禁手改 `AGENTS.md`、`CLAUDE.md`、`.agents/`、`.claude/`、`.codex/`、`.cursor/` 等 rulesync 生成产物；任何规则变更一律修改 `.rulesync/` 并执行 `make sync`。
6. **Git 与安全边界**：禁止执行 `git switch` / `git checkout <branch>` / `git push`（须获用户显式授权）；严禁提交任何官方专有固件二进制（`*.fot`、`*.bin`、`*.elf`）、密钥或 `.env`。

## 5. 常用验证命令

- `make sync`：执行 `rulesync generate && openspec update` 同步多 Agent 配置。
- `make check`：检查 `rulesync doctor && rulesync generate --check`。
- `make spec-validate`：运行 OpenSpec `doctor`、`validate --all --strict` 与 `validate --archived`。
- `make verify`：一站式并行验证门禁（Agent + OpenSpec + Rust + Web + Firmware）。

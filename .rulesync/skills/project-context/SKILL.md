---
name: project-context
description: "快速汇总 mm3a-studio 的单一职责文档地图、双层治理结构（rulesync + openspec）、仓库分层与核心命令"
targets: ["*"]
---

当需要快速了解本项目上下文时，按以下结构汇总：
1. **核心文档地图（单一职责）**：
   - `README.md`：项目门面、核心能力、快速开始与导航；
   - `docs/FEATURE_TREE.md`：5 端产品功能树（5 大核心 + 已确认扩展）与显式非目标；
   - `docs/ARCHITECTURE.md`：Monorepo 分层、双轨自适应能力模型、双窗口桌面端与 5 端传输、可靠性架构；
   - `docs/ROADMAP.md`：S0–S5 演进里程碑与 `v2-lite` / `v2-full` 路线；
   - `docs/HARDWARE_PROTOCOL_SPEC.md`：硬件 BOM、`.fot` 容器、HID `0x4B`、UAC1 FU2、BLE GAIA、固件 v2 布局与 E-01..E-16 勘误唯一真相源；
   - `docs/MOONDROP_COMMUNITY_API.md`：水月雨官方社区 API 契约与多区域端点；
   - `api/README.md`：API-First 外部与跨进程契约目录规范。
2. **双层治理层**：
   - Agent 配置（`rulesync`）：唯一真相源位于 `.rulesync/` 与 `rulesync.jsonc`（技能由 `rulesync.lock` 锁定），生成目录已忽略入库，通过 `make sync` 同步。
   - 规格治理（`OpenSpec 2.x`）：`openspec/specs/` 存已归档主规格，`openspec/changes/` 存进行中变更四件套。
3. **代码与固件分层**：
   - Rust Edition 2024 Workspace（`crates/mm3a-{protocol,fot,transport,community,core,cli}`）；
   - Tauri 2 全 5 平台应用（`apps/studio/`：Svelte 5 + Vite 8 + Tailwind v4 + Biome，桌面双窗口 + Android/iOS）；
   - RV32IMC 固件补丁与 Python/Unicorn 离线验证工具（`firmware/`）；
   - 外部/跨进程 API 契约（`api/`）。
4. **常用命令**：`make sync`（同步 Agent）、`make check`（漂移检测）、`make spec-validate`（OpenSpec 校验）、`make verify`（一站式并行门禁）。

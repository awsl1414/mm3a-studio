---
name: project-context
description: 快速汇总 mm3a-studio 的单一职责文档地图、三层规则治理结构（rulesync + openspec）、仓库分层与核心命令
---
当需要快速了解本项目上下文时，按以下结构汇总：
1. **核心文档与契约地图（单一职责）**：
   - `README.md`：项目门面、核心能力、快速开始与导航；
   - `docs/FEATURE_TREE.md`：5 端产品功能树（5 大核心 + 已确认扩展）与显式非目标；
   - `docs/ARCHITECTURE.md`：Monorepo 分层、双轨自适应能力模型、三窗口桌面端与 5 端传输、可靠性架构；
   - `docs/ROADMAP.md`：S0–S5 演进里程碑与真机验证关口；
   - `docs/HARDWARE_PROTOCOL_SPEC.md`：硬件 BOM、`.fot` 容器、HID `0x4B`、UAC1 FU2、BLE GAIA、`FF15` OTA、固件 `v2` 布局与 E-01..E-16 勘误唯一真相源；
   - `docs/MOONDROP_COMMUNITY_API.md` & `api/`：水月雨官方社区 OpenAPI 3.1、`cli-json` 信封与 `daemon-rpc` 契约；
   - `firmware/baselines/manifest.json`：机器可读官方固件基线、全部 `codeCaves`、NVRAM（`v2_cfg_t`/`v2_cfg_ext`）、`patchAnchors` 与禁令唯一源；
   - `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md`：三主题语义色板、原创声学助教与彩蛋规范。
2. **三层 Agent 治理与 OpenSpec 规格体系**：
   - **Agent 配置（`rulesync` 三层渐进式披露金字塔）**：唯一真相源位于 `.rulesync/` 与 `rulesync.jsonc`（技能由 `rulesync.lock` 锁定），生成产物已 gitignore，通过 `make sync` 同步：
     - **Layer 1 常驻精简根宪章**：`.rulesync/rules/overview.md` → `AGENTS.md`（由 `antigravity-cli`/`codexcli` 生成，现代 Claude Code 直接共享读取；不生成重复 `CLAUDE.md`）；
     - **Layer 2 路径按需领域规则**：`.rulesync/rules/*.md`（`root: false`）→ `.agents/rules/*.md`（`trigger: glob`）、`.claude/rules/*.md`（`paths: [...]`）与 `.cursor/rules/*.mdc`；
     - **Layer 3 按需深度技能手册**：`.rulesync/skills/*/SKILL.md` → `.agents/skills/`、`.claude/skills/` 与 `.cursor/skills/`（零基础上下文开销）；
   - **规格治理（`OpenSpec 2.x`）**：`openspec/specs/` 存已归档主规格，`openspec/changes/` 存进行中变更四件套。
3. **代码与固件分层**：
   - Rust Edition 2024 Workspace（9 Crate：`crates/mm3a-{protocol,fot,transport,community,ai,storage,core,daemon,cli}`，`unsafe_code = "forbid"`，生产代码零 `unwrap`/`expect`）；
   - Tauri 2 全 5 平台应用（`apps/studio/`：Async-First 非阻塞后端 + Svelte 5 Runes 严格分层前端 + GPU 优先渲染 + 强类型 i18n + Vitest + Biome，桌面三窗口 + Android/iOS）；
   - 声明式 RV32IMC 固件补丁与 `uv` 管理的 Python + Unicorn 6/6 离线仿真门禁（`pyproject.toml` + `firmware/`）。
4. **常用命令**：`make sync`（同步 Agent）、`make check`（漂移检测）、`make spec-validate`（OpenSpec 校验）、`uv sync --group sim`（安装仿真依赖）、`make verify`（一站式全量验证门禁）。

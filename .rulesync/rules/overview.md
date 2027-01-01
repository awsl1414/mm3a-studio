---
root: true
targets: ["antigravity-cli", "cursor", "codexcli"]
description: "mm3a-studio 项目总览、技术栈、核心原则与三层治理导航"
globs: ["**/*"]
---

# mm3a-studio 项目总览

**mm3a-studio** 是水月雨 **MOONDROP MM3A (`MD-SP-007`)** 全平台工作台（桌面三窗 `main`+`popover`+透明 `mascot`、Android BLE/USB OTG、iOS 纯 BLE、`mm3a-cli`）、社区（`hub.moondroplab.tech`）客户端、AI 只读声学助手与自定义固件 v2（`v2-lite`/`v2-full`/`v2-debug`）离线仿真平台；按真实 `DeviceCapabilities` 双轨自适应并内置 BLE `FF15` 安全 OTA。

## 1. 技术栈与文档地图（单一职责）

- **栈**：Rust Ed 2024（`unsafe_code="forbid"`, `mm3a-{protocol,fot,transport,community,ai,storage,core,daemon,cli}`）；Tauri 2（Rust DTO 单源 + 夹具，`objc2` `mm3a-macos-glass` + `tauri-plugin-notification` + `tauri-plugin-updater`）；Svelte 5 + TS + Vite 8 + Tailwind v4 + `bits-ui` + Vitest + Biome 2.6；BT8961B RV32IMC 补丁（27 洞 / 67 锚点，`62/96/101`）+ `uv` Unicorn（Check 1..7 + `U-09`）；`rulesync` + `OpenSpec 2.x`。
- `README.md` / `docs/{FEATURE_TREE,ARCHITECTURE,ROADMAP}.md`：快速开始、5 端功能与非目标、Monorepo/守护进程架构与里程碑。
- `docs/HARDWARE_PROTOCOL_SPEC.md` & `docs/research/README.md`：硬件 BOM、`.fot`、HID `0x4B`、UAC1 FU2、GAIA、`FF15` OTA、`v2` 布局、勘误 E-01..E-19 与逆向索引唯一真相源。
- `docs/MOONDROP_COMMUNITY_API.md` & `api/`：社区 OpenAPI 3.1、`cli-json/`、`daemon-rpc/` 权威 Schema。
- `docs/{VISUAL_DESIGN_AND_EASTER_EGGS,INTERACTION_AND_UX_SPEC}.md`：三主题彩蛋与全局交互/双窗规范。
- `firmware/baselines/manifest.json` & `openspec/specs/`：官方基线清单与已归档主规格。

## 2. 核心原则

1. **固件能力优先与确定性边界**：按真实 `DeviceCapabilities`/`FirmwareTrack` 显式消费；严禁本地模拟原子命令、伪装 `v2-lite` 临时模式、缓存伪造 `HID 0x3E` RAM 或借道磨损 Flash 命令；校验明确边界，零盲猜兜底。
2. **高性能与严格解耦**：UI 视图与业务逻辑物理分层（`.svelte` 禁直调底层 IPC），全栈 Async-First 零主线程阻塞，高频图形优先 GPU 合成管线，重计算按收益下沉 Rust `spawn_blocking` / Web Worker / WASM。
3. **简体中文优先**：文档、规则、OpenSpec 与注释用自然简体中文，保留英文技术标识与 OpenSpec `SHALL`/`MUST`。
4. **SSOT 与 API-First**：跨进程/外部契约先落 `api/`；协议/容器/基线/常量与文案各自单一归口，禁跨层复制魔术数字或平行状态表。
5. **全仓零 Panic 与零吞错**：生产 Rust 禁 `unsafe`/`unwrap()`/`expect()`/`panic!`；全栈禁 `.catch(() => default)`，错误经稳定 `code + details` 透传。
6. **最新稳定版、零兼容壳与环境隔离**：优先最新稳定依赖与 API，禁 deprecated/legacy 及内部历史兼容壳/死代码（仅保留真实硬件与外部 API 契约）；Python/Unicorn 用 `uv`（`.venv/`）。
7. **只改治理源头与资产红线**：禁手改 `AGENTS.md`/`.agents/`/`.claude/`/`.codex/`/`.cursor/`（根 `AGENTS.md` 由 `agy` 与现代 Claude Code 直接共享），改 `.rulesync/` 后运行 `make sync`；未经授权禁 `git switch`/`checkout <branch>`/`push`；禁提交 `*.fot`/`*.bin`/`*.elf`/密钥/`.env`/`.venv/`。
8. **正交注册表与双生命周期设计**：多维可变能力（主题、材质、动效物理、常驻氛围、一次性彩蛋、AI Provider）须正交拆分为独立可插拔注册表，新增扩展仅增 1 文件 + 1 行注册且关闭材质 `off` 不阉割动效；常驻低打扰背景与一次性高光剧场严格分离，后者有限时长收尾归零 GPU 且绝不篡改既有偏好。
9. **面向用户文案与内部工程严格分离**：所有用户可见表面（UI、官网 `apps/site`、`README*.md`、`CHANGELOG.md`/Release Notes）必须站在真实用户与产品功能视角写作，严禁外泄内部任务/波次号（`Wxx`/`REQ-*`）、底层协议/寄存器/补丁黑话与内部 QA 压测 KPI 表；首屏与 README 表格须精简左对齐防文字墙、按「价值 → 简明对比 → 下载上手 → 实拍 → 安心承诺 → 开发者专区折叠沉底」排序（细则见 `ui-copy-standards`）。
10. **反熵增六道防线（Agent-First）**：生产源码软预警 `600 L` / 硬红线 `800 L`（超限先拆后改）；`clippy::too_many_lines` 棘轮只降不升、异步 Rust 生产代码禁新增 `block_on`；先查复用再新建并同步删旧债，草稿不入主仓；库 Crate `default` 禁含 `clap`/`mock`/`schemars`，桌面构建禁双 TLS（`ring`+`aws-lc-rs`）；`main` 稳发、`dev` 日常开发，遵守「3+1 消化节拍」；途中 Bug 链式深挖并补回归测试（细则见 `performance-and-decoupling` 与 `rust-tauri-svelte`）。

## 3. 核心命令与三层规则导航

- **命令**：`make sync`（同步多 Agent）｜`make check`（零漂移检）｜`make spec-validate`（OpenSpec 校验）｜`uv sync --group sim`（安装 Unicorn）｜`make verify`（全量门禁）。
- **分层按需加载**：领域硬红线由 Layer 2 路径规则自动按文件匹配加载（`.agents/rules/` 与 `.claude/rules/`：`rust-tauri-svelte`、`performance-and-decoupling`、`mm3a-hardware-safety`、`firmware-research-maintenance`、`openspec-workflow`、`ui-copy-standards`、`ui-theme-and-acg-design`）；深度实战手册按需调用 Layer 3 技能（`.agents/skills/` 与 `.claude/skills/`：`fullstack-perf-architecture`、`liquid-glass-motion`、`studio-agent-debug`、`project-context`）。

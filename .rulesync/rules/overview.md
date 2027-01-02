---
root: true
targets: ["antigravity-cli", "cursor", "codexcli"]
description: "mm3a-studio 项目总览、技术栈、核心原则与三层治理导航"
globs: ["**/*"]
---

# mm3a-studio 项目总览

**mm3a-studio** 是水月雨 **MOONDROP MM3A (`MD-SP-007`)** 全平台工作台（桌面三窗 `main`+`popover`+透明 `mascot`、Android BLE/USB OTG、iOS 纯 BLE、`mm3a-cli`）、社区（`hub.moondroplab.tech`）客户端、AI 只读声学助手与自定义固件 v2（`v2-lite`/`v2-full`/`v2-debug`）离线仿真平台；按真实 `DeviceCapabilities` 双轨自适应并内置 BLE `FF15` 安全 OTA。

## 1. 技术栈与文档地图（单一职责）

- **栈**：Rust Ed 2024（默认 `unsafe_code="deny"` 必要 FFI 边界可局部豁免并附 `// SAFETY`，`mm3a-{protocol,fot,transport,community,ai,storage,core,daemon,cli}`）；Tauri 2（`163` Rust DTO→`types.generated.ts` SSOT，`objc2` `mm3a-macos-glass` + `mm3a-os-audio` + `notification` + `updater`）；Svelte 5 + TS + Vite 8 + Tailwind v4 + `bits-ui` + Vitest + Biome 2.6；BT8961B RV32IMC（32 洞 / 96 锚点，`95/130/135`）+ `uv` Unicorn（Check 1..8 + `U-09`/`U-10`/`U-12`/`U-MP-1..6`/`U-RT`）+ 每日 `upstream-firmware-watch.yml`；`rulesync` + `OpenSpec 2.x`。
- `README.md` / `docs/{FEATURE_TREE,ARCHITECTURE,ROADMAP}.md`：快速开始、5 端功能与非目标、Monorepo/守护进程架构与里程碑。
- `docs/HARDWARE_PROTOCOL_SPEC.md` & `docs/research/README.md`：硬件 BOM、`.fot`、HID/UAC1/GAIA/`FF15` OTA、`v2` 布局、勘误 E-01..E-28 与逆向报告索引。
- `docs/MOONDROP_COMMUNITY_API.md` & `api/`：社区 OpenAPI 3.1、`cli-json/`、`daemon-rpc/` 权威 Schema。
- `docs/{VISUAL_DESIGN_AND_EASTER_EGGS,INTERACTION_AND_UX_SPEC}.md`：三主题彩蛋与全局交互/双窗规范。
- `firmware/baselines/manifest.json` & `openspec/specs/`：官方基线清单与已归档主规格。

## 2. 核心原则

1. **固件能力优先与确定性边界**：按真实 `DeviceCapabilities`/`FirmwareTrack` 显式消费；严禁本地模拟原子命令、伪装 `v2-lite` 临时模式、缓存伪造 `HID 0x3E` RAM 或借道磨损 Flash 命令；校验明确边界，零盲猜兜底。
2. **高性能与严格解耦**：UI 视图与业务逻辑物理分层（`.svelte` 禁直调底层 IPC），全栈 Async-First 零主线程阻塞，高频图形优先 GPU 合成管线，重计算按收益下沉 Rust `spawn_blocking` / Web Worker / WASM。
3. **语言边界**：简体中文仅用于开发者与用户阅读的内容（注释、`README.md`、发版说明、`CHANGELOG.md`/Release/Tag 备注、提交说明、文档与 OpenSpec 业务描述，保留英文技术标识与 `SHALL`/`MUST`）；面向 Agent 的内容使用最适合 Agent 的语言。
4. **SSOT 与 API-First**：跨进程/外部契约先落 `api/`；协议/容器/基线/常量与文案各自单一归口，禁跨层复制魔术数字或平行状态表。
5. **全仓零 Panic、受控 Unsafe 与零吞错**：生产 Rust 禁 `unwrap()`/`expect()`/`panic!`，默认安全优先、仅确有必要（如原生 FFI/底层硬件接口）时允许最小范围 `unsafe` 并须附 `// SAFETY:` 不变量说明；全栈禁 `.catch(() => default)`，错误经稳定 `code + details` 透传。
6. **最新稳定版、零兼容壳与环境隔离**：优先最新稳定依赖与 API，禁 deprecated/legacy 及内部历史兼容壳/死代码（仅保留真实硬件与外部 API 契约）；Python/Unicorn 用 `uv`（`.venv/`）。
7. **只改治理源头与资产红线**：禁手改 `AGENTS.md`/`.agents/`/`.claude/`/`.codex/`/`.cursor/`（根 `AGENTS.md` 由 `agy` 与现代 Claude Code 直接共享），改 `.rulesync/` 后运行 `make sync`；未经授权禁 `git switch`/`checkout <branch>`/`push`；禁提交 `*.fot`/`*.bin`/`*.elf`/密钥/`.env`/`.venv/`（全 5 端匿名自动下载官方 `1.2.5` 基线须过 E-10+SSRF 白名单+SHA-256，仅本地缓存）。
8. **正交注册表与双生命周期设计**：多维可变能力（主题、材质、动效物理、常驻氛围、一次性彩蛋、AI Provider）须正交拆分为独立可插拔注册表，新增扩展仅增 1 文件 + 1 行注册且关闭材质 `off` 不阉割动效；常驻低打扰背景与一次性高光剧场严格分离，后者有限时长收尾归零 GPU 且绝不篡改既有偏好。
9. **用户文案与工程分离**：面向用户表面（UI、`apps/site`、`README*.md`、`CHANGELOG.md`/Release）禁外泄内部波次/协议黑话与测试 KPI，首屏精简左对齐、开发者专区折叠沉底（细则见 `ui-copy-standards`）。
10. **反熵增六道防线（Agent-First）**：软预警 `600 L` / 硬红线 `800 L`（超限先拆后改）；`too_many_lines` 棘轮只降不升、异步 Rust 禁新增 `block_on`；先查复用并同步删旧债；库 `default` 禁含 `clap`/`mock`/`schemars`、桌面禁双 TLS；唯一双轨发版：正式 `vX.Y.Z`（`main`）/ 预览 `vX.Y.Z-rc.N`（`dev`）+「3+1 消化节拍」；途中 Bug 链式排查补回归（细则见 `performance-and-decoupling` 与 `rust-tauri-svelte`）。

## 3. 核心命令与三层规则导航

- **命令**：`make sync`（同步多 Agent）｜`make check`（零漂移检）｜`make sync-dto` / `make check-dto`（DTO 零漂移）｜`make spec-validate`｜`uv sync --group sim`｜`make verify`（全量门禁含 DTO 校验）。
- **分层按需加载**：领域硬红线由 Layer 2 路径规则自动按文件匹配加载（`.agents/rules/` 与 `.claude/rules/`：`rust-tauri-svelte`、`performance-and-decoupling`、`mm3a-hardware-safety`、`firmware-research-maintenance`、`openspec-workflow`、`ui-copy-standards`、`ui-theme-and-acg-design`）；深度实战手册按需调用 Layer 3 技能（`.agents/skills/` 与 `.claude/skills/`：`fullstack-perf-architecture`、`liquid-glass-motion`、`studio-agent-debug`、`firmware-re-ghidra`、`project-context`）。

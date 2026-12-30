---
root: true
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "mm3a-studio 项目总览、技术栈、工程原则与治理规范"
globs: ["**/*"]
---

# mm3a-studio 项目总览

**mm3a-studio** 是水月雨 **MOONDROP MM3A (`MD-SP-007`)** 全平台工作台（桌面三窗 `main`+`popover`+透明 `mascot`、Android BLE/USB OTG、iOS 纯 BLE、`mm3a-cli`）、社区（`hub.moondroplab.tech`）客户端、AI 只读声学助手与自定义固件 v2（`v2-lite`/`v2-full`/`v2-debug`）离线仿真平台；按真实 `DeviceCapabilities` 双轨自适应并内置 BLE `FF15` 安全 OTA。

## 1. 技术栈与文档地图（单一职责）

- **栈**：Rust Ed 2024（`unsafe_code="forbid"`, `mm3a-{protocol,fot,transport,community,ai,core,daemon,cli}`）；Tauri 2（Rust DTO 单源 + 夹具，`objc2` `mm3a-macos-glass` + `tauri-plugin-notification`）；Svelte 5 + TS + Vite 8 + Tailwind v4 + `bits-ui` + Vitest + Biome 2.6；BT8961B RV32IMC 补丁 + `uv` Unicorn 6/6；`rulesync` + `OpenSpec 2.x`。
- `README.md`：快速开始与命令；`docs/{FEATURE_TREE,ARCHITECTURE,ROADMAP}.md`：5 端功能与非目标 / 架构与守护进程 / 里程碑与真机门槛。
- `docs/HARDWARE_PROTOCOL_SPEC.md`：BOM、`.fot`、HID `0x4B`、UAC1 FU2、GAIA、`FF15` OTA、`v2` 布局与勘误 E-01..E-16 唯一真相源；`docs/research/README.md`：逆向索引（ADR 与 `01..11+`）。
- `docs/MOONDROP_COMMUNITY_API.md` & `api/`：社区 OpenAPI 3.1、`cli-json/`、`daemon-rpc/` 权威 Schema；`docs/{VISUAL_DESIGN_AND_EASTER_EGGS,INTERACTION_AND_UX_SPEC}.md`：三主题彩蛋 / 全局交互与双窗规范。
- `firmware/baselines/manifest.json`：基线 SHA-256、`codeCaves`、`nvramLayout`/`nvramLayoutExt`、`patchAnchors`、`forbiddenCommands`、`rejectedFirmwareEntries` 唯一源；`openspec/specs/`：已归档主规格。

## 2. 核心原则

1. **固件能力优先（Firmware-Capability-First）与确定性边界**：以固件真实能力、线协议与边界为唯一基础，上层按真实 `DeviceCapabilities`/`FirmwareTrack` 显式消费；严禁本地模拟原子命令、伪装 `v2-lite` 临时模式、缓存伪造 `HID 0x3E` RAM、借道磨损 Flash 命令或倒逼固件迁就旧客户端；校验明确实际边界，零盲猜兜底。
2. **简体中文优先**：文档、规则、OpenSpec 与注释用自然简体中文，保留英文技术标识与 OpenSpec `SHALL`/`MUST`。
3. **SSOT 与 API-First**：跨进程/外部契约先落 `api/`；协议/容器/基线/UI 常量与文案各自单一归口，禁跨层复制魔术数字或平行状态/策略表。
4. **全仓零 Panic 与零吞错**：生产 Rust 禁 `unsafe`/`unwrap()`/`expect()`/`panic!`；全栈禁 `.catch(() => default)`，跨端错误经稳定 `code + details` 透传。
5. **最新稳定版、零内部兼容与环境隔离**：优先最新稳定依赖与 API，禁 deprecated/legacy 及内部历史兼容壳/旧过渡分支/死代码（仅保留真实硬件与外部 API 契约）；Python/Unicorn 用 `uv`（`.venv/`）。
6. **只改治理源头**：禁手改 `AGENTS.md`/`CLAUDE.md`/`.agents/`/`.claude/`/`.codex/`/`.cursor/`；改 `.rulesync/` 后运行 `make sync`（新克隆/worktree 先 `make sync` 再 `make verify`）。
7. **Git 与资产红线**：未经授权禁 `git switch`/`git checkout <branch>`/`git push`；禁提交 `*.fot`/`*.bin`/`*.elf`/密钥/`.env`/`.venv/`。

## 3. 核心命令

`make sync`（同步 Agent）｜`make check`（零漂移检）｜`make spec-validate`（OpenSpec 3 项）｜`uv sync --group sim`（安装 Unicorn）｜`make verify`（9 组全量门禁：Agent/OpenSpec/API/Rust/Web/Firmware-Unicorn/跨层真字节互验）。

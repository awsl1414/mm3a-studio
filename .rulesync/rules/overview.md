---
root: true
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "mm3a-studio 项目总览、技术栈、工程原则与治理规范"
globs: ["**/*"]
---

# mm3a-studio 项目总览

**mm3a-studio（MM3A Studio）** 是面向水月雨 **MOONDROP MM3A (`MD-SP-007`)** 桌面有源音箱的全平台统一工作台、水月雨官方社区（`hub.moondroplab.tech`）集成客户端，以及统一自定义固件 v2 工程与离线仿真验证平台。

## 1. 目标平台与产品形态（5 端）

- **桌面端（macOS / Windows / Linux）**：Tauri 2 **双窗口形态** — 主控台窗口（`main`）+ 托盘快捷控制浮窗（`popover` / `tray`），共享同一 Rust 核心与持久化偏好源，支持全局快捷键、场景自动触发、休眠/唤醒恢复、开机自启与关闭转最小化到托盘。
- **移动端**：Android（BLE GATT + USB OTG HID）与 iOS（纯 BLE GATT，零 MFi 需求）。
- **独立命令行**：`mm3a-cli`（严格对齐 `api/cli-json/` `schemaVersion: "1.0.0"` 信封与 11 个稳定错误码/退出码，预留直连与 `mm3a-daemon` RPC 切换，供脚本、Raycast、Alfred、Stream Deck 与 Linux Wayland 快捷键调用）。
- **双轨自适应策略**：单一应用自动探测原厂 `1.2.5` 与自定义固件 `v2-lite` / `v2-full` / `v2-debug` 能力位图（`DeviceCapabilities`），按真实能力渲染控件；内置安全 BLE `FF15` OTA 刷机与回滚向导。

## 2. 技术栈

- **Rust Edition 2024 Workspace（`unsafe_code = "forbid"`）**：`mm3a-protocol`（零 I/O）、`mm3a-fot`（含 sans-I/O `BleFf15OtaMachine`）、`mm3a-transport`（对象安全 Trait）、`mm3a-community`（OpenAPI 3.1 + `rustls`）、`mm3a-core`（单拥有者串行队列）、`mm3a-cli`。
- **桌面与移动外壳**：Tauri 2（`apps/studio`），内部 Command/Event IPC 采用 **Rust 强类型 DTO 单一真相源 + Rust↔TS 契约夹具测试**（不引入 `tauri-specta` RC）。
- **前端界面**：Svelte 5（Runes 多 Store + Dev/Prod Transport DI + 零依赖强类型 i18n）+ TypeScript + Vite 8 + Tailwind CSS v4 + `bits-ui` + Vitest + Biome 2.6。
- **固件工程**：Bluetrum `BT8961B` RV32IMC 声明式补丁工程（`firmware/patches/profiles/*.toml` + `build_patch.py`）与 `uv` 管理的 Python + Unicorn 5/5 离线仿真门禁（`pyproject.toml` + `firmware/tools/`）。
- **双层治理**：`rulesync`（Agent 规则、技能、命令、钩子与权限唯一真相源）+ `OpenSpec 2.x`（行为规格唯一真相源，`openspec/specs/`）。

## 3. 核心文档与契约地图（单一职责）

| 路径 | 职责 |
|---|---|
| `README.md` | 项目门面、核心能力、快速开始、常用命令与导航 |
| `docs/FEATURE_TREE.md` | 全产品功能树（5 大核心 + 已确认扩展）与显式非目标 |
| `docs/ARCHITECTURE.md` | Monorepo 架构、双轨能力模型、双窗口与 5 端传输、守护进程并发与可靠性 |
| `docs/ROADMAP.md` | 分阶段里程碑（S0–S5 / v2-lite → v2-full → P1/P2）与真机验证关口 |
| `docs/HARDWARE_PROTOCOL_SPEC.md` | 硬件 BOM、`.fot` 容器、HID `0x4B`、UAC1 FU2、BLE GAIA、`FF15` OTA、`v2` Cave/NVRAM 与 E-01..E-16 勘误唯一真相源 |
| `docs/MOONDROP_COMMUNITY_API.md` | 水月雨官方社区（`mitsukiai` / `cdn-service`）API 语义与多区域配置 |
| `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md` | 二次元美学三主题（星月监听 / 樱羽晴空 / 隐藏超频）、原创声学助教槽位与 UI 彩蛋规范 |
| `docs/research/README.md` | Agent 完整逆向知识库索引（总蓝图、ADR、专题反汇编报告 `01..11+` 与中文导读） |
| `firmware/baselines/manifest.json` | 机器可读固件基线唯一源（SHA-256、15 代码洞、NVRAM 布局、32 锚点、禁令与误标黑名单） |
| `api/` | 外部与跨进程 API-First 权威 Schema（`moondrop-community/openapi.json`、`cli-json/`、`daemon-rpc/`） |
| `openspec/specs/` | 已归档的系统级行为主规格（Living Specs） |

## 4. 核心工程原则

1. **简体中文优先**：所有文档、规则、子代理、OpenSpec 提案/设计/规格/任务与代码注释使用清晰自然的简体中文；保留准确的英文技术标识、协议名、CLI 参数及 OpenSpec 的 `SHALL`/`MUST` 关键词。
2. **唯一真相源（Single Source of Truth）**：协议帧/边界唯一归口 `mm3a-protocol::constants`，`.fot`/XRES 布局唯一归口 `mm3a-fot::layout`，固件基线/洞位/锚点唯一归口 `firmware/baselines/manifest.json`，外部 API 唯一归口 `api/`，前端 UI 边界与文案分别唯一归口 `apps/studio/src/lib/constants.ts` 与 `src/lib/i18n/locales/`；**严禁跨层复制硬编码魔术数字或平行状态模型**。
3. **API-First 与内部 IPC 分治**：外部/跨进程 API 先在 `api/` 定义 Schema 再实现；Tauri 2 内部 IPC 以 Rust 强类型 DTO 为唯一真相源，并通过 `studio-contract.fixture.json` 双向单测防漂移。
4. **全仓生产代码零 Panic 与零吞错**：Rust 生产代码（含 `src-tauri`）严禁 `unsafe`、`unwrap()`、`expect()`；前端与后端严禁 `.catch(() => default)` 静默吞错或回退假默认值；所有跨端错误经稳定 `code + details` 显式透传。
5. **国际化（i18n）先行**：前端界面、错误提示、安全清单与原生托盘菜单/窗口标题必须支持动态语言切换（`zh-CN` / `en-US`，预留 `ja-JP`），Store 禁止缓存预渲染译文。
6. **优先最新稳定版与环境标准化**：所有依赖、CLI 工具、运行时与 GitHub Actions 优先采用当前官方最新稳定版本（latest），严禁使用已弃用或即将弃用的 API/依赖/参数；Python 工具与 Unicorn 仿真环境优先使用 `uv`（`pyproject.toml` → `.venv/`）管理，禁止污染系统 Python。
7. **只改治理源头**：严禁手改 `AGENTS.md`、`CLAUDE.md`、`.agents/`、`.claude/`、`.codex/`、`.cursor/` 等 rulesync 生成产物；任何规则变更一律修改 `.rulesync/` 并执行 `make sync`。新克隆仓库或新 worktree 须先执行 `make sync` 再运行 `make verify`。
8. **Git 与安全边界**：禁止执行 `git switch` / `git checkout <branch>` / `git push`（须获用户显式授权）；严禁提交任何官方专有固件二进制（`*.fot`、`*.bin`、`*.elf`）、密钥、`.env` 或 `.venv/`。

## 5. 常用验证命令

- `make sync`：执行 `rulesync generate && openspec update` 同步多 Agent 配置。
- `make check`：检查 `rulesync doctor && rulesync generate --check`。
- `make spec-validate`：运行 OpenSpec `doctor`、`validate --all --strict` 与 `validate --archived`。
- `make api-validate` / `make firmware-test` / `make fot-interop`：分别验证 API Schema、固件工具离线测试与 Python↔Rust `.fot`/`v2_cfg_t` 跨语言互验。
- `uv sync --group sim`：通过 `uv` 在本地 `.venv/` 安装 `unicorn` / `capstone` 以自动激活 5/5 Unicorn RV32IMC 强门禁。
- `make verify`：一站式 9 组验证金字塔（Agent + OpenSpec×3 + API Schema + Rust 全/无特性与测试 + Web Biome/Svelte/Vitest/Build + Firmware/Unicorn + Python↔Rust 跨语言互验）。

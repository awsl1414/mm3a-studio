---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "OpenSpec 2.x 规格驱动迭代与归档规范"
globs: ["openspec/**"]
---

# OpenSpec 迭代规范

本项目通过 **OpenSpec 2.x** 维护活文档（Living Specs），自然语言统一使用简体中文，仅保留 OpenSpec 要求的英文结构标题与 `SHALL` / `MUST` 关键词，以及准确的英文专有名词（协议、芯片、CLI、代码标识符等）：

| 目录 | 职责与要求 |
|---|---|
| `openspec/specs/` | 已交付并归档的系统级主规格（行为唯一真相源） |
| `openspec/changes/<change-name>/` | 进行中的变更四件套：`proposal.md`（必含 `## Why`、`## What Changes` 与非目标）、`specs/<capability>/spec.md`（必含非占位 `## Purpose`）、`design.md`、`tasks.md` |
| `openspec/changes/archive/` | 已归档历史迭代记录 |

## 提案与设计硬性约束

- **对齐真相源**：阶段顺序对照 `docs/ROADMAP.md`，产品范围对照 `docs/FEATURE_TREE.md`，架构对照 `docs/ARCHITECTURE.md`，硬件/协议/勘误对照 `docs/HARDWARE_PROTOCOL_SPEC.md`（含 E-01..E-16）。
- **守住非目标红线**：未经用户重新显式授权，严禁将已排除项（18–26 段非对称箱体 PEQ、夜间模式 3 段 MB-DRC、3 ms 热切混音、有线 USB 刷机 `MSC 0xF0` / `HID 0x3A`）引入变更提案。
- **固件与刷机安全**：涉及固件补丁或 OTA 的 `design.md` 必须写明防变砖边界、Flash 磨损评估、回滚路径与 Unicorn 离线仿真用例。
- **API-First**：涉及 MOONDROP 社区 API、本地守护进程 RPC 或 `mm3a-cli --json` 的变更，必须在 `api/` 下先落 Schema 契约。

## 门禁约定

- 变更起草与修改后执行 `make spec-validate`，确保 `doctor`、`--all --strict` 与 `--archived` 全部通过。
- 仅在代码实现完成、`tasks.md` 全部勾选且 `make verify` 通过后，方可执行 `make spec-archive CHANGE=<change-name>` 合并进主规格。
- 若变更涉及 Agent 规则、命令、钩子或子代理调整，须同步更新 `.rulesync/` 并运行 `make sync`。

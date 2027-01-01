---
root: false
targets: ["antigravity-cli", "claudecode", "cursor"]
description: "OpenSpec 2.x 规格驱动迭代与归档规范"
globs: ["openspec/**"]
---

# OpenSpec 迭代规范

以 **OpenSpec 2.x** 维护活文档（面向开发者/用户的描述用简体中文，OpenSpec 标题与 `SHALL`/`MUST` 用英文；面向 Agent 的约束用最适合 Agent 的语言）：`openspec/specs/` 为已归档主规格，`openspec/changes/<name>/` 放四件套（`proposal.md` 含 `## Why`/`## What Changes`/非目标、`specs/<cap>/spec.md` 含非占位 `## Purpose`、`design.md`、`tasks.md`），`openspec/changes/archive/` 放归档。

- **对齐与非目标红线**：对齐 `docs/{ROADMAP,FEATURE_TREE,ARCHITECTURE,HARDWARE_PROTOCOL_SPEC}.md`；未经显式授权禁引入左右非对称分箱体 26 段 PEQ、夜间 3 段 MB-DRC、3 ms 热切混音、有线 USB 刷机（`MSC 0xF0`/`HID 0x3A`）。
- **固件与 API-First**：涉固件/OTA 的 `design.md` 必写防变砖、Flash 磨损、回滚与 Unicorn 用例；涉社区 API/守护进程 RPC/CLI JSON 先落 `api/` Schema。
- **门禁**：起草/修改后过 `make spec-validate`；仅在实现完成、`tasks.md` 全勾选且 `make verify` 全绿后 `make spec-archive CHANGE=<name>`。

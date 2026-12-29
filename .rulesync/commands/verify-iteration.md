---
description: "执行本项目的一站式迭代验证（Agent 同步、OpenSpec 全面校验、Rust/Web/Firmware 检查与测试）"
targets: ["*"]
---

请执行并汇报以下验证门禁：
1. 运行 `make verify` — 并行执行 `rulesync doctor && rulesync generate --check`、`openspec doctor / validate --all --strict / validate --archived`、Rust（`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`）、Web（`biome check .`、`svelte-check`、`build`）以及 Firmware 工具（`python3 -m py_compile firmware/tools/*.py`）。
2. 如本次仅改了某一子域，可先用 `node scripts/verify.mjs --only <agents|spec|rust|web|firmware>` 快速回归，收尾前仍须运行完整 `make verify`。
3. 如涉及固件补丁或 `.fot` 容器变更，额外运行对应 Unicorn 离线仿真套件并附上退出码与摘要。
4. 如有失败，定位精确根因并指明唯一真相源修复位置（`.rulesync/`、`openspec/`、`api/`、`crates/`、`apps/` 或 `firmware/`），严禁手改 rulesync 生成目录。

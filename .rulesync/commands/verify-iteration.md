---
description: "执行本项目的一站式验证金字塔（Agent 同步、OpenSpec、API Schema、Rust、Web、脚本单测、Firmware/Unicorn 与跨语言互验）"
targets: ["*"]
---

请执行并汇报以下验证门禁：
1. 若处于新克隆仓库或干净 worktree，先执行 `make sync` 生成 rulesync 产物，再运行 `make verify`（或发版前运行 `make verify-unicorn` / `make pre-release-check`）— 由 `scripts/verify.mjs` 按预算受控三阶段 DAG 自动编排：
   - 静态与治理阶段（零重型编译竞争）：`rulesync doctor && rulesync generate --check`、`AGENTS.md` 字节预算（`<= 6,500 B`）与零冗余 `CLAUDE.md`、`openspec` 3 项校验、`api/**/*.json` 合法性校验、直接本地二进制 `biome check --error-on-warnings .`、`verify_ui_architecture.mjs`、`verify_rust_architecture.mjs`（`600/800 L`、`12` 条存量棘轮、`too_many_lines` 棘轮、`no-prod-block-on`、Cargo Feature/TLS 隔离）、`verify_workflow_hygiene.mjs`、`verify_anti_false_green.mjs`（5 条规则含 0 遗留源码正则测试棘轮）、隔离全量 `scripts/__tests__/*.test.mjs`、`cargo fmt --check`、固件 `py_compile`/台账/Profile 校验（`pre-release` 另含 `bump_version.mjs --check`）
   - 重型工具链受控双泳道（总核数 `<= hw.ncpu`）：
     - Lane A（Rust 单 Cargo 拥有者）：`cargo clippy`（默认及 `--all-features`）、8 个核心 crate 独立 `--no-default-features` 编译、`node scripts/run_rust_tests.mjs --budget <rustBudget>`、紧接复用 `--all-features` 缓存的 `make check-dto`（`163` DTO 零漂移）与 `scripts/verify_fot_interop.py`（Python ↔ Rust `.fot`/`v2_cfg_t` 与 Unicorn 真字节互验），`pre-release` 尾部串行校验 macOS iOS 双目标
     - Lane B（Web 与 Firmware 错峰）：Studio `svelte-check` + `Vitest`（`MM3A_VITEST_WORKERS`）+ `vite build -> verify_dist_purity.mjs`；释放核数后执行固件 `unittest` 与 `mm3a_unicorn_verify.py --require-firmware`（`MM3A_UNICORN_WORKERS`，Check 1..8 + `U-01..U-07`/`U-09`/`U-10`/`U-12`/`U-RT`）；`pre-release` 续接去重并发 `site-verify` 与 `verify_site_e2e.mjs --skip-build`
   - 独占 GPU 浏览器 E2E 阶段（`pre-release`）：`verify_studio_e2e_ux.mjs --no-screenshots --skip-build`（macOS Metal GPU 4-Tab 隔离并发）
2. 日常高频内循环可用 `make test-fast`（隔离脚本单测 + 预算受控并行 Rust/Vitest/固件单测）、`make rust-test`（预算并行；传 `ARGS="..."` 过滤单测）、`make site-verify`（4 路并发）或 `node scripts/verify.mjs --only <agents|spec|api|rust|web|firmware|site>`，收尾前仍须运行完整 `make verify` / `make verify-unicorn`。
3. 如有失败，定位精确根因并指明唯一真相源修复位置（`.rulesync/`、`openspec/`、`api/`、`crates/`、`apps/` 或 `firmware/`），严禁手改 rulesync 生成目录。

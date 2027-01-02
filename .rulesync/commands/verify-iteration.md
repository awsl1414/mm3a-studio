---
description: "执行本项目的一站式验证金字塔（Agent 同步、OpenSpec、API Schema、Rust、Web、脚本单测、Firmware/Unicorn 与跨语言互验）"
targets: ["*"]
---

请执行并汇报以下验证门禁：
1. 若处于新克隆仓库或干净 worktree，先执行 `make sync` 生成 rulesync 产物，再运行 `make verify` — 自动执行全套门禁：
   - Agent：`rulesync doctor && rulesync generate --check`、`AGENTS.md` 字节预算（`<= 6,500 B`）与零冗余 `CLAUDE.md`
   - OpenSpec：`openspec doctor`、`validate --all --strict`、`validate --archived`
   - API Schema：`api/**/*.json` 合法性与基本不变量校验
   - Rust：`node scripts/verify_rust_architecture.mjs`（`600/800 L` 与 `12` 条存量文件棘轮、`too_many_lines` 棘轮、`no-prod-block-on`、Cargo Feature/TLS 隔离、异步命令与原生玻璃/主题检查）、`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、核心 crate `--no-default-features` 编译、`cargo test --workspace --all-features`
   - Web 与守门脚本：`pnpm exec biome check --error-on-warnings .`、`node scripts/verify_ui_architecture.mjs`、`make workflow-verify`、`make anti-false-green`（5 条规则含 0 遗留前端 `readFileSync` 源码正则测试棘轮）、`agents-md-byte-budget`、`node --test scripts/__tests__/*.test.mjs`（全量脚本单测）、`pnpm --filter @mm3a/studio check`、`pnpm --filter @mm3a/studio test`（Vitest，含契约与 i18n 门禁）、`pnpm --filter @mm3a/studio build`、`node scripts/verify_dist_purity.mjs`；涉及官网或发版前另跑 `make site-verify`、`make site-e2e-verify` 与 `make pre-release-check`
   - DTO 契约：`make check-dto`（已接入 `make verify` 串行 `after` 阶段，强制校验 `163` 个 Rust DTO 与 `types.generated.ts` 零漂移）
   - Firmware：`py_compile`、`check_upstream_firmware.py --check-local`、`build_patch.py --validate-profiles`、`unittest` 离线回归，及 `.venv/bin/python` 自动触发的 `mm3a_unicorn_verify.py --require-firmware`（`firmware/tools/unicorn_verify/` 模块包：Check 1..8 + `Case U-01..U-07`/`U-09`/`U-10`/`U-12`/`U-RT`）
   - 跨层真字节互验：`scripts/verify_fot_interop.py`（Python ↔ Rust 合成与官方 `.fot` + `v2_cfg_t` + `v2_cfg_ext` 字节级互验，及 Rust `mm3a-protocol` 真实编码 ↔ Unicorn 编译 `.fot` ↔ Rust 解码端到端闭环）
2. 局部快速回归可使用 `node scripts/verify.mjs --only <agents|spec|api|rust|web|firmware>` 或 `node --test scripts/__tests__/*.test.mjs`，收尾前仍须运行完整 `make verify`。
3. 如有失败，定位精确根因并指明唯一真相源修复位置（`.rulesync/`、`openspec/`、`api/`、`crates/`、`apps/` 或 `firmware/`），严禁手改 rulesync 生成目录。

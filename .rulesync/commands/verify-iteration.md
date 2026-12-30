---
description: "执行本项目的一站式 9 组验证金字塔（Agent 同步、OpenSpec、API Schema、Rust、Web、Firmware/Unicorn 与跨语言互验）"
targets: ["*"]
---

请执行并汇报以下验证门禁：
1. 若处于新克隆仓库或干净 worktree，先执行 `make sync` 生成 rulesync 产物，再运行 `make verify` — 自动执行全套 9 组门禁：
   - Agent：`rulesync doctor && rulesync generate --check`
   - OpenSpec：`openspec doctor`、`validate --all --strict`、`validate --archived`
   - API Schema：`api/**/*.json` 合法性与基本不变量校验
   - Rust：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、4 核心 crate `--no-default-features` 编译、`cargo test --workspace --all-features`
   - Web：`pnpm exec biome check .`、`pnpm --filter @mm3a/studio check`、`pnpm --filter @mm3a/studio test`（Vitest，含 Rust↔TS 契约夹具与 i18n 双语完整性测试）、`pnpm --filter @mm3a/studio build`
   - Firmware：`py_compile`、`check_upstream_firmware.py --check-local`、`build_patch.py --validate-profiles`、`unittest` 离线回归，及 `.venv/bin/python` 自动触发的 `mm3a_unicorn_verify.py --require-firmware`（6/6 RV32IMC 仿真）
   - 跨层真字节互验：`scripts/verify_fot_interop.py`（Python ↔ Rust 合成与官方 `.fot` + `v2_cfg_t` + `v2_cfg_ext` 字节级互验，及 Rust `mm3a-protocol` 真实编码 ↔ Unicorn 编译 `.fot` ↔ Rust 解码端到端闭环）
2. 局部快速回归可使用 `node scripts/verify.mjs --only <agents|spec|api|rust|web|firmware>`，收尾前仍须运行完整 `make verify`。
3. 如有失败，定位精确根因并指明唯一真相源修复位置（`.rulesync/`、`openspec/`、`api/`、`crates/`、`apps/` 或 `firmware/`），严禁手改 rulesync 生成目录。

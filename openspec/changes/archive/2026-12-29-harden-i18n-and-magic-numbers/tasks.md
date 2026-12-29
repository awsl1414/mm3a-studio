# Tasks

## Phase 1: 规范固化与 `uv` Unicorn 自动门禁（Batch A）

- [x] 1.1 立项 `openspec/changes/harden-i18n-and-magic-numbers/` 四件套并通过 `make spec-validate`
- [x] 1.2 在 `.rulesync/rules/rust-tauri-svelte.md` 固化 i18n 与禁止魔术数字长期工程规范并执行 `make sync`
- [x] 1.3 新增 `pyproject.toml` 声明 `uv` 固件仿真依赖并升级 `scripts/verify.mjs` 优先探测 `.venv/bin/python` 自动启用 Unicorn 5/5 强门禁

## Phase 2: Rust 与 Python 魔术数字收口及 `StudioLocale` 契约（Batch B）

- [x] 2.1 在 `crates/mm3a-protocol`、`crates/mm3a-fot`、`crates/mm3a-transport`、`crates/mm3a-core`、`crates/mm3a-community`、`crates/mm3a-cli` 全面收口协议/容器/边界/时序魔术数字至唯一真相源，并在 `mm3a-core::prefs` 落地 `StudioLocale` 与 `StudioPreferences.locale`
- [x] 2.2 在 `firmware/tools/{manifest_loader,mm3a_fot_tool,check_upstream_firmware,build_patch,mm3a_unicorn_verify}.py` 收口全部容器偏移、XIP 基址、LFSR、HTTP 超时与协议魔术数字，通过 `unittest` 与 5/5 Unicorn 回归

## Phase 3: Studio 全栈强类型 i18n、文件偏好持久化与前端常量收口（Batch C）

- [x] 3.1 升级 `apps/studio/src-tauri`：复用 `mm3a_core::StudioLocale` 与 `mm3a_protocol::constants`，落地文件持久化 `PreferenceStore`、原生托盘菜单与双窗口标题实时同步、补齐全量 `CommandError.details.reason`，收口 `state.rs`/`tray.rs` 魔术数字并更新契约夹具与 Rust 测试
- [x] 3.2 落地 `apps/studio/src/lib/i18n/` 强类型 Svelte 5 Runes 双语引擎（`zh-CN` / `en-US`）与 `formatCommandError`，改造全部 Store 去预渲染译文、替换全部 10 个视图硬编码文案、新增主控台/托盘一键语言切换、收口前端全部魔术数字并补齐 `i18n.test.ts` 防漏翻与安全红线单测

## Phase 4: 独立审查、全量验证与 OpenSpec 归档（Batch D）

- [x] 4.1 独立审查工位全面核查 i18n 零硬编码/零漏翻、魔术数字零跨层重复与安全红线
- [x] 4.2 运行完整 `make sync && make verify`（含 5/5 Unicorn 强门禁、全量 Rust/Vitest/Python 单测与跨语言互验）确认退出码 `0` 并归档本变更至 `openspec/specs/`

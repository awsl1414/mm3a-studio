---
name: project-context
description: 快速汇总 mm3a-studio 的单一职责文档地图、三层规则治理结构（rulesync + openspec）、拆解后的仓库分层与核心命令
---
当需要快速了解本项目上下文时，按以下结构汇总：

1. **核心文档与契约地图（单一职责）**：
   - `README.md` / `README.en.md`：项目门面、核心能力、快速开始与导航；
   - `docs/FEATURE_TREE.md`：5 端产品功能树与显式非目标；
   - `docs/ARCHITECTURE.md`：Monorepo 分层、双轨自适应能力模型、桌面三窗与 5 端传输、可靠性架构；
   - `docs/ROADMAP.md`：S0–S5 演进里程碑与真机验证关口；
   - `docs/HARDWARE_PROTOCOL_SPEC.md` & `docs/research/README.md`：硬件 BOM、`.fot`、HID `0x4B`、UAC1 FU2、BLE GAIA、`FF15` OTA、固件 `v2` 布局、E-01..E-28 勘误与 `reports/01..12` 逆向索引；
   - `docs/MOONDROP_COMMUNITY_API.md` & `api/`：水月雨官方社区 OpenAPI 3.1、`cli-json` 信封与 `daemon-rpc` 契约；
   - `docs/REAL_DEVICE_VERIFICATION_SOP.md`：真机全量验证与排查规程；
   - `docs/RELEASE_SIGNING.md`：发布签名、公证与自动更新清单规程；
   - `packaging/android/ANDROID_BUILD.md`：Android BLE/USB OTG 构建指南；
   - `firmware/baselines/manifest.json` & `firmware/baselines/UPSTREAM_UPDATE_SOP.md`：机器可读官方固件基线（32 洞 / 96 锚点）、NVRAM、禁令与上游跟进 SOP；
   - `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md` & `docs/INTERACTION_AND_UX_SPEC.md`：三主题语义色板、原创声学助教、彩蛋与全局交互规范。

2. **三层 Agent 治理与 OpenSpec 规格体系**：
   - **源头**：`.rulesync/` 与 `rulesync.jsonc`（技能由 `rulesync.lock` 锁定），生成产物（`AGENTS.md`、`.agents/`、`.claude/`、`.codex/`、`.cursor/`）由 `make sync` 生成且已 gitignore，禁止手改；
   - **Layer 1**：`.rulesync/rules/overview.md` → 精简 `AGENTS.md`（预算 `<= 6,500 B`）；
   - **Layer 2**：`.rulesync/rules/*.md`（`root: false` 路径按需自动加载）；
   - **Layer 3**：`.rulesync/skills/*/SKILL.md`（按需加载的深度实战手册）；
   - **规格治理（`OpenSpec 2.x`）**：`openspec/specs/` 存已归档主规格，`openspec/changes/` 存进行中变更四件套。

3. **拆解后的代码与固件分层**：
   - **Rust Workspace（9 Crate）**：`crates/mm3a-{core,cli,ai,daemon,community,protocol,transport,fot,storage}/src/`（Edition 2024，默认 `unsafe_code = "deny"` 必要 FFI 边界可最小范围豁免并附 `// SAFETY:`，生产代码零 `unwrap`/`expect`）；
   - **Tauri 2 桌面/移动应用（`apps/studio/`）**：
     - 后端 `src-tauri/src/{commands,services/device,bridge,snapshot,mascot,liquid_glass,tests}/`、`services/official_firmware.rs`（全 5 端匿名自动下载官方 `1.2.5` 基线 + E-10/SSRF/SHA-256 校验缓存 + 本地合成 `v2-*`）与 `vendor/{mm3a-macos-glass,mm3a-ios-tabbar,mm3a-os-audio}/`；
     - 前端 `src/lib/{liquid-glass,ambient-engine,mock,controllers,dev,visual,ui-engines,utils,workers}/`、`src/lib/stores/{device,theme}/`、`src/lib/types.generated.ts`（163 DTO 自动生成）、`src/components/{ui,firmware}/`；
   - **产品官网**：`apps/site/`（配 `scripts/e2e/verify_site_e2e.mjs` CDP E2E 门禁）；
   - **验证脚本库与 CI**：`scripts/{ui-arch,e2e,lib,__tests__}/`、`scripts/generate_studio_types.mjs`、根门禁脚本（含 `verify_anti_false_green.mjs` 5 条规则与 `verify_rust_architecture.mjs` 12 条文件棘轮）与 `.github/workflows/upstream-firmware-watch.yml`（每日海外抗抖动巡检，CI 零二进制下载）；
   - **固件与仿真**：`firmware/patches/{src,ld,profiles,bundles}/`（含确定性预编译 `bundles/*.json`，`95/130/135` 补丁）、`firmware/tools/mm3a_re.py` + `re_toolkit/` + `ghidra_scripts/`（Agent-First Ghidra 12.2 预索引 SQLite/FTS5 查询与亚秒级补丁反汇编对比平台，缓存落 gitignored `.cache/re/`）、`firmware/tools/unicorn_verify/`（`uv` 托管，Check 1..8 + `Case U-01..U-07`/`U-09`/`U-10`/`U-12`/`U-MP-1..6`/`U-RT` + `W166` 回归）。

4. **常用命令与分支**：`main`（稳定发布）/ `dev`（日常开发）；`make sync`（同步 Agent）、`make check`（漂移检测）、`make sync-dto` / `make check-dto`（163 DTO 自动生成与零漂移校验）、`make spec-validate`（OpenSpec 校验）、`uv sync --group sim`（安装仿真依赖）、`make re-status` / `make re-index`（Ghidra 12.2 固件预索引查询平台）、`make test-fast`（日常高频全栈并行单测）、`make rust-test`（预算受控并行 Rust 测试，传 `ARGS` 过滤单测）、`make site-verify`（官网 4 路并发校验）、`make site-e2e-verify`（官网 CDP 回归）、`make verify` / `make verify-unicorn`（预算受控三阶段 DAG 全量门禁）、`make pre-release-check`（去重 DAG 发版全量总检）。

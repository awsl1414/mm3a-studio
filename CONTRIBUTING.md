# 贡献指南 / Contributing to MM3A Studio

感谢关注并参与 **MM3A Studio**！无论你是提交 Bug 报告、完善声学工具、改进跨平台体验，还是协助硬件逆向与固件仿真，我们都非常欢迎。

Thanks for your interest in contributing to **MM3A Studio**! Bug reports, acoustic tooling improvements, cross-platform polish, and firmware simulation tests are all warmly welcomed.

---

## 1. 分层本地开发路径 / Layered Local Setup

无需一上来安装全部工具链。按你要修改的范围选择最短路径即可 / Pick the smallest setup for what you are changing:

| 贡献路径 / Path                                 | 仅需工具 / Required Tools                                | 启动与常用命令 / Commands                                            |
| :---------------------------------------------- | :------------------------------------------------------- | :------------------------------------------------------------------- |
| **文档 / 官网 (`apps/site`)**                   | Node 24+ · `pnpm 12+`                                    | `pnpm install && pnpm --filter @mm3a/site dev`                       |
| **前端 UI (`apps/studio` 浏览器预览与 Vitest)** | Node 24+ · `pnpm 12+`（无需 Rust / Python）              | `pnpm --filter @mm3a/studio dev` / `pnpm --filter @mm3a/studio test` |
| **Rust 核心 Crates / CLI**                      | Rust stable（`rustfmt`、`clippy`）                       | `cargo test --workspace`                                             |
| **完整桌面构建 / 固件补丁与 Unicorn 仿真**      | 上述全部 + Tauri 系统依赖 + Python 3.13+/`uv` + LLVM/LLD | `uv sync --group sim && make sync && make verify`                    |

### 各路径常用命令 / Quick Commands

**1) 只改文档或官网 (`apps/site`)**

```bash
pnpm install
pnpm --filter @mm3a/site dev
pnpm run site:check && pnpm run site:build
```

**2) 只改前端 UI (`apps/studio`)**

```bash
pnpm install
pnpm --filter @mm3a/studio dev          # 浏览器预览（无需 Rust / Python）
pnpm --filter @mm3a/studio check        # Svelte 5 与 TypeScript 检查
pnpm --filter @mm3a/studio test         # Vitest 单元测试
```

**3) 只改 Rust 核心 Crates / CLI**

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
make rust-test                            # 预算受控并行运行全部测试二进制（传 ARGS="..." 过滤单测）
```

**4) 完整桌面构建 / 固件补丁与 Unicorn 仿真**

按 [Tauri 2 前置依赖文档](https://v2.tauri.app/start/prerequisites/) 安装系统依赖，并确保本机已安装 LLVM/LLD（`clang`、`ld.lld`、`llvm-objcopy`、`llvm-objdump`）与 `uv`：

```bash
pnpm install
uv sync --group sim
make sync
make verify
```

---

## 2. 工程核心规范 / Core Engineering Principles

完整仓库架构与文档导航请先阅读 [AGENTS.md](./AGENTS.md) 与 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)：

1. **硬件安全红线（绝对不可妥协）**：
   - 严禁提交任何官方专有固件二进制（`*.fot`、`*.bin`、`*.elf`）、密钥、证书或 `.env`。
   - 严禁引入有线 USB 刷机路径（BT8961B `XCOD` 单 Bank 覆写存在硬砖物理边界）。
   - 严禁在原厂 `1.2.5` 模式下放行高频 `HID 0x23` (`PRE_GAIN`) 音量拖动以保护不可更换 SPI NOR Flash。
   - 严禁虚构硬件不支持的功能开关（如 LHDC / LC3 / aptX / UAC 2.0）。
2. **零 Panic、零 `unsafe`、零吞错**：
   - Rust 生产代码启用 `unsafe_code = "forbid"` 与 `deprecated = "deny"`，禁止 `unwrap()` / `expect()` / `panic!`。
   - 全栈禁止 `.catch(() => default)` 静默吞错，所有失败必须以稳定错误码与上下文透传。
3. **SSOT 与严格分层**：
   - 跨进程/外部契约先更新 `api/` Schema，再改代码实现。
   - `.svelte` 视图层不直接调用底层 Tauri IPC，统一经领域 Store / Service 调度。
   - 规则治理只修改 `.rulesync/` 源文件，随后运行 `make sync` 生成并校验 `make check` 零漂移，切勿手改生成目录。
4. **AI 物理只读防火墙**：
   - `crates/mm3a-ai` 严禁依赖 `mm3a-transport` 或触发任何硬件写操作。

---

## 3. 提交前验证 / Pre-PR Verification

在发起 Pull Request 之前，请确保以下命令全部 0 错 0 警通过：

```bash
# 日常高频快速单测（Rust + Vitest + scripts + firmware）
make test-fast

# 全量验证金字塔（预算受控 DAG，推荐）
make verify

# 发版前去重全量总检（含 Unicorn + 官网 + Studio/Site E2E + iOS 双目标）
make pre-release-check

# 或按修改域针对性验证
make check                                # rulesync 零漂移检
make site-verify                          # 官网并发校验（test + check + build + Biome）
node scripts/verify.mjs --only api
node scripts/verify.mjs --only rust
node scripts/verify.mjs --only web
node scripts/verify.mjs --only firmware
```

## 4. Commit 与 PR 约定 / Commit & PR Guidelines

- 保持每个 PR 聚焦单一主题，附带清晰动机、测试证据与（若涉及 UI）前后对比截图。
- 重大架构或硬件行为变更建议先查阅 `openspec/` 流程并开 Issue 讨论设计边界。
- 提交 PR 时请如实勾选 `.github/PULL_REQUEST_TEMPLATE.md` 中的所有安全与门禁检查项。

# 贡献指南 / Contributing to MM3A Studio

感谢关注并参与 **MM3A Studio**！无论你是提交 Bug 报告、完善声学工具、改进跨平台体验，还是协助硬件逆向与固件仿真，我们都非常欢迎。

Thanks for your interest in contributing to **MM3A Studio**! Bug reports, acoustic tooling improvements, cross-platform polish, and firmware simulation tests are all warmly welcomed.

---

## 1. 快速环境准备 / Local Environment Setup

| 工具 / Tool          | 用途 / Purpose                               | 推荐版本 / Recommended               |
| :------------------- | :------------------------------------------- | :----------------------------------- |
| **Rust (`rustup`)**  | Edition 2024 后端 9 Crates 与 Tauri 2 壳层   | Latest stable (`rustfmt`, `clippy`)  |
| **Node.js + `pnpm`** | Svelte 5 前端、`apps/site`、Biome 与验证脚本 | Node 24+ · `pnpm 12+`                |
| **Python + `uv`**    | BT8961B 离线补丁工具链与 Unicorn 仿真        | Python 3.13+ · `uv sync --group sim` |

```bash
# 1. 克隆仓库并安装依赖
git clone https://github.com/awsl1414/mm3a-studio.git
cd mm3a-studio
pnpm install
uv sync --group sim

# 2. 同步多 Agent 治理文件（如使用 AI 辅助开发）
make sync

# 3. 运行全量 9 组验证金字塔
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
# 全量验证金字塔（推荐）
make verify

# 或按修改域针对性验证
make check                                # rulesync 零漂移检
pnpm exec biome check --error-on-warnings .
node scripts/verify.mjs --only api
node scripts/verify.mjs --only rust
node scripts/verify.mjs --only web
node scripts/verify.mjs --only firmware
```

## 4. Commit 与 PR 约定 / Commit & PR Guidelines

- 保持每个 PR 聚焦单一主题，附带清晰动机、测试证据与（若涉及 UI）前后对比截图。
- 重大架构或硬件行为变更建议先查阅 `openspec/` 流程并开 Issue 讨论设计边界。
- 提交 PR 时请如实勾选 `.github/PULL_REQUEST_TEMPLATE.md` 中的所有安全与门禁检查项。

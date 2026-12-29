---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "MM3A 逆向知识库检索策略与官方固件持续跟进维护规程"
globs: ["docs/research/**", "docs/HARDWARE_PROTOCOL_SPEC.md", "firmware/**", "pyproject.toml"]
---

# 逆向知识库检索与官方固件持续维护规程

本仓库自包含完整的 MM3A 逆向证据库（`docs/research/`）与机器可读官方固件基线台账（`firmware/baselines/manifest.json`），供 Agent 在开发、排错与官方固件换代时持续维护和迭代。

## 1. Agent 分层精准检索策略（禁止全目录盲读）

1. **先读权威实时规范**：查询协议字段、安全红线、勘误表或 Cave/NVRAM 布局时，先读 `docs/HARDWARE_PROTOCOL_SPEC.md` 与 `firmware/baselines/manifest.json`。
2. **按索引定向查底层证据**：仅在需要反汇编地址、寄存器初始化序列、ADR 否决理由或 Unicorn 仿真细节时，先查 `docs/research/README.md` 的专题地图，再只读对应的单份报告（`docs/research/reports/01..11` 等），避免一次性读取全部 600 KB 原始报告污染上下文。
3. **证据区只追加不篡改**：`docs/research/reports/01..11` 为 `1.2.3/1.2.4/1.2.5` 阶段的历史取证记录；官方发布新版固件（如 `1.2.6+`）时，应**追加**新编号差分报告（如 `12-firmware-1.2.6-diff.md`），并同步刷新实时规范层（`docs/HARDWARE_PROTOCOL_SPEC.md`、`firmware/baselines/manifest.json`、`docs/research/README.md`）。

## 2. 固件工具链与 `uv` 仿真环境铁律

- **单一真相源消费**：`firmware/baselines/manifest.json` 是版本 SHA-256、15 个 `codeCaves`（含完整 `M4` `0x01EE80..0x01EFEB` 364 B）、`nvramLayout`、32 处 `patchAnchors` 与 `forbiddenCommands`（`0x3A`/`0xF0`）的唯一机器可读源。Python 工具统一经 `firmware/tools/manifest_loader.py` 加载，Rust `mm3a-fot` 编译期嵌入校验，严禁四处硬编码副本。
- **声明式补丁门禁**：固件补丁统一通过 `firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml` 与 `firmware/tools/build_patch.py` 执行 6 重静态安全门禁（基线 E-10 + SHA-256、禁令拦截、洞位全零无重叠、`expect_bytes` 核验、不可变区零改动、`repack_fot` 回读自检）。
- **`uv` 环境管理**：离线 Unicorn RV32IMC 仿真依赖在根 `pyproject.toml` 声明，优先通过 `uv sync --group sim`（或 `uv venv .venv && uv pip install --python .venv/bin/python unicorn capstone`）安装至 gitignored `.venv/`；`scripts/verify.mjs` 自动优先探测 `.venv/bin/python` 激活 5/5 仿真强门禁。

## 3. 官方固件更新持续迭代铁律

当水月雨官方发布新版 MM3A 固件或更新官方目录资源时，严格按 `firmware/baselines/UPSTREAM_UPDATE_SOP.md` 闭环执行：

1. **线上探测**：执行 `make firmware-upstream-check` 巡检全部 6 个官方端点（退出码 `0`=无更新、`10`=发现新版本或同 UUID 原地替换、`2`=核心端点空集或网络异常）。
2. **二进制隔离**：下载的官方 `.fot` 仅放入本地 gitignored 目录 `firmware/assets/official/`（或 `MM3A_OFFICIAL_FW_DIR`），**严禁**提交任何 `.fot`/`.bin`/`.elf` 到 Git。
3. **真伪门禁（E-10）**：新文件必须先通过 `mm3a_fot_tool.py inspect`、`mm3a-cli fot inspect --json` 与 `scripts/verify_fot_interop.py` 跨语言互验，异常条目必须写入 `manifest.json` 的 `rejectedFirmwareEntries`。
4. **分区与洞位初筛**：执行 `python3 firmware/tools/check_upstream_firmware.py --diff-fot <旧基线.fot> <新版.fot>`；若 `boot_loader`、`boot_header` 或 `region_table` 布局发生变动会触发高危阻断退出码 **`20`**，须立即人工审计切勿盲迁。
5. **文档与仿真门禁**：追加差分报告 → 更新 `manifest.json` 与 `docs/HARDWARE_PROTOCOL_SPEC.md` → 校验 Profile 与锚点 → 通过 `mm3a_unicorn_verify.py --require-firmware` + `make verify` 全绿。
6. **跨层联动**：若新版官方固件修复了历史 Bug（例如 Flash 磨损或 UAC 音量）或新增原厂指令，必须同步走 OpenSpec 变更更新 `crates/` 能力矩阵与 `apps/studio` UI，避免遗留过时限制。

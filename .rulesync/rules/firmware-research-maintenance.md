---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "MM3A 逆向知识库检索策略与官方固件持续跟进维护规程"
globs: ["docs/research/**", "docs/HARDWARE_PROTOCOL_SPEC.md", "firmware/**", "pyproject.toml"]
---

# 逆向知识库与固件维护规程

## 1. 分层检索（禁全目录盲读）

1. 先读 `docs/HARDWARE_PROTOCOL_SPEC.md` 与 `firmware/baselines/manifest.json`；仅查反汇编/寄存器/ADR/仿真细节时经 `docs/research/README.md` 定向读单份 `reports/01..11`。
2. `reports/01..11` 只追加不篡改；官方发新版时追加差分报告（如 `12-firmware-1.2.6-diff.md`）并刷新实时规范层。

## 2. 工具链、双盲对抗与跨层真字节闭环

- **唯一源与 6 重门禁**：`manifest.json` 经 `firmware/tools/manifest_loader.py` 与 `mm3a-fot` 编译期嵌入消费（禁硬编码副本）；补丁经 `firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml` + `build_patch.py` 过 6 重静态门禁（E-10+SHA-256、禁令、洞位全零无重叠、`expect_bytes`、不可变区零改动、`repack_fot` 回读）。
- **双盲对抗审计与真字节闭环**：新增固件钩子/洞位/指令须经独立反汇编与 Unicorn 边界故障注入（寄存器活性与 `sp`/`s0..s11` ABI、洞位零引用与档位隔离、`C3` PC 隔离、NVRAM 损坏零写回、I2C 多阶段 NACK 总线释放、状态重初始化一致性、边界笛卡尔积与畸形帧压测）；涉线协议或 NVRAM 结构体必过 **Rust `mm3a-protocol` 真实编码 → Unicorn 编译 `.fot` → Rust 解码** 与 `scripts/verify_fot_interop.py`。
- **`uv` 仿真**：`uv sync --group sim` 安装 `.venv/`，`scripts/verify.mjs` 自动用 `.venv/bin/python` 跑 6/6 Unicorn 门禁。

## 3. 官方固件更新闭环

按 `firmware/baselines/UPSTREAM_UPDATE_SOP.md`：运行 `make firmware-upstream-check`（退出码 `0`=无更新、`10`=新版/原地替换、`2`=异常）；`check_upstream_firmware.py --diff-fot` 检出 `boot_loader`/`boot_header`/`region_table` 变动触发高危阻断 **`20`**（须人工审计）。官方 `.fot` 仅放 gitignored `firmware/assets/official/`（或 `MM3A_OFFICIAL_FW_DIR`），过 E-10 互验（异常入 `rejectedFirmwareEntries`），更新报告/清单/Profile 并过 `mm3a_unicorn_verify.py --require-firmware` + `make verify` 与 OpenSpec 联动。

# Tasks

## 1. OpenSpec 提案与权威文档同步

- [x] 1.1 起草 `openspec/changes/unlock-18band-peq/` 四件套（`proposal.md`、`design.md`、`tasks.md`、`specs/peq-18band/spec.md`）
- [x] 1.2 同步更新 `docs/HARDWARE_PROTOCOL_SPEC.md`、`docs/FEATURE_TREE.md`、`docs/ROADMAP.md` 与 `.rulesync/rules/openspec-workflow.md`（并运行 `make sync && make check` 保持 `AGENTS.md <= 6,500 B`）
- [x] 1.3 运行 `make spec-validate` 确认全部 OpenSpec 校验通过

## 2. 固件 SSOT、洞位台账与 `mm3a-fot` 编译期校验

- [x] 2.1 更新 `firmware/baselines/manifest.json`：登记 `R2`/`C16`/`C17`（总洞位 `22 → 25`）、`nvramLayoutPeqExt`（Page 8 `0x840..0x88B`, `76 B`, `0x4550`）与 9 处 18 段 PEQ 精确 `patchAnchors`
- [x] 2.2 更新 `crates/mm3a-fot/src/{layout,manifest}.rs` 与 `firmware/tools/manifest_loader.py`，强制校验 25 洞与 `nvramLayoutPeqExt` 不变量并通过 `cargo test -p mm3a-fot --all-features`

## 3. RV32IMC 18 段 PEQ 固件补丁（仅 `v2-full` / `v2-debug`）

- [x] 3.1 新增 `firmware/patches/src/module_peq_18band.S` 并更新 `v2_layout.ld`、`stock_125_symbols.ld`、`v2_common.inc`、`module_b_core.S`、`module_b_hid.S`、`module_c_gaia_f31.S`、`module_c_guard_v2.S`、`v2-{full,debug}.toml` 与 `build_patch.py`
- [x] 3.2 验证 `0x10026746` `s11` 重定向与 `0x10026918` `Off` 单位传递安全护栏、NVRAM Page 8 `0x840` 冷启/保存、USB `HID 0x09` (`0..=17`)、BLE `F5 0x0A05/0x0A06`、`F31 op 0x10`、Guard v2 及能力位上报，确保 `v2-lite` 零改动且 6 重静态门禁全绿

## 4. Unicorn 仿真器升级与 Check 7 双盲对抗验收

- [x] 4.1 升级 `firmware/tools/mm3a_unicorn_verify.py` `RV32Emulator` ROM 桩与 Bluetrum 自定义指令解码，新增 Check 7 全量 18 段 PEQ 对抗验证并更新 `firmware/tools/test_firmware_tools.py`
- [x] 4.2 全量通过离线工具单测、Unicorn `--require-firmware`（含 Check 7）、`mm3a-fot` 测试与 Clippy 及 `make verify`（9/9 全绿）

## 5. 后续 Rust 全栈、Studio UI 与真机归档关口

- [x] 5.1 落地 Rust 协议/控制器/Daemon/CLI/Tauri IPC 的 18 段能力自适应与 `gaia.rs` 7 B 字节序修复及跨层真字节互验
- [x] 5.2 落地 Studio Pro PEQ 18 段调音台、MM3A 段数预设与零溢出几何门禁
- [x] 5.3 完成真机实测验收并归档本 OpenSpec 变更（`W97` `ac10e9d` 实体 USB-C `mm3a-cli` 18 段 PEQ 临时写入 → 真实回读 → 恢复原态逐位校验通过，配合 `W78B` `v2-full`/`v2-debug` 真机 OTA 与 `W90` 纯蓝牙回归通过；Windows / Linux / iOS 实体真机待社区签收）

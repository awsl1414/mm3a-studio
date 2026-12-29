# magic-numbers-and-constants Specification

## Purpose

定义全仓（Rust crates、Tauri 宿主、Svelte 5 前端与 Python 固件工具链）的具名常量单一真相源规范，消除协议字节、容器偏移、硬件/声学边界与时序/UI 阈值的魔术数字与跨层重复副本，并规范 `uv` 固件仿真门禁接入。

## Requirements

### Requirement: Rust 协议与容器常量单一真相源

`mm3a-protocol::constants` MUST 作为协议帧头/长度、声学与硬件边界（PEQ、主音量、`PRE_GAIN`、L/R 平衡、休眠、定时关机、提示音、LED、VU、快照魔数、采样率码、内部 Mode、定点缩放与 BLE/OTA 帧头）的唯一权威来源；`mm3a-fot::layout` MUST 作为 `.fot`/Boot/RegionTable/InfoBlock/XRES 内部偏移与乘数的唯一权威来源；下游 crates（`mm3a-community`、`mm3a-transport`、`mm3a-core`、`mm3a-cli`、`src-tauri`）MUST 复用而非重复硬编码上述常量。

#### Scenario: 下游 crate 零重复定义协议物理边界

- **WHEN** 审查 `mm3a-community/src/sanitizer.rs`、`mm3a-protocol/src/{gaia,types,dsp}.rs`、`mm3a-transport/src/mock.rs` 与 `mm3a-cli/src/synthetic_fot.rs`
- **THEN** 所有 PEQ/音量/休眠/NVRAM 标志/FOT 偏移与协议字节码 MUST 引用 `mm3a-protocol` 或 `mm3a-fot` 的具名常量，零重复字面量

### Requirement: 前端与 Python 工具链阈值常量收口

前端组件与 Store MUST 统一从 `apps/studio/src/lib/constants.ts`（及模块顶部语义常量）消费 PEQ、L/R 平衡、LED、休眠、节流、VU、头像大小上限与 FOT 预检偏移常量；Python 固件工具链 MUST 从 `firmware/tools/manifest_loader.py` 及各脚本顶部常量消费扇区大小、XIP 基址、容器偏移、LFSR 多项式与协议码。

#### Scenario: 全仓具名常量化保持零行为回归

- **WHEN** 完成 Rust、TypeScript 与 Python 魔术数字收口并执行 `make verify`
- **THEN** 全部 Rust/Vitest/Python 单元测试、跨语言 `.fot`/`v2_cfg_t` 互验与生产构建 MUST 全部通过且行为完全等价

### Requirement: `uv` 固件仿真环境标准化与自动门禁激活

项目根目录 MUST 通过 `pyproject.toml` 声明固件离线仿真可选依赖（`unicorn`、`capstone`），且 `scripts/verify.mjs` MUST 优先探测本地 `.venv/bin/python` 运行固件校验与 `mm3a_unicorn_verify.py --require-firmware`。

#### Scenario: 本地具备 `.venv` 与官方固件时自动跑满 Unicorn 5/5 门禁

- **WHEN** 本地存在由 `uv` 创建且安装 `unicorn`/`capstone` 的 `.venv` 及官方 `MM3A-1.2.5.fot` 并执行 `make verify`
- **THEN** `scripts/verify.mjs` MUST 自动使用 `.venv/bin/python` 执行 `mm3a_unicorn_verify.py --require-firmware` 且 5/5 仿真检查全部通过

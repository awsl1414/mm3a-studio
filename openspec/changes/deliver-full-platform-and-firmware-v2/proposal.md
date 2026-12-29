# Proposal: 全平台功能交付与统一自定义固件 v2/v2.1 演进

## Why

`mm3a-studio` 已在 M0 基线（`0e68163`）完成 Monorepo 治理、核心纯协议层、`.fot` 校验与 sans-I/O `BLE FF15` 状态机、对象安全传输抽象、社区 API 骨架及桌面双窗口原型。为了将仓库从底座能力完整推进至面向用户的全 5 端生产可用工作台与统一自定义固件 `v2`/`v2.1`，需要在下游多路并行开发启动前，一次性锁定权威 OpenSpec 行为规格、跨进程 Daemon RPC 契约与 `mm3a-daemon` Workspace 骨架，消除接口歧义并严格守住硬件安全与显式非目标红线。

## What Changes

本变更按四个递进波次规划全项目 M1–M3 交付范围，所有代码与仿真工作在离线环境 100% 闭环验证，实体音箱硬件测试通过显式 Phase 0/1/2 真机关口独立推进：

- **M1-W0（架构立项、契约冻结与守护进程骨架 — 本阶段）**：
  - 确立 `deliver-full-platform-and-firmware-v2` OpenSpec 四件套（本提案、零歧义 `design.md`、4 份能力 Delta Spec 与分层 `tasks.md`）。
  - 向后兼容扩展 `api/daemon-rpc/rpc.schema.json`（`schemaVersion: "1.0.0"`），补齐 `daemon.ping`/`daemon.status`、`v2.1` 遥测与声学/蓝牙控制、`peq.*` AutoEQ 与 APO/REW、OTA 状态与受控调试台方法。
  - 在 Rust Workspace 中预先挂载 `crates/mm3a-daemon` 最小可编译、零新外部依赖骨架（`lib.rs` + `main.rs`），供下游并行工位直接扩充而无需改动根 `Cargo.toml`。
- **M1-W1（固件 `v2`/`v2.1` 汇编工程、核心协议/真实传输与守护进程并行交付）**：
  - **固件轨**：基于 `clang --target=riscv32 -march=rv32imc -mabi=ilp32` + `llvm-mc`/`ld.lld`/`llvm-objcopy` 实现 `v2-lite` / `v2-full` / `v2-debug` + `v2.1` 扩展（`HID 0x3B/0x3C/0x3D`）与可选 `XRES` 静音包，接入 `build_patch.py` 6 重静态安全门禁，补齐 Unicorn Case `U-01..U-06` 与 `stock 1.2.5 → v2-full → stock 1.2.5` 1,674 块双槽往返验证。
  - **核心库轨**：扩展 `mm3a-protocol`（`v2.1` 协议帧、8 段 AutoEQ 求解器、Equalizer APO/REW 双向解析与序列化）、`mm3a-fot`（纯 Rust 离线 `.fot` 补丁构建引擎）、`mm3a-transport`（`NativeHidTransport` 真实 `hidapi` 与 `NativeBleTransport` 真实 `btleplug` 两级 Fail-Closed 身份门控）。
  - **后端服务轨**：完善 `mm3a-daemon`（Unix Domain Socket / Windows Named Pipe NDJSON RPC 单拥有者服务与事件广播）、`mm3a-core`（全业务命令、热插拔发现、场景自动触发引擎、蓝牙一拖二 Labs + LDAC 互斥与受控 `ACM8625S` I2C 护栏）、`mm3a-community`（安全凭据存储抽象 `CredentialStore`）。
- **M1-W2（CLI 全命令树与跨进程守护进程联调）**：
  - 完善 `mm3a-cli` 全能力子命令树（`device`/`peq`/`fot`/`community`/`daemon`），打通 `DirectBackend`、`DaemonRpcBackend` 与 `MockBackend`，严格对齐 `api/cli-json/` `1.0.0` 信封与 11 个稳定错误码。
- **M2（`apps/studio` 桌面双窗口全功能与安全向导闭环）**：
  - `src-tauri` 真实挂载 `Mm3aController` / `DaemonRpcBackend`（生产默认保守 `connected: false` + `Stock125` fail-closed，开发预览显式隔离），扩展 `StudioSnapshotDto` 与双向契约夹具测试。
  - 前端 Svelte 5 完成双语全功能视图：房间校准 AutoEQ 与 APO/REW 互通、水月雨社区账号登录与互动、一键安全 BLE `FF15` OTA 离线构建/进度/≥ 5 s 保连/回滚向导、免拆机调试台、一拖二 Labs 互斥门控、`HID 0x05` 二次危险确认、双主题与隐藏彩蛋。
- **M3（全 5 平台打包、系统集成与真机验证 SOP）**：
  - 落地 Linux `udev` 规则与 Wayland 快捷键接入、macOS 非沙盒 entitlements 与签名配置、Windows 打包与 WASAPI 祖先匹配、Android（BLE + USB OTG HID）与 iOS（纯 BLE GATT，零 MFi）Tauri Mobile 配置。
  - 交付实体 MM3A 音箱 Phase 0 / Phase 1 / Phase 2 真机物理验证 SOP 与回滚核验表。

## Capabilities

### New Capabilities

- `firmware-v2-patches`: 统一自定义固件 `v2-lite`/`v2-full`/`v2-debug`、`v2.1` 协议扩展（`HID 0x3B/0x3C/0x3D`）、可选 `XRES` 静音包编译注入与 Unicorn Case `U-01..U-06` + 双槽往返离线验证规范。
- `native-transport-and-autoeq`: 协议层 `v2.1` 精确编解码、8 段安全 AutoEQ 求解器、Equalizer APO/REW 双向文本解析/序列化、纯 Rust 离线 `.fot` 补丁构建引擎以及真实 `hidapi`/`btleplug` 跨平台传输与两级 Fail-Closed 身份门控规范。
- `daemon-and-automation`: 本地单拥有者守护进程（`mm3a-daemon` UDS/Named Pipe NDJSON JSON-RPC 2.0 服务）、场景自动触发与热插拔发现引擎、蓝牙一拖二 Labs 互斥护栏、受控 `ACM8625S` I2C 调试护栏、安全凭据存储（`CredentialStore`）与 `mm3a-cli` 全能力子命令树规范。
- `studio-full-experience-and-packaging`: `apps/studio` 生产态真实控制器挂载、全功能双语工作台视图（房间校准、社区互动、安全 BLE `FF15` OTA 与回滚、免拆机调试台）、全 5 平台（macOS/Windows/Linux/Android/iOS）打包与真机 Phase 0/1/2 验证 SOP 规范。

### Modified Capabilities

<!-- 既有 7 大主规格（openspec/specs/*）保持向后兼容，不引入破坏性需求修改。 -->

## Non-Goals

以下事项经技术审计与硬件安全评估**明确排除出本变更范围**，严禁混入任何设计、契约、固件 Profile 或业务代码：

1. **18–26 段非对称分箱体 PEQ**：不修改 `0x10093088` 占位表、不挂载 HiFi4 `ch=4/5` 或占用 NVRAM Page 2/4；统一使用 8 段 PEQ + `0.05 dB` 双箱平衡。
2. **夜间模式 3 段动态压缩（MB-DRC）**：不接入 HiFi4 `0xE003` 或 `ACM8625S` `P05:4C/74/9C` 实时压缩调度。
3. **3 ms 热切混音器**：声道互换统一沿用原厂 `0x1001D6DA` 安全重初始化路径，禁止未经真机正弦波验证的无静音热写 `P04:0x20..0x2F`。
4. **有线 USB 刷机（`MSC 0xF0` / `HID 0x3A`）**：单 Bank `XCOD` 存在未锁定 XIP iCache 驱逐硬砖风险（勘误 E-15），在全部 Profile（含 `v2-debug`）、协议层、RPC 与 UI 中永久封锁。
5. **原厂 `1.2.5` 高频 `HID 0x23` 音量拖动**：严格守住 ADR-002 / E-06 保护不可更换 SPI NOR Flash，不提供任何绕过或“忽略磨损”开关。
6. **LHDC / LC3 / aptX / UAC 2.0 伪支持**：严格对齐勘误 E-04 / E-05，仅呈现真实 Sony LDAC 与 UAC 1.0 24-bit/96 kHz 能力。
7. **伪造实体真机实测结果**：本变更离线环境 100% 完成编译、静态门禁、Unicorn 仿真、跨语言互验、Rust/Web 单测与 5 端构建配置；涉及物理硬件声学表现、真实 RF 断连、USB 枚举与一拖二并发压测的条目必须经实体 MM3A 音箱按 Phase 0/1/2 SOP 逐项验收，绝不以仿真替代真机签收。

## Impact

- **契约与规格**：新增 `openspec/changes/deliver-full-platform-and-firmware-v2/` 四件套；向后兼容扩展 `api/daemon-rpc/rpc.schema.json`。
- **Rust Workspace**：新增成员 `crates/mm3a-daemon`（零新第三方外部依赖）；后续 M1-W1/W2 依次扩展 `mm3a-protocol`、`mm3a-fot`、`mm3a-transport`、`mm3a-core`、`mm3a-community`、`mm3a-cli`。
- **固件工具链**：后续 M1-W1 在 `firmware/` 新增 RV32IMC `.S` 汇编源码、构建脚本联动、Profile 完整补丁与 Unicorn Case `U-01..U-06` + 双槽往返测试。
- **前端与打包**：后续 M2/M3 扩展 `apps/studio`（`src-tauri` 与 `src/`）、平台权限/打包配置与真机验证文档。
- **治理与验证**：不修改 `.rulesync/`（沿用现有规则与 `make sync` 产物）；全阶段严格以 `make verify`（含 `spec-validate`、`api-validate`、Rust 全/无特性、Web Biome/Check/Vitest/Build、Firmware/Unicorn 与 Python↔Rust 互验）为统一门禁。

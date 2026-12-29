# Proposal: 全基座加固、单一真相源对齐与可扩展架构演进

## Why

全仓架构与逆向证据复核发现，当前 `mm3a-studio` 在协议真相源、传输层可扩展性、单拥有者并发控制、Tauri/Svelte 前后端 DTO 一致性、API-First 契约落盘以及固件补丁验证闭环方面存在多项 P0/P1 隐患：例如 `BLE GAIA F5` (`0x0A06`) 与 `BLE FF15 OTA` 线协议存在字节级偏差、传输 Trait 非对象安全导致无法支持多设备热插拔、`src-tauri` 维护了与 `mm3a-protocol` 脱节的平行状态模型、`api/` 契约目录尚未落盘、固件代码洞与锚点散落在多处脚本且存在字节边界偏差。趁尚处于全平台正式功能扩展前夜，必须一次性确立权威规格、API-First 契约与机器可读固件真相源，消除跨层漂移并为 5 端演进打牢可并行协作的底座。

## What Changes

- **确立三域唯一真相源（SSOT）**：
  - 协议、双轨能力模型与内部 DTO 以 `crates/mm3a-protocol` 为唯一权威，消除 `apps/studio/src-tauri` 平行定义；
  - 外部与跨进程边界在 `api/{moondrop-community,cli-json,daemon-rpc}/` 落地 OpenAPI 3.1 / JSON Schema Draft 2020-12 契约；
  - 固件基线、15 个代码洞、`v2_cfg_t` NVRAM 布局、关键 Hook 锚点与禁用指令统一收口至 `firmware/baselines/manifest.json`，并与 `docs/HARDWARE_PROTOCOL_SPEC.md` 精确对齐。
- **加固 Rust 协议、`.fot`、传输与核心控制器（BREAKING）**：
  - `mm3a-protocol` 修复 `GAIA F5` (`0x0A06`)（含 `pregain_be16` 与 `XCOD+0x97AFC` 滤波器映射表）、解除下行 TX/RFCOMM 20 B 误限、硬封锁 `HID 0x3A` 与原始 `HID 0x05` 旁路、补全 `v2_cfg_t`（16 B + CRC-8/SMBUS）与 `HID 0x26 page=1`/`0x29`/`F31` 解码、清除生产 `.expect()`；
  - `mm3a-fot` 下沉 sans-I/O `BLE FF15 OTA` 线协议状态机（精准对齐 Auth 无回复、`91 00 01`、14 B Start 回复、`seq` 从 `2` 起算与续片递增），统一消费 `manifest.json`；
  - `mm3a-transport` 将 `HidTransport`/`BleTransport` 改造为对象安全 Trait（支持 `Arc<dyn ...>`），新增统一 `GaiaTransport`（BLE + RFCOMM）与 `negotiated_mtu()`，拆分两级 USB Fail-Closed 身份门控并补齐 `verify_ble_fail_closed`；
  - `mm3a-core` 引入单拥有者异步串行队列、I/O 路径强制 `ActivationFence` 校验、完整 `ControllerTiming`、纯 BLE 能力探测（支持 iOS）、WebHID 串包显式报错、写后对账、`apply_peq_bands` 强防磨损与异常自动恢复 `-128.0 dB`、异步 OTA 驱动（含 `watch` 进度流、不可取消 ≥ 5 s 保连、GAIA `CORE` 核验与交流电/`fsync` 回执）；
  - 收窄根 `Cargo.toml` 默认依赖特性（`tokio` 默认仅 `sync,time`，`reqwest` 锁定 `rustls` 并置于 `client` feature，`mock`/`schemars`/`test-utils` 均 feature-gated）。
- **落地外部与跨进程 API-First 契约及 CLI/社区加固**：
  - 在 `api/` 下落盘 `moondrop-community` OpenAPI 3.1、`cli-json` 稳定信封与错误码 Schema、`daemon-rpc` 跨进程 JSON-RPC 契约；
  - `mm3a-cli` 统一经 `DeviceBackend` 抽象与 `api/cli-json/` 稳定信封输出，所有错误码与退出码确定性映射。
- **重构 Tauri 2 + Svelte 5 双窗口与全 5 端应用**：
  - `src-tauri` 直接复用 `mm3a-protocol`/`mm3a-core`/`mm3a-fot`，统一输出含 `revision: u64`、`capabilities: DeviceCapabilities`、`platform: PlatformCapabilities` 与结构化 `CommandError` 的强类型 DTO；
  - 修复前端 `$effect` 隐式追踪 `theme`、改为先订阅事件再拉快照、补齐 `main` 窗口 `CloseRequested` 隐藏兜底、托盘 `Focused(false)` 防抖、`FirmwareView` 安全刷机清单（全默认未勾选 + 拔 USB-C + 保连 ≥ 5 s）、原厂 Flash 磨损滑块硬锁止、CSP 与最小权限、`tray-icon` 桌面条件编译、拆分 `studio.svelte.ts` 为多 Store + Dev/Prod Transport DI、全主题语义变量化与移动端安全区适配。
- **建立声明式固件补丁工程与多层次验证金字塔**：
  - 引入 `firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml` 声明式补丁编排与 `build_patch.py` 静态门禁；
  - 补全 `mm3a_unicorn_verify.py` 的 `0x16000..0x17FFF` RAM 映射与 `--patched-fot`/`--require-firmware` 开关；加固 `check_upstream_firmware.py`；
  - 升级 `scripts/verify.mjs` 纳入 `--all-features`、前端 Vitest、Rust↔TS DTO 契约夹具测试、条件 Unicorn 与 Python↔Rust `.fot` 互验；CI 补齐 macOS/Windows 构建与测试矩阵。

## Non-Goals

以下事项经硬件安全审计与产品边界确认属于**显式非目标（Out of Scope）**，未经用户重新显式授权严禁引入本次或后续实现：

1. **18–26 段非对称分箱体 PEQ**（继续坚持 8 段对称 PEQ + 双箱 `0.05 dB` 平衡）；
2. **夜间模式 3 段动态压缩（MB-DRC）**；
3. **3 ms 热切混音器**（稳定版统一沿用原厂 `0x1001D6DA` 分频安全重初始化路径）；
4. **有线 USB 刷机（`MSC 0xF0` / `HID 0x3A`）**：单 Bank `XCOD` + 仅 `2.5 KiB` `lock_code_fota` 存在不可逆硬砖风险，永久封锁；
5. **原厂 `1.2.5` 上开放高频 `HID 0x23` (`PRE_GAIN`) 音量拖动或媒体键连按**（保护不可更换的内置 SPI NOR Flash，ADR-002 / E-06）；
6. **LHDC / LC3 / aptX 或 UAC 2.0 伪支持**（硬件实证为 Sony LDAC `0x012D:0x00AA` 与 UAC 1.0 24-bit/96 kHz，E-04 / E-05）。

## 4 阶段重构路线总览

1. **Phase 1 — 真相源与契约基座（Batch 0）**：落盘本 OpenSpec 变更四件套、`api/{moondrop-community,cli-json,daemon-rpc}/` 契约、修正 `docs/HARDWARE_PROTOCOL_SPEC.md` 与升格 `firmware/baselines/manifest.json`。
2. **Phase 2 — Rust 核心与固件工具链并行加固（Batch 1）**：并行重构 `mm3a-protocol`、`mm3a-fot`、`mm3a-transport`、`mm3a-core`、`mm3a-community` 与 `firmware/`（声明式补丁、`build_patch.py`、Unicorn 回归与上游校验加固）。
3. **Phase 3 — 全 5 端应用、CLI 与守护进程边界对齐（Batch 2）**：重构 `apps/studio`（`src-tauri` 消除平行 DTO + Svelte 5 多 Store/DI/安全清单/双窗口稳定性）与 `mm3a-cli`（`DeviceBackend` + `api/cli-json/` 稳定信封）。
4. **Phase 4 — 多层次验证金字塔与全平台 CI 闭环（Batch 3）**：落地 `scripts/verify.mjs` 全量门禁（Rust `--all-features`、Vitest、Rust↔TS DTO 夹具互验、Python↔Rust `.fot` 互验、条件 Unicorn）与 Linux/macOS/Windows CI 矩阵，并通过全绿 `make verify`。

## Capabilities

### New Capabilities

- `protocol-and-safety`: 定义 MM3A 协议编解码（HID `0x4B`、BLE/RFCOMM GAIA、`v2_cfg_t` NVRAM、`1/60 dB` 量化）、硬件安全红线（禁 `0x3A`/`0xF0`、禁原始 `0x05` 旁路、原厂 Flash 磨损防护）以及 `.fot` 容器验证与 sans-I/O BLE `FF15` OTA 状态机行为。
- `transport-and-core`: 定义对象安全跨平台传输（`HidTransport`/`BleTransport`/`GaiaTransport`）、两级 USB 与 BLE Fail-Closed 物理身份门控、单拥有者异步串行队列、`ActivationFence` 代际围栏、双轨/纯 BLE 能力探测、安全 PEQ 防爆音写入与异步 OTA 驱动行为。
- `community-and-cli-contracts`: 定义水月雨官方社区（MOONDROP Hub）多区域 REST API 契约、Token 安全刷新与误标固件拦截，以及 `mm3a-cli --json` 稳定输出信封、错误码与本地单拥有者守护进程 JSON-RPC 契约。
- `studio-desktop-mobile`: 定义 Tauri 2 双窗口（`main` / `popover`）与 Android/iOS 移动端的 Rust 单一 DTO 契约、Svelte 5 多 Store 与 DI 架构、防错 OTA 安全清单、原厂 Flash 滑块锁止、最小权限 CSP、全主题语义变量化与移动端安全区适配行为。
- `firmware-ssot-and-verification`: 定义以 `firmware/baselines/manifest.json` 为核心的机器可读固件真相源、声明式补丁配置编排、静态构建门禁、Unicorn RV32IMC 离线仿真回归与全仓跨语言验证金字塔行为。

### Modified Capabilities

（当前 `openspec/specs/` 尚无已归档主规格，本次变更全部以新建能力规格形式沉淀。）

## Impact

- **规格与文档**：`openspec/changes/harden-foundation-ssot-extensibility/**`、`docs/HARDWARE_PROTOCOL_SPEC.md`、`firmware/baselines/manifest.json`。
- **API 契约**：`api/moondrop-community/`、`api/cli-json/`、`api/daemon-rpc/`。
- **Rust Workspace**：`Cargo.toml`、`crates/{mm3a-protocol,mm3a-fot,mm3a-transport,mm3a-community,mm3a-core,mm3a-cli}/`。
- **Tauri 2 & 前端**：`apps/studio/src-tauri/`、`apps/studio/src/`。
- **固件工程与验证基建**：`firmware/patches/profiles/`、`firmware/tools/`、`scripts/verify.mjs`、`.github/workflows/ci.yml`。
- **治理同步说明**：本次架构加固未修改 `.rulesync/` 规则源；若后续阶段调整规则或命令，须同步修改 `.rulesync/` 并执行 `make sync`。

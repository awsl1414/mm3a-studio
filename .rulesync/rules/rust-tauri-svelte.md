---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "Rust Edition 2024 + Tauri 2 + Svelte 5 + Tailwind v4 + Biome 工程规范"
globs: ["Cargo.toml", "crates/**", "apps/**", "biome.json"]
---

# Rust、Tauri 2 与 Svelte 5 工程规范

## 1. Rust Workspace（Edition 2024）

- **分层边界**：
  - `mm3a-protocol`：纯协议与 DSP 数学层（**零 I/O**），唯一承载 HID `0x4B`、BLE GAIA `F0..F31`、NVRAM `v2_cfg_t`（CRC-8/SMBUS）、`Q8.8 ↔ 1/60 dB`、24 B 快照、RBJ Biquad 与全部硬件/声学物理常量。
  - `mm3a-fot`：`.fot` 容器解析/校验/重打包、嵌入校验 `manifest.json`、容器偏移布局常量（`layout.rs`）与零 I/O `BleFf15OtaMachine` 状态机。
  - `mm3a-transport`：跨平台对象安全传输抽象（`HidTransport` / `BleTransport` / `GaiaTransport`，均须可 `Arc<dyn ...>`，禁止用 RPITIT 锁死多设备/热插拔/Daemon 托管）与两级 Fail-Closed 物理/BLE 身份门控（`identity() == None` 必拒）。
  - `mm3a-community`：水月雨官方社区 OpenAPI 3.1 客户端（四区域矩阵、`rustls` + 可选 `client` feature、300 s 提前自动刷新并发 CAS、全凭据结构脱敏 `Debug`、本地 PEQ 安全钳位与 E-10 误标过滤）。
  - `mm3a-core`：非泛型单拥有者串行队列 `Mm3aController`、全 I/O `ActivationFence` 强检、USB/纯 BLE 双轨探测、写后对账、持久化偏好模型（含 `StudioLocale`）与异步 OTA 驱动（`watch` 进度流 + 不可取消 ≥5 s 保连守卫）。
  - `mm3a-cli`：命令行客户端（全局 `--json` 对齐 `api/cli-json/` `1.0.0` 信封与 11 个稳定错误码/退出码，通过 `DeviceBackend` 兼容直连、`mm3a-daemon` RPC 与 Mock）。
- **特性收窄与代码质量**：
  - 根 `Cargo.toml` 强制 `unsafe_code = "forbid"` 与 `clippy::pedantic = "warn"`；`tokio` 默认仅开 `["sync", "time"]`，`reqwest` 锁 `rustls` 并归入可选 `client` feature，`mock`/`schemars`/`test-utils` 均须 feature-gated。
  - 每次改动须通过 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、4 核心 crate `--no-default-features` 编译及 `cargo test --workspace --all-features`。
  - **生产代码零 Panic / 零吞错**：`crates/*/src` 与 `apps/studio/src-tauri/src` 生产路径（剔除 `#[cfg(test)]`）**严禁使用 `unwrap()`、`expect()`、`panic!`**；禁止 `.catch(() => default)` 或字符串匹配错误分类（跨 crate 错误识别必须走强类型枚举/辅助方法）。

## 2. Tauri 2 全 5 平台与内部 IPC

- **内部 IPC 契约**：`apps/studio/src-tauri` 必须直接复用 `mm3a-protocol`、`mm3a-core`、`mm3a-fot` 的权威类型，严禁重写平行状态模型；对外 `StudioSnapshotDto` 必含单调递增 `revision: u64`、`capabilities: DeviceCapabilities`、`platform: PlatformCapabilities`；所有 Command 统一返回结构化 `Result<T, CommandError>`；通过 `studio-contract.fixture.json` 在 Rust 单测与前端 Vitest 双向校验防漂移（**不引入 `tauri-specta` RC**）。
- **双窗口与持久化约束**：
  - 桌面端维护 `main` 与 `popover` 两个窗口，共享同一 Rust 核心状态源与磁盘持久化 `PreferenceStore`（`app_config_dir`），通过 Tauri Event 同步设备快照与视觉/语言偏好；
  - `main` 窗口拦截 `WindowEvent::CloseRequested`（开启最小化到托盘时 `prevent_close()` + `hide()`），`popover` 窗口对 `Focused(false)` 做防抖（180 ms）消除托盘点击竞态；
  - `tray-icon` 及桌面专属插件必须放在 `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]`，避免阻塞移动端编译。
- **安全与平台约束**：
  - `tauri.conf.json` 严禁 `"csp": null`，必须配置无 `unsafe-eval` 的严格 CSP；`capabilities/` 严格遵循最小权限原则，禁止残留未使用的插件或权限。
  - **macOS**：禁用 App Sandbox；使用固定签名证书；订阅休眠/唤醒事件并确保 `deactivate(oldGen)` 幂等。
  - **Linux**：发行包内置 `udev` 规则（`35d8:012e`, `MODE="0660", TAG+="uaccess"`）；Wayland 全局快捷键经 XDG Desktop Portal 或 `mm3a-cli` 接入。
  - **Android / iOS**：复用 `mm3a-protocol`/`mm3a-core`/`mm3a-community`；Android 支持 BLE + USB OTG HID，iOS 仅走纯 BLE GATT（无需 MFi）。

## 3. Svelte 5 + Vite 8 + Tailwind CSS v4 + Vitest + Biome

- **Svelte 5 Runes、多 Store 与 DI**：
  - 统一使用 `$state` / `$state.raw`、`$derived`、`$effect`、`$props` 与 snippet；禁止 `export let`、`$: `、`createEventDispatcher` 或 legacy slot。
  - 前端状态按职责拆分为独立 Store（`device`、`theme`、`ota`、`automation`、`logs`、`i18n`），并通过 `StudioTransport` 注入隔离 `TauriStudioTransport`（生产）与 `MockStudioTransport`（仅 `import.meta.env.DEV` / 测试），**严禁 Mock 代码或调试日志进入生产 `dist` 包**。
  - 初始化必须使用 `onMount`（严禁在 `$effect` 内同步读取主题/偏好导致切换偏好时销毁重建 IPC 监听），且严格**先订阅 Tauri Event 再拉取初始快照**，按单调 `revision` 丢弃乱序旧快照；异步调用必须带完整错误处理，绝不静默丢弃。
  - 控件可用态必须 100% 由 `capabilities.*` 驱动，严禁硬编码固件版本号字符串分支；高频滑块须做节流/松手提交分离。
- **格式化、测试与静态检查**：遵循根目录 `biome.json`（2 空格缩进、行宽 100、单引号），提交前通过 `pnpm exec biome check .`、`pnpm --filter @mm3a/studio check`、`pnpm --filter @mm3a/studio test`（Vitest）与 `pnpm --filter @mm3a/studio build`。
- **注释规范**：只写解释"为什么"、协议约束、踩坑与不变量的注释，禁止过程性或复述函数名的噪音注释。

## 4. 国际化（i18n）与无魔术数字铁律

- **i18n 文案与错误分层**：
  - `apps/studio/src/` 中所有面向用户的展示文案（标题、标签、提示、`aria-label`、安全清单、助教台词与彩蛋）必须统一收口在 `src/lib/i18n/locales/` 强类型字典中，**严禁在组件或 Store 中散落硬编码自然语言文案**；Store 仅保存枚举/ID/结构化错误码，不得缓存预渲染译文。
  - Rust 后端与底层 crates 不内置前端展示文案；Tauri `CommandError` 必须通过稳定 `code` + 结构化 `details.reason` 与上下文参数交由前端本地化渲染；桌面原生托盘菜单与窗口标题必须随 `StudioLocale` 同步刷新。
  - 所有语言包必须通过 `i18n.test.ts` 的全键集合严格对齐、插值函数 arity 一致、英文包零意外残留汉字及双语 OTA 安全红线回归校验。
- **禁止魔术数字（Single Source of Truth）**：
  - 严禁在业务代码、编解码器、容器解析、状态校验或 UI 组件中裸写协议字节码、帧偏移、容器结构偏移、声学/硬件边界、超时/防抖/限流阈值或跨层重复数值。
  - 协议与硬件边界常量唯一归口 `crates/mm3a-protocol/src/constants.rs`，`.fot`/XRES 容器布局常量唯一归口 `crates/mm3a-fot/src/layout.rs`，前端 UI 边界与阈值唯一归口 `apps/studio/src/lib/constants.ts`，Python 固件工具公共常量唯一归口 `firmware/tools/manifest_loader.py`（及各工具顶部具名常量）。

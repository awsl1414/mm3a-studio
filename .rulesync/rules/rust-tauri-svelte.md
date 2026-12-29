---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "Rust Edition 2024 + Tauri 2 + Svelte 5 + Tailwind v4 + Biome 工程规范"
globs: ["Cargo.toml", "crates/**", "apps/**", "biome.json"]
---

# Rust、Tauri 2 与 Svelte 5 工程规范

## 1. Rust Workspace（Edition 2024）

- **分层边界**：
  - `mm3a-protocol`：纯协议与 DSP 数学层（**零 I/O**），承载 HID `0x4B`、BLE GAIA `F0/F5/F14/F16/F23/F24/F30/F31`、`Q8.8 ↔ 1/60 dB`、24 B 快照、RBJ Biquad 与 AutoEQ。
  - `mm3a-fot`：`.fot` 容器解析/校验/补丁/重打包与 BLE `FF15` 安全刷机状态机。
  - `mm3a-transport`：跨平台 HID/BLE/RFCOMM 传输抽象与 Fail-Closed 物理 USB 祖先身份门控。
  - `mm3a-community`：水月雨官方社区 API 客户端（依据 `docs/MOONDROP_COMMUNITY_API.md` 与 `api/` 契约）。
  - `mm3a-core`：设备能力位图、状态协调、单拥有者串行队列、代际围栏（`ActivationFence`）、持久化偏好与自动触发器。
  - `mm3a-cli`：命令行客户端（面向脚本与 Wayland/Raycast/Alfred/Stream Deck 的稳定 `--json` 契约）。
- **代码质量**：
  - 每次改动须通过 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace`。
  - 错误类型使用强类型枚举（`thiserror`），禁止在协议与硬件层用 `unwrap()` / `expect()` 静默崩溃；禁止吞掉设备通信错误（严禁类似 `moondrop-mm3a-tuner` 的 `.catch(() => default)` 模式）。
  - 关键协议编解码、校验和、CRC-8/CRC-16、LFSR、`1/60 dB` 量化容差与 OTA 状态机必须配离线确定性单元测试。

## 2. Tauri 2 全 5 平台与内部 IPC

- **内部 IPC 契约**：Tauri 2 Command 与 Event 以 **Rust 强类型 DTO 为唯一真相源**（`serde::{Serialize, Deserialize}`），手动保持前端 TypeScript 类型与 Rust DTO 严格一致；**不引入 `tauri-specta` RC**。
- **双窗口职责**：桌面端仅维护 `main`（主控台）与 `popover`（托盘快捷浮窗）两个窗口，共享同一 Rust 核心状态源，通过 Tauri Event 同步设备快照与连接态。
- **平台安全约束**：
  - **macOS**：禁用 App Sandbox（否则 IOKit HID/BLE 受阻）；使用固定签名证书（禁用 ad-hoc，防止 TCC `cdhash` 失效）；订阅休眠/唤醒事件并确保 `deactivate(oldGen)` 幂等。
  - **Linux**：发行包内置 `udev` 规则（`35d8:012e`, `MODE="0660", TAG+="uaccess"`）；Wayland 全局快捷键经 XDG Desktop Portal 或 `mm3a-cli` 接入。
  - **Android / iOS**：通过能力隔离复用 `mm3a-protocol`/`mm3a-core`/`mm3a-community`；Android 支持 BLE + USB OTG HID，iOS 仅走 BLE GATT（无需 MFi）。

## 3. Svelte 5 + Vite 8 + Tailwind CSS v4 + Biome

- **Svelte 5 Runes 优先**：新组件统一使用 `$state`、`$derived`、`$effect`、`$props` 与 snippet；禁止沿用已弃用的 `export let`、`$: ` 反应式语句、`createEventDispatcher` 或 legacy slot 语法。
- **UI 组件与样式**：使用 Tailwind CSS v4 与 `bits-ui` / `shadcn-svelte` 无障碍原语；保证桌面双窗口与移动端响应式布局可读、交互明确、对比度充足。
- **格式化与静态检查**：遵循根目录 `biome.json`（2 空格缩进、行宽 100、单引号），提交前通过 `pnpm exec biome check .`、`pnpm --filter @mm3a/studio check` 与 `pnpm --filter @mm3a/studio build`。
- **注释规范**：只写解释"为什么"、协议约束、踩坑与不变量的注释，禁止过程性或复述函数名的噪音注释。

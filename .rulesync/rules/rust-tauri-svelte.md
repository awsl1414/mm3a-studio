---
root: false
targets: ["antigravity-cli", "claudecode", "cursor"]
description: "Rust Edition 2024 + Tauri 2 + Svelte 5 + Tailwind v4 + Biome 工程规范"
globs: ["Cargo.toml", "crates/**", "apps/**", "biome.json"]
---

# Rust、Tauri 2 与 Svelte 5 工程规范

## 1. Rust Workspace（Edition 2024）

- **9 Crate**：
  - `mm3a-protocol`（零 I/O，原生支持 `wasm32-unknown-unknown`）：HID `0x4B`、GAIA `F0..F31`、`v2_cfg_t`/`v2_cfg_ext`（CRC-8）、策略表、原子音量/静音、`Q8.8 ↔ 1/60 dB`、24 B 快照、RBJ Biquad、AutoEQ、APO 与常量。
  - `mm3a-fot`：`.fot` 解析/校验/重打包、编译期校验 `manifest.json`、`layout.rs` 与无 I/O `BleFf15OtaMachine`。
  - `mm3a-transport`：对象安全 Trait（`HidTransport`/`BleTransport`/`GaiaTransport` 可 `Arc<dyn ...>`，禁 RPITIT）与两级 Fail-Closed 门控。
  - `mm3a-community`：OpenAPI 3.1（四区域、`rustls` 可选 `client` feature、300 s CAS、凭据脱敏、PEQ 钳位、E-10 过滤）。
  - `mm3a-ai`：OpenAI/Anthropic/离线规则、`AiPeqGuard` 与脱敏 `AiSecretKey`（只读建议，绝不写硬件）。
  - `mm3a-storage`：SQLite WAL 持久化、Blob 资产库、整库导入导出与维护清理引擎。
  - `mm3a-core`：单拥有者 `Mm3aController`、`ActivationFence`、探测、写后对账、偏好（`StudioLocale`/通知）、`debug_guard.rs` 与 OTA（≥5 s 不可取消保连）。
  - `mm3a-daemon`：单拥有者本地 RPC（UDS `0600`/Named Pipe，对齐 `api/daemon-rpc/rpc.schema.json`），托管会话/事件/`set_off_timer`/原子音量。
  - `mm3a-cli`：`--json` 对齐 `api/cli-json/` `1.0.0` 信封与 11 错误码，`DeviceBackend` 兼容直连/`mm3a-daemon`/Mock。
- **质量与特性**：`unsafe_code="forbid"`、`clippy::pedantic="warn"`；`tokio` 默认仅 `["sync","time"]`，`client`/`mock`/`schemars`/`test-utils` 均 feature-gated；生产路径（含 `src-tauri`）禁 `unwrap()`/`expect()`/`panic!` 与字符串匹配错误分类；核心代码模块化分布于 `crates/mm3a-{core,cli,ai,daemon,community,protocol,transport}/src/`；反熵增六道防线（`600/800 L`、`too_many_lines` 棘轮、禁异步 `block_on`、Feature/TLS 隔离、先复用删旧债、`dev`/`main`「3+1 消化节拍」与途中 Bug 链式排查）统一以 `performance-and-decoupling.md` 为唯一归口；须过 `cargo fmt --check`、`clippy --all-targets`（默认与 `--all-features`, `-D warnings`）、核心 crate `--no-default-features`、`node scripts/verify_rust_architecture.mjs` 与 `cargo test --workspace --all-features`。

## 2. Tauri 2 全 5 平台、Async-First 与 IPC

- `apps/studio/src-tauri`（`commands/`、`services/device/`、`services/official_firmware.rs`、`bridge/`、`snapshot/`、`mascot/`、`liquid_glass/`、`tests/`）直接复用核心 crate 类型，**禁平行状态/策略表或缓存伪造 `HID 0x3E` RAM 十六进制**；`StudioSnapshotDto` 必含单调 `revision: u64`、`capabilities`、`platform`；Command 返 `Result<T, CommandError>`；DTO 以 Rust 为单一真相源，已通过 feature-gated `schemars` + `make sync-dto` / `make check-dto` 自动生成 **`162`** 个 TS DTO 至 `apps/studio/src/lib/types.generated.ts` 并接入 `make verify` 串行 `after` 阶段强校验零漂移（同步维持 `studio-contract.fixture.json` 双向断言，不用 `tauri-specta` RC）。
- **Async-First 后端红线**：阻塞型 `#[tauri::command]` 必须 `async fn` + `tokio::task::spawn_blocking`，禁持同步锁做阻塞 I/O、禁热路径串行 `daemon.ping().await`、冷启动后台异步化（细则见 `performance-and-decoupling.md`）。
- 桌面三窗 `main`+`popover`+透明穿透 `mascot` 共享 Rust 状态与 `PreferenceStore`（`mm3a-macos-glass` 仅作用 `main`/`popover` 绝不碰 `mascot`；单通道 `tauri-plugin-notification`；`tray-icon` 限非移动 `cfg`）；`tauri.conf.json` 禁 `"csp": null` 及 `unsafe-eval`，`capabilities/` 最小权限；macOS 禁 App Sandbox、唤醒 `deactivate(oldGen)` 幂等；Linux 内置 `udev`（`35d8:012e`, `0660`, `uaccess`）+ Wayland Portal/CLI；Android BLE+OTG，iOS 纯 BLE。

## 3. Svelte 5、严格分层与几何门禁

- **Runes 与 UI/逻辑分层**：仅用 Runes（`$state`/`$state.raw`/`$derived`/`$effect`/`$props`/snippet，禁 `export let`/`$:`/`createEventDispatcher`/legacy slot）；**`.svelte` 视图禁直接导入 `@tauri-apps/api/*`、禁调用 `.getTransport()`、禁导入 `normalizeCommandError`**，全部 IPC 经 `lib/transport*.ts` 唯一网关（**禁 Mock/调试日志入生产 `dist`**），复杂状态机/手势/编排下沉 `lib/controllers/*.svelte.ts`、专责领域 Store（如 `stores/device/`、`stores/theme/`）与纯 TS Service；`onMount` **先订阅 Tauri Event 再拉取初始快照**，按 `revision` 丢弃乱序包，异步读查询统一经 `LatestRequestGate`（`requestSeq`/`AbortController`）防乱序；控件 100% 由 `capabilities.*` 驱动（禁版本字符串分支），滑块节流/松手分离。
- **GPU 优先与原语复用**：高频图表/电平表/粒子/玻璃优先 GPU 合成管线，重计算按收益下沉 Web Worker / WASM（细则见 `performance-and-decoupling` 规则）；主视图与卡片复用 `apps/studio/src/components/ui/`（`PageContainer`/`SectionCard`/`SettingRow`/`KeyValueRow`/`StatusBanner`/`AppModal`/`LiquidGlassSegment`/`LiquidCardSelector`/`StudioSlider`/`ToastStack`），禁手写样板；布局/导航/主题/浮窗改动必过 `make ui-geometry-verify`（Headless Chromium 检 7 页×双语 0 px 跳变、`KeyValueRow` 零折行、920×620、360×520 与 260×280 桌宠零溢出）。
- **代码质量**：遵循 `biome.json`（2 空格、100 列、单引号），提交前过 `biome check .`、`make ui-arch-verify`、`svelte-check`、Vitest、`build`；注释只写原因、约束与不变量。

## 4. i18n 与 SSOT 常量

- 用户文案（含 `aria-label`/清单/彩蛋）归口 `apps/studio/src/lib/i18n/locales/`，Store 禁缓存译文；Rust 仅返 `code`+`details`，托盘/标题随 `StudioLocale` 刷新；过 `i18n.test.ts` 全键/arity/零汉字/文案门禁。
- 常量唯一归口：`crates/mm3a-protocol/src/constants.rs`、`crates/mm3a-fot/src/layout.rs`、`apps/studio/src/lib/constants.ts`、`firmware/tools/manifest_loader.py`。

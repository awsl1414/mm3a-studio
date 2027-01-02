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
- **质量与特性**：默认 `unsafe_code="deny"` + `unsafe_op_in_unsafe_fn="deny"`（仅确有必要如 OS FFI/底层系统接口时允许最小作用域 `#[allow(unsafe_code)]` 并须附 `// SAFETY:` 注释）、`clippy::pedantic="warn"`；`tokio` 默认仅 `["sync","time"]`，`client`/`mock`/`schemars`/`test-utils` 均 feature-gated；生产路径（含 `src-tauri`）禁 `unwrap()`/`expect()`/`panic!` 与字符串匹配错误分类；核心代码模块化分布于 `crates/mm3a-{core,cli,ai,daemon,community,protocol,transport}/src/`；反熵增六道防线（`600/800 L`、`too_many_lines` 棘轮、禁异步 `block_on`、Feature/TLS 隔离、先复用删旧债、`dev`/`main`「3+1 消化节拍」与途中 Bug 链式排查）统一以 `performance-and-decoupling.md` 为唯一归口；须过 `cargo fmt --check`、`clippy --all-targets`（默认与 `--all-features`, `-D warnings`）、核心 crate `--no-default-features`、`node scripts/verify_rust_architecture.mjs` 与 `cargo test --workspace --all-features`。

## 2. Tauri 2 全 5 平台、Async-First 与 IPC

- `apps/studio/src-tauri`（`commands/`、`services/device/`、`services/official_firmware.rs`、`bridge/`、`snapshot/`、`mascot/`、`liquid_glass/`、`vendor/{mm3a-macos-glass,mm3a-ios-tabbar,mm3a-os-audio}`、`tests/`）直接复用核心 crate 类型，**禁平行状态/策略表或缓存伪造 `HID 0x3E` RAM 十六进制**；`StudioSnapshotDto` 必含单调 `revision: u64`、`capabilities`、`platform`；Command 返 `Result<T, CommandError>`；DTO 以 Rust 为单一真相源，已通过 feature-gated `schemars` + `make sync-dto` / `make check-dto` 自动生成 **`163`** 个 TS DTO 至 `apps/studio/src/lib/types.generated.ts` 并接入 `make verify` 串行 `after` 阶段强校验零漂移（同步维持 `studio-contract.fixture.json` 双向断言，不用 `tauri-specta` RC）。
- **Async-First 后端红线**：阻塞型 `#[tauri::command]` 必须 `async fn` + `tokio::task::spawn_blocking`，禁持同步锁做阻塞 I/O、禁热路径串行 `daemon.ping().await`、冷启动后台异步化（细则见 `performance-and-decoupling.md`）。
- 桌面三窗 `main`+`popover`+透明穿透 `mascot` 共享 Rust 状态与 `PreferenceStore`（`mm3a-macos-glass` 仅作用 `main`/`popover` 绝不碰 `mascot`；单通道 `tauri-plugin-notification`；`tray-icon` 限非移动 `cfg`）；`tauri.conf.json` 禁 `"csp": null` 及 `unsafe-eval`，`capabilities/` 最小权限；macOS 禁 App Sandbox、唤醒 `deactivate(oldGen)` 幂等；Linux 内置 `udev`（`35d8:012e`, `0660`, `uaccess`）+ Wayland Portal/CLI；Android BLE+OTG，iOS 纯 BLE。

## 3. Svelte 5、严格分层与几何门禁

- **Runes 与 UI/逻辑分层**：仅用 Runes（`$state`/`$state.raw`/`$derived`/`$effect`/`$props`/snippet，禁 `export let`/`$:`/`createEventDispatcher`/legacy slot）；**`.svelte` 视图禁直接导入 `@tauri-apps/api/*`、禁调用 `.getTransport()`、禁导入 `normalizeCommandError`**，全部 IPC 经 `lib/transport*.ts` 唯一网关（**禁 Mock/调试日志入生产 `dist`**），复杂状态机/手势/编排下沉 `lib/controllers/*.svelte.ts`、专责领域 Store（如 `stores/device/`、`stores/theme/`）与纯 TS Service；`onMount` **先订阅 Tauri Event 再拉取初始快照**，按 `revision` 丢弃乱序包，异步读查询统一经 `LatestRequestGate`（`requestSeq`/`AbortController`）防乱序；控件 100% 由 `capabilities.*` 驱动（禁版本字符串分支），滑块节流/松手分离。
- **GPU 优先与原语复用**：高频图表/电平表/粒子/玻璃优先 GPU 合成管线，重计算按收益下沉 Web Worker / WASM（细则见 `performance-and-decoupling` 规则）；主视图与卡片复用 `apps/studio/src/components/ui/`（`PageContainer`/`SectionCard`/`SettingRow`/`KeyValueRow`/`StatusBanner`/`AppModal`/`LiquidGlassSegment`/`LiquidCardSelector`/`StudioSlider`/`ToastStack`），禁手写样板；布局/导航/主题/浮窗改动必过 `make ui-geometry-verify`（Headless Chromium 检 7 页×双语 0 px 跳变、`KeyValueRow` 零折行、920×620、360×520 与 260×280 桌宠零溢出）。
- **代码质量**：遵循 `biome.json`（2 空格、100 列、单引号），提交前过 `biome check .`、`make ui-arch-verify`、`svelte-check`、Vitest、`build`；注释只写原因、约束与不变量。

## 4. 状态机三表先行与五象限测试红线

- **三表先行（设计前强制列出）**：凡涉及多步向导、跨窗同步或异步硬件/网络写操作，编码前必须给出：① **前置守卫表**（每步入口与按钮的启用/禁用条件及前后端双重校验）；② **外部扰动失效表**（断连、切源、切轨、切号/切区、Keep-Alive 切页、系统休眠唤醒、跨窗并发触发时哪些状态必须立即失效/回退/清理）；③ **锁定免疫表**（如 OTA 刷机及 `>=5s` 保连锁定期间，免疫非目标事件并强制阻断一切硬件写 IPC / 托盘 / 快捷键 / 自动化 / 导航跳转）。
- **显式状态机**：超过 2 步或涉及异步硬件写/刷机的向导，严禁靠多个隐式 `$effect` + 松散 `$state` 拼接；必须抽离纯 TypeScript 无副作用状态机模块（`*-machine.ts`），并配套 `State × Event` 表驱动单测。
- **五象限测试硬门槛**：关键状态流与 Store/Service 必须覆盖全部五象限，缺一不可：
  1. **Q1 正向主路径**（Happy Path）；
  2. **Q2 负向禁用门禁**（前置未满足时按钮/步骤/IPC 必拒）；
  3. **Q3 外部扰动 TOCTOU**（断连/切源/切轨/切号/切页/休眠中途扰动时前端即时失效 + 后端 Fail-Closed 实查）；
  4. **Q4 并发与慢请求竞态**（双并发互斥、慢响应晚归经 `epoch`/`LatestRequestGate` 丢弃、资源 `try/finally` 释放）；
  5. **Q5 连续多轮与后端快照回推**（Round 1 达 `completed`/`failed` 终态后不重启应用直入 Round 2，验证终态归零且周期性后端 `StudioSnapshotDto` 回推绝不复活上一轮状态）。
- **红灯先行（Failure-First TDD）与反假绿灯零吞错**：
  - **红灯先行、禁止照实现补单测**：修 Bug 或新增负向门禁时，必须先写至少 1 条在未修复前真实失败（Red）的复现/门禁测试，严禁写完实现后再用过度 `vi.spyOn` 对着代码镜像补绿灯；
  - **24 格跨层接缝矩阵**：涉及轨道能力、传输识别、PEQ 水合、Daemon 探测或 OTA 状态的改动，必须通过前端 `seam-snapshot-matrix.test.ts`（`4 轨道 × 3 传输 × 2 后端`，直驱真实 Store 零绕路）与递归扫描的 `ipc-commands-contract.test.ts`；
  - **零吞错、反假绿灯（5 条规则）与工作流卫生硬门禁**：严禁在生产路径用 `let Ok(...) = daemon.*.await else { return self.transition_disconnected` 吞掉业务错误、禁在 `tray.rs`/`mascot/anchor.rs` 用 `let _ = .*set_always_on_top` 静默丢错、禁组件手写 `URL.createObjectURL`/`revokeObjectURL`、禁官网文案回流内部黑话、禁新增前端 `readFileSync` 源码正则假绿测试（`SOURCE_GREP_TEST_RATCHET` 仅留 3 个合法静态契约扫描器，遗留项已清零）及禁在 `.github/workflows/*.yml` 新增 `> 30` 有效行无单测内联脚本或回归旧版动作（由 `scripts/verify_anti_false_green.mjs`、`scripts/verify_workflow_hygiene.mjs`、`make site-e2e-verify` 与 `make pre-release-check` 强制拦截）。

## 5. i18n 与 SSOT 常量

- 用户文案（含 `aria-label`/清单/彩蛋）归口 `apps/studio/src/lib/i18n/locales/`，Store 禁缓存译文；Rust 仅返 `code`+`details`，托盘/标题随 `StudioLocale` 刷新；过 `i18n.test.ts` 全键/arity/零汉字/文案门禁。
- 常量唯一归口：`crates/mm3a-protocol/src/constants.rs`、`crates/mm3a-fot/src/layout.rs`、`apps/studio/src/lib/constants.ts`、`firmware/tools/manifest_loader.py`。

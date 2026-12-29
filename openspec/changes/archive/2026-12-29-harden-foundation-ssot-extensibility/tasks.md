# Tasks

## Phase 1: 真相源、规格与 API-First 契约基座（Batch 0）

- [x] 1.1 完成 `openspec/changes/harden-foundation-ssot-extensibility/` 四件套并通过 `make spec-validate`
- [x] 1.2 落盘 `api/moondrop-community/openapi.json`、`api/cli-json/{envelope,error-codes}.schema.json` 与 `api/daemon-rpc/rpc.schema.json`，并通过 Biome JSON 校验
- [x] 1.3 修正 `docs/HARDWARE_PROTOCOL_SPEC.md` 的 BLE `FF15` OTA、GAIA `F5`、`XCOD`/`XRES` 净载荷边界、`HID 0x2E` 与 `v2-debug` (`v2_profile_id == 3`) 规范
- [x] 1.4 扩展 `firmware/baselines/manifest.json` 补齐 15 个 `codeCaves`、`nvramLayout`、`patchAnchors` 与 `forbiddenCommands`，并验证 `make firmware-baseline-check` 通过

## Phase 2: Rust 核心、社区客户端与固件工具链加固（Batch 1）

- [x] 2.1 收窄根 `Cargo.toml` 默认依赖特性（`tokio` 默认仅 `sync,time`，`reqwest` 锁定 `rustls` 并置于 `client` feature，`mock`/`schemars`/`test-utils` 均 feature-gated），验证默认特性与 `--all-features` 编译均通过
- [x] 2.2 加固 `crates/mm3a-protocol`：修复 GAIA `F5` (`0x0A06`)（`pregain_be16` 与 `XCOD+0x97AFC` 映射）、解除下行 TX/RFCOMM 20 B 误限、硬封锁 `HID 0x3A` 与原始 `0x05` 旁路、补全 `v2_cfg_t` 与 `HID 0x26 page=1`/`0x29`/`F31` 解码、清除生产 `.expect()`，并补齐离线单元测试
- [x] 2.3 加固 `crates/mm3a-fot`：消费 `manifest.json` 常量，下沉 sans-I/O `BleFf15OtaMachine` 状态机（对齐 Auth 无回复、`91 00 01`、14 B Start 回复、`seq` 从 `2` 起算、`90 8B FF` 终块与 `>= 5 s` 保连状态），并验证 E-10 误标 `1.2.2` 拦截与状态机单元测试
- [x] 2.4 重构 `crates/mm3a-transport`：`HidTransport`/`BleTransport` 对象安全化（支持 `Arc<dyn ...>`）、新增 `GaiaTransport` 与 `negotiated_mtu()`、拆分两级 USB Fail-Closed 门控（`identity() == None` 强制拒绝）并补齐 `verify_ble_fail_closed`，通过传输层单元测试
- [x] 2.5 重构 `crates/mm3a-core`：实现单拥有者异步串行队列、I/O 路径强制 `ActivationFence` 校验、完整 `ControllerTiming`、纯 BLE 能力探测（支持 iOS）、WebHID 串包显式错误、写后对账、`apply_peq_bands` 异常自动恢复 `-128.0 dB` 与 `v2` 单次 `0x01` 提交、以及异步 OTA 驱动（`watch` 进度、GAIA `CORE` 核验、`fsync` 回执、不可取消 `>= 5 s` 保连），通过核心单元测试
- [x] 2.6 对齐 `crates/mm3a-community` 与 `api/moondrop-community/openapi.json`（含 `client` feature、`rustls`、过期前 5 分钟刷新、E-10 拦截与脱敏契约测试），验证离线测试全绿
- [x] 2.7 落地声明式固件补丁配置 `firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml` 与 `firmware/tools/build_patch.py` 静态门禁，验证锚点校验、洞位零重叠校验与 `forbiddenCommands` 阻断
- [x] 2.8 加固 `firmware/tools/check_upstream_firmware.py`（从 `manifest.json` 动态加载洞位与锚点）与 `firmware/tools/mm3a_unicorn_verify.py`（补齐 `0x16000..0x17FFF` RAM 映射与 `--patched-fot`/`--require-firmware`），验证工具语法与离线回归全绿

## Phase 3: Tauri 2 + Svelte 5 应用与 CLI 契约落地（Batch 2）

- [x] 3.1 重构 `apps/studio/src-tauri`：直接依赖 `mm3a-protocol`/`mm3a-core`/`mm3a-fot` 并删除平行状态模型，统一输出含 `revision: u64`、`capabilities`、`platform` 的 DTO 与结构化 `CommandError`，将 `tray-icon` 与桌面插件限定在桌面条件编译，修复 `main` `CloseRequested` 隐藏兜底与 `popover` `Focused(false)` 防抖，收紧 `tauri.conf.json` CSP 与最小权限，验证桌面编译与 Rust 测试通过
- [x] 3.2 重构 `apps/studio/src`：将 `studio.svelte.ts` 拆分为多 Store + `StudioTransport`（Dev/Prod DI），修复先订阅事件再拉快照、`revision` 去重与 `$effect` 隐式追踪 `theme`，在 `FirmwareView` 落地默认全未勾选的 BLE `FF15` 安全清单，在控制台对原厂 `1.2.5` 硬锁止高频音量滑块，统一语义 CSS 变量与移动端安全区，并补齐 Vitest 单元测试
- [x] 3.3 升级 `crates/mm3a-cli`：引入 `DeviceBackend` 抽象（对齐 `api/daemon-rpc/rpc.schema.json`）与 `api/cli-json/` 稳定 `--json` 信封及确定性错误码映射，通过 CLI 契约集成测试

## Phase 4: 多层次验证金字塔与全平台 CI 闭环（Batch 3）

- [x] 4.1 升级 `scripts/verify.mjs` 纳入 Rust `--all-features`、前端 Vitest、Rust↔TS DTO 契约夹具互验、Python↔Rust `.fot` 互验与条件 Unicorn 回归
- [x] 4.2 更新 `.github/workflows/ci.yml` 补齐 Linux / macOS / Windows 矩阵并通过 `actionlint` 校验
- [x] 4.3 运行完整 `make verify`（含 Agent、OpenSpec、Rust、Web、跨语言契约与 Firmware 全量门禁），确认退出码为 `0` 且无遗留警告

## Workflow follow-up

- 待 Phase 2–4 全部实现完成且 `tasks.md` 全部勾选、`make verify` 全绿后，执行 `make spec-archive CHANGE=harden-foundation-ssot-extensibility` 将本变更归档至 `openspec/specs/`。

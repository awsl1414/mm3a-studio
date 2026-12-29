# Tasks: 全平台功能交付与统一自定义固件 v2/v2.1

## M1-W0：OpenSpec 立项、Daemon RPC 契约扩展与 `mm3a-daemon` Workspace 骨架

- [x] 0.1 同步 rulesync 产物（`make sync`）并创建 OpenSpec 变更 `deliver-full-platform-and-firmware-v2` 完整四件套（`proposal.md`、`design.md`、4 份能力 Delta Spec、`tasks.md`）。
- [x] 0.2 向后兼容扩展 `api/daemon-rpc/rpc.schema.json`（`schemaVersion: "1.0.0"`），补齐 `daemon.ping`/`daemon.status`、`v2.1` 遥测与声学/蓝牙控制、`peq.*` AutoEQ/APO-REW、OTA 状态与受控调试台方法及参数 Schema。
- [x] 0.3 在根 `Cargo.toml` 注册 `mm3a-daemon` Workspace 依赖并创建零新外部依赖的 `crates/mm3a-daemon` 最小可编译、可 `clippy`/单测通过的骨架（`lib.rs` + `main.rs`），刷新 `Cargo.lock`。
- [x] 0.4 运行 `make spec-validate`、`make api-validate`、`cargo fmt --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、`cargo test --workspace --all-features` 与 `make verify` 全绿。

## M1-W1：固件 `v2`/`v2.1` 汇编工程、核心库扩展与守护进程并行交付

### 固件轨（`firmware/**`）
- [x] 1.1 编写 `v2-lite`（Module A/B 核心/Module D + `mm3a-switch` 骨架）、`v2-full`（`R0/R1` 动态休眠、`C1/C2/C4/C5/C6` 扩展 HID、WS2812B、NVRAM `v2_cfg_t`、Guard v2 与 GAIA F31）、`v2-debug`（`C7/C8` 只读诊断）与 `v2.1`（`HID 0x3B/0x3C/0x3D`）的 RV32IMC `.S` 源码与洞位链接脚本（`clang --target=riscv32 -march=rv32imc -mabi=ilp32` + `ld.lld`/`llvm-objcopy`）。
- [x] 1.2 更新 `firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml` 与 `firmware/tools/build_patch.py`，接入 6 重静态安全门禁及可选 `--xres-silent-pack`（仅原地重定向 7 项提示音至 `0x11003240`，`hifi4_*` 零位移）。
- [x] 1.3 扩展 `firmware/tools/mm3a_unicorn_verify.py` 实现 Unicorn Case `U-01..U-06` 与 `stock 1.2.5 → v2-full → stock 1.2.5` 1,674 块双槽往返验证并全部通过。

### 核心库轨（`crates/mm3a-{protocol,fot,transport}/**`）
- [x] 1.4 扩展 `mm3a-protocol`：`HID 0x3B/0x3C/0x3D` 与 `GAIA F31` `v2.1` 精确编解码、8 段安全 AutoEQ 求解器（`hifi`/`monitor`/`movie`/`vocal` 与 `<= 0 dB` `PRE_GAIN`）及 Equalizer APO / REW 双向文本解析/序列化与完备单测。
- [x] 1.5 扩展 `mm3a-fot`：实现纯 Rust 离线补丁应用引擎（`PatchBundleSpec` + 6 重同构门禁 + 可选 `XRES` 静音包重打包），补齐 Python↔Rust 跨语言互验用例。
- [x] 1.6 扩展 `mm3a-transport`：实现 `NativeHidTransport`（`hidapi` 报告描述符 `0x4B` 校验、阻塞工作线程、Linux/macOS/Windows USB 祖先路径、64 次排空读）与 `NativeBleTransport`（`btleplug` 服务 UUID `1100`/`FF12` Fail-Closed、ATT MTU、通知路由）。

### 后端服务轨（`crates/mm3a-{daemon,core,community}/**`）
- [x] 1.7 完善 `crates/mm3a-daemon`：实现 Linux/macOS Unix Domain Socket（权限 `0600`）与 Windows Named Pipe NDJSON JSON-RPC 2.0 服务、全方法路由、乐观 `expectedRevision` 校验与 `events.subscribe` 广播推送及并发集成测试。
- [x] 1.8 扩展 `mm3a-core`：补全 `v2.1` 与原厂全业务命令、热插拔发现调度、场景自动触发引擎、蓝牙一拖二 Labs + LDAC 互斥护栏及免拆机调试台受控 `ACM8625S` I2C 安全护栏与单测。
- [x] 1.9 扩展 `mm3a-community`：实现 `CredentialStore` 安全凭据存储抽象（系统凭据库接口 + 权限 `0600` 隔离文件回退 + 内存测试实现）与全凭据脱敏审计测试。

## M1-W2：`mm3a-cli` 全能力子命令树与跨进程守护进程联调

- [x] 2.1 扩展 `crates/mm3a-cli` 补齐 `device`/`peq`/`fot`/`community`/`daemon` 全子命令树（含 `clear-bt-pair` 显式确认参数），打通 `DirectBackend`、`DaemonRpcBackend` 与 `MockBackend`。
- [x] 2.2 补齐 `mm3a-cli ↔ mm3a-daemon` 跨进程 NDJSON 集成测试与 `api/cli-json/` `schemaVersion: "1.0.0"` 及 11 个稳定错误码/退出码契约回归测试。

## M2：`apps/studio` 桌面双窗口全功能与安全向导闭环

- [x] 3.1 `apps/studio/src-tauri` 生产构建真实挂载 `Mm3aController` / `DaemonRpcBackend`（保守 `connected: false` + `Stock125` fail-closed，开发预览显式隔离），扩展 `StudioSnapshotDto`、Tauri Command/Event 与 `studio-contract.fixture.json` Rust↔Vitest 双向断言。
- [x] 3.2 `apps/studio/src` 实现双语全功能 Svelte 5 视图：房间校准 AutoEQ 与 APO/REW 双向导入导出、水月雨社区账号与互动、一键安全 BLE `FF15` OTA 离线构建/进度/≥ 5 s 保连/回滚向导（5 项安全清单默认未勾选）、免拆机调试台、一拖二 Labs 互斥门控、`HID 0x05` 二次危险确认及双主题/彩蛋完善。
- [x] 3.3 补齐前端 Vitest 单元测试并确保 `pnpm exec biome check .`、`svelte-check`、Vitest 与 `vite build` 全绿（且生产 `dist` 零 Mock 残留）。

## M3：全 5 平台打包配置、真机验证 SOP 与最终门禁

- [x] 4.1 落地全 5 平台系统集成与打包配置：Linux `99-mm3a-studio.rules` (`udev`) 与 Wayland 快捷键指南、macOS 非沙盒 `Entitlements.plist` 与固定签名指引、Windows 打包配置、Android（BLE + USB OTG HID）与 iOS（纯 BLE GATT，零 MFi）Tauri 2 Mobile 配置。
- [x] 4.2 编写实体 MM3A 音箱 Phase 0 / Phase 1 / Phase 2 真机物理验证 SOP 与回滚核验记录表（严格区分离线仿真闭环与实机硬件签收）。
- [ ] 4.3 全量执行 `make sync && make verify`（9 组门禁含 Unicorn 与 Python↔Rust 互验）全绿后，方可按规范归档 OpenSpec 变更。

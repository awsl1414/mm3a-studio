# Design: 全基座加固、单一真相源对齐与可扩展架构设计

## Context

详见 `proposal.md`（Why 与 4 阶段重构总览）。当前基线代码已跑通初步 Rust Workspace、Tauri 2 双窗口原型与 Python 固件工具，但在严格对照 `docs/HARDWARE_PROTOCOL_SPEC.md`（含勘误 E-01..E-16）、`docs/MOONDROP_COMMUNITY_API.md`、`docs/ARCHITECTURE.md` 与 `docs/research/reports/` 二进制证据审计后，存在跨层重复定义、线协议字节偏差、传输 Trait 非对象安全、前端状态耦合及验证金字塔缺口。本设计为下游 Batch 1（Rust 核心 / 社区 / 固件工具链）与 Batch 2（Tauri + Svelte / CLI + CI）提供无歧义的接口契约与实现边界。

## Goals / Non-Goals

- **Goals**：
  1. 建立协议 DTO、外部/跨进程 API Schema、固件机器可读台账三套不可漂移的唯一真相源；
  2. 为 Rust 传输层与核心控制器建立对象安全、单拥有者串行、Fail-Closed 与可测试的并发与安全架构；
  3. 统一 Tauri 2 双窗口与全 5 端的强类型 DTO、错误模型、多 Store/DI 架构与硬件安全防错交互；
  4. 建立声明式固件补丁编排与跨语言/跨平台多层次验证金字塔。
- **Non-Goals**：
  - 严守 `proposal.md` 与 `docs/FEATURE_TREE.md` 全部显式非目标（禁 18–26 段非对称 PEQ、禁夜间 MB-DRC、禁 3 ms 热切混音器、禁有线 USB 刷机 `MSC 0xF0`/`HID 0x3A`、禁原厂 `1.2.5` 高频 `HID 0x23` 音量控制、禁 LHDC/UAC 2.0 伪支持）；
  - 本阶段不引入 `tauri-specta` RC，也不在仓库中保存任何专有官方固件二进制或真实账号凭据。

---

## Decisions

### 1. 唯一真相源（SSOT）拓扑

```mermaid
flowchart LR
    SPEC["docs/HARDWARE_PROTOCOL_SPEC.md<br/>docs/MOONDROP_COMMUNITY_API.md"] --> MANIFEST["firmware/baselines/manifest.json<br/>固件版本 / 15 代码洞 / NVRAM / 锚点 / 禁令"]
    SPEC --> API["api/{moondrop-community,cli-json,daemon-rpc}/<br/>外部与跨进程 API-First Schema"]
    SPEC --> PROTO["crates/mm3a-protocol<br/>协议帧 / DeviceCapabilities / 内部 DTO"]

    MANIFEST --> PY["firmware/tools/{check_upstream_firmware,build_patch,mm3a_fot_tool,mm3a_unicorn_verify}.py"]
    MANIFEST --> FOT["crates/mm3a-fot"]

    PROTO --> FOT
    PROTO --> TRANS["crates/mm3a-transport"]
    PROTO --> CORE["crates/mm3a-core"]
    PROTO --> CLI["crates/mm3a-cli"]
    PROTO --> TAURI["apps/studio/src-tauri"]

    API --> COMM["crates/mm3a-community"]
    API --> CLI
    TAURI <-->|"Rust 强类型 DTO + 契约夹具测试"| WEB["apps/studio/src"]
```

- **决策 1.1（协议与内部 DTO 真相源）**：所有领域枚举与结构（`InputSource`、`EqPreset`、`FilterType`、`PeqBand`、`FirmwareTrack`、`DeviceCapabilities`、`LedConfig`、`SleepConfig`、`StereoVuTelemetry`、`DeviceSnapshot`、`V2NvramConfig`）仅在 `crates/mm3a-protocol` 定义一次，并直接被 `mm3a-fot`、`mm3a-transport`、`mm3a-core`、`mm3a-cli` 与 `apps/studio/src-tauri` 复用。
- **决策 1.2（外部与跨进程 API 真相源）**：在 `api/` 下落盘三套权威契约：
  - `api/moondrop-community/openapi.json`（OpenAPI 3.1，完整覆盖多区域、认证刷新、社区 PEQ、参考曲线与 `cdn-service` OTA 发现）；
  - `api/cli-json/envelope.schema.json` 与 `api/cli-json/error-codes.schema.json`（JSON Schema Draft 2020-12，固定 `schemaVersion: "1.0.0"` 与稳定错误码）；
  - `api/daemon-rpc/rpc.schema.json`（JSON Schema Draft 2020-12，定义未来单拥有者本地守护进程 Unix Domain Socket / Windows Named Pipe 的请求/响应/事件推送契约）。
- **决策 1.3（固件基线与洞位/锚点真相源）**：扩展 `firmware/baselines/manifest.json`（保持 `schemaVersion: 1` 向后兼容现有脚本），新增 `codeCaves`（完整 15 个洞位 `R0/R1/C1..C8/M1..M5`，精确对齐 `docs/research/reports/11-unified-firmware-v2-blueprint.md`）、`nvramLayout`（Page 0 `0xC0..0xCF`, `v2_cfg_t` 16 B, magic `0x3256`, CRC-8/SMBUS `poly 0x07`）、`patchAnchors`（关键 Hook 偏移与用途）与 `forbiddenCommands`（永久禁止 `HID 0x3A` 与 `MSC 0xF0`），由 Python 工具链与 Rust `mm3a-fot` 共同消费，消除硬编码副本与洞位漂移。
- **备选方案与取舍**：曾考虑引入 `tauri-specta` 自动生成前端 TS 类型，但因其仍处 RC 预发布周期且增加宏耦合，最终选择 Rust 强类型 DTO + `scripts/verify.mjs` 驱动的 Rust↔TS 契约夹具测试，兼顾稳定依赖与自动防漂移。

---

### 2. Rust 核心、协议、`.fot` 与传输层重构设计

#### 2.1 `crates/mm3a-protocol` 协议修正与安全收口

1. **修复 `BLE GAIA F5` (`0x0A06`) 线协议**：
   - 严格对齐 `0x10027E60` 与 `0x24FF0` 结构体：单帧载荷为 `[start_band:u8, end_band:u8, pregain_be16:i16_BE, bands...]`，每段 7 字节 `[freq_be16, q_q12_be16, gain_60th_be16, internal_filter_type]`；
   - 滤波器类型映射严格采用固件实证查表 `XCOD+0x97AFC`（协议枚举 `0=Off, 1=LowShelf, 2=Peak, 3=HighShelf, 4=LowPass, 5=HighPass` 分别映射为 `[0xFF, 0x03, 0x00, 0x04, 0x01, 0x02]`）与反向解表 `XCOD+0x97AF4`；
   - BLE RX 逐段写入固定 `start=b, end=b`（`4 + 4 + 7 = 15 B <= 20 B`），并在编解码 API 中显式接收 `pre_gain_db`（自动按 `1/60 dB` 编码且钳位至 `[-128.0, 0.0]` dB）。
2. **解除 TX 下行通知与 RFCOMM 的 20 B 误限**：
   - `BLE_GAIA_MAX_RX_LEN = 20` 仅约束**入站 BLE GATT RX (`1101`) 编码**（对应固件 `0x10021682` 的 `min(len, 0x14)` 截断）；
   - BLE 下行通知 `decode_ble`（例如 `F5 0x0A05` 60 B 全量 PEQ 响应、`F0 0x0001` 23 B 特性表）与 Classic RFCOMM `encode_rfcomm`/`decode_rfcomm`（最大 240 B 队列 `0x25508`）不再错误拒绝 `> 20 B` 合法帧。
3. **硬封锁高危与禁止指令**：
   - 严禁在 `HidCommand`、`DebugCommand` 或原始构造器中暴露 `HID 0x3A`（`USB_HID_OTA`）与 `MSC 0xF0`；
   - 原始 `HID 0x05`（`BT_CLEAR_POWEROFF`，E-11）禁止通过普通命令或通用调试入口旁路构造，仅允许经带显式确认标记类型的专用构造方法（如 `encode_bt_clear_poweroff(DangerousActionConfirm::Confirmed)`）生成。
4. **补全 `v2` 协议结构与清除生产 `.expect()`**：
   - 新增 `V2NvramConfig`（映射 NVRAM Page 0 `0xC0..0xCF` 16 B `v2_cfg_t`，含 `magic=0x3256`、`schema_ver=1`、6 位 `flags`、`sleep_timeout_sec`、`led_brightness`、`custom_rgb[3]`、`boot_default_source`、`reserved[4]` 与 CRC-8/SMBUS `poly 0x07` 校验）；
   - 补齐 `HID 0x26 page=1`（实时立体声 VU `0x14366/6A/68` + 采样率 `SYS+0x52` + BT 状态）、`HID 0x29`（开机配置）与 `BLE GAIA F31` 全量 `op 0x01..0x09` 响应解码；
   - 明确 `v2_profile_id == 3` 统一映射为 `v2-debug`（替代蓝图早期 `v2-exp` 命名，不开启 `0x3A`）；
   - 将全部生产代码中 `gaia.rs` / `fot` / `community` 的 `.expect(...)` 替换为编译期静态字节构造或 `Result<..., ProtocolError>`，确保零 panic 路径。

#### 2.2 `crates/mm3a-fot` 容器与 sans-I/O `BLE FF15 OTA` 状态机

1. **容器校验与单一真相源**：
   - 保持并强化 `857,088 B`、`FOT\0`、`QUEN`、`0xC6A3A868`、全量 CRC-16/CCITT-FALSE 与 LFSR (`0xA3000000`) 校验，fail-closed 拦截官方误标 `1.2.2`（`1,701,412 B` 高通固件，E-10）；
   - 与 `firmware/baselines/manifest.json` 共享版本摘要、`XCOD`（净载荷 `0x00C00..0x989FF = 622,080 B`，含 `0xA00` 段头）与 `XRES`（净载荷 `0x98E00..0xCFBFF = 224,768 B`，含 `0x400` 段头 + 末尾 `0x600` 4 KiB 零填充）边界常量。
2. **下沉 sans-I/O `BleFf15OtaMachine` 状态机**：
   - 将纯协议状态迁移下沉至 `mm3a-fot::ota`（零 I/O，可被确定性单测、CLI 与 `mm3a-core` 复用），精确对齐逆向证据（`01-mm3a-switch-firmware-analysis.md` §4.3）：
     - Step 1 Auth：`CC AA 55 EE 12 19 E4`（**无设备回复**，仅发送）；
     - Step 2 Version Query：`91 00 01` → 校验严格回复 `91 00 01 40 00`；
     - Step 3 Start / Resume：`91 01 02 40 00 <token:u32 LE>`（桌面默认 `0xFFFFFFFF` 强制全新会话，避免与 APK SPP `MD5[:4]` 跨端冲突，E-13）→ 解析 **14 字节**回复 `91 01 02 <cursor:u32 LE> <block:u32 LE> <peer_limit:u16 LE> <ready:u8>`，校验 `ready == 1`、`block == 512` 并按 `min(244, peer_limit, local_mtu_limit)` 动态计算分片载荷上限；
     - Step 4 Block Framing（1,674 块 × 512 B）：分片序号 `seq` 从 **`2`** 起算，每发出一个分片自增 `(seq + 1) & 0xFF`；首片 `A0 <seq> <offset:u32 LE> <512:u32 LE> <data>`（上限 `limit - 10`），续片 `20 <seq> <data>`（上限 `limit - 2`）；每块等待 `90 <blk_seq> <status>`，其中 `blk_seq = (block_index + 2) & 0xFF`，第 1,674 块（索引 `1673`）对应 `(1673 + 2) & 0xFF = 0x8B`，必须匹配精确终块确认 **`90 8B FF`**；错误码 `0x01`/`0x03`/`0x0B`/`0x40` 映射为强类型错误。
     - Step 5 Post-Commit Hold：进入不可跳过的 `HoldingPostCommit` 状态（下限 `>= 5_000 ms`），等待设备自主掉线冷启。

#### 2.3 `crates/mm3a-transport` 对象安全抽象与两级 Fail-Closed 身份门控

1. **对象安全 Trait 与 `GaiaTransport`**：
   - 将 `HidTransport` 与 `BleTransport` 由 RPITIT (`impl Future`) 改为返回 `Pin<Box<dyn Future<Output = ...> + Send + '_>>`（或经 `async-trait` / 显式 `BoxFuture` 类型别名），保证 `Arc<dyn HidTransport>` 与 `Arc<dyn BleTransport>` 对象安全，以支持多设备枚举、热插拔替换与运行时 Mock 注入；
   - 新增对象安全 `GaiaTransport` Trait，统一抽象 BLE GATT (`1101`/`1102`) 与 Classic RFCOMM (`00001107`/`00001101`) 的 GAIA 帧收发，暴露 `max_rx_payload_len()`（BLE 返回 `20`，RFCOMM 返回 `240`）与 `negotiated_mtu() -> usize`（同时在 `BleTransport` 暴露 `negotiated_mtu()` 供 OTA 动态分片与 `F5 0x0A05` 长通知检查）。
2. **两级 Fail-Closed 物理身份门控**：
   - `verify_usb_device_fail_closed(&self)`：**所有 USB HID 读写前强制执行**，校验 `vid == 0x35D8 && pid == 0x012E`、`hid_has_report_4b == true`、非空 `hid_usb_ancestor_path`，且要求 `HidTransport::identity()` 返回 `None` 时一律 Fail-Closed 拒绝（禁止静默放行）；
   - `verify_audio_output_ancestor_match(&self)`：**仅桌面端系统音量键拦截/默认输出绑定场景要求**，校验 `audio_usb_ancestor_path` 非空且与 `hid_usb_ancestor_path` 一致（允许用户在使用其他系统音频输出设备时仍可在主控台调节 MM3A PEQ/灯光/休眠，而不被误拦）；
   - `verify_ble_fail_closed(&self)`：校验 BLE 身份包含有效外设标识符/MAC、已发现目标 MM3A GATT 服务 UUID（`00001100-...` 和/或 `0000FF12-...`）且不单独凭广播名包含 `"MM3A"` 放行，同时排除原厂占位序列号（`SN1234567890` / `SKU001` / `ABCDEF0123456789`，E-09）。

#### 2.4 `crates/mm3a-core` 单拥有者队列、代际围栏、PEQ 防护与异步 OTA 驱动

1. **单拥有者异步串行队列与动态热插拔**：
   - `Mm3aController` 不再泛型绑定具体 `<H, B>`，改为持有 `Arc<dyn HidTransport>` / `Arc<dyn BleTransport>`（可选可热替换）与独立异步串行执行器（单拥有者 `tokio::sync::mpsc` 命令队列或专用 `tokio::sync::Mutex` 事务调度器），确保多窗口、CLI 与自动化触发严格串行访问硬件；
   - 每一次 USB HID / BLE I/O 操作入口必须持有并核验 `ActivationFence` 代际号（`generation`），若休眠/拔线导致代际翻转立即中止在途请求并返回 `CoreError::StaleGeneration`，且 `deactivate(old_gen)` 保持幂等；
   - 补齐 `ControllerTiming` 全部实测间隔常量：`hid_read_timeout_ms = 250`、`query_gap_ms = 50`、`peq_band_delay_ms = 25`、`eq_preset_settle_ms = 150`、`flash_commit_settle_ms = 200`、`open_or_wake_settle_ms = 1000`、`stock_pre_gain_min_interval_ms = 500`。
2. **双轨与纯 BLE 能力探测、WebHID 串包检测与写后对账**：
   - `probe_capabilities()` 支持 **USB+BLE**、**纯 USB** 与 **纯 BLE（iOS / 无线模式）** 三种拓扑：纯 BLE 下依次查询 `F0 CORE`（验证 `"MOONDROP MM3A"` 与版本）、探测 `F23`（输入源）、`F30`（L/R）与 `F31`（`v2-full` 扩展），准确推断 `FirmwareTrack` 而不再误判或报错；
   - 每次 HID GET 前执行最多 64 次非阻塞排空读；若读回帧匹配 `0x4B 0x80` 但 `buf[2] != expected_cmd`，显式返回 `CoreError::HidCommandCollision { expected, actual }` 并提示用户关闭浏览器版 MOONDROP Hub WebHID（禁止静默丢弃或误解析）；
   - 关键写入执行写后读回对账（超时不盲目重放写指令），`PRE_GAIN` 对账允许 `1/60 dB` 量化偏差 `<= 0.03 dB`（E-02），`-128.0 dB` (`-32768`) 与 `0.0 dB` (`0`) 精确匹配。
3. **`apply_peq_bands` 防爆音与 Flash 磨损硬防护**：
   - 前置严格校验 8 段索引精确覆盖 `0..=7`（无缺失、无重复、参数均在合法范围内），任一校验失败在发出任何硬件帧前直接报错；
   - 原厂 `1.2.5` 下，对高频/连续调用施加磨损门控与显式调用目的校验，禁止以音量拖动意图触发 `0x23`；
   - 写入阶段先压低 `PRE_GAIN` 至 `-128.0 dB`，若中途任一段写入失败，使用 `finally`/RAII 异步回退逻辑自动恢复原 `PRE_GAIN`（严禁将音箱留在 `-128.0 dB` 永久静音态）；
   - `v2` 固件下仅在显式保存时发送**单次** `HID 0x01`（`EQ_SAVE_FLASH`），避免无谓重复刷盘。
4. **异步 OTA 驱动（`mm3a-core::ota`）**：
   - 驱动 `mm3a-fot::ota::BleFf15OtaMachine`，通过 `tokio::sync::watch::Receiver<OtaProgress>` 实时发布进度（阶段、已写块数/1674、已耗时间、保连倒计时）；
   - 刷机前强校验：GAIA `F0 CORE` 核验目标设备型号 `"MOONDROP MM3A"` 与当前版本、稳定蓝牙模式、已拔除 USB-C 线、交流供电稳定确认，并在发送首字节 `FF15` 前通过 `File::sync_all()`（`fsync`）落盘刷机回执；
   - 收到 `90 8B FF` 进入保连阶段后，采用独立不可取消的保连守卫任务（即使前端/调用方取消 Future 也不主动调用 `disconnect()`，强制保持连接 `>= 5_000 ms` 直至设备自主断连复位）。

#### 2.5 根 `Cargo.toml` 依赖与 Feature 收窄

- 根 `Cargo.toml` 中 `tokio` 默认特征收窄为 `["sync", "time"]`（仅 `mm3a-cli`、`apps/studio/src-tauri` 与测试按需启用 `rt`/`rt-multi-thread`/`macros`）；
- `mm3a-community` 的 `reqwest` 锁定 `default-features = false, features = ["json", "rustls-tls"]` 并置于可选 `client` feature 下（无网络环境或纯 DTO/Schema 消费方零 TLS 依赖）；
- `mm3a-transport` 的 `InMemoryMockTransport` 与测试辅助置于 `mock`/`test-utils` feature 下；`schemars` 派生在所有协议/核心 crate 中统一置于 `schemars` feature 下，降低移动端与精简构建体积。

---

### 3. Tauri 2 + Svelte 5 双窗口与全 5 端设计

1. **消除平行 DTO 与结构化错误**：
   - `apps/studio/src-tauri/Cargo.toml` 直接依赖 `mm3a-protocol`、`mm3a-core` 与 `mm3a-fot`，删除 `src-tauri/src/state.rs` 中的平行枚举与结构副本；
   - 统一对外输出 `StudioSnapshotDto`，必含：
     - `revision: u64`（单调递增版本号，前端丢弃旧乱序快照）；
     - `device: DeviceSnapshot` 与 `capabilities: DeviceCapabilities`（来自 `mm3a-protocol`）；
     - `platform: PlatformCapabilities`（区分 macOS/Windows/Linux/Android/iOS 的传输通道、托盘、快捷键与安全区能力）；
     - `ota: OtaStatusDto`（只读状态投影）；
   - 所有 Tauri Command 统一返回 `Result<T, CommandError>`（结构化 `{ code, message, recoverable, details? }`），禁止字符串裸错或静默回退默认值。
2. **双窗口稳定性、安全清单与最小权限**：
   - `apps/studio/src-tauri/Cargo.toml` 将 `tray-icon` 与桌面插件限定在 `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]`，保证 Android/iOS 构建干净；
   - `main` 窗口拦截 `WindowEvent::CloseRequested`，当 `minimize_to_tray == true` 时调用 `prevent_close()` 并隐藏窗口，避免误退进程丢失托盘与快捷键监听；
   - `popover` 托盘浮窗对 `WindowEvent::Focused(false)` 引入 `150 ms` 防抖（与托盘图标点击时间戳去重），消除 macOS/Linux 上点击托盘图标时闪退重开的竞态；
   - `tauri.conf.json` 配置严格 CSP（禁止 `unsafe-eval`、限制 `connect-src` 为显式允许域名）与最小 Capability 权限集，按 `main`/`popover` 最小化窗口权限；
   - `FirmwareView.svelte` 的 BLE `FF15` 安全刷机清单全部检查项默认**未勾选**（禁止预勾），必须由用户逐项确认：已切换蓝牙模式、已拔除 USB-C 线、交流供电稳定、理解 `90 8B FF` 后需保持连接 ≥ 5 s 不得强断，且本地 `.fot` 校验未通过时硬禁刷写按钮；
   - 当 `capabilities.flash_wear_on_pre_gain == true`（原厂 `1.2.5`）时，控制台高频音量滑块硬锁止并展示清晰的 ADR-002 保护说明与 `v2` 升级引导，绝不向 `HID 0x23` 发起拖动写入。
3. **Svelte 5 多 Store、DI 与全主题/移动端适配**：
   - 将原 `apps/studio/src/lib/studio.svelte.ts` 拆分为职责清晰的多 Store 模块：`device.svelte.ts`（设备快照与指令）、`theme.svelte.ts`（双主题 + Konami 彩蛋 + 纯净监听模式）、`ota.svelte.ts`（刷机向导与进度流）、`automation.svelte.ts`（快捷键与场景规则）、`logs.svelte.ts`（调试日志）；
   - 引入 `StudioTransport` 依赖注入接口（`TauriStudioTransport` 生产实现与 `MockStudioTransport` 浏览器预览/单测实现），彻底解耦业务 Store 与 `window.__TAURI__`；
   - 修复初始化竞态：严格**先注册 `listen('studio://snapshot', ...)` 事件监听，再拉取 `get_studio_snapshot()`**，并按 `revision` 去重合并；
   - 修复 Svelte 5 `$effect` 隐式追踪 `theme` 导致的重复副作用（改用 `untrack` 隔离非依赖写入或拆分为独立单责 `$effect`）；
   - 清理组件内硬编码单主题颜色，100% 走 `app.css` 语义 CSS 变量以同时兼容 `starlight-monitor`、`sakura-sky` 与 `vdsf-overdrive`；移动端视图补充 `env(safe-area-inset-*)` 安全区与触控目标最小尺寸（`44px`）。

---

### 4. 固件补丁工程与验证金字塔设计

1. **声明式补丁编排与静态构建门禁**：
   - 在 `firmware/patches/profiles/` 新增 `v2-lite.toml`、`v2-full.toml` 与 `v2-debug.toml`（声明基线版本、启用的模块、引用 `manifest.json` 洞位 ID、锚点名称与输出配置，其中 `v2-debug.toml` 的 `v2_profile_id = 3` 且仍**严禁**包含 `HID 0x3A` / `MSC 0xF0`）；
   - 新增 `firmware/tools/build_patch.py`，读取 `manifest.json` 与 Profile TOML，执行静态安全门禁：校验基线 SHA-256、验证每处补丁锚点原字节匹配、验证全部洞位在基线中 100% 为零且互不重叠、校验 `boot_loader.bin`/`INFO`/`XRES.bin` 零修改、禁止写入任何 `forbiddenCommands` 对应槽位，并输出校验通过的 `.fot`。
2. **Unicorn 仿真与上游探测加固**：
   - `firmware/tools/mm3a_unicorn_verify.py` 补齐 `0x16000..0x17FFF`（8 KiB，对应 `XCOD+0x01400..0x033FF` 重定位段）RAM 映射，新增 `--patched-fot <path>`（支持直接回归刚构建的 `v2-lite`/`v2-full` 补丁镜像）与 `--require-firmware`（CI 有固件缓存时缺失直接 fail，不允许静默跳过）；
   - `firmware/tools/check_upstream_firmware.py` 改为直接从 `firmware/baselines/manifest.json` 的 `codeCaves` 与 `patchAnchors` 动态加载洞位和锚点（删除硬编码 `V2_CODE_CAVES` 副本），并补齐对 `codeCaves` 对齐/无重叠、`nvramLayout` 合法性及 `forbiddenCommands` 的强校验。
3. **跨层验证金字塔与多平台 CI**：
   - 升级 `scripts/verify.mjs` 纳入：
     1. Rust：`cargo fmt --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、`cargo test --workspace --all-features`（含无默认特性组合检查）；
     2. Web：`pnpm exec biome check .`、`pnpm --filter @mm3a/studio check`、Vitest 单元测试（覆盖 Store/DI/安全清单/防磨损锁止）、`pnpm --filter @mm3a/studio build`；
     3. 跨语言契约互验：Rust 导出 DTO/CLI JSON 夹具与 TypeScript/JSON Schema 双向校验；Python `mm3a_fot_tool.py` 与 Rust `mm3a-fot` 对合成/基线 `.fot` 结构的往返一致性互验；
     4. Firmware：`py_compile`、`check_upstream_firmware.py --check-local`、以及检测到官方 `.fot` 与 Unicorn 时自动执行 `mm3a_unicorn_verify.py --require-firmware`；
   - `.github/workflows/ci.yml` 补齐 Linux / macOS / Windows 三平台矩阵（含 Rust + 前端 + `actionlint`）。

---

## 防变砖边界、Flash 磨损评估、回滚路径与 Unicorn 离线仿真用例

> 本节严格依据 `openspec/config.yaml` 固件与刷机安全硬约束，并对齐 `docs/HARDWARE_PROTOCOL_SPEC.md` 及 `docs/research/reports/11-unified-firmware-v2-blueprint.md`。

### 1. 防变砖边界

- **单 Bank `XCOD` 硬约束（E-15）**：`XCOD`（`NOR 0x002000..0x09A7FF`）为**单 Bank 原地覆写**，仅 `4 KiB` Boot Page（`NOR 0x000000` / `0x001000`）双槽乒乓，且 `boot_loader.bin`（`3,072 B`）无任何 USB/UART/按键救砖代码。
- **永久封锁有线刷机**：`manifest.json`、`mm3a-protocol`、`build_patch.py` 与 UI 均永久禁止 `HID 0x3A` 与 `MSC 0xF0`（`lock_code_fota` 仅锁 `2.5 KiB` `[0x1001B200, 0x1001BC00)`，USB 协议栈位于未锁 XIP，擦写期驱逐必然变砖）。
- **不动不可变敏感区**：所有补丁严禁修改 `boot_header.bin`、`boot_loader.bin`、`INFO`（含 `0xE037` 保护的 6 B 单机 ID `0x152..0x157` 与 22 B 校准参数 `0x227..0x23C`）与 `XRES.bin`。
- **防误标刷机门禁（E-10）**：`.fot` 解析器强制四重校验（`857,088 B`、`FOT\0`、`QUEN`、`0xC6A3A868`、全扇区 CRC-16），在任何协议与 UI 层均不可绕过，彻底拦截误标 `1.2.2` 高通固件（`1,701,412 B`）。
- **防蓝灯死机双保险（ADR-005）**：
  - 主机侧：`BleFf15OtaMachine` 与 `mm3a-core` 异步驱动强制在 `90 8B FF` 后不可取消地保持 BLE 连接 `>= 5_000 ms`，绝不主动断连；
  - 固件侧（Module D）：将 `0x1001B6B6` 复位延迟由 `3000 ms` 缩至 `250 ms`，并将 `0x1001B702` 重定向至位于 iCache 锁定区内的 Cave `C3`（`0x1001BA08`），在已提交状态下直接写 `WDTCON = 0x0A000110` 冷启，永不调用 `0x100219CE` / `unlock_code_fota`。

### 2. SPI NOR Flash 磨损评估（ADR-002 / E-06）

- **原厂 `1.2.5` 风险基线**：内置 16 Mbit SPI NOR Flash 不可更换；Unicorn Check 3 实证每次数值变化的 `HID 0x23` (`PRE_GAIN`) 会经 `msg 0x794` 调用 `cm_save_page` (`0x1003061E`) 立即擦写 Flash，且 `0x01`/`0x04` 实为 No-op。
- **主机侧防护（原厂 `1.2.5`）**：`mm3a-core` 与 `apps/studio` 在 `flash_wear_on_pre_gain == true` 时硬拦截所有 `PreGainWritePurpose::InteractiveVolume` 写入并锁止滑块；`PreGainWritePurpose::PeqHeadroom` 强制最小间隔 `>= 500 ms` 且严格钳位 `[-128.0, 0.0]` dB（E-07）。
- **固件侧防护（`v2-lite` / `v2-full`）**：
  - UAC1 FU2（Module A）与 `HID 0x24` / GAIA `F31` 主音量走 `0x10021020`，`cm_sync = 0` 零即时写盘；
  - `0x1001E1F0` 门控 `msg 0x794`，令 `0x23`/`0x09`/`0x0F` 编辑期 100% 仅写 RAM，仅显式发送 `HID 0x01` 或 `0x04` 时才执行单次 `cm_sync`；
  - `v2_cfg_t` 统一收敛为 Page 0 `0xC0..0xCF` 单条 16 B 原子记录，避免跨页换入擦写。

### 3. 回滚路径

1. **升级中断未达 `90 8B FF`**：若因错误码（`0x01`/`0x03`/`0x0B`/`0x40`）或预检失败终止，读取 `fsync` 刷机回执定位状态；在稳定蓝牙下使用 `token = 0xFFFFFFFF` 重新发起干净的官方 `1.2.5` 或目标镜像刷写（严禁跨端续传，E-13）。
2. **`90 8B FF` 后发生蓝灯僵死（仅可能出现在从原厂 `1.2.5` 首次升级时）**：静候 10 秒确认新 Boot Slot 已提交，随后通过后置旋钮长按 2 秒断电重启即可进入新固件。
3. **自定义固件回退至官方原厂 `1.2.5`**：将音箱切回稳定蓝牙模式（物理旋钮或 BLE `F23 = 0`），拔除 USB-C 线，在应用回滚向导或 CLI 中加载经 SHA-256 (`e5e65eb5...`) 锁定的官方 `MM3A-1.2.5.fot` 经 BLE `FF15` 刷回。因 `v2_cfg_t` 位于原厂未使用的 Page 0 `0xC0..0xCF`，原厂 `1.2.5` 冷启后自动忽略该区域，零残留副作用。

### 4. Unicorn 离线仿真回归用例清单

任何固件补丁发布或上真机前，必须通过 `firmware/tools/mm3a_unicorn_verify.py`（含 `0x16000..0x17FFF` 与 `0x24000..0x2BC00` 完整 RAM 重定位映射）以下必测用例：

1. **Case U-01（Module A — UAC1 FU2 描述符与 17 档零磨损音量）**：调用 `0x1000C526(cfg=6)` 断言 `wTotalLength == 203`、`FU ID=2` 位于 `buf[0x27..0x30]`；遍历 `0x1000CE36` 全部 17 档（`-45.0..0.0 dB`）与越界 `+1.0 dB` 断言单调映射 `0..16` 且 `cm_sync == 0`；验证 `0x1000CE28` 静音/取消静音。
2. **Case U-02（Module B — `HID 0x23` 零磨损门控与 `0x01`/`0x04` 真实提交）**：连续执行 `0x23`/`0x09`/`0x0F` → `msg 0x794`，断言 `cm_sync == 0`；随后发送 `0x01`/`0x04`，断言 `cm_sync` 准确触发且 `v2_flash_commit_req` 清零。
3. **Case U-03（Module B — `HID 0x30` / `0x39` Hub `Gu()` 合规与动态休眠）**：验证 `4B 80 30 00` / `4B 80 39 00` 均返回 `reply[3] == 0x01`；验证 `0x30` 写入调用 `0x1001D6DA` 并落盘 `v2_cfg_t`；验证 `RAM 0x2BB90` `sleep_tick_gate` 在禁休眠时 1,200 tick 不触发待机，在启用并设置 `0x2A = 60 s` 后第 60/61 tick 准确息灯与待机。
4. **Case U-04（Module B — LED 缩放与快照/关机定时修复）**：验证 `0x100285B8` 在 `bri=0` 全黑与自定义 RGB 缩放准确；验证 `0x2E` 在 `0xFFFFFFFF` 时返回 `4B 80 2E 02 00 00`；验证 `0x26` 24 B 快照与 `0x24` 易失主音量。
5. **Case U-05（Module C — Guard v2 白名单与 GAIA `F31` ≤ 20 B）**：在 AUX（`mode=7`）与 USB（`mode=6`, `usb_keepalive_en=0/1`）下断言 `F23/F30/F5/F31` 按白名单放行、`F31 op 0x07` 下行长度 `== 20 B`，且 `FF15`/`F24`/`F16`/`CORE`/Prepared Write 在非稳定 BT 态 100% 拦截返回 `ATT 0x08`。
6. **Case U-06（Module D — 蓝灯死机防线与双槽往返）**：模拟 `90 8B FF` 提交后立即触发 BLE 断连 (`0x10021A80`)，断言 `0x100219CE` 与 `0x10035ACA` (`unlock_code_fota`) 命中次数严格为 `0` 且 `WDTCON (0x68)` 写入 `0x0A000110`；模拟中途取消则正常解锁清理；验证 `stock 1.2.5 → v2-full → stock 1.2.5` 1,674 块往返保留 `0x152..0x157` 与 `0x227..0x23C`。

---

## Risks / Trade-offs

- **[Risk] Trait 对象化带来轻微动态分发开销** → **Mitigation**：MM3A USB HID / BLE 通信间隔在 `4..250 ms` 量级，vtable 调度耗时可忽略；换取多设备管理、热插拔与可插拔 Mock 测试的显著收益。
- **[Risk] 移除 `src-tauri` 平行状态模型会导致前端 TypeScript 类型大范围联动改动** → **Mitigation**：通过 `api/` 与 Rust 契约夹具测试在编译期与 CI 一次性捕获全部字段差异，杜绝运行时静默 `undefined`。
- **[Risk] CI 机器无法内置专有官方 `.fot` 二进制导致 Unicorn 测试在公开 CI 中跳过** → **Mitigation**：`scripts/verify.mjs` 区分公开 CI（执行合成 `.fot` Python↔Rust 互验 + 全部 Rust/Web 离线门禁）与本地/私有 Runner（检测到 `MM3A_OFFICIAL_FW_DIR` 或 `--require-firmware` 时强制执行完整 Unicorn 回归）。
- **[Risk] MOONDROP Hub 社区 API 为公开逆向接口，服务端字段可能变动** → **Mitigation**：`api/moondrop-community/openapi.json` 显式声明容错边界与未知字段忽略策略，配合 `mm3a-community` 契约单测与显式错误透传。

## Migration Plan

1. **Batch 0（本次变更）**：提交 OpenSpec 四件套、`api/` 契约、修正后的 `docs/HARDWARE_PROTOCOL_SPEC.md` 与升格后的 `firmware/baselines/manifest.json`，所有校验全绿后开放下游并行。
2. **Batch 1（并行）**：按本设计并行实施 Rust 核心底座（`protocol`→`fot`/`transport`→`core`/`community`）与固件工具链（`profiles/*.toml`、`build_patch.py`、Unicorn 与 `check_upstream_firmware.py`）。
3. **Batch 2（并行）**：实施 `apps/studio`（`src-tauri` DTO 统一 + Svelte 5 多 Store/DI/安全清单）与 `mm3a-cli`（`DeviceBackend` + `api/cli-json/` 信封）。
4. **Batch 3（收尾）**：升级 `scripts/verify.mjs` 与 `.github/workflows/ci.yml`，跑通全绿 `make verify` 并归档本 OpenSpec 变更。

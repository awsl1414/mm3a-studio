# transport-and-core Specification

## Purpose

定义跨平台对象安全传输层（`mm3a-transport`）与双轨核心控制器（`mm3a-core`）的物理身份门控、单拥有者串行并发、代际围栏、纯 BLE 能力探测、PEQ 防爆音写入与异步 OTA 驱动行为规范。

## Requirements

### Requirement: 传输层 Trait 必须对象安全并统一支持 GAIA 与 MTU 协商
`mm3a-transport` SHALL 提供对象安全的 `HidTransport`、`BleTransport` 与 `GaiaTransport`（统一 BLE + RFCOMM），支持 `Arc<dyn ...>` 热插拔并暴露 `negotiated_mtu() -> usize`；根 `Cargo.toml` 中 `tokio` 默认仅启用 `sync,time`，`mock`/`test-utils`/`schemars` MUST 通过 feature 门控。

#### Scenario: 运行时动态替换多台 MM3A 传输句柄
- **WHEN** 上层控制器使用 `Arc<dyn HidTransport>` 与 `Arc<dyn BleTransport>` 注册或热切换不同设备实例
- **THEN** 无需重编译泛型类型即可完成多设备切换与单元测试 Mock 注入

### Requirement: USB 物理身份门控必须拆分为两级 Fail-Closed 校验
`mm3a-transport` MUST 将 USB 校验拆分为 `verify_usb_device_fail_closed`（所有 HID 读写必过：校验 `35D8:012E`、`Report 0x4B`、非空 `hid_usb_ancestor_path`，`identity() == None` 强制拒绝）与 `verify_audio_output_ancestor_match`（仅桌面音量键拦截要求音频输出与 HID 同祖先）。

#### Scenario: 缺少物理身份的 HID 传输被强制拒绝
- **WHEN** 一个 `HidTransport` 实例的 `identity()` 返回 `None` 或缺少 Report ID `0x4B` 声明
- **THEN** `verify_usb_device_fail_closed` MUST 返回 `IdentityRejection` 错误并阻断写入

#### Scenario: 桌面默认音频输出为耳机时仍允许调节 MM3A 灯光与 PEQ
- **WHEN** 系统默认音频输出不是 MM3A，但 MM3A USB HID 设备已通过 `verify_usb_device_fail_closed`
- **THEN** 控制器 SHALL 允许主控台读写 PEQ/LED/休眠配置，仅在系统音量键拦截入口拒绝接管音量键

### Requirement: BLE 物理身份门控必须禁止仅凭广播名放行
`mm3a-transport` MUST 提供 `verify_ble_fail_closed`，校验非空外设标识与目标 MM3A GATT 服务 UUID，禁止仅凭广播名包含 `"MM3A"` 或原厂占位序列号（勘误 E-09）放行控制。

#### Scenario: 仅广播名含 MM3A 但缺少目标 GATT 服务的外设被拒绝
- **WHEN** 某 BLE 外设广播名为 `"MM3A"` 但未暴露目标 GAIA/FOTA 服务或缺少外设标识
- **THEN** `verify_ble_fail_closed` MUST 返回 `IdentityRejection` 错误

### Requirement: 单拥有者串行队列、代际围栏与时序基线
`mm3a-core` 的 `Mm3aController` SHALL 通过单拥有者异步串行队列协调所有硬件 I/O，在每次读写入口强制校验 `ActivationFence` 代际号（`deactivate(old_gen)` MUST 幂等），并由 `ControllerTiming` 维护完整实测时序（查询 50 ms、PEQ 25 ms、预设 150 ms、Flash 提交 200 ms、唤醒稳定 1000 ms、原厂 `PRE_GAIN` 500 ms）。

#### Scenario: 休眠触发代际翻转后旧代际请求立即中止
- **WHEN** 系统进入休眠递增 `ActivationFence` 代际号后，旧代际句柄尝试发起 HID 写入
- **THEN** 控制器 MUST 立即拒绝该请求并返回 `CoreError::StaleGeneration`

### Requirement: 支持纯 BLE 能力探测、WebHID 串包检测与写后对账
`Mm3aController::probe_capabilities()` MUST 支持纯 BLE 通道（面向 iOS 及蓝牙无线模式），通过 `F0 CORE`/`F23`/`F30`/`F31` 判定 `FirmwareTrack`；在非蓝牙输入源背景态下，新版 `v2` 固件放行严格 4 字节只读 `F0 CORE`（`op ∈ {0x01, 0x04, 0x05}`）直接完成型号与版本核验，同时对尚未放行 `F0` 返回 Guard v2 `ATT 0x08` 的旧版 `v2-full`/`v2-debug` 保留 `F31 op 0x07` 紧凑快照容错回退（`F31` 同样不可用时严格 fail-closed）。HID 读回发现 `buf[2] != expected_cmd` MUST 返回显式 WebHID 串包冲突错误；关键写入 MUST 执行读回对账（`PRE_GAIN` 允许 `<= 0.03 dB` 量化容差）。

#### Scenario: 仅连接 BLE 时准确探测 v2-full 能力
- **WHEN** 在无 USB HID 的 iOS 环境下连接已刷 `v2-full` 的 MM3A 并调用 `probe_capabilities()`
- **THEN** 控制器 MUST 通过 BLE GAIA 识别为 `FirmwareTrack::CustomV2Full` 并解锁无线控制位图

#### Scenario: 切源抖动期间 F31 首次超时不误降级为 V2Lite
- **WHEN** `probe_via_ble()` 探测 `F31 op 0x07` 首次发生瞬态超时抖动（生产时序读超时 `>= 1,000 ms`）
- **THEN** 控制器 MUST 执行短退避复探，避免误将 `V2Full` 静默降级为 `V2Lite`

### Requirement: BLE 非 BT 背景态 FF14 懒订阅与快速切源防断联保护
`NativeBleTransport` 与 `mm3a-core` SHALL 在非蓝牙背景态下消除重连死锁与快速切源 USB 断联：
- `NativeBleTransport` 连接期 MUST 仅强制订阅 GAIA TX (`1102`)；对 OTA TX (`FF14`) 在命中 Guard v2 `ATT 0x08` 时暂置未订阅并在进入蓝牙 OTA 写入前按需懒订阅；
- `SessionState` MUST 在当前连接代际内缓存 `usb_keepalive_ram_armed` 避免重复抢发 `F31 op 0x09`；BLE 切源交互读超时 MUST 放宽至 `1,200 ms` 并支持 3 次退避重试（`250 / 400 / 600 ms`）；
- 成功切源后 MUST 进入实例级后台轮询静默保护窗（`>= 2,000 ms`），避免非强制轮询插队抢锁；上层 `device_service` 严禁因单次 `ble_timeout` 自杀式踢断健康 BLE 句柄（须连续 `>= 3` 次超时且轻量探活失败后才驱逐）。

#### Scenario: 连续快速切源遇到固件忙超时不踢断健康 BLE 连接
- **WHEN** 纯 BLE 模式下快速连续切换输入源且单次交互出现 `ble_timeout`
- **THEN** `device_service` MUST 保留当前健康 BLE 句柄，切源通道通过缓存保活与退避重试平稳恢复，零重连死锁

#### Scenario: 浏览器 WebHID 并发占用触发显式串包告警
- **WHEN** 发送 `HID 0x0F` GET 后排空读之外收到 `4B 80 23 02 ...` 非预期命令回包
- **THEN** 控制器 MUST 返回显式串包冲突错误并提示关闭浏览器版 MOONDROP Hub

### Requirement: PEQ 安全写入与异步 BLE FF15 OTA 驱动必须具备故障恢复与不可取消保连
`apply_peq_bands` MUST 前置校验 `0..=7` 频段完整性、强守原厂 Flash 磨损防护、在异常时自动恢复 `-128.0 dB` 压低前的 `PRE_GAIN`，且 `v2` 保存仅发单次 `0x01`。异步 OTA 驱动 MUST 核验 GAIA `CORE`、蓝牙模式、拔 USB-C、交流供电稳定与 `fsync` 回执，采用实机验证的 `20 ms` 默认分片流控（macOS CoreBluetooth 具备 `1 s` 写卡顿自恢复与 `10 s` 写入硬超时），经 `watch` 流上报进度，并在 `90 8B FF` 后通过不可取消守卫保连 `>= 5_000 ms`。

#### Scenario: PEQ 中途写入失败自动恢复 PRE_GAIN
- **WHEN** `apply_peq_bands` 已将 `PRE_GAIN` 压低至 `-128.0 dB` 并在写入第 4 段时遭遇传输超时
- **THEN** 控制器 MUST 自动回写进入前的 `PRE_GAIN` 值，再向调用方返回原始传输错误

#### Scenario: OTA 收到终块确认后调用方取消任务仍维持 5 秒保连
- **WHEN** 异步 OTA 驱动收到 `90 8B FF` 后调用方立即取消外部 Future
- **THEN** 内部保连守卫 MUST 继续维持 BLE 连接至少 `5,000 ms` 或直到设备主动断连，绝不主动下发 `disconnect()`

### Requirement: 控制器必须经轨道感知单一策略注册表执行持久化与临时语义
`Mm3aController` SHALL 使用 `mm3a-protocol` 导出的 `switch_persistence_policy_for_track`、`PersistenceMode`、`VolumeCommand` 与 `MuteAction` 驱动 `HID`/`GAIA` 命令发送，严禁对强制仅临时项下发持久化标记、严禁在 `v2-lite` 下伪装 `LrReverse` 支持 `Temporary` 模式、严禁将 `OffTimer` 借道 `AutoSleep` 触发 NVRAM 刷盘。

#### Scenario: 控制器按策略注册表为蓝牙游戏模式默认下发临时语义
- **WHEN** 调用方未显式覆盖 `PersistenceMode` 而请求开启蓝牙游戏模式
- **THEN** `Mm3aController` MUST 按注册表默认下发 `PersistenceMode::Temporary`（`persist = 0`），避免非预期 NVRAM 擦写

#### Scenario: 控制器拒绝将强制仅临时项标记为持久化或对 v2-lite LrReverse 下发临时模式
- **WHEN** 调用方尝试以 `PersistenceMode::Persistent` 设置一键单声道下混或倒计时关机定时器，或在 `FirmwareTrack::V2Lite` 上以 `PersistenceMode::Temporary` 设置 `LrReverse`
- **THEN** `Mm3aController` MUST 在下发传输层前返回强类型策略/能力拒绝错误

### Requirement: 自定义固件 v2 必须支持零磨损相对 PRE_GAIN 微调而原厂 1.2.5 严格拦截
`Mm3aController` SHALL 在 `FirmwareTrack::V2Lite`/`V2Full`/`V2Debug` 上提供相对 `PRE_GAIN` dB 微调（按 `1/60 dB` 计算并钳位至 `[-128.0, 0.0]` dB，零即时写盘）；在原厂 `1.2.5` 上 MUST 严格阻断并返回 `FLASH_PROTECTION_BLOCKED`。

#### Scenario: v2 轨道执行相对 PRE_GAIN 微调并正确钳位至负增益区间
- **WHEN** 连接 `v2-full` 且当前 `PRE_GAIN` 为 `-1.5 dB` 时调用相对微调 `+2.0 dB`
- **THEN** 控制器 MUST 将目标值钳位至 `0.0 dB`（绝不写入正值）并零即时刷盘发送

#### Scenario: 原厂 1.2.5 调用相对 PRE_GAIN 微调被 Flash 保护硬锁止
- **WHEN** 连接原厂 `1.2.5` 时调用相对 `PRE_GAIN` 微调接口
- **THEN** 控制器 MUST 立即阻断请求并返回 `FLASH_PROTECTION_BLOCKED`，零 HID 写入发出

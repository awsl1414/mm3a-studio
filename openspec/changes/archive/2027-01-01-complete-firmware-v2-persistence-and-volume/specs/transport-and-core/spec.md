# transport-and-core Delta Specification

## Purpose

要求 `mm3a-core` 统一经 `switch_persistence_policy_for_track` 策略注册表与强类型 `PersistenceMode` / `VolumeCommand` 编排设备控制，在自定义固件 `v2` 上提供零 Flash 磨损的相对 `PRE_GAIN` dB 微调，原厂 `1.2.5` 持续硬锁止，并在 `v2-debug` 写入后严格核验 `HID 0x3E sub 1` 环形日志事件。

## ADDED Requirements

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

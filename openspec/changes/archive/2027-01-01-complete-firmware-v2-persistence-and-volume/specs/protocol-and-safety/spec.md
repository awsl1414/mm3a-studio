# protocol-and-safety Delta Specification

## Purpose

在 `mm3a-protocol` 中新增 `V2NvramExtConfig` (`v2_cfg_ext`) 16 B 编解码、强类型策略与音量枚举（`PersistenceMode`、`VolumeCommand`、`MuteAction`、`SwitchPersistencePolicy`、`switch_persistence_policy_for_track`），并扩展 `HID 0x24..0x3E` 与 `BLE GAIA F31 op 0x0A..0x0F` 精确线协议及严格参数校验。

## MODIFIED Requirements

### Requirement: 完整支持 v2 NVRAM 配置与扩展快照解码
`mm3a-protocol` SHALL 提供 `V2NvramConfig`（`v2_cfg_t`，`0xC0..0xCF`，魔数 `0x3256`）与 `V2NvramExtConfig`（`v2_cfg_ext`，`0xD0..0xDF`，魔数 `0x4532`、`schema_ver == 1`、`ext_flags` 仅 `bit0=multipoint_labs, bit1=bt_game_mode` 且拒绝 `bit2..7`、`left/right_trim_steps` `0..=480`、`reserved[7]`、CRC-8/SMBUS `poly 0x07`）编解码，并支持 `HID 0x26 page=0/1`、`HID 0x29` 与 `BLE GAIA F31`（`op 0x01..0x0F`），`v2_profile_id == 3` MUST 解码为 `FirmwareTrack::V2Debug`。

#### Scenario: v2_cfg_t CRC-8 损坏时被拒绝
- **WHEN** 解码一个字节被篡改的 16 字节 `v2_cfg_t` 缓冲区
- **THEN** 解码器 MUST 返回校验和错误，禁止返回部分解析结果

#### Scenario: v2_cfg_t 与 v2_cfg_ext CRC-8 损坏、未定义标志位或越界时被 fail-closed 拒绝
- **WHEN** 解码魔数错误、`schema_ver != 1`、`ext_flags & 0xFC != 0`、CRC-8 字节被篡改或 `left_trim_steps == 481` 的 `v2_cfg_ext` 缓冲区
- **THEN** 解码器 MUST 返回强类型校验错误，禁止返回部分解析结果或静默截断

#### Scenario: GAIA F31 op 0x0A..0x0F 入站 BLE RX 编码严格不超过 12 字节且回复精确解码
- **WHEN** `mm3a-protocol` 编码 `GAIA F31 op 0x0A..0x0F` 任意合法入站 BLE RX 指令（含最长 `op 0x0F sub 1` 平衡写入 `10 B`）并解码 `op 0x0A`（`18 B`）与 `op 0x0E`（`[mp_en, ldac_forced_off]`）回复
- **THEN** 生成的 BLE RX PDU 总长度 MUST `<= 12` 字节（满足 Guard v2 上限与 20 B ATT 上限），非法 `op >= 0x10` 被编码器拒绝，错误位 `op | 0x80` 被映射为 `ProtocolError::GaiaDeviceError`

## ADDED Requirements

### Requirement: 协议层必须提供强类型持久化、音量与静音枚举及轨道感知单一策略注册表
`mm3a-protocol` SHALL 唯一定义 `PersistenceMode`（`Temporary` / `Persistent`）、`MuteAction`（`Unmute` / `Mute` / `Toggle` / `Unchanged`）、`VolumeCommand`（`Absolute` / `RelativeStep` / `MuteOnly`）、`SwitchPersistencePolicy`（`DualMode` / `TemporaryOnly` / `PersistentOnly`）与轨道感知函数 `switch_persistence_policy_for_track`，杜绝跨层裸布尔参数与平行策略表。

#### Scenario: 轨道感知策略注册表如实反映 v2-full 与 v2-lite 的固件真实能力
- **WHEN** 上层查询 `V2Full` 与 `V2Lite` 下的蓝牙游戏模式、一拖二 Labs、L/R 互换与单声道下混策略定义
- **THEN** `V2Full` 下游戏模式 MUST 返回 `DualMode { default_mode: Temporary }`，一拖二与 L/R 互换 MUST 返回 `DualMode { default_mode: Persistent }`；`V2Lite` 下 L/R 互换 MUST 返回 `PersistentOnly`；单声道下混、`HID 0x2E` 与 `v2_debug_armed` MUST 恒返回 `TemporaryOnly`

### Requirement: 协议层必须精确编解码音量三模式与双模式开关可选 persist 字节
`mm3a-protocol` SHALL 按唯一规范编解码 `HID 0x24` 与 `GAIA F31 op 0x04` 的绝对模式（`[vol, mute, persist]`，其中 `persist=1` 落盘原厂 Page 0 `0x04`，`muted` 永不持久化）、相对模式（`[0xFE, delta: -16..=+16, unmute_on_up]`）与仅静音模式（`[0xFF, mute: 0|1|2]`，编码前拒绝 `MuteOnly(MuteAction::Unchanged)`），并支持 `HID 0x25`/`0x29`/`0x2A`/`0x30`/`0x39`/`0x3C sub 1,4`/`0x3D sub 1` 的可选 `persist` 字节（仅接受 `0|1`）。

#### Scenario: 音量三模式编码合法且拒绝越界参数与 MuteOnly(Unchanged)
- **WHEN** 调用方编码 `VolumeCommand::RelativeStep { delta: -3, unmute_on_up: true }`、`VolumeCommand::MuteOnly(MuteAction::Toggle)`、`VolumeCommand::Absolute { level: 17, .. }`、`VolumeCommand::RelativeStep { delta: 17, .. }` 与 `VolumeCommand::MuteOnly(MuteAction::Unchanged)`
- **THEN** 前两者 MUST 分别编码为 `[0xFE, 0xFD, 0x01]` 与 `[0xFF, 0x02]`；越界 `level`/`delta` 与 `MuteOnly(MuteAction::Unchanged)` MUST 返回 `ProtocolError`

### Requirement: 协议层必须提供 LedMode 三模式编解码、v2_cfg_t 互斥校验与 DebugRingEvent 强类型事件解码
`mm3a-protocol` SHALL 唯一定义 `LedMode::{Stock, CustomRgb, VuRhythm}`（对应 `HID 0x25` / `GAIA F31 op 0x05/0x06` `mode = 0/1/2` 与 `v2_cfg_t.flags bit2=0x04 / bit6=0x40`）及 `DebugRingEvent`（覆盖 `0xC1..0xC4`/`0xCE` EP0 事件、`0xD0..0xDF` I2C 事件、`0xE0..0xE2` 代理事件与 `Custom(u8)`）。
- `V2NvramConfig`、`LedMode::from_v2_flags` 与 `boot_config` 编解码器 MUST fail-closed 拒绝 `bit7 != 0` 或 `(flags & 0x44) == 0x44`。

#### Scenario: LedMode 与 DebugRingEvent 全边界往返并拒绝互斥标志与非法模式码
- **WHEN** 调用方编解码 `LedMode::VuRhythm`、`flags = 0x44` / `0x80`、`mode = 3` 以及全部 `0x00..=0xFF` 环形事件字节
- **THEN** `mode = 2` 与 `flags = 0x40` MUST 正确往返，`mode >= 3`、`flags & 0x44 == 0x44` 与 `flags & 0x80 != 0` MUST 返回 `ProtocolError`，且 `DebugRingEvent::from_byte`/`as_byte` MUST 对全部 256 字节满足无损双射

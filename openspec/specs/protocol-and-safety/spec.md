# protocol-and-safety Specification

## Purpose

定义 MM3A 协议层（`mm3a-protocol`）与固件容器/OTA 引擎（`mm3a-fot`）的精确线协议编解码、不可绕过的硬件安全红线（防 Flash 磨损、防误标刷机、禁有线刷机、防蓝灯死机）以及零 panic 确定性行为规范。

## Requirements

### Requirement: BLE GAIA F5 PEQ 编解码必须对齐固件实证
`mm3a-protocol` SHALL 按 `1.2.5/XCOD` 二进制实证编码 `BLE GAIA F5` (`0x0A06`)：载荷为 `[start_band, end_band, pregain_be16, bands...]`，其中 `pregain_be16` 使用 `1/60 dB` 并钳位至 `[-128.0, 0.0]` dB，滤波器类型 MUST 按 `XCOD+0x97AFC`（`[0xFF, 0x03, 0x00, 0x04, 0x01, 0x02]`）映射。

#### Scenario: BLE GAIA F5 单段写入编码符合 15 B 线协议
- **WHEN** 调用方对频段 `3`、`pre_gain_db = -3.5`、滤波类型 `Peak` 编码 `BLE GAIA F5` (`0x0A06`) 写入帧
- **THEN** 生成的 BLE RX PDU 总长度 MUST 为 `15` 字节（`<= 20 B`），载荷前 4 字节为 `[0x03, 0x03, pregain_hi, pregain_lo]`，且滤波类型字节等于 `0x00`

### Requirement: 20 B 长度上限必须仅约束入站 BLE RX
`mm3a-protocol` MUST 仅在入站 BLE GATT RX (`1101`) 编码时强制 `<= 20 B` 上限；下行 BLE TX 通知解码（如 `F5 0x0A05` 60 B 全量 PEQ、`F0 0x0001` 23 B 能力表）与 Classic RFCOMM 帧收发（上限 240 B）SHALL 放行超过 20 字节的合法 PDU。

#### Scenario: BLE 下行长通知与 RFCOMM 长帧不被 20 B 误拦截
- **WHEN** `mm3a-protocol` 解码一条 64 字节的 `F5 0x0A05` BLE 下行通知或编码一条 64 字节的 Classic RFCOMM 帧
- **THEN** 编解码器 MUST 成功解析或封装该帧，而仅在尝试将 `> 20 B` 帧编码为入站 BLE RX 时返回 `ProtocolError::BleGaiaPduTooLarge`

### Requirement: 永久封锁高危有线刷机并限制原厂清配对关机旁路
`mm3a-protocol` MUST 拒绝构造或编码任何 `HID 0x3A`（`USB_HID_OTA`）与 `MSC 0xF0` 指令；原厂 `HID 0x05`（`BT_CLEAR_POWEROFF`，勘误 E-11）MUST 仅允许经显式危险确认类型构造；协议层全部生产路径 MUST 零 `.expect()` / `.unwrap()` panic。

#### Scenario: 尝试通过调试或原始入口构造 HID 0x3A 被硬拒绝
- **WHEN** 任意调用方尝试编码命令号为 `0x3A` 的 HID `0x4B` 帧
- **THEN** 编码器 MUST 返回强类型错误拒绝生成帧字节

#### Scenario: 构造 HID 0x05 必须显式提供危险确认标记
- **WHEN** 调用方未携带显式危险确认凭证请求发送 `HID 0x05`
- **THEN** 系统 MUST 拒绝构造；仅当传入显式确认类型时才允许编码 `4B 01 05 01 04`

### Requirement: 完整支持 v2 NVRAM 配置与扩展快照解码
`mm3a-protocol` SHALL 提供 `V2NvramConfig`（`v2_cfg_t`，`0xC0..0xCF`，魔数 `0x3256`）与 `V2NvramExtConfig`（`v2_cfg_ext`，`0xD0..0xDF`，魔数 `0x4532`、`schema_ver == 1`、`ext_flags` 仅 `bit0=multipoint_labs, bit1=bt_game_mode` 且拒绝 `bit2..7`、`left/right_trim_steps` `0..=480`、`reserved[7]`、CRC-8/SMBUS `poly 0x07`）编解码，支持 `HID 0x26 page=0/1`、`HID 0x29` 与 `BLE GAIA F31`（`op 0x01..0x10`），且 `v2_profile_id == 3` MUST 统一解码为 `v2-debug`。

#### Scenario: v2_cfg_t CRC-8 损坏时被拒绝
- **WHEN** 解码一个字节被篡改的 16 字节 `v2_cfg_t` 缓冲区
- **THEN** 解码器 MUST 返回校验和错误，禁止返回部分解析结果

#### Scenario: v2_cfg_t 与 v2_cfg_ext CRC-8 损坏、未定义标志位或越界时被 fail-closed 拒绝
- **WHEN** 解码魔数错误、`schema_ver != 1`、`ext_flags & 0xFC != 0`、CRC-8 字节被篡改或 `left_trim_steps == 481` 的 `v2_cfg_ext` 缓冲区
- **THEN** 解码器 MUST 返回强类型校验错误，禁止返回部分解析结果或静默截断

#### Scenario: GAIA F31 op 0x0A..0x0F 入站 BLE RX 编码严格不超过 12 字节且回复精确解码
- **WHEN** `mm3a-protocol` 编码 `GAIA F31 op 0x0A..0x0F` 任意合法入站 BLE RX 指令（含最长 `op 0x0F sub 1` 平衡写入 `10 B`）并解码 `op 0x0A`（`18 B`）与 `op 0x0E`（`[mp_en, ldac_forced_off]`）回复
- **THEN** 生成的 BLE RX PDU 总长度 MUST `<= 12` 字节（满足 Guard v2 上限与 20 B ATT 上限），非法 `op >= 0x11` 被编码器拒绝，错误位 `op | 0x80` 被映射为 `ProtocolError::GaiaDeviceError`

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

### Requirement: .fot 容器必须执行不可绕过的四重 fail-closed 校验
`mm3a-fot` MUST 同时校验 `.fot` 精确大小 `857,088` 字节、`FOT\0` 魔数、`QUEN` Boot Tag、`0xC6A3A868` ROM Product ID、`XCOD`（净载荷 `0x00C00..0x989FF`）与 `XRES`（净载荷 `0x98E00..0xCFBFF` + 末尾 `0x600` 填充）全量 CRC-16 及镜像头一致性，遇到误标 `1.2.2`（`1,701,412 B`）等异常 MUST 立即拒绝。

#### Scenario: 误标 1.2.2 固件被 fail-closed 拦截
- **WHEN** 向 `mm3a-fot` 提交大小为 `1,701,412` 字节或 ROM Product ID 非 `0xC6A3A868` 的文件
- **THEN** 解析器 MUST 返回 `FotError` 拒绝接收，且不得提供跳过校验的选项

### Requirement: sans-I/O BLE FF15 OTA 状态机必须精确对齐线协议
`mm3a-fot` SHALL 提供无 I/O `BleFf15OtaMachine`：依次执行 Auth `CC AA 55 EE 12 19 E4`（无回复）→ Version `91 00 01` 匹配 `91 00 01 40 00` → Start `91 01 02 40 00 <token:u32 LE>` 校验 14 B 回复 → 1,674 块分片（`seq` 从 `2` 起算、首片 `A0`、续片 `20`）→ 终块匹配 `90 8B FF` → 进入 `HoldingPostCommit`（`>= 5_000 ms`）。

#### Scenario: FF15 OTA 状态机精准处理 14 B Start 回复与 seq=2 分片
- **WHEN** 状态机收到 `91 00 01 40 00` 后发送 `token = 0xFFFFFFFF` 并收到 14 字节 `ready=1, block=512, peer_limit=244` 回复
- **THEN** 状态机 MUST 从 `seq = 2` 输出首块 `A0 02 ...` 及续片 `20 03 ...`，并在第 1,674 块收到 `90 8B FF` 后转入 `HoldingPostCommit` 状态

# native-transport-and-autoeq Specification

## Purpose

定义 `mm3a-protocol` 的 `v2.1` 精确编解码、8 段安全 AutoEQ 求解器与 Equalizer APO/REW 双向文本互通，`mm3a-fot` 的纯 Rust 离线补丁应用引擎，以及 `mm3a-transport` 基于真实 `hidapi`/`btleplug` 的跨平台传输与两级 Fail-Closed 身份门控规范。

## Requirements

### Requirement: mm3a-protocol 必须提供 v2.1 扩展帧唯一真相源编解码
`mm3a-protocol` SHALL 在 `constants`、HID 与 BLE GAIA 模块中提供 `HID 0x3B`（VU 与蓝牙遥测）、`HID 0x3C`（BT 游戏模式、远程进配对、不关机清 PDL、一拖二 Labs 门控）与 `HID 0x3D`（`0.05 dB` L/R 平衡与一键单声道 `-3 dB` 下混）及对应 `GAIA F31` 扩展的零 I/O 编解码。
- L/R 平衡编码 MUST 拒绝任何正增益（`> 0.0 dB`）或超出 `[-24.0, 0.0]` dB 范围的值；一拖二 Labs 编码 MUST 校验 LDAC 互斥标志位；所有入站 BLE RX 帧 MUST 严格 `<= 20 B`。

#### Scenario: 拒绝正增益 L/R 平衡与未声明 LDAC 互斥的一拖二编码
- **WHEN** 调用方尝试编码 `+0.5 dB` 的 `HID 0x3D` L/R 平衡请求或未设置 `force_disable_ldac` 的开启一拖二 `HID 0x3C` 请求
- **THEN** 编码器 MUST 返回 `ProtocolError::InvalidParameter`，绝不生成越界帧

### Requirement: mm3a-protocol 必须内置 8 段安全 AutoEQ 求解器与 Equalizer APO / REW 双向解析器
`mm3a-protocol` SHALL 提供纯 Rust、零外部数值依赖的 8 段 AutoEQ 求解器与 Equalizer APO / REW 文本解析/序列化器。
- AutoEQ 求解器 MUST 支持 `hifi`、`monitor`、`movie`、`vocal` 四条目标曲线，输出最多 8 段有效 `PeqBand` 以及严格钳位至 `[-128.0, 0.0]` dB 的防削波 `recommended_pre_gain_db`（绝不产生正值，勘误 E-07）。
- Equalizer APO / REW 解析器 MUST 支持标准 `Preamp:` 与 `Filter N:` 语法并可无损回写标准文本；启用段数超过 8 段时 MUST 显式报错。

#### Scenario: AutoEQ 对含低频峰谷的实测频响输出安全 8 段 PEQ 与负值余量
- **WHEN** 输入包含 80 Hz 驻波峰与目标曲线 `monitor` 的实测频响数据调用 AutoEQ 求解器
- **THEN** 求解器 MUST 输出不超过 8 段的有效 `PeqBand`，使求解后目标误差 RMS 低于求解前，且 `recommended_pre_gain_db <= 0.0`

#### Scenario: Equalizer APO 文本解析、往返序列化与超限拦截
- **WHEN** 输入合法的 8 段 Equalizer APO / REW 文本执行解析再格式化
- **THEN** 解析结果与二次解析结果在频率、Q 值、增益与滤波器类型上 MUST 保持一致
- **AND** 当输入包含 9 个及以上启用滤波器段时解析器 MUST 返回显式 `ProtocolError`

### Requirement: mm3a-fot 必须提供与 Python 工具链同构的纯 Rust 离线补丁应用引擎
`mm3a-fot` SHALL 提供零 I/O 的离线补丁应用引擎，供桌面端与 Android/iOS 移动端在无 Python 运行时环境下基于用户提供的官方 `MM3A-1.2.5.fot` 本地构建自定义 `.fot`。
- 补丁引擎 MUST 消费内嵌的 `manifest.json`，逐项执行 E-10 与基线 SHA-256 校验、禁用指令 `0x3A`/`0xF0` 拦截、洞位合法性校验、`expect_bytes` 核验、不可变区保护、可选 `XRES` 静音包重定向、LFSR 重加密与全量 CRC 回读自检。

#### Scenario: 纯 Rust 离线补丁引擎校验失败时 fail-closed 拒收
- **WHEN** 向 `mm3a-fot` 补丁引擎传入 `expect_bytes` 不匹配的补丁规格或官方误标 `1.2.2`（`1,701,412 B`）输入镜像
- **THEN** 引擎 MUST 返回结构化 `FotError` 且不产出部分打包字节

### Requirement: mm3a-transport 必须提供基于 hidapi 的跨平台 NativeHidTransport
`mm3a-transport` SHALL 在 `native-hid` feature 下提供对象安全的 `NativeHidTransport`：
- 枚举 `VID 0x35D8 / PID 0x012E` 时 MUST 解析原始 Report Descriptor 校验包含 `[0x85, 0x4B]`；
- MUST 在专用阻塞工作线程执行 `hidapi` I/O（不阻塞异步执行器），按平台采集物理 USB 祖先路径（Linux `sysfs` / macOS `IOKit` / Windows `SetupAPI`），并在每次 GET 前执行最多 64 次非阻塞排空读。

#### Scenario: 缺少 Report 0x4B 或物理祖先路径的 USB 设备被 Fail-Closed 拒绝
- **WHEN** `NativeHidTransport` 检测到报告描述符缺少 `[0x85, 0x4B]` 或无法确定物理 USB 祖先路径
- **THEN** 传输层 MUST 拒绝将其识别为合法 MM3A 控制端点并由 `verify_usb_device_fail_closed` 返回 `IdentityRejection`

### Requirement: mm3a-transport 必须提供基于 btleplug 的跨平台 NativeBleTransport
`mm3a-transport` SHALL 在 `native-ble` feature 下提供对象安全的 `NativeBleTransport`：
- 扫描连接时 MUST 严格校验 GATT Service `00001100-...` 或 `0000FF12-...`（严禁仅凭广播名含 `"MM3A"` 放行），暴露协商 ATT MTU 并路由 GAIA (`1101/1102`) 与 OTA (`FF15/FF14`) 收发通知。

#### Scenario: 仅名称包含 MM3A 但缺少 GATT 服务的 BLE 设备被 Fail-Closed 拒绝
- **WHEN** `NativeBleTransport` 扫描到广播名含 `"MM3A"` 但未暴露 `1100` 与 `FF12` 服务的蓝牙外设
- **THEN** 传输层 MUST 拒绝建连并由 `verify_ble_fail_closed` 返回 `IdentityRejection`

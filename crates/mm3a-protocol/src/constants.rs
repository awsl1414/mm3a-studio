//! 已验证的硬件、`USB HID 0x4B`、`BLE GAIA`、`Classic RFCOMM` 与 `BLE FF15 OTA` 常量定义。
//! 适用于水月雨 MOONDROP MM3A（`MD-SP-007`，Bluetrum `BT8961B` + 双 `ACM8625S`）。

use serde::{Deserialize, Serialize};

/// USB 厂商 ID（`0x35D8`，MOONDROP / Bluetrum MM3A）。
pub const USB_VID: u16 = 0x35D8;
/// USB 产品 ID（`0x012E`，MM3A）。
pub const USB_PID: u16 = 0x012E;
/// 暴露 `0x4B` 报告的厂商自定义 HID Usage Page。
pub const HID_USAGE_PAGE: u16 = 0x008C;
/// 固件唯一接受的 USB HID Report ID（`0x54` 会在 `0x1000C06A` 被直接丢弃）。
pub const HID_REPORT_ID: u8 = 0x4B;
/// 固定 64 字节 USB 中断 HID 报告长度（含首字节 `0x4B`）。
pub const HID_REPORT_LEN: usize = 64;
/// `USB HID 0x4B` 固定头部长度（`[report_id, op, cmd, len]`）。
pub const HID_HEADER_LEN: usize = 4;
/// `USB HID 0x4B` 单帧最大有效载荷长度（`64 - 4 = 60 B`）。
pub const HID_MAX_PAYLOAD_LEN: usize = HID_REPORT_LEN - HID_HEADER_LEN;

/// HID 操作码：主机向设备写入。
pub const HID_OP_WRITE: u8 = 0x01;
/// HID 操作码：主机发起读取或设备返回读取响应。
pub const HID_OP_READ: u8 = 0x80;
/// 每次 GET 前排空陈旧 HIDAPI 队列项的非阻塞读取上限（ADR-007）。
pub const HID_STALE_DRAIN_LIMIT: usize = 64;

/// 永久禁止的 USB HID 有线刷机命令号（单 Bank `XCOD` 变砖风险，勘误 E-15）。
pub const HID_CMD_FORBIDDEN_USB_OTA: u8 = 0x3A;
/// 永久禁止的 USB MSC SCSI 有线刷机命令号（勘误 E-15）。
pub const MSC_CMD_FORBIDDEN_SCSI_OTA: u8 = 0xF0;
/// 原厂清蓝牙配对并立即关机命令号（勘误 E-11，禁止通过通用原始帧旁路发送）。
pub const HID_CMD_BT_CLEAR_POWEROFF: u8 = 0x05;
/// 原厂 `HID 0x05` 固定载荷字节（触发清蓝牙配对并进入关机 `MODE = 12`）。
pub const HID_BT_CLEAR_POWEROFF_PAYLOAD: u8 = 0x04;
/// `HID 0x24` / `GAIA F31 op 0x04` 写主音量时表示相对步进模式的哨兵字节（`0xFE`）。
pub const HID_MASTER_VOL_RELATIVE_SENTINEL: u8 = 0xFE;
/// `HID 0x24` / `GAIA F31 op 0x04` 写主音量时表示仅修改静音态（不改音量）的哨兵字节（`0xFF`）。
pub const HID_MASTER_VOL_MUTE_ONLY_SENTINEL: u8 = 0xFF;
/// `HID 0x24` / `GAIA F31` 写主音量时表示保持当前静音态不变的哨兵值。
pub const HID_MASTER_VOL_MUTE_UNCHANGED: u8 = 0xFF;
/// `HID 0x24` / `GAIA F31` 写主音量时表示翻转当前静音态的操作码（`2`）。
pub const HID_MASTER_VOL_MUTE_TOGGLE: u8 = 0x02;
/// `VolumeCommand::RelativeStep` 允许的最小相对步进（`-100`，具体设备边界由 `validate_for_max` 约束）。
pub const MASTER_VOL_DELTA_MIN: i8 = -100;
/// `VolumeCommand::RelativeStep` 允许的最大相对步进（`+100`，具体设备边界由 `validate_for_max` 约束）。
pub const MASTER_VOL_DELTA_MAX: i8 = 100;
/// 开机默认输入源哨兵值：沿用关机前的最后输入源。
pub const BOOT_SOURCE_FOLLOW_LAST: u8 = 0xFF;

/// `HID 0x26` 原子快照页号：Page 0 核心设备状态。
pub const HID_SNAPSHOT_PAGE_STATUS: u8 = 0;
/// `HID 0x26` 原子快照页号：Page 1 实时立体声 VU 遥测。
pub const HID_SNAPSHOT_PAGE_VU: u8 = 1;
/// `v2` 原子快照 Page 0（及 F31 紧凑快照）协议魔数版本字节。
pub const V2_SNAPSHOT_PAGE0_MAGIC: u8 = 0x20;
/// `v2` 原子快照 Page 1（VU 遥测）协议魔数版本字节。
pub const V2_SNAPSHOT_PAGE1_MAGIC: u8 = 0x21;
/// `v2` 固件 Profile ID：`v2-lite`。
pub const V2_PROFILE_ID_LITE: u8 = 1;
/// `v2` 固件 Profile ID：`v2-full`。
pub const V2_PROFILE_ID_FULL: u8 = 2;
/// `v2` 固件 Profile ID：`v2-debug`（只读诊断扩展）。
pub const V2_PROFILE_ID_DEBUG: u8 = 3;
/// 硬件 VU 峰值削波判定阈值（`u16` 满量程 `0xFFFF` 的近削波门槛）。
pub const VU_CLIPPING_PEAK_THRESHOLD: u16 = 0xFE00;

/// `HID 0x23`（`PRE_GAIN`）读取响应标准载荷长度。
pub const HID_PRE_GAIN_RSP_LEN: u8 = 2;
/// `HID 0x09`（`PEQ_BAND`）读写标准载荷长度。
pub const HID_PEQ_BAND_PAYLOAD_LEN: u8 = 11;
/// `HID 0x24`（`MASTER_VOL`）读取响应标准载荷长度。
pub const HID_MASTER_VOL_RSP_LEN: u8 = 3;
/// `HID 0x25`（`LED_CTRL`）读取响应标准载荷长度。
pub const HID_LED_CTRL_RSP_LEN: u8 = 5;
/// `HID 0x29`（`BOOT_CONFIG`）读取响应标准载荷长度。
pub const HID_BOOT_CONFIG_RSP_LEN: u8 = 3;
/// `HID 0x2A`（`SLEEP_TIMEOUT`）读取响应标准载荷长度。
pub const HID_SLEEP_TIMEOUT_RSP_LEN: u8 = 3;
/// `HID 0x2E`（`OFF_TIMER`）`v2-full` 读取响应标准载荷长度。
pub const HID_OFF_TIMER_V2_RSP_LEN: u8 = 2;
/// `HID 0x26`（`STATUS_SNAPSHOT`）Page 0/1 响应载荷长度。
pub const HID_SNAPSHOT_PAYLOAD_LEN: u8 = 24;
/// `HID 0x3B`（`v2.1 VU_TELEMETRY`）读取响应标准载荷长度（14 B）。
pub const HID_VU_TELEMETRY_V21_RSP_LEN: u8 = 14;
/// `HID 0x3C`（`v2.1 BT_CTRL`）子操作码：读/写蓝牙低延迟游戏模式。
pub const HID_BT_CTRL_SUBOP_GAME_MODE: u8 = 0x01;
/// `HID 0x3C`（`v2.1 BT_CTRL`）子操作码：远程进入蓝牙配对。
pub const HID_BT_CTRL_SUBOP_ENTER_PAIRING: u8 = 0x02;
/// `HID 0x3C`（`v2.1 BT_CTRL`）子操作码：不关机清除蓝牙配对表 PDL。
pub const HID_BT_CTRL_SUBOP_CLEAR_PDL: u8 = 0x03;
/// `HID 0x3C`（`v2.1 BT_CTRL`）子操作码：蓝牙一拖二 Labs 开关。
pub const HID_BT_CTRL_SUBOP_MULTIPOINT_LABS: u8 = 0x04;
/// `HID 0x3C` 触发型子操作（远程配对 / 清 PDL）固定确认载荷字节。
pub const HID_BT_CTRL_ACTION_CONFIRM: u8 = 0x01;
/// `HID 0x3C` 游戏模式读取响应标准载荷长度（`[0x01, en, lat_lo, lat_hi]`）。
pub const HID_BT_CTRL_GAME_MODE_RSP_LEN: u8 = 4;
/// `HID 0x3C` 蓝牙一拖二 Labs 读取响应标准载荷长度（`[0x04, multipoint_en, ldac_en]`）。
pub const HID_BT_CTRL_MULTIPOINT_RSP_LEN: u8 = 3;
/// `HID 0x3D` / `GAIA F31 op 0x0F`（`v2.1 ACOUSTIC_CAL`）子操作码：0.05 dB L/R 平衡衰减微调。
pub const HID_ACOUSTIC_SUBOP_LR_BALANCE: u8 = 0x01;
/// `HID 0x3D` / `GAIA F31 op 0x0F`（`v2.1 ACOUSTIC_CAL`）子操作码：一键单声道 `-3 dB` 下混。
pub const HID_ACOUSTIC_SUBOP_MONO_DOWNMIX: u8 = 0x02;
/// `v2-debug` `HID 0x3D` 受控诊断 I2C 读/写子操作码（绝不占用 `0x3A`/`0x05`）。
pub const HID_DEBUG_SUBOP_ACM_I2C_READ: u8 = 0x80;
pub const HID_DEBUG_SUBOP_ACM_I2C_WRITE: u8 = 0x81;
/// 主/右箱 `ACM8625S` 8 位 I2C 写地址（丝印 `MX3-000`）。
pub const ACM8625S_ADDR_MASTER_RIGHT: u8 = 0x58;
/// 副/左箱 `ACM8625S` 8 位 I2C 写地址（驱动 Z-DIN4 无源左箱）。
pub const ACM8625S_ADDR_SLAVE_LEFT: u8 = 0x5C;
/// `ACM8625S` 合法页号上限（`0x00..=0x0F`）。
pub const ACM8625S_MAX_PAGE: u8 = 0x0F;
/// `ACM8625S` 单次受控 I2C 读写字节上限。
pub const ACM8625S_MAX_IO_LEN: usize = 16;
/// `HID 0x3D` L/R 平衡读取响应标准载荷长度（`[0x01, l_lo, l_hi, r_lo, r_hi]`）。
pub const HID_LR_BALANCE_RSP_LEN: u8 = 5;
/// `HID 0x3D` 一键单声道下混读取响应标准载荷长度（`[0x02, en]`）。
pub const HID_MONO_DOWNMIX_RSP_LEN: u8 = 2;
/// `v2-debug` `HID 0x3E`（`DEBUG_AGENT`）子操作码：查询或武装/解除调试代理（`v2_debug_armed`）。
pub const HID_DEBUG_AGENT_SUBOP_ARM: u8 = 0x00;
/// `v2-debug` `HID 0x3E`（`DEBUG_AGENT`）子操作码：读取或写入 5 字节诊断环形日志。
pub const HID_DEBUG_AGENT_SUBOP_RING_LOG: u8 = 0x01;
/// `v2-debug` `HID 0x3E`（`DEBUG_AGENT`）子操作码：只读白名单 RAM 窥探（1..=16 字节）。
pub const HID_DEBUG_AGENT_SUBOP_RAM_PEEK: u8 = 0x02;
/// `HID 0x3E sub_op 0` 状态读取响应标准载荷长度（`[0x00, armed, ring_head]`）。
pub const HID_DEBUG_AGENT_ARM_RSP_LEN: u8 = 3;
/// `HID 0x3E sub_op 1` 环形诊断日志有效条目数（`0x2BBFB..0x2BBFF`，5 B）。
pub const HID_DEBUG_AGENT_RING_LOG_LEN: usize = 5;
/// `HID 0x3E sub_op 1` 环形日志读取响应标准载荷长度（`[0x01, head, b0..b4]`）。
pub const HID_DEBUG_AGENT_RING_LOG_RSP_LEN: u8 = 7;
/// `HID 0x3E sub_op 2` 单次只读白名单 RAM 窥探最小字节数。
pub const HID_DEBUG_AGENT_PEEK_MIN_LEN: u8 = 1;
/// `HID 0x3E sub_op 2` 单次只读白名单 RAM 窥探最大字节数。
pub const HID_DEBUG_AGENT_PEEK_MAX_LEN: u8 = 16;
/// `v2-debug` `HID 0x3E` / `0x3D` / UAC1 EP0 自动环形诊断日志事件码（严格对齐 `v2_common.inc`）。
pub const V2_DBG_EVT_EP0_SET_MUTE: u8 = 0xC1;
pub const V2_DBG_EVT_EP0_SET_VOL: u8 = 0xC2;
pub const V2_DBG_EVT_EP0_GET_CUR: u8 = 0xC3;
pub const V2_DBG_EVT_EP0_GET_RANGE: u8 = 0xC4;
pub const V2_DBG_EVT_EP0_OTHER: u8 = 0xCE;
pub const V2_DBG_EVT_DISARM: u8 = 0xE0;
pub const V2_DBG_EVT_ARM: u8 = 0xE1;
pub const V2_DBG_EVT_PEEK: u8 = 0xE2;
pub const V2_DBG_EVT_I2C_READ: u8 = 0xD0;
pub const V2_DBG_EVT_I2C_WRITE: u8 = 0xD1;
pub const V2_DBG_EVT_I2C_NACK: u8 = 0xDE;
pub const V2_DBG_EVT_I2C_BLOCK: u8 = 0xDF;

/// BLE GATT ATT 错误码：Guard v2 在非蓝牙背景态拒绝操作（`Insufficient Authorization`）。
pub const BLE_ATT_ERR_INSUFFICIENT_AUTH: u8 = 0x08;

/// `BLE GAIA` 通用设备错误码：不支持的命令（`COMMAND_NOT_SUPPORTED`）。
pub const GAIA_ERR_NOT_SUPPORTED: u8 = 0x01;
/// `BLE GAIA` 通用设备错误码：非法参数（`INVALID_PARAMETER`）。
pub const GAIA_ERR_INVALID_PARAMETER: u8 = 0x05;

/// `v2-debug` 固件 `HID 0x3E sub_op 2` 唯一允许的 4 个只读安全 RAM 窗口 `[start, end_exclusive)`。
/// 严格对齐 `firmware/patches/src/module_debug.S` `.Lpeek_win_tbl`。
pub const DEBUG_RAM_PEEK_WHITELIST_WINDOWS: [(u32, u32); 4] = [
    (0x0002_BBE0, 0x0002_BC00), // R1 v2 RAM 镜像与易失控制块
    (0x0004_E4C0, 0x0004_E5C0), // MODE / SYS / SOURCE
    (0x0001_4240, 0x0001_4500), // VU / ATT / OTA 标志
    (0x0004_1700, 0x0004_1800), // BT 延迟与 A2DP 遥测
];

/// BLE GAIA GATT 服务 UUID（`00001100-...`）。
pub const GAIA_SERVICE_UUID: &str = "00001100-d102-11e1-9b23-00025b00a5a5";
/// BLE GAIA RX 特征 UUID（主机写入命令）。
pub const GAIA_RX_CHAR_UUID: &str = "00001101-d102-11e1-9b23-00025b00a5a5";
/// BLE GAIA TX 特征 UUID（音箱发送通知）。
pub const GAIA_TX_CHAR_UUID: &str = "00001102-d102-11e1-9b23-00025b00a5a5";
/// Bluetrum / MOONDROP GAIA 厂商前缀（`0x001D`）。
pub const GAIA_VENDOR_ID: u16 = 0x001D;
/// Bluetrum（中科蓝讯）Bluetooth SIG 广播厂商 ID（`0x0642`，真机空服务广播探针候选识别用）。
pub const BLUETRUM_BLE_COMPANY_ID: u16 = 0x0642;
/// 固件在 `0x10021682` 硬截断的入站 BLE GAIA RX 最大长度（`min(len, 0x14)`）。
///
/// 该上限仅约束主机→设备 BLE GATT RX 写入，不限制下行 BLE TX 通知与 Classic RFCOMM。
pub const BLE_GAIA_MAX_RX_LEN: usize = 20;
/// Classic Bluetooth RFCOMM GAIA 队列单帧上限（`0x25508` 队列支持 4 × 240 B）。
pub const RFCOMM_GAIA_MAX_LEN: usize = 240;
/// BLE ATT 头部字节数（`opcode + handle`，有效载荷 = `MTU - 3`）。
pub const BLE_ATT_HEADER_LEN: usize = 3;
/// BLE 默认协商 MTU（对应最大 244 B ATT 载荷）。
pub const BLE_DEFAULT_MTU: usize = 247;
/// GAIA PDU 头部长度（`[vendor_hi, vendor_lo, feature_byte, op]`）。
pub const GAIA_PDU_HEADER_LEN: usize = 4;
/// Classic RFCOMM GAIA 帧起始字节（SOF）。
pub const RFCOMM_GAIA_SOF: u8 = 0xFF;
/// Classic RFCOMM GAIA 协议版本 3。
pub const RFCOMM_GAIA_VER_3: u8 = 3;
/// Classic RFCOMM GAIA 协议版本 4。
pub const RFCOMM_GAIA_VER_4: u8 = 4;
/// Classic RFCOMM `spp_guard` 要求的固定 flags 字节（`0x00`）。
pub const RFCOMM_GAIA_FLAGS_ZERO: u8 = 0x00;
/// Classic RFCOMM GAIA 最小合法帧长度（4 B 外层头 + 4 B GAIA PDU 头）。
pub const RFCOMM_GAIA_MIN_FRAME_LEN: usize = 8;
/// GAIA 响应操作码错误标志位（`bit 7`）。
pub const GAIA_OP_ERROR_BIT: u8 = 0x80;
/// GAIA 响应操作码低 7 位掩码。
pub const GAIA_OP_CODE_MASK: u8 = 0x7F;
/// GAIA 设备忙碌 / 操作进行中错误码（`IN_PROGRESS`）。
pub const GAIA_ERR_IN_PROGRESS: u8 = 0x07;
/// GAIA F30 响应状态前缀标记字节。
pub const GAIA_F30_STATUS_TAG: u8 = 0xFF;
/// GAIA F5 内部单段 PEQ 结构长度（`RAM 0x24FF0` 每段 7 B）。
pub const GAIA_F5_INTERNAL_BAND_LEN: usize = 7;
/// GAIA F5 `0x0A06` 单段 PEQ 请求载荷长度（4 B 头字段 + 7 B 单段）。
pub const GAIA_F5_SINGLE_BAND_PAYLOAD_LEN: usize = 11;
/// GAIA F5 `0x0A06` 单段 PEQ 带显式 `apply_now` 标志请求载荷长度（11 B + 1 B）。
pub const GAIA_F5_SINGLE_BAND_APPLY_PAYLOAD_LEN: usize = 12;
/// GAIA F5 `0x0A05` page=0 全量 8 段 PEQ 响应载荷长度（4 B 头字段 + 8 × 7 B）。
pub const GAIA_F5_ALL_BANDS_PAYLOAD_LEN: usize = 60;
/// GAIA F5 `0x0A05` page=1 扩展 10 段 PEQ 响应载荷长度（4 B 头字段 + 10 × 7 B）。
pub const GAIA_F5_EXT_BANDS_PAYLOAD_LEN: usize = 74;
/// GAIA F31 `op 0x07` 紧凑原子快照载荷长度（不含 4 B PDU 头）。
pub const GAIA_F31_COMPACT_SNAPSHOT_PAYLOAD_LEN: usize = 16;
/// GAIA F31 紧凑快照 `sr_ldac` 字节中采样率编码位掩码（低 4 位）。
pub const COMPACT_SR_CODE_MASK: u8 = 0x0F;
/// GAIA F31 紧凑快照 `sr_ldac` 字节中 18 段硬件 PEQ 能力位（bit 4）。
pub const COMPACT_CAP_PEQ_18BAND: u8 = 0x10;
/// GAIA F31 紧凑快照 `sr_ldac` 字节中 `0..=100` 精细主音量能力位（bit 5）。
pub const COMPACT_CAP_FINE_VOL_100: u8 = 0x20;
/// GAIA F31 紧凑快照 `sr_ldac` 字节中 LDAC 高解析标志位（最高位）。
pub const COMPACT_LDAC_HIRES_BIT: u8 = 0x80;
/// `HID 0x26 page=1` 扩展能力位图 `p[12..14]` 中 18 段硬件 PEQ 能力位（bit 0）。
pub const HID_CAP_PEQ_18BAND: u16 = 0x0001;
/// `HID 0x26 page=1` 扩展能力位图低字节 `p[12]` 中 `0..=100` 精细主音量能力位（bit 1，精确上限位于 `p[13]`）。
pub const HID_CAP_FINE_VOL_100: u8 = 0x02;
/// `BLE GAIA F23 op 0x03`（`GET_BUILD_INFO`）响应载荷长度（`[profile_id, rev_lo, rev_hi, compat_flags]`）。
pub const GAIA_F23_BUILD_INFO_RSP_LEN: usize = 4;
/// `FirmwareBuildInfo.compat_flags` 位 0：支持对称 18 段硬件 PEQ（`v2-full` / `v2-debug`）。
pub const V2_COMPAT_FLAG_PEQ_18BAND: u8 = 0x01;
/// `FirmwareBuildInfo.compat_flags` 位 1：支持 `0..=100` 精细主音量（`v2-lite` / `v2-full` / `v2-debug`）。
pub const V2_COMPAT_FLAG_FINE_VOL_100: u8 = 0x02;
/// `FirmwareBuildInfo.compat_flags` 位 2：支持按需只读诊断代理（`v2-debug`）。
pub const V2_COMPAT_FLAG_DEBUG_AGENT: u8 = 0x04;

/// BLE FOTA GATT 服务 UUID（`0000FF12-...`）。
pub const OTA_SERVICE_UUID: &str = "0000FF12-0000-1000-8000-00805F9B34FB";
/// BLE FOTA TX 通知特征 UUID（`FF14`）。
pub const OTA_TX_CHAR_UUID: &str = "0000FF14-0000-1000-8000-00805F9B34FB";
/// BLE FOTA RX 无响应写入特征 UUID（`FF15`）。
pub const OTA_RX_CHAR_UUID: &str = "0000FF15-0000-1000-8000-00805F9B34FB";
/// BLE `FF15` / Classic SPP FOTA 固定 7 字节认证前导码（无设备回复）。
pub const OTA_AUTH_HANDSHAKE: [u8; 7] = [0xCC, 0xAA, 0x55, 0xEE, 0x12, 0x19, 0xE4];
/// BLE `FF15` Step 2 版本查询帧。
pub const OTA_VERSION_QUERY: [u8; 3] = [0x91, 0x00, 0x01];
/// BLE `FF15` Step 2 期望的设备版本回复（版本 `0x0040` u16 LE）。
pub const OTA_VERSION_REPLY: [u8; 5] = [0x91, 0x00, 0x01, 0x40, 0x00];
/// Bluetrum OTA 引擎协议版本号（`0x0040`）。
pub const OTA_ENGINE_VERSION: u16 = 0x0040;
/// BLE `FF15` 数据分片起始序号（`0x02`，每发一个分片按 `mod 256` 递增）。
pub const OTA_DATA_SEQ_START: u8 = 2;
/// BLE `FF15` 单片 ATT 载荷最小安全下限（默认 BLE 23 B MTU 减去 3 B ATT 头）。
pub const OTA_MIN_ATT_PAYLOAD: usize = 20;
/// BLE `FF15` 单片 ATT 载荷硬上限（244 B，实际再与对端及本端 MTU 载荷取最小）。
pub const OTA_MAX_ATT_PAYLOAD: usize = 244;
/// BLE `FF15` Step 3 Start 请求/回复固定 3 字节前缀。
pub const OTA_START_PREFIX: [u8; 3] = [0x91, 0x01, 0x02];
/// BLE `FF15` Step 3 Start 请求总字节数（`91 01 02 40 00 <token:u32 LE>`）。
pub const OTA_START_REQ_LEN: usize = 9;
/// BLE `FF15` Step 3 Start 回复总字节数。
pub const OTA_START_REPLY_LEN: usize = 14;
/// BLE `FF15` 块确认/错误通知首字节操作码。
pub const OTA_ACK_OPCODE: u8 = 0x90;
/// BLE `FF15` 块确认通知最小长度（`[0x90, blk_seq, status]`）。
pub const OTA_ACK_MIN_LEN: usize = 3;
/// BLE `FF15` 块确认状态码：成功。
pub const OTA_STATUS_OK: u8 = 0x00;
/// BLE `FF15` 块确认状态码：终块校验通过并提交。
pub const OTA_STATUS_FINAL_COMMIT: u8 = 0xFF;
/// BLE `FF15` 每 512 B 块首片操作码。
pub const OTA_FRAG_FIRST_OPCODE: u8 = 0xA0;
/// BLE `FF15` 每块首片头部长度（`A0 <seq> <offset:u32 LE> <size:u32 LE>`）。
pub const OTA_FRAG_FIRST_HDR_LEN: usize = 10;
/// BLE `FF15` 每块续片操作码。
pub const OTA_FRAG_CONT_OPCODE: u8 = 0x20;
/// BLE `FF15` 每块续片头部长度（`20 <seq>`）。
pub const OTA_FRAG_CONT_HDR_LEN: usize = 2;
/// 全部 1,674 个分块通过回读 CRC 校验后固件发送的终块提交确认帧。
pub const OTA_FINAL_COMMIT_ACK: [u8; 3] = [0x90, 0x8B, 0xFF];
/// 默认全新会话 FOTA Token，避免与 Classic SPP `MD5[:4]` 跨端续传冲突（勘误 E-13）。
pub const OTA_DEFAULT_TOKEN: u32 = 0xFFFF_FFFF;
/// 收到 `90 8B FF` 后主机端必须维持 BLE 连接的最短时长，防止原厂 1.2.5 蓝灯死机。
pub const OTA_MIN_POST_COMMIT_HOLD_MS: u64 = 5_000;

/// 原厂 `1.2.5` 与旧版 `v2.0`/`v2.1` 硬件主音量档位上限（`0..=16`，对应 `-45.0..=0.0 dB`）。
pub const MASTER_VOL_MAX_LEGACY: u8 = 16;
/// 统一自定义固件 `v2.2+` 精细硬件主音量档位上限（`0..=100`，`0.50 dB/步`，对应 `-50.0..=0.0 dB`）。
pub const MASTER_VOL_MAX_FINE: u8 = 100;
/// 历史基线硬件主音量上限常量别名（`16`，供原厂/旧版保守默认值与兼容调用方使用）。
pub const MASTER_VOL_MAX: u8 = MASTER_VOL_MAX_LEGACY;
/// 原厂与旧版 16 档主音量总衰减跨度（dB，`0..=16` 对应 `-45.0..=0.0 dB`）。
pub const MASTER_VOL_RANGE_DB_LEGACY: f32 = 45.0;
/// `v2.2+` 100 档精细主音量总衰减跨度（dB，`0..=100` 对应 `-50.0..=0.0 dB`，`0.50 dB/步`）。
pub const MASTER_VOL_RANGE_DB_FINE: f32 = 50.0;
/// 历史基线主音量衰减跨度常量别名（`45.0 dB`）。
pub const MASTER_VOL_RANGE_DB: f32 = MASTER_VOL_RANGE_DB_LEGACY;

/// 返回指定主音量档位上限对应的总衰减跨度（dB：`>= 100` 档返回 `50.0`，否则返回 `45.0`）。
pub const fn master_volume_range_db(max_vol: u8) -> f32 {
    if max_vol >= MASTER_VOL_MAX_FINE {
        MASTER_VOL_RANGE_DB_FINE
    } else {
        MASTER_VOL_RANGE_DB_LEGACY
    }
}

/// 将硬件主音量档位确定性映射为有限显示衰减值（dB，SSOT）。
///
/// - `max_vol == 100`（`v2.2+` 精细主音量）：线性 `0.50 dB/步`，`0..=100` 映射至 `-50.0..=0.0 dB`；
/// - `max_vol == 16`（原厂 `1.2.5` / 旧版 `v2.0`/`v2.1`）：线性 `-45.0..=0.0 dB`；
/// - 异常 `max_vol == 0` 输入时回退按传统 16 档跨度计算，永不产生 `NaN` 或 `-inf`。
pub fn master_volume_step_to_db(step: u8, max_vol: u8) -> f32 {
    let effective_max = if max_vol == 0 {
        MASTER_VOL_MAX_LEGACY
    } else {
        max_vol
    };
    let range_db = master_volume_range_db(effective_max);
    let clamped = step.min(effective_max);
    (f32::from(clamped) / f32::from(effective_max)) * range_db - range_db
}
/// 左右声道平衡微调下限（dB）。
pub const LR_BALANCE_MIN_DB: f32 = -6.0;
/// 左右声道平衡微调上限（dB）。
pub const LR_BALANCE_MAX_DB: f32 = 6.0;
/// 左右声道平衡微调步进（dB）。
pub const LR_BALANCE_STEP_DB: f32 = 0.05;
/// `v2.1` `HID 0x3D` 左右声道硬件衰减下限（dB，严禁正增益）。
pub const LR_BALANCE_ATTEN_MIN_DB: f32 = -24.0;
/// `v2.1` `HID 0x3D` 左右声道硬件衰减上限（0.0 dB，严禁正增益）。
pub const LR_BALANCE_ATTEN_MAX_DB: f32 = 0.0;
/// `v2.1` `HID 0x3D` 0.05 dB 硬件衰减步数上限（`480 × 0.05 = 24.00 dB`）。
pub const LR_BALANCE_MAX_STEPS: u16 = 480;
/// `AutoEQ` 求解器默认采样率（Hz）。
pub const AUTOEQ_DEFAULT_SAMPLE_RATE_HZ: f64 = 48_000.0;
/// `AutoEQ` 求解器默认最大允许单段正向增益（dB）。
pub const AUTOEQ_DEFAULT_MAX_BOOST_DB: f32 = 6.0;
/// `AutoEQ` 求解器单段最小衰减（dB）。
pub const AUTOEQ_MIN_GAIN_DB: f32 = -12.0;
/// `AutoEQ` 求解器 Q 值下限（防过宽相移）。
pub const AUTOEQ_MIN_Q: f32 = 0.3;
/// `AutoEQ` 求解器 Q 值上限（与硬件 `HID 0x09` `PEQ_Q_MAX` 对齐）。
pub const AUTOEQ_MAX_Q: f32 = PEQ_Q_MAX;
/// Equalizer APO / REW 缺省二阶滤波器 Q 值（Butterworth `1 / sqrt(2)`）。
pub const APO_DEFAULT_Q: f32 = 0.707;
/// 自定义无信号自动休眠超时下限（秒）。
pub const SLEEP_TIMEOUT_MIN_SEC: u16 = 60;
/// 自定义无信号自动休眠超时上限（秒）。
pub const SLEEP_TIMEOUT_MAX_SEC: u16 = 65_534;
/// 原厂固件默认无信号待机超时秒数（`timeout_sec == 0` 时生效）。
pub const SLEEP_TIMEOUT_STOCK_DEFAULT_SEC: u16 = 1_139;
/// 倒计时关机定时器启用时最小分钟数。
pub const OFF_TIMER_MIN_MINUTES: u8 = 1;
/// 倒计时关机定时器启用时最大分钟数。
pub const OFF_TIMER_MAX_MINUTES: u8 = 254;
/// 提示音音量上限（百分比 `0..=100`）。
pub const PROMPT_TONE_VOLUME_MAX: u8 = 100;
/// WS2812B LED 全局亮度上限（`0xFF = 100%`）。
pub const LED_BRIGHTNESS_MAX: u8 = 0xFF;
/// `v2` NVRAM 与 LED 默认自定义 RGB 初值。
pub const V2_NVRAM_DEFAULT_CUSTOM_RGB: [u8; 3] = [10, 10, 10];
/// 原厂与 `v2-lite` 用户 `PEQ` 默认频段数量（`0..=7`）。
pub const PEQ_BAND_COUNT: usize = 8;
/// 原厂与 `v2-lite` 用户 `PEQ` 最大合法频段索引（`0..=7`）。
pub const PEQ_BAND_MAX_INDEX: u8 = 7;
/// `v2-full` / `v2-debug` 原生解锁的对称硬件 `PEQ` 最大频段数量（`0..=17`）。
pub const PEQ_BAND_COUNT_MAX: usize = 18;
/// 扩展区（NVRAM Page 8 `0x840..0x88B` / `R2`）承载的附加 `PEQ` 频段数量（`8..=17`）。
pub const PEQ_BAND_EXT_COUNT: usize = 10;
/// 18 段硬件 `PEQ` 最大合法频段索引（`0..=17`）。
pub const PEQ_BAND_MAX_INDEX_EXT: u8 = 17;
/// 用户 `PEQ` 合法中心频率下限（Hz）。
pub const PEQ_FREQ_MIN_HZ: u16 = 20;
/// 用户 `PEQ` 合法中心频率上限（Hz）。
pub const PEQ_FREQ_MAX_HZ: u16 = 20_000;
/// 用户 `PEQ` 合法 Q 值下限。
pub const PEQ_Q_MIN: f32 = 0.1;
/// 用户 `PEQ` 合法 Q 值上限。
pub const PEQ_Q_MAX: f32 = 10.0;
/// 用户 `PEQ` 合法单段增益下限（dB）。
pub const PEQ_GAIN_MIN_DB: f32 = -18.0;
/// 用户 `PEQ` 合法单段增益上限（dB）。
pub const PEQ_GAIN_MAX_DB: f32 = 12.0;

/// `SYS+0x52`（`*(u8*)0x4E53E`）采样率码：48 kHz。
pub const SYS52_RATE_48K: u8 = 0;
/// `SYS+0x52` 采样率码：44.1 kHz。
pub const SYS52_RATE_44K1: u8 = 1;
/// `SYS+0x52` 采样率码：96 kHz。
pub const SYS52_RATE_96K: u8 = 10;
/// `SYS+0x52` 采样率码：88.2 kHz。
pub const SYS52_RATE_88K2: u8 = 11;

/// 固件内部 `MODE`（`*(u8*)0x4E4C0`）：蓝牙模式。
pub const INTERNAL_MODE_BT: u8 = 4;
/// 固件内部 `MODE`：USB Audio 激活态。
pub const INTERNAL_MODE_USB: u8 = 6;
/// 固件内部 `MODE`：AUX 模拟输入。
pub const INTERNAL_MODE_AUX: u8 = 7;
/// 固件内部 `MODE`：同轴数字输入。
pub const INTERNAL_MODE_COAX: u8 = 8;
/// 固件内部 `MODE`：光纤数字输入。
pub const INTERNAL_MODE_OPTICAL: u8 = 9;
/// 固件内部 `MODE`：USB 等待主机枚举态。
pub const INTERNAL_MODE_USB_WAIT_ENUM: u8 = 19;

/// 定点 `Q8.8` 缩放系数（`f64`）。
pub const Q88_SCALE_F64: f64 = 256.0;
/// 定点 `Q8.8` 缩放系数（`f32`）。
pub const Q88_SCALE_F32: f32 = 256.0;
/// 定点 `Q12`（`GAIA F5` Q 值）缩放系数（`f64`）。
pub const Q12_SCALE_F64: f64 = 4096.0;
/// 定点 `Q12`（`GAIA F5` Q 值）缩放系数（`f32`）。
pub const Q12_SCALE_F32: f32 = 4096.0;
/// 固件内部 `1/60 dB` 缩放系数（`f64`）。
pub const SIXTIETH_DB_SCALE_F64: f64 = 60.0;
/// 固件内部 `1/60 dB` 缩放系数（`f32`）。
pub const SIXTIETH_DB_SCALE_F32: f32 = 60.0;
/// `PRE_GAIN` 读回对账允许的 `1/60 dB` 截断量化容差（`5/256 ≈ 0.02 dB`，勘误 E-02）。
pub const PRE_GAIN_READBACK_TOLERANCE_Q88: i32 = 5;

/// `PRE_GAIN` 最小 dB 值（数字静音底噪 `i16::MIN = -32768`）。
pub const PRE_GAIN_MIN_DB: f32 = -128.0;
/// `PRE_GAIN` 最大安全 dB 值（严格限制为 `<= 0.0 dB` 以防止数字削波，勘误 E-07）。
pub const PRE_GAIN_MAX_DB: f32 = 0.0;
/// `Q8.8` 格式的静音底值（`-128.0 dB`）。
pub const PRE_GAIN_MUTE_Q88: i16 = i16::MIN;

/// 原厂 `1.2.5` 在禁用 `OFF_TIMER` 时 `HID 0x2E` GET 错误返回的载荷（`0xFFFFFFFF / 60`，勘误 E-08）。
pub const STOCK_OFF_TIMER_DISABLED_BUG: (u8, u8) = (0x01, 0x44);
/// 原厂 `HID 0x2C` 硬编码的占位序列号（勘误 E-09）。
pub const STOCK_PLACEHOLDER_SN: &str = "SN1234567890";
/// 原厂 `HID 0x2C` 在 `in[4] == 1` 时硬编码的占位 SKU（勘误 E-09）。
pub const STOCK_PLACEHOLDER_SKU: &str = "SKU001";
/// 原厂 GAIA `F0 0x03` 硬编码的占位序列号（勘误 E-09）。
pub const STOCK_GAIA_PLACEHOLDER_SN: &str = "ABCDEF0123456789";

/// MOONDROP 官方产品目录中 MM3A 的 UUID。
pub const MM3A_PRODUCT_UUID: &str = "7898e618-1559-4bf4-8edc-79924a796906";
/// 已验证的 `.fot` 固件容器精确字节数（`1,674 * 512` B）。
pub const FOT_SIZE: usize = 857_088;
/// `.fot` 容器大小的兼容别名，保持单一常量来源。
pub const FOT_CONTAINER_SIZE: usize = FOT_SIZE;
/// 单个 Bluetrum `.fot` 扇区/块大小（字节）。
pub const FOT_BLOCK_SIZE: usize = 512;
/// 合法 MM3A `.fot` 容器的 512 字节块总数。
pub const FOT_BLOCKS: usize = 1_674;
/// 已验证的 MM3A Bluetrum ROM Product ID。
pub const ROM_PRODUCT_ID: u32 = 0xC6A3_A868;
/// ROM Product ID 的兼容别名，保持单一常量来源。
pub const FOT_ROM_PRODUCT_ID: u32 = ROM_PRODUCT_ID;

/// 原厂 NVRAM Page 0 `0x04` 硬件主音量持久键（始终钳位在 `0..=16` 以保证刷回原厂安全）。
pub const V2_VOL_NVRAM_KEY: u8 = 0x04;
/// 统一自定义固件 `v2.2+` NVRAM Page 0 `0xE0..0xE1` 精细主音量双字节槽位（`[fine_vol, fine_vol ^ 0xA5]`）。
pub const V2_VOL_FINE_NVRAM_KEY: u8 = 0xE0;
/// 原厂 NVRAM Page 0 `0xF7` Sony LDAC 开关持久键。
pub const V2_LDAC_NVRAM_KEY: u8 = 0xF7;
/// 统一固件 `v2` NVRAM Page 0 `0xC0..0xCF`（`v2_cfg_t`）魔数（ASCII `"V2"` 小端 `0x3256`）。
pub const V2_NVRAM_MAGIC: u16 = 0x3256;
/// `v2_cfg_t` 结构版本号。
pub const V2_NVRAM_SCHEMA_VER: u8 = 1;
/// `v2_cfg_t` 精确字节长度。
pub const V2_NVRAM_SIZE: usize = 16;
/// 统一固件 `v2.1` 扩展 NVRAM Page 0 `0xD0..0xDF`（`v2_cfg_ext`）键值偏移。
pub const V2_NVRAM_EXT_KEY: u8 = 0xD0;
/// `v2_cfg_ext` 魔数（ASCII `"2E"` 小端 `0x4532`）。
pub const V2_NVRAM_EXT_MAGIC: u16 = 0x4532;
/// `v2_cfg_ext` 结构版本号。
pub const V2_NVRAM_EXT_SCHEMA_VER: u8 = 1;
/// `v2_cfg_ext` 精确字节长度。
pub const V2_NVRAM_EXT_SIZE: usize = 16;
/// 18 段硬件 PEQ 扩展区 NVRAM Page 8 键值偏移（`0x840..0x88B`）。
pub const V2_NVRAM_PEQ_EXT_KEY: u16 = 0x0840;
/// `v2_peq_ext_t` 魔数（ASCII `"PE"` 小端 `0x4550`）。
pub const V2_NVRAM_PEQ_EXT_MAGIC: u16 = 0x4550;
/// `v2_peq_ext_t` 结构版本号。
pub const V2_NVRAM_PEQ_EXT_SCHEMA_VER: u8 = 1;
/// `v2_peq_ext_t` 精确字节长度（与 `R2` `0x00017FB4..0x00017FFF` 1:1 镜像）。
pub const V2_NVRAM_PEQ_EXT_SIZE: usize = 76;
/// `v2_cfg_t` CRC-8/SMBUS 多项式（`0x07`）。
pub const CRC8_SMBUS_POLY: u8 = 0x07;

/// 由 `mm3a-cli protocol info` 导出的机器可读协议元数据。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ProtocolInfo {
    pub model: String,
    pub product_uuid: String,
    pub usb_vid: u16,
    pub usb_pid: u16,
    pub hid_usage_page: u16,
    pub hid_report_id: u8,
    pub hid_report_len: usize,
    pub gaia_service_uuid: String,
    pub gaia_rx_char_uuid: String,
    pub gaia_tx_char_uuid: String,
    pub ble_gaia_max_rx_len: usize,
    pub rfcomm_gaia_max_len: usize,
    pub ota_service_uuid: String,
    pub ota_rx_char_uuid: String,
    pub ota_tx_char_uuid: String,
    pub ota_auth_handshake_hex: String,
    pub ota_min_post_commit_hold_ms: u64,
    pub fot_container_size: usize,
    pub fot_rom_product_id: u32,
    pub pre_gain_min_db: f32,
    pub pre_gain_max_db: f32,
    pub master_vol_max: u8,
    pub master_vol_max_fine: u8,
    pub peq_band_count: usize,
    pub peq_band_count_max: usize,
    pub audio_usb_class: String,
    pub bluetooth_hi_res_codec: String,
}

impl Default for ProtocolInfo {
    fn default() -> Self {
        Self {
            model: "MOONDROP MM3A (MD-SP-007)".to_owned(),
            product_uuid: MM3A_PRODUCT_UUID.to_owned(),
            usb_vid: USB_VID,
            usb_pid: USB_PID,
            hid_usage_page: HID_USAGE_PAGE,
            hid_report_id: HID_REPORT_ID,
            hid_report_len: HID_REPORT_LEN,
            gaia_service_uuid: GAIA_SERVICE_UUID.to_owned(),
            gaia_rx_char_uuid: GAIA_RX_CHAR_UUID.to_owned(),
            gaia_tx_char_uuid: GAIA_TX_CHAR_UUID.to_owned(),
            ble_gaia_max_rx_len: BLE_GAIA_MAX_RX_LEN,
            rfcomm_gaia_max_len: RFCOMM_GAIA_MAX_LEN,
            ota_service_uuid: OTA_SERVICE_UUID.to_owned(),
            ota_rx_char_uuid: OTA_RX_CHAR_UUID.to_owned(),
            ota_tx_char_uuid: OTA_TX_CHAR_UUID.to_owned(),
            ota_auth_handshake_hex: "ccaa55ee1219e4".to_owned(),
            ota_min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            fot_container_size: FOT_SIZE,
            fot_rom_product_id: ROM_PRODUCT_ID,
            pre_gain_min_db: PRE_GAIN_MIN_DB,
            pre_gain_max_db: PRE_GAIN_MAX_DB,
            master_vol_max: MASTER_VOL_MAX_LEGACY,
            master_vol_max_fine: MASTER_VOL_MAX_FINE,
            peq_band_count: PEQ_BAND_COUNT,
            peq_band_count_max: PEQ_BAND_COUNT_MAX,
            audio_usb_class: "UAC 1.0 (16/24-bit, 44.1/48/88.2/96 kHz)".to_owned(),
            bluetooth_hi_res_codec: "Sony LDAC (0x012D:0x00AA, 最高 96 kHz / 990 kbps)".to_owned(),
        }
    }
}

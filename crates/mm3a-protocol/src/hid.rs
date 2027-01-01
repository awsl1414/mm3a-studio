//! `USB HID Report 0x4B` 64 字节帧编码器与严格四元组响应解码器。

use crate::constants::{
    BOOT_SOURCE_FOLLOW_LAST, DEBUG_RAM_PEEK_WHITELIST_WINDOWS, HID_ACOUSTIC_SUBOP_LR_BALANCE,
    HID_ACOUSTIC_SUBOP_MONO_DOWNMIX, HID_BOOT_CONFIG_RSP_LEN, HID_BT_CLEAR_POWEROFF_PAYLOAD,
    HID_BT_CTRL_ACTION_CONFIRM, HID_BT_CTRL_GAME_MODE_RSP_LEN, HID_BT_CTRL_MULTIPOINT_RSP_LEN,
    HID_BT_CTRL_SUBOP_CLEAR_PDL, HID_BT_CTRL_SUBOP_ENTER_PAIRING, HID_BT_CTRL_SUBOP_GAME_MODE,
    HID_BT_CTRL_SUBOP_MULTIPOINT_LABS, HID_CMD_BT_CLEAR_POWEROFF, HID_CMD_FORBIDDEN_USB_OTA,
    HID_DEBUG_AGENT_ARM_RSP_LEN, HID_DEBUG_AGENT_PEEK_MAX_LEN, HID_DEBUG_AGENT_PEEK_MIN_LEN,
    HID_DEBUG_AGENT_RING_LOG_LEN, HID_DEBUG_AGENT_RING_LOG_RSP_LEN, HID_DEBUG_AGENT_SUBOP_ARM,
    HID_DEBUG_AGENT_SUBOP_RAM_PEEK, HID_DEBUG_AGENT_SUBOP_RING_LOG, HID_HEADER_LEN,
    HID_LED_CTRL_RSP_LEN, HID_LR_BALANCE_RSP_LEN, HID_MASTER_VOL_MUTE_ONLY_SENTINEL,
    HID_MASTER_VOL_RELATIVE_SENTINEL, HID_MASTER_VOL_RSP_LEN, HID_MAX_PAYLOAD_LEN,
    HID_MONO_DOWNMIX_RSP_LEN, HID_OFF_TIMER_V2_RSP_LEN, HID_OP_READ, HID_OP_WRITE,
    HID_PEQ_BAND_PAYLOAD_LEN, HID_PRE_GAIN_RSP_LEN, HID_REPORT_ID, HID_REPORT_LEN,
    HID_SLEEP_TIMEOUT_RSP_LEN, HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU,
    HID_SNAPSHOT_PAYLOAD_LEN, HID_VU_TELEMETRY_V21_RSP_LEN, LR_BALANCE_ATTEN_MAX_DB,
    LR_BALANCE_ATTEN_MIN_DB, LR_BALANCE_MAX_STEPS, LR_BALANCE_STEP_DB, MASTER_VOL_MAX,
    OFF_TIMER_MAX_MINUTES, OFF_TIMER_MIN_MINUTES, PEQ_BAND_COUNT_MAX, PEQ_BAND_MAX_INDEX_EXT,
    PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB, PEQ_GAIN_MIN_DB, PEQ_Q_MAX, PEQ_Q_MIN,
    PROMPT_TONE_VOLUME_MAX, Q88_SCALE_F64, SLEEP_TIMEOUT_MAX_SEC, SLEEP_TIMEOUT_MIN_SEC,
    SLEEP_TIMEOUT_STOCK_DEFAULT_SEC, STOCK_OFF_TIMER_DISABLED_BUG, V2_PROFILE_ID_DEBUG,
    V2_PROFILE_ID_FULL, V2_PROFILE_ID_LITE, V2_SNAPSHOT_PAGE0_MAGIC, V2_SNAPSHOT_PAGE1_MAGIC,
    VU_CLIPPING_PEAK_THRESHOLD,
};
use crate::error::ProtocolError;
use crate::nvram::{
    V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_MODE_MASK, V2_FLAG_USB_KEEPALIVE,
    V2_FLAG_VALID_MASK,
};
use crate::pregain::{
    encode_pre_gain_q88_strict, q88_to_db, sixtieth_db_to_db, validate_pre_gain_q88,
};
use crate::types::{
    BootConfig, DangerousActionConfirm, DebugAgentStatus, DebugCommand, DebugRingLog,
    DeviceSnapshot, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig, LedMode,
    MuteAction, PeqBand, PersistenceMode, SleepConfig, StereoVuTelemetry, VolumeCommand,
    sample_rate_from_sys52,
};

/// 统一的 `USB HID 0x4B` 命令 ID（勘误 E-16 无冲突命名空间，永久排除 `0x3A`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HidCommand {
    /// v2：将 `PEQ` 与 `EQ_ACTIVE` 提交写入 SPI NOR Flash（原厂 1.2.5 为空操作）。
    EqSaveFlash = 0x01,
    /// v2：将 `PRE_GAIN` 与 EQ 提交写入 SPI NOR Flash（原厂 1.2.5 为空操作）。
    OffsetSaveFlash = 0x04,
    /// 原厂：清空蓝牙配对表并立即关机（`MODE = 12`，勘误 E-11，仅限专用确认构造器）。
    BtClearPowerOff = 0x05,
    /// 原厂与 v2：8 段参数均衡器读写（`band = 0..=7`）。
    PeqBand = 0x09,
    /// 原厂：固件版本字符串（如 `"1.2.5"`）。
    FirmwareVersion = 0x0C,
    /// 原厂与 v2：当前激活 EQ 预设（`0..=5`、`0x3F`）。
    EqActive = 0x0F,
    /// 原厂（触发 Flash 磨损缺陷）与 v2（仅写 RAM）：`PRE_GAIN` `Q8.8`（`<= 0.0 dB`）。
    PreGain = 0x23,
    /// v2-full：硬件主音量（`0..=16`）与静音控制。
    MasterVol = 0x24,
    /// v2-full：WS2812B 亮度与自定义 24-bit RGB LED 控制。
    LedCtrl = 0x25,
    /// v2-full：24 字节原子状态快照（`page=0`）或 VU 遥测（`page=1`）。
    StatusSnapshot = 0x26,
    /// 原厂：虚拟电量占位接口（固定返回 `0x0A`）。
    BatteryStub = 0x27,
    /// 原厂：简易 LED 开关（原厂 1.2.5 开启时强制白光）。
    Led = 0x28,
    /// v2-full：开机默认输入源、`usb_keepalive_en` 与开机提示音静音。
    BootConfig = 0x29,
    /// v2-full：自定义无信号自动休眠超时秒数。
    SleepTimeout = 0x2A,
    /// 原厂：2 字节仅存 RAM 的提示音控制（极性与 GAIA F14 相反，勘误 E-12）。
    PromptTone = 0x2B,
    /// 原厂：硬编码占位 SN/SKU（`"SN1234567890"` / `"SKU001"`，勘误 E-09）。
    SkuSn = 0x2C,
    /// `mm3a-switch` / v2：五路输入源直切（`0..=4`）。
    InputSource = 0x2D,
    /// 原厂（存在禁用态读回缺陷 E-08）/ v2（已修复）：倒计时关机定时器。
    OffTimer = 0x2E,
    /// 原厂：立即关机（`0x1EE1`）。
    PowerOff = 0x2F,
    /// 原厂（GET 错误返回 `LEN=0` 且缺失重初始化）/ v2（修复 `LEN=1` + 重初始化 + NVRAM）。
    LrReverse = 0x30,
    /// v2-full：动态自动休眠开关（`LEN=1`，兼容 Hub `Gu()`）。
    AutoSleep = 0x39,
    /// v2.1 预留：实时立体声 VU 与采样率遥测。
    VuTelemetry = 0x3B,
    /// v2.1 预留：蓝牙低延迟游戏模式与配对控制。
    BtControl = 0x3C,
    /// v2.1：声学扩展控制接口（0.05 dB L/R 平衡、单声道 `-3 dB` 下混与 `v2-debug` 受控 I2C）。
    AcousticCalib = 0x3D,
    /// `v2-debug`：按需只读 RAM 诊断代理（`sub_op 0` 武装、`sub_op 1` 环形日志、`sub_op 2` 白名单 RAM 窥探）。
    DebugAgent = 0x3E,
}

impl HidCommand {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// 通用 `USB HID 0x4B` 响应头及原始 64 字节缓冲区。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidResponse {
    pub op: u8,
    pub cmd: u8,
    pub len: u8,
    pub raw: [u8; HID_REPORT_LEN],
}

impl HidResponse {
    /// 返回偏移 `4` 开始的有效载荷切片。
    ///
    /// 注意：原厂 `1.2.5` 有多条响应把 `len` 留为 `0` 却将数据写入 `raw[4..]`，
    /// 解析此类原厂兼容响应时请改用 `raw_payload()`。
    pub fn payload(&self) -> &[u8] {
        let end = (HID_HEADER_LEN + usize::from(self.len)).min(HID_REPORT_LEN);
        &self.raw[HID_HEADER_LEN..end]
    }

    pub fn raw_payload(&self) -> &[u8] {
        &self.raw[HID_HEADER_LEN..]
    }
}

fn encode_hid_frame_raw(
    op: u8,
    cmd: u8,
    payload: &[u8],
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if payload.len() > HID_MAX_PAYLOAD_LEN {
        return Err(ProtocolError::HidPayloadTooLarge { len: payload.len() });
    }
    let mut buf = [0_u8; HID_REPORT_LEN];
    buf[0] = HID_REPORT_ID;
    buf[1] = op;
    buf[2] = cmd;
    #[allow(clippy::cast_possible_truncation)]
    {
        buf[3] = payload.len() as u8;
    }
    buf[HID_HEADER_LEN..HID_HEADER_LEN + payload.len()].copy_from_slice(payload);
    Ok(buf)
}

/// 编码 64 字节 `USB HID 0x4B` 帧，fail-closed 硬拒绝 `0x3A`（有线刷机，E-15）
/// 以及通过通用入口旁路构造 `0x05`（清蓝牙配对并关机，E-11）。
pub fn encode_hid_frame(
    op: u8,
    cmd: u8,
    payload: &[u8],
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if cmd == HID_CMD_FORBIDDEN_USB_OTA {
        return Err(ProtocolError::ForbiddenCommand {
            cmd,
            reason: "单 Bank XCOD 擦写期存在未锁定 USB XIP 驱逐硬砖风险，永久禁止 HID 0x3A（勘误 E-15）",
        });
    }
    if cmd == HID_CMD_BT_CLEAR_POWEROFF {
        return Err(ProtocolError::ForbiddenCommand {
            cmd,
            reason: "HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），仅允许经 encode_bt_clear_poweroff(DangerousActionConfirm::Confirmed) 构造",
        });
    }
    encode_hid_frame_raw(op, cmd, payload)
}

/// 唯一合法构造原厂 `HID 0x05`（清空蓝牙配对表并立即关机，勘误 E-11）的专用入口。
pub const fn encode_bt_clear_poweroff(confirm: DangerousActionConfirm) -> [u8; HID_REPORT_LEN] {
    match confirm {
        DangerousActionConfirm::Confirmed => {
            let mut buf = [0_u8; HID_REPORT_LEN];
            buf[0] = HID_REPORT_ID;
            buf[1] = HID_OP_WRITE;
            buf[2] = HID_CMD_BT_CLEAR_POWEROFF;
            buf[3] = 0x01;
            buf[4] = HID_BT_CLEAR_POWEROFF_PAYLOAD;
            buf
        }
    }
}

/// 将 `DebugCommand` 中的 HID 变体编码为 64 字节帧，强制走安全门控。
pub fn encode_debug_hid_command(cmd: &DebugCommand) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    match cmd {
        DebugCommand::RawHid { op, cmd, payload } => encode_hid_frame(*op, *cmd, payload),
        DebugCommand::ReadFirmwareVersion => encode_hid_read(HidCommand::FirmwareVersion, &[]),
        DebugCommand::ReadSnapshot { page } => encode_status_snapshot_read(*page),
        DebugCommand::ReadOffTimer => encode_hid_read(HidCommand::OffTimer, &[]),
        DebugCommand::ClearBtPairAndPowerOff { confirmed } => {
            if !confirmed {
                return Err(ProtocolError::DangerousActionUnconfirmed {
                    action: "HID 0x05 清空蓝牙配对表并立即关机",
                });
            }
            Ok(encode_bt_clear_poweroff(DangerousActionConfirm::Confirmed))
        }
        DebugCommand::RawGaia { .. } => Err(ProtocolError::InvalidParameter {
            field: "debug_command",
            reason: "RawGaia 不是 USB HID 0x4B 命令".to_owned(),
        }),
    }
}

/// 编码标准读取请求帧（`OP = 0x80`）。
pub fn encode_hid_read(
    cmd: HidCommand,
    payload: &[u8],
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_frame(HID_OP_READ, cmd.as_u8(), payload)
}

/// 编码标准写入请求帧（`OP = 0x01`）。
pub fn encode_hid_write(
    cmd: HidCommand,
    payload: &[u8],
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_frame(HID_OP_WRITE, cmd.as_u8(), payload)
}

/// 按严格四元组 `(report_id == 0x4B, op, cmd, len)` 解码并校验 64 字节 `HID 0x4B` 响应。
pub fn decode_hid_response_strict(
    buf: &[u8],
    expected_op: u8,
    expected_cmd: HidCommand,
    expected_len: u8,
) -> Result<HidResponse, ProtocolError> {
    if buf.len() != HID_REPORT_LEN {
        return Err(ProtocolError::InvalidHidReportLength {
            expected: HID_REPORT_LEN,
            actual: buf.len(),
        });
    }
    if buf[0] != HID_REPORT_ID {
        return Err(ProtocolError::InvalidHidReportId {
            expected: HID_REPORT_ID,
            actual: buf[0],
        });
    }
    let actual_op = buf[1];
    let actual_cmd = buf[2];
    let actual_len = buf[3];
    if actual_op != expected_op || actual_cmd != expected_cmd.as_u8() || actual_len != expected_len
    {
        return Err(ProtocolError::HidResponseMismatch {
            expected_op,
            actual_op,
            expected_cmd: expected_cmd.as_u8(),
            actual_cmd,
            expected_len,
            actual_len,
        });
    }
    let mut raw = [0_u8; HID_REPORT_LEN];
    raw.copy_from_slice(buf);
    Ok(HidResponse {
        op: actual_op,
        cmd: actual_cmd,
        len: actual_len,
        raw,
    })
}

/// 按指定设备段数上限（`1..=18`）校验单个 `PeqBand` 参数有限性与物理范围。
///
/// 非 `Off` 段强制要求 `freq_hz ∈ [20, 20000]`、`q ∈ [0.1, 10.0]`（严格 `> 0.0` 防除零）与
/// `gain_db ∈ [-18.0, 12.0]`。
pub fn validate_peq_band_with_limit(band: &PeqBand, max_bands: u8) -> Result<(), ProtocolError> {
    if max_bands == 0 || usize::from(max_bands) > PEQ_BAND_COUNT_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "max_bands",
            reason: format!("期望范围 1..={PEQ_BAND_COUNT_MAX}，实际为 {max_bands}"),
        });
    }
    if band.index >= max_bands {
        return Err(ProtocolError::InvalidParameter {
            field: "band.index",
            reason: format!("期望范围 0..={}，实际为 {}", max_bands - 1, band.index),
        });
    }
    if !band.q.is_finite() {
        return Err(ProtocolError::NonFiniteValue { field: "band.q" });
    }
    if !band.gain_db.is_finite() {
        return Err(ProtocolError::NonFiniteValue {
            field: "band.gain_db",
        });
    }
    if band.filter_type == FilterType::Off {
        if band.q < 0.0 {
            return Err(ProtocolError::InvalidParameter {
                field: "band.q",
                reason: format!("关闭段 Q 值不能为负数，实际为 {}", band.q),
            });
        }
        return Ok(());
    }
    if !(PEQ_FREQ_MIN_HZ..=PEQ_FREQ_MAX_HZ).contains(&band.freq_hz) {
        return Err(ProtocolError::InvalidParameter {
            field: "band.freq_hz",
            reason: format!(
                "期望范围 {PEQ_FREQ_MIN_HZ}..={PEQ_FREQ_MAX_HZ} Hz，实际为 {}",
                band.freq_hz
            ),
        });
    }
    if !(PEQ_Q_MIN..=PEQ_Q_MAX).contains(&band.q) {
        return Err(ProtocolError::InvalidParameter {
            field: "band.q",
            reason: format!("期望范围 {PEQ_Q_MIN}..={PEQ_Q_MAX}，实际为 {}", band.q),
        });
    }
    if !(PEQ_GAIN_MIN_DB..=PEQ_GAIN_MAX_DB).contains(&band.gain_db) {
        return Err(ProtocolError::InvalidParameter {
            field: "band.gain_db",
            reason: format!(
                "期望范围 {PEQ_GAIN_MIN_DB}..={PEQ_GAIN_MAX_DB} dB，实际为 {}",
                band.gain_db
            ),
        });
    }
    Ok(())
}

/// 校验单个 `PeqBand` 参数有限性与物理范围（协议最大上限 `0..=17`）。
#[allow(clippy::cast_possible_truncation)]
pub fn validate_peq_band(band: &PeqBand) -> Result<(), ProtocolError> {
    validate_peq_band_with_limit(band, PEQ_BAND_COUNT_MAX as u8)
}

/// 编码 `PRE_GAIN`（`0x23`）写入帧，严格拒绝正值 dB（勘误 E-07）。
pub fn encode_pre_gain_write(db: f32) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    let raw = encode_pre_gain_q88_strict(db)?;
    encode_hid_write(HidCommand::PreGain, &raw.to_le_bytes())
}

/// 解码 `PRE_GAIN`（`0x23`）读取响应（`LEN = 2`，有符号小端 `Q8.8 <= 0`）。
pub fn decode_pre_gain_response(buf: &[u8]) -> Result<i16, ProtocolError> {
    let rsp =
        decode_hid_response_strict(buf, HID_OP_READ, HidCommand::PreGain, HID_PRE_GAIN_RSP_LEN)?;
    let p = rsp.payload();
    let raw = i16::from_le_bytes([p[0], p[1]]);
    validate_pre_gain_q88(raw)
}

/// 编码指定频段（`0..=17`）的 `PEQ_BAND`（`0x09`）读取请求。
pub fn encode_peq_band_read(band_index: u8) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if usize::from(band_index) >= PEQ_BAND_COUNT_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "band_index",
            reason: format!("期望范围 0..={PEQ_BAND_MAX_INDEX_EXT}，实际为 {band_index}"),
        });
    }
    encode_hid_read(HidCommand::PeqBand, &[0x00, band_index])
}

/// 编码 `PEQ_BAND`（`0x09`）写入帧（`LEN = 11`），显式控制 `in[6]` 即时生效标志 `apply_now`。
#[allow(clippy::cast_possible_truncation)]
pub fn encode_peq_band_write_with_apply(band: &PeqBand, apply_now: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    validate_peq_band(band)?;
    let band = crate::types::sanitize_band_for_stock_shared_slot(band);
    let freq = band.freq_hz.to_le_bytes();
    let q_q8 = (f64::from(band.q) * Q88_SCALE_F64).round() as i16;
    let gain_q8 = (f64::from(band.gain_db) * Q88_SCALE_F64).round() as i16;
    let q_bytes = q_q8.to_le_bytes();
    let gain_bytes = gain_q8.to_le_bytes();
    let payload = [
        0x00,
        band.index,
        u8::from(apply_now),
        0x00,
        freq[0],
        freq[1],
        q_bytes[0],
        q_bytes[1],
        gain_bytes[0],
        gain_bytes[1],
        band.filter_type.as_u8(),
    ];
    encode_hid_write(HidCommand::PeqBand, &payload)
}

/// 编码 `PEQ_BAND`（`0x09`）写入帧（`LEN = 11`，`apply_now = false`，写至末段自动生效）。
pub fn encode_peq_band_write(band: &PeqBand) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_peq_band_write_with_apply(band, false)
}

/// 解码 `PEQ_BAND`（`0x09`）读取响应（`LEN = 11`，支持 `0..=17`）。
///
/// 对硬件返回的 `Off`（含固件内部原始字节 `0xFF`）及空白/零初始化扩展段（`freq_hz == 0 && q_raw <= 0`）
/// 执行安全归一化，避免单段空白参数导致整次 8/18 段回读失败。
pub fn decode_peq_band_response(buf: &[u8]) -> Result<PeqBand, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::PeqBand,
        HID_PEQ_BAND_PAYLOAD_LEN,
    )?;
    let p = rsp.payload();
    let index = p[1];
    if usize::from(index) >= PEQ_BAND_COUNT_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "band.index",
            reason: format!("固件返回越界的频段索引 {index}"),
        });
    }
    let freq_hz = u16::from_le_bytes([p[4], p[5]]);
    let q_raw = i16::from_le_bytes([p[6], p[7]]);
    let gain_raw = i16::from_le_bytes([p[8], p[9]]);
    let raw_type = p[10];
    if freq_hz == 0 && q_raw <= 0 && (raw_type == 0 || raw_type == 0xFF || gain_raw == 0) {
        return Ok(PeqBand::off(index));
    }
    let filter_type = if raw_type == 0xFF {
        FilterType::Off
    } else {
        FilterType::try_from(raw_type)?
    };
    let q = q88_to_db(q_raw);
    let gain_db = q88_to_db(gain_raw);
    if filter_type == FilterType::Off {
        if !(PEQ_FREQ_MIN_HZ..=PEQ_FREQ_MAX_HZ).contains(&freq_hz)
            || !(PEQ_Q_MIN..=PEQ_Q_MAX).contains(&q)
            || !(PEQ_GAIN_MIN_DB..=PEQ_GAIN_MAX_DB).contains(&gain_db)
        {
            return Ok(PeqBand::off(index));
        }
        return Ok(PeqBand {
            index,
            freq_hz,
            q,
            gain_db,
            filter_type: FilterType::Off,
        });
    }
    Ok(PeqBand {
        index,
        freq_hz,
        q,
        gain_db,
        filter_type,
    })
}

/// 解码 `FIRMWARE_VERSION`（`0x0C`）读取响应（原厂将 `LEN` 留为 `0`，ASCII 字符串写在 `raw[4..]`）。
pub fn decode_firmware_version_response(buf: &[u8]) -> Result<String, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::FirmwareVersion, 0)?;
    let bytes = rsp.raw_payload();
    let nul_pos = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    Ok(String::from_utf8_lossy(&bytes[..nul_pos]).trim().to_owned())
}

pub fn encode_eq_active_write(preset: EqPreset) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::EqActive, &[preset.as_u8()])
}

/// 解码 `EQ_ACTIVE`（`0x0F`）读取响应（原厂将 `LEN` 留为 `0`，载荷位于 `raw[4]`）。
pub fn decode_eq_active_response(buf: &[u8]) -> Result<EqPreset, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::EqActive, 0)?;
    EqPreset::try_from(rsp.raw[4])
}

/// 将强类型 [`VolumeCommand`] 编码为 `HID 0x24` / `GAIA F31 op 0x04` 共享线协议载荷。
///
/// - `Absolute`: `[level, mute_action, persist]`（3 B）
/// - `RelativeStep`: `[0xFE, delta_i8_as_u8, unmute_on_up]`（3 B）
/// - `MuteOnly`: `[0xFF, mute_action]`（2 B）
pub(crate) fn encode_volume_command_payload(cmd: VolumeCommand) -> Result<Vec<u8>, ProtocolError> {
    cmd.validate()?;
    match cmd {
        VolumeCommand::Absolute {
            level,
            mute,
            persistence,
        } => Ok(vec![level, mute.as_u8(), persistence.as_u8()]),
        VolumeCommand::RelativeStep {
            delta,
            unmute_on_up,
        } => Ok(vec![
            HID_MASTER_VOL_RELATIVE_SENTINEL,
            delta.to_ne_bytes()[0],
            u8::from(unmute_on_up),
        ]),
        VolumeCommand::MuteOnly(action) => {
            Ok(vec![HID_MASTER_VOL_MUTE_ONLY_SENTINEL, action.as_u8()])
        }
    }
}

/// 解码 `HID 0x24` / `GAIA F31 op 0x04` 写入载荷为强类型 [`VolumeCommand`]（向后兼容 1..=3 B 旧格式）。
pub fn decode_volume_command_payload(payload: &[u8]) -> Result<VolumeCommand, ProtocolError> {
    if payload.is_empty() {
        return Err(ProtocolError::InvalidParameter {
            field: "master_vol_payload",
            reason: "主音量写入载荷不能为空".to_owned(),
        });
    }
    match payload[0] {
        HID_MASTER_VOL_RELATIVE_SENTINEL => {
            if payload.len() < 2 {
                return Err(ProtocolError::InvalidParameter {
                    field: "delta",
                    reason: "相对音量步进（0xFE）缺少 delta 字节".to_owned(),
                });
            }
            let delta = i8::from_ne_bytes([payload[1]]);
            let unmute_on_up = if payload.len() >= 3 {
                if payload[2] > 1 {
                    return Err(ProtocolError::InvalidEnumValue {
                        kind: "UnmuteOnUp",
                        value: payload[2],
                    });
                }
                payload[2] == 1
            } else {
                true
            };
            let cmd = VolumeCommand::RelativeStep {
                delta,
                unmute_on_up,
            };
            cmd.validate()?;
            Ok(cmd)
        }
        HID_MASTER_VOL_MUTE_ONLY_SENTINEL => {
            if payload.len() < 2 {
                return Err(ProtocolError::InvalidParameter {
                    field: "mute_action",
                    reason: "仅静音操作（0xFF）缺少 mute 动作字节".to_owned(),
                });
            }
            let action = MuteAction::try_from(payload[1])?;
            let cmd = VolumeCommand::MuteOnly(action);
            cmd.validate()?;
            Ok(cmd)
        }
        level => {
            let mute = if payload.len() >= 2 {
                MuteAction::try_from(payload[1])?
            } else {
                MuteAction::Unchanged
            };
            let persistence = if payload.len() >= 3 {
                PersistenceMode::try_from(payload[2])?
            } else {
                PersistenceMode::Temporary
            };
            let cmd = VolumeCommand::Absolute {
                level,
                mute,
                persistence,
            };
            cmd.validate()?;
            Ok(cmd)
        }
    }
}

/// 使用强类型 [`VolumeCommand`] 编码 `MASTER_VOL`（`0x24`）写入帧（支持绝对/相对/仅静音翻转与持久性）。
pub fn encode_master_vol_command(
    cmd: VolumeCommand,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    let payload = encode_volume_command_payload(cmd)?;
    encode_hid_write(HidCommand::MasterVol, &payload)
}

/// 解码 `MASTER_VOL`（`0x24`，v2-full）读取响应（`LEN = 3`：`[vol, mute, max]`）。
pub fn decode_master_vol_response(buf: &[u8]) -> Result<(u8, bool, u8), ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::MasterVol,
        HID_MASTER_VOL_RSP_LEN,
    )?;
    let p = rsp.payload();
    if p[0] > MASTER_VOL_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            reason: format!("期望范围 0..={MASTER_VOL_MAX}，实际为 {}", p[0]),
        });
    }
    Ok((p[0], p[1] != 0, p[2]))
}

pub fn encode_led_ctrl_write(cfg: &LedConfig) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    let mode = cfg.effective_mode();
    encode_hid_write(
        HidCommand::LedCtrl,
        &[
            mode.as_u8(),
            cfg.brightness,
            cfg.r,
            cfg.g,
            cfg.b,
            u8::from(cfg.persist),
        ],
    )
}

pub fn decode_led_ctrl_response(buf: &[u8]) -> Result<LedConfig, ProtocolError> {
    let rsp =
        decode_hid_response_strict(buf, HID_OP_READ, HidCommand::LedCtrl, HID_LED_CTRL_RSP_LEN)?;
    let p = rsp.payload();
    let mode = LedMode::try_from(p[0])?;
    Ok(LedConfig::from_mode(mode, p[1], [p[2], p[3], p[4]], true))
}

/// 编码原厂 `LED`（`0x28`）读取请求。
pub fn encode_stock_led_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::Led, &[])
}

/// 编码原厂 `LED`（`0x28`）写入请求（原厂开灯会强制置白灯 `SYS+0x5B=2`）。
pub fn encode_stock_led_write(enabled: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::Led, &[u8::from(enabled)])
}

/// 解码原厂 `LED`（`0x28`）读取响应（`4B 80 28 00 <0|1>`）。
pub fn decode_stock_led_response(buf: &[u8]) -> Result<bool, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::Led, 0)?;
    let val = rsp.raw[4];
    if val > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "StockLed",
            value: val,
        });
    }
    Ok(val == 1)
}

/// 编码 `BOOT_CONFIG`（`0x29`，v2-full）读取请求。
pub fn encode_boot_config_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::BootConfig, &[])
}

/// 编码 `BOOT_CONFIG`（`0x29`）写入请求并显式指定持久性模式（`[boot_src, flags_mask, flags_val, persist]`）。
pub fn encode_boot_config_write_with_persistence(
    boot_default_source: Option<InputSource>,
    flags_mask: u8,
    flags_val: u8,
    persistence: PersistenceMode,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if ((flags_mask | flags_val) & !V2_FLAG_VALID_MASK) != 0 {
        return Err(ProtocolError::InvalidParameter {
            field: "boot_config.flags",
            reason: "boot_config 禁止设置保留标志位 bit7 (0x80)".to_owned(),
        });
    }
    if (flags_mask & flags_val & V2_FLAG_LED_MODE_MASK) == V2_FLAG_LED_MODE_MASK {
        return Err(ProtocolError::InvalidParameter {
            field: "boot_config.flags",
            reason: "禁止同时置位 V2_FLAG_LED_CUSTOM_RGB (0x04) 与 V2_FLAG_LED_VU_RHYTHM (0x40)"
                .to_owned(),
        });
    }
    let src = boot_default_source.map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8);
    encode_hid_write(
        HidCommand::BootConfig,
        &[src, flags_mask, flags_val, persistence.as_u8()],
    )
}

/// 解码 `BOOT_CONFIG`（`0x29`，v2-full）读取响应（`4B 80 29 03 <boot_src> <v2_flags> <prompt_mute>`）。
pub fn decode_boot_config_response(buf: &[u8]) -> Result<BootConfig, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::BootConfig,
        HID_BOOT_CONFIG_RSP_LEN,
    )?;
    let p = rsp.payload();
    let boot_default_source = if p[0] == BOOT_SOURCE_FOLLOW_LAST {
        None
    } else {
        Some(InputSource::try_from(p[0])?)
    };
    Ok(BootConfig {
        boot_default_source,
        v2_flags: p[1],
        prompt_tone_muted: p[2] != 0,
    })
}

pub fn encode_input_source_write(
    source: InputSource,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::InputSource, &[source.as_u8()])
}

/// 解码 `INPUT_SOURCE`（`0x2D`，v2 / `mm3a-switch`）读取响应（`LEN = 0`，载荷位于 `raw[4]`）。
pub fn decode_input_source_response(buf: &[u8]) -> Result<InputSource, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::InputSource, 0)?;
    InputSource::try_from(rsp.raw[4])
}

pub fn encode_lr_reverse_write(reversed: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::LrReverse, &[u8::from(reversed)])
}

/// 编码 `LR_REVERSE`（`0x30`）写入帧并显式指定持久性模式（`[rev, persist]`）。
pub fn encode_lr_reverse_write_with_persistence(
    reversed: bool,
    persistence: PersistenceMode,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::LrReverse,
        &[u8::from(reversed), persistence.as_u8()],
    )
}

/// 按 Hub `Gu()` 契约（`LEN == 1`，取值 `0|1`）解码 `LR_REVERSE`（`0x30`）响应。
///
/// 原厂 `1.2.5` 错误返回 `LEN == 0`，此处会严格失败以提示需改走 BLE GAIA F30 或升级至 v2。
pub fn decode_lr_reverse_v2_response(buf: &[u8]) -> Result<bool, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::LrReverse, 1)?;
    let val = rsp.payload()[0];
    if val > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "LrReverse",
            value: val,
        });
    }
    Ok(val == 1)
}

pub fn encode_auto_sleep_write(enabled: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::AutoSleep, &[u8::from(enabled)])
}

/// 编码 `AUTO_SLEEP`（`0x39`）写入帧并显式指定持久性模式（`[en, persist]`）。
pub fn encode_auto_sleep_write_with_persistence(
    enabled: bool,
    persistence: PersistenceMode,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::AutoSleep,
        &[u8::from(enabled), persistence.as_u8()],
    )
}

/// 按 Hub `Gu(e,t,57)` 契约（`LEN == 1`）解码 `AUTO_SLEEP`（`0x39`，v2-full）响应。
pub fn decode_auto_sleep_response(buf: &[u8]) -> Result<bool, ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::AutoSleep, 1)?;
    let val = rsp.payload()[0];
    if val > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "AutoSleep",
            value: val,
        });
    }
    Ok(val == 1)
}

/// 编码 `SLEEP_TIMEOUT`（`0x2A`，v2-full）写入帧（`0` 表示原厂 1,139 s，自定义范围 `60..=65534`）。
pub fn encode_sleep_timeout_write(timeout_sec: u16) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    validate_sleep_timeout_sec(timeout_sec)?;
    encode_hid_write(HidCommand::SleepTimeout, &timeout_sec.to_le_bytes())
}

/// 编码 `SLEEP_TIMEOUT`（`0x2A`）写入帧并显式指定持久性模式（`[lo, hi, persist]`）。
pub fn encode_sleep_timeout_write_with_persistence(
    timeout_sec: u16,
    persistence: PersistenceMode,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    validate_sleep_timeout_sec(timeout_sec)?;
    let bytes = timeout_sec.to_le_bytes();
    encode_hid_write(
        HidCommand::SleepTimeout,
        &[bytes[0], bytes[1], persistence.as_u8()],
    )
}

fn validate_sleep_timeout_sec(timeout_sec: u16) -> Result<(), ProtocolError> {
    if timeout_sec != 0 && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&timeout_sec) {
        return Err(ProtocolError::InvalidParameter {
            field: "timeout_sec",
            reason: format!(
                "期望 0（原厂默认 {SLEEP_TIMEOUT_STOCK_DEFAULT_SEC}s）或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {timeout_sec}"
            ),
        });
    }
    Ok(())
}

/// 解码 `SLEEP_TIMEOUT`（`0x2A`，v2-full）读取响应（`LEN = 3`：`[en, lo, hi]`）。
pub fn decode_sleep_timeout_response(buf: &[u8]) -> Result<(bool, u16), ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::SleepTimeout,
        HID_SLEEP_TIMEOUT_RSP_LEN,
    )?;
    let p = rsp.payload();
    Ok((p[0] != 0, u16::from_le_bytes([p[1], p[2]])))
}

/// 编码 `OFF_TIMER`（`0x2E`）写入帧（`enabled = false` 或 `minutes` 位于 `1..=254`）。
pub fn encode_off_timer_write(
    enabled: bool,
    minutes: u8,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if enabled && !(OFF_TIMER_MIN_MINUTES..=OFF_TIMER_MAX_MINUTES).contains(&minutes) {
        return Err(ProtocolError::InvalidParameter {
            field: "minutes",
            reason: format!(
                "启用时期望范围 {OFF_TIMER_MIN_MINUTES}..={OFF_TIMER_MAX_MINUTES}，实际为 {minutes}"
            ),
        });
    }
    encode_hid_write(HidCommand::OffTimer, &[u8::from(enabled), minutes])
}

/// 解码 `OFF_TIMER`（`0x2E`）读取响应，归一化原厂 `1.2.5` 的 `(1, 0x44)` 缺陷（勘误 E-08）。
pub fn decode_off_timer_response(
    buf: &[u8],
    track: FirmwareTrack,
) -> Result<(bool, u8), ProtocolError> {
    match track {
        FirmwareTrack::V2Full | FirmwareTrack::V2Debug => {
            let rsp = decode_hid_response_strict(
                buf,
                HID_OP_READ,
                HidCommand::OffTimer,
                HID_OFF_TIMER_V2_RSP_LEN,
            )?;
            let p = rsp.payload();
            Ok((p[0] != 0, p[1]))
        }
        FirmwareTrack::Stock125 | FirmwareTrack::V2Lite => {
            let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::OffTimer, 0)?;
            let raw_en = rsp.raw[4];
            let raw_mins = rsp.raw[5];
            // 勘误 E-08：原厂在禁用态下将 0xFFFFFFFF 除以 60 得到 0x04444444，误编码为 (1, 0x44)。
            if (raw_en, raw_mins) == STOCK_OFF_TIMER_DISABLED_BUG {
                return Ok((false, 0));
            }
            Ok((raw_en != 0, raw_mins))
        }
    }
}

/// 编码原厂 `POWER_OFF`（`0x2F`）立即关机帧。
pub fn encode_power_off_write() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(HidCommand::PowerOff, &[])
}

/// 解码原厂 `POWER_OFF`（`0x2F`）响应（`4B 80 2F 00`）。
pub fn decode_power_off_response(buf: &[u8]) -> Result<(), ProtocolError> {
    let _ = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::PowerOff, 0)?;
    Ok(())
}

/// 编码原厂 `PROMPT_TONE`（`0x2B`）读取请求。
pub fn encode_prompt_tone_read_stock_hid() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::PromptTone, &[])
}

/// 编码原厂 `1.2.5` 的 2 字节仅存 RAM `PROMPT_TONE`（`0x2B`）写入帧。
///
/// 勘误 E-12：`SYS+0x60` 极性为 `1 = 静音`、`0 = 启用`，与 BLE GAIA F14 相反。
pub fn encode_prompt_tone_write_stock_hid(
    muted: bool,
    volume: u8,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if volume > PROMPT_TONE_VOLUME_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "volume",
            reason: format!("期望范围 0..={PROMPT_TONE_VOLUME_MAX}，实际为 {volume}"),
        });
    }
    encode_hid_write(HidCommand::PromptTone, &[u8::from(muted), volume])
}

/// 解码原厂 `PROMPT_TONE`（`0x2B`）读取响应（`4B 80 2B 00 <mute_raw> <vol>`，勘误 E-12）。
pub fn decode_prompt_tone_response_stock_hid(buf: &[u8]) -> Result<(bool, u8), ProtocolError> {
    let rsp = decode_hid_response_strict(buf, HID_OP_READ, HidCommand::PromptTone, 0)?;
    Ok((rsp.raw[4] != 0, rsp.raw[5]))
}

/// 编码 `HID 0x26`（`STATUS_SNAPSHOT`）分页读取请求（`page = 0` 核心状态，`page = 1` VU 遥测）。
pub fn encode_status_snapshot_read(page: u8) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    match page {
        HID_SNAPSHOT_PAGE_STATUS => encode_hid_read(HidCommand::StatusSnapshot, &[]),
        HID_SNAPSHOT_PAGE_VU => {
            encode_hid_read(HidCommand::StatusSnapshot, &[HID_SNAPSHOT_PAGE_VU])
        }
        _ => Err(ProtocolError::InvalidParameter {
            field: "snapshot_page",
            reason: format!(
                "期望 {HID_SNAPSHOT_PAGE_STATUS} 或 {HID_SNAPSHOT_PAGE_VU}，实际为 {page}"
            ),
        }),
    }
}

/// 将 `HID 0x26 page=0`（`STATUS_SNAPSHOT`，`LEN = 24`）原子快照解码为 `DeviceSnapshot`。
pub fn decode_status_snapshot_response(
    buf: &[u8],
    firmware_version: impl Into<String>,
) -> Result<DeviceSnapshot, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::StatusSnapshot,
        HID_SNAPSHOT_PAYLOAD_LEN,
    )?;
    let p = rsp.payload();
    let v2_magic = p[0];
    if v2_magic != V2_SNAPSHOT_PAGE0_MAGIC {
        return Err(ProtocolError::InvalidParameter {
            field: "v2_magic_ver",
            reason: format!("期望 0x{V2_SNAPSHOT_PAGE0_MAGIC:02X}，实际为 0x{v2_magic:02X}"),
        });
    }
    let track = match p[1] {
        V2_PROFILE_ID_LITE => FirmwareTrack::V2Lite,
        V2_PROFILE_ID_FULL => FirmwareTrack::V2Full,
        V2_PROFILE_ID_DEBUG => FirmwareTrack::V2Debug,
        other => {
            return Err(ProtocolError::InvalidEnumValue {
                kind: "v2_profile_id",
                value: other,
            });
        }
    };
    let source = InputSource::try_from(p[2])?;
    let internal_mode = p[3];
    let master_volume = p[4];
    if master_volume > MASTER_VOL_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            reason: format!("期望范围 0..={MASTER_VOL_MAX}，实际为 {master_volume}"),
        });
    }
    let muted = p[5] != 0;
    let eq_preset = EqPreset::try_from(p[6])?;
    let pre_gain_60th = i16::from_be_bytes([p[7], p[8]]);
    let lr_reverse = p[9] != 0;
    let v2_flags = p[10];
    let led_mode = LedMode::from_v2_flags(v2_flags)?;
    let sleep_timeout_sec = u16::from_le_bytes([p[11], p[12]]);
    let led_brightness = p[13];
    let custom_r = p[14];
    let custom_g = p[15];
    let custom_b = p[16];
    let sample_rate_hz = sample_rate_from_sys52(p[17]);
    let ldac_hires = p[18] != 0;
    let prompt_tone_muted = p[19] != 0;
    let boot_default_source =
        if (v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) == 0 || p[20] == BOOT_SOURCE_FOLLOW_LAST {
            None
        } else {
            Some(InputSource::try_from(p[20])?)
        };
    let led_state = Some(p[21]);
    let awake = p[22] != 0;
    let active_boot_slot = Some(p[23]);

    Ok(DeviceSnapshot {
        track,
        firmware_version: firmware_version.into(),
        source,
        internal_mode,
        master_volume,
        muted,
        eq_preset,
        pre_gain_db: sixtieth_db_to_db(pre_gain_60th),
        lr_reverse,
        led: LedConfig::from_mode(
            led_mode,
            led_brightness,
            [custom_r, custom_g, custom_b],
            true,
        ),
        led_state,
        sleep: SleepConfig {
            auto_sleep_enabled: (v2_flags & V2_FLAG_AUTO_SLEEP) != 0,
            timeout_sec: sleep_timeout_sec,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        },
        sample_rate_hz,
        ldac_hires,
        prompt_tone_muted,
        boot_default_source,
        usb_keepalive_enabled: (v2_flags & V2_FLAG_USB_KEEPALIVE) != 0,
        awake,
        active_boot_slot,
        max_peq_bands: None,
        vu: None,
    })
}

/// 将 `HID 0x26 page=1`（实时立体声 VU 与扩展能力遥测，`LEN = 24`）解码为 `StereoVuTelemetry`。
///
/// 载荷布局（`p[0..24]`）：
/// - `p[0] = 0x21`（v2.0 page=1 魔数）
/// - `p[1] = 0x01`（页号 `1`）
/// - `p[2..4]` `left_peak: u16 LE`（`0x14366`）
/// - `p[4..6]` `right_peak: u16 LE`（`0x1436A`）
/// - `p[6..8]` `average_peak: u16 LE`（`0x14368`）
/// - `p[8]` `sample_rate_cls`（`SYS+0x52`）
/// - `p[9]` `clipping`（`0|1`）
/// - `p[10]` `bt_state`
/// - `p[11]` `max_peq_bands`（`18` 表示 18 段固件，`0` 表示旧版固件）
/// - `p[12..14]` `ext_cap_bits: u16 LE`（`bit0 = HID_CAP_PEQ_18BAND`）
pub fn decode_vu_telemetry_response(buf: &[u8]) -> Result<StereoVuTelemetry, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::StatusSnapshot,
        HID_SNAPSHOT_PAYLOAD_LEN,
    )?;
    let p = rsp.payload();
    if p[0] != V2_SNAPSHOT_PAGE1_MAGIC || p[1] != HID_SNAPSHOT_PAGE_VU {
        return Err(ProtocolError::InvalidParameter {
            field: "vu_telemetry_header",
            reason: format!(
                "期望 [0x{V2_SNAPSHOT_PAGE1_MAGIC:02X}, 0x{HID_SNAPSHOT_PAGE_VU:02X}]，实际为 [0x{:02X}, 0x{:02X}]",
                p[0], p[1]
            ),
        });
    }
    let left_peak = u16::from_le_bytes([p[2], p[3]]);
    let right_peak = u16::from_le_bytes([p[4], p[5]]);
    let average_peak = u16::from_le_bytes([p[6], p[7]]);
    let sample_rate_hz = sample_rate_from_sys52(p[8]);
    let clipping = p[9] != 0
        || left_peak >= VU_CLIPPING_PEAK_THRESHOLD
        || right_peak >= VU_CLIPPING_PEAK_THRESHOLD;
    let bt_state = Some(p[10]);
    let raw_max_peq = p[11];
    let raw_ext_caps = u16::from_le_bytes([p[12], p[13]]);
    let max_peq_bands = (raw_max_peq != 0).then_some(raw_max_peq);
    let ext_cap_bits = (raw_max_peq != 0 || raw_ext_caps != 0).then_some(raw_ext_caps);

    Ok(StereoVuTelemetry {
        left_peak,
        right_peak,
        average_peak,
        sample_rate_hz,
        clipping,
        bt_state,
        bt_codec: None,
        bt_latency_ms: None,
        bt_game_mode: None,
        bt_link_count: None,
        max_peq_bands,
        ext_cap_bits,
    })
}

/// 将 14 字节 `v2.1` VU/蓝牙遥测载荷（`HID 0x3B` 与 `GAIA F31 op 0x0A` 共享）解码为 `StereoVuTelemetry`。
pub(crate) fn decode_vu_telemetry_v21_payload(
    p: &[u8],
) -> Result<StereoVuTelemetry, ProtocolError> {
    if p.len() != usize::from(HID_VU_TELEMETRY_V21_RSP_LEN) {
        return Err(ProtocolError::InvalidParameter {
            field: "vu_telemetry_v21_payload",
            reason: format!(
                "期望 {HID_VU_TELEMETRY_V21_RSP_LEN} 字节载荷，实际为 {} 字节",
                p.len()
            ),
        });
    }
    let left_peak = u16::from_le_bytes([p[0], p[1]]);
    let right_peak = u16::from_le_bytes([p[2], p[3]]);
    let average_peak = u16::from_le_bytes([p[4], p[5]]);
    let sample_rate_hz = sample_rate_from_sys52(p[6]);
    let clipping = p[7] != 0
        || left_peak >= VU_CLIPPING_PEAK_THRESHOLD
        || right_peak >= VU_CLIPPING_PEAK_THRESHOLD;
    let bt_state = Some(p[8]);
    let bt_link_count = Some(p[9]);
    let bt_codec = Some(p[10]);
    let bt_latency_ms = Some(u16::from_le_bytes([p[11], p[12]]));
    if p[13] > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "BtGameMode",
            value: p[13],
        });
    }
    let bt_game_mode = Some(p[13] == 1);

    Ok(StereoVuTelemetry {
        left_peak,
        right_peak,
        average_peak,
        sample_rate_hz,
        clipping,
        bt_state,
        bt_codec,
        bt_latency_ms,
        bt_game_mode,
        bt_link_count,
        max_peq_bands: None,
        ext_cap_bits: None,
    })
}

/// 编码 `v2.1` `HID 0x3B`（`VU_TELEMETRY`，只读）读取请求。
pub fn encode_vu_telemetry_v21_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::VuTelemetry, &[])
}

/// 解码 `v2.1` `HID 0x3B`（`VU_TELEMETRY`，`LEN = 14`）读取响应。
pub fn decode_vu_telemetry_v21_response(buf: &[u8]) -> Result<StereoVuTelemetry, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::VuTelemetry,
        HID_VU_TELEMETRY_V21_RSP_LEN,
    )?;
    decode_vu_telemetry_v21_payload(rsp.payload())
}

/// 编码 `v2.1` `HID 0x3C`（`BT_CTRL` `sub_op = 0x01`）蓝牙游戏低延迟模式读取请求。
pub fn encode_bt_game_mode_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::BtControl, &[HID_BT_CTRL_SUBOP_GAME_MODE])
}

/// 编码 `v2.1` `HID 0x3C`（`BT_CTRL` `sub_op = 0x01`）蓝牙游戏低延迟模式写入请求。
pub fn encode_bt_game_mode_write(enabled: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::BtControl,
        &[HID_BT_CTRL_SUBOP_GAME_MODE, u8::from(enabled)],
    )
}

/// 编码 `v2.1` `HID 0x3C sub_op = 0x01` 蓝牙游戏低延迟模式写入请求并显式指定持久性（`[0x01, en, persist]`）。
pub fn encode_bt_game_mode_write_with_persistence(
    enabled: bool,
    persistence: PersistenceMode,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::BtControl,
        &[
            HID_BT_CTRL_SUBOP_GAME_MODE,
            u8::from(enabled),
            persistence.as_u8(),
        ],
    )
}

/// 解码 `v2.1` `HID 0x3C` 游戏低延迟模式读取响应（`[0x01, en, latency_ms_lo, latency_ms_hi]`）。
pub fn decode_bt_game_mode_response(buf: &[u8]) -> Result<(bool, u16), ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::BtControl,
        HID_BT_CTRL_GAME_MODE_RSP_LEN,
    )?;
    let p = rsp.payload();
    if p[0] != HID_BT_CTRL_SUBOP_GAME_MODE {
        return Err(ProtocolError::InvalidParameter {
            field: "bt_ctrl_sub_op",
            reason: format!(
                "期望 0x{HID_BT_CTRL_SUBOP_GAME_MODE:02X}，实际为 0x{:02X}",
                p[0]
            ),
        });
    }
    if p[1] > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "BtGameMode",
            value: p[1],
        });
    }
    let latency_ms = u16::from_le_bytes([p[2], p[3]]);
    Ok((p[1] == 1, latency_ms))
}

/// 编码 `v2.1` `HID 0x3C`（`BT_CTRL` `sub_op = 0x02`）远程进入蓝牙配对请求。
pub fn encode_bt_enter_pairing() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::BtControl,
        &[HID_BT_CTRL_SUBOP_ENTER_PAIRING, HID_BT_CTRL_ACTION_CONFIRM],
    )
}

/// 编码 `v2.1` `HID 0x3C`（`BT_CTRL` `sub_op = 0x03`）不关机清除蓝牙配对表 PDL 请求。
///
/// 区别于原厂 `HID 0x05`（清空配对表并立即关机 `MODE = 12`）。
pub fn encode_bt_clear_pdl() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::BtControl,
        &[HID_BT_CTRL_SUBOP_CLEAR_PDL, HID_BT_CTRL_ACTION_CONFIRM],
    )
}

/// 编码 `v2.1` `HID 0x3C`（`BT_CTRL` `sub_op = 0x04`）蓝牙一拖二 Labs 状态读取请求。
pub fn encode_bt_multipoint_labs_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::BtControl, &[HID_BT_CTRL_SUBOP_MULTIPOINT_LABS])
}

/// 编码 `v2.1` `HID 0x3C`（`BT_CTRL` `sub_op = 0x04`）蓝牙一拖二 Labs 写入请求。
///
/// 强制守住 LDAC 内存保护互斥红线：开启一拖二时 `force_disable_ldac` 必须为 `true`。
pub fn encode_bt_multipoint_labs_write(
    enabled: bool,
    force_disable_ldac: bool,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if enabled && !force_disable_ldac {
        return Err(ProtocolError::InvalidParameter {
            field: "force_disable_ldac",
            reason: "开启蓝牙一拖二 Labs 时必须设置 force_disable_ldac=true，防止双 A2DP 与 LDAC 并发缓冲溢出"
                .to_owned(),
        });
    }
    encode_hid_write(
        HidCommand::BtControl,
        &[
            HID_BT_CTRL_SUBOP_MULTIPOINT_LABS,
            u8::from(enabled),
            u8::from(force_disable_ldac),
        ],
    )
}

/// 编码 `v2.1` `HID 0x3C sub_op = 0x04` 蓝牙一拖二 Labs 写入请求并显式指定持久性（`[0x04, en, force, persist]`）。
pub fn encode_bt_multipoint_labs_write_with_persistence(
    enabled: bool,
    force_disable_ldac: bool,
    persistence: PersistenceMode,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if enabled && !force_disable_ldac {
        return Err(ProtocolError::InvalidParameter {
            field: "force_disable_ldac",
            reason: "开启蓝牙一拖二 Labs 时必须设置 force_disable_ldac=true，防止双 A2DP 与 LDAC 并发缓冲溢出"
                .to_owned(),
        });
    }
    encode_hid_write(
        HidCommand::BtControl,
        &[
            HID_BT_CTRL_SUBOP_MULTIPOINT_LABS,
            u8::from(enabled),
            u8::from(force_disable_ldac),
            persistence.as_u8(),
        ],
    )
}

/// 解码 `v2.1` `HID 0x3C` 蓝牙一拖二 Labs 读取响应。
///
/// 冻结固件线协议载荷为 `[0x04, multipoint_en, ldac_en]`（`ldac_en == 1` 表示 LDAC 开启，`0` 表示 LDAC 关闭），
/// 本函数返回 `(multipoint_enabled, ldac_forced_off)`，其中 `ldac_forced_off = (ldac_en == 0)`。
pub fn decode_bt_multipoint_labs_response(buf: &[u8]) -> Result<(bool, bool), ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::BtControl,
        HID_BT_CTRL_MULTIPOINT_RSP_LEN,
    )?;
    let p = rsp.payload();
    if p[0] != HID_BT_CTRL_SUBOP_MULTIPOINT_LABS {
        return Err(ProtocolError::InvalidParameter {
            field: "bt_ctrl_sub_op",
            reason: format!(
                "期望 0x{HID_BT_CTRL_SUBOP_MULTIPOINT_LABS:02X}，实际为 0x{:02X}",
                p[0]
            ),
        });
    }
    if p[1] > 1 || p[2] > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "BtMultipointLabs",
            value: if p[1] > 1 { p[1] } else { p[2] },
        });
    }
    Ok((p[1] == 1, p[2] == 0))
}

/// 将 `[-24.0, 0.0] dB` 衰减校验并量化为 `0..=480` 步（每步 `0.05 dB`），严禁正增益。
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn encode_lr_balance_attenuation_steps(
    field: &'static str,
    attenuation_db: f32,
) -> Result<u16, ProtocolError> {
    if !attenuation_db.is_finite() {
        return Err(ProtocolError::NonFiniteValue { field });
    }
    if attenuation_db > LR_BALANCE_ATTEN_MAX_DB || attenuation_db < LR_BALANCE_ATTEN_MIN_DB {
        return Err(ProtocolError::InvalidParameter {
            field,
            reason: format!(
                "期望范围 [{LR_BALANCE_ATTEN_MIN_DB}, {LR_BALANCE_ATTEN_MAX_DB}] dB（严禁正增益），实际为 {attenuation_db} dB"
            ),
        });
    }
    let steps = ((-f64::from(attenuation_db)) / f64::from(LR_BALANCE_STEP_DB))
        .round()
        .clamp(0.0, f64::from(LR_BALANCE_MAX_STEPS)) as u16;
    Ok(steps)
}

/// 将 `0..=480` 步（每步 `0.05 dB`）解码为 `[-24.0, 0.0] dB` 衰减。
pub(crate) fn decode_lr_balance_attenuation_steps(
    field: &'static str,
    steps: u16,
) -> Result<f32, ProtocolError> {
    if steps > LR_BALANCE_MAX_STEPS {
        return Err(ProtocolError::InvalidParameter {
            field,
            reason: format!("期望范围 0..={LR_BALANCE_MAX_STEPS} 步，实际为 {steps}"),
        });
    }
    if steps == 0 {
        return Ok(0.0);
    }
    Ok(-(f32::from(steps) * LR_BALANCE_STEP_DB))
}

/// 编码 `v2.1` `HID 0x3D`（`ACOUSTIC_CAL` `sub_op = 0x01`）0.05 dB L/R 平衡读取请求。
pub fn encode_lr_balance_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::AcousticCalib, &[HID_ACOUSTIC_SUBOP_LR_BALANCE])
}

/// 编码 `v2.1` `HID 0x3D`（`ACOUSTIC_CAL` `sub_op = 0x01`）0.05 dB L/R 平衡写入请求。
///
/// 仅接受 `[-24.0, 0.0] dB` 衰减（对应 `0..=480` 步），严禁任何正增益。
pub fn encode_lr_balance_write(
    left_attenuation_db: f32,
    right_attenuation_db: f32,
    persist: bool,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_lr_balance_write_with_persistence(
        left_attenuation_db,
        right_attenuation_db,
        PersistenceMode::from_bool(persist),
    )
}

/// 使用强类型 [`PersistenceMode`] 编码 `HID 0x3D sub_op = 0x01` L/R 平衡写入请求。
pub fn encode_lr_balance_write_with_persistence(
    left_attenuation_db: f32,
    right_attenuation_db: f32,
    persistence: PersistenceMode,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    let left_steps =
        encode_lr_balance_attenuation_steps("left_attenuation_db", left_attenuation_db)?;
    let right_steps =
        encode_lr_balance_attenuation_steps("right_attenuation_db", right_attenuation_db)?;
    let l = left_steps.to_le_bytes();
    let r = right_steps.to_le_bytes();
    encode_hid_write(
        HidCommand::AcousticCalib,
        &[
            HID_ACOUSTIC_SUBOP_LR_BALANCE,
            l[0],
            l[1],
            r[0],
            r[1],
            persistence.as_u8(),
        ],
    )
}

/// 解码 `v2.1` `HID 0x3D` 0.05 dB L/R 平衡读取响应（`[0x01, l_lo, l_hi, r_lo, r_hi]`）。
pub fn decode_lr_balance_response(buf: &[u8]) -> Result<(f32, f32), ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::AcousticCalib,
        HID_LR_BALANCE_RSP_LEN,
    )?;
    let p = rsp.payload();
    if p[0] != HID_ACOUSTIC_SUBOP_LR_BALANCE {
        return Err(ProtocolError::InvalidParameter {
            field: "acoustic_cal_sub_op",
            reason: format!(
                "期望 0x{HID_ACOUSTIC_SUBOP_LR_BALANCE:02X}，实际为 0x{:02X}",
                p[0]
            ),
        });
    }
    let left_steps = u16::from_le_bytes([p[1], p[2]]);
    let right_steps = u16::from_le_bytes([p[3], p[4]]);
    let left_db = decode_lr_balance_attenuation_steps("left_attenuation_db", left_steps)?;
    let right_db = decode_lr_balance_attenuation_steps("right_attenuation_db", right_steps)?;
    Ok((left_db, right_db))
}

/// 编码 `v2.1` `HID 0x3D`（`ACOUSTIC_CAL` `sub_op = 0x02`）一键单声道 `-3 dB` 下混读取请求。
pub fn encode_mono_downmix_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(
        HidCommand::AcousticCalib,
        &[HID_ACOUSTIC_SUBOP_MONO_DOWNMIX],
    )
}

/// 编码 `v2.1` `HID 0x3D`（`ACOUSTIC_CAL` `sub_op = 0x02`）一键单声道 `-3 dB` 下混写入请求。
pub fn encode_mono_downmix_write(enabled: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::AcousticCalib,
        &[HID_ACOUSTIC_SUBOP_MONO_DOWNMIX, u8::from(enabled)],
    )
}

/// 解码 `v2.1` `HID 0x3D` 一键单声道下混读取响应（`[0x02, en]`）。
pub fn decode_mono_downmix_response(buf: &[u8]) -> Result<bool, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::AcousticCalib,
        HID_MONO_DOWNMIX_RSP_LEN,
    )?;
    let p = rsp.payload();
    if p[0] != HID_ACOUSTIC_SUBOP_MONO_DOWNMIX {
        return Err(ProtocolError::InvalidParameter {
            field: "acoustic_cal_sub_op",
            reason: format!(
                "期望 0x{HID_ACOUSTIC_SUBOP_MONO_DOWNMIX:02X}，实际为 0x{:02X}",
                p[0]
            ),
        });
    }
    if p[1] > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "MonoDownmix",
            value: p[1],
        });
    }
    Ok(p[1] == 1)
}

/// 校验 `[addr, addr + len)` 是否完全落在 `v2-debug` `HID 0x3E sub_op 2` 4 个白名单安全 RAM 窗口内。
pub fn is_whitelisted_debug_ram_window(addr: u32, len: u8) -> bool {
    if !(HID_DEBUG_AGENT_PEEK_MIN_LEN..=HID_DEBUG_AGENT_PEEK_MAX_LEN).contains(&len) {
        return false;
    }
    let Some(end) = addr.checked_add(u32::from(len)) else {
        return false;
    };
    DEBUG_RAM_PEEK_WHITELIST_WINDOWS
        .iter()
        .any(|&(win_start, win_end)| addr >= win_start && end <= win_end)
}

/// 编码 `v2-debug` `HID 0x3E sub_op = 0x00` 调试代理武装状态读取请求（`4B 80 3E 01 00`）。
pub fn encode_debug_agent_arm_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::DebugAgent, &[HID_DEBUG_AGENT_SUBOP_ARM])
}

/// 编码 `v2-debug` `HID 0x3E sub_op = 0x00` 调试代理武装/解除写入请求（`4B 01 3E 02 00 <0|1>`）。
pub fn encode_debug_agent_arm_write(armed: bool) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::DebugAgent,
        &[HID_DEBUG_AGENT_SUBOP_ARM, u8::from(armed)],
    )
}

/// 解码 `v2-debug` `HID 0x3E sub_op = 0x00` 调试代理武装状态读取响应（`4B 80 3E 03 00 <armed> <ring_head>`）。
pub fn decode_debug_agent_arm_response(buf: &[u8]) -> Result<DebugAgentStatus, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::DebugAgent,
        HID_DEBUG_AGENT_ARM_RSP_LEN,
    )?;
    let p = rsp.payload();
    if p[0] != HID_DEBUG_AGENT_SUBOP_ARM {
        return Err(ProtocolError::InvalidParameter {
            field: "debug_agent_sub_op",
            reason: format!(
                "期望 0x{HID_DEBUG_AGENT_SUBOP_ARM:02X}，实际为 0x{:02X}",
                p[0]
            ),
        });
    }
    if p[1] > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "DebugAgentArmed",
            value: p[1],
        });
    }
    Ok(DebugAgentStatus {
        armed: p[1] == 1,
        ring_head: p[2],
    })
}

/// 编码 `v2-debug` `HID 0x3E sub_op = 0x01` 诊断环形日志读取请求（`4B 80 3E 01 01`）。
pub fn encode_debug_agent_ring_log_read() -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_read(HidCommand::DebugAgent, &[HID_DEBUG_AGENT_SUBOP_RING_LOG])
}

/// 编码 `v2-debug` `HID 0x3E sub_op = 0x01` 诊断环形日志单字节标记写入请求（`4B 01 3E 02 01 <marker>`）。
pub fn encode_debug_agent_ring_log_push(marker: u8) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    encode_hid_write(
        HidCommand::DebugAgent,
        &[HID_DEBUG_AGENT_SUBOP_RING_LOG, marker],
    )
}

/// 解码 `v2-debug` `HID 0x3E sub_op = 0x01` 诊断环形日志响应（`4B 80 3E 07 01 <head> <b0..b4>`）。
pub fn decode_debug_agent_ring_log_response(buf: &[u8]) -> Result<DebugRingLog, ProtocolError> {
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::DebugAgent,
        HID_DEBUG_AGENT_RING_LOG_RSP_LEN,
    )?;
    let p = rsp.payload();
    if p[0] != HID_DEBUG_AGENT_SUBOP_RING_LOG {
        return Err(ProtocolError::InvalidParameter {
            field: "debug_agent_sub_op",
            reason: format!(
                "期望 0x{HID_DEBUG_AGENT_SUBOP_RING_LOG:02X}，实际为 0x{:02X}",
                p[0]
            ),
        });
    }
    let mut entries = [0_u8; HID_DEBUG_AGENT_RING_LOG_LEN];
    entries.copy_from_slice(&p[2..2 + HID_DEBUG_AGENT_RING_LOG_LEN]);
    Ok(DebugRingLog {
        head: p[1],
        entries,
    })
}

/// 编码 `v2-debug` `HID 0x3E sub_op = 0x02` 只读白名单 RAM 窥探请求（`4B 80 3E 06 02 <addr:u32 LE> <len:1..=16>`）。
///
/// 强制在协议层校验长度 `1..=16` 且目标区间完全落于 4 个白名单安全 RAM 窗口内（Fail-Closed 拒绝 MMIO）。
pub fn encode_debug_agent_ram_peek(
    addr: u32,
    len: u8,
) -> Result<[u8; HID_REPORT_LEN], ProtocolError> {
    if !(HID_DEBUG_AGENT_PEEK_MIN_LEN..=HID_DEBUG_AGENT_PEEK_MAX_LEN).contains(&len) {
        return Err(ProtocolError::InvalidParameter {
            field: "debug_ram_peek.len",
            reason: format!(
                "期望窥探长度 {HID_DEBUG_AGENT_PEEK_MIN_LEN}..={HID_DEBUG_AGENT_PEEK_MAX_LEN} 字节，实际为 {len}"
            ),
        });
    }
    if !is_whitelisted_debug_ram_window(addr, len) {
        return Err(ProtocolError::InvalidParameter {
            field: "debug_ram_peek.addr",
            reason: format!(
                "地址区间 [0x{addr:08X}, +0x{len:02X}) 不在 v2-debug 只读白名单 RAM 窗口内（已拦截 MMIO/越界访问）"
            ),
        });
    }
    let a = addr.to_le_bytes();
    encode_hid_read(
        HidCommand::DebugAgent,
        &[HID_DEBUG_AGENT_SUBOP_RAM_PEEK, a[0], a[1], a[2], a[3], len],
    )
}

/// 解码 `v2-debug` `HID 0x3E sub_op = 0x02` 白名单 RAM 窥探响应（`4B 80 3E <len+2> 02 <len> <bytes...>`）。
pub fn decode_debug_agent_ram_peek_response(
    buf: &[u8],
    expected_len: u8,
) -> Result<Vec<u8>, ProtocolError> {
    if !(HID_DEBUG_AGENT_PEEK_MIN_LEN..=HID_DEBUG_AGENT_PEEK_MAX_LEN).contains(&expected_len) {
        return Err(ProtocolError::InvalidParameter {
            field: "debug_ram_peek.len",
            reason: format!(
                "期望窥探长度 {HID_DEBUG_AGENT_PEEK_MIN_LEN}..={HID_DEBUG_AGENT_PEEK_MAX_LEN} 字节，实际为 {expected_len}"
            ),
        });
    }
    let rsp = decode_hid_response_strict(
        buf,
        HID_OP_READ,
        HidCommand::DebugAgent,
        expected_len.saturating_add(2),
    )?;
    let p = rsp.payload();
    if p[0] != HID_DEBUG_AGENT_SUBOP_RAM_PEEK {
        return Err(ProtocolError::InvalidParameter {
            field: "debug_agent_sub_op",
            reason: format!(
                "期望 0x{HID_DEBUG_AGENT_SUBOP_RAM_PEEK:02X}，实际为 0x{:02X}",
                p[0]
            ),
        });
    }
    if p[1] != expected_len {
        return Err(ProtocolError::InvalidParameter {
            field: "debug_ram_peek.len",
            reason: format!("固件返回长度 {} 与请求长度 {expected_len} 不匹配", p[1]),
        });
    }
    Ok(p[2..2 + usize::from(expected_len)].to_vec())
}

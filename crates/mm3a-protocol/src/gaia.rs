//! `BLE GAIA`（`00001100-...`）与 Classic RFCOMM PDU 编解码器。
//!
//! - 严格遵循固件 `0x10021682` 的 `<= 20 B` **入站 BLE RX** 上限；
//! - 放行下行 BLE TX 长通知（如 64 B `F5 0x0A05` 全量 PEQ、27 B `F0 0x0001` 能力表）与 Classic RFCOMM（上限 240 B）；
//! - 零 `.expect()` / `.unwrap()` 生产路径。

use crate::constants::{
    BLE_GAIA_MAX_RX_LEN, BOOT_SOURCE_FOLLOW_LAST, COMPACT_CAP_PEQ_18BAND, COMPACT_LDAC_HIRES_BIT,
    COMPACT_SR_CODE_MASK, GAIA_ERR_IN_PROGRESS, GAIA_F5_ALL_BANDS_PAYLOAD_LEN,
    GAIA_F5_EXT_BANDS_PAYLOAD_LEN, GAIA_F5_INTERNAL_BAND_LEN,
    GAIA_F5_SINGLE_BAND_APPLY_PAYLOAD_LEN, GAIA_F5_SINGLE_BAND_PAYLOAD_LEN,
    GAIA_F23_BUILD_INFO_RSP_LEN, GAIA_F30_STATUS_TAG, GAIA_F31_COMPACT_SNAPSHOT_PAYLOAD_LEN,
    GAIA_OP_CODE_MASK, GAIA_OP_ERROR_BIT, GAIA_PDU_HEADER_LEN, GAIA_VENDOR_ID,
    HID_ACOUSTIC_SUBOP_LR_BALANCE, HID_ACOUSTIC_SUBOP_MONO_DOWNMIX, HID_BOOT_CONFIG_RSP_LEN,
    HID_BT_CTRL_ACTION_CONFIRM, HID_LED_CTRL_RSP_LEN, HID_LR_BALANCE_RSP_LEN,
    HID_MONO_DOWNMIX_RSP_LEN, HID_SLEEP_TIMEOUT_RSP_LEN, HID_VU_TELEMETRY_V21_RSP_LEN,
    MASTER_VOL_MAX_FINE, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, PEQ_BAND_EXT_COUNT,
    PEQ_BAND_MAX_INDEX, PEQ_BAND_MAX_INDEX_EXT, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB,
    PEQ_GAIN_MIN_DB, PEQ_Q_MAX, PEQ_Q_MIN, PROMPT_TONE_VOLUME_MAX, Q12_SCALE_F32, Q12_SCALE_F64,
    RFCOMM_GAIA_FLAGS_ZERO, RFCOMM_GAIA_MAX_LEN, RFCOMM_GAIA_MIN_FRAME_LEN, RFCOMM_GAIA_SOF,
    RFCOMM_GAIA_VER_3, RFCOMM_GAIA_VER_4, SIXTIETH_DB_SCALE_F64, SLEEP_TIMEOUT_MAX_SEC,
    SLEEP_TIMEOUT_MIN_SEC, V2_PROFILE_ID_DEBUG, V2_PROFILE_ID_FULL, V2_PROFILE_ID_LITE,
    V2_SNAPSHOT_PAGE0_MAGIC,
};
use crate::error::ProtocolError;
use crate::hid::{
    decode_lr_balance_attenuation_steps, decode_vu_telemetry_v21_payload,
    encode_lr_balance_attenuation_steps, validate_peq_band, validate_peq_band_with_limit,
};
use crate::nvram::{
    V2_FLAG_AUTO_SLEEP, V2_FLAG_LED_MODE_MASK, V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE,
    V2_FLAG_VALID_MASK, validate_v2_flags,
};
use crate::pregain::{encode_pre_gain_sixtieth_strict, sixtieth_db_to_db};
use crate::types::{
    BootConfig, DeviceSnapshot, EqPreset, FilterType, FirmwareBuildInfo, FirmwareTrack,
    InputSource, LedConfig, LedMode, PeqBand, PersistenceMode, SleepConfig, StereoVuTelemetry,
    VolumeCommand, sample_rate_from_sys52,
};
use crate::volume_wire::{
    encode_volume_command_payload, validate_compact_snapshot_vol, validate_master_vol_get_triplet,
    validate_master_vol_set_pair,
};

const VENDOR_HI: u8 = (GAIA_VENDOR_ID >> 8) as u8;
const VENDOR_LO: u8 = (GAIA_VENDOR_ID & 0xFF) as u8;

/// 各 `BLE GAIA` Feature 下的操作码常量集合（F0/F5/F14/F16/F23/F24/F30/F31）。
pub mod gaia_ops {
    pub const F0_GET_API_FEATURES: u8 = 0x01;
    pub const F0_GET_DEVICE_NAME: u8 = 0x04;
    pub const F0_GET_FIRMWARE_VERSION: u8 = 0x05;

    pub const F5_GET_EQ_PRESET: u8 = 0x02;
    pub const F5_SET_EQ_PRESET: u8 = 0x03;
    pub const F5_GET_PEQ_ALL: u8 = 0x05;
    pub const F5_SET_PEQ_BAND: u8 = 0x06;

    pub const F14_GET_PROMPT_TONE: u8 = 0x01;
    pub const F14_SET_PROMPT_TONE: u8 = 0x02;

    pub const F16_GET_LDAC: u8 = 0x02;
    pub const F16_SET_LDAC: u8 = 0x04;

    pub const F23_GET_INPUT_SOURCE: u8 = 0x01;
    pub const F23_SET_INPUT_SOURCE: u8 = 0x02;
    pub const F23_GET_BUILD_INFO: u8 = 0x03;

    pub const F24_POWER_OFF: u8 = 0x01;
    pub const F24_POWER_OFF_CONFIRM_ARG: u8 = 0x01;

    pub const F30_GET_LR_REVERSE: u8 = 0x01;
    pub const F30_SET_LR_REVERSE: u8 = 0x02;

    pub const F31_GET_AUTO_SLEEP: u8 = 0x01;
    pub const F31_SET_AUTO_SLEEP: u8 = 0x02;
    pub const F31_GET_MASTER_VOL: u8 = 0x03;
    pub const F31_SET_MASTER_VOL: u8 = 0x04;
    pub const F31_GET_LED_CTRL: u8 = 0x05;
    pub const F31_SET_LED_CTRL: u8 = 0x06;
    pub const F31_GET_COMPACT_SNAPSHOT: u8 = 0x07;
    pub const F31_GET_BOOT_CONFIG: u8 = 0x08;
    pub const F31_SET_BOOT_CONFIG: u8 = 0x09;
    pub const F31_GET_VU_TELEMETRY: u8 = 0x0A;
    pub const F31_BT_GAME_MODE: u8 = 0x0B;
    pub const F31_BT_ENTER_PAIRING: u8 = 0x0C;
    pub const F31_BT_CLEAR_PDL: u8 = 0x0D;
    pub const F31_BT_MULTIPOINT_LABS: u8 = 0x0E;
    pub const F31_ACOUSTIC_CAL: u8 = 0x0F;
    pub const F31_EQ_SAVE_FLASH: u8 = 0x10;
}

const F14_PROMPT_TONE_RSP_MIN_LEN: usize = 3;
const F30_LR_REVERSE_RSP_MIN_LEN: usize = 2;

/// `GAIA` 功能命令基字节（偶数表示请求，奇数表示响应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GaiaFeature {
    /// Feature 0（`0x00`/`0x01`）：基础身份与固件版本信息。
    Core = 0x00,
    /// Feature 5（`0x0A`/`0x0B`）：EQ 预设与 8 段 `PEQ`（原厂 `1.2.5` 与 v2）。
    Eq = 0x0A,
    /// Feature 14（`0x1C`/`0x1D`）：持久化提示音静音与音量（原厂 `1.2.5`，NVRAM `0xEB..0xEF`）。
    PromptTone = 0x1C,
    /// Feature 16（`0x20`/`0x21`）：Sony `LDAC` 96 kHz 开关（原厂 `1.2.5`，NVRAM `0xF7`）。
    Ldac = 0x20,
    /// Feature 23（`0x2E`/`0x2F`）：五路输入源直切（`mm3a-switch` / v2）。
    AudioResource = 0x2E,
    /// Feature 24（`0x30`/`0x31`）：远程关机（原厂 `1.2.5`，仅限稳定蓝牙模式）。
    PowerOff = 0x30,
    /// Feature 30（`0x3C`/`0x3D`）：硬件安全的左右声道反转（原厂 `1.2.5` + v2 NVRAM）。
    LrReverse = 0x3C,
    /// Feature 31（`0x3E`/`0x3F`）：统一 `v2-full` 无线控制（严格 `<= 20 B`）。
    UnifiedV2 = 0x3E,
}

impl GaiaFeature {
    pub const fn request_byte(self) -> u8 {
        self as u8
    }

    pub const fn response_byte(self) -> u8 {
        (self as u8) | 0x01
    }
}

/// 解析后的 `GAIA` PDU（`[vendor_hi, vendor_lo, feature_byte, op, payload...]`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GaiaPdu {
    pub vendor_id: u16,
    pub feature_byte: u8,
    pub op: u8,
    pub payload: Vec<u8>,
}

impl GaiaPdu {
    pub fn new(feature_byte: u8, op: u8, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            vendor_id: GAIA_VENDOR_ID,
            feature_byte,
            op,
            payload: payload.into(),
        }
    }

    pub fn request(feature: GaiaFeature, op: u8, payload: impl Into<Vec<u8>>) -> Self {
        Self::new(feature.request_byte(), op, payload)
    }

    fn encode_raw_unchecked_len(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(GAIA_PDU_HEADER_LEN + self.payload.len());
        out.extend_from_slice(&self.vendor_id.to_be_bytes());
        out.push(self.feature_byte);
        out.push(self.op);
        out.extend_from_slice(&self.payload);
        out
    }

    /// 按 `BLE GATT 1101` 入站 RX 格式编码此 PDU，严格执行固件 `20 B` RX 截断上限（`0x10021682`）。
    pub fn encode_ble(&self) -> Result<Vec<u8>, ProtocolError> {
        let total = GAIA_PDU_HEADER_LEN + self.payload.len();
        if total > BLE_GAIA_MAX_RX_LEN {
            return Err(ProtocolError::BleGaiaPduTooLarge { len: total });
        }
        Ok(self.encode_raw_unchecked_len())
    }

    /// 将此 PDU 封装进 Classic Bluetooth RFCOMM GAIA 帧（`FF <ver 3|4> 00 <len> <pdu>`），
    /// 允许最大 `240 B` PDU（不受 BLE 20 B 入站上限约束）。
    pub fn encode_rfcomm(&self, version: u8) -> Result<Vec<u8>, ProtocolError> {
        if version != RFCOMM_GAIA_VER_3 && version != RFCOMM_GAIA_VER_4 {
            return Err(ProtocolError::InvalidParameter {
                field: "rfcomm_version",
                reason: format!(
                    "期望 {RFCOMM_GAIA_VER_3} 或 {RFCOMM_GAIA_VER_4}，实际为 {version}"
                ),
            });
        }
        let total = GAIA_PDU_HEADER_LEN + self.payload.len();
        if total > RFCOMM_GAIA_MAX_LEN {
            return Err(ProtocolError::RfcommGaiaPduTooLarge {
                len: total,
                max: RFCOMM_GAIA_MAX_LEN,
            });
        }
        let pdu = self.encode_raw_unchecked_len();
        let mut out = Vec::with_capacity(GAIA_PDU_HEADER_LEN + pdu.len());
        out.push(RFCOMM_GAIA_SOF);
        out.push(version);
        out.push(RFCOMM_GAIA_FLAGS_ZERO); // spp_guard 要求 flags 字节为 0
        #[allow(clippy::cast_possible_truncation)]
        out.push(pdu.len() as u8);
        out.extend_from_slice(&pdu);
        Ok(out)
    }

    /// 解码下行 BLE GATT TX 通知或裸 GAIA PDU（不施加入站 20 B 限制，支持 64 B `F5 0x0A05` 与 27 B `F0 0x0001`）。
    pub fn decode_ble(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() < GAIA_PDU_HEADER_LEN {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!(
                    "PDU 过短（{} 字节，至少需要 {GAIA_PDU_HEADER_LEN} 字节）",
                    bytes.len()
                ),
            });
        }
        let vendor_id = u16::from_be_bytes([bytes[0], bytes[1]]);
        if vendor_id != GAIA_VENDOR_ID {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!("非预期厂商 ID 0x{vendor_id:04X}，期望 0x{GAIA_VENDOR_ID:04X}"),
            });
        }
        Ok(Self {
            vendor_id,
            feature_byte: bytes[2],
            op: bytes[3],
            payload: bytes[GAIA_PDU_HEADER_LEN..].to_vec(),
        })
    }

    /// 解码 Classic Bluetooth RFCOMM GAIA 帧（`FF <3|4> 00 <len> <pdu>`），上限 `240 B`。
    pub fn decode_rfcomm(bytes: &[u8]) -> Result<(u8, Self), ProtocolError> {
        if bytes.len() < RFCOMM_GAIA_MIN_FRAME_LEN {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!(
                    "RFCOMM 帧过短（{} 字节，至少需要 {RFCOMM_GAIA_MIN_FRAME_LEN} 字节）",
                    bytes.len()
                ),
            });
        }
        if bytes[0] != RFCOMM_GAIA_SOF {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!(
                    "无效的 RFCOMM 帧头 0x{:02X}（期望 0x{RFCOMM_GAIA_SOF:02X}）",
                    bytes[0]
                ),
            });
        }
        let version = bytes[1];
        if version != RFCOMM_GAIA_VER_3 && version != RFCOMM_GAIA_VER_4 {
            return Err(ProtocolError::InvalidParameter {
                field: "rfcomm_version",
                reason: format!(
                    "期望 {RFCOMM_GAIA_VER_3} 或 {RFCOMM_GAIA_VER_4}，实际为 {version}"
                ),
            });
        }
        if bytes[2] != RFCOMM_GAIA_FLAGS_ZERO {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!(
                    "RFCOMM flags 必须为 0x{RFCOMM_GAIA_FLAGS_ZERO:02X}，实际为 0x{:02X}",
                    bytes[2]
                ),
            });
        }
        let pdu_len = usize::from(bytes[3]);
        if pdu_len < GAIA_PDU_HEADER_LEN {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!("RFCOMM 内部 PDU 长度 {pdu_len} 小于 {GAIA_PDU_HEADER_LEN}"),
            });
        }
        if pdu_len > RFCOMM_GAIA_MAX_LEN {
            return Err(ProtocolError::RfcommGaiaPduTooLarge {
                len: pdu_len,
                max: RFCOMM_GAIA_MAX_LEN,
            });
        }
        if bytes.len() != GAIA_PDU_HEADER_LEN + pdu_len {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: format!(
                    "RFCOMM 帧总长 {} 与声明载荷长度 {} 不匹配",
                    bytes.len(),
                    pdu_len
                ),
            });
        }
        let pdu = Self::decode_ble(&bytes[GAIA_PDU_HEADER_LEN..])?;
        Ok((version, pdu))
    }
}

fn fixed_request(feature: GaiaFeature, op: u8) -> Vec<u8> {
    vec![VENDOR_HI, VENDOR_LO, feature.request_byte(), op]
}

fn fixed_request_1(feature: GaiaFeature, op: u8, arg0: u8) -> Vec<u8> {
    vec![VENDOR_HI, VENDOR_LO, feature.request_byte(), op, arg0]
}

/// 统一校验 GAIA 响应操作码的错误标志位（`bit 7 = 0x80`），映射为强类型设备错误。
fn check_gaia_error_bit(pdu: &GaiaPdu, feature: GaiaFeature) -> Result<(), ProtocolError> {
    if (pdu.op & GAIA_OP_ERROR_BIT) != 0 {
        let base_op = pdu.op & GAIA_OP_CODE_MASK;
        let code = pdu.payload.first().copied().unwrap_or(0xFF);
        if code == GAIA_ERR_IN_PROGRESS {
            return Err(ProtocolError::GaiaOperationInProgress {
                feature: feature.request_byte(),
                op: base_op,
            });
        }
        return Err(ProtocolError::GaiaDeviceError {
            feature: feature.request_byte(),
            op: base_op,
            code,
        });
    }
    Ok(())
}

fn check_gaia_response_feature(
    pdu: &GaiaPdu,
    feature: GaiaFeature,
    reason: &str,
) -> Result<(), ProtocolError> {
    if pdu.feature_byte != feature.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: reason.to_owned(),
        });
    }
    check_gaia_error_bit(pdu, feature)
}

fn decode_f0_cstr_response(
    bytes: &[u8],
    expected_op: u8,
    reason: &str,
) -> Result<String, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(&pdu, GaiaFeature::Core, reason)?;
    if pdu.op != expected_op {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: reason.to_owned(),
        });
    }
    let nul_pos = pdu
        .payload
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(pdu.payload.len());
    Ok(String::from_utf8_lossy(&pdu.payload[..nul_pos])
        .trim()
        .to_owned())
}

pub fn f0_get_device_name() -> Vec<u8> {
    fixed_request(GaiaFeature::Core, gaia_ops::F0_GET_DEVICE_NAME)
}

pub fn f0_get_firmware_version() -> Vec<u8> {
    fixed_request(GaiaFeature::Core, gaia_ops::F0_GET_FIRMWARE_VERSION)
}

pub fn decode_f0_device_name_response(bytes: &[u8]) -> Result<String, ProtocolError> {
    decode_f0_cstr_response(
        bytes,
        gaia_ops::F0_GET_DEVICE_NAME,
        "非预期的 F0 设备名称响应",
    )
}

pub fn decode_f0_firmware_version_response(bytes: &[u8]) -> Result<String, ProtocolError> {
    decode_f0_cstr_response(
        bytes,
        gaia_ops::F0_GET_FIRMWARE_VERSION,
        "非预期的 F0 固件版本响应",
    )
}

pub fn f5_get_eq_preset() -> Vec<u8> {
    fixed_request(GaiaFeature::Eq, gaia_ops::F5_GET_EQ_PRESET)
}

pub fn f5_set_eq_preset(preset: EqPreset) -> Vec<u8> {
    fixed_request_1(GaiaFeature::Eq, gaia_ops::F5_SET_EQ_PRESET, preset.as_u8())
}

/// 编码 `BLE GAIA F5` `0x0A05` 获取第 0 页（8 段 `0..=7`）PEQ 与 `PRE_GAIN`（原厂兼容 4 B 请求）。
pub fn f5_get_peq_all() -> Vec<u8> {
    fixed_request(GaiaFeature::Eq, gaia_ops::F5_GET_PEQ_ALL)
}

/// 编码 `BLE GAIA F5` `0x0A05` 分页 PEQ 读取请求（`page = 0` 对应段 `0..=7`，`page = 1` 对应段 `8..=17`，5 B `<= 20 B`）。
pub fn f5_get_peq_page(page: u8) -> Result<Vec<u8>, ProtocolError> {
    if page > 1 {
        return Err(ProtocolError::InvalidParameter {
            field: "peq_page",
            reason: format!("期望分页号 0 或 1，实际为 {page}"),
        });
    }
    Ok(fixed_request_1(
        GaiaFeature::Eq,
        gaia_ops::F5_GET_PEQ_ALL,
        page,
    ))
}

/// 将单段 `PeqBand` 编码为固件内部 7 B 大端布局：
/// `[freq_be16(+0..1), q_q12_be16(+2..3), type_internal(+4), gain_60th_be16(+5..6)]`。
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn encode_internal_peq_band_7b(
    band: &PeqBand,
) -> Result<[u8; GAIA_F5_INTERNAL_BAND_LEN], ProtocolError> {
    validate_peq_band_with_limit(band, PEQ_BAND_COUNT_MAX as u8)?;
    let safe_band = crate::types::canonicalize_band_for_wire(band);
    let freq = safe_band.freq_hz.to_be_bytes();
    let q_q12 = (f64::from(safe_band.q) * Q12_SCALE_F64)
        .round()
        .clamp(0.0, f64::from(u16::MAX)) as u16;
    let q_bytes = q_q12.to_be_bytes();
    let internal_filter = safe_band.filter_type.to_internal_byte();
    let gain_60th = (f64::from(safe_band.gain_db) * SIXTIETH_DB_SCALE_F64)
        .round()
        .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;
    let gain_bytes = gain_60th.to_be_bytes();
    Ok([
        freq[0],
        freq[1],
        q_bytes[0],
        q_bytes[1],
        internal_filter,
        gain_bytes[0],
        gain_bytes[1],
    ])
}

/// 编码单段 `BLE GAIA F5` `0x0A06` `PEQ + PRE_GAIN` 写入帧（支持 `0..=17`，总长 `15 B` 或带 `apply_now` 的 `16 B <= 20 B`）。
///
/// 严格对齐实机固件 `0x10026874`/`0x10027E60` 与 `RAM 0x24FF0`/`R2 0x17FB8` 字节序：
/// `[start, end, pregain_be16, freq_be16, q_q12_be16, type_internal, gain_60th_be16, (optional apply_now)]`。
#[allow(clippy::cast_possible_truncation)]
pub fn f5_set_peq_band_ext(
    band: &PeqBand,
    pre_gain_db: f32,
    apply_now: bool,
) -> Result<Vec<u8>, ProtocolError> {
    let encoded_band = encode_internal_peq_band_7b(band)?;
    let pregain_60th = encode_pre_gain_sixtieth_strict(pre_gain_db)?;
    let pg = pregain_60th.to_be_bytes();
    let mut payload = Vec::with_capacity(if apply_now {
        GAIA_F5_SINGLE_BAND_APPLY_PAYLOAD_LEN
    } else {
        GAIA_F5_SINGLE_BAND_PAYLOAD_LEN
    });
    payload.extend_from_slice(&[band.index, band.index, pg[0], pg[1]]);
    payload.extend_from_slice(&encoded_band);
    if apply_now {
        payload.push(0x01);
    }
    GaiaPdu::request(GaiaFeature::Eq, gaia_ops::F5_SET_PEQ_BAND, payload).encode_ble()
}

/// 编码单段 `BLE GAIA F5` `0x0A06` `PEQ + PRE_GAIN` 写入帧（总长 `15 B <= 20 B`，`apply_now = false`）。
pub fn f5_set_peq_band(band: &PeqBand, pre_gain_db: f32) -> Result<Vec<u8>, ProtocolError> {
    f5_set_peq_band_ext(band, pre_gain_db, false)
}

/// 解码单段 `BLE GAIA F5` `0x0A06` 请求帧，返回 `(pre_gain_db, PeqBand, apply_now)`（支持 `0..=17`）。
pub fn decode_f5_peq_band_request_ext(bytes: &[u8]) -> Result<(f32, PeqBand, bool), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::Eq.request_byte()
        || pdu.op != gaia_ops::F5_SET_PEQ_BAND
        || (pdu.payload.len() != GAIA_F5_SINGLE_BAND_PAYLOAD_LEN
            && pdu.payload.len() != GAIA_F5_SINGLE_BAND_APPLY_PAYLOAD_LEN)
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F5 0x0A06 单段 PEQ 请求".to_owned(),
        });
    }
    let start = pdu.payload[0];
    let end = pdu.payload[1];
    if start != end || usize::from(start) >= PEQ_BAND_COUNT_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "band_range",
            reason: format!(
                "单段帧要求 start==end 且 < {PEQ_BAND_COUNT_MAX}，实际 ({start}, {end})"
            ),
        });
    }
    let apply_now = if pdu.payload.len() == GAIA_F5_SINGLE_BAND_APPLY_PAYLOAD_LEN {
        let flag = pdu.payload[GAIA_F5_SINGLE_BAND_PAYLOAD_LEN];
        if flag > 1 {
            return Err(ProtocolError::InvalidEnumValue {
                kind: "ApplyNow",
                value: flag,
            });
        }
        flag == 1
    } else {
        false
    };
    let pregain_60th = i16::from_be_bytes([pdu.payload[2], pdu.payload[3]]);
    if pregain_60th > 0 {
        return Err(ProtocolError::PositivePreGainForbidden {
            db: sixtieth_db_to_db(pregain_60th),
        });
    }
    let band = decode_internal_peq_band_7b(
        start,
        &pdu.payload[GAIA_PDU_HEADER_LEN..GAIA_F5_SINGLE_BAND_PAYLOAD_LEN],
    )?;
    validate_peq_band(&band)?;
    Ok((sixtieth_db_to_db(pregain_60th), band, apply_now))
}

/// 解码单段 `BLE GAIA F5` `0x0A06` 请求帧，返回 `(pre_gain_db, PeqBand)`（支持 `0..=17`）。
pub fn decode_f5_peq_band_request(bytes: &[u8]) -> Result<(f32, PeqBand), ProtocolError> {
    let (pre_gain_db, band, _) = decode_f5_peq_band_request_ext(bytes)?;
    Ok((pre_gain_db, band))
}

/// 解码固件内部 7 B 大端 PEQ 结构：
/// `[freq_be16(+0..1), q_q12_be16(+2..3), type_internal(+4), gain_60th_be16(+5..6)]`。
pub(crate) fn decode_internal_peq_band_7b(
    index: u8,
    slice: &[u8],
) -> Result<PeqBand, ProtocolError> {
    if slice.len() != GAIA_F5_INTERNAL_BAND_LEN {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "内部 PEQ 频段长度错误：期望 {GAIA_F5_INTERNAL_BAND_LEN}，实际 {}",
                slice.len()
            ),
        });
    }
    let freq_hz = u16::from_be_bytes([slice[0], slice[1]]);
    let q_q12 = u16::from_be_bytes([slice[2], slice[3]]);
    let filter_type = FilterType::from_internal_byte(slice[4])?;
    let gain_60th = i16::from_be_bytes([slice[5], slice[6]]);
    Ok(PeqBand {
        index,
        freq_hz,
        q: f32::from(q_q12) / Q12_SCALE_F32,
        gain_db: sixtieth_db_to_db(gain_60th),
        filter_type,
    })
}

/// 解码硬件回读的 7 B 大端 PEQ 结构（用于 `F5 0x0A05 page=0/1` 响应）：
/// 对 `Off`（`0xFF`）及空白零初始化槽位（`freq_hz == 0 && q_q12 == 0`）执行容错归一化，
/// 避免空白扩展段或零频/零 Q 占位导致整页回读失败。
fn decode_internal_peq_band_7b_readback(index: u8, slice: &[u8]) -> Result<PeqBand, ProtocolError> {
    if slice.len() != GAIA_F5_INTERNAL_BAND_LEN {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "内部 PEQ 频段长度错误：期望 {GAIA_F5_INTERNAL_BAND_LEN}，实际 {}",
                slice.len()
            ),
        });
    }
    let freq_hz = u16::from_be_bytes([slice[0], slice[1]]);
    let q_q12 = u16::from_be_bytes([slice[2], slice[3]]);
    let raw_type = slice[4];
    let gain_60th = i16::from_be_bytes([slice[5], slice[6]]);
    if freq_hz == 0 && q_q12 == 0 && (raw_type == 0xFF || gain_60th == 0) {
        return Ok(PeqBand::off(index));
    }
    let filter_type = FilterType::from_internal_byte(raw_type)?;
    let q = f32::from(q_q12) / Q12_SCALE_F32;
    let gain_db = sixtieth_db_to_db(gain_60th);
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
    let band = PeqBand {
        index,
        freq_hz,
        q,
        gain_db,
        filter_type,
    };
    validate_peq_band(&band)?;
    Ok(band)
}

/// 解码 `BLE GAIA F5` `0x0A05` 第 0 页 PEQ 响应（64 字节：`4 B` 头 + `60 B` `RAM 0x24FF0` 载荷，段 `0..=7`）。
pub fn decode_f5_peq_all_response(
    bytes: &[u8],
) -> Result<(f32, [PeqBand; PEQ_BAND_COUNT]), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::Eq.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "非预期的 F5 0x0A05 全量 PEQ 响应（feature=0x{:02X}）",
                pdu.feature_byte
            ),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::Eq)?;
    if pdu.op != gaia_ops::F5_GET_PEQ_ALL || pdu.payload.len() != GAIA_F5_ALL_BANDS_PAYLOAD_LEN {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "非预期的 F5 0x0A05 全量 PEQ 响应（feature=0x{:02X}, op=0x{:02X}, len={}）",
                pdu.feature_byte,
                pdu.op,
                pdu.payload.len()
            ),
        });
    }
    if pdu.payload[0] != 0x00 || pdu.payload[1] != PEQ_BAND_MAX_INDEX {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "F5 0x0A05 page=0 频段范围非 0..={PEQ_BAND_MAX_INDEX}：({}, {})",
                pdu.payload[0], pdu.payload[1]
            ),
        });
    }
    let pregain_60th = i16::from_be_bytes([pdu.payload[2], pdu.payload[3]]);
    if pregain_60th > 0 {
        return Err(ProtocolError::PositivePreGainForbidden {
            db: sixtieth_db_to_db(pregain_60th),
        });
    }
    let mut bands = [PeqBand::flat(0, 100); PEQ_BAND_COUNT];
    for (i, slot) in bands.iter_mut().enumerate() {
        let base = GAIA_PDU_HEADER_LEN + i * GAIA_F5_INTERNAL_BAND_LEN;
        #[allow(clippy::cast_possible_truncation)]
        {
            *slot = decode_internal_peq_band_7b_readback(
                i as u8,
                &pdu.payload[base..base + GAIA_F5_INTERNAL_BAND_LEN],
            )?;
        }
    }
    Ok((sixtieth_db_to_db(pregain_60th), bands))
}

/// 解码 `BLE GAIA F5` `0x0A05` 第 1 页扩展 PEQ 响应（78 字节：`4 B` 头 + `74 B` 载荷，段 `8..=17`）。
pub fn decode_f5_peq_ext_response(
    bytes: &[u8],
) -> Result<(f32, [PeqBand; PEQ_BAND_EXT_COUNT]), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::Eq.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "非预期的 F5 0x0A05 page=1 扩展 PEQ 响应（feature=0x{:02X}）",
                pdu.feature_byte
            ),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::Eq)?;
    if pdu.op != gaia_ops::F5_GET_PEQ_ALL || pdu.payload.len() != GAIA_F5_EXT_BANDS_PAYLOAD_LEN {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "非预期的 F5 0x0A05 page=1 扩展 PEQ 响应（feature=0x{:02X}, op=0x{:02X}, len={}）",
                pdu.feature_byte,
                pdu.op,
                pdu.payload.len()
            ),
        });
    }
    #[allow(clippy::cast_possible_truncation)]
    let expected_start = PEQ_BAND_COUNT as u8;
    if pdu.payload[0] != expected_start || pdu.payload[1] != PEQ_BAND_MAX_INDEX_EXT {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "F5 0x0A05 page=1 频段范围非 {expected_start}..={PEQ_BAND_MAX_INDEX_EXT}：({}, {})",
                pdu.payload[0], pdu.payload[1]
            ),
        });
    }
    let pregain_60th = i16::from_be_bytes([pdu.payload[2], pdu.payload[3]]);
    if pregain_60th > 0 {
        return Err(ProtocolError::PositivePreGainForbidden {
            db: sixtieth_db_to_db(pregain_60th),
        });
    }
    let mut bands = [PeqBand::flat(expected_start, 100); PEQ_BAND_EXT_COUNT];
    for (i, slot) in bands.iter_mut().enumerate() {
        let base = GAIA_PDU_HEADER_LEN + i * GAIA_F5_INTERNAL_BAND_LEN;
        #[allow(clippy::cast_possible_truncation)]
        {
            *slot = decode_internal_peq_band_7b_readback(
                (PEQ_BAND_COUNT + i) as u8,
                &pdu.payload[base..base + GAIA_F5_INTERNAL_BAND_LEN],
            )?;
        }
    }
    Ok((sixtieth_db_to_db(pregain_60th), bands))
}

pub fn decode_f5_eq_preset_response(bytes: &[u8]) -> Result<EqPreset, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::Eq.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F5 GET EQ 预设响应".to_owned(),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::Eq)?;
    if pdu.op != gaia_ops::F5_GET_EQ_PRESET || pdu.payload.is_empty() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F5 GET EQ 预设响应".to_owned(),
        });
    }
    EqPreset::try_from(pdu.payload[0])
}

/// 校验 `BLE GAIA F5` `0x0A03` 切换 EQ 预设写响应（识别 `op & 0x80` 设备错误位，绝不静默吞错）。
pub fn decode_f5_set_eq_preset_ack_response(bytes: &[u8]) -> Result<(), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::Eq.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "非预期的 F5 SET EQ 预设响应功能字节 0x{:02X}",
                pdu.feature_byte
            ),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::Eq)?;
    if pdu.op != gaia_ops::F5_SET_EQ_PRESET {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!("非预期的 F5 SET EQ 预设响应操作码 0x{:02X}", pdu.op),
        });
    }
    Ok(())
}

pub fn f14_get_prompt_tone() -> Vec<u8> {
    fixed_request(GaiaFeature::PromptTone, gaia_ops::F14_GET_PROMPT_TONE)
}

/// 编码持久化 `BLE GAIA F14` 提示音配置（`enabled=false, volume=0, conf=0` 表示永久静音，写入 NVRAM）。
pub fn f14_set_prompt_tone(enabled: bool, volume: u8, conf: u8) -> Result<Vec<u8>, ProtocolError> {
    if volume > PROMPT_TONE_VOLUME_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "volume",
            reason: format!("期望范围 0..={PROMPT_TONE_VOLUME_MAX}，实际为 {volume}"),
        });
    }
    GaiaPdu::request(
        GaiaFeature::PromptTone,
        gaia_ops::F14_SET_PROMPT_TONE,
        [u8::from(enabled), volume, conf],
    )
    .encode_ble()
}

pub fn decode_f14_prompt_tone_response(bytes: &[u8]) -> Result<(bool, u8, u8), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(&pdu, GaiaFeature::PromptTone, "非预期的 F14 提示音响应")?;
    if (pdu.op != gaia_ops::F14_GET_PROMPT_TONE && pdu.op != gaia_ops::F14_SET_PROMPT_TONE)
        || pdu.payload.len() < F14_PROMPT_TONE_RSP_MIN_LEN
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F14 提示音响应".to_owned(),
        });
    }
    Ok((pdu.payload[0] != 0, pdu.payload[1], pdu.payload[2]))
}

pub fn f16_get_ldac() -> Vec<u8> {
    fixed_request(GaiaFeature::Ldac, gaia_ops::F16_GET_LDAC)
}

pub fn f16_set_ldac(enabled: bool) -> Vec<u8> {
    fixed_request_1(GaiaFeature::Ldac, gaia_ops::F16_SET_LDAC, u8::from(enabled))
}

pub fn decode_f16_ldac_response(bytes: &[u8]) -> Result<bool, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(&pdu, GaiaFeature::Ldac, "非预期的 F16 LDAC 响应")?;
    if pdu.op != gaia_ops::F16_GET_LDAC || pdu.payload.is_empty() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F16 LDAC 响应".to_owned(),
        });
    }
    Ok(pdu.payload[0] != 0)
}

pub fn f23_get_input_source() -> Vec<u8> {
    fixed_request(GaiaFeature::AudioResource, gaia_ops::F23_GET_INPUT_SOURCE)
}

pub fn f23_set_input_source(source: InputSource) -> Vec<u8> {
    fixed_request_1(
        GaiaFeature::AudioResource,
        gaia_ops::F23_SET_INPUT_SOURCE,
        source.as_u8(),
    )
}

/// 编码 `BLE/SPP GAIA F23 op 0x03`（`GET_BUILD_INFO`，`00 1D 2E 03`，4 B）只读固件构建信息查询请求。
pub fn f23_get_build_info() -> Vec<u8> {
    fixed_request(GaiaFeature::AudioResource, gaia_ops::F23_GET_BUILD_INFO)
}

fn check_f23_error_and_header(pdu: &GaiaPdu) -> Result<(), ProtocolError> {
    if pdu.feature_byte != GaiaFeature::AudioResource.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F23 输入源响应".to_owned(),
        });
    }
    if (pdu.op & GAIA_OP_ERROR_BIT) != 0 {
        let Some(&code) = pdu.payload.first() else {
            return Err(ProtocolError::InvalidGaiaPdu {
                reason: "F23 错误响应缺少错误码载荷".to_owned(),
            });
        };
        let base_op = pdu.op & GAIA_OP_CODE_MASK;
        if code == GAIA_ERR_IN_PROGRESS {
            return Err(ProtocolError::GaiaOperationInProgress {
                feature: GaiaFeature::AudioResource.request_byte(),
                op: base_op,
            });
        }
        return Err(ProtocolError::GaiaDeviceError {
            feature: GaiaFeature::AudioResource.request_byte(),
            op: base_op,
            code,
        });
    }
    Ok(())
}

/// 解码 `F23 GET` 输入源响应（必须携带 1 字节合法输入源载荷），支持识别 `0x07 IN_PROGRESS` 与其他错误码。
pub fn decode_f23_input_source_response(bytes: &[u8]) -> Result<InputSource, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_f23_error_and_header(&pdu)?;
    if pdu.op != gaia_ops::F23_GET_INPUT_SOURCE {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!("非预期的 F23 GET 操作码 0x{:02X}", pdu.op),
        });
    }
    if pdu.payload.len() != 1 {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "F23 GET 响应载荷长度非法（期望 1 字节，实际 {} 字节）",
                pdu.payload.len()
            ),
        });
    }
    InputSource::try_from(pdu.payload[0])
}

/// 解码 `F23 SET` 输入源响应：
/// 实机固件（`mm3a_switch_gaia.S` `.Lf23_set`）返回 4 字节空载荷 ACK（`00 1D 2F 02`），
/// 同时兼容可选 1 字节回显源载荷并严格拒绝非法源枚举值与多字节畸形包。
pub fn decode_f23_set_input_source_response(
    bytes: &[u8],
) -> Result<Option<InputSource>, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_f23_error_and_header(&pdu)?;
    if pdu.op != gaia_ops::F23_SET_INPUT_SOURCE {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!("非预期的 F23 SET 操作码 0x{:02X}", pdu.op),
        });
    }
    match pdu.payload.as_slice() {
        [] => Ok(None),
        [src] => Ok(Some(InputSource::try_from(*src)?)),
        _ => Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "F23 SET 响应载荷长度非法（期望 0 或 1 字节，实际 {} 字节）",
                pdu.payload.len()
            ),
        }),
    }
}

/// 解码 `BLE/SPP GAIA F23 op 0x03`（`GET_BUILD_INFO`）4 字节响应：
/// `[profile_id(1=lite,2=full,3=debug), build_rev_lo, build_rev_hi, compat_flags]`。
pub fn decode_f23_build_info_response(bytes: &[u8]) -> Result<FirmwareBuildInfo, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_f23_error_and_header(&pdu)?;
    if pdu.op != gaia_ops::F23_GET_BUILD_INFO {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!("非预期的 F23 GET_BUILD_INFO 操作码 0x{:02X}", pdu.op),
        });
    }
    if pdu.payload.len() != GAIA_F23_BUILD_INFO_RSP_LEN {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "F23 GET_BUILD_INFO 响应载荷长度非法（期望 {GAIA_F23_BUILD_INFO_RSP_LEN} 字节，实际 {} 字节）",
                pdu.payload.len()
            ),
        });
    }
    let track = match pdu.payload[0] {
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
    let build_revision = u16::from_le_bytes([pdu.payload[1], pdu.payload[2]]);
    if build_revision == 0 {
        return Err(ProtocolError::InvalidParameter {
            field: "build_revision",
            reason: "F23 GET_BUILD_INFO 返回了非法的 build_revision=0".to_owned(),
        });
    }
    Ok(FirmwareBuildInfo {
        track,
        build_revision,
        compat_flags: pdu.payload[3],
    })
}

pub fn f24_power_off() -> Vec<u8> {
    fixed_request_1(
        GaiaFeature::PowerOff,
        gaia_ops::F24_POWER_OFF,
        gaia_ops::F24_POWER_OFF_CONFIRM_ARG,
    )
}

pub fn f30_get_lr_reverse() -> Vec<u8> {
    fixed_request(GaiaFeature::LrReverse, gaia_ops::F30_GET_LR_REVERSE)
}

pub fn f30_set_lr_reverse(reversed: bool) -> Vec<u8> {
    fixed_request_1(
        GaiaFeature::LrReverse,
        gaia_ops::F30_SET_LR_REVERSE,
        u8::from(reversed),
    )
}

/// 解码 F30 GET/SET 响应（`00 1D 3D <01|02> FF <0|1>`，已通过 Unicorn Check 4 验证）。
pub fn decode_f30_lr_reverse_response(bytes: &[u8]) -> Result<bool, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(
        &pdu,
        GaiaFeature::LrReverse,
        "非预期的 F30 左右声道反转响应",
    )?;
    if (pdu.op != gaia_ops::F30_GET_LR_REVERSE && pdu.op != gaia_ops::F30_SET_LR_REVERSE)
        || pdu.payload.len() < F30_LR_REVERSE_RSP_MIN_LEN
        || pdu.payload[0] != GAIA_F30_STATUS_TAG
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F30 左右声道反转响应".to_owned(),
        });
    }
    match pdu.payload[1] {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(ProtocolError::InvalidEnumValue {
            kind: "LrReverse",
            value: other,
        }),
    }
}

pub fn f31_get_auto_sleep() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_GET_AUTO_SLEEP)
}

pub fn f31_set_auto_sleep(
    enabled: bool,
    timeout_sec: Option<u16>,
) -> Result<Vec<u8>, ProtocolError> {
    let mut payload = vec![u8::from(enabled)];
    if let Some(tmo) = timeout_sec {
        if tmo != 0 && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&tmo) {
            return Err(ProtocolError::InvalidParameter {
                field: "timeout_sec",
                reason: format!(
                    "期望 0 或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {tmo}"
                ),
            });
        }
        payload.extend_from_slice(&tmo.to_le_bytes());
    }
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_SET_AUTO_SLEEP,
        payload,
    )
    .encode_ble()
}

/// 编码 `GAIA F31 op 0x02` 自动休眠写入帧并显式指定持久性（`[en, tmo_lo, tmo_hi, persist]`）。
pub fn f31_set_auto_sleep_with_persistence(
    enabled: bool,
    timeout_sec: u16,
    persistence: PersistenceMode,
) -> Result<Vec<u8>, ProtocolError> {
    if timeout_sec != 0 && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&timeout_sec) {
        return Err(ProtocolError::InvalidParameter {
            field: "timeout_sec",
            reason: format!(
                "期望 0 或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {timeout_sec}"
            ),
        });
    }
    let tmo = timeout_sec.to_le_bytes();
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_SET_AUTO_SLEEP,
        [u8::from(enabled), tmo[0], tmo[1], persistence.as_u8()],
    )
    .encode_ble()
}

/// 校验 `GAIA F31` 触发型命令（如 `op 0x0C` 进入配对、`op 0x0D` 清 PDL）的 5 字节 ACK 响应。
///
/// 严格校验 `00 1D 3F <expected_op> 01`；若设备置位 `op & 0x80` 返回错误（如 `00 1D 3F 8C 05`），
/// 立即映射为强类型 [`ProtocolError::GaiaDeviceError`]。
pub fn decode_f31_ack_response(bytes: &[u8], expected_op: u8) -> Result<(), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::UnifiedV2.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "非预期的 F31 ACK 响应功能字节 0x{:02X}（期望 0x{:02X}）",
                pdu.feature_byte,
                GaiaFeature::UnifiedV2.response_byte()
            ),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::UnifiedV2)?;
    if pdu.op != expected_op || pdu.payload.as_slice() != [HID_BT_CTRL_ACTION_CONFIRM] {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "非预期的 F31 op 0x{expected_op:02X} ACK 响应（实际 op=0x{:02X}, payload={:?}）",
                pdu.op, pdu.payload
            ),
        });
    }
    Ok(())
}

/// 解码 F31 `op 0x01/0x02` 自动休眠响应（`00 1D 3F <01|02> <en> <tmo_lo> <tmo_hi>`）。
pub fn decode_f31_auto_sleep_response(bytes: &[u8]) -> Result<(bool, u16), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(&pdu, GaiaFeature::UnifiedV2, "非预期的 F31 自动休眠响应")?;
    if (pdu.op != gaia_ops::F31_GET_AUTO_SLEEP && pdu.op != gaia_ops::F31_SET_AUTO_SLEEP)
        || pdu.payload.len() != usize::from(HID_SLEEP_TIMEOUT_RSP_LEN)
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 自动休眠响应".to_owned(),
        });
    }
    Ok((
        pdu.payload[0] != 0,
        u16::from_le_bytes([pdu.payload[1], pdu.payload[2]]),
    ))
}

pub fn f31_get_master_vol() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_GET_MASTER_VOL)
}

pub fn f31_set_master_vol(volume: u8, mute: Option<bool>) -> Result<Vec<u8>, ProtocolError> {
    if volume > MASTER_VOL_MAX_FINE {
        return Err(ProtocolError::InvalidParameter {
            field: "volume",
            reason: format!("期望范围 0..={MASTER_VOL_MAX_FINE}，实际为 {volume}"),
        });
    }
    let mut payload = vec![volume];
    if let Some(m) = mute {
        payload.push(u8::from(m));
    }
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_SET_MASTER_VOL,
        payload,
    )
    .encode_ble()
}

/// 使用强类型 [`VolumeCommand`] 编码 `GAIA F31 op 0x04` 写入帧（支持绝对/相对/仅静音翻转与持久性）。
pub fn f31_set_master_vol_command(cmd: VolumeCommand) -> Result<Vec<u8>, ProtocolError> {
    let payload = encode_volume_command_payload(cmd)?;
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_SET_MASTER_VOL,
        payload,
    )
    .encode_ble()
}

/// 解码 F31 `op 0x03/0x04` 主音量响应（`op 0x03` 返回 `[vol, mute, max]`，`op 0x04` 返回 `[vol, mute]`）。
pub fn decode_f31_master_vol_response(bytes: &[u8]) -> Result<(u8, bool, u8), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(&pdu, GaiaFeature::UnifiedV2, "非预期的 F31 主音量响应")?;
    match (pdu.op, pdu.payload.as_slice()) {
        (gaia_ops::F31_GET_MASTER_VOL, [v, m, max]) => {
            validate_master_vol_get_triplet(*v, *m, *max)
        }
        (gaia_ops::F31_SET_MASTER_VOL, [v, m]) => validate_master_vol_set_pair(*v, *m),
        _ => Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 主音量响应长度或操作码".to_owned(),
        }),
    }
}

pub fn f31_get_led_ctrl() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_GET_LED_CTRL)
}

pub fn f31_set_led_ctrl(cfg: &LedConfig) -> Result<Vec<u8>, ProtocolError> {
    let mode = cfg.effective_mode();
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_SET_LED_CTRL,
        [
            mode.as_u8(),
            cfg.brightness,
            cfg.r,
            cfg.g,
            cfg.b,
            u8::from(cfg.persist),
        ],
    )
    .encode_ble()
}

/// 解码 F31 `op 0x05/0x06` LED 控制响应（`00 1D 3F <05|06> <mode> <bri> <R> <G> <B>`）。
pub fn decode_f31_led_ctrl_response(bytes: &[u8]) -> Result<LedConfig, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(&pdu, GaiaFeature::UnifiedV2, "非预期的 F31 LED 控制响应")?;
    if (pdu.op != gaia_ops::F31_GET_LED_CTRL && pdu.op != gaia_ops::F31_SET_LED_CTRL)
        || pdu.payload.len() != usize::from(HID_LED_CTRL_RSP_LEN)
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 LED 控制响应".to_owned(),
        });
    }
    let mode = LedMode::try_from(pdu.payload[0])?;
    Ok(LedConfig::from_mode(
        mode,
        pdu.payload[1],
        [pdu.payload[2], pdu.payload[3], pdu.payload[4]],
        true,
    ))
}

pub fn f31_get_compact_snapshot() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_GET_COMPACT_SNAPSHOT)
}

/// 解码 F31 `op 0x07` 20 字节紧凑原子快照（`00 1D 3F 07` + 16 B 载荷）。
///
/// 载荷布局：`[ver(0x20), prof(1|2|3), src, mode, vol, mute, eq, pg_hi, pg_lo, lr, flags, bri, R, G, B, sr_ldac]`，
/// 其中 `sr_ldac` 低 4 位为 `SYS+0x52` 采样率码，高位 `0x80` 表示 LDAC 高解析使能。
pub fn decode_f31_compact_snapshot_response(
    bytes: &[u8],
    firmware_version: impl Into<String>,
) -> Result<DeviceSnapshot, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(
        &pdu,
        GaiaFeature::UnifiedV2,
        "非预期的 F31 op 0x07 紧凑快照响应",
    )?;
    if pdu.op != gaia_ops::F31_GET_COMPACT_SNAPSHOT
        || pdu.payload.len() != GAIA_F31_COMPACT_SNAPSHOT_PAYLOAD_LEN
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: format!(
                "非预期的 F31 op 0x07 紧凑快照响应（期望 {GAIA_F31_COMPACT_SNAPSHOT_PAYLOAD_LEN} B 载荷，实际 {} B）",
                pdu.payload.len()
            ),
        });
    }
    let p = &pdu.payload;
    if p[0] != V2_SNAPSHOT_PAGE0_MAGIC {
        return Err(ProtocolError::InvalidParameter {
            field: "v2_magic_ver",
            reason: format!(
                "期望 0x{V2_SNAPSHOT_PAGE0_MAGIC:02X}，实际为 0x{:02X}",
                p[0]
            ),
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
    let muted = p[5] != 0;
    let eq_preset = EqPreset::try_from(p[6])?;
    let pre_gain_60th = i16::from_be_bytes([p[7], p[8]]);
    if pre_gain_60th > 0 {
        return Err(ProtocolError::PositivePreGainForbidden {
            db: sixtieth_db_to_db(pre_gain_60th),
        });
    }
    let lr_reverse = p[9] != 0;
    let v2_flags = p[10];
    validate_v2_flags(v2_flags)?;
    let led_mode = LedMode::from_v2_flags(v2_flags)?;
    let sr_ldac = p[15];
    let master_volume_max = validate_compact_snapshot_vol(master_volume, sr_ldac)?;
    let sample_rate_hz = sample_rate_from_sys52(sr_ldac & COMPACT_SR_CODE_MASK);
    let ldac_hires = (sr_ldac & COMPACT_LDAC_HIRES_BIT) != 0;
    #[allow(clippy::cast_possible_truncation)]
    let max_peq_bands = Some(if (sr_ldac & COMPACT_CAP_PEQ_18BAND) != 0 {
        PEQ_BAND_COUNT_MAX as u8
    } else {
        PEQ_BAND_COUNT as u8
    });

    Ok(DeviceSnapshot {
        track,
        firmware_version: firmware_version.into(),
        source,
        internal_mode,
        master_volume,
        master_volume_max,
        muted,
        eq_preset,
        pre_gain_db: sixtieth_db_to_db(pre_gain_60th),
        lr_reverse,
        led: LedConfig::from_mode(led_mode, p[11], [p[12], p[13], p[14]], true),
        led_state: None,
        sleep: SleepConfig {
            auto_sleep_enabled: (v2_flags & V2_FLAG_AUTO_SLEEP) != 0,
            timeout_sec: 0,
            off_timer_enabled: false,
            off_timer_minutes: 0,
        },
        sample_rate_hz,
        ldac_hires,
        prompt_tone_muted: (v2_flags & V2_FLAG_PROMPT_TONE_MUTED) != 0,
        boot_default_source: None,
        usb_keepalive_enabled: (v2_flags & V2_FLAG_USB_KEEPALIVE) != 0,
        awake: true,
        active_boot_slot: None,
        max_peq_bands,
        vu: None,
    })
}

pub fn f31_get_boot_config() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_GET_BOOT_CONFIG)
}

fn validate_f31_boot_flags(mask: u8, val: u8) -> Result<(), ProtocolError> {
    if ((mask | val) & !V2_FLAG_VALID_MASK) != 0 {
        return Err(ProtocolError::InvalidParameter {
            field: "boot_config.flags",
            reason: "boot_config 禁止设置保留标志位 bit7 (0x80)".to_owned(),
        });
    }
    if (mask & val & V2_FLAG_LED_MODE_MASK) == V2_FLAG_LED_MODE_MASK {
        return Err(ProtocolError::InvalidParameter {
            field: "boot_config.flags",
            reason: "禁止同时置位 V2_FLAG_LED_CUSTOM_RGB (0x04) 与 V2_FLAG_LED_VU_RHYTHM (0x40)"
                .to_owned(),
        });
    }
    Ok(())
}

pub fn f31_set_boot_config(
    boot_default_source: Option<InputSource>,
    flags_mask: Option<u8>,
    flags_val: Option<u8>,
) -> Result<Vec<u8>, ProtocolError> {
    let src = boot_default_source.map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8);
    let payload = match (flags_mask, flags_val) {
        (None, None) => vec![src],
        (Some(mask), Some(val)) => {
            validate_f31_boot_flags(mask, val)?;
            vec![src, mask, val]
        }
        _ => {
            return Err(ProtocolError::InvalidParameter {
                field: "boot_config.flags",
                reason: "flags_mask 与 flags_val 必须同时提供或同时省略".to_owned(),
            });
        }
    };
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_SET_BOOT_CONFIG,
        payload,
    )
    .encode_ble()
}

/// 编码 `GAIA F31 op 0x09` 启动配置写入帧并显式指定持久性（`[src, flags_mask, flags_val, persist]`）。
pub fn f31_set_boot_config_with_persistence(
    boot_default_source: Option<InputSource>,
    flags_mask: u8,
    flags_val: u8,
    persistence: PersistenceMode,
) -> Result<Vec<u8>, ProtocolError> {
    validate_f31_boot_flags(flags_mask, flags_val)?;
    let src = boot_default_source.map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8);
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_SET_BOOT_CONFIG,
        [src, flags_mask, flags_val, persistence.as_u8()],
    )
    .encode_ble()
}

/// 解码 F31 `op 0x08/0x09` 启动配置响应（`00 1D 3F <08|09> <boot_src> <v2_flags> <prompt_mute>`）。
pub fn decode_f31_boot_config_response(bytes: &[u8]) -> Result<BootConfig, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    check_gaia_response_feature(&pdu, GaiaFeature::UnifiedV2, "非预期的 F31 启动配置响应")?;
    if (pdu.op != gaia_ops::F31_GET_BOOT_CONFIG && pdu.op != gaia_ops::F31_SET_BOOT_CONFIG)
        || pdu.payload.len() != usize::from(HID_BOOT_CONFIG_RSP_LEN)
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 启动配置响应".to_owned(),
        });
    }
    validate_v2_flags(pdu.payload[1])?;
    let boot_default_source = if pdu.payload[0] == BOOT_SOURCE_FOLLOW_LAST {
        None
    } else {
        Some(InputSource::try_from(pdu.payload[0])?)
    };
    Ok(BootConfig {
        boot_default_source,
        v2_flags: pdu.payload[1],
        prompt_tone_muted: pdu.payload[2] != 0,
    })
}

/// 编码 `v2.1` `GAIA F31 op 0x0A` 实时立体声 VU 与蓝牙遥测读取请求（`4 B <= 20 B`）。
pub fn f31_get_vu_telemetry() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_GET_VU_TELEMETRY)
}

/// 解码 `v2.1` `GAIA F31 op 0x0A` 遥测响应（`4 B` 头 + `14 B` 载荷 = `18 B <= 20 B`）。
pub fn decode_f31_vu_telemetry_response(bytes: &[u8]) -> Result<StereoVuTelemetry, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::UnifiedV2.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0A VU 遥测响应".to_owned(),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::UnifiedV2)?;
    if pdu.op != gaia_ops::F31_GET_VU_TELEMETRY
        || pdu.payload.len() != usize::from(HID_VU_TELEMETRY_V21_RSP_LEN)
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0A VU 遥测响应".to_owned(),
        });
    }
    decode_vu_telemetry_v21_payload(&pdu.payload)
}

/// 编码 `v2.1` `GAIA F31 op 0x0B` 蓝牙游戏低延迟模式读取请求。
pub fn f31_get_bt_game_mode() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_BT_GAME_MODE)
}

/// 编码 `v2.1` `GAIA F31 op 0x0B` 蓝牙游戏低延迟模式写入请求。
pub fn f31_set_bt_game_mode(enabled: bool) -> Result<Vec<u8>, ProtocolError> {
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_BT_GAME_MODE,
        [u8::from(enabled)],
    )
    .encode_ble()
}

/// 编码 `v2.1` `GAIA F31 op 0x0B` 蓝牙游戏低延迟模式写入请求并显式指定持久性（`[en, persist]`）。
pub fn f31_set_bt_game_mode_with_persistence(
    enabled: bool,
    persistence: PersistenceMode,
) -> Result<Vec<u8>, ProtocolError> {
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_BT_GAME_MODE,
        [u8::from(enabled), persistence.as_u8()],
    )
    .encode_ble()
}

/// 解码 `v2.1` `GAIA F31 op 0x0B` 蓝牙游戏低延迟模式响应（`[en, latency_ms_lo, latency_ms_hi]`）。
pub fn decode_f31_bt_game_mode_response(bytes: &[u8]) -> Result<(bool, u16), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::UnifiedV2.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0B 蓝牙游戏模式响应".to_owned(),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::UnifiedV2)?;
    if pdu.op != gaia_ops::F31_BT_GAME_MODE || pdu.payload.len() != 3 {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0B 蓝牙游戏模式响应".to_owned(),
        });
    }
    if pdu.payload[0] > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "BtGameMode",
            value: pdu.payload[0],
        });
    }
    let latency_ms = u16::from_le_bytes([pdu.payload[1], pdu.payload[2]]);
    Ok((pdu.payload[0] == 1, latency_ms))
}

/// 编码 `v2.1` `GAIA F31 op 0x0C` 远程进入蓝牙配对请求。
pub fn f31_bt_enter_pairing() -> Result<Vec<u8>, ProtocolError> {
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_BT_ENTER_PAIRING,
        [HID_BT_CTRL_ACTION_CONFIRM],
    )
    .encode_ble()
}

/// 编码 `v2.1` `GAIA F31 op 0x0D` 不关机清除蓝牙配对表 PDL 请求。
pub fn f31_bt_clear_pdl() -> Result<Vec<u8>, ProtocolError> {
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_BT_CLEAR_PDL,
        [HID_BT_CTRL_ACTION_CONFIRM],
    )
    .encode_ble()
}

/// 编码 `v2.1` `GAIA F31 op 0x0E` 蓝牙一拖二 Labs 状态读取请求。
pub fn f31_get_bt_multipoint_labs() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_BT_MULTIPOINT_LABS)
}

/// 编码 `v2.1` `GAIA F31 op 0x0E` 蓝牙一拖二 Labs 写入请求（强制 LDAC 互斥保护）。
pub fn f31_set_bt_multipoint_labs(
    enabled: bool,
    force_disable_ldac: bool,
) -> Result<Vec<u8>, ProtocolError> {
    if enabled && !force_disable_ldac {
        return Err(ProtocolError::InvalidParameter {
            field: "force_disable_ldac",
            reason: "开启蓝牙一拖二 Labs 时必须设置 force_disable_ldac=true，防止双 A2DP 与 LDAC 并发缓冲溢出"
                .to_owned(),
        });
    }
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_BT_MULTIPOINT_LABS,
        [u8::from(enabled), u8::from(force_disable_ldac)],
    )
    .encode_ble()
}

/// 编码 `v2.1` `GAIA F31 op 0x0E` 蓝牙一拖二 Labs 写入请求并显式指定持久性（`[en, force, persist]`）。
pub fn f31_set_bt_multipoint_labs_with_persistence(
    enabled: bool,
    force_disable_ldac: bool,
    persistence: PersistenceMode,
) -> Result<Vec<u8>, ProtocolError> {
    if enabled && !force_disable_ldac {
        return Err(ProtocolError::InvalidParameter {
            field: "force_disable_ldac",
            reason: "开启蓝牙一拖二 Labs 时必须设置 force_disable_ldac=true，防止双 A2DP 与 LDAC 并发缓冲溢出"
                .to_owned(),
        });
    }
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_BT_MULTIPOINT_LABS,
        [
            u8::from(enabled),
            u8::from(force_disable_ldac),
            persistence.as_u8(),
        ],
    )
    .encode_ble()
}

/// 解码 `v2.1` `GAIA F31 op 0x0E` 蓝牙一拖二 Labs 响应（`[en, ldac_forced_off]`）。
pub fn decode_f31_bt_multipoint_labs_response(bytes: &[u8]) -> Result<(bool, bool), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::UnifiedV2.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0E 蓝牙一拖二 Labs 响应".to_owned(),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::UnifiedV2)?;
    if pdu.op != gaia_ops::F31_BT_MULTIPOINT_LABS || pdu.payload.len() != 2 {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0E 蓝牙一拖二 Labs 响应".to_owned(),
        });
    }
    if pdu.payload[0] > 1 || pdu.payload[1] > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "BtMultipointLabs",
            value: if pdu.payload[0] > 1 {
                pdu.payload[0]
            } else {
                pdu.payload[1]
            },
        });
    }
    Ok((pdu.payload[0] == 1, pdu.payload[1] == 1))
}

/// 编码 `v2.1` `GAIA F31 op 0x0F`（`sub_op = 0x01`）0.05 dB L/R 平衡读取请求。
pub fn f31_get_lr_balance() -> Vec<u8> {
    fixed_request_1(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_ACOUSTIC_CAL,
        HID_ACOUSTIC_SUBOP_LR_BALANCE,
    )
}

/// 编码 `v2.1` `GAIA F31 op 0x0F`（`sub_op = 0x01`）0.05 dB L/R 平衡写入请求（`10 B <= 20 B`）。
pub fn f31_set_lr_balance(
    left_attenuation_db: f32,
    right_attenuation_db: f32,
    persist: bool,
) -> Result<Vec<u8>, ProtocolError> {
    f31_set_lr_balance_with_persistence(
        left_attenuation_db,
        right_attenuation_db,
        PersistenceMode::from_bool(persist),
    )
}

/// 使用强类型 [`PersistenceMode`] 编码 `GAIA F31 op 0x0F sub_op = 0x01` L/R 平衡写入请求。
pub fn f31_set_lr_balance_with_persistence(
    left_attenuation_db: f32,
    right_attenuation_db: f32,
    persistence: PersistenceMode,
) -> Result<Vec<u8>, ProtocolError> {
    let left_steps =
        encode_lr_balance_attenuation_steps("left_attenuation_db", left_attenuation_db)?;
    let right_steps =
        encode_lr_balance_attenuation_steps("right_attenuation_db", right_attenuation_db)?;
    let l = left_steps.to_le_bytes();
    let r = right_steps.to_le_bytes();
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_ACOUSTIC_CAL,
        [
            HID_ACOUSTIC_SUBOP_LR_BALANCE,
            l[0],
            l[1],
            r[0],
            r[1],
            persistence.as_u8(),
        ],
    )
    .encode_ble()
}

/// 解码 `v2.1` `GAIA F31 op 0x0F`（`sub_op = 0x01`）L/R 平衡响应。
pub fn decode_f31_lr_balance_response(bytes: &[u8]) -> Result<(f32, f32), ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::UnifiedV2.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0F L/R 平衡响应".to_owned(),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::UnifiedV2)?;
    if pdu.op != gaia_ops::F31_ACOUSTIC_CAL
        || pdu.payload.len() != usize::from(HID_LR_BALANCE_RSP_LEN)
        || pdu.payload[0] != HID_ACOUSTIC_SUBOP_LR_BALANCE
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0F L/R 平衡响应".to_owned(),
        });
    }
    let left_steps = u16::from_le_bytes([pdu.payload[1], pdu.payload[2]]);
    let right_steps = u16::from_le_bytes([pdu.payload[3], pdu.payload[4]]);
    let left_db = decode_lr_balance_attenuation_steps("left_attenuation_db", left_steps)?;
    let right_db = decode_lr_balance_attenuation_steps("right_attenuation_db", right_steps)?;
    Ok((left_db, right_db))
}

/// 编码 `v2.1` `GAIA F31 op 0x0F`（`sub_op = 0x02`）一键单声道 `-3 dB` 下混读取请求。
pub fn f31_get_mono_downmix() -> Vec<u8> {
    fixed_request_1(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_ACOUSTIC_CAL,
        HID_ACOUSTIC_SUBOP_MONO_DOWNMIX,
    )
}

/// 编码 `v2.1` `GAIA F31 op 0x0F`（`sub_op = 0x02`）一键单声道 `-3 dB` 下混写入请求（`6 B <= 20 B`）。
pub fn f31_set_mono_downmix(enabled: bool) -> Result<Vec<u8>, ProtocolError> {
    GaiaPdu::request(
        GaiaFeature::UnifiedV2,
        gaia_ops::F31_ACOUSTIC_CAL,
        [HID_ACOUSTIC_SUBOP_MONO_DOWNMIX, u8::from(enabled)],
    )
    .encode_ble()
}

/// 解码 `v2.1` `GAIA F31 op 0x0F`（`sub_op = 0x02`）一键单声道下混响应。
pub fn decode_f31_mono_downmix_response(bytes: &[u8]) -> Result<bool, ProtocolError> {
    let pdu = GaiaPdu::decode_ble(bytes)?;
    if pdu.feature_byte != GaiaFeature::UnifiedV2.response_byte() {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0F 一键单声道下混响应".to_owned(),
        });
    }
    check_gaia_error_bit(&pdu, GaiaFeature::UnifiedV2)?;
    if pdu.op != gaia_ops::F31_ACOUSTIC_CAL
        || pdu.payload.len() != usize::from(HID_MONO_DOWNMIX_RSP_LEN)
        || pdu.payload[0] != HID_ACOUSTIC_SUBOP_MONO_DOWNMIX
    {
        return Err(ProtocolError::InvalidGaiaPdu {
            reason: "非预期的 F31 op 0x0F 一键单声道下混响应".to_owned(),
        });
    }
    if pdu.payload[1] > 1 {
        return Err(ProtocolError::InvalidEnumValue {
            kind: "MonoDownmix",
            value: pdu.payload[1],
        });
    }
    Ok(pdu.payload[1] == 1)
}

/// 编码 `GAIA F31 op 0x10`（`EQ_SAVE_FLASH`，`00 1D 3E 10`，4 B）显式提交全部 18 段 PEQ 与 `EQ_ACTIVE` 至 NVRAM。
pub fn f31_eq_save_flash() -> Vec<u8> {
    fixed_request(GaiaFeature::UnifiedV2, gaia_ops::F31_EQ_SAVE_FLASH)
}

/// 校验 `GAIA F31 op 0x10`（`EQ_SAVE_FLASH`）刷盘确认响应（`00 1D 3F 10 01`）。
pub fn decode_f31_eq_save_flash_response(bytes: &[u8]) -> Result<(), ProtocolError> {
    decode_f31_ack_response(bytes, gaia_ops::F31_EQ_SAVE_FLASH)
}

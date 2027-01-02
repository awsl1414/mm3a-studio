//! 原子状态快照与立体声 VU / 蓝牙遥测双通道编解码器。
//!
//! 统一收口 `HID 0x26 page=0/1`、`HID 0x3B` 与 `BLE GAIA F31 op 0x07/0x0A` 线协议编解码，
//! 并通过 `gaia` / `hid` 模块原样再导出以保持既有公共 API 零破坏。

use crate::build_info::decode_v2_profile_track;
use crate::constants::{
    BOOT_SOURCE_FOLLOW_LAST, COMPACT_CAP_PEQ_18BAND, COMPACT_LDAC_HIRES_BIT, COMPACT_SR_CODE_MASK,
    GAIA_F31_COMPACT_SNAPSHOT_PAYLOAD_LEN, HID_OP_READ, HID_REPORT_LEN, HID_SNAPSHOT_PAGE_STATUS,
    HID_SNAPSHOT_PAGE_VU, HID_SNAPSHOT_PAYLOAD_LEN, HID_VU_TELEMETRY_V21_RSP_LEN,
    MASTER_VOL_MAX_FINE, MASTER_VOL_MAX_LEGACY, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX,
    V2_SNAPSHOT_PAGE0_MAGIC, V2_SNAPSHOT_PAGE1_MAGIC, VU_CLIPPING_PEAK_THRESHOLD,
};
use crate::error::ProtocolError;
use crate::gaia::{
    GaiaFeature, GaiaPdu, check_gaia_error_bit, check_gaia_response_feature, fixed_request,
    gaia_ops,
};
use crate::hid::{HidCommand, decode_hid_response_strict, encode_hid_read};
use crate::nvram::{
    V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_PROMPT_TONE_MUTED,
    V2_FLAG_USB_KEEPALIVE, validate_v2_flags,
};
use crate::pregain::sixtieth_db_to_db;
use crate::types::{
    DeviceSnapshot, EqPreset, InputSource, LedConfig, LedMode, SleepConfig, StereoVuTelemetry,
    sample_rate_from_sys52,
};
use crate::volume_wire::validate_compact_snapshot_vol;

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

fn decode_snapshot_pre_gain_db(hi: u8, lo: u8) -> Result<f32, ProtocolError> {
    let pre_gain_60th = i16::from_be_bytes([hi, lo]);
    if pre_gain_60th > 0 {
        return Err(ProtocolError::PositivePreGainForbidden {
            db: sixtieth_db_to_db(pre_gain_60th),
        });
    }
    Ok(sixtieth_db_to_db(pre_gain_60th))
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
    if p[0] != V2_SNAPSHOT_PAGE0_MAGIC {
        return Err(ProtocolError::InvalidParameter {
            field: "v2_magic_ver",
            reason: format!(
                "期望 0x{V2_SNAPSHOT_PAGE0_MAGIC:02X}，实际为 0x{:02X}",
                p[0]
            ),
        });
    }
    let track = decode_v2_profile_track(p[1])?;
    let source = InputSource::try_from(p[2])?;
    let internal_mode = p[3];
    let master_volume = p[4];
    if master_volume > MASTER_VOL_MAX_FINE {
        return Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            reason: format!("期望范围 0..={MASTER_VOL_MAX_FINE}，实际为 {master_volume}"),
        });
    }
    let master_volume_max = if master_volume > MASTER_VOL_MAX_LEGACY {
        MASTER_VOL_MAX_FINE
    } else {
        MASTER_VOL_MAX_LEGACY
    };
    let eq_preset = EqPreset::try_from(p[6])?;
    let pre_gain_db = decode_snapshot_pre_gain_db(p[7], p[8])?;
    let v2_flags = p[10];
    validate_v2_flags(v2_flags)?;
    let led_mode = LedMode::from_v2_flags(v2_flags)?;
    let boot_default_source =
        if (v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) == 0 || p[20] == BOOT_SOURCE_FOLLOW_LAST {
            None
        } else {
            Some(InputSource::try_from(p[20])?)
        };

    Ok(DeviceSnapshot {
        track,
        firmware_version: firmware_version.into(),
        source,
        internal_mode,
        master_volume,
        master_volume_max,
        muted: p[5] != 0,
        eq_preset,
        pre_gain_db,
        lr_reverse: p[9] != 0,
        led: LedConfig::from_mode(led_mode, p[13], [p[14], p[15], p[16]], true),
        led_state: Some(p[21]),
        sleep: SleepConfig {
            auto_sleep_enabled: (v2_flags & V2_FLAG_AUTO_SLEEP) != 0,
            timeout_sec: u16::from_le_bytes([p[11], p[12]]),
            off_timer_enabled: false,
            off_timer_minutes: 0,
        },
        sample_rate_hz: sample_rate_from_sys52(p[17]),
        ldac_hires: p[18] != 0,
        prompt_tone_muted: p[19] != 0,
        boot_default_source,
        usb_keepalive_enabled: (v2_flags & V2_FLAG_USB_KEEPALIVE) != 0,
        awake: p[22] != 0,
        active_boot_slot: Some(p[23]),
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
/// - `p[10]` `bt_state`（原厂 `stock_bt_conn_state 0x1005D9BE` 布尔真值：`0` = 未连接，`1` = 已连接）
/// - `p[11]` `max_peq_bands`（`18` 表示 18 段固件，`0` 表示旧版固件）
/// - `p[12]` 扩展能力位图低字节（`bit0 = HID_CAP_PEQ_18BAND`，`bit1 = HID_CAP_FINE_VOL_100`）
/// - `p[13]` 精确主音量上限（`bit1` 置位时为 `100`，旧固件为 `0`）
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
    let track = decode_v2_profile_track(p[1])?;
    let source = InputSource::try_from(p[2])?;
    let internal_mode = p[3];
    let master_volume = p[4];
    let muted = p[5] != 0;
    let eq_preset = EqPreset::try_from(p[6])?;
    let pre_gain_db = decode_snapshot_pre_gain_db(p[7], p[8])?;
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
        pre_gain_db,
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

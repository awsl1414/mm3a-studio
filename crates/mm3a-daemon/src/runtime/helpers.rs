//! 运行时公共序列化、参数解析、快照基线构造与默认值辅助函数。

use std::fmt::Write as _;

use mm3a_protocol::constants::{
    AUTOEQ_DEFAULT_MAX_BOOST_DB, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, PEQ_BAND_COUNT,
};
use mm3a_protocol::{DeviceSnapshot, EqPreset, FirmwareTrack, InputSource, LedConfig, SleepConfig};
use serde::Deserialize;
use serde_json::Value;

use crate::protocol::{EventTopic, RequestId, RpcErrorCode, RpcErrorObject, RpcResponse};

use super::errors::invalid_args_error;

pub(super) fn serialize_ok<T: serde::Serialize>(id: RequestId, rev: u64, val: T) -> RpcResponse {
    match serde_json::to_value(val) {
        Ok(v) => RpcResponse::ok(id, rev, v),
        Err(err) => RpcResponse::err(
            id,
            rev,
            RpcErrorObject {
                code: RpcErrorCode::InternalError,
                message: format!("序列化 RPC 响应失败：{err}"),
                recoverable: false,
                details: None,
            },
        ),
    }
}

pub(crate) fn parse_event_topics(params: &Value) -> Result<Vec<EventTopic>, RpcErrorObject> {
    #[derive(Deserialize, Default)]
    struct TopicParams {
        #[serde(default)]
        topics: Vec<EventTopic>,
    }
    let parsed: TopicParams = if params.is_null() {
        TopicParams::default()
    } else {
        parse_params(params)?
    };
    if parsed.topics.is_empty() {
        Ok(EventTopic::ALL.to_vec())
    } else {
        Ok(parsed.topics)
    }
}

pub(super) fn parse_params<T: serde::de::DeserializeOwned>(
    params: &Value,
) -> Result<T, RpcErrorObject> {
    serde_json::from_value(params.clone())
        .map_err(|err| invalid_args_error(format!("请求参数校验失败：{err}")))
}

pub(super) fn firmware_label(track: FirmwareTrack) -> &'static str {
    match track {
        FirmwareTrack::Stock125 => "1.2.5",
        FirmwareTrack::V2Lite => "1.2.5-v2-lite",
        FirmwareTrack::V2Full => "1.2.5-v2-full",
        FirmwareTrack::V2Debug => "1.2.5-v2-debug",
    }
}

pub(super) fn conservative_stock_snapshot(
    track: FirmwareTrack,
    fw_version: &str,
) -> DeviceSnapshot {
    let caps = mm3a_protocol::DeviceCapabilities::for_track(track);
    DeviceSnapshot {
        track,
        firmware_version: fw_version.to_owned(),
        source: InputSource::Usb,
        internal_mode: InputSource::Usb.internal_mode(),
        master_volume: 10,
        master_volume_max: caps.master_vol_max,
        muted: false,
        eq_preset: EqPreset::Monitor,
        pre_gain_db: 0.0,
        lr_reverse: false,
        led: LedConfig::default(),
        led_state: None,
        sleep: SleepConfig::default(),
        sample_rate_hz: None,
        ldac_hires: false,
        prompt_tone_muted: false,
        boot_default_source: None,
        usb_keepalive_enabled: false,
        awake: true,
        active_boot_slot: None,
        max_peq_bands: Some(caps.max_peq_bands),
        vu: None,
    }
}

pub(super) fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub(super) const fn default_true() -> bool {
    true
}

pub(super) const fn default_sample_rate_hz() -> f64 {
    AUTOEQ_DEFAULT_SAMPLE_RATE_HZ
}

pub(super) const fn default_max_boost_db() -> f32 {
    AUTOEQ_DEFAULT_MAX_BOOST_DB
}

pub(super) const fn default_band_count() -> usize {
    PEQ_BAND_COUNT
}

pub(super) const fn default_prompt_volume() -> u8 {
    50
}

pub(super) const fn default_bt_source() -> InputSource {
    InputSource::Bluetooth
}

//! 面向水月雨 MOONDROP MM3A（`MD-SP-007`）的零 I/O 纯协议单一真相源。
//!
//! 可在 macOS、Windows、Linux、Android 与 iOS 上直接编译，不依赖任何操作系统 I/O。

pub mod apo;
pub mod autoeq;
pub mod build_info;
pub mod capabilities;
pub mod constants;
pub mod dsp;
pub mod error;
pub mod gaia;
pub mod hid;
pub mod nvram;
pub mod policy;
pub mod pregain;
pub mod snapshot;
pub mod telemetry_wire;
pub mod types;
pub mod volume_wire;

pub use apo::{
    ApoPeqDocument, export_apo_peq, format_apo_text, parse_apo_peq_all_enabled,
    parse_apo_peq_with_limit, parse_apo_text,
};
pub use autoeq::{
    AutoEqOptions, AutoEqSolution, FrPoint, TargetCurveProfile, solve_autoeq,
    solve_autoeq_with_target_points,
};
pub use capabilities::{DeviceCapabilities, FirmwareBuildInfo, FirmwareTrack};
pub use constants::{ProtocolInfo, master_volume_range_db, master_volume_step_to_db};
pub use dsp::{BiquadCoeffs, cascade_magnitude_db, recommended_pre_gain_db};
pub use error::ProtocolError;
pub use gaia::{GaiaFeature, GaiaPdu, gaia_ops};
pub use hid::{HidCommand, HidResponse};
pub use nvram::{
    STOCK_PEQ_EXT_DEFAULT_FREQS_HZ, V2_EXT_FLAG_BT_GAME_MODE, V2_EXT_FLAG_MULTIPOINT_LABS,
    V2_EXT_FLAG_VALID_MASK, V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE,
    V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LED_MODE_MASK, V2_FLAG_LED_VU_RHYTHM, V2_FLAG_LR_REVERSE,
    V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, V2_FLAG_VALID_MASK, V2_NVRAM_CRC_OFFSET,
    V2_NVRAM_EXT_CRC_OFFSET, V2_NVRAM_PEQ_EXT_CRC_OFFSET, V2NvramConfig, V2NvramExtConfig,
    V2PeqExtNvram, crc8_smbus, validate_v2_flags,
};
pub use policy::{
    PersistenceMode, SwitchFeature, SwitchPersistencePolicy, switch_persistence_policy,
    switch_persistence_policy_for_track,
};
pub use pregain::{
    canonical_pre_gain_readback_q88, clamp_pre_gain_db, encode_pre_gain_q88_clamped,
    encode_pre_gain_q88_strict, encode_pre_gain_sixtieth_strict, pre_gain_readback_matches,
    q88_to_db, q88_to_sixtieth_db, sixtieth_db_to_db, sixtieth_db_to_q88, validate_pre_gain_q88,
};
pub use snapshot::{
    BootConfig, DeviceSnapshot, LedConfig, LedMode, SleepConfig, StereoVuTelemetry,
    sample_rate_from_sys52,
};
pub use types::{
    DangerousActionConfirm, DebugAgentStatus, DebugCommand, DebugRingEvent, DebugRingLog, EqPreset,
    FILTER_TYPE_TO_INTERNAL_LUT, FilterType, InputSource, MuteAction, PeqBand, VolumeCommand,
};

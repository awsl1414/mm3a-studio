//! 设备控制命令实现：含原厂 Flash 磨损防护、写后读回对账、PEQ 防爆音自动恢复与纯 BLE 路由。

mod bluetooth;
mod debug;
mod peq;
mod snapshot;
mod switch;
mod system;
mod volume;

use mm3a_protocol::{DeviceCapabilities, FirmwareTrack};
use mm3a_transport::{HidTransport, TransportError};

use crate::error::CoreError;
use crate::probe::ble_mandatory_read_timeout_ms;
use crate::session::{ControllerTiming, SessionState};

pub use bluetooth::ClearBtPairConfirmation;
pub use peq::{ImportedApoPeq, PreGainWritePurpose};

pub(crate) use bluetooth::{
    bt_clear_pdl_locked, bt_enter_pairing_locked, clear_bt_pair_and_power_off_locked,
    set_bt_game_mode_locked, set_bt_game_mode_with_persistence_locked, set_ldac_locked,
    set_multipoint_labs_locked, set_multipoint_labs_with_persistence_locked,
};
pub(crate) use debug::{
    debug_acm_i2c_read_locked, debug_acm_i2c_write_locked, debug_agent_arm_locked,
    debug_agent_ram_peek_locked, debug_agent_ring_log_locked, debug_agent_status_locked,
    debug_ram_snapshot_locked, execute_debug_hid_locked,
};
pub(crate) use peq::{
    apply_peq_bands_with_pre_gain_locked, export_apo_safe, import_apo_safe_with_limit,
    read_all_peq_bands_locked, set_eq_preset_locked, set_pre_gain_db_locked, solve_autoeq_safe,
    step_pre_gain_db_locked,
};
pub(crate) use snapshot::{
    consume_probed_v2_snapshot_locked, probe_ble_liveness_locked,
    read_stock_or_lite_snapshot_locked, read_v2_snapshot_locked, read_vu_telemetry_locked,
};
pub(crate) use switch::{
    read_lr_balance_locked, set_input_source_locked, set_lr_balance_with_persistence_locked,
    set_lr_reverse_locked, set_lr_reverse_with_persistence_locked, set_mono_downmix_locked,
};
pub(crate) use system::{
    power_off_locked, read_boot_config_locked, set_auto_sleep_locked,
    set_auto_sleep_with_persistence_locked, set_boot_config_locked,
    set_boot_config_with_persistence_locked, set_led_config_locked, set_off_timer_locked,
    set_prompt_tone_locked, set_prompt_tone_with_persistence_locked, set_sleep_timeout_locked,
    set_sleep_timeout_with_persistence_locked,
};
pub(crate) use volume::{apply_volume_command_locked, set_master_volume_locked};

pub(super) fn hid_i2c_reinit_timeout_ms(timing: ControllerTiming) -> u64 {
    timing
        .hid_i2c_reinit_timeout_ms
        .max(timing.hid_read_timeout_ms)
}

pub(super) fn ble_i2c_reinit_timeout_ms(timing: ControllerTiming) -> u64 {
    timing
        .ble_i2c_reinit_timeout_ms
        .max(ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms))
}

pub(super) fn require_v2_full_capability(
    caps: &DeviceCapabilities,
    feature: &'static str,
) -> Result<(), CoreError> {
    if !caps.supports_hid_snapshot && !caps.supports_ble_gaia_f31 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature,
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    Ok(())
}

/// 判断是否为可安全触发 USB HID → BLE 透明容灾的传输层故障。
///
/// 明确排除身份校验拒绝（ADR-007 Fail-Closed）、WebHID 串包冲突、固件协议/业务错误与 I2C 硬件 NACK，
/// 仅在底层 USB HID 管道发生 `Io` / `Timeout` / `Disconnected` 时允许驱逐 HID 并透明回落至健康 BLE。
pub(crate) fn is_recoverable_hid_transport_error(err: &CoreError) -> bool {
    matches!(
        err,
        CoreError::Transport(
            TransportError::Io { .. }
                | TransportError::Timeout { .. }
                | TransportError::Disconnected
        )
    )
}

/// 当双链路中 USB HID 发生可恢复传输故障且对端 BLE 仍在线并具备对应能力时，
/// 仅驱逐故障 HID 句柄、记录告警日志并返回 `true` 指示调用方立即在 BLE 上重试。
pub(crate) fn try_failover_hid_to_ble(
    state: &mut SessionState,
    ble_supported: bool,
    err: &CoreError,
    operation: &'static str,
) -> bool {
    if !ble_supported || !is_recoverable_hid_transport_error(err) {
        return false;
    }
    if !state.ble.as_ref().is_some_and(|ble| ble.is_connected()) {
        return false;
    }
    tracing::warn!(
        operation,
        error = %err,
        "USB HID 传输异常，仅驱逐失效 HID 句柄并在本次调用内透明回落至健康 BLE"
    );
    state.evict_hid();
    true
}

pub(super) fn require_hid_for_debug<'a>(
    state: &'a SessionState,
    caps: &DeviceCapabilities,
) -> Result<&'a dyn HidTransport, CoreError> {
    if let Some(hid) = state.hid.as_deref() {
        return Ok(hid);
    }
    if state.ble.is_some() {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "hid_debug_only",
            required: FirmwareTrack::V2Debug,
            current: caps.track,
        });
    }
    Err(CoreError::HidNotConnected)
}

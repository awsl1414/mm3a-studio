//! 设备控制命令实现：含原厂 Flash 磨损防护、写后读回对账、PEQ 防爆音自动恢复与纯 BLE 路由。

mod bluetooth;
mod debug;
mod peq;
mod snapshot;
mod switch;
mod system;
mod volume;

use mm3a_protocol::{DeviceCapabilities, FirmwareTrack};
use mm3a_transport::HidTransport;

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
    probe_ble_liveness_locked, read_stock_or_lite_snapshot_locked, read_v2_snapshot_locked,
    read_vu_telemetry_locked,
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

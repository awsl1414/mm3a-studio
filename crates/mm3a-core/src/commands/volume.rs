//! 易失硬件主音量与静音控制命令（USB `HID 0x24` / BLE `GAIA F31 op 0x04`）。

use mm3a_protocol::{
    DeviceCapabilities, FirmwareTrack, HidCommand, MuteAction, SwitchFeature, VolumeCommand, gaia,
    hid, switch_persistence_policy,
};
use mm3a_transport::{HidTransport, TransportError};

use super::try_failover_hid_to_ble;
use crate::error::CoreError;
use crate::probe::ble_mandatory_read_timeout_ms;
use crate::session::{
    ControllerTiming, SessionState, ble_gaia_write_exchange_locked, hid_exchange_locked,
    hid_write_locked,
};

fn check_master_volume_capability(caps: &DeviceCapabilities) -> Result<(), CoreError> {
    if !caps.supports_hid_master_vol && !caps.supports_ble_gaia_f31 {
        if caps.has_stock_pre_gain_flash_wear_bug && !caps.supports_uac_master_vol {
            return Err(CoreError::FlashWearGuardBlocked {
                reason: "原厂 1.2.5 无易失硬件主音量（HID 0x24 / UAC FU2），经 HID 0x23 调音会立即触发 cm_save_page 擦写内置 SPI NOR Flash（ADR-002 / E-06）",
            });
        }
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "master_vol",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    Ok(())
}

async fn apply_volume_command_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
    cmd: VolumeCommand,
) -> Result<(u8, bool), CoreError> {
    let frame = hid::encode_master_vol_command(cmd)?;
    hid_write_locked(hid, &frame).await?;
    let req = hid::encode_hid_read(HidCommand::MasterVol, &[])?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let (vol, muted, _max) = hid::decode_master_vol_response(&rsp)?;
    Ok((vol, muted))
}

/// 通过强类型 [`VolumeCommand`] 统一执行绝对设定、相对步进（按设备实测 `-max_vol..=+max_vol`）或仅静音翻转（USB `HID 0x24` / BLE `F31 op 0x04`）。
pub(crate) async fn apply_volume_command_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    cmd: VolumeCommand,
) -> Result<(u8, bool), CoreError> {
    check_master_volume_capability(caps)?;
    cmd.validate_for_max(caps.master_vol_max)?;
    if let Some(hid) = state.hid.as_deref() {
        match apply_volume_command_hid(hid, timing, cmd).await {
            Ok(res) => return Ok(res),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "apply_volume_command",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_master_vol_command(cmd)?;
    let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x04 MASTER_VOL",
            timeout_ms,
        })?;
    let (vol, muted, _max) = gaia::decode_f31_master_vol_response(&rsp)?;
    Ok((vol, muted))
}

pub(crate) async fn set_master_volume_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    volume: u8,
    mute: Option<bool>,
) -> Result<(), CoreError> {
    let cmd = VolumeCommand::Absolute {
        level: volume,
        mute: MuteAction::from_opt_bool(mute),
        persistence: switch_persistence_policy(SwitchFeature::MasterVolume).default_mode(),
    };
    let _ = apply_volume_command_locked(state, caps, timing, cmd).await?;
    Ok(())
}

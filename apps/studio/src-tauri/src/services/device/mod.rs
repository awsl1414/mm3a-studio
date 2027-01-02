//! 设备硬件读写、写后对账、离线预览模拟、声学计算卸载、社区桥接委托与 I2C/RAM 诊断服务。
//!
//! 关键不变量：
//! - 热路径写入经 `resolve_active_backend()` 直接读取原子 `daemon_reachable`，零串行 `daemon.ping().await`；
//! - 任一守护进程 RPC 遇连接/IO 失败立即清零 `daemon_reachable`，并在进程内 `Mm3aController` 有活跃链路时透明回退；
//! - 所有用户控制写入刷新 `mm3a_core::session::record_user_control_op()`，触发后台 3 秒轮询 1.5 秒退避让路。

mod boot_led;
mod bt;
mod community;
mod connection;
mod debug;
#[cfg(feature = "dev-debug")]
mod dev_mock;
mod discovery_coordinator;
#[cfg(desktop)]
mod os_audio_sync;
mod peq;
mod snapshot;
mod switch;
mod switch_coalescer;
mod volume;

#[cfg(desktop)]
pub(crate) use os_audio_sync::OsAudioSyncQueue;
#[cfg(all(desktop, test))]
pub(crate) use os_audio_sync::{merge_sync_target, should_sync_os_usb_audio};
#[cfg(test)]
pub(crate) use switch::{
    INPUT_SWITCH_GRACE_HANDOFF_MS, INPUT_SWITCH_GRACE_STANDARD_MS, plan_input_switch_grace,
};
pub(crate) use switch_coalescer::{InputSwitchCoalescer, build_transport_io_details};

use mm3a_protocol::constants::{
    LR_BALANCE_MAX_DB, LR_BALANCE_MIN_DB, LR_BALANCE_STEP_DB, MASTER_VOL_MAX,
    OFF_TIMER_MAX_MINUTES, OFF_TIMER_MIN_MINUTES, SLEEP_TIMEOUT_MAX_SEC, SLEEP_TIMEOUT_MIN_SEC,
};
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, FirmwareTrack, InputSource, PeqBand, SleepConfig,
    StereoVuTelemetry,
};
use serde_json::json;

use crate::error::CommandError;
use crate::snapshot::model::volume_step_to_db_for_max;
use crate::snapshot::{StudioSnapshotDto, StudioState, firmware_version_for_track};

pub(super) const LR_BALANCE_STEPS_PER_DB: f32 = 1.0 / LR_BALANCE_STEP_DB;

pub(super) const fn effective_master_volume_max(max_vol: u8) -> u8 {
    if max_vol == 0 {
        MASTER_VOL_MAX
    } else {
        max_vol
    }
}

pub(super) fn validate_master_volume(volume: u8, max_vol: u8) -> Result<(), CommandError> {
    let effective_max = effective_master_volume_max(max_vol);
    if volume > effective_max {
        return Err(CommandError::invalid_args(
            format!("主音量档位必须在 0..={effective_max} 之间，实际为 {volume}"),
            Some(json!({
                "reason": "master_volume_out_of_range",
                "volume": volume,
                "max": effective_max,
            })),
        ));
    }
    Ok(())
}

pub(super) fn validate_sleep_timeout(sleep: SleepConfig) -> Result<(), CommandError> {
    if sleep.timeout_sec != 0
        && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&sleep.timeout_sec)
    {
        return Err(CommandError::invalid_args(
            format!(
                "自动休眠超时秒数必须为 0（原厂默认）或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {}",
                sleep.timeout_sec
            ),
            Some(json!({
                "reason": "auto_sleep_timeout_out_of_range",
                "timeoutSec": sleep.timeout_sec,
                "minSec": SLEEP_TIMEOUT_MIN_SEC,
                "maxSec": SLEEP_TIMEOUT_MAX_SEC,
            })),
        ));
    }
    Ok(())
}

pub(super) fn validate_off_timer(enabled: bool, minutes: u8) -> Result<(), CommandError> {
    if enabled && !(OFF_TIMER_MIN_MINUTES..=OFF_TIMER_MAX_MINUTES).contains(&minutes) {
        return Err(CommandError::invalid_args(
            format!(
                "开启倒计时关机时分钟数必须在 {OFF_TIMER_MIN_MINUTES}..={OFF_TIMER_MAX_MINUTES} 之间"
            ),
            Some(json!({
                "reason": "off_timer_minutes_invalid",
                "minutes": minutes,
                "minMinutes": OFF_TIMER_MIN_MINUTES,
                "maxMinutes": OFF_TIMER_MAX_MINUTES,
            })),
        ));
    }
    Ok(())
}

pub(super) fn validate_and_step_lr_balance(balance_db: f32) -> Result<f32, CommandError> {
    if !balance_db.is_finite() || !(LR_BALANCE_MIN_DB..=LR_BALANCE_MAX_DB).contains(&balance_db) {
        return Err(CommandError::invalid_args(
            format!(
                "左右精细平衡必须在 [{LR_BALANCE_MIN_DB}, +{LR_BALANCE_MAX_DB}] dB 内，实际为 {balance_db}"
            ),
            Some(json!({
                "reason": "lr_balance_out_of_range",
                "balanceDb": balance_db,
                "minDb": LR_BALANCE_MIN_DB,
                "maxDb": LR_BALANCE_MAX_DB,
            })),
        ));
    }
    Ok((balance_db * LR_BALANCE_STEPS_PER_DB).round() / LR_BALANCE_STEPS_PER_DB)
}

pub(super) struct RefreshedSnapshot<'a> {
    pub(super) hw_snap: Option<&'a DeviceSnapshot>,
    pub(super) vu: Option<StereoVuTelemetry>,
    pub(super) transport_mode: &'a str,
    pub(super) has_hid: bool,
    pub(super) track: FirmwareTrack,
    pub(super) caps: &'a DeviceCapabilities,
    pub(super) hydrated_peq: Option<&'a Vec<PeqBand>>,
    pub(super) clear_missing_vu: bool,
}

fn reconcile_fallback_input_source(snap: &mut StudioSnapshotDto, data: &RefreshedSnapshot<'_>) {
    if !data.has_hid && data.transport_mode == "ble_gaia" && data.track == FirmwareTrack::Stock125 {
        // 原厂 1.2.5 仅在蓝牙模式响应 BLE GATT，瞬时超时降级时绝不能残留 disconnected() 的 Usb 默认值。
        snap.input_source = InputSource::Bluetooth;
    } else if data.has_hid && data.transport_mode == "usb_hid" {
        snap.input_source = InputSource::Usb;
    }
}

fn resolve_connected_discovery_hint(has_hid: bool, transport_mode: &str) -> Option<String> {
    #[cfg(desktop)]
    {
        if !has_hid && transport_mode == "ble_gaia" && mm3a_daemon::is_any_hid_health_quarantined()
        {
            return Some("usb_hid_timeout_fallback_ble".to_owned());
        }
    }
    #[cfg(not(desktop))]
    let _ = (has_hid, transport_mode);
    None
}

/// 当异步回读期间已发生更新的用户写操作（`control_write_epoch` 变化）时，
/// 仅更新非冲突的链路/能力/VU 遥测元数据，严禁以过时回读覆盖新编辑的硬件控制字段。
pub(super) fn apply_refreshed_metadata_only(
    snap: &mut StudioSnapshotDto,
    data: &RefreshedSnapshot<'_>,
) {
    let was_disconnected_or_switched_track = !snap.connected || snap.firmware_track != data.track;
    snap.connected = true;
    snap.connection_phase = crate::snapshot::ConnectionPhase::Connected;
    snap.discovery_hint = resolve_connected_discovery_hint(data.has_hid, data.transport_mode);
    data.transport_mode.clone_into(&mut snap.transport_mode);
    snap.can_control_off_timer = data.has_hid;
    snap.firmware_track = data.track;
    firmware_version_for_track(data.track).clone_into(&mut snap.firmware_version);
    snap.capabilities = data.caps.clone();
    snap.refresh_firmware_update();
    let max_vol = effective_master_volume_max(data.caps.master_vol_max);
    snap.master_volume_max = max_vol;
    snap.master_volume = snap.master_volume.min(max_vol);
    snap.volume_db = volume_step_to_db_for_max(snap.master_volume, max_vol);
    if was_disconnected_or_switched_track || data.track == FirmwareTrack::Stock125 {
        reconcile_fallback_input_source(snap, data);
    }
    if let Some(t) = data.vu {
        snap.vu = Some(t);
    } else if data.clear_missing_vu {
        snap.vu = None;
    }
    snap.refresh_stream();
}

/// 将已读取的硬件快照（或降级能力 + VU 遥测）与可选 PEQ 缓存统一合并入本地快照。
pub(super) fn apply_refreshed_snapshot(snap: &mut StudioSnapshotDto, data: &RefreshedSnapshot<'_>) {
    if let Some(hw) = data.hw_snap {
        if data.clear_missing_vu && data.vu.is_none() && hw.vu.is_none() {
            snap.vu = None;
        }
        snap.apply_hardware_snapshot(hw, data.vu, data.transport_mode, data.has_hid);
        snap.capabilities.firmware_build_rev = data.caps.firmware_build_rev;
        snap.refresh_firmware_update();
        snap.discovery_hint = resolve_connected_discovery_hint(data.has_hid, data.transport_mode);
        if data.caps.max_peq_bands > 0
            && hw.max_peq_bands.is_none()
            && data.vu.and_then(|v| v.max_peq_bands).is_none()
        {
            snap.capabilities.max_peq_bands = data.caps.max_peq_bands;
        }
        let probed_max = effective_master_volume_max(data.caps.master_vol_max);
        if probed_max > snap.master_volume_max {
            snap.master_volume_max = probed_max;
            snap.capabilities.master_vol_max = probed_max;
            snap.volume_db = volume_step_to_db_for_max(snap.master_volume, probed_max);
        }
    } else {
        snap.connected = true;
        snap.connection_phase = crate::snapshot::ConnectionPhase::Connected;
        snap.discovery_hint = resolve_connected_discovery_hint(data.has_hid, data.transport_mode);
        data.transport_mode.clone_into(&mut snap.transport_mode);
        snap.can_control_off_timer = data.has_hid;
        snap.firmware_track = data.track;
        firmware_version_for_track(data.track).clone_into(&mut snap.firmware_version);
        snap.capabilities = data.caps.clone();
        snap.refresh_firmware_update();
        let max_vol = effective_master_volume_max(data.caps.master_vol_max);
        snap.master_volume_max = max_vol;
        snap.master_volume = snap.master_volume.min(max_vol);
        snap.volume_db = volume_step_to_db_for_max(snap.master_volume, max_vol);
        reconcile_fallback_input_source(snap, data);
        if let Some(t) = data.vu {
            if let Some(gm) = t.bt_game_mode {
                snap.bt_game_mode = gm;
            }
            snap.vu = Some(t);
        } else if data.clear_missing_vu {
            snap.vu = None;
        }
        snap.refresh_stream();
    }
    if let Some(bands) = data.hydrated_peq {
        snap.apply_hardware_peq_bands(bands.clone());
    }
}

pub(super) fn apply_input_source_to_snapshot(
    snap: &mut StudioSnapshotDto,
    input_source: InputSource,
    keep_usb_keepalive_flag: bool,
    mark_connected: bool,
) {
    if mark_connected {
        snap.connected = true;
    }
    snap.input_source = input_source;
    if input_source == InputSource::Usb
        && keep_usb_keepalive_flag
        && snap.capabilities.supports_ble_gaia_f31
    {
        snap.boot_config.v2_flags |= mm3a_protocol::V2_FLAG_USB_KEEPALIVE;
    }
    snap.refresh_stream();
}

impl StudioState {
    pub(super) fn begin_control_write(&self, action: &'static str) -> Result<u64, CommandError> {
        self.ensure_not_ota_active(action)?;
        Ok(self.bump_control_write_epoch())
    }

    pub(super) fn mutate_connected<F>(&self, f: F) -> Result<StudioSnapshotDto, CommandError>
    where
        F: FnOnce(&mut StudioSnapshotDto) -> Result<(), CommandError>,
    {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            f(snap)
        })
    }

    pub(super) fn mark_connected_and_mutate<F>(
        &self,
        mark_connected: bool,
        f: F,
    ) -> Result<StudioSnapshotDto, CommandError>
    where
        F: FnOnce(&mut StudioSnapshotDto),
    {
        self.mutate(|snap| {
            if mark_connected {
                snap.connected = true;
            }
            f(snap);
            Ok(())
        })
    }
}

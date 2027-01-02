//! 主音量、原子步进、静音翻转、左右声道平衡与单声道下混控制。

use std::sync::Arc;

use mm3a_core::Mm3aController;
use mm3a_core::session::record_user_control_op;
use mm3a_protocol::constants::MASTER_VOL_MAX;
use mm3a_protocol::{FirmwareTrack, MuteAction, PersistenceMode, VolumeCommand};
use serde_json::json;

#[cfg(all(desktop, test))]
use super::os_audio_sync::OsAudioSyncSink;
#[cfg(desktop)]
use super::os_audio_sync::should_sync_os_usb_audio;
use super::{effective_master_volume_max, validate_and_step_lr_balance, validate_master_volume};
use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
#[cfg(desktop)]
use crate::services::backend_router::{require_daemon_rpc_bool, require_daemon_rpc_u8};
use crate::snapshot::model::volume_step_to_db_for_max;
use crate::snapshot::{StudioSnapshotDto, StudioState, signed_balance_to_attenuation_pair};
use crate::switch_policy::SwitchPersistenceMode;

impl StudioState {
    fn current_master_volume_max(&self) -> u8 {
        self.inner.lock().ok().map_or(MASTER_VOL_MAX, |g| {
            effective_master_volume_max(if g.master_volume_max > 0 {
                g.master_volume_max
            } else {
                g.capabilities.master_vol_max
            })
        })
    }

    #[cfg(all(desktop, test))]
    pub(crate) fn set_os_audio_sync_sink_for_test(&self, sink: OsAudioSyncSink) {
        self.os_audio_sync.set_sink(sink);
    }

    #[cfg(desktop)]
    fn enqueue_os_usb_audio_sync(
        &self,
        snap: &StudioSnapshotDto,
        sync_volume: bool,
        sync_mute: bool,
    ) {
        if !should_sync_os_usb_audio(true, self.has_dev_mock_controller(), snap) {
            return;
        }
        let target = mm3a_os_audio::OsAudioSyncTarget {
            volume_step: sync_volume.then_some(snap.master_volume),
            max_vol: effective_master_volume_max(snap.master_volume_max),
            muted: sync_mute.then_some(snap.muted),
        };
        if target.volume_step.is_none() && target.muted.is_none() {
            return;
        }

        self.os_audio_sync.enqueue(target);
    }

    #[cfg_attr(not(desktop), allow(clippy::unused_self))]
    fn finish_real_hardware_volume_write(
        &self,
        res: Result<StudioSnapshotDto, CommandError>,
        sync_volume: bool,
        sync_mute: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        #[cfg(desktop)]
        if let Ok(ref snap) = res {
            self.enqueue_os_usb_audio_sync(snap, sync_volume, sync_mute);
        }
        #[cfg(not(desktop))]
        let _ = (sync_volume, sync_mute);
        res
    }
    fn apply_volume_pair(
        &self,
        mark_connected: bool,
        volume: u8,
        muted: bool,
        max_vol_override: Option<u8>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.mark_connected_and_mutate(mark_connected, |snap| {
            if let Some(max_vol) = max_vol_override.filter(|&m| m > 0) {
                snap.master_volume_max = max_vol;
                snap.capabilities.master_vol_max = max_vol;
            }
            let max_vol = effective_master_volume_max(snap.master_volume_max);
            snap.master_volume_max = max_vol;
            snap.master_volume = volume.min(max_vol);
            snap.volume_db = volume_step_to_db_for_max(snap.master_volume, max_vol);
            snap.muted = muted;
        })
    }

    #[cfg(desktop)]
    fn apply_daemon_volume_rpc_result(
        &self,
        res: &serde_json::Value,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.apply_daemon_volume_rpc_result_for(res, "device.apply_volume_command")
    }

    #[cfg(desktop)]
    fn apply_daemon_volume_rpc_result_for(
        &self,
        res: &serde_json::Value,
        rpc_method: &'static str,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_daemon_reachable(true);
        let applied_vol = require_daemon_rpc_u8(res, rpc_method, "volume")?;
        let applied_muted = require_daemon_rpc_bool(res, rpc_method, "muted")?;
        let applied_max = res
            .get("maxVolume")
            .and_then(serde_json::Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .filter(|&v| v > 0);
        self.apply_volume_pair(true, applied_vol, applied_muted, applied_max)
    }

    #[cfg(test)]
    pub fn set_master_volume(&self, volume: u8) -> Result<StudioSnapshotDto, CommandError> {
        self.set_master_volume_preview(volume, false)
    }

    fn set_master_volume_preview(
        &self,
        volume: u8,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_master_volume")?;
        let max_vol = self.current_master_volume_max();
        validate_master_volume(volume, max_vol)?;
        self.mutate_connected(|snap| {
            if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                return Err(CommandError::flash_protection_blocked(
                    "set_master_volume",
                    "原厂 1.2.5 下高频音量写入会擦写不可更换的内部 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite/v2-full",
                ));
            }
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "master_volume",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            let effective_max = effective_master_volume_max(snap.master_volume_max);
            validate_master_volume(volume, effective_max)?;
            snap.master_volume = volume;
            snap.volume_db = volume_step_to_db_for_max(volume, effective_max);
            if !persist && volume > 0 && snap.muted {
                snap.muted = false;
            }
            Ok(())
        })
    }

    pub fn set_mute(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_mute")?;
        self.mutate_connected(|snap| {
            if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                return Err(CommandError::flash_protection_blocked(
                    "set_mute",
                    "原厂 1.2.5 下通过 HID 0x23 反复静音会磨损内置 SPI NOR Flash（ADR-002）；请升级至 v2-lite/v2-full",
                ));
            }
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "master_volume",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.muted = muted;
            Ok(())
        })
    }

    pub fn set_lr_balance(&self, balance_db: f32) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_lr_balance")?;
        let stepped = validate_and_step_lr_balance(balance_db)?;
        self.mutate_connected(|snap| {
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "lr_balance",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.lr_balance_db = stepped;
            Ok(())
        })
    }

    pub fn set_mono_downmix(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_mono_downmix")?;
        self.mutate_connected(|snap| {
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "mono_downmix",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.mono_downmix = enabled;
            Ok(())
        })
    }

    async fn apply_volume_on_controller(
        &self,
        ctrl: Arc<Mm3aController>,
        volume: u8,
        mute_override: Option<bool>,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let cmd = if persist {
            VolumeCommand::absolute(volume, MuteAction::Unchanged, PersistenceMode::Persistent)
        } else {
            VolumeCommand::absolute(
                volume,
                MuteAction::from_opt_bool(mute_override),
                PersistenceMode::Temporary,
            )
        };
        let (level, muted) = ctrl.apply_volume_command(cmd).await?;
        self.apply_volume_pair(false, level, muted, None)
    }

    pub async fn set_master_volume_async(
        &self,
        volume: u8,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_master_volume")?;
        let max_vol = self.current_master_volume_max();
        validate_master_volume(volume, max_vol)?;
        record_user_control_op();
        let mute_override = (volume > 0).then_some(false);

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let res = if persist {
                    let persistent_cmd = VolumeCommand::absolute(
                        volume,
                        MuteAction::Unchanged,
                        PersistenceMode::Persistent,
                    );
                    daemon.apply_volume_command(persistent_cmd, None).await
                } else {
                    daemon.set_master_volume(volume, mute_override, None).await
                };
                match res {
                    Ok((_, val)) => {
                        let rpc_method = if persist {
                            "device.apply_volume_command"
                        } else {
                            "device.set_master_volume"
                        };
                        let applied = self.apply_daemon_volume_rpc_result_for(&val, rpc_method);
                        self.finish_real_hardware_volume_write(applied, true, true)
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let applied = self
                                .apply_volume_on_controller(ctrl, volume, mute_override, persist)
                                .await;
                            return self.finish_real_hardware_volume_write(applied, true, true);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let applied = self
                    .apply_volume_on_controller(ctrl, volume, mute_override, persist)
                    .await;
                self.finish_real_hardware_volume_write(applied, true, true)
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.set_master_volume_preview(volume, persist)
            }
        }
    }

    pub async fn set_mute_async(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_mute")?;
        record_user_control_op();
        let cmd = VolumeCommand::MuteOnly(MuteAction::from_opt_bool(Some(muted)));
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.apply_volume_command(cmd, None).await {
                Ok((_, res)) => {
                    let applied = self.apply_daemon_volume_rpc_result(&res);
                    self.finish_real_hardware_volume_write(applied, false, true)
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        let (level, applied_muted) = ctrl.apply_volume_command(cmd).await?;
                        let applied = self.apply_volume_pair(false, level, applied_muted, None);
                        return self.finish_real_hardware_volume_write(applied, false, true);
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                let (level, applied_muted) = ctrl.apply_volume_command(cmd).await?;
                let applied = self.apply_volume_pair(false, level, applied_muted, None);
                self.finish_real_hardware_volume_write(applied, false, true)
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_mute(muted),
        }
    }

    /// 硬件原子相对音量步进（`HID 0x24 [0xFE, delta, unmute_on_up]` / `GAIA F31 op 0x04`）。
    pub async fn step_master_volume_async(
        &self,
        delta: i8,
        unmute_on_up: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("step_master_volume")?;
        let max_vol = self.current_master_volume_max();
        let max_delta = i8::try_from(max_vol).unwrap_or(100);
        if delta == 0 || delta < -max_delta || delta > max_delta {
            return Err(CommandError::invalid_args(
                format!(
                    "相对音量步进增量必须在 -{max_delta}..=+{max_delta} 且不能为 0，实际为 {delta}"
                ),
                Some(json!({
                    "reason": "volume_step_delta_invalid",
                    "delta": delta,
                    "maxDelta": max_vol,
                })),
            ));
        }
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let cmd = VolumeCommand::relative_step(delta, unmute_on_up);
                match daemon.apply_volume_command(cmd, None).await {
                    Ok((_, res)) => {
                        let applied = self.apply_daemon_volume_rpc_result(&res);
                        self.finish_real_hardware_volume_write(applied, true, true)
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (level, muted) =
                                ctrl.step_master_volume(delta, unmute_on_up).await?;
                            let applied = self.apply_volume_pair(false, level, muted, None);
                            return self.finish_real_hardware_volume_write(applied, true, true);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, muted) = ctrl.step_master_volume(delta, unmute_on_up).await?;
                let applied = self.apply_volume_pair(false, level, muted, None);
                self.finish_real_hardware_volume_write(applied, true, true)
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate_connected(|snap| {
                if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                    return Err(CommandError::flash_protection_blocked(
                        "step_master_volume",
                        "原厂 1.2.5 下高频音量步进会擦写不可更换的内置 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite/v2-full",
                    ));
                }
                if !snap.capabilities.supports_hid_master_vol
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "master_volume",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                let effective_max = effective_master_volume_max(snap.master_volume_max);
                let next_vol = snap
                    .master_volume
                    .saturating_add_signed(delta)
                    .min(effective_max);
                snap.master_volume = next_vol;
                snap.volume_db = volume_step_to_db_for_max(next_vol, effective_max);
                if delta > 0 && unmute_on_up && snap.muted {
                    snap.muted = false;
                }
                Ok(())
            }),
        }
    }

    /// 硬件原子静音翻转（绝不携带宿主缓存音量覆写硬件档位）。
    pub async fn toggle_mute_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("toggle_mute")?;
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .apply_volume_command(VolumeCommand::MuteOnly(MuteAction::Toggle), None)
                    .await
                {
                    Ok((_, res)) => {
                        let applied = self.apply_daemon_volume_rpc_result(&res);
                        self.finish_real_hardware_volume_write(applied, false, true)
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (level, muted) = ctrl.toggle_mute().await?;
                            let applied = self.apply_volume_pair(false, level, muted, None);
                            return self.finish_real_hardware_volume_write(applied, false, true);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, muted) = ctrl.toggle_mute().await?;
                let applied = self.apply_volume_pair(false, level, muted, None);
                self.finish_real_hardware_volume_write(applied, false, true)
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                let next_muted = {
                    let guard = self.lock()?;
                    self.ensure_connected_for_local_write(&guard)?;
                    if guard.capabilities.has_stock_pre_gain_flash_wear_bug {
                        return Err(CommandError::flash_protection_blocked(
                            "toggle_mute",
                            "原厂 1.2.5 下反复静音会磨损内置 SPI NOR Flash（ADR-002）；请升级至 v2-lite/v2-full",
                        ));
                    }
                    !guard.muted
                };
                self.set_mute(next_muted)
            }
        }
    }

    pub async fn set_lr_balance_async(
        &self,
        balance_db: f32,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_lr_balance_with_persistence_async(balance_db, SwitchPersistenceMode::Persistent)
            .await
    }

    /// 带持久化策略校验的左右声道平衡写入（`persist` 直接透传至底层 `set_lr_balance`）。
    pub async fn set_lr_balance_with_persistence_async(
        &self,
        balance_db: f32,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_lr_balance")?;
        let stepped = validate_and_step_lr_balance(balance_db)?;
        record_user_control_op();
        let (left_att, right_att) = signed_balance_to_attenuation_pair(stepped);
        let persist = persistence.as_persist_bool();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_lr_balance(left_att, right_att, persist, None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| snap.lr_balance_db = stepped)
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_lr_balance(left_att, right_att, persist).await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.lr_balance_db = stepped;
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_lr_balance(left_att, right_att, persist).await?;
                self.mark_connected_and_mutate(false, |snap| snap.lr_balance_db = stepped)
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_lr_balance(stepped),
        }
    }

    pub async fn set_mono_downmix_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_mono_downmix")?;
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.set_mono_downmix(enabled, None).await {
                Ok(_) => {
                    self.set_daemon_reachable(true);
                    self.mark_connected_and_mutate(true, |snap| snap.mono_downmix = enabled)
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        let applied = ctrl.set_mono_downmix(enabled).await?;
                        return self
                            .mark_connected_and_mutate(false, |snap| snap.mono_downmix = applied);
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                let applied = ctrl.set_mono_downmix(enabled).await?;
                self.mark_connected_and_mutate(false, |snap| snap.mono_downmix = applied)
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_mono_downmix(enabled),
        }
    }
}

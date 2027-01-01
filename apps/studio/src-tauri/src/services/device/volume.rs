//! 主音量、原子步进、静音翻转、左右声道平衡与单声道下混控制。

use std::sync::Arc;

use mm3a_core::Mm3aController;
use mm3a_core::session::record_user_control_op;
use mm3a_protocol::constants::MASTER_VOL_MAX;
use mm3a_protocol::{FirmwareTrack, MuteAction, PersistenceMode, VolumeCommand};
use serde_json::json;

use super::{validate_and_step_lr_balance, validate_master_volume};
use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
#[cfg(desktop)]
use crate::services::backend_router::{require_daemon_rpc_bool, require_daemon_rpc_u8};
use crate::snapshot::{
    StudioSnapshotDto, StudioState, signed_balance_to_attenuation_pair, volume_step_to_db,
};
use crate::switch_policy::SwitchPersistenceMode;

impl StudioState {
    fn apply_volume_pair(
        &self,
        mark_connected: bool,
        volume: u8,
        muted: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.mark_connected_and_mutate(mark_connected, |snap| {
            snap.master_volume = volume.min(MASTER_VOL_MAX);
            snap.volume_db = volume_step_to_db(snap.master_volume);
            snap.muted = muted;
        })
    }

    #[cfg(desktop)]
    fn apply_daemon_volume_rpc_result(
        &self,
        res: &serde_json::Value,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_daemon_reachable(true);
        let applied_vol = require_daemon_rpc_u8(res, "device.apply_volume_command", "volume")?;
        let applied_muted = require_daemon_rpc_bool(res, "device.apply_volume_command", "muted")?;
        self.apply_volume_pair(true, applied_vol, applied_muted)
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
        validate_master_volume(volume)?;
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
            snap.master_volume = volume;
            snap.volume_db = volume_step_to_db(volume);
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
        if persist {
            let cmd =
                VolumeCommand::absolute(volume, MuteAction::Unchanged, PersistenceMode::Persistent);
            let (level, muted) = ctrl.apply_volume_command(cmd).await?;
            self.apply_volume_pair(false, level, muted)
        } else {
            ctrl.set_master_volume(volume, mute_override).await?;
            self.mark_connected_and_mutate(false, |snap| {
                snap.master_volume = volume;
                snap.volume_db = volume_step_to_db(volume);
                if volume > 0 {
                    snap.muted = false;
                }
            })
        }
    }

    pub async fn set_master_volume_async(
        &self,
        volume: u8,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_master_volume")?;
        validate_master_volume(volume)?;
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
                    Ok((_, val)) if persist => self.apply_daemon_volume_rpc_result(&val),
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.master_volume = volume;
                            snap.volume_db = volume_step_to_db(volume);
                            if volume > 0 {
                                snap.muted = false;
                            }
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return self
                                .apply_volume_on_controller(ctrl, volume, mute_override, persist)
                                .await;
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                self.apply_volume_on_controller(ctrl, volume, mute_override, persist)
                    .await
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
                Ok((_, res)) => self.apply_daemon_volume_rpc_result(&res),
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        let (level, applied_muted) = ctrl.apply_volume_command(cmd).await?;
                        return self.apply_volume_pair(false, level, applied_muted);
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                let (level, applied_muted) = ctrl.apply_volume_command(cmd).await?;
                self.apply_volume_pair(false, level, applied_muted)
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
        let max_delta = i8::try_from(MASTER_VOL_MAX).unwrap_or(16);
        if delta == 0 || delta < -max_delta || delta > max_delta {
            return Err(CommandError::invalid_args(
                format!(
                    "相对音量步进增量必须在 -{max_delta}..=+{max_delta} 且不能为 0，实际为 {delta}"
                ),
                Some(json!({
                    "reason": "volume_step_delta_invalid",
                    "delta": delta,
                    "maxDelta": MASTER_VOL_MAX,
                })),
            ));
        }
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let cmd = VolumeCommand::relative_step(delta, unmute_on_up);
                match daemon.apply_volume_command(cmd, None).await {
                    Ok((_, res)) => self.apply_daemon_volume_rpc_result(&res),
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (level, muted) =
                                ctrl.step_master_volume(delta, unmute_on_up).await?;
                            return self.apply_volume_pair(false, level, muted);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, muted) = ctrl.step_master_volume(delta, unmute_on_up).await?;
                self.apply_volume_pair(false, level, muted)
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
                let next_vol = snap
                    .master_volume
                    .saturating_add_signed(delta)
                    .min(MASTER_VOL_MAX);
                snap.master_volume = next_vol;
                snap.volume_db = volume_step_to_db(next_vol);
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
                    Ok((_, res)) => self.apply_daemon_volume_rpc_result(&res),
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (level, muted) = ctrl.toggle_mute().await?;
                            return self.apply_volume_pair(false, level, muted);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, muted) = ctrl.toggle_mute().await?;
                self.apply_volume_pair(false, level, muted)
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

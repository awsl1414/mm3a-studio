//! 蓝牙高级控制：配对、清空 PDL、清空并关机（E-11）、LDAC 与一拖二 Labs 互斥。

use std::sync::Arc;

use mm3a_core::session::record_user_control_op;
use mm3a_core::{ClearBtPairConfirmation, Mm3aController};
#[cfg(desktop)]
use mm3a_daemon::RpcMethod;
use mm3a_protocol::FirmwareTrack;
use serde_json::json;

use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
use crate::snapshot::{StudioSnapshotDto, StudioState};
use crate::switch_policy::SwitchPersistenceMode;

const BT_CODEC_AAC_SEID: u8 = 2;

impl StudioState {
    pub fn set_ldac_enabled(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_ldac_enabled")?;
        self.mutate_connected(|snap| {
            if enabled && snap.multipoint_enabled {
                return Err(CommandError::invalid_args(
                    "蓝牙一拖二 Labs 开启期间严禁启用 Sony LDAC（A2DP 缓冲互斥）",
                    Some(json!({ "reason": "multipoint_ldac_mutex" })),
                ));
            }
            snap.ldac_enabled = enabled;
            snap.refresh_stream();
            Ok(())
        })
    }

    pub async fn set_ldac_enabled_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_ldac_enabled")?;
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(
                        RpcMethod::DeviceSetLdac,
                        json!({ "enabled": enabled }),
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.ldac_enabled = enabled;
                            snap.refresh_stream();
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_ldac(enabled).await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                snap.ldac_enabled = enabled;
                                snap.refresh_stream();
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_ldac(enabled).await?;
                self.mark_connected_and_mutate(false, |snap| {
                    snap.ldac_enabled = enabled;
                    snap.refresh_stream();
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_ldac_enabled(enabled),
        }
    }

    pub async fn bt_enter_pairing_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("bt_enter_pairing")?;
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(RpcMethod::DeviceBtEnterPairing, json!({}), None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| {
                            if let Some(vu) = &mut snap.vu {
                                vu.bt_state = Some(0x01);
                            }
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.bt_enter_pairing().await?;
                            return self.mark_connected_and_mutate(false, |snap| {
                                if let Some(vu) = &mut snap.vu {
                                    vu.bt_state = Some(0x01);
                                }
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.bt_enter_pairing().await?;
                self.mark_connected_and_mutate(false, |snap| {
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0x01);
                    }
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate_connected(|snap| {
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "bt_advanced_ctrl",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0x01);
                }
                Ok(())
            }),
        }
    }

    pub async fn bt_clear_pdl_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("bt_clear_pdl")?;
        record_user_control_op();
        let clear_vu = |snap: &mut StudioSnapshotDto| {
            if let Some(vu) = &mut snap.vu {
                vu.bt_state = Some(0x01);
                vu.bt_link_count = Some(0);
            }
        };
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(RpcMethod::DeviceBtClearPdl, json!({}), None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, clear_vu)
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.bt_clear_pdl().await?;
                            return self.mark_connected_and_mutate(false, clear_vu);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.bt_clear_pdl().await?;
                self.mark_connected_and_mutate(false, clear_vu)
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate_connected(|snap| {
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "bt_advanced_ctrl",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                clear_vu(snap);
                Ok(())
            }),
        }
    }

    pub async fn clear_bt_pair_and_power_off_async(
        &self,
        confirmed: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("clear_bt_pair_and_power_off")?;
        if !confirmed {
            return Err(CommandError::invalid_args(
                "HID 0x05 将清空蓝牙配对表并立即关机，必须显式二次确认（勘误 E-11）",
                Some(json!({ "reason": "dangerous_confirm_required", "cmd": "0x05" })),
            ));
        }
        record_user_control_op();
        let apply_powered_off = |snap: &mut StudioSnapshotDto| {
            snap.connected = false;
            snap.can_control_off_timer = false;
            "powered_off".clone_into(&mut snap.transport_mode);
            if let Some(vu) = &mut snap.vu {
                vu.bt_state = Some(0);
                vu.bt_link_count = Some(0);
            }
            snap.refresh_stream();
            Ok(())
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon.clear_bt_pair_and_power_off(true, None).await {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.set_peq_bands_hydrated(false);
                        self.clear_input_switch_grace_window();
                        self.mutate(apply_powered_off)
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
                                .await?;
                            self.release_controller_transports().await;
                            self.set_peq_bands_hydrated(false);
                            self.clear_input_switch_grace_window();
                            return self.mutate(apply_powered_off);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
                    .await?;
                self.release_controller_transports().await;
                self.set_peq_bands_hydrated(false);
                self.clear_input_switch_grace_window();
                self.mutate(apply_powered_off)
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.mutate_connected(apply_powered_off)
            }
        }
    }

    pub async fn set_multipoint_labs_async(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_multipoint_labs_with_persistence_async(
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
            SwitchPersistenceMode::Persistent,
        )
        .await
    }

    async fn apply_multipoint_on_controller(
        &self,
        ctrl: Arc<Mm3aController>,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        proto_mode: mm3a_protocol::PersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let (applied, ldac_forced_off) = ctrl
            .set_multipoint_labs_with_persistence(
                enabled,
                acknowledge_labs_risk,
                disable_ldac_automatically,
                proto_mode,
            )
            .await?;
        self.mark_connected_and_mutate(false, |snap| {
            apply_multipoint_snapshot_fields(snap, applied, ldac_forced_off);
        })
    }

    pub async fn set_multipoint_labs_with_persistence_async(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_multipoint_labs")?;
        if enabled && (!acknowledge_labs_risk || !disable_ldac_automatically) {
            return Err(CommandError::invalid_args(
                "启用蓝牙一拖二 Labs 前必须确认实验风险并自动关闭 Sony LDAC 以防 A2DP 内存缓冲冲突",
                Some(json!({ "reason": "multipoint_ldac_mutex" })),
            ));
        }
        record_user_control_op();
        let proto_mode = persistence.into_protocol();

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_multipoint_labs_with_persistence(
                        enabled,
                        acknowledge_labs_risk,
                        disable_ldac_automatically,
                        proto_mode,
                        None,
                    )
                    .await
                {
                    Ok((_, val)) => {
                        self.set_daemon_reachable(true);
                        let applied = crate::services::backend_router::require_daemon_rpc_bool(
                            &val,
                            "device.set_multipoint_labs",
                            "enabled",
                        )?;
                        let ldac_forced_off =
                            crate::services::backend_router::require_daemon_rpc_bool(
                                &val,
                                "device.set_multipoint_labs",
                                "ldacDisabled",
                            )?;
                        self.mark_connected_and_mutate(true, |snap| {
                            apply_multipoint_snapshot_fields(snap, applied, ldac_forced_off);
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return self
                                .apply_multipoint_on_controller(
                                    ctrl,
                                    enabled,
                                    acknowledge_labs_risk,
                                    disable_ldac_automatically,
                                    proto_mode,
                                )
                                .await;
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                self.apply_multipoint_on_controller(
                    ctrl,
                    enabled,
                    acknowledge_labs_risk,
                    disable_ldac_automatically,
                    proto_mode,
                )
                .await
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate_connected(|snap| {
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "bt_multipoint_labs",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                apply_multipoint_snapshot_fields(snap, enabled, enabled);
                Ok(())
            }),
        }
    }
}

fn apply_multipoint_snapshot_fields(
    snap: &mut StudioSnapshotDto,
    applied: bool,
    ldac_forced_off: bool,
) {
    snap.multipoint_enabled = applied;
    if applied || ldac_forced_off {
        snap.ldac_enabled = false;
    }
    if let Some(vu) = &mut snap.vu {
        if applied {
            vu.bt_codec = Some(BT_CODEC_AAC_SEID);
            vu.bt_link_count = Some(2);
        } else {
            vu.bt_link_count = Some(1);
        }
    }
    snap.refresh_stream();
}

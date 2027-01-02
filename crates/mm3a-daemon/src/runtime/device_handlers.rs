//! 基础音频通道、主音量/静音与声道平衡/单声道下混 RPC 处理器。

use mm3a_core::CoreError;
use mm3a_protocol::{
    InputSource, MuteAction, PersistenceMode, SwitchFeature, VolumeCommand, gaia, hid,
    switch_persistence_policy, switch_persistence_policy_for_track,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::protocol::{EventTopic, RequestId, RpcResponse, VolumeCommandRpcParams};

use super::DaemonRuntime;
use super::errors::{invalid_args_error, map_core_error};
use super::helpers::{bytes_to_hex, default_true, parse_params};

impl DaemonRuntime {
    pub(super) async fn handle_set_input_source(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            source: InputSource,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let (has_hid, has_ble) = self.controller.transport_status().await;
        let caps = self.controller.capabilities();
        let uses_hid = has_hid && caps.supports_hid_input_switch;
        let pure_ble_to_usb =
            parsed.source == InputSource::Usb && !has_hid && has_ble && caps.supports_ble_gaia_f31;
        let frame_hex = if uses_hid {
            hid::encode_input_source_write(parsed.source)
                .map_or_default(|f| bytes_to_hex(&f[..4 + usize::from(f[3])]))
        } else {
            bytes_to_hex(&gaia::f23_set_input_source(parsed.source))
        };
        match self.controller.set_input_source(parsed.source).await {
            Ok(()) => {
                // 若原本经 HID 尝试但透明容灾至纯 BLE 切向 USB，同样同步 usb_keepalive_enabled。
                let (after_hid, after_ble) = self.controller.transport_status().await;
                let sync_usb_keepalive = pure_ble_to_usb
                    || (parsed.source == InputSource::Usb
                        && !after_hid
                        && after_ble
                        && caps.supports_ble_gaia_f31);
                self.build_optimistic_input_switch_response(
                    id,
                    parsed.source,
                    frame_hex,
                    sync_usb_keepalive,
                )
                .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_master_volume(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            #[serde(default)]
            volume: Option<u8>,
            #[serde(default)]
            delta: Option<i8>,
            #[serde(default = "default_true")]
            unmute_on_up: bool,
            #[serde(default)]
            mute: Option<bool>,
            #[serde(default)]
            mute_action: Option<MuteAction>,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let cmd = if let Some(delta) = parsed.delta {
            if parsed.volume.is_some() {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    invalid_args_error("volume 与 delta 不能同时指定"),
                );
            }
            VolumeCommand::RelativeStep {
                delta,
                unmute_on_up: parsed.unmute_on_up,
            }
        } else if let Some(level) = parsed.volume {
            let persistence = match switch_persistence_policy(SwitchFeature::MasterVolume)
                .resolve(parsed.persistence)
            {
                Ok(m) => m,
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            };
            let mute = parsed
                .mute_action
                .unwrap_or_else(|| MuteAction::from_opt_bool(parsed.mute));
            VolumeCommand::Absolute {
                level,
                mute,
                persistence,
            }
        } else if let Some(action) = parsed.mute_action {
            VolumeCommand::MuteOnly(action)
        } else if let Some(muted) = parsed.mute {
            VolumeCommand::MuteOnly(MuteAction::from_opt_bool(Some(muted)))
        } else {
            return RpcResponse::err(
                id,
                self.current_revision(),
                invalid_args_error("必须提供 volume、delta、mute 或 muteAction 之一"),
            );
        };
        self.execute_volume_command(id, "set_master_volume", cmd)
            .await
    }

    pub(super) async fn handle_apply_volume_command(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        let wire: VolumeCommandRpcParams = match parse_params(params) {
            Ok(w) => w,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let cmd = match VolumeCommand::try_from(wire) {
            Ok(c) => c,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        self.execute_volume_command(id, "apply_volume_command", cmd)
            .await
    }

    async fn execute_volume_command(
        &self,
        id: RequestId,
        action: &str,
        cmd: VolumeCommand,
    ) -> RpcResponse {
        let max_vol = self.controller.capabilities().master_vol_max;
        if let Err(err) = cmd.validate_for_max(max_vol) {
            return RpcResponse::err(
                id,
                self.current_revision(),
                map_core_error(CoreError::Protocol(err)),
            );
        }
        let frame_hex = hid::encode_master_vol_command(cmd)
            .map_or_default(|f| bytes_to_hex(&f[..4 + usize::from(f[3])]));
        match self.controller.apply_volume_command(cmd).await {
            Ok((volume, muted)) => {
                let mut rsp = self
                    .build_mutation_response_with_patch(id, action, frame_hex, None, |snap| {
                        snap.master_volume = volume;
                        snap.muted = muted;
                    })
                    .await;
                if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
                    obj.insert("volume".to_owned(), json!(volume));
                    obj.insert("muted".to_owned(), json!(muted));
                    obj.insert("maxVolume".to_owned(), json!(max_vol));
                }
                rsp
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_mute(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            #[serde(default)]
            muted: Option<bool>,
            #[serde(default)]
            action: Option<MuteAction>,
            #[serde(default)]
            volume: Option<u8>,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let mute_action = match (parsed.action, parsed.muted) {
            (Some(act), _) => act,
            (None, Some(m)) => MuteAction::from_opt_bool(Some(m)),
            (None, None) => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    invalid_args_error("device.set_mute 需要提供 muted 或 action"),
                );
            }
        };
        let cmd = if let Some(level) = parsed.volume {
            let persistence = match switch_persistence_policy(SwitchFeature::MasterVolume)
                .resolve(parsed.persistence)
            {
                Ok(m) => m,
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            };
            VolumeCommand::Absolute {
                level,
                mute: mute_action,
                persistence,
            }
        } else {
            VolumeCommand::MuteOnly(mute_action)
        };
        self.execute_volume_command(id, "set_mute", cmd).await
    }

    pub(super) async fn handle_set_lr_reverse(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            reversed: bool,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let caps = self.controller.capabilities();
        let persistence = parsed.persistence.unwrap_or_else(|| {
            switch_persistence_policy_for_track(SwitchFeature::LrReverse, caps.track).default_mode()
        });
        let frame_hex = if caps.supports_hid_lr_reverse {
            hid::encode_lr_reverse_write_with_persistence(parsed.reversed, persistence)
                .map_or_default(|f| bytes_to_hex(&f[..6]))
        } else {
            bytes_to_hex(&gaia::f30_set_lr_reverse(parsed.reversed))
        };
        match self
            .controller
            .set_lr_reverse_with_persistence(parsed.reversed, persistence)
            .await
        {
            Ok(()) => {
                self.build_mutation_response_with_patch(
                    id,
                    "set_lr_reverse",
                    frame_hex,
                    None,
                    |snap| {
                        snap.lr_reverse = parsed.reversed;
                    },
                )
                .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_lr_balance(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            left_attenuation_db: f32,
            right_attenuation_db: f32,
            #[serde(default = "default_true")]
            persist: bool,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence = parsed
            .persistence
            .unwrap_or_else(|| PersistenceMode::from_bool(parsed.persist));
        match self
            .controller
            .set_lr_balance_with_persistence(
                parsed.left_attenuation_db,
                parsed.right_attenuation_db,
                persistence,
            )
            .await
        {
            Ok((left_db, right_db)) => {
                let rev = self.bump_revision();
                if let Ok(snap) = self.read_snapshot_best_effort().await
                    && let Ok(val) = serde_json::to_value(&snap)
                {
                    self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, val);
                }
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "leftAttenuationDb": left_db,
                        "rightAttenuationDb": right_db,
                        "persist": persistence.as_bool(),
                        "persistence": persistence,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_mono_downmix(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            enabled: bool,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self.controller.set_mono_downmix(parsed.enabled).await {
            Ok(actual) => {
                let rev = self.bump_revision();
                if let Ok(snap) = self.read_snapshot_best_effort().await
                    && let Ok(val) = serde_json::to_value(&snap)
                {
                    self.publish_event(EventTopic::DeviceSnapshotUpdated, rev, val);
                }
                RpcResponse::ok(id, rev, json!({ "applied": true, "enabled": actual }))
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }
}

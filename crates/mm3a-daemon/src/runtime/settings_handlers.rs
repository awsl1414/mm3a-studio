//! 休眠、定时关机、灯效、开机配置、提示音、蓝牙与电源相关 RPC 处理器。

use mm3a_core::{ClearBtPairConfirmation, CoreError};
use mm3a_protocol::{
    InputSource, LedConfig, PersistenceMode, SwitchFeature, V2_FLAG_BOOT_SOURCE_OVERRIDE, hid,
    switch_persistence_policy,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::protocol::{EventTopic, RequestId, RpcErrorCode, RpcErrorObject, RpcResponse};

use super::DaemonRuntime;
use super::errors::map_core_error;
use super::helpers::{
    bytes_to_hex, default_prompt_volume, default_true, parse_params, serialize_ok,
};

impl DaemonRuntime {
    pub(super) async fn handle_set_auto_sleep(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            enabled: bool,
            #[serde(default)]
            timeout_sec: Option<u16>,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence =
            match switch_persistence_policy(SwitchFeature::AutoSleep).resolve(parsed.persistence) {
                Ok(m) => m,
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            };
        let timeout_frame_hex = if let Some(tmo) = parsed.timeout_sec {
            match hid::encode_sleep_timeout_write_with_persistence(tmo, persistence) {
                Ok(f) => Some(bytes_to_hex(&f[..7])),
                Err(err) => {
                    return RpcResponse::err(
                        id,
                        self.current_revision(),
                        map_core_error(CoreError::Protocol(err)),
                    );
                }
            }
        } else {
            None
        };
        let (has_hid, _has_ble) = self.controller.transport_status().await;
        let frame_hex = hid::encode_auto_sleep_write_with_persistence(parsed.enabled, persistence)
            .map_or_default(|f| bytes_to_hex(&f[..6]));
        if let Err(err) = self
            .controller
            .set_auto_sleep_with_persistence(parsed.enabled, persistence)
            .await
        {
            return RpcResponse::err(id, self.current_revision(), map_core_error(err));
        }
        if let Some(tmo) = parsed.timeout_sec
            && let Err(err) = self
                .controller
                .set_sleep_timeout_with_persistence(tmo, persistence)
                .await
        {
            // 第一步已改变硬件自动休眠开关，必须推进 revision 并广播快照，避免订阅端失同步。
            let rev = self.bump_revision();
            self.sync_and_broadcast_snapshot(rev, |snap| {
                snap.sleep.auto_sleep_enabled = parsed.enabled;
            })
            .await;
            let mut rpc_err = map_core_error(err);
            let partial_meta = json!({
                "partialApplied": true,
                "appliedAutoSleepEnabled": parsed.enabled,
            });
            match rpc_err.details.as_mut().and_then(Value::as_object_mut) {
                Some(obj) => {
                    obj.insert("partialApplied".to_owned(), json!(true));
                    obj.insert("appliedAutoSleepEnabled".to_owned(), json!(parsed.enabled));
                }
                None => {
                    rpc_err.details = Some(partial_meta);
                }
            }
            return RpcResponse::err(id, rev, rpc_err);
        }
        let mut rsp = self
            .build_mutation_response_with_patch(id, "set_auto_sleep", frame_hex, None, |snap| {
                snap.sleep.auto_sleep_enabled = parsed.enabled;
                if let Some(tmo) = parsed.timeout_sec {
                    snap.sleep.timeout_sec = tmo;
                }
            })
            .await;
        if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
            obj.insert("persistence".to_owned(), json!(persistence));
            if let Some(tmo) = parsed.timeout_sec {
                obj.insert("timeoutSec".to_owned(), json!(tmo));
                if let Some(hex) = timeout_frame_hex {
                    obj.insert("timeoutFrameHex".to_owned(), json!(hex));
                }
                obj.insert("timeoutAppliedViaHid".to_owned(), json!(has_hid));
            }
        }
        rsp
    }

    pub(super) async fn handle_set_off_timer(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            enabled: bool,
            #[serde(default)]
            minutes: u8,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let frame_hex = match hid::encode_off_timer_write(parsed.enabled, parsed.minutes) {
            Ok(f) => bytes_to_hex(&f[..6]),
            Err(err) => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    map_core_error(CoreError::Protocol(err)),
                );
            }
        };
        match self
            .controller
            .set_off_timer(parsed.enabled, parsed.minutes)
            .await
        {
            Ok(()) => {
                let effective_minutes = if parsed.enabled { parsed.minutes } else { 0 };
                let mut rsp = self
                    .build_mutation_response_with_patch(
                        id,
                        "set_off_timer",
                        frame_hex,
                        None,
                        |snap| {
                            snap.sleep.off_timer_enabled = parsed.enabled;
                            snap.sleep.off_timer_minutes = effective_minutes;
                        },
                    )
                    .await;
                if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
                    obj.insert("enabled".to_owned(), json!(parsed.enabled));
                    obj.insert("minutes".to_owned(), json!(effective_minutes));
                    obj.insert("persistence".to_owned(), json!(PersistenceMode::Temporary));
                }
                rsp
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_led_config(&self, id: RequestId, params: &Value) -> RpcResponse {
        let cfg: LedConfig = match parse_params::<LedConfig>(params) {
            Ok(c) => c.normalized(),
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let frame_hex = hid::encode_led_ctrl_write(&cfg).map_or_default(|f| bytes_to_hex(&f[..10]));
        match self.controller.set_led_config(&cfg).await {
            Ok(()) => {
                self.build_mutation_response_with_patch(
                    id,
                    "set_led_config",
                    frame_hex,
                    None,
                    |snap| {
                        snap.led = cfg;
                    },
                )
                .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_boot_config(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            #[serde(default)]
            boot_default_source: Option<InputSource>,
            #[serde(default)]
            flags_mask: u8,
            #[serde(default)]
            flags_val: u8,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence = match switch_persistence_policy(SwitchFeature::BootConfig)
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
        // 若调用方未请求改写或清除开机默认源（未置位 V2_FLAG_BOOT_SOURCE_OVERRIDE 且未传源），
        // 必须 Fail-Closed 强读当前 boot_config 保留原值，防止瞬时超时误发 0xFF 抹除开机默认源。
        let boot_default_source = if parsed.boot_default_source.is_none()
            && (parsed.flags_mask & V2_FLAG_BOOT_SOURCE_OVERRIDE) == 0
        {
            match self.controller.read_boot_config().await {
                Ok(cur) => cur.boot_default_source,
                Err(err) => {
                    return RpcResponse::err(id, self.current_revision(), map_core_error(err));
                }
            }
        } else {
            parsed.boot_default_source
        };
        match self
            .controller
            .set_boot_config_with_persistence(
                boot_default_source,
                parsed.flags_mask,
                parsed.flags_val,
                persistence,
            )
            .await
        {
            Ok(cfg) => {
                let rev = self.bump_revision();
                let updated_src = cfg.boot_default_source;
                let updated_mute = cfg.prompt_tone_muted;
                self.sync_and_broadcast_snapshot(rev, |snap| {
                    snap.boot_default_source = updated_src;
                    snap.prompt_tone_muted = updated_mute;
                })
                .await;
                serialize_ok(id, rev, cfg)
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_prompt_tone(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            muted: bool,
            #[serde(default = "default_prompt_volume")]
            volume: u8,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let res = match parsed.persistence {
            Some(mode) => {
                self.controller
                    .set_prompt_tone_with_persistence(parsed.muted, parsed.volume, mode)
                    .await
            }
            None => {
                self.controller
                    .set_prompt_tone(parsed.muted, parsed.volume)
                    .await
            }
        };
        match res {
            Ok(()) => {
                let rev = self.bump_revision();
                self.sync_and_broadcast_snapshot(rev, |snap| {
                    snap.prompt_tone_muted = parsed.muted;
                })
                .await;
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "muted": parsed.muted,
                        "volume": parsed.volume,
                        "persistence": parsed.persistence,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_ldac(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            enabled: bool,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self.controller.set_ldac(parsed.enabled).await {
            Ok(()) => {
                let rev = self.bump_revision();
                self.sync_and_broadcast_snapshot(rev, |snap| {
                    snap.ldac_hires = parsed.enabled;
                })
                .await;
                RpcResponse::ok(
                    id,
                    rev,
                    json!({ "applied": true, "enabled": parsed.enabled }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_bt_game_mode(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            enabled: bool,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence = match switch_persistence_policy(SwitchFeature::BtGameMode)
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
        match self
            .controller
            .set_bt_game_mode_with_persistence(parsed.enabled, persistence)
            .await
        {
            Ok((enabled, latency_ms)) => {
                let rev = self.bump_revision();
                self.sync_and_broadcast_snapshot(rev, |_| {}).await;
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "enabled": enabled,
                        "latencyMs": latency_ms,
                        "persistence": persistence,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_bt_enter_pairing(&self, id: RequestId) -> RpcResponse {
        match self.controller.bt_enter_pairing().await {
            Ok(()) => {
                let rev = self.bump_revision();
                RpcResponse::ok(id, rev, json!({ "triggered": true }))
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_bt_clear_pdl(&self, id: RequestId) -> RpcResponse {
        match self.controller.bt_clear_pdl().await {
            Ok(()) => {
                let rev = self.bump_revision();
                RpcResponse::ok(id, rev, json!({ "cleared": true }))
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_multipoint_labs(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            enabled: bool,
            acknowledge_labs_risk: bool,
            #[serde(default = "default_true")]
            disable_ldac_automatically: bool,
            #[serde(default)]
            persistence: Option<PersistenceMode>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let persistence = match switch_persistence_policy(SwitchFeature::MultipointLabs)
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
        match self
            .controller
            .set_multipoint_labs_with_persistence(
                parsed.enabled,
                parsed.acknowledge_labs_risk,
                parsed.disable_ldac_automatically,
                persistence,
            )
            .await
        {
            Ok((enabled, ldac_forced_off)) => {
                let rev = self.bump_revision();
                self.sync_and_broadcast_snapshot(rev, |snap| {
                    if ldac_forced_off {
                        snap.ldac_hires = false;
                    }
                })
                .await;
                RpcResponse::ok(
                    id,
                    rev,
                    json!({
                        "applied": true,
                        "enabled": enabled,
                        "ldacDisabled": ldac_forced_off,
                        "persistence": persistence,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_power_off(&self, id: RequestId) -> RpcResponse {
        match self.controller.power_off().await {
            Ok(()) => {
                self.clear_last_snapshot();
                let rev = self.bump_revision();
                self.publish_event(
                    EventTopic::DeviceConnectionChanged,
                    rev,
                    json!({ "connected": false, "reason": "power_off" }),
                );
                RpcResponse::ok(id, rev, json!({ "poweredOff": true }))
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_clear_bt_pair_and_power_off(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        let confirmed = params
            .get("confirmed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !confirmed {
            return RpcResponse::err(
                id,
                self.current_revision(),
                RpcErrorObject {
                    code: RpcErrorCode::InvalidArgs,
                    message: "原厂 HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），必须显式携带 confirmed=true".to_owned(),
                    recoverable: true,
                    details: Some(json!({
                        "reason": "dangerous_action_unconfirmed",
                        "requiredParam": "confirmed",
                        "errataRef": "E-11",
                    })),
                },
            );
        }
        match self
            .controller
            .clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
            .await
        {
            Ok(()) => {
                self.clear_last_snapshot();
                let rev = self.bump_revision();
                self.publish_event(
                    EventTopic::DeviceConnectionChanged,
                    rev,
                    json!({ "connected": false, "reason": "clear_bt_pair_and_power_off" }),
                );
                RpcResponse::ok(
                    id,
                    rev,
                    json!({ "cleared": true, "poweredOff": true, "confirmed": true }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }
}

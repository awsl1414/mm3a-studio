//! EQ 预设、PEQ 频段写入、前置增益、AutoEQ 求解与 APO 导入/导出 RPC 处理器。

use mm3a_core::PreGainWritePurpose;
use mm3a_protocol::{AutoEqOptions, EqPreset, FrPoint, PeqBand, TargetCurveProfile, hid};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::protocol::{EventTopic, RequestId, RpcResponse};

use super::DaemonRuntime;
use super::errors::{invalid_args_error, map_core_error};
use super::helpers::{
    bytes_to_hex, default_band_count, default_max_boost_db, default_sample_rate_hz, default_true,
    parse_params, serialize_ok,
};

impl DaemonRuntime {
    pub(super) async fn handle_set_eq_preset(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            preset: EqPreset,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let frame_hex =
            hid::encode_eq_active_write(parsed.preset).map_or_default(|f| bytes_to_hex(&f[..5]));
        match self.controller.set_eq_preset(parsed.preset).await {
            Ok(()) => {
                self.build_mutation_response_with_expected_preset(
                    id,
                    "set_eq_preset",
                    frame_hex,
                    Some(parsed.preset),
                )
                .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_apply_peq_bands(
        &self,
        id: RequestId,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            bands: Vec<PeqBand>,
            #[serde(default = "default_sample_rate_hz")]
            sample_rate_hz: f64,
            #[serde(default)]
            pre_gain_db: Option<f32>,
            #[serde(default = "default_true")]
            persist: bool,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        match self
            .controller
            .apply_peq_bands_with_pre_gain(
                &parsed.bands,
                parsed.sample_rate_hz,
                parsed.pre_gain_db,
                parsed.persist,
            )
            .await
        {
            Ok(headroom_db) => {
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
                        "headroomDb": headroom_db,
                        "persist": parsed.persist,
                    }),
                )
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_set_pre_gain(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        struct Params {
            db: f32,
            #[serde(default)]
            purpose: Option<String>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let purpose = match parsed.purpose.as_deref().unwrap_or("peq_headroom") {
            "volume" | "interactive_volume" => PreGainWritePurpose::InteractiveVolume,
            "peq_headroom" | "peqHeadroom" => PreGainWritePurpose::PeqHeadroom,
            other => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    invalid_args_error(format!(
                        "未知的 pre_gain purpose `{other}`（仅支持 `volume` 或 `peq_headroom`）"
                    )),
                );
            }
        };
        let frame_hex =
            hid::encode_pre_gain_write(parsed.db).map_or_default(|f| bytes_to_hex(&f[..6]));
        match self.controller.set_pre_gain_db(parsed.db, purpose).await {
            Ok(()) => {
                self.build_mutation_response(id, "set_pre_gain", frame_hex)
                    .await
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_step_pre_gain(&self, id: RequestId, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            delta_db: f32,
            #[serde(default)]
            purpose: Option<String>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, self.current_revision(), err),
        };
        let purpose = match parsed.purpose.as_deref().unwrap_or("peq_headroom") {
            "volume" | "interactive_volume" => PreGainWritePurpose::InteractiveVolume,
            "peq_headroom" | "peqHeadroom" => PreGainWritePurpose::PeqHeadroom,
            other => {
                return RpcResponse::err(
                    id,
                    self.current_revision(),
                    invalid_args_error(format!(
                        "未知的 pre_gain purpose `{other}`（仅支持 `volume` 或 `peq_headroom`）"
                    )),
                );
            }
        };
        match self
            .controller
            .step_pre_gain_db(parsed.delta_db, purpose)
            .await
        {
            Ok(next_db) => {
                let frame_hex =
                    hid::encode_pre_gain_write(next_db).map_or_default(|f| bytes_to_hex(&f[..6]));
                let mut rsp = self
                    .build_mutation_response(id, "step_pre_gain", frame_hex)
                    .await;
                if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
                    obj.insert("preGainDb".to_owned(), json!(next_db));
                }
                rsp
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) fn handle_solve_autoeq(
        &self,
        id: RequestId,
        rev: u64,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct CurvePointParam {
            freq_hz: f64,
            spl_db: f64,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            measured_curve: Vec<CurvePointParam>,
            target_profile: TargetCurveProfile,
            #[serde(default = "default_sample_rate_hz")]
            sample_rate_hz: f64,
            #[serde(default = "default_max_boost_db")]
            max_boost_db: f32,
            #[serde(default = "default_band_count")]
            band_count: usize,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        if parsed.measured_curve.len() < 8 {
            return RpcResponse::err(
                id,
                rev,
                invalid_args_error("measuredCurve 至少需要 8 个频响测量点"),
            );
        }
        let points: Vec<FrPoint> = parsed
            .measured_curve
            .into_iter()
            .map(|p| FrPoint {
                freq_hz: p.freq_hz,
                spl_db: p.spl_db,
            })
            .collect();
        let options = AutoEqOptions {
            sample_rate_hz: parsed.sample_rate_hz,
            max_boost_db: parsed.max_boost_db,
            band_count: parsed.band_count,
            ..AutoEqOptions::default()
        };
        match self
            .controller
            .solve_autoeq(&points, parsed.target_profile, &options)
        {
            Ok(sol) => RpcResponse::ok(
                id,
                rev,
                json!({
                    "bands": sol.bands,
                    "recommendedPreGainDb": sol.recommended_pre_gain_db,
                    "rmsErrorBeforeDb": sol.rms_error_before_db,
                    "rmsErrorAfterDb": sol.rms_error_after_db,
                }),
            ),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    pub(super) fn handle_import_apo(&self, id: RequestId, rev: u64, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            text: String,
            #[serde(default)]
            max_bands: Option<usize>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        let res = match parsed.max_bands {
            Some(limit) => self.controller.import_apo_with_limit(&parsed.text, limit),
            None => self.controller.import_apo(&parsed.text),
        };
        match res {
            Ok(imported) => serialize_ok(id, rev, imported),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }

    pub(super) fn handle_export_apo(&self, id: RequestId, rev: u64, params: &Value) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Params {
            bands: Vec<PeqBand>,
            #[serde(default)]
            preamp_db: Option<f32>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        match self.controller.export_apo(&parsed.bands, parsed.preamp_db) {
            Ok(text) => RpcResponse::ok(id, rev, json!({ "text": text })),
            Err(err) => RpcResponse::err(id, rev, map_core_error(err)),
        }
    }
}

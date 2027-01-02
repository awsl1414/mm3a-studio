//! EQ 预设、PEQ 频段写入、前置增益、AutoEQ 求解与 APO 导入/导出 RPC 处理器。

use std::sync::Arc;

use mm3a_core::PreGainWritePurpose;
use mm3a_protocol::{AutoEqOptions, EqPreset, FrPoint, PeqBand, TargetCurveProfile, hid};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::protocol::{EventTopic, RequestId, RpcErrorCode, RpcErrorObject, RpcResponse};

/// `api/daemon-rpc/rpc.schema.json#/$defs/ApoTextParams` 文本长度上限（64 KiB）。
const MAX_APO_TEXT_BYTES: usize = 65_536;
/// `api/daemon-rpc/rpc.schema.json` 支持的 PEQ 频段数上限。
const MAX_SCHEMA_PEQ_BANDS: usize = 18;
/// `api/daemon-rpc/rpc.schema.json#/$defs/AutoEqSolveParams` 允许的离散采样率集合。
const ALLOWED_AUTOEQ_SAMPLE_RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];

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
                self.build_mutation_response_with_patch(
                    id,
                    "set_pre_gain",
                    frame_hex,
                    None,
                    |snap| {
                        snap.pre_gain_db = parsed.db;
                    },
                )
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
                    .build_mutation_response_with_patch(
                        id,
                        "step_pre_gain",
                        frame_hex,
                        None,
                        |snap| {
                            snap.pre_gain_db = next_db;
                        },
                    )
                    .await;
                if let Some(obj) = rsp.result.as_mut().and_then(Value::as_object_mut) {
                    obj.insert("preGainDb".to_owned(), json!(next_db));
                }
                rsp
            }
            Err(err) => RpcResponse::err(id, self.current_revision(), map_core_error(err)),
        }
    }

    pub(super) async fn handle_solve_autoeq(
        &self,
        id: RequestId,
        rev: u64,
        params: &Value,
    ) -> RpcResponse {
        let (points, target_profile, options) = match parse_and_validate_autoeq_params(params) {
            Ok(validated) => validated,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        let controller = Arc::clone(&self.controller);
        // AutoEQ 18 段非线性拟合属于 CPU 密集型计算，必须卸载至 blocking 池避免阻塞 Tokio 调度线程。
        let outcome = tokio::task::spawn_blocking(move || {
            controller.solve_autoeq(&points, target_profile, &options)
        })
        .await;
        match outcome {
            Ok(Ok(sol)) => RpcResponse::ok(
                id,
                rev,
                json!({
                    "bands": sol.bands,
                    "recommendedPreGainDb": sol.recommended_pre_gain_db,
                    "rmsErrorBeforeDb": sol.rms_error_before_db,
                    "rmsErrorAfterDb": sol.rms_error_after_db,
                }),
            ),
            Ok(Err(err)) => RpcResponse::err(id, rev, map_core_error(err)),
            Err(err) => RpcResponse::err(
                id,
                rev,
                RpcErrorObject {
                    code: RpcErrorCode::InternalError,
                    message: format!("AutoEQ 后台求解任务异常：{err}"),
                    recoverable: true,
                    details: None,
                },
            ),
        }
    }

    pub(super) async fn handle_import_apo(
        &self,
        id: RequestId,
        rev: u64,
        params: &Value,
    ) -> RpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Params {
            text: String,
            #[serde(default)]
            max_bands: Option<usize>,
        }
        let parsed: Params = match parse_params(params) {
            Ok(p) => p,
            Err(err) => return RpcResponse::err(id, rev, err),
        };
        if parsed.text.is_empty() || parsed.text.len() > MAX_APO_TEXT_BYTES {
            return RpcResponse::err(
                id,
                rev,
                invalid_args_error(format!(
                    "text 字节长度必须位于 1..={MAX_APO_TEXT_BYTES}（实际为 {}）",
                    parsed.text.len()
                )),
            );
        }
        if let Some(limit) = parsed.max_bands
            && !(1..=MAX_SCHEMA_PEQ_BANDS).contains(&limit)
        {
            return RpcResponse::err(
                id,
                rev,
                invalid_args_error(format!(
                    "maxBands 必须位于 1..={MAX_SCHEMA_PEQ_BANDS}（实际为 {limit}）"
                )),
            );
        }
        let controller = Arc::clone(&self.controller);
        let text = parsed.text;
        let max_bands = parsed.max_bands;
        let outcome = tokio::task::spawn_blocking(move || match max_bands {
            Some(limit) => controller.import_apo_with_limit(&text, limit),
            None => controller.import_apo(&text),
        })
        .await;
        match outcome {
            Ok(Ok(imported)) => serialize_ok(id, rev, imported),
            Ok(Err(err)) => RpcResponse::err(id, rev, map_core_error(err)),
            Err(err) => RpcResponse::err(
                id,
                rev,
                RpcErrorObject {
                    code: RpcErrorCode::InternalError,
                    message: format!("APO 解析后台任务异常：{err}"),
                    recoverable: true,
                    details: None,
                },
            ),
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

fn parse_and_validate_autoeq_params(
    params: &Value,
) -> Result<(Vec<FrPoint>, TargetCurveProfile, AutoEqOptions), RpcErrorObject> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct CurvePointParam {
        freq_hz: f64,
        spl_db: f64,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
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
    let parsed: Params = parse_params(params)?;
    if parsed.measured_curve.len() < 8 {
        return Err(invalid_args_error("measuredCurve 至少需要 8 个频响测量点"));
    }
    if !is_allowed_autoeq_sample_rate(parsed.sample_rate_hz) {
        return Err(invalid_args_error(format!(
            "sampleRateHz 仅允许 44100/48000/88200/96000（实际为 {}）",
            parsed.sample_rate_hz
        )));
    }
    if !parsed.max_boost_db.is_finite() || !(0.0..=12.0).contains(&parsed.max_boost_db) {
        return Err(invalid_args_error(format!(
            "maxBoostDb 必须位于 [0.0, 12.0] dB（实际为 {}）",
            parsed.max_boost_db
        )));
    }
    if !(1..=MAX_SCHEMA_PEQ_BANDS).contains(&parsed.band_count) {
        return Err(invalid_args_error(format!(
            "bandCount 必须位于 1..={MAX_SCHEMA_PEQ_BANDS}（实际为 {}）",
            parsed.band_count
        )));
    }
    let mut points = Vec::with_capacity(parsed.measured_curve.len());
    for (idx, p) in parsed.measured_curve.into_iter().enumerate() {
        if !p.freq_hz.is_finite() || !(20.0..=20_000.0).contains(&p.freq_hz) {
            return Err(invalid_args_error(format!(
                "measuredCurve[{idx}].freqHz 必须位于 [20.0, 20000.0] Hz（实际为 {}）",
                p.freq_hz
            )));
        }
        if !p.spl_db.is_finite() || !(-120.0..=140.0).contains(&p.spl_db) {
            return Err(invalid_args_error(format!(
                "measuredCurve[{idx}].splDb 必须位于 [-120.0, 140.0] dB（实际为 {}）",
                p.spl_db
            )));
        }
        points.push(FrPoint {
            freq_hz: p.freq_hz,
            spl_db: p.spl_db,
        });
    }
    let options = AutoEqOptions {
        sample_rate_hz: parsed.sample_rate_hz,
        max_boost_db: parsed.max_boost_db,
        band_count: parsed.band_count,
        ..AutoEqOptions::default()
    };
    Ok((points, parsed.target_profile, options))
}

fn is_allowed_autoeq_sample_rate(sample_rate_hz: f64) -> bool {
    if !sample_rate_hz.is_finite() || sample_rate_hz.fract() != 0.0 || sample_rate_hz <= 0.0 {
        return false;
    }
    ALLOWED_AUTOEQ_SAMPLE_RATES
        .iter()
        .any(|&allowed| (sample_rate_hz - f64::from(allowed)).abs() < f64::EPSILON)
}

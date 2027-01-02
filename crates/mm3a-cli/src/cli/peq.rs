//! `peq` 子命令实现：硬件回读、预设、`PRE_GAIN` 安全余量、JSON 下发、AutoEQ 与 APO 导入导出。

use std::fs;
use std::path::{Path, PathBuf};

use mm3a_protocol::constants::{AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, PEQ_BAND_COUNT};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, FilterType, FrPoint, PeqBand, TargetCurveProfile,
    encode_pre_gain_q88_strict, format_apo_text, parse_apo_peq_with_limit, solve_autoeq,
};
use serde_json::{Value, json};

use super::args::{PeqCommands, TargetProfileArg};
use crate::backend::{
    BackendMode, DaemonRpcBackend, DeviceBackend, DirectBackend, EqPresetArg, MockTrackArg,
    PreGainPurposeArg, create_backend, resolve_daemon_endpoint,
};
use crate::error::CliError;

pub async fn run_peq_command(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    action: &PeqCommands,
) -> Result<(Value, String), CliError> {
    match action {
        PeqCommands::Get => cmd_peq_get(backend, daemon_endpoint, mock_track).await,
        PeqCommands::Preset { preset } => {
            cmd_peq_preset(backend, daemon_endpoint, mock_track, *preset).await
        }
        PeqCommands::PreGain { db } => {
            cmd_peq_pre_gain(backend, daemon_endpoint, mock_track, *db).await
        }
        PeqCommands::Apply {
            input,
            sample_rate_hz,
            temporary,
        } => {
            cmd_peq_apply(
                backend,
                daemon_endpoint,
                mock_track,
                input,
                *sample_rate_hz,
                *temporary,
            )
            .await
        }
        PeqCommands::Autoeq {
            input,
            target,
            bands,
            max_boost_db,
            sample_rate_hz,
            apply,
        } => {
            cmd_peq_autoeq(
                backend,
                daemon_endpoint,
                mock_track,
                input,
                *target,
                *bands,
                *max_boost_db,
                *sample_rate_hz,
                *apply,
            )
            .await
        }
        PeqCommands::ImportApo {
            input,
            max_bands,
            apply,
        } => {
            cmd_peq_import_apo(
                backend,
                daemon_endpoint,
                mock_track,
                input,
                *max_bands,
                *apply,
            )
            .await
        }
        PeqCommands::ExportApo { output } => {
            cmd_peq_export_apo(backend, daemon_endpoint, mock_track, output.as_deref()).await
        }
    }
}

async fn cmd_peq_get(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
) -> Result<(Value, String), CliError> {
    let mut dev = create_backend(backend, daemon_endpoint, mock_track).await?;
    let res = async {
        let probe = dev.probe().await?;
        let snap = dev.snapshot().await?;
        let bands = dev.read_peq_bands().await?;
        let active_count = bands
            .iter()
            .filter(|b| b.filter_type != FilterType::Off)
            .count();
        let data = json!({
            "backend": probe.backend,
            "track": probe.track,
            "eqPreset": snap.eq_preset,
            "preGainDb": snap.pre_gain_db,
            "bandCount": bands.len(),
            "activeBandCount": active_count,
            "bands": bands,
        });
        let text = format!(
            "已回读硬件 PEQ（{}/{} 段有效，PRE_GAIN={:.2} dB，预设={:?}）",
            active_count,
            bands.len(),
            snap.pre_gain_db,
            snap.eq_preset
        );
        Ok((data, text))
    }
    .await;
    dev.shutdown().await;
    res
}

async fn cmd_peq_preset(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    preset: EqPresetArg,
) -> Result<(Value, String), CliError> {
    let mut dev = create_backend(backend, daemon_endpoint, mock_track).await?;
    let res = async {
        let res = dev.set_eq_preset(preset.into()).await?;
        let text = format!(
            "已切换 EQ 预设：{:?}（帧 {}）",
            res.snapshot.eq_preset, res.transport_frame_hex
        );
        let val =
            serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))?;
        Ok((val, text))
    }
    .await;
    dev.shutdown().await;
    res
}

async fn cmd_peq_pre_gain(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    db: f32,
) -> Result<(Value, String), CliError> {
    let _ = encode_pre_gain_q88_strict(db)?;
    let mut dev = create_backend(backend, daemon_endpoint, mock_track).await?;
    let res = async {
        let res = dev.set_pre_gain(db, PreGainPurposeArg::PeqHeadroom).await?;
        let text = format!(
            "已设置 PEQ 安全 PRE_GAIN：{:.2} dB（帧 {}）",
            res.snapshot.pre_gain_db, res.transport_frame_hex
        );
        let val =
            serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))?;
        Ok((val, text))
    }
    .await;
    dev.shutdown().await;
    res
}

async fn cmd_peq_apply(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    input: &Path,
    sample_rate_hz: f64,
    temporary: bool,
) -> Result<(Value, String), CliError> {
    if !sample_rate_hz.is_finite() || !(8_000.0..=384_000.0).contains(&sample_rate_hz) {
        return Err(CliError::invalid_args(
            format!("采样率必须为有限数值且位于 [8000, 384000] Hz，实际为 {sample_rate_hz}"),
            Some(json!({ "sampleRateHz": sample_rate_hz })),
        ));
    }
    let raw = fs::read_to_string(input).map_err(|err| {
        CliError::invalid_args(
            format!("读取 PEQ JSON 文件 `{}` 失败：{err}", input.display()),
            Some(json!({ "input": input.display().to_string() })),
        )
    })?;
    let parsed_val: Value = serde_json::from_str(&raw).map_err(|err| {
        CliError::invalid_args(
            format!("解析 PEQ JSON 文件失败：{err}"),
            Some(json!({ "input": input.display().to_string() })),
        )
    })?;
    let bands_val = parsed_val.get("bands").unwrap_or(&parsed_val).clone();
    let bands: Vec<PeqBand> = serde_json::from_value(bands_val).map_err(|err| {
        CliError::invalid_args(
            format!("PEQ 频段数组反序列化失败：{err}"),
            Some(json!({ "input": input.display().to_string() })),
        )
    })?;
    let mut dev = create_backend(backend, daemon_endpoint, mock_track).await?;
    let persist = !temporary;
    let res = async {
        let apply_result = dev.apply_peq_bands(&bands, sample_rate_hz, persist).await?;
        let data = json!({
            "bandCount": bands.len(),
            "persist": persist,
            "applyResult": apply_result,
        });
        let text = format!("已下发 {} 段 PEQ 参数（persist={persist}）", bands.len());
        Ok((data, text))
    }
    .await;
    dev.shutdown().await;
    res
}

#[allow(clippy::too_many_arguments)]
async fn cmd_peq_autoeq(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    input: &Path,
    target: TargetProfileArg,
    bands: Option<u8>,
    max_boost_db: f32,
    sample_rate_hz: f64,
    apply: bool,
) -> Result<(Value, String), CliError> {
    if !sample_rate_hz.is_finite() || !(8_000.0..=384_000.0).contains(&sample_rate_hz) {
        return Err(CliError::invalid_args(
            format!("采样率必须为有限数值且位于 [8000, 384000] Hz，实际为 {sample_rate_hz}"),
            Some(json!({ "sampleRateHz": sample_rate_hz })),
        ));
    }
    let raw = fs::read_to_string(input).map_err(|err| {
        CliError::invalid_args(
            format!("读取频响文件 `{}` 失败：{err}", input.display()),
            Some(json!({ "input": input.display().to_string() })),
        )
    })?;
    let curve = parse_fr_curve_text(&raw)?;
    let mut maybe_dev = if apply {
        Some(create_backend(backend, daemon_endpoint, mock_track).await?)
    } else {
        None
    };

    let res = async {
        let device_max = if let Some(dev) = maybe_dev.as_mut() {
            usize::from(dev.probe().await?.capabilities.max_peq_bands)
        } else {
            PEQ_BAND_COUNT
        };
        let band_count = bands.map_or(device_max, usize::from);
        let options = AutoEqOptions {
            sample_rate_hz,
            max_boost_db,
            band_count,
            ..AutoEqOptions::default()
        };
        let target_profile: TargetCurveProfile = target.into();
        let solution = solve_autoeq(&curve, target_profile, &options)?;
        let apply_result = if let Some(dev) = maybe_dev.as_mut() {
            let mut full_bands = solution.bands.clone();
            for idx in full_bands.len()..device_max {
                full_bands.push(mm3a_protocol::types::sanitize_band_for_stock_shared_slot(
                    &PeqBand::off(u8::try_from(idx).unwrap_or(0)),
                ));
            }
            Some(dev.apply_peq_bands(&full_bands, sample_rate_hz, true).await?)
        } else {
            None
        };
        let data = json!({
            "target": target_profile,
            "pointCount": curve.len(),
            "requestedBandCount": band_count,
            "bands": solution.bands,
            "recommendedPreGainDb": solution.recommended_pre_gain_db,
            "rmsErrorBeforeDb": solution.rms_error_before_db,
            "rmsErrorAfterDb": solution.rms_error_after_db,
            "applied": apply,
            "applyResult": apply_result,
        });
        let text = format!(
            "AutoEQ 求解完成（目标 {:?}，{} 段）：RMS {:.2} -> {:.2} dB，推荐 PRE_GAIN {:.2} dB，applied={apply}",
            target_profile,
            solution.bands.len(),
            solution.rms_error_before_db,
            solution.rms_error_after_db,
            solution.recommended_pre_gain_db
        );
        Ok((data, text))
    }
    .await;

    if let Some(mut dev) = maybe_dev {
        dev.shutdown().await;
    }
    res
}

async fn cmd_peq_import_apo(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    input: &Path,
    max_bands: Option<u8>,
    apply: bool,
) -> Result<(Value, String), CliError> {
    let raw = fs::read_to_string(input).map_err(|err| {
        CliError::invalid_args(
            format!("读取 APO 文件 `{}` 失败：{err}", input.display()),
            Some(json!({ "input": input.display().to_string() })),
        )
    })?;
    let mut maybe_dev: Option<Box<dyn DeviceBackend>> = if apply {
        Some(create_backend(backend, daemon_endpoint, mock_track).await?)
    } else if max_bands.is_none() {
        match backend {
            // 显式指定 daemon / mock 时必须 Fail-Closed，严禁静默吞掉 DAEMON_UNAVAILABLE 回退 8 段。
            BackendMode::Mock | BackendMode::Daemon => {
                Some(create_backend(backend, daemon_endpoint, mock_track).await?)
            }
            // 离线干跑下 auto/direct 仅探查运行中守护进程或零射频本地缓存，绝不发起 2 s 主动 BLE 射频扫描。
            BackendMode::Auto => {
                let endpoint = resolve_daemon_endpoint(daemon_endpoint);
                let daemon = DaemonRpcBackend::new(endpoint);
                if daemon.ping().await.is_ok() {
                    Some(Box::new(daemon))
                } else {
                    DirectBackend::connect_native_passive_only()
                        .await
                        .ok()
                        .map(|d| Box::new(d) as Box<dyn DeviceBackend>)
                }
            }
            BackendMode::Direct => DirectBackend::connect_native_passive_only()
                .await
                .ok()
                .map(|d| Box::new(d) as Box<dyn DeviceBackend>),
        }
    } else {
        None
    };

    let res = async {
        let effective_limit = match max_bands {
            Some(limit) => usize::from(limit),
            None => {
                if let Some(dev) = maybe_dev.as_mut() {
                    if apply || matches!(backend, BackendMode::Mock | BackendMode::Daemon) {
                        usize::from(dev.probe().await?.capabilities.max_peq_bands)
                    } else {
                        dev.probe().await.map_or(PEQ_BAND_COUNT, |p| {
                            usize::from(p.capabilities.max_peq_bands)
                        })
                    }
                } else {
                    PEQ_BAND_COUNT
                }
            }
        };
        let doc = parse_apo_peq_with_limit(&raw, effective_limit)?;
        let (bands, safe_pre_gain_db) = doc.to_safe_mm3a_peq_with_limit(effective_limit)?;
        let preamp_clamped = doc.preamp_db.is_some_and(|raw_p| raw_p > safe_pre_gain_db);
        let apply_result = if apply {
            if let Some(dev) = maybe_dev.as_mut() {
                Some(
                    dev.apply_peq_bands_with_pre_gain(
                        &bands,
                        AUTOEQ_DEFAULT_SAMPLE_RATE_HZ,
                        Some(safe_pre_gain_db),
                        true,
                    )
                    .await?,
                )
            } else {
                None
            }
        } else {
            None
        };
        let data = json!({
            "originalPreampDb": doc.preamp_db,
            "safePreGainDb": safe_pre_gain_db,
            "preampClamped": preamp_clamped,
            "maxBands": effective_limit,
            "enabledBandCount": bands.iter().filter(|b| b.filter_type != FilterType::Off).count(),
            "bands": bands,
            "applied": apply,
            "applyResult": apply_result,
        });
        let text = format!(
            "APO 导入完成：原始 Preamp={:?} dB -> 安全 PRE_GAIN={safe_pre_gain_db:.2} dB（上限 {effective_limit} 段，钳位={preamp_clamped}，applied={apply}）",
            doc.preamp_db
        );
        Ok((data, text))
    }
    .await;

    if let Some(mut dev) = maybe_dev {
        dev.shutdown().await;
    }
    res
}

async fn cmd_peq_export_apo(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    output: Option<&Path>,
) -> Result<(Value, String), CliError> {
    let mut dev = create_backend(backend, daemon_endpoint, mock_track).await?;
    let res = async {
        let _probe = dev.probe().await?;
        let snap = dev.snapshot().await?;
        let bands = dev.read_peq_bands().await?;
        let band_count = bands.len();
        let safe_preamp = snap.pre_gain_db.min(0.0);
        let doc = ApoPeqDocument {
            preamp_db: Some(safe_preamp),
            bands,
        };
        let text_content = format_apo_text(&doc);
        if let Some(out_path) = output {
            if let Some(parent) = out_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|err| {
                    CliError::internal_error(format!(
                        "创建输出目录 `{}` 失败：{err}",
                        parent.display()
                    ))
                })?;
            }
            fs::write(out_path, &text_content).map_err(|err| {
                CliError::internal_error(format!("写入 `{}` 失败：{err}", out_path.display()))
            })?;
        }
        let data = json!({
            "preampDb": safe_preamp,
            "preset": snap.eq_preset,
            "bandCount": band_count,
            "bandSource": "hardware",
            "outputPath": output.map(|p| p.display().to_string()),
            "text": text_content,
        });
        Ok((data, text_content))
    }
    .await;
    dev.shutdown().await;
    res
}

fn parse_fr_curve_text(raw: &str) -> Result<Vec<FrPoint>, CliError> {
    let mut points = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with('*')
            || trimmed.starts_with("//")
        {
            continue;
        }
        let tokens: Vec<&str> = trimmed
            .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .filter(|s| !s.is_empty())
            .collect();
        if tokens.len() < 2 {
            return Err(CliError::invalid_args(
                format!("频响文件第 {} 行字段不足 2 列：`{trimmed}`", idx + 1),
                Some(json!({ "line": idx + 1 })),
            ));
        }
        let Ok(freq_hz) = tokens[0].parse::<f64>() else {
            // 仅在尚未读取到任何数据点时允许跳过表头行（如 `Freq SPL`）。
            if points.is_empty() {
                continue;
            }
            return Err(CliError::invalid_args(
                format!("频响文件第 {} 行频率无效：`{}`", idx + 1, tokens[0]),
                Some(json!({ "line": idx + 1 })),
            ));
        };
        let spl_db = tokens[1].parse::<f64>().map_err(|_| {
            CliError::invalid_args(
                format!("频响文件第 {} 行声压级无效：`{}`", idx + 1, tokens[1]),
                Some(json!({ "line": idx + 1 })),
            )
        })?;
        if !freq_hz.is_finite() || freq_hz <= 0.0 || !spl_db.is_finite() {
            return Err(CliError::invalid_args(
                format!("频响文件第 {} 行包含非有限或非正频率值", idx + 1),
                Some(json!({ "line": idx + 1 })),
            ));
        }
        points.push(FrPoint { freq_hz, spl_db });
    }
    if points.len() < 2 {
        return Err(CliError::invalid_args(
            format!(
                "频响曲线至少需要 2 个有效采样点（实际 {} 点）",
                points.len()
            ),
            None,
        ));
    }
    Ok(points)
}

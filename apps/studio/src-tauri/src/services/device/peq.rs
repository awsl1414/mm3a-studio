//! EQ 预设、PEQ 频段写入、Pre-Gain、AutoEQ 求解与 APO 文本导入导出。

use std::sync::Arc;

use mm3a_core::session::record_user_control_op;
use mm3a_core::{Mm3aController, PreGainWritePurpose};
#[cfg(desktop)]
use mm3a_daemon::RpcMethod;
use mm3a_protocol::constants::PEQ_BAND_COUNT;
use mm3a_protocol::{EqPreset, FilterType, PeqBand, recommended_pre_gain_db};
#[cfg(desktop)]
use serde_json::json;

use crate::bridge::{export_apo_text_command, import_apo_text_command, solve_autoeq_command};
use crate::dto::{ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult};
use crate::error::CommandError;
use crate::services::backend_router::ActiveBackend;
#[cfg(desktop)]
use crate::services::backend_router::require_daemon_rpc_f32;
use crate::snapshot::model::SAMPLE_RATE_48K_HZ;
use crate::snapshot::validators::{
    validate_and_sort_peq_bands_with_limit, validate_peq_band_with_limit, validate_pre_gain_db,
};
use crate::snapshot::{
    StudioSnapshotDto, StudioState, firmware_version_for_track, normalize_display_peq_bands,
    preset_gains,
};

fn upsert_band_in_vec(bands: &mut Vec<PeqBand>, band: PeqBand) {
    let band = mm3a_protocol::types::sanitize_band_for_stock_shared_slot(&band);
    if let Some(target) = bands.iter_mut().find(|b| b.index == band.index) {
        *target = band;
        return;
    }
    let target_len = usize::from(band.index) + 1;
    while bands.len() < target_len {
        #[allow(clippy::cast_possible_truncation)]
        let next_idx = bands.len() as u8;
        bands.push(mm3a_protocol::types::sanitize_band_for_stock_shared_slot(
            &PeqBand::off(next_idx),
        ));
    }
    bands[usize::from(band.index)] = band;
}

impl StudioState {
    pub fn set_eq_preset(&self, preset: EqPreset) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_eq_preset")?;
        self.mutate_connected(|snap| {
            snap.eq_preset = preset;
            if let Some(gains) = preset_gains(preset) {
                for (band, gain) in snap.peq_bands.iter_mut().zip(gains) {
                    band.gain_db = gain;
                    band.filter_type = FilterType::Peaking;
                }
                let sample_rate = f64::from(snap.stream.sample_rate_hz);
                snap.pre_gain_db = recommended_pre_gain_db(&snap.peq_bands, sample_rate);
            }
            Ok(())
        })
    }

    pub fn set_peq_band(&self, band: PeqBand) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_peq_band")?;
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        validate_peq_band_with_limit(&band, max_bands)?;
        self.mutate_connected(|snap| {
            snap.eq_preset = EqPreset::CustomPeq;
            upsert_band_in_vec(&mut snap.peq_bands, band);
            Ok(())
        })
    }

    pub fn apply_peq_bands(
        &self,
        bands: Vec<PeqBand>,
        pre_gain_db: f32,
        _persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("apply_peq_bands")?;
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        let sorted: Vec<PeqBand> = validate_and_sort_peq_bands_with_limit(bands, max_bands)?
            .into_iter()
            .map(|b| mm3a_protocol::types::sanitize_band_for_stock_shared_slot(&b))
            .collect();
        let valid_pre_gain = validate_pre_gain_db(pre_gain_db)?;
        let display_bands = normalize_display_peq_bands(sorted);
        self.mutate_connected(|snap| {
            snap.eq_preset = EqPreset::CustomPeq;
            snap.peq_bands = display_bands;
            snap.pre_gain_db = valid_pre_gain;
            Ok(())
        })
    }

    pub fn set_pre_gain_db(&self, pre_gain_db: f32) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_pre_gain_db")?;
        let valid = validate_pre_gain_db(pre_gain_db)?;
        self.mutate_connected(|snap| {
            snap.pre_gain_db = valid;
            Ok(())
        })
    }

    async fn sync_custom_peq_from_controller(
        &self,
        ctrl: &Arc<Mm3aController>,
        should_sync: bool,
        expected_epoch: u64,
    ) -> (Option<Vec<PeqBand>>, Option<f32>) {
        if !should_sync {
            return (None, None);
        }
        let synced_bands = match ctrl.read_all_peq_bands().await {
            Ok(raw_bands) => {
                if self.control_write_epoch() == expected_epoch {
                    self.set_peq_bands_hydrated(true);
                    Some(normalize_display_peq_bands(raw_bands))
                } else {
                    tracing::debug!(
                        expected_epoch,
                        current_epoch = self.control_write_epoch(),
                        "丢弃过时的 CustomPeq 控制器回读（期间存在更新的用户写操作）"
                    );
                    None
                }
            }
            Err(err) => {
                tracing::warn!(error = %err, "切回 CustomPeq 时回读硬件 PEQ 失败，保留既有缓存");
                None
            }
        };
        let caps = ctrl.capabilities();
        let synced_pre_gain = if self.control_write_epoch() == expected_epoch
            && (caps.supports_hid_snapshot || caps.supports_ble_gaia_f31)
        {
            ctrl.read_v2_snapshot(firmware_version_for_track(caps.track))
                .await
                .ok()
                .map(|hw| hw.pre_gain_db)
        } else {
            None
        };
        (synced_bands, synced_pre_gain)
    }

    fn apply_hardware_eq_preset(
        &self,
        mark_connected: bool,
        preset: EqPreset,
        synced_bands: Option<Vec<PeqBand>>,
        synced_pre_gain: Option<f32>,
        expected_epoch: u64,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            if self.control_write_epoch() != expected_epoch {
                tracing::debug!(
                    expected_epoch,
                    current_epoch = self.control_write_epoch(),
                    ?preset,
                    "跳过过时 set_eq_preset 写回（期间已有更新的用户控制写操作）"
                );
                return Ok(());
            }
            if mark_connected {
                snap.connected = true;
            }
            snap.eq_preset = preset;
            if let Some(bands) = synced_bands {
                snap.apply_hardware_peq_bands(bands);
            }
            if let Some(pg) = synced_pre_gain {
                snap.pre_gain_db = pg;
            }
            Ok(())
        })
    }

    #[cfg(test)]
    pub(crate) fn apply_hardware_eq_preset_for_test(
        &self,
        preset: EqPreset,
        synced_bands: Option<Vec<PeqBand>>,
        synced_pre_gain: Option<f32>,
        expected_epoch: u64,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.apply_hardware_eq_preset(false, preset, synced_bands, synced_pre_gain, expected_epoch)
    }

    pub async fn set_eq_preset_async(
        &self,
        preset: EqPreset,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_eq_preset")?;
        record_user_control_op();
        let prev_preset = self.lock().ok().map(|s| s.eq_preset);
        let should_sync = preset == EqPreset::CustomPeq
            && (prev_preset != Some(EqPreset::CustomPeq) || !self.is_peq_bands_hydrated());

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.set_eq_preset(preset, None).await {
                Ok(_) => {
                    self.set_daemon_reachable(true);
                    let post_write_epoch = self.bump_control_write_epoch();
                    let (synced_bands, synced_pre_gain) = if should_sync {
                        let bands = match daemon.read_peq_bands().await {
                            Ok((_rev, raw_bands)) => {
                                if self.control_write_epoch() == post_write_epoch {
                                    self.set_peq_bands_hydrated(true);
                                    Some(normalize_display_peq_bands(raw_bands))
                                } else {
                                    None
                                }
                            }
                            Err(err) => {
                                tracing::warn!(
                                    error = %err,
                                    "通过 mm3a-daemon 切回 CustomPeq 回读 PEQ 失败，保留既有缓存"
                                );
                                None
                            }
                        };
                        let pg = if self.control_write_epoch() == post_write_epoch {
                            daemon.snapshot().await.ok().map(|(_, hw)| hw.pre_gain_db)
                        } else {
                            None
                        };
                        (bands, pg)
                    } else {
                        (None, None)
                    };
                    self.apply_hardware_eq_preset(
                        true,
                        preset,
                        synced_bands,
                        synced_pre_gain,
                        post_write_epoch,
                    )
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        ctrl.set_eq_preset(preset).await?;
                        let post_write_epoch = self.bump_control_write_epoch();
                        let (b, pg) = self
                            .sync_custom_peq_from_controller(&ctrl, should_sync, post_write_epoch)
                            .await;
                        return self.apply_hardware_eq_preset(
                            false,
                            preset,
                            b,
                            pg,
                            post_write_epoch,
                        );
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_eq_preset(preset).await?;
                let post_write_epoch = self.bump_control_write_epoch();
                let (b, pg) = self
                    .sync_custom_peq_from_controller(&ctrl, should_sync, post_write_epoch)
                    .await;
                self.apply_hardware_eq_preset(false, preset, b, pg, post_write_epoch)
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_eq_preset(preset),
        }
    }

    pub async fn set_peq_band_async(
        &self,
        band: PeqBand,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_peq_band")?;
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        validate_peq_band_with_limit(&band, max_bands)?;
        if !self.is_preview_active()
            && (self.controller.is_some()
                || self.has_daemon_backend()
                || self.has_dev_mock_controller())
        {
            let (mut next_bands, pre_gain) = {
                let guard = self.lock()?;
                (guard.peq_bands.clone(), guard.pre_gain_db)
            };
            upsert_band_in_vec(&mut next_bands, band);
            return self
                .apply_peq_bands_async(next_bands, pre_gain, false)
                .await;
        }
        self.set_peq_band(band)
    }

    async fn apply_peq_on_controller(
        &self,
        ctrl: Arc<Mm3aController>,
        sorted_bands: Vec<PeqBand>,
        sample_rate_hz: f64,
        valid_pre_gain: f32,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let final_pg = ctrl
            .apply_peq_bands_with_pre_gain(
                &sorted_bands,
                sample_rate_hz,
                Some(valid_pre_gain),
                persist,
            )
            .await?;
        self.set_peq_bands_hydrated(true);
        let display_bands = normalize_display_peq_bands(sorted_bands);
        self.mark_connected_and_mutate(false, |snap| {
            snap.eq_preset = EqPreset::CustomPeq;
            snap.peq_bands = display_bands;
            snap.pre_gain_db = final_pg;
        })
    }

    pub async fn apply_peq_bands_async(
        &self,
        bands: Vec<PeqBand>,
        pre_gain_db: f32,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("apply_peq_bands")?;
        let (max_bands, sample_rate_hz) = {
            let guard = self.lock()?;
            (
                usize::from(guard.capabilities.max_peq_bands),
                f64::from(guard.stream.sample_rate_hz.max(1)),
            )
        };
        let sorted: Vec<PeqBand> = validate_and_sort_peq_bands_with_limit(bands, max_bands)?
            .into_iter()
            .map(|b| mm3a_protocol::types::sanitize_band_for_stock_shared_slot(&b))
            .collect();
        let valid_pre_gain = validate_pre_gain_db(pre_gain_db)?;
        tracing::info!(
            band_count = sorted.len(),
            pre_gain_db = valid_pre_gain,
            persist,
            sample_rate_hz,
            "收到 PEQ 频段写入请求"
        );
        record_user_control_op();

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(
                        RpcMethod::PeqApplyBands,
                        json!({
                            "bands": &sorted,
                            "sampleRateHz": sample_rate_hz,
                            "preGainDb": valid_pre_gain,
                            "persist": persist,
                        }),
                        None,
                    )
                    .await
                {
                    Ok((_, result_val)) => {
                        self.set_daemon_reachable(true);
                        self.set_peq_bands_hydrated(true);
                        let final_pg =
                            require_daemon_rpc_f32(&result_val, "peq.apply_bands", "headroomDb")?;
                        let display_bands = normalize_display_peq_bands(sorted);
                        self.mark_connected_and_mutate(true, |snap| {
                            snap.eq_preset = EqPreset::CustomPeq;
                            snap.peq_bands = display_bands;
                            snap.pre_gain_db = final_pg;
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return self
                                .apply_peq_on_controller(
                                    ctrl,
                                    sorted,
                                    sample_rate_hz,
                                    valid_pre_gain,
                                    persist,
                                )
                                .await;
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                self.apply_peq_on_controller(ctrl, sorted, sample_rate_hz, valid_pre_gain, persist)
                    .await
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.apply_peq_bands(sorted, valid_pre_gain, persist)
            }
        }
    }

    pub async fn set_pre_gain_db_async(
        &self,
        pre_gain_db: f32,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.begin_control_write("set_pre_gain_db")?;
        let valid = validate_pre_gain_db(pre_gain_db)?;
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_pre_gain(valid, PreGainWritePurpose::PeqHeadroom, None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mark_connected_and_mutate(true, |snap| snap.pre_gain_db = valid)
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_pre_gain_db(valid, PreGainWritePurpose::PeqHeadroom)
                                .await?;
                            return self
                                .mark_connected_and_mutate(false, |snap| snap.pre_gain_db = valid);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_pre_gain_db(valid, PreGainWritePurpose::PeqHeadroom)
                    .await?;
                self.mark_connected_and_mutate(false, |snap| snap.pre_gain_db = valid)
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_pre_gain_db(valid),
        }
    }

    /// 异步求解 `AutoEQ`（`spawn_blocking` 卸载多段非线性迭代计算，零主线程冻结）。
    pub async fn solve_autoeq_async(
        &self,
        req: AutoEqSolveRequest,
    ) -> Result<AutoEqSolveResult, CommandError> {
        let default_rate = self
            .lock()
            .map_or(SAMPLE_RATE_48K_HZ, |g| g.stream.sample_rate_hz);
        tokio::task::spawn_blocking(move || solve_autoeq_command(&req, default_rate))
            .await
            .map_err(|err| CommandError::internal(format!("异步求解 AutoEQ 任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn solve_autoeq(
        &self,
        req: &AutoEqSolveRequest,
    ) -> Result<AutoEqSolveResult, CommandError> {
        let default_rate = self
            .lock()
            .map_or(SAMPLE_RATE_48K_HZ, |g| g.stream.sample_rate_hz);
        solve_autoeq_command(req, default_rate)
    }

    /// 异步导入 Equalizer APO / REW 文本（`spawn_blocking` 卸载大文本解析）。
    pub async fn import_apo_text_async(
        &self,
        text: String,
        max_bands: Option<usize>,
    ) -> Result<ApoImportResult, CommandError> {
        let limit = match max_bands {
            Some(n) => n,
            None => self.lock().map_or(PEQ_BAND_COUNT, |g| {
                usize::from(g.capabilities.max_peq_bands)
            }),
        };
        tokio::task::spawn_blocking(move || import_apo_text_command(&text, limit))
            .await
            .map_err(|err| CommandError::internal(format!("异步导入 APO 文本任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn import_apo_text(&self, text: &str) -> Result<ApoImportResult, CommandError> {
        let max_bands = self.lock().map_or(PEQ_BAND_COUNT, |g| {
            usize::from(g.capabilities.max_peq_bands)
        });
        import_apo_text_command(text, max_bands)
    }

    /// 异步导出 Equalizer APO / REW 文本（`spawn_blocking` 卸载序列化）。
    pub async fn export_apo_text_async(
        &self,
        bands: Vec<PeqBand>,
        pre_gain_db: f32,
    ) -> Result<String, CommandError> {
        let _ = self;
        tokio::task::spawn_blocking(move || export_apo_text_command(&bands, pre_gain_db))
            .await
            .map_err(|err| CommandError::internal(format!("异步导出 APO 文本任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn export_apo_text(
        &self,
        bands: &[PeqBand],
        pre_gain_db: f32,
    ) -> Result<String, CommandError> {
        let _ = self;
        export_apo_text_command(bands, pre_gain_db)
    }
}

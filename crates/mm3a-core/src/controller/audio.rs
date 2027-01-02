//! `Mm3aController` 音频控制 API：PEQ、AutoEQ/APO、预增益、主音量、输入源、声道平衡与反转。

use std::sync::atomic::Ordering;
use std::time::Duration;

use mm3a_protocol::{
    AutoEqOptions, AutoEqSolution, EqPreset, FrPoint, InputSource, MuteAction, PeqBand,
    PersistenceMode, TargetCurveProfile, VolumeCommand,
};

use super::Mm3aController;
use crate::commands::{self, ImportedApoPeq, PreGainWritePurpose};
use crate::error::{CoreError, TransportChannel};
use crate::session::{self, SessionGeneration};

impl Mm3aController {
    /// 读取 `v2.1` 0.05 dB L/R 声道平衡衰减值（`HID 0x3D` / `GAIA F31 op 0x0F`）。
    pub async fn read_lr_balance(&self) -> Result<(f32, f32), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let res = commands::read_lr_balance_locked(&mut st, &caps, self.timing).await;
        self.finish_ble_op(st, res).await
    }

    /// 设置 `v2.1` 0.05 dB L/R 声道平衡衰减（严格校验 `[-24.0, 0.0] dB`，严禁正增益）。
    pub async fn set_lr_balance(
        &self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> Result<(f32, f32), CoreError> {
        self.set_lr_balance_with_persistence(left_db, right_db, PersistenceMode::from_bool(persist))
            .await
    }

    /// 使用强类型 [`PersistenceMode`] 设置 `v2.1` 0.05 dB L/R 声道平衡衰减。
    pub async fn set_lr_balance_with_persistence(
        &self,
        left_db: f32,
        right_db: f32,
        persistence: PersistenceMode,
    ) -> Result<(f32, f32), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_lr_balance_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            left_db,
            right_db,
            persistence,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 开关 `v2.1` 一键单声道 `-3 dB` 下混（严格保持 2.5 kHz 分频 Ch2 180° 相位关系）。
    pub async fn set_mono_downmix(&self, enabled: bool) -> Result<bool, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_mono_downmix_locked(&mut st, &caps, self.timing, enabled).await;
        self.finish_ble_op(st, res).await
    }

    /// 求解房间校准安全 AutoEQ（支持 `1..=18` 段，委托 `mm3a_protocol::autoeq`，保证 `PRE_GAIN <= 0.0 dB`）。
    pub fn solve_autoeq(
        &self,
        measured: &[FrPoint],
        target: TargetCurveProfile,
        options: &AutoEqOptions,
    ) -> Result<AutoEqSolution, CoreError> {
        commands::solve_autoeq_safe(measured, target, options)
    }

    /// 按当前已探测设备能力（`8` 或 `18` 段）导入 Equalizer APO / REW 文本并钳位 `PRE_GAIN <= 0.0 dB`。
    pub fn import_apo(&self, text: &str) -> Result<ImportedApoPeq, CoreError> {
        let max_bands = usize::from(self.capabilities().max_peq_bands);
        commands::import_apo_safe_with_limit(text, max_bands)
    }

    /// 按显式段数上限（`1..=18`）导入 Equalizer APO / REW 文本并钳位 `PRE_GAIN <= 0.0 dB`。
    pub fn import_apo_with_limit(
        &self,
        text: &str,
        max_bands: usize,
    ) -> Result<ImportedApoPeq, CoreError> {
        commands::import_apo_safe_with_limit(text, max_bands)
    }

    /// 将 MM3A `1..=18` 段 PEQ 导出为 Equalizer APO / REW 兼容文本（保证 `Preamp <= 0.0 dB`）。
    pub fn export_apo(
        &self,
        bands: &[PeqBand],
        preamp_db: Option<f32>,
    ) -> Result<String, CoreError> {
        commands::export_apo_safe(bands, preamp_db)
    }

    /// 按设备真实 `capabilities.max_peq_bands` 读取全部硬件 `PEQ` 频段（USB `0x09` 或 BLE `F5 0x0A05 page=0/1`）。
    pub async fn read_all_peq_bands(&self) -> Result<Vec<PeqBand>, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let res = commands::read_all_peq_bands_locked(&mut st, &caps, self.timing).await;
        self.finish_ble_op(st, res).await
    }

    /// 写入 `PRE_GAIN`（`HID 0x23`），执行 ADR-002 磨损防护与写后读回对账。
    pub async fn set_pre_gain_db(
        &self,
        db: f32,
        purpose: PreGainWritePurpose,
    ) -> Result<(), CoreError> {
        self.set_pre_gain_db_with_generation(self.session_generation(), db, purpose)
            .await
    }

    /// 相对步进 `PRE_GAIN`（原厂 `1.2.5` 严守 `FLASH_PROTECTION_BLOCKED`，`v2` 零磨损且钳位 `[-128.0, 0.0] dB`）。
    pub async fn step_pre_gain_db(
        &self,
        delta_db: f32,
        purpose: PreGainWritePurpose,
    ) -> Result<f32, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        commands::step_pre_gain_db_locked(&mut st, &caps, self.timing, delta_db, purpose)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))
    }

    /// 携带显式代际令牌写入 `PRE_GAIN`，旧代际请求将被立即拦截返回 `CoreError::StaleGeneration`。
    pub async fn set_pre_gain_db_with_generation(
        &self,
        gen_token: SessionGeneration,
        db: f32,
        purpose: PreGainWritePurpose,
    ) -> Result<(), CoreError> {
        self.session.verify_live(gen_token.0)?;
        let mut st = self.session.state.lock().await;
        self.session.verify_live(gen_token.0)?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        commands::set_pre_gain_db_locked(&mut st, &caps, self.timing, db, purpose)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))
    }

    /// 按官方 `duckPreGainOnEqWrite` 防爆音规程写入多段 `PEQ`（自动计算防削波余量，`v2` 单次 `0x01` 提交）。
    pub async fn apply_peq_bands(
        &self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<f32, CoreError> {
        self.apply_peq_bands_with_pre_gain(bands, sample_rate_hz, None, persist)
            .await
    }

    /// 按官方防爆音规程写入多段 `PEQ` 并原子融合可选用户手动预增益（取自动余量与手动预增益的更保守值，
    /// USB 在单次 `HID 0x01` 刷盘前写入并回读对账，纯 BLE 中间帧预闪避、末帧落定最终预增益）。
    pub async fn apply_peq_bands_with_pre_gain(
        &self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        override_pre_gain_db: Option<f32>,
        persist: bool,
    ) -> Result<f32, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        tracing::debug!(
            band_count = bands.len(),
            sample_rate_hz,
            override_pre_gain_db = ?override_pre_gain_db,
            persist,
            track = ?caps.track,
            "mm3a-core 下发多段 PEQ"
        );
        let res = commands::apply_peq_bands_with_pre_gain_locked(
            &mut st,
            &caps,
            self.timing,
            bands,
            sample_rate_hz,
            override_pre_gain_db,
            persist,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 切换硬件安全的左右声道反转（USB `v2` 走 `0x30` + 对账，其余走 BLE GAIA `F30` + 响应校验）。
    pub async fn set_lr_reverse(&self, reversed: bool) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_lr_reverse_locked(&mut st, &caps, self.timing, reversed).await;
        self.finish_ble_op(st, res).await
    }

    /// 使用强类型 [`PersistenceMode`] 切换硬件安全的左右声道反转。
    pub async fn set_lr_reverse_with_persistence(
        &self,
        reversed: bool,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_lr_reverse_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            reversed,
            persistence,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 在获取 `session.state` 异步大锁前计算纯 BLE 连续切源的剩余冷却时长。
    fn pending_ble_switch_cooldown_unlocked(&self) -> Duration {
        let timing = self.timing;
        if timing.input_switch_settle_ms == 0 {
            return Duration::ZERO;
        }
        let cooldown = self.ble_switch_cooldown_snapshot();
        let Some(last_at) = cooldown.last_switch_at else {
            return Duration::ZERO;
        };
        let settle_ms = if timing.input_switch_settle_ms == session::DEFAULT_INPUT_SWITCH_SETTLE_MS
        {
            match cooldown.last_target {
                Some(InputSource::Bluetooth) => session::DEFAULT_BT_INPUT_SWITCH_SETTLE_MS,
                _ => session::DEFAULT_NON_BT_INPUT_SWITCH_SETTLE_MS,
            }
        } else {
            timing.input_switch_settle_ms
        };
        Duration::from_millis(settle_ms).saturating_sub(last_at.elapsed())
    }

    /// 切换输入源（USB 走 `HID 0x2D`，纯 BLE 走 `GAIA F23`；退 USB 主动卸载死 HID 并在双链下透明容灾）。
    pub async fn set_input_source(&self, source: InputSource) -> Result<(), CoreError> {
        const MAX_COOLDOWN_YIELDS: usize = 3;

        self.session.verify_current_live()?;
        let pre_caps = self.capabilities();

        // 若预期直接走 BLE F23，在获取 session.state 大锁之前完成 850/1,150 ms 冷却等待，
        // 避免长睡期间饿死并发状态读取、音量与 PEQ 调节。
        if (!self.hid_attached.load(Ordering::Acquire) || !pre_caps.supports_hid_input_switch)
            && self.ble_attached.load(Ordering::Acquire)
            && pre_caps.supports_ble_gaia_f23
        {
            let remaining = self.pending_ble_switch_cooldown_unlocked();
            if !remaining.is_zero() {
                session::record_user_control_op();
                tokio::time::sleep(remaining).await;
                session::record_user_control_op();
                self.session.verify_current_live()?;
            }
        }

        for attempt in 0..=MAX_COOLDOWN_YIELDS {
            let mut st = self.lock_session_state().await;
            self.session.verify_current_live()?;
            st.invalidate_probed_snapshot();
            let caps = self.capabilities();
            let had_hid = st.hid.is_some();
            let allow_yield = attempt < MAX_COOLDOWN_YIELDS;
            tracing::debug!(?source, track = ?caps.track, attempt, "mm3a-core 下发输入源切换");
            let res =
                commands::set_input_source_locked(&mut st, &caps, self.timing, source, allow_yield)
                    .await;
            self.sync_transport_mirrors_locked(&st);
            self.sync_ble_switch_cooldown(
                st.last_ble_input_switch_at,
                st.last_ble_input_switch_target,
            );

            match res {
                Ok(None) => {
                    // 仅在退 USB 后失去唯一传输链路时标记能力需重探；若健康 BLE 仍在，零重探无缝承接后续切源。
                    if had_hid && st.hid.is_none() && st.ble.is_none() {
                        self.capabilities_stale.store(true, Ordering::Release);
                    }
                    self.last_input_switch_ms
                        .store(session::current_unix_ms(), Ordering::Release);
                    tracing::info!(?source, "mm3a-core 输入源切换完成");
                    return Ok(());
                }
                Ok(Some(remaining)) => {
                    drop(st);
                    session::record_user_control_op();
                    tokio::time::sleep(remaining).await;
                    session::record_user_control_op();
                    self.session.verify_current_live()?;
                }
                Err(err) => {
                    tracing::warn!(?source, error = %err, "mm3a-core 输入源切换失败");
                    let evicted = self.evict_ble_if_disconnected(&mut st, &err);
                    drop(st);
                    if let Some(ble) = evicted {
                        let _ = ble.disconnect().await;
                    }
                    return Err(err);
                }
            }
        }

        Ok(())
    }

    /// 切换 EQ 预设槽位。
    pub async fn set_eq_preset(&self, preset: EqPreset) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_eq_preset_locked(&mut st, &caps, self.timing, preset).await;
        self.finish_ble_op(st, res).await
    }

    /// 通过强类型 [`VolumeCommand`] 执行绝对设定、相对步进或仅静音翻转，返回更新后的 `(volume, muted)`。
    pub async fn apply_volume_command(&self, cmd: VolumeCommand) -> Result<(u8, bool), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::apply_volume_command_locked(&mut st, &caps, self.timing, cmd).await;
        self.finish_ble_op(st, res).await
    }

    /// 相对步进 `v2-full` 易失硬件主音量（按设备实测 `master_vol_max` 严格校验 `-max_vol..=+max_vol`，零 Flash 擦写）。
    pub async fn step_master_volume(
        &self,
        delta: i8,
        unmute_on_up: bool,
    ) -> Result<(u8, bool), CoreError> {
        self.apply_volume_command(VolumeCommand::RelativeStep {
            delta,
            unmute_on_up,
        })
        .await
    }

    /// 翻转 `v2-full` 硬件主音量静音态（零 Flash 擦写）。
    pub async fn toggle_mute(&self) -> Result<(u8, bool), CoreError> {
        self.apply_volume_command(VolumeCommand::MuteOnly(MuteAction::Toggle))
            .await
    }

    /// 调节 `v2-full` 易失硬件主音量（按设备实测 `0..=master_vol_max`）与静音状态（零 Flash 擦写）。
    pub async fn set_master_volume(&self, volume: u8, mute: Option<bool>) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res =
            commands::set_master_volume_locked(&mut st, &caps, self.timing, volume, mute).await;
        self.finish_ble_op(st, res).await
    }
}

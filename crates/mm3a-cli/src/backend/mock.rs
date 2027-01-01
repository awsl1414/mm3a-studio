//! 离线仿真后端：使用 `mm3a-protocol` 权威能力矩阵、帧编码与 ADR-002 磨损门控，仅在显式 `--backend mock` 时启用。

use std::collections::BTreeMap;
use std::future::ready;

use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, ClearBtPairConfirmation, RamSnapshotRegion,
};
use mm3a_protocol::constants::{
    HID_CAP_FINE_VOL_100, HID_CAP_PEQ_18BAND, HID_DEBUG_AGENT_RING_LOG_LEN, HID_REPORT_LEN,
    MASTER_VOL_MAX_FINE,
};
use mm3a_protocol::{
    BootConfig, DangerousActionConfirm, DeviceCapabilities, DeviceSnapshot, EqPreset,
    FirmwareTrack, InputSource, LedConfig, MuteAction, PeqBand, PersistenceMode, SleepConfig,
    StereoVuTelemetry, SwitchFeature, V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE,
    VolumeCommand, encode_pre_gain_q88_strict, gaia, hid, switch_persistence_policy_for_track,
};
use serde_json::{Value, json};

use super::transport_helpers::{
    bytes_to_hex, clear_bt_pair_unconfirmed_error, firmware_label, track_label,
};
use super::{BoxFuture, DeviceBackend, DeviceMutationResult, DeviceProbeResult, PreGainPurposeArg};
use crate::error::CliError;

const BT_GAME_MODE_LATENCY_MS: u16 = 60;
const BT_NORMAL_MODE_LATENCY_MS: u16 = 180;

pub struct MockBackend {
    pub(super) capabilities: DeviceCapabilities,
    pub(super) snapshot: DeviceSnapshot,
    pub(super) peq_bands: Vec<PeqBand>,
    pub(super) v2_flags: u8,
    lr_balance_db: (f32, f32),
    mono_downmix: bool,
    bt_game_mode: bool,
    pub(super) multipoint_labs_enabled: bool,
    pub(super) debug_armed: bool,
    pub(super) debug_ring_head: u8,
    pub(super) debug_ring_log: [u8; HID_DEBUG_AGENT_RING_LOG_LEN],
    pub(super) acm_i2c_regs: BTreeMap<(u8, u8, u8), u8>,
}

impl MockBackend {
    pub fn new(track: FirmwareTrack) -> Self {
        let mut capabilities = DeviceCapabilities::for_track(track);
        let fw_version = firmware_label(track);
        let is_full = matches!(track, FirmwareTrack::V2Full | FirmwareTrack::V2Debug);
        if is_full {
            capabilities.master_vol_max = MASTER_VOL_MAX_FINE;
        }
        let snapshot = DeviceSnapshot {
            track,
            firmware_version: fw_version.to_owned(),
            source: InputSource::Usb,
            internal_mode: InputSource::Usb.internal_mode(),
            master_volume: 10,
            master_volume_max: capabilities.master_vol_max,
            muted: false,
            eq_preset: EqPreset::Monitor,
            pre_gain_db: -3.0,
            lr_reverse: false,
            led: LedConfig::default(),
            led_state: is_full.then_some(1),
            sleep: SleepConfig {
                auto_sleep_enabled: is_full,
                timeout_sec: if is_full { 600 } else { 0 },
                off_timer_enabled: false,
                off_timer_minutes: 0,
            },
            sample_rate_hz: Some(96_000),
            ldac_hires: true,
            prompt_tone_muted: false,
            boot_default_source: is_full.then_some(InputSource::Usb),
            usb_keepalive_enabled: is_full,
            awake: true,
            active_boot_slot: Some(1),
            max_peq_bands: Some(capabilities.max_peq_bands),
            vu: None,
        };
        let v2_flags = if is_full {
            V2_FLAG_AUTO_SLEEP | V2_FLAG_BOOT_SOURCE_OVERRIDE
        } else {
            0
        };
        let peq_bands: Vec<PeqBand> = (0..usize::from(capabilities.max_peq_bands))
            .map(|idx| {
                #[allow(clippy::cast_possible_truncation)]
                PeqBand::off(idx as u8)
            })
            .collect();
        Self {
            capabilities,
            snapshot,
            peq_bands,
            v2_flags,
            lr_balance_db: (0.0, 0.0),
            mono_downmix: false,
            bt_game_mode: false,
            multipoint_labs_enabled: false,
            debug_armed: false,
            debug_ring_head: 0,
            debug_ring_log: [0; HID_DEBUG_AGENT_RING_LOG_LEN],
            acm_i2c_regs: BTreeMap::new(),
        }
    }

    fn unsupported_track_err(
        &self,
        message: impl Into<String>,
        required: &str,
        feature: &str,
    ) -> CliError {
        CliError::unsupported_capability(
            message,
            Some(json!({
                "currentTrack": track_label(self.capabilities.track),
                "requiredTrack": required,
                "feature": feature,
            })),
        )
    }

    pub(super) fn require_v2_debug(&self, feature: &str) -> Result<(), CliError> {
        if self.capabilities.track != FirmwareTrack::V2Debug {
            return Err(self.unsupported_track_err(
                format!("{feature} 需要自定义诊断固件 v2-debug"),
                "custom_v2_debug",
                feature,
            ));
        }
        Ok(())
    }

    pub(super) fn require_v2_full(&self, feature: &str) -> Result<(), CliError> {
        if !matches!(
            self.capabilities.track,
            FirmwareTrack::V2Full | FirmwareTrack::V2Debug
        ) {
            return Err(self.unsupported_track_err(
                format!("{feature} 需要自定义固件 v2-full 及以上"),
                "custom_v2_full",
                feature,
            ));
        }
        Ok(())
    }

    fn mutation_result(&self, action: &str, transport_frame_hex: String) -> DeviceMutationResult {
        DeviceMutationResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            action: action.to_owned(),
            applied: true,
            transport_frame_hex,
            snapshot: self.snapshot.clone(),
        }
    }

    fn apply_auto_sleep_sync(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<DeviceMutationResult, CliError> {
        if !self.capabilities.supports_hid_auto_sleep && !self.capabilities.supports_ble_gaia_f31 {
            return Err(self.unsupported_track_err(
                "动态自动休眠（HID 0x39 / GAIA F31）需要自定义固件 v2-full",
                "custom_v2_full",
                "auto_sleep",
            ));
        }
        let frame = hid::encode_auto_sleep_write_with_persistence(enabled, persistence)?;
        self.snapshot.sleep.auto_sleep_enabled = enabled;
        Ok(self.mutation_result("set_auto_sleep", bytes_to_hex(&frame[..6])))
    }
}

impl DeviceBackend for MockBackend {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn probe(&mut self) -> BoxFuture<'_, Result<DeviceProbeResult, CliError>> {
        Box::pin(ready(Ok(DeviceProbeResult {
            backend: self.name().to_owned(),
            track: self.capabilities.track,
            model_name: Some("MOONDROP MM3A".to_owned()),
            firmware_version: Some(self.snapshot.firmware_version.clone()),
            capabilities: self.capabilities.clone(),
        })))
    }

    fn snapshot(&mut self) -> BoxFuture<'_, Result<DeviceSnapshot, CliError>> {
        Box::pin(ready(Ok(self.snapshot.clone())))
    }

    fn read_vu_telemetry(&mut self) -> BoxFuture<'_, Result<StereoVuTelemetry, CliError>> {
        let res = if !self.capabilities.supports_hid_snapshot
            && !self.capabilities.supports_ble_gaia_f31
        {
            Err(self.unsupported_track_err(
                "实时立体声 VU 遥测需要自定义固件 v2-full 及以上",
                "custom_v2_full",
                "vu_telemetry",
            ))
        } else {
            Ok(StereoVuTelemetry {
                left_peak: 8_200,
                right_peak: 8_450,
                average_peak: 8_325,
                sample_rate_hz: self.snapshot.sample_rate_hz,
                clipping: false,
                bt_state: Some(0x02),
                bt_link_count: Some(1 + u8::from(self.multipoint_labs_enabled)),
                bt_codec: Some(if self.snapshot.ldac_hires { 5 } else { 0 }),
                bt_latency_ms: Some(if self.bt_game_mode {
                    BT_GAME_MODE_LATENCY_MS
                } else {
                    BT_NORMAL_MODE_LATENCY_MS
                }),
                bt_game_mode: Some(self.bt_game_mode),
                max_peq_bands: Some(self.capabilities.max_peq_bands),
                ext_cap_bits: {
                    let mut cap_lo = 0_u8;
                    let mut cap_hi = 0_u8;
                    if self.capabilities.max_peq_bands > 8 {
                        #[allow(clippy::cast_possible_truncation)]
                        {
                            cap_lo |= HID_CAP_PEQ_18BAND as u8;
                        }
                    }
                    if self.capabilities.master_vol_max >= MASTER_VOL_MAX_FINE {
                        cap_lo |= HID_CAP_FINE_VOL_100;
                        cap_hi = self.capabilities.master_vol_max;
                    }
                    let bits = u16::from_le_bytes([cap_lo, cap_hi]);
                    (bits != 0).then_some(bits)
                },
            })
        };
        Box::pin(ready(res))
    }

    fn set_source(
        &mut self,
        source: InputSource,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        let res = (|| {
            if !self.capabilities.supports_hid_input_switch
                && !self.capabilities.supports_ble_gaia_f23
            {
                return Err(self.unsupported_track_err(
                    "原厂 1.2.5 不支持软件直切输入源（HID 0x2D / GAIA F23），请升级至 v2-lite/v2-full",
                    "custom_v2_lite",
                    "input_source_switch",
                ));
            }
            let frame = hid::encode_input_source_write(source)?;
            self.snapshot.source = source;
            self.snapshot.internal_mode = source.internal_mode();
            Ok(self.mutation_result("set_source", bytes_to_hex(&frame[..6])))
        })();
        Box::pin(ready(res))
    }

    fn set_lr_with_persistence(
        &mut self,
        reversed: bool,
        persistence: Option<PersistenceMode>,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        let res = (|| {
            let track_policy = switch_persistence_policy_for_track(
                SwitchFeature::LrReverse,
                self.capabilities.track,
            );
            let resolved = persistence.unwrap_or_else(|| track_policy.default_mode());
            if !track_policy.supports(resolved) {
                let (required, feature, msg) = match resolved {
                    PersistenceMode::Persistent => (
                        "custom_v2_lite",
                        "lr_reverse_persistent",
                        "原厂 1.2.5 下左右声道互换（GAIA F30）仅写入 RAM（断电不保存），持久保存需要自定义固件 v2-lite 及以上",
                    ),
                    PersistenceMode::Temporary => (
                        "custom_v2_full",
                        "lr_reverse_temporary",
                        "当前固件轨道下左右声道互换（HID 0x30 / GAIA F30）仅支持持久保存，临时模式需要自定义固件 v2-full",
                    ),
                };
                return Err(self.unsupported_track_err(msg, required, feature));
            }
            let frame_hex = if self.capabilities.supports_hid_lr_reverse {
                let frame = hid::encode_lr_reverse_write_with_persistence(reversed, resolved)?;
                bytes_to_hex(&frame[..6])
            } else {
                bytes_to_hex(&gaia::f30_set_lr_reverse(reversed))
            };
            self.snapshot.lr_reverse = reversed;
            Ok(self.mutation_result("set_lr", frame_hex))
        })();
        Box::pin(ready(res))
    }

    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = (|| {
            self.require_v2_full("lr_balance")?;
            let persistence = PersistenceMode::from_bool(persist);
            let frame =
                hid::encode_lr_balance_write_with_persistence(left_db, right_db, persistence)?;
            self.lr_balance_db = (left_db, right_db);
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "leftAttenuationDb": self.lr_balance_db.0,
                "rightAttenuationDb": self.lr_balance_db.1,
                "persist": persist,
                "persistence": persistence,
                "transportFrameHex": bytes_to_hex(&frame[..10]),
            }))
        })();
        Box::pin(ready(res))
    }

    fn set_mono_downmix(&mut self, enabled: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = (|| {
            self.require_v2_full("mono_downmix")?;
            let frame = hid::encode_mono_downmix_write(enabled)?;
            self.mono_downmix = enabled;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "enabled": enabled,
                "transportFrameHex": bytes_to_hex(&frame[..6]),
            }))
        })();
        Box::pin(ready(res))
    }

    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        let res = (|| {
            let _ = encode_pre_gain_q88_strict(db)?;
            if self.capabilities.has_stock_pre_gain_flash_wear_bug
                && purpose == PreGainPurposeArg::Volume
            {
                return Err(CliError::flash_protection_blocked(
                    "原厂 1.2.5 上禁止通过 HID 0x23 PRE_GAIN 调节音量，每次变化都会立即擦写内置 SPI NOR Flash（ADR-002 / E-06）",
                    Some(json!({
                        "currentTrack": track_label(self.capabilities.track),
                        "recommendedTrack": "custom_v2_lite",
                        "hidCmd": "0x23",
                        "errataRef": "E-06",
                    })),
                ));
            }
            let frame = hid::encode_pre_gain_write(db)?;
            self.snapshot.pre_gain_db = db;
            Ok(self.mutation_result("set_pre_gain", bytes_to_hex(&frame[..6])))
        })();
        Box::pin(ready(res))
    }

    fn apply_volume_command(
        &mut self,
        cmd: VolumeCommand,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        let res = (|| {
            let max_vol = self.capabilities.master_vol_max;
            cmd.validate_for_max(max_vol)?;
            if !self.capabilities.supports_hid_master_vol
                && !self.capabilities.supports_ble_gaia_f31
            {
                if self.capabilities.has_stock_pre_gain_flash_wear_bug
                    && !self.capabilities.supports_uac_master_vol
                {
                    return Err(CliError::flash_protection_blocked(
                        "原厂 1.2.5 无易失硬件主音量（HID 0x24 / UAC FU2），经 HID 0x23 调音会立即擦写内置 SPI NOR Flash（ADR-002 / E-06）",
                        Some(json!({
                            "currentTrack": track_label(self.capabilities.track),
                            "recommendedTrack": "custom_v2_lite",
                            "errataRef": "E-06",
                        })),
                    ));
                }
                return Err(self.unsupported_track_err(
                    "易失硬件主音量（HID 0x24 / GAIA F31）需要自定义固件 v2-full",
                    "custom_v2_full",
                    "master_volume",
                ));
            }
            let frame = hid::encode_master_vol_command(cmd)?;
            match cmd {
                VolumeCommand::Absolute { level, mute, .. } => {
                    self.snapshot.master_volume = level.min(max_vol);
                    apply_mute_action(&mut self.snapshot.muted, mute);
                }
                VolumeCommand::RelativeStep {
                    delta,
                    unmute_on_up,
                } => {
                    let next = (i16::from(self.snapshot.master_volume) + i16::from(delta))
                        .clamp(0, i16::from(max_vol));
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    {
                        self.snapshot.master_volume = next as u8;
                    }
                    if delta > 0 && unmute_on_up {
                        self.snapshot.muted = false;
                    }
                }
                VolumeCommand::MuteOnly(action) => {
                    apply_mute_action(&mut self.snapshot.muted, action);
                }
            }
            let action = match cmd {
                VolumeCommand::MuteOnly(_) => "set_mute",
                VolumeCommand::Absolute { .. } | VolumeCommand::RelativeStep { .. } => "set_volume",
            };
            Ok(self.mutation_result(action, bytes_to_hex(&frame[..4 + usize::from(frame[3])])))
        })();
        Box::pin(ready(res))
    }

    fn set_auto_sleep_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        let res = self.apply_auto_sleep_sync(enabled, persistence);
        Box::pin(ready(res))
    }

    fn set_sleep_with_persistence(
        &mut self,
        enabled: bool,
        timeout_sec: u16,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = (|| {
            let frame = hid::encode_sleep_timeout_write_with_persistence(timeout_sec, persistence)?;
            let auto_res = self.apply_auto_sleep_sync(enabled, persistence)?;
            self.snapshot.sleep.timeout_sec = timeout_sec;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "enabled": enabled,
                "timeoutSec": timeout_sec,
                "persistence": persistence,
                "transportFrameHex": auto_res.transport_frame_hex,
                "timeoutFrameHex": bytes_to_hex(&frame[..7]),
                "timeoutAppliedViaHid": true,
                "snapshot": self.snapshot,
            }))
        })();
        Box::pin(ready(res))
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = (|| {
            self.require_v2_full("led_ctrl")?;
            let cfg = cfg.normalized();
            let frame = hid::encode_led_ctrl_write(&cfg)?;
            self.snapshot.led = cfg;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "led": cfg,
                "transportFrameHex": bytes_to_hex(&frame[..10]),
            }))
        })();
        Box::pin(ready(res))
    }

    fn set_boot_config_with_persistence(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<BootConfig, CliError>> {
        Box::pin(ready(self.set_boot_config_sync(
            boot_default_source,
            flags_mask,
            flags_val,
            persistence,
        )))
    }

    fn set_ldac(&mut self, enabled: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = if enabled && self.multipoint_labs_enabled {
            Err(CliError::unsupported_capability(
                "蓝牙一拖二 Labs 运行中与 Sony LDAC 互斥（BT8961B RAM 保护），请先关闭一拖二",
                Some(json!({ "reason": "multipoint_ldac_conflict" })),
            ))
        } else {
            let pdu = gaia::f16_set_ldac(enabled);
            self.snapshot.ldac_hires = enabled;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "enabled": enabled,
                "transportFrameHex": bytes_to_hex(&pdu),
            }))
        };
        Box::pin(ready(res))
    }

    fn set_bt_game_mode_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = (|| {
            self.require_v2_full("bt_game_mode")?;
            let frame = hid::encode_bt_game_mode_write_with_persistence(enabled, persistence)?;
            self.bt_game_mode = enabled;
            let latency_ms = if enabled {
                BT_GAME_MODE_LATENCY_MS
            } else {
                BT_NORMAL_MODE_LATENCY_MS
            };
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "enabled": enabled,
                "latencyMs": latency_ms,
                "persistence": persistence,
                "transportFrameHex": bytes_to_hex(&frame[..7]),
            }))
        })();
        Box::pin(ready(res))
    }

    fn bt_enter_pairing(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = (|| {
            self.require_v2_full("bt_enter_pairing")?;
            let frame = hid::encode_bt_enter_pairing()?;
            Ok(json!({
                "backend": self.name(),
                "triggered": true,
                "transportFrameHex": bytes_to_hex(&frame[..6]),
            }))
        })();
        Box::pin(ready(res))
    }

    fn bt_clear_pdl(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = (|| {
            self.require_v2_full("bt_clear_pdl")?;
            let frame = hid::encode_bt_clear_pdl()?;
            Ok(json!({
                "backend": self.name(),
                "cleared": true,
                "transportFrameHex": bytes_to_hex(&frame[..6]),
            }))
        })();
        Box::pin(ready(res))
    }

    fn set_multipoint_labs_with_persistence(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(ready(self.set_multipoint_labs_sync(
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
            persistence,
        )))
    }

    fn power_off(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = (|| {
            let frame = hid::encode_power_off_write()?;
            self.snapshot.awake = false;
            Ok(json!({
                "backend": self.name(),
                "poweredOff": true,
                "transportFrameHex": bytes_to_hex(&frame[..4]),
            }))
        })();
        Box::pin(ready(res))
    }

    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        let res = if confirm == ClearBtPairConfirmation::Confirmed {
            let frame: [u8; HID_REPORT_LEN] =
                hid::encode_bt_clear_poweroff(DangerousActionConfirm::Confirmed);
            self.snapshot.awake = false;
            Ok(json!({
                "backend": self.name(),
                "cleared": true,
                "poweredOff": true,
                "confirmed": true,
                "transportFrameHex": bytes_to_hex(&frame[..5]),
            }))
        } else {
            Err(clear_bt_pair_unconfirmed_error())
        };
        Box::pin(ready(res))
    }

    fn set_eq_preset(
        &mut self,
        preset: EqPreset,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        let res = (|| {
            let frame = hid::encode_eq_active_write(preset)?;
            self.snapshot.eq_preset = preset;
            Ok(self.mutation_result("set_eq_preset", bytes_to_hex(&frame[..5])))
        })();
        Box::pin(ready(res))
    }

    fn read_peq_bands(&mut self) -> BoxFuture<'_, Result<Vec<PeqBand>, CliError>> {
        Box::pin(ready(Ok(self.peq_bands.clone())))
    }

    fn apply_peq_bands_with_pre_gain<'a>(
        &'a mut self,
        bands: &'a [PeqBand],
        sample_rate_hz: f64,
        override_pre_gain_db: Option<f32>,
        persist: bool,
    ) -> BoxFuture<'a, Result<Value, CliError>> {
        Box::pin(ready(self.apply_peq_bands_sync(
            bands,
            sample_rate_hz,
            override_pre_gain_db,
            persist,
        )))
    }

    fn debug_agent_status(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(ready(self.debug_agent_status_sync()))
    }

    fn debug_agent_arm(&mut self, armed: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(ready(self.debug_agent_arm_sync(armed)))
    }

    fn debug_ring_log(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(ready(self.debug_ring_log_sync()))
    }

    fn debug_ram_peek(&mut self, addr: u32, len: u8) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(ready(self.debug_ram_peek_sync(addr, len)))
    }

    fn debug_ram_snapshot<'a>(
        &'a mut self,
        regions: &'a [RamSnapshotRegion],
    ) -> BoxFuture<'a, Result<Value, CliError>> {
        Box::pin(ready(self.debug_ram_snapshot_sync(regions)))
    }

    fn debug_acm_i2c_read(
        &mut self,
        req: AcmI2cReadRequest,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(ready(self.debug_acm_i2c_read_sync(req)))
    }

    fn debug_acm_i2c_write<'a>(
        &'a mut self,
        req: &'a AcmI2cWriteRequest,
    ) -> BoxFuture<'a, Result<Value, CliError>> {
        Box::pin(ready(self.debug_acm_i2c_write_sync(req)))
    }
}

fn apply_mute_action(muted: &mut bool, action: MuteAction) {
    match action {
        MuteAction::Unmute => *muted = false,
        MuteAction::Mute => *muted = true,
        MuteAction::Toggle => *muted = !*muted,
        MuteAction::Unchanged => {}
    }
}

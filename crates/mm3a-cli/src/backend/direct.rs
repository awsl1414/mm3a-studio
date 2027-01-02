//! 直接调用 `mm3a-core::Mm3aController` 的全异步本地后端实现。
//!
//! 主动通过原生 USB HID / BLE GATT 发现器并经 ADR-007 两级 Fail-Closed 身份门控挂载真实设备；
//! 未发现合法设备时严格返回 `DEVICE_NOT_FOUND`（退出码 `3`），绝不静默回落 Mock。

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, ClearBtPairConfirmation, Mm3aController,
    RamSnapshotRegion,
};
use mm3a_protocol::{
    BootConfig, DeviceCapabilities, DeviceSnapshot, EqPreset, InputSource, LedConfig, PeqBand,
    PersistenceMode, StereoVuTelemetry, SwitchFeature, V2_FLAG_BOOT_SOURCE_OVERRIDE, VolumeCommand,
    gaia, hid, switch_persistence_policy_for_track,
};
use mm3a_transport::{BleTransport, HidTransport};
use serde_json::{Value, json};

use super::transport_helpers::{
    bytes_to_hex, clear_bt_pair_unconfirmed_error, conservative_stock_snapshot,
    discover_first_active_native_ble, discover_first_cached_native_ble, discover_first_native_hid,
    firmware_label, format_debug_ring_log, native_discovery_disabled,
};
use super::{BoxFuture, DeviceBackend, DeviceMutationResult, DeviceProbeResult, PreGainPurposeArg};
use crate::error::CliError;

/// 收尾优雅断开 BLE GATT 连接的超时上限。
const BLE_SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(1_500);

/// 优先并发尝试 USB HID 与零射频缓存 BLE 检索；仅当两者均未命中时才回退至主动 BLE 扫描。
pub(super) async fn resolve_native_transports_with_hooks<H, HF, C, CF, A, AF>(
    discover_hid: H,
    discover_cached_ble: C,
    discover_active_ble: A,
) -> (Option<Arc<dyn HidTransport>>, Option<Arc<dyn BleTransport>>)
where
    H: FnOnce() -> HF,
    HF: Future<Output = Option<Arc<dyn HidTransport>>>,
    C: FnOnce() -> CF,
    CF: Future<Output = Option<Arc<dyn BleTransport>>>,
    A: FnOnce() -> AF,
    AF: Future<Output = Option<Arc<dyn BleTransport>>>,
{
    let (hid, cached_ble) = tokio::join!(discover_hid(), discover_cached_ble());
    if hid.is_some() || cached_ble.is_some() {
        return (hid, cached_ble);
    }
    let active_ble = discover_active_ble().await;
    (None, active_ble)
}

/// 直接调用 `mm3a-core::Mm3aController` 的异步本地后端。
pub struct DirectBackend {
    controller: Mm3aController,
    /// 最近一次实机读回或乐观切源后的快照缓存，用于在切模黑洞窗内保留最新上下文而不发盲读。
    last_snapshot: Option<DeviceSnapshot>,
}

impl DirectBackend {
    /// 使用调用方提供的控制器构建直连后端（供测试注入确定性 `InMemoryMockTransport`）。
    #[cfg(all(test, feature = "mock"))]
    pub const fn with_controller(controller: Mm3aController) -> Self {
        Self {
            controller,
            last_snapshot: None,
        }
    }

    /// 零射频被动直连：仅并发枚举 USB HID 与 OS 已缓存 BLE 外设，绝不触发主动 1M PHY BLE 扫描。
    pub async fn connect_native_passive_only() -> Result<Self, CliError> {
        if native_discovery_disabled() {
            return Err(CliError::device_not_found(
                "已通过 MM3A_DISABLE_NATIVE_DISCOVERY 禁用原生 USB HID / BLE 设备发现",
                None,
            ));
        }
        let (hid, ble) = tokio::join!(
            discover_first_native_hid(),
            discover_first_cached_native_ble()
        );
        if hid.is_none() && ble.is_none() {
            return Err(CliError::device_not_found(
                "未发现已连接的 MM3A USB HID 或零射频缓存 BLE 设备",
                None,
            ));
        }
        Ok(Self {
            controller: Mm3aController::new(hid, ble),
            last_snapshot: None,
        })
    }

    /// 主动发现并连接真实 MM3A USB HID / BLE 设备；无合法设备时 Fail-Closed 返回 `DEVICE_NOT_FOUND`。
    ///
    /// 始终先并发执行 USB HID 枚举与零射频 OS 缓存 BLE 检索（`retrieve_peripherals`）；
    /// 任一命中即直接跳过主动 1M PHY BLE 扫描，仅当两者均未命中时才回退至限时主动扫描。
    pub async fn connect_native() -> Result<Self, CliError> {
        // 离线契约测试与无硬件仿真场景显式跳过原生 USB/BLE 扫描，避免真机在位时误连。
        if native_discovery_disabled() {
            return Err(CliError::device_not_found(
                "已通过 MM3A_DISABLE_NATIVE_DISCOVERY 禁用原生 USB HID / BLE 设备发现",
                None,
            ));
        }
        let (hid, ble) = resolve_native_transports_with_hooks(
            discover_first_native_hid,
            discover_first_cached_native_ble,
            discover_first_active_native_ble,
        )
        .await;
        if hid.is_none() && ble.is_none() {
            return Err(CliError::device_not_found(
                "未发现通过 Fail-Closed 身份校验的 MM3A USB HID / BLE 设备",
                None,
            ));
        }
        Ok(Self {
            controller: Mm3aController::new(hid, ble),
            last_snapshot: None,
        })
    }

    pub(super) async fn require_device_probe(&self) -> Result<DeviceCapabilities, CliError> {
        self.controller
            .probe_capabilities()
            .await
            .map_err(CliError::from)
    }

    async fn read_snapshot_best_effort(
        &mut self,
        caps: &DeviceCapabilities,
    ) -> Result<DeviceSnapshot, CliError> {
        let fw = firmware_label(caps.track);
        let snap = self
            .controller
            .read_device_snapshot(fw)
            .await
            .map_err(CliError::from)?;
        self.last_snapshot = Some(snap.clone());
        Ok(snap)
    }

    async fn build_mutation_result(
        &mut self,
        caps: &DeviceCapabilities,
        action: &str,
        frame_hex: String,
    ) -> DeviceMutationResult {
        self.build_mutation_result_with_expected_preset(caps, action, frame_hex, None)
            .await
    }

    pub(super) async fn build_mutation_result_with_expected_preset(
        &mut self,
        caps: &DeviceCapabilities,
        action: &str,
        frame_hex: String,
        expected_eq_preset: Option<EqPreset>,
    ) -> DeviceMutationResult {
        let first = self.read_snapshot_best_effort(caps).await;
        let needs_retry = match (&first, expected_eq_preset) {
            (Err(_), _) => true,
            (Ok(snap), Some(expected)) => snap.eq_preset != expected,
            (Ok(_), None) => false,
        };
        let mut snapshot = if needs_retry {
            let settle_ms = self.controller.timing().eq_preset_settle_ms;
            if settle_ms > 0 {
                tokio::time::sleep(Duration::from_millis(settle_ms)).await;
            }
            if let Ok(snap) = self.read_snapshot_best_effort(caps).await.or(first) {
                snap
            } else {
                let fw = self
                    .controller
                    .probed_firmware_version()
                    .unwrap_or_else(|| firmware_label(caps.track).to_owned());
                let mut fallback = conservative_stock_snapshot(caps.track, &fw);
                let (has_hid, has_ble) = self.controller.transport_status().await;
                if !has_hid && has_ble {
                    fallback.source = InputSource::Bluetooth;
                    fallback.internal_mode = InputSource::Bluetooth.internal_mode();
                }
                fallback
            }
        } else {
            first.unwrap_or_else(|_| {
                let fw = self
                    .controller
                    .probed_firmware_version()
                    .unwrap_or_else(|| firmware_label(caps.track).to_owned());
                conservative_stock_snapshot(caps.track, &fw)
            })
        };
        if let Some(expected) = expected_eq_preset
            && snapshot.eq_preset != expected
        {
            snapshot.eq_preset = expected;
        }
        DeviceMutationResult {
            backend: self.name().to_owned(),
            track: caps.track,
            action: action.to_owned(),
            applied: true,
            transport_frame_hex: frame_hex,
            snapshot,
        }
    }
}

impl DeviceBackend for DirectBackend {
    fn name(&self) -> &'static str {
        "direct"
    }

    fn shutdown(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let _ =
                tokio::time::timeout(BLE_SHUTDOWN_TIMEOUT, self.controller.disconnect_ble()).await;
        })
    }

    fn probe(&mut self) -> BoxFuture<'_, Result<DeviceProbeResult, CliError>> {
        Box::pin(async move {
            let capabilities = self.require_device_probe().await?;
            Ok(DeviceProbeResult {
                backend: self.name().to_owned(),
                track: capabilities.track,
                model_name: self.controller.probed_model_name(),
                firmware_version: self.controller.probed_firmware_version(),
                capabilities,
            })
        })
    }

    fn snapshot(&mut self) -> BoxFuture<'_, Result<DeviceSnapshot, CliError>> {
        Box::pin(async move {
            let caps = self.require_device_probe().await?;
            self.read_snapshot_best_effort(&caps).await
        })
    }

    fn read_vu_telemetry(&mut self) -> BoxFuture<'_, Result<StereoVuTelemetry, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            self.controller
                .read_vu_telemetry()
                .await
                .map_err(CliError::from)
        })
    }

    fn set_source(
        &mut self,
        source: InputSource,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let caps = self.require_device_probe().await?;
            // 必须在 set_input_source 前读取传输态并编码实际发送帧：切离 USB 时控制器会主动卸载 HID。
            let (has_hid, has_ble) = self.controller.transport_status().await;
            let uses_hid = has_hid && caps.supports_hid_input_switch;
            let pure_ble_to_usb =
                source == InputSource::Usb && !has_hid && has_ble && caps.supports_ble_gaia_f31;
            let frame_hex = if uses_hid {
                hid::encode_input_source_write(source)
                    .map_or_default(|f| bytes_to_hex(&f[..4 + usize::from(f[3])]))
            } else {
                bytes_to_hex(&gaia::f23_set_input_source(source))
            };
            self.controller
                .set_input_source(source)
                .await
                .map_err(CliError::from)?;
            let (after_hid, after_ble) = self.controller.transport_status().await;
            let sync_usb_keepalive = pure_ble_to_usb
                || (source == InputSource::Usb
                    && !after_hid
                    && after_ble
                    && caps.supports_ble_gaia_f31);

            // 切源后 BT8961B 会进入 400–1,600 ms 切模黑洞，禁止盲目发快照读：
            // 构造对齐目标源的乐观快照，与 DaemonRuntime::build_optimistic_input_switch_response 保持一致。
            let mut snapshot = self
                .last_snapshot
                .clone()
                .filter(|s| s.track == caps.track)
                .unwrap_or_else(|| {
                    let fw = self
                        .controller
                        .probed_firmware_version()
                        .unwrap_or_else(|| firmware_label(caps.track).to_owned());
                    conservative_stock_snapshot(caps.track, &fw)
                });
            snapshot.source = source;
            snapshot.internal_mode = source.internal_mode();
            if sync_usb_keepalive {
                snapshot.usb_keepalive_enabled = true;
            }
            self.last_snapshot = Some(snapshot.clone());

            Ok(DeviceMutationResult {
                backend: self.name().to_owned(),
                track: caps.track,
                action: "set_source".to_owned(),
                applied: true,
                transport_frame_hex: frame_hex,
                snapshot,
            })
        })
    }

    fn set_lr_with_persistence(
        &mut self,
        reversed: bool,
        persistence: Option<PersistenceMode>,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let caps = self.require_device_probe().await?;
            let resolved = persistence.unwrap_or_else(|| {
                switch_persistence_policy_for_track(SwitchFeature::LrReverse, caps.track)
                    .default_mode()
            });
            self.controller
                .set_lr_reverse_with_persistence(reversed, resolved)
                .await
                .map_err(CliError::from)?;
            let frame_hex = if caps.supports_hid_lr_reverse {
                hid::encode_lr_reverse_write_with_persistence(reversed, resolved)
                    .map_or_default(|f| bytes_to_hex(&f[..6]))
            } else {
                bytes_to_hex(&gaia::f30_set_lr_reverse(reversed))
            };
            Ok(self.build_mutation_result(&caps, "set_lr", frame_hex).await)
        })
    }

    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let (l, r) = self
                .controller
                .set_lr_balance(left_db, right_db, persist)
                .await
                .map_err(CliError::from)?;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "leftAttenuationDb": l,
                "rightAttenuationDb": r,
                "persist": persist,
                "persistence": PersistenceMode::from_bool(persist),
            }))
        })
    }

    fn set_mono_downmix(&mut self, enabled: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let actual = self
                .controller
                .set_mono_downmix(enabled)
                .await
                .map_err(CliError::from)?;
            Ok(json!({ "backend": self.name(), "applied": true, "enabled": actual }))
        })
    }

    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let caps = self.require_device_probe().await?;
            self.controller
                .set_pre_gain_db(db, purpose.into())
                .await
                .map_err(CliError::from)?;
            let frame_hex =
                hid::encode_pre_gain_write(db).map_or_default(|f| bytes_to_hex(&f[..6]));
            Ok(self
                .build_mutation_result(&caps, "set_pre_gain", frame_hex)
                .await)
        })
    }

    fn apply_volume_command(
        &mut self,
        cmd: VolumeCommand,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let caps = self.require_device_probe().await?;
            let _ = self
                .controller
                .apply_volume_command(cmd)
                .await
                .map_err(CliError::from)?;
            let frame_hex = hid::encode_master_vol_command(cmd)
                .map_or_default(|f| bytes_to_hex(&f[..4 + usize::from(f[3])]));
            let action = match cmd {
                VolumeCommand::MuteOnly(_) => "set_mute",
                VolumeCommand::Absolute { .. } | VolumeCommand::RelativeStep { .. } => "set_volume",
            };
            Ok(self.build_mutation_result(&caps, action, frame_hex).await)
        })
    }

    fn set_auto_sleep_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let caps = self.require_device_probe().await?;
            self.controller
                .set_auto_sleep_with_persistence(enabled, persistence)
                .await
                .map_err(CliError::from)?;
            let frame_hex = hid::encode_auto_sleep_write_with_persistence(enabled, persistence)
                .map_or_default(|f| bytes_to_hex(&f[..6]));
            Ok(self
                .build_mutation_result(&caps, "set_auto_sleep", frame_hex)
                .await)
        })
    }

    fn set_sleep_with_persistence(
        &mut self,
        enabled: bool,
        timeout_sec: u16,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let frame = hid::encode_sleep_timeout_write_with_persistence(timeout_sec, persistence)?;
            let caps = self.require_device_probe().await?;
            let (has_hid, _has_ble) = self.controller.transport_status().await;
            self.controller
                .set_auto_sleep_with_persistence(enabled, persistence)
                .await
                .map_err(CliError::from)?;
            self.controller
                .set_sleep_timeout_with_persistence(timeout_sec, persistence)
                .await
                .map_err(CliError::from)?;
            let snapshot = self.read_snapshot_best_effort(&caps).await?;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "enabled": enabled,
                "timeoutSec": timeout_sec,
                "persistence": persistence,
                "timeoutFrameHex": bytes_to_hex(&frame[..7]),
                "timeoutAppliedViaHid": has_hid,
                "snapshot": snapshot,
            }))
        })
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            self.controller
                .set_led_config(&cfg)
                .await
                .map_err(CliError::from)?;
            Ok(json!({ "backend": self.name(), "applied": true, "led": cfg }))
        })
    }

    fn set_boot_config_with_persistence(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<BootConfig, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            // 仅修改非默认源标志位时，必须 Fail-Closed 强读当前 boot_config 以保留开机默认源，
            // 绝不因瞬时 BLE F31 op 0x08 超时发送 0xFF 抹除用户配置。
            let resolved_source = if boot_default_source.is_none()
                && (flags_mask & V2_FLAG_BOOT_SOURCE_OVERRIDE) == 0
            {
                self.controller
                    .read_boot_config()
                    .await
                    .map_err(CliError::from)?
                    .boot_default_source
            } else {
                boot_default_source
            };
            self.controller
                .set_boot_config_with_persistence(
                    resolved_source,
                    flags_mask,
                    flags_val,
                    persistence,
                )
                .await
                .map_err(CliError::from)
        })
    }

    fn set_ldac(&mut self, enabled: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            self.controller
                .set_ldac(enabled)
                .await
                .map_err(CliError::from)?;
            Ok(json!({ "backend": self.name(), "applied": true, "enabled": enabled }))
        })
    }

    fn set_bt_game_mode_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let (actual, latency_ms) = self
                .controller
                .set_bt_game_mode_with_persistence(enabled, persistence)
                .await
                .map_err(CliError::from)?;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "enabled": actual,
                "latencyMs": latency_ms,
                "persistence": persistence,
            }))
        })
    }

    fn bt_enter_pairing(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            self.controller
                .bt_enter_pairing()
                .await
                .map_err(CliError::from)?;
            Ok(json!({ "backend": self.name(), "triggered": true }))
        })
    }

    fn bt_clear_pdl(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            self.controller
                .bt_clear_pdl()
                .await
                .map_err(CliError::from)?;
            Ok(json!({ "backend": self.name(), "cleared": true }))
        })
    }

    fn set_multipoint_labs_with_persistence(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let (actual, ldac_disabled) = self
                .controller
                .set_multipoint_labs_with_persistence(
                    enabled,
                    acknowledge_labs_risk,
                    disable_ldac_automatically,
                    persistence,
                )
                .await
                .map_err(CliError::from)?;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "enabled": actual,
                "ldacDisabled": ldac_disabled,
                "persistence": persistence,
            }))
        })
    }

    fn power_off(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            self.controller.power_off().await.map_err(CliError::from)?;
            self.last_snapshot = None;
            Ok(json!({ "backend": self.name(), "poweredOff": true }))
        })
    }

    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            if confirm != ClearBtPairConfirmation::Confirmed {
                return Err(clear_bt_pair_unconfirmed_error());
            }
            let _ = self.require_device_probe().await?;
            self.controller
                .clear_bt_pair_and_power_off(confirm)
                .await
                .map_err(CliError::from)?;
            self.last_snapshot = None;
            Ok(json!({
                "backend": self.name(),
                "cleared": true,
                "poweredOff": true,
                "confirmed": true,
            }))
        })
    }

    fn set_eq_preset(
        &mut self,
        preset: EqPreset,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let caps = self.require_device_probe().await?;
            self.controller
                .set_eq_preset(preset)
                .await
                .map_err(CliError::from)?;
            let frame_hex =
                hid::encode_eq_active_write(preset).map_or_default(|f| bytes_to_hex(&f[..5]));
            Ok(self
                .build_mutation_result_with_expected_preset(
                    &caps,
                    "set_eq_preset",
                    frame_hex,
                    Some(preset),
                )
                .await)
        })
    }

    fn read_peq_bands(&mut self) -> BoxFuture<'_, Result<Vec<PeqBand>, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            self.controller
                .read_all_peq_bands()
                .await
                .map_err(CliError::from)
        })
    }

    fn apply_peq_bands_with_pre_gain<'a>(
        &'a mut self,
        bands: &'a [PeqBand],
        sample_rate_hz: f64,
        override_pre_gain_db: Option<f32>,
        persist: bool,
    ) -> BoxFuture<'a, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let headroom_db = self
                .controller
                .apply_peq_bands_with_pre_gain(bands, sample_rate_hz, override_pre_gain_db, persist)
                .await
                .map_err(CliError::from)?;
            Ok(json!({
                "backend": self.name(),
                "applied": true,
                "headroomDb": headroom_db,
                "persist": persist,
            }))
        })
    }

    fn debug_agent_status(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let status = self
                .controller
                .debug_agent_status()
                .await
                .map_err(CliError::from)?;
            Ok(json!({
                "backend": self.name(),
                "armed": status.armed,
                "ringHead": status.ring_head,
            }))
        })
    }

    fn debug_agent_arm(&mut self, armed: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let status = self
                .controller
                .debug_agent_arm(armed)
                .await
                .map_err(CliError::from)?;
            Ok(json!({
                "backend": self.name(),
                "armed": status.armed,
                "ringHead": status.ring_head,
            }))
        })
    }

    fn debug_ring_log(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let ring = self
                .controller
                .debug_agent_ring_log()
                .await
                .map_err(CliError::from)?;
            Ok(format_debug_ring_log(self.name(), ring))
        })
    }

    fn debug_ram_peek(&mut self, addr: u32, len: u8) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let data = self
                .controller
                .debug_agent_ram_peek(addr, len)
                .await
                .map_err(CliError::from)?;
            Ok(json!({
                "backend": self.name(),
                "addr": addr,
                "addrHex": format!("0x{addr:08X}"),
                "len": data.len(),
                "data": data,
                "rawHex": bytes_to_hex(&data),
            }))
        })
    }

    fn debug_ram_snapshot<'a>(
        &'a mut self,
        regions: &'a [RamSnapshotRegion],
    ) -> BoxFuture<'a, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let snap = self
                .controller
                .debug_ram_snapshot(regions)
                .await
                .map_err(CliError::from)?;
            serde_json::to_value(snap).map_err(|err| CliError::internal_error(err.to_string()))
        })
    }

    fn debug_acm_i2c_read(
        &mut self,
        req: AcmI2cReadRequest,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let res = self
                .controller
                .debug_acm_i2c_read(req)
                .await
                .map_err(CliError::from)?;
            serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))
        })
    }

    fn debug_acm_i2c_write<'a>(
        &'a mut self,
        req: &'a AcmI2cWriteRequest,
    ) -> BoxFuture<'a, Result<Value, CliError>> {
        Box::pin(async move {
            let _ = self.require_device_probe().await?;
            let res = self
                .controller
                .debug_acm_i2c_write(req)
                .await
                .map_err(CliError::from)?;
            serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))
        })
    }
}

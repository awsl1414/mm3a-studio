//! 复用 `mm3a_daemon::DaemonRpcBackend` 的跨平台 NDJSON JSON-RPC 2.0 异步后端实现。

use std::path::PathBuf;

use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, ClearBtPairConfirmation, RamSnapshotRegion,
};
use mm3a_daemon::DaemonRpcBackend as InnerDaemonRpcBackend;
use mm3a_protocol::{
    BootConfig, DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, InputSource,
    LedConfig, PeqBand, PersistenceMode, StereoVuTelemetry, VolumeCommand, hid,
};
use serde_json::{Value, json};

use super::transport_helpers::{attach_backend_rev, bytes_to_hex};
use super::{BoxFuture, DeviceBackend, DeviceMutationResult, DeviceProbeResult, PreGainPurposeArg};
use crate::error::CliError;

/// 复用 `mm3a_daemon::DaemonRpcBackend` 的跨平台 NDJSON JSON-RPC 2.0 后端实现。
pub struct DaemonRpcBackend {
    inner: InnerDaemonRpcBackend,
}

impl DaemonRpcBackend {
    pub fn new(endpoint: PathBuf) -> Self {
        Self {
            inner: InnerDaemonRpcBackend::new(endpoint, "mm3a-cli"),
        }
    }

    pub async fn ping(&self) -> Result<Value, CliError> {
        let (revision, mut val) = self.inner.ping().await.map_err(CliError::from)?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("revision".to_owned(), json!(revision));
            obj.insert(
                "endpoint".to_owned(),
                json!(self.inner.endpoint().display().to_string()),
            );
        }
        Ok(val)
    }

    pub async fn health(&self) -> Result<Value, CliError> {
        let health = self.inner.health().await.map_err(CliError::from)?;
        serde_json::to_value(health)
            .map_err(|err| CliError::internal_error(format!("序列化健康状态失败：{err}")))
    }

    pub async fn daemon_status(&self) -> Result<Value, CliError> {
        let status = self.inner.status().await.map_err(CliError::from)?;
        serde_json::to_value(status)
            .map_err(|err| CliError::internal_error(format!("序列化守护进程状态失败：{err}")))
    }
}

impl DeviceBackend for DaemonRpcBackend {
    fn name(&self) -> &'static str {
        "daemon"
    }

    fn probe(&mut self) -> BoxFuture<'_, Result<DeviceProbeResult, CliError>> {
        Box::pin(async move {
            let (_, val) = self
                .inner
                .call_value(mm3a_daemon::RpcMethod::DeviceProbe, json!({}), None)
                .await
                .map_err(CliError::from)?;
            let track: FirmwareTrack = serde_json::from_value(
                val.get("track").cloned().unwrap_or(Value::Null),
            )
            .map_err(|err| {
                CliError::protocol_error(format!("解析 device.probe track 失败：{err}"), None)
            })?;
            let capabilities: DeviceCapabilities =
                serde_json::from_value(val.get("capabilities").cloned().unwrap_or(Value::Null))
                    .map_err(|err| {
                        CliError::protocol_error(
                            format!("解析 device.probe capabilities 失败：{err}"),
                            None,
                        )
                    })?;
            let model_name = val
                .get("modelName")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let firmware_version = val
                .get("firmwareVersion")
                .and_then(Value::as_str)
                .map(str::to_owned);
            Ok(DeviceProbeResult {
                backend: self.name().to_owned(),
                track,
                model_name,
                firmware_version,
                capabilities,
            })
        })
    }

    fn snapshot(&mut self) -> BoxFuture<'_, Result<DeviceSnapshot, CliError>> {
        Box::pin(async move {
            let (_, snapshot) = self.inner.snapshot().await.map_err(CliError::from)?;
            Ok(snapshot)
        })
    }

    fn read_vu_telemetry(&mut self) -> BoxFuture<'_, Result<StereoVuTelemetry, CliError>> {
        Box::pin(async move {
            let (_, vu) = self
                .inner
                .read_vu_telemetry()
                .await
                .map_err(CliError::from)?;
            Ok(vu)
        })
    }

    fn set_source(
        &mut self,
        source: InputSource,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let (_, val) = self
                .inner
                .set_input_source(source, None)
                .await
                .map_err(CliError::from)?;
            serde_json::from_value(val).map_err(|err| {
                CliError::protocol_error(
                    format!("解析 device.set_input_source 结果失败：{err}"),
                    None,
                )
            })
        })
    }

    fn set_lr_with_persistence(
        &mut self,
        reversed: bool,
        persistence: Option<PersistenceMode>,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let (_, val) = match persistence {
                Some(mode) => {
                    self.inner
                        .set_lr_reverse_with_persistence(reversed, mode, None)
                        .await
                }
                None => self.inner.set_lr_reverse(reversed, None).await,
            }
            .map_err(CliError::from)?;
            serde_json::from_value(val).map_err(|err| {
                CliError::protocol_error(
                    format!("解析 device.set_lr_reverse 结果失败：{err}"),
                    None,
                )
            })
        })
    }

    fn set_lr_balance(
        &mut self,
        left_db: f32,
        right_db: f32,
        persist: bool,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (revision, mut val) = self
                .inner
                .set_lr_balance(left_db, right_db, persist, None)
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn set_mono_downmix(&mut self, enabled: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (revision, mut val) = self
                .inner
                .set_mono_downmix(enabled, None)
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn set_pre_gain(
        &mut self,
        db: f32,
        purpose: PreGainPurposeArg,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let (_, val) = self
                .inner
                .set_pre_gain(db, purpose.into(), None)
                .await
                .map_err(CliError::from)?;
            serde_json::from_value(val).map_err(|err| {
                CliError::protocol_error(format!("解析 device.set_pre_gain 结果失败：{err}"), None)
            })
        })
    }

    fn apply_volume_command(
        &mut self,
        cmd: VolumeCommand,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let (_, val) = self
                .inner
                .apply_volume_command(cmd, None)
                .await
                .map_err(CliError::from)?;
            serde_json::from_value(val).map_err(|err| {
                CliError::protocol_error(
                    format!("解析 device.apply_volume_command 结果失败：{err}"),
                    None,
                )
            })
        })
    }

    fn set_auto_sleep_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let (_, val) = self
                .inner
                .set_auto_sleep_with_persistence(enabled, None, persistence, None)
                .await
                .map_err(CliError::from)?;
            serde_json::from_value(val).map_err(|err| {
                CliError::protocol_error(
                    format!("解析 device.set_auto_sleep 结果失败：{err}"),
                    None,
                )
            })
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
            let (revision, mut val) = self
                .inner
                .set_auto_sleep_with_persistence(enabled, Some(timeout_sec), persistence, None)
                .await
                .map_err(CliError::from)?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("revision".to_owned(), json!(revision));
                obj.insert("enabled".to_owned(), json!(enabled));
                obj.insert("timeoutSec".to_owned(), json!(timeout_sec));
                obj.insert("persistence".to_owned(), json!(persistence));
                obj.entry("timeoutFrameHex".to_owned())
                    .or_insert_with(|| json!(bytes_to_hex(&frame[..7])));
                // 保留守护进程按真实传输层上报的 timeoutAppliedViaHid（纯 BLE 路径为 false）。
                obj.entry("timeoutAppliedViaHid".to_owned())
                    .or_insert_with(|| json!(false));
            }
            Ok(val)
        })
    }

    fn set_led_config(&mut self, cfg: LedConfig) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (revision, mut val) = self
                .inner
                .set_led_config(&cfg, None)
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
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
            let (_, val) = self
                .inner
                .call_value(
                    mm3a_daemon::RpcMethod::DeviceSetBootConfig,
                    json!({
                        "bootDefaultSource": boot_default_source,
                        "flagsMask": flags_mask,
                        "flagsVal": flags_val,
                        "persistence": persistence,
                    }),
                    None,
                )
                .await
                .map_err(CliError::from)?;
            serde_json::from_value(val).map_err(|err| {
                CliError::protocol_error(
                    format!("解析 device.set_boot_config 结果失败：{err}"),
                    None,
                )
            })
        })
    }

    fn set_ldac(&mut self, enabled: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (revision, mut val) = self
                .inner
                .call_value(
                    mm3a_daemon::RpcMethod::DeviceSetLdac,
                    json!({ "enabled": enabled }),
                    None,
                )
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn set_bt_game_mode_with_persistence(
        &mut self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (revision, mut val) = self
                .inner
                .set_bt_game_mode_with_persistence(enabled, persistence, None)
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn bt_enter_pairing(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (revision, mut val) = self
                .inner
                .call_value(
                    mm3a_daemon::RpcMethod::DeviceBtEnterPairing,
                    json!({}),
                    None,
                )
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn bt_clear_pdl(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (revision, mut val) = self
                .inner
                .call_value(mm3a_daemon::RpcMethod::DeviceBtClearPdl, json!({}), None)
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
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
            let (revision, mut val) = self
                .inner
                .set_multipoint_labs_with_persistence(
                    enabled,
                    acknowledge_labs_risk,
                    disable_ldac_automatically,
                    persistence,
                    None,
                )
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn power_off(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (revision, mut val) = self
                .inner
                .call_value(mm3a_daemon::RpcMethod::DevicePowerOff, json!({}), None)
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn clear_bt_pair_and_power_off(
        &mut self,
        confirm: ClearBtPairConfirmation,
    ) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let confirmed = confirm == ClearBtPairConfirmation::Confirmed;
            let (revision, mut val) = self
                .inner
                .clear_bt_pair_and_power_off(confirmed, None)
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn set_eq_preset(
        &mut self,
        preset: EqPreset,
    ) -> BoxFuture<'_, Result<DeviceMutationResult, CliError>> {
        Box::pin(async move {
            let (_, val) = self
                .inner
                .set_eq_preset(preset, None)
                .await
                .map_err(CliError::from)?;
            serde_json::from_value(val).map_err(|err| {
                CliError::protocol_error(format!("解析 device.set_eq_preset 结果失败：{err}"), None)
            })
        })
    }

    fn read_peq_bands(&mut self) -> BoxFuture<'_, Result<Vec<PeqBand>, CliError>> {
        Box::pin(async move {
            let (_, bands) = self.inner.read_peq_bands().await.map_err(CliError::from)?;
            Ok(bands)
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
            let mut params = json!({
                "bands": bands,
                "sampleRateHz": sample_rate_hz,
                "persist": persist,
            });
            if let Some(pg) = override_pre_gain_db
                && let Some(obj) = params.as_object_mut()
            {
                obj.insert("preGainDb".to_owned(), json!(pg));
            }
            let (revision, mut val) = self
                .inner
                .call_value(mm3a_daemon::RpcMethod::PeqApplyBands, params, None)
                .await
                .map_err(CliError::from)?;
            attach_backend_rev(&mut val, self.name(), revision);
            Ok(val)
        })
    }

    fn debug_agent_status(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let status = self
                .inner
                .debug_agent_status()
                .await
                .map_err(CliError::from)?;
            let mut val = serde_json::to_value(status)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("backend".to_owned(), json!(self.name()));
            }
            Ok(val)
        })
    }

    fn debug_agent_arm(&mut self, armed: bool) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let (rev, status) = self
                .inner
                .debug_agent_arm(armed, None)
                .await
                .map_err(CliError::from)?;
            let mut val = serde_json::to_value(status)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            attach_backend_rev(&mut val, self.name(), rev);
            Ok(val)
        })
    }

    fn debug_ring_log(&mut self) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let mut val = self.inner.debug_ring_log().await.map_err(CliError::from)?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("backend".to_owned(), json!(self.name()));
            }
            Ok(val)
        })
    }

    fn debug_ram_peek(&mut self, addr: u32, len: u8) -> BoxFuture<'_, Result<Value, CliError>> {
        Box::pin(async move {
            let mut val = self
                .inner
                .debug_ram_peek(addr, len)
                .await
                .map_err(CliError::from)?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("backend".to_owned(), json!(self.name()));
            }
            Ok(val)
        })
    }

    fn debug_ram_snapshot<'a>(
        &'a mut self,
        regions: &'a [RamSnapshotRegion],
    ) -> BoxFuture<'a, Result<Value, CliError>> {
        Box::pin(async move {
            let snap = self
                .inner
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
            let res = self
                .inner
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
            let (rev, res) = self
                .inner
                .debug_acm_i2c_write(req, None)
                .await
                .map_err(CliError::from)?;
            let mut val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            attach_backend_rev(&mut val, self.name(), rev);
            Ok(val)
        })
    }
}
